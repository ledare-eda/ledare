<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: mismatch budgets by device group

Status: proposed on 2026-12-08, with its [steps](#steps); nothing is built.

A downstream SAR ADC project asked for a way to attribute Monte Carlo mismatch
spread to groups of devices or placed children: on its charge pump
(`skew_step_3sigma`, 40 samples, with a 0.830 mV schematic 3-sigma point
estimate, 1.023 mV schematic 95% bound, and 1.671 mV post-layout 95% bound
against a 0.4 mV limit), whether the variance sits in the feet (`MFP`, `MFN`),
the first gates (four transistors across two pairs), or the body capacitors
(`C1`, `C2`); and on its parent comparator (`mismatch` with 12 samples over 8
codes, plus separate 8-sample tests `at_rate_short` and `mismatch_fast`), how
much of `residual_offset_sigma` comes from the charge pump (`XC`) versus the
first stage (`XA`). Today, answering that question requires unpacking Bazel's
binary `SessionRequest` files outside the build, zeroing
`alterparam ledare_mm_<n>` lines by hand, and running ngspice directly — leaving
the budget outside every build output and unrepeatable after a sizing change.

The request proposed an argument on `monte_carlo(...)` in a spec file:
`monte_carlo(bench().aligned, samples = 40, only = ["MFP", "MFN"])`, or its
complement. This proposal accepts the capability and declines putting it in a
qualifying spec. Instead it pairs two pieces:

1. **Selective mismatch masking in the simulation compiler**
   (`ledare.sim.Condition.mismatch_mask`), which deals mismatch only to selected
   instance/device paths — or intentionally deals zero draws on the same
   mismatch model set for a matched baseline — while keeping each active
   device's exact seed-by-seed draw, stress read-back, and extracted card
   validation intact.
2. **A `manual`, `testonly` Bazel diagnostic macro (`ledare_mismatch_budget`)**
   in `@ledare//ledare/mismatch_budget:mismatch_budget.bzl` that decomposes a
   named Monte Carlo expectation of an existing block into explicit device or
   child groups — in isolated (`only`), leave-one-out (`without`), or `both`
   modes — and emits deterministic `.binpb` / `.txtpb` reports and `.txt` tables
   as build outputs, outside `bazel test //...` and outside `pool_gate`.

## Why not in a qualifying spec

A block's `.spec` states what its use requires of the real part
([concepts.md](../concepts.md#blocks)). Restricting `monte_carlo(...)` inside a
spec runs into four concrete problems:

1. **Whole-test filtering breaks multi-expectation tests.** On the downstream
   comparator, a single `mismatch` test measures
   `runs := monte_carlo(bench().cancelled, samples = 12)` and checks
   `sigma(runs.offset)`, `sigma(runs.raw_offset)`, `mean(runs.loop_gain)`, and
   `mean(runs.body_low)` together. Masking mismatch down to the charge pump
   (`XC`) leaves the first stage (`XA`) matched: `raw_offset` has no spread and
   `loop_gain` is omitted by the extractor when iteration spread stays below 30
   µV. A mismatch breakdown must target **one expectation's scalar figure** (the
   expression inside `sigma(...)`), rather than re-evaluating the test's whole
   `expect` list.
2. **Qualification refuses insufficient spread.** While `statistics::sigma`
   computes a zero estimate, qualification rejects samples that do not spread
   during recording of the judged statistic
   ([simulations.md](../simulations.md#populations),
   [decisions/specs.md](../internal/decisions/specs.md#monte-carlo-statistics)).
   In a mismatch budget, a group whose contribution is `0` is a valid — and
   welcome — result.
3. **Solver cost in `bazel test //...` and sweeps.** Every group repeats the
   full population across the test's conditions, before and after layout. Paying
   that cost on every qualification run and every sweep variant for a sizing
   diagnostic slows the build without testing a real circuit.
4. **Contract versus exploration.** Changing which device groups an engineer is
   investigating should not edit the block's `.spec`, alter its verification
   target, or force dummy parameter variants in `ledare_sweep` (a breakdown
   guides sizing *before* choosing which parameters to sweep).

Putting the authored configuration in a `manual`, `testonly` Bazel macro (like
`ledare_sweep`, [sweeps.md](../sweeps.md#quick-start)) lets a team run it from
`scratch/` during exploration or check the `ledare_mismatch_budget(...)`
declaration into the block's `BUILD.bazel` so the budget stays versioned and
reproducible, with its report and table produced as build outputs on demand
([decisions.md](../internal/decisions.md#specs-and-simulation), *"A check's
reports are build outputs"*).

## The model

### Targeting one expectation

A mismatch budget names a `block`, a `pdk`, a `test` of the block's spec, and an
expectation `label` in that test. The chosen expectation must read a single
`sigma(...)` over a `monte_carlo(...)` measure (with an optional positive
constant outer factor such as `3 * sigma(...)`, preserved for display, and zero
other population measures). Non-population scalar measures referenced by the
inner expression (e.g. `sigma(runs.offset - reference.offset)`) or by the
expectation's limit are planned once per condition as nominal dependencies. If
the expectation uses `each(...)` or `every(...)` (or a future `worst(...)`), the
breakdown reports each key as its own sub-row.

Because Ledare hashes each unit's normal from `(seed, unit_id)` directly and
`Draw::value` combines only that device's units
([mismatch.rs](../../ledare/toolbox/ngspice/compile/mismatch.rs)), turning off
mismatch on unselected devices leaves every selected device with bit-for-bit
identical normal deviates at seed `k` as in the full Monte Carlo. Partial runs
therefore pair seed for seed with the block's full run.

### Zero-draw baseline (`y_0`) in the same simulation path

In `only` and `both` modes (and whenever a `without` arm excludes every eligible
varying device), the budget needs a zero-mismatch baseline `y_0` per condition.
Running `y_0` at `sample = 0, mismatch = false` would take the `ordinary` model
set, skip `per_instance` cloning, and bypass the mismatch model copy — so small
numerical differences between the ordinary and mismatch paths could contaminate
the superposition residual `r(k)`.

Instead, `y_0` runs as an explicit **zero-draw** invocation on the **same
mismatch model set** using `MismatchMask { none: true }`, keeping the exact same
mismatch model copy, `per_instance` subcircuit topology, `par` unit-count
parameters, stress read-back, and measurement configuration (executing however
many adaptive stages that measurement invocation needs):

- **Seed-invariant measurements (the common case):** Because Ledare exposes
  `condition().sample` to bench expressions
  ([scope.rs:830](../../ledare/spec/runner/scope.rs)) and evaluates fixtures and
  measurement parameters at each sample's condition
  ([plan.rs:329](../../ledare/spec/runner/plan.rs)), while the target spec
  `sigma(...)` expression itself stays in the ordinary spec's test-condition
  scope (binding non-population names once at the test condition,
  [evaluation.rs:829](../../ledare/spec/runner/evaluation.rs)), `budget-plan`
  checks whether the bench's built testbench and evaluated measurement
  parameters are invariant across seeds `1..=N`. When they are seed-invariant,
  `budget-plan` plans **one** `ZeroDraw` invocation per condition (`sample = 1`,
  `mismatch = true`, `session_seeds = [1]`, `MismatchMask { none: true }`),
  broadcasts `y_0` across `k = 1..=N`, and normalizes any `without`-all arm to
  that single invocation (`sigma_without_g = 0`, `d_g(k) = y_full(k) - y_0`).
- **Seed-dependent measurements:** When a bench's fixture or measurement
  parameters vary with `condition().sample`, `budget-plan` does **not**
  broadcast seed 1's baseline. Instead it plans paired `ZeroDraw` invocations at
  every seed `k = 1..=N` (`sample = k`, `mismatch = true`,
  `session_seeds = [k]`, `MismatchMask { none: true }`) producing `y_0(k)`,
  computes mismatch perturbations `dy_full(k) = y_full(k) - y_0(k)` and
  `dy_g(k) = y_g(k) - y_0(k)`, checks `r(k) = dy_full(k) - sum_g dy_g(k)`,
  attributes variance shares and RSS comparisons using `sigma(dy_g)` and
  `sigma(dy_full)` (while keeping raw `sigma(y_full)` for comparison with the
  spec), and evaluates any `without`-all arm as `y_without_all(k) = y_0(k)`
  (whose raw spread is `sigma(y_0)`, not forced to `0`).

### Two modes: `only` and `without`

Both isolated and leave-one-out masking are first-class, because they answer
different physical questions:

- **`only` (isolated):** only devices in group `g` receive mismatch; every other
  device receives no dealt draw (`mm_* = 0`). Measures how much spread group `g`
  generates by itself (`dy_g(k) = y_g(k) - y_0(k)`). Together with the zero-draw
  baseline `y_0(k)`, a disjoint covering partition of all eligible varying
  devices in the testbench checks finite-sample linear superposition seed by
  seed:

  ```text
  r(k) = dy_full(k) - sum_g dy_g(k)
  ```

- **`without` (leave-one-out / complement):** every eligible varying device
  *except* group `g` receives mismatch. This is physically necessary for
  **closed-loop or nonlinear** blocks. On the downstream comparator, the first
  stage (`XA`) has 24–29 mV of raw offset that drives the charge pump's body
  capacitors down hundreds of millivolts during cancellation. Running
  `only = ["XC"]` evaluates the pump near zero offset (`vbp ≈ vbn ≈ vdd`, at a
  different first-stage time gain and overlap). Running `without = ["XC"]` keeps
  `XA`'s full excursion active and measures both:

  - **spread without `g`** (`sigma_without_g`): the spread under the
    intervention of matching group `g` perfectly (note that on finite samples or
    under anti-correlated nonlinear cancellation, `sigma_without_g` can exceed
    `sigma_full`), and
  - **marginal effect** `d_g(k) = y_full(k) - y_without_g(k)`: what `g` adds at
    the full mismatched operating point.

  If a `without` group covers **every** eligible varying device in the
  testbench, it is valid (not refused): it represents the fully matched
  intervention, shares the `none = true` baseline (`y_0` for seed-invariant
  measurements with `sigma_without_g = 0`, or paired `y_0(k)` for seed-dependent
  measurements), and evaluates `d_g(k) = y_full(k) - y_0(k)`.

- **`both`:** runs both `only` and `without` for every group. Where a group's
  isolated mismatch spread `sigma(dy_g)` and marginal `sigma(d_g)` diverge, the
  report directly surfaces nonlinear or operating-point coupling.

### Groups, fixture placements, and defaults

Each group maps a name to a non-empty list of block-relative instance or device
paths (`/`-separated, case-sensitive, matching `circuit.proto`), such as
`"MFP"`, `"XC"`, or `"XC/MFP"`:

- A path naming a **placed child instance** (`"XC"`) selects every eligible
  varying device in its subtree.
- A path naming a **leaf device** (`"MFP"`, `"XC/MFP"`) selects all of its
  fingers or units.
- Overlapping groups are allowed when exploring non-disjoint hypotheses;
  additivity metrics (`r(k)` and shares) are computed only when the `only` arms
  partition all eligible varying devices in the testbench disjointly.

**Actual testbench placement resolution (DUT versus fixture drivers).** Because
a fixture can place `driver(dut())` copies of the DUT module beneath a non-DUT
fixture element (such as `"DRV"`, while the block under test is `"DUT"`,
[testbench.rs](../../ledare/spec/runner/testbench.rs)), module identity alone
cannot separate DUT devices from fixture devices. Budget planning resolves
placement paths against the built testbench for each condition, distinguishing
top-level `element::Kind::Dut` placements from non-DUT placements (such as
`element::Kind::Driver`):

- User-authored block-relative path `p` expands to `"{dut_elem}/{p}"` for each
  `Dut` element in the fixture.
- All eligible varying device paths in the built testbench partition into
  `dut_varying` (under `Dut` elements) and `fixture_varying` (under non-DUT
  elements).
- Additivity (`r(k)`) is defined if and only if the `only` arms form a disjoint
  cover of `dut_varying U fixture_varying`.

**Automatic complement (`rest = True`) and reserved names.**

- The group names `"rest"` and `"fixture"` are reserved and refused as
  user-supplied keys in `groups`.
- In `only` and `both` modes with `rest = True` (the default):
  - if `dut_varying \ union(explicit_groups)` is non-empty, an automatic
    `"rest"` arm is added for those remaining DUT paths;
  - if `fixture_varying` is non-empty, an automatic `"fixture"` arm is added for
    those non-DUT fixture paths so driver mismatch is never conflated with DUT
    nonlinearity.
- With `rest = False`, no automatic `"rest"` or `"fixture"` arms are added; if
  any eligible varying device in `dut_varying U fixture_varying` is left
  uncovered, additivity and shares are omitted and the report notes the
  uncovered device count.

**No blind leaf fanout.** `groups` defaults to `None` (using Ledare's
`inherit_attrs` carrier pattern so omitted `groups` is `None` while explicit
`groups = {}` is refused):

- If `groups` is `None` and the block places child instances (like `comparator`
  placing `XS`, `XA`, `XL`, `XC`), `groups` defaults to one group per placed
  child instance (plus `"top"` if the parent module itself has eligible varying
  top-level devices; if a placed child is itself named `"top"`, planning fails
  and asks for explicit `groups`).
- If `groups` is `None` on a flat leaf block with no child instances (like
  `charge_pump`, ~50 devices and 40 samples), planning **refuses** and lists the
  block's eligible varying devices (grouped by declared `symmetric` / `match`
  intents where present) rather than silently launching ~2,000 transient
  simulations.

## Compiler and simulation semantics

### Two distinct cell sets: pool cells versus eligible varying cells

Extraction and mismatch dealing use two closely related but distinct cell sets
([block_under_test.rs](../../ledare/spec/dut/block_under_test.rs),
[places.rs](../../ledare/spec/dut/places/places.rs),
[netlister.rs](../../ledare/toolbox/ngspice/compile/netlister.rs)):

- **Extraction pool cells (`pool_cells`):**
  `facts.mismatch_cells U {all loaded mismatch estimate cells, including declined estimates}`.
  Extraction builds `Unit` assignments and passive pools over `pool_cells`.
- **Eligible varying cells (`varying_cells`):**
  `facts.mismatch_cells U {active, non-declined loaded mismatch estimate cells}`.
  The deck compiler deals random draws only for devices whose cell is in
  `varying_cells`.

Passive pool split checks operate on `pool_cells` (matching extraction exactly),
while non-empty group validation, coverage, `rest`, and `without`-all detection
operate on `varying_cells` (the devices that actually draw mismatch).

### Proto: `ledare.sim.MismatchMask`

Add an optional mask field to `Condition` in
[compile.proto](../../ledare/sim/compile/compile.proto):

```protobuf
message Condition {
  // ... fields 1..12 unchanged ...
  // Optional device/instance filter for a Monte Carlo mismatch sample.
  // Unset means every eligible varying device in the testbench receives
  // mismatch. Refused unless `mismatch` is true and `sample > 0`.
  MismatchMask mismatch_mask = 13;
}

message MismatchMask {
  oneof kind {
    // Only devices at or under these canonical testbench paths vary.
    PathList only = 1;
    // Every eligible varying device except those at or under these paths
    // varies.
    PathList without = 2;
    // Intentional zero-draw run on the mismatch model set: deals no mismatch
    // parameters while keeping mismatch_models, per-instance cloning, `par`,
    // and stress read-back identical to masked runs. Must be true when set.
    bool none = 3;
  }
}

message PathList {
  // Canonical testbench-rooted instance or device paths ("DUT/XC",
  // "DUT/MFP"), strictly sorted, deduplicated, with no empty/redundant paths
  // and no leading, trailing, or repeated '/'. Must be non-empty.
  repeated string paths = 1;
}
```

Putting testbench-rooted paths in `compile.proto` keeps `ledare/sim/compile`
free of any dependency on `//ledare/spec`.

### Compiler boundary contract (enforced in Step 1)

Every compiler caller (not only the budget planner) is held to one strict
contract in `adapt.rs`, `deck.rs`, and `netlister.rs`:

1. **Preconditions:** `mismatch_mask` is refused if `!condition.mismatch` or
   `condition.sample == 0`.
2. **Well-formed `oneof`:** `MismatchMask` with unset `kind`, `none = false`, or
   an empty `only.paths` / `without.paths` is refused.
3. **Canonical path syntax:** Every path in `only.paths` or `without.paths` must
   be non-empty, have no leading/trailing `'/'` or empty segment (`"//"`), be
   strictly sorted with no duplicates, and have no entry shadowed by an ancestor
   prefix already listed.
4. **Existence check against the full schematic tree:** Walk the testbench's
   actual instance and device paths. For schematic modules, walk `Body::Netlist`
   directly; for extracted modules (`Body::Cards`), extracted `Units` record
   only devices in `pool_cells` (`places.rs:735`), so a real nominal-only leaf
   (such as a diode or non-varying cell) or a nominal-only child has no `Unit`
   records. Therefore, whenever an extracted module carries
   `Annotated.schematic` (as every real Ledare extracted block does,
   `block_under_test.rs:633`), the compiler validates **instance and device path
   existence** against `Annotated.schematic` rooted at that placement's
   testbench prefix, and uses `Units` (filtered by `varying_cells`) strictly to
   determine which devices can receive mismatch draws. Refuse any path in `only`
   or `without` that matches no existing instance or device path (preventing a
   typo in `only` from silently turning into zero draws, or a typo in `without`
   from silently leaving every draw enabled). Under this rule, a group naming
   both a varying device and a real nominal-only device passes identically
   before and after extraction.
5. **Selection emptiness:**
   - `none = true` is an explicit zero-draw run and succeeds with 0 draws.
   - `only` that selects zero eligible varying devices (`varying_cells`) is
     refused (use `none = true` for intentional zero-draw).
   - `without` that excludes all eligible varying devices is **allowed** and
     produces a zero-draw deck (matching `none = true`).
6. **Whole-pool enforcement for extracted passives (and reduced raw contract
   without `Annotated.schematic`):** Factor the pure passive pool grouping
   (`PoolKey`: kind, cell, flat nets, whole-nm `(w, l)` via
   `net_names::walk_schematic_with_paths`) from
   [places.rs](../../ledare/spec/dut/places/places.rs) into a shared crate under
   `//ledare/circuit` (no dependency on `//ledare/spec`) taking
   `(package: &Package, pool_cells: &HashSet<&str>)`. Both `places::units` and
   the compiler call it:
   - Whenever `mismatch_mask` is `only` or `without` on an extracted module
     (`Body::Cards`) whose `Annotated.schematic` is present, `netlister.rs`
     computes the module's multi-device passive pools over `pool_cells` and
     **refuses** any mask that splits a multi-device pool (selects some members
     and excludes others), naming the pool's devices.
   - **Reduced contract for synthetic inputs without `Annotated.schematic`:** If
     a direct compiler caller supplies `Body::Cards` + `Units` without
     `Annotated.schematic`, the compiler has no full schematic tree under that
     placement: path existence can only be checked against `Units` (nominal-only
     devices without unit records cannot be distinguished from typos) and
     passive pool splits cannot be detected. All real Ledare extracted blocks
     carry `Annotated.schematic`, so the full contract always applies through
     the budget interface.
   - Single-device pools (such as `charge_pump`'s `C1` on `vbp`/`vss` and `C2`
     on `vbn`/`vss`) are unaffected and work cleanly both before and after
     layout.

### Netlister, `par`, provenance, and stress read-back

In [netlister.rs](../../ledare/toolbox/ngspice/compile/netlister.rs), `Mismatch`
carries `mask: Option<MismatchMask>` with
`is_selected(&self, full_device: &str) -> bool` (exact match or prefix followed
by `'/'` for `only`/`without`, `false` for `none`, `true` for `None`).

When `!self.is_selected(full_device)`:

1. **Extracted card and cell validation stays unconditional.** In
   `Mismatch::deal` (`netlister.rs:272-303`), every extracted card's `Unit`
   lookup, cell match, and varying/declined table check runs regardless of
   selection. Only `Dealer::deal` and `mm_<param>` emission are skipped when
   masked out; a masked-out varying device never triggers the
   `"which the PDK doesn't list as varying"` refusal.
2. **Preserve `par` unit-count metadata.** For masked-out passive devices,
   `Mismatch::params` skips `Dealer::deal` and omits `mm_<param>` (so
   [mismatch_models.py](../../ledare/toolbox/ngspice/models/mismatch_models.py)
   defaults `mm_<param>` to `0`), while **still emitting `par=<n>`** as
   geometric unit-count metadata so the subcircuit card matches unmasked runs in
   everything except the zeroed mismatch draw.
3. **Placement-aware provenance.** `Dealer::estimates` and `Dealer::added`
   record only cells actually dealt for selected devices. Because the existing
   `Mismatch::note_declined` (`netlister.rs:157`) walks modules by module name
   without placement paths, replace or extend it under a mask with a
   placement-aware walk (or record declined estimates during emission where
   `full_device` is already in hand) so declined cells are attributed only when
   a selected placement carries them.
4. **`per_instance` cloning and stress read-back.** Keeping `per_instance`
   cloning unchanged preserves `stress_scale` keys and `origins` identically to
   full Monte Carlo. Under `gf180mcuD` stress read-back (`ledare_sign = -1` in
   `deck.rs:1324`), excluded devices have zero mismatch in both `+1` and `-1`
   passes and active devices negate symmetrically, so `readback.rs` verifies
   both selected and excluded stressed MOSFETs identically.

### Session merging and solver cache reuse

Bazel's solver cache (`//ledare/sim/sessions:solve` under path mapping) hits
only when the **final `SessionRequest` bytes** are identical under the **same
solver action inputs** (model set, solver binary, and solver inputs,
[decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel)).
Exact caching behavior follows from
[deck.rs:255](../../ledare/toolbox/ngspice/compile/deck.rs),
[batch.rs:725](../../ledare/toolbox/ngspice/compile/batch.rs), and
[merge/lib.rs:129](../../ledare/toolbox/ngspice/merge/lib.rs):

- **Non-shareable analyses (`Tran`, `Dc`, `Noise`):** `deck::shares` returns
  `false` (`shared == 0`, no `preparation_merge` key). Each Monte Carlo seed
  chunk is its own standalone `SessionRequest`. Therefore, under the same solver
  action inputs:
  - the budget's unmasked full baseline produces byte-identical final
    `SessionRequest`s to the block's spec pool;
  - editing an explicit group B leaves every **other unchanged explicit group
    A** (and `"fixture"`, if present) with byte-identical final
    `SessionRequest`s — while the automatic `"rest"` group changes only when the
    union of **eligible varying DUT devices** (`dut_varying`) across explicit
    groups changes (for example, adding a nominal-only path to an explicit group
    leaves `"rest"`'s final `SessionRequest`s unchanged);
  - different syntactic masks that lower to the same effective deck (such as
    `without` covering all varying devices vs `none = true` on the same
    `session_seeds`) deduplicate by `deck::request_digest`.
- **Shareable analyses (`Op`, `Ac`):** `deck::shares` returns `true` and
  `batch.rs` merges all fresh members in a stage sharing a
  `preparation_merge::key` (which hashes the shared `.subckt` prefix, seed
  seams, and `.spiceinit`). Distinct effective masks have distinct `.subckt`
  `mm_*` bindings and therefore **never merge into the same session** — so
  editing explicit group B leaves unchanged explicit group A's final
  `SessionRequest`s byte-identical (again with `"rest"` changing only when the
  union of eligible varying DUT devices changes). The budget's full baseline
  reuses the block's spec pool session only when the merged member set (and thus
  the final `SessionRequest`) is identical; when the spec pool merged additional
  unrelated OP/AC tests into the same session, the budget's full baseline solves
  its own smaller session rather than pulling unrelated tests into the budget
  pool.
- **Seed chunking under `samples` override (`adapt.rs:246`):** Default chunking
  (`pdk_session_seeds`) always populates every seed in the containing
  `Simulation.monte_carlo_session` chunk (e.g. seeds `1..8` and `9..16` on
  SKY130 even for `samples = 12`). Thus an overridden `samples` smaller than the
  spec's still produces identical per-chunk seed lists for all covered chunks on
  non-shareable analyses.

## Runner integration, invocation identity, and statistics

### Typed invocation identity and dependencies

In the ordinary spec runner, `DeclaredResults::for_call`
([figures.rs:111](../../ledare/spec/runner/figures.rs)) parses exactly four
segments `<test>/<index>/<measure>/<sample>`, and `evaluation::ids`
([evaluation.rs:102](../../ledare/spec/runner/evaluation.rs)) reconstructs
zero-based ordinals from the spec's authored `population.samples`. Reusing those
IDs across budget arms would collide.

Instead, `budget-plan` writes a typed `BudgetPlan` manifest
(`budget_manifest.binpb`, defined in `ledare/mismatch_budget/`) alongside
`Preparation`, mapping each typed invocation key
`(condition_index, measure_name, arm, seed)` — where `arm` is one of `Full`,
`ZeroDraw`, `Only(group_index)`, `Without(group_index)`, or `NominalDependency`
— to a unique opaque call ID (e.g.
`budget/<cond_idx>/<arm_tag>/<measure>/<seed_ordinal>`). Because measurement
types treat `Request.id` / `PreparedInvocation.id` as opaque strings, this
identity survives arbitrary multi-stage `advance`, `gather`, and `extract`
rounds. `budget-report` resolves each call's declared result schema through
`BudgetPlan`'s measure name rather than `for_call`'s 4-segment parser, leaving
ordinary spec checks untouched.

**Dependencies.** `budget-plan` walks the AST of both the target expectation's
value expression and its limit expression:

- The single `monte_carlo(...)` measure read inside `sigma(...)` is expanded for
  `Full`, `ZeroDraw` (whenever `mode` is `"only"` or `"both"`, or any `without`
  arm covers all eligible varying devices), and each masked arm.
- Every non-population scalar measure referenced by the inner expression, outer
  factor, or limit is planned once per condition as a `NominalDependency` arm.
- Expectations referencing zero or more than one `sigma(...)` call, or
  referencing a second population measure (`monte_carlo` or `gradients`), are
  refused.

### Failure boundary, adaptive round isolation, and `each` / `every`

- **Solver action failure boundary:** As in ordinary spec pools and
  `ledare_sweep`, a failing Bazel solver action in `//ledare/sim/sessions:solve`
  ([solver/main.rs:85](../../ledare/toolbox/ngspice/solver/main.rs) — e.g., an
  ngspice crash, simulation abort, timeout, or solver-level stress read-back
  failure) exits non-zero before producing results and fails the Bazel build at
  the solver action. Per-arm error isolation applies to failures that occur
  **after** solver actions succeed.
- **Per-call error propagation across adaptive rounds (`advance` and
  `gather`):** In ordinary spec pools, `rounds::advances`
  ([rounds.rs:254](../../ledare/spec/runner/rounds.rs)) aborts the action if
  `stage_results` fails for any invocation, and `rounds::gather`
  ([rounds.rs:384](../../ledare/spec/runner/rounds.rs)) fails the round on any
  measurement `Outcome::Error` or stage-budget exhaustion. A budget pool passes
  a companion `BudgetErrors` file (`budget_errors_<stage>.binpb`, mapping failed
  `invocation_id -> error`) through `budget-gather`, `budget-advance`, and
  `budget-report` (leaving ordinary `Preparation` bytes and ordinary spec pools'
  fail-fast behavior untouched):
  - in **`budget-gather`**, when a measurement type returns `Outcome::Error`,
    returns no outcome, or exhausts `max_stages`, the runner records
    `id -> error` in `BudgetErrors`, marks that invocation `complete = true`
    with no further stage simulations, and continues gathering all healthy
    invocations;
  - in **`budget-advance`**, invocations already recorded in `BudgetErrors` are
    skipped; when `stage_results` fails for an active invocation, preserve
    Ledare's existing `Unread::Data` versus `Unread::Io` boundary
    ([rounds.rs:539](../../ledare/spec/runner/rounds.rs)): record
    `Err(Unread::Data(why))` (missing plot/vector or runner-level read-back
    failure) as `id -> why` in `BudgetErrors` and omit that invocation from the
    next `Requests` while advancing healthy invocations, and **propagate
    `Err(Unread::Io(why))` as an action failure** so Bazel never caches a
    diagnostic report caused by a transient worker I/O failure;
  - in **`budget-extract` / `budget-report`**, invocations already in
    `BudgetErrors` are not sent to extractors, `extractions` keeps the same
    `Unread::Data` (per-call error) vs `Unread::Io` (action failure) split, and
    `BudgetErrors` merges with extractor refusals (`Extracted::refusal`, such as
    `offset_cancellation.py` failing an iteration sanity check after reading
    `offset`) and scalar evaluation errors.
- **No silent seed dropping:** Dropping a failed seed in one arm would break
  seed-for-seed pairing and bias `sigma` and `r(k)`. Any terminal per-call error
  from `BudgetErrors`, extraction refusal, or missing/non-finite scalar figure
  marks that `(condition, key, arm)` row as `ERROR` with the exact failing
  seed(s) and error message, and marks any derived metric depending on that arm
  (`r(k)`, `d_g(k)`, shares) as `ERROR` while still reporting every healthy arm
  and condition in the table.
- **Multi-key pairing (`each` / `every`):** Every healthy arm at a condition
  must produce the **exact same key set**, and all values for a given key across
  seeds and arms must convert to one normative unit via Ledare's
  `statistics::samples` / `quantity::value_in`
  ([statistics.rs:96](../../ledare/spec/statistics.rs)). Key mismatches or
  incompatible units mark that condition/key as `ERROR` naming the arm, seed,
  and key.

### Statistical definitions and report fields

The budget evaluator reuses `evaluation.rs`'s inner scalar evaluator and
`statistics::samples` / `statistics::sigma` (`ddof = 1` sample standard
deviation, normative unit conversion, valid range `2 <= N <= MOST_SAMPLES`),
without calling qualification's `recording::spread` refusal so constant
zero-spread series report `sigma = 0`.

| Field | Definition | Edge cases and notes |
| -- | -- | -- |
| Full estimate | Raw `sigma(y_full)` (and `c * sigma(y_full)` if expectation is `c * sigma(...)`), plus `sigma(dy_full)` when `y_0(k)` varies with seed | Raw `sigma(y_full)` ties directly to the spec (e.g. `0.830 mV` schematic 3-sigma on `charge_pump`); `sigma(dy_full)` equals `sigma(y_full)` for seed-invariant measurements and isolates mismatch spread when `y_0(k)` varies with seed |
| Full 95% bound & limit | One-sided 95% bound on raw `sigma(y_full)` toward the expectation's actual limit via `limits::measure` (`at_most`, `at_least`, `between`, `within`, `within_relative`), plus judged key marker for `every(...)` | Uses `recording.rs`'s exact bound direction; when `samples` is overridden, explicitly labeled **diagnostic** (`N=<override>` vs `spec N=<spec>`) rather than a qualification verdict |
| Zero-draw baseline | `y_0` (or paired `y_0(k)` for seed-dependent benches) from `MismatchMask { none: true }` (when `only`/`both` or `without`-all runs) | Same model set, topology, and adaptive measurement path as masked arms |
| Isolated mismatch spread (`only`) | `sigma(dy_g)` (and `c * sigma(dy_g)` where `dy_g(k) = y_g(k) - y_0(k)`), plus mean shift `mean(dy_g)` (and raw `sigma(y_g)` when `y_0(k)` varies with seed) | Equals raw `sigma(y_g)` whenever `y_0` is seed-invariant; subtracting `y_0(k)` ensures zero mismatch gives `sigma(dy_g) = 0` even on seed-dependent benches; mean shift surfaces 2nd-order rectification |
| Isolated share (`only`, disjoint cover) | `sigma(dy_g)^2 / sum_j(sigma(dy_j)^2)` | Normalized to 100% over mismatch spreads; unset / `—` if `sum_j(sigma(dy_j)^2) == 0`. Never divides by `sigma(dy_full)^2` because finite-sample cross-covariances on small `N` (8–12) make `sum(sigma(dy_g)^2)` differ from `sigma(dy_full)^2` even in linear circuits |
| Linear projection share (`only`, disjoint cover) | `cov(dy_g, dy_full) / var(dy_full)` (sample covariance/variance with `N - 1`) | Unset / `—` if `var(dy_full) == 0`. Can be negative or >100% on finite samples; sums to `1 - cov(r, dy_full) / var(dy_full)`, so a sum near 100% can coexist with a large `r` and must always be read beside the additivity residual |
| Additivity residual (`only`, disjoint cover) | `max_k abs(r(k))` and `rms(r)` for `r(k) = dy_full(k) - sum_g dy_g(k)`, plus `sqrt(sum_g(sigma(dy_g)^2))` compared against `sigma(dy_full)` | Finite-sample superposition check (up to solver/numerical tolerance); comparing `sqrt(sum_g(sigma(dy_g)^2))` to `sigma(dy_full)` separates finite-sample cross-terms from nonlinearity |
| Spread without `g` (`without`) | Raw `sigma(y_without_g)` (and `c * sigma(y_without_g)`) | Spread under the intervention with `g` matched (can exceed `sigma(y_full)` on finite samples or under anti-correlated cancellation); `0` when `g` covers all varying devices on a seed-invariant measurement (`sigma(y_0)` if seed-dependent) |
| Marginal effect (`without`) | `sigma(d_g)` and `rms(d_g)` for `d_g(k) = y_full(k) - y_without_g(k)` | Group `g`'s effect at the full mismatched operating point |
| Provenance | `schematic` vs `extracted`, sample count `N` (and spec `N` if overridden), per-arm applied `ChosenMismatch` estimates/added cells, and block-level explicit declines/overrides (retained in header as in `report.rs:322`) | Notes when `block` leaves `monte_carlo` unsimulated in CI |

The report proto (`ledare.mismatch_budget.MismatchBudgetReport`) lives in
`ledare/mismatch_budget/mismatch_budget.proto` and is emitted as `.binpb` and
`.txtpb` build outputs alongside a deterministic `.txt` table.

## Bazel interface and worked examples

Load from `@ledare//ledare/mismatch_budget:mismatch_budget.bzl`:

```python
load("@ledare//ledare/mismatch_budget:mismatch_budget.bzl", "ledare_mismatch_budget")
```

### Constructibility across packages, repositories, `child_forms`, and `pool_gate`

1. **Defined in `//ledare:ledare.bzl`, re-exported from
   `//ledare/mismatch_budget:mismatch_budget.bzl`:** In Bazel symbolic macros, a
   derived companion label
   (`block.same_package_label(block.name + "_block_under_test_files")`) is
   visibility-checked from the package that **defines** the symbolic macro, not
   the calling package
   ([symbolic_block_macros.md](done/symbolic_block_macros.md)). Private
   companions created by `ledare_block` and `ledare_variant` (including
   `<name>_library_block_under_test_files`,
   [ledare.bzl:4966-4971](../../ledare/ledare.bzl)) are visible to `//ledare`,
   which defines those macros — just as `ledare_sweep` is defined in
   `//ledare:ledare.bzl` and re-exported from `//ledare/sweep:sweep.bzl`
   ([sweep.bzl](../../ledare/sweep/sweep.bzl)). Defining the
   `ledare_mismatch_budget` symbolic macro (and its `inherit_attrs` carrier) in
   `//ledare:ledare.bzl` and re-exporting it from
   `@ledare//ledare/mismatch_budget:mismatch_budget.bzl` gives it visibility to
   private companion targets of both `//visibility:private` blocks and
   authorized `_library` targets across packages and downstream repositories.
2. **Pre-built `BlockUnderTest` via `LedareBlockUnderTestFilesInfo`:** Rather
   than referencing package-private `circuit`, `layout`, `extraction`, or `lvs`
   targets, `ledare_mismatch_budget` reads
   `LedareBlockUnderTestFilesInfo.schematic[pdk]` or `.extracted[pdk]` from
   `<block>_block_under_test_files`
   ([block_info.bzl](../../ledare/block_info.bzl)). This handles layoutless
   variants carrying `child_forms` transparently (their spliced `BlockUnderTest`
   is already in `.schematic[pdk]`) and executes zero simulations or runner
   plans of `block`'s own spec pool. Bench, spec, descriptors, and measurement
   types come from `block[LedareBlockInfo].spec_data`
   ([runner.bzl](../../ledare/spec/runner/runner.bzl)).
3. **Loading-time schedule (`simulation_stages`) and `layout`:** Because Bazel
   macros declare round targets at loading time before providers are read,
   `ledare_mismatch_budget` follows `ledare_sweep`'s exact loading-time
   contract:
   - `simulation_stages` defaults to `None` (via a private `inherit_attrs`
     carrier macro, matching `_variant_child_forms` in
     [ledare.bzl:6470-6485](../../ledare/ledare.bzl)), meaning `DEFAULT_STAGES`
     (1), and is checked against `block[LedareBlockInfo].simulations.stages` at
     analysis time (`simulation.bzl:924`) with an error telling the caller the
     exact `simulation_stages = N` to pass if it differs. Explicit `<= 0` is
     refused.
   - `layout` defaults to `True`, declaring both `<name>_schematic*` and
     `<name>_extracted*` targets; `<name>_extracted*` verifies at analysis time
     that `block_under_test_files.has_layout` and `pdk` is in `.extracted`
     (failing with a message suggesting `layout = False` if the block has no
     layout). Pass `layout = False` for layoutless blocks (including layoutless
     variants with `child_forms`) or schematic-only budgets.
4. **No umbrella `<name>` target:** The macro exposes explicit
   `<name>_schematic` and (when `layout = True`) `<name>_extracted` targets — no
   umbrella `<name>` target. Declaring `layout = True` is therefore free until
   you explicitly build `<name>_extracted`, avoiding accidental 2x simulation
   cost or post-layout failures while iterating on the schematic.
5. **Authorized `_library` targets and `unsimulated`:** Passing an unfinished
   `name_library` target is allowed (diagnosing a failing unfinished block is a
   primary use case, and every budget target is `testonly = True` and `manual`).
   Blocks without a spec (`!info.spec`) are refused at analysis time. If a block
   declares `unsimulated = {"monte_carlo": "..."}`, the budget diagnostic does
   not pass `--unsimulated=monte_carlo` and still runs the requested standalone
   budget on demand, noting in the report that the block's spec checks leave
   `monte_carlo` unsimulated.
6. **Excluded from `pool_gate` by rule kind:** `pool_gate` queries
   `kind("^(spec|symmetry|electromigration|channel)_simulations rule$", ...)`
   including `manual` targets, and `unlisted.bzl` forbids `no-pool-gate` outside
   `//ledare/tests/` ([gate/lib.rs:65](../../ledare/spec/gate/lib.rs),
   [gate/unlisted.bzl:18](../../ledare/spec/gate/unlisted.bzl)). The budget pool
   therefore uses its own rule kinds (`_mismatch_budget_round` and
   `mismatch_budget_simulations`), sharing `_pool_targets` and the round runner
   implementation in [simulation.bzl](../../ledare/spec/simulation.bzl) while
   remaining outside `pool_gate`'s qualification query by construction.

### Condition filtering (`where`)

`where` (`string_dict`, default `{}`) narrows the spec test's **already-resolved
test conditions** (`conditions::resolve`,
[conditions.rs:257](../../ledare/spec/runner/conditions.rs), after PDK supply
capping and deduplication, and **before** any measurement instance's `at(...)`
override in `conditions::overridden`, `conditions.rs:429`):

- **Built-in keys:**
  - `"corner"`: corner string matching `Condition.corner` (e.g. `"tt"`, `"ff"`);
  - `"passive_corner"`: passive corner string matching
    `Condition.passive_corner` (e.g. `"tt"`, `"hl"`);
  - `"temperature"`: Ledare quantity string of dimension `degC` (e.g.
    `"27 degC"`, `"-20 degC"`), compared numerically in `degC`;
  - `"supply"`: dimensionless scale string (`"1.0"`, `"1.1"`, or `"1.0 1"`),
    compared against the capped `Condition.supply_scale`.
- **Swept axis keys:** any block-specific axis swept by the test (e.g. `"g2"`,
  `"common_mode"`, `"iin"`), parsed as a Ledare quantity string
  (`"<number> <unit>"`, matching `.spec`'s `q(...)` syntax) and compared in the
  axis's canonical unit via `quantity::value_in`.
- Unknown keys, dimension/unit mismatches, unparseable quantities, or a filter
  matching zero resolved test conditions are refused during planning.

### Macro attributes and generated targets

Optional attributes where omitted (`None`) differs from an empty or zero value
(`groups`, `samples`, `simulation_stages`) use a private `inherit_attrs` carrier
macro ([ledare.bzl:6470-6485](../../ledare/ledare.bzl)), so `samples = 0`,
`simulation_stages = 0`, and `groups = {}` are all refused explicitly.

| Attribute | Type | Default | Meaning |
| -- | -- | -- | -- |
| `name` | string | required | Base target name (used as prefix for `<name>_schematic*` and `<name>_extracted*`) |
| `block` | label (`LedareBlockInfo`) | required | Target block, variant, or authorized `_library` target |
| `pdk` | string | required | PDK name (must be supported by `block`) |
| `test` | string | required | Spec test name (without `test_` prefix) |
| `label` | string | required | Expectation label within `test` |
| `groups` | `string_list_dict` (via carrier) | `None` | Group name -> block-relative device/child paths; `None` defaults to placed children (refused on flat blocks); `{}` is refused |
| `rest` | bool | `True` | In `only` / `both` modes, add `"rest"` for remaining varying DUT devices (and `"fixture"` if the fixture has varying drivers) |
| `mode` | string | `"only"` | `"only"`, `"without"`, or `"both"` |
| `layout` | bool | `True` | Also declare `<name>_extracted*` targets; set `False` for layoutless blocks (including `child_forms` variants) or schematic-only budgets |
| `samples` | int (via carrier) | `None` | Optional sample count override (`2 <= samples <= MOST_SAMPLES`); `None` inherits the spec test's `samples`; `<= 0` is refused |
| `where` | `string_dict` | `{}` | Optional exact axis filter over the test's already-resolved conditions (e.g. `{"corner": "tt", "g2": "1 1", "common_mode": "0.9375 1"}`); refused if any axis is unknown or zero conditions match |
| `simulation_stages` | int (via carrier) | `None` | Stage count matching `block`'s `simulation_stages`; `None` means `1` (`DEFAULT_STAGES`); checked at analysis time |

Every generated target is `testonly = True` and tagged `["manual"]`:

- `<name>_schematic_simulations`: `mismatch_budget_simulations` pool (and its
  stage rounds) running full, zero-draw, nominal dependencies, and masked arms
  on `LedareBlockUnderTestFilesInfo.schematic[pdk]`.
- `<name>_schematic_report`: `.binpb` and `.txtpb` `MismatchBudgetReport`.
- `<name>_schematic`: `.txt` rendered budget table (default output, plus report
  files in output groups).
- `<name>_extracted_simulations`, `<name>_extracted_report`, `<name>_extracted`
  (when `layout = True`, on `LedareBlockUnderTestFilesInfo.extracted[pdk]`).

### Example 1: leaf block (`charge_pump`, `mode = "only"`)

```python
ledare_mismatch_budget(
    name = "skew_budget",
    block = "//blocks/comparator/charge_pump:charge_pump_library",
    pdk = "gf180mcuD",
    test = "mismatch",
    label = "skew_step_3sigma",
    mode = "only",
    groups = {
        "feet": ["MFP", "MFN"],
        "first_gates": ["MNSP", "MNSN", "MPSP", "MPSN"],
        "caps": ["C1", "C2"],
    },
    # rest = True (default) adds "rest" for the remaining varying devices.
)
```

Build `:skew_budget_schematic` for the pre-layout budget (`0.830 mV` 3-sigma
point estimate, `1.023 mV` 95% bound) and `:skew_budget_extracted` for the
post-layout budget (`1.671 mV` 95% bound). Comparing both tables — and switching
to `mode = "both"` if the additivity residual grows after layout — shows how
each group's spread and interaction shifted from schematic to extracted.

### Example 2: hierarchical closed-loop block (`comparator`, `mode = "both"`)

```python
ledare_mismatch_budget(
    name = "offset_budget",
    block = "//blocks/comparator:comparator_library",
    pdk = "gf180mcuD",
    test = "mismatch",
    label = "residual_offset_sigma",
    mode = "both",
    layout = False,
    where = {
        "g2": "1 1",
        "g1": "1 1",
        "g0": "1 1",
        "common_mode": "0.9375 1",
    },
    # groups omitted (None): defaults to placed children XS, XA, XL, XC (plus
    # "top" if the parent places varying top-level devices).
)
```

Filtering `where` to code `111` narrows the 8-point `centres` sweep by 8x on the
12-sample `mismatch` test. `only = ["XC"]` evaluates `runs.offset` without
tripping `raw_offset_sigma` or `loop_gain_mean`, while `without = ["XC"]` keeps
`XA`'s 24–29 mV raw offset active and measures `XC`'s marginal contribution at
the real cancellation excursion.

## Where the code stands

Read at commit `01125b95f`.

- **Compiler input (`ledare/sim/compile/compile.proto`).** `Condition` holds
  `sample` (6), `mismatch` (7), `process` (8), `session_seeds` (12), and has no
  device filter. `Annotated` carries `units` (3) and `schematic` (5).
- **Mismatch dealing (`ledare/toolbox/ngspice/compile/`).** `Mismatch`
  (`netlister.rs`) implements `Sample` for schematic devices
  (`writer/spice_writer.rs:431,1515`, passing `identity = "{prefix}{device}"`)
  and extracted cards (`netlister.rs:272-303`, passing
  `full_device = "{prefix}{unit.device}"`). `Mismatch::note_declined`
  (`netlister.rs:157`) currently walks modules by module name without placement
  paths. `mismatch::normal` hashes per-unit normals from `(seed, unit_id)` and
  `Draw::value` (`mismatch.rs:363`) combines a device's unit normals and rounds
  to 12 significant digits. `mismatch_models.py` defaults omitted `mm_<param>`
  instance parameters to `0`.
- **Session merging and chunking (`ledare/toolbox/ngspice/`).** `deck::shares`
  (`compile/deck.rs:255`) enables session merging for `Op` / `Ac` analyses
  alone; `preparation_merge::key` (`merge/lib.rs:129`) hashes the shared deck
  prefix, seams, and `.spiceinit`; `batch.rs:725` merges fresh same-key members
  per stage. `adapt.rs:246` (`pdk_session_seeds`) always emits all seeds in the
  containing PDK chunk.
- **Passive pooling (`ledare/spec/dut/places/places.rs`,
  `ledare/spec/dut/block_under_test.rs:606`).** `places::units` builds passive
  pools over `facts.mismatch_cells U all_loaded_estimate_cells` using
  `net_names::walk_schematic_with_paths` (in `//ledare/circuit`, no
  `//ledare/spec` dependency) and discards the pools after building `Vec<Unit>`.
- **Spec runner, statistics, and gate (`ledare/spec/`).**
  `DeclaredResults::for_call` (`runner/figures.rs:111`) expects 4-part call IDs;
  `evaluation::ids` (`runner/evaluation.rs:102`) derives ordinal IDs from
  `population.samples`; `statistics::sigma` (`statistics.rs:96`) computes sample
  standard deviation (allowing zero) while `recording::Made::record`
  (`recording.rs:313`) enforces `spread(...)` and computes one-sided 95% bounds
  toward the judged limit. `LedareBlockUnderTestFilesInfo`
  (`ledare/block_info.bzl`) already exposes pre-built schematic and extracted
  `BlockUnderTest` files with block visibility (including `_library` aliases and
  `child_forms`). `pool_gate` (`spec/gate/lib.rs:65`) selects
  `^(spec|symmetry|electromigration|channel)_simulations rule$`.

## Steps

Each step lands independently with all existing tests passing and zero changes
to existing simulation requests, session digests, or ordinary spec reports.

1. **Shared passive-pool helper (`//ledare/circuit:passive_pools_rust`).**
   Factor `PoolKey` and schematic passive pool grouping from
   `ledare/spec/dut/places/places.rs` into a small crate in `//ledare/circuit`
   depending only on `circuit_rust_proto` and `net_names_rust`, taking
   `(package: &Package, pool_cells: &HashSet<&str>)`. Have `places::units` call
   it directly, and add unit tests for separate pools (`C1`/`C2` on distinct
   nets) versus shared parallel pools (identical passives on the same flat nets
   including declined estimate cells).

2. **`MismatchMask` in `compile.proto` and the ngspice compiler.** Add
   `MismatchMask` (`only`, `without`, `none`) and `PathList` to
   `ledare/sim/compile/compile.proto`; thread through `adapt.rs`, `deck.rs`, and
   `netlister.rs`. Enforce the full compiler boundary contract (unset `oneof`,
   `none = false`, empty `paths`, non-canonical paths, existence validation
   against `Annotated.schematic` under extracted placements with `Units`
   supplying eligible draws, zero-match `only`, allowed `without`-all,
   unconditional extracted card/cell validation, preserved `par`,
   placement-aware `note_declined`, and extracted whole-pool enforcement via
   `passive_pools_rust` whenever `Annotated.schematic` is present). Add unit
   tests in `netlister_tests.rs`, `deck_tests.rs`, and `batch_tests.rs` plus
   end-to-end ngspice tests on both `sky130A` and `gf180mcuD` verifying:

   - **absent-mask compatibility regression:** byte-identical final
     `SessionRequest`s, session digests, and ordinary `SpecReport`s when
     `mismatch_mask` is unset;
   - exact bit-for-bit match of active device draws against an unmasked deck;
   - `none = true` single-seed (`session_seeds = [1]`) zero-draw deck on
     `mismatch_models` matching `without`-all;
   - a group containing both a varying device and a real nominal-only device
     (e.g. a diode or non-varying cell) succeeding identically on schematic and
     extracted modules with `Annotated.schematic`, while genuine typos are
     refused;
   - multi-copy `per_instance` cloning under a mask selecting one copy;
   - `gf180mcuD` stress read-back (`ledare_sign = -1`) verified numerically in
     both sign passes on both selected and excluded stressed MOSFETs;
   - both a non-shareable transient cohort (exact final `SessionRequest` match
     for unmasked full baseline and unchanged explicit-group isolation under the
     same solver action inputs) and a shareable OP/AC cohort (distinct masks
     never merging into one session).

3. **Budget protos, planning, and reporting (`ledare/mismatch_budget/` +
   `spec_runner`).** Define `MismatchBudgetConfig`, `BudgetPlan`,
   `BudgetErrors`, and `MismatchBudgetReport` in
   `ledare/mismatch_budget/mismatch_budget.proto`. Add `budget-plan`,
   `budget-advance`, `budget-gather`, and `budget-report` subcommands (or
   `--budget-plan` mode) to `spec_runner`, plus typed call-ID schema lookup in
   `figures.rs`:

   - validate `test`, `label` (single `sigma(...)` over one `monte_carlo(...)`
     measure), `where` filter against resolved pre-`at(...)` conditions,
     `samples` range (`2 <= N <= MOST_SAMPLES`), path existence, non-empty
     `only` against `varying_cells`, reserved names (`rest`, `fixture`), default
     placed children (refusing omitted `groups` on leaf blocks and explicit
     `groups = {}`), actual testbench `Dut` vs non-DUT (`fixture`) placement
     resolution, seed-invariance of measurement inputs (single `ZeroDraw` vs
     paired per-seed `ZeroDraw`), `without`-all handling, and post-layout pool
     splitting over `pool_cells`;
   - plan `Full`, `ZeroDraw`, `NominalDependency`, and masked arms through
     `BudgetPlan` with unique collision-free call IDs surviving multi-stage
     `advance` / `gather` / `extract`, and carry terminal per-call errors across
     adaptive rounds in `BudgetErrors` so healthy calls finish and reach
     `budget-report`;
   - evaluate per-sample expressions via `evaluation.rs` and
     `statistics::samples` / `statistics::sigma` (allowing zero spread), compute
     full 95% bounds via `limits::measure` (marking overridden-`N` bounds as
     diagnostic), handle `each`/`every` key/unit matching and non-silent `ERROR`
     recording on failed seeds, and render `.binpb`, `.txtpb`, and `.txt` build
     outputs.

   Cover all branches in `ledare/spec/runner/` and `ledare/mismatch_budget/`
   unit tests, including multi-expectation tests, scalar dependency measures,
   seed-dependent (`condition().sample`) benches (verifying `sigma(dy_g)`
   attribution and zero-mismatch groups get zero/undefined share),
   `driver(dut())` fixtures, zero-spread groups, `without`-all in `both` mode,
   one adaptive seed failing (`Outcome::Error` / stage exhaustion /
   `Unread::Data`) while another seed finishes extraction, `Unread::Io` failing
   the action in both `budget-advance` and `budget-extract`,
   undefined-denominator shares, `each`/`every`, and `where` filtering (with
   supply capping and pre-`at(...)` timing).

4. **Bazel rule (`mismatch_budget_simulations`), macro
   (`ledare_mismatch_budget`), and framework tests.** Add
   `_mismatch_budget_round` and `mismatch_budget_simulations` in
   `ledare/spec/simulation.bzl` consuming `LedareBlockUnderTestFilesInfo`
   directly (keeping distinct rule kinds outside `pool_gate`), define the
   `ledare_mismatch_budget` symbolic macro (and its `inherit_attrs` carrier) in
   `//ledare:ledare.bzl`, and re-export it from
   `ledare/mismatch_budget/mismatch_budget.bzl` with explicit
   `<name>_schematic*` and `<name>_extracted*` targets (no umbrella `<name>`).
   Add:

   - a `pool_gate` regression test in `ledare/spec/gate/` verifying that
     `mismatch_budget_simulations` targets checked into a block package are not
     selected by `pool_gate`'s query;
   - integration tests in `framework_tests/private/` and
     `framework_tests/public_api/` exercising a `//visibility:private` block in
     its own package, a leaf block with explicit groups, a hierarchical block
     with default placed children, cross-package and downstream-repository
     access (including a layoutless `child_forms` variant and an authorized
     `_library` target), schematic and extracted runs, and final
     `SessionRequest` cache reuse on a transient block.

5. **Documentation and decision records.** Document `ledare_mismatch_budget` in
   public docs (linked from `docs/agents.md`) and record the durable design
   rules in [decisions/specs.md](../internal/decisions/specs.md),
   [decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
   and [ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md).

## What it changes of the decisions

- **[decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator)
  and
  [ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator):**
  Extends *"Mismatch is dealt by device"* with optional `MismatchMask` filtering
  (`only`, `without`, `none`) on `Condition`, keeping seed-by-seed draw
  invariance, `par`, stress read-back, and extracted whole-pool integrity.
- **[decisions/specs.md](../internal/decisions/specs.md#monte-carlo-statistics):**
  Keeps *"Monte Carlo statistics are checked by their confidence bounds"* and
  qualification's zero-spread refusal unchanged for `.spec` checks, and records
  that mismatch budgets are standalone `manual`, `testonly` diagnostic targets
  (`mismatch_budget_simulations`, outside `pool_gate`) targeting one
  expectation's inner figure.

## Decided

- **No umbrella `<name>` target:** expose explicit `<name>_schematic` and (with
  `layout = True`, default matching `ledare_sweep`) `<name>_extracted` targets
  so declaring `layout = True` never accidentally triggers extracted runs when
  diagnosing the schematic.
- **Package name:** `@ledare//ledare/mismatch_budget:mismatch_budget.bzl` and
  `ledare/mismatch_budget/mismatch_budget.proto` (avoiding the overly general
  name `budget`).
- **Optional `samples`, `groups`, and `simulation_stages` default to `None`:**
  implemented via Ledare's private `inherit_attrs` carrier macro so `0` and `{}`
  are explicitly refused rather than overloaded as "inherit."
- **Condition filtering (`where`) in v1:** exact match over the test's
  already-resolved conditions, avoiding 8x unnecessary work on multi-code sweeps
  without inventing untested conditions.
- **Enforced sub-budgets deferred:** keep partial-mismatch tests out of
  qualifying `.spec` files in v1; revisit only if real projects hit coupled
  child allocations that block-boundary specs cannot hold.

## Not proposed

- **`only =` / `without =` inside `.spec` `monte_carlo(...)`.** Clashes with
  multi-expectation tests, zero-spread refusal, sign-off build times, and
  contract-vs-exploration separation.
- **Defaulting to every top-level device on flat blocks.** Multiplies solver
  cost by device count (~50x on `charge_pump`) and misses multi-device
  functional groups.
- **Regressing full-MC samples against individual deviates.** With 8–40 samples
  and 50–200+ device parameters, linear regression is underdetermined and noisy.
- **Nominal 1-sigma finite-difference sensitivity (blind flat-block Pareto
  ranking).** Subset Monte Carlo solves hypothesis testing and hierarchical
  budgeting (3–8 groups), not blind screening of 50 unknown devices in a leaf
  block. If blind Pareto ranking becomes a recurring workflow, a separate
  finite-difference sensitivity diagnostic (analogous to `gradients`, 1–2
  simulations per device or symmetric pair rather than `N` Monte Carlo samples)
  is the right companion tool — kept separate because it assumes local
  smoothness and does not handle closed-loop or thresholded circuits.
- **Per-parameter splitting (`vth0` vs `k` / `toxe`) inside a device.**
  Parameter names are PDK-specific (`mm_mis_vth`/`mm_mis_k` on `gf180mcuD`
  versus `mm_vth0`/`mm_toxe`/`mm_voff`/`mm_nfactor` on `sky130A`), which would
  leak PDK internals into block-level build files.
