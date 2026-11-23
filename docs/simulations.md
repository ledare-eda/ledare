# Declared simulations

Every simulation that a check reads is declared before the check runs, and
planned, merged and simulated in the check's pool, before any figure is read: a
check reads prepared results, and can't start a simulation or discover more
work. This guide describes the pool: how a spec's simulations are declared and
planned, how a sign-off check declares its own, and how both are scheduled,
cached and measured.

A block's bench and spec are data, `<block>.bench` and `<spec>.spec`
([bench_format.md](bench_format.md)), whose instances measurement types measure
([measurement_types.md](measurement_types.md)). `ledare.spec.bench` and
`ledare.spec.preparation`, below, are the sign-off checks' own measurements and
pool, not a bench API for blocks.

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
reads the bench and the spec, checks them, and writes each type's calls, one for
each test, condition, measure and sample, `<test>/<index>/<measure>/<sample>`,
on the block under test that the check's `dut` program wrote. Each type's
program answers its calls with the simulations that it plans: as many
independent requests as its kind of measurement needs, or a search's stages,
each planned from the stage before
([Adaptive measurements](#adaptive-measurements)). The runner gathers each
round's simulations into the stage's plan and requests, which the pool merges
and simulates, and after the last round each call's extraction gives its
figures, which the report's actions hold to the spec's expectations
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
simulates in Python: a bench of its own, a class that inherits `Bench` and holds
what it simulates, and a measurement of it, a reader that `@measurement`
decorates. Its preparation returns the `Simulation` of a testbench and its
analyses, or a tuple of independent simulations, and the reader receives their
results in the same order in `MeasurementData.sessions`, as the electromigration
test's currents over a period of an activity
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
check and the transitions before it are never replayed. The symmetry test's
calibration simulates the typical DC state, then the devices held at its
currents, then each matched unit's Monte Carlo samples
([ledare/signoff/symmetry/calibration.py](../ledare/signoff/symmetry/calibration.py)):

```python
def _advance(self, data: MeasurementData) -> Step | Done:
    state = data.state_as(calibration_pb2.CalibrationState)
    if state.phase == 0:
        held = operating_point.held_devices(
            self.bench, self.spec.dut, data.sessions[0][0]
        )
        return Step(
            simulations=(Simulation(held, self.condition, (Op(),)),),
            state=calibration_pb2.CalibrationState(phase=1),
        )
    ...

@measurement(
    prepare=_start,
    advance=_advance,
    max_stages=3,
    result=calibration_pb2.CalibrationState,
)
def calibrated(self, data: MeasurementData) -> calibration_pb2.CalibrationState:
    return data.state_as(calibration_pb2.CalibrationState)
```

The state message belongs to the check's package. It carries everything needed
between stages; a field set on `self` carries no workflow state.
`data.state_as(MessageClass)` checks the state's type. A step contains at least
one simulation. An early `Done` makes no later solver requests, and requesting
more than `max_stages` is an error.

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
pool's own merge tool, a spec's rounds through `data_run` and a check's through
`preparation.local`, so it combines them alike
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
`m<k>_<seed>_<index>.raw`, so that a missing `m3_0_0.raw` names the fourth;
`preparation.local` names their invocations in its error. Post-layout spec
planning still requires verified extraction: for a layout that doesn't pass LVS
it fails, and so does the check.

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
`spec_runner`, plans each round and extracts each call's figures, each type's
program answers its calls in an action of its own, and `spec_runner report`
writes each shard's report. The block under test's program carries neither
scipy, whose quantiles bound a Monte Carlo statistic, as the expectation core
holds them, nor the PDK's files, which the block's `name_planner_imports_test`
and `name_check_imports_test` hold (see "A spec check's simulations and reports
are rules that read the block's LedareBlockInfo, ..." in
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
`--remote_download_regex='.*requests_[0-9]+(/.*)?'`. Read the session requests
and results named by the pool's merged `stage_<n>.binpb` plans; a directory in
`bazel-bin` can retain files from an earlier build that this plan doesn't name.
There is no tool yet that times a pool's requests separately.

## Standalone execution

A sweep runs a spec's tests in its own process through the runner's crate
(`data_run.run`; [sweeps.md](sweeps.md#a-spec-of-data)), and a block's test or
script measures its bench's instances one call at a time (`data_run.calls` and
`data_run.answered_alone`; [measurement_types.md](measurement_types.md)), each
under its explicit worker budget and through the same protocol as a check, with
no testbench of its own. A sign-off check's measurements run alone through
`preparation.local`, or `prepare(use(...))` in a tool or a test, a sweep's
checks among them. Each solver session there has a finite 3600-second deadline,
which allows the existing slow extracted DC sweeps, and each of them takes
`timeout=...` to change it; the actions of Bazel's pools and spec checks'
reports have none (see decisions/netlists_and_simulation.md, "A simulation
pool's actions and a spec check's report actions have no deadline of their
own"). Framework numerical conformance tests can exercise the private solver
directly to validate the kernel and model behavior.
