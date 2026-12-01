<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: measurements as a library, benches as data

Status: built, steps 1 to 6, from the user's direction and decisions of
2026-11-18 (the user's decisions, at the end). Step 1, the quantity crate's
expression evaluator and type checker, is built. Step 2 is done: every
measurement, the blocks', the sign-off's and Ledare's fixtures', declares its
result's type, `result=`, a message or a quantity of a dimension, which every
reading checks. Step 3 is done: the expectation core is in Rust, its seven
slices built, limits, margins and the order of measurements, recording a
measurement, `every` and `each`, statistics and their confidence bounds, and
gradient sensitivities, in the crate `expectations` and its extension,
`ledare.spec._expectations`; summaries and merges of shards, and the reports'
text, in which the runner writes them, in the crates `reports` and `reading` and
their extensions; and the spec test's and the tables' words, in `reading`, with
Python's formats in one crate, the layout's `python_format`; spec.py, reports.py
and reading.py are its wrappers, every report and table the same bytes
([decisions/specs.md](../../internal/decisions/specs.md), "The expectation core
is the crate `expectations`, ..."). Step 4 is done: every bench holds its
fixtures, its preparations and its readers apart
([decisions/specs.md](../../internal/decisions/specs.md), "A bench holds its
fixtures, its preparations and its readers apart, ..."), every request and
report the same bytes. Step 5 is done: the OTA's bench and specs are data, which
the runner checks its blocks against, every report and table the Python's bytes,
and its Python bench and specs are gone. Its measurement types run as programs
of their own: their interface, `MeasurementType`, their roles, `ledare.Net` and
`ledare.Source`, the protocol that a type's program speaks,
`ledare_measurement`, and the OTA's types, AmplifierOffset, OperatingPoint,
OpenLoopResponse and LoopGain in Ledare's library and AmplifierSwing in
`blocks/ota`, each held to the Python bench's requests and figures on both PDKs,
LoopGain as the OpenLoopResponse with a flag that it was split from (the user's
decision of 2026-11-19)
([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
[measurement_types.md](../../measurement_types.md)). And the format of benches
and specs is built: its model's protos, its reader and its type checker, the
crate `spec_format` in `ledare/spec/format`
([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
[bench_format.md](../../bench_format.md)), with the OTA's bench and its two
specs in it (`blocks/ota/ota.bench`, `ota.spec`, `ota_low_offset.spec`), checked
against the types' descriptions; its words, keywords and names follow Stick's
rule, and a note is an entry's `doc`, not a comment. The runner, planned in five
MRs (step 5), is built, its planning, its pool, its report, the hooks and the
switch: it plans and simulates the OTA's checks from its files as data, every
request the Python checks' to the byte but the loop's, extracts every figure
that the Python's readers gave, to the bit, and writes every check's report, the
Python check's to the byte; the checks that read a spec's DC states and
activities read the spec of data's as the Python spec's, every report the same;
a sweep runs a spec of data's tests for each variant as its check runs them,
every variant's record the sweep of the Python spec's (d2); and at the switch
(e), the OTA's blocks name their files as their spec, and the Python bench and
specs went, the switch rerunning no solver action but the loop's sessions. The
format's canonical text is built (d3): a printer of the model, whose formatter
`//:format` runs on every bench and spec, and to which the OTA's format test
holds its files. And formulas are built: a bench or a spec binds them at its
top, `reference = condition().vdd / 2`, as a stick diagram does, and a spec a
product of conditions too, `pvt = corners() * temperatures(-40, 27, 125)`, which
the OTA's files bind, every request, report and table the same bytes (the user's
decision of 2026-11-19, 10;
[decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
"A bench or a spec binds formulas at its top, ..."). Step 6 is done: every
block's bench and spec are data, the double tail's last, each port's checks
compared with its Python's check by check (`spec_comparison`) before its switch;
only Ledare's own fixtures write a Python bench and spec.

## Why

- **Every block writes its bench in Python.** The 17 benches
  (`blocks/*/*_bench.py`) are 4,222 lines with 53 `@measurement`s, and the 18
  specs that read them 3,585 more. Each bench builds its testbenches, states its
  analyses and reads its figures in one class.
- **Much of it is written twice.** The OTA's `_unity_gain` and the folded
  cascode's and the Miller OTA's `open_loop` find the unity-gain frequency and
  the phase margin with the same lines; the inverter's and the buffer's
  `energy_per_cycle` are the same function; the double tail and the StrongARM
  each read a comparator's cycles and find its regeneration offset by the same
  centring; the folded cascode's `settling` is the Miller OTA's `step` without
  its slew rates (the inventory below).
- **The chain from a bench to an expectation is typed only as it runs.** A
  test's annotations are its own, as ty can't see through `@spec`
  ([decisions/specs.md](../../internal/decisions/specs.md#a-specs-class), "A
  test receives each measurement's result by the name that declares it"), and a
  figure's dimension is known when it reaches `expect`, after its simulation. A
  spec that holds a phase margin to a limit in seconds fails at the end of a
  pool.
- **Specs and benches are to become data,** read and checked in Rust, while
  measurements may stay in Python (the user's decisions of 2026-11-16 and
  2026-11-18, [done/units.md](units.md), "Why"), and what a measurement declares
  was left as a project of its own ([done/units.md](units.md), "What stays out",
  "What a measurement is"). This is that project.

## The aim

Specs and benches become plain data files. The only custom Python is in defining
new types of measurement, which come from a library; a bench instantiates
measurements from that library (the user's decision of 2026-11-18).

## Today's bench, in three layers

A bench class bundles three layers that can be separated:

| Layer | What it is | Where it is today | The OTA's |
| -- | -- | -- | -- |
| Fixture | The testbench circuit: the DUT, its sources, loads and feedback, built from parameters | `Netlist.add` calls in methods such as `follower_testbench`, from the bench's constructor's arguments | The follower: the supply, the bias current, the input at half the supply, the load, and the inductor and capacitor that close the loop at DC |
| Plan | The analyses: Op, Ac, Dc, transient; occasionally a search of several stages through `advance` and state | `_prepare_*` methods returning `Simulation`s or `Step`s | `Op()` for the offset, `Ac(1 Hz, 10 GHz, 20)` for the gain |
| Extraction | Reading figures out of the results | The `@measurement` readers | `v(inp) - v(out)`; the gain's magnitude at 1 Hz |

The layers are tangled in places: a reader reads the bench's own state
(`self.condition.vdd`, `self.common_mode`), a reader calls another measurement's
reader (`type(self)._cycle.read(...)`), and a result's methods take arguments
that the spec passes after the simulation (`CodeTransition.settling(band)`,
`OutputStep.current_error(output, after_s)`).

## The target layers

Four layers, of which only the first is Python (the user's decision of
2026-11-18).

### Measurement types: the library

A measurement type is Python in a library, and is the only code that a new kind
of measurement needs. It declares:

- **A parameter schema and a result schema,** proto messages whose quantities
  state their dimensions (`(ledare.dimension)`), as every proto's do; arrays are
  repeated fields, a per-cycle record a repeated message, figures by name a map.
- **The fixture interface that it needs,** explicitly, never by a convention on
  nets' names (the user's decision of 2026-11-18): the roles that each instance
  binds to its fixture's nets and elements, as "in+, in−, out, supply" for an
  amplifier's offset, or "the output, the source that the AC analysis drives"
  for an open-loop response.
- **The simulations that it plans,** from its parameters, the fixture and the
  condition: today's `prepare`, and for a search of several stages, today's
  `advance` and its state message.
- **Its extraction,** from the completed results to its result message: today's
  reader.

A type is declared by a Bazel rule, so that a block's writer can declare one in
the block's package as the library declares its own (the user's decision of
2026-11-18):

```python
ledare_measurement(
    name = "open_loop_response",
    src = "open_loop_response.py",
    parameters = ":open_loop_response_proto",
    result = ":gain_proto",
)
```

and a bench names the types that it instantiates in its `deps`, as a block names
its children, so that the library is Ledare's types and every block's, and a new
kind of measurement is a rule in the package that needs it.

`MeasurementType` is an interface, in the manner of a Java interface: it
declares what a type gives (`parameters`, `result`, `plan`, `extract`, and of a
search `max_stages` and `advance`) and has no methods of its own, so that a type
inherits nothing but the obligation to give them (a `typing.Protocol`,
`ledare/spec/measurements/measurement_type.py`). No behaviour is shared by
inheritance; what types share, as the crossing of a gain with 1, is a function
that they call (the user's decision of 2026-11-18). Its roles are the fields of
its parameters whose types are `ledare.Net` and `ledare.Source` (the user's
decisions, 2). The type as built (`open_loop_response.py`), in outline:

```python
class OpenLoopResponse:
    """The gain from a fixture's AC source to its output, the fixture's
    loop open at the analysed frequencies: at the lowest frequency, where
    it falls to 1, and the phase margin there."""

    parameters = OpenLoopResponseParameters
    result = GainFigures

    def plan(
        self,
        p: OpenLoopResponseParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        return gain.plan(p, fixture)  # Ac(start, stop, per_decade)

    def extract(
        self, p: OpenLoopResponseParameters, fixture: Fixture, results: Results
    ) -> GainFigures:
        frequency, response = gain.response(p, fixture, results)
        return gain.figures(frequency, response)


if __name__ == "__main__":
    program.serve(OpenLoopResponse())
```

```proto
message OpenLoopResponseParameters {
  ledare.Net output = 1;
  ledare.Source source = 2;
  ledare.Quantity start = 3 [(ledare.dimension) = "Hz"];
  ledare.Quantity stop = 4 [(ledare.dimension) = "Hz"];
  int32 per_decade = 5;
}

message GainFigures {
  ledare.Quantity dc_gain = 1 [(ledare.dimension) = "V/V"];
  ledare.Quantity unity_gain_frequency = 2 [(ledare.dimension) = "Hz"];
  ledare.Quantity phase_margin = 3 [(ledare.dimension) = "rad"];
}
```

A figure that the extraction can't find, as a unity-gain frequency where the
gain never reaches 1, is left unset, and an expectation that reads it records an
error, as a reader that raises fails its test case today.

### Fixtures: data

A fixture is a testbench's topology and its elements' values. A testbench is
topology that a person designs, and it is drawn as one of Ledare's ASCII
schematics, which is what the framework has; the user will work on a replacement
for them later (the user's decision of 2026-11-18) (`schematic_syntax.md`),
whose drawings take their sizes from outside the drawing; here, each element's
kind and value are an expression beside it: `condition().vdd / 2`,
`p().bias_current`, `r().load`. By convention a block's schematic is drawn only
where its routing is more than each wire from a device to a net, and code builds
the rest; a fixture in a bench of data has no code to build it, so a drawing may
still be its clearest form, written inline in the bench's file as a string, so
that a bench is one file. The OTA's follower, in its bench's file:

```python
follower = fixture(
    drawing = """
   [vdd]    [vdd]     [inp]    [out]    [out]    [inn]
     |        |         |        |        |        |
     p        p         p        a        a        a
    VDD     IBIAS      VIN       CL       LF       CF
     n        n         n        b        b        b
     |        |         |        |        |        |
   [vss]   [ibias]    [vss]    [vss]    [inn]    [vss]

      DUT([inp] [inn] [out] [ibias] [vdd] [vss])
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
        "VDD": vsource(condition().vdd),
        "IBIAS": isource(p().bias_current),
        "VIN": vsource(condition().vdd / 2, ac = q("1 V")),
        "CL": capacitor(r().load),
        "LF": inductor(q("1e9 H")),
        "CF": capacitor(q("1 F")),
    },
    doc = "The OTA as a follower of half the supply, closed at DC by LF.",
)
```

`q("1 V")` is a quantity literal: a call, so that a quantity reads as one, and
plain strings stay names of nets and elements beside it in the same arguments,
as `amplifier_offset(follower, inp = "inp", ...)` writes them, a fixture read by
the name that binds it. A fixture may take parameters of its own, as the folded
cascode's follower takes the level at which it holds its output, and the current
DAC's testbench its code. Some fixtures repeat: the CDAC's source on each bottom
plate, the current DAC's six controls, the mirror bank's four ammeters; some
drive a PWL source from a list, as the comparators' input differences; and the
inverter's and buffer's activities drive their input through copies of the DUT's
first stage (`driver(dut())` and `driver(dut("X1"))` since their ports). A fixed
count of parts is drawn, a stimulus is the type's, and fixtures that a program
generates and stimuli from files come later (the user's decisions, 1).

### Benches: data

A bench is its fixtures and its measurement instances. An instance is a type, a
fixture, the bindings of the type's roles to the fixture's nets and elements,
and the type's parameters as expressions. The OTA's, in outline:

```python
follower = fixture(...)

in_use = fixture(...)

open_loop = fixture(parameters = {"common_mode": "V"}, ...)

bench(
    measurements = {
        "offset": amplifier_offset(follower, inp = "inp", held = "out"),
        "supply_current": operating_point(follower, currents = ["VDD"]),
        "dc_gain": open_loop_response(
            follower,
            output = "out",
            start = q("1 Hz"),
            stop = q("10 GHz"),
            per_decade = 20,
        ),
        "loop": loop_gain(
            in_use,
            output = "out",
            start = q("1 Hz"),
            stop = q("10 GHz"),
            per_decade = 20,
        ),
        "transfer_curve": amplifier_swing(
            testbench(open_loop, common_mode = condition().vdd / 2),
            source = "VIN",
            span = q("0.2 V"),
            step = q("0.0001 V"),
        ),
    },
)
```

**One simulation, several instances.** A bench declares each figure's instance
on its own, and never how simulations are shared: the planner gives one
simulation to the instances on one fixture, at one condition, whose analyses it
can run together, as canonical requests share solver actions today
([decisions.md](../../internal/decisions.md), "Bench solver work is declared
before checks run"). So the folded cascode's and the Miller OTA's `open_loop`,
the OTA's `loop` and the preamplifier's `measure`, which read several figures
from one simulation today, become instances of several types, whether or not the
planner joins their analyses into the requests that they make today. A port may
change a request and rerun its simulations (the user's decision of 2026-11-18):
a library whose types follow today's benches' bundling to keep their requests
would be designed by those benches' accidents.

### Specs: data

A spec is its conditions, references to its bench's measurement instances, and
expectations, as today's `@spec` tests are; it names Monte Carlo and gradients
around an instance; and it names, as fixtures, the DC states and activities that
the layout's checks read
([decisions/specs.md](../../internal/decisions/specs.md#hooks-dc-states-and-activities)).
What a spec reads that no bench measures, a layout's size, an extracted
coupling, the gradients that `blocks/process.py` assumes, is the framework's,
named in expressions. The OTA's frequency response and offset, in outline:

```python
spec(
    dc_states = {"follower": dc_state(bench().follower, typical = True)},
    tests = {
        "frequency_response": test(
            conditions = corners() * temperatures(-40, 27, 125),
            measures = {"dc_gain": bench().dc_gain, "loop": bench().loop},
            expect = [
                at_least(dc_gain.dc_gain, r().min_dc_gain, label = "dc_gain"),
                at_least(
                    loop.unity_gain_frequency,
                    r().min_unity_gain_frequency,
                    label = "unity_gain_frequency",
                ),
                at_least(loop.phase_margin, r().min_phase_margin, label = "phase_margin"),
            ],
        ),
        "offset": test(
            measures = {"offsets": monte_carlo(bench().offset, samples = 50)},
            expect = [
                at_most(3 * sigma(offsets.offset), r().max_offset_3sigma, label = "offset_3sigma"),
            ],
        ),
    },
)
```

A test is named by a string, without today's `test_` prefix, which reports
record (`test_frequency_response`) and every reader strips (the datasheet,
reading.py, BUILD files' listings, `"frequency_response: dc_gain"`). Dropping it
changes every report's `test` field and nothing else, so it is a step of its
own, after the port, rather than inside one whose reports are compared with the
Python's. Whether a name may be prose, `"frequency response"`, is open: names
join labels in BUILD files' keys and appear on command lines, where snake case
reads more simply. Labels stay as they are.

### Typed throughout

With every result's schema declared, the chain is typed before anything
simulates: a checker, or a GUI, knows that `loop.phase_margin` is an angle and
`r().min_phase_margin` one too, that `r().load` fits a capacitor, and that a
bench's instance binds every role that its type needs. A spec that holds a
figure to a limit of another dimension is refused when it is read, not after its
pool.

## Expressions

- **The quantity crate evaluates them.** The crate, being built now, takes a
  Rust tree (AST) of an expression, and its type checker runs before it
  evaluates (the user's decisions of 2026-11-18). So fixtures' values,
  instances' parameters and expectations are checked for their dimensions when
  they are read, and evaluated per condition when planned.
- **Files are parsed by Ruff's Python parser,** as Stick's `.stk` files are
  ([done/stick.md](stick.md), "Parsing"), in a Starlark-like subset of Python's
  syntax; no parser of expressions is written (the user's decision of
  2026-11-18). A crate of its own beside the quantity crate turns Ruff's tree of
  an expression into the evaluator's, with each node's place in the file, so
  that bench and spec files share it, and the quantity crate stays free of a
  parser (the user's decision of 2026-11-18; step 1).
- **The model of a file is a proto message** (the user's decision of
  2026-11-18), which a GUI can edit as forms, with expressions as text fields.
  The Starlark-like surface compiles to it, as Stick's surface compiles to its
  IR; where Stick's model is its crate's types ([done/stick.md](stick.md), "Not
  chosen"), this one is a proto, as Ledare's data formats are.
- **What the specs need of them.** Today's specs compute: field access and
  indexing (`cycles[1:]`), comprehensions and conditionals
  (`every(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles)`),
  mappings for `each`, `sigma`, `mean` and the gradient sensitivities, tables of
  cases indexed by a condition (the current DAC's `_OUTPUT_CASES`), and the
  framework's figures. The evaluator's scope is step 1's; what it lacks shows in
  the port and is added there: `every` and `each`, activities that drive their
  block and a block's own axes of conditions each at the port of the first block
  that needs it, `every` and `each` over a slice, `cycles.cycles[1:]`, and a
  field read across a repeated message, `cycles.cycles.decision_time`, where
  that port states its meaning (the user's decisions of 2026-11-19, 11 to 13). A
  file's formulas name what its expressions repeat (10).

## Granularity

The library's types are structured: an amplifier's open-loop response giving its
gain, unity-gain frequency and phase margin; an amplifier's offset in a fixture.
The alternative is generic waveform primitives, as Cadence ADE's calculator's
(`cross`, `ymax`, `value`, `integ`), from which a bench composes each figure.

For structured types:

- A type carries its fixture interface and its result schema, so a bench is a
  list of named instances, and a spec reads named figures of stated dimensions.
- The hard cases are written and tested once: a crossing that never comes, a
  metastable cycle, the sign of ngspice's source currents, a warm-up cycle, a
  window that wraps a period's start.
- Monte Carlo and gradients wrap an instance whose result is a figure, so a spec
  writes `sigma(offsets.offset)`, not a comprehension over waveforms.
- The inventory shows the reuse: 41 of the 48 measurements that specs read fall
  to 14 types.

Against them:

- A new kind of measurement needs Python, though not a change to Ledare: a block
  declares its own type with `ledare_measurement`, in its package.
- A type gathers options to cover its users' differences: the comparators'
  cycles read their reset level as the higher output in the double tail and the
  lower in the StrongARM; the logic transfers find their thresholds two ways.
- A type's plan is its own, so that one simulation read for several types needs
  the planner to share it.

For primitives: no Python for a new figure, and designers know them. Against
them: an extraction becomes long expressions in data (the double tail's cycles
are 80 lines of Python, nine figures a cycle with windows and edge cases); the
checker sees waveforms rather than a phase margin; nothing states what a fixture
must provide; the evaluator needs arrays, windows, interpolation and failures;
and every primitive reimplements numpy's arithmetic in Rust, whose figures would
differ from today's in their last digits throughout.

The proposal takes structured types, with one generic type, the operating point:
a DC state's figures are arithmetic of node voltages and source currents (a
drop, a ratio, a total current, a resistance), so the type gives those by name
and expressions combine them. A few waveform functions (`value_at`, `crossing`,
`integral`, `settling_time`) might join the expressions later, on results that
carry waveforms, as the switched-capacitor step's do, for a figure that no type
gives.

## What stays as it is

- **Monte Carlo and gradients stay the framework's:** they wrap a measurement
  instance, as `MonteCarlo` and `Gradients` wrap a declaration today, with their
  seeds, cases, statistics and confidence bounds
  ([decisions/specs.md](../../internal/decisions/specs.md), "Monte Carlo
  statistics" and "Gradients").
- **A search of several stages becomes a custom measurement type,** whose plan
  is its first `Step` and whose `advance` is today's, with its state message
  (the user's decision of 2026-11-18); the pools' stages
  (`simulation_schedule(stages = ...)`) bound it as they do
  ([simulations.md](../../simulations.md#adaptive-measurements)).
- `expect` and its forms, the reports, their tables, conditions and their
  sweeps, the pools, planning, merging and the solver.

## Simulations and figures through the port

A port may change a simulation's request, and so rerun its solver actions (the
user's decision of 2026-11-18): a fixture may name its elements otherwise, a
type may plan its own analyses where a bench shared one, and the planner joins
what it can. What a port keeps is each report's figures. Where a port keeps a
request, as it does by default, its solver actions keep their cache
([decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel));
a request holds the netlist, the analyses, the probes and the models, so a
request is kept where:

- a fixture keeps its elements' names and order, and the DUT's instance and its
  nets;
- a value evaluates to the double that today's Python computes: addition,
  subtraction, multiplication and division round alike in Rust and Python, and a
  value is written in the unit in which the bench computes it today
  (`q("1e9 H")`, `q("0.0001 V")`), so that no conversion moves a bit;
- an instance plans today's analyses, in today's order.

A measurement's key is its type, its parameters, its fixture and the condition,
where today it is the bench's class, the method, its arguments and the bench's
configuration. Planning's identity names benches and methods today
(`_entry_identity` in `ledare/spec/preparation.py`), so the planning actions
rerun once at each port, which takes seconds; the solver actions, keyed by their
requests, don't. Each port's MR says which requests it changed, and why.

The extraction starts as today's Python, moved into types, so the figures that
reach `expect` are today's. Where two benches compute a figure differently, the
type may unify them, moving figures in their last digits, or keep both ways as a
parameter; a port that moves any figure names each in its MR, and why.

## The runner, in Rust from the start

The runner that reads benches and specs as data is Rust from the start, as the
user plans for the runner as a whole (the user's decision of 2026-11-18). The
Python spec framework that it would otherwise lean on is about 7,000 lines:
`spec.py` (`expect`, its limits and margins, `every` and `each`, the statistics
and their confidence bounds, the gradient sensitivities), `runner.py`,
`preparation.py`, `reading.py` (merges and summaries) and `conditions.py`. Two
implementations of those semantics, Rust's for specs as data and Python's for
the specs not yet ported, would have to agree to the bit through the port, so:

- **The expectation core moves to Rust first, behind its Python API:** `expect`
  and its forms, margins, statistics, merges and the writing of reports become a
  crate, which `spec.py` and `reading.py` call, as the rows' placement and the
  lowering moved with their Python's APIs kept
  ([done/rows_in_rust.md](rows_in_rust.md),
  [done/lowering_in_rust.md](lowering_in_rust.md)). Both runners then share one
  implementation, and the Python one shrinks as blocks are ported.
- **Measurement types run as programs of their own.** `ledare_measurement`
  builds each type into a Python program that, given its parameters, its fixture
  and the condition as protos, gives its simulations' requests, and given their
  results, its result: Bazel actions with protos in and out, as the runner's
  work is declared today, so that Python is only in types, and the netlister,
  Python today, stays inside a type's plan until it is ported. One program
  serves every instance of its type in an action. *Not chosen:* Python embedded
  in the Rust runner through PyO3 (faster per call, but new infrastructure, and
  the runner bound to an interpreter).
- **Sweeps,** which run specs in process today, move to the runner too, once the
  blocks they sweep are data.

### Where the code lives

Under `ledare/spec/`, beside today's spec framework (the user's decision of
2026-11-18):

| Directory | What |
| -- | -- |
| `ledare/quantity/` | The expression evaluator and its type checker, and the conversion from Ruff's tree (step 1) |
| `ledare/spec/` | The expectation core: the crate `expectations` (`expectations.rs` and its modules) and its extension, `ledare.spec._expectations`, beside `spec.py`, and of reports the crates `reports` and `reading` (`reports.rs`, `reading.rs` and their modules) and their extensions, `ledare.spec._reports` and `ledare.spec._reading`, beside `reports.py` and `reading.py`, which become their wrappers, as a ported piece's crate stands beside the Python that it replaces |
| `ledare/spec/format/` | The file format that benches and specs share: the model's protos (benches, fixtures, specs), the reader of Ruff's tree into them, and their type checker, as Stick's front end is in `ledare/layout/stick/frontend` |
| `ledare/spec/runner/` | The Rust runner and its Bazel rules: planning, pools, reports. It holds no Python while `ledare/spec/runner.py` lives, whose module would shadow the directory's |
| `ledare/spec/measurements/` | Ledare's library of measurement types, Python with their protos, the types' interface and roles, the protocol that their programs speak, `ledare_measurement`, and the harness that runs a type's program without the runner |
| `blocks/<block>/` | Each block's bench and spec files, beside its schematic and layout: `<block>.bench` and `<spec>.spec`, as Stick's are `.stk` |

## Inventory

### The measurements

Every `@measurement` of the 17 benches. "Op ×8" is eight simulations of one
stage; a stage of several analyses lists them. Result fields are `Quantity`
unless the table says doubles or arrays; units are the bench's.

| # | Bench | Measurement | What it measures | Analyses | Stages | Result today | Target |
| -- | -- | -- | -- | -- | -- | -- | -- |
| 1 | buck_stage | `drop(high_side)` | The conducting switch's drop at the load's current, vdd to lx or vss to lx | Op | 1 | `Quantity` V | OperatingPoint; the drop an expression |
| 2 | buck_stage | `switching` | The converter's last period: lx below vss and above vdd, the energy lost, the inductor's mean and least current and its drift | Tran, 12 periods | 1 | dataclass `Switching`: undershoot V, rise_above_supply V, energy J, inductor_current A, inductor_minimum A, inductor_drift 1 | Custom: a converter's periodic state; one user |
| 3 | buffer | `transfer_curve` | End levels, the input at which the output crosses half the supply, peak gain | Dc | 1 | dataclass `TransferCurve`: low, high, threshold V, gain V/V | LogicTransfer |
| 4 | buffer | `_cycle(load)` | The cycle's transient, which 5 and 6 read | Tran | 1 | `Result` | None: a helper; 5 and 6 share its fixture and plan |
| 5 | buffer | `energy_per_cycle(load)` | The supply's energy over a cycle of the input | Tran | 1 | `Quantity` J | EnergyPerCycle |
| 6 | buffer | `delays(load)` | Delays at half the supply, output rising and falling | Tran | 1 | dataclass `Delays`: rising, falling s | PropagationDelay |
| 7 | cdac | `weights` | Each bit's weight by reciprocity; the array's and the top plate's parasitic capacitance | Ac, one point | 1 | dataclass `Weights`: bits, dummy (doubles), array F, parasitic F; properties gain V/V, capacitance F, DNL and INL and their magnitudes (LSB) | Custom: a source per plate and reciprocity; one user |
| 8 | current_dac | `operating_point(code, ...)` | One code's output currents, the reference's input voltage, the supply's current | Op | 1 | dataclass `OperatingPoint`: outp, outn A, input_voltage V, supply_current A; differential A | OperatingPoint |
| 9 | current_dac | `transfer(...)` | The eight codes' currents: endpoint DNL and INL, gain error, offset, each code's current and headroom | Op ×8, one testbench a code | 1 | dataclass `TransferCurve`: four arrays (doubles), reference; properties dnl, inl LSB, gain_error 1, offset LSB, current_budget A, input_voltage V; `linearity()` | Custom: a DAC's code transfer; one user |
| 10 | current_dac | `transition(before, after, ...)` | A code's update into the receiver: the error at a time, settling into a band, drive energy, bias kick | Tran; Op of the final code | 1 | dataclass `CodeTransition`: time, outp, outn, bias (arrays), final current, reference (doubles), drive_energy J; bias_kick V; methods error, absolute_error LSB, settling s, residual_charge C | Custom: CodeTransition, against the final DC point |
| 11 | current_mirror | `output_current(input, output_voltage)` | The output's current | Op | 1 | `Quantity` A | OperatingPoint |
| 12 | current_mirror | `current_ratio(input, output_voltage)` | The output's current over the input's, from 11's request | Op | 1 | `Quantity` A/A | OperatingPoint; the ratio an expression |
| 13 | double_tail | `_simulate(...)` | The cycles' transient and the clock's edges | Tran | 1 | `Result` and times | None: a helper |
| 14 | double_tail | `cycles(differences, common_mode)` | Each cycle's decision, its time, reset and precharge levels, kickback, residual and energy | Tran | 1 | list of dataclass `Cycle`: input_difference, input_at_edge (doubles), decision (int), decision_time s, reset_level V, precharge_level V, kickback V, residual V or None, energy J | ComparatorCycles |
| 15 | double_tail | `offset(common_mode, span, steps)` | Where the decisions change sign, in the inputs' difference at the clock's edge | Tran | 1 | `Quantity` V | ComparatorOffset |
| 16 | double_tail | `regeneration_offset(common_mode)` | The offset from where regeneration starts, centred up to three times | Tran a stage | ≤4 | `Quantity` V; state `RegenerationState` | RegenerationOffset |
| 17 | folded_cascode | `open_loop(output_level)` | Offset, supply current, DC gain, unity-gain frequency and phase margin, the output held at a level | Op, Ac | 1 | dataclass `OpenLoop`: offset V, supply_current A, dc_gain V/V, unity_gain_frequency Hz, phase_margin deg | AmplifierOffset, OperatingPoint and OpenLoopResponse, on one fixture |
| 18 | folded_cascode | `offset(output_level)` | The input-referred offset | Op | 1 | `Quantity` V | AmplifierOffset |
| 19 | folded_cascode | `settling(...)` | The switched-capacitor stage's settling, each way | Tran | 1 | dataclass `Settling`: rising, falling s; low, high (doubles); time, output (arrays) | SwitchedCapacitorStep |
| 20 | inverter | `transfer_curve` | End levels, the input at which the output equals it, peak gain's magnitude | Dc | 1 | dataclass `TransferCurve`: high, low, threshold V, gain V/V | LogicTransfer |
| 21 | inverter | `_cycle(load)` | The cycle's transient, which 22 and 23 read | Tran | 1 | `Result` | None: a helper |
| 22 | inverter | `energy_per_cycle(load)` | The supply's energy over a cycle of the input | Tran | 1 | `Quantity` J | EnergyPerCycle |
| 23 | inverter | `propagation_delay(load)` | The mean of the rising and falling delays | Tran | 1 | `Quantity` s | PropagationDelay; the mean an expression |
| 24 | miller_ota | `open_loop(output_level)` | As 17 | Op, Ac | 1 | dataclass `OpenLoop`, as 17's | As 17 |
| 25 | miller_ota | `offset(output_level)` | The input-referred offset | Op | 1 | `Quantity` V | AmplifierOffset |
| 26 | miller_ota | `step(...)` | The switched-capacitor stage's slew rate and settling, each way | Tran | 1 | dataclass `Step`: slew_rising, slew_falling V/s, settling_rising, settling_falling s; low, high (doubles); time, output (arrays) | SwitchedCapacitorStep |
| 27 | mirror_bank | `operating_point(output_voltage)` | Each output's current, the reference's voltage | Op | 1 | dataclass `OperatingPoint`: currents (by output) A, input_voltage V, reference (double); ratios A/A, normalized_ratios 1, total_current A | Custom: OutputRatios, by output, with each one's weight |
| 28 | mirror_bank | `output_curve(stop)` | The outputs' currents as their voltage sweeps; where each stays in a band | Dc | 1 | dataclass `OutputCurve`: voltage, currents (arrays); method span V | Custom: an output's compliance; one user |
| 29 | mirror_bank | `output_step(output, ...)` | One output ramped: the others' current errors and settling, the bias kick | Tran | 1 | dataclass `OutputStep`: time, voltage, bias, currents (arrays); bias_kick V; methods current_error, absolute_current_error 1, settling s | Custom: OutputStep, against the initial currents |
| 30 | ota | `offset` | The follower's offset, v(inp) − v(out) | Op | 1 | `Quantity` V | AmplifierOffset |
| 31 | ota | `systematic_drift(nominal_common_mode)` | The offset less its nominal value scaled with the supply | Op ×2: the condition, the nominal one | 1 | `Quantity` V | AmplifierOffset at the condition and at the nominal one; the drift an expression |
| 32 | ota | `supply_current` | The supply's current, from 30's request | Op | 1 | `Quantity` A | OperatingPoint |
| 33 | ota | `dc_gain` | The open-loop gain at 1 Hz | Ac | 1 | `Quantity` V/V | OpenLoopResponse |
| 34 | ota | `loop` | The follower's loop gain, T / (1 − T): unity-gain frequency, phase margin | Op, Ac | 1 | proto `Loop`: unity_gain_frequency Hz, phase_margin (angle) | LoopGain and OperatingPoint, on one fixture |
| 35 | ota | `transfer_curve(span, step)` | The outputs over which the gain is at least half its peak | Dc | 1 | proto `TransferCurve`: difference, output (repeated doubles), high, low V | Custom: an amplifier's swing; one user |
| 36 | power_switch | `drop(load_current)` | vdd − vvdd, the switch on | Op | 1 | `Quantity` V | OperatingPoint; the drop an expression |
| 37 | power_switch | `off_current` | Leakage into a domain held at ground | Op | 1 | `Quantity` A | OperatingPoint |
| 38 | power_switch | `gate_energy(load_current)` | The gate's driver's energy over a cycle of sleep | Tran | 1 | `Quantity` J | EnergyPerCycle, of the gate's source |
| 39 | preamp | `measure` | Differential gain and bandwidth, output common mode, supply current, offset | Op, Ac, Dc | 1 | dataclass `Measurements`: gain V/V, bandwidth Hz, output_common_mode V, supply_current A, offset V | OperatingPoint, DifferentialLowPassResponse and SweptOffset, on one fixture |
| 40 | preamp | `offset` | The input difference at which the outputs are equal | Dc | 1 | `Quantity` V | SweptOffset |
| 41 | preamp | `recovery(period, large, small)` | The outputs' difference half a period after a small input follows a large one | Tran | 1 | `Quantity` V | InputRecovery |
| 42 | rc_lowpass | `frequency_response(start, stop)` | The response's arrays, which 43 and 45 read | Ac | 1 | tuple of arrays | None: a helper that no spec reads |
| 43 | rc_lowpass | `cutoff_frequency(start, stop)` | The −3 dB frequency | Ac | 1 | `Quantity` Hz | LowPassResponse |
| 44 | rc_lowpass | `input_capacitance(frequency)` | The input's capacitance, from its current far below the cutoff | Ac, one point | 1 | `Quantity` F | Custom: an input's capacitance; one user |
| 45 | rc_lowpass | `passband_gain(frequency)` | The gain at a frequency, computed in dB | Ac | 1 | `Quantity` dB | LowPassResponse |
| 46 | resistor_preamp | `headroom` | The voltages of ibias and two internal nodes | Op, probes | 1 | dict of `Quantity` V | OperatingPoint |
| 47 | resistor_preamp | `checked_recovery(period, large, small)` | 41's figure, and each node's least and greatest voltage | Tran, probes | 1 | dataclass `Recovery`: output V, nodes (pairs of V) | InputRecovery, with nodes to bound |
| 48 | strongarm | `_simulate(...)` | The cycles' transient and the clock's edges | Tran | 1 | `Result` and times | None: a helper |
| 49 | strongarm | `cycles(differences, common_mode)` | Each cycle's decision, its time, reset level and energy | Tran | 1 | list of dataclass `Cycle`: input_difference (double), decision (int), decision_time s, reset_level V, energy J | ComparatorCycles |
| 50 | strongarm | `offset(common_mode, span, steps)` | Where the decisions change sign, in the sources' difference | Tran | 1 | `Quantity` V | ComparatorOffset |
| 51 | strongarm | `decision_threshold(common_mode)` | A bracket of the threshold from decisions: a coarse scan, a fine one, then each end | Tran a stage, two in the last | ≤3 | dataclass `OffsetBracket`: lower, upper, midpoint, half_width V, undecided (int); state `ThresholdState` | Custom, of several stages; one user |
| 52 | strongarm | `regeneration_offset(common_mode)` | As 16 | Tran a stage | ≤4 | `Quantity` V; state `RegenerationState` | RegenerationOffset |
| 53 | voltage_divider | `measure` | Ratio, total resistance and current, across the supply | Op | 1 | dataclass `DividerMeasurement`: ratio 1, total_resistance ohm, current A | OperatingPoint; ratio and resistance expressions |

In sum:

- **5 are helpers** (4, 13, 21, 42, 48), measurements only so that others could
  read their data. They go: instances on one fixture with one plan share a
  request, as 5 and 6 do today through 4.
- **41 are instances of 14 library types,** 3 of them (17, 24, 39) several types
  read from one simulation today, and 2 (16, 52) of the one library type of
  several stages.
- **7 are custom types of one user** (2, 7, 9, 28, 35, 44, 51), one of them (51)
  of several stages.
- **3 search over several stages** (16, 51, 52). The user's direction makes each
  a custom type; the regeneration offset has two users, which share one.
- 24 results are a `Quantity`, 19 dataclasses, 2 lists of dataclasses (14, 49),
  2 messages of a block's proto (34, 35), 1 a dict (46), and the helpers' 5 a
  `Result` (4, 21), a tuple of arrays (42) or a tuple with a `Result` (13, 48).

### The recurring kinds, counted

| Kind | Count given | Counted | Note |
| -- | -- | -- | -- |
| Offset | 6 | 6 named `offset`, in three kinds | An operating point's (OTA, folded cascode, Miller OTA), a DC sweep's crossing (preamplifier; the resistor preamplifier reads it too), and a clocked scan's (double tail, StrongARM). With the regeneration offsets, the OTA's drift, the StrongARM's threshold and the offsets inside 17, 24 and 39, 12 readings of an offset |
| Transfer curve | 3 | 2 + 1 | The inverter's and the buffer's are one kind, which finds its threshold two ways; the OTA's is an amplifier's swing. The current DAC's `transfer` and the mirror bank's `output_curve` are other kinds |
| Open-loop response | 1 | 4, in 3 benches | The OTA's `dc_gain` and `loop`, and 17 and 24 |
| Energy per cycle | 2 | 3 | The power switch's gate energy is the same reading of another source over another window. The comparators' cycles and the buck stage carry energies of their own |
| Supply drop | 2 | 2 | The power switch's and the buck stage's: one subtraction on an operating point each, too thin for a type |
| Cycles | 2 | 2 | Double tail and StrongARM, whose extractions differ in four places (ComparatorCycles below) |
| Operating point | 2 | 10 alone, 3 more read from shared simulations, in 11 benches | Two are named `operating_point`; the supply currents, drops, ratios, headroom and divider are readings of one too |
| Settling | — | 4, of two kinds | A switched-capacitor stage's voltage (folded cascode, Miller OTA), and currents after a step (current DAC, mirror bank) |
| Propagation delay | — | 2 | Inverter, buffer |
| Slew rate | — | 1 | The Miller OTA's, inside its step |
| Supply current | — | 1 alone, 4 inside others | The OTA's alone; inside 8, 17, 24 and 39. Every one a source's current at an operating point |

### The library types

Each with at least two users among the target's benches, counting the resistor
preamplifier's, which reads the preamplifier's measurements today through its
subclass. Its roles are what an instance binds of its fixture.

| Type | Parameters | Roles | Result | Users |
| -- | -- | -- | -- | -- |
| OperatingPoint | The nets whose voltages, and the sources whose currents, it reads; probes inside the DUT | The nets and sources read | `voltages`, `currents`: maps of V and A, a source's current into the circuit | buck_stage, current_dac, current_mirror, mirror_bank, ota, power_switch, resistor_preamp, voltage_divider; folded_cascode, miller_ota and preamp beside other types on one fixture |
| AmplifierOffset | — | in+; the input that the fixture's feedback holds (the OTA's `out`, the others' `inn`) | `offset` V | ota (2), folded_cascode, miller_ota |
| OpenLoopResponse | start, stop, points a decade; of a fixture whose loop is open at the analysed frequencies | output; the AC source | `GainFigures`: `dc_gain` V/V, `unity_gain_frequency` Hz, `phase_margin` rad | ota, folded_cascode, miller_ota |
| LoopGain | start, stop, points a decade; of a fixture in unity feedback, whose response T makes the gain T / (1 − T) | output; the AC source | `GainFigures`, as OpenLoopResponse's | ota: one user, split from OpenLoopResponse, of which it was a flag (the user's decision of 2026-11-19) |
| LowPassResponse | start, stop, points a decade | output; the AC source. A differential pair is DifferentialLowPassResponse's, a type beside it that shares its result and figures (step 6) | `gain` V/V at the start, `bandwidth` Hz at −3 dB | rc_lowpass (2); preamp and resistor_preamp through DifferentialLowPassResponse |
| SweptOffset | span, step | the swept source; the differential output | `offset` V | preamp, resistor_preamp |
| LogicTransfer | the supply; points; inverting; the level whose crossing is the threshold, half the supply, or none, where the output equals the input | the swept source, whose value is the input's; out | `high`, `low`, `threshold` V, `gain` V/V | inverter, buffer |
| EnergyPerCycle | the window, `start` and `end`; the supply's voltage; the transient's `step`, `stop` and `max_step` | the source whose charge it integrates | `energy` J | inverter, buffer, power_switch |
| PropagationDelay | inverting; the level, half the supply; the transient's step, stop and most step | in, out | `rising`, `falling` s | inverter, buffer |
| ComparatorCycles | the differences, a cycle each; the commit, a fraction of the supply up to which the kickback is read; the transient's step and integration, a test's or a script's, which a spec leaves unset | the inputs' sources, stepped about their DC values; inp, inn; outp, outn; the supply, whose DC value is its voltage; the clock, whose pulse times the cycles, and the other clocks; the precharged nets inside the DUT, probes | repeated `ComparatorCycle`: input_difference and input_at_edge V, decision, decided (whether it is the input's sign), decision_time s, reset_high and reset_low V, precharge_level V where nets are precharged, kickback V, residual and residual_magnitude V where an input repeats, energy J; and `residuals`, each repeating cycle's residual by its position | strongarm, double_tail |
| ComparatorOffset | span, steps | as ComparatorCycles' but the other clocks and the precharged nets | `offset` V, in the inputs' difference at the clock's edge | strongarm, double_tail |
| RegenerationOffset | span, the first stage's; step, the later ones'; centred and centrings; fraction, of the supply at which the outputs are read; warm_up, the warm-up cycle's input in steps above the middle; a search of up to four stages | as ComparatorOffset's | `offset` V, in the inputs' difference at the clock's edge | strongarm, double_tail |
| SwitchedCapacitorStep | the plate's swing, which the bench computes of low, high and the sampling and feedback capacitors; the settling time; the tolerance | the stepped source, which it drives; out | `settling_rising`, `settling_falling` s, `slew_rising`, `slew_falling` V/s, `low`, `high` V, `time`, `output` (repeated doubles) | folded_cascode, miller_ota |
| InputRecovery | period, large and small inputs, the steps' edge | inp, inn sources; outp, outn; the nets and probes that it bounds | `recovery` V; by node, least and greatest V | preamp, resistor_preamp |

ComparatorCycles is the weakest: its two users differ in fixtures, references
and arithmetic (the double tail integrates the supply's and the clocks' currents
summed, the StrongARM each apart and then sums), so that each difference is
either unified, moving figures that the port names, or a parameter. The
comparators' three are unified, built before their ports: each reads the inputs
at the clock's edge and integrates the currents summed, which moves the
StrongARM's figures by rounding alone, gives both reset levels, and takes the
regeneration's warm-up cycle as a parameter (the user's decision of 2026-11-20;
[decisions/specs.md](../../internal/decisions/specs.md#measurement-types), "The
comparators' types read one kind of fixture, ..."). A CurrentSettling of the
current DAC's update and the mirror bank's output step, which differed so in
every part, their stimulus, their reference, their scale and what they read, is
two custom types, CodeTransition and OutputStep (below), as the current DAC's
port decided
([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
"CurrentSettling is no library type: ...").

The arguments that a spec passes to a result's methods today
(`CodeTransition.settling(band)`, `OutputStep.current_error(output, after_s)`,
`OutputCurve.span(...)`) become the instance's parameters, and the result's
fields hold their figures. They don't reach the request, so they move no solver
action.

### Custom types

| Type | Measurement | Why custom |
| -- | -- | -- |
| ConverterPeriod | buck_stage `switching` | A buck converter's periodic state: one user |
| CapacitorWeights | cdac `weights` | A source per plate and reciprocity; DNL and INL of the weights' levels; one user |
| CodeTransfer | current_dac `transfer` | A testbench a code; endpoint DNL and INL, gain error and offset; one user. The CDAC's DNL and INL are the same arithmetic on other levels, which an expression function could share |
| CodeTransition | current_dac `transition` | Its controls driven from code to code, against the final code's operating point, in LSB of twice the reference current, with its drivers' energy and residual charge: one user, as CurrentSettling's unification would have been a union type |
| OutputStep | mirror_bank `output_step` | One output's voltage ramped, the others' currents against their own before it, as fractions of them: one user, CodeTransition's counterpart |
| OutputCompliance | mirror_bank `output_curve` | The band around half the sweep in which an output's current stays; one user |
| OutputRatios | mirror_bank `operating_point` | Each output's current against the reference and against its weight, by its output's net, and each weight, which a limit of each output's own reads as its ratio's centre: the library's OperatingPoint gives currents by source, not by output, and no weight; one user |
| AmplifierSwing | ota `transfer_curve` | Where the open-loop gain is at least half its peak; one user |
| InputCapacitance | rc_lowpass `input_capacitance` | The imaginary part of the input's current over 2πf; one user |
| DecisionThreshold | strongarm `decision_threshold` | Three stages of scans, a bracket in the sources' difference; one user (blocks/strongarm/measurements/decision_threshold.py), its fixture, stimulus and decisions the library's comparators' |

## Steps

Each leaves main green, and every report keeps its figures, labels, units and
conditions, or the step's MR names each that moved and why. A step may change
requests and rerun simulations (the user's decision of 2026-11-18).

1. **The quantity crate's expression evaluator and type checker** (done): a Rust
   tree of an expression, typed before it is evaluated, and the crate that turns
   Ruff's tree of an expression into it. Done when the crate checks and
   evaluates the expressions of the OTA's bench and specs (step 5) from trees
   built in its tests, and gives Python's doubles for their arithmetic.

2. **Declared schemas on today's measurements, moving nothing else** (done).
   Every `@measurement` declares a message or a dimension, the blocks' dataclass
   results became messages of their protos and their helpers functions, the
   sign-off's measurements give messages that their checks read into the arrays
   they compute with, and `UNDECLARED` is gone, every report and table the same
   bytes.

   - `@measurement(..., result=<type>)`: every result is a proto message whose
     quantities state their dimensions, or a `Quantity` of a stated dimension:

     ```python
     @measurement(prepare=_prepare_loop, result=Loop)
     def loop(self, data: MeasurementData) -> Loop: ...

     @measurement(prepare=_prepare_operating_point, result=dimension("V"))
     def offset(self, data: MeasurementData) -> Quantity: ...
     ```

   - Today's dataclass results become messages of their block's proto: their
     properties become fields that the reader fills, lists repeated fields
     (`Cycles { repeated Cycle cycles }`), dicts maps, arrays repeated doubles,
     and a result's methods with arguments the measurement's parameters, which
     its prepare takes and ignores.

   - The five helpers stop being measurements: their readers become functions
     that the measurements call on their data. `strongarm/characterize.py`,
     which declares `_simulate` for its raw waveforms, reads them through the
     preparation executor.

   - The framework checks each result against its declared type when it reads it
     (`Catalog.read`): its message type, and every quantity's dimension, through
     `quantity.check`.

   - Until every result was converted, a measurement not yet converted declared
     `result=UNDECLARED`, which nothing checked, so that what remained was
     listed in the benches' source; the step's last MR removed it, with the
     sign-off's own measurements converted.

   Done when every `@measurement` in `blocks` and in Ledare's fixtures declares
   its result, the runner checks them, no dataclass result is left, and every
   report the same figures. It replaces decisions/specs.md's "A measurement
   gives its figures as quantities, ...", whose rejected "every result a proto
   message now" it becomes, and simulations.md's text on results. It is useful
   whatever the final design is.

3. **The expectation core in Rust, behind its Python API** (done), as "The
   runner, in Rust from the start" plans it. Done when `expect`, its forms, the
   statistics, merges and the writing of reports are a crate in `ledare/spec/`,
   which `spec.py` and `reading.py` call, and every report is the same bytes:
   its seven slices, below, are built, and spec.py, reports.py and reading.py
   are its wrappers.

   The crate is `expectations` (`ledare/spec/expectations.rs`, its modules
   beside it, `:expectations_rust`), and its extension
   `ledare.spec._expectations` (`:expectations_extension`), which spec.py
   imports; and of reports, beside reports.py and reading.py, the crates
   `reports` and `reading` and their extensions, `ledare.spec._reports` and
   `ledare.spec._reading` (slice 2;
   [decisions/specs.md](../../internal/decisions/specs.md), "The expectation
   core is the crate `expectations`, ..."). It moves in seven slices, each an MR
   that:

   - moves its slice's semantics to the crate, with Rust tests, and deletes them
     from the Python, whose API stays as it is, so that spec_test.py and the
     other tests pass unchanged, but a test of an internal that moved, which
     moves to Rust;
   - keeps every report's bytes and every table's, which it shows by comparing
     each `*_report_<n>.txtpb` and the tables that `//blocks:tables` and
     `//ledare/tables:render` render with its base's: the crate computes as the
     Python did, to the bit, IEEE's operations in the Python's order, Python's
     `min` and its comparisons of tuples, and its words;
   - reruns every spec check's planning and report actions, whose programs carry
     spec.py, and every layout action, whose program, the block's layout
     generator, carries it too, with the block's code (ledare.bzl's
     `_FRAMEWORK_DEPS`), and draws the same cells, so that only the checks of a
     layout whose programs carry the spec library rerun, as the electromigration
     check's planning and report do; but none of their simulations, whose
     requests it doesn't change.

   What crosses is measurement.proto's and spec_report.proto's messages where
   they hold what crosses, as their bytes; floats for values; and for what no
   message holds, as a statistic's estimate, messages of the crate's own, in
   `ledare/spec/expectations.proto`, which only the crate and the extension
   read, so that the runner of data holds the same values. The slices:

   1. **Limits, margins and the order of measurements** (built). Moved: a limit
      made from its bounds, `at_least`, `at_most`, `between` and its empty
      range, `within` and `within_relative` (spec.py's `_at_least` to
      `_within_relative`); a value's margin and relative margin at it, and
      whether it passes (`_above`, `_margins`); which of a statistic's bounds a
      limit checks (`_bound`); of several values, the one nearest failing
      (`_rank` and `_recorded`'s pick); and a label's worst measurement, and the
      worst of its shards' summaries' worsts (reports.py's `_rank`,
      `_by_margin`, `_key`, `worst`, and `combined`'s pick). A limit crosses as
      `ledare.Limit`'s bytes both ways, a measurement as `ledare.Measurement`'s,
      a value as a float, a statistic as its bounds, `(lower, upper)`, and the
      one picked as its index. Stays Python: everything else, `_recorded`'s
      checks and the `Measurement` that it makes among them.
   2. **Summaries and merges of shards** (built). Moved: a report's summaries
      and the one check of a label's units (reports.py's `summary`, `summarize`,
      `by_label`, `unit_problems` and `refuse_mixed_units`), to the crate
      `reports` (`reports.rs`, `summaries.rs`, `:reports_rust`), and the merge
      of a check's shards (reading.py's `merge` and reports.py's `combined`), to
      the crate `reading` (`reading.rs`, `merges.rs`, `:reading_rust`), with
      their errors' words, through extensions of their own,
      `ledare.spec._reports`, which reports.py imports, and
      `ledare.spec._reading`, which reading.py imports. Not `expectations` and
      `_expectations`, as this step first planned: spec.py, block code's spec
      library, which the checks of a layout that read a spec's hooks carry,
      links `_expectations`, which would carry the report's messages, so that a
      field of the report would rerun those checks (decisions/verification.md,
      "A report is in a file that only its readers load"); nor the merge in
      `reports`: the runner carries reports.py, which a change to how reports
      are read would rerun. Both read `SpecReport` through
      `:spec_report_rust_proto`, with the crates of pdk.proto and
      lvs_report.proto, which spec_report.proto imports, the second new
      (`//ledare/signoff/lvs:lvs_report_rust_proto`), and rank by
      `expectations`' order of measurements. A report crosses as
      `ledare.SpecReport`'s bytes both ways: `summarize` takes the crate's
      report in place (`ParseFromString`), as it changed its report in place, so
      that a part of it that a caller read before is no longer its own, which no
      caller does; `merge` gives new reports, as it did; and `unit_problems`
      gives each problem as its test, its label and why. Of the Python, what is
      called from outside the code that moved stays, as wrappers, `summarize`,
      `unit_problems` and `merge`, and the rest goes: `summary`, `combined`,
      `by_label`, `refuse_mixed_units`, slice 1's `worst`, and `_expectations`'
      `worst`, `least` and `by_margin`. Stays Python: reading the files, and
      what the spec test and the tables print.
   3. **Recording a measurement** (built). Moved, to the crate's `values` and
      `recording`: `expect`'s limits made of quantities and their refusals
      (`_stated`, a range's one unit, `within`'s tolerance in its target's
      differences, `within_relative`'s true zero), each quantity checked whole,
      a value converted into its limit's unit (`_in`, `_converted`), `holds`'
      checks (`_holding`, a holding limit's upper bound), the spread's refusal
      (`_check_spread`), the relative margin's mark (`has_true_zero`), and the
      `Measurement` that `_recorded` makes, `expect_true`'s too, but its test
      and condition, which the recording gives. The crate links `quantity`, and
      the layout's `python_format` for a drop's words, Python's "g". A value
      crosses as `ledare.Quantity`'s bytes, a statistic as expectations.proto's
      `Statistic`, of the fields that `Estimate` holds, which spec.py writes,
      and the measurement as `ledare.Measurement`'s bytes. An expectation, and
      it with its limit, stay the crate's values, `_expectations.Expectation`
      and `Made`, which spec.py holds, and the former raises quantity.py's
      `QuantityError`, which spec.py gives it when made, as tech.py gives `Tech`
      its `TechError`. Slice 1's limits of floats and `measure` no longer cross,
      and left the extension. Stays Python: `Expectation` and `Expectations`,
      the refusals of what isn't a quantity, which name its Python type, and the
      recording's context. Two things the plan didn't say: spec.py refuses every
      value and bound of a statement that isn't a quantity before the crate
      checks its quantities, where it checked each in turn, so that of a
      statement with two faults, one a value or a bound that isn't a quantity,
      that one is refused, where the other was (no report holds such a
      statement, and 120,000 random statements, compared with the base's,
      otherwise raise and record the same); and a report that records a
      traceback through what moved, as estimates_test's `resistor_declined`
      records a spread refused, keeps its error's words, but not its frames,
      which are the crate's call now.
   4. **`every` and `each`** (built). Moved, to the crate's `several`: values by
      their keys or by their positions counted from `start`, and `every`'s and
      `each`'s checks of them (spec.py's `_keyed`, `every`, `each`); a label's
      `{}` and two keys that name one measurement; a limit by key (`_limit`);
      every key's limit made before any is recorded (`_check`); and
      `expect_true`'s conditions, of one, of `every` and of `each`. A key
      crosses as its name, and positions as their `start`, from which the crate
      counts them; a value as slice 3's quantity or statistic, as
      `("condition", bool)`, or as `("refused", words)`, what spec.py refuses,
      naming its Python type, which the crate raises where spec.py raised it
      among the statement's other refusals, so that a statement with two faults
      names the one that spec.py named; `every` and `each` as the crate's
      values, which spec.py's `Every` and `Each` hold; a limit by key as
      `("same", bound)` or `("own", [(name, bound), ...])`, a bound as a
      quantity's bytes or `("refused", words)`, and a fraction as its Python
      value, which the extension reads as PyO3 read `within_relative`'s
      argument, where its key's limit is made, raising Python's own error with
      PyO3's note, which a report's traceback prints (`Fault::Raised`, as the
      layout's `statements` carries Python's errors); and every key's limit made
      as a list of `Made`, which spec.py records in their order. The extension's
      `expectation` makes an expectation of one value or several, in place of
      slice 3's constructor, and `functional` takes a condition, an `every` or
      an `each`. Stays Python: reading a mapping or an iterable, a key named by
      `str`, which values are conditions, numpy's bools among them, and the
      words that name what isn't a quantity. Two things the plan didn't say: a
      limit's mapping is matched to the values by its keys' names, as the runner
      of data's will be, where spec.py compared keys by `==`, so that a limit
      keyed by 1.0 or `True` of the position 1, which spec.py took, is refused,
      and one keyed by `"1"`, which spec.py refused in words that named both
      alike (`['1']` and `['1']`), is taken: no spec keys a limit by another
      type than its values, and of 200,000 random statements compared with the
      base's, the 2,253 that differ are all such; and `every` and `each` hold
      their values as they were when they were made, as slice 3's statement
      holds its own, where spec.py read them at `expect`. Of inputs that no spec
      gives, these differ too: a `start` that isn't an int, or beyond 64 bits,
      is refused; a key with a lone surrogate can't cross; a key whose `format`
      isn't its `str` names itself by its `str` in `each`'s refusal; an `every`
      or an `each` no longer copies deeply or pickles; and an estimate whose
      count of samples is beyond a `Statistic`'s is refused as it crosses,
      before a statement's other refusals.
   5. **Statistics and their confidence bounds** (built). Moved, to the crate's
      `estimates`, `statistics` and `quantiles`: `Estimate`'s arithmetic by kind
      (`_kind`, `_absolute`, `_mapped`, a scale, a division by a quantity,
      `stated`, `_shift` and `_of_differences`, a number's shift, `abs`),
      `_normative`, `_samples` but its refusals of what isn't a quantity, and
      `sigma` and `mean`, with numpy's order of summation, pairwise in blocks of
      eight within numpy's default buffers of 8192 values, which the plan didn't
      name and which order a sum of more, and `np.std`'s two passes; and the
      quantiles, a table of scipy's of 1 to 9,999 degrees at the confidence,
      which a build action computes (quantile_table.py) and the crate compiles
      in, rather than cephes and cdflib ported, whose doubles would rest on libm
      and on how their compiler fused a multiply and an add (specs.md, "The
      quantiles that bound a statistic are scipy's, ..."). So a statistic takes
      at most 10,000 samples, which the plan left open, and is refused of more.
      statistics_scipy_test holds every quantile, and `sigma` and `mean` of
      random samples of every number that a spec or a test takes, to scipy's and
      numpy's bits, and 120,000 random statistics, samples and chains of
      arithmetic, compared with the base's, give the same bits and errors, but
      of more than 10,000 samples. quantiles.py and its tests are gone,
      `CONFIDENCE` is the crate's, and no spec check's program carries scipy,
      which each block's `name_planner_imports_test` holds of its planners and
      reports' programs. `Estimate` stays the frozen dataclass of plain values
      that it was, not a holder of the crate's value, as `Tech` is, which the
      plan said: held, each read of a field was a new float, so that an estimate
      of a NaN, as a mean of an infinite sample is, was unequal to itself and
      lost its hash, and `dataclasses`' helpers failed on it. Each operation
      makes the crate's value of its fields, `_expectations.Estimate`, and the
      estimate of the result's, keeping each of its own fields that the
      operation left as it was, as `dataclasses.replace` did, at 2 to 4 us an
      operation, where the dataclass's arithmetic took 1.5 to 6. Samples cross
      as `ledare.Quantity`'s bytes, and a quantity that an estimate shifts or
      divides by as its bytes; the errors are TypeErrors, ValueErrors and
      ZeroDivisionErrors in spec.py's words, or the `QuantityError` that the
      crate's value takes when made, as an expectation does. Stays Python: a
      scale's refusal of a message and a sample's of what isn't a quantity,
      which name its Python type, a division by a number, by its reciprocal as
      Python computes it, and sampling_error.py, for tests. A field that a spec
      gives an estimate as an int is the crate's double after an operation on
      it, where the dataclass's arithmetic kept an int; no spec gives one.
   6. **Gradient sensitivities** (built). Moved, to the crate's `gradients`:
      `gradient_sensitivities`' odd parts, each the difference of a key's values
      at a gradient's two signs over twice its size, and their units, the
      `quotient` of the values' `difference_unit` by the gradient's (spec.py's
      `odd` and `sensitivity`); `Sensitivity`'s worsts, each polarity's length
      of (x, y) and their sum (`_combined` and the properties); and `math.hypot`
      as CPython 3.12 computes it (Modules/mathmodule.c, `math_hypot` and
      `vector_norm`: each magnitude scaled by a power of two, squared exactly
      with a fused multiply-add, summed from 1 with each rounding error kept
      apart, and the square root corrected to the first order), ported, not
      libm's `hypot`, which Rust's `f64::hypot` calls and which gives other bits
      for 312,895 of 2,000,000 random pairs in [-1, 1] on macOS.
      gradients_python_test holds the port to the interpreter's `math.hypot` on
      random coordinates, so that an interpreter whose `math.hypot` computes
      otherwise fails it. The cases' order stays gradient_cases.bzl's, which
      writes the cases as a Rust expression too, which the crate compiles in
      (`CASES`), as it writes spec.py's table, and a test holds the two alike. A
      key's sixteen values, which `_samples` gives in their one unit, cross as
      floats in the cases' order with that unit; each parameter's sensitivity
      comes back as its unit and its four figures, of which spec.py makes
      `Sensitivity`'s quantities; and a worst takes the crate's value of its
      sensitivity's figures' values, floats, which spec.py makes for each worst,
      as `Estimate` makes its own: `Sensitivity` stays the frozen dataclass of
      quantities that it was, a worst in the unit of its first figure, as
      `_combined` gave it. A unit refused is the caller's `QuantityError`, in
      the crate `quantity`'s words. Stays Python: the checks of the values'
      count and of their keys, reading the mappings, and each key's samples
      before any key's sensitivities, so that each error is raised where it was;
      and the conditions (`Gradients`, `gradient_conditions`). What the plan
      didn't say: the gradients' sizes and units, by which the crate divides and
      which it names, move with it (`THRESHOLD_GRADIENT`,
      `CURRENT_FACTOR_GRADIENT`, `PERCENT_PER_MM` and `GRADIENT_UNITS`' units,
      spec.py's names kept), and spec.py's conditions read them from the
      extension, as `CONFIDENCE`, so that planning and reduction share them.
      400,000 random calls of `gradient_sensitivities`, of 1 to 4 keys, of every
      magnitude and many units, with refusals, 600,000 random sensitivities'
      worsts and 2,000,000 random `hypot`s, compared with the base's, give the
      same bits, units and errors; a worst takes 0.35 us, where the base's took
      0.88, and a reduction of sixteen values 19 us, as it did.
   7. **The reports' text and words,** in two MRs, the text first:
      - **The text** (built). Moved, to the crate `reports`' `text_format`: a
        report written as Python's protobuf's `text_format.MessageToString`
        writes it, which runner.py's `write_report` called, of the pinned
        protobuf, 6.33.4, with its defaults: each field that the message holds,
        as Python's `ListFields` lists them, of implicit presence where it isn't
        its default, -0.0 not being one, in their numbers' order; a double as
        Python's `repr`, a float as the shortest of Python's "g" that reads back
        as it (`ToShortestFloat`), a string escaped as `CEscape` escapes one,
        keeping what isn't ASCII, a bytes' every byte outside printable ASCII,
        an enum by its value's name, else its number, a message within braces,
        two spaces a level, a map's entries in their keys' order, each with its
        key and value where the entry message that Python makes of them holds
        them, and a group-like field by its type's name and an extension by its
        full name in brackets. What the plan didn't say: the writer is of
        descriptors, not of SpecReport's fields one by one, buffa's reflection
        of spec_report.proto's descriptors, which the crate compiles in
        (BUILD.bazel's `spec_report_descriptors`), so that a new field of the
        report needs no code of its own; not buffa's own text format, whose
        layout and floats differ from Python's. A report crosses as its bytes,
        and its text as a str (`reports.text`, which `write_report` calls);
        writing the file stays Python. The tests: each spec check's
        `<check>_report_text_test`, on every report that a build writes, reads
        it with Python's protobuf and holds its text to Python's text of what it
        holds, and the crate's text of that to it too; text_format_python_test
        holds the crate to Python's on 2,000 random messages each of reports, of
        reports through `reports.text`, and of every kind of field of proto3 and
        of edition 2023 (text_format_test.proto,
        text_format_editions_test.proto), through a test's extension of the same
        crate, with NaNs of either sign and any payload, infinities, signed
        zeros, subnormals, doubles of every bit pattern, strings of every plane
        with ASCII's controls, quotes and backslashes, maps of every kind of
        key, empty and nested messages, extensions, and fields set to their
        defaults; 200,000 of each, run once, gave Python's bytes, and so did
        each of the 149 reports of the base. Python's `repr` of a float is
        `expectations`' python_float.rs, which `reports` compiles in as a module
        of its own, and Python's "g" the layout's `python_format`, read as it
        is, so that the MR changes neither `_expectations` nor `_core` and
        reruns only the programs that carry reports.py, the spec checks'
        planning and reports among them, but no layout: making python_float.rs
        public in `expectations` changed `_expectations.so`, which every layout
        action's program and every check's of a layout carries, and a change to
        `python_format` changes `_core`, which they carry too, and the fill's,
        DRC's and the sign-off report's programs, which don't carry
        `_expectations`. The words' MR, which changes both, brings them to one
        crate, and reruns those actions once.
      - **The words** (built). Moved, to the crate `reading`'s `words`: the spec
        test's and the tables' words of a report, reading.py's `describe_value`,
        `describe_margin`, `describe_limit`, `describe_condition`,
        `print_summary`, `failures` and `problems`, and what they print beside
        them, which the plan didn't name: `describe_supply_cap`,
        `describe_chosen`, `describe_stressed`, `estimate_problems`, `resting`
        and `item`, and `describe_unsimulated` with the words of `UNSIMULATED`'s
        kinds, which the tables print, so that reading.py's `_listed` went too.
        Python's formats are one crate, the layout's `python_format`, which
        `expectations`, `reports` and `reading` read: slice 1's `repr` of a
        float moved into it (`float_repr`, python_float.rs, now in
        ledare/layout), with "%" and "+" (`format_percent`, `signed`) and
        `str.splitlines`, which the words need. A report crosses as its bytes, a
        measurement, a limit, a condition and a mismatch as theirs, and what a
        target lists and the reasons as pairs; the words cross back as strs, and
        the summary is printed through the caller's `print`, a line as it is
        made, so that what it printed before a line that fails stays printed, as
        Python's prints did. An error is the caller's `QuantityError` of a
        margin's or a condition's quantity, given as spec.py gives it, and where
        reading.py raised `IndexError`, of a capped test that states no scale,
        and `KeyError`, of a kind that isn't one, those, in Python's words.
        Stays Python: reading the files and the arguments (`read`,
        `known_expectations`, `unsimulated`), `select`, and the spec test's own
        verdict and its words, `main`; and the qualification table's own rows
        (datasheet.py), and the sign-off table, which call the words. Compared
        with main's reading.py on 302,000 random reports, 7,111,293 calls of
        every word over their measurements, limits, conditions, mismatches and
        arguments, with NaNs, signed zeros, infinities, units that don't
        convert, strings of every plane and every line end that `splitlines`
        reads, the words, and of 1,336,820 calls the errors, were the same.
        Doing so changed `_expectations` and the layout's `_core`, and so reran
        once, of what `bazel test //...` builds, the 71 layout actions, the 71
        fills, the 71 DRC runs and the 71 sign-off reports, every check's of a
        layout, 71 of each, and every spec check's 998 plannings and 149
        reports, but no LVS, extraction or simulation, each writing the same
        bytes: the 39,104 files of their outputs and their 2,190 empty
        directories, every report and table, and what the spec tests print are
        their base's.

   Slices 2 and 3 don't depend on each other; 4 comes after 3, 5 after 3, 6
   after 5, and 7 last. A slice may split into several MRs, each keeping the
   reports' bytes.

4. **Fixture, plan and extraction apart, inside today's Python benches** (done).
   Each testbench is a function of the fixture's parameters and the condition;
   each preparation a fixture and its analyses; each reader a function of its
   parameters and its data, reading no other state of its bench. Done when every
   bench is written so, and the reports keep their figures.

   The pattern ([decisions/specs.md](../../internal/decisions/specs.md), "A
   bench holds its fixtures, its preparations and its readers apart, ..."): a
   bench's class holds its configuration, the DUT, the condition and its
   constructor's values; a fixture is a method, `<name>_testbench(...)`, that
   builds a testbench from them and its own arguments; a preparation names
   fixtures and their analyses; a reader is
   `def name(self: object, data, *parameters)`, which ty holds to reading
   nothing of its bench; what several readers share, and what an `advance`
   reads, are functions of data and parameters. What a reader needs beside its
   results is a parameter of its measurement: the spec passes those that it
   chooses, as a span or a load, and the bench binds those that its
   configuration fixes, as the supply: the measurement is private, `_<name>`,
   and the bench's method `<name>(...)`, a call builder, returns its call with
   them bound, `_measure.call(supply=self.condition.vdd)`, which the spec
   declares, `use(bench, bench.measure())`, as a spec in data names the bench's
   instance that binds `supply = condition().vdd` (the user's decision of
   2026-11-19, on review: the spec's copy of such a value, which an earlier
   draft had it pass, could disagree with the fixture unchecked). bench.py is
   unchanged. A parameter that only a reader reads reaches no request, so a
   bench's conversion reruns its checks' planning and reports, not its
   simulations.

   Converted, every request and report the same bytes: the OTA's (with the
   low-offset OTA's, which uses it), the voltage divider's, the inverter's (with
   the buffer's `inverter_x3`), the double tail's (with its authored variant's)
   and the StrongARM's (with its four tracks'), the last two with `advance`s,
   whose searches read their stages through functions of their data, their state
   and their parameters, the clock's period and the supply, which their builders
   bind, and plan through their fixtures; then the current mirror's, the RC
   low-pass's, the folded cascode's, the Miller OTA's, the power switch's, the
   CDAC's and the buffer's; and last the preamplifier's (with the resistor
   preamplifier's subclass), the mirror bank's, the buck stage's, whose
   converter's figures became a message of buck_stage.proto, as a measurement's
   arguments are values, and the current DAC's. Every bench is written so.

5. **A pilot: the OTA as data** (done). One fixture file and the first library
   types, AmplifierOffset, OperatingPoint and OpenLoopResponse, and the OTA's
   custom AmplifierSwing; the format's protos, its reader and type checker
   (`ledare/spec/format`); the types as programs of their own; and the Rust
   runner (`ledare/spec/runner`) reading the OTA's and the low-offset OTA's
   bench and specs, on the expectation core of step 3. Both forms run side by
   side, checked by a test against each other. Done when its reports hold the
   Python's figures on both PDKs, or its MR names each that moved; then the
   Python bench and specs go. They held every figure, every report the same
   bytes, and went at the switch (e). It edits decisions.md's "Python for block
   code" and "Bench solver work is declared before checks run", their entries in
   decisions/blocks.md, decisions/netlists_and_simulation.md and
   decisions/specs.md, and AGENTS.md's row for benches and specs, which gains
   the format's guide.

   **Built: the types as programs of their own**
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   [measurement_types.md](../../measurement_types.md)). `MeasurementType`, a
   `typing.Protocol`, and `Search` for a type of several stages; the roles,
   `ledare.Net` and `ledare.Source` (`ledare/spec/measurements/roles.proto`),
   which the format's type checker knows by their full names; simulations that
   drive the fixture's sources otherwise (`Drive`), which the program applies to
   a copy of the fixture before it lowers it, so that every stage of the
   StrongARM's threshold and regeneration searches, and of the double tail's
   regeneration search, is its bench's one fixture with its inputs driven, its
   request to the byte; the protocol, `Requests` and `Responses`
   (`protocol.proto`), whose plan gives each simulation as today's
   `SessionRequest` and `PreparedSession`, whose fixture is the testbench as
   built, its package and its blocks' places, units and scales of the stress,
   each fixture once in a file, whose condition is every field of today's, and
   whose advance names its stage, which the program holds to the type's
   `max_stages`; `ledare_measurement`, which makes a type a program that serves
   every instance of its type in an action, its description at build time
   (`<name>_description`, a `LedareMeasurementInfo`, its messages, their files,
   its stages and its roles), and its purity test; conditions in a library of
   their own, `//ledare/spec:conditions`, so that the types' programs carry no
   spec.py; and the harness, which runs a program without the runner. The OTA's
   four types, each run as its program on requests made from OtaBench's
   fixtures, at three conditions and a Monte Carlo sample on each PDK
   (`blocks/ota/ota_measurement_types_test.py`), plan OtaBench's requests to the
   byte, but the loop's, and give its readers' figures to the bit: `offset` an
   AmplifierOffset, `supply_current` an OperatingPoint's current of VDD,
   `systematic_drift` an expression of two AmplifierOffsets or two
   OperatingPoints, at the condition and at the nominal one, `dc_gain` and
   `loop` OpenLoopResponses, the loop's `closed` (a LoopGain since the user's
   decision of 2026-11-19), and `transfer_curve` an AmplifierSwing, whose result
   is ota.proto's `TransferCurve`. The loop's request runs its AC analysis
   without the operating point before it, which no reader read, and its figures
   from that request are the bench's to the bit on both PDKs, so its port reruns
   its simulations once and moves no figure.

   **Built: the format of benches and specs**
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   [bench_format.md](../../bench_format.md)): the model's protos (format.proto,
   package `ledare.format`), the reader of a bench file, `<block>.bench`, and a
   spec file, `<spec>.spec`, into them through Ruff's parser, and the type
   checker, against the descriptors of the block's messages and the condition's,
   the types' descriptions (`MeasurementType::from_description`) and the ports
   of the block under test, in the crate `spec_format`, which recognizes a role
   by its message's full name (roles.rs). The OTA's bench and its two specs are
   written in it, beside the Python's, and `//blocks/ota:ota_format_test` reads
   and checks them against the four types' descriptions and refuses 33 wrong
   variants, each error at its place. Four things the plan didn't say: a spec's
   statistics, `sigma`, `mean` and the gradient sensitivities, are the format's,
   as they read a population rather than a value, and the evaluator types each
   as a name of its figure's unit; a spec reads a result's map by its key,
   `supply_current.currents["VDD"]`, a part of the name's path, as the evaluator
   reads no subscript; a computed value is in its operators' unit, and an
   expression states another of its dimension by `to(x, "m")`, a node that the
   quantity crate gained, as the low-offset OTA's limit per threshold gradient
   does; and the low-offset OTA's drift is two instances of AmplifierOffset, the
   second `at` the nominal condition, and an expression of them and
   `condition().supply_scale`, a figure of the framework's. What later ports add
   to the format, lists of expressions, type-owned stimuli, named sweep axes,
   are additions, and two changes are ruled out
   ([decisions/specs.md](../../internal/decisions/specs.md), "The format grows
   by additions, ..."). Since the user's decisions of 2026-11-19, before (d2),
   the format's words, keywords and names follow Stick's rule: a word stands
   before `(` alone, with its brackets, `p().bias_current`, `condition().vdd`,
   `bench().offset`, `pi()`, and any other bare name is the file's, a bench's
   fixtures bound at its top, `follower = fixture(...)`, so that no name is
   reserved; and its files have no comments, a note being its entry's
   `doc = "..."`, which the model keeps
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "The format's words, keywords and names follow Stick's rule, ..." and "A
   bench or spec file has no comments, ..."). The OTA's fixture `loop` became
   `in_use`, as its fixtures and measurements are one namespace; every output is
   the same bytes.

   **The runner, in five MRs** (the plan of 2026-11-19), each keeping every
   report, table and request the same bytes, with tests, and under about 3,000
   lines of new code where it can be. The runner is Rust, in
   `ledare/spec/runner` (the crate `spec_runner`, its binary and its rules,
   runner.bzl); what only Python builds of a check's block, a program of the
   framework's writes for it (`ledare/spec/dut`); and the Python OTA runs as it
   does until the last MR.

   - **(a) Planning** (built). A spec check's plan is calls on its types'
     programs
     ([decisions/specs.md](../../internal/decisions/specs.md#the-runner)):
     `spec_runner plan` reads the bench and the spec and checks them, as
     `//blocks/ota:ota_format_test` does; resolves each test's conditions as
     conditions.py does, the supply's cap among them; expands each population
     around an instance, Monte Carlo's samples and the gradients' sixteen cases,
     and applies an instance's own condition (`at`); evaluates each fixture's
     values and each instance's parameters there, typed again in the units of
     their names' values; builds each fixture's testbench as `Netlist.build`
     builds a drawn one, named by its content; and writes each type's calls, a
     `Requests` a type, each fixture once, which each type's program answers in
     an action of its own. A search whose `max_stages` is more than the block's
     schedule allocates is refused, as `plan_stage` refuses it. What it reads of
     the block, the block under test from its schematic or extracted from its
     layout, with its fingers' places, its units and its scale of the stress,
     its parameters and requirements in binary, the PDK's descriptor and the
     estimates that its samples deal, `ledare/spec/dut` writes, through
     runner.py's helpers. A testbench is held to what `Netlist.build`'s
     validation refuses of it, as a negative load.
     `//blocks/ota:ota_runner_plan_test` holds the plans of the OTA's twelve
     checks, of ota, ota_fast and ota_low_offset on both PDKs, before layout and
     after it, to the first round of the Python checks' pools: each call is the
     Python check's entry of its id, once, its simulations in their order, their
     requests to the byte and their sessions and stress as the Python's plans
     record them; the low-offset OTA's systematic drift is its offset's and its
     nominal offset's, which the bench of data measures apart; and the loop's
     request is the Python's without its operating point, that analysis's lines,
     its output and the outputs' numbers after it, every other byte the same
     (above). Of 125 calls a check of the OTA and ota_fast and 296 of
     ota_low_offset; and the comparison fails where the runner's plan drops a
     call, repeats one, swaps two samples or cases, or plans another loop. Two
     things the plan didn't say: a type's description moved to
     description.proto, as protocol.proto's crate, through which the runner
     writes the calls, can name no type of descriptor.proto; and the crates of
     the runner's protos have BTreeMaps
     (`buffa_rust_library(ordered_maps = True)`), as buffa's HashMaps encode a
     map in a random order, and an action's output is the same bytes in every
     run.
   - **(b) Simulation and extraction** (built). The runner's pool,
     `spec_runner_simulations`, beside the Python check's: each round,
     `spec_runner` writes each type's calls, the first round's plans and a
     search's advances after, each type answers in its action, and
     `spec_runner gather` gathers their simulations into the round's plan
     (`Preparation`) and requests as `plan_stage` writes them, through the
     planning tool, which copies a complete round; then the Python pools' merge
     (`LedareMerge`) and solver actions (`LedareSimulate`), through
     simulation.bzl's `merged_stage` and `solved`, which `_pool` calls too. It
     holds a search to its type's `max_stages`, from its description, apart from
     the pool's stages and the program's guard. After the last round, each
     call's extraction, from its last stage's results, after the runner holds
     what ngspice read back of each finger's stress to the estimate
     (`readback.rs`, readback.py's `checked` ported), by the coefficients that
     `dut` now writes too; a call whose results fail it, or can't be read, is
     refused with why, and every call's outcome is kept by its id
     (`extracted.binpb`). `//blocks/ota:ota_runner_results_test` holds the pools
     of the OTA's twelve checks to the Python checks': what every session of
     each call gives its type, its seed's plots and read-back, is the Python's
     of the same id to the byte, the loop's without its operating point's plot;
     and every extracted figure is the Python reader's of the same id to the
     bit, read through the Python check's own catalog, held to its plan's
     identity, the loop's too; 125 figures a check of the OTA and ota_fast, 296
     of ota_low_offset. The comparisons fail where a figure differs, a result is
     missing or two samples are swapped; the runner's own tests hold a search to
     its stages, as the OTA has none. What the plan didn't say: a solver
     action's key holds its pool's paths, so that no other pool's actions can
     share it. So while the Python check runs, the runner's pool takes its
     results of the sessions that both simulate, by their digests, and simulates
     the others alone, the loop's 15 of each check (`reused`); at the switch the
     runner's pool takes the Python pool's name and directories, so that its
     solver actions' keys are the Python's
     ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "The
     runner's pool is the Python pool's rounds, ...").
   - **(c) Expectations and the report** (built). `spec_runner report` evaluates
     each test's expectations at each condition through the expectation core's
     crates, natively: values and limits from the extracted results, the block's
     messages, the condition and the framework's figures (`layout().area`, from
     the cells, and `process().*`, which `dut` writes), Monte Carlo statistics
     with their confidence bounds and gradient sensitivities of a population, an
     estimate's arithmetic its crate's; records each measurement with its test,
     `test_<name>` as reports name them until the prefix is dropped ("Specs:
     data"), and its condition; and writes the SpecReport with `reports`'
     summaries and text writer, with what runner.py records beside the
     measurements: the supply's cap, the estimates chosen and the stress, what
     the netlists dealt and read back, and the determinism of the block's
     generator and its fingers' places, which `dut` checks through runner.py's
     helpers
     ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "The
     runner writes a spec check's report as runner.py writes a check of one
     shard, ..."). `//blocks/ota:ota_runner_report_test` holds the reports of
     the OTA's twelve checks to the Python checks' to the byte, both PDKs,
     before layout and after it, and they are; and its comparison fails, naming
     the record, where the low-offset OTA's report on sky130A after layout is
     written in process from one figure changed, one limit changed, one
     expectation dropped or two of the gradients' cases swapped. What the plan
     didn't say: the gradients that every spec assumes come from the module that
     the check names, `//blocks:process`, through `dut`, as the framework can't
     read blocks; `dut` reaches runner.py's helpers without changing them, which
     would rerun every Python check's planning and report actions; a case
     swapped with its opposite sign leaves the report as it is, as the worst
     over the direction doesn't see a part's sign; a figure that a type leaves
     unset records its expectation's error after the measurements before it,
     where a Python reader that raised failed the whole case; an error's words
     are the runner's, so that only a report without errors is the Python's to
     the byte; and a statistic's arithmetic tells a number from a quantity,
     which its unit can't, and states a statistic divided by a quantity in a
     unit, `to(..., "<unit>")`, as Python's `.stated(...)` does, which the
     checker asks for
     ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
     "An expression of a Monte Carlo statistic is the estimate's arithmetic,
     ...").
   - **(d) The hooks from data** (built). What reads a spec's DC states and
     activities beside its check, the symmetry, electromigration, voltage and
     hot-carrier checks, the others that read the electromigration check's pool
     and the children test, reads a spec of data's through a spec's class that
     Python makes of it (ledare/spec/data_spec.py), each hook's testbench built
     by the runner's Rust in process, through the extension `ledare.spec._hooks`
     on the runner's crate `spec_fixtures`, which builds its fixtures, and
     placed around the instance's block under test; a check's program imports it
     by the reference `ledare.spec.data_spec:<file>`, the runfile of the spec's
     file (`spec_data`), as it imports a Python spec's class, unchanged
     ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "The
     checks read a spec of data's DC states and activities through a spec's
     class that Python makes of it, ...", the plan's open question answered,
     with what it rejected: a program of the runner's that writes the hooks'
     testbenches). `//blocks/ota:ota_hooks_test` holds it side by side with the
     Python spec, on ota, ota_fast and ota_low_offset on both PDKs: the same
     hooks and reasons; each hook's testbench the Python's at the
     electromigration pool's 75 conditions and the nominal one; each check's
     first stage, the electromigration pool's, the activities' channels' and the
     symmetry calibration's, the same invocations and requests to the byte; and
     each check's report, read from the Python check's own pool, the Python's to
     the byte, the symmetry, electromigration, voltage and hot-carrier checks'
     and the six others' that read the pool, and the children test's verdict,
     the same. And its comparisons fail where a hook differs.
     `//ledare/spec:data_spec_test` holds a steered state, an activity and its
     times, and what is refused, on Ledare's own fixture. What the plan didn't
     say: a plan's identity names its spec's class, so that a pool's plan, merge
     and reading actions rerun once at the switch, and no solver action; and the
     checks' programs aren't wired now, as a change to them, or to their
     dependencies, would rerun every block's checks for no figure, so the switch
     gives the OTA's checks the spec's reference and file.
   - **(d2) The sweeps from data** (built). A block's sweep checks each variant
     in process: a Python spec's tests through runner.py's `run_spec`, and a
     spec of data's, `ledare.spec.data_spec:<file>`, through the runner's rounds
     in process, as runner.bzl's actions run them (ledare/spec/data_run.py):
     each step the function that a command of `spec_runner` calls, through the
     extension `ledare.spec._runner`, which no check's program imports; each
     type's calls through `program.respond`, which its program's `serve` calls,
     of the class that its module, which the spec of data's file now names, and
     its description give; each round's merged sessions through the run's shared
     sessions; on the block under test that the check's `dut` program writes,
     built in process (`dut.block_under_test`), without its cases of the block's
     code, which a sweep's Python spec doesn't run either. Its layout's checks
     read the spec of data's hooks through its class (d). The decision, in
     process rather than through the runner's programs, with what it rejected,
     is [decisions/specs.md](../../internal/decisions/specs.md#the-runner)'s "A
     sweep runs a spec of data's tests through the runner's crate in process,
     ...". `//blocks/ota:ota_sweep_data_test` holds a sweep of the OTA's spec of
     data to the sweep of its Python spec, of ota on both PDKs, one variant
     drawing a wider tail, and of ota_low_offset on sky130A, each through
     layout, DRC, LVS and extraction: every variant's record the same bytes, its
     spec's reports before and after layout, its layout's checks and their
     columns, in 4.5 minutes, the spec of data's simulating only the loop's
     sessions, which the Python's don't share; and a spec of data of another
     limit records another report. `//ledare/spec:data_run_test` holds a type
     made of its module, or refused where the module lacks its class or its
     description is stale, and an unknown test refused. What the plan didn't
     say: a sweep's report after layout was named after its records, so that it
     said what a schematic rests on, without Ledare's estimate of a finger's
     stress, where its check says what its extracted netlist rests on; a sweep
     now names a report before its records, as a check does, which the
     comparison found, and which moves every block's sweep's `resting` after
     layout to what its check records. `//blocks/ota:ota_data_sweep` and
     `ota_low_offset_data_sweep` run a sweep of the spec of data until (e). On
     review: a variant's block under test carries of its layout only what its
     tests read, its area and its fingers' places and units, so that a
     `schematic_only` sweep of tests that read none, as `test_operating_point`
     alone, needs no layout that draws, as the Python's doesn't
     (`ota_sweep_data_test` holds a variant whose layout can't draw); and a type
     holds no state between calls, which a sweep holds by a fresh instance for
     each round's calls, as a program answers a file with one ("A measurement
     type holds no state between calls, ...").
   - **(d3) The format's canonical text** (built; the user's decision of
     2026-11-19), a printer from the model, as Stick has, before any further
     block is ported, after the format's names and docs and beside (d2)
     ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
     "There is one canonical text of a bench or a spec, ...";
     [bench_format.md, Formatting](../../bench_format.md#formatting)).
     - It mirrors Stick's front end
       ([stick_format.md, Formatting](../../stick_format.md#formatting);
       [decisions/routing.md](../../internal/decisions/routing.md), "There is
       one canonical text, which `print` writes; ..."): `print_bench` and
       `print_spec` write the canonical text; `format(text, file)` reads a
       file's shape alone, as the reader does, and prints it; `spec_fmt` formats
       `*.bench` and `*.spec` in `//:format` and `//:format.check`, and Ruff's
       formatter leaves them to it; and two properties are tested,
       `print(read(t)) == t` for every canonical text, and `read(print(m))`
       equal to `m` but for places and for each expression's text, which the
       printer canonicalizes (`q("1 V")+q("2 V")` gains spaces): their
       expressions' trees are equal. They hold on every fixture of the format's
       tests that reads, on Ledare's own bench and spec, and on 200 benches and
       200 specs made at random, which set every field of every message of the
       model, as its descriptors list them, in about a second.
     - Stick's layout: lines of 100 characters; a call, list or dict that fits
       stays on one line, and otherwise breaks one element to a line with a
       trailing comma; `fixture`, `bench`, `spec` and `test` always break, and
       the dicts of elements, measurements, DC states, activities and tests;
       keywords in their signature's order, `doc` last; parentheses only where
       precedence needs them; strings written as JSON writes them, on one line,
       but long prose (below); a bench's fixtures first, each followed by a
       blank line, then `bench(...)`.
     - Where it differs from Stick: an expression, held as text, prints from its
       parsed tree, so that its evaluation order, and so its doubles, are kept,
       and breaks before its outermost operators without parentheses; a dict
       keeps the model's order, not sorted, as the elements' order is the
       netlist's and the tests' the report's; and a drawing prints verbatim, as
       a raw triple-quoted string.
     - What the plan didn't say: a test's `expect` stays on one line where it
       fits, so that the OTA's specs were canonical as written, and every place
       that their tests pin stays; the OTA's bench and Ledare's own changed only
       in their drawings, which became raw, every request and report the same,
       but the spec of data's file, which holds the bench's text. The check that
       each file is canonical is its block's format test
       (`//blocks/ota:ota_format_test`), not the runner's or `spec_data`'s rule,
       as a file's layout would fail every action that reads it, whose outputs
       don't depend on it; Stick's diagrams are held canonical by
       `//:format.check` alone. The checker refuses a model's drawing that no
       raw triple-quoted string holds, which no file can write.
     - What review found, and the MR fixed before it merged: the reader's guards
       hold the canonical text too (brackets counted as tokens; an expression's
       charge of operators measured on its canonical text among the brackets
       that the printer writes around it, as parentheses that the printer leaves
       out closed their operators' charge; an expression's 1000 bytes and a
       file's 256 KiB measured on the canonical text; and an activity's one
       steered port a string, so that the printer adds no bracket); the reader
       refuses what the printer can't write, `to`'s unit written as strings side
       by side among it, so that no expression prints as written; Python's own
       words are no names, as written or as NFKC normalizes them; and `format`
       reads its output back before giving it. The generator of models reaches
       the limits and names that no file can write, and every text that it
       makes, its expressions as written, formats as a text that reads and
       formats as itself, or doesn't read.
     - Long prose (decided, and built for benches and specs, by the user's
       decision of 2026-11-19): a `doc`, wherever it stands, and a reason,
       `no_dc_state`, `no_activity` and `no_steering`, that doesn't fit on its
       line or holds a paragraph break, is a `"""` block wrapped at its words to
       100 columns, where reading the block back gives the string exactly, and
       else stays one `"..."` string however long; the formatter never changes a
       string's value, nor refuses one
       ([bench_format.md, Prose](../../bench_format.md#prose);
       [decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
       "A long prose string is printed as a `"""` block, ..."). The 35 prose
       strings of the OTA's files and Ledare's fixtures are all wrap-safe, 23 of
       them blocks now, and every report, plan, request and table is the same
       bytes. Stick's `why` does too
       ([decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams)),
       so that the formats agree.
   - **(e) The switch** (built). The data files are the OTA's: `ledare_block`
     takes them as the block's spec, `spec_of_data(...)`, the bench, the spec,
     the types, the descriptors, the parameters' and requirements' messages by
     name and the gradients' module, and bundles them in `name_data_spec`, whose
     reference, `ledare.spec.data_spec:<its runfile>` (d), is the block's spec,
     which its code carries with `//ledare/spec:data_spec` and the gradients'
     module, so that every program that reads the spec imports it: the
     requirements' tool, the checks that read its hooks and the sweep; and the
     types' libraries stand apart, `name_measurement_types`, which the sweep
     alone carries
     ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "A
     block whose spec is data names its files in `ledare_block`'s `spec`, ...").
     Its spec checks are the Python's rules under the Python's names,
     `spec_simulations` and `spec_report`, which run the runner's actions where
     the block's LedareBlockInfo holds a spec of data, as a variant's macro
     can't know its block's spec when BUILD files load; so the runner's pool's
     solver actions have the Python pool's keys, and the switch reran 180 of
     them, the loop's 15 of each of the twelve checks, which (b)'s pools beside
     the Python's simulated themselves, and no other. The Python bench and specs
     went, with every reference to them; the reports of the OTA's twelve spec
     checks and of the checks that read their hooks, and its tables, are the
     same bytes, and so is the report of a sweep of two variants. It edits
     decisions.md's "Python for block code" and "Bench solver work is declared
     before checks run", their entries in decisions/blocks.md,
     decisions/netlists_and_simulation.md and decisions/specs.md, and
     AGENTS.md's row for benches and specs, which gains docs/bench_format.md;
     and step 5 is done. The children test reads the schematic and the DC
     state's testbench alone, where it read 126 benches (342 of the low-offset
     OTA), as a fixture of data places no block but the one under test. A check
     of several shards deals its cases among them as runner.py's `shard` does,
     by their sorted names, the Determinism and Places cases among them
     (`spec_runner report --shard-index --shard-count`), and its report is its
     shards' merged in their indices' order through the merge that exists
     (`reading.merge`, the crate `reading`'s), as the shards' order decides the
     errors' order, the summaries' and which of the worst cases that tie is
     kept; `//ledare/spec/runner:runner_test` holds two and three shards,
     merged, against the whole check, and the OTA has one shard a check. The
     tests that compared the runner with the Python went with it, as no Python
     is left to compare with, and their claim is shown once, in this MR, against
     main's outputs: `ota_runner_plan_test`, `ota_runner_results_test`,
     `ota_runner_report_test`, `ota_hooks_test` and
     `ota_measurement_types_test`. From then on, the OTA's checks hold it to its
     requirements, not to exact figures, as every block's do, and each type's
     own tests hold its arithmetic: the library's on Ledare's fixtures
     (`//ledare/spec/measurements:library_test`), and AmplifierSwing's on a
     transfer curve whose swing is known exactly
     (`//blocks/ota:amplifier_swing_test`, which this MR adds); no golden holds
     the runner's plans or requests, as none holds a block's, which every change
     of the netlister would move. `ota_gradient_test` runs the spec of data's
     `test_gradient` in process, as a sweep does; and `ota_sweep_data_test`
     keeps what holds without the Python, what the tests read of the layout, a
     schematic-only sweep of a variant whose layout can't be drawn, and a spec
     of another limit. What the plan didn't say: a spec of data's class imports
     its messages from their protos' generated modules, which its descriptors
     name, as the requirements' tool imports the spec alone; the runner's
     `fresh`, which only the pools beside the Python's used, went; and the OTA's
     bench and low-offset spec changed only in three `doc`s that named the
     Python, every request the same. Neither (d2) nor (e) holds an activity to a
     Python spec's: the OTA declares none, so its activities' channels are the
     same vacuously, and only Ledare's own fixture holds an activity's testbench
     and times (`//ledare/spec:data_spec_test`); and an activity that drives its
     block, as a logic block's clock or a comparator's inputs do, needs the
     format and the testbench's builder to grow, a source's waveform and a
     transient's options, which the port of the first such block adds
     ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
     "The format grows by additions, ..."), with its own side-by-side test.

6. **The blocks, one by one** (done), a library type extracted when its second
   user comes, and the searches of several stages ported as custom types. A
   suggested order: the voltage divider, the current mirror, the RC low-pass,
   the power switch; the folded cascode and the Miller OTA; the inverter and the
   buffer; the preamplifiers; the comparators; the current DAC and the mirror
   bank; the CDAC and the buck stage. Each port's bench tests
   (`*_bench_test.py`) become its types' tests in the library, and its
   `characterize.py` reads instances. Done when no block has a bench or a spec
   in Python, and each port kept its reports' figures, or named each that it
   moved. What the format lacks for a block is built at the port of the first
   block that needs it, none before (the user's decisions of 2026-11-19, 11 to
   13):

   - `every` and `each`, of a figure over its cases or a repeated message's
     elements, which the comparators' cycles and the current DAC's transitions
     need; over a slice written as Python writes one, `cycles.cycles[1:]`, not a
     `start` keyword;
   - a field read across a repeated message, `cycles.cycles.decision_time`, each
     cycle's decision time, which that port states: what it yields, how a slice
     and `every`'s positions combine with it, and what it refuses;
   - activities that drive their block, time-varying sources, a pulse, built at
     the power switch's port (below), and PWL, and a transient's options, a
     type's parameters as EnergyPerCycle's are, which a logic block's clock and
     a comparator's inputs need;
   - a block's own axes of conditions, as the StrongARM's
     `sweep("common_mode", ...)`, built at the current mirror's port (below),
     and tables of cases chosen by the condition, as the current DAC's.

   Before the ports (built): a spec of data reaches only the actions that read
   it, where (e) gave it to the block's code, which every program of the block
   carries, so that an edit of a `doc` in the OTA's bench reran its six layouts
   and its 66 sign-off reports. The runner's actions read its files, the sweep
   its whole file, and every other program that imports its class its hooks,
   `name_hooks_spec`, which an action writes of the whole file without tests,
   measurements, docs or types; each is an input of what reads it alone, and so
   are the libraries that import it as a spec's class, which the block's code no
   longer carries. An edit of a test or a `doc` now reruns the runner's actions
   and the tests that read the files, and no layout, sign-off report or solver
   action; an edit of what a hook reads reruns the checks that read it; and an
   edit of the format's crate no layout or matching report
   ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "A spec
   of data reaches only the actions that read it, ...").

   Ported: the voltage divider, its bench and spec as data, compared check by
   check with its Python's before the switch, all 16 checks, its four targets on
   both PDKs before layout and after it, every record the Python's, none moved;
   what the format lacked for it built at the port, a limit's guideline
   (`holds`), the PDK's descriptor (`pdk()`), exact lengths as quantities and a
   statistic of an expression of its population's figures; and two of the user's
   decisions of 2026-11-19 that its typing exposed, a ratio of voltages in
   `V/V`, never `1`, which moved its ratio's and its spread's units, every value
   the same, and a sheet resistance per square, `ohm/sq`, of a square, `sq`, the
   ratio of two lengths
   ([decisions/specs.md](../../internal/decisions/specs.md#quantities-and-units)).

   Ported: the current mirror, its bench and spec as data, compared check by
   check with its Python's before the switch, all 24 checks, the mirror and its
   five variants on both PDKs before layout and after it, every record the
   Python's, none moved; an OperatingPoint at each input that a test measures
   at, an instance each, of which the spec takes the ratio of currents, in
   `A/A`, as the Python's was, and its spread over its target, `(A/A)/(A/A)`,
   stated in `1`, as the Python's `.stated("1")`; and what the format lacked for
   it built at the port, an axis of the block's own, its input current,
   `sweep("iin", q("5e-6 A"), q("20e-6 A"))`, read as `condition()["iin"]` by
   the bench's instance that its ratio's test measures (above). At the switch
   its reports and tables were the same bytes, and no solver action reran.

   An axis of the block's own, built at the current mirror's port, is
   `sweep("iin", q("5e-6 A"), q("20e-6 A"))` in a product of conditions, as
   conditions.py's `sweep`, which every expression reads as
   `condition()["iin"]`, a quantity in its sweep's unit; a bench reads it in the
   instance that measures at it,
   `testbench(mirror, input_current = condition()["iin"])`, which a test that
   measures it must sweep, and no DC state or activity reads one, which the
   checker holds
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "An axis of the block's own is ..."). Of the four other blocks that sweep, it
   serves as built: the StrongARM's and the double tail's `common_mode`,
   fractions of the supply, `sweep("common_mode", q("0.3 1"), ...)`, with
   corners and temperatures or alone, read where their fixtures take their
   inputs' level, `condition()["common_mode"] * condition().vdd`, in V; and the
   mirror bank's `step_direction`,
   `sweep("step_direction", q("-1 1"), q("1 1"))`, alone, in its step's levels,
   `level - condition()["step_direction"] * q("0.5 V")`. What it leaves to their
   ports: the current DAC's `output_case` and `transition`, each an index in `1`
   into a table of cases, `_OUTPUT_CASES[int(...)]`, which needs the tables of
   cases above, a value selected by an axis's, and an axis's value read as a
   whole number, where `condition()["output_case"]` is a quantity; and an axis
   in `1` read as a number, should a statistic be scaled by one, as the
   estimate's arithmetic scales by numbers alone, which no spec does.

   Ported: the RC low-pass, its bench and spec as data, compared check by check
   with its Python's before the switch, all 4 checks, on both PDKs before layout
   and after it, every record the Python's, none moved; a LowPassResponse of the
   unloaded filter from a hundredth of its target cutoff to a hundred times it,
   whose gain at the start, in V/V, its spec holds within 0.05 dB of 0 dB, which
   `expect` records in dB, as its Python bench computed it, to the bit, and
   whose bandwidth is its cutoff; and InputCapacitance, its own type. Its Python
   bench read the passband gain of an AC analysis of its own, a decade from the
   same start, which the pool merged into each condition's session; the port's
   first MR read it of the cutoff's analysis in the Python first, every report
   the same bytes, so that both planned the same requests, and at the switch its
   reports and tables were the same bytes, and no solver action reran. The
   format lacked nothing for it.

   LowPassResponse, built at the RC low-pass's port: of a fixture that drives a
   low-pass circuit from one AC source, its roles `output` and `source` and its
   analysis, `start`, `stop` and `per_decade`, as OpenLoopResponse's are, whose
   analysis and response it shares (gain.py); its result `gain`, the response's
   magnitude at `start`, in V/V, and `bandwidth`, where the magnitude has fallen
   3 dB from there, interpolated in dB against the frequency's logarithm, unset
   where it doesn't fall so far within the analysis. A spec that holds the gain
   in dB states its limit in dB, which `expect` converts the gain into
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "A library type gives a figure in one unit, ..."). What it leaves to the
   preamplifiers' port is their differential response, v(outp) − v(outn), per
   volt of the inputs' difference, which two sources drive, 0.5 V each and 180°
   apart, so 1 V between them. That port added a type of its own for a fixture
   driven and read differentially, DifferentialLowPassResponse (below): its
   roles a pair of outputs and a pair of sources, each required, its response
   the outputs' difference per volt of the full differential excitation, the
   difference of the two sources' AC phasors, and its result
   LowPassResponseResult, whose figures one function that both types call
   extracts from a response, moved out of LowPassResponse's `extract`, as
   LoopGain shares OpenLoopResponse's result and figures through gain.py
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "A measurement type measures one thing of one kind of fixture; ..."). So the
   RC low-pass's files stayed as they were, and every role stays bound. *Not
   chosen:* a second output and a second source on LowPassResponse, roles that a
   single-ended instance leaves unbound (a format addition, as every singular
   role is bound today, "A type's roles are ...", for one type that would
   compute two responses by which of its roles are bound, a flag by another
   name, which "A measurement type measures one thing ..." rejects).

   Ported: the power switch, its bench and spec as data, compared check by check
   with its Python's before the switch, all 4 checks, the switch on both PDKs
   before layout and after it, 201 records each, every record the Python's, none
   moved; an OperatingPoint of the switch on, of which the spec takes the drop
   below the supply, `condition().vdd - on.voltages["vvdd"]`, held by its budget
   with `holds = "SUPPLY_WIRING"`, and one of the switch off, of which it reads
   the off current, the negative of the current that the source holding the
   domain at ground drives into the circuit; and EnergyPerCycle, a library type
   (below). Its fractions of the supply and of the load current stay numbers in
   `1`, which the spec multiplies into its budgets in V and A, as `(V/V)*V` is
   no `V`
   ([decisions/specs.md](../../internal/decisions/specs.md#quantities-and-units),
   "A ratio of two quantities of one dimension is stated in that ratio's unit,
   ..."). What the format lacked for it was built at the port, a source's
   waveform in a transient (below). At the switch its reports and tables were
   the same bytes, and no solver action reran.

   A source's waveform, built at the power switch's port, is its fixture's,
   `vsource(q("0 V"), transient = pulse(q("0 V"), condition().vdd, delay = ..., rise = ..., fall = ..., width = ..., period = ...))`,
   as parts.py's `pulse`, each time in s and written, each figure as the Python
   computes it, so that its testbench is the Python's to the byte
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A source's waveform in a transient that its bench fixes is its fixture's,
   ..."). It serves as built the inverter's and the buffer's cycles, a pulse
   into their input, and their activities', `delay = period / 4`, of the period
   that their use's rate gives, the buck stage's gates, two pulses apart, which
   its bench's formulas time from its requirements, and the comparators' clocks.
   What it leaves to their ports: a piecewise linear waveform,
   `transient = pwl(...)`, which the folded cascode's and the Miller OTA's
   settling steps drive their step with in their fixtures (`step_testbench`;
   their slewing activities' stepping is pulses) and the comparators'
   activities' inputs, and which needs a list of pairs of expressions, of which
   the format has no form yet, and validate.py's check of its times; and a
   fixture that drives its input through copies of its block's first stage, as
   the logic blocks' activities do, `driver(...)`, built at the inverter's port
   (below). EnergyPerCycle, the energy that a window of a transient takes from a
   supply, its source's charge into the circuit times the supply's voltage,
   plans the transient that its parameters state, its window within it
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "EnergyPerCycle is the energy that a window of a fixture's transient takes
   from a supply, ..."). It serves the inverter and the buffer as built, of
   their supply, `source = "VDD"`, over their cycle, `start = q("0 s")` and
   `end` its stop, at the condition's supply, beside a PropagationDelay of the
   same fixture and transient; the comparators' cycles and the buck stage's
   period carry energies of their own types'.

   Ported: the folded cascode, its bench and spec as data, compared check by
   check with its Python's before the switch, both checks, on gf180mcuD before
   layout and after it, 455 records each, every record the Python's, none moved.
   On its follower, which holds its output at a level: an AmplifierOffset, an
   OperatingPoint of its supply and an OpenLoopResponse where it idles, and an
   OpenLoopResponse at each end of its range, where the Python bench's
   `open_loop` read all of them of one simulation's operating point and AC
   analysis, which the port's first MR planned apart in the Python first, the
   operating point and the AC analysis where it idles each a simulation of its
   own and the gain alone at the range's ends, so that both planned the same
   requests; no figure moved, and its check's report after layout counted 45
   sessions more that simulate its extracted fingers' stress, 248 where it had
   counted 203. And SwitchedCapacitorStep, a library type (below). Its Python
   spec's inputs' level, which it took of a table by the PDK's name, is its
   requirement on each PDK since the port, `input_level_per_supply`, as a bench
   reads no PDK
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A spec reads the descriptor of the PDK that its check is on ..."); its
   feedback factor, a ratio of capacitances in `F/F`, is a number over
   `q("1 F/F")`, which its least DC gain, `to(q("1 V/V") * ..., "dB")`, and its
   least unity-gain frequency scale; and what the format lacked for it was built
   at the port, an activity's most step, `max_step`, which its slewing
   activity's transient states, and the comparison of a block that lists a
   shortfall after layout, through its `name_library`. At the switch its reports
   and tables were the same bytes, and no solver action reran.

   SwitchedCapacitorStep, built at the folded cascode's port: of a
   switched-capacitor stage in its amplifying phase, its roles the plate's
   source, which it drives, and the output; its parameters the plate's swing,
   which the bench computes as the Python spec did, the settling time and the
   tolerance; a phase of two settling times, edges of a hundredth of one and
   time steps of a thousandth its constants; its result each step's settling and
   slew rate, the levels, and the times and the output for looking at. The step
   is the type's drive, not the fixture's waveform, as its size and times are
   its parameters' and its reading reads at them
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "SwitchedCapacitorStep is a switched-capacitor stage's step up and down:
   ..."); so the format gained no piecewise linear waveform at this port. What
   it leaves to the Miller OTA's port: no field, as its slew rates are the
   type's already; its `each` of the gain and the phase margin at its range's
   ends, `each({end: loop.dc_gain for end, loop in ends.items()})`; its slew
   rate's limit, the full scale over its share of the settling time; and its
   inputs' level on sky130A, 0.1 of the supply, its requirement there.

   Ported: the preamplifiers, together, as the resistor-load preamplifier's
   Python bench subclassed the preamplifier's: their benches and specs as data,
   compared check by check with their Pythons' before the switch, all 4 checks,
   the preamplifier on gf180mcuD and the resistor-load preamplifier on sky130A,
   before layout and after it, every record the Python's, none listed as moved.
   One fixture, the Python bench's testbench, its inputs held `held` apart about
   half the supply, each driving 0.5 V of AC, the negative input's 180° from the
   positive's, serves an OperatingPoint of the outputs and the supply's current,
   a DifferentialLowPassResponse, a SweptOffset, which the Monte Carlo and
   gradients' tests read too, and an InputRecovery; the resistor-load
   preamplifier's bounds its bias nodes, `ibias` and the replica's probes
   `DUT.tail` and `DUT.ref`, through an OperatingPoint of them and the
   recovery's least and greatest of each. The Python's choice first: its
   `measure` read the operating point, the AC response and the offset's sweep of
   one simulation, where each type plans its own, so its Python measured each in
   a simulation of its own first, which moved the preamplifier's `gain`,
   `bandwidth`, `output_common_mode`, `supply_current` and
   `supply_current_budget` on gf180mcuD in their last digits, by at most 5e-15
   of each before layout and 1.6e-11 after, as the solver starts each from
   another point; every other figure, all of the resistor-load preamplifier's,
   and the four tables stayed main's. At the switch their reports and tables
   were the same bytes, and no solver action reran.

   Built at the preamplifiers' port: DifferentialLowPassResponse (above);
   SweptOffset, the input difference at which a differential pair of outputs are
   equal, a DC sweep of one input's source `span` either way of its level in
   steps of `step`, unset where they don't cross within it; and InputRecovery,
   how far the outputs differ in a small input's direction half a clock period
   after a large one of the other sign, and the least and greatest voltage of
   each net and probe that it bounds, whose sequence of inputs, which its
   parameters choose, is the type's, which drives the fixture's two sources
   itself
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A source's waveform in a transient that its bench fixes is its fixture's,
   ..."). And what the format lacked for them, each recorded in
   [decisions/specs.md](../../internal/decisions/specs.md): a role of a net
   inside the block under test by its path, `ledare.Probe`, which OperatingPoint
   and InputRecovery read and which the comparators' internal probes will; a
   source's AC phase, `ac_phase = q("180 deg")`, beside its magnitude, as
   parts.py's `ac_phase_degrees`; an expectation of every key of a measure's
   map, `each(recovery.least)`, labelled by its key,
   `label = "{}_recovery_min"`; and the layout's width, `layout().width`, beside
   its area.

   Ported: the Miller OTA, its bench and spec as data, compared check by check
   with its Python's before the switch, on both PDKs before layout and after it,
   633 records each, every record the Python's, none moved. Its bench is the
   folded cascode's but for its bias, a sink that draws the bias current out of
   `ibias`, and its stage's step, a SwitchedCapacitorStep whose slew rates its
   spec holds too, to at least the full scale over their share of the settling
   time, `to(full_scale / (slewing_fraction * r().max_settling_time), "V/s")`.
   As at the folded cascode's port, the Python bench was changed first, so that
   both planned the same requests: its `open_loop` reads the operating point and
   the AC analysis where the amplifier idles of two simulations, and its gain at
   the range's ends, `response`, the AC analysis alone; no figure moved, and
   gf180mcuD's report after layout counted 45 sessions more that simulate its
   extracted fingers' stress, 232 where it had counted 187. Its inputs' level is
   its requirement on each PDK, `input_level_per_supply`, 0.1 of the supply on
   sky130A and 0.3 on gf180mcuD. And what the format lacked for it, built at the
   port: an expectation of a dict written in the file, its gain and its phase
   margin at its range's ends,
   `each({"low": low.dc_gain, "high": high.dc_gain})`, in its written order, low
   then high, as its Python spec's dict held them, where a result's map reads
   sorted
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "An expectation's value of several figures that the report names apart is
   `each(...)`, ..."). At the switch its reports and tables were the same bytes,
   and no solver action reran; the switched-capacitor stage's stepping in Python
   (blocks/switched_capacitor.py), which no bench builds since, went with it.

   Ported: the inverter, its bench and spec as data, compared check by check
   with its Python's before the switch, all 8 checks, the inverter's and its
   variant inverter_x3's, of the buffer's package, on both PDKs before layout
   and after it, every record the Python's, none moved, each check's requests
   the Python check's. Its transfer curve is a LogicTransfer, its delays and its
   cycle's energy a PropagationDelay and an EnergyPerCycle on one fixture of one
   transient, which plan one request, as its Python bench's delay and energy
   read one simulation; its spec holds the mean of the two delays,
   `(delay.rising + delay.falling) / 2`, its Python's one figure, and its energy
   above the load's C V², `to(r().load * condition().vdd ** 2, "J")`. Its
   activity drives its input from copies of itself, `driver(dut())`. The
   Python's choice first: the driver's source net, `in_source`, which a drawing
   can't label, became `insource`, which reran the inverter's and the buffer's
   activities' simulations and moved no figure, every report of both main's. At
   the switch its reports and tables were the same bytes, and no solver action
   reran.

   Built at the inverter's port: LogicTransfer, a logic gate's DC sweep from
   ground to `supply` in `points` steps, its levels at the sweep's ends, its
   threshold where its output crosses `level` or, without one, its input, and
   its steepest slope, each in its output's direction, `inverting` or not, whose
   swept source is its input's role, as the sweep's value is the input's
   voltage; and PropagationDelay, a logic gate's delays from each edge of its
   input to the output's edge that it drives, timed at `level`, of the transient
   that its parameters state, as EnergyPerCycle states its own
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "LogicTransfer is a logic gate's transfer curve: ..." and "PropagationDelay
   is a logic gate's delays: ..."). And what the format lacked for them: a logic
   block's driver, `driver(dut())`, an element of a fixture, a chain of four
   copies of the block, which the runner builds as `Netlist.build` builds
   blocks/drivers.py's, the user's choice over a bench's own module and several
   `dut()`s
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A logic block's driver is an element of its fixture, ..."). What it leaves
   to the buffer's port: the buffer's driver chains its first stage, its child
   `X1`, `driver(dut("X1"))`, and its delays are each held, as PropagationDelay
   gives them.

   Ported: the buffer, its bench and spec as data, compared check by check with
   its Python's before the switch, all 4 checks, on both PDKs before layout and
   after it, every record the Python's, none moved, each check's requests the
   Python check's. Its bench is the inverter's but for its transfer curve, a
   LogicTransfer of 400 points, not inverting, its threshold where its output
   crosses half the supply, and its driver, which chains its first stage, the
   inverter that its input drives, `driver(dut("X1"))`; its spec holds each
   delay. At the switch its reports were the same bytes and no solver action
   reran; its sky130A sign-off table moved in one reason's words alone, the
   logic blocks' stimulus's (blocks/voltages.bzl), which named
   blocks/drivers.py, gone with the buffer's Python bench, the last that
   imported it, and now names a bench's `driver(...)`. Built at its port: a
   driver's gate a child of the block under test, `dut("X1")`, which only a
   driver's gate names, which the checker holds to a child that the block places
   and to a logic gate's interface, where its schema carries the block's
   children, as the runner's does but of an extracted block, whose SPICE text
   names none
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A logic block's driver is an element of its fixture, ...").

   Ported: the buck stage, its bench and spec as data, compared check by check
   with its Python's before the switch, all 4 checks, on both PDKs before layout
   and after it, every record the Python's, none moved, each check's requests
   the Python check's. Its drops are an OperatingPoint of lx with each switch
   on, its gates both at 0 V or both at the supply, each drop an expression of
   it, `condition().vdd - high.voltages["lx"]` and `-low.voltages["lx"]`, whose
   budgets hold a supply's wiring, `holds = "SUPPLY_WIRING"`; its gates are
   pulses, which its bench's formulas time from its requirements as its Python's
   `timing` timed them; and its switching is its own type, ConverterPeriod
   (blocks/buck_stage/measurements/converter_period.py), the transient of
   `periods` periods of the converter around the stage and its last, read as its
   Python bench read it, the same operations in their order. Its activity is the
   converter switching, 12 periods at steps of an edge. The format lacked
   nothing for it. Its Python's `timing` refused a duty cycle and a dead time
   that leave the low side's gate no more than an edge, whose pulse's width,
   `low - edge`, the runner refuses as it isn't more than 0, where it builds the
   fixture, as it refuses every pulse's times that ngspice would replace, built
   for this port
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A source's waveform in a transient that its bench fixes is its fixture's,
   ..."). At the switch its reports and tables were the same bytes, and no
   solver action reran; the messages that only its Python read, `Converter` and
   `Switching`, went with it, and the docs' examples of a Python bench and spec,
   which were its, are the double tail's and the CDAC's.

   Ported: the current DAC, its bench and spec as data, compared check by check
   with its Python's before the switch, on both PDKs before layout and after it,
   9,400 records each, every record the Python's, none moved, its requests the
   Python's, each merged session alike. Its instances are of its own types,
   CodeTransfer, its code transfer, and CodeTransition, its update into its
   receiver, each driving its controls by code (Custom types, above); a
   CurrentSettling of its update and the mirror bank's output step is two custom
   types, as its port decided
   ([decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "CurrentSettling is no library type: ..."). The Python changed first, so that
   both plan the same requests: its testbenches' nets named in letters and
   digits, as a drawing names them, its drivers' `drive<control>` and its
   receiver's `<output>rx`, which reran its solver actions and moved no figure;
   and its sixth output case, the receiver's resistance, a test of its own,
   `transfer_into_receiver`, keeping its `output_case = 5` axis, as its
   testbench has the receiver's resistors where the clamps' has none and a table
   chooses values, not fixtures: the case's 45 conditions' records are
   `transfer_into_receiver`'s where they were `transfer`'s, every figure the
   same; the qualification table's `transfer` rows count 225 conditions where
   they counted 270, and five of them, `dnl_1_2`, `dnl_2_3`, `dnl_4_5`, `inl_2`
   and `inl_4`, whose worst was case 5's, now the new test's 32 rows, are at
   another condition's; the sign-off table counts 108 expectations where it
   counted 76; and both name the new test among those whose supply sky130A caps.
   What the format lacked for it, built at the port: a path across a collection,
   `each(curve.linearity)`, `every(curve.current_budget)`,
   `each(3 * sigma(curves.linearity))`, with indexes and slices, and `every`;
   tables of cases chosen by an axis of the block's own,
   `{0: lowest, 1: middle, ...}[condition()["output_case"]]`; and a list for a
   repeated quantity, `samples = [r().max_settling_time]`
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs)).
   At the switch its reports and tables were the same bytes, and no solver
   action reran. Its bench's tests and its characterization of a sweep's
   variants, which simulated the Python bench's testbenches, run the bench's
   instances as its spec's tests call them, at one condition, each alone through
   its type, as the spec measures it or with a finer step, another integration,
   skewed edges or other samples
   ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "A
   block's test or script that measures beyond its spec runs its bench's
   instances as its spec's tests call them, ...").

   Built before the comparators' ports: the library's ComparatorCycles,
   ComparatorOffset and RegenerationOffset, the library's first search, and the
   StrongARM's own DecisionThreshold, which share the comparators' fixture, its
   stimulus and its readings (ledare/spec/measurements/comparator.py). Every
   simulation that they plan of the benches' fixtures is the benches' request to
   the byte on both PDKs, the double tail's offsets' too since its port dropped
   from its Python the probes that they saved without reading them; and their
   figures from the benches' own simulations are the double tail's to the bit
   and the StrongARM's within its rounding (the user's decision of 2026-11-20;
   [decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "The comparators' types read one kind of fixture, ..."). The benches' tests
   of their searches are the types' now, on the blocks' fixtures, under
   gradients and with a source at an input's gate. What their ports need of the
   format the current DAC's port built: paths across collections, `every`,
   tables of cases and lists of quantities, as the cycles' differences are; and
   the StrongARM's port builds a piecewise linear waveform,
   `transient = pwl(...)`, its activities' inputs' (the user's decision of
   2026-11-20).

   Ported: the CDAC, its bench and spec as data, compared check by check with
   its Python's before the switch, on both PDKs before layout and after it,
   every record the Python's, none moved, its requests the Python's, each merged
   session alike, one nominal and seven of Monte Carlo samples. Its instance is
   of its own type, CapacitorWeights, the bits' weights by reciprocity from one
   AC point of a fixture that drives the top plate and holds each bottom plate,
   and the DNL, INL and gain that they make (Custom types, above), its DNL by
   the code, code 0's 0, so that `every(weights.dnl_magnitude[1:])` and
   `every(3 * sigma(weights.dnl[1:]))` read every step by the code that it
   reaches, as its Python's `every(..., start=1)` named them; the Python's
   `each` of a dict of two `every`s is two expectations, which the report
   records alike. What it lacked, built at the port: a bracketed pin's label
   with digits after its first letter, `DUT([top] [b0] ... [bd] [vss])`, as a
   net's name takes them
   ([decisions/schematics.md](../../internal/decisions/schematics.md#circuits-and-drawings),
   "A bracketed pin's label is a lower-case letter, then lower-case letters and
   digits, ..."). At the switch its reports and tables were the same bytes, and
   no solver action reran; the docs' examples of a Python bench's fixture,
   preparation, reader and call builder, which were its, are the double tail's.

   Ported: the StrongARM, its bench and spec as data, compared check by check
   with its Python's before the switch, all 8 checks, its own and its four
   tracks', on both PDKs before layout and after it, every record the Python's
   but what the comparators' types move by rounding, which its comparison
   listed: a cycle's energy, which ComparatorCycles integrates once, the
   supply's and the clocks' currents summed, at most 4.8e-16 of it, and the
   Monte Carlo offsets, which ComparatorOffset reads at the clock's edge, at
   most 6.9e-14 of them. Its fixture is its Python's testbench, the comparator
   clocked without pause, its inputs' sources piecewise linear, `pwl([...])`,
   built at its port; its instances are the library's ComparatorCycles,
   ComparatorOffset and RegenerationOffset and its own DecisionThreshold; its
   decisions' check, `is_true(every(cycles.cycles.decided))`, the format's
   functional check, built at its port, of ComparatorCycles' `decided`, the
   Python's `_decided` (the user's decision of 2026-11-20;
   [decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A functional check, the Python's `expect_true`, is `is_true(...)`, ...");
   and its conditions sweep its own `common_mode`. The Python changed first, so
   that both plan the same requests: its regeneration read the inputs at the
   clock's edge, as RegenerationOffset does, where after layout a centring
   stage's sources had stood an ulp or two from the type's, which reran two
   solver actions and moved its gradients' figures to the type's, by 2.0e-9
   relative at most. At the switch its reports were the comparison's, its tables
   the same bytes, and no solver action reran. Its tests and its
   characterization, which simulated the Python bench's testbench, run the
   bench's instances as its spec's tests call them, at one condition, each alone
   through its type (blocks/strongarm/bench_calls.py), a search through its
   advances, as `data_run.answered_alone` runs one since its port, and its
   history test and characterization at a step and an integration of their own,
   which ComparatorCycles and DecisionThreshold take since its port; the
   characterization's raw traces, which a type's result doesn't give, went.

   Ported: the mirror bank, its bench and spec as data, compared check by check
   with its Python's before the switch, on both PDKs before layout and after it,
   680 records each, every record the Python's, none moved, its requests the
   Python's, each merged session alike. Its instances are of its own types,
   OutputRatios, its operating point, OutputCompliance, its outputs' curve and
   spans, and OutputStep, one output's ammeter driven to step it (Custom types,
   above), each naming an output by its ammeter's net and weighing it by its
   transistor's multiplier over M0's, which the bench reads of the schematic.
   The Python changed first, so that both plan the same requests: each
   condition's output curve sweeps to its own supply, where every condition's
   swept to the highest over pvt so that the three supplies of a corner and
   temperature shared one deck, 45 small DC decks a check where there were 15,
   and no figure moved; a word for a test's highest supply would make a
   condition read its test's others, and the type computing it would restate the
   spec's supplies in the bench, so both were rejected. What the format lacked
   for it, built at the port: `schematic()`, the block's source schematic, its
   MOSFETs' multipliers
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A bench's and a spec's expressions read the block's source schematic, ...");
   a limit of each key's own, `each(point.weights)`, each output's ratio about
   its weight; the layout's coupling into a sensitive net,
   `layout().coupling["ibias"]`, and `sum(...)` of a path across a collection,
   its aggressors added ("A spec's expressions read the layout's coupling into a
   sensitive net, ..."); and a sum of products of conditions, its matching's tt
   at three temperatures and its fast corners at -40 C ("A test's conditions,
   and a formula's of conditions, are a sum of products of axes, ..."). At the
   switch its reports and tables were the same bytes, and no solver action
   reran; its bench test runs the spec's output step through OutputStep, by the
   current DAC's helpers, which moved into Ledare for it, their second user
   (`data_run.call`); and the docs' examples of a Python spec's DC state and
   coupling are its data's.

   Ported: the double tail, the last block, its bench and spec as data, compared
   check by check with its Python's before the switch, all 8 checks, its own and
   its procedural layout's, on both PDKs before layout and after it, every
   record the Python's, nothing moved. Its coupling weighs each aggressor's
   coupling by its own swing, which a word built at its port says: a spec's
   formula of a dict by key, `swings = {"outp": condition().vdd * 0.05, ...}`,
   which a value across a collection reads at each of its keys,
   `sum(abs(layout().coupling["inp"]) * swings)`, its keys exactly the
   collection's, so that `sum`'s compensation adds the Python's terms to the bit
   ([decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
   "A spec's formula may bind a dict by key, ..."). Its instances are the
   library's ComparatorCycles, ComparatorOffset and RegenerationOffset, its
   fixture its Python's testbench, its inputs a DAC's top plates that piecewise
   linear sources step. The Python changed first, so that both plan the same
   requests: its offsets' and regeneration's simulations stopped saving fn and
   fp, which they didn't read, and no figure moved, every report of its checks
   the same bytes. What it lacked, built at its port, beside the dict by key:
   ComparatorCycles' `residuals`, each repeating cycle's residual by its
   position, which its spec holds every one of, as the Python's dict of the
   cycles that had one, a Python helper become a type's figure (the user's
   decision of 2026-11-20;
   [decisions/specs.md](../../internal/decisions/specs.md#measurement-types),
   "The comparators' types read one kind of fixture, ..."). At the switch no
   solver action reran, and its reports were the comparison's, its tables the
   same bytes; its offsets' test and its coupling's regression run the spec's
   instances and its coupling test in process
   (blocks/double_tail/bench_calls.py, `data_run.run`); and the docs' examples
   of a Python bench and spec, which were its, are Ledare's own fixtures', the
   API that fixtures use, or the data format's where an example only illustrates
   a concept.

   A port is two MRs, the data files and then the switch, each keeping every
   report's figures or naming each that it moves:

   1. **The data files, beside the Python.** The block's bench and spec as data
      (`<block>.bench`, `<spec>.spec`), its own types where the tables above say
      so, and what the format lacks for them, each built small and recorded in
      decisions/specs.md; a format test of the block's, as the OTA's, which
      holds each file to its canonical text; and `spec_comparison`
      (ledare/spec/comparison.bzl) over every target of the block, its variants
      too, on each PDK, before layout and after it, whose tests hold each check
      of the spec of data to its Python spec's, record by record, every test,
      condition, expectation and figure, its allowlist of moved figures empty or
      each entry with its tolerance and why
      ([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "A
      port holds each check of its spec of data to its Python spec's, ...";
      [bench_format.md](../../bench_format.md)). A choice of the Python that the
      typed format refuses, as a ratio of voltages in `1`, is changed in the
      Python first, where its figures move and are named, so that the comparison
      holds the data to it.
   2. **The switch.** The block names its spec of data,
      `ledare_block(spec = spec_of_data(...))`; its Python bench and spec, and
      the comparison's uses, go, with every reference to them; its reports and
      tables are its base's, or the MR names each figure that moved; and the MR
      says which solver actions reran.

## Rejected

- **Waveform primitives as the library** (Granularity).
- **A dry check of Python specs,** each test run on stand-ins for its results to
  type-check its expectations without simulating: `expect` refuses a mismatch on
  every run already, and the type checker on specs as data does the rest, so it
  would be machinery written to be discarded (the user's decision of
  2026-11-18).
- **Declared schemas alone, benches kept in Python** (step 2 as the end): the
  chain is typed, but each block keeps its own Python, which is what the aim
  removes.
- **A parser of expressions of Ledare's own:** the files' parser builds the
  crate's trees (the user's decision of 2026-11-18).
- **The model as the compiler's types,** as Stick's: a GUI edits a proto as
  forms (the user's decision of 2026-11-18).
- **Requests kept byte-identical through the port,** no solver action rerun: it
  would bind the library's types to today's benches' accidents, as readings
  bundled in one simulation (`together`, an earlier draft's), and rerunning a
  block's simulations once at its port is cheap beside a library designed around
  them (the user's decision of 2026-11-18).

## The user's decisions

01. **Fixtures are drawn as ASCII schematics,** decided: it is what the
    framework has, and the user will work on a replacement later (the user's
    decision of 2026-11-18). A fixture of a fixed count of repeated parts draws
    each, as the current DAC's six controls and the mirror bank's four ammeters;
    a stimulus, as the comparators' input sequences or the DAC's control levels
    per code, isn't topology, and is the type's, which drives a source that the
    fixture gives it as a role (2). Later, not now (the user's decision of
    2026-11-18):
    - **Fixtures that a program generates,** as a block's schematic can be: a
      sandboxed Python program whose only input is the block and its parameters
      and whose only output is a schematic proto, so that a fixture is a
      schematic proto however it is made. It gives the parts whose count a
      parameter sets, as the CDAC's source on each of its plates, which until
      then a custom type of the CDAC's builds.
    - **Stimuli from files,** inputs that Bazel declares, which a user may
      generate with a genrule: a waveform that a source role takes from a file
      rather than from its type.
02. **A type declares its fixture interface explicitly, as fields of its
    parameters,** decided: each role is a field of the type's parameters message
    whose type is a reference to a fixture's net or element (`ledare.Net`,
    `ledare.Source` or the like), never a net that a fixture must name by
    convention (the user's decision of 2026-11-18). An instance binds its roles
    as it sets its other parameters,
    `amplifier_offset(follower, inp = "inp", held = "out", ...)`, and the type
    checker checks each reference against its fixture: that it names a net, or
    an element of the role's kind. *Not chosen:* the roles as fields of
    `ledare_measurement` (build metadata, untyped, apart from the schema that
    holds the rest of what an instance gives).
03. **Parameters are expressions,** decided: the quantity crate's type checker
    checks them when a file is read, and the planner evaluates them at each
    condition through the crate, from Python until the runner is ported to Rust,
    which the user plans (the user's decision of 2026-11-18).
04. **Granularity,** decided: structured types, with one generic type, the
    operating point; waveform functions join the expressions only when a figure
    needs one that no type gives (the user's decision of 2026-11-18).
05. **Where a type's schemas live,** decided: with the type, which
    `ledare_measurement(parameters = ..., result = ...)` names, so Ledare's
    types' protos are in Ledare and a block's own types' in its package (the
    user's decision of 2026-11-18).
06. **Where a custom type lives** is decided: in any package, declared by
    `ledare_measurement` and named by a bench's `deps` (the user's decision of
    2026-11-18), with its schemas (5); a block's own types in its
    `measurements/`, each type's module, proto and tests, declared in the
    block's BUILD.bazel, as Ledare's library types live in
    ledare/spec/measurements (the user's decision of 2026-11-20; specs.md, "A
    block's own measurement types live in its `measurements/`, ...").
07. **A spec names a measurement instance by its name in the bench alone,**
    decided: every variant is an instance of its own, as the folded cascode's
    open loop at its low and high outputs, `open_loop_low` and `open_loop_high`,
    and the current DAC's four transitions (the user's decision of 2026-11-18).
    What a spec computes for a call today from its requirements, as a
    comparator's sequence of smallest inputs, moves into the bench's
    expressions, which see the same scope, its parameters, requirements and
    condition. A compact way to declare a family of instances may come later, if
    the repetition hurts. *Not chosen:* a spec overriding an instance's
    parameters, or instances with free parameters that a spec fills in (each
    puts a measurement's parameters in the spec, between bench and spec).
08. **A quantity is written `q("0.95 V")`,** decided: a call of one string, so
    that a quantity reads as one beside the names of nets and fixtures, which
    are plain strings in the same arguments (the user's decision of 2026-11-18).
    The parser is Ruff's, as Stick's is.
09. **Unified or kept apart,** decided case by case at each port: two users'
    arithmetic of a figure is unified where the difference is incidental, its MR
    naming the figures that move, and kept as a parameter where it is physical,
    as the comparators' reset levels read from different outputs of different
    topologies (the user's decision of 2026-11-18).
10. **Formulas,** decided and built: a bench or a spec binds them at its top,
    `name = <expression>`, as a stick diagram does, the same rule in both files,
    the top binding names before one call; a bench's formulas before its
    fixtures; a spec's of conditions too,
    `pvt = corners() * temperatures(-40, 27, 125)`, which a test's conditions
    read; no `doc` on a formula, whose meaning goes in the `doc` of an entry
    that reads it (the user's decision of 2026-11-19;
    [decisions/specs.md](../../internal/decisions/specs.md), "A bench or a spec
    binds formulas at its top, ..."). *Not chosen:* the expression repeated, as
    the low-offset spec's reference was six times; formulas with `doc`; formulas
    interleaved with fixtures; textual expansion.
11. **What the format lacks is built at the port of the first block that needs
    it,** decided: `every` and `each`; activities that drive their block,
    time-varying sources such as pulse and PWL and a transient's options; and
    condition axes of a block's own, the StrongARM's `sweep("common_mode", ...)`
    and the current DAC's tables of cases by condition (the user's decision of
    2026-11-19; step 6).
12. **`every` and `each` take Python's slicing,** `cycles.cycles[1:]`, not a
    `start` keyword, as the better-known form (the user's decision of
    2026-11-19).
13. **A field read across a repeated message,** `cycles.cycles.decision_time`
    for each cycle's decision time, is welcome where its meaning is clear: the
    port that builds it states what it yields, how a slice and `every`'s
    positions combine with it, and what it refuses (the user's decision of
    2026-11-19).
