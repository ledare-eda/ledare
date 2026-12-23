<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Sweeps

A sweep checks many variants of a block's parameters against its spec at once:
for each variant, the schematic's spec tests and, if the block has a layout
generator, its layout, the sign-off checks, DRC, LVS, extraction and the spec
tests on the extracted netlist. Use it to explore sizing, to see what a change
costs post-layout, and to find what limits a block, before committing a change
to its parameter files.

A sweep is a BUILD file: `ledare_sweep`, which `@ledare//ledare/sweep:sweep.bzl`
gives any package of any module that uses Ledare, to sweep a block that the
package can see, for instance from a git-ignored package, as this repository's
`scratch/` is. The examples here sweep this repository's blocks, which its own
packages alone can see; a module sweeps its own blocks the same way. It needs no
setting beyond those that the project template's `.bazelrc` marks required; of
its others, the two lines of path mapping share a session's simulation across
pools, stages and sweeps through a disk or remote cache, and a project made from
the template before it set them sets them itself
([simulations.md](simulations.md#bazel-ownership-and-caching)), and
`--incompatible_check_testonly_for_output_files` holds a sweep's output files to
its `testonly` ([A sweep's targets](#a-sweeps-targets)). It makes a variant of
the block for each variant, `<name>_<variant>`, with every check of the block at
it, which are the block's own targets, so that Bazel caches each variant's
checks, runs them as it runs a block's, one CPU each, as many at once as
`--jobs` allows, and builds again only what an edit changes. A solver session is
keyed by its request, so a variant simulates only the sessions that no variant,
block or earlier build simulated before. A sweep's variant is a point to
compare; a size that a parent uses is a declared variant, `ledare_variant`,
whose whole suite `bazel test` runs (see "Variants" in
[writing_a_block.md](writing_a_block.md#variants)).

## Quick start

Write a package's BUILD file, here `scratch/sweeps/inverter/BUILD.bazel`:

```python
load("//ledare/sweep:sweep.bzl", "grid", "ledare_sweep")

# The inverter's widths on gf180mcuD: a 2 x 2 grid of NMOS and PMOS widths,
# each variant checked through layout as the block is.
ledare_sweep(
    name = "widths",
    block = "//blocks/inverter",
    pdk = "gf180mcuD",
    variants = grid(
        wn = [{"um": 1.0}, {"um": 1.2}],
        wp = [{"um": 2.5}, {"um": 3.0}],
    ),
)
```

and build it:

```sh
# Every report of every variant, each a top-level target of its own, built
# whatever another does: `--keep_going`, as a report may fail.
bazel build --keep_going --build_event_json_file=/tmp/widths.json \
  //scratch/sweeps/inverter:widths

# The table of what built, each failure in its variant's row, read from the
# build's event file by the sweep's own targets.
bazel run //scratch/sweeps/inverter:widths_table -- --events=/tmp/widths.json \
  --table=/tmp/widths.txt --record=/tmp/widths.txtpb

# Or, where every report built, the table and the record as build outputs,
# bazel-bin/scratch/sweeps/inverter/widths_all.txt and .txtpb.
bazel build //scratch/sweeps/inverter:widths_all
```

The table has a row per variant. The inverter on gf180mcuD at a width that no
target declares, its delay and area tests alone (`tests`, below):

```
variant  size µm  DRC  LVS  sym  match  em  signoff  volts  area                 delay            energy         energy_budget
wide     3.5x8.4  0    ok   -    -      ok  2        2      29.6um^2 / 29.6um^2  52.8ps / 59.1ps  184fJ / 208fJ  187fJ / 211fJ
```

Each cell is the expectation's worst value over all the spec's conditions,
before and after layout (schematic / post-layout). `2ns!3` means it fails at
three conditions, also where the block lists the expectation under `postlayout`,
as a sweep doesn't read the block's exceptions file. A floor's cell, such as
`energy`'s, is its least value, nearest its limit. Under the table are its
legend and the sentences of what the reports rest on: the cap on the supplies
that a test or a measurement's own condition states, the mismatches and the
stress of Ledare's choosing, and the estimates of a check's figures that a
column counts against.

## The columns

DRC is the number of violations, of every deck that DRC's action runs, an
antenna's among them, listed or not; LVS must say `ok` for a post-layout result
to appear. `sym` says whether the mirror images of nets have the same parasitics
and the members of matched groups what their levels' parasitic rules ask for
(`ok`, or how many parasitics differ, `2 off`, how many rules the groups fall
short of, `1 short`, and how many the block leaves unchecked, `1 unchecked`,
such as the drops when its spec declares no DC state, or when no point of the
extraction tells the cards of members in parallel apart; `-` if nothing was
compared or left unchecked: the schematic has no symmetric or mirrored pairs,
and its groups' rules compared no members, as for groups of instances, which
aren't compared yet, or a group that asks for the coupling alone and is one
electrical element; a rule counts once, however many members its shortfall's
elements hold). A sweep doesn't read the block's exceptions file, so `short`
counts the shortfalls that the block lists too, which its symmetry test accepts.
The variant's symmetry report lists what differs, and for each group's rule the
worst comparison and those over their limits, with their values and limits.
`match` says whether the layout does what the levels of the schematic's matched
groups ask of it (see [Checks](layout.md#checks)): `ok`, or how many rules the
groups fall short of, counted over all groups, with those that its exceptions
file lists, and those of the blocks that the variant places, but not a placed
block's own shortfalls, which its own matching report has, the child variants'
that the sweep makes among them (see [Children](#children)); `-` if no group of
transistors is checked; `error` if the layout's fingers aren't the schematic's,
which the matching report explains (a variant's sizes can draw what no test
has). The matching report has each rule's value, so a sweep over layouts, chosen
by a parameter, shows what each one buys: how far apart a pair's centroids are,
how much of its gate area is under other nets' metal.

`em` says whether the layout's wires and cuts carry no more current than the
PDK's electromigration limits allow, as the block's electromigration test holds
them (see [Checks](layout.md#checks)): at every DC state and over every
activity's period that the spec declares, at the junction temperature and each
supply that its use states and every MOSFET corner with every passive corner. It
is `ok`, or how many of the nets' layers have a wire or a cut over its limit,
with those that the block's exceptions file lists; `-` if nothing was measured:
a spec that declares no DC state and no activity, as the CDAC's; `error` if the
check couldn't measure, which its report explains (a use that states no
lifetime, say). Its report has each net's worst wire and cut on each layer, with
their values against their limits and the state or activity, the condition and
the figure at which each is worst, so a sweep of a supply's width shows what
each width buys.

`signoff` and `volts` count what the block's sign-off test
(`:<block>_<pdk>_signoff`) would find, in two columns, by report family.
`signoff` is the checks of the variant's cell and circuit: the tap distance, the
well bias, the device sizes, the tap contacts, the contact coverage, the
redundant cuts, the matched cuts, the MOS capacitors' gate area, the
speed-critical fanout and the routing over resistors. `volts` is the checks that
read the electromigration check's simulations beside it (`voltages`,
`resistor_currents`, `preferred_resistor_currents`, `poly_currents`,
`narrow_poly`, `hot_carriers`, `diode_bias` and `high_voltage_wells` in
`:<block>_<pdk>_signoff`), at every condition that `em` simulates: each device's
terminals against the PDK's voltage figures, and each well on a net above the
PDK's voltage under its marker, at every DC state and over every activity's
period, each resistor's current per µm of its width at the DC states, against
the PDK's figure and against the current that it prefers, a guideline, each run
of poly's current per µm of its width at the DC states, against the PDK's
figure, and its width where its DC drop is critical, against a guideline's, each
MOSFET at its class's least length, against hot carriers' figures, a
guideline's, and each diode's forward bias, against its junction's figure, a
rule's. Each is `ok`, or how many shortfalls its checks find, as the block's
exceptions file keys them, with those that it lists, as `em` counts its own: a
hazard's item, `tap_distance: M3`; a node and the cause that put the voltages of
devices on it over their figures, `y: overshoot`, as a block lists them, or an
item that no node puts there, `core: supply`; a resistor; a net; a device and a
finding, `M3: V_DS`; a diode, `D1`, which no block lists. `volts` holds the
voltages to the block's own figure for a class's transients where its exceptions
file gives one (`transient_figure`), as its voltage test does, so that an item
within it counts nothing, and to Ledare's estimates whatever the block declines
or overrides of them. It is `-` if nothing was measured: no check ran, as the
PDK answers each unchecked (which the sign-off table doesn't list), or, for
`volts`, a spec that declares no DC state and no activity, which the sign-off
table rates Unchecked; and `error` if a check couldn't measure, which its report
explains (a use that states no lifetime, say). The inverter's 2 of `volts` above
are the hot carrier check's, `MN: V_DS` and `MP: V_DS`: each device, at its
class's least length, conducts above half of its class's most |V_DS|, Ledare's
rough estimate, as the block lists them.

A spec that measures its offset under gradients across the die gives what a
layout buys in the spec's own terms, the offset per unit of gradient, as columns
of the table like any other expectation, after layout, as the check before
layout leaves the test to the check after it: `offset_per_threshold_gradient` in
µm (µV of offset per mV/mm) and `offset_per_current_factor_gradient` in µV per
%/mm.

## The variants

`grid` makes every combination of its fields' values, each variant named by its
fields and values, a quantity's unit with its number (`wn1p2um_wp3p0um`), so
that `grid(wn = [{"um": 1}, {"nm": 1}])` is two variants, `wn1um` and `wn1nm`;
two values that would still name one variant, as `True` and `"true"`, fail when
the BUILD file loads, naming both. `variants` also takes a dict from each
variant's name to the fields that it sets over the block's parameters on the
PDK, as `json.encode` gives them, as no attribute of a macro holds a nested
dict: `{"base": json.encode({}), "wide": json.encode({"wn": {"um": 1.5}})}`. A
variant's fields merge over the block's as a variant's file does (see
[writing_a_block.md](writing_a_block.md#build)): the fields that it sets replace
the base's, recursively into nested messages, a repeated field, a map and a
quantity whole, and everything else keeps the base's values. A sweep's variant
may set any field of the block's parameters, wherever the sweep's package is,
where any other variant outside its block's package may set only the fields that
the block exposes, `[(ledare.variant) = true]` on its parameters message's
fields: `{"l": {"um": 0.5}}` sweeps the inverter's length too, which it doesn't
expose. Every variant keeps the block's requirements: a sweep varies the
parameters only. `simulation_stages` states its block's schedule where it isn't
Ledare's default, as a variant states it: a variant's analysis fails where it
isn't the block's, naming the sweep and the argument to state.

A sweep takes besides:

- `clear`: a dict from a variant's name to the fields of the block's parameters
  that its merge clears before its fields merge over them, each a path of field
  names joined by `.`: `clear = {"least_wires": ["wire_width"]}`, a singular
  field too, which no dict or file can unset, and a repeated field or a map,
  emptied. A quantity is cleared whole. A required field can't be cleared, as
  the merge would find it unset; set it instead, as a value that a variant sets
  replaces the base's. Of a required message, which a variant's fields merge
  into, clear each of its own fields that the variant leaves unset: to give
  `input` a width and a length alone, where the base's has fingers too,
  `clear = {"v": ["input.fingers"]}` with `{"input": {"w": ..., "l": ...}}`,
  which is the message cleared and set again. A message within it that the
  variant sets in part merges into the base's in turn, so clear that message's
  unset fields too, and so on down: `input.bias.fingers` where the variant sets
  `input.bias`'s width alone.
- `verification`: a `ledare_verification`, of the block's parameters and
  requirements messages, whose bench and spec every variant runs in place of the
  block's: a spec of the tests in question, say, or of other tests, or of other
  limits on the same measurements, which the same simulations record.
- `tests`: the spec's tests that each variant's spec checks plan and report
  alone, as a spec test's `--test` names them, `test_<name>`:
  `tests = ["test_static_levels", "test_delay"]`, every test where it names
  none. Name the tests in question: a sweep of every test of a large block
  simulates every condition of each. A test that the spec doesn't have fails the
  checks' planning, naming the spec's tests. A child's variant checks every test
  of its own.
- `exceptions`: a `.txtpb` file of the sweep's package, a `ledare.Exceptions`
  whose `target` is the sweep's name, of `estimate_decline` and
  `estimate_override` entries alone, as a block's exceptions file states them:
  what every variant takes of Ledare's estimates in place of what the block
  takes of the same estimate, to measure what an estimate costs the block, or
  how it fares at another figure. Each variant takes the block's own declines
  and overrides and its figures for its transients, as its tests do, with the
  sweep's over them, whose reasons name the sweep; the table's legend says which
  are the sweep's (`The sweep's file declines it.`), and the record's
  `declined_estimates` and `estimate_overrides` list them. A sweep declines or
  overrides the estimates that its variants' simulations and the pool's planning
  read alone: a mismatch, which the Monte Carlo tests' samples deal, a finger's
  stress, which the extracted fingers take, and a column of the electromigration
  limits above the PDK's hottest, which the pool's planning reads. An estimate
  of a check's figure, as the hot carriers' high V_DS or the well bias, its
  checks hold as the block's actions do, against the estimate, whatever the file
  states, so that no column would follow it: the sweep refuses one, naming
  itself, as it refuses any entry but an estimate's, as a sweep's variant lists
  no shortfalls of its own. The reader reads its own by the build's event file,
  as an entry of the sweep's, `<name>_estimates_entry`, so that it runs where
  the file's extraction or the sweep's refusal failed them, as an estimate that
  no PDK has fails it: the variants' checks that read the estimates, their spec
  checks', then show its failure, every other check stands, and the table says
  under it that the sweep's estimates failed to build, with why (the record's
  `estimates_error`).
- `pex`: how much of the extracted wiring the variants' simulations after layout
  have, `"reduced"`, `"aggressively_reduced"` or `"capacitance_only"`, to
  explore sizes faster; by default all of it, `"full"`. The table says below it
  what each variant's values rest on. Confirm the variants that matter in a
  sweep without it. See
  [How much of the wiring a simulation has](writing_a_block.md#how-much-of-the-wiring-a-simulation-has).
- `pex_overrides`: with `layout = False`, the blocks below the swept one whose
  extractions its simulations have, each with a level of `pex`, as a variant
  states them (["The wiring of blocks below it"](writing_a_block.md#variants)).
  A child whose fields the variants set is the sweep's own block there, which
  isn't drawn, so no label reaches it: a name for its block is refused, unless
  the block stands elsewhere too. Those places keep its wiring, and the table
  says below it which variants have what. A target that states `pex_overrides`
  has them for its own checks: a sweep of it states them again.
- `children`: see [Children](#children).
- `layout = False`: see [Without layout](#without-layout).

## Running

Build the sweep's suite, `<name>`, with `--keep_going`, and read its table from
the build's event file with `<name>_table`, as the quick start does; or, where
every report built, build `<name>_all`, whose action writes the table and the
record. With a remote cache or executor, add
`--nobuild_event_json_file_path_conversion` to the build, so that the event file
names each report by its local path, which the reader reads, rather than by its
remote URI (`bytestream://...`); the reports are top-level outputs, which Bazel
downloads by default (`--remote_download_outputs=toplevel`). The reader names a
report that it can't read, in its column, never leaving it out without a word.
It holds each file that the events name of an entry, its reports and its file of
its runs alike, to the digest that the build's events record of it, by SHA-256
(Bazel's default), SHA-384 or SHA-512, and parses only bytes that it holds to
that digest, one file at a time; a file whose event records no digest, or of a
build with another `--digest_function`, as BLAKE3, it can't verify, and names as
its entry's failure, never taking a file by its length alone. A report that it
can't place, as no file names its run, it names by its path under the table, in
the check errors.

Bazel schedules the work: `--jobs` bounds it, as for any build, and a variant
runs its actions as the block's do, one CPU each. A variant takes about as long
as the block's checks, less what it shares: a variant that changes the layout
alone, as a sweep of widths or of pins' places, simulates its spec before layout
and its pools' DC states and activities as the block did, which it reads from
the cache, and a variant built before is cached whole. Leaving out slow tests
(`tests`) makes a first, broad sweep faster.

A check whose report failed to build shows `error` in its column, and its words
are in the record: in its report's `error`, an LVS report's `result` (its column
`FAIL`), the sign-off report's `errors`, or, for DRC, symmetry and the layout,
whose cells give the variant's size, the record's `check_errors`, which the
table lists under "Check errors". A spec check's report that failed to build
shows `error` in its half of each measurement's cell, before or after layout,
and its words are listed under "Spec errors"; where no variant's spec check
built, which leaves no measurement's column, a `spec` column shows it. The
variant's other columns stand. A failure of one of the variant's own targets,
its `name`, its parameters or its requirements, is the variant's error, once,
its row, where it kept every report of the variant from building, its merged
parameters' entry, `parameters`, being no report; where some built, as a failed
merge of its requirements leaves its layout's checks, it is the failure of each
report that it kept. A solver stage that two variants' reports share is each
one's failure. An entry that Bazel stopped for another reason than a failure, as
`SKIPPED`, says so where its report didn't build.

The suite's entries are a variant's spec checks, its layout, LVS, symmetry and
matching, its parameters, and one of each key of the PDK's sign-off list that
the sweep tabulates, `<name>_<variant>+<key>_entry`, whose output is the report
of the run that answers the key in the variant's
`<name>_<variant>_<pdk>_signoff_reports`: DRC's run answers `drc` and `antenna`,
so a DRC action that fails fails both, and every other report of the variant
stands. A run that no key the sweep tabulates answers, as one of a key of the
PDK's own, as `custom_geometry` or `supply_voltage`, is built by the variant's
`<name>_<variant>+_runs_entry`, so the sweep builds every run of the PDK's list.
The record holds each run's report by its family, in the field of
`VariantReport` named by it: `drc`, `signoff`, or a pool check's, as `voltages`,
whatever key the PDK gives the run, as the reader finds each report's run in the
entries' files, a report that an entry that failed built among them, each held
to the digest that the build's events record of it. A run failed exactly where
its report didn't build, and its failure is in its field, never in another
run's, with the words of the failed action that wrote it where the build names
one; where a run fills no field, or nothing tells which of several runs failed,
it is under `Check errors` as `run of <keys>` or `runs of <keys>`, which no
column is. A key that no run answers has no report: its entry says so, and is no
result, never a pass or a failure. The table shows `-` for it, and where the key
names one of the fields that hold why a check had nothing to measure,
`electromigration` and the checks that `volts` counts, and no run fills that
field, the record holds the PDK's status there, its process and words alone, as
`unchecked: "gf180mcuD lists it as unimplemented: ..."`; a key of another field,
as a sign-off hazard's, and one that a sweep without layout doesn't answer,
carry none. The sweep's own `<name>_pdk_entry` gives the reader what the PDK's
list says of each key and the block's figures for its transients, which `volts`
counts by; where it fails to build, the table says so under it, and names a
check that failed to build by its entry.

Under `--keep_going`, how far a failure reaches depends on what failed:

- **One run's action, or a misconfigured check that the sign-off rule catches:**
  fails only the entries of the keys that run answers (for instance, both `drc`
  and `antenna` when DRC's run fails). Where the sign-off reports rule finds a
  fault in one check's configuration, it turns that run into a failing action
  carrying its message rather than aborting analysis of the whole target, so
  every other report of the variant still builds intact.
- **A shared prerequisite (such as a pool's planning, solving, or inputs):**
  fails every check that reads it, as with a shared solver stage; unrelated
  checks of the variant still build.
- **A variant's own target or exceptions:** a failure in the variant's
  exceptions extraction fails every check of the variant that reads it. When a
  variant's own target fails before any report builds—even if its parameters
  entry and any status entries for unlisted or unimplemented keys build, as
  neither counts as a report—the reader records one whole-variant error on the
  variant's row rather than repeating it per check.
- **The PDK (`ledare_pdk`) or one of its tool targets failing analysis:** fails
  every report on that PDK, including `<name>_pdk_entry`. Because `<name>_table`
  depends on no block or PDK provider, it still builds and reads the event file,
  renders the table, notes the PDK entry failure under it, and names each failed
  sign-off key by its own entry (`entry of <key>`).

## Results

- The table, the reader's or `<name>_all.txt`, as above.
- The record, the reader's `--record` or `<name>_all.txtpb`: a
  `ledare.SweepReport` ([sweep.proto](../ledare/sweep/sweep.proto)), with each
  variant's every report: its layout's size, matching, electromigration,
  sign-off, DRC, LVS and symmetry reports, each check that `volts` counts in its
  field named by its key, and its two `SpecReport`s (schematic and extracted)
  with **every measurement at every condition**, not only the worst, and the
  mismatches of Ledare's choosing that its Monte Carlo tests rest on (`chosen`),
  which the table's legend says in a sentence each; and each variant's own
  target, `target`, which its spec reports name, and the SHA-256 of its merged
  parameters' file, `parameters_sha256`, which a tool given the file holds it
  to, as the record holds no parameters. To see why a variant fails, look for
  its measurements with `passed: false`, or render the variant's datasheet from
  the record:
  `bazel run @ledare//ledare/spec:datasheet -- --sweep-variant wn1p2um_wp3p0um bazel-bin/scratch/sweeps/inverter/widths_all.txtpb`,
  with one record for each PDK, each its own sweep's, for a datasheet of
  several.
- Each variant's own reports and outputs, which are its targets', under
  `bazel-bin/<package>/<name>_<variant>_<pdk>_*`: the spec reports
  (`_report_0.txtpb`, `_postlayout_report_0.txtpb`), the GDS (`.gds`), the
  extraction's typed result (`_extraction.binpb`), DRC, LVS and every sign-off
  check's report.
- Each variant's views, which are its manual targets, as a block's:
  `bazel build //scratch/sweeps/inverter:widths_wn1p2um_wp3p0um_gf180mcuD_signoff_view`,
  `_parameters_view`, `_verification_view`, `_render`, and `_signoff_reports`,
  whose output group of a check's key, `--output_groups=drc`, builds that
  check's report alone.
- Each variant's complete parameters, `<name>_<variant>_<pdk>_parameters`, whose
  `_parameters_view` shows them.

## Without layout

`layout = False` sweeps a block without drawing a layout: a block without a
layout, whose sweep states it, as a variant of it does, or one with a layout,
for quick screening. No variant has a layout, fill, DRC, LVS, extraction or spec
check after layout, and nothing of it draws. Each variant's spec check before
layout reads none of the layout, as every block's does, so it leaves a test that
needs the drawn layout, as the inverter's `test_area`, which reads
`layout().area`, or a test of `gradients(...)`, out: the variant has no check
after layout to judge them, so the table names them below it, Unchecked, and no
column holds their figures. Keep the layout to judge them. Each variant has a
circuit-only sign-off of its circuit from its schematic, the runs of
`<name>_<variant>_<pdk>_circuit_signoff_reports` (judged by
`<name>_<variant>_<pdk>_circuit_signoff`): the circuit's sign-off, the well
bias, the device sizes, the MOS capacitors' gate area and the speed-critical
fanout, which the table shows as `signoff` (on sky130A, which answers the well
bias unchecked, against Ledare's rough estimate of it, which the legend names);
and the checks that read the electromigration check's pool and no drawn cells,
the diode bias, the hot carriers, the preferred resistor currents, the resistor
currents and the voltages, each that the PDK's list answers by a tool, the pool
simulated from that circuit, which it shows as `volts`. Its entries are those of
the keys that a circuit alone may answer. So a screening sweep of sizes and bias
meets the voltage figures before any layout. The table has no size, DRC, LVS,
`sym`, `match` or `em` column, and each measurement's cell is the schematic's
alone. The inverter on gf180mcuD at its parameters:

```
variant  signoff  volts  delay   energy  energy_budget  output_high  output_low  peak_gain  switching_threshold
base     ok       2      64.5ps  169fJ   170fJ          3.63V        485nV       13.4V/V    1.3V

Unchecked: the checks before layout read none of the layout, and the sweep draws none, so nothing judges the tests that need the drawn layout:
  test_area needs the drawn layout, which a check before layout doesn't read: it reads the drawn cell's size, layout().area or layout().width
```

## Children

A parent's sweep may vary its children's fields, such as the sizes of the
buffer's stages, the inverter and its variant `inverter_x3` (see "Blocks of
blocks" in [writing_a_block.md](writing_a_block.md#blocks-of-blocks)). Name the
child of each field whose child a variant changes in `children`, a dict from a
field of the block's children to the child: the block's child, to keep its other
fields and its use's requirements, or another block or variant of its code, as
no macro can read a block's children when its BUILD file loads. A variant's dict
that sets that field, a dict of the child's fields, and a path of `clear` that
begins with it, are the child's: the sweep makes a variant of the child at them,
`<name>_<variant>_child_<field>-`, its field ending with `-`, which no field's
name holds, so that no child's targets are another's, which the variant places
in that field, so that its layout draws the child variant's own cell and its
children test finds no cell undeclared. The table lists each variant's child
variants under it, and the record's `children` names them.
`child_simulation_stages` states a child's schedule, `{"load": "3"}`, a count as
a string, as no attribute holds a dict of ints, which each of its variants
states. A child's variant has a layout where its sweep has one, as a parent with
a layout places its children's cells, so each child must have one; in a sweep
with `layout = False`, no variant draws a layout, its child's neither, whatever
the child has.

```python
# The buffer's second stage's NMOS widened, a field of its child, which the
# sweep makes a variant of inverter_x3 at.
ledare_sweep(
    name = "stages",
    block = "//blocks/buffer",
    children = {"second": "//blocks/buffer:inverter_x3"},
    pdk = "gf180mcuD",
    variants = {"wide_second": json.encode({"second": {"wn": {"um": 3.6}}})},
)
```

A child variant's own children are its block's: a sweep changes a child's
fields, but not a descendant's deeper than a child, as a grandchild's, which the
child's parameters fill in from its own children. To sweep a grandchild's
fields, write the chain by hand: a `ledare_variant` of the grandchild at those
fields, a `ledare_variant` of the child whose `children` places it, and a
`ledare_variant` of the parent whose `children` places that, and sweep the
parent's variant (`block`), one chain for each grandchild's size. Unlike a
sweep's variant, a `ledare_variant` outside its block's package may set only the
fields that the block exposes, so a grandchild's field that its block doesn't
expose needs the grandchild's variant declared in the grandchild's own package.

## Adopting a variant

Copy the variant's fields from the sweep's BUILD file into the block's
`parameters/<pdk>.txtpb`, as a variant's dict merges over them, with a comment
saying why (what the sweep showed, and what the alternatives cost), then run the
block's tests. Its complete parameters are its `_parameters_view`. A parent's
children's fields are filled in from their targets, and the build refuses them
in its files: change the child's target instead, or make the child variant that
the sweep made a `ledare_variant` of the child, which the block names in
`children`.

```sh
bazel test //blocks/strongarm:all
```

The tests check the variant again from scratch, and are what counts: a sweep is
for exploring. Its DRC column counts mandatory rule violations. A sweep does not
gate guideline findings: it varies parameters before a block has decided which
output counts and reasons to accept, and it does not carry the block's sign-off
table or its acceptance list. Adopting a variant requires the block's tests,
which judge and publish the guideline findings and fail on undeclined ones. If
the block pins a layout golden (`layout_golden`), `:strongarm_layout_golden`
pins the layout that the parameter files draw, so it fails if the variant draws
another layout. Then update the block's golden file and commit it with the
parameters, so that the diff shows which layouts changed (see
[Changing what layout code draws](layout.md#changing-what-layout-code-draws)):

```sh
bazel run //blocks/strongarm:strongarm_layout_golden -- --update
```

To keep a variant without adopting it, declare it with `ledare_variant` (see
"Variants" in [writing_a_block.md](writing_a_block.md#variants)).

## A sweep's targets

A sweep's variant is for exploring, not for use: every target that a sweep
declares is `testonly`, so no block, no variant and no target of theirs may
depend on it, through any attribute, its code, its verification, its parameters
or a file that a rule generates from a sweep's, which Bazel refuses, naming the
first target that isn't `testonly`. A sweep's output file named by its own
label, as `:<sweep>_<variant>_<pdk>_parameters.binpb`, is refused so too only
where `--incompatible_check_testonly_for_output_files` is set, which this
repository's .bazelrc sets and the project template's recommends: without it, a
target can name a sweep's output file directly. Between sweeps, no sweep's
variant may name another sweep's as a child, and no variant may be of a sweep's,
which the build refuses, naming the sweep; a child variant that a sweep made is
placed by that sweep's own variants alone, never by another sweep's, though it
be of the same name in another package. A variant's name may not give one of the
sweep's targets, or one of the files that they name as outputs, the name of
another, as `x_facts` beside `x` would, whose `<name>_x_facts` it declares, or
`x_gf180mcuD_parameters.binpb` beside `x`, whose parameters' file
`<name>_x_gf180mcuD_parameters.binpb` is, or give its target,
`<name>_<variant>`, a name that ends in `_library`, as `library` or
`wide_library` would, as no variant's name does
([BUILD](writing_a_block.md#build)), which the sweep refuses when its BUILD file
loads.

Nothing of a sweep's that a wildcard of rules reaches, `//...` or `:all`, draws
a layout or simulates. Its tests are tagged `manual`, all but one, and so are
its variants' targets that draw a layout or read a report: the layout, its LVS
and extraction, and the qualification and sign-off tables' binaries, which have
no launchers, so that `//ledare/tables:render` renders no variant's table. So
`bazel build //...` and `bazel test //...` of a checkout that holds a sweep draw
none of its variants and run none of their checks, unless a target that the
wildcard reaches depends on them: a test of the sweep's records that reads its
reports builds them, as any dependency does. Build the sweep by its name to
build every report, as its suite names its entries, or a target of a variant by
its label. A wildcard of every target, `:*` or `//...:*`, selects the files that
rules generate too, the `manual` ones' among them, as a variant's GDS, LVS
report and extraction, so it draws, extracts and simulates each variant:
`bazel build '//sweeps/inverter:*'` builds what building the sweep by its name
does, and more.

The one test of a sweep's that a wildcard selects, `<name>_check`, builds the
first planning round of each of the sweep's own variants' spec checks before
layout on the sweep's PDK, with its `tests`: the variant's parameters and its
netlist, with no layout and no solve. It fails where the block changes so that a
variant no longer builds or its spec no longer plans, but it doesn't check a
variant's layout, its checks after layout, or what a search plans in a later
round; build the sweep for those. Nor does it plan the variants that the sweep
makes of a child (`children`): build a child variant's first round by its label,
`<name>_<variant>_child_<field>-_<pdk>_simulations_plan_0`, to check it.

## Keeping a sweep

Most sweeps answer a question of one session and go stale as the block changes:
keep those in a scratch package, as this repository's git-ignored `scratch/`. A
sweep that a block's README or a decision cites is worth keeping beside the
block, so that the figure quoted names the target that reproduces it. Write a
comment above it that says what question it answers:

```python
# Where widening the inverter's NMOS stops shortening its delay on
# gf180mcuD, which its README's sizing notes cite.
ledare_sweep(
    name = "nmos_widths",
    block = "//blocks/inverter",
    pdk = "gf180mcuD",
    tests = ["test_delay"],
    variants = grid(wn = [{"um": 1.0}, {"um": 1.5}, {"um": 2.0}]),
)
```

A kept sweep costs a wildcard build its check alone. Its results stay build
outputs, which the README says how to build, not copies.

## Things to know

- A sweep explores parameters, using the block's current generators and
  requirements. A layout's techniques that its parameters choose, such as the
  StrongARM's `output_crossing`, are parameters like any other, which a variant
  sets (`output_crossing: FOUR_TRACKS`). A layout of another kind than the
  block's, as the double tail's procedural layout, is a block of its own, which
  its own sweep explores. To try a layout that none of them draws, edit the
  block's diagram or script in another worktree, and sweep there.
- A variant draws every connection two cuts but on the nets that its parameters
  state keep single cuts, or at the vias that they name (`single_cuts`, the
  base's unless it sets its own; see [lowering.md](lowering.md#single-cuts)). A
  size that leaves a connection by one cut on another net, or at another via,
  fails the redundant cuts' check, which names the via: that is the default
  working, as the user decided it, not a gap of the sweep. Where the trade-off
  is the variant's to make, state it in the variant,
  `{"single_cuts": {"nets": ["x"], "why": "..."}}`, which replaces the base's
  statements, so repeat those that it keeps; `clear` of `single_cuts` states
  none.
- Post-layout results need a layout that passes LVS. An exploration that skips
  LVS can be badly misleading: an n-well that wasn't connected to the supply
  once made a StrongARM look 10 % faster than it was. So a variant that fails
  LVS isn't simulated after layout, and scratch code gets post-layout blocks
  from `verified.extract_verified`, which runs LVS and extraction within the
  shared worker budget; `extracted.block` refuses a netlist without a passing
  LVS report of the same GDS.
- A netlist intervention is an **unverified diagnostic copy**, even when it
  starts from a verified extraction. First bind the untouched baseline to its
  actual GDS and passing LVS report. Give the copy a new module and subcircuit
  name, and remove all `* ledare:` extraction provenance, including its GDS
  fingerprint and finger positions; those claims no longer describe the changed
  circuit. Record exactly which elements changed, their count and original
  total, and check that other elements stayed unchanged. The DAC's
  [characterization tool](../blocks/current_dac/characterize.py) and
  [tests](../blocks/current_dac/characterize_test.py) show this for six removed
  control-to-bias capacitors and a reduced return resistance. Such results
  diagnose a cause; physical acceptance uses the untouched extraction or a newly
  drawn, verified layout alternative.
- The worst condition is often not the one you'd guess (for the StrongARM on
  GF180MCU, a common mode of 0.8 of the supply rather than 0.5). A sweep always
  runs the spec's own conditions; select tests, not conditions, to make it
  faster.
- A sweep optimizes what the spec measures, and only that. Without a limit on
  power or area, the best variants tend to be the biggest, so every block's spec
  bounds its power, and its area once it has a layout (see "What the block
  costs" in [writing_a_block.md](writing_a_block.md#what-the-block-costs)). Most
  are what the block took when they were set, with a quarter more, rather than a
  budget that its use gives
  ([blocks/README.md](../blocks/README.md#area-and-power)): a variant that uses
  that quarter takes room or power that no use has granted, so weigh that before
  adopting it. A limit on area is a column of the table like any other, which a
  sweep without layout can't measure.
