<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: mismatch budgets by device group

Status: implemented (proposed on 2026-12-08, amended on 2026-12-11 to build on
looks ([Why a look](#why-a-look)), and on 2026-12-14 to take each extracted
block's passive pools and the references' syntax that main has since built
([Where the code stands](#where-the-code-stands)), with its [steps](#steps)).
The text below is the proposal as approved; the decisions that each step
recorded in `docs/internal/decisions/` and the ngspice decisions state what was
built. Built across these pull requests:

- **#481:** the amendment of 2026-12-14, onto main's passive pools and
  references.
- **#482 (step 2's `_library` target):** a look of an unfinished block's
  `:<name>_library`, which reads the pools declared under `<name>`.
- **#483 (step 1):** `MismatchMask` on a `Condition`, and the compiler's
  boundary contract.
- **#484 (step 2):** `only` and `without` on a look's `monte_carlo(...)`,
  refused in a spec.
- **#485 (step 3):** a budget in the guide
  ([looks.md](../../looks.md#a-mismatch-budget)), with the StrongARM's offset as
  its checked example and the script that reads it.

A downstream SAR ADC project asked for a way to attribute Monte Carlo mismatch
spread to groups of devices or placed children: on its charge pump
(`skew_step_3sigma`, 40 samples, with a 0.830 mV schematic 3-sigma point
estimate, 1.023 mV schematic 95% bound, and 1.671 mV post-layout 95% bound
against a 0.4 mV limit), whether the variance sits in the feet (`MFP`, `MFN`),
the first gates (four transistors across two pairs), or the body capacitors
(`C1`, `C2`); and on its parent comparator (`mismatch` with 12 samples over 8
codes, plus separate 8-sample tests `at_rate_short` and `mismatch_fast`), how
much of `residual_offset_sigma` comes from the charge pump (`XC`) versus the
first stage (`XA`). It answered both by unpacking Bazel's binary
`SessionRequest` files, zeroing `alterparam ledare_mm_<n>` lines by hand, and
running ngspice outside the build. Each ngspice PDK's `ngspice_session_deck` now
writes and runs a session's deck
([simulations.md](../../simulations.md#running-a-sessions-deck-by-hand)), which
shortens that route, but what it gives is no build output, and nothing repeats
it after a sizing change.

The request proposed an argument on a spec's `monte_carlo(...)`:
`monte_carlo(bench().aligned, samples = 40, only = ["MFP", "MFN"])`, or its
complement. This proposal puts that argument on a look's `monte_carlo(...)`
instead ([looks.md](../../looks.md#a-query-of-the-looks-own)), in two pieces:

1. **Selective mismatch in the simulation compiler**
   (`ledare.sim.Condition.mismatch_mask`), which deals mismatch only to the
   devices at or under chosen testbench paths, to every device but those, or to
   none on the same mismatch model set, while each device that varies keeps each
   seed's draw, and stress read-back and extracted card validation hold.
2. **`only` and `without` on a look's `monte_carlo(...)`**, which a query that
   simulates passes to each sample that its pool plans. A budget is a look with
   a query for each group; the look's tables hold each sample's figures with its
   seed, and a script over the tables computes the budget
   ([Reading a budget](#reading-a-budget)).

## Why a look

A block's `.spec` states what its use requires of the real part
([concepts.md](../../concepts.md#blocks)). Restricting `monte_carlo(...)` inside
a spec runs into four problems:

1. **Whole-test filtering breaks multi-expectation tests.** On the downstream
   comparator, a single `mismatch` test measures
   `runs := monte_carlo(bench().cancelled, samples = 12)` and checks
   `sigma(runs.offset)`, `sigma(runs.raw_offset)`, `mean(runs.loop_gain)`, and
   `mean(runs.body_low)` together. Masking mismatch down to the charge pump
   (`XC`) leaves the first stage (`XA`) matched: `raw_offset` has no spread and
   `loop_gain` is omitted by the extractor when iteration spread stays below 30
   µV.
2. **Qualification refuses insufficient spread.** Qualification rejects samples
   that do not spread
   ([decisions/specs.md](../../internal/decisions/specs.md#monte-carlo-statistics)).
   In a mismatch budget, a group whose contribution is `0` is a valid result.
3. **Solver cost in `bazel test //...` and sweeps.** Every group repeats the
   full population across the test's conditions, before and after layout. Paying
   that on every qualification run and every sweep variant for a sizing
   diagnostic slows the build without testing a real circuit.
4. **Contract versus exploration.** Changing which device groups an engineer is
   investigating should not edit the block's `.spec` or alter its verification
   target.

A look has none of these problems. No spec, bench or measurement type reads a
look, so it changes no verdict ([looks.md](../../looks.md#looks)). It judges
nothing: its query's type extracts every field of a call, `raw_offset` and
`loop_gain` among them, and a script reads `offset` alone, so a field that a
mask leaves without spread, or that the type leaves unset, fails nothing. It
records no statistic, so a group that adds no spread is a result. Its pool is
`manual` and builds on demand, from a file in the block's package or a scratch
package ([looks.md](../../looks.md#keeping-a-look)).

A look also has what a budget target of its own would have to build:

- a pool of its own that plans `monte_carlo(...)` before and after layout, of
  blocks, variants with child forms and sweeps' variants;
- `seeds` to choose samples;
- call ids by query, with each call's seed and status in `calls.arrow`;
- each measured call's fields in `figures.arrow`.

Its query in which every device varies plans the check's simulations at the
check's conditions. A session is the check's only where its whole request is: a
transient's is, while an OP or AC session of the check may merge members that
the look doesn't plan ([Sessions and cache reuse](#sessions-and-cache-reuse)).
Where a session is the check's, the build maps paths and a cache holds it, the
cache answers it ([looks.md](../../looks.md#what-a-look-builds)).

## The model

### A group is a query

A budget simulates one measure, at one set of conditions and samples, in a query
for each group. Each query's `monte_carlo(...)` states which devices vary:

- **Neither keyword:** every device varies, as in the check's samples.
- **`only = ["DUT/MFP", "DUT/MFN"]`:** only the devices at or under these paths
  vary; every other device gets no draw (its `mm_*` are 0).
- **`without = ["DUT/XC"]`:** every device varies but those at or under these
  paths.
- **`only = []`:** no device varies, on the mismatch model set: the matched
  baseline.

`only` and `without` together are refused, and so is `without = []`, which says
what leaving the keyword out says.

Each unit's draw is a hash of the seed and its identity
([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
"Mismatch is dealt by device"). A mask decides only which devices draw, so seed
k of every query deals each device that varies in it the values that the check's
seed k deals it. The queries pair seed for seed.

Two kinds of group answer different questions:

- **Isolated (`only`):** the spread that group g makes alone,
  `dy_g(k) = y_g(k) - y_0(k)` against the baseline `y_0`. Groups that are
  disjoint, together with their complement (`without` of their union), take
  every varying device exactly once. With such a cover, the residual

  ```text
  r(k) = dy_full(k) - sum_g dy_g(k)
  ```

  checks finite-sample linear superposition seed by seed.

- **Leave-one-out (`without`):** every device varies but group g's. This is
  needed for **closed-loop or nonlinear** blocks. On the downstream comparator,
  the first stage (`XA`) has 24–29 mV of raw offset that drives the charge
  pump's body capacitors down hundreds of millivolts during cancellation.
  `only = ["DUT/XC"]` evaluates the pump near zero offset (`vbp ≈ vbn ≈ vdd`, at
  a different first-stage time gain and overlap). `without = ["DUT/XC"]` keeps
  `XA`'s full excursion active and measures:

  - the **spread without g**, `sigma(y_without_g)`: the spread with group g
    matched perfectly. On finite samples or under anti-correlated nonlinear
    cancellation it can exceed `sigma(y_full)`.
  - the **marginal effect**, `d_g(k) = y_full(k) - y_without_g(k)`: what g adds
    at the full mismatched operating point.

Where a group's isolated spread `sigma(dy_g)` and its marginal `sigma(d_g)`
diverge, the circuit may couple the groups nonlinearly or through its operating
point, or the measure may resolve its figure too coarsely for the two to agree,
as the StrongARM's offset scan does in steps of 2 mV
([looks.md](../../looks.md#a-mismatch-budget)).

### Paths

A mask's paths are testbench paths, as a look's terms write a net inside the
block, `DUT/tail` ([looks.md](../../looks.md#a-net-that-the-type-doesnt-probe)),
and as a draw's identity begins (`DUT/X1/M1#3:vth0`):

- `DUT/MFP` is a device of the block under test.
- `DUT/XC` is a placed child, and every device under it.
- `DUT/XC/MFP` is a device of a child.

A fixture's devices are named under their element: the buffer's bench places a
`driver(dut())` copy of the buffer as `XDRIVER`. So a group takes a fixture's
devices only where it names them, and `without` of the block's groups' union
takes the fixture's devices with the rest.

A path is a reference
([names_and_terminals.md](names_and_terminals.md#references), the crate
`circuit_references`): instances' names, outermost first, each followed by `/`,
then a device's or an instance's name. A pin's form (`DUT/M1.d`) names a
terminal, not a device, and a group's (`DUT/M1+M2`) members are written as paths
of their own, so both are refused, as a text of no form is, in the references'
words. The reader sorts the paths, and refuses a path given twice and a path
under another path of the same list.

A path that names no instance or device of the testbench is refused by the
compile action ([Compiler boundary contract](#compiler-boundary-contract)), so a
typo in `only` can't deal nothing, and one in `without` can't deal everything. A
path naming a device that draws no mismatch, such as a diode or a cell that
doesn't vary, is accepted, so a group can name a device by its role. `only` that
selects no device that varies is refused: `only = []` is the baseline. `without`
that leaves no device varying deals none, as `only = []` does.

After layout, the same paths name the same devices. An extracted module's paths
are checked against the schematic that it carries (`Annotated.schematic`), and
its units say which of its cards vary. A mask may not split a pool, the PDK
passives or diodes of one key, whose cards mismatch dealing gives to its devices
in path order rather than by their places
([Compiler boundary contract](#compiler-boundary-contract), item 6).

### Seeds and the baseline

A query's `seeds` choose the samples that its pool plans
([looks.md](../../looks.md#seeds)). Every query of one budget but its baseline
keeps the same samples, so that each seed has each group's call.

The baseline deals nothing. Where the bench reads nothing of a sample's number,
its samples are alike, so it can keep one, `seeds = [1]`: one call for each
condition, whose figure the script reads as `y_0` at every seed. Its session is
still the PDK's chunk of seeds that holds seed 1, eight seeds on `gf180mcuD` and
`sky130A`, which the solver runs whole: `seeds` chooses the calls, not the seeds
that a session runs ([Sessions and cache reuse](#sessions-and-cache-reuse)). A
bench whose fixture or measurement parameters read `condition().sample` gives
each seed its own baseline. Its baseline query keeps every seed, and the script
subtracts `y_0(k)` seed by seed. No checked-in bench reads `condition().sample`.

The baseline runs on the mismatch model set with the same per-instance cloning,
`par` unit counts and stress read-back as the masked queries
([Netlister](#netlister-par-provenance-and-stress-read-back)). Small numerical
differences between the ordinary and mismatch model sets therefore can't enter
`r(k)`.

### Reading a budget

A look's `calls.arrow` gives each call's query, call id, measure, condition
index, `seed` and `status`. `figures.arrow` gives each measured call's fields,
each with its value and unit, by query and call id, with no seed
([looks.md](../../looks.md#the-tables)). The queries of one budget state the
same conditions, so a condition has one index in all of them. A script that
`<name>_python` runs ([looks.md](../../looks.md#name_python)):

1. starts from the rows of `calls.arrow` of the budget's measure, `runs`, and
   left-joins, on query and call, the rows of `figures.arrow` of the fields that
   the figure reads, so that a failed call, which has no figures, keeps its row;
2. pairs the calls by condition index and seed across the queries;
3. computes each sample's figure from those fields as the expectation writes it,
   such as the charge pump's `vbp.at[2] - vbp.at[1] - (vbn.at[2] - vbn.at[1])`.
   A sample has no figure where its call's `status` isn't `measured`, or a field
   that the figure reads is absent or null; a field that the figure doesn't
   read, as the comparator's `loop_gain`, matters to nothing;
4. computes the budget's figures from them.

Every standard deviation, variance and covariance below is of at least two
paired values and divides by `N - 1`. A share whose denominator is 0 is
undefined, and the script reports it so, beside the spreads and the residual,
which stay defined.

| Figure | Definition | Notes |
| -- | -- | -- |
| Full spread | `sigma(y_full)`, times the expectation's factor | At the check's samples and conditions, the check's estimate; its 95% bound is the check's report's |
| Isolated spread | `sigma(dy_g)`, and the mean shift `mean(dy_g)` | Equals `sigma(y_g)` where the baseline is alike at every seed; the mean shift surfaces second-order rectification |
| Isolated share | `sigma(dy_g)^2 / sum_j sigma(dy_j)^2`, over a cover | Undefined where `sum_j sigma(dy_j)^2` is 0. Never over `sigma(dy_full)^2`: on 8–40 samples, cross terms make the two differ even in a linear circuit |
| Projection share | `cov(dy_g, dy_full) / var(dy_full)`, over a cover | Undefined where `var(dy_full)` is 0. Can be negative or above 100%; the shares sum to `1 - cov(r, dy_full) / var(dy_full)`, so read them beside the residual |
| Residual | `max_k abs(r(k))`, `rms(r)`, and `sqrt(sum_g sigma(dy_g)^2)` against `sigma(dy_full)` | Separates finite-sample cross terms from nonlinearity |
| Spread without g | `sigma(y_without_g)` | `0` where g covers every varying device and the baseline is alike at every seed |
| Marginal effect | `sigma(d_g)` and `rms(d_g)` | g's effect at the full mismatched operating point |

A call that failed has no figures, and a measured call that left a field unset
gives no figure of it. A script reports each group's seeds without a figure and
leaves out every budget figure that needs one, rather than dropping the seed
from one group alone, which would break the pairing.

## Compiler and simulation semantics

### Two cell sets: pool cells and varying cells

Extraction and mismatch dealing use two related but distinct cell sets
([block_under_test.rs](../../../ledare/spec/dut/block_under_test.rs),
[places.rs](../../../ledare/spec/dut/places/places.rs),
[netlister.rs](../../../ledare/toolbox/ngspice/compile/netlister.rs)):

- **Pool cells:** `facts.mismatch_cells` with every loaded mismatch estimate's
  cell, declined estimates included. `places::units` builds `Unit` assignments
  and passive pools over these.
- **Varying cells:** `facts.mismatch_cells` with the cells of the active,
  non-declined loaded mismatch estimates. The deck compiler deals draws only to
  devices whose cell is one of these.

Whether `only` selects a device that varies, and whether `without` leaves none,
are decided on varying cells. The pool-split check doesn't build pools of its
own: it takes the extracted block's, which `Annotated.pools` gives of every PDK
passive and diode, whatever its cell
([Compiler boundary contract](#compiler-boundary-contract), item 6).

### Proto: `ledare.sim.MismatchMask`

Add an optional mask field to `Condition` in
[compile.proto](../../../ledare/sim/compile/compile.proto):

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
  // Testbench-rooted references to instances or devices ("DUT/XC",
  // "DUT/MFP"): each part an instance's name and the leaf a device's or an
  // instance's (circuit_references), strictly sorted, with no path under
  // another. Must be non-empty.
  repeated string paths = 1;
}
```

A look's `only = []` is `none = true`. Testbench-rooted paths keep
`ledare/sim/compile` free of any dependency on `//ledare/spec`.

### Compiler boundary contract

Step 1 holds every compiler caller, not only a look's pool, to one contract in
`adapt.rs`, `deck.rs` and `netlister.rs`:

1. **Preconditions:** `mismatch_mask` is refused if `!condition.mismatch` or
   `condition.sample == 0`.
2. **Well-formed `oneof`:** a `MismatchMask` with unset `kind`, `none = false`,
   or empty `only.paths` / `without.paths` is refused.
3. **Canonical path syntax:** every path in `only.paths` or `without.paths` is a
   reference whose parts are instances' names and whose leaf is a device's or an
   instance's name (`circuit_references`'s `Reference::parse`, of an identifier
   leaf that `is_name` holds; a pin's or a group's form is refused), and the
   list is strictly sorted with no duplicates and no path under another path of
   the list.
4. **Existence against the full schematic tree:** the compiler walks the
   testbench's instance and device paths. For a schematic module it walks
   `Body::Netlist`. An extracted module's `Units` record only devices of pool
   cells (`places::units`), so a nominal-only device or child has none. So
   wherever an extracted module carries `Annotated.schematic`, as every Ledare
   extracted block does, the compiler checks instance and device paths against
   that schematic under the placement's testbench prefix, and uses `Units`,
   filtered by varying cells, only to decide which devices can draw. A path that
   matches nothing is refused. Under this rule, a group naming both a varying
   device and a nominal-only device passes alike before and after extraction.
5. **Selection emptiness:**
   - `none = true` succeeds with 0 draws.
   - `only` that selects no device of a varying cell is refused.
   - `without` that excludes every device of a varying cell succeeds with 0
     draws, as `none = true` does.
6. **Whole passive pools after extraction:** `places::units` deals a pool of
   several passives' cards to its devices in path order. It doesn't read the
   places that `Pool.placed` gives a terminal's reading, so a mask that took
   some of a pool's devices and left others would vary cards that aren't theirs.
   Every Ledare extracted block's `Annotated` carries `pools`
   ([compile.proto](../../../ledare/sim/compile/compile.proto)'s `Pool`, built
   by `places::pools`): each key's schematic devices by their paths in the block
   and its cards, of every PDK resistor, capacitor and diode, whatever its cell.
   - Wherever `mismatch_mask` is `only` or `without` on an extracted module
     (`Body::Cards`), the compiler takes each pool of several devices under each
     placement of the module, its devices' paths under the placement's prefix,
     and refuses a mask that selects some of them and excludes others, naming
     the pool's devices and its key. A pool of a cell that doesn't vary is held
     alike, though splitting it would change no draw: a rule of pools taken
     whole is simpler to state than one that depends on cells.
   - A direct compiler caller may supply `Body::Cards` and `Units` without
     `Annotated.schematic` or `pools`. Without the schematic, the compiler
     checks that module's paths against `Units` alone; without pools, it can't
     detect a pool split. Every Ledare extracted block carries both, so a look's
     pool always gets the full contract.
   - A pool of one device, as the charge pump's `C1` on `vbp`/`vss` and `C2` on
     `vbn`/`vss`, is unaffected before and after layout.
   - Devices of one key under different instances are one pool: a decoupling
     capacitor of a placed child and one of its parent of the same cell and size
     on the same supplies can't be split by a mask. The refusal names them.

### Netlister, `par`, provenance, and stress read-back

In [netlister.rs](../../../ledare/toolbox/ngspice/compile/netlister.rs),
`Mismatch` carries `mask: Option<MismatchMask>` with
`is_selected(&self, full_device: &str) -> bool`. It is an exact match, or a
prefix followed by `'/'`, for `only` and `without`; `false` for `none`; `true`
with no mask.

Where `!self.is_selected(full_device)`:

1. **Extracted card and cell validation stays unconditional.** In
   `Mismatch::deal`, every extracted card's `Unit` lookup, cell match and
   varying or declined check runs whatever the selection. Only `Dealer::deal`
   and the `mm_<param>` emission are skipped; a masked-out varying device never
   triggers the `"which the PDK doesn't list as varying"` refusal.
2. **`par` unit counts stay.** For a masked-out passive, `Mismatch::params`
   skips `Dealer::deal` and omits `mm_<param>`, which
   [mismatch_models.py](../../../ledare/toolbox/ngspice/models/mismatch_models.py)
   defaults to `0`, and still emits `par=<n>`. The subcircuit card then matches
   an unmasked run's in everything but the zeroed draw.
3. **Placement-aware provenance.** `Dealer::estimates` and `Dealer::added`
   record only cells dealt to selected devices. `Mismatch::note_declined` walks
   modules by module name, without placement paths. Under a mask, a walk by
   placement replaces it, or the compiler records declined estimates during
   emission where `full_device` is in hand. Either way, a declined cell is
   attributed only where a selected placement carries it.
4. **Per-instance cloning and stress read-back.** Per-instance cloning stays as
   it is, so `stress_scale` keys and `origins` are those of a full sample. The
   read-back of what ngspice simulated of the stress negates every dealt value
   through `ledare_sign` (`words/lines.rs`, `compile/readback.rs`). An excluded
   device has no draw in either sign's pass, and a selected one negates
   symmetrically, so the read-back verifies selected and excluded stressed
   MOSFETs alike.
5. **Meters and readings.** A look's meters of a terminal's current carry pins
   up through copies of modules named by their content, and keep instances' and
   devices' names (`Simulation.meters`), and a reading of a voltage adds saves
   alone. A mask selects by a device's full path, so it selects in a metered or
   read simulation the devices that it selects in one without them, and deals
   them the same draws.

### Sessions and cache reuse

Bazel's solver cache hits only where a session's final `SessionRequest` bytes
are identical under the same solver action inputs: the model set, the solver
binary and its inputs
([decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel)).
A sample's session is its PDK's chunk of seeds that holds it, whichever samples
a query keeps ([looks.md](../../looks.md#a-query-of-the-looks-own)), and the
solver runs every seed of the chunk. The mask is an input of the compile action.
It reaches a session's final request only through the deck that it compiles, as
the final request holds the deck, its `.spiceinit` and its outputs (`batch.rs`).
A look's meters, saves and readings change a request too, though not its draws
([Netlister](#netlister-par-provenance-and-stress-read-back), item 5), so what
follows of the check's requests holds of a query that has none of them, as a
budget's queries, which read the type's fields, have none.

- **Analyses that share no session (`Tran`, `Dc`, `Noise`):** `deck::shares` is
  false, so each chunk of seeds is a session of its own:
  - The unmasked query's requests are the check's, at the check's conditions.
    Where the build maps paths and a cache holds the check's sessions, a cache
    answers them.
  - Editing group B's paths changes no other query's requests.
  - Masks that deal alike compile to one deck, and their requests deduplicate by
    `deck::request_digest`: `without` of every varying device and `only = []` on
    the same seeds, or, of a fixture with two varying devices, `only` of one and
    `without` of the other.
- **Analyses that share sessions (`Op`, `Ac`):** `deck::shares` is true, and
  `batch.rs` merges a stage's fresh members that share a `preparation_merge`
  key, which hashes their shared deck lines (the `.subckt` prefix), the seed
  seams and `.spiceinit`. Masks that deal differently bind different `mm_*` in
  their `.subckt`s, so their members never merge. Masks that deal alike compile
  to the same shared lines, so their members can merge. Editing group B
  therefore changes another query's session only where B comes to deal as that
  query does, or stops doing so. The unmasked query shares the check's session
  only where its merged members are the check's, which `<name>_plan` reports
  ([looks.md](../../looks.md#a-query-of-the-looks-own)).

## The look's part

- **The reader and printer.** `look_read.rs` binds a query's `monte_carlo(...)`
  with `only` and `without` beside `samples`, each a list of string literals.
  The format's `MonteCarlo` message
  ([format.proto](../../../ledare/spec/format/format.proto)) gains the mask, and
  the printer writes it after `samples`, its paths sorted.
- **A spec refuses it.** The spec's reader binds `monte_carlo(...)` with
  `samples` alone. It refuses `only` and `without` in words that point to a
  look, as it refuses a look's other words.
- **Lowering and planning.** `spec_lowered`
  ([lowered.rs](../../../ledare/spec/runner/lowered.rs)) carries the
  population's mask to the lowered test's measure. The planner
  ([plan.rs](../../../ledare/spec/runner/plan.rs)) sets it on each sample's
  condition. The runner's `conditions::Condition` gains it, and
  `Condition::proto` writes `mismatch_mask`. A check's populations carry none,
  so its plans and requests are unchanged byte for byte.
- **`<name>_check`** holds the paths' syntax. It plans the first round but
  compiles nothing, so whether a path names a device is the compile action's
  check, when the look's pool builds.
- **`<name>_plan`** lists each call and first-round session as it does now, with
  the mask among a call's condition as simulated. `calls::chosen_calls`
  (`ledare/spec/look/calls.rs`), which rebuilds each call's condition as
  simulated apart from the planner, gains the mask too.
- **The tables** need no new column: the query names the group.
- **A `_library` target.** `ledare_look` names the block's checks, its check's
  pool and its post-layout targets from `block.name` (`checks_name`,
  `ledare/look.bzl`). The block's macro declares them under the block's name, so
  a look of `:charge_pump_library` finds none today. Step 2 resolves a
  `_library` target's companions by the block's name, so that a budget of an
  unfinished block, a primary use, builds.

## Worked examples

### Charge pump, by isolated groups

`skew_budget.look`, beside the charge pump's `BUILD.bazel` (each query's `doc`
is left out here):

```python
look(
    queries = {
        "full": query(
            simulate = [runs := monte_carlo(bench().aligned, samples = 40)],
        ),
        "matched": query(
            simulate = [runs := monte_carlo(bench().aligned, samples = 40, only = [])],
            seeds = [1],
        ),
        "feet": query(
            simulate = [
                runs := monte_carlo(bench().aligned, samples = 40, only = ["DUT/MFN", "DUT/MFP"]),
            ],
        ),
        "first_gates": query(
            simulate = [
                runs := monte_carlo(
                    bench().aligned,
                    samples = 40,
                    only = ["DUT/MNSN", "DUT/MNSP", "DUT/MPSN", "DUT/MPSP"],
                ),
            ],
        ),
        "caps": query(
            simulate = [
                runs := monte_carlo(bench().aligned, samples = 40, only = ["DUT/C1", "DUT/C2"]),
            ],
        ),
        "rest": query(
            simulate = [
                runs := monte_carlo(
                    bench().aligned,
                    samples = 40,
                    without = [
                        "DUT/C1",
                        "DUT/C2",
                        "DUT/MFN",
                        "DUT/MFP",
                        "DUT/MNSN",
                        "DUT/MNSP",
                        "DUT/MPSN",
                        "DUT/MPSP",
                    ],
                ),
            ],
        ),
    },
)
```

```starlark
ledare_look(
    name = "skew_budget",
    src = "skew_budget.look",
    block = ":charge_pump_library",
    pdk = "gf180mcuD",
    plans = True,
)

ledare_look(
    name = "skew_budget_postlayout",
    src = "skew_budget.look",
    block = ":charge_pump_library",
    pdk = "gf180mcuD",
    plans = True,
    postlayout = True,
)
```

`bazel run :skew_budget_python -- skew_budget.py` builds the schematic's tables
and runs the script on them. The `_postlayout` target does the same on the
extracted netlist. `full` plans the check's 40 samples of `aligned`, a transient
whose sessions merge nothing, so its requests are the check's: where the build
maps paths and a cache holds the check's sessions, a cache answers them. The
four masked queries solve 40 samples each, in their PDK's chunks of seeds, and
the baseline one chunk. The script computes each sample's skew from the four
`signals` fields, then the isolated spreads, the shares over the cover of
`feet`, `first_gates`, `caps` and `rest`, and the residual. Comparing the two
netlists' tables shows how each group's spread moved from schematic to
extracted. If the residual grows after layout, the same file with `without`
queries added shows the interactions.

### Comparator, by leaving each child out

The comparator's `mismatch` test runs 12 samples at each of 8 codes. A budget of
`residual_offset_sigma` at one code states that code's condition in each query's
`conditions`, and leaves each placed child out in turn:

```python
code = (
    sweep("g2", q("1 1"))
    * sweep("g1", q("1 1"))
    * sweep("g0", q("1 1"))
    * sweep("common_mode", q("0.9375 1"))
)

look(
    queries = {
        "full": query(
            simulate = [runs := monte_carlo(bench().cancelled, samples = 12)],
            conditions = code,
        ),
        "without_pump": query(
            simulate = [runs := monte_carlo(bench().cancelled, samples = 12, without = ["DUT/XC"])],
            conditions = code,
        ),
        "without_first_stage": query(
            simulate = [runs := monte_carlo(bench().cancelled, samples = 12, without = ["DUT/XA"])],
            conditions = code,
        ),
        # ... one for each of XS and XL
    },
)
```

`without_pump` keeps `XA`'s raw offset driving the cancellation, so
`d_XC(k) = y_full(k) - y_without_pump(k)` is the pump's share at the real
excursion. The type extracts every field of each call; the script reads the
`offset` field of measure `runs` and ignores the rest.

## Where the code stands

Read at commit `7be21b111`.

- **Compiler input
  ([compile.proto](../../../ledare/sim/compile/compile.proto)).** `Condition`
  holds `sample` (6), `mismatch` (7), `process` (8) and `session_seeds` (12),
  and has no device filter; field 13 is free. `Annotated` carries `units` (3),
  `schematic` (5), `pools` (7) and `pins` (8).
- **Mismatch dealing (`ledare/toolbox/ngspice/compile/`).** `Mismatch`
  (`netlister.rs`) implements `Sample` for schematic devices (`spice_writer.rs`,
  passing `identity = "{prefix}{device}"`) and for extracted cards
  (`Mismatch::deal`, passing `full_device = "{prefix}{unit.device}"`).
  `Mismatch::note_declined` walks modules by module name, without placement
  paths. `mismatch::normal` hashes each unit's normal from `(seed, identity)`,
  and `Draw::value` combines a device's units' normals, rounded to 12
  significant digits. `mismatch_models.py` defaults an omitted `mm_<param>` to
  `0`. The stress read-back's sign passes are `words/lines.rs`'s `SIGNS`.
  `Simulation.meters` and `Simulation.readings` ([looks.md](looks.md) and
  [names_and_terminals.md](names_and_terminals.md)) copy modules or add saves,
  and keep instances' and devices' names.
- **Sessions (`ledare/toolbox/ngspice/`).** `deck::shares` merges sessions for
  `Op` and `Ac` analyses alone; `preparation_merge::key` (`merge/lib.rs`) hashes
  the shared deck prefix, seams and `.spiceinit`; `batch.rs` merges a stage's
  fresh members of one key. `adapt.rs`'s `pdk_session_seeds` gives a sample the
  PDK's chunk of seeds that holds it.
- **Passive pools ([places.rs](../../../ledare/spec/dut/places/places.rs)).**
  `places::units` builds passive pools over `facts.mismatch_cells` and every
  loaded estimate's cell, and deals a pool's cards to its devices in path order.
  `places::pools` keys every PDK resistor, capacitor and diode of an extracted
  block's schematic, of every cell, with the cards of its key, and
  `block_under_test.rs` gives them to the compiler as `Annotated.pools`, each
  pool's devices by their paths in the block.
- **References ([references.rs](../../../ledare/circuit/references.rs)).** The
  crate `circuit_references` (`//ledare/circuit:references_rust`) parses a
  reference's parts and its leaf's form, an identifier, a pin's or a group's,
  and refuses a text of no form in words that show the forms.
- **Looks.** `look_read.rs` binds a query's `monte_carlo(...)` with `samples`
  alone, as the spec's reader (`read.rs`) does, into the format's
  `MonteCarlo { samples, place }`. `spec_lowered` lowers a query that simulates
  to a test with no expectations, which `plan.rs` plans with each sample's
  condition from `conditions::monte_carlo`, `mismatch = true`, and
  `Condition::proto` crosses to the compiler. A look's own pool is a spec pool's
  rule given the look (`ledare/spec/simulation.bzl`). `ledare_look`
  (`ledare/look.bzl`) takes a block target with a spec, and names the block's
  checks and pools from the target's name (`checks_name`); an unfinished block's
  macro declares its block as `<name>_library` and `<name>` as a target that
  refuses its users (`ledare/ledare.bzl`). `calls::chosen_calls`
  (`ledare/spec/look/calls.rs`) rebuilds each call's condition as simulated for
  `<name>_plan`.
- **By hand.** Each ngspice PDK's `ngspice_session_deck` lists a pool's
  sessions, writes one's deck and runs it with the bundled ngspice
  ([simulations.md](../../simulations.md#running-a-sessions-deck-by-hand)).

## Steps

Each step lands on its own with every existing test passing, and changes no
existing simulation request, session digest or spec report. The proposal of
2026-12-11 had a first step that factored the passive pools out of `places.rs`
for the compiler; `Annotated.pools` gives the compiler them, so that step is
gone.

1. **`MismatchMask` in `compile.proto` and the ngspice compiler.** Add
   `MismatchMask` and `PathList` to `ledare/sim/compile/compile.proto`, thread
   them through `adapt.rs`, `deck.rs` and `netlister.rs`, and enforce the
   [compiler boundary contract](#compiler-boundary-contract). Unit tests in
   `netlister_tests.rs`, `deck_tests.rs` and `batch_tests.rs`, and end-to-end
   ngspice tests on `sky130A` and `gf180mcuD`, show:

   - with no mask, final `SessionRequest`s, session digests and spec reports
     unchanged byte for byte;
   - each active device's draws equal to an unmasked deck's, bit for bit;
   - a `none = true` deck at one seed matching a `without` of every varying
     device;
   - a group of a varying device and a nominal-only device (a diode or a cell
     that doesn't vary) accepted alike on schematic and extracted modules, and a
     typo refused;
   - a path of a pin's or a group's form refused in the references' words;
   - a mask that splits a pool of several devices of an extracted module
     refused, naming the pool's devices, and one that takes the pool whole
     accepted;
   - a mask selecting one of several `per_instance` copies;
   - `gf180mcuD`'s stress read-back verified in both sign passes, of selected
     and of excluded stressed MOSFETs;
   - a transient cohort whose unmasked requests equal the check's and whose
     other groups' requests don't change when one group's paths do;
   - an OP or AC cohort in which masks that deal differently never merge into
     one session, and masks that deal alike (`only` of one device and `without`
     of the other, in a fixture with two varying devices) compile to the same
     shared lines.

   Record the mask in the decisions (below).

2. **`only` and `without` on a look's `monte_carlo(...)`.** The reader, the
   printer and the format's `MonteCarlo` message; the spec reader's refusal;
   lowering; the runner's condition and its proto; `calls::chosen_calls`; and
   `ledare_look`'s resolution of a `_library` target's companions. Tests:

   - the reader's and printer's round trip and refusals (both keywords,
     `without = []`, a duplicate, a path under another, a path's syntax), and a
     spec's refusal of either keyword;
   - `spec_lowered` and the planner: a masked population's conditions carry the
     mask to the compiler. A check's plans are unchanged: `pool_gate list` on
     main in the default scope, and on the step's head in the same scope less
     the step's new look pools (`-//<package>:<pool>`, which its query
     subtracts, and which main, lacking those targets, couldn't resolve), then
     `pool_gate compare` of the two listings, which fails on any pool added or
     removed. The look tests below cover the new pools;
   - in `ledare/tests/look_test`, cheap enough for `//...`, a look of a fixture
     with two varying devices: a full query, a baseline at `seeds = [1]` and
     another at every seed, each device alone, and `without` each. The test
     reads the tables and shows the one-seed baseline's single call for each
     condition, the every-seed baseline's equal figures, each device alone
     equal, seed for seed, to `without` the other, as the two deal alike, and,
     of a measure whose analyses share no session, so that the check merges
     nothing into them, the full query's sessions in the check's first round;
   - a look of an unfinished block's `_library` target through the public macro,
     of the schematic and with `postlayout = True`.

   Record the look's part in the decisions (below).

3. **A budget in the guide.** Document a budget in [looks.md](../../looks.md),
   in a section of its own with a checked example of the StrongARM's offset: the
   input pair (`DUT/M1`, `DUT/M2`), the latch (`DUT/M3` to `DUT/M6`), and the
   rest, by `without` of their union, beside the full query and the baseline.
   The example is held by its `_check` and the guide's `guide_test`, with a
   `manual` script that reads its tables. Point to it from
   [simulations.md](../../simulations.md#populations), and mark this proposal
   implemented.

## What it changes of the decisions

- **[decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#the-simulator)
  and
  [ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator)
  (step 1):** extend *"Mismatch is dealt by device"* with `MismatchMask`
  (`only`, `without`, `none`) on `Condition`, keeping each seed's draws, `par`,
  stress read-back and whole extracted passive pools.
- **[decisions/specs.md](../../internal/decisions/specs.md#monte-carlo-statistics)
  (step 2):** a look's `monte_carlo(...)` may say which devices vary, and a
  spec's may not, for the reasons in [Why a look](#why-a-look). The look entries
  on a query that simulates gain the mask, and so do the entry on a look's file
  (*"A look is a third kind of file of the format's, ..."*), which gives looks
  the spec's `monte_carlo(...)`, and the condition protocol's (*"A condition
  crosses as every field of `Condition` in `CompileInputs.calls`, ..."*).
  *"Monte Carlo statistics are checked by their confidence bounds"* and
  qualification's zero-spread refusal are unchanged.

## Decided

- **Build on looks (2026-12-11).** A look's own pool, seeds, ids and tables
  replace the budget target, its rule kinds, its plan manifest and its report
  that the proposal of 2026-12-08 set out.
- **The budget's arithmetic is a script's.** Ledare's part ends at the tables
  ([Not proposed](#not-proposed)).
- **Testbench paths.** A mask's paths are written as a look's terms are, from
  the testbench, so a fixture's devices are named and never implied.
- **`only = []` is the baseline**, with no word of its own; `without = []` is
  refused.
- **Enforced sub-budgets are deferred.** Partial-mismatch tests stay out of
  qualifying `.spec` files; revisit only if real projects hit coupled child
  allocations that block-boundary specs can't hold.

## Not proposed

- **`only =` / `without =` inside a `.spec`'s `monte_carlo(...)`.** See
  [Why a look](#why-a-look).
- **A budget table built by Ledare.** It would evaluate the expectation's
  per-sample figure over a look's calls with the runner's evaluator, and the
  statistic and its arithmetic with the core's (`bounds::arithmetic`), into a
  declared output beside the check's bound and limit. A script restates the
  figure by hand instead. That is simple for the charge pump's four fields and
  the comparator's `runs.offset`. Revisit when a real budget's expectation reads
  derived values, a reference measure, a reduction over conditions or a
  geometric statistic that a script gets wrong.
- **A budget target of its own** (`ledare_mismatch_budget`, with its own rule
  kinds, plan manifest, per-call error file and report). A look's pool, ids and
  tables do its work.
- **Per-call error isolation across a search's rounds.** A look's pool keeps a
  check's rounds: a type's refusal of a call is recorded in `calls.arrow`, and
  what fails a check's round fails the look's.
- **Groups made for the author** (`rest`, `fixture`, one per placed child). A
  look writes each group, and the complement is `without` of their union.
- **Defaulting to every top-level device on flat blocks.** Multiplies solver
  cost by device count (~50x on `charge_pump`) and misses multi-device
  functional groups.
- **Regressing full-MC samples against individual deviates.** With 8–40 samples
  and 50–200+ device parameters, linear regression is underdetermined and noisy.
- **Nominal 1-sigma finite-difference sensitivity (blind flat-block Pareto
  ranking).** Subset Monte Carlo serves hypothesis testing and hierarchical
  budgeting (3–8 groups), not blind screening of 50 unknown devices in a leaf
  block. If blind ranking becomes a recurring workflow, a separate
  finite-difference sensitivity diagnostic (analogous to `gradients`, 1–2
  simulations per device or symmetric pair rather than `N` Monte Carlo samples)
  is the right companion tool, kept separate because it assumes local smoothness
  and does not handle closed-loop or thresholded circuits.
- **Per-parameter splitting (`vth0` vs `k` / `toxe`) inside a device.**
  Parameter names are PDK-specific (`mm_mis_vth`/`mm_mis_k` on `gf180mcuD`
  versus `mm_vth0`/`mm_toxe`/`mm_voff`/`mm_nfactor` on `sky130A`), which would
  leak PDK internals into a look's file.
