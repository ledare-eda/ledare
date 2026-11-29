<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a measurement API for measurement types, the deck compilation a step of its own, and sign-off's measuring in Rust

Status: proposed on 2026-11-29; the lead answered its questions the same day
([Decided](#decided)). Nothing is built. It plans what a measurement type's
program reads and writes, so that a type is a Python program of data in and data
out, on an API that uses nothing else of Ledare's; the simulator's work, the
compilation of a plan into a deck and the reading of ngspice's plots, as steps
of their own, which are then ported to Rust without touching a type; and the
port to Rust of the sign-off checks' own measurements, their planners and their
readings, which are Ledare's code and no block author's.

The figures here were measured on 2026-11-29 at main `590dd7375`, and those of
sign-off's measuring at `1832d75a7`
([Where the code stands](#where-the-code-stands) and [The audit](#the-audit) say
how). No pool was built and nothing was timed, so what a type's action spends on
deck compilation, and how large its results are, are step 0's to measure.

## What

A measurement type today plans a `Simulation` of the simulator's own analyses,
and its program compiles it, in the type's process, into a compiled ngspice
session; its extraction is given ngspice's raw plots as bytes, which its program
parses. This proposal makes three things data:

- **The plan.** `plan` and `advance` answer with a declarative message: each
  simulation's analyses, the probes that it saves and the sources that it
  drives, and a search's state. No request, no deck.
- **The results.** `advance`, `extract` and `show` are given decoded results:
  per analysis, the sweep's values and each saved voltage and current, by the
  fixture's names. No raw plot.
- **The fixture.** A type is given a view of its fixture: its nets, its sources
  with their values and terminals, its ground and the probes that its instance
  binds, resolved. No testbench `Block`, no circuit package, no PDK.

And one step is new: **the deck compiler**, a program that reads the fixtures,
the PDK, each call's condition and its plan, and writes the `SessionRequest` and
the session's plan that the type's program writes today. It starts as today's
Python moved behind files, and is then ported to Rust.

Two things follow from the lead's decisions:

- **The API is self-contained** (Decided 7). A type's program carries the type's
  own code, the API, the quantity library, proto-generated messages and numpy,
  and nothing else of Ledare's, which the build holds.
- **Sign-off's own measurements are ported to Rust** (Decided 5): the symmetry
  calibration, the electromigration check's terminals and the hot carrier
  check's channels, with their planners and their readings' actions. They don't
  become measurement types, and they aren't moved onto the deck compilation in
  Python first, which would be written to be thrown away.

## Why

- **A type's API is a simulator's.** A type imports `Op`, `Dc`, `Ac`, `Tran` and
  `Noise` from ledare/sim/simulator.py, reads a source as circuit.proto's
  `Device`, and is handed the testbench as a `Block`
  (ledare/spec/measurements/measurement_type.py). What a type's author needs is
  smaller: the audit below finds five analyses, a drive, seven readers of a
  result and a source's value.
- **A type's program carries the simulator.** AmplifierOffset is 57 lines, and
  its program depends on 37 of Ledare's Python files, 13,616 lines, among them
  the netlister, the SPICE writer, the mismatch dealing and the stress read-back
  ([Where the code stands](#where-the-code-stands)). So an edit of the netlister
  reruns every type's every call, and an edit of a type reruns the deck
  compilation of every one of its calls.
- **Measurement types stay Python, and the rest is to be Rust**
  ([layout_in_rust.md](done/layout_in_rust.md), Decided 1). While the deck
  compiler runs inside the type's process, it can't be ported without either
  embedding Python values in Rust or binding Rust into every type's program.
  [cpython_shaped_helpers.md](cpython_shaped_helpers.md) lists what the first
  costs: hashes, float spellings and string encodings reproduced so that a Rust
  value matches a Python one. A boundary of files and programs, as the `draw`
  program is for a layout, costs none of it.
- **The decision that put the deck compilation in the type's program expected
  this.** specs.md's "A measurement type is a program of its own, ..." rejects
  "the type's analyses as the response, which the runner lowers" for one reason:
  "a program of the netlister's own beside the types', until it is ported". This
  proposal is that port's first step, and takes the program that the entry put
  off.
- **Sign-off's measuring is the other user of the Python simulator.** Its three
  planners and two readings' actions carry 84 of Ledare's Python files, 23,335
  lines ([Sign-off's measuring](#sign-offs-measuring)), the simulator and the
  Python cell model among them. They are production code that a block's build
  runs, and Ledare's own, so layout_in_rust's Decided 1 doesn't hold them in
  Python, and ledare/sim's Python can't be deleted while they compile through
  it.

## Where the code stands

### How it works today

Each point was read in the code at `590dd7375`:

- **The runner writes the calls,** each round's as a `Requests` a type
  (ledare/spec/measurements/protocol.proto): the PDK's descriptor once, each
  fixture once by its name, and the calls. `spec_runner plan` (plan.rs) writes
  the first round's alone, each a `Plan`. rounds.rs makes the later ones from
  the plan of the round before: a search's `Advance` calls (`advances`) and,
  after the last round, each call's `Extract` (`extractions`). A spec view's
  action turns those extraction calls into `Show` calls
  (ledare/view/spec/figure_requests.rs); no check makes one. A `Fixture` is a
  `ledare.Package`, the testbench, and what its blocks carry by module: their
  fingers' places, an extracted block's units, its scale of the stress and its
  schematic's package.
- **The first round's calls name the pool.** A plan's identity is the hash of
  each type's name and its first round's `Requests`' bytes (rounds.rs,
  `First::identity`), which every later round's plan and every merged plan carry
  (ledare/spec/merge/lib.rs, `merge`) and a round refuses another's.
- **Each type's program answers them,** one action a type and a round
  (`LedareMeasurementCalls`, ledare/spec/simulation.bzl's `_answered`).
  `program.respond` builds, for each call, a `Fixture` whose `testbench` is a
  `Block`, and calls the type. A `Plan` and an `Advance` carry a condition,
  which the program makes a `Condition` of; an `Extract` and a `Show` carry
  none.
- **The program compiles SPICE in the type's process.** `_simulations` in
  program.py takes each planned `Simulation` (`protocol.taken`, which makes each
  analysis again of plain values) and compiles it (`protocol.planned`):
  `condition._simulator.lowered(...)` in ledare/sim/simulator.py writes the
  deck, through the netlister, the SPICE writer, the mismatch dealer, the
  gradient and the stress, and the program records it as a `PlannedSimulation`:
  the `SessionRequest`, a `PreparedSession` and, only where the deck compiler
  found instances of the PDK's MOSFET classes' cells in a module of SPICE text
  (`lowered.stressed` not empty), a `StressedSession`. An advance that ends its
  search answers `done` with its last state, and compiles nothing.
- **The runner gathers, and the pool simulates.** `spec_runner gather`
  (rounds.rs, `gathered`) checks each request's digest and writes the round's
  plan and requests; the merge tool (ledare/spec/merge) groups them into
  sessions; each session is a `LedareSimulate` action that runs the kernel
  (ledare/sim/solver). A solver action's key holds its request's bytes, the copy
  of the models and the kernel.
- **Extraction parses raw plots in the type's process.** The runner takes each
  analysis's output from the session's result by its seed and index (results.rs,
  `simulation_result`) and gives it as `AnalysisResult.raw`, bytes. The program
  parses it with ledare/sim/rawfile.py into a `Result` (`protocol.results_of`),
  whose `v`, `i`, `scalar_v`, `scalar_i`, `x`, `onoise` and `inoise` the type
  reads.
- **Rust reads raw plots already,** for the spec views alone: the crate
  `raw_plot` (ledare/sim/raw_plot.rs) gives a plot's name, whether it is
  complex, its variables with their kinds and each vector's values, and
  `raw_plot_test` holds it to rawfile.py value for value. The crate `op_point`
  (op_point.rs) gives the captured operating point's values by vector, the
  device listing as devices with their quantities, and a noise analysis's totals
  by device.

### Figures

| What | Figure | How it was measured |
| -- | -- | -- |
| Measurement types | 26: 16 of Ledare's library, 10 of 7 blocks | `ledare_measurement(` in BUILD files, without the two `testonly` ones of testdata/ |
| Files audited | 36: the 26 types, 4 shared modules (gain.py, comparator.py, figure.py, measurement_type.py) and 6 test fixtures (testdata/) | `ls ledare/spec/measurements/*.py ledare/spec/measurements/testdata/*.py blocks/*/measurements/*.py`, without `*_test.py`, program.py, protocol.py, harness.py and measured.py |
| The types' code | 3,374 lines in the library's 16 files, 3,691 in the blocks' 10, 2,261 in the 4 shared modules | `wc -l` |
| What a type's program carries | 37 Python files of Ledare's, 13,616 lines: 11 of ledare/sim (4,613 lines), 8 of ledare/circuit (2,816), 3 of ledare/schematic (1,655), 4 of ledare/pdk (692) | `bazel query --noimplicit_deps 'kind("source file", deps(//ledare/spec/measurements:amplifier_offset_program))'`, the main repository's `.py` files, then `wc -l` |
| The same program's other inputs | the solver's kernel and ngspice, 2,122 source files of `@ngspice` | the same query |
| ledare/sim's Python | 4,652 lines in 12 files without tests, 6,228 in 12 test files | `wc -l` of `ledare/sim/*.py` |
| The deck compiler's Python | simulator.py 1,720 lines, spice_writer.py 836, netlister.py 632, readback.py 484, mismatch.py 180, gradient.py 167, stress.py 137, tolerances.py 61 | `wc -l` |
| The runner and the pool's tools in Rust | 13,116 lines in ledare/spec/runner, 1,200 in ledare/spec/merge, 1,440 in ledare/sim/solver | `wc -l` of their `.rs` files, tests included |
| Readers of a source through `Device` | 21 reads of `.voltage_source` in 14 files | `grep -c voltage_source` over the types and shared modules |
| Tests that write a raw plot by hand | 4 files | `grep -l 'Binary:'` under ledare/spec/measurements and blocks |
| Python that uses the protocol's helpers | `fixture_proto`: 15 files, 13 of them tests; `condition_proto`: 15, 11; `simulation_result`: 12, 10; the harness: 41, 36 | `grep -rl` over ledare, blocks and framework_tests |

The audit's figures are in [The audit](#the-audit), made by a script that reads
each file's syntax tree (its imports, the attributes that it reads of `fixture`,
`condition` and a result, and the calls that it makes), then checked by `grep`
at each site.

## The design

### The parts, and who runs them

| Step | Today | Proposed |
| -- | -- | -- |
| Write the calls | the runner | the runner, which also makes each fixture's view |
| Plan | the type's program: the type's `plan`, then the deck compilation | the type's program: the type's `plan` alone, which answers with plans |
| Compile the deck | in the type's program | the deck compiler, an action of its own a type and a round |
| Gather, merge, simulate | the runner, the merge tool, the kernel | unchanged |
| Read results | in the type's program, from raw bytes | the runner, which decodes each plot as it takes it from the session's result |
| Extract, show | the type's program | the type's program, from decoded results |

A type's program then reads and writes the protocol's messages and nothing else:
it needs the API, the protocol's generated messages, numpy and its own code. It
carries neither ledare/sim nor ledare/schematic nor ledare/circuit, nor the
kernel. Of Ledare's libraries it carries one, the quantity library
([The Python API](#the-python-api)).

### The plan message

A plan's response holds what the type planned, each simulation as data:

```proto
// What a type plans of its instance's fixture, at its call's condition.
message Simulation {
  repeated Analysis analyses = 1;   // in their order
  repeated string probes = 2;       // paths, as a ledare.Probe names one
  repeated Drive drives = 3;        // each source once
}

message Analysis {
  oneof kind {
    Op op = 1;
    Dc dc = 2;
    Ac ac = 3;
    Tran tran = 4;
    Noise noise = 5;
  }
}

message Op {}

message Dc {
  string source = 1;
  ledare.Quantity start = 2 [(ledare.dimension) = "V"];
  ledare.Quantity stop = 3 [(ledare.dimension) = "V"];
  ledare.Quantity step = 4 [(ledare.dimension) = "V"];
}

message Ac {
  ledare.Quantity start = 1 [(ledare.dimension) = "Hz"];
  ledare.Quantity stop = 2 [(ledare.dimension) = "Hz"];
  uint32 points_per_decade = 3;
}

message Tran {
  ledare.Quantity step = 1 [(ledare.dimension) = "s"];
  ledare.Quantity stop = 2 [(ledare.dimension) = "s"];
  ledare.Quantity max_step = 3 [(ledare.dimension) = "s"];  // unset for none
  Method method = 4;                // TRAPEZOIDAL or GEAR
}

message Noise {
  string output = 1;                // a net of the fixture's own
  string source = 2;                // a voltage source of its own
  ledare.Quantity start = 3 [(ledare.dimension) = "Hz"];
  ledare.Quantity stop = 4 [(ledare.dimension) = "Hz"];
  uint32 points_per_decade = 5;
}

// A source of the fixture that one simulation drives otherwise.
message Drive {
  string source = 1;
  ledare.SourceValue value = 2;     // its whole value: DC, AC and waveform
}
```

- **Analyses and their parameters** are the five that the types plan, with the
  fields that `protocol._rebuilt` takes of each today. Each figure is a
  quantity, as decisions.md asks of a new proto field of a figure ("Every figure
  that a spec compares or a block is given is a `ledare.Quantity`, ..."). The
  Python API writes each in the unit above and the deck compiler reads it with
  `value_in` in the same unit, which gives the double that was written, as
  `Condition`'s temperature crosses today (protocol_test.py holds it to the last
  bit).
- **`Op` has no sources.** `Op(sources=...)` sets DC values in the deck, and no
  type uses it (0 of 26): a type that drives a source says so in `drives`, as
  its decision asks. The simulator keeps `Op(sources=...)` for its own tests; a
  type that planned one would be refused where it is accepted today.
- **Probes** are the paths that the instance's `ledare.Probe` roles bind, as
  today's `Simulation.probes` holds them.
- **Drives** carry circuit.proto's `SourceValue`, the message that the fixture's
  element holds: DC, AC magnitude and phase, and a pulse, a sine or piecewise
  linear points. Today's `Drive` holds that message's bytes; the plan holds the
  message. The types drive with a DC value alone, with DC and piecewise linear
  points, and one with DC, AC and points; none drives a pulse or a sine, which
  the message allows as today's `drive` does.
- **Several simulations per plan** are `repeated Simulation`, in the plan's
  order, which is the order of the results, as today.
- **A search's state** stays where it is, `Planned.state`, a `WorkflowState` of
  the type's own message.
- **What `PlannedSimulation` carries** is no longer the type's to give. The deck
  compiler writes it: the `SessionRequest`, the `PreparedSession` (digest, seed,
  commands, plot prefixes, the models that it simulates with, the shared length
  and seams of its deck, the mismatches of Ledare's choosing, the read-back's
  source and the counts of its MOSFETs and fingers) and the `StressedSession`.
  They are unchanged, message for message.

`Planned` then holds `repeated Simulation plans` and the state. The deck
compiler's output is a `Responses` whose `Planned` holds
`repeated PlannedSimulation` and the state: the bytes that a type's program
writes today. So the runner's `gather` reads the deck compiler's output as it
reads a type's today, and in the step that introduces the deck compilation every
byte after it is the same: each round's plan, each request, each merged session.

### The deck compilation step

**What it reads.** Two files. The first is the runner's, for each type and
round, the compilation's inputs, which no type sees: the fixtures and the PDK's
descriptor (today's `Requests.fixtures` and `Requests.pdk`, moved out of the
type's calls), and for each call, by its id, its fixture's name and its
condition. The runner owns each call's condition: it resolves it when it plans
the first round, writes it here, and writes it again for a search's later rounds
from the first round's, as rounds.rs gives an advance its plan's condition
today. The second is the type's responses, for its plans. The deck compiler
joins a response to its fixture and its condition by the call's id. It needs
nothing of the type: no parameters, no roles, no description, and not the type's
calls, which hold no condition once `plan` takes none (Decided 1).

**What names the pool.** A spec pool's identity stays the hash of the whole of
the first round's inputs: each type's name, its calls' bytes and its
compilation's inputs' bytes, the fixtures, the PDK's descriptor and the
conditions among them. So two pools whose types see the same views and
parameters, on other netlists or another PDK, still have identities apart, and a
round still refuses another pool's plan (rounds.rs, `gathered`).

**What it reads beside them.** Two things that today's deck compiler takes from
its process, not from its arguments, which the action declares for the Python
program and for the Rust one alike:

- **The PDK's file of its subcircuit cells' devices,**
  `ledare/pdk/<pdk>_cell_devices.binpb`, which a deck of a `Noise` analysis
  reads from the runfiles to name each device's contribution to the totals
  (simulator.py, `cell_devices`). It is an input of the deck compiler's action,
  by the PDK of the pool, or data of the program for every PDK, as it is of
  `//ledare/sim:simulator` today; step 1 chooses, and the Rust program takes the
  same file the same way.
- **Which read-back a deck uses.** On a PDK whose subcircuits take the scale of
  Ledare's estimate of each finger's stress, the deck's read-back commands are
  those of `readback.SOURCE`, a module's global, `Shown` unless a test replaces
  it, whose name the plan records (`PreparedSession.read_back`). The deck
  compiler states it: an argument, `--read-back=<name>`, which the pool's rule
  gives and the program refuses where it has no source of that name, so that
  neither implementation reads it from a global and both write the same commands
  and the same name.

**What it writes.** A response for each call, in the calls' order: a plan's or
an advance's plans compiled, in their order, with its state; a search's end,
`done` with its state, passed through as it is, with nothing compiled; or the
call's error, the type's own, passed through, or the deck compiler's, as a drive
of a source that the fixture lacks, a probe that names no net, or a noise
analysis that the netlist refuses. A call that fails fails alone, as today.

**Where it runs.** An action of its own for each type and round,
`LedareMeasurementCompile`, between the type's action and the round's gathering:

- It keeps today's granularity. A type's calls are cached apart from another's
  today, and their deck compiler would be too.
- It separates the two caches that are one today. An edit of a type that changes
  no plan reruns the type's action, whose responses are the same bytes, and no
  deck compilation. An edit of the netlister reruns the deck compilations and no
  type.
- A type's action no longer reads the fixtures. After layout a fixture holds the
  extracted netlist, so today a layout change reruns every type's planning. With
  a view in its place, a layout change that keeps the fixture's sources reruns
  the deck compilation alone. Step 0 measures what that saves.

Its cost is a Python start more for each type and round, until it is Rust. It
stays its own program and action until step 4 measures the Rust, which revisits
it (Decided 3). The alternatives are in [Not chosen](#not-chosen). A round's
file of calls that is empty is answered without starting the program, as the
answering tool does for a type today.

**How it reproduces today's requests byte for byte.** In two stages, each with
its own argument:

1. *As Python (step 1), by the same functions, which a test across the process
   boundary then establishes.* The deck compiler calls the functions that the
   type's program calls today, `fixture_of`, `condition_of`, `driven` and
   `planned` of protocol.py, on a `Simulation` made of the plan's message.
   `taken` already makes each analysis again of plain floats, ints and strings
   before deck compilation, so the message is that copy written down: a double
   crosses a proto field unchanged, and `SourceValue` is the message whose bytes
   today's `Drive` holds. That is a reason to expect the same bytes, not a proof
   of them, as the deck compiler also reads its process: the two inputs above,
   and spice_writer.py's cache of parsed SPICE text, keyed by a module's name,
   its text and `id(pdk)`, which a process that compiles every type's fixtures
   fills otherwise than one type's does. The cache decides whether a text is
   parsed again; nothing was found by which it changes a byte written, and
   nothing here shows that it can't. So the equality is the gate's to establish:
   step 1 compares, for every pool, each call's `PlannedSimulation` from the new
   program with the one that the type's program wrote before, on calls that take
   each branch, noise, stress, Monte Carlo and a gradient among them.
2. *As Rust (step 4), by comparison.* The deck compiler is ported behind the
   same files, and a comparison target for each check holds the Rust program's
   output to the Python's on every call of every pool, before the action's
   program is swapped: [layout_in_rust.md](done/layout_in_rust.md)'s "compare,
   then swap". The outputs are the same bytes but for the Monte Carlo requests
   that Decided 4 excepts, which are compared as [the solver gate](#the-steps)
   says. What the port must reproduce is in [step 4](#the-steps).

**What it reads of the condition.** Every field of protocol.proto's `Condition`,
as today: the corners, the temperature, the supply's scale and class, a Monte
Carlo sample and what varies, the swept dimensions, a gradient and Ledare's
estimates. The deck compiler turns them into the simulator's settings, as
`Condition._simulator` does.

### The results message

The runner decodes each analysis's plot as it takes it from the session's result
(results.rs, `simulation_result`), with the crate `raw_plot`, and gives the type
data:

```proto
message AnalysisResult {
  // The swept variable: time, frequency or the swept source's value; one
  // point of an operating point.
  Series sweep = 1;
  repeated Named voltages = 2;      // each net of the fixture's own, but ground
  repeated Named currents = 3;      // each voltage source of its own
  repeated Named probes = 4;        // each probe that the simulation saved
  Series output_noise = 5;          // of a Noise analysis: V/sqrt(Hz)
  Series input_noise = 6;
}

message Named {
  string name = 1;                  // the net's, the source's, the probe's path
  Series values = 2;
}

message Series {
  repeated double real = 1;
  repeated double imaginary = 2;    // of an AC analysis; empty otherwise
}
```

- **By the fixture's names, not ngspice's.** A plot names a net `v(out)`, a
  source's current `i(vvdd)` and a probe `v(xdut.tail)`. Today `Result.v` and
  `Result.i` in simulator.py make those names from a net, a source and a probe's
  instances. The decoder does it instead, once, and the type's readers look a
  name up. A test holds the decoder's names to the `save` lines that the deck
  compiler writes.
- **What the decoder is given.** `simulation_result` has a `PreparedSession` and
  the solver's result today, and neither says what a vector is of. So the
  decoder takes a lookup beside them, for each simulation: the fixture's nets
  but its ground, its ground, its voltage sources, and the simulation's probes,
  each its path with its instances and its net. The runner makes it where it
  makes a round's calls: the nets, the ground and the sources from the fixture
  that it built, and the probes from the plan that the type answered, which each
  round's compiled responses keep beside the `PlannedSimulation`, resolved by
  the walk that the view needs too. It is an input of `advances` and
  `extractions`, and so of `Show`'s calls, and of the standalone callers'
  decoding. It is in no plan: neither a round's nor a merged one changes for it,
  nor the first round's calls, whose bytes are the pool's identity.
- **The ground has no vector.** `Result.v("gnd")` gives zeros of the sweep's
  length today, for the one name `gnd`, which every fixture's ground is renamed
  to. The decoder gives the fixture's ground no series, and the API's `v` gives
  zeros for the name that the lookup calls the ground.
- **Everything that the plot holds of the fixture's own:** every net, not only
  those that roles bind, and every voltage source's current. Five types read the
  names of the nets at a source's terminals, and three of them read those nets'
  voltages, which no role binds: ConverterPeriod, DecisionThreshold and
  OutputStep. The other two, OutputRatios and OutputCompliance, use the names to
  tell the outputs apart. A value is the plot's double; an AC value its two
  doubles. So a figure is the one that the type computes today, to the bit.
- **Eight bytes per sample value,** as the raw format's: a packed
  `repeated double`. A message's whole size is that payload and its names, its
  framing and whichever vectors it carries, so how a call's results compare with
  the raw plots that it is given today is step 0's to measure, with what Python
  spends turning a field into an array; ledare/signoff/channels.py reads such
  fields with `np.fromiter` for that reason.
- **Noise:** the two spectra, which OutputNoise integrates itself. No type reads
  ngspice's totals, nor each device's.
- **The operating point's device quantities:** no type reads them (0 of 26 reads
  a plot's vectors by another name than a net's, a source's or a probe's). The
  capture that every session keeps (`<seed>_op.raw`, `<seed>_devices.show`) is
  read by the spec views alone, through `op_point`. So the message has none; a
  type that needs a device's `gm` adds a field, which `op_point` can fill.
- **A plot that isn't what the plan asked for** (several plots, another name's)
  is the call's refusal, as `results_of` refuses it today.

The API's `Result` keeps its readers, `v(net, inside=())`, `i(source)`,
`scalar_v`, `scalar_i`, `x`, `onoise` and `inoise`, over these messages, with
read-only arrays. One type catches the `KeyError` of a net that wasn't saved;
that stays the error of a name that the result doesn't hold.

Which vectors the decoder expects depends on the analysis, which the session's
plan names for each plot (`PreparedSession.commands` and `plot_prefixes`):

- **Of an `Op`, a `Dc`, an `Ac` and a `Tran`:** the sweep, the plot's first
  variable; each net of the lookup but the ground; each voltage source's
  current; and each probe of the simulation.
- **Of a `Noise`:** the sweep, its frequencies, and the two spectra,
  `onoise_spectrum` and `inoise_spectrum`. Its plot is the spectra's, and the
  decoder expects none of the fixture's voltages, currents or probes of it: the
  message's `voltages`, `currents` and `probes` are empty, and `v` or `i` of
  such a result is the reader's `KeyError`, as it is today.

An expected vector that the plot lacks is the call's refusal, the decoder's. A
vector of the plot that isn't expected is left out.

### The fixture view

What the audit finds that types read of their fixture, beyond the names that
their roles bind:

| What | Types | The view gives it as |
| -- | -- | -- |
| Whether a name is a net, a voltage source or a probe of the fixture | all | the fixture's nets and sources by name, and the probes resolved |
| A source's DC level | 10 | `Source.value.dc` |
| A source's AC magnitude and phase | 8 | `Source.value.ac_magnitude`, `ac_phase_degrees` |
| A source's pulse: its levels, delay, edges, width and period | 4, the comparators', through comparator.py's `clock` | `Source.value.pulse` |
| The nets at a source's terminals: their names, to tell outputs apart (2), and their voltages too (3) | 5 | `Source.p`, `Source.n` |
| Which net is ground | 2, which read `fixture.testbench.module.ports` | `Fixture.ground` |
| A probe's instances and its net inside them | 3 | `Probe.inside`, `Probe.net` |

```proto
message FixtureView {
  repeated string nets = 1;         // of the testbench's own module
  string ground = 2;
  repeated Source sources = 3;      // its voltage sources
  repeated Probe probes = 4;        // those that the file's calls bind
}

message Source {
  string name = 1;
  string p = 2;
  string n = 3;
  ledare.SourceValue value = 4;
}

message Probe {
  string path = 1;                  // "DUT.X1.mid"
  repeated string inside = 2;       // "DUT", "X1"
  string net = 3;                   // "mid"
}
```

The runner makes the view when it writes the calls. The nets, the ground and the
sources are the testbench's own module's, which the runner built (testbench.rs).
A probe needs the walk that `ledare.sim.simulator.probed` does: a module's net
of the name before its instance's, and in an extracted block's SPICE text, the
node that the schematic's path names. The crate `circuit` reads that text
already (ledare/circuit/external_spice.rs), so the walk is a port of some sixty
lines, held to `probed` on the cases of simulator_test.py. A probe that names no
net is then refused by the runner, in `probed`'s words, before any type runs.

No type reads its condition: none of the 26 reads a field of the `Condition`
that `plan` and `advance` are given. What a type needs of a condition reaches it
as a parameter, which the bench's expression evaluates there, as
`supply = condition.vdd`. So the argument goes (Decided 1):
`plan(parameters, fixture)` and `advance(parameters, fixture, results)`.

### The Python API

**It is self-contained (Decided 7).** The API's Python uses nothing of Ledare's
but proto-generated messages and the quantity library, `//ledare/quantity`;
numpy, protobuf's runtime and Python's standard library are allowed. What "the
API" is: what a type imports to be a type, and the framework Python that a
type's program carries to read and write the protocol.

**Its package.** `ledare/spec/measurements` itself, as it is the public API
(Decided 10): its library is public, and any package may depend on it and
declare a measurement type, Ledare's library, a block, a test's fixture or a
scratch package. What isn't the API leaves it for packages below it, so that the
allowlist test below can say "the API's own" as "a target of this package":

- **`ledare/spec/measurements/library`:** Ledare's 16 types, their `.proto`
  files and descriptions, and the shared modules gain.py and comparator.py.
- **`ledare/spec/measurements/framework`:** what runs a type and isn't the API,
  the deck compiler's Python (compile.py and protocol.py's part of it, until
  step 5 deletes them) and measured.py, which simulates.

The API keeps the package's labels:
`//ledare/spec/measurements:harness_library`, the protocol's `proto_library`s
(protocol, roles, figure, description), whose `.proto` paths ten of the blocks'
type `.proto` files import, and the macro's measurement.bzl. The library's types
take new labels, `//ledare/spec/measurements/library:open_loop_response` and the
like, which 25 BUILD files outside the package name 156 times, 14 of the files
blocks' (54 bare labels, 89 `_description`, 7 `_library` and 6 `_py_pb2`, the 16
types' declared targets and those that their macro makes); 13 Python import
statements of them change, the shared comparator.py's among them, and two
strings that name a type's module (ledare/sweep/sweep_test.py's, and
ledare/lint/purity_test.py's mocked import). Their `.proto` files move with them
and keep their `package ledare.measurements;`: a request packs its parameters by
the message's full name (`Packed.type_name`), not by its file, so no request's
bytes change and no pool's identity does. A description's bytes do, as its
descriptors name their files, which reruns the planning and report actions that
read it and no simulation. The move lands in step 3's MR that edits the types'
imports, which edits the same files (Decided 10).

**Declaring a type is public too.** Today it isn't: measurement.bzl's load
visibility is `USERS` (ledare/users.bzl), a list of package trees, and
`ledare_measurement` gives every program it makes a dependency on
`//ledare/spec/measurements`. Step 3 makes the macro's load visibility public
and has it depend on the API's library alone, so that a type declared anywhere
gets the API and nothing of the library's or the framework's packages. Two more
of what a declaration reaches are `//ledare:users`' alone today, and become
public with it: the purity test that the macro makes in the caller's package
depends on `//ledare/lint:purity`, and a type's `.proto` imports roles.proto,
whose `:roles_proto` has the package's default visibility. Step 3's gate builds
a type declared outside `USERS` and runs its generated purity test.

**What is in it,** and what each file imports of Ledare today:

| File | Today's imports of Ledare, beside generated messages | What happens |
| -- | -- | -- |
| measurement_type.py | ledare/sim/simulator.py, ledare/schematic (`parts`, `Block`), ledare/spec/conditions.py | defines its own analyses, `Simulation`, `drive`, `Fixture` and `Result`; `drive` makes a `SourceValue` itself, where `parts.vsource` makes it today; no `Condition` (Decided 1) |
| program.py, the loop that `serve` runs | its siblings measurement_type.py, figure.py and protocol.py; ledare/descriptor_set.py, ledare/pdk/pdk.py, ledare/quantity/quantity.py, ledare/spec/conditions.py | moves into the API with its two siblings there; protocol.py's part of it, the deck compilation, left at step 1, and what it keeps of protocol.py, packing and reading the protocol's messages, moves in; the PDK and the condition leave with the fixtures (step 3) and Decided 1; `describe`'s `add_files`, 20 lines over protobuf's descriptors, moves in; `quantity.check` of a result stays, the quantity library's |
| figure.py | ledare/quantity/quantity.py (`value_in`, 3 calls in `check`: that a placed field converts to its axis's unit, and a marker's value against its result's quantity, twice) | moves into the API whole, `check` with it, as the quantity library is allowed |
| ledare/analysis.py | none: 160 lines of numpy, which 13 of the types' files import | moves into the API's package, as what Ledare's types share of reading a waveform |

harness.py is the API too, the part that a type's test carries: it runs a type's
program on a file of requests, and imports nothing of Ledare's but the
protocol's messages, so the allowlist test holds its library as it holds the
API's. measured.py isn't, as it simulates, and goes to the framework's package.
gain.py and comparator.py are the library's types' own code, in the library's
package.

**The quantities.** The types keep the quantity library, by the lead's decision
(Decided 7): a measurement handles units, and the library is how Ledare does it.
The types call `value_in` 159 times in 21 files, on parameters and on results
alike (the re-check's count of the syntax trees finds 97 of them directly on
`parameters.`), and those calls stay as they are; so do program.py's check of a
result's quantities and figure.py's `check`. Nothing is normalized by the
runner, and a standalone caller that edits a call's parameters gives them in any
unit of their dimension, as today. What a type's program carries of it is
`//ledare/quantity` alone: quantity.py (361 lines), its extension `_quantity`,
the crate, its protos and its registry.

**How the build holds it,** in `bazel test //...`, by two tests:

- **The API's allowlist, taken at analysis.** An aspect follows every attribute
  from the API's library and from the harness's (`:harness_library`, which a
  type's test carries), as `no_target_test` of ledare/dependency_test.bzl does,
  and the test passes only where every target of the main repository in that
  closure is a `proto_library`, its `py_proto_library`, a target of the API's
  package, a target of the package `//ledare/quantity`, or build tooling that
  the test names one by one with its reason. `bazel query` of
  `deps(//ledare/quantity)` finds three such rules in the main repository:
  `//tools/python:protobuf`, the alias of protobuf's runtime;
  `//tools/proto:binary_proto`, which compiles the registry to binary; and
  `//tools/buffa:codegen`, which writes the crate's messages. The query also
  lists two of their source files, `//tools/buffa:codegen.rs` and
  `//tools/proto:binary_proto.cc`, and the package group `//ledare:users`. The
  test counts rules alone: an aspect visits rules, not source files or package
  groups, which is why `no_target_test`'s aspect collects only rules' labels.
  The aspect may see more than the query, as the extension's rule's own tools;
  step 3 names what it finds. The quantity library is allowed as a package, not
  as a closure: were it to gain a dependency on another package of Ledare's,
  that target is in none of the allowed sets and the test fails. With
  `expected`, a self-test shows that it catches a Ledare library added as a
  dependency, as the other dependency tests have one.
- **The programs' check, kept.** `programs_spec_test` holds today that the
  library's generated programs carry no `//ledare/spec`. The allowlist can't
  take its place: it sees the API's library, not a program, and so not what the
  macro or a type's BUILD adds to one. So it stays, on the real generated
  programs, narrowed to what a program then mustn't carry: `//ledare/spec`,
  `//ledare/spec:conditions`, ledare/sim, ledare/schematic and ledare/circuit's
  Python. It is a forbidden list on purpose: a block's type may bring a library
  of its block's own, which an allowlist of Ledare's couldn't name.

A type's code changes little:

- `from ledare.sim.simulator import Op` becomes an import from the API, in 21
  files and the 2 test fixtures, and the imports of measurement_type.py,
  program.py, figure.py and ledare/analysis.py name the API's package.
- `fixture.source(role).voltage_source.value.dc` becomes
  `fixture.source(role).value.dc`, and `.voltage_source.n` becomes `.n`, at 21
  places in 14 files.
- The two types that read `fixture.testbench.module.ports` read
  `fixture.ground`.
- `plan` and `advance` lose their `condition`, in the 26 types; `extract` and
  `show` keep their shapes, and a result's readers their names.

The types' purity test then refuses what a type no longer needs: an import of
anything of Ledare's but the API, the quantity library, generated messages and
the library's shared modules.

### The other callers of the protocol

- **Sweeps** (ledare/spec/data_run.py, `run`). A sweep answers each round's
  calls in its process with `program.respond`, then gives the responses to the
  runner's `gather` through the extension `ledare.spec._runner`. It gains one
  call between the two: the deck compiler's function on the calls, the fixtures
  and the responses, bytes in and bytes out, as its other steps are. While the
  deck compilation is Python, that is the function that the deck compiler's
  `main` calls; once it is Rust, the crate's, through an extension that takes
  and gives bytes, as `_runner` does. No Python value crosses. Its results are
  decoded by the runner's `advance` and `extract`, which it calls already.
- **A block's test or script** (`data_run.calls`, `answered_alone`, `measured`).
  `answered_alone` plans, simulates each simulation alone and extracts. It
  compiles each response through the same function, and decodes each session's
  result through the same decoder, before it extracts. A script that changes a
  call's parameters does so as today.
- **The test harness** (harness.py) runs a type's program on a file of requests
  and reads its responses. It doesn't change: the files are the protocol's. A
  test then writes a fixture's view and decoded results as messages, where four
  test files write a raw plot's header and bytes by hand today, and holds a
  type's plan as a message, where it holds a compiled request today.
- **measured.py** plans through the program, simulates through the kernel and
  extracts through the program. It gains the deck compilation between the first
  two and the decoding between the last two, through the same functions, and
  makes the view of its own testbench with the runner's function, through the
  extension.
- **`Show`** is given what `Extract` was. The spec view's actions make its calls
  from the runner's `extractions` (ledare/view/spec/figure_requests.rs), so they
  carry decoded results once `Extract` does, with no change of their own. The
  view's curves of what a simulation saved read the pool's raw plots with
  `raw_plot`, apart from the protocol, and don't change.
- **A spec's hooks** (data_spec.py) use `condition_proto` to build a DC state's
  or an activity's testbench, and don't call a type. They don't change.
- **Sign-off's own measurements** are below.

### Sign-off's own measurements

The checks' measurements go through ledare/spec/bench.py and preparation.py, not
through the protocol: a `Simulation` there holds a testbench `Block`, a
`Condition`, analyses and probes, `plan_stage` compiles it with
`condition._simulator.lowered`, and `data_of` parses raw plots with rawfile.py.
There are four:

| Measurement | Stages | Analyses | What it simulates | What it reads |
| -- | -- | -- | -- | -- |
| The symmetry calibration (ledare/signoff/symmetry/calibration.py) | 3 | `Op`; `Ac` at one frequency for a passive unit | the typical DC state's testbench with probes at the devices' terminals; then a testbench of the devices held at those voltages, built from the first stage's result; then a testbench of each matched unit, at each Monte Carlo sample | `scalar_v`, `scalar_i`, a complex `i` |
| The DC states' terminals (electromigration/simulation.py, `_DcTerminals`) | 2 | `Op` | a DC state's testbench with probes; then the held devices | `scalar_v`, `scalar_i` by names that it generates |
| An activity's terminals (`_ActivityTerminals`) | 1 | the activity's `Tran` | a copy of the activity's testbench with each device's terminals through 0 V sources | `i`, `v`, `x` |
| An activity's channels (ledare/signoff/channels.py) | 1 | the same `Tran` | the same testbench, its deck given `.options savecurrents_bsim4` by editing the request's text | each device's `@m...[id]`, found by a pattern among the plot's vectors |

Three things there are beyond what a measurement type has:

- **The measurement makes its testbenches.** It transforms a hook's testbench
  (metered, held) or builds one from the circuit and from an earlier stage's
  result. A type measures the one fixture that its bench declares, and changes
  only its sources' values.
- **A condition for each simulation.** The calibration's last stage simulates
  each unit at each Monte Carlo sample. A type's simulations are all at its
  call's condition.
- **A deck option and device currents.** The channels' deck is edited as text,
  and its readings are vectors that no net, source or probe names.

So sign-off's measurements don't become measurement types (Decided 5). They are
ported to Rust, at step 7, with their planners and their readings' actions: they
are Ledare's code, not a block author's, so layout_in_rust's Decided 1 doesn't
hold them in Python. They aren't first moved onto the deck compilation in
Python: that Python would be written and then thrown away.
[Sign-off's measuring](#sign-offs-measuring) lists the files. What the port is:

- **The planners write the deck compiler's input.** For each simulation, a
  fixture (its testbench's package and annotations), a condition and a plan,
  which the Rust deck compiler of step 4 compiles. The deck compiler's input is
  that triple, whoever made it; `session_seeds` and `device_currents`, below,
  are its messages' fields, which the Rust planners set.
- **The testbenches come from the runner's hooks directly:** the crate
  `spec_fixtures` (ledare/spec/runner, hooks.rs, `dc_state` and `activity`),
  which builds each DC state's and activity's fixture at a condition. Today a
  planner reaches it through a spec's class that Python makes
  (ledare/spec/data_spec.py), whose `_placed` wraps the fixture in a schematic
  `Block` only so that the Python deck compiler finds the block's places, units
  and stress on it. The Rust deck compiler takes the fixture and its
  annotations. Every block's spec is data: 17 of the 18 blocks have a `.spec`
  file, the DAC comparator has no spec, and no Python under blocks/ declares an
  `@operating_point` or an `@activity`.
- **The testbench transformations become Rust over circuit.proto,** on the crate
  `circuit`: operating_point.py's `flat_devices`, `current_probes`, `metered`,
  `held_devices`, `unit_bench`, `passive_bench` and `passive_analyses`, with
  their readers (`read_currents`, `read_voltages`, `metered_currents`,
  `metered_voltages`, `passive_values`).
- **The calibration's planner calls the symmetry crate's comparison directly.**
  Today it runs the check's program with `--plan` and answers its requests
  through Python callbacks (symmetry_program.py's `planned`; layout_in_rust's
  16j). In Rust it links the crate, so that one comparison still decides both.
- **The passive units' estimates** are dealt as the block takes them
  (ledare/pdk/estimates.py's `dealt`, through `operating_point.resting` and
  calibration.py), which the planner then reads as data, the answers that the
  build already writes for a check, or ports with the dealing; step 6 says
  which.
- **The condition carries which seeds share a session.** A Monte Carlo sample's
  deck runs every seed of its session, and the session's size is the PDK's
  (`Simulation.monte_carlo_session`, 8 on both PDKs) unless the condition says
  otherwise: the calibration's `_CalibrationCondition`
  (symmetry/operating_point.py) makes it at least 32 where the PDK batches.
  protocol.proto's `Condition` has no field for it, so a calibration compiled
  through today's message would write decks of 8 seeds: other decks, other
  outputs' names and other digests. So the deck compiler's condition gains the
  seeds of the sample's session, `session_seeds`, resolved by whoever plans,
  unset for a spec's calls, which keep the PDK's size and so their bytes. A list
  is chosen over a policy's name so that the deck compiler knows no check.
- **The channels' option is the plan's,** `device_currents`, which the deck
  compiler writes as `.options savecurrents_bsim4`, and the results gain those
  currents by device. The deck's bytes must be those that `channel_deck` writes.
- **The readings' actions become Rust:** what writes each check's readings file
  (pool_readings.py, symmetry/read.py), from decoded results, by the decoder of
  step 2. The checks' Rust reads those files already (readings.rs).

**The in-process callers,** which simulate sign-off's measurements without a
pool's actions, and how each moves:

| Caller | Today | Then |
| -- | -- | -- |
| The sweep (ledare/sweep/sweep.py): `operating_point.measure` and `passive_units` (:949, :958), and its electromigration pool through `preparation.local` (:673) | calls the Python in its process | runs the Rust planners and readings' programs on files, its sessions through its session cache, as it runs the checks' Rust programs today (layout_in_rust's Decided 18) |
| The fixtures' generators that simulate: voltages_fixtures.py, diode_bias_fixtures.py and high_voltage_wells_fixtures.py (`simulated_voltages`), and those of the hot carrier, resistor currents' and electromigration checks and the conformance fixtures | `preparation.local` in their process | run the same Rust programs, as the sweep does |
| operating_point_test.py | tests the transformations and the in-process calibration | the transformations' cases move to the crate's tests; the in-process calibration's go with it |
| symmetry/plan.py's `--out` branch, the calibration's plan written whole (`calibration.plan`, `device_state`) | no rule, sweep or tool in the repository passes `--out` to it (`grep`) | deleted, unless step 6 finds a caller |
| calibration.py's `batch` and `main` | no BUILD target makes a binary of calibration.py; `batch` is called by `main` and calibration_test.py alone | deleted; calibration_test.py's cases of behaviour that lives on become the Rust port's tests (step 7's gate) |
| operating_point.py's direct simulations, `condition._simulator.op` (three places) and `.run` (one) | behind `measure`, `unit_sigma` and `passive_spread` | go with the rows above |

**A sign-off pool's identity changes once, at step 7.** Today it is made in
three layers, and the symmetry pool's in a fourth (preparation.py;
symmetry/calibration.py, `catalog` and `identity`):

- `_configuration` makes each of a bench's values a tuple: a block as its
  package's bytes and its stress scales, a PDK as its descriptor's bytes, a spec
  as its class's module and name with its block, PDK, parameters and
  requirements, and a `Condition` as its `repr`;
- `_entry_identity` writes an entry as the `repr` of a tuple of its id, the
  bench's module, class and method by name, its call's arguments and that
  configuration;
- `Catalog.for_bench` hashes the entries' bytes;
- the symmetry pool then hashes that with a binding of its own, to the PDK's
  descriptor, the placed circuit's package and the extracted SPICE text, which
  it has even where its catalog is empty, a block with nothing to calibrate.

A Rust planner could give those bytes only by imitating Python's `repr` of
nested tuples and of a dataclass, for classes that no longer exist. So each Rust
planner has one immutable input for its whole pool, a message that the build
writes once: the block's label, the PDK's descriptor, the placed circuit, the
spec's hooks, its parameters and requirements, the answers and the estimates as
the block takes them, the conditions of its use, and for the symmetry pool the
extracted SPICE text. The pool's identity is that message's hash. It names the
pool whether or not anything is simulated, and it holds the symmetry pool's
binding, whose three parts are fields of it. Each sign-off pool's planning,
merging and readings rerun once, and no solver action.

## The steps

Each is one MR unless it says otherwise. The order differs from the lead's
sketch in two places, for what the audit found:

- **The results are decoded in Rust before the deck compilation is ported,** not
  after. The decoder exists (`raw_plot`), the runner is where the plots are
  taken, and no Python decoding program is then written only to be replaced.
- **The types move onto the API after both the plan and the results are data,**
  in one pass, as a type's imports from ledare/sim go only when both do.

**The solver gate,** which steps 1 to 5 and 7 all pass, steps 4 and 7 with the
exception that Decided 4 names, for every spec check and sign-off pool of
`//blocks/...`, `//ledare/...` and `//framework_tests/...`, has three parts:

- **Each session's request is the same bytes** before the change and after it:
  the files of each stage's `requests_<n>` and `mismatch_requests_<n>`, by name
  and content.
- **Each stage's merged plan is the same but for its identity.** A plan carries
  its pool's identity. A spec check's pool's is the hash of the first round's
  inputs' bytes, and step 3 changes those: it adds the views and moves the
  fixtures, the PDK and the conditions into the compilation's inputs. A sign-off
  check's pool's is its catalog's (preparation.py), a hash of Python `repr`s,
  which step 7 changes, once, as its Rust planner hashes its own input. So the
  plans are compared decoded, with `Preparation.identity` left out, and the
  identity is held apart: a sign-off pool's the same bytes at every step but 7,
  where it changes once; a spec pool's the same bytes at steps 1, 2, 4 and 5,
  where the first round's inputs don't change, and changed at step 3, once for
  each of its MRs that changes them, in every plan of a pool alike. A changed
  identity reruns the planning, merging and report actions and no solver action,
  whose key holds none of it. Keeping the old identity, hashed from calls made
  as today's for that purpose alone, was the alternative; it would keep a second
  writer of the calls for a hash.
- **Where Decided 4 excepts a Monte Carlo request, it is paired by what it is,
  not by its digest.** A changed `alterparam` value changes the request's bytes,
  and with them its digest, which is its file's name, its session's digest in
  the plan, the plan's lists of seen requests, and the digest and the members of
  any session that the merge makes of several (ledare/spec/merge/lib.rs keys
  requests by digest). So at steps 4 and 7 the comparison:
  - pairs each simulation before and after by its invocation's id, a spec's
    `<test>/<index>/<measure>/<sample>` or a sign-off entry's, its stage and its
    position among the stage's simulations;
  - holds a pair's requests to the same deck once each dealt value, the number
    of each `alterparam` line of a dealt parameter, is left out, and to the same
    outputs and spiceinit: a pair that differs anywhere else fails;
  - holds the pair's sessions' plans to the same fields but the digest, their
    shared lengths and seams the same once the dealt values' characters are left
    out of the count;
  - holds the plan's seen requests and its sessions of several to the same lists
    once each digest is replaced by its pair's: the same members in the
    pairing's order, the same shared outputs. A member's place in a session of
    several may move, as the merge orders by digest, and with it the names of
    its outputs there; the comparison follows the pairing, not the place;
  - counts the pairs that differ, by pool, for the MR's report. A request that
    isn't a Monte Carlo sample's that deals mismatch has no exception.
- **No solver action runs,** shown so: at the base commit, build every pool with
  a disk cache of the run's own (`--disk_cache=<dir>`); at the changed commit,
  build them again against that cache, from the same checkout path, with the
  same Bazel, the same `.bazelrc` and flags, and so the same configuration and
  output paths, with `--execution_log_json_file`; the log then holds no
  `LedareSimulate` action that ran, each a cache hit
  ([simulations.md, Measuring a pool](../simulations.md#measuring-a-pool)). It
  holds only where everything else of a solver action's key is as it was, which
  each step's MR states that it left alone: the pool's package, name and
  directories, each request's path, the copies of the models, the kernel's
  closure (`//ledare/sim:kernel_closure_test`) and the action's environment
  (specs.md, "The runner's pool is the Python pool's rounds, ..."). At steps 4
  and 7, where Decided 4 excepts a Monte Carlo request, the sessions that hold a
  request whose pair the pairing found changed, a session of several that holds
  one among them, do run: the log's `LedareSimulate` actions that ran are those
  sessions' and no others, and an action that ran for any other session fails
  the gate.

0. **Measure, and build the gate.** What this proposal didn't measure, on three
   pools, the OTA's, the StrongARM's and the current DAC's, before layout and
   after: a type's action's time, split between the type and the deck
   compilation; the size of each round's calls and extractions; what Python
   spends making arrays of a decoded result of a transient. And the gate's tool:
   a manual target that lists each pool's stages' plans and requests by digest,
   so that two commits compare. Gate: the figures in the MR's description, and
   the tool run on main against itself.

1. **The plan as a message, and the deck compilation as a program, in Python.**
   protocol.proto gains the plan's messages; program.py writes plans and
   compiles nothing; a program of the framework's compiles them, with today's
   functions; the pool's rule gains its action; `data_run`, measured.py and the
   tests compile through its function. The types' sources don't change: a type
   still plans the simulator's analyses, which program.py writes down. Gate: the
   solver gate, and stronger, each round's gathered plan and each merged plan
   the same bytes, identity and all; each call's `PlannedSimulation` the same
   bytes as the type's program wrote it, across the process boundary; every spec
   report the same bytes.

2. **The results decoded, by the runner.** `AnalysisResult` holds the decoded
   message; results.rs decodes with `raw_plot`, given the lookup of each
   simulation's nets, ground, sources and probes, which this step introduces
   inside the runner, with the probes' walk in Rust, held to `probed`, and
   passes through `advances`, `extractions`, the spec view's `Show` calls and
   the standalone callers (`data_run`, measured.py); `Result` reads the message.
   The lookup is in no plan and in no first-round call. The four tests that
   write raw plots write messages. Tests of the decoder: a ground's voltage,
   which no vector holds and the API gives as zeros; a vector that the lookup
   names and the plot lacks, refused, and a net that the simulation didn't save,
   the reader's `KeyError`; a noise analysis's result, its two spectra decoded
   and none of the fixture's voltages or currents expected of it; and a probe
   inside an extracted block, by the node that the extraction keeps its
   schematic's name on, at more than one level. Gate: the solver gate, the
   plans' identities the same; every spec report and every spec view's figures
   the same bytes; the decoder held to rawfile.py on ngspice's own plots, as
   `raw_plot_test` holds `raw_plot`.

3. **The fixture view, and the types on the API.** Two or three MRs: the view's
   message and the runner's making of it, from step 2's lookup and its walk;
   measurement_type.py's own analyses, `Fixture` and `Result`, and the 26 types
   and 3 shared modules moved, the library's then the blocks'; the fixtures, the
   PDK and each call's condition moved out of a type's calls into the
   compilation's inputs, which the runner writes and the deck compiler joins by
   the call's id; and the purity test's allowlist narrowed. `plan` and `advance`
   lose their condition in the 26 types and the interface (Decided 1). The API
   becomes the package `ledare/spec/measurements` alone, with its allowlist test
   and that test's `expected` self-test (Decided 7): measurement_type.py, the
   program's loop, figure.py, the harness and ledare/analysis.py, on the
   quantity library; the library's types and shared modules move to
   `ledare/spec/measurements/library`, and the deck compiler's Python and
   measured.py to `ledare/spec/measurements/framework` (Decided 10), in the MR
   that edits the types' imports. measurement.bzl's load visibility becomes
   public, and the macro depends on the API's library alone.
   `programs_spec_test` stays on the generated programs, narrowed. The first
   round's inputs change here, and so each spec pool's identity, which stays the
   hash of all of them, the compilation's inputs included: once for each MR that
   changes them, so once if the views' arrival and the fixtures', the PDK's and
   the conditions' move land in one MR, and twice if they land apart, which is
   allowed, as an identity's change reruns planning, merging and reports and no
   simulation. Each such MR's description says that it changes the identity.
   Gate: the solver gate, its plans compared without their identity; every
   report the same bytes; the API's allowlist test and its self-test, and the
   programs' check, green in `bazel test //...`; a type declared in a package
   outside `USERS` builds, and its generated purity test passes; and
   `bazel query` shows, among a type's program's Python of the main repository,
   only the type's own files, the library's shared modules, the API's and
   quantity.py.

4. **The deck compiler in Rust.** A crate in ledare/sim, behind the deck
   compiler's files: the netlister, the SPICE writer, the deck, the mismatch
   dealing, the gradient's shifts, the stress and the read-back's commands.
   Several MRs, detailed before it starts, as each part of layout_in_rust was:
   the crate, part by part, each held to the Python by a comparison target for
   each check, tagged manual, that runs both on the pool's own calls; then the
   swap of the action's program; then `data_run`'s and measured.py's. What the
   port must reproduce, found so far:

   - a float's spelling in a deck, Python's `repr`, which `float_repr` gives
     (cpython_shaped_helpers.md, Open question 1). Decided 4's principle isn't
     extended to it: another spelling would simulate every pool again;
   - a Monte Carlo sample's dealt values, by their definition and not by
     CPython's bits (Decided 4). mismatch.py hashes the seed and the unit with
     BLAKE2b, takes `statistics.NormalDist.inv_cdf` of it, sums a device's units
     with `math.fsum`, divides by the square root of their number and rounds to
     12 significant digits, and the deck writes that value's `repr` in an
     `alterparam` line. The Rust keeps all of it but the inverse normal, which
     is Rust's own and no translation of CPython's: written independently from
     the published algorithm, it carries no notice; a third-party crate's keeps
     that crate's own licence's obligations, which the MR that adds it records
     as any dependency's. None of the rest needs CPython's code. BLAKE2b is a
     standard hash. The sum is an independently written, correctly rounded sum
     of the units' values: `math.fsum` is that too, but for a difference of one
     bit that Python's documentation allows on builds that round twice, so this
     proposal doesn't state their equality as a guarantee (they agreed on
     200,000 random lists of 1 to 64 values, tried on one machine's Python). The
     square root, the division, the decimal of 12 digits and its reading back
     are each correctly rounded in both languages. Whether all of it gives the
     Python's values on Ledare's own inputs is what step 4's comparison of the
     decks shows, and any difference that it finds, from the sum as from the
     inverse, falls under Decided 4's exception;
   - a testbench's name, its content's hash, which the crate `circuit` has
     (canonical.rs);
   - an extracted netlist's text, read by the grammar that the crate `circuit`
     has (external_spice.rs);
   - the lengths that a plan records in characters, as merging counts them.

   Step 4 also measures the Rust deck compiler's time, and with it revisits
   whether it stays its own action for each type and round (Decided 3), and
   moves the messages with the crate if it lives in ledare/sim (Decided 6).

   What step 4 adds is named for what it does from the start (Decided 9): the
   crate, its program, its messages, the rule's attribute and its action's
   mnemonic say "compile", as step 1's Python program and its action,
   `LedareMeasurementCompile`, do.

   Gate: the solver gate with one exception, which the lead grants by Decided 4:
   a Monte Carlo request whose dealt `alterparam` values differ simulates once
   more. Every other request is the same bytes, and the excepted ones are paired
   and compared as the gate says, their plans' derived digests and sessions with
   them. Before the swap each comparison target is green on every check. The
   MR's description reports, by pool, how many Monte Carlo requests changed, and
   from the re-run which reported figures moved and by how much.

5. **Delete what is then unused of the types' side:** protocol.py's deck
   compilation and raw reading, and the Python deck compiler, with the names
   that only they keep, program.py's `lowered_from` among them; `Lowered`,
   `_Simulator.lowered` and `Simulation.lowered`, which sign-off's measuring
   still calls, go at step 8. Gate: the solver gate; nothing imports the
   netlister or the SPICE writer but ledare/sim itself, the simulator's own
   tests, sign-off's measuring, which step 7 ports, and
   ledare/layout/dummies.py, which writes the LVS reference deck with
   `spice_writer.subcircuits` and which step 8 moves.

6. **Detail step 7,** as a section here, into its MRs, as step 4's are, from
   what steps 1 to 4 taught: the crates and their order; each fixture
   generator's move; where the passive units' estimates are read; and, of
   sign-off's test fixtures' Python specs (Decided 8), each fixture by name:
   which become `.spec` files, which can't and why, and how those exceptions
   give the Rust planners their testbenches.

7. **Sign-off's own measurements, their planners and their readings in Rust.**
   Several MRs. The transformations on the crate `circuit`; the four
   measurements' planning and reading; the three planners, their testbenches
   from `spec_fixtures`, the calibration's on the symmetry crate's comparison,
   setting `session_seeds` and `device_currents`; the two readings' actions; the
   sweep and the fixtures' generators onto the programs; then the swap of each
   pool's programs. Gate:

   - the solver gate for the sign-off pools: each of the calibration's three
     stages' requests on both PDKs, its 32-seed sessions among them, each DC
     state's and activity's requests, and the channels' decks, all the same
     bytes; each pool's identity changed once;

   - but for Decided 4's exception, which reaches sign-off here and not at step
     4: the calibration's last stage deals each unit's mismatch, and its deck
     compilation becomes Rust in this step, so its Monte Carlo requests whose
     dealt values differ, for the inverse normal or for the sum, simulate once
     more. Those requests are compared as the solver gate's pairing compares
     them: paired by what they are, each dealt value left out, and the rest of
     each request and the plan's derived fields held. The MR reports how many
     changed and which of the calibration's spreads, and of the symmetry
     reports' figures, moved, and by how much;

   - each check's readings file (layout_in_rust's step 16c) the same bytes, and
     every sign-off report the same bytes, but for what that re-run moves, which
     the MR lists;

   - calibration_test.py's cases of behaviour that lives on are the Rust port's
     tests, not deleted with `batch` and `main`. Case by case:

     - `test_requests_are_deduplicated_and_comparisons_are_unchanged`: ported;
     - `test_declared_and_serial_calibration_requests_match` and
       `test_sky130_sessions_stay_in_one_action`: ported as the declared
       requests' sessions of seeds, 32 a session where the PDK batches, both
       kinds of unit, and an incomplete last session; the serial run they
       compare against goes with `batch`;
     - `test_no_operating_point_and_off_groups_need_no_samples`: ported;
     - `test_incomplete_stale_and_misassigned_samples_fail`: ported as the
       reduction's refusals of a missing, duplicate, misassigned or extra
       sample, a stale plan and another circuit's plan; the batches'
       coordinates, missing or duplicate batch, go with `batch`;
     - `test_capacitors_units_without_an_operating_point` and
       `test_capacitors_in_series_plan_no_units`: ported;
     - `test_the_specs_declarations_are_read_of_its_class`, whose two outcomes
       stay apart: a block without a spec still plans its capacitors' units,
       ported; and a spec that the planner can't read hooks of is refused, not
       planned as for a block without a spec. The planner reads the hooks from
       `spec_fixtures`, by Decided 8's `.spec` fixture or its exception, so the
       Python case, an object of a class that isn't a `Spec`, has no Rust
       counterpart, and the port's case is a spec whose hooks `spec_fixtures`
       refuses, with that refusal's words;
     - `test_simulator_errors_fail_the_action`: ported as a session's failure in
       the pool failing the calibration's stage with the solver's words;
     - `test_only_this_batchs_samples_are_simulated`: deleted with `batch`, as a
       pool's session is simulated once by its own action.

     The reduction stays in the samples' original order, as verification.md's
     "In-process symmetry calibrations start sessions before siblings only when
     parallel ...; ... and always reduce by original sample index." decides;
     what goes of that entry is the Python's scheduling.

8. **Delete the Python that nothing runs,** each after the move that frees it.
   The moves first:

   - **ledare/layout/dummies.py**'s `netlist`, the LVS reference deck, which the
     sweep reaches through `verified.extract_verified`: it calls
     `spice_writer.subcircuits`. It takes the subcircuits from the deck
     compiler's crate, as bytes, before spice_writer.py goes.
   - **data_run.py**'s `simulator._ngspice`, which finds ngspice in the
     runfiles: it moves to kernel.py, which stays.
   - **spec.py and data_spec.py** import `Tran`, for an activity's transient: an
     `Activity` holds its step, its stop and its greatest step as numbers.
   - **ledare/pdk/conformance_test.py** calls `_Simulator.request`, `.op` and
     `.run`: it compiles through the deck compiler's function and simulates
     through the kernel, as measured.py does from step 1.

   Then the deletions. Of ledare/sim: simulator.py's deck and its `_Simulator`,
   netlister.py, spice_writer.py, rawfile.py and what only they import, with
   their tests moved to the crates' or deleted with what they test. Of sign-off:
   the measuring that step 7 replaced
   ([Sign-off's measuring](#sign-offs-measuring)). Of ledare/spec: bench.py,
   whose only users are preparation.py and the three measurements, and
   preparation.py's catalog, planning and reading. What stays, and why:

   - `kernel.execute` and session_cache.py, for in-process callers, and the
     conformance tests, on the deck compiler: a later proposal for ledare/sim
     finds them.
   - `preparation.merge` and `check_read_back`, which data_run.py calls for a
     sweep's rounds and a block's test, until they go through the runner's
     crate, which has both (the merge tool, readback.rs).
   - spec.py's `Spec` and data_spec.py's class of a spec of data. No check's
     planner reads their hooks after step 7, but others import them:
     ledare/requirements.py and parameters_library.py, for the requirements'
     message; block_spec.py, which loads the class by its reference;
     children.py, whose `benches` builds each DC state's and activity's
     testbench for the children test and the sweep; the sweep;
     sampling_error.py, for `Estimate`, and through it the PDKs' conformance
     tests; three blocks' characterization scripts; and whichever of sign-off's
     test fixtures' Python specs Decided 8 leaves. They are ledare/spec's
     proposal's.
   - pool.py, pool_measuring.py and programs.py, by which the sweep and the
     tests launch the checks' Rust programs, without their binding to benches
     (pool_simulations.py goes).

   This proposal moves to `proposals/done`.

Each step that changes a guide changes it in the same MR:
[measurement_types.md](../measurement_types.md) at steps 1 to 3, and
[simulations.md](../simulations.md) at steps 1, 2 and 7.

## The audit

For each file: what it imports of ledare/sim, ledare/schematic and
ledare/circuit; what it reads of its fixture beyond the names that its roles
bind; what it reads of its results; whether it searches; and whether the plan,
the view and the results above cover it. "Through gain.py" and "through
comparator.py" mean that the type calls the shared module, whose row says what
that reads.

### Ledare's library

| Type | Imports | Plans | Reads of the fixture | Reads of the results | Searches | Covered |
| -- | -- | -- | -- | -- | -- | -- |
| AmplifierOffset | `Op` | `Op` | nothing | `scalar_v` | no | yes |
| OperatingPoint | `Op` | `Op`, probes | a probe's instances and net | `scalar_v`, with `inside`; `scalar_i` | no | yes |
| OpenLoopResponse | none; through gain.py | `Ac` | through gain.py | through gain.py | no | yes |
| LoopGain | none; through gain.py | `Ac` | through gain.py | through gain.py | no | yes |
| LowPassResponse | none; through gain.py | `Ac` | through gain.py | through gain.py | no | yes |
| DifferentialLowPassResponse | none; through gain.py | `Ac` | two sources' AC magnitude and phase | complex `v` of two nets, `x` | no | yes |
| EnergyPerCycle | `Tran` | `Tran` | nothing | `i`, `x` | no | yes |
| SwitchedCapacitorStep | `Tran` | `Tran`; a drive of DC and points | nothing | `v`, `x` | no | yes |
| OutputNoise | `Noise` | `Noise` | a source's AC magnitude | `onoise`, `inoise`, `x` | no | yes |
| SweptOffset | `Dc` | `Dc` | a source's DC level | `v`, `x` | no | yes |
| InputRecovery | `Tran`; `circuit_pb2`, for `SourceValue`'s name | `Tran`, probes; two drives of DC, AC, phase and points | two sources' DC level, AC magnitude and phase; a probe's instances and net | `v`, with `inside`; `x` | no | yes |
| LogicTransfer | `Dc` | `Dc` | nothing | `v`, `x` | no | yes |
| PropagationDelay | `Tran` | `Tran` | nothing | `v`, `x` | no | yes |
| ComparatorCycles | none; through comparator.py | `Tran`, probes; two drives | through comparator.py | through comparator.py | no | yes |
| ComparatorOffset | none; through comparator.py | `Tran`; two drives | through comparator.py | through comparator.py | no | yes |
| RegenerationOffset | none; through comparator.py | `Tran`; two drives, each stage | through comparator.py | through comparator.py; its state | yes, 4 stages at most | yes |

### The blocks' types

| Type | Imports | Plans | Reads of the fixture | Reads of the results | Searches | Covered |
| -- | -- | -- | -- | -- | -- | -- |
| ConverterPeriod (buck_stage) | `Tran`, `Result`; `circuit_pb2`, for `Port.GROUND` | `Tran` | the testbench's ground, from `fixture.testbench.module.ports`; sources' terminals' nets | `v`, `i`, `x`; the `KeyError` of a net that wasn't saved | no | yes, with `Fixture.ground` and `Source.p`, `n` |
| CapacitorWeights (cdac) | `Ac` | `Ac` | sources' AC magnitude and phase | complex `i` | no | yes |
| CodeTransfer (current_dac) | `Op` | an `Op` for each code, each with drives of DC | a source's DC level | `scalar_i`, `scalar_v` | no | yes |
| CodeTransition (current_dac) | `Op`, `Tran` | an `Op` and a `Tran`, in two simulations; drives of DC and points | a source's DC level, through CodeTransfer's functions | `i`, `scalar_i`, `v`, `x` | no | yes |
| OutputCompliance (mirror_bank) | `Dc` | `Dc` | the net at each ammeter's `n`, through OutputRatios' function | `i`, `x` | no | yes, with `Source.n` |
| OutputRatios (mirror_bank) | `Op` | `Op` | the net at each ammeter's `n` | `scalar_i`, `scalar_v` | no | yes, with `Source.n` |
| OutputStep (mirror_bank) | `Tran` | `Tran`; a drive of DC and points | the net at each ammeter's `n`; a source's DC level | `i`, `v`, `x` | no | yes, with `Source.n` |
| AmplifierSwing (ota) | `Dc` | `Dc` | a source's DC level | `v`, `x` | no | yes |
| InputCapacitance (rc_lowpass) | `Ac` | `Ac` | a source's AC magnitude and phase | complex `i` | no | yes |
| DecisionThreshold (strongarm) | `Result`; `circuit_pb2`, for `Port.GROUND`; through comparator.py | `Tran`; two drives, each stage, the last stage two simulations | the testbench's ground, from `fixture.testbench.module.ports`; two sources' terminals' nets and DC levels | `v`, `x`; its state | yes, 3 stages at most | yes, with `Fixture.ground` and `Source.p`, `n` |

### The shared modules and the test fixtures

| File | Imports | Reads of the fixture | Reads of the results | Covered |
| -- | -- | -- | -- | -- |
| gain.py | `Ac` | a source's AC magnitude and phase | complex `v`, `x` | yes |
| comparator.py | `Tran`, `Result` | the clock's pulse: its levels, delay, edges, width and period; the supply's and the inputs' DC levels; a probe's instances and net | `v`, with `inside`; `i`; `x` | yes |
| figure.py | nothing of the three | nothing | nothing: it builds a figure from arrays | yes |
| measurement_type.py | `Analysis`, `Result`, `SimulationError` and `probed` of ledare/sim/simulator.py; `parts` and `Block` of ledare/schematic; `circuit_pb2`; `pdk_pb2` | it is the interface: `Fixture.testbench`, a `Block`, and `Fixture.pdk` | it gives `Results` | it is what step 3 rewrites |
| testdata/impure.py, impure_data.py | `Op` | nothing | nothing | yes |
| testdata/carrier.py, environment.py, data_environment.py, deep_environment.py | nothing of the three | nothing | nothing | yes |

Beside the three packages, 13 files import ledare/analysis.py, 160 lines of
numpy: crossings, settling and the like. It reads arrays and stays as it is.

### Counts

Of the 36 files:

- **Imports.** 24 import ledare/sim: 19 types, 3 shared modules and 2 test
  fixtures. All import from ledare/sim/simulator.py alone, and only the five
  analyses and `Result`, but measurement_type.py, which also imports `Analysis`,
  `SimulationError` and `probed`. 4 import `circuit_pb2`: two for `Port.GROUND`,
  one for `SourceValue`'s name, and measurement_type.py. 1 imports
  ledare/schematic and `pdk_pb2`: measurement_type.py.

Of the 26 types:

- **Analyses.** 5 plan `Op`, 4 `Dc`, 6 `Ac`, 11 `Tran` and 1 `Noise`; one plans
  two kinds. None plans `Op(sources=...)`. 6 state a transient's integration
  method.
- **Probes.** 3 save probes.
- **Drives.** 9 drive sources: 1 with DC alone, 7 with DC and piecewise linear
  points, 1 with DC, AC and points. None drives a pulse or a sine.
- **Several simulations in a plan.** 3: CodeTransfer, CodeTransition and
  DecisionThreshold's last stage.
- **Searches.** 2: RegenerationOffset and DecisionThreshold.
- **Shows.** 21 have `show`; 5 don't.
- **The condition.** 0 read a field of it.
- **The fixture, beyond role names.** 10 read a source's DC level; 8 a source's
  AC magnitude or phase; 4 a pulse; 5 the names of the nets at a source's
  terminals, 3 of them those nets' voltages too; 2 the testbench's ground, the
  only 2 that touch `Fixture.testbench`; 3 resolve a probe. 5 read nothing but
  that their roles' names exist.
- **The results.** All read through `v`, `i`, `scalar_v`, `scalar_i`, `x`,
  `onoise` and `inoise`. 6 read complex values, an AC analysis's. 0 read
  `Result.plot`, a vector by ngspice's name, the operating point's device
  quantities or a noise analysis's totals.
- **Covered.** 26 of 26 by the plan, the view and the results above. 5 need the
  view's `Source.p` and `n`, and 2 of them `Fixture.ground`.

Of sign-off's 4 measurements: 0 are covered as measurement types, for the three
reasons in [Sign-off's own measurements](#sign-offs-own-measurements); 4 are
covered by the deck compiler's input, 2 as it is, the calibration with its
session's seeds in the condition and the channels' with the plan's
`device_currents`; 2 search.

### Sign-off's measuring

What step 7 ports, measured at `1832d75a7`. The build runs five Python programs
for a block's sign-off pools (ledare/ledare.bzl, ledare/spec/simulation.bzl):
three planners, `//ledare/signoff/electromigration:plan`,
`//ledare/signoff/hot_carriers:hot_carriers_plan` and
`//ledare/signoff/symmetry:plan`, and two readings' actions,
`//ledare/signoff:pool_readings` and `//ledare/signoff/symmetry:read`. Their
closure, by
`bazel query --noimplicit_deps 'kind("source file", deps(<the five>))'`, is 84
Python files of the main repository, 23,335 lines:

| Package | Files | Lines |
| -- | -- | -- |
| ledare/signoff | 26 | 5,811 |
| ledare/sim | 11 | 4,613 |
| ledare/circuit | 8 | 2,816 |
| ledare/spec | 6 | 2,722 |
| ledare/layout | 11 | 2,715 |
| ledare/pdk | 9 | 1,660 |
| ledare/schematic | 3 | 1,655 |
| ledare/quantity | 1 | 361 |
| ledare, at its top | 9 | 982 |

A spec of data's class, ledare/spec/data_spec.py (439 lines), isn't among them:
a program imports it by its reference when it runs.

Sign-off's 26, with their users found by `grep` of the imports of every Python
file but tests under ledare, blocks and framework_tests:

| File | Lines | What it is | Used beyond these 26 by | At step 7 |
| -- | -- | -- | -- | -- |
| symmetry/operating_point.py | 709 | the testbench transformations, their readers, the in-process calibration | the sweep, channels.py's and simulation.py's callers, three fixtures' generators | ported; its in-process paths deleted |
| symmetry/calibration.py | 563 | the calibration's measurement, plan and reduction | plan.py and read.py alone | ported |
| electromigration/simulation.py | 457 | the DC states' and activities' terminals, the use's conditions | the sweep, three fixtures' generators | ported |
| channels.py | 266 | the activities' channels | hot_carriers_plan.py, pool_readings.py | ported |
| symmetry/plan.py, electromigration/plan.py, hot_carriers/hot_carriers_plan.py | 137, 124, 107 | the planners | the build's rules | ported |
| pool_readings.py, symmetry/read.py | 674, 149 | the readings' actions | the build's rules; six fixtures' generators (`of_spec`) | ported |
| pool_simulations.py | 53 | the pool bound to its benches | pool_readings.py alone | deleted |
| readings.py, symmetry/symmetry_readings.py, hot_carriers/channel_readings.py, channel_values.py | 442, 295, 161, 33 | how the readings' messages are written from Python values | the sweep, the fixtures' generators, the checks' launchers | the writing ported; what the sweep and tests read of a file stays while they are Python |
| electromigration/entering.py, at.py, shapes.py, limits.py, `__init__.py` | 114, 22, 137, 129, 44 | a period's window, a reading's key, the cells' shapes, the limits | the checks' launchers, fixtures | what the planners and readings use ported; entering.rs exists |
| symmetry/symmetry_program.py, mirror.py, mirror_rules.py, taken.py | 268, 318, 51, 36 | the planner's run of the check's program, and the estimates that a block takes | the sweep, group_comparisons.py | `planned` and its callbacks deleted; the sweep's launcher stays |
| pool.py, pool_measuring.py, programs.py | 129, 123, 270 | the launchers of the checks' Rust programs for a sweep and a test | six checks' launchers, the sweep | stay, without `Simulations` |

Beside them, ledare/pdk/estimates.py (238 lines), whose `dealt` the calibration
calls, is also ledare/spec/dut's and the sweep's.

**The cell model.** 11 of the 84 are ledare/layout's: cell.py, geometry.py,
tech.py, indexing.py, connectivity.py, fingers.py, passive_shapes.py,
spacing.py, extracted_marks.py, names.py and native_ports.py. The planners and
the readings read little of them: `Tech`, for the limits that cover a use's
temperature (electromigration/plan.py, hot_carriers_plan.py, pool_readings.py,
readings.py), `extracted_marks.naming_error` (symmetry/plan.py, read.py) and
`Cell` in a launcher's arguments (pool.py).

"The cell model's importers" here are the files that this command lists, 36 of
them, the count that cpython_shaped_helpers.md gives for ledare/signoff:

```sh
find ledare/signoff -name '*.py' ! -name '*_test.py' | xargs grep -lE \
  '^from ledare\.layout(\.(cell|geometry|tech))? import .*\b(Cell|Tech|cell|geometry|tech|Rect|Shape|Pin|Transform|_core)\b|^from ledare\.layout\.(cell|geometry|tech|_core) import|ledare\.layout import .*_core'
```

That is, an import of cell.py, geometry.py, tech.py or `_core`, by a module's or
a name's import; an import of another module of ledare/layout, as
`extracted_marks`, doesn't count. 8 of the 36 are in the five programs' closure:

- electromigration/plan.py, hot_carriers/hot_carriers_plan.py,
  electromigration/simulation.py and pool_readings.py, which step 7 ports, so
  that they stop importing it;
- readings.py and electromigration/shapes.py, whose writing of the readings is
  ported, and which keep Python that the sweep, the fixtures and the launchers
  read, `Tech` with it;
- pool.py and pool_measuring.py, the launchers, which stay.

So step 7 ends 4 of the 36, and the build's own use of the cell model in
sign-off's pools; the other 32 are fixtures' generators, launchers, tools and
those four.

**Not verified:** which of each file's functions the sweep and the tests still
call after step 7, function by function; step 6 lists them.

## How it relates to other work

- **layout_in_rust's Decided 1** makes measurement types Python for good, and
  its "What stays Python" leaves ledare/spec and ledare/sim to later proposals.
  This is the first of them, for the part of both that a type touches.
- **layout_in_rust's Decided 16** keeps the pool's planning, its benches and the
  reading of its results Python, ledare/spec's and ledare/sim's, "until their
  proposal": "the lowering of a testbench to a deck, the raw plots, the plan's
  identity and the spec built from the block's generator are theirs". This
  proposal is that proposal, and Decided 16 ends for sign-off's benches, their
  planners and their readings' actions at step 7, where they become Rust. What a
  check's Rust reads is still a file of what it reads, its readings (step 16c),
  now written by a Rust program. Its bytes are the same but where the
  re-simulation that Decided 4 accepts moves a figure of the symmetry
  calibration's, which step 7's MR lists. The spec's class that Python builds
  stays for its other readers (step 8).
- **The Python cell model.** layout_in_rust's "What stays open" names the cell
  model's users that keep it: "sign-off's Python planners and readings, the
  blocks' under-test descriptions and the table launchers". Step 7 takes the
  first of the three, as the build runs them: 4 of sign-off's 36 importers stop
  importing it ([Sign-off's measuring](#sign-offs-measuring) lists them). It
  doesn't port the cell model: the blocks' under-test descriptions
  (ledare/spec/dut), the launchers, the fixtures and the sweep still read it.
  [cpython_shaped_helpers.md](cpython_shaped_helpers.md)'s Open question 3 says
  so now.
- **A later port of ledare/sim** starts from the deck compiler's files: what to
  simulate (a fixture, a condition, a plan) in, a request and its session's plan
  out. After step 8 what is left of ledare/sim's Python is the in-process
  kernel's wrapper and its cache.
- **[cpython_shaped_helpers.md](cpython_shaped_helpers.md)** asks whether Ledare
  spells a float as Python's `repr` does (its Open question 1). A deck's numbers
  are spelled so, and a deck's bytes are a solver action's key, so the Rust deck
  compiler is a user of `float_repr` for as long as the pools' results are to
  stay cached.

## Decisions to revise

A proposal isn't a decision. Each entry below would be edited in the step that
makes it untrue.

In [specs.md, Measurement types](../decisions/specs.md#measurement-types):

- "`MeasurementType` is an interface: ...", at steps 1 and 3: a plan is data,
  its analyses the API's own; the deck compiler, not the type's, compiles from a
  fixture that no type sees; `Op(sources=...)` isn't a type's to plan; and
  `plan(parameters, fixture)` and `advance(parameters, fixture, results)` take
  no condition (Decided 1), so its sentences on the condition that a plan is
  given, and its rejected "the condition given to `extract`", are rewritten for
  all three calls.
- "A measurement type is a program of its own, ...", at steps 1 and 2: a plan's
  response holds plans, and the deck compiler writes the `PlannedSimulation`; an
  extraction's request holds decoded results. Its rejected alternative, "the
  type's analyses as the response, which the runner lowers", becomes the
  decision, a program of the framework's compiling them. And at step 3, its
  clause that a type's program carries `//ledare/spec:conditions` and not the
  spec library, which `programs_spec_test` holds: a type's program carries
  neither, nor anything else of Ledare's but the API, the quantity library and
  generated messages (Decided 7). `programs_spec_test` stays, on the generated
  programs, with more that it forbids, and the API's allowlist test stands
  beside it. And that `ledare_measurement` is loaded from anywhere.
- "A simulation drives its fixture's sources otherwise than the fixture only by
  its drives, ...", at step 1: the drives cross the protocol, in the plan, and
  the deck compiler applies them. Its rejected "the drives in the protocol"
  becomes the decision.
- "What a type sees of its fixture is the testbench as built, ...", at step 3: a
  type sees a view; the package and the annotations cross to the deck
  compilation.
- "A condition crosses as every field of `Condition`, ...", at step 3: to the
  deck compilation alone, as no type is given one (Decided 1); and at step 7,
  with the seeds of a sample's session.
- "A type's roles are the fields of its parameters message ...", at step 3: the
  runner resolves a probe, not `Fixture.probe` through the simulator.
- "A type's modules are block code, which its purity test holds, ...", at step
  3: what a type may import, the API's package, generated messages and what
  Ledare's types share; and that the API itself is held, by its allowlist test,
  to nothing of Ledare's but generated messages and the quantity library
  (Decided 7).
- "A measurement type shows the figure that it judges, ...", at step 2: what
  `show` is given.

In [specs.md, The runner](../decisions/specs.md#the-runner):

- "The runner plans a spec check as calls on its types' programs: ...", at steps
  1 and 3: the deck compiler's action, and the fixtures in a file of their own.
- "The runner's pool is the Python pool's rounds, ...", at step 1: what `gather`
  reads. And at step 3, its clause that a plan's identity is the hash of the
  first round's calls: it is the hash of the first round's inputs, the calls,
  which then hold the views, and the compilation's inputs, which hold the
  fixtures, the PDK and the conditions, so each spec pool's identity changes
  once for each of step 3's MRs that changes them.
- "Every session's result reaches a search's advance or an extraction after what
  it read back ...", at step 2: and decoded.
- [The format of benches and specs](../decisions/specs.md#the-format-of-benches-and-specs)'
  "A block's bench and spec are data, `<block>.bench` and `<spec>.spec`, which
  the runner checks; ...", at step 7, in two clauses: that "The sign-off checks'
  own measurements and their pool stay Python, bench.py and preparation.py",
  which become Rust; and where it names data_spec.py's class as how the checks
  reach a spec's hooks, which they then read from `spec_fixtures`.
- "The checks read a spec of data's DC states and activities through a spec's
  class that Python makes of it, ...", at step 7: the checks' planners and
  readings read the hooks from the crate `spec_fixtures` directly; the class
  stays for what else imports it (step 8).
- "A sweep runs a spec of data's tests through the runner's crate in process:
  ..." and "A block's test or script that measures beyond its spec ...", at
  steps 1 and 2: the deck compilation and the decoding in `data_run`.

In
[netlists_and_simulation.md](../decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel):

- "Bench measurements declare solver work before checks run.", at step 1: a
  type's program plans, and the deck compiler makes the requests.
- [The simulator](../decisions/netlists_and_simulation.md#the-simulator)'s
  "Mismatch is dealt by device: ...", at step 4: the inverse normal is Rust's
  own, so a sample's dealt values are no longer CPython's to the last digit
  (Decided 4).
- "ngspice's raw plots are read for the tools by the crate `raw_plot` of
  ledare/sim, beside rawfile.py, ...", at steps 2 and 8: the runner reads them
  with it too, and rawfile.py goes.
- "Probes walk the circuit.", at step 3: the walk's second home, and at step 8
  its only one.
- "A spec check's simulations and reports are rules that read the block's
  LedareBlockInfo, ...", at step 1: the pool's actions.

In [verification.md](../decisions/verification.md), at step 7:

- [The symmetry test](../decisions/verification.md#the-symmetry-test)'s
  "Symmetry calibration uses fixed chunks of at least 32 seeds where the PDK
  batches Monte Carlo, ...": where the policy lives, the calibration's planner,
  which resolves each sample's session's seeds and gives them to the deck
  compilation in its condition, in place of a `Condition` subclass's
  `_session_size`.
- The same section's "The symmetry calibration is planned by the group
  comparison itself, the check's own, and reduced only from complete
  populations.": the planner links the comparison's crate, in place of the
  check's program run with `--plan` and Python's callbacks. It is the one
  decision that records layout_in_rust's Decided 16 by name (`grep` of
  docs/decisions), and that sentence goes.
- The same section's "In-process symmetry calibrations start sessions before
  siblings only when parallel and the population fits the simulator cache; ...":
  the in-process calibration goes, and the entry with it, or it is rewritten for
  how a sweep runs the planner's sessions.
- [Reports and their tests](../decisions/verification.md#reports-and-their-tests)'
  "The checks that read the electromigration check's pool, that check among
  them, share one pair of rules ...", and "A check that reads the
  electromigration check's pool has fixtures of what its program reads, ...":
  where they name the Python planner, the readings' action's program and the
  fixtures' generators that simulate in process.
- [The hot carrier check](../decisions/verification.md#the-hot-carrier-check)'s
  "A MOSFET at its class's least channel length that conducts at a high |V_DS|,
  ...", where it describes the channels' pool (signoff/channels.py): who owns
  the deck's option. Today the check adds `.options savecurrents_bsim4` to the
  request's text; then the plan states `device_currents` and the deck compiler
  writes the option, so that no caller edits a deck.

decisions.md's "Python for block code, ..." says that "the sign-off checks' own
measurements and pool, bench.py and preparation.py, are the checks', no bench
API for blocks": at step 8, that they are Rust, and bench.py gone.

[specs.md, Benches](../decisions/specs.md#benches)' "A bench holds its fixtures,
its preparations and its readers apart: ..." stands: it describes what the types
replaced. decisions.md's "Bench solver work is declared before checks run."
stands, and its "Python for block code, ..." but for the clause above.

## Decided

The lead's decisions of 2026-11-29, on the six questions that this proposal
asked, and four more of the same day.

01. **`plan` and `advance` take no condition: `plan(parameters, fixture)` and
    `advance(parameters, fixture, results)`.** None of the 26 types reads a
    field of the condition that it is given. Without it, a plan depends on what
    its bench states alone, as `extract` does already, and a type that needs a
    corner's value gets a parameter for it, which the bench's expression
    evaluates at each condition. It edits the 26 types' signatures and the
    interface's decision (step 3). *Rejected:* the condition kept, as data (a
    type could plan otherwise at a corner without its bench saying so).

02. **A source's value is circuit.proto's `SourceValue`, in the plan and in the
    view.** A drive is then the message that the deck compiler writes into the
    testbench, and a source's value in the view the one that the fixture's
    element holds. A type's program carries circuit.proto's generated messages,
    and no circuit code, which Decided 7 allows. *Rejected:* a message of the
    protocol's own (the deck compiler would convert, and a test would hold the
    two alike, for a name).

03. **The deck compilation stays its own program and action, for each type and
    round, until step 4 measures the Rust.** It keeps the types' caches apart,
    and step 4 revisits it with the Rust deck compiler's times. *Rejected, for
    now:* the deck compilation inside `spec_runner gather` (a round has an
    action fewer for each type, and any type's change of plan compiles the whole
    round again; cheap or not is what step 4 measures).

04. **A Monte Carlo sample's dealt values aren't held to CPython's bits:
    re-simulation is accepted rather than reproducing CPython's quirks.** The
    lead's words: "accept resimulation rather than keeping weirdness". The Rust
    deck compiler uses an inverse normal of Rust's own, no translation of
    CPython's `NormalDist.inv_cdf`, so it needs no notice of CPython's; one
    written independently has no obligation, and a third-party crate's keeps its
    own licence's. The Monte Carlo calls whose `alterparam` lines then differ
    simulate once more, a named exception to the solver gate, which this
    decision grants; step 4's gate is every other request the same bytes, and
    its MR reports, by pool, how many Monte Carlo requests changed and which
    reported figures moved, and by how much, from the re-run. The exception
    holds wherever a pool's deck compilation becomes Rust: the spec checks'
    pools at step 4, and the symmetry calibration's at step 7. The rest of the
    dealing's definition is kept, the BLAKE2b hash, the exactly rounded sum and
    the rounding to 12 significant digits, as none of it needs CPython's code:
    the sum is an independently written, correctly rounded one, whose parity
    with `math.fsum` on Ledare's inputs step 4's comparison of the decks shows,
    and a difference there falls under this decision too. Were one of them to
    need a translation, the same principle would apply. The principle isn't
    extended to a deck's float spelling, which is cpython_shaped_helpers.md's
    Open question 1, and whose change would simulate every pool again.
    *Rejected:* a translation of CPython's inverse normal (a quirk kept, under
    its licence's notice, to spare one re-simulation); the port held to the
    Python's `alterparam` text, the translation made only where it differs (the
    same quirk, kept by a test).

05. **Sign-off's own measurements don't become measurement types; step 7 ports
    them to Rust, with their planners and their readings' actions.** They are
    Ledare's code, not a block author's, so layout_in_rust's Decided 1 doesn't
    hold them in Python, and its Decided 16 ends for them at step 7. As types
    they would need an API that a block's types have no use for: a measurement
    that gives its own fixtures, a condition for each simulation, and device
    currents. *Rejected:* moving them onto the deck compilation and the decoding
    in Python first (Python written to be thrown away at their port); an API for
    a measurement's own fixtures (above).

06. **The plan's, the fixture's and the condition's messages stay in
    ledare/spec/measurements until step 4, and move with the crate if it lives
    in ledare/sim.** Moving them renames their packages, in Rust and in Python,
    and changes no byte on the wire, so it waits for the step that decides where
    the deck compilation lives. *Rejected:* moving them now (two renames if step
    4 chooses otherwise).

07. **The measurement API is self-contained: its Python uses nothing of Ledare's
    but proto-generated messages and the quantity library, and anyone may
    declare a measurement.** The lead's words: "numpy is ok. I just want it to
    use nothing else in Ledare"; "Anyone should be able to declare
    measurements."; and, of quantities, "I'd rather allow using the Quantity
    Python library. Quantity is a pretty important thing to be able to handle
    units properly, and I guess measurements need this." So the API may use
    `//ledare/quantity`: quantity.py, its `_quantity` extension, the crate, its
    protos and its registry. numpy, protobuf's runtime and Python's standard
    library are allowed. The API is measurement_type.py and the framework Python
    that a type's program carries to read and write the protocol, so that a
    type's program carries only the type's own code, the API, the quantity
    library, proto messages and numpy. Its library is public, and so is the
    macro that declares a type. It is enforced by a transitive allowlist test,
    taken at analysis through every attribute, in `bazel test //...`: every
    target of the main repository in the API's closure is a `proto_library`, its
    `py_proto_library`, the API's own, of the package `//ledare/quantity`, or
    build tooling that the test names with its reason; it fails if the quantity
    library gains a dependency on another package of Ledare's, and has an
    `expected` self-test. `programs_spec_test` stays beside it, on the generated
    programs. It lands at step 3 ([The Python API](#the-python-api)).
    *Rejected:* proto messages alone, with the runner giving each parameter in
    its field's unit (it would rewrite the types' 159 `value_in` calls, and
    leave results, and standalone callers that edit a call's parameters, without
    the library's conversions); a forbidden list for the API, `no_target_test`
    or `no_dependency_test` naming ledare/sim, ledare/schematic and
    ledare/circuit (it lets in any Ledare library that it doesn't name);
    restricted visibility of the API's library (it would limit who may declare a
    measurement, and anyone should be able to; and visibility bounds who uses a
    target, not what the target uses).

08. **Sign-off's test fixtures' Python specs become `.spec` files where that is
    possible without major hassle.** inverters.py, electromigration_fixtures.py,
    diode_bias_fixtures.py and signoff/testing.py declare Python `Spec` classes
    with `@operating_point` and `@activity`, which the Python planners read
    today; a Rust planner reads hooks from `spec_fixtures`, which reads a
    `.spec` file. As data, a fixture goes through the path that a block's spec
    goes through, and spec.py's hooks lose users. Step 6 lists each fixture:
    which convert, which can't and why, and how those exceptions give the Rust
    planners their testbenches. *Rejected:* every fixture converted whatever it
    costs (a fixture that states what a `.spec` can't, as a spec that is wrong
    on purpose, would bend the format for a test); none converted, the Rust
    planners' tests given testbenches another way throughout (two ways to a
    testbench, and the Python specs kept for good).

09. **The step is called deck compilation, not lowering.** The lead's words:
    "Would it be possible to not call it 'lowering'? That is overloaded with the
    layout concept", which is docs/lowering.md's and routing.md's "The
    lowering". In the simulation's sense it is "deck compilation", its program
    and crate "the deck compiler", and the verb "compile". What is new is named
    so from the start: the program, the crate, the messages, the rule and its
    action's mnemonic. The Python's existing names, `Lowered`,
    `_Simulator.lowered`, `Simulation.lowered` and `lowered_from`, keep theirs
    until steps 5 and 8 delete them, and a decision's entry that says "lowered"
    in this sense gets its new wording when its step edits it. *Rejected:*
    renaming the existing Python now (churn in code that is to be deleted);
    keeping the word (two meanings in one repository, of which the layout's is
    the older and the documented one).

10. **The API is the package `ledare/spec/measurements`, and what isn't the API
    moves below it:** Ledare's types to `ledare/spec/measurements/library`, and
    the deck compiler's Python and measured.py to
    `ledare/spec/measurements/framework`. The lead's words: "Since this is
    actually a public API, how about `ledare/spec/measurements` and instead put
    the non-API stuff (everything else) under a package/subdirectory under it?"
    A type's author then imports the API by the package's own name, and the
    protocol's messages, the harness and the macro keep their labels. The types'
    `.proto` files keep their package, so no request and no pool's identity
    changes; the move lands in the step 3 MR that edits the types' imports.
    *Rejected:* the API in a package below, `ledare/spec/measurements/api`,
    beside the types (the types' labels would stay, 156 references in 25 BUILD
    files outside the package, but the public API would sit under a subdirectory
    while Ledare's own types held the package's name).

## Not chosen

- **The deck compiler in Rust, bound into each type's program through an
  extension.** The type's program would still hold a testbench and a condition
  as Python values that Rust reads, which is what
  [cpython_shaped_helpers.md](cpython_shaped_helpers.md) plans the end of, and
  an edit of the netlister would still rerun every type's every call.
- **One deck compilation action a round,** for every type's plans. A round has
  fewer Python starts, and any type's change of plan compiles every type's calls
  again.
- **An action a simulation.** Each is cached alone, and a pool of thousands of
  calls gains as many actions, each almost all its start, as the planning
  batches were (netlists_and_simulation.md, "A stage of a pool plans in one
  action: ...").
- **The deck compilation inside the runner from the start.** It is Python until
  step 4, and the runner is Rust (Decided 3 says when that is looked at again).
- **Results by ngspice's names,** a list of vectors as the plot holds them. The
  decoder would need nothing of the fixture, and every type's reading would
  still spell `v(xdut.tail)`, a simulator's name, in Python.
- **Results decoded in Python first,** by a program of the framework's between
  the pool and the types, as the lead's order had it. A second Python start for
  each type's extraction, replaced one step later by a decoder that exists
  today.
- **The types moved onto the API before the plan and the results are data.** The
  API's own analyses would be converted back to the simulator's in the same
  process, and a type's program would carry ledare/sim as before.
- **Only the results that a type's roles bind.** Smaller requests, and three
  types read the voltages of nets that no role binds, at a source's terminals:
  ConverterPeriod, DecisionThreshold and OutputStep.
- **The view made by the type's program from the fixture.** The program would
  carry the circuit's messages, the PDK's descriptor and the probes' walk, most
  of what it carries today.
