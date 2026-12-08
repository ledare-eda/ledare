<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: mismatch budgets by device group

Status: proposed on 2026-12-08, with its [steps](#steps); nothing is built.

A downstream SAR ADC project asked for a way to attribute Monte Carlo mismatch
spread to groups of devices or placed children: on its charge pump
(`skew_step_3sigma`, 40 samples, failing at 1.02 mV against a 0.4 mV limit),
whether the variance sits in the feet (`MFP`, `MFN`), the first gates (four
transistors across two pairs), or the body capacitors (`C1`, `C2`); and on its
parent comparator (`residual_offset_sigma`, 8 to 12 samples), how much of the
residual offset comes from the charge pump (`XC`) versus the first stage (`XA`).
Today, answering that question requires unpacking Bazel's binary
`SessionRequest` files outside the build, zeroing `alterparam ledare_mm_<n>`
lines by hand, and running ngspice directly — leaving the budget outside every
report and unrepeatable after a sizing change.

The request proposed an argument on `monte_carlo(...)` in a spec file:
`monte_carlo(bench().aligned, samples = 40, only = ["MFP", "MFN"])`, or its
complement. This proposal accepts the capability and declines putting it in a
qualifying spec. Instead it pairs two pieces:

1. **Selective mismatch masking in the simulation compiler**
   (`ledare.sim.Condition.mismatch_mask`), which deals mismatch only to selected
   instance/device paths while keeping each active device's exact seed-by-seed
   draw, stress read-back, and session caching intact.
2. **A `manual`, `testonly` Bazel diagnostic macro (`ledare_mismatch_budget`)**
   that decomposes a named Monte Carlo expectation of an existing block into
   explicit device or child groups — in isolated (`only`), leave-one-out
   (`without`), or `both` modes — and writes a versionable report and table.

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
   `loop_gain` is not even measurable because the cancellation iterations see
   less than 30 µV of offset swing. A mismatch breakdown has to target **one
   scalar figure** (the expression inside `sigma(...)` of a named expectation),
   never re-evaluate a test's whole `expect` block.
2. **Spec statistics refuse zero spread.** Ledare's spec runner refuses any
   Monte Carlo statistic whose samples do not spread
   ([simulations.md](../simulations.md#populations)), because in a qualifying
   test a zero spread means the test measures no mismatch. In a mismatch budget,
   a group whose contribution is `0` is a valid — and welcome — result.
3. **Solver cost in `bazel test //...` and sweeps.** Every group repeats the
   full population across the test's conditions, before and after layout. Paying
   that cost on every qualification run and every sweep variant for a sizing
   diagnostic slows the build without testing a real circuit.
4. **Contract versus exploration.** Changing which device groups an engineer is
   investigating should not edit the block's `.spec`, alter its verification
   target, or force dummy parameter variants in `ledare_sweep` (a breakdown
   guides sizing *before* choosing which parameters to sweep).

Keeping the breakdown as a `manual`, `testonly` Bazel target (like
`ledare_sweep`, [sweeps.md](../sweeps.md#quick-start)) lets a team run it from
`scratch/` during exploration or check it into the block's `BUILD.bazel` as a
manual target so the budget stays reproducible and reviewable without running in
`bazel test //...`.

## The model

### Targeting one expectation

A mismatch budget names a `block`, a `pdk`, a `test` of the block's spec, and an
expectation `label` in that test. The chosen expectation must read a single
`sigma(...)` over a `monte_carlo(...)` measure (with an optional positive
constant outer factor such as `3 * sigma(...)`, preserved for display). If the
expectation uses `each(...)` or `every(...)` (or a future `worst(...)`), the
breakdown reports each key as its own sub-row.

Because Ledare's per-unit mismatch draw hashes `(seed, unit_id)` directly
([mismatch.rs](../../ledare/toolbox/ngspice/compile/mismatch.rs)), turning off
mismatch on unselected devices leaves every selected device with the exact same
normal deviate at seed `k` as in the full Monte Carlo. Partial runs therefore
pair seed for seed with the block's full run.

### Two modes: `only` and `without`

Both isolated and leave-one-out masking are first-class, because they answer
different physical questions:

- **`only` (isolated):** only devices in group `g` receive mismatch; every other
  device is nominal (`mm_* = 0`). Measures how much spread group `g` generates
  by itself. Alongside the zero-mismatch nominal baseline `y_0` (one nominal
  simulation per condition), a disjoint covering partition of groups checks
  linear superposition seed by seed:

  ```text
  r(k) = (y_full(k) - y_0) - sum_g (y_g(k) - y_0)
  ```

- **`without` (leave-one-out / complement):** every device *except* group `g`
  receives mismatch. This is not merely shorthand for a complement group — it is
  physically necessary for **closed-loop or nonlinear** blocks. On the
  downstream comparator, the first stage (`XA`) has 24–29 mV of raw offset that
  drives the charge pump's body capacitors down hundreds of millivolts during
  cancellation. Running `only = ["XC"]` evaluates the pump near zero offset
  (`vbp ≈ vbn ≈ vdd`, at a different first-stage time gain and overlap). Running
  `without = ["XC"]` keeps `XA`'s full excursion active and measures both:

  - **residual without `g`** (`sigma_without(g)`): the floor left if group `g`
    were made infinitely large / perfectly matched, and
  - **marginal contribution** `d_g(k) = y_full(k) - y_without_g(k)`: what `g`
    actually adds at the real operating point.

- **`both`:** runs both `only` and `without` for every group. Where a group's
  isolated `sigma(y_g)` and marginal `sigma(d_g)` disagree, the report directly
  surfaces nonlinear or operating-point coupling.

### Groups and defaults

Each group maps a human-readable name to a non-empty list of block-relative
instance or device paths (`/`-separated, case-sensitive, matching
`circuit.proto`), such as `"MFP"`, `"XC"`, or `"XC/MFP"`:

- A path naming a **placed child instance** (`"XC"`) selects every varying
  device in its subtree.
- A path naming a **leaf device** (`"MFP"`, `"XC/MFP"`) selects all of its
  fingers or units.
- Overlapping groups are allowed (useful when probing alternative hypotheses in
  one build); the seed-by-seed additivity residual is computed only when the
  groups (including `rest`, if enabled) form a disjoint cover of the varying
  devices.

**Automatic complement (`rest = True`).** In `only` mode, when `rest = True`
(the default) and the explicit groups do not already cover every varying device
in the block, the budget adds an automatic `"rest"` group containing the
complement (every varying DUT device outside the union of the named groups). If
the fixture also places varying non-DUT elements — such as `driver(dut())`
([bench_format.md](../bench_format.md)) — those are placed in a separate
automatic `"fixture"` group so their variance is never silently attributed to
the DUT or mistaken for nonlinearity.

**No blind leaf fanout.** When `groups` is omitted:

- If the block places child instances (like `comparator` placing `XS`, `XA`,
  `XL`, `XC`), `groups` defaults to one group per placed child instance (plus
  `"top"` if the parent module itself has varying top-level devices).
- If the block is a flat leaf block with no child instances (like `charge_pump`,
  which has roughly 50 top-level devices and 40 samples), omitting `groups` is
  **refused** with a message listing the block's varying devices (grouped by
  declared `symmetric` / `match` intents if present). Fanning out 50 separate
  40-sample Monte Carlos by default would silently launch 2,000 transient
  simulations and still miss multi-pair functional groups like the four
  first-gate transistors.

## Compiler and simulation semantics

### Proto: `ledare.sim.MismatchMask`

Add an optional mask field to `Condition` in
[compile.proto](../../ledare/sim/compile/compile.proto):

```protobuf
message Condition {
  // ... fields 1..12 unchanged ...
  // Optional device/instance filter for a Monte Carlo mismatch sample.
  // Unset means every varying device in the testbench receives mismatch.
  // Refused unless `mismatch` is true and `sample > 0`.
  MismatchMask mismatch_mask = 13;
}

message MismatchMask {
  oneof kind {
    // Only devices at or under these canonical testbench paths vary.
    PathList only = 1;
    // Every varying device except those at or under these paths varies.
    PathList without = 2;
  }
}

message PathList {
  // Canonical testbench-rooted instance or device paths ("DUT/XC",
  // "DUT/MFP"), sorted and deduplicated, without leading or trailing '/'.
  repeated string paths = 1;
}
```

Putting testbench-rooted paths in `compile.proto` preserves its boundary rule:
`ledare/sim/compile` carries no dependency on `//ledare/spec` and knows nothing
about which element of `TESTBENCH` was `dut()`. `spec_runner` translates the
user's block-relative paths into testbench-rooted paths using the fixture's
`dut()` element name(s), canonicalizes them (strips redundant descendants
covered by an ancestor prefix, sorts, deduplicates), and writes
`Condition.mismatch_mask`.

### Netlister and deck compilation

In [netlister.rs](../../ledare/toolbox/ngspice/compile/netlister.rs), `Mismatch`
holds `mask: Option<MismatchMask>` with:

```rust
fn is_selected(&self, full_device: &str) -> bool
```

A path `full_device` matches a prefix `p` iff `full_device == p` or
`full_device.starts_with(p)` followed by `'/'` at byte offset `p.len()`. Under
`only`, `is_selected` is true iff any entry matches; under `without`, iff no
entry matches; when `mask` is `None`, always true.

When `!self.is_selected(full_device)`:

1. **Skip dealing.** Neither schematic emission
   ([spice_writer.rs](../../ledare/toolbox/ngspice/compile/writer/spice_writer.rs))
   nor extracted card dealing (`Mismatch::deal` in
   [netlister.rs](../../ledare/toolbox/ngspice/compile/netlister.rs)) calls
   `Dealer::deal` for that device, and no `mm_<param>` instance parameter is
   emitted on its SPICE card. Because the mismatch model copy
   ([mismatch_models.py](../../ledare/toolbox/ngspice/models/mismatch_models.py))
   defaults every omitted `mm_<param>` to `0`, masked-out devices simulate at
   exact nominal without emitting dead `ledare_mm_<n>` parameters or
   `alterparam` lines.
2. **Avoid false "doesn't vary" errors on extracted cards.** In `Mismatch::deal`
   (`netlister.rs`), check `is_selected(&full_device)` *before* the empty-params
   refusal (`"which the PDK doesn't list as varying"`), while still validating
   that the extracted unit's cell matches its schematic unit and exists in the
   PDK's varying/declined tables.
3. **Accurate estimate provenance.** `Mismatch::params` only inserts into
   `dealer.estimates` and `dealer.added` for selected devices, and
   `note_declined` likewise checks `is_selected` before recording a declined
   estimate. A partial run that masks out `poly_high` resistors therefore does
   not falsely claim to depend on Ledare's resistor mismatch estimate.
4. **Keep `per_instance` cloning and stress read-back intact.** Keeping
   `per_instance` cloning unchanged ensures `stress_scale` keys and `origins`
   behave identically to full Monte Carlo. Under stress read-back
   (`ledare_sign = -1`), masked-out devices have zero mismatch in both passes
   and active devices negate symmetrically, so `readback.rs` works unchanged.
5. **Exact seed-by-seed draws.** `Dealer` numbers active parameters sequentially
   (`ledare_mm_0`, `ledare_mm_1`, ...), but each draw's standard normal value is
   `mismatch::normal(seed, unit_id)` — a hash of `seed` and `unit_id` alone,
   independent of parameter index. Active devices therefore receive bit-for-bit
   identical draws to the full Monte Carlo.

### Session merging and Bazel caching

`preparation_merge::key`
([merge/lib.rs](../../ledare/toolbox/ngspice/merge/lib.rs)) hashes the shared
prefix of a deck (which contains the `.subckt` device lines and their `mm_*`
bindings). As a result, without any change to `preparation_merge`:

- **Different masks never merge into the same session.** Adding, removing, or
  editing group B does not invalidate cached solver sessions for group A.
- **Seeds within the same mask batch normally.** Seeds `1..=N` of one group
  share the exact same deck prefix and batch into the PDK's normal Monte Carlo
  session size (`Simulation.monte_carlo_session`).
- **The full run hits the spec check's cache.** Because an unmasked `Condition`
  is wire-identical to the block's own spec check, the full baseline reuses the
  already-simulated Monte Carlo sessions from Bazel's cache under path mapping.

### Validation and post-layout passive pools

Before any solver action runs, budget planning validates every group against the
block's elaborated circuit (`BlockUnderTest`) and PDK:

- **Unknown paths:** fail immediately if any path does not name a device or
  instance in the block's schematic `Package`.
- **Empty selections:** fail if a group (or a `without` complement) selects zero
  varying devices on the target PDK (for example, a group containing only ideal
  elements or devices whose mismatch estimate was declined).
- **Redundant paths:** fail on duplicate entries within one group, or an entry
  shadowed by an ancestor already listed in the same group.
- **Post-layout passive pools:** After layout, schematic passives of the same
  varying cell, flat nets (for capacitors, top and bottom plates in order; for
  resistors, endpoints unordered plus body net), and whole-nm `(w, l)` are
  pooled and their extracted cards dealt in netlist order
  ([simulations.md](../simulations.md#populations),
  [places.rs](../../ledare/spec/dut/places/places.rs)). Picking one schematic
  passive out of a multi-device extracted pool would tie the budget to arbitrary
  netlist card order and change across layout revisions. Extract a helper
  `places::passive_pools(package, pdk)` returning every multi-device pool's
  schematic paths, and **refuse** any post-layout budget group that splits a
  multi-device pool (selecting some members while excluding others), naming the
  pool's devices in the error. Single-device pools (such as `charge_pump`'s `C1`
  on `vbp`/`vss` and `C2` on `vbn`/`vss`) are unaffected and work cleanly both
  before and after layout.

## Statistics and report format

### Evaluating the scalar series

In [evaluation.rs](../../ledare/spec/runner/evaluation.rs), `Reading::statistic`
already evaluates the inner expression inside `sigma(...)` for every sample
`k = 1..=N` in its natural unit. The budget evaluator reuses that exact path on
each run:

- Full Monte Carlo: `y_full(1), ..., y_full(N)`.
- Nominal baseline (when `mode` includes `only`): `y_0` at
  `sample = 0, mismatch = false`.
- Each `only` group `g`: `y_g(1), ..., y_g(N)`.
- Each `without` group `g`: `y_without_g(1), ..., y_without_g(N)`.

Unlike spec evaluation, zero-spread series are **not** refused: a constant
series yields `sigma = 0`.

### Numbers reported per condition (and key)

Every report distinguishes point estimates from the spec's 95% confidence bound
and avoids misleading variance percentages on small sample counts:

| Field | Formula / meaning | Why it is kept |
| -- | -- | -- |
| Full estimate | `sigma_full` (and `c * sigma_full` if expectation is `c * sigma(...)`) | Directly comparable to group point estimates (e.g. `0.830 mV` on `charge_pump`) |
| Full 95% bound & limit | Spec's one-sided 95% bound and limit (e.g. `1.023 mV` vs `0.4 mV`) | Ties the diagnostic table back to the failing sign-off row |
| Nominal baseline | `y_0` (in `only` / `both` modes) | Needed to subtract systematic offset before checking additivity |
| Isolated spread (`only`) | `sigma_g` (and `c * sigma_g`), plus mean shift `mean(y_g) - y_0` | What group `g` produces alone; mean shift catches 2nd-order rectification |
| Isolated share (`only`, covering partition) | `sigma_g^2 / sum_j(sigma_j^2)` | Normalized across groups so shares sum to 100%; never `sigma_g^2 / sigma_full^2`, because on small `N` (8–12 samples) finite-sample cross-covariances cause `sum(sigma_g^2)` to differ significantly from `sigma_full^2` even in a linear circuit |
| Linear projection share (`only`, covering partition) | `cov(dy_g, dy_full) / var(dy_full)` where `dy = y - y_0` | Sums to 100% up to nonlinearity even on `N = 8`, exposing correlated cancellation |
| Additivity residual (`only`, disjoint cover) | `max_k abs(r(k))` and `rms(r)` where `r(k) = (y_full(k) - y_0) - sum_g (y_g(k) - y_0)`, plus `sqrt(sum_g(sigma_g^2))` | Proves whether linear superposition holds (e.g. `17 µV` on `charge_pump`) and separates nonlinearity from finite-sample cross-terms |
| Residual without `g` (`without`) | `sigma_without_g` (and `c * sigma_without_g`) | Best-case spread remaining if group `g` were perfectly matched |
| Marginal effect (`without`) | `sigma(d_g)` and `rms(d_g)` for `d_g(k) = y_full(k) - y_without_g(k)` | Group `g`'s effect at the full mismatched operating point |
| Provenance | `schematic` vs `extracted`, sample count `N`, and each group's `ChosenMismatch` estimates / added cells | Makes assumptions visible alongside the numbers |

The report is a protobuf message (`ledare.MismatchBudgetReport`, written in
binary `.binpb` and text `.txtpb`) plus a deterministic plain-text table
renderer (`.txt`), matching Ledare's protobuf-first format rule and sweep
tables.

## Bazel interface and worked examples

Load from `@ledare//ledare/budget:budget.bzl` (or
`@ledare//ledare/sweep:sweep.bzl`, see [Open questions](#open-questions)):

```python
load("@ledare//ledare/budget:budget.bzl", "ledare_mismatch_budget")
```

### Example 1: leaf block (`charge_pump`, `mode = "only"`)

```python
ledare_mismatch_budget(
    name = "skew_budget",
    block = "//blocks/comparator/charge_pump",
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

Running `bazel build //blocks/comparator/charge_pump:skew_budget` builds both
the schematic and extracted budget tables (when the block has a layout; pass
`layout = False` for schematic-only quick screening), showing directly which
group drove `charge_pump`'s 1.63× schematic-to-layout skew growth.

### Example 2: hierarchical closed-loop block (`comparator`, `mode = "both"`)

```python
ledare_mismatch_budget(
    name = "offset_budget",
    block = "//blocks/comparator",
    pdk = "gf180mcuD",
    test = "mismatch",
    label = "residual_offset_sigma",
    mode = "both",
    # groups omitted: defaults to placed children XS, XA, XL, XC (plus "top"
    # for MLB / optional wiring devices).
)
```

Here, `only = ["XC"]` evaluates the pump at zero first-stage offset without
failing `raw_offset_sigma` or `loop_gain_mean`, while `without = ["XC"]` keeps
`XA`'s 24–29 mV raw offset active and shows what residual offset remains if the
pump were ideal alongside the seed-by-seed marginal drop `full - without_XC`.

### Macro attributes and generated targets

| Attribute | Type | Default | Meaning |
| -- | -- | -- | -- |
| `name` | string | required | Base target name |
| `block` | label (`LedareBlockInfo`) | required | Target block or variant |
| `pdk` | string | required | PDK name (must be supported by `block`) |
| `test` | string | required | Spec test name (without `test_` prefix) |
| `label` | string | required | Expectation label within `test` |
| `groups` | `string_list_dict` | `{}` | Group name → block-relative device/child paths; omitted defaults to placed children (refused on flat blocks) |
| `rest` | bool | `True` | In `only` / `both` modes, add `"rest"` for remaining varying DUT devices (and `"fixture"` if the fixture has varying drivers) |
| `mode` | string | `"only"` | `"only"`, `"without"`, or `"both"` |
| `layout` | bool | `True` | Also build post-layout extracted budget when `block` has a layout; `False` for schematic only |
| `samples` | int | `0` | Optional sample count override (`0` uses the spec test's own `samples`, maximizing cache hits) |

Every generated target is `testonly = True` and tagged `["manual"]`:

- `<name>_schematic_simulations`: standard `spec_pool`
  ([simulation.bzl](../../ledare/spec/simulation.bzl)) running the full,
  nominal, and masked invocations through the same `plan` → `compile` →
  `sessions:solve` → `advance` → `extract` pipeline (so multi-stage adaptive
  measurement types work unchanged).
- `<name>_schematic_report` (`.binpb` / `.txtpb`) and `<name>_schematic_table`
  (`.txt`).
- `<name>_extracted_simulations`, `<name>_extracted_report`,
  `<name>_extracted_table` (when `layout = True` and `block` has a layout).
- `<name>`: builds the table(s) and report(s) for quick inspection.

## Where the code stands

Read at commit `01125b95f`.

- **Compiler input (`ledare/sim/compile/compile.proto`).** `Condition` holds
  `sample` (6), `mismatch` (7), `process` (8), `session_seeds` (12), and has no
  device filter. `StageSimulations` (`ledare/sim/simulations.proto`) carries one
  `Condition` per `StageSimulation`.
- **Mismatch dealing (`ledare/toolbox/ngspice/compile/`).** `Mismatch`
  (`netlister.rs`) implements `Sample` for both schematic devices
  (`writer/spice_writer.rs:431,1515`, passing `identity = "{prefix}{device}"`)
  and extracted cards (`netlister.rs:294-302`, passing
  `full_device = "{prefix}{unit.device}"`). `Dealer::deal` (`mismatch.rs:427`)
  assigns sequential `ledare_mm_<n>` names while `Draw::value` hashes
  `(seed, unit_id)` directly. `mismatch_models.py` defaults omitted `mm_<param>`
  instance parameters to `0`.
- **Session merging (`ledare/toolbox/ngspice/merge/lib.rs`).**
  `preparation_merge::key` hashes the deck's shared prefix and `.spiceinit`;
  `batch.rs` compiles each stage and deduplicates members by lowered request
  digest and model set (`ordinary` / `mismatch`).
- **Passive pooling (`ledare/spec/dut/places/places.rs`).** `units` groups
  varying schematic passives by `PoolKey` (`kind`, `cell`, flat `nets`,
  `width_nm`, `length_nm`) using `net_names::walk` and assigns extracted cards
  in netlist order, then discards the pool map after building `Vec<Unit>`.
- **Spec runner and pools (`ledare/spec/runner/`,
  `ledare/spec/simulation.bzl`).** `spec_runner` (`main.rs`) exposes `plan`,
  `advance`, `gather`, and `report` subcommands driving `spec_pool`. `plan.rs`
  expands `monte_carlo(...)` via `conditions::monte_carlo`; `evaluation.rs`
  (`Reading::statistic`) evaluates the inner expression inside `sigma(...)`
  sample by sample.

## Steps

Each step lands independently with all existing tests passing and zero changes
to existing simulation requests or spec reports.

1. **`MismatchMask` in `compile.proto` and the ngspice compiler.** Add
   `MismatchMask` and `PathList` to `ledare/sim/compile/compile.proto`; thread
   through `adapt.rs`, `deck.rs`, and `netlister.rs` (`is_selected`, skipping
   `Dealer::deal`, `estimates`/`added`, and `note_declined` for unselected
   devices, and guarding `Mismatch::deal`'s empty-params check). Refuse
   `mismatch_mask` when `!mismatch || sample == 0`. Add unit tests in
   `netlister_tests.rs` and `deck_tests.rs` plus end-to-end ngspice tests on
   both `sky130A` and `gf180mcuD` verifying:

   - exact bit-for-bit match of active device draws against an unmasked deck,
   - zero spread when the active group has no effect,
   - multi-copy `per_instance` cloning under a mask selecting one copy,
   - `gf180mcuD` stress read-back (`ledare_sign = -1`) under a mask,
   - distinct session keys across masks and identical session digest between
     unmasked full runs and spec runs.

2. **Extracted passive pool inspection (`places::passive_pools`).** Factor
   passive pool grouping in `ledare/spec/dut/places/places.rs` into a reusable
   function `passive_pools(package, pdk) -> Vec<Vec<String>>` listing each
   multi-device pool's schematic paths. Add unit tests covering separate pools
   (`C1`/`C2` on distinct nets) versus shared parallel pools (identical
   resistors/capacitors on the same flat nets).

3. **Budget protos, planning, and reporting in `spec_runner`.** Define
   `MismatchBudgetConfig` and `MismatchBudgetReport` protos (in
   `ledare/spec/budget/`). Add `budget-plan` and `budget-report` subcommands (or
   `--budget` mode) to `spec_runner`:

   - validate `test`, `label` (single `sigma(...)` over a `monte_carlo(...)`
     measure), paths against the schematic `Package`, non-empty varying matches,
     default placed-children expansion (refusing omitted `groups` on leaf
     blocks), automatic `rest` / `fixture` groups, and post-layout pool
     splitting via `places::passive_pools`;
   - expand calls for full, nominal (when `only`), and each masked group,
     reusing `spec_pool`'s existing multi-stage `advance` / `gather` / `extract`
     flow;
   - evaluate per-sample expressions via `evaluation.rs` (allowing zero spread),
     compute point estimates, mean shifts, isolated shares, linear projection
     shares, seed-by-seed additivity residuals, and leave-one-out marginals, and
     render the `.txtpb` report and `.txt` table.

   Cover with unit tests in `ledare/spec/runner/` including multi-expectation
   tests (verifying sibling expectations like `raw_offset` / `loop_gain` are not
   evaluated), zero-spread groups, `each`/`every` expectations, `only`,
   `without`, and `both`.

4. **Bazel macro (`ledare_mismatch_budget`) and framework tests.** Implement
   `ledare_mismatch_budget` (all targets `manual` and `testonly`), wiring
   `spec_pool` for schematic and (when enabled) extracted netlists. Add an
   integration test in `framework_tests/private/` exercising a real block
   specimen (both a leaf block with explicit groups and a hierarchical block
   with default placed-child groups, schematic and extracted) and verifying that
   the full baseline shares cached solver sessions with the block's spec pool.

5. **Documentation and decision records.** Document `ledare_mismatch_budget` in
   public docs (e.g. a section in [simulations.md](../simulations.md) or a short
   guide linked from `docs/agents.md`) and record the durable design rules in
   [decisions/specs.md](../internal/decisions/specs.md),
   [decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
   and [ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md).

## What it changes of the decisions

- **[decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator)
  and
  [ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator):**
  Extends *"Mismatch is dealt by device"* with optional `MismatchMask` filtering
  on `Condition`, preserving seed-by-seed draw invariance, stress read-back, and
  content-addressed session sharing.
- **[decisions/specs.md](../internal/decisions/specs.md#monte-carlo-statistics):**
  Keeps *"Monte Carlo statistics are checked by their confidence bounds"* and
  zero-spread refusal unchanged for qualifying specs, and records that mismatch
  budgets live outside `.spec` as manual diagnostic targets reading one
  expectation's inner figure without refusing zero spread.

## Open questions

1. **Default `layout` value.** Should `ledare_mismatch_budget` default to
   `layout = True` (building both schematic and extracted budgets when the block
   has a layout, so schematic-to-layout jumps like `charge_pump`'s 1.63× are
   attributed immediately) or `layout = False` (faster first look on the
   schematic)? Having separate `<name>_schematic_table` and
   `<name>_extracted_table` targets lets users build either one directly; the
   question is only what the umbrella `<name>` target builds by default.
2. **Macro package and name.** `@ledare//ledare/budget:budget.bzl`
   (`ledare_mismatch_budget`) versus alongside `ledare_sweep` in
   `@ledare//ledare/sweep:sweep.bzl`.
3. **Allowing `samples` override.** Overriding `samples` (e.g. `samples = 16`
   for quick screening on a 100-sample spec) still hits the spec check's cached
   sessions for every complete chunk of `Simulation.monte_carlo_session` seeds
   (`1..8`, `9..16`, ...), missing only a trailing partial chunk when `samples`
   is not a multiple of the session size — while reporting a narrower sample
   than the spec's own row. Worth supporting as an optional override with
   default `0` (inherit from spec), or always matching the spec's sample count?
4. **Condition filtering.** A test like `comparator`'s `mismatch` sweeps eight
   operating points (`centres`); letting `ledare_mismatch_budget` optionally
   subset conditions (or run one chosen corner/code first) could cut exploratory
   cost 8× without needing a separate test. Worth deciding whether a simple
   condition filter belongs in v1 or after v1 proves out.
5. **Enforced sub-budgets later.** If a parent block eventually wants a hard CI
   limit on one child's share of parent offset (not covered by the child's own
   standalone spec), the `MismatchMask` compiler layer here is already ready for
   it — that remains a separate policy decision about whether qualifying specs
   should ever test fictional partial-mismatch circuits.

## Not proposed

- **`only =` / `without =` inside `.spec` `monte_carlo(...)`.** Clashes with
  multi-expectation tests, zero-spread refusal, sign-off build times, and
  contract-vs-exploration separation.
- **Defaulting to every top-level device on flat blocks.** Multiplies solver
  cost by device count (~50× on `charge_pump`) and misses multi-device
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
