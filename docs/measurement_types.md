<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Writing a measurement type

A measurement type is the Python that a kind of measurement needs: what it
simulates of a fixture, and how it reads its figures from the results. A bench
in data is its fixtures and its instances of types, each a type, a fixture, the
bindings of the type's roles to the fixture's nets and elements, and the type's
parameters. Ledare's measurement API and test harness
(`@ledare//ledare/spec/measurements:harness_library`) live in
`ledare/spec/measurements`, its library of types in
`ledare/spec/measurements/library`, the public `testonly` measurement-testing
facade in `ledare/spec/measurements/testing`, and the framework's internal deck
compiler, decoder and helpers in `ledare/spec/measurements/framework`; a block's
own types are in its `measurements/` directory, as the OTA's AmplifierSwing
(`blocks/ota/measurements/amplifier_swing.py`) and the RC low-pass's
InputCapacitance (`blocks/rc_lowpass/measurements/input_capacitance.py`), and
declared in its package (below).

Every block's bench is data, whose instances types measure, and the check's pool
plans, compiles and simulates what they plan ([simulations.md](simulations.md)).
A type is tested by running it as its program.

## A type

A type is a module with a class, and a proto file of its schemas: its parameters
message, whose quantities state their dimensions and whose fields of the roles'
messages are its interface, a quantity in any unit of its field's dimension, a
level of its linear unit too, which the type reads in the unit that it needs,
`value_in(parameters.span, "V")`, and never a value in dB for a linear field
([bench_format.md](bench_format.md#ratios-in-decibels)); and its result message,
whose quantity fields state the exact unit string that the type returns for each
figure through `(ledare.dimension)`. No field of its parameters is named `at` or
`doc`, which an instance's call takes as the format's own, its condition and its
doc ([bench_format.md](bench_format.md#measurements)); the checker refuses a
type that has one. A bench sets the kinds of field that
[bench_format.md](bench_format.md#measurements) lists, quantities, numbers,
bools, strings and roles, and lists of quantities, numbers and roles; a field of
another kind keeps its default when a bench calls the type. A type holds no
state between calls: a call's outcome is its request's alone, and nothing of the
instance, its class or its module carries what a call changes, as its program
answers a file of calls with one instance and a sweep answers each round's with
a fresh one, in a process that checks variant after variant; a search's state
crosses in its request.

```proto
message AmplifierOffsetParameters {
  ledare.Net inp = 1;
  ledare.Net held = 2;
}

message AmplifierOffsetResult {
  ledare.Quantity offset = 1 [(ledare.dimension) = "V"];
}
```

```python
class AmplifierOffset:
    """The offset of an amplifier: v(inp) - v(held) at its fixture's
    operating point."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def plan(
        self, parameters: AmplifierOffsetParameters, fixture: Fixture
    ) -> Simulation:
        return Simulation(analyses=(Op(),))

    def extract(
        self, parameters: AmplifierOffsetParameters, fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        (op,) = results.sessions[0]
        inp, held = fixture.net(parameters.inp), fixture.net(parameters.held)
        return AmplifierOffsetResult(
            offset=Quantity(value=op.scalar_v(inp) - op.scalar_v(held), unit="V")
        )


if __name__ == "__main__":
    program.serve(AmplifierOffset())
```

The class gives `MeasurementType`'s members (`measurement_type.py`) and derives
from nothing; what types share is a function that they call, as
OpenLoopResponse, LoopGain, BrokenLoopGain and the low-pass responses call
`library/gain.py`'s, and may share a result message, as the first three share
`GainFigures`, and LowPassResponse and DifferentialLowPassResponse
`LowPassResponseResult`.

A type measures one thing of one kind of fixture, and its docstring and its
parameters' comment say which fixture it expects. A configuration of the fixture
that changes what the type computes makes another type, not a flag: an
OpenLoopResponse reads a fixture whose loop is open at the analysed frequencies,
a LoopGain one in unity feedback, whose response T it makes the loop gain T / (1
\- T), and a BrokenLoopGain one whose loop passes through a terminal inside the
block under test, where it breaks the loop.

- **Roles** are fields of the parameters whose type is `ledare.Net`, a net of
  the fixture's testbench's own module, `ledare.Source`, an independent voltage
  source there, `ledare.Probe`, where a voltage is read inside the block under
  test by its path, `DUT/tail`, its instances and a net's name joined by a
  slash, `DUT/X1/mid`, a device's terminal, `DUT/M1.g`, or an instance's port,
  `DUT/X1.out`
  ([bench_format.md](bench_format.md#a-terminals-or-a-ports-voltage)), or
  `ledare.Terminal`, a MOSFET's drain, gate or source inside the block under
  test by its path, its instances joined by a slash and the device's name and
  the terminal's by a dot, `DUT/M11.g` (`roles.proto`); a role may be repeated,
  as OperatingPoint's. The type reads a role through its fixture,
  `fixture.net(parameters.output)`, `fixture.source(parameters.source)`,
  `fixture.probe(probe)` or `fixture.terminal(parameters.broken_at)`, which
  refuse a name that the fixture doesn't have of the role's kind, and the
  program refuses an instance whose singular role is unbound before it calls the
  type. The runner finds a terminal in the block's schematic and refuses one
  that the block lacks before any type runs, so `fixture.terminal` refuses only
  a path that names no device's terminal. A probe the type saves
  (`Simulation.probes`), reads where `fixture.probe(probe)` finds it,
  `result.v(probed.net, inside=probed.inside)`, as the simulator walks to it,
  and gives by its path inside its instance, `probed.name`, `tail` of `DUT/tail`
  and `X1/mid` of `DUT/X1/mid`, beside the nets' figures of its kind. A probe of
  a terminal or a pin, `fixture.readings`, is read so with no code of the
  type's: the framework carries it among the simulation's readings
  (`Simulation.readings`), and `result.v` gives the weighted sum of the nodes
  that it reads. A terminal is where a simulation breaks a loop (below). Never
  name a net by convention.

- **The fixture** is a view of the testbench (`Fixture`, wrapping
  `protocol.proto`'s `FixtureView`): the testbench's own module's nets
  (`Fixture.nets`), its single ground net (`Fixture.ground`), its voltage
  sources (`Fixture.source(role)` returning a frozen `Source` with `name`, `p`,
  `n` and a fresh copy of its `circuit_pb2.SourceValue` from `.value`), and the
  probes bound by the file's calls (`Fixture.probe(role)` returning a
  `ProbedNet`, already resolved by the runner). A type sees neither a `Block`
  nor a PDK. What the type needs of its fixture's values it reads through a
  role: AmplifierSwing sweeps about its source's DC value, which the fixture
  set, rather than taking the common mode again as a parameter. Each call gets a
  fresh `Fixture` view from `Requests.views`, and the type's program writes only
  the plan messages while the runner writes them, of its separate
  `CompileInputs` (full fixtures and per-call conditions), into each stage's
  file of simulations, which the PDK's compile program compiles, so nothing a
  type does to its view or keeps of it reaches any other call or request.

- **`plan`** gives the simulations of its fixture: a `Simulation` of analyses,
  each one of the API's `Op`, `Dc`, `Ac`, `Tran` or `Noise`
  (`measurement_type.py`; `Op` takes no sources — drive sources through
  `drives`) of plain numbers and strings, in their order, the nets inside the
  fixture's instances that it saves (`probes`), and the sources that it drives
  otherwise than the fixture (`drives`), or a tuple of several. Plan only what
  `extract` reads. `plan` takes no condition: what varies by condition enters
  through the fixture's sources or the instance's parameters, and a figure at
  another condition, as the OTA's drift reads its offset at the nominal one, is
  another instance, which the bench's expression combines.

- **A break.** A simulation with `broken`, a terminal that
  `fixture.terminal(...)` gives, breaks a loop there and runs one `Ac` analysis,
  saving no probe:
  `Simulation(analyses=(Ac(1.0, 10e9, 20),), broken=fixture.terminal(parameters.broken_at))`.
  The framework moves the terminal onto a node of its own, injects a series
  voltage and then a shunt current there, every other source's AC value 0, and
  combines the two runs by Tian's method. The analysis's `Result.broken` is the
  loop gain at the break, T, a complex array over `Result.x`'s frequencies, and
  the result has no net's, source's or probe's values. BrokenLoopGain reads it.
  After layout, the terminal is every finger of the device that the extracted
  block's places name, and the framework splits its net at the one node of its
  wiring, nearest the fingers, that separates them from every other terminal on
  the net, so that with the probe at 0 V and 0 A the circuit is the extracted
  one; the strap between the fingers and that node is on the device's side.
  Where no such node is, the call fails before any type runs, naming why and
  what to break instead: another terminal shares a finger's node, as a dummy
  shares a drain's diffusion, or the fingers reach the net by separate paths, as
  a mirror's gates interleaved with another device's do. A gate, which no dummy
  shares, is the likeliest to break.

- **Drives** are how one fixture serves simulations of other stimuli. A
  comparator's scan drives its inputs' sources with the scan's differences:

  ```python
  inp = list(zip(times, positive))
  inn = list(zip(times, negative))
  Simulation(
      analyses=(transient,),
      drives=(
          drive(parameters.inp_source, positive[0], transient=inp),
          drive(parameters.inn_source, negative[0], transient=inn),
      ),
  )
  ```

  `drive(source, dc, ac=..., transient=...)` builds a `circuit_pb2.SourceValue`
  directly (with the same DC, AC, pulse, sine and piecewise linear semantics as
  `parts.vsource`), of the source that a `ledare.Source` role binds or of an
  element by its name. The drives cross the protocol in the plan message, and
  the PDK's compile program compiles each simulation from a copy of the fixture
  with its drives applied, which is the testbench that a bench would build with
  those values, its request to the byte, as the comparators' types were held to
  their benches' until their ports.

- **A name** says what a simulation is, where its place among the call's
  simulations doesn't. `Simulation(..., name="code 7")` is the operating point
  of code 7 of the current DAC's transfer, and the StrongARM's threshold names
  its search's scans `"coarse scan"`, `"fine scan"`, `"lower end's scan"` and
  `"upper end's scan"`. A name is optional: a simulation without one is known by
  its place. A good name says what the simulation was chosen to be, in the words
  of the block's figures, a code, a level such as `"level 3.06 V"` or a search's
  step, and is unique among the simulations that one stage of a call plans. The
  program refuses an empty name and two simulations of one stage of one name. A
  name travels with the stage's simulations to their readers and is in no deck
  and no request, so naming a simulation, or renaming it, simulates nothing
  again. A look's query exports the plots of the simulations that it names,
  `named = ["fine scan"]`, and a look's tables give each plot its simulation's
  name ([looks.md](looks.md#names)).

- **`extract`** gives the result from `results.sessions`, each simulation's
  `Result`s (`measurement_type.Result`, requiring `AnalysisResult.ground`) in
  its plan's order. Neither the result message nor any message reachable through
  its fields (singular, repeated, or map values) may declare an extension range:
  state every figure as a field of the result's message (parameters keep their
  extensions). It gives each quantity figure of a field that states a dimension
  in the exact unit string stated by its field's `(ledare.dimension)`. A result
  field states no level, alone or of a density, though a requirement's or a
  parameter's field may: a type gives a figure in its linear unit, a gain in
  `V/V`, which is of `1`'s dimension, as like units cancel, and says what the
  gain is a ratio of. A spec that holds a ratio in dB converts it,
  `amplitude_db(...)` ([bench_format.md](bench_format.md#ratios-in-decibels)),
  and one that holds the figure as a level states its limit in the level, into
  which the expectation converts the value. A field of `"any"` takes any valid
  unit, levels included, and cannot be typed by a spec. The result's schema is
  checked before anything simulates: the type's program at `--describe`,
  Ledare's loading of the type's description, and a program built on Ledare's at
  every request, before it plans, advances, extracts or shows, each request's
  refusal its own, refuse a result one of whose messages declares an extension
  range, naming the type and the message and saying to state the figure as a
  field, or one of whose fields states a level, naming the field; so a run that
  asks for no description, as `testing.executed`, plans nothing of such a type.
  Each result is checked when it exists. A type's program built on Ledare's
  checks its result before it answers `extract`, and again before it calls
  `show`. The spec runner checks every extracted result where it reads it, a
  replayed `--extracted` file's too, so that a type whose program isn't built on
  Ledare's is held alike, though only once its result is read. The report
  records the first extraction refusal for each test condition. The verification
  view shows refusals alongside individual results for non-population
  measurements and can identify the first failed Monte Carlo sample. A refused
  extraction produces no figure request or displayed figure for that call. A
  result of another message type than the type declares is refused naming both
  types. A quantity in another unit than its field states, even one of the same
  dimension, is refused naming the type and the field's path; where its unit is
  one of the field's dimension, the refusal also names both units and says what
  to change. It leaves unset a figure that it can't find, as a unity-gain
  frequency where the gain never falls to 1, and raises for results that it
  can't read at all. It reads no condition: what it needs beside its results is
  a parameter, or a role's value in the fixture. A `Result` reads the vectors of
  the solver's plot that its result names, of the plot's file or of memory alike
  ([The program](#the-program)), and reads a vector only when the type first
  asks for it. A loop gain at a break, which no plot holds, the result carries
  by its values. Its length, its `repr` and its ground's zeros are the points
  that the result states, which open no file. Two `Result`s are equal where
  their values, ground, nets, sources, probes, noise spectra and loop gains at a
  break are, whichever positions of their plots their values are at, the values
  compared bit for bit: NaNs of the same bits are equal, and `0.0` and `-0.0`
  are not. Two whose messages are alike, naming one plot and the same vector of
  it for each series, through readers whose plots keep their values, the
  program's reader of files kept in place, or another of the same directories
  kept in place, or one reader of memory, are equal without reading it;
  otherwise, as of files read by copies, or where their messages differ, as in
  their ground or in the vectors that they name, two `Result`s are compared by
  their ground, nets, sources, probes and spectra and then by their values, read
  of their plots. A `Result` keeps a copy of its message as it was given, so
  changing that message after makes no difference to it.

## Ledare's library

| Type | What it measures, of what fixture | Result |
| -- | -- | -- |
| OperatingPoint | The voltages of the nets and the currents of the sources that it names, at the fixture's operating point; a current is the source's into the circuit | `voltages` V, `currents` A, by name |
| AmplifierOffset | v(inp) − v(held), of a fixture whose feedback holds `held` | `offset` V |
| OpenLoopResponse | The gain from the AC source to the output, of a fixture whose loop is open at the analysed frequencies | `GainFigures` |
| LoopGain | The loop gain T / (1 − T), of a fixture in unity feedback whose response is T | `GainFigures` |
| BrokenLoopGain | The loop gain T at a MOSFET's terminal inside the block under test, `broken_at`, the loop broken there, of any fixture whose loop passes through it, by Tian's method of two injections there; its phase margin only where T is real and positive within 5° at the sweep's start, which must be well below the loop's dominant pole, and \|T\| falls through 1 once | `GainFigures` |
| LowPassResponse | The gain from the AC source to the output at the analysis's start, and where it has fallen 3 dB from there, of a fixture that drives a low-pass circuit from one AC source | `gain` V/V, `bandwidth` Hz |
| EnergyPerCycle | The energy that a window of a transient takes from a supply: the charge that a voltage source drives into the circuit from `start` to `end`, times the supply's voltage, `supply`; of a fixture whose sources drive a cycle | `energy` J |
| SwitchedCapacitorStep | A switched-capacitor stage's output as the type steps its sampling capacitor's plate down by `swing` and up again a phase of two settling times later: each step's settling within `tolerance` and its slew rate; of the stage in its amplifying phase | `settling_rising`, `settling_falling` s, `slew_rising`, `slew_falling` V/s, `low`, `high` V, `time`, `output` |
| DifferentialLowPassResponse | LowPassResponse's figures of a pair of outputs driven by a pair of AC sources 180° apart, the outputs' difference per volt of the full differential drive | `gain` V/V, `bandwidth` Hz |
| OutputNoise | Small-signal noise at one output net and referred to one driving voltage source over `[start, stop]`, integrated as piecewise power laws, plus densities at requested `spot` frequencies | `output_noise`, `input_noise` V; `output_density`, `input_density` V/Hz^(1/2) |
| SweptOffset | The input difference at which a differential pair of outputs are equal, of a DC sweep of one input's source `span` either way of its level in steps of `step` | `offset` V |
| InputRecovery | How far a differential amplifier's outputs differ in a small input's direction half a clock period after a large one of the other sign, the type driving both inputs' sources; and the least and greatest voltage of each net and probe that it bounds | `recovery` V, `least` and `greatest` V by name |
| LogicTransfer | A logic gate's levels at the ends of a DC sweep of its input from ground to `supply`, its threshold, where its output crosses `level` or, without one, its input, unset where it doesn't, and its steepest slope, each in its output's direction, `inverting` or not | `high`, `low`, `threshold` V, `gain` V/V |
| PropagationDelay | A logic gate's delays from each edge of its input to the output's edge that it drives, each timed at `level`, of a transient that its parameters state | `rising`, `falling` s |
| ComparatorCycles | A clocked comparator's cycles at its `differences`, which it steps its inputs' sources through, a cycle each: each one's decision and its time, whether it decided its input's sign, the inputs' difference at the clock's rising edge and how far its kickback moves it until the latch commits, both outputs' and the `precharged` nets' levels at the reset's end, the residual where an input repeats, and the energy that it draws from the supply and the clocks; and the residuals by the repeating cycles' positions | repeated `ComparatorCycle`, `residuals` |
| ComparatorOffset | A clocked comparator's offset from a scan of its decisions, `steps` cycles from `span` below 0 to `span` above: the middle between the inputs' differences at the edge of the last cycle that decides negative and the first after it that decides positive | `offset` V |
| RegenerationOffset | A clocked comparator's offset from where its latch's regeneration starts, a search: each stage four cycles, a warm-up and three about its middle, whose outputs' differences early in the regeneration against their inputs at the edge are a line that crosses 0 at the offset, centred until the offset stands within `centred` of the middle | `offset` V |

BrokenLoopGain plans one AC analysis, from `start` to `stop`, that breaks the
loop at `broken_at` ([A break](#a-type)), and reads LoopGain's figures of T:
`dc_gain`, |T| at the sweep's lowest frequency; `unity_gain_frequency`, where
|T| first falls to 1; and `phase_margin`, 180° plus T's phase there, unwrapped
from the lowest frequency. It leaves `phase_margin` unset, which an expectation
that reads it records as its error, in two cases, and the figure's caption says
which:

- **No reference.** T's phase at the lowest frequency is the reference only
  where T there is real and positive within 5° (`REFERENCE_TOLERANCE_DEGREES`).
  Otherwise the caption gives that phase and asks for a lower start. One point
  doesn't say why: a sweep that starts too high, or a loop whose feedback is
  positive at DC.
- **Several falls.** Where |T| falls through 1 more than once, as a loop with
  peaking at high frequency may, each fall has a margin of its own, and the
  first's may pass where a later one's fails. The caption names each fall.

The sweep must start well below the loop's dominant pole, where T of a loop of
negative feedback is real and positive: a twelfth of the pole's frequency or
lower passes the 5° check. The type sees only T's principal phase at that one
frequency, so it can't tell 0° from −360°: a sweep that starts above two poles
and a right-half-plane zero, say, may pass the check and read a margin 360° off.
T at a break is the loop gain through that terminal with every other loop
closed: a circuit of one loop reads the same at every break, and a circuit of
several reads each break's own.

EnergyPerCycle plans the transient that its parameters state, `step`, `stop` and
`max_step`, and reads its source's charge over a window within it, refusing one
past it. Its fixture states the cycle, a source's waveform such as a pulse
([bench_format.md, A source's waveform](bench_format.md#a-sources-waveform)),
which every instance on the fixture simulates; the type drives nothing. Its
`supply` is the voltage at which the charge is drawn: a supply's own, where the
source is the supply, as a logic gate's over a cycle of its input, or a
driver's, where the source stands for what drives a gate, as the power switch's
gate's source, whose window is from sleep's rise to its fall, since falling it
takes the charge back to ground at no cost to the driver's supply.

SwitchedCapacitorStep, unlike EnergyPerCycle, drives its fixture: the step's
size and its times are its parameters', `swing` and `settling_time`, and its
reading reads at those times, so it drives the plate's source, its role
`source`, through `drive(...)`, piecewise linear, and the fixture's value of it
is replaced.

The comparators' types read one kind of fixture, a clocked comparator whose
inputs a pair of sources drives, directly or through a DAC's capacitors, and
share what they read of it (`library/comparator.py`): its clock, its role
`clock`, a pulse that rises half a period into each period and falls at its end,
its edges no longer than a quarter of it, whose period, edges and width time the
cycles, and which they refuse otherwise, as each cycle's readings would stand
outside it; the inputs' common mode, their sources' DC values, about which the
type steps them a quarter of a period into each period, through `drive(...)`;
and the supply's voltage, its source's DC value. Each reads the inputs'
difference at the clock's edge, which is the sources' where they drive the
inputs and what a DAC's step leaves on them otherwise, and gives both outputs'
reset levels, `reset_high` and `reset_low`, which a spec reads as its
comparator's reset pulls them. A cycle's `energy` is the supply's net charge and
the charge that each clock drives into the circuit, counted a time step at a
time (`analysis.driven_charges`), at the supply's voltage: a clock's driver
returns to ground what the circuit gives back, with no credit for its supply. A
block's own type of such a fixture calls them too, as the StrongARM's
DecisionThreshold (`blocks/strongarm/measurements/decision_threshold.py`) reads
its scans' decisions.

## A search of several stages

A type that searches gives `max_stages` and `advance`, and its plan gives its
first `Step`, its simulations and its state message:

```python
def advance(
    self, parameters: P, fixture: Fixture, results: Results
) -> Step | Done: ...
```

`advance` reads the last stage's `results` and its state (`results.state`), and
gives the next `Step` or `Done` with its last state, which `extract` reads as
`results.state`, as RegenerationOffset (`library/regeneration_offset.py`)
centres its stages. A stage's simulations may drive the fixture's sources
otherwise, as the comparators' searches drive their inputs with each stage's
differences. A type of one stage that plans a `Step`, a search that plans
simulations, and a search that plans a stage past its `max_stages`, which its
plan's counts as the first, are refused.

## Showing what it judges

A type may give `show`, which draws the figure that it judges of one call's
result, for the verification views (`<block>_<pdk>_verification_view`): what its
`extract` reads, the points that its result's fields are, where each lies on an
axis, and in one sentence how. No check calls it: the view's own actions do, of
a type whose description says that it shows (`Description.shows`, which
`describe` sets of a type with `show`). A type without it keeps the view's
curves of what its simulations saved.

```python
def show(
    self, parameters: P, fixture: Fixture, results: Results, result: R
) -> Figure: ...
```

It is given what `extract` was, and the result that `extract` gave, and shares
its computation with `extract`, so that what it shows is what was judged. The
verification view validates each extraction against its declared result type and
exact units before emitting a `show` request (omitting any call that failed
validation, so an unchecked result never feeds a plot), and `program.py`'s
`show` handler validates the unpacked result with the same contract before
calling `show`. The OTA's AmplifierSwing reads its curve once, in a function
that both call:

```python
def _curve(parameters, fixture, results):
    (result,) = results.sessions[0]
    difference = result.x - _common_mode(parameters, fixture)
    output = np.real(result.v(fixture.net(parameters.output)))
    return difference, output, np.gradient(output, difference)


def show(self, parameters, fixture, results, result):
    _, output, gain = _curve(parameters, fixture, results)
    half = float(gain.max()) / 2
    return shown.figure(
        [
            shown.panel(
                shown.axis("output", "V"),
                shown.axis("open-loop gain", "V/V"),
                [shown.curve("gain", output, gain)],
                markers=[
                    shown.marker(result.low.value, half, "low", "low"),
                    shown.marker(result.high.value, half, "high", "high"),
                ],
                references=[shown.reference("y", half, "half the peak gain")],
            )
        ],
        "The output range is where the open-loop gain stays at least half its "
        "peak; low and high are its ends.",
        [shown.place("low", 0, "x"), shown.place("high", 0, "x")],
    )
```

`shown` is `ledare.spec.measurements.figure` (figure.py, its message
figure.proto): a figure's panels, top to bottom, `shared_x` where they share the
last one's x axis; each panel's axes, each a label, a unit of the quantities'
library and whether it is logarithmic; its curves, in its axes' units (`curve`
for continuous segments, which the view thins, and `points` for discrete points
where values between samples have no meaning, as a DAC's codes or a capacitor
array's weights; discrete point series are never thinned and keep every point,
so a type shows as points only what is few enough to read as points); its
markers, each a point with a short label and, where it shows one, the result's
field, whose value the view writes in its own number format; and its reference
lines. `place(field, panel, side)` says that a field path of the result — a
singular quantity, a repeated quantity or string-keyed map of quantities, or a
dot-separated path crossing at most one unindexed collection (repeated message
or string-keyed map of messages) with optional constant non-negative decimal
indices `[n]` on unnamed repeated fields after that collection (`outputs.low`,
`outputs.settling[1]`, `outputs.absolute_error[0]`) — is a value of that panel's
axis: where a spec's expectation judges that path as it is, bare (`curve.low`),
by one constant member (`response.absolute_error[0]`,
`response.outputs["outa"].low`, `response.outputs["outa"].settling[1]`,
standalone or inside `each({...})`), or across a collection or list slice
(`each(curve.outputs.low)`, `worst(weights.dnl_magnitude[1:])`), the view draws
the expectation's limit on the axis. For a path crossing a collection, a marker
names its member with `key` (the map key, including an empty string, a repeated
named message's `name` field, or an unnamed repeated field's decimal index in
the whole list, as the runner keys its lines), and the view draws that marker
only when the line (or, for `worst(...)`, the condition's judged cell) judging
that member is open, so many members on one panel do not clutter it. A curve may
likewise carry `collection` (the path up to and including the result's free
collection, as `outputs` or `dnl_magnitude`, or a sequence of collection paths
where one curve serves several collections with the same key) together with
`key` (all validated by `figure.check` against the result): when the open line
or `worst(...)` cell judges a path crossing any of those collections for a
member, the view draws that member's curve as chosen (with hover readout
priority, wherever it stands among the panel's curves), every other curve on
that panel in the quiet plain look, and filters other conditions' and the other
stage's curves to that member; where the judged member has no curve on a keyed
panel, all curves stay quiet with no readout and a note under the figure says
so. A line of another collection leaves the panel as an unkeyed panel.

When a panel's whole range hides the judged reading (a large pulse beside a
small offset, or a fast settling edge in a long observation), keep all of the
data and state the range the panel opens on rather than cropping curves:
`open_y` on `shown.panel`, `open_x` on `shown.figure` when `shared_x` is true
(requiring every panel's x axis to share one unit and scale; else `open_x` on
`shown.panel`), or `shown.open_around(values, margin=0.25)` for a range around
the readings with a margin. `figure.check` checks that each opening range is
finite, ordered, positive on a log axis, overlaps the panel's drawable data, and
contains every marker of a field placed on that panel exactly; limits may lie
outside and are named at the torn frame edge. The view caps opening zoom at 1024
times (widening narrower openings, and on an axis with two or more given ticks
widening to keep two of them in view), shows fallback figures for budget-dropped
conditions on their whole range with no chip, and shortens or omits edge notes
that do not fit while keeping the tear and carrying the full notes on the chip's
accessible name and `title`.

Arrange the axes so that a field lies on one, as LoopGain draws its phase above
−180°, so that its phase margin is a value of its y axis. The program holds the
figure to the result (`figure.check`): each path that it places or a marker
shows resolves through at most one unindexed collection (with optional constant
non-negative indices on unnamed repeated fields after it, never before it or on
a singular, map, or named-list field) to a set quantity (non-empty when placed,
with every member set for an unindexed path, or for an indexed path at least one
member holding the indexed element and every present element set — skipping
members where the indexed element is absent due to a shorter list or an unset
intermediate message before the last index; and an existing member key and every
field and indexed element along the path present on a collection marker) whose
unit converts to its axis's, each keyed curve names both a collection of the
result and an existing key of it, and each field marker's coordinate on a placed
axis (or explicit `value` when unplaced) agrees with the result's quantity
within float round-trip tolerance (`rel_tol=1e-9, abs_tol=1e-15`). A marker
names a field only on a panel that places the field, or with its value. A ratio
whose unit is written as a ratio of like units, as a gain in `V/V`, is drawn on
an axis in dB, which the type plots it on in its own figures, at the power
degree of what its unit is written as a ratio of, 20 log10 of `V/V` and `A/A`
and 10 log10 of `W/W` (`quantity.plotted_in`): only a figure draws so, reading
the unit's text, as a type's figure has no other word for which a gain is, where
like units cancel and a spec's value in dB and a linear value share no
conversion ([bench_format.md](bench_format.md#ratios-in-decibels)). So a type
states a gain's field in the ratio that it is, `V/V` or `W/W`, not `1`, which
its figure in dB would not place.

Place every quantity of the result (singular or collection) on an axis where it
is a position there, so that a spec line that judges it as it is shows its
limit: OpenLoopResponse, LoopGain and BrokenLoopGain share one figure
(`library/gain.py`, `_bode`), its DC gain at the lowest frequency, its
unity-gain frequency where the gain crosses 0 dB on the x axis, and its phase
margin on an axis of the phase above −180°. A line that converts a field to dB,
as `amplitude_db(...)`, shows the field's figure without its limit, as plain dB
doesn't say which ratio the limit is of. A field that is no position on the
figure's axes, as a slew rate on a figure of the output against time, is a
marker's value instead, `marker(x, y, label, field, value=...)`, which the view
writes in its own number format and draws no limit of, as SwitchedCapacitorStep
marks the slope that its rate is read over.

Test it beside `extract`, on the same inputs: the markers and the fields' places
agree with what `extract` returns, as
`blocks/ota/measurements/amplifier_swing_test.py` and the library's tests
(`library/library_test.py`, `program_test.py`) hold them; and list the result's
singular quantities that the figure places on no axis, so that a gap is
deliberate, as `library/library_test.py`'s
`test_each_figure_places_its_result_s_quantities_or_lists_why_not` does of the
library's types.

## Declaring it

A block's own type goes in its `measurements/` directory: its module, its proto
and its tests, as `measurements/amplifier_swing.py`,
`measurements/amplifier_swing.proto` and `measurements/amplifier_swing_test.py`.
The directory has no BUILD file, as `parameters/` and `requirements/` have none:
the block's BUILD.bazel declares the type, its proto and its tests with their
paths, so that its labels are the package's, `//blocks/ota:amplifier_swing`. Its
module is `blocks.ota.measurements.amplifier_swing`, a namespace package, as the
directory needs no `__init__.py`, and its proto keeps the block's package,
`blocks.ota`. A test that holds the block's bench as a whole stays beside the
bench. `measurement.bzl` and the measurement API targets are
`//visibility:public`, so any package may declare a type the same way.

```python
load("@ledare//ledare/spec/measurements:measurement.bzl", "ledare_measurement")
load("@protobuf//bazel:proto_library.bzl", "proto_library")

proto_library(
    name = "amplifier_swing_proto",
    srcs = ["measurements/amplifier_swing.proto"],
    deps = [
        "@ledare//ledare/quantity:quantity_proto",
        "@ledare//ledare/spec/measurements:roles_proto",
    ],
)

ledare_measurement(
    name = "amplifier_swing",
    src = "measurements/amplifier_swing.py",
    parameters = ":amplifier_swing_proto",
    result = ":ota_proto",
    deps = [
        "@ledare//ledare/quantity",
    ],
)
```

(`numpy` is already available to measurement modules via
`@ledare//ledare/spec/measurements`.)

It makes:

- `amplifier_swing_program`, the type's program;
- `amplifier_swing_description`, its description, which the program writes at
  build time with `--describe` (`Description` of `description.proto`: its
  messages' full names and files, whether it searches and its `max_stages`, its
  roles), and gives with the program as a `LedareMeasurementInfo`, as
  `amplifier_swing` does, by which a bench names the type in its `deps`;
- `amplifier_swing_library`, its module, which a test imports, and
  `amplifier_swing_py_pb2`, its schemas' Python;
- `amplifier_swing_purity`, the test that its modules, `src` and any of its own
  in `srcs`, and every application's Python source that they carry in their
  runfiles, through `deps` and `data`, have no side effects under
  `ledare/lint/purity.py --measurement --package=<pkg>`: they may import only
  pure standard-library modules, `numpy`, `scipy`, `google.protobuf.message`,
  `blocks`, `ledare.circuit.circuit_pb2`,
  `ledare.quantity.{quantity,quantity_pb2}`, the public measurement API
  (`ledare.spec.measurements.{analysis,figure,measurement_type,roles_pb2}` and
  `ledare.spec.measurements.*_pb2`), Ledare's library helpers
  (`ledare.spec.measurements.library.{gain,comparator}`), the type's own package
  when declared outside `ledare` (or that package's direct generated `*_pb2`
  schema modules when declared under `ledare`), and the checked helper modules
  themselves (never `ledare.sim.*`, `ledare.schematic.*`, `ledare.pdk.*`,
  `ledare.spec.conditions`, `ledare.units`, `ledare.parameters_pb2`,
  `ledare.spec.measurements.framework.*`, `ledare.spec.measurements.harness` or
  `ledare.spec.measurements.protocol`, nor the API's reader of plots, `_plots`,
  imported or as an attribute of a module or of a `Result`), and must call
  `program.serve` only in their `if __name__ == "__main__":`. It trusts external
  repositories and Ledare's framework, and detects mistakes rather than
  sandboxing a type.

The public measurement API targets (`:measurements`, `:analysis`, and
`:harness_library`) are kept strictly decoupled from Ledare's internal spec,
PDK, circuit, schematic, and simulator packages, but for the reader of the
solver's plots (`waveforms_read`), which the API's extension `_plots` links.

## The program

The program reads a file of requests, `Requests` of `protocol.proto`, each a
call on an instance, and writes their responses, `Responses`, one a request in
their order:

```sh
amplifier_swing --requests=<file> --responses=<file> \
    [--results=<set>=<dir> ...]
```

- A **plan** gives the instance's parameters and its fixture's name, of the
  fixture views (`Requests.views`) that the file holds once each (built by the
  runner with top-module nets, ground, voltage sources and resolved probes), and
  its response the simulations planned as data (`Planned.plans`), compiling
  nothing, and of a search its state. The runner writes those plans into each
  stage's file of simulations, of its separate `CompileInputs` file (full
  `Fixture`s, per-call conditions and the block's choices of the simulator's
  estimates, never given to any type's program), which the PDK's compile program
  compiles into its sessions' requests and the stage's index
  ([Simulations](simulations.md)); a call answered in process compiles its
  simulations alike (`Planned.simulations`, each a `PlannedSimulation`, the
  simulations that it compiles alone and the probes that its type reads).
- An **advance** gives a search's state, its last stage's decoded results (each
  `AnalysisResult` with its sweep, voltages, currents, probes, noise spectra and
  required `ground` by fixture names, read lazily into read-only NumPy arrays by
  `Result`) and that stage's number, from 1, and its response the next stage's
  plans, or its end (`done`), which the runner passes through unchanged.
- An **extract** gives the last stage's decoded results, and its response the
  result.
- A **show**, which a spec view's actions alone call, gives what the extraction
  was given and the result that it gave, and its response the figure.

Each series of an `AnalysisResult` names its vector (`Series.vector`, its
position among the plot's vectors) in the analysis's plot, the Arrow file that
the solve program wrote of it, which the result names (`AnalysisResult.plot`):
the set of models that its session simulated with, its session's directory's
name, the file's name there and the plot's points, and never a path. A result
holds no values: every request names plots so, and tests build synthetic
`AnalysisResult`s the same way through `testing.analysis_result`
([Testing a type](#testing-a-type)). `Result` refuses a series that carries a
field that `Series` reserves, in which an older Ledare held a series' values,
whatever else it holds, a result that names no plot or a series that names no
vector, and then a result that it is given no reader for. The program reads
`<dir>/<session>/<file>` of the first of the directories of the session's set,
`--results=<set>=<dir>`, each given as often as there are, that holds the
session (`<dir>/<session>/session.binpb`): it passes over a directory that holds
no such session, or isn't there, and refuses a session whose directory lacks the
file. It opens the plot when the type first reads a value of the result, once
for that result (two results that name one plot each open it), and reads only
the vectors that the type asks for, a complex plot's as `real + 1j * imag` of
its parts. It maps a plot's file in place, so its caller promises that no file
reached through those directories, whatever links lead to it, is modified or
truncated until it exits: a Bazel action's inputs keep that; a caller that isn't
an action gives directories that it made and keeps, or copies of them, as the
test facade does ([Testing a type](#testing-a-type)). A spec check's
extractions, a search's advances and a spec view's show calls name their plots,
and the actions that answer them give the program the pool's results'
directories.

`Result` reads a result that names its plot through a reader, any object with
the interface `measurement_type.PlotReader`: the program's reader of files, of
its `--results`, or, where a caller answers a type's calls in its own process
(`program.respond`), as `data_run.answered_alone` does, a reader of memory that
holds the vectors that the results name, read of the session's files before they
were removed, and gives them as they are. Both refuse a plot or a vector that
they can't give in the same words, and of either, two results that name one plot
with the same reader, each series the same vector of it, are equal without
reading it; two that name other vectors, or a reader that reads files by copies,
as the test facade's `results_of` does, compare their values instead.

A call that fails is answered with its error, and the others as they would be
alone; the runner passes type errors through unchanged, and a simulation that
the compile program refuses fails its round, naming its call (in process, its
call's own error). A result that names a plot wrongly — a session or a file
whose name isn't one directory entry's, a vector past the plot's, a file of
other points than the result states, or a plot whose session no directory of its
set holds, or whose session's directory lacks it — is the call's error, in words
that name the session and the file as the request gives them and no path of the
machine's; what the filesystem fails to give, as a file where a session's
directory should be, or anything but a regular file where a plot's should be, a
FIFO among them, which it never opens to wait on, fails the program, which
writes no responses, whatever the type did with the error that it was given, so
that Bazel caches no response of it. `framework/protocol.py` makes the
framework's request messages from Python (`fixture_proto(testbench)`,
`condition_proto(condition)`), `protocol.py` handles the API's (`pack`,
`unpack`, `simulation_proto`, `results_of`), `framework/decode.py` (binding the
runner's Rust reader) builds `FixtureView`s (`fixture_view`) and keeps results'
directories for a program for the life of its process (`Kept`), and
`framework/sessions.py` has a call's planned simulations compiled and solved by
the PDK's two programs in process and read into `SimulationResult`s that name
their plots, for standalone callers (`framework/measured.py`,
`data_run.answered_alone`, the test facade and Ledare's internal tests): with
the vectors that they name held in memory for a caller that reads them in its
own process (`simulated`), or of files that the process keeps for a program
(`kept`).

## Testing a type

For unit tests that live beside a custom measurement type, depend on Ledare's
`testonly` measurement-testing facade
(`@ledare//ledare/spec/measurements/testing`), list the measurement's program in
the test's `data`, and pass its `$(rlocationpath :<name>_program)` through an
environment variable such as `MEASUREMENT_PROGRAM_RLOCATION`:

```starlark
py_test(
    name = "<name>_test",
    srcs = ["<name>_test.py"],
    data = [":<name>_program"],
    env = {"MEASUREMENT_PROGRAM_RLOCATION": "$(rlocationpath :<name>_program)"},
    deps = [
        ":<name>_library",
        "@ledare//ledare/spec/measurements/testing",
    ],
)
```

```python
import os

from ledare.spec.measurements.testing import testing

bench = ...  # ideal circuit built with testing.Netlist / testing.parts
packed = testing.measured(os.environ["MEASUREMENT_PROGRAM_RLOCATION"], parameters, bench)
```

`testing` provides `Block`, `Netlist`, `ground`, and `parts` for ideal synthetic
testbenches, `fixture`/`fixture_view` for pure `plan`/`extract` unit tests,
`analysis_result` to build plot-backed synthetic `AnalysisResult` messages from
arrays or sequences without simulating, `call`/`planned`/`simulate`/
`simulate_plans` for stage-level protocol tests, `results_of` and `plot_reader`
to read simulated or synthetic results in the test's own process,
`results_directories` (`ResultDirectories`) for direct `harness.run` calls, and
`Executed`/`executed`/`measured`/`shown` for end-to-end ngspice runs (bundling
ngspice and PDK runfiles).

To test `extract`, `advance`, or `show` on hand-crafted waveforms without
running ngspice, build each analysis with `testing.analysis_result`:

```python
import os

from ledare.spec.measurements import protocol, protocol_pb2
from ledare.spec.measurements.measurement_type import Result
from ledare.spec.measurements.testing import testing

analysis = testing.analysis_result(
    ground="gnd",
    sweep=[0.0, 1e-9, 2e-9],
    voltages={"out": [0.0, 0.9, 1.8]},
    currents={"VDD": [-1e-3, -2e-3, -1e-3]},
    probes={("DUT", "mid"): [0.0, 0.45, 0.9]},  # (*inside, net)
    # The voltage at R1's terminal b, the nodes that it reads with their
    # weights, keyed as a probe is: (*inside, part.pin).
    readings={("DUT", "R1.b"): [([0.0, 0.45, 0.9], 1.0)]},
)
sim_results = [protocol_pb2.SimulationResult(analyses=[analysis])]

# In the test's own process:
results = testing.results_of(sim_results)
single = Result(analysis, plots=testing.plot_reader())

# Or sent to the type's compiled program subprocess (pass probed paths in
# `probes` so `testing.call` resolves them into the fixture view):
response = testing.call(
    os.environ["MEASUREMENT_PROGRAM_RLOCATION"],
    bench,
    protocol_pb2.Request(
        id="extract",
        parameters=protocol.pack(parameters),
        extract=protocol_pb2.Extract(results=sim_results),
    ),
    probes=("DUT/mid", "DUT/R1.b"),
)
```

The testbench decides what a probe's path names. `DUT/mid` is a net. Where R1 is
a device or an instance of the block's schematic and `b` its terminal or pin,
`DUT/R1.b` is the voltage at that pin, which `testing.call` resolves as a
reading, so its synthetic values go in `readings=`, not in `probes=`.

A synthetic plot names its vectors as a solve program names a simulated one, by
Ledare's labels (version 3 of the Arrow plot format): the plot is named by its
analysis, `op`, `dc`, `ac`, `tran` or `noise`; its sweep comes first, `time` of
kind `time`, `frequency` of kind `frequency`, or a DC sweep's `sweep` of kind
`voltage` (a synthetic `"op"` plot keeps a 1-point `sweep` at index 0 too,
unlike a solve program's, so that `Result.x` reads it); a net's voltage is
`v(<net>)`, a probe's `v(<inside>/<net>)` (`("DUT", "mid")` is `v(DUT/mid)`,
each component escaped as a label escapes it, a `\`, `/`, `(`, `)`, `[` or `]`
by a `\`, so that `("DUT", "d[3]")` is `v(DUT/d\[3\])`), each node of a reading
`v(<inside>/<part.pin>/<n>)`, by its position among the reading's nodes, so that
the first node of `("DUT", "R1.b")` is `v(DUT/R1.b/0)`, and a node on the
testbench's ground, given as `None`, none, and a voltage source's current
`i(<source>)`, each by the name that the test gives it; a noise analysis's two
spectra are `input_noise_spectrum` and then `output_noise_spectrum`, both of
kind `voltage_density`; and each vector's unit is its kind's. The vectors after
the sweep come in the order that the test gives them, voltages, then currents,
then probes, then each reading's nodes: nothing reads a plot by its vectors'
order, as the result names each by its position. For AC analyses pass complex
arrays (or `kind="ac"`; every vector in the plot is stored complex, with `+0.0`
imaginary parts for real inputs), and for noise analyses pass both
`output_noise` and `input_noise` (and no voltages, currents, probes or
readings). Two voltages whose labels differ only in the case of their letters
collide, as no circuit has both nets; a top-level net `xDUT.mid` and a probe
`("DUT", "mid")` don't, as their labels differ. Probe keys are tuples
`(*inside, net)`, and reading keys `(*inside, part.pin)` (outermost instance
first), so a net name containing dots stays unambiguous. NumPy arrays must be
1-D, unmasked, and of a real integer, real floating, or (for AC) complex
floating dtype. Float64 parts are stored bit for bit in the plot; reading a real
plot through `Result` returns those exact bits, while reading a complex plot
applies `Result`'s existing `real + 1j * imag` reconstruction identically in the
test's process and in a program subprocess (matching simulated plots, so e.g.
`complex(2.0, inf)` reads as `nan+infj`, `complex(-0.0, -0.0)` loses its
imaginary sign, and a real sweep `[-0.0]` reads as `[+0.0]` when the plot is
complex).

Both simulated results (`simulate`, `simulate_plans`) and synthetic results
(`analysis_result`) name their plots in directories that Ledare keeps for as
long as the test's process lives, one set of them for the process however many
threads first use it, a directory of each set of models (`ordinary` and
`mismatch` of the ngspice simulator, `synthetic` of `analysis_result`'s), and
`call` gives the program those directories: each call of `simulate` runs every
time, each session that it simulates in a directory of its own, which no later
call reuses, and each synthetic result is staged outside the kept directories
and published atomically once both its plot and `session.binpb` are complete, so
nothing that a program maps changes while it reads it. Within one call, the
simulations that compile to one session, as two identical plans do, share that
session and its directory, and read the same results. Read them in the test with
`testing.results_of` (or `Result(analysis, plots=testing.plot_reader())`), not
`protocol.results_of` without a reader.

Those directories have limits:

- They last until the process exits, and every session simulated or built stays
  on disk until then.
- The process that made them removes them as it exits; a hard exit (a killed
  process, `os._exit`) leaves them behind, and a child forked of the process
  that outlives it loses them.
- The results that `simulate`, `simulate_plans`, `executed`, and
  `analysis_result` give are readable in that process alone, through
  `testing.results_of`, `testing.plot_reader()`, `testing.call`, or
  `harness.run` given `testing.results_directories()`: they can't be saved to a
  file and read in another process.
- The directories returned by `testing.results_directories()`, and every file
  reached through them, are read-only for the caller: measurement programs map
  plots in place and require that nothing modifies or truncates them while the
  process lives.

A type and its tests written against an earlier Ledare need these changes:

- **A result's quantities are returned in their fields' stated units, with no
  extension ranges**: neither a measurement type's result message nor any
  message reachable through its fields may declare an extension range (state
  every figure as a field; parameters keep their extensions), and each quantity
  figure of a result field that states a dimension must be returned in the exact
  unit string stated by its field's `(ledare.dimension)` (a field of `"any"` is
  unchanged and accepts any valid unit, levels included). A downstream type that
  returns another unit than its field states is now refused: before its program
  answers `extract`, where the program is built on `program.py`, or when Ledare
  reads the extracted result, where it is a custom protocol executable. The
  refusal names the type and the field's path and, where the unit is one of the
  field's dimension, both units and what to change (return it in the field's
  unit, or state the returned unit on the field; for a level, return it in the
  field's linear unit and let the spec state its limit in the level). One whose
  result declares an extension range fails before anything simulates, with a
  message naming the type and the message and saying to state the figure as a
  field of the result's message.
- **Vectors are named by Ledare's labels**, in simulated and synthetic plots
  alike, never by ngspice's names: a DC sweep is `sweep`, not `v(v-sweep)`; a
  source's current is `i(VDD)`, not `i(vvdd)`; a probe's voltage is
  `v(DUT/mid)`, not `v(xdut.mid)`; the noise spectra are `output_noise_spectrum`
  and `input_noise_spectrum`, not `onoise_spectrum` and `inoise_spectrum`, of
  kind `voltage_density`, not `voltage-density`; and a plot is named by its
  analysis, `ac`, not `AC Analysis`. A test that reads a plot through `Result`,
  by the series that its result names, needs no change; one that reads a plot's
  vectors by their names asserts the labels.
- **The results' directories are by set**: `results_directories().results` is a
  tuple of `(set, directory)` pairs, which `harness.run`'s `results` takes, in
  place of the former `results` and `mismatch_results` lists of directories; and
  a result's plot names its set (`Plot.set`), not whether it simulated with the
  models that deal mismatch (`Plot.mismatch_models`).
- **A simulation's planned form is the simulator's no more**:
  `planned.simulations` holds what the compile program compiles, not a request
  or a deck, which a test can no longer read or change.

Because `testing` is a `testonly` subpackage, no production measurement or block
target can depend on it, and `@ledare//ledare/spec/measurements` stays strictly
decoupled from Ledare's simulator, PDK, and schematic packages.

For low-level request/response testing without simulation, run the program
directly through `harness.py`
(`@ledare//ledare/spec/measurements:harness_library`), passing the facade's
read-only directories when requests include results from
`testing.analysis_result` or `testing.simulate`:

```python
import os

from ledare.spec.measurements import harness
from ledare.spec.measurements.testing import testing

dirs = testing.results_directories()
responses = harness.run(
    harness.program(os.environ["MEASUREMENT_PROGRAM_RLOCATION"]),
    requests,
    results=dirs.results,
)
```

and
`bazel run @ledare//ledare/spec/measurements:harness -- --program=<path> --requests=<file>`
prints the responses to a file of requests. Ledare's own library types are
tested in-repo on synthetic fixtures (`library/library_test.py`,
`library/comparator_cycles_test.py`, `library/comparator_latch_test.py`).

A test or a script that measures a block's bench beyond its spec, at a finer
step or with its edges skewed, runs the bench's instances as the spec's tests
call them: `data_run.calls(found, block, ["test_<name>"])` gives each type's
`PlannedCalls(requests, compile_inputs)` of the test, each instance at each of
its conditions with the fixtures that place the block, of which it picks one by
its condition and changes its parameters if it will, and
`data_run.answered_alone(made, planned, pdk)` plans, compiles through
`compile_responses`, simulates and extracts each alone through the type's class,
a search's through its advances. `data_run.call` picks a test's one call at a
condition, and `data_run.measured` gives its result, as the current DAC's bench
tests and its characterization do, and the mirror bank's bench test
(blocks/current_dac/bench_calls.py,
blocks/mirror_bank/mirror_bank_bench_test.py).
