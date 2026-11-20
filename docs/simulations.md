# Declared bench measurements

Specs declare their bench work before their checks run. A test names each
measurement that it reads in its `@spec`, and receives the measurement's result
by that name, which the framework reads from the completed data. Checks cannot
start simulations or discover additional work.

This is the Python bench and spec. No block writes it: every block's bench and
spec are data since its port, `<block>.bench` and `<spec>.spec`
([bench_format.md](bench_format.md)). Ledare's own fixtures write it, the blocks
of ledare/tests/ by which Ledare's tests check what the framework does with a
spec, and so do some of those tests; the examples below are theirs, the API that
fixtures use.

## Ordinary specs

A bench factory constructs a configured bench. Refer to the unbound factory
inside the spec class; `self` does not exist while decorators are evaluated, as
in the spec of the spec comparison's fixture, a resistor held at half the supply
(ledare/tests/spec_comparison_test/held_spec.py):

```python
class HeldSpec(
    Spec[HeldParameters, HeldRequirements],
    no_activity="a resistor held at DC",
):
    def _current(self, condition: Condition) -> BenchUse[HeldBench]:
        bench = HeldBench(self.dut, condition)
        return use(bench, HeldBench.current.call())

    @operating_point(typical=True)
    def held(self, condition: Condition) -> Block:
        """The resistor held at half the supply, as the tests measure it."""
        return HeldBench(self.dut, condition).testbench()

    @spec(corners("tt", "ss"), current=_current)
    def test_current(self, condition: Condition, current: Quantity) -> None:
        expect(current, "current").at_most(self.requirements.max_current)
```

`HeldBench.current.call()` is a typed declaration, not an invocation; the test
receives what the bench's `current` returns, a `Quantity`, as its parameter
`current`, whose figure `expect` holds to a limit, the requirements' here. A
call whose arguments neither the condition nor the spec gives is declared as a
tuple of the factory and the call,
`values=(_bench, ScheduledBench.value.call())`
(ledare/tests/scheduling_test/scheduled.py). The `@operating_point` method is a
hook that checks of the layout read, a DC state of the block, which builds its
testbench without simulating it; every spec declares its block's DC states or
refuses them, `no_operating_point="why"`, and its activities or refuses them, as
the held resistor does (`no_activity`). An activity, `@activity`, builds its
testbench, its transient and the period that it ends with, as a fixture of the
transient figures' tests does
(ledare/tests/transient_figures_test/kicked_spec.py):

```python
@activity
def kicked(self, condition: Condition) -> Activity:
    """The gate driven from 0 to `KICK_V` past the condition's supply
    for `KICKED` of each period: two periods, the second measured."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", self.dut, b=GROUND, g="g")
    netlist.add(
        "VG",
        parts.vsource(
            0,
            transient=parts.pulse(
                0,
                condition.vdd + KICK_V,
                delay_s=PERIOD_S / 4,
                rise_s=EDGE_S,
                fall_s=EDGE_S,
                width_s=KICKED * PERIOD_S - EDGE_S,
                period_s=PERIOD_S,
            ),
        ),
        p="g",
        n=GROUND,
    )
    return Activity(
        netlist.build("testbench", [ground(GROUND)]),
        Tran(1e-12, 2 * PERIOD_S, max_step_s=5e-12),
        PERIOD_S,
    )
```

A block with a differential pair at its inputs marks the hooks that hold each
input above the other, `@activity(steered="inp")`, or refuses with
`no_steering="why"` ([writing_a_block.md](writing_a_block.md#spec)).

Each name declares one measurement, so a test that reads several declares a name
for each, in any order, each name's call made by a factory,
`@spec(corners("tt", "ss"), current=_current, driven=_driven)`, the test taking
`(self, condition, current, driven)`. The test's parameters after `condition`
must be the declared names, which `@spec` checks as the class is defined;
`conditions` is positional, so any name is free. Declaring by name keeps two
results of one type apart, as a figure at either end of a range would be, or a
measurement at the test's condition and the same at a nominal one, which an
order would swap silently. The test's annotations are its own: ty can't check
them against the measurements' return types through the decorator. Two names
whose measurements make the same request share its simulation, as the pool runs
each request once.

When measurement arguments depend on the condition, the parameters or the
requirements (a load), or a bench's method gives the call (a call builder,
below), use a factory returning `BenchUse` of one call instead of evaluating
them in the decorator, as the held resistor's level, a fraction of the supply
that its test sweeps, an axis of the block's own:

```python
# HeldSpec's:
def _driven(self, condition: Condition) -> BenchUse[HeldBench]:
    bench = HeldBench(self.dut, condition)
    level = value_in(condition["level"], "1") * condition.vdd
    return use(bench, HeldBench.driven_current.call(level))
```

The results are read before the test runs, so a reader that raises fails the
test at that condition before any of its expectations.

## Bench preparation and reading

A bench inherits `Bench`, and holds its fixtures, its preparations and its
readers apart ([decisions/specs.md](decisions/specs.md), "A bench holds its
fixtures, its preparations and its readers apart, ..."). Its class holds its
configuration, the DUT, the condition and the values that its constructor takes.
A fixture is a method that builds a testbench from that configuration and its
own arguments. A preparation method returns a `Simulation` of a fixture's
testbench and its analyses, or a tuple of independent simulations. The decorated
reader receives their results in the same order in `MeasurementData.sessions`,
and reads them and its measurement's parameters alone: its `self` is an
`object`, which ty refuses to read anything of:

```python
class HeldBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def driven(self, level: float) -> Block:
        """The resistor held at `level`, in volts."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", vss=GROUND)
        netlist.add("VA", parts.vsource(level), p="a", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_driven(self, level: float) -> Simulation:
        return Simulation(
            bench=self.driven(level), condition=self.condition, analyses=(Op(),)
        )

    @measurement(prepare=_prepare_driven, result=dimension("A"))
    def driven_current(self: object, data: MeasurementData, level: float) -> Quantity:
        """The current that the source drives into the resistor at `level`."""
        return Quantity(value=-data.sessions[0][0].scalar_i("VA"), unit="A")
```

A fixture builds its testbench with `Netlist(kind=circuit_pb2.Module.TESTBENCH)`
for ideal parts, with `add(name, part, **nets)` or `place(name, part, mapping)`,
and finishes it with `build("testbench", [ground(GROUND)])`, its ground on
`GROUND`. `Simulation` takes ordered `Op`, `Dc`, `Ac` or `Tran` analyses, plus
optional internal probes such as `DUT.mid`.

What a reader needs beside its results is a parameter of its measurement, which
its preparation takes, and ignores where only the reader reads it; what the
simulation holds, as a sweep's x values, it reads of its data. A parameter that
the spec chooses, as the held resistor's level, its call passes. One that the
bench's configuration fixes, as a clock's period by which a reader finds each
cycle's edges, the bench binds: the measurement is private, `_cycles`, and a
method of the bench of its name, a call builder, returns its call with the value
bound from the configuration,
`Bench._cycles.call(differences, period=self.period)`, which the spec declares
and never states.

A test gives `expect` each figure as a quantity (`ledare.Quantity`), without a
unit, which it holds to a limit that is a quantity, as a requirement's field is,
converting the figure into the limit's unit; a limit that the spec computes is
made into one, `Quantity(value=0.95 * condition.vdd, unit="V")`, and a statistic
of quantities has their unit ([decisions/specs.md](decisions/specs.md), "A
measurement's figures reach `expect` as quantities, ..."). A measurement returns
its figures as quantities, or as a message of its block's proto whose figures
are, each a `Quantity` field that states its dimension, as a measurement type's
result is (ComparatorCycles' each cycle's decision time and energy). The bench
states each figure's unit where it computes it, as `driven_current` does in A;
the spec passes it straight to `expect`. `result` declares what the reader
returns: a message class of the block's proto, or `dimension("A")`, a `Quantity`
of that dimension in any of its units, as a proto's field states one, so that
`dimension("V/V")` takes a gain in dB too. Each reading of a result checks it
against its declaration, a message's every quantity against its field's
dimension; a result that isn't what its measurement declares fails the test at
that condition, naming the bench, the measurement and the field, as a reader
that raises does, and ty holds the reader's return type to it
([decisions/specs.md](decisions/specs.md), "A measurement gives its figures as
quantities, ..."). A list is a repeated field of the message, a dict a map,
which a test reads sorted by its keys or in an order that the block states, and
the arrays that the bench computes with stay numbers, repeated doubles. A helper
that several measurements read is a function that they call on their data. A
statistic of samples takes quantities,
`expect(3 * sigma(offsets), "offset_3sigma")`, and `expect` refuses a number, a
unit string beside the value and a message that isn't a quantity.

A test of Monte Carlo samples or gradients reads a measurement that simulates
only what it reads, rather than one that reads the same figure and simulates
another analysis too, since each sample simulates its measurement's analyses
again ([decisions/specs.md](decisions/specs.md), "A test of Monte Carlo samples
or gradients reads ..."). A bench may give each figure its own measurement at no
cost in sessions: measurements that prepare the same request read one simulation
of it, as the inverter's and the buffer's `_delays` and `_energy_per_cycle` did,
both prepared by `_prepare_cycle`, before their ports, and the requests of a
testbench's operating points and AC analyses that differ only in those analyses
and its own sources' DC values simulate in one session, a Monte Carlo chunk's
seed by seed ([Bazel ownership and caching](#bazel-ownership-and-caching)). So a
bench needn't set sources between operating points to share a session: the
current DAC's transfer prepared each code's own testbench before its port.

`Simulation`, `MeasurementData`, `Bench`, `BenchUse`, `use`, `measurement`,
`dimension`, `Step` and `Done` live in `ledare.spec.bench`. Typed analyses and
`Result` live in `ledare.sim.simulator`; it exposes no public immediate
simulator. Simulation results provide `v`, `i`, `scalar_v`, `scalar_i` and `x`
as before. Vectors are read-only. A measurement's result is never serialized:
the test receives what it returns, checked against what it declares. A
measurement gives its figures as quantities, a `Quantity` or a message whose
fields are, while the arrays that it computes with stay numbers
([decisions/specs.md](decisions/specs.md), "A measurement gives its figures as
quantities, ...").

Preparation and reading are pure computation. Bench constructors contain
configuration, not mutable execution state. Configuration uses values, circuit
blocks, conditions and protobuf messages. No files, environment, subprocesses or
unseeded randomness belong in block code. Standalone framework tools and
numerical bench tests can explicitly execute `use(...)` declarations through
`ledare.spec.preparation.prepare`; this executor cannot be imported by blocks.
They then call the bench's methods with their declarations' arguments, or read a
call builder's call, `bench.measure().read(bench)`, which identify a measurement
by value: argument identity preserves types and signed zeros; positional/keyword
spelling and omitted defaults are normalized through the preparation signature.

Several independent sessions do not require an adaptive workflow: a preparation
may return a transient request and a final-state operating-point request, as the
current DAC's transition did before its port, and its reader combines the two
completed sessions, the final target independent of the transient's last sample.

## Populations

Wrap a measurement's declaration in `MonteCarlo` or `Gradients`, from
`ledare.spec.spec`; the test receives a `Samples` of its results, one a sample,
as the scheduling tests' fixture's twelve samples of a source
(ledare/tests/scheduling_test/scheduled.py):

```python
@spec(values=MonteCarlo((_bench, ScheduledBench.value.call()), 12))
def test_statistic(self, condition: Condition, values: Samples[Quantity]) -> None:
    total = sum(value_in(value, "V") - condition.temperature_c for value in values)
    expect(_volts(total), "sum").between(_volts(78), _volts(78))
```

Reduce samples, quantities, with `sigma` and `mean`, from `ledare.spec.spec`,
`expect(3 * sigma(offsets), "offset_3sigma").at_most(limit)`: they return an
`Estimate` in the samples' normative unit, which scales, shifts and takes an
absolute value as the statistic does, and `expect` checks its one-sided bound at
`CONFIDENCE`, 95 %, towards the limit, not the estimate (a standard deviation of
50 samples is held to its limit at 1.2 times the estimate). The report gives
both ([decisions/specs.md](decisions/specs.md), "Monte Carlo statistics").
`expect` raises for a statistic of samples that don't spread, which measure no
mismatch: leave out what is the same in every sample, such as an endpoint line's
errors at its own codes.

Every sample is prepared exactly once and supplied in sample order. Sample k has
seed k; mismatch defaults to true and process variation to false. Each device's
mismatch is dealt from k and the device's identity, its path of instances and,
after layout, which of its units it is, so that a layout change that keeps a
device keeps its values, and the same sample before and after layout differs by
what the layout does, to first order: a device's units, alike and in parallel,
are ranked by where its fingers are or, for a resistor or a capacitor, in the
extracted netlist's order, so a change that reorders them exchanges their values
and leaves the device's sum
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

`Gradients(declaration)` supplies the sixteen signed cases in the framework's
stable order. Use `gradient_sensitivity(offsets)` for a `Samples` of quantities,
or `gradient_sensitivities([...])` for mappings of them. These preserve the
original central differences and reference gradients, and give each sensitivity
in its values' unit over the gradient's, an offset's in `V/(V/m)` and
`V/(%/mm)`. Case IDs do not change random seeds. There is no condition sampling
or simulation callback API inside a check.

## Adaptive measurements

A measurement whose next request depends on a result declares an `advance`
function and `max_stages`. Preparation returns
`Step(simulations=..., state=...)`. After each step, `advance` receives its
completed sessions and protobuf state, and returns another `Step` or
`Done(state=...)`. The reader receives the final state and the last step's
sessions. Every transition runs once; the check and previous transitions are
never replayed.

The state message belongs to the bench's package. It must carry everything
needed between stages; changing fields on `self` cannot carry workflow state.
`data.state_as(MessageClass)` checks the state's type. A step must contain at
least one simulation. An early `Done` produces no later solver requests, and
requesting more than `max_stages` is an error.

A search of a spec of data is a measurement type's, its plan and its `advance`
([measurement_types.md](measurement_types.md)), as the comparators'
RegenerationOffset's; a Python bench's is the bench's own, as the bench of
Ledare's preparation test declares one (ledare/spec/preparation_test.py), its
state a message of its stage, done once a stage reaches its finish:

```python
class AdaptiveBench(ExampleBench):
    def __init__(self, condition: Condition, finish: int = 1) -> None:
        super().__init__(condition)
        self.finish = finish

    def _start(self) -> Step:
        return Step((self._request(),), measurement_pb2.NamedValue(value=0))

    def _advance(self, data: MeasurementData) -> Step | Done:
        state = data.state_as(measurement_pb2.NamedValue)
        if state.value >= self.finish:
            return Done(
                state=measurement_pb2.NamedValue(
                    value=data.sessions[0][0].scalar_v("value")
                )
            )
        # An identical next request must reuse an earlier stage's session.
        return Step(
            (self._request(),), measurement_pb2.NamedValue(value=state.value + 1)
        )

    @measurement(prepare=_start, advance=_advance, max_stages=3, result=dimension("V"))
    def adaptive(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.state_as(measurement_pb2.NamedValue).value, unit="V")
```

Its `advance` reads its results as a reader does, through functions of its data,
its state and its measurement's parameters, and plans its next stage from the
bench's fixtures, as a preparation does
([decisions/specs.md](decisions/specs.md), "A bench holds its fixtures, its
preparations and its readers apart, ..."). Its spec declares it, and receives
its result, as any other measurement.

## Bazel ownership and caching

`ledare_block` creates one shared simulation pool per PDK and
schematic/extracted circuit, before sharding checks. Ordinary measurements and
populations require one stage by default. Adaptive benches need enough BUILD
capacity:

```starlark
load("//ledare:ledare.bzl", "ledare_block", "simulation_schedule")

ledare_block(
    # Existing generator, spec, parameters, sources and dependencies...
    name = "strongarm",
    simulations = simulation_schedule(stages = 4),
)
```

`stages` bounds solver depth; Python `max_stages` describes the measurement's
contract. An insufficient BUILD capacity fails before any solve. The final
planning round requires all workflows to be complete. Each round plans in one
action, which a Rust program copies through, without starting Python, where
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
reader reads each request's part of it. A sweep's `preparation.local` merges
each stage with the pool's own merge tool, so it combines them alike
([decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md),
"Requests that differ only in their testbenches' own sources' DC values ...").
So a deck of operating points and AC analyses, alone too, shows its testbench's
own sources at 0 in its netlist and sets their values by `alter` after its
`save`, and its title names its structure rather than the testbench: read a
source's value from its `alter` line.

Solver actions run the small execution kernel alone, a Rust program
(ledare/sim/solver), and depend on their request, model files, pinned ngspice
and the kernel. They do not import framework, bench, spec or waveform analysis
code. Framework edits that produce identical requests reuse completed solver
actions. A change to the kernel's files, which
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
check. A check is a build action per shard, `<check>_report`, which runs the
spec on the prepared results and writes a `SpecReport` textproto whether or not
the block meets its spec; its test, `<check>`, only reads the reports, is small,
and fails on any failed expectation or error, printing each. The reports are
what the block's qualification table is rendered from (writing_a_block.md,
"Qualification tables"), and what a sweep or optimizer can read as data, from
targets that build them, never from `bazel-bin`. `ledare_block.shard_count`
deals a check's method/condition cases to that many report actions, each on one
CPU, when its result processing warrants it. It doesn't control simulation
execution; `simulations` owns that scheduling.

The pool, `<check>_simulations`, and the reports, `<check>_report`, are rules
that read the block's `name` target (its LedareBlockInfo, see
`ledare/block_info.bzl`): the generator, spec and layout generator, the built
parameters and requirements on the PDK, and `simulations`. The number of stages,
and so the results that the reports read, is known only when Bazel analyses the
pool, which is why they are rules. The pool plans with
`<check>_simulations_plan`, and the reports check with `<check>_report_tool`,
each the runner as a binary with the check's own dependencies, the block's code
without its layout's (`<block>_schematic`), which `ledare_block` makes beside
each check; neither carries scipy, whose quantiles bound a Monte Carlo
statistic, as the expectation core holds them (see "A spec check's simulations
and reports are rules that read the block's LedareBlockInfo, ..." in
[decisions/netlists_and_simulation.md](decisions/netlists_and_simulation.md)).

Judge a method alone without adding BUILD targets:

```sh
bazel test //blocks/double_tail:double_tail_gf180mcuD --test_arg=--test=test_offset
```

The test's `--test` option can be repeated. It selects what the test judges from
the reports, which hold every method, so a cold run still prepares the entire
pool and checks every method. There are no per-method measurement batches or
inline worker settings. Symmetry calibration uses the same solver kernel through
its voltage, held-device and mismatch stages.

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

Sweeps and standalone `run_spec` execute the same protocol under their explicit
worker budget, preparing only the selected methods. Framework numerical
conformance tests can exercise the private solver directly to validate the
kernel and model behavior.

Standalone preparation gives each solver session a finite 3600-second deadline,
allowing the existing slow extracted DC sweeps. Tools using `prepare(use(...))`
can override it with `timeout=...`; the actions of Bazel's pools and spec
checks' reports have none (see decisions/netlists_and_simulation.md, "A
simulation pool's actions and a spec check's report actions have no deadline of
their own").
