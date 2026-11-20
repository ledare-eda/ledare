# Declared bench measurements

Specs declare their bench work before their checks run. A test names each
measurement that it reads in its `@spec`, and receives the measurement's result
by that name, which the framework reads from the completed data. Checks cannot
start simulations or discover additional work.

This is the Python bench and spec, which every block but the OTA writes until
its port to data ([bench_format.md](bench_format.md)).

## Ordinary specs

A bench factory constructs a configured bench. Refer to the unbound factory
inside the spec class; `self` does not exist while decorators are evaluated, as
in the double tail's spec:

```python
class DoubleTailSpec(
    Spec[DoubleTailParameters, DoubleTailRequirements],
    no_operating_point=(
        "a clocked comparator: no DC state carries its current, which comes "
        "from its activity"
    ),
):
    def _bench(
        self, condition: Condition, clkb_delay_s: float = 0.0
    ) -> DoubleTailBench:
        required = self.requirements
        return DoubleTailBench(
            self.dut,
            condition,
            value_in(required.clock_period, "s"),
            value_in(required.dac_capacitance, "F"),
            load_farads=value_in(required.load, "F"),
            clkb_delay_s=clkb_delay_s,
        )

    def _decisions_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        common_mode = value_in(condition["common_mode"], "1") * condition.vdd
        sequence = self._inputs(1, -1, -1, 1, 1)
        bench = self._bench(condition)
        return use(bench, bench.cycles(sequence, common_mode))

    @spec(_DECISION_CONDITIONS, cycles=_decisions_bench)
    def test_decisions(self, condition: Condition, cycles: Cycles) -> None:
        required = self.requirements
        expect_true(every(map(_decided, cycles.cycles)), "correct_decisions")
        expect(
            every(c.decision_time for c in cycles.cycles),
            "decision_time",
        ).at_most(required.max_decision_time)
        ...

    def _activity(
        self, condition: Condition, sign: int, common_mode: float
    ) -> Activity:
        """Clocked without pause at its use's clock, deciding the smallest
        input, of `sign`, every cycle, at `common_mode` of the supply, its
        inputs on the DAC's top plates: ..."""
        bench = self._bench(condition)
        inputs = self._inputs(*[sign] * _ACTIVITY_PERIODS)
        return Activity(
            bench.testbench(inputs, common_mode * condition.vdd),
            bench.transient(_ACTIVITY_PERIODS),
            bench.period,
        )

    @activity
    def positive_at_half_supply(self, condition: Condition) -> Activity:
        return self._activity(condition, 1, _INPUT_RANGE[0])
```

`bench.cycles(sequence, common_mode)` is a typed declaration, not an invocation;
the test receives what the bench's `_cycles` returns, a `Cycles` of the
decisions, a cycle each, as its parameter `cycles`, whose figures `expect` holds
to limits, the requirements' here. A call whose arguments neither the condition
nor the spec gives is declared as a tuple of the factory and the call,
`curve=(_bench, Bench.transfer_curve.call())`. The `@activity` method is a hook
that checks of the layout read, the comparator clocked as its use clocks it,
which builds its testbench, its transient and the period that it ends with,
without simulating them; every spec declares its activities or refuses them, and
its block's DC states, `@operating_point` methods that build a testbench, or
refuses them, as the double tail, a clocked comparator, does
(`no_operating_point`); and a block with a differential pair at its inputs marks
the hooks that hold each input above the other, `steered=`, or refuses with
`no_steering="why"`, as the double tail marks its activities of a large input of
either sign, `@activity(steered="inp")` and `@activity(steered="inn")`
([writing_a_block.md](writing_a_block.md#spec)).

Each name declares one measurement, so a test that reads several declares a name
for each, in any order, as a test of both of the double tail's runs of decisions
would, at its clocks' nominal timing and with clkb late, each name's call made
by a factory (below; its spec holds each in a test of its own):

```python
@spec(_DECISION_CONDITIONS, cycles=_decisions_bench, late=_late_clkb_bench)
def test_decisions(self, condition: Condition, cycles: Cycles, late: Cycles) -> None:
    expect_true(every(map(_decided, cycles.cycles)), "correct_decisions")
    expect_true(every(map(_decided, late.cycles)), "correct_decisions_late_clkb")
```

The test's parameters after `condition` must be the declared names, which
`@spec` checks as the class is defined; `conditions` is positional, so any name
is free. Declaring by name keeps two results of one type apart, as a figure at
either end of a range would be, or a measurement at the test's condition and the
same at a nominal one, which an order would swap silently. The test's
annotations are its own: ty can't check them against the measurements' return
types through the decorator. Two names whose measurements make the same request
share its simulation, as the pool runs each request once.

When measurement arguments depend on the condition, the parameters or the
requirements (a load), or a bench's method gives the call (a call builder,
below), use a factory returning `BenchUse` of one call instead of evaluating
them in the decorator, as the double tail's common mode and inputs, whose
bench's builder binds the clock's period and the supply:

```python
# DoubleTailSpec's:
def _late_clkb_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
    required = self.requirements
    common_mode = value_in(condition["common_mode"], "1") * condition.vdd
    delay = value_in(required.clkb_delay_period_fraction, "1") * value_in(
        required.clock_period, "s"
    )
    sequence = self._inputs(1, -1, 1, -1)
    bench = self._bench(condition, delay)
    return use(bench, bench.cycles(sequence, common_mode))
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
class DoubleTailBench(Bench):
    def testbench(self, differences: Sequence[float], common_mode: float) -> Block:
        """The bench's fixture: the comparator clocked without pause at the
        bench's period, clkb as late as the bench makes it, its inputs the
        top plates of the DAC's capacitors, whose bottom plates are at
        `common_mode` apart by each of `differences` in turn, a cycle each,
        changed while clk is low, its outputs loaded."""
        ...
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            inp="inp",
            inn="inn",
            clk="clk",
            clkb="clkb",
            outp="outp",
            outn="outn",
            vdd="vdd",
            vss=GROUND,
        )
        netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
        ...
        netlist.add("CLP", parts.capacitor(self.load), a="outp", b=GROUND)
        netlist.add("CLN", parts.capacitor(self.load), a="outn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _simulation(
        self, differences: Sequence[float], common_mode: float
    ) -> Simulation:
        return Simulation(
            bench=self.testbench(differences, common_mode),
            condition=self.condition,
            analyses=(self.transient(len(differences)),),
            probes=["DUT.fn", "DUT.fp"],
        )

    def _prepare_cycles(
        self,
        differences: Sequence[float],
        common_mode: float,
        period: float,
        supply: float,
    ) -> Simulation:
        """A cycle each at `differences` about `common_mode`; `period` and
        `supply` are the reader's alone."""
        return self._simulation(differences, common_mode)

    @measurement(prepare=_prepare_cycles, result=Cycles)
    def _cycles(
        self: object,
        data: MeasurementData,
        differences: Sequence[float],
        common_mode: float,
        period: float,
        supply: float,
    ) -> Cycles:
        """Decisions for a sequence of input differences, one per cycle,
        of a clock of `period` seconds, read against a supply of `supply`
        volts."""
        return _read_cycles(data, differences, period, supply)
```

What a reader needs beside its results is a parameter of its measurement, which
its preparation takes, and ignores where only the reader reads it; what the
simulation holds, as a sweep's x values, it reads of its data. A parameter that
the spec chooses, as the double tail's inputs, its call passes. One that the
bench's configuration fixes, as the double tail's clock period and its
condition's supply above, by which `_read_cycles` finds each cycle's edges and
reads its decision, the bench binds: the measurement is private, and a method of
the bench of its name, a call builder, returns its call with the value bound
from the configuration, which the spec declares and never states:

```python
class DoubleTailBench(Bench):
    def cycles(
        self, differences: Sequence[float], common_mode: float
    ) -> MeasurementCall[DoubleTailBench, Cycles]:
        """`_cycles` at `differences` about `common_mode`, which the spec
        chooses, at the clock's period and the condition's supply, which
        it binds: the call that a spec declares."""
        return DoubleTailBench._cycles.call(
            differences, common_mode, period=self.period, supply=self.condition.vdd
        )
```

A test gives `expect` each figure as a quantity (`ledare.Quantity`), without a
unit, which it holds to a limit that is a quantity, as a requirement's field is,
converting the figure into the limit's unit; a limit that the spec computes is
made into one, `Quantity(value=0.95 * condition.vdd, unit="V")`, and a statistic
of quantities has their unit ([decisions/specs.md](decisions/specs.md), "A
measurement's figures reach `expect` as quantities, ..."). A measurement returns
its figures as quantities, or as a message of its block's proto whose figures
are, as the double tail's `_cycles` returns its `Cycles`, each cycle's decision
time, kickback and energy among them, each a `Quantity` field that states its
dimension. The bench states each figure's unit where it computes it, as
`_read_cycles` does in s, V and J; the spec passes it straight to `expect`, as
the double tail's kickback test passes each cycle's `kickback`. `result`
declares what the reader returns: a message class, `result=Cycles`, or
`dimension("V")`, a `Quantity` of that dimension in any of its units, as a
proto's field states one, so that `dimension("V/V")` takes a gain in dB too.
Each reading of a result checks it against its declaration, a message's every
quantity against its field's dimension; a result that isn't what its measurement
declares fails the test at that condition, naming the bench, the measurement and
the field, as a reader that raises does, and ty holds the reader's return type
to it ([decisions/specs.md](decisions/specs.md), "A measurement gives its
figures as quantities, ..."). A list is a repeated field of the message, a dict
a map, which a test reads sorted by its keys or in an order that the block
states, and the arrays that the bench computes with stay numbers, repeated
doubles. A helper that several measurements read is a function that they call on
their data. A statistic of samples takes quantities,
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
current DAC's transfer prepares each code's own testbench.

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

Several independent sessions do not require an adaptive workflow. The current
DAC's transition preparation returns a transient request and a final-state
operating-point request. Its reader combines the two completed sessions. The
final target remains independent of the transient's last sample.

## Populations

Wrap a measurement's declaration in `MonteCarlo` or `Gradients`, from
`ledare.spec.spec`; the test receives a `Samples` of its results, one a sample,
as the double tail's offset over its samples (`_OFFSET_SAMPLES`):

```python
def _offset_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
    bench = self._bench(condition)
    return use(
        bench,
        bench.offset(_OFFSET_COMMON_MODE * condition.vdd, span=0.06, steps=60),
    )

@spec(offsets=MonteCarlo(_offset_bench, samples=_OFFSET_SAMPLES))
def test_offset(self, condition: Condition, offsets: Samples[Quantity]) -> None:
    expect(3 * sigma(offsets), "offset_3sigma").at_most(
        self.requirements.max_offset_3sigma
    )
    expect(abs(mean(offsets)), "offset_mean").at_most(
        self.requirements.max_mean_offset
    )
```

Reduce samples, quantities, with `sigma` and `mean`, from `ledare.spec.spec`:
they return an `Estimate` in the samples' normative unit, which scales, shifts
and takes an absolute value as the statistic does, and `expect` checks its
one-sided bound at `CONFIDENCE`, 95 %, towards the limit, not the estimate (a
standard deviation of 50 samples is held to its limit at 1.2 times the
estimate). The report gives both ([decisions/specs.md](decisions/specs.md),
"Monte Carlo statistics"). `expect` raises for a statistic of samples that don't
spread, which measure no mismatch: leave out what is the same in every sample,
such as an endpoint line's errors at its own codes.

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

The [double tail's bench](../blocks/double_tail/double_tail_bench.py)
demonstrates it: `regeneration_offset` performs one coarse scan and up to three
centring scans, and is done early once a stage finds the offset within 50 µV of
its middle:

```python
def _advance_regeneration(
    self, data: MeasurementData, common_mode: float, period: float, supply: float
) -> Step | Done:
    """From the stage that `data` holds, read by the clock's `period`
    and the `supply`: done if it centred, or after `_CENTRINGS`
    centrings, else a stage `_STEP` either way about what it found."""
    state = data.state_as(RegenerationState)
    found, middle = _regeneration(
        data, state.centre_v, state.step_v, period, supply
    )
    if state.refinements == _CENTRINGS or (
        state.refinements > 0 and abs(found - middle) <= _CENTRED
    ):
        return Done(state=RegenerationState(offset_v=found))
    return self._regeneration_step(common_mode, found, _STEP, state.refinements + 1)
```

Its state message is in
[measurements.proto](../blocks/double_tail/measurements.proto), and holds the
search's progress alone. Its `advance` reads its cycles as a reader does,
through functions of its data, its state and its measurement's parameters, the
clock's period and the supply, which the bench's call builders bind, and plans
its next stage from the bench's fixture, as a preparation does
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
