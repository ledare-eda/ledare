<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Declared simulations

Every simulation that a check reads is declared before the check runs, and
planned, merged and simulated in the check's pool, before any figure is read: a
check reads prepared results, and can't start a simulation or discover more
work. This guide describes how a spec's simulations are declared and planned,
how populations and adaptive searches work, what operating-point data each
simulation captures, and how Bazel schedules and caches them.

A block's bench and spec are data, `<block>.bench` and `<spec>.spec`
([bench_format.md](bench_format.md)), whose instances measurement types measure
([measurement_types.md](measurement_types.md)).

## A spec's simulations

A test names the instances of the bench that it reads, each labelled with a name
of its own, and reads each one's result by that name, as the OTA's frequency
response does ([ota.spec](../blocks/ota/ota.spec)):

```python
"frequency_response": test(
    conditions = pvt,
    measures = [dc_gain := bench().dc_gain, loop := bench().loop],
    expect = [
        at_least(
            amplitude_db(dc_gain.dc_gain),
            r().min_dc_gain,
            label = "dc_gain",
            doc = "The gain in V/V, a ratio of amplitudes, held to the requirement in dB.",
        ),
        ...
    ],
),
```

The runner plans a check as calls on its instances' types: one call for each
test, condition, measure and sample. Each type's program answers its calls with
the simulations that it plans as data: as many independent simulations as its
kind of measurement needs, or a search's stages, each planned from the stage
before ([Adaptive measurements](#adaptive-measurements)). Each round writes its
plans into the stage's file of simulations, which the PDK's compile program
compiles into its sessions' requests, and its solve program simulates them,
through the PDK's declared simulator (`PdkInfo.simulator`,
[pdks.md](pdks.md#simulator)); after the last round each call's extraction gives
its figures, which the report actions hold to the spec's expectations. Two calls
whose requests are the same share one simulation, as the pool simulates each
distinct request once. A test that reads several instances names each, so that
two results of one type, as a figure at either end of a range, stay apart.

A test of Monte Carlo samples or gradients should measure an instance that
simulates only what it reads, rather than one that simulates another analysis
too, since each sample simulates its instance's analyses again: the OTA's
`offset` is an `AmplifierOffset`, an operating point alone. A bench may give
each figure an instance of its own at no cost in sessions: the requests of a
fixture's operating points and AC analyses that differ only in those analyses
and its own sources' DC values simulate in one session, a Monte Carlo chunk's
seed by seed ([Bazel ownership and caching](#bazel-ownership-and-caching)).

## Populations

A test measures a population of an instance:
`monte_carlo(bench().offset, samples = 50)`, its samples, or
`gradients(bench().offset)`, the sixteen cases of a gradient across the block.
Its expectations read the population through a statistic,
`3 * sigma(offsets.offset)`, `abs(mean(offsets.offset))` or
`threshold_sensitivity(cases.offset)`
([bench_format.md](bench_format.md#a-spec)), or a value of each sample that a
derived value reduces over the test's conditions, each part's drift over
temperature, `3 * sigma(drift)`, its samples paired by their numbers. A
statistic of samples is checked by its one-sided bound at 95 % towards the
limit, not by its estimate: a standard deviation of 50 samples is held to its
limit at 1.2 times the estimate. The report gives both. A statistic of samples
that don't spread, which measure no mismatch, is refused: leave out what is the
same in every sample, such as an endpoint line's errors at its own codes.

Every sample is planned once and supplied in sample order. Sample k has seed k,
and deals mismatch and no process variation. Each device's mismatch is dealt
from k and the device's identity, its path of instances and, after layout, which
of its units it is, so that a layout change that keeps a device keeps its
values, and the same sample before and after layout differs by what the layout
does, to first order: a MOSFET's fingers are ranked by where they stand, and
resistors or capacitors that an extracted card can't be told apart among — of
one cell and size on the same flat nets (for a capacitor, with its top and
bottom plates in order; for a resistor, its two ends either way round and its
body net) — are pooled and their extracted cards dealt in the netlist's order to
the pool's devices by name, each as many as its multiplier, so that every
schematic unit's draw is dealt to one card and a change that reorders them
exchanges their values and leaves the pool's sum; each extracted passive of a
cell whose mismatch the PDK or a loaded Ledare estimate deals must have a width
and length equal to its schematic device's in whole nm (rounded half to even as
LVS reads capacitor sizes, even for resistors where LVS allows a size
tolerance), or the post-layout check refuses it. Complete SKY130 sessions retain
their eight seeds, including unused seeds in the final session. Sample counts
and statistical reductions do not depend on scheduling. Nominal results and
mismatch samples remain different requests, and mismatch samples simulate in
solver actions of their own, with the simulator's mismatch model set
(`mismatch_models`, [pdks.md](pdks.md#simulator)) that takes each device's
values from its instance. Where a PDK's models draw no mismatch of a cell, the
samples deal the PDK's own where its other models draw it, as gf180mcuD's
unsalicided p+ poly resistor's; else one from the PDK's documented matching or,
where it documents none, from the PDK package's mismatch estimate (declared on
`ledare_simulator.estimates`), as gf180mcuD's 1 kOhm a square poly resistor's,
or the block's own figure in its place, or none where the block declines it
([BUILD](writing_a_block.md#build)). The spec's report, its test and its tables
name Ledare's reading of the documented matching and the PDK package's estimate,
with the tests that rest on them, and not the PDK's own figure that the copy
puts back.

A spec's samples deal mismatch to every device that varies. To learn which
devices make a statistic's spread, simulate the same samples with mismatch dealt
to chosen groups alone, in a look, and pair them seed by seed
([looks.md, A mismatch budget](looks.md#a-mismatch-budget)).

`gradients(...)` measures the sixteen signed cases in the framework's stable
order (`ledare/spec/gradient_cases.bzl`), each a gradient of threshold or of
current factor, of the NMOS or the PMOS fingers, along x or y, both ways. A
sensitivity is the measurement's change per unit of gradient, in its values'
unit over the gradient's, an offset's in `V/(V/m)`, a length, and in `V/(%/mm)`.
Case ids do not change random seeds. The spec check after layout reads the cells
that the block's layout action drew for its extracted fingers' places. The check
before layout reads none of the block's layout, so it leaves a test of
`gradients(...)` to the check after layout, which judges it, and reports it as
Unchecked
([writing_a_block.md, Gradients across the die](writing_a_block.md#gradients-across-the-die)).

## Adaptive measurements

A measurement whose next request depends on a result is a multi-stage search
([measurement_types.md](measurement_types.md)), such as a comparator's
`RegenerationOffset`: after each stage, the measurement receives its completed
waveforms and its serialized state, and emits either another stage or a final
result. Every transition runs once, and earlier transitions are never replayed.
A step contains at least one simulation; an early finish makes no later solver
requests, and requesting more than `max_stages` is an error.

## What every simulation keeps of its operating point

Every deck keeps, beside its analyses' plots, an operating point of each request
at each seed, so that a view of the results can show it on the block's schematic
and on the bench's fixture, at every simulated condition, before and after
layout: once a seed, after the seed's analyses, never at each point of a sweep
or a transient.

A session's result is a directory: `session.binpb`, of its request's digest and
its text outputs, and each plot of ngspice's, a `.raw` output, as an
[Arrow IPC file](https://arrow.apache.org/docs/format/Columnar.html#ipc-file-format)
named as the output with `.raw` replaced by `.arrow`, version 3 of Ledare's plot
format. The solve program renames each vector of ngspice's raw plot, which the
deck saves by ngspice's name in lower case, `v(xdut.mid)`, `i(vvdd)`, to
Ledare's label of it by the request's table of the plot's role: `v(DUT/mid)`, a
net by its path in the schematic with `/` between its parts, and `i(VDD)`, a
source by the fixture's name. Each vector is a float64 column named by its
label, with its label, kind and unit in the field's metadata
(`ledare.waveforms.name`, `.kind`, `.unit`); a complex plot's are two columns,
`real(v(DUT/mid))` and `imag(v(DUT/mid))`. The schema's metadata names the plot
by its role, `op`, `dc`, `ac`, `tran`, `noise`, `capture` or `noise_totals`
(`ledare.waveforms.plot`). Tools that read Arrow, as pyarrow, open it. To read a
pool's waveforms, don't look for these files in Bazel's output tree: write a
look, whose tables name each call, its condition and its figures beside the
plots that it read ([looks.md](looks.md)).

What it is: the DC solution of the circuit with every independent source at its
DC value, at the request's condition (its corner, temperature and, of a Monte
Carlo sample, its seed's mismatch). A source's DC value is the netlist's, or
what an `alter` of the deck last set: of a deck of operating points and AC
analyses, the testbench's own sources' values, and an `Op(sources=...)`'s, which
persist. So after a DC sweep it is at the swept source's own DC value, not at a
point of the sweep, and after a transient it is the transient's starting point
only where each source's DC value is its waveform's value at time 0: a pulse
from 4 V of a source of DC 2 V is at 2 V here. It is solved at the tolerance and
on the matrix solver of the request's last analysis, as that analysis solved its
own operating point: `reltol=1e-6` after an `Op` or a `Dc` (a gradient's
tolerances under one), `reltol=1e-3` after an `Ac`, a `Tran` or a `Noise`, and
on SPARSE after a `Noise`, after a layout check's transient of an activity and
after a transient that a look meters
([looks.md](looks.md#a-devices-terminal-current)), which solve on it.

- `<s>_op.raw`, kept as `<s>_op.arrow`, of role `capture`: a raw plot that
  ngspice names "Operating Point" (plot prefix `operating point`), of one point
  of real vectors: what the deck's analyses save, the testbench's nets but its
  ground, its voltage sources' currents, `i(VDD)`, a look's meters' among them
  ([looks.md](looks.md#a-devices-terminal-current)), the probed nets, the nodes
  that a reading of a terminal or a port reads
  ([bench_format.md](bench_format.md#a-terminals-or-a-ports-voltage)), and the
  nets that a look saves
  ([looks.md](looks.md#a-net-that-the-type-doesnt-probe)); and the voltage of
  every net inside the testbench's instances, at every level, but their ports,
  labelled by its path in the schematic, `v(DUT/mid)`, `v(DUT/X1/n1)` for net
  `n1` of instance X1 of DUT. The deck saves such a net by the path of the
  instances' SPICE names, `x<instance>`, which ngspice's raw plot names in lower
  case, `v(xdut.xx1.n1)`. Of an extracted block, it saves its schematic's nets
  by the nodes that the extraction names them by, and labels each by that node's
  name, as one part of its path: net `n1` of X1, `v(DUT/X1/n1)` before layout,
  is `v(DUT/XX1.n1)` after it, where the extraction has flattened X1. A look and
  the views read either by the schematic's path, through the compile program's
  binding of the one to the other. These saves of every net never take a piece
  of wire between nets (`mid.t3`); the nodes that a reading of a terminal or a
  port reads, above, may be such pieces. A net whose name as the deck saves it,
  `v(xDUT.xX1.n1)`, is longer than 500 characters is left out, as ngspice aborts
  on saving one of 515 or more.
- `<s>_devices.show`: UTF-8 text, ngspice's `show` of every MOSFET, diode,
  behavioural source, voltage and current source, controlled source and inductor
  that ngspice built, at the same operating point (MOSFETs: `id`, `vgs`, `vds`,
  `vbs`, `vth`, `vdsat`, `gm`, `gds`, `gmbs`, `cgg`, `cgs`, `cgd`; diodes: `id`,
  `vd`, `gd`, `cd`; sources and inductors: `i` and/or `v`). Resistors and
  capacitors aren't listed, as `show r` and `show c` would list every piece of
  an extracted netlist's wiring.
- `<s>_<i>_noise.raw`, kept as `<s>_<i>_noise.arrow`, after each `Noise`
  analysis `<i>`, of role `noise_totals`: a raw plot that ngspice names
  "Integrated Noise" (plot prefix `integrated noise`), of one point:
  `output_noise_total` and `input_noise_total`, which ngspice's raw plot names
  `v(onoise_total)` and `v(inoise_total)`, the rms output and input noise over
  the analysis's whole band, and the rms output noise that each non-parasitic
  device contributes over it. The devices' noise powers add up to the total
  before layout; after layout they add up to less, as the total holds the
  extraction's wiring resistors too.

Where the operating-point capture's solve fails, as where no Newton iteration
from the circuit's DC values converges though every analysis did, the session
doesn't fail: `<s>_op.raw` is then a plot of the same name of one vector,
`no_operating_point`, of value 1, and `<s>_devices.show` is the one line
`no operating point`. A reader tells "no operating point" from "not captured"
so: the outputs are there, with the marker, for every request and seed of every
deck.

One failure of the capture still fails the session: where its solve converges
and ngspice's load of the circuit after it doesn't, ngspice writes
`error: circuit reload failed.` to stderr, which the kernel takes for an error.

How a listing's values read, in SI units:

- A MOSFET's (BSIM4's) `vgs`, `vds` and `vbs` are its netlist's gate, drain and
  bulk less its source, times its type, an NMOS's as they are and a PMOS's
  negated: a PMOS in saturation has positive `vgs` and `vds`, and one whose
  drain is above its source a negative `vds`. Its `id`, `gm`, `gds`, `gmbs`,
  `vth` and `vdsat` are of its channel in the mode that BSIM4 solves it in,
  which takes the terminal of the higher `vds` as the drain: `id` is positive
  whichever way the device conducts, `vth` and `vdsat` positive of a PMOS too,
  and of a device with a negative `vds` they are those of the same device turned
  round. `id` and `gm` are the whole device's, its multiplier included. `cgg`,
  `cgs` and `cgd` are BSIM4's: `cgs` and `cgd` are derivatives of the gate's
  charge, negative as it gives them.
- A diode's `vd` is its anode less its cathode and `id` its current from anode
  to cathode; a voltage source's `i` its current into its positive terminal,
  through it, to its negative one, as ngspice's `i(v...)`; a current source's
  `v` its voltage; a testbench's switch's (circuit.proto's `Switch`), the
  behavioural source `b<name>` that it is written as, `i` its current from `a`
  through it to `b` and `v` the voltage `v(a, b)`, and its control's source's,
  the controlled source `g<name>#control` of 1 S, `i` the control `v(cp, cn)` as
  a current, in A, and `v` the control negated; another behavioural source's, a
  controlled source's and an inductor's as ngspice gives them.

A listing names each device of an extracted block by its card's path:
`m.xdut.x7.m0` is the device that card X7 of the extraction of DUT instantiates.
Which schematic device that is, and which of its fingers, comes from the
extraction's mapping (`ledare/spec/dut/places/places.rs`), which gives each
card's schematic device by its name (`Place.instance`, `Place.device`), as a
block under test carries it (`Annotated.places`, and `Annotated.units` with each
finger's rank). A dummy's card has none, as no place or unit names it. A
schematic MOSFET of several fingers appears as several listed devices, one per
finger.

## When an operating point fails

Every analysis a request asks for that requires a DC operating point — `Op`, the
initial operating point of `Tran`, `Ac` and `Noise`, and every point of a `Dc`
sweep — must converge to a finite DC solution. Unlike stock ngspice, Ledare's
bundled ngspice binary has no transient operating-point fallback (`OPtran`) by
construction: any `optran` command with a non-zero step size is an error, while
every compiled deck still emits `optran 1 1 1 0 0 0` so that the `optran` line
turns off stock ngspice's transient fallback if a deck is run by hand on an
unpatched build. The bundled simulator also rejects non-ground circuit equations
with no matrix entry in their row or column at setup (naming the first ten
missing nodes and counting any remaining ones), rejects non-finite iterates
(`±inf` or `NaN`), and, with the default `gshunt` of 0 that Ledare's decks use,
does not leak a diagonal `gmin` shunt after source stepping. When an analysis a
request asks for cannot find a DC solution through direct Newton iteration, gmin
stepping or source stepping, ngspice aborts it, and the solve publishes the
session with a record of the failure
([When an analysis doesn't complete](#when-an-analysis-doesnt-complete)). A
transient-settled endpoint is not a DC solution: on a circuit with no steady DC
state, a short transient stops at an arbitrary voltage that depends on
capacitances and step length and can produce fabricated currents or start a
transient volts away from steady state.

When an operating point fails for an analysis a request asks for, ngspice aborts
the analysis, of an iteration limit or, of a node with no matrix entry in its
row or column, a singular matrix, and the solve publishes the session with a
record of the failure: ngspice's reported error line (for example
`Error: circuit node <name> has no matrix entry in its ...` at setup, or
`Error: The operating point could not be simulated successfully.`) first, then
its other words of the analysis, and the tail of ngspice's log. The record is
cached, as any result is, and the pool's build goes on: the check fails at each
condition whose call reads the failed analysis, in those words, and measures the
others. ngspice's own output in the log — its `Last Node Voltages` table and
`Warning: singular matrix` messages — shows where it stopped, with the caveat
that `Last Node Voltages` reflects ngspice's last attempt, which may be source
stepping near zero supply and so may not name the nets that have no DC path.

By contrast, the post-analysis operating-point capture (`op` run after a seed's
analyses, redirected to `ledare_capture.log`) can fail to converge without
failing the session — for example after a `Dc` sweep whose swept points
converged while the circuit's resting DC bias does not. In that case the session
still publishes the requested analyses' plots, `<s>_op.arrow` holds a single
vector `no_operating_point` with value `1`, and `<s>_devices.show` contains the
single line `no operating point` (see
[What every simulation keeps of its operating point](#what-every-simulation-keeps-of-its-operating-point);
a circuit reload failure after a converged capture still fails the session).

In an extracted netlist, the usual cause of an operating-point failure is a net
with no DC path in that bias state — for example a node isolated between two off
switches, or the inner node of a NAND or NOR stack whose series devices are cut
off. Inspect the bias state, switch configuration or floating subcircuit rather
than relying on a transient fallback. To try a net tied through 1 GΩ, an `.ic`
or another solver, run the session's deck by hand
([Running a session's deck by hand](#running-a-sessions-deck-by-hand)).

## When an analysis doesn't complete

ngspice stops an analysis that it can't continue, such as a transient whose time
step falls too small, or any analysis whose operating point it doesn't find, and
says so (`tran simulation(s) aborted`). It then goes on to the deck's next line.
The bundled ngspice states when each analysis starts and how it ended, and the
solver records an analysis that ngspice aborted in its session's result and
writes the session whole, so that the pool's build goes on, and the record is
cached as any result is:

- **Which aborts are recorded.** Those of a failure of the solve at its
  condition, by the error that ngspice states the analysis failed of: an
  iteration limit, as of an operating point that it doesn't find, alone, of a
  merged session's member or at the start or a point of an AC, noise, DC or
  transient analysis; a time step too small; and a singular matrix, as of a node
  that no device gives an entry. An abort of any other error, as a device's
  model parameter that its setup refuses ("Fatal error: BSIM4v5: ... Effective
  channel length \<= 0") or a saved vector that the circuit hasn't ("analysis
  not run"), fails the session, and its action, in ngspice's words, its own line
  first.
- **What is recorded.** The analysis that aborted, by its plots, with ngspice's
  words of it, its error lines first, and the end of its log. Every analysis
  after it in the same reading of the circuit, and the operating point that the
  reading keeps after its analyses, are recorded as having followed it, as
  nothing shows that what ngspice computed after an abort is sound: in a merged
  session of several operating points, as after layout, one that isn't found
  takes those after it. Each Monte Carlo seed reads the circuit again, so a
  later seed stands, as it would in a session of its own.
- **Its plots.** Each plot of a failed analysis holds the rows that ngspice
  stored of it, a transient's up to where it stopped, and a mark in its
  metadata. It holds no rows where ngspice wrote none, as of an operating point
  that it didn't find, or of a transient stored from a later time that aborted
  before it.
- **Its readers.** A call that reads a failed analysis fails, in ngspice's
  words, and no failure becomes a sample: its test fails at its condition in the
  report, a search's call ends failed while the round's other calls go on, the
  verification view gives the error in place of its curves, an in-process caller
  raises `SimulationError`, and a sign-off check that reads it fails its report.
  Only a look reads what a failed analysis stored
  ([looks.md](looks.md#the-tables)).
- **What still fails the session**, and its action, which Bazel caches no
  failure of: an abort of an error that isn't the solve's, an analysis that
  ngspice didn't start, or interrupted, any `resume`, an error that ngspice
  prints outside what it says of a recorded abort, a plot that is missing or
  doesn't read, an exit that isn't the last analysis's, and a deadline. Ledare's
  decks don't pause or resume analyses, and the kernel runs a deck of the
  compiler's commands alone: one with any other, such as `stop`, `resume`,
  `shell`, or a redirection but the operating-point capture's, fails before
  ngspice runs, naming the command. The kernel goes by what the bundled ngspice
  states of each analysis, not by its words, so a title that holds them fails
  nothing.

A call of a seed's transient that aborted gives ngspice's words as its error:

```text
session 5997f0bf0878...: doAnalyses: TRAN:  Timestep too small; time = 1.625e-07, timestep = 1.5625e-23: cause unrecorded.
tran simulation(s) aborted
```

To find why it aborted, run its session's deck by hand with
[a tool of its own](#running-a-sessions-deck-by-hand): the session is the digest
that the error names.

## Running a session's deck by hand

A failed, aborted or surprising simulation often needs its deck perturbed to
find a cause: an element of the netlist changed, an `.ic` and `uic` added,
another `reltol`, `method=gear` or SPARSE tried, a floating node tied through 1
GΩ, a transient extended, or an aborted analysis run again from time 0. Each PDK
of the ngspice simulator has a program for that, `<simulator>_session_deck`,
which `ngspice_simulator` declares beside the simulator
([pdks.md](pdks.md#simulator)): `@ledare//pdks/gf180mcuD:ngspice_session_deck`
and `@ledare//pdks/sky130A:ngspice_session_deck`. It finds a session's request
on disk, writes the request's deck into a directory with the PDK's models, and
runs Ledare's own ngspice on that deck, edited however you like, reading its raw
files as Arrow files.

Its results are for finding a cause, not evidence for a spec or sign-off.
Nothing reads them, no build caches them, and the solver's checks don't apply to
what it runs. A cause found by hand becomes a change of the block, its bench or
its spec, which the block's check then simulates. A look reads what a pool
simulated and never runs a session ([looks.md](looks.md)). To learn which of the
extracted wiring changes a figure, no deck needs editing: a look takes the
wiring out part by part ([looks.md](looks.md#which-wiring-changes-a-figure)).

### Building it once

Build the program once with its runfiles, then call the built binary, so that a
loop of edits doesn't wait for the Bazel lock that a long `bazel test` holds:

```sh
bazel build --build_runfile_links @ledare//pdks/gf180mcuD:ngspice_session_deck
SD=$PWD/bazel-bin/external/ledare+/pdks/gf180mcuD/ngspice_session_deck
```

In Ledare's own repository the program is
`bazel-bin/pdks/gf180mcuD/ngspice_session_deck`. Its runfiles hold the bundled
ngspice and the PDK's sets of models, `ordinary` and `mismatch`, so building it
brings the models to disk, though a disk or remote cache answered every pool
that uses them. Built without `--build_runfile_links`, it doesn't find ngspice,
and says so. `bazel run @ledare//pdks/gf180mcuD:ngspice_session_deck -- ...`
works too, and
`bazel run --script_path=sd.sh @ledare//pdks/gf180mcuD:ngspice_session_deck`
writes a script that runs it without Bazel; that script reads a relative path
from the directory where `bazel run` wrote it, so give it absolute paths.

### Finding a session

A session is named by its request's digest, 64 hexadecimal digits:

- **A look's tables** name each plot's session (`plots.arrow`'s `session`
  column, and of a `failed after` call, `calls.arrow`'s `abort`,
  `<session>/<file>`; [looks.md](looks.md#the-tables)), and of a pool of the
  look's own, `<name>_plan` lists its first round's sessions
  ([looks.md, A query of the look's own](looks.md#a-query-of-the-looks-own)).
- **A failing build** names it: a call of an aborted analysis gives
  `session 5997f0bf0878...:` before ngspice's words, and a solver action's
  progress and failure name its request, `<digest>.binpb`.
- **`list`** lists the sessions on disk, under `bazel-bin` or under a directory
  that you name, a pool's, a look's, or a block's package. Each with its pool,
  its set of models and its stage, its request's size, whether its result is on
  disk and which analyses ngspice aborted, and the simulations that the pool's
  indexes name it for:

```text
$ $SD list bazel-bin/blocks/inverter
pool blocks/inverter/inverter_gf180mcuD_simulations
  0262affd1b2e3842069d98699c7a8ff234cd9739c7c480e32489ba156c0b344c  ordinary stage 0  2897 bytes  result
      static_levels/12/curve/0 #0
  2080774638190feafa5ec2958a46f8ab817323e3cf1290e70eb03823503fec4c  ordinary stage 0  2911 bytes  result
      delay/0/delay/0 #0
      delay/0/energy/0 #0
...
```

It reaches every kind of pool alike: a block's spec pools, a look's own pool and
sign-off's electromigration, hot-carrier and symmetry pools. A simulation is
named by its invocation and its position, and by its name where its type gave
one.

A pool whose compile or planning action a disk or remote cache answered can
leave its requests, its indexes (`compiled_<stage>.binpb`), or its simulations
(`simulations_<stage>.binpb`) in the cache: Bazel downloads only what a build
asks for. Where no request is on disk, `list` and `deck` say so and print the
command that brings them to disk; where a pool's requests are on disk without
its indexes or simulations, `list` names each missing file and prints the same
command, the pool's target built again with its requests, indexes and results'
protobufs downloaded:

```sh
bazel build --remote_download_regex='.*/([a-z][a-z0-9]*_requests_[0-9]+/[0-9a-f]{64}\.binpb|(compiled|simulations)_[0-9]+\.binpb|solve/[a-z][a-z0-9]*_results/[0-9a-f]{64}/session\.binpb)$' //blocks/inverter:inverter_gf180mcuD_simulations
```

The pool's target is its directory under `bazel-bin/<package>/`: a block's
`<block>_<pdk>_simulations` and `<block>_<pdk>_postlayout_simulations`, a
sign-off pool such as `<block>_<pdk>_electromigration_simulations`, or a look's
`<look>_simulations`. Building the test or the look that reads the pool, with
the same flag, works too. No simulation runs again: the cache answers each one.

### Writing the deck

```sh
$SD deck 2080774638 runs/delay0
```

`deck` finds the request whose digest begins with the prefix, under `bazel-bin`
or the directory given with `--in`, and refuses a prefix that begins none or
several, listing those. A request's path works in place of a prefix, as does a
look's `abort`. It writes `deck.cir` and `.spiceinit` into the directory, which
must be empty or absent unless you give `--force`. The deck's models are the
absolute path of the session's set in the program's runfiles, and its outputs
are written to `.`, where ngspice runs, as the solver writes them for the
session. A session of another PDK is refused, naming the model files that the
program's PDK lacks; `--models <directory>` names a set of models yourself.

A request's directory, `<set>_requests_<stage>`, says which of the PDK's sets of
models it simulates with. A request copied out of `bazel-bin`, as to keep it
while builds change what is there, has no such directory: give the set's
directory with `--models`, such as the program's own,
`<program>.runfiles/<repository>/pdks/gf180mcuD/gf180mcuD_models` of a session
of the ordinary set.

### Editing the deck

Edit anything: the netlist, the control section, or a control section entirely
of your own, `tran 1n 20n` and `write mine.raw v(out)`. Nothing holds the deck
to the commands that Ledare's compiler writes, its file names or its plots.

The control section runs after the netlist is read, so where it sets an option
with an `option` line, that line overrides the same option set by a `.options`
line in the netlist. The deck sets some options there before an analysis, such
as a transient's `option reltol=1e-3`, `option trtol=1` and
`option method=trap`, an operating point's `reltol`, and `option sparse` or
`option klu` where an analysis solves on SPARSE. To change one of those, edit
its `option` line, or add your own `option` line before the analysis; an option
that the control section doesn't set, a `.options` line in the netlist sets. The
deck's `.spiceinit`, the PDK's startup lines such as `set ngbehavior=hsa`,
applies as it does for the solver.

### Running it

```sh
$SD run runs/delay0
$SD run --timeout-s 600 runs/delay0
```

`run` runs the bundled ngspice on the directory's `deck.cir` in that directory,
with the environment that the solver gives it: cleared, `HOME` the directory, so
that ngspice reads its `.spiceinit`, and the bundled ngspice's statements of
each analysis on. It prints ngspice's statements, its error lines and its exit
status:

```text
ledare-status: tran started
ledare-status: tran completed
ledare-status: write ./0_0.raw
ledare-status: end
ledare-status: write ./0_op.raw
ngspice exited with status 0; its log: out/ngspice.log
wrote out/0_0.arrow of 0_0.raw: "Transient Analysis", 6 vectors, 1622 points
wrote out/0_op.arrow of 0_op.raw: "Operating Point", 5 vectors, 1 points
```

What the program writes is in the directory's `out/`: ngspice's log,
`ngspice.log`, and the Arrow files, each named in `out/.written`, its record of
what it wrote, with the SHA-256 of what it wrote. A run first removes the files
that the record names, an earlier run's, and no other. It refuses to run, and
removes nothing, where `out/` holds a file that no run wrote, where a file that
the record names no longer holds what the program wrote, as your own file put
there under one of its names, where the record names anything but a plain file
name in `out/`, or where `out` is a link: move your own files elsewhere. Each
file is recorded as pending before the program creates it, and its hash only
once it is whole, so a run cut short, by Ctrl-C, a shell's timeout or `kill`,
leaves nothing that the next run refuses: it removes a pending file whatever it
holds, as it does the record's temporary file, `out/.written.new`. It removes no
file outside `out/`, so an earlier run's raw and Arrow files that you keep
beside the deck, as `reference.raw` for the deck to `load`, stay as they are.

A run that SIGINT, SIGTERM or SIGHUP ends, as Ctrl-C and a shell's timeout send,
kills ngspice and every process that it started first. ngspice runs in a process
group of its own, which a terminal's Ctrl-C doesn't reach, so that `--timeout-s`
can kill it whole. SIGKILL ends the program alone, and leaves ngspice to finish:
prefer `--timeout-s`, or a timeout that sends SIGTERM first, such as
`timeout -k 10 600`.

A raw file's version is its contents, not its time or size: the program hashes
each `*.raw` file in the directory, whatever its name, before the run and after
it, and converts into `out/` what the run wrote:

- **A new file, or one rewritten**, is converted whole: `<name>.arrow` of a file
  of one plot, and `<name>.<n>.arrow` of each plot of a file of several.
- **A file of the same contents** is converted whole where ngspice states that
  its `write` wrote it (`ledare-status: write ./0_0.raw`), as a deck run again
  unedited writes the same plots. Otherwise the run didn't write it, an earlier
  run's or one that the deck reads, and it isn't converted: the program names
  it.
- **A file that grew, its first bytes its earlier contents**, as
  `set appendwrite` writes, had this run's plots appended after an earlier
  run's: only those are converted, each by its index in the file, as
  `combined.2.arrow`, and the program says which plots were an earlier run's.

The program tracks the run's directory alone: a raw file that a deck writes
outside it, as into a subdirectory or after a `cd` elsewhere, is neither tracked
nor converted.

The columns are ngspice's vectors by ngspice's names (`time`, `v(out)`,
`i(vvdd)`), with no units, and a complex plot's are two columns of each vector,
`real(v(out))` and `imag(v(out))`, as in a pool's.

A plot that ngspice writes unpadded, `Flags: real unpadded`, as with
`set nopadding` and vectors of different lengths, such as a sweep and a scalar,
is refused: each of its points holds a value of only those vectors that reach
it, and the file states no vector's length, so no value's vector can be told.
Write vectors of one length to a file, and a scalar to a file of its own. A raw
file that doesn't read, a plot of it, or one that holds no plot, as an empty
file, is named, and the run goes on: the other raw files, and the plots of the
file before the one that doesn't read, are converted.

An aborted analysis is a result, not a failure of the program: its statement
says so (`ledare-status: tran aborted 106`), ngspice exits with status 1, and
the plot that the deck wrote of it holds what ngspice stored. `--timeout-s`
kills ngspice past its deadline with every process that it started, as a `shell`
command's, and converts the raw files that it wrote by then, of a file cut short
its whole points. The program exits with status 1 where it can't run ngspice or
where a raw file or a plot wasn't converted, after converting the others, and 2
on a wrong command line.

An unedited deck gives the session's own values, bit for bit. A pool's Arrow
files hold the same columns in the same order, named by Ledare's names (`i(VDD)`
for ngspice's `i(vvdd)`), which the request's tables map.

### Reading the results

Ledare pins PyArrow and numpy, so reading the Arrow files needs nothing
installed. `@ledare//ledare/toolbox/ngspice/session_deck:python` runs a Python
script, or a line given with `-c`, with both, and the run's directory, absolute,
as `sys.argv[1]`, as a look's `<name>_python` does
([looks.md](looks.md#name_python)):

```sh
bazel run @ledare//ledare/toolbox/ngspice/session_deck:python -- runs/delay0 -c '
import sys, pyarrow.ipc as ipc
t = ipc.open_file(sys.argv[1] + "/out/0_0.arrow").read_all()
print(t.column("v(out)").to_numpy()[-1])'
```

A relative path, the directory's or a script's, is the directory's where the
command started, and a script runs there. Built once with
`--build_runfile_links`, it runs without Bazel, as
`bazel-bin/external/ledare+/ledare/toolbox/ngspice/session_deck/python runs/delay0 read.py`.

### Its limits

- **It is not a build.** Its results are on disk only, and they are no evidence
  for a spec, a sign-off check or a report.
- **It runs what you give it.** The solver refuses commands that Ledare's
  compiler doesn't write and holds each plot to its request's table; this
  program checks neither, so a deck that the solver would refuse runs here.
- **Its names are ngspice's.** A vector that you save is in no request's table,
  so no Ledare name or unit is given to any.
- **Its models are the program's build's.** The deck names the models' absolute
  path under `bazel-out`; a build that changes the PDK's models changes them
  under the deck. Write the deck again after such a build.
- **A session is all its members.** A session of several operating points,
  merged ([Bazel ownership and caching](#bazel-ownership-and-caching)), or of a
  Monte Carlo chunk's seeds, runs every member's analyses in its one deck.

## Bazel ownership and caching

`ledare_block` creates one shared simulation pool per PDK and
schematic/extracted circuit, before sharding checks. Ordinary measurements and
populations require one stage by default. A bench whose types search needs
enough BUILD capacity:

```starlark
load("@ledare//ledare:ledare.bzl", "ledare_block")

ledare_block(
    # Existing schematic, verification, parameters and dependencies...
    name = "strongarm",
    simulation_stages = 4,
)
```

`simulation_stages` bounds solver depth; a type's `max_stages` describes its
search. An insufficient BUILD capacity fails before any solve. The final
planning round requires all workflows to be complete. Every solve uses one CPU,
with no deadline of its own: a command's outer timeout bounds one that hangs.
Stage boundaries are barriers.

A pool's stages are targets, which the macro declares by the count when BUILD
files load: a planning round of each stage, `<pool>_plan_<stage>`, the last the
pool's own target, and each stage's results, `<pool>_results_<stage>`. So a
variant states its block's schedule where it isn't Ledare's default, as its
BUILD file can't read its block's: a variant of the StrongARM states
`simulation_stages = 4`. A variant that states another count, or none of a block
of more than one, fails to build, naming its block's count and what to state; a
variant can't schedule its pools otherwise than its block, as its schedule is
its block's. A sweep states the swept block's count for each variant that it
makes ([sweeps.md](sweeps.md)).

A spec check's pool says what its first stage plans, as its first planning round
runs, before any session solves: "The pool's first stage plans 314 distinct
simulations: 314 transients; 176 of them are Monte Carlo samples". Each
simulation that the runner plans is counted once, however many calls plan it, by
its costliest analysis; a few that it plans apart may still compile to one
request. It counts what the stage plans, not what is left to solve, nor
sessions: a transient, a DC sweep or a noise analysis is a session of its own
but where it is a Monte Carlo sample, whose chunk of seeds shares one, and
operating points and AC analyses share sessions where only their sources' DC
values differ. Transients usually take most of the time. Bazel prints the line
where it runs the round or fetches it from a cache; a round that is up to date
prints nothing.

Planning emits binary protobuf requests. Each distinct complete session gets one
canonical request file and one Bazel action. Identical requests in later stages
reference earlier results. Every pool's sessions are solved by one target,
`@ledare//ledare/sim/sessions:solve`, in a configuration that names the pool's
round, under paths that name no pool and no stage, so that with path mapping a
session is keyed by its request alone, and a session that one pool simulated is
answered from a disk or remote cache for every pool, stage, block and branch
that asks for it again; within one build without such a cache, each pool's
action runs. Path mapping is two lines of a project's `.bazelrc`, for the solver
alone, which [project_template/.bazelrc](../project_template/.bazelrc) sets,
with what they cost: they act on the project's own actions that opt into path
mapping too, the keys of every Rust, C++ autoconf and Clippy action change once,
and path mapping needs a sandboxed or remote spawn, so `--spawn_strategy=local`
fails the solver's actions. A project that can't have that comments them out;
without them, a session is keyed by its pool and its stage, and simulated again
in each that asks for it. A project made from the template before it set them
keeps its own `.bazelrc`, and sets the two lines itself, from the template's.
Requests of a stage whose testbenches differ only in their own sources' DC
values, of operating points and AC analyses alone, simulate in one session, and
a Monte Carlo chunk simulates seed by seed. Each pool takes its compile and
solve programs, its sets of models (`model_sets`, the ngspice simulator's
`ordinary` and `mismatch`), and the compile program's files, the ngspice
simulator's configuration (`<pdk>_simulation.txtpb`, compiled) and the PDK's
cards' facts among them (`compile_files`), from its PDK's `ledare_simulator`
(`PdkInfo.simulator`, [pdks.md](pdks.md#simulator)) — for the bundled
`ngspice_simulator` in `@ledare//ledare/toolbox/ngspice:defs.bzl`,
`@ledare//ledare/toolbox/ngspice:compile` and `:kernel`. Solver actions depend
only on their request, the simulator's set of models that it simulates with, and
the simulator's solve program (for ngspice, the solver kernel and pinned
ngspice) — not on bench, spec, measurement type or waveform analysis code — so
changes that produce identical requests reuse completed solver actions. An
analysis that ngspice aborts is recorded in its session's result
([When an analysis doesn't complete](#when-an-analysis-doesnt-complete)), and
the call that reads it fails; any other failure, a missing analysis among them,
fails its action. No error becomes a successful sample. Post-layout spec
planning requires verified extraction: for a layout that doesn't pass LVS it
fails, and so does the check.

A search's advances, each call's extraction and a spec view's show calls read
the pool's results in place: their requests name each analysis's plot, the Arrow
file that the solver wrote, and each series its vector there, holding no
simulated value, and each type's program reads the vectors that its type asks
for from the pool's results' directories, which its action takes as inputs
([measurement_types.md](measurement_types.md#the-program)). So no request copies
a waveform, and a type's requests stay small however long a block's transients.
The cost is in caching: a type's extraction, its answer to a search's advances,
and a spec view's show answers are keyed on every session of their pool that
their round reads, so a change to any of those sessions reruns each type's
extraction, advances and show answers. A type whose own sessions didn't change
gives the same responses, so that what follows its answers — its deck
compilations, simulations, reports and tables — isn't run again on its account,
and a show answer whose responses didn't change doesn't itself cause the view to
rebuild; a type whose responses changed reruns what reads them, as any change to
its results does (and `LedareBenchView` also takes the pool's ordinary results
directories directly for saved curves and operating points, so a change to a
session with the PDK's models still reruns the view even where every extraction
and show response is unchanged).

Each block/PDK has one schematic check and, with a layout, one post-layout
check. A check runs as a build action per shard, `<check>_report`, which holds
the spec's expectations to the extracted figures and writes a `SpecReport`
textproto whether or not the block meets its spec; its test, `<check>`, only
reads the reports, is small, and fails on any failed expectation or error,
printing each. The reports are what the block's qualification table is rendered
from
([writing_a_block.md, Qualification tables](writing_a_block.md#qualification-tables)),
and what a sweep or optimizer can read as data. `ledare_block.shard_count` deals
a check's test and condition cases to that many report actions, each on one CPU,
when its result processing warrants it. It doesn't control simulation execution;
`simulation_stages` owns that scheduling.

Judge a single test without adding BUILD targets:

```sh
bazel test //my_blocks/double_tail:double_tail_gf180mcuD --test_arg=--test=test_offset
```

The test's `--test` option can be repeated, each a test as a report names it,
`test_<name>`. It selects what the test judges from the reports, which hold
every test, so a cold run still prepares the entire pool and checks every test.
There are no per-test measurement batches or inline worker settings.

To simulate only a few tests, for a reading after a redraw say, mark them
`run_only = True` in the spec ([bench_format.md](bench_format.md#a-spec)), or
`run_only = <conditions>` to run them at some of their conditions alone. Both
checks then plan, simulate and report the marked tests alone, each call named as
the whole spec names it, its condition by its index among all of the test's, so
that a transient's or a DC sweep's session is the whole check's request, and
comes from the disk or remote cache when the marks are gone. Operating points
and AC analyses share sessions by their stage's members, so the marked tests'
sessions of those are their own, and run again in the whole check. A narrowed
check fails its test after its verdict of the marked tests, and a project's
`ledare_lint` refuses the marks where it lists the `spec` checker, so that no
commit keeps them.
