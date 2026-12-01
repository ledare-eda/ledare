<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Declared simulations

Every simulation that a check reads is declared before the check runs, and
planned, merged and simulated in the check's pool, before any figure is read: a
check reads prepared results, and can't start a simulation or discover more
work. This guide describes the pool: how a spec's simulations are declared and
planned, how a sign-off check declares its own, and how both are scheduled,
cached and measured.

A block's bench and spec are data, `<block>.bench` and `<spec>.spec`
([bench_format.md](bench_format.md)), whose instances measurement types measure
([measurement_types.md](measurement_types.md)). The sign-off checks' own
measurements and pools are their Rust planners'
([A check's own measurements](#a-checks-own-measurements)), and
`ledare.spec.bench` and `ledare.spec.preparation`, below, a tool's that runs a
bench alone; neither is a bench API for blocks.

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
            dc_gain.dc_gain,
            r().min_dc_gain,
            label = "dc_gain",
            doc = "The gain, measured in V/V, held to the requirement in dB.",
        ),
        ...
    ],
),
```

The runner plans a check as calls on its instances' types. `spec_runner plan`
reads the bench and the spec, checks them, and writes each type's calls
(`Requests`, holding `FixtureView`s and condition-free `Plan` calls) and its
separate compilation inputs (`CompileInputs`, holding the PDK, full `Fixture`s
and per-call conditions, never given to any type's program), one call for each
test, condition, measure and sample, `<test>/<index>/<measure>/<sample>`, on the
block under test that the check's `dut` program wrote. Each type's program
answers its calls with the simulations that it plans as data (`Planned.plans`):
as many independent simulations as its kind of measurement needs, or a search's
stages, each planned from the stage before
([Adaptive measurements](#adaptive-measurements)). For each type and round, the
framework's Rust deck compiler
(`//ledare/spec/measurements/framework:compile_rust`,
`LedareMeasurementCompile`) compiles those plans (`--plans`) against round 0's
`CompileInputs` (`--inputs`) into `PlannedSimulation`s, passing `done` and error
responses through. The runner gathers each round's compiled simulations into the
stage's plan and requests, which the pool merges and simulates, and after the
last round each call's extraction gives its figures, which the report's actions
hold to the spec's expectations
([decisions/specs.md](decisions/specs.md#the-runner), "The runner plans a spec
check as calls on its types' programs, ..." and "The runner's pool is ..."). Two
calls whose requests are the same share one simulation, as the pool simulates
each distinct request once. A test that reads several instances names each, so
that two results of one type, as a figure at either end of a range, stay apart.

A test of Monte Carlo samples or gradients measures an instance that simulates
only what it reads, rather than one that reads the same figure and simulates
another analysis too, since each sample simulates its instance's analyses again
([decisions/specs.md](decisions/specs.md), "A test of Monte Carlo samples or
gradients reads ..."): the OTA's `offset` is an AmplifierOffset, an operating
point alone. A bench may give each figure an instance of its own at no cost in
sessions: the requests of a fixture's operating points and AC analyses that
differ only in those analyses and its own sources' DC values simulate in one
session, a Monte Carlo chunk's seed by seed
([Bazel ownership and caching](#bazel-ownership-and-caching)).

## Populations

A test measures a population of an instance:
`monte_carlo(bench().offset, samples = 50)`, its samples, or
`gradients(bench().offset)`, the sixteen cases of a gradient across the block.
Its expectations read the population through a statistic,
`3 * sigma(offsets.offset)`, `abs(mean(offsets.offset))` or
`threshold_sensitivity(cases.offset)`
([bench_format.md](bench_format.md#a-spec)). A statistic of samples is checked
by its one-sided bound at 95 % towards the limit, not by its estimate: a
standard deviation of 50 samples is held to its limit at 1.2 times the estimate.
The report gives both ([decisions/specs.md](decisions/specs.md), "Monte Carlo
statistics"). A statistic of samples that don't spread, which measure no
mismatch, is refused: leave out what is the same in every sample, such as an
endpoint line's errors at its own codes.

Every sample is planned once and supplied in sample order. Sample k has seed k,
and deals mismatch and no process variation. Each device's mismatch is dealt
from k and the device's identity, its path of instances and, after layout, which
of its units it is, so that a layout change that keeps a device keeps its
values, and the same sample before and after layout differs by what the layout
does, to first order: a device's units, alike and in parallel, are ranked by
where its fingers are or, for a resistor or a capacitor, in the extracted
netlist's order, so a change that reorders them exchanges their values and
leaves the device's sum
([decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md),
"Mismatch is dealt by device, ..."). Complete SKY130 sessions retain their eight
seeds, including unused seeds in the final session. Sample counts and
statistical reductions do not depend on scheduling. Nominal results and mismatch
samples remain different requests, and mismatch samples simulate in solver
actions of their own, with the copy of the models that takes each device's
values from its instance; their sessions' plans name these models
(`PreparedSession.mismatch_models`). Where a PDK's models draw no mismatch of a
cell, the samples deal the PDK's own where its other models draw it, as
gf180mcuD's unsalicided p+ poly resistor's; else one from the PDK's documented
matching or, where it documents none, from Ledare's estimate, as gf180mcuD's 1
kOhm a square poly resistor's, or the block's own figure in its place, or none
where the block declines it ([BUILD](writing_a_block.md#build)). The spec's
report, its test and its tables name Ledare's reading of the documented matching
and Ledare's estimate, with the tests that rest on them
([decisions/specs.md](decisions/specs.md#expectations)), and not the PDK's own
figure that the copy puts back.

`gradients(...)` measures the sixteen signed cases in the framework's stable
order (`ledare/spec/gradient_cases.bzl`), each a gradient of threshold or of
current factor, of the NMOS or the PMOS fingers, along x or y, both ways. A
sensitivity is the measurement's change per unit of gradient, in its values'
unit over the gradient's, an offset's in `V/(V/m)`, a length, and in `V/(%/mm)`.
Case ids do not change random seeds. The spec check reads the cells that the
block's layout action drew for its fingers' places
([writing_a_block.md, Gradients across the die](writing_a_block.md#gradients-across-the-die)).

## A check's own measurements

A sign-off check that simulates, as the symmetry test's calibration, the
electromigration test and the hot carrier check's channels, states what it
simulates in the program that plans its pool, never as a measurement type. The
electromigration test's, the hot carrier check's and the symmetry test's
planners are Rust programs, one for every block and PDK (ledare/signoff/measure,
em_plan.rs, channels_plan.rs and symmetry_plan.rs;
`//ledare/signoff/electromigration:plan_rust`,
`//ledare/signoff/hot_carriers:plan_rust` and
`//ledare/signoff/symmetry:plan_rust`), whose measurements are each a
`Measurement` of the stages that every sign-off pool shares (the crate
`signoff_prepared`, ledare/signoff/measure/prepared.rs): an entry's first stage,
`Start::Once` of simulations complete once simulated or `Start::Step` with its
state, and each later stage's `advance`, of that state and the stage's sessions'
analyses, `Next::Step` or `Next::Done`. Each `Simulation` is a fixture, its
condition and the deck compiler's plan of it, its analyses, probes and
`device_currents`, which the stage compiles into its requests through the deck
compiler's one conversion (`prepared_session`). An activity's metered transient
is complete at once (em_plan.rs):

```rust
Measure::Period(name) => {
    let found = period(hooks, name, &entry.condition)?;
    Ok(Start::Once(vec![metered_transient(
        &found,
        self.dut,
        &entry.condition,
        false,
    )?]))
}
```

Their hooks are the block's spec of data's, built from its hooks' file by the
runner's crate `spec_fixtures` (ledare/signoff/measure/hooks.rs), and the
readings of the checks that read the pools are the readings' programs',
`//ledare/signoff:pool_readings_rust` and, of the symmetry test's calibration,
`//ledare/signoff/symmetry:read_rust`, from the pools' results.

A tool's bench that runs alone (`preparation.local`) states what it simulates in
Python, as the sign-off checks' planners did until they were Rust's
(proposals/measurement_api.md, step 7): a bench of its own, a class that
inherits `Bench` and holds what it simulates, and a measurement of it, a reader
that `@measurement` decorates. Its preparation returns the `Simulation` of a
testbench and its analyses, or a tuple of independent simulations, and the
reader receives their results in the same order in `MeasurementData.sessions`,
as the electromigration test's Python planner read its currents over a period of
an activity, which no action runs since its Rust planner replaced it
([ledare/signoff/electromigration/simulation.py](../ledare/signoff/electromigration/simulation.py)):

```python
class _ActivityTerminals(Bench):
    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _prepare(self, name: str) -> Simulation:
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return Simulation(
            operating_point.metered(built.testbench, self.spec.dut),
            self.condition,
            (built.transient,),
        )

    @measurement(prepare=_prepare, result=ActivityTerminals)
    def terminals(self, data: MeasurementData, name: str) -> ActivityTerminals:
        """Each device's current into each terminal, and each terminal's
        voltage, over the period that the activity's transient ends with
        (`activity_terminals`)."""
        built = _activity(self.spec, name).activity(self.spec, self.condition)
        return activity_terminals(
            built.testbench,
            self.spec.dut,
            data.sessions[0][0],
            built.start_s,
            built.transient.stop_s,
        )
```

The check declares each call, a typed declaration rather than an invocation,
`use(_ActivityTerminals(spec, condition), _ActivityTerminals.terminals.call(name))`,
and its pool's catalog of them, `preparation.Catalog.for_bench(*uses)`, which
its planning action plans and its later actions read (`Catalog.bind`): a check
reads the testbenches that a spec's hooks build and simulates them in a pool of
its own, never in the spec check's. A call is identified by its arguments'
values: their identity preserves types and signed zeros, and positional and
keyword spelling and omitted defaults are normalized through the preparation's
signature. `result` declares what the reader returns, a message class, whose
every quantity each reading checks against its field's dimension.

`Simulation` takes ordered `Op`, `Dc`, `Ac`, `Tran` or `Noise` analyses, plus
optional internal probes such as `DUT.mid`. `Simulation`, `MeasurementData`,
`Bench`, `BenchUse`, `use`, `measurement`, `Step` and `Done` live in
`ledare.spec.bench`. Typed analyses and `Result` live in `ledare.sim.simulator`,
which exposes no public immediate simulator; results provide `v`, `i`,
`scalar_v`, `scalar_i`, `x`, `onoise` and `inoise`, read-only vectors. A
measurement's result is never serialized: the check receives what the reader
returns, checked against what it declares.

Preparation and reading are pure computation. A bench's constructor holds
configuration, values, circuit blocks, conditions and protobuf messages, not
mutable execution state, and no files, environment, subprocesses or unseeded
randomness. Several independent sessions need no adaptive workflow: a
preparation may return a transient and an operating point, whose reader combines
the two completed sessions.

## Adaptive measurements

A measurement whose next request depends on a result is a search, of a type's in
a spec ([measurement_types.md](measurement_types.md)), as the comparators'
RegenerationOffset, or of a check's. A check's declares an `advance` function
and `max_stages`: its preparation returns `Step(simulations=..., state=...)`,
and after each step `advance` receives its completed sessions and its protobuf
state, and returns another `Step` or `Done(state=...)`; the reader receives the
final state and the last step's sessions. Every transition runs once, and the
check and the transitions before it are never replayed.

The symmetry test's calibration is such a search in Rust, in the stages that
every sign-off planner in Rust shares (`signoff_prepared::Measurement`,
[ledare/signoff/measure/prepared.rs](../ledare/signoff/measure/prepared.rs)).
Where a group asks for the drops and the spec declares a typical DC state, it
simulates that state, then the devices held at its currents, then each matched
unit's Monte Carlo samples; where the comparison asks only for the units of
groups of resistors or capacitors, as of the CDAC's capacitors, it simulates
their samples at once, in its first stage; and where it asks for neither, it
plans nothing. Each sample is in the complete session of its `session_seeds`,
and then it is done
([ledare/signoff/measure/symmetry_plan.rs](../ledare/signoff/measure/symmetry_plan.rs)).
Its pool's planner, `//ledare/signoff/symmetry:plan_rust`, plans each stage from
the stage before, and its readings' program,
`//ledare/signoff/symmetry:read_rust`, reduces the samples of the last:

```rust
impl Measurement for Calibration {
    fn max_stages(&self, _: &str) -> u32 {
        MAX_STAGES
    }

    fn advance(
        &self,
        _: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        let state = calibration_state(state)?;
        match state.phase {
            0 => {
                let bench = self.bench()?;
                let held = held_devices(&bench.testbench, &self.package, first(&sessions)?)
                    .map_err(Fault::Raised)?;
                Ok(Next::Step {
                    simulations: vec![Simulation {
                        fixture: compile::Fixture {
                            testbench: MessageField::some(held),
                            ..Default::default()
                        },
                        condition: nominal(),
                        plan: analysed(vec![op()], Vec::new()),
                    }],
                    state: state_bytes(&CalibrationState {
                        phase: 1,
                        ..Default::default()
                    }),
                })
            }
            ...
        }
    }
    ...
}
```

The state message belongs to the check's package. It carries everything needed
between stages; a field set on `self` carries no workflow state.
`data.state_as(MessageClass)` checks the state's type. A step contains at least
one simulation. An early `Done` makes no later solver requests, and requesting
more than `max_stages` is an error. A Rust planner's measurement steps alike,
through `Measurement::max_stages` and `advance`: the electromigration test's DC
state simulates its operating point, then each device held at its terminals'
voltages, then is `Done`, its state, `DcTerminalsState`, holding each terminal's
current and voltage (em_plan.rs).

## What every simulation keeps of its operating point

Every deck keeps, beside its analyses' plots, an operating point of each request
at each seed, so that a view of the results can show it on the block's schematic
and on the bench's fixture, at every simulated condition, before and after
layout: once a seed, after the seed's analyses, never at each point of a sweep
or a transient
([decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md),
"Every simulation keeps an operating point once a request and seed, ..."). The
spec views read them, through the crate `op_point` of ledare/sim, and join them
to the block's schematic (ledare/view/spec, op.rs). They are in each session's
result (`SessionResult.waveforms`, ledare/sim/session.proto) by these names,
`<s>` the seed, 0 without Monte Carlo, beside the analyses' `<s>_<i>.raw`; in a
session of several requests, each name has its request's prefix, `m<k>_`, as its
analyses' outputs have (`member_result` takes it off).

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
on SPARSE after a `Noise`.

- `<s>_op.raw`: a plot of ngspice's binary raw format, normalized as every plot
  is (its volatile header lines left out), named "Operating Point" (plot prefix
  `operating point`), of one point of real vectors: what the deck's analyses
  save, `v(<net>)` of the testbench's nets but its ground, `i(v<source>)` of its
  voltage sources' currents, as `i(vvdd)`, and the probed nets; and the voltage
  of every net inside the testbench's instances, at every level, but their
  ports, by the path of the instances' SPICE names, `x<instance>`:
  `v(xdut.mid)`, `v(xdut.xx1.n1)` for net `n1` of instance X1 of DUT. Of an
  extracted block, its schematic's nets, by the nodes that the extraction names
  them by, never the pieces of wire between them (`mid.t3`), so that a net has
  the same name before and after layout: `v(xdut.xx1.n1)`. Every name is in
  lower case, as ngspice writes it. A net whose name as the deck saves it,
  `v(xDUT.xX1.n1)`, is longer than 500 characters is left out, as ngspice aborts
  on saving one of 515 or more.
- `<s>_devices.show`: UTF-8 text, ngspice's `show`, after `set show_exact`, of
  `m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , d : id vd gd cd , b : i v , v : i , i : v , e : i v , g : i v , l : i`:
  every MOSFET, diode, behavioural source, voltage and current source,
  controlled source and inductor that ngspice built, with those quantities, at
  the same operating point. It is blocks of one device kind each: a header line,
  a space and then ngspice's name of the kind and its description (" BSIM4v5:
  Berkeley Short Channel IGFET Model-4"); a row `device` of up to three devices'
  names; for a kind that has models, a row `model` of theirs (a MOSFET's with
  its bin after a dot, `nfet_03v3.9`); a row of each quantity, in the order
  above, of a value of each device, as `%.17g` writes it, or `?????????` where
  the kind lacks it; and an empty line. Each row is words separated by spaces,
  its name first. A device's name is ngspice's, in lower case, its letter, the
  path of instances to it and its own name: `m.xdut.xx1.xmp.m0` on gf180mcuD,
  `m.xdut.xx1.xmp.msky130_fd_pr__pfet_01v8` on sky130A, `vvdd` of the
  testbench's own. A file of no device is empty. Resistors and capacitors aren't
  listed, as `show r` and `show c` would list every piece of an extracted
  netlist's wiring: their terminals are nets of `<s>_op.raw`, and a PDK
  resistor's current is its body's, a behavioural source on both PDKs (sky130A's
  `b.<path>.brend` and `b.<path>.brhrpoly_0p35` in series, gf180mcuD's
  `b.<path>.brb`).
- `<s>_<i>_noise.raw`, after each `Noise` analysis `<i>`: a plot of the raw
  format, named "Integrated Noise" (plot prefix `integrated noise`), of one
  point: `v(onoise_total)` and `v(inoise_total)`, ngspice's rms output and input
  noise over the analysis's whole band, and the rms output noise that each
  device contributes over it: a MOSFET's `v(onoise_total.<device>)`, and of its
  channel's thermal noise `v(onoise_total.<device>.id)` and its flicker noise
  `v(onoise_total.<device>.1overf)`; a resistor's or a diode's
  `v(onoise_total_<device>)`, by the names of the listing. Its devices are those
  of the netlist that aren't an extraction's parasitics: of each instance of a
  PDK's subcircuit cell, the devices that ngspice builds of it, which the PDK's
  `ledare/pdk/<pdk>_cell_devices.txtpb` lists, and each other device's line,
  never an extracted module's R or C card, and none whose saved name would be
  longer than 500 characters. The devices' powers, the squares, add up to the
  total's before layout; after it they add up to less, as the total holds the
  extraction's wiring resistors too, which no vector names. The analysis's own
  output, `<s>_<i>.raw`, holds the spectra, as before; the totals are written
  whenever it is.

Where the capture's solve fails, as where no Newton iteration from the circuit's
DC values converges though every analysis did, the session doesn't: `<s>_op.raw`
is then a plot of the same name of one vector, `no_operating_point`, of value 1,
and `<s>_devices.show` the one line `no operating point`. A reader tells "no
operating point" from "not captured" so: the outputs are there, with the marker,
for every request and seed of every deck. ngspice's messages of the solve go to
a file of the session's own, among none of its outputs.

One failure of the capture's still fails the session: where its solve converges
and ngspice's load of the circuit after it doesn't, ngspice writes
`error: circuit reload failed.` to the process's own error stream
(src/spicelib/analysis/dcop.c), which the deck can't redirect, and the kernel
takes for an error. No circuit is known to do it.

How a listing's values read, as ngspice gives them, in SI units:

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
  `v` its voltage; a behavioural source's, a controlled source's and an
  inductor's as ngspice gives them.

A listing names each device of an extracted block by its card's path:
`m.xdut.x7.m0` is the device that card X7 of the extraction of DUT instantiates.
Which schematic device that is, of which of its fingers, the extraction's
mapping says: `places.extracted` (ledare/layout/places.py) gives each card's
schematic device by its name (`Place.instance`, `Place.device`), as a block
under test carries it (`Block.places`, and `Block.units` with each finger's
rank). A dummy's card has none, as no place or unit names it: the Miller OTA's
extraction lists ten such MOSFETs. A schematic MOSFET of several fingers is then
several listed devices, each a finger; ledare/layout/places_test.py joins a
listing so, of a pair of three devices of four fingers each.

## Bazel ownership and caching

`ledare_block` creates one shared simulation pool per PDK and
schematic/extracted circuit, before sharding checks. Ordinary measurements and
populations require one stage by default. A bench whose types search needs
enough BUILD capacity:

```starlark
load("//ledare:ledare.bzl", "ledare_block", "simulation_schedule")

ledare_block(
    # Existing generator, spec, parameters, sources and dependencies...
    name = "strongarm",
    simulations = simulation_schedule(stages = 4),
)
```

`stages` bounds solver depth; a type's `max_stages`, or a check's measurement's,
describes its search. An insufficient BUILD capacity fails before any solve. The
final planning round requires all workflows to be complete. Each round plans in
one action, which a Rust program copies through, without starting Python, where
every workflow of the round before is complete. Every solve uses one CPU, with
no deadline of its own: a command's outer timeout bounds one that hangs. Stage
boundaries are barriers.

Planning emits binary protobuf requests. Each distinct complete session gets one
canonical request file and one Bazel action through `map_directory`. Identical
requests in later stages reference earlier results. Analyses, probes,
initialization and seed grouping remain part of the request. Partially
overlapping sweeps and different probe sets are not automatically combined. The
requests of a stage whose testbenches differ only in their own sources' DC
values, of operating points and AC analyses alone, simulate in one session
(`ledare/spec/merge/lib.rs`), as a corner's supplies, a test's DC inputs at them
and a DAC's codes do, and a Monte Carlo chunk's seed by seed: every request's
analyses of a seed on one reading of the circuit. Each such deck sets those
values by `alter` after the lines that they share, each seed's after
`mc_source`, alone or not, so a request's results are the same, to the bit,
whatever shares its session, which the plans name with its requests, so that a
reader reads each request's part of it. A sweep merges each round with the
pool's own merge tool, a spec's rounds and a sign-off check's stages through one
loop of a pool's stages (`ledare/spec/stages.py`), a spec's planned by the
runner's steps (`data_run`) and a check's by its Rust planner
(`ledare/signoff/local_pool.py`), so it combines them alike
([decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md),
"Requests that differ only in their testbenches' own sources' DC values ...").
So a deck of operating points and AC analyses, alone too, shows its testbench's
own sources at 0 in its netlist and sets their values by `alter` after its
`save`, and its title names its structure rather than the testbench: read a
source's value from its `alter` line.

Solver actions run the small execution kernel alone, a Rust program
(ledare/sim/solver), and depend on their request, model files, pinned ngspice
and the kernel. They do not import framework, bench, spec, measurement type or
waveform analysis code. Framework edits that produce identical requests reuse
completed solver actions. A change to the kernel's files, which
`//ledare/sim:kernel_closure_test` pins, reruns every simulation;
`ledare/sim/session.proto` says how to pass what the solver doesn't need in a
session's plan instead. Waveforms are persisted with volatile headers removed.
Failed or missing analyses fail their action; no error becomes a successful
sample. A session of several requests that fails fails each of them: the stage's
merged plan (`stage_<n>.binpb`, its `combined`) lists the session's requests in
their order, the one at position k writing its outputs as
`m<k>_<seed>_<index>.raw`, so that a missing `m3_0_0.raw` names the fourth; the
loop of a pool's stages in process names their invocations in its error.
Post-layout spec planning still requires verified extraction: for a layout that
doesn't pass LVS it fails, and so does the check.

Each block/PDK has one schematic check and, with a layout, one post-layout
check. A check is a build action per shard, `<check>_report`, which holds the
spec's expectations to the extracted figures and writes a `SpecReport` textproto
whether or not the block meets its spec; its test, `<check>`, only reads the
reports, is small, and fails on any failed expectation or error, printing each.
The reports are what the block's qualification table is rendered from
(writing_a_block.md, "Qualification tables"), and what a sweep or optimizer can
read as data, from targets that build them, never from `bazel-bin`.
`ledare_block.shard_count` deals a check's test and condition cases to that many
report actions, each on one CPU, when its result processing warrants it. It
doesn't control simulation execution; `simulations` owns that scheduling.

The pool, `<check>_simulations`, and the reports, `<check>_report`, are rules
that read the block's `name` target (its LedareBlockInfo, see
`ledare/block_info.bzl`): the generator, the spec of data and the layout's
cells, the built parameters and requirements on the PDK, and `simulations`. The
number of stages, and so the results that the reports read, is known only when
Bazel analyses the pool, which is why they are rules. The pool's first action
writes the block under test with `<check>_block_under_test`, a program of the
block's code without its layout's (`<block>_schematic`) and its PDK's descriptor
(ledare/spec/dut), which `ledare_block` makes beside each check; the runner,
`spec_runner`, plans each round, decodes each simulated stage's raw plots with
`raw_plot` (using the fixture and each simulated round's uncompiled plans via
`--plans`) for searches' advances and for extractions, and extracts each call's
figures, each type's program answers its calls in an action of its own
(`LedareMeasurementCalls`), the framework's Rust deck compiler
(`//ledare/spec/measurements/framework:compile_rust`) compiles each type's
round's plans (`--plans`) against round 0's `CompileInputs` (`--inputs`) into
solver requests in an action of its own (`LedareMeasurementCompile`, taking
`--read-back=show` and the PDK's compiled `<pdk>_cell_devices.binpb`), and
`spec_runner report` writes each shard's report. The block under test's program
carries neither scipy, whose quantiles bound a Monte Carlo statistic, as the
expectation core holds them, nor the PDK's files, which the block's
`name_planner_imports_test` and `name_check_imports_test` hold (see "A spec
check's simulations and reports are rules that read the block's LedareBlockInfo,
..." in
[decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md)).

Judge a test alone without adding BUILD targets:

```sh
bazel test //blocks/double_tail:double_tail_gf180mcuD --test_arg=--test=test_offset
```

The test's `--test` option can be repeated, each a test as a report names it,
`test_<name>`. It selects what the test judges from the reports, which hold
every test, so a cold run still prepares the entire pool and checks every test.
There are no per-test measurement batches or inline worker settings. Symmetry
calibration uses the same solver kernel through its voltage, held-device and
mismatch stages.

## Measuring a pool

Build one pool at a time with Bazel's execution log and per-mnemonic CPU
metrics. For example:

```sh
timeout -k 60 -s INT 3600 bazel build \
  //blocks/double_tail:double_tail_gf180mcuD_simulations \
  --execution_log_json_file=/tmp/double-tail-execution.json \
  --build_event_json_file=/tmp/double-tail-events.json \
  --experimental_record_metrics_for_all_mnemonics
```

The execution log gives each `LedareSimulate` action's wall time and cache
status; the build events give CPU time aggregated by mnemonic. Cached actions
measure cache access, not solver work, so keep those apart when comparing runs.
Actions satisfied by the local action cache are absent from the execution log:
it describes this invocation, not everything a cold build would execute.
Ordinary builds should reuse the cache.

To inspect cached request files, add `--remote_download_outputs=all`, or limit
downloads with `--remote_download_outputs=minimal` and
`--remote_download_regex='.*/(stage_[0-9]+\.binpb|(mismatch_)?requests_[0-9]+(/.*)?)$'`.
Read the session requests and results named by the pool's merged
`stage_<n>.binpb` plans; a directory in `bazel-bin` can retain files from an
earlier build that this plan doesn't name. There is no tool yet that times a
pool's requests separately.

### Comparing pools across commits

To check that a change leaves simulation pools' merged plans and solver requests
unchanged (for instance, across changes to planning or deck compilation), use
the manual tool `//ledare/spec/gate:pool_gate`. Building a multi-stage pool's
later plans needs its earlier stages' simulations, so `list` can execute
`LedareSimulate` actions on a cache miss.

To check both the plans/requests and that no solver action's key changed at the
changed commit (see
[measurement_api.md, The steps](proposals/measurement_api.md#the-steps)), run
both `list` invocations in **one checkout, one Bazel output base, and with the
same Bazel flags** (including `--remote_download_outputs=minimal`, which `list`
sets):

1. At the base commit, build all pools with `pool_gate list`. The shared disk
   cache (`~/.cache/bazel-disk`) satisfies already-built layouts, extractions
   and simulations as cache hits and populates this output base's local action
   cache without a multi-hour cold rebuild.
2. At the changed commit, in the same output base and with the same flags, run
   `pool_gate list` with `--execution_log_json_file`. An action whose key is
   unchanged is satisfied by the local action cache and is **absent** from the
   execution log ([Measuring a pool](#measuring-a-pool)); any `LedareSimulate`
   entry in the log — whether executed or a disk-cache hit — means a solver
   action's key changed (or the download flags differed between the two runs).

```sh
# At the base commit, populating this output base's local action cache:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  list --timeout=7000 --output=/tmp/gate-before.txtpb

# At the changed commit, in the same checkout, output base and flags:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  list --timeout=7000 --output=/tmp/gate-after.txtpb \
  -- --execution_log_json_file=/tmp/gate-exec.json

# Compare the two listings:
timeout -k 60 -s INT 3600 bazel run //ledare/spec/gate:pool_gate -- \
  compare /tmp/gate-before.txtpb /tmp/gate-after.txtpb
```

Where a comparison must also run without relying on the local action cache (for
example, on a narrow subset of pools in a fresh output base), a dedicated empty
`--disk_cache=<dir>` works as well; in that case `--execution_log_json_file`
records `LedareSimulate` disk-cache hits too, so verify that every
`LedareSimulate` entry in the log is a cache hit rather than executed.

`list` finds every `spec_simulations`, `symmetry_simulations`,
`electromigration_simulations` and `channel_simulations` target by rule kind
across `//blocks/...`, `//ledare/...` and `//framework_tests/...` (excluding
negative `fails_to_build_test` fixtures). Pass target patterns before `--` to
narrow or exclude pools (for example `//blocks/ota/...` or `-//ledare/...`), and
pass Bazel build flags after `--`. `list` enforces its own finite deadline
(`--timeout=<seconds>`, default `3600`), stopping its Bazel child with `SIGINT`
and escalating to `SIGKILL` after 60 s; wrap the outer `bazel run` in
`timeout -k 60 -s INT <s>` as well. It builds with
`--remote_download_outputs=minimal` and a `--remote_download_regex` that
downloads only `stage_<n>.binpb`, `requests_<n>` and `mismatch_requests_<n>`,
skipping result waveforms.

For each pool, `list` records its rule kind, decodes every stage's merged
`stage_<n>.binpb` (`ledare.spec.Preparation`), writes `Preparation.identity` on
its own line apart from the SHA-256 of the decoded plan with `identity` cleared,
and hashes each file in `requests_<n>` and `mismatch_requests_<n>` named by that
stage's merged plan without scanning directories in `bazel-bin`. The output is a
deterministic, sorted `ledare.spec.gate.PoolListing` textproto
([gate.proto](../ledare/spec/gate/gate.proto)).

`compare` refuses empty listings, pools with no stages, and any pool whose
stages disagree on `Preparation.identity` (a pool's identity must match across
all of its stages). It reports every request whose bytes differ, every stage
plan that differs apart from `Preparation.identity`, and each pool's pool-wide
identity change on its own line. It exits 0 only when the listings match, or
when only pool-wide identity changes occurred in pool kinds explicitly permitted
by `--allow-identity-changes=<scope>`:

- `--allow-identity-changes=spec` permits `spec_simulations` pools (step 3 of
  [measurement_api.md](proposals/measurement_api.md#the-steps), where spec
  pools' first-round inputs change);
- `--allow-identity-changes=signoff` permits `symmetry_simulations`,
  `electromigration_simulations` and `channel_simulations` pools (step 7 of
  [measurement_api.md](proposals/measurement_api.md#the-steps), where sign-off
  pools' Rust planners hash their own input);
- individual rule names may also be given, comma-separated or repeated.

For the no-solver-rerun check in one output base, verify that
`--execution_log_json_file` holds **no `LedareSimulate` entry at all** (neither
executed nor a disk-cache hit). When comparing across separate output bases with
a dedicated empty `--disk_cache`, `--execution_log_json_file` records disk-cache
hits as well as executed actions, so verify instead that every `LedareSimulate`
record is a cache hit.

#### Dealt Monte Carlo pairing and bound execution-log verification

When a change legitimately alters only the dealt Monte Carlo mismatch values in
`spec_simulations` or `symmetry_simulations` pools (Decided 4 of
[measurement_api.md](proposals/measurement_api.md#decided-4-inverse-normal-isolated-blake2b-and-pool_gate-pairing)),
use pairing mode (`list --pairing` and
`compare --allow-dealt-mismatch=<scope>`):

```sh
# At the base commit, warming this output base's local action cache:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  list --pairing --timeout=7000 --output=/tmp/gate-before.binpb

# At the changed commit, in the same checkout, output base and flags:
timeout -k 60 -s INT 7200 bazel run //ledare/spec/gate:pool_gate -- \
  list --pairing --timeout=7000 --output=/tmp/gate-after.binpb

# Compare with dealt-mismatch pairing limited to spec_simulations:
timeout -k 60 -s INT 3600 bazel run //ledare/spec/gate:pool_gate -- \
  compare --allow-dealt-mismatch=spec /tmp/gate-before.binpb /tmp/gate-after.binpb
```

`list --pairing` writes a binary `ledare.spec.gate.PoolListing` (`.binpb`,
identified by `Stage.plan` being present on every stage) and builds with
`--output_groups=+gate_artifacts` (`ledare/spec/simulation.bzl` exposes each
stage's `stage_<n>.binpb`, `requests_<n>` and `mismatch_requests_<n>` in the
`gate_artifacts` output group without adding actions). It captures a fresh
`--execution_log_json_file` directly from its own successful build (refusing
caller-supplied `--execution_log_*` flags) and embeds an `ExecutionLog` bound to
the listing's `PoolListing.invocation_id` and `queried_pools`.

For every pool and stage, `list --pairing`:

- authenticates each `stage_<n>.binpb` manifest by verifying
  `sha256(raw_bytes) == bep_digest` before decoding (failing where BEP reports
  no digest or mismatched bytes);
- reads the current build's BEP `gate_artifacts` tree inventory for
  `requests_<n>` and `mismatch_requests_<n>` directly (never scanning
  `bazel-bin`), requiring exact set equality against the plan-derived inventory
  and, for `stage < final_stage`, against `default`'s `results_<n>` and
  `mismatch_results_<n>` basenames;
- verifies `sha256(raw_bytes) == bep_digest == stem`, zero unknown protobuf
  fields, and canonical re-encoding equality on every request file;
- unmerges every combined mismatch session
  (`mismatch_requests_<n>/<combined.digest>.binpb`), verifies every
  reconstructed member's SHA-256 against `CombinedSession.members`, re-merges
  the members in recorded sorted order via `preparation_merge::combined_request`
  and requires exact byte equality with the combined file on disk plus exact
  `shared_outputs` equality;
- records a `MismatchMember` per mismatch member with positive dealt Monte Carlo
  eligibility (`.param ledare_sign=1` immediately followed by contiguous
  `.param ledare_mm_0..N-1=0` before `.control`, and one exact compiler seeded
  draw block `setseed <seed>` / `alterparam ledare_sign=1` /
  `alterparam ledare_mm_0..N-1=<val>` / `mc_source` / `save ...` per positive
  `<seed>_0.raw` output, with finite numeric `<val>`), stripping only those
  seeded draw-block values (comparing any other `alterparam ledare_mm_*`
  assignment strictly) and adjusting char-counted `shared` and `seams` offsets
  accordingly.

`compare --allow-dealt-mismatch=<scope>` accepts only `spec`
(`spec_simulations`) or `symmetry` (`symmetry_simulations`) — never `signoff`,
`electromigration` or `channel`. Pools outside `<scope>` are strictly compared.
Inside `<scope>`, `compare` requires pairing listings on both sides, validates
carried-forward `combined` prefixes on each side independently, checks that
every raw `combined` slice on both sides is in `preparation_merge`'s exact order
before normalizing, pairs active-stage simulations by
`(invocation_id, stage, position)` under a strict pool-wide 1:1 digest
bijection, normalizes every stage's full decoded `Preparation` (matching
non-eligible `CombinedSession` entries by their exact bytes while sorting
normalized slices canonically across carried-forward and newly added `combined`
slices) and compares the normalized plans by deterministic encoded bytes
(`encode_to_vec()`). Finally, it verifies `after.execution_log` against the
exact derived set of pool+stage-qualified changed `--request` paths (including
combined mismatch files holding a changed member) with exact 1-to-1
multiplicity, reporting `cache_hit: true` changed-key disk-cache hits separately
from `cache_hit: false` solver executions.

To verify pairing mode on a clean tree with zero `LedareSimulate` entries, run
two `list --pairing` passes in one output base: pass 1 warms the local action
cache from `~/.cache/bazel-disk`, and pass 2 captures a bound `ExecutionLog`
with 0 `LedareSimulate` entries.

## Standalone execution

A sweep runs a spec's tests in its own process through the runner's crate
(`data_run.run`; [sweeps.md](sweeps.md#a-spec-of-data)), and a block's test or
script measures its bench's instances one call at a time (`data_run.calls` and
`data_run.answered_alone`; [measurement_types.md](measurement_types.md)), each
under its explicit worker budget and through the same protocol as a check, with
no testbench of its own. A sign-off check's pool runs in process by the Rust
programs that its actions run (`ledare/signoff/local_pool.py`), a sweep's, a
fixtures' generator's and a test's, through the loop of a pool's stages that a
sweep's spec runs too (`ledare/spec/stages.py`); a Python bench's measurements
run alone through `prepare(use(...))` in a tool or a test (`preparation.local`).
Each solver session there has a finite 3600-second deadline, which allows the
existing slow extracted DC sweeps, and each of them takes `timeout=...` to
change it; the actions of Bazel's pools and spec checks' reports have none (see
decisions/netlists_and_simulation.md, "A simulation pool's actions and a spec
check's report actions have no deadline of their own"). A test that simulates a
testbench of its own, as the PDKs' conformance tests do, compiles it with the
deck compiler at a condition and simulates it with the kernel in process
(`ledare/spec/measurements/framework/measured.py`: `compiled`, `simulated` and
`analysed`), each session alone, held to its read-back of every seed that it
simulated, as a script's call is (`sessions.simulated`, beside it); where its
Monte Carlo samples share sessions, it shares their results
(`ledare/sim/session_cache.py`), so that each session simulates once. Each finds
ngspice in its runfiles with `kernel.ngspice`.
