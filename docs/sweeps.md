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

Every block gets a sweep binary from `ledare_block`, `:<block>_sweep`, and every
variant of one from `ledare_variant`, which sweeps from the variant's
parameters. A sweep's variant is a point to compare; a size that a parent uses
is a declared variant, `ledare_variant`, whose whole suite `bazel test` runs
(see "Variants" in [writing_a_block.md](writing_a_block.md#variants)).

A sweep can be Bazel targets too, a BUILD file of `ledare_sweep`, in any package
of this repository's, for instance a git-ignored one: each variant is then a
variant of the block, checked by the block's own targets, which Bazel caches and
schedules (see [A sweep as Bazel targets](#a-sweep-as-bazel-targets)).

## Quick start

Write a sweep file (for example `/tmp/tail.txtpb`, or `scratch/tail.txtpb` in a
project with a git-ignored `scratch/` directory):

```textproto
# proto-file: ledare/sweep/sweep.proto
# proto-message: ledare.Sweep
pdk: "gf180mcuD"
variants { name: "base" }
variants { name: "tail3" parameters: "tail { w { um: 3 } }" }
variants { name: "tail6" parameters: "tail { w { um: 6 } }" }
```

and run the block's sweep target (for example, on the `strongarm` example block
in a Ledare checkout):

```sh
bazel run //blocks/strongarm:strongarm_sweep -- /tmp/tail.txtpb
```

It prints progress, then a table with one row per variant (this one took about
three minutes, before the sign-off checks' columns, `signoff` and `volts`, which
a sweep now prints after `em`; see below):

```
variant  size µm    DRC  LVS  sym          match  em  area               width            correct_decisions  decision_time  energy          energy_budget    reset_level  offset_3sigma    offset_mean
base     13.5x19.1  0    ok   3 unchecked  10     -   257µm^2 / 257µm^2  13.5µm / 13.5µm  1 / 1              526ps / 695ps  833fJ / 1.01pJ  1.27pJ / 1.51pJ  3.3V / 3.3V  18.5mV / 16.3mV  1.08mV / 746µV
tail3    13.5x18.6  0    ok   3 unchecked  10     -   250µm^2 / 250µm^2  13.5µm / 13.5µm  1 / 1              553ps / 713ps  802fJ / 977fJ   1.22pJ / 1.45pJ  3.3V / 3.3V  16.7mV / 14.7mV  1.02mV / 1.9mV
tail6    13.5x20.1  0    ok   3 unchecked  10     -   271µm^2 / 271µm^2  13.5µm / 13.5µm  1 / 1              505ps / 682ps  887fJ / 1.07pJ  1.34pJ / 1.6pJ   3.3V / 3.3V  21.4mV / 15.2mV  1.56mV / 1.15mV
```

Each cell is the expectation's worst value over all the spec's conditions,
before and after layout (schematic / post-layout). `commit 51b4c345e` means it
fails at two conditions, also where the block lists the expectation under
`postlayout`, as a sweep doesn't read the block's exceptions file. DRC is the
number of violations, of every deck that DRC's action runs, an antenna's among
them, listed or not; LVS must say `ok` for a post-layout result to appear. `sym`
says whether the mirror images of nets have the same parasitics and the members
of matched groups what their levels' parasitic rules ask for (`ok`, or how many
parasitics differ, `2 off`, how many rules the groups fall short of, `1 short`,
and how many the block leaves unchecked, `1 unchecked`, such as the drops when
its spec declares no DC state; `-` if nothing was compared or left unchecked:
the schematic has no symmetric or mirrored pairs, and its groups' rules compared
no members, as for groups of instances, which aren't compared yet). A sweep
doesn't read the block's exceptions file, so `short` counts the shortfalls that
the block lists too, which its symmetry test accepts. Here the 3 are the drops
of the StrongARM's input pair and latches, which a clocked comparator, with no
DC state to declare, leaves unchecked, and which its exceptions file's
`unchecked` names; every parasitic of a mirror image is alike. `report.txtpb`
lists what differs, and for each group's rule the worst comparison and those
over their limits, with their values and limits. `match` says whether the layout
does what the levels of the schematic's matched groups ask of it (see
[Checks](layout.md#checks)): `ok`, or how many rules the groups fall short of,
counted over all groups, with those that its exceptions file lists (a sweep
doesn't read it), and those of the blocks that the variant places, which their
own tests' cells may fall short of too (a sweep doesn't know those cells); `-`
if no group of transistors is checked; `error` if the layout's fingers aren't
the schematic's, which `report.txtpb` explains (a variant's sizes can draw what
no test has). Here the 10 are the rules that the StrongARM's exceptions file
lists on gf180mcuD, four of its input pair's and three of each latch's, whatever
the tail. `report.txtpb` has each rule's value, so a sweep over layouts, chosen
by a parameter, shows what each one buys: how far apart a pair's centroids are,
how much of its gate area is under other nets' metal. Here a 6 µm tail decides
13 ps sooner than the 4 µm one after layout, and a 3 µm one 18 ps later, still
well within the 1.5 ns limit. Their 3-sigma offsets differ by less than the
spec's 30 samples can tell apart (a standard deviation from 30 samples is within
0.80 to 1.34 times the estimate), and not in the same order before and after
layout. The 6 µm tail pays for its 13 ps with 5 % more area and 6 % more energy
a decision (1.6 against 1.51 pJ), within the limits of 321 µm² and 1.89 pJ, a
quarter more than the 4 µm tail took. A floor's cell, such as `energy`'s, is its
least value, nearest its limit: a decision takes more than its output's load's C
V² (54 fJ).

`em` says whether the layout's wires and cuts carry no more current than the
PDK's electromigration limits allow, as the block's electromigration test holds
them (see [Checks](layout.md#checks)): at every DC state and over every
activity's period that the spec declares, at the junction temperature and each
supply that its use states and every MOSFET corner with every passive corner. It
is `ok`, or how many of the nets' layers have a wire or a cut over its limit,
with those that the block's exceptions file lists (a sweep doesn't read it); `-`
if nothing was measured: a spec that declares no DC state and no activity, as
the CDAC's; `error` if the check couldn't measure, which `report.txtpb` explains
(a use that states no lifetime, say). `report.txtpb` has each net's worst wire
and cut on each layer, with their values against their limits and the state or
activity, the condition and the figure at which each is worst, so a sweep of a
supply's width shows what each width buys.

`signoff` and `volts` count what the block's sign-off tests would find, in two
columns, as there are two kinds of test. `signoff` is the checks of the
variant's cell and circuit, as `:<block>_<pdk>_signoff` holds them: the tap
distance, the well bias, the device sizes, the tap contacts, the contact
coverage, the redundant cuts, the matched cuts, the MOS capacitors' gate area,
the speed-critical fanout and the routing over resistors. `volts` is the checks
that read the electromigration check's simulations beside it, as
`:<block>_<pdk>_voltages`, `_resistor_currents`, `_preferred_resistor_currents`,
`_poly_currents`, `_narrow_poly`, `_hot_carriers`, `_diode_bias` and
`_high_voltage_wells` hold them, at every condition that `em` simulates: each
device's terminals against the PDK's voltage figures, and each well on a net
above the PDK's voltage under its marker, at every DC state and over every
activity's period, each resistor's current per µm of its width at the DC states,
against the PDK's figure and against the current that it prefers, a guideline
(its peak over an activity's period is reported, unchecked, and not counted),
each run of poly's current per µm of its width at the DC states, against the
PDK's figure, and its width where its DC drop is critical, against a
guideline's, and each MOSFET at its class's least length, against hot carriers'
figures, a guideline's, whose channels' currents over the activities the sweep
simulates beside `em`'s, a transient more for each activity and condition, and
each diode's forward bias, against its junction's figure, a rule's. Each is
`ok`, or how many shortfalls its checks find, as the block's exceptions file
keys them, with those that it lists (a sweep doesn't read it), as `em` counts
its own: a hazard's item, `tap_distance: M3`; a node and the cause that put the
voltages of devices on it over their figures, `y: overshoot`, as a block lists
them, or an item that no node puts there, `core: supply`; a resistor; a net; a
device and a finding, `M3: V_DS`; a diode, `D1`, which no block lists. `volts`
holds the voltages to the block's own figure for a class's transients where its
exceptions file gives one (`transient_figure`), as its voltage test does, so
that an item within it counts nothing, and to Ledare's estimates whatever the
block declines or overrides of them. It is `-` if nothing was measured: no check
ran, as the PDK answers each unchecked (which the sign-off table doesn't list),
or, for `volts`, a spec that declares no DC state and no activity, which the
sign-off table rates Unchecked; and `error` if a check couldn't measure, which
`report.txtpb` explains (a use that states no lifetime, say). The inverter on
gf180mcuD, at its parameters and at 1.5 times its widths, with
`tests: "test_delay"` and `tests: "test_area"` (about 12 s at `--jobs=1`):

```
variant  size µm  DRC  LVS  sym  match  em  signoff  volts  area                 delay            energy         energy_budget
base     3.5x7.4  0    ok   -    -      ok  ok       2      26.1µm^2 / 26.1µm^2  64.5ps / 70.2ps  169fJ / 184fJ  170fJ / 185fJ
w1.5     3.5x9.2  0    ok   -    -      ok  ok       3      32.3µm^2 / 32.3µm^2  52ps / 56.3ps    196fJ / 213fJ  198fJ / 216fJ
```

Its activity kicks its input `a` and its output `y` past a rail, which put 8 of
its devices' quantities over 3.63 V, each within the inverter's own figure for
its core devices' transients: so the voltages count nothing at the base, as its
voltage test lists nothing on gf180mcuD. The base's 2 are the hot carrier
check's, `MN: V_DS` and `MP: V_DS`: each device, at its class's least length,
conducts above half of its class's most |V_DS|, Ledare's rough estimate, as the
block lists them. At 1.5 times its widths, `y` forward-biases the PMOS's drain
junction past Ledare's rough estimate of 0.1 V too, which no such figure holds,
`y: PMOS forward bias`; on sky130A the base counts that 1 as well. With a
layout, `volts` simulates nothing more than `em` but the hot carrier check's
channels: the variant simulates its DC states and activities once, which `em`
and each of `volts`' checks read, as their actions read the pool, and the hot
carrier check simulates each activity again, saving each device's channel
current; the other checks took 0.1 to 0.2 s a variant of the inverter, of about
6 s on gf180mcuD and 12.5 s on sky130A, before the hot carrier check, and
`signoff` a few milliseconds. `report.txtpb` has each check's report: the
sign-off checks' findings, each device's quantities at their worst with the
nodes that put them there, each resistor's current and each well's net.

A spec that measures its offset under gradients across the die gives what a
layout buys in the spec's own terms, the offset per unit of gradient, as columns
of the table like any other expectation, before and after layout:
`offset_per_threshold_gradient` in µm (µV of offset per mV/mm) and
`offset_per_current_factor_gradient` in µV per %/mm.

## Sweep files

A sweep file is a textproto of `ledare.Sweep`
([sweep.proto](../ledare/sweep/sweep.proto)):

- `pdk`: the PDK. The block's parameter file for it is the base that variants
  change, and its requirement file gives every variant the conditions and limits
  of the block's use (see [Requirements](writing_a_block.md#requirements)): a
  sweep varies the parameters only.
- `variants`: each has a `name` (for the table and its output directory) and
  `parameters`, a textproto of the block's parameters message that is merged
  over the base: the fields it sets replace the base's, recursively into nested
  messages (a repeated field that it sets takes its values in place of the
  base's), and everything else keeps the base's values, but a quantity, which it
  sets whole, its value with its unit (`area { value: 2 unit: "um^2" }`). It
  sets each field once, as a file does: a field set twice is refused, where it
  could join two halves of a quantity. So `"tail { w { um: 4 } }"` changes only
  the tail's width, and `parameters` may be empty for the base itself.
  `pins: []` sets no values, so it leaves the base's, as a variant's file does,
  where `"pins": []` in a dict that `ledare_values` merges over a block's own
  file empties them ([writing_a_block.md](writing_a_block.md#build)).
- `clear`, in a variant: fields of the parameters to clear before its
  `parameters` merge, each a path of field names joined by `.` (`"wire_width"`,
  `"tail.w"`): unset, or for a repeated field or a map, emptied, which a
  textproto can't say. A quantity is cleared whole: `clear` names it, never its
  value or its unit. So `clear: "pins"` empties the pins, and the power switch's
  wires at their least width are
  `variants { name: "least_wires" clear: "wire_width" }`.
- `axes`: a grid. Every combination of one value from each axis is a variant,
  applied to each of `variants` (or to the base if there are none), named by
  joining the names with `_`. Later axes override earlier ones where they set
  the same field, a repeated field too, as a variant's `parameters` override the
  base's, and a value's `clear` clears what the parts before it set, and the
  base's fields.
- `tests`: the spec's test methods to run, e.g. `"test_decisions"`; all of them
  if empty, each at every one of its conditions, before and after layout. Name
  the tests in question: sweeps of six of the power switch's variants took 15 to
  80 minutes with all of them. `--tests` names them on the command line instead
  (see [Running](#running)).
- `schematic_only: true`: check only the schematics, for quick screening: no
  GDS, DRC, LVS, extraction or post-layout spec tests. A spec that reads the
  layout's size (`layout().area` or `layout().width`) still draws it, so its
  area limit is checked. Of the sign-off checks, it runs those that need no
  layout: in `signoff` the well bias, the device sizes, the MOS capacitors' gate
  area and the speed-critical fanout, which read the circuit (on sky130A, which
  answers the well bias unchecked, `signoff` counts its shortfalls against
  Ledare's rough estimate of it, which the legend names; the MOS capacitors'
  gate area against Ledare's rough estimate on both PDKs, without the dummies
  that only a layout draws; the speed-critical fanout against Ledare's rough
  estimate on sky130A), and in `volts` all but the high-voltage wells and the
  poly checks, which read the drawn cell. So a screening sweep of sizes and bias
  meets the voltage figures before any layout, but it simulates for them what
  `em` would, the DC states and activities at every MOSFET corner with every
  passive corner and each supply of the use, as it runs no `em`: 15 more
  sessions a variant of the inverter, 20 where there were 5, which took it from
  0.3 to about 1.3 s a variant on gf180mcuD and from 2.3 s to between 7 and 9.5
  s on sky130A, by the machine's load; a block with more DC states or activities
  pays what they cost `em` (see [Running](#running)).
- `declined_estimates` and `estimate_overrides`: Ledare's estimates of what the
  PDK doesn't publish that every variant declines, by name, and the sweep's own
  figures in place of others', by name, in each one's unit (`ESTIMATES` in
  `ledare/listing.bzl`), without a reason. A sweep runs with the block's own
  declines and overrides, from its exceptions file, as its tests do; the file's
  take the place of the block's for the same estimate. So a sweep measures what
  an estimate costs the block, or how it fares at another figure:
  `declined_estimates: "estimated_resistor_mismatch"` leaves gf180mcuD's
  `poly_high` units at their nominal values, and
  `estimate_overrides { key: "estimated_resistor_mismatch" value: 2.5 }` deals
  them by 2.5 % µm. The table's legend and the record say so of every result,
  and whose call it is; a variant that you adopt meets the block's own in its
  tests. An estimate that the PDK doesn't have, one both declined and
  overridden, and a figure that isn't above 0 or is the estimate's own are the
  sweep's errors. These are the estimates of a model's data. One of a check's
  figure, as sky130A's well bias, a sweep's checks hold as the block's actions
  do, against the estimate, whatever the block or the file declines or overrides
  of it, and the legend names each that a column counts against: "The `signoff`
  column counts shortfalls against Ledare's rough estimate of the well bias
  (...)", and so `em` against sky130A's limits at 125 °C and its licon's.
  sky130A's column at 125 °C, which the pool's planning reads, a sweep takes as
  the block's exceptions file takes it, its decline or its own derating, as the
  block's pool's actions do. A sweep file can't decline or override one of a
  check's figures yet.

A grid of 3 × 3 tail and input sizes, each with two reset widths, is three axes:

```textproto
pdk: "sky130A"
axes {
  values { name: "t8" parameters: "tail { w { um: 8 } fingers: 2 }" }
  values { name: "t16" parameters: "tail { w { um: 16 } fingers: 4 }" }
  values { name: "t24" parameters: "tail { w { um: 24 } fingers: 6 }" }
}
axes {
  values { name: "in4" parameters: "input { w { um: 4 } }" }
  values { name: "in6" parameters: "input { w { um: 6 } }" }
  values { name: "in8" parameters: "input { w { um: 8 } }" }
}
axes {
  values { name: "r1" }
  values { name: "r2" parameters: "reset { w { um: 2 } }" }
}
```

## Running

```sh
bazel run //<package>:<block>_sweep -- <sweep file> [--tests T,...] [--out DIR] [--jobs N] [--workers N]
```

- Paths are relative to where you run `bazel run`.
- `--tests=test_drop,test_area` runs those of the spec's tests in place of the
  file's `tests`, so that one file serves a broad sweep and a narrow one; a name
  that the spec has no test of is an error. Both write to the same directory
  unless `--out` says otherwise, the later over the earlier.
- Worker processes check `--jobs` variants at a time, reusing each worker for
  several variants; with `--jobs=1`, each variant gets its own process. Each
  variant simulates `--workers` conditions at a time. Layout consistency is
  checked within each variant's hierarchy, so a worker may check different
  layouts of the same circuit in separate variants. By default `--jobs` is as
  many as the CPUs and three quarters of the available memory allow, with
  `--workers` simulations each if given, else one, using psutil's
  available-memory estimate on Linux and macOS (one job if the OS cannot report
  it): an ngspice session with SKY130's models takes about 0.8 GB. By default
  `--workers` is the CPUs that the variants at once leave: the CPUs that the
  sweep may run on (its affinity on Linux, as `taskset` or a container's CPU set
  narrows it) divided by `--jobs`, at least one, as long as each variant's share
  of three quarters of the available memory holds them. So a sweep of one
  variant simulates on every CPU, nine variants on 32 CPUs run 3 simulations
  each, and the simulations at once don't outnumber the CPUs. Both defaults are
  estimates from the affinity and psutil's available memory, which read neither
  a container's CPU quota nor its memory limit: in a container that has 32 CPUs
  in its set but a quota of 4, or that `/proc/meminfo` shows the host's memory,
  pass both flags. A flag given is kept even where it exceeds the estimate, and
  the other default fits it as it can, one at least: on 4 CPUs, `--jobs=8` runs
  8 simulations at once, one a variant, and `--workers=8` runs 8 too, with
  `--jobs` defaulting to one. The worker processes are spawned, not forked, and
  each takes about 0.6 s to start, importing the sweep's code: once a run, but
  once a variant with `--jobs=1`. If a worker process dies (usually for lack of
  memory), whether while submitting variants or collecting their results, the
  sweep keeps the completed reports and retries variants without reports with
  half as many jobs, finally each alone. A variant whose worker dies even alone
  reports it; lower `--jobs` or `--workers`. Nested condition and sample
  evaluations share the worker limit, including concurrent LVS and extraction
  when at least two workers are available. A sweep runs outside Bazel's action
  scheduler: Bazel's `--jobs` and `--local_resources` do not limit the binary
  after `bazel run` launches it, and its defaults take every CPU that it may run
  on: on a shared or busy machine, pass it `--jobs` and `--workers` explicitly,
  as `--jobs=1 --workers=1`. The sweep holds BLAS and OpenMP to one thread in
  each of its processes (ledare/threads.py), as Bazel holds a test, so that
  numpy and scipy start no threads beyond its jobs and workers.
- Results go to `--out`, by default `scratch/sweeps/<block>_<sweep file name>/`
  in the workspace. The report there is rewritten as each variant finishes, so a
  long sweep's results can be read before it ends.
- Time: a variant takes about as long as the block's spec tests before and after
  layout. On a 32-core machine with 61 GB, a GF180MCU inverter variant takes
  seconds and a StrongARM variant about three minutes; nine StrongARM variants
  on SKY130, with the Monte Carlo offset test, took 14 minutes, eight at a time,
  before the extraction kept every net's capacitance (which made simulating them
  about twice as slow). Leaving out slow tests (e.g. `--tests=test_decisions`,
  without the offset test) makes a first, broad sweep faster. A block with
  matched groups of MOSFETs also simulates, for `sym`, the typical DC state that
  its spec declares and a Monte Carlo of two units for each unit and current per
  finger of its groups: seconds on GF180MCU, and up to about 80 s for the
  mirrors on SKY130. And a block whose spec declares DC states or activities
  simulates each, for `em`, at every MOSFET corner with every passive corner and
  each supply of its use, which a circuit without the PDK's resistors and
  capacitors simulates once for its five passive corners: seconds on GF180MCU,
  and on SKY130, before commit 69ae9a662 when its sessions were almost all
  loading the models, about a minute a DC state at four workers, 3.3 minutes of
  CPU, or five times as much for a block with the PDK's resistors or capacitors.
  An activity's transients cost more: a comparator's four activities are 60
  sessions a variant, about 12.5 minutes of CPU on SKY130 before commit
  69ae9a662 and about 26 s on GF180MCU; the inverter's one, 15 sessions, about 2
  minutes on SKY130 before commit 69ae9a662. `volts` reads what `em` simulated,
  and simulates nothing more but in a `schematic_only` sweep, which simulates it
  for `volts` alone. A corner's supplies simulate in one session, and a test's
  DC inputs at them, so that a DC state's sessions are a third of its
  conditions'; an activity's transients still simulate one a condition, as their
  pulses scale with the supply.
- Variants share their sessions: a variant after the first reads, rather than
  simulates, what an earlier one simulated, its spec before layout, `em`'s DC
  states and activities, which `volts` reads, and `sym`'s calibration, which a
  variant that changes its layout alone, as a sweep of widths or of pins'
  places, leaves as they were; variants checked at once each start from a
  different part of them and read each other's. Its spec after layout simulates
  alone, as its sessions are its extraction's, which another variant repeats
  only where it draws the same cell, and the largest. On SKY130, at four
  workers, a sweep of the power switch's three wire widths takes 34 s rather
  than 43 at the default `--jobs` (3), 90 s rather than 117 at `--jobs=1`; a
  sweep of the current DAC's three `vss` widths with `--tests=test_area` 23 s
  rather than 37, and 56 s rather than 98. Where variants checked at once need
  the same session at the same moment, they save CPU rather than time: the one
  waits for the other's result. The variants share them through a directory of
  the run's own in the output directory, `.ledare_sessions-*`, which it removes
  as it ends, at most 4 GiB (`LIMIT_BYTES` in ledare/sim/session_cache.py),
  beyond which the least recently used go first: a sweep that changes the
  schematic reads none back. What the disk refuses is simulated, so it fails no
  variant. A run locks its output directory: a second sweep into it while one
  runs, or while its worker processes do, is refused (before, both wrote
  `report.txtpb` in turn, each with its own variants, and into variants'
  directories of the same names), and a stopped run's directory is removed as
  the next starts. A result read is the bytes that a variant would simulate, so
  the report is the same.

### A spec of data

A block's spec is data ([bench_format.md](bench_format.md)), which its sweep
runs, `bazel run //blocks/ota:ota_sweep -- scratch/<sweep>.txtpb`: its sweep's
spec is `ledare.spec.data_spec:<file>`, its verification's spec of data
(`ledare_verification`'s `name_data_spec`), and `--process` names the module of
the gradients that every spec assumes, which its expressions read
(`process().threshold_gradient`), both from its target; it runs the measurement
types' libraries that the verification gathers, which the block's
`name_measurement_types` forwards.

Each variant's spec runs as its check runs it: the runner's steps, through its
crate, in the variant's process, each type's calls answered by its own code, and
each session through the run's shared sessions; its `--tests` and its file's
`tests` name the spec's tests as its reports do, `test_<name>`. A variant's
record is what the spec check of its parameters records
(`//blocks/ota:ota_sweep_data_test`).

## Results

In the output directory:

- `report.txtpb`: a `ledare.SweepReport`. For each variant, its complete
  parameters, layout size, matching, electromigration, sign-off, voltages,
  resistor currents, poly currents, high-voltage wells, DRC, LVS and symmetry
  reports (each check that `volts` counts in its field named by its key) and two
  `SpecReport`s (schematic and extracted) with **every measurement at every
  condition**, not only the worst, and the mismatches of Ledare's choosing that
  its Monte Carlo tests rest on (`chosen`): Ledare's estimates of what the PDK
  doesn't publish, as gf180mcuD's poly resistor's, which the variants' samples
  deal as the block's checks' do, and Ledare's readings of the PDK's documented
  matching, each with how far to trust it, and what the block or the sweep's
  file declines or overrides (`declined`, `own_percent_um`), which the table's
  legend says in a sentence each; the record's `declined_estimates` and
  `estimate_overrides` are the sweep file's. To see why a variant fails, look
  for its measurements with `passed: false`, or render a point with
  `@ledare//ledare/spec:datasheet -- --sweep-variant <name> report.txtpb`. A
  report that a sweep wrote before its conditions recorded quantities
  (`temperature`, `vdd`, `swept`) doesn't parse: render it with the revision
  that wrote it, or sweep again. Use `--output` to write a generated table, and
  `--check` to check it against those reports (see
  [Qualification tables](writing_a_block.md#qualification-tables), which says
  how a block renders its own spec checks' table). `error` says why a variant
  couldn't be checked (e.g. invalid parameters, or an exception in the layout
  generator). `undeclared` lists the cells that the variant places that no
  target declares (see [Children](#children)).
- `<variant>/parameters.txtpb`: the variant's complete parameters, ready to copy
  into the block's parameter file.
- `<variant>/layout.gds`: its layout, e.g. to look at in KLayout.
- `<variant>/extracted.spice`, `<variant>/schematic.spice`: the extracted
  netlist and the netlist LVS compared it with.
- `<variant>/drc/`, `lvs/`, `pex/`: Magic's and netgen's files and logs.
- `<variant>/log.txt`: everything the variant's checks printed.

## Children

A parent's sweep may vary its children's fields like any other, such as the
sizes of the buffer's stages, the inverter and its variant `inverter_x3` (see
"Blocks of blocks" in
[writing_a_block.md](writing_a_block.md#blocks-of-blocks)):

```textproto
pdk: "sky130A"
variants { name: "base" }
variants { name: "second_wide" parameters: "second { wn { um: 3.0 } wp { um: 7.5 } }" }
variants {
  name: "first_x3"
  parameters: "first { wn { um: 2.52 } wp { um: 6.3 } well_tap_between_rows: true }"
}
```

A variant that changes a child's field, unless to another child's parameters,
places a cell that no target declares, which the block's children test would
fail for, as no test of the child checks it. No layout action draws that cell,
so the sweep draws the cells of the blocks that a variant places itself, in its
process, each with the layout of the child of the block's target that lays it
out, and theirs in turn, which its arguments carry by their fields
(`--child-layout`), and gives them to the variant's layout as data, as the build
gives a layout action its children's cells. The sweep checks the variant all the
same, and reports each such instance as the children test would name it: it
builds the variant's schematic and the benches of every test of its spec, as
that test does, and classifies their modules with the block's children on the
process and the blocks that it depends on, which its arguments carry. The table
then has a column, `undeclared`, of how many such modules each variant places,
and lists them after it (this sweep took a minute and a half, with
`--jobs=2 --workers=2`, before the sign-off checks' columns):

```
variant      size µm   DRC  LVS  sym  match  em  undeclared  area                 energy         energy_budget  falling_delay  rising_delay   output_high    output_low      peak_gain    switching_threshold
base         5.2x11.8  0    ok   -    -      ok  -           61.2µm^2 / 61.2µm^2  390fJ / 416fJ  401fJ / 426fJ  182ps / 235ps  190ps / 275ps  1.62V / 1.62V  626µV / 768µV   62.4 / 64.5  988mV / 988mV
second_wide  5.2x13.5  0    ok   -    -      ok  1           69.9µm^2 / 69.9µm^2  401fJ / 429fJ  413fJ / 440fJ  180ps / 245ps  183ps / 271ps  1.62V / 1.62V  698µV / 1.14mV  62.6 / 64    988mV / 988mV
first_x3     5.2x11.8  0    ok   -    -      ok  -           61.2µm^2 / 61.2µm^2  405fJ / 438fJ  420fJ / 451fJ  136ps / 194ps  153ps / 228ps  1.62V / 1.62V  626µV / 768µV   58.7 / 62.9  651mV / 651mV

Worst value over the spec's conditions: schematic / post-layout; of a statistic of Monte Carlo samples, its one-sided confidence bound, which its limit is checked against. '!n': fails at n conditions.

On sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal 1.8 V, is capped there, the highest that sky130A's voltage figures allow them, where its models of them are valid (SkyWater's device details: the operating voltages where the SPICE models are valid): static_levels states 1.1 of nominal.

Undeclared: cells that no target declares, which the block's children test would fail for. To adopt a variant that places one, make it a target first: a child's module at other parameters as a ledare_variant of the child, which the block names in children, and another block's module that is no child by naming its target in children (sweeps.md, "Children"):
  second_wide: X2: made by blocks.inverter.inverter:inverter at parameters that are no child's: they differ from second (//blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; wp.um: 7.5, not 6.3
```

`second_wide`'s second stage is at sizes that no target declares; it is compared
with `second`, the child whose field the variant changed, and otherwise with the
child whose parameters differ from it in the fewest fields. `first_x3` places
none: its first stage is at `inverter_x3`'s parameters, a declared target's,
which the buffer names as its second child, but only with the well tap between
its rows that `inverter_x3` sets on sky130A. Without it, the first stage is
`inverter_x3`'s circuit drawn without the tap, and the layout fails to draw: the
well tap changes the layout but not the circuit, whose hash names the cell, so a
cell can't place one circuit drawn both ways ("two different cells are named
inverter_d46d8e1fde92"). So does any stage at another stage's widths that
differs from it in the tap alone. `report.txtpb` has each instance in the
variant's `undeclared`: its path, by which the children test names it (in a
bench, after what declares the bench), how many more instances its module has,
the generator that made it, the nearest child, by its field and target, and how
their parameters differ. If the benches can't be built at a variant's
parameters, as when a bench of a test, run or not, raises there,
`undeclared_error` says why, the column says `error`, and the variant's checks
run all the same.

A sweep of a block that names no children and depends on no other block reports
nothing of this, as it builds no benches to find such cells: no column, no
`undeclared` and no `undeclared_error`. One of a parent whose variants keep
their children's fields reports no instances either, as long as none of the
parent's own fields sizes another block's module (a variant that changes one
that does, as a child's size that the generator derives from it, or a bench's
load of another block, is reported too); it has the column only if a variant's
benches can't be built, which says `error` there, as above.

A winner that needs such a cell is made a target before it is adopted, as every
use of a block is a target whose whole suite runs at its parameters (see
"Variants" in [writing_a_block.md](writing_a_block.md#variants)). A child's
module at other parameters becomes a `ledare_variant` of the child at those
parameters, with the requirements of the parent's use, which the parent names in
`children`, or, if the child is already a variant for that use, as `inverter_x3`
is, new values of it. Another block's module that is no child, which the list
says is "the code of" that block, becomes a child: name its target in
`children`, with a field of the parent's parameters for it.

## Adopting a variant

Copy the changed fields from the variant's `parameters.txtpb` into the block's
`parameters/<pdk>.txtpb`, with a comment saying why (what the sweep showed, and
what the alternatives cost), then run the block's tests. A parent's children's
fields are filled in from their targets, and the build refuses them in its
files: change the child's target instead, as [Children](#children) says.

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

## A sweep as Bazel targets

A sweep can be a BUILD file instead of a sweep file: `ledare_sweep`, which
`ledare/sweep/sweep.bzl` gives any package of this repository's, for instance a
git-ignored one, as its `scratch/` is. It makes a variant of the block for each
variant, `<name>_<variant>`, with every check of the block at it, which are the
block's own targets, so that Bazel caches each variant's checks, runs them as it
runs a block's, one CPU each, as many at once as `--jobs` allows, and builds
again only what an edit changes. Here `scratch/sweeps/inverter/BUILD.bazel`:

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

`grid` makes every combination of its fields' values, each variant named by its
fields and values, a quantity's unit with its number (`wn1p2um_wp3p0um`), so
that `grid(wn = [{"um": 1}, {"nm": 1}])` is two variants, `wn1um` and `wn1nm`;
two values that would still name one variant, as `True` and `"true"`, fail when
the BUILD file loads, naming both. `variants` also takes a dict from each
variant's name to the fields that it sets over the block's parameters on the
PDK, as `json.encode` gives them, as no attribute of a macro holds a nested
dict: `{"base": json.encode({}), "wide": json.encode({"wn": {"um": 1.5}})}`. A
variant's fields merge over the block's as a variant's file does (see
[writing_a_block.md](writing_a_block.md#build)). A sweep's variant may set any
field of the block's parameters, wherever the sweep's package is, where any
other variant outside its block's package may set only the fields that the block
exposes, `[(ledare.variant) = true]` on its parameters message's fields:
`{"l": {"um": 0.5}}` sweeps the inverter's length too, which it doesn't expose.
Every variant keeps the block's requirements. `has_layout = False` sweeps a
block without a layout, and `simulation_stages` states its block's schedule
where it isn't Ledare's default, as a variant states each: a variant's analysis
fails where it isn't the block's, naming the sweep and the argument to state.

A sweep takes, as a sweep file does:

- `clear`: a dict from a variant's name to the fields of the block's parameters
  that its merge clears before its fields merge over them, each a path of field
  names joined by `.`, as a sweep file's `clear`:
  `clear = {"least_wires": ["wire_width"]}`, a singular field too, which no dict
  or file can unset. A quantity is cleared whole; a required field can't be
  cleared, as the merge would find it unset: set it instead.
- `verification`: a `ledare_verification`, of the block's parameters and
  requirements messages, whose bench and spec every variant runs in place of the
  block's, as a sweep file's `--spec=` did: a spec of the tests in question,
  say, or of other tests.
- `tests`: the spec's tests that each variant's spec checks plan and report
  alone, as a sweep file's `tests` and a spec test's `--test` name them,
  `test_<name>`: `tests = ["test_static_levels", "test_delay"]`, every test
  where it names none. A test that the spec doesn't have fails the checks'
  planning, naming the spec's tests. A child's variant checks every test of its
  own.
- `exceptions`: a `.txtpb` file of the sweep's package, a `ledare.Exceptions`
  whose `target` is the sweep's name, of `estimate_decline` and
  `estimate_override` entries alone, as a block's exceptions file states them:
  what every variant takes of Ledare's estimates in place of what the block
  takes of the same estimate. Each variant takes the block's own declines and
  overrides and its figures for its transients, as its tests do, with the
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
- `children`: a dict from a field of the block's children to the child whose
  fields a variant changes there, as no macro can read a block's children when
  its BUILD file loads: the block's child, to keep its other fields and its
  use's requirements, or another block or variant of its code. A variant's dict
  that sets that field, a dict of the child's fields, and a path of `clear` that
  begins with it, are the child's: the sweep makes a variant of the child at
  them, `<name>_<variant>_child_<field>-`, its field ending with `-`, which no
  field's name holds, so that no child's targets are another's, which the
  variant places in that field, so that its layout draws the child variant's own
  cell and its children test finds no cell undeclared. The table lists each
  variant's child variants under it, and the record's `children` names them.
  `child_simulation_stages` states a child's schedule, `{"load": "3"}`, a count
  as a string, as no attribute holds a dict of ints, which each of its variants
  states. A child's variant has a layout, as its block has, whatever the swept
  block has, as a block without a layout may place a child with one: list in
  `children_without_layout` each field whose child has none, which its variant
  then states (`has_layout = False`). In a sweep with `layout = False`, no
  variant draws a layout, its child's neither.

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

Run it:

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

With a remote cache or executor, add `--nobuild_event_json_file_path_conversion`
to the build, so that the event file names each report by its local path, which
the reader reads, rather than by its remote URI (`bytestream://...`); the
reports are top-level outputs, which Bazel downloads by default
(`--remote_download_outputs=toplevel`). The reader names a report that it can't
read, in its column, never leaving it out without a word.

The table has the sweep file's columns, its legends and its lists, which one
program, in Rust, writes for `<name>_all` and the reader alike, the bytes that
the binary writes of the same reports, and the record is a `ledare.SweepReport`,
which `//ledare/spec:datasheet` renders, as the binary's are, but for its
variants' `parameters`, which are each variant's
`<name>_<variant>_<pdk>_parameters` target. A check whose report failed to build
shows `error` in its column, and its words are in the record: in its report's
`error`, an LVS report's `result` (its column `FAIL`), the sign-off report's
`errors`, or, for DRC, symmetry and the layout, whose cells give the variant's
size, the record's `check_errors`, which the table lists under "Check errors". A
spec check's report that failed to build shows `error` in its half of each
measurement's cell, before or after layout, and its words are listed under "Spec
errors"; where no variant's spec check built, which leaves no measurement's
column, a `spec` column shows it. The variant's other columns stand. A failure
of one of the variant's own targets, its `name`, its parameters or its
requirements, is the variant's error, once, its row, where it kept every report
of the variant from building; where some built, as a failed merge of its
requirements leaves its layout's checks, it is the failure of each report that
it kept. A solver stage that two variants' reports share is each one's failure.
An entry that Bazel stopped for another reason than a failure, as `SKIPPED`,
says so where its report didn't build. Each variant's reports and views are its
targets, as a block's are:
`bazel build //scratch/sweeps/inverter:widths_wn1p2um_wp3p0um_gf180mcuD_signoff_view`,
`_parameters_view`, `_spec_view`, `_render`, `_drc_report`.

`layout = False` sweeps a block that has a layout without drawing it, for quick
screening, as a sweep file's `schematic_only` does: no variant has a layout,
fill, DRC, LVS, extraction or spec check after layout, and nothing of it draws.
Each variant's spec check before layout plans without the layout's cells, so a
test that reads the layout, as the inverter's `test_area` reads `layout().area`,
is an error in its report, which the table lists under "Spec errors": the
runner's words for a block under test without a layout's cells, "... has no
layout generator, so its spec can't measure its layout". Leave such a test out
of the spec, or keep the layout. Each variant has a circuit-only sign-off of its
circuit from its schematic: the circuit's sign-off,
`<name>_<variant>_<pdk>_circuit_signoff_report`, the well bias, the device
sizes, the MOS capacitors' gate area and the speed-critical fanout, which the
table shows as `signoff`; and the checks that read the electromigration check's
pool and no drawn cells, the diode bias, the hot carriers, the preferred
resistor currents, the resistor currents and the voltages, the pool simulated
from that circuit, which it shows as `volts`. The table has no size, DRC, LVS,
`sym`, `match` or `em` column, and each measurement's cell is the schematic's
alone. The inverter on gf180mcuD at its parameters:

```
variant  signoff  volts  delay   energy  energy_budget  output_high  output_low  peak_gain  switching_threshold
base     ok       2      64.5ps  169fJ   170fJ          3.63V        485nV       13.4V/V    1.3V

Spec errors:
  base, schematic: test_area: blocks/inverter/inverter.spec:74:31: inverter_319030bd2adb has no layout generator, so its spec can't measure its layout
```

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
`<name>_x_gf180mcuD_parameters.binpb` is, which the sweep refuses when its BUILD
file loads. Its tests are tagged `manual`, so that `bazel test //...` runs none
of them; each runs by its label. To keep a variant, declare it with
`ledare_variant` (see "Variants" in
[writing_a_block.md](writing_a_block.md#variants)), or adopt it
([Adopting a variant](#adopting-a-variant)).

A sweep of Bazel targets does what the binary does: `tests` selects tests, and
`layout = False` is its `schematic_only`, but that a test that reads the
layout's size is an error, where `schematic_only` draws the layout for it.
`volts` counts the voltages against the block's own figures for its transients,
as the binary's does.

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
  `single_cuts { nets: "x" why: "..." }`, which replaces the base's statements,
  so repeat those that it keeps; `clear: "single_cuts"` states none.
- A sweep reads some of the block's sources as it goes, through runfiles that
  link into the source tree: each variant reads its parameter file when it
  starts, and each worker reads the block's diagram or script as it draws. Edit
  them while it runs and some later variants run the edited code, others not;
  explore an edit in another worktree.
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
  adopting it. A limit on area is a column of the table like any other, and a
  `schematic_only` sweep checks it too, as the spec draws the layout to measure
  it.
