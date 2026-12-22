<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: hierarchical matching checks and interference-scoped measurement

Status: implemented on 2026-12-17 (proposed on 2026-12-15 in #488, based on
`main` at `7be21b111`, and revised after Astra's reviews of `dde81f21c` (round
1), `d8489738b` (round 2), and `425b0ac2d` (round 3); the 2026-12-17 revision
resolves the four policy questions). The text below is the proposal as approved,
so "today" and [Where the code stands](#where-the-code-stands) describe `main`
before the work. The status notes and measurements under [Steps](#steps) and the
decisions recorded in
[decisions/signoff.md](../../internal/decisions/signoff.md#the-matching-test)
state what was built. #502 landed the whole stack:

- **Step 1:** #502's own first commit and #503.
- **Step 2:** #504, #505 and #506.
- **Step 3:** #507, #508 and #511 (the sweep test).
- **Step 4:** #509, #510 and #512 to #517, with the reference evaluator and the
  scaling tests. Its status note names two tests added later and one asked for
  below that is left out.
- **Device recognition independent of matching groups:** #518 tests it, and #519
  has the sign-off check every recorded passive.

## What changes for a block author

You still declare matching on the schematic and place a child's declared target.
No new annotation is required. Today the parent measures every rule again on the
assembled layout. Under this proposal **the child's matching measurement
establishes what holds in isolation. Each parent checks what its assembly can
change.** A tested child is one whose own test covers the exact cell placed. It
can have shortfalls.

Suppose you place the same amplifier twice, turn one copy a quarter turn and
route a clock across just that copy's input pair.

- **The devices travel with the cell.** The pair's common centroid and relative
  gate orientation still hold. The report identifies the cell whose axes it
  uses, so a gate along its local y axis can be horizontal in your layout.
- **The surroundings belong to each placement.** If the pair forbids unrelated
  conductors over its gates, the clock can violate that restriction on just one
  copy. The parent must address the new crossing. The child author need not
  anticipate the clock or edit the amplifier to describe that placement.
- **Existing shortfalls remain visible.** A shortfall the parent inherits
  unchanged stays with the child. If assembly worsens it, the parent must answer
  for the worsening. Listing an exception in the child cannot excuse the
  parent's new crossing.

For a CDAC whose matched plates share a port, `equal_wiring` measures their
paths to that port under the CDAC's own test conditions. Hiding the port on an
internal ADC net no longer makes other plates into measurement endpoints.
Connecting the array to a long external wire cannot improve its reported
matching. Conversely, a passing result says nothing about whether feeding a
distributed pin at one end is adequate. The parent designer must assess that
connection separately.

A helper cell drawn by the parent has no independent result to inherit. The
parent still checks all its rules. An undeclared implementation of another block
still fails the existing `untested` check. A Bazel sweep follows the same rules
at each point, using the child variant actually placed.

## Motivation

A downstream 12-bit SAR ADC project filed a bug report against a layout probe of
its converter top level (`//blocks/sar_adc/probe`, placing `cdac`, `dac_driver`,
and `sampler` and declaring no matched groups of its own): at Ledare `35571c24d`
(before PR #78's matching solver/cache fixes and PRs #94–#173's
[scalable sign-off mesh](scalable_signoff_mesh.md)),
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
   entire layout, re-measures every requested applicable rule of every
   descendant matched group—including 8 rules that are rigid-transform invariant
   and impossible for a parent to alter—and runs flat `equal_wiring` over global
   power grids (`vss`, `avdd`) and internal signal nets (`top`), where
   `wiring.rs`'s pinless fallback (`node = others`) actively breaks semantics by
   shorting sibling devices *inside* the child to ground.
2. **The implementation still does redundant full-chip work and quadratic
   scans.** With all optional paths active, `matching_cell::read_with_modules`
   performs five flat shape traversals (running `tree_fingers` twice), eagerly
   reads every tested child cell up front before measuring a single rule, and
   evaluates `contact_places`, `covered`, `unrelated_conductors`, and passive
   `end_dummies` with unindexed linear scans.

## What

Redesign how `matching_report` checks verified tested direct children and how
`matching_cell` / `matching_measures` index geometry, in four ordered,
independently shippable steps:

1. **Shared 2D `StaticBvh`, single-pass `tree_fingers`, and indexed `Measured`
   (zero semantic change).** Expose `StaticBvh` for reuse by
   `matching_measures`, index `Measured`'s `metal`, `under`, `diffusion`,
   `contacts`, `fingers`, and passive `units` (preserving exact
   iteration/deduplication semantics for bit-exact outputs), and pass
   `matching_cell`'s already-recognized fingers into
   `inlets_holding_with_modules` instead of running `tree_fingers` twice.

2. **Produce matching evidence alongside the report.** Parents consume direct
   child evidence and compact tested-cell identities. Query the existing drawn
   geometry and circuit in memory. Keep the report for inspection and judgment
   and the `--tested` fallback for direct callers.

3. **Scope `equal_wiring` to own and untested/parent-owned groups, and fix the
   pinless-port `others` bug.** Verified tested direct children inherit
   `equal_wiring` from their own baseline—matching
   [symmetry and drops](../../internal/decisions/signoff.md#the-symmetry-test),
   which already check only the block's own groups. For untested / parent-owned
   subcells where `equal_wiring` still runs flat on placed groups, when a
   group's shared net is a **port** of its own module and has no top-level pin
   (`has_pins == false`), exclude sibling terminals inside that same placement
   (matched by `cell_tree::flat_name(path, "")`) from `others` (ground) while
   keeping them in `entering` so contact-sharing and region contraction remain
   intact.

4. **Inherit intrinsic rules and run interference-scoped local-frame checks on
   verified tested direct children.** Compute bottom-up per-cell and per-layer
   bounding boxes over `Tree` without flattening, and index level-1 placement
   boxes in a 2D `StaticBvh`. For each verified tested direct child placement
   `H`:

   - Inherit all 8 intrinsic rules (`unit_devices`, `gate_direction`,
     `proximity`, `current_direction`, `interdigitation`, `non_minimum_size`,
     `common_centroid`, `equal_second_moments`) and `equal_wiring` directly from
     `H`'s baseline evidence.
   - For the 9 surroundings-sensitive geometric rules, test exact non-`H`
     geometric interference (parent shapes, sibling placements overlapping `H`'s
     trigger box or +20 µm n-well halo, and port aliasing). Inherit untouched
     rules verbatim from `H`'s baseline; evaluate triggered surroundings rules
     in the group's recorded canonical frame, preserving it on overflow, and run
     an independent full-flat fallback branch for triggered MOSFET active rules
     when `active_fallback(H)` fires—comparing failing rules against `H`'s
     baseline `parts` via `adds()` and limiting full-tree active reads to the
     fallback case.

## Why

### 1. Re-measuring every rule on verified tested children is both wasteful and wrong

When a direct child placement `H` matches the exact cell fingerprint of its
block's own tested layout (`--tested`), `H`'s internal geometry is identical to
what `H`'s own `<child>_<pdk>_matching` test already checks. Looking across all
18 geometric rules in `ledare/signoff/matching/matching_measures.rs`,
`passives.rs`, and `wiring.rs`:

| Category | Rules | Can a parent change it on a verified tested child `H`? |
| -- | -- | -- |
| **Intrinsic (8)** | `unit_devices`, `gate_direction`, `proximity`, `current_direction`, `interdigitation`, `non_minimum_size`, `common_centroid`, `equal_second_moments` | **No.** Intrinsic to the child's own drawing (see [Design §1](#1-rule-classification-and-semantics-on-verified-tested-direct-children) for 90°-rotated `detail` wording, mixed-axis `current_direction`, and rectangular-limit capacitor `non_minimum_size`). |
| **Surroundings-sensitive (6 + passive `end_dummies`)** | `equal_metal_coverage`, `no_unrelated_conductors`, `no_mim_above`, `equal_well_edges`, `compact_placement`, `same_well`, and passive `end_dummies` | **Yes.** Parent routing over/under `H`, MIM above `H`, parent/sibling n-well within 20 µm or overlapping `H`, or another device overlapping `H`'s bbox (non-overlapping passive siblings outside `H`'s bbox do not heal passive `end_dummies`). |
| **MOSFET active-overlap-only (3)** | `equal_diffusion_lengths`, `same_contact_positions`, and MOSFET `end_dummies` | **Only on active overlap/abutment or port aliasing** (`diff`, `poly`, or diffusion contacts touching/overlapping `H`'s bbox, or port aliasing merging touching diffusion components). |
| **Wiring (1)** | `equal_wiring` | **Broken / ill-scoped flat across hierarchy** (details below). |

Historically, [proposals/done/matching.md](matching.md) originally proposed
measuring placed blocks *only* by the rules their surroundings can change. That
choice was rejected in
[decisions/signoff.md](../../internal/decisions/signoff.md#the-matching-test)
for one specific reason: a cell placed at sizes that no test of its own checks
(a parent-owned unit cell or an untested variant) can fall short of any rule.
Once `--tested` and `untested` enforcement were added, `matching_report` already
knew which level-1 cells are verified tested children (`own` in
`report.rs:1172`) vs. untested cells. Keeping full flat re-measurement on
verified tested children was a carryover from before `--tested` existed.

### 2. Four specific failures of flat `equal_wiring` on verified tested children

`equal_wiring` is the **only** matching rule that invokes
`signoff_electromigration::Flat`, `inlets_holding_with_modules`, `em_network`
meshing, and sparse LU factorization. Running it flat on verified tested
children causes four concrete failures:

1. **Active semantic bug on internal parent nets (`has_pins == false`):** In
   `ledare/signoff/matching/wiring.rs:1419-1479`, `same_wiring` chooses
   `node = if has_pins { pins } else { others }`, where `others` is **every
   non-member, non-body terminal on the flat net, plus members' own other live
   terminals**
   ([decisions/signoff.md](../../internal/decisions/signoff.md#the-matching-test)).

   - In `cdac` alone, `top` is a port (`has_pins == true`), so `C2..C11` is
     measured to `cdac`'s `top` pin (11.6% spread, accepted in `cdac`'s
     exceptions).
   - In `sar_adc`, `top` is an **internal net** connecting `XDAC.top`,
     `XCMP.inn`, and `XDRV.top` (`has_pins == false`).
   - Because `has_pins` is `false`, `wiring.rs` grounds `XDAC/CS` (the 1,024th
     filler capacitor standing *inside* the capacitor array), `XDAC/C0`,
     `XDAC/C1`, `XDAC/CD`, `XDRV`'s reset switch, and `XCMP`'s comparator input
     gate all shorted together to 0 V. For `XDAC/C0+C1+CD`, `others` shorts all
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
   ([layout.md](../../layout.md#checks): *"takes about a second however long the
   layout takes to draw"*).

3. **Child-internal nets and single-pin series-resistance distortion:**

   - For a shared net internal to a child (not a port), the parent cannot attach
     to it at all; meshing it in the flat parent duplicates the child's work.
   - For a child port with a single compact pin (such as `cdac`'s single `top`
     pin), external parent wire resistance `R_parent` is common-mode outside the
     port. Because `wiring.rs` solves each unit independently with `R_parent` in
     series and combines units via harmonic mean (`per_unit`), adding common
     series resistance shrinks relative spread on 1:1 pairs and can
     *artificially create* a failure on ratioed groups: for example, member A (1
     unit at 5 Ω) and member B (2 units at 3 Ω and 15 Ω, harmonic mean 5 Ω) have
     **0%** spread alone, but adding `R_parent = 10 Ω` to every unit moves B's
     harmonic mean to 17.11 Ω against A's 15 Ω, creating a **12.3%** failure
     (past the 10% limit) from a purely external common-mode wire.

4. **Asymmetry with `symmetry` and `drops`:** Ledare's electrical matching
   checks (`equal_coupling_per_unit` and `wiring_drop_match`) already check only
   the block's own groups and never re-check placed children's groups
   ([decisions/signoff.md](../../internal/decisions/signoff.md#the-symmetry-test)).

**Trade-off acknowledged:** Skipping `equal_wiring` on verified tested direct
children means a parent that asymmetrically taps a **multi-pin or long
distributed bar pin** of a tested child (for example, tapping only one corner of
a child's full-width `vdd` pin bar that the child's own test grounded uniformly)
will not be flagged by the parent's `equal_wiring` check. A parent simulation
can reveal the consequences only if the extraction models the connection and the
stimulus and measurements expose them. EM and IR checks cover their own limits
under the declared activities or DC states. None guarantees symmetric feeding.
An explicit requirement on how a parent taps a pin is future interface work.
[Not chosen and deferred](#not-chosen-and-deferred) explains why a boundary-only
re-meshing check was not chosen.

### 3. Remaining performance and memory bottlenecks at `HEAD`

Even after PR #78 and PRs #94–#173, `matching_report` still has structural
scaling bottlenecks that `//ledare/signoff:mim_array_scaling_test` does not
exercise (that test builds a single flat cell with only `UNIT_DEVICES`,
`PROXIMITY`, and `EQUAL_WIRING`):

1. **Five flat shape traversals and duplicate `tree_fingers`:** With all
   optional paths active (`recognised`, `wired`, `measured`),
   `ledare/signoff/matching/cell.rs:315-500` performs:
   - `tree_fingers::of_tree_with_modules` (flat traversal 1 over `tree`),
   - `signoff_cells::passive_units_with_modules` (flat traversal 2: flattens and
     clones every shape into `paths` and `by_path`,
     `ledare/signoff/cells/matched.rs:1717-1737`),
   - `signoff_electromigration::Flat::of_with_modules` (flat traversal 3:
     flattens every shape, path, local net, and `held` pair,
     `ledare/signoff/electromigration/check.rs:389-410`),
   - `inlets_holding_with_modules`, which runs
     `tree_fingers::of_tree_with_modules` a **second time** (flat traversal 4,
     `check.rs:547`),
   - a fifth `tree.flat(0)` pass (`cell.rs:463-499`) collecting all `metal`,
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
     groups), that is `O(matched_fingers × chip_contacts)`.
   - `overlapping`, `covered`, and `unrelated_conductors`
     (`matching_measures.rs:1594-1630`, `2076-2093`) linearly scan every metal
     and under-metal shape per group and per unit, and `unrelated_conductors`
     runs `covered` twice (once on all `foreign` shapes and again partitioned by
     `scope`).
   - `passives::dummies` (`passives.rs:294-318`) runs `O(U²)` linear `facing`
     scans across all units of the same kind.

## Scope

### In scope

- Shared in-memory geometry queries over existing layout and circuit data.
- A matching-owned `matching_evidence.proto` and an additional output of
  `matching_report.rs`. Keep the report schema and its existing consumers.
- `ledare/signoff/matching/report.rs` (hierarchical inheritance, bottom-up
  `Tree` bbox/layer summary with `StaticBvh` over level-1 placements, exact
  non-`H` interference detection, canonical-frame local evaluation with safe
  flat fallbacks, `--child-evidence` baseline reuse with semantically identical
  `--tested` lazy fallback).
- `ledare/signoff/matching/cell.rs` (single-pass `tree_fingers` sharing with
  `inlets_holding`, scoped local-frame reading of an interfered child + non-`H`
  shapes, avoiding redundant `tree.flat(0)` passes).
- `ledare/signoff/matching/matching_measures.rs` and `passives.rs` (lazy
  `StaticBvh` indexing over `metal`, `under`, `diffusion`, `contacts`,
  `fingers`, and passive `units` with index-sorted / deduplicated deterministic
  iteration; add contact-count spread to `same_contact_positions`'s `Parts`).
- `ledare/signoff/matching/wiring.rs` (exclude sibling terminals inside `path`,
  matched via `cell_tree::flat_name(path, "")`, from `others` when `local` is a
  port of `group.module` and `has_pins == false`, while preserving `entering`).
- `ledare/signoff/electromigration/check.rs` (overload accepting precomputed
  fingers in `inlets_holding_with_modules` preserving flat shape indices and
  `dummy` flags) and extracting/exposing `StaticBvh` from
  `ledare/signoff/electromigration/mesh/strip_bvh.rs` for reuse by
  `matching_measures` and `matching_check`.
- `ledare/block_info.bzl`, `ledare/block_info_test.bzl`, and `ledare/ledare.bzl`
  (add a matching-only provider for child evidence and tested identities,
  preserving private report visibility).
- `ledare/signoff/matching/matching_program.py`,
  `ledare/signoff/matching/testdata/*.txtpb`, `ledare/signoff/matching/*tests*`,
  `ledare/signoff/mim_array_scaling_test.rs`,
  `ledare/tests/stick_block_test/turned_checks_test.py`,
  `ledare/tests/known_failure_test/BUILD.bazel`,
  `ledare/tests/stick_block_test/BUILD.bazel`,
  `ledare/tests/script_layout_test/BUILD.bazel`, and
  `ledare/tests/other_repository_test/`.
- Documentation updates in `docs/internal/decisions/signoff.md` and
  `docs/layout.md` (including lines `99–104` on `turned_checks`, lines
  `2920–2948` on placed-child matching and the outdated sweep statement at
  `layout.md:2935-2938`, and the stale sweep note at `signoff.md:5057-5064`).

### Out of scope

- Removing child groups from `MatchingReport.groups` or changing
  `matching_reading.rs` / `ledare/signoff/table/matching.rs` judging, rating, or
  `inner_notes` contracts.
- Extending `<name>_<pdk>_signoff_tree` to run matching tests (matching tests
  keep their own targets and trust model).
- Hierarchical macromodeling of `em_network` for electromigration.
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
  - For every group, `measure` evaluates all requested applicable rules on
    `ReadKey::Top`, and for any failing rule in `own`, calls `measure` again on
    `ReadKey::Child(at)` (caching `(at, rest, members, near)` in `alone_cache`)
    and sets `inner = !alone_rule.passed && !adds(&parts[rule], alone_parts)`.
- **`ledare/signoff/matching/cell.rs`:** `read_with_modules` calls
  `tree_fingers`, `passive_units_with_modules`, `Flat::of_with_modules`,
  `inlets_holding_with_modules` (which calls `tree_fingers` again at
  `electromigration/check.rs:547`), and walks `tree.flat(0)` a fifth time to
  populate `Measured`. Note that device recognition in `fingers::recognised`
  (`ledare/layout/devices/fingers.rs:1130-1201`) and `passive_units`
  (`ledare/signoff/passive_units.rs:441-512`) selects channels, gate poly,
  terminal diffusion, implants, and passive markers **by placement path using
  local shape nets**; flattened geometry enters separately for diffusion runs,
  n-wells, and coverage/contact rules.
- **`ledare/signoff/matching/matching_measures.rs` & `passives.rs`:** `Measured`
  stores flat `Vec`s (`fingers`, `units`, `metal`, `under`, `diffusion`,
  `contacts`) with no spatial index; `contact_places`, `overlapping`, `covered`,
  `unrelated_conductors`, and `passives::dummies` perform linear scans. Four
  geometric rules (`equal_metal_coverage`, `no_mim_above`, `compact_placement`,
  `no_unrelated_conductors`) plus `equal_wiring` return custom `Parts`;
  `same_contact_positions` currently returns only `value` (distance spread) even
  though its verdict also fails on unequal contact counts
  (`matching_measures.rs:1274-1303`).
- **`ledare/signoff/matching/wiring.rs`:** `same_wiring` meshes each shared net
  over the flat cell and sets `node = if has_pins { pins } else { others }`
  where `others` includes every non-member, non-body inlet plus members' own
  other live terminals on that flat net. Inlet device names use
  `cell_tree::flat_name` (`XX1.XX3.M1`, `cell_tree.rs:629-645`).
- **`ledare/block_info.bzl` & `ledare/ledare.bzl`:** Every block and variant
  already declares `<name>_<pdk>_child_baselines`
  (`visibility = cells_visibility`, returning `LedareChildBaselinesInfo`),
  merged for variants by `effective_child_baselines` and already passed into
  `_layout_checks` (`ledare/ledare.bzl:9746`). `_matching_report` has
  `visibility = private` and receives `_tested_cells(info.children, pdk)`.
- **Bazel sweeps (`ledare_sweep`):** Contrary to the outdated note in
  `docs/internal/decisions/signoff.md:5057-5064` (written for the removed
  in-process sweep), Bazel sweeps create actual `ledare_variant` targets for
  modified children (`ledare/ledare.bzl:7885-7903`), install them as effective
  children, run the ordinary `_matching_report` with `_tested_cells`, and
  exclude `inner` rules in `ledare/signoff/reading_tests/counts.rs:189-199`.
  Only direct `matching_program.report` callers that omit `tested` measure all
  placed cells as untested.
- **`ledare/signoff/matching/matching_reading.rs` &
  `ledare/signoff/table/matching.rs`:** Read `MatchingReport.groups`, `rules`,
  `inner`, `waivers`, `crossings`, `members`, `untested`, and `estimated`
  (`held`). They do not read `parts` or `cell_fingerprint`.
- **In-tree blocks and rotated-child docs:** Zero blocks in `//blocks/...` or
  `//ledare/tests/known_failure_test/...` list a parent-owned `equal_wiring`
  shortfall on a placed child. Both `docs/layout.md:99-104` and
  `ledare/tests/stick_block_test/turned_checks_test.py:113-118` explicitly state
  that a 90°-rotated tested child's `gate_direction` detail changes from
  `"every gate along y"` in the child report to `"every gate along x"` in the
  parent report.

## The design

### Rule ownership and dependencies

Give each rule one exhaustive Rust classification, including device-kind
differences such as passive versus MOSFET `end_dummies`. Use it to select the
measurement scope, relevant geometry and net changes, evaluation frame,
comparison parts and conservative fallback. Keep the measurement algorithms with
their rules. Adding a rule must require an explicit classification. There is no
default that silently inherits an unfamiliar rule.

The table below specifies when the optimized evaluator may reuse evidence. If it
cannot exclude a relevant change, measure with the full relevant context. If the
measurement cannot be made faithfully, report the error. Keep this choice
separate from who owns a failing result.

### 1. Rule classification and semantics on verified tested direct children

#### What qualifies as a verified tested direct child placement `H`

A direct (level-1) instance `H` in `tree.cells()[0].instances` pointing to cell
index `at` is a **verified tested direct child** if and only if:

1. `H`'s cell fingerprint `prints[at]` is in `given.tested` (a child placed
   inside a parent-owned subcell such as `UNIT/X1` is not level-1 and stays
   parent-owned as today).
2. When `--child-evidence` baselines are supplied:
   - **Pre-indexing checks (on every passed `--child-evidence`):**
     1. Reject an unknown evidence format, missing cell identity, empty
        fingerprint or wrong PDK. Require an explicit success or error outcome.
        A report is never a valid evidence input.
     2. Match each level-1 placement's cell name and fingerprint against
        effective direct children named by the root index. Placements carry no
        target label. Reject ambiguous matches with differing coverage or
        measurement inputs. Use deterministic target order for equivalent
        matches. Bind evidence to its declared target before reuse. Within a
        target, if two supplied evidence files share the same key and disagree,
        refuse with `ValueError`.
     3. Distinguish unused declared children from stale evidence for placed
        cells: a `--child-evidence` whose `baseline.cell` is not placed as a
        level-1 verified tested instance in `tree` (for example, an unused
        declared child or a child instantiated only inside an untested helper)
        is ignored. Conversely, if a `--child-evidence`'s `baseline.cell`
        matches a level-1 verified tested instance `at` in `tree` with a
        different `cell_fingerprint` and no other `--child-evidence` matches
        `(tree.name(at), prints[at])`, refuse it with `ValueError` as a stale
        baseline rather than silently falling back.
   - **Per-child validation order (error before schema) for a matched
     `(tree.name(at), prints[at])` baseline:**
     1. Validate target, cell, PDK, fingerprint and full provenance as below.
        Refuse stale evidence with `ValueError` even if it carries an error.
     2. Check `!baseline.error.is_empty()` **before** validating complete group
        lists (a child that hit a wiring/recognition error can carry a partial
        `groups` list): surface `baseline.error` in deterministic
        first-instance-name order so a broken child can never silently pass in a
        parent.
     3. Validate that `baseline.groups` matches the exact relative group set
        `(rest_name, module, level, members, unchecked, expected_rules)`
        discovered under `H` in `tree` (including exact relative
        `MatchingGroup.members` consumed by `view/signoff/`, `non_minimum_size`
        presence, `limit`, and `estimate` agreeing with `given.sizes` and
        `given.estimated`, matching `inapplicable` rules, and well-formed,
        non-duplicate `parts` on all multi-part rules). Any mismatch is refused
        loudly rather than silently accepted.
   - **Provenance.** A drawing fingerprint omits schematic and configuration
     inputs. Bind evidence to a versioned digest of the relevant module tree
     (including classes, terminal bindings, dummy status and intents), PDK
     descriptor, measurement configuration including poly resistance, drawn
     identity and the child's own tested coverage. Exclude parent judgment
     overrides. Compute canonical digests bottom-up per definition. Validate
     against the expected inputs for that child, including the separately
     supplied scoped coverage, before inspecting either outcome. Reject missing
     dependencies or mismatches even for direct callers. Exercise unchanged
     geometry with changed source/drain connections, class, configuration and
     descendant coverage.
3. Without supplied evidence, compute the standalone result lazily once per
   distinct cell and coverage context. Use the same recursive measurement
   routine. A failing child rule, including one inherited from a grandchild,
   supplies a failing baseline (`inner = true` unless the parent worsens it).
   The legacy `--tested` list supplies a single flat set for recursive calls. It
   cannot express different tested sets per target. Promise parity only for
   equivalent coverage at each level. Use scoped identity records for
   heterogeneous coverage in both the optimized and reference evaluators.

#### Canonical evaluation frame across nested rotated hierarchies

A verified tested child `H` can itself place a 90°-rotated tested grandchild `G`
and inherit `G`'s rules in `G`'s frame. If a parent `P` later triggered a
re-measurement of `H` in `H`'s frame, orientation-sensitive rules—specifically
`compact_placement` on directionless capacitor plates, which substitutes
`Axis::Y` and groups rows by `y` intervals
(`matching_measures.rs:1875-1905, 1936-1948`), and `non_minimum_size` on
capacitor classes with unequal `min_width_nm` and `min_length_nm`
(`matching_measures.rs:322-340`)—could produce a different number purely from
the frame change and manufacture a false parent regression (e.g., three 5 µm
square plates at `(0,0)`, `(6,6)`, `(0,12)` µm have a 1 µm row gap unrotated and
a 7 µm in-row gap after a 90° turn).

To eliminate cross-level frame drift cleanly—including across untested
intermediate helper cells—every group obeys one recursive invariant matching the
existing one-level ownership rule
([decisions/signoff.md](../../internal/decisions/signoff.md#the-matching-test)):

- **Canonical frame.** For own groups and groups under an unverified direct
  placement, record the current cell (empty path). For a verified direct
  placement, prefix its instance name to the frame path recorded in the child's
  evidence. Resolve this path to the canonical cell `D` and its transform.
  Validate that it is a prefix of the group's placement path and agrees with the
  tested boundaries in the originating targets. Preserve this choice through
  remeasurement. An ancestor's larger tested set cannot change it.
  - If `H` owns a rotated helper `G` and `P` separately declares an identical
    tested `G`, the group inside `P/H/G` still uses `H`'s axes. Test this by
    triggering remeasurement of a staggered capacitor array with and without the
    additional declaration.
  - For `P -> H -> G` (`H` and `G` both tested), `D` is `G` in `G`, `H`, and
    `P`, so all three evaluate `G`'s groups in `G`'s local frame.
  - For `P -> H -> U -> G` (`H` and `G` tested, `U` untested, `G` rotated 90°),
    `H` stops at its unverified direct child `U` (`D = H`), and `P` descends
    into verified `H` and stops at unverified `U` (`D = H`). Both `H` and `P`
    therefore evaluate `G` in **`H`'s local frame**, never comparing `H`'s frame
    against `G`'s frame.
  - For `P -> U -> G` (`U` untested, `G` tested), `P` stops at unverified `U`
    (`D = P`), measuring `U` in full in `P`'s frame as today.
  - When a surroundings rule is re-evaluated at an ancestor above `D`, it is
    evaluated in **`D`'s own local coordinate frame** via
    `T_D.checked_inverse()`.
  - Because `D`'s own `matching_report` ran with `D` as the top cell (identity
    transform), `D`'s baseline is already in `D`'s frame.
  - If `T_D.checked_inverse()` returns `None` or transforming a distant shape
    (such as a far-away `nwell`) overflows `i64` (`geometry.rs:221-249`), use
    wider intermediate arithmetic where possible. A top-frame calculation is
    valid only if equivalent for that rule. Otherwise report an explicit
    measurement error with the placement and rule. A change of axes can change
    the very quantity being compared.

#### Exact per-rule inheritance and trigger table

For every verified tested direct child placement `H`, let `B_H` be the exact
transformed bounding box of all shapes in `H`'s subtree (computed bottom-up per
unique cell definition, without flattening; empty cells have no box). Define the
following interference predicates over **non-`H` geometry** (the top cell's own
shapes plus every other level-1 placement `H' != H` whose transformed box
intersects the query box, found via a 2D `StaticBvh` over level-1 placement
bboxes):

| Predicate | Exact non-`H` trigger condition | Rules gated by it |
| -- | -- | -- |
| *(always false)* | Intrinsic to `H` (canonical frame) | `unit_devices`, `gate_direction`, `proximity`, `current_direction`, `interdigitation`, `non_minimum_size`, `common_centroid`, `equal_second_moments` |
| *(always false)* | Child-scoped wiring | `equal_wiring` |
| `metal_layers(H)` | Set of layers in `METALS` on which any non-`H` shape strictly overlaps `B_H` | `equal_metal_coverage` (only if `metal_layers(H)` intersects the group's applicable `over` layers), `no_mim_above` (only if `"capm" ∈ metal_layers(H)`) |
| `under_or_alias(H)` | Any non-`H` shape on `METALS ∪ UNDER_METALS` strictly overlaps `B_H`, **or** parent net connections alias two distinct ports of `H` to the same parent net while `H`'s baseline has non-zero `no_unrelated_conductors` (failing or non-empty `crossings`) | `no_unrelated_conductors` |
| `nwell_halo(H)` | Any non-`H` `nwell` shape overlaps or touches `B_H` expanded by `WELL_REACH_NM` (`20_000 nm`) | `equal_well_edges`, `same_well` |
| `device_overlap(H)` | Any non-`H` geometry whose `device_bbox` overlaps or touches `B_H` | `compact_placement`, passive `end_dummies` |
| `active_fallback(H)` | Any non-`H` shape on `diff`, `poly`, or diffusion-contact cut layers overlaps or touches `B_H`, **or** parent port aliasing touches a child with MOSFET groups requesting `same_contact_positions` | **Independent full-flat fallback** for MOSFET `equal_diffusion_lengths`, `same_contact_positions`, and MOSFET `end_dummies` |

#### Soundness of every trigger and explicit semantic changes

- **8 intrinsic rules:** Invariant in the group's canonical frame.
  - *Mixed-axis `current_direction` and rectangular-limit `non_minimum_size`:*
    Evaluating in the canonical frame makes both invariant under parent
    rotations rather than letting a 90° placement flip axis-dependent formulas.
  - *`non_minimum_size` and Ledare's estimates:* Inherited `non_minimum_size`
    rules preserve their raw `value`, `limit`, `estimate` name, `passed`, and
    `inner = !passed`, and the parent recomputes `report.estimated[].held`
    across all groups (own + inherited). At test/table time,
    `matching_reading::as_taken` applies the parent's own estimate decline or
    override exactly as today (tests cover stricter, looser, and declined parent
    overrides).
  - *Child-frame `detail` wording (intentional change):* Inherited intrinsic
    rules keep the child's own `detail` text in the canonical frame (consistent
    with [inherited_shortfalls.md](inherited_shortfalls.md)). A 90°-rotated
    tested child's raw `gate_direction` evidence keeps `"every gate along y"`.
    For instance `X1`, the parent emits `"every gate along y (axes of X1)"` in
    `MatchingRule.detail`. Both `docs/layout.md:99-104` and
    `ledare/tests/stick_block_test/turned_checks_test.py:113-118` are updated
    accordingly, adding a companion test on an untested turned cell to verify
    that `tree_fingers` and `matching_measures` still read rotated gates across.
    When the placement swaps axes, label the local axes with the canonical
    instance path in the report. Test the label separately from the value.
  - *Floating-point stability:* Inheriting centroid and second-moment values
    directly from the baseline avoids parent-translation floating-point drift.
- **`equal_metal_coverage` and `no_mim_above`:** Depend exclusively on
  `union_area` of `METALS` shapes strictly overlapping unit rectangles (all
  inside `B_H`). For MIM capacitors, `equal_metal_coverage` only inspects layers
  in `u.over` (e.g. `m5` on GF180MCU), so parent `m3`/`m4` routing over a MIM
  array triggers only `no_unrelated_conductors`, not `equal_metal_coverage` or
  `no_mim_above`.
- **`no_unrelated_conductors`:** Depends on `METALS ∪ UNDER_METALS` shapes
  strictly overlapping unit rectangles and on each member's `own` net set.
  Outside shapes cannot overlap a unit unless they strictly overlap `B_H`.
  Aliasing two ports of `H` to the same parent net can only grow `own` (possibly
  turning a child shortfall into a pass); checking port aliasing in
  `O(|ports(H)|)` when `H`'s baseline has non-zero unrelated coverage keeps
  verdicts exact. For inherited results retain the original display text in its
  source namespace. Each `MatchingCrossing.drawing` in `H`'s baseline is
  prefixed with `H` via `matching_cell::drawing(H, &crossing.drawing)` (`""` ->
  `"H"`, `"sub"` -> `"H/sub"`), and `MatchingGroup.waivers` is still gathered
  from all enclosing cell headers
  (`tree.geometry(holder).allow_unrelated_conductors`, metadata only, zero
  flattening).
- **`equal_well_edges` and `same_well`:** A non-`H` n-well shape can add an
  outline edge within `20_000 nm` of a channel inside `B_H`, cancel an existing
  edge of `H`'s n-well by merging with it, cover a unit of `H`, or transitively
  bridge two of `H`'s n-wells only if at least one non-`H` n-well overlaps or
  touches `B_H` expanded by `20_000 nm`. When `nwell_halo(H)` fires, we include
  *all* `nwell` shapes in `tree` (typically tens of shapes chip-wide) so merged
  outlines and transitive well connectivity are 100% exact.
- **`compact_placement` and passive `end_dummies`:**
  - `compact_placement` checks whether any non-dummy finger or passive unit
    outside the group has its center inside the group's bounding box (`⊆ B_H`).
    No device outside a cell whose device bbox overlaps or touches `B_H` can
    place a center inside `B_H`. Evaluated in the group's canonical frame so
    rotated capacitor arrays never drift across levels.
  - *Passive `end_dummies` (intentional non-healing semantic refinement):* For
    passive `end_dummies` (`passives.rs:294-357`), a non-`H` passive unit
    strictly outside `B_H` can never intercept a neighbor between two units of
    `H` and therefore can **never** worsen `end_dummies`. It could only *heal*
    an already-failing `inner` edge plate of `H` (which would omit the `inner`
    note on the parent's sign-off table at `table/matching.rs:630-653` or mask a
    worsening on another member because the rule compares the total exposed
    count). Because passive `end_dummies` depends only on unit body rectangles
    (no transitive diffusion runs), gating it on `device_overlap(H)` and
    evaluating it in `D`'s canonical frame using **only** `D`'s units plus
    non-`D` passive units whose body overlaps or touches `B_D` catches every
    overlapping sibling while guaranteeing that non-overlapping external
    passives outside `B_D` **never** heal `H`'s exposed edges—even when
    `active_fallback(H)` runs simultaneously for MOSFETs.
- **MOSFET `equal_diffusion_lengths`, `same_contact_positions`, and MOSFET
  `end_dummies`:**
  - `equal_diffusion_lengths` (`SA`/`SB`) and MOSFET `end_dummies` depend on
    transitively joined diffusion runs (`fingers.rs:1197-1221, 1578-1624`), and
    `same_contact_positions` expands a contactless channel-adjacent diffusion to
    its full connected same-net diffusion component
    (`matching_measures.rs:408-435, 1048-1085`), which port aliasing can also
    merge across two touching diffusions of distinct ports. Rather than trying
    to approximate transitive diffusion/contact closure inside a bounded box,
    **`active_fallback(H)` runs an independent full-tree flat fallback** for
    these three MOSFET rules whenever any non-`H` `diff`, `poly`, or
    diffusion-contact cut overlaps/touches `B_H`, or port aliasing occurs on a
    child with MOSFET `same_contact_positions` groups. In real hierarchical
    layouts, parents do not overlap child active layers, so this fallback costs
    nothing in practice while remaining 100% exact when triggered.
  - *Translation invariance of flat `same_contact_positions`:* Today
    `matching_measures.rs:1117, 1132` converts `(spans[0].0 + top)` and
    `(low + high)` to `f64` before subtracting, which loses precision under
    extreme translations (e.g., `2^60 nm`). Computing the difference in the
    existing widened `i128` arithmetic before converting to `f64`
    (`((spans[0].0 + top) - (low + high)).abs() as f64 / 2.0`) is bit-identical
    for all coordinates within `±2^51 nm` and makes all three flat active rules
    strictly D4- and translation-invariant across the full `i64` range.
- **Whole-tree device-recognition validation (intentional scope boundary):**
  Today, `tree_fingers` and `passive_units` recognize devices by placement path
  using local shape nets (`fingers.rs:1130-1201`, `passive_units.rs:441-512`),
  and `matching_report` runs them across the entire tree whenever *any* group is
  checked (and skips them completely when `checked.is_empty()`). That meant an
  unmatched distant sibling missing a schematic finger could fail a parent's
  matching report even though its own matching report was empty. Under this
  proposal, a parent's `matching_report` validates device recognition for cells
  it actually reads (own cell, untested/parent-owned cells, and children
  requiring local/fallback reads). Before skipping recognition of untouched
  siblings, identify which independent checks enforce each mandatory device
  invariant. Test a malformed sibling (missing finger or unrecognized passive)
  with and without a matched group elsewhere. Mandatory sign-off errors must
  remain detectable in both cases. If matching alone happens to catch one,
  establish an explicit owner before removing that coverage. Recognition needed
  solely to measure a particular group stays with that measurement.
- **Bazel sweeps and untested/parent-owned cells:**
  - In Bazel `ledare_sweep`, each swept child variant is a real `ledare_variant`
    target with its own matching evidence and `_matching_report`, and
    `counts.rs:189-199` already excludes `inner` rules. Bazel sweeps therefore
    inherit baselines from their generated child variants just like ordinary
    parent blocks. Compare a sweep point with the same explicitly declared
    variants, including a change to the child's matching intent that leaves the
    drawing identical.
  - Any group in the top cell (`path == ""`), inside a parent-owned/untested
    subcell, or in a direct `matching_program.report` call without any tested
    coverage is measured in full across all requested rules as today.

#### Fixing `wiring.rs` for placed ports on pinless parent nets

For untested/parent-owned subcells (and direct `--tested`-free callers) where
`equal_wiring` still runs on a placed group (`path != ""`), fix the pinless-port
`others` bug in `ledare/signoff/matching/wiring.rs:1412-1479`:

- Pass `path` (specifically the exact flat device prefix
  `let prefix = cell_tree::flat_name(path, "");`, e.g. `"XX1.XX3."`, matching
  `cell_tree.rs:629-645` and `entering.rs:756, 889`) and `is_port: bool`
  (whether `local` is a declared port of `group.module`) into `same_wiring`.
- Keep every non-body inlet in `entering` regardless of placement so nearest-cut
  `shares` allocation and `whole_regions` single-entry contraction
  (`wiring.rs:1445-1478`) remain completely unchanged.
- When `has_pins == false`, `!path.is_empty()`, and `is_port`: exclude an inlet
  from `others` (the ground node set) if `inlet.device.starts_with(&prefix)`
  (covering both sibling non-member devices inside `path` and members' own other
  live terminals inside `path`).
- When `path.is_empty()` (top-level group) or `!is_port` (internal net of
  `group.module`, such as a differential pair's tail node), `others` is
  unchanged.
- When filtering leaves `others` empty (e.g., the child's port is unconnected
  outside `path` in the parent), `node.is_empty()` triggers the existing `alone`
  branch (`"nothing but the members on <net>"`, passing/unmeasured), matching an
  unconnected port rather than shorting internal sibling devices.

#### Error handling and precedence

- `sources(tree)` (`report.rs:1092`) walks cell definitions
  (`0..tree.cells().len()`, not flat) and continues running up front whenever
  any group is checked.
- `untested` verification (`report.rs:357`) runs identically on `tree` and
  `given.tested` / `given.foreign`.
- External-GDS cells (`tree.external(at).is_some()`): `Flat::of_with_modules`
  (`electromigration/check.rs:344-361`) currently refuses a tree containing any
  external-GDS cell whenever `wiring` is requested. When Step 3 omits `Flat` for
  parents whose `equal_wiring` groups are all inherited from verified tested
  children, we explicitly preserve (or scope) external-GDS checking: if any
  unverified group requests `equal_wiring`, `Flat` still runs and refuses
  external cells as today; if every group is inherited from verified tested
  children, `placed()` (`report.rs:278`) already skips external cells and no
  parent wiring network is built.
- Child baseline errors (`!baseline.error.is_empty()`) are checked in
  deterministic first-instance-name order before group-schema validation and
  before rule measurement, matching `report.rs`'s deterministic child error
  precedence.

### 2. Artifacts and CLI contract

#### Physical queries in memory

Construct spatial summaries from the existing cell tree, circuit and layout
rules. Keep transforms, placement traversal, per-layer bounds, spatial queries
and hierarchical net identity in reusable Rust code independent of matching. A
digital sibling with no groups can still supply an interfering well. Matching
owns the choice of relevant layers, device bounds, alias tests, search radii and
invalidation predicates. A 20 µm search does not create a 20 µm placement
restriction.

Defer `physical_interface.binpb` to the hierarchical layout project. Design that
artifact against actual parent needs such as selecting pin access, aligning axes
and constructing supply landings. Matching already reads the geometry and
circuit. Serializing its private pruning data now would require validating a
parallel input hierarchy before those consumers establish what needs to cross
the boundary.

#### Matching evidence and report

Compute each measurement once. Serialize two projections of the same result.
Keep `matching_report.proto` for the report. Define a separate matching-owned
`MatchingEvidence` with a versioned format, target identity, cell name and
fingerprint, PDK and an explicit outcome. On measurement error carry the failure
even if the group list is incomplete. A failed rule with a measurement is a
successful measurement, available for comparison.

For each group record its relative path, module, level, ordered members,
unchecked status and canonical frame. For each rule record its identity,
applicability, value, unit, limit, estimate, raw pass flag, named comparison
parts and relative crossings. Carry `detail` as opaque display text with its
originating namespace path. Never parse it or use it for decisions. Inherited
text retains local net and device names. Prefix its source path on placement and
identify that scope in the report. Freshly measured text uses the measuring
block's names. Track axis frame separately from naming scope. Apply labels once
at report emission in `MatchingRule.detail`, before any judgment suffix. Use the
exhaustive rule classification and device kind to label axis-bearing details
only on axis swaps. For inherited `no_unrelated_conductors`, `compact_placement`
and `equal_wiring` details carrying non-member names, append the originating
namespace path. Leave group-relative names alone. Keep both labels out of the
evidence text. Regenerate waivers, shortfall ownership, estimate judgments and
table ratings locally. This avoids serializing every rule's formatting inputs. A
wording change may invalidate ancestor actions through evidence.

Publish the resulting measurements of the **whole subtree in this assembly** as
the next baseline, including unchanged groups. If the comparator changes the
preamp's coverage, the ADC compares against the comparator's measurement. The
ADC need not read the preamp's evidence directly. This initial design accepts
one record per reported group per ancestor. Measure serialized bytes across
array sizes and hierarchy depths before considering deduplication.

`MatchingRuleEvidence.parts` is a repeated `MatchingPart` with a unique name and
a typed amount (double or int64). A scalar rule uses its value.

- `parts` is populated for the five multi-part geometric rules:
  - `equal_metal_coverage`: one `float_value` per measured metal layer (≤ 7).
  - `no_mim_above`: one `float_value` per member.
  - `no_unrelated_conductors`: one `float_value` per member.
  - `compact_placement`: `("gap", float_value)` and `("others", int_value)`.
  - `same_contact_positions`: `("value", float_value)` (distance spread) and
    `("count", int_value)` (contact-count spread `counted.0`, closing the
    existing blind spot in `matching_measures.rs:1274-1303` where a parent could
    worsen a contact-count mismatch without increasing `value`).
  - During Step 2 (before Step 3 changes `equal_wiring` inheritance),
    `equal_wiring` also records its per-net spreads in `parts` so Step 2
    achieves bit-exact differential parity with `--tested`-only `alone` reads;
    Step 3 can either keep recording them (1–3 floats per group, harmless) or
    omit them once `equal_wiring` is no longer compared across tested children.

#### CLI and compatibility

The matching invocation becomes

```text
matching_report report --pdk=<pdk> --descriptor=<path>
    --cells=<path> --circuit=<path> [--tested=<path> ...]
    [--self-index=<path>] [--tested-index=<path> ...] [--child-evidence=<path> ...]
    [--origins=<path>] [--config=<path>] [--evidence=<path>] --report=<path>
```

Preserve report-only callers. Use plain paths and the build decoder. Accept
legacy libraries or scoped indices, refusing mixed coverage modes. Require
scoped indices with imported evidence. A flat fingerprint set cannot validate
which descendants the producer tested. In scoped mode require one `--self-index`
identifying the root and its effective direct children even when reconstructing
measurements without imported evidence. Resolve its references through the
transitive `--tested-index` files. Reject missing references. Test that adding a
direct edge from `P` to `G` alongside `P -> H -> G` changes the root coverage
digest even though the same descendant files are supplied.

### 3. Bazel build graph wiring

- Keep `_matching_report` private with the report as its default output. Emit
  evidence from that same action. Expose it through a lightweight matching-only
  provider and same-package forwarding target with child-cell visibility. Follow
  effective variant overrides, sweep targets, unfinished library aliases and
  external repositories. Layoutless targets also publish the provider and
  forwarding target with `evidence = None`. Test that in `P -> L -> G` a
  layoutless `L` forwards drawn `G` for transitive membership without promoting
  it to a direct child of `P`.
- Generate a compact tested index per target with target identity, PDK and
  effective child references. Include cell name and fingerprint for drawn
  targets only. Preserve target boundaries even for identical drawings. Pass a
  deduplicated transitive set of index files and only direct children's
  evidence. Resolve scoped coverage from the declared target graph, reject
  conflicting identities and retain the transitive membership check for
  `untested`. Do not decode and hash every descendant library again via
  `--tested`.
- Bypass `LedareChildBaselinesInfo` for matching. Its sign-off dependencies cost
  analysis even when those actions never execute. Test the configured target
  graph as well as action inputs. The matching path must introduce no
  dependencies on child judgment, sign-off pools, extraction, DRC, LVS or EM.
  Parent layout edits reuse child measurements. Editing exception explanations
  leaves measurement actions cached.

### 4. Bottom-up bounding boxes and interference-scoped evaluation

#### Bottom-up `Tree` summary (no flattening)

In memory, in `O(|cells| + |direct_shapes| + |direct_placements|)` time, compute
a `CellSummary` per unique cell index `c` in `tree` (children before parents):

- `bbox: Option<Rect>` — union bounding box of all shapes in `c`'s subtree.
- `layer_boxes: HashMap<String, Rect>` — per-layer bounding box across `c`'s
  subtree (covering `nwell`, `METALS`, `UNDER_METALS`, diffusion contacts, and
  PDK passive unit body/plate layers).
- `device_bbox: Option<Rect>` — conservative bounds of device layers including
  diffusion, poly, resistor bodies and capacitor plates. Use presence of bounds
  for `device_overlap`. Include layout-only MOSFET dummies and passive dummies
  with shorted schematic terminals (`a == b`). Test a dummy-only sibling
  touching the box.
- Checked 64-bit `Transform::checked_rect` arithmetic propagates `Overflow`
  identically to `tree.flat(0)`.

#### Computing non-`H` interference per direct tested child `H`

Build one 2D `StaticBvh` over the level-1 placement bounding boxes (`P` direct
placements) and one 2D `StaticBvh` over the top cell's own direct shapes
(`S_top` shapes in `tree.geometry(0).shapes`). For typical disjoint hierarchical
placements, finding all interfering parent shapes and sibling placements across
all level-1 verified tested children runs in expected
`O((P + S_top) log(P + S_top) + k)` time for `k` reported intersections
(degrading linearly per query only when many placement boxes heavily overlap):

1. Query the top-cell shape BVH with `B_H` and `B_H + 20 µm`.
2. Query the level-1 placement BVH with `B_H + 20 µm` (filtering out `j == i`).
   Disjoint siblings (such as `XSAR`, `XDRV`, `XSH`) are pruned without
   descending into their subtrees. For each intersecting sibling `j`, inspect
   `layer_boxes` (descending into `c_j`'s subcells only where their transformed
   `layer_boxes` intersect the query box) to populate `metal_layers(H)`,
   `under_or_alias(H)`, `nwell_halo(H)`, `device_overlap(H)`, and
   `active_fallback(H)`.
3. Check port aliasing on `H` in `O(|ports(H)|)` by comparing the parent nets
   connected to `H`'s ports on `tree.cells()[0]`'s module instance.

#### Evaluating triggered rules (independent active-fallback and canonical-frame branches)

If a verified tested direct child `H` has **no** triggered rules on any of its
groups:

- Reconstruct each group from `H`'s baseline evidence (prefixing `group.name`,
  `group.members`, and `rule.crossings[].drawing` with `H`, gathering `waivers`
  from enclosing cell headers, setting `inner = !passed` on every failing rule,
  and recomputing `meets`).
- **Zero flattening of `H`, zero `tree_fingers`, zero `passive_units`, zero
  `em_network`.**

When `H` has one or more triggered rules, the **active-fallback branch** and the
**canonical-frame branch** run **independently** (never mutually exclusively, so
a parent transistor placed inside a child's array triggers `active_fallback(H)`,
`device_overlap(H)`, and `under_or_alias(H)` and evaluates every triggered rule
in full):

1. **Active-fallback branch (when `active_fallback(H)` is true):**
   - Measure `H`'s triggered MOSFET active rules (`equal_diffusion_lengths`,
     `same_contact_positions`, and MOSFET `end_dummies`) via full-tree flat
     measurement (preserving exact transitive diffusion-run and same-net
     diffusion-component semantics, with widened `i128` contact-offset
     subtraction for translation invariance). In this branch pass `wired = None`
     and `rules = None` to `read_with_modules`. Test that active interference
     alone triggers neither passive recognition nor a wiring mesh across a
     distant CDAC.
   - Compare each failing triggered rule against `H`'s baseline `parts` via
     `adds()`, setting `inner = !baseline.passed && !adds(...)`.
2. **Canonical-frame branch (for every other triggered surroundings rule on `H`
   — `equal_metal_coverage`, `no_mim_above`, `no_unrelated_conductors`,
   `equal_well_edges`, `same_well`, `compact_placement`, and passive
   `end_dummies` — regardless of whether `active_fallback(H)` is also true):**
   - Resolve each group's recorded frame path under `H` to obtain `D` and its
     placement transform `T_D`.
   - Extract `D`'s own local geometry (`subtree(tree, cell_D)`) **once per
     unique cell index** (cached across repeated placements of the same child
     cell).
   - Compute `T_D.checked_inverse()`. If `checked_inverse()` returns `None`, or
     if transforming any required non-`D` shape overflows `i64`, follow the
     [canonical frame overflow rule](#canonical-evaluation-frame-across-nested-rotated-hierarchies).
     Preserve the passive `end_dummies` candidate restriction even on fallback.
   - Otherwise pull **only** the interfering non-`D` shapes from `tree`
     (excluding only `D`'s placement subtree, so enclosing `H \ D` geometry is
     included alongside non-`H` parent/sibling geometry, and non-`D` devices if
     `device_overlap(H)` is true) into `D`'s local frame via
     `T_D.checked_inverse()`:
     - For area-coverage layers (`METALS`, `UNDER_METALS`, `capm`): clip each
       overlapping non-`D` shape to `B_D` before applying the inverse transform
       (exact because `covered` clips to unit rects inside `B_D`, and prevents
       overflow from chip-wide rails).
     - For `nwell` (when `nwell_halo(H)` is true): transform all `nwell` shapes
       of `tree` with checked 64-bit arithmetic so merged outlines and connected
       components are 100% exact.
     - For `device_overlap(H)`: extract only fingers/passive units from non-`D`
       subtrees whose `device_bbox` intersects `B_D`, keep only external devices
       whose channel/body overlaps or touches `B_D` (so non-overlapping external
       passives outside `B_D` never heal passive `end_dummies`), and transform
       them into `D`'s local frame. Preserve `Finger.dummy` from both
       `Geometry.dummies` and schematic `s == d && g == b`. Exercise both
       sources in the external `compact_placement` test.
     - Net names of all shapes (both `D`'s and non-`D`'s) are resolved through
       the top cell's `Nets` so parent net names and port aliasing work
       identically, and every shape carries its exact top-level `scope`
       (`matching_cell::drawing(&shape.path, &message.scope)`) so
       `MatchingRule.crossings` matches flat drawing paths identically.
   - Measure **only** the triggered surroundings rules on `H`'s applicable
     groups:
     - Per-group bbox pruning is applied **only** to the strictly local
       area-overlap rules (`equal_metal_coverage`, `no_mim_above`, and
       non-aliased `no_unrelated_conductors`).
     - `equal_well_edges`, `same_well`, `compact_placement`, passive
       `end_dummies`, and port-aliased `no_unrelated_conductors` run across all
       applicable groups of `H` without a group-bbox pre-filter (avoiding false
       skips from nearby wells, well bridges, or net aliases).
   - For each triggered rule that fails, compare `here`'s `Parts` against `H`'s
     baseline `MatchingRuleEvidence.parts` (or `[("value", baseline.value)]`
     when `parts` is empty) using `adds()`, setting
     `inner = !baseline.passed && !adds(...)`.
3. **Non-triggered rules on `H`:** Inherited directly from `H`'s baseline
   evidence.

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
   `//ledare/layout/model:bvh_rust`) so `em_network`, `matching_measures`, and
   `matching_check` share the exact same deterministic, D4-symmetric BVH.
2. **Lazy amortized BVH indexes on `Measured`:** Follow the `DrawnLayer` pattern
   in `ledare/signoff/electromigration/measuring.rs:642-682` (amortized lazy
   `OnceLock<StaticBvh<Rect, usize>>` above a small size/query threshold) for:
   - each layer in `Measured.metal` and `Measured.under`,
   - `Measured.diffusion` and `Measured.contacts`,
   - `Measured.fingers` (by `channel` rect) and `Measured.units` (by `body`
     rect).
3. **Bit-exact indexed rule implementations:**
   - `overlapping` / `covered` / `unrelated_conductors`: query the per-layer
     metal/under BVH per unit rect `r` (sorting hit indices in ascending
     original order before `union_area`, accumulating exact `BigUint` per-member
     areas before division). In `unrelated_conductors`, collect each unit's
     overlapping foreign shapes once and partition by `scope` per unit rather
     than re-scanning all `foreign` shapes for every scope.
   - `contact_places`: query the `diffusion` BVH on a 1-nm-expanded channel box
     (sorting hits by original index), query the `contacts` BVH for each
     adjacent diffusion rect, **deduplicate contact hits by original index**
     across adjacent diffusion rects (matching the single linear scan over
     `measured.contacts` in `matching_measures.rs:1066-1072`), and preserve the
     exact zero-direct-contact `connected_diffusion` fallback.
   - `dummies` (MOSFETs): query the `fingers` BVH on the group's diffusion bbox,
     sorting hits by original index.
   - `passives::dummies`: query the `units` BVH (or per-axis sorted bands for
     `facing`), preserving `facing`'s first-nearest tie-break by original index
     and the exact `reach == 0` own-only fallback (`passives.rs:319-334`).
4. **Eliminate duplicate `tree_fingers` and redundant flat passes:**
   - Add an entry point (or `Option<&[em_network::entering::Finger]>` parameter)
     on `inlets_holding_with_modules` in
     `ledare/signoff/electromigration/check.rs:515` so
     `matching_cell::read_with_modules` converts and reuses the `tree_fingers`
     result it already computed at `cell.rs:316`—preserving `Found`'s original
     flat shape indices and `dummy` flags (`tree_fingers.rs:211-214`,
     `check.rs:545-564`)—instead of running `tree_fingers::of_tree_with_modules`
     a second time.
   - When `wiring` is not requested, `Flat::of_with_modules` and
     `inlets_holding_with_modules` do not run at all.

## Steps

These are four milestones. Split each into independently reviewable changes
where useful. First capture the current reports, work counts and timings on the
hierarchical fixtures below. Land the reference evaluator with the new semantics
before enabling pruning. Validate the final result on the downstream ADC probe
when available, recording its revision, configuration, work counts, runtime,
peak memory and any verdict changes against the same input on main.

Each PR leaves `bazel test //...`, `bazel build --config=lint //...`, and
`bazel build //tools/lint:markdown_links` green and records durable decisions in
`docs/internal/decisions/`.

1. **Step 1 — Shared `StaticBvh`, single-pass `tree_fingers`, and indexed
   `Measured` (zero semantic change).**

   - Extract `StaticBvh` to a shared crate and wire `em_network` and
     `matching_measures` to it.
   - Add lazy amortized `StaticBvh` indexes on `Measured` and index
     `overlapping`, `covered`, `unrelated_conductors`, `contact_places`, MOSFET
     `dummies`, and passive `dummies` while preserving bit-exact outputs.
   - Reuse `matching_cell`'s `tree_fingers` result in
     `inlets_holding_with_modules` (preserving flat shape indices and `dummy`
     flags).
   - *Verification:* Zero golden changes; differential parity tests holding
     indexed `Measured` bit-identical to linear reference scans across all rules
     and existing blocks; benchmark `matching_report` on a multi-group MOSFET +
     1,024-unit MIM fixture.
   - *Status (2026-12-17):* done. The crate `static_bvh` holds `StaticBvh` and
     the lazy `LazyRectBvh`, which electromigration's drawn layers and
     `Measured`'s lists share, and `inlets_holding_with_fingers` takes the
     fingers that `matching_cell` already recognised. Tests hold linear, indexed
     and amortized scans to the same results on seeded cells. All 483 reports
     were byte-identical. The benchmark took 0.13 s against 0.14 s at its
     default size, and 2.29 s against 3.66 s at 256 matched pairs and 64,000
     unmatched transistors.

2. **Step 2 — Scoped identities and matching evidence.**

   - Land the matching-only provider, tested indices, provenance validation and
     dual outputs. Check contact-count spread and per-net wiring spreads.
     Exercise nested rotations, distinct coverage, port aliases, unchanged
     geometry with changed intent and three-level worsening. Test display text
     with renamed nets and local device names.
   - Update provider fixtures, cross-repository and variant analysis tests.
     Check existing report goldens before any intentional semantic changes.
   - *Status (2026-12-17):* done. The scoped tested indices
     (`matching_index.proto`, `matching_scope.rs`), their graph's validation and
     coverage digest, `--self-index` and `--tested-index`, and the matching-only
     `<name>_<pdk>_matching_evidence` provider and its forwarding have landed,
     feeding the current check the tested set that `--tested` gave. So has
     producing evidence: `matching_evidence.proto` (`MatchingEvidence`, format
     1, with an explicit outcome, groups with frame, rules with raw verdicts,
     parts, crossings and namespaced detail), `--evidence` beside `--report`,
     both projections of one `Measurement` (report.rs), contact counts and
     per-net wiring spreads among the parts, and the provenance digests of the
     circuit (bottom up by module), descriptor, configuration and coverage
     (evidence.rs); every laid-out target's
     `LedareMatchingEvidenceInfo.evidence` carries its report's evidence. The
     483 reports were unchanged. So has its import: the action passes its
     effective direct children's evidence as `--child-evidence`, of no target
     further down; the program checks each file, binds it to a direct child of
     the scope whose index names its cell, refuses stale provenance against its
     own inputs before the outcome, stops at a failed child, and holds the
     evidence to the groups placed (baselines.rs); a direct placement is
     verified by the scope's direct children alone, so that P -> L -> G leaves G
     tested but no child of P's, two children that draw alike are one only if
     equivalent (`Scope::equivalence`), and a child's measurement that isn't
     given is made again by the same routine with the child's own coverage
     (`--tested`: the flat set), once per cell and coverage. All 483 reports and
     their evidence were unchanged, and the 128 that read children's evidence
     were the same made again (decisions/signoff.md, "A parent compares a placed
     block's groups with the block's own matching evidence, ...").
   - *Verification:* Differential parity tests asserting identical
     `MatchingReport`s between imported and reconstructed evidence under
     equivalent coverage across passing, inner, parent-worsened, multi-level
     (`test_one_level_down`), errored-child (including partial group lists),
     unfinished-alias, layoutless-child, variant-override, and
     cross-repository-alias cases; Bazel analysis tests verifying
     `_matching_report` takes no child simulation or sign-off pool inputs.

3. **Step 3 — `equal_wiring` hierarchy semantics and pinless-port `others`
   fix.**

   - In `report.rs`, inherit `equal_wiring` from the verified tested direct
     child baseline (`--child-evidence` or `--tested` lazy standalone baseline),
     and omit `em_network` (`Flat` + `inlets`) construction whenever no
     unverified group asks for `equal_wiring`.
   - In `wiring.rs`, when `has_pins == false`, `!path.is_empty()`, and `local`
     is a port of `group.module`, exclude inlets whose device starts with
     `cell_tree::flat_name(path, "")` from `others` (ground) while keeping them
     in `entering`, returning `alone` if no external terminals remain.
   - Record the updated decisions in `docs/internal/decisions/signoff.md`
     (including correcting the stale sweep note at `5057-5064`) and
     `docs/layout.md` (including `2935-2938`).
   - *Verification:* Regression tests for (a) a parent hiding a child's `top`
     port internally with a filler capacitor (`CS`) and second group
     (`C0+C1+CD`) inside the child (both tested and untested cases, plus an
     unconnected port returning `alone`, plus verifying `shares` /
     `whole_regions` preservation), (b) a parent placing a tested analog child
     sharing `vss`/`avdd` with a large digital sibling verifying zero
     `em_network` builds when `--child-evidence` is supplied, (c) Bazel sweep
     variant inheritance consistency with `counts.rs`, and (d) existing
     `//blocks/...` and `//framework_tests/...` passing with zero exception
     changes.
   - *Status (2026-12-17):* done. Part 1 measures a placed port's same wiring on
     a pinless net to the terminals outside its block (`wiring.rs`'s `Placed`).
     Part 2 inherits the same wiring of every group under a verified direct
     child from that child's measurement, given or made again: value, verdict,
     parts and detail, `inner = !passed`, its `namespace` the instance path
     prefixed to the child's, which the report alone labels, `(names of X1)`,
     once (`reuse::shown`). The parent builds `Flat` and inlets only where an
     own or unverified group asks for the rule. Which rules are inherited is
     `reuse.rs`'s exhaustive match on `MatchGroup.Geometry` (`Reuse::Inherited`
     for `EQUAL_WIRING` alone), and `baselines::Group` now keeps each child rule
     whole (`MeasuredRule`), so step 4 changes the classification and adds the
     triggers rather than the plumbing. Evidence keeps per-net wiring spreads
     among the parts. Of the 483 reports, 31 changed, each in a verified child's
     same wiring alone (the child's own value and words, labelled); no verdict,
     owner, level met, error or exceptions file changed. The DAC comparator's
     program, given its children's evidence, took 0.011 s and 16 MB against
     0.057 s and 28 MB before (optimized builds). Tests: the reference evaluator
     inherits the same wiring independently and the 200 seeded parents now
     include untested wired siblings; a hidden CDAC-like port, tested and
     untested, with a filler, a second group and a parent resistor 1 mm away
     (the block's 66.8 % shortfall inherited; measured in the parent, 3.68 %
     past the common wire); a tested pair beside a 40-transistor digital sibling
     on `vss`, placed once and ten times, building no network given evidence;
     three levels, each turned, renaming `s` to `hs` and `ps`; sweep points
     inheriting their own child variants and counted as counts.rs counts; a cell
     drawn elsewhere refused only where the parent meshes; work counts
     (`ReportStats::networks`) throughout.

4. **Step 4 — Intrinsic-rule inheritance and interference-scoped canonical-frame
   evaluation.**

   - Use the in-memory bottom-up `CellSummary` bounds to build the level-1
     placement `StaticBvh` and perform exact non-`H` interference detection
     (including port aliasing and `active_fallback`).
   - Inherit all 8 intrinsic rules and all non-triggered surroundings rules from
     each verified tested direct child's baseline; run the active-fallback
     branch (for MOSFET active rules, using widened `i128` contact-offset
     subtraction at `matching_measures.rs:1117, 1132`) and the canonical-frame
     branch (for all other triggered surroundings rules, including passive
     `end_dummies` with external candidates restricted to `B_D`, in the recorded
     child frame, with the canonical frame overflow rule) independently.
   - Update `ledare/tests/stick_block_test/turned_checks_test.py`,
     `docs/layout.md:99-104` and `2920-2948`, and
     `docs/internal/decisions/signoff.md`.
   - Add a hierarchical parent scaling test to
     `ledare/signoff/mim_array_scaling_test.rs`: a parent with zero own groups
     placing the 1,024-unit MIM array (adding `NO_UNRELATED_CONDUCTORS` to its
     group, tested via `--child-evidence`), a 2,000-transistor digital sibling,
     and a matched-MOSFET analog sibling sharing `vss`—tested both untouched and
     with a parent `m2` wire crossing the MIM array (distinct from GF180MCU's
     `m4` bottom plate)—verifying parent shortfall detection, deterministic work
     counters (zero `em_network` builds, zero standalone baseline `alone` reads
     in both cases, zero reads of untouched digital/analog siblings, zero
     canonical geometry reads when untouched and one—only the crossed MIM
     array—when crossed), `< 256 MiB` peak RSS, and a reported wall-time
     benchmark (avoiding flaky wall-time assertions under concurrent CI runs).
   - *Status (2026-12-17):* done. The in-memory bounds, the top's trees, the
     trigger facts and the queries around a placement have landed as the crate
     `matching_surroundings`. So has the reference evaluator, the report's only
     evaluation until the next part: reuse.rs's `Reuse` classifies each rule by
     device kind (`Inherited`, the eight intrinsic rules and the same wiring;
     `Framed`, the six surroundings rules and a passive group's end dummies;
     `Flat`, a transistor group's diffusion lengths, contact positions and end
     dummies). Every `Framed` and `Flat` rule of every verified placement is
     measured again with all of the parent's geometry, without the trigger
     facts: `Framed` along the group's recorded frame (`GroupResult.frame`, the
     instance path before the child's evidence's frame), of the parent's flat
     reading moved exactly into the frame's coordinates and restricted to the
     frame's devices and what meets its box (matching_cell's frame.rs, `framed`;
     report.rs's `Framings`); `Flat` in the top's frame, with the contact offset
     widened. Labels `(axes of X1)` mark axis-bearing details of turned frames
     (`reuse::axes_of`). A frame past 64 bits is a named report error. Of the
     483 reports, 4 changed: `turned_checks`' gate direction on both PDKs, now
     `every gate along y (axes of XM)`, and the DAC comparator's two CDACs' end
     dummies, 16 to 17 short plates, the CDAC's own count, as the other array
     beyond each box no longer heals one; no verdict, owner, level met, error or
     exceptions file changed; 53 evidence files changed by frames, namespaces
     and those counts (decisions/signoff.md, "A placed block's group is measured
     along the axes of the cell whose own test measured it, ..."). Tests
     (report_frames_tests.rs, frame_tests.rs, reuse_tests.rs): every rule of a
     block placed alone, under all eight turns and mirrors, equal to its own
     measurement to the bit; `P -> H -> G` and `P -> H -> U -> G` with staggered
     plates; rectangular-limit plates turned; passive end dummies unhealed
     beyond the box; a contact that worsens an already failing count. The seeded
     reference in report_tests.rs inherits the intrinsic rules independently and
     holds passive end dummies to the frame's box, but its parents place no
     block turned and ask for no end dummies. The interference-scoped evaluation
     has landed too (scoped.rs; decisions/signoff.md, "A parent measures a rule
     of a placed block's group again only where its surroundings reach it,
     ..."): `reuse::Reach` names what can change each rule, the trigger facts
     reopen it for each placement and the metal over each group's own array its
     metal rules; a reopened rule along a frame is measured on `frame::framed`
     of the frame's cell read by itself once per cell, moved where the parent
     places it, with the conductors at its box, the devices of the cells there,
     each read by itself without its placements, and every n-well's facts; a
     transistor group's active rules on the parent read whole; the whole reading
     as a fallback where a cell can't be read by itself. The report recognises
     the devices of the cells that it reads, the sign-off those of the rest. The
     reference evaluator is `reference_measurement`. Of the 490 reports, 2
     changed, the DAC comparator's, by one inherited rule's words labelled by
     whose names they are; 56 evidence files changed by the namespaces of rules
     now inherited; no verdict, owner or error changed. Tests (scoped_tests.rs):
     150 seeded parents under every turn and mirror held to the reference's
     semantics, parts, crossings, errors and owners included; a wire over one
     group of two; joined ports; an n-well at the reach; a device in an array
     and beyond it; abutting diffusion; a malformed block unread, read and
     beside a group of the parent's own; `ReportStats` (whole readings, frames,
     cells read by themselves, placements, untouched, active fallbacks). Two
     tests were added on 2026-12-22: an active fallback alone recognises no
     passives and meshes no wiring, and the staggered array, below an untested
     helper or placed by a holder that doesn't declare it, is measured again
     along the holder's axes, whether or not the parent declares the array. The
     report's named error for a frame past 64 bits is left untested, as no
     layout comes near.

### Measurements on the implementation stack

The repeated-placement test places 1, 10 and 100 copies of a matched pair. With
child evidence available, the parent visited every placement and reported every
group. It built no wiring networks and reconstructed no child baselines. With no
crossing it read no frames. Crossing one copy reopened only that copy's metal
coverage and unrelated conductor checks. All six cases agreed with the full
evaluator. With ten groups carried through four levels, the evidence grew from
21,967 to 23,777 bytes per file as the paths grew longer.

For a separate downstream GF180MCU SAR ADC probe, the original parent report
passed the CDAC's wiring at 7.29% spread. Common resistance in the parent hid a
shortfall. Inheriting the CDAC's own 11.63% measurement exposed the ninth failed
rule. All nine belong to the child.

On macOS arm64, the probe's matching action took 0.228 s and peaked at 327 MiB
with child evidence available (three runs, median wall time and maximum RSS,
revision `68addaa73`). The original action took 3.27 s and 591 MiB
(`9a6be6104`). The intermediate wiring-only implementation used less memory (250
MiB). These measurements exclude the separate actions that build indices and
child evidence. The CDAC's own report still took 2.83 s and 460 MiB. The 256 MiB
regression limit applies to the synthetic hierarchical MIM test.

The optimized hierarchical MIM benchmark places a 1,024-unit array alongside a
digital block and matched transistor pairs. The parent took 0.10 s and 124.7 MiB
with the wire clear, then 0.17 s and 229.2 MiB with the wire crossing the array.
Only the crossed array needed a frame read. Neither case rebuilt a wiring
network, read the whole parent or repeated a child measurement. The test checks
work counts and peak memory, leaving elapsed time as a diagnostic.

## Verification

**Keep a reference evaluator in the test suite.** Use the new ownership,
endpoints, canonical frames and passive dummy semantics. Reconstruct child
measurements from their cells and evaluate every applicable surroundings rule
with all relevant geometry and connections for every placement. Share the
measurement functions, but bypass spatial pruning, interference predicates and
reuse of surroundings results. Compare semantic fields exactly, including parts,
crossings, errors and shortfall ownership. Test presentation separately. A
child-local `clk_in` in inherited text and a freshly measured `sys_clk` can
refer to the same net. Require correct scope labels and structured identities in
each path. The old flat report is a reference only where semantics are
unchanged.

**Exercise repeated placements.** Place one verified amplifier 1, 10 and 100
times, well separated, with no parent groups. Produce one child evidence file
per unique target. With that evidence supplied, require zero parent wiring
network builds, zero child baseline reconstructions and zero detailed
recognition passes over untouched placements. Count placement visits and output
groups to distinguish unavoidable reporting work from remeasurement. Route one
unrelated metal line over the gates of a single copy, clear of the others. Only
that copy should need surroundings remeasurement. Check the responsible path and
compare against the reference evaluator. Use deterministic work counts as
regression gates and record time and memory separately.

- **Unit & differential tests:**
  - `bazel test //ledare/signoff/matching/... //ledare/signoff/table/... //ledare/signoff/reading_tests/...`
  - Explicit regression tests for every trigger predicate (`metal_layers`,
    `under_or_alias` including port aliasing, `nwell_halo` including well merge
    and 20 µm boundary, `device_overlap` including passive `end_dummies`,
    `active_fallback` including transitive diffusion continuation and
    port-aliased diffusion components, `same_contact_positions` contact-count
    worsening, and `equal_wiring` pinless-port `others` exclusion via
    `flat_name`).
  - Simultaneous combined-trigger regression: parent transistor placed inside a
    rotated child's array triggering `active_fallback`, `device_overlap`, and
    `under_or_alias` together, plus an unrelated passive outside `B_H` verifying
    passive `end_dummies` stays non-healing even during active fallback.
  - Multi-level rotated hierarchy regressions: three-level (`P -> H -> G`) and
    four-level across an untested intermediate (`P -> H -> U -> G`, `G` rotated
    90°) covering staggered capacitor `compact_placement` and rectangular-limit
    `non_minimum_size`, plus `checked_inverse` / distant-well `i64` overflow
    handling (equivalent result or named error, including a rotated array whose
    compactness changes in the top frame) and large-translation (`~2^60 nm`)
    active-fallback invariance on `same_contact_positions`.
  - Baseline validation tests: unused declared child ignored, stale
    `--child-evidence` for a placed cell refused, report supplied as evidence
    refused, mismatched `MatchingGroup.members` refused, and errored child with
    partial group list surfaced before schema validation. Change poly resistance
    after a child error and verify that the stale input is rejected before its
    error can be propagated.
  - Parent estimate tests (`as_taken`) with stricter, looser, and declined
    `estimated_matched_sizes` overrides on inherited `non_minimum_size` rules.
  - Exact parity between full-cell and interference-scoped evaluation under all
    8 D4 placement transforms for all 9 surroundings-sensitive rules (within the
    explicit non-healing `end_dummies` and canonical-frame contracts).
  - Exact parity between `--child-evidence` and `--tested`-only fallback under
    equivalent inputs.
- **Scaling gate:** `bazel test //ledare/signoff:mim_array_scaling_test`
  (covering both the flat 1,024-unit array and the new hierarchical parent
  case).
- **Full repo gates:** `bazel test //...`, `bazel build --config=lint //...`,
  and `bazel build //tools/lint:markdown_links`.

## What it changes of the decisions

Updates three entries in
[docs/internal/decisions/signoff.md](../../internal/decisions/signoff.md) (and
the matching and `turned_checks` sections in
[docs/layout.md](../../layout.md#checks)):

- ***"A placed block's groups are measured in the parent, and a shortfall is the
  block's only where the block's own test checks the cell placed"***:
  - Revises the rule for **verified tested direct children** (whose cell
    fingerprint matches the tested index or legacy `--tested`): the 8 intrinsic
    rules and `equal_wiring` are inherited directly from the child's own
    measurement (via `--child-evidence` on the matching-only provider, with a
    lazy standalone fallback when only `--tested` is passed); only
    surroundings-sensitive rules triggered by external geometry or net aliasing
    are re-measured, in the group's canonical frame (with an independent flat
    fallback branch for MOSFET active interference and the canonical frame
    overflow rule), and compared against the child's recorded `parts`.
  - Records the intentional scope boundaries: child-frame `detail` wording on
    rotated tested children, non-healing of `end_dummies` by non-overlapping
    siblings outside `B_H`, and per-cell recognition validation (untouched
    siblings may be skipped once independent coverage is established).
  - Retains full flat measurement of all rules for the block's own groups and
    untested/parent-owned subcells, and updates the stale sweep description to
    match Bazel `ledare_sweep`'s child-variant behavior.
- ***"A matched group from moderate up asks for the same wiring, ..."***:
  - Documents that `equal_wiring` is checked on the block's own groups and
    untested/parent-owned subcells' groups (matching `symmetry` and `drops`),
    and that for a placed group on a pinless parent net whose shared net is a
    port of its module, `others` excludes inlets under
    `cell_tree::flat_name(path, "")` while keeping them in `entering`.
- ***"A layout's matched groups are measured by a check per block and PDK, from
  the drawn cell"***:
  - Records `MatchingEvidence.cell_fingerprint`, `MatchingRuleEvidence.parts`
    (including `same_contact_positions`'s contact-count spread), lazy
    `StaticBvh` indexing on `Measured`, and single-pass `tree_fingers` reuse.

## Not chosen and deferred

- **Child reports as the parent protocol.** This would expose presentation
  fields to the measurement algorithm. Separate outputs let the schema enforce
  the boundary. Keep shared facts consistent by deriving both from one result.

- **One evidence file for all checks.** This would make matching depend on
  unrelated work. Other checks can introduce their own evidence when needed.

- **Dropping child groups from a parent's `MatchingReport` altogether.**
  Rejected: `ledare/signoff/table/matching.rs` needs `inner` rules to emit
  `inner_notes` and keep the parent's Matching / Matching guidance lines rated
  `Not OK` / `Not followed` over inherited child shortfalls (matching the rating
  rule in [inherited_shortfalls.md](inherited_shortfalls.md)), `view/signoff/`
  uses `MatchingGroup.members` to place child groups, and `matching_reading.rs`
  needs the group present to tell users *"list it in X1, not here"* rather than
  *"no such group"*. Inheriting from `--child-evidence` preserves all of that at
  near-zero runtime cost.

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
  hollow child array (`compact_placement`), or overlap active layers
  (`active_fallback`). Bbox-pruned interference checks keep all of these checked
  at zero cost when no non-child shape approaches the child.

- **Bounded-box approximation for transitive diffusion/contact overlap.**
  Rejected: `SA`/`SB`, MOSFET `end_dummies`, and contactless
  `same_contact_positions` depend on transitively joined diffusion runs and
  same-net components that can extend outside `B_H`. Falling back conservatively
  to full flat measurement on `active_fallback(H)` is simple, exact, and never
  triggered by ordinary hierarchical routing.

- **Healing a tested child's `end_dummies` via non-overlapping sibling passives
  outside `B_H`.** Rejected: a sibling strictly outside `B_H` can never cause a
  parent-owned `end_dummies` failure; leaving `end_dummies` inherited as `inner`
  keeps the parent's table consistent with the child's own test and avoids
  cross-child passive scans.

- **Macromodeling `em_network` for hierarchical `equal_wiring`.** Deferred (and
  unnecessary for `matching_report` once verified tested children inherit
  `equal_wiring`; hierarchical macromodeling remains tracked in
  [scalable_signoff_mesh.md](scalable_signoff_mesh.md) for chip-scale
  electromigration).
