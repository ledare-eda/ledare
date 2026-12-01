<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a measurement API for measurement types, the deck compilation a step of its own, and sign-off's measuring in Rust

Status: done on 2026-12-01: every step built, 0 to 8, step 3 in 3a to 3c, 4 in
4a to 4j, 5 in 5a to 5d, 7 in 7a to 7h, and 8 in 8a to 8d. The ledare/sim
changes included flat_devices.py (commit 0a6b525d8) and the read-back (commit
81d3d61c2), the last step to land ([The steps](#the-steps), 8). The deck
compiler, the runner's decoding of ngspice's plots, and sign-off's own
measurements, with their planners and their readings, are Rust; the measurement
types and their API stay Python (layout_in_rust's Decided 1), as do the
in-process drivers through which tests and sweeps run the Rust (data_run.py,
stages.py, local_pool.py). What it left is under
[What stays open](#what-stays-open). Proposed on 2026-11-29, with the lead's
answers the same day ([Decided](#decided)), it planned three things: what a
measurement type's program reads and writes, so that a type is a Python program
of data in and data out, on an API that uses nothing else of Ledare's; the
simulator's work, the compilation of a plan into a deck and the reading of
ngspice's plots, as steps of their own, which were then ported to Rust without
touching a type; and the port to Rust of the sign-off checks' own measurements,
their planners and their readings, which are Ledare's code and no block
author's. Step 4 changed no request, so nothing simulated again, and the deck
compilation stays its own action (decisions/specs.md, "The runner").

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
  ([layout_in_rust.md](layout_in_rust.md), Decided 1). While the deck compiler
  runs inside the type's process, it can't be ported without either embedding
  Python values in Rust or binding Rust into every type's program.
  [cpython_shaped_helpers.md](../cpython_shaped_helpers.md) lists what the first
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
   program is swapped: [layout_in_rust.md](layout_in_rust.md)'s "compare, then
   swap". The outputs are the same bytes but for the Monte Carlo requests that
   Decided 4 excepts, which are compared as [the solver gate](#the-steps) says.
   What the port must reproduce is in [step 4](#the-steps).

**What it reads of the condition.** Every field of the `Condition` message,
protocol.proto's until step 4a moved it to ledare/sim/compile/compile.proto
(Decided 6), as today: the corners, the temperature, the supply's scale and
class, a Monte Carlo sample and what varies, the swept dimensions, a gradient
and Ledare's estimates. The deck compiler turns them into the simulator's
settings, as `Condition._simulator` does.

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
  `//third_party/python:protobuf`, the alias of protobuf's runtime;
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
  (symmetry/operating_point.py) makes it at least 32 where the PDK batches. The
  `Condition` message (protocol.proto's, compile.proto's since step 4a) has no
  field for it, so a calibration compiled through today's message would write
  decks of 8 seeds: other decks, other outputs' names and other digests. So the
  deck compiler's condition gains the seeds of the sample's session,
  `session_seeds`, resolved by whoever plans, unset for a spec's calls, which
  keep the PDK's size and so their bytes. A list is chosen over a policy's name
  so that the deck compiler knows no check.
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

**The solver gate,** which steps 1 to 5 and 7 all pass, step 4 with the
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
  requests by digest). So at step 4 the comparison:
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
- **No solver action runs,** shown so: run both the base commit and the changed
  commit in **one checkout, one Bazel output base, and with the same Bazel
  flags** (warming the base build from `~/.cache/bazel-disk`), passing
  `--execution_log_json_file` on the changed run
  ([simulations.md, Comparing pools across commits](../../internal/simulations.md#comparing-pools-across-commits)).
  Because an unchanged action is satisfied by the local action cache and is
  absent from the log, any `LedareSimulate` entry in the log — whether executed
  or a disk-cache hit — means a solver action's key changed (or the flags
  differed). It holds only where everything else of a solver action's key is as
  it was, which each step's MR states that it left alone: the pool's package,
  name and directories, each request's path, the copies of the models, the
  kernel's closure (`//ledare/sim:kernel_closure_test`) and the action's
  environment (specs.md, "The runner's pool is the Python pool's rounds, ...").
  At step 4, where Decided 4 excepts a dealt Monte Carlo request, the gate
  itself captures a fresh `--execution_log_json_file` directly from the
  successful after-side `list --pairing` build, embeds the parsed
  `LedareSimulate` records in that listing tied to its Bazel invocation ID and
  queried pool inventory, derives the exact set of changed after-side
  `--request` paths
  (`<pool_output_prefix>mismatch_requests_<stage>/<digest>.binpb`, including
  every combined mismatch session that holds a changed member, never bare
  basenames), and requires **exact one-to-one multiplicity** — exactly one
  `LedareSimulate` entry per expected `--request` path, zero unexpected paths,
  zero missing paths and zero duplicates — while keeping each entry's cache
  status (`cacheHit`) so a changed key satisfied by disk cache is distinguished
  from an actual solver execution. Step 7 needs no such exception, so its
  comparison is strict
  ([Calibration's mismatch phase](#calibrations-mismatch-phase-why-the-strict-gate-is-enough)).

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
   Detailed into its MRs in
   [Step 4: the deck compiler in Rust](#step-4-the-deck-compiler-in-rust): the
   crate, part by part, each held to the Python by a comparison target for each
   check, tagged manual, that runs both on the pool's own calls; then the swap
   of the action's program; then `data_run`'s and measured.py's. What the port
   must reproduce, found so far:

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
   `spice_writer.subcircuits` and which step 8 moves. When step 5 was done, nine
   tests outside ledare/sim still imported the netlister or the SPICE writer
   directly, and step 8 moves or deletes them with what they test:
   framework_tests/private/mismatch_units_test.py, ledare/layout's
   check_test.py, dummies_test.py and extracted_test.py,
   ledare/layout/stick/cases/diodes_check_test.py,
   ledare/pdk/stress_subcircuits_test.py,
   ledare/signoff/lvs/foundry_lvs_test.py,
   ledare/tests/passives_fixture/passives_check_test.py and
   ledare/view/spec/card_names_test.py.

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

   - with no exception for Decided 4. The calibration's mismatch phase deals
     each unit's mismatch, and its deck compilation becomes Rust in this step,
     but each of the 3,072 values it deals comes out the same in Rust
     ([Calibration's mismatch phase](#calibrations-mismatch-phase-why-the-strict-gate-is-enough)),
     so its Monte Carlo requests are held to the same bytes too. A request whose
     dealt values differ anyway stops the MR. It reports what changed, by hand,
     for the lead to accept that request's resimulation;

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

   Beyond these four, the audit of step 8 found more callers of ledare/sim's
   Python:

   - **Tests that simulated in process through `_Simulator`:** ledare/pdk's
     cell_devices_test.py, stress_subcircuits_test.py and stress_bsim4_test.py,
     ledare/layout's places_test.py and check_test.py, and ledare/spec's
     monte_carlo_test.py and combined_test.py. They move with
     conformance_test.py onto measured.py's `compiled`, `simulated` and
     `analysed`, as do stages.py's and the tests' lookups of ngspice.
   - **`//ledare/sim:reference_netlist`:** every layout's action writes its LVS
     netlist with it, through `spice_writer.subcircuits`. It moves to the deck
     compiler's crate with dummies.py's `netlist`.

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
   - `preparation.merge`, which stages.py calls for a sweep's rounds, and
     `check_read_back`, which sessions.py calls for a block's test, until they
     go through the runner's crate, which has both (the merge tool,
     readback.rs). Done for the read-back by commit 81d3d61c2: `check_read_back`
     calls the runner's `checked` through `ledare.spec._readback`. `merge` stays
     ([What stays open](#what-stays-open)).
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

   Also in this step: `_pool` (ledare/spec/simulation.bzl) passed
   `--input-paths` to every sign-off planner, which the Rust planners accepted
   and ignored. Dropping it changes every sign-off `LedarePlan` command line and
   key, so every sign-off pool replans; its pool identities, plans and requests
   stay the same, so a strict `pool_gate` still passes, and its execution log
   must show 0 `LedareSimulate`. Before deleting the Python sign-off files,
   retire or migrate their remaining test callers, such as
   `local_pool_test.py`'s Python oracles (`calibration.catalog`,
   `preparation.local`, `read.main`).

   Step 8 is four MRs, its sign-off and ledare/spec half beside the ledare/sim
   half's own. **8a** moves the remaining test callers off the Python that the
   rest deletes, recording first what the Python wrote
   (ledare/signoff/record_python.py, a recipe that records again from a commit
   that has it): local_pool_test.py's readings whole and by their digests, its
   symmetry readings, and the stages that the Python catalog planned for
   preparation_test.py's StagesTest, merge/copy_test.py and the mirror's
   calibration of 35 samples (ledare/spec/recorded_plans.proto), which they
   replay, each stage held to what its planner was handed. **8b** deletes
   sign-off's replaced Python: the 14 files, `pool_readings.py`'s action,
   `symmetry_program.py`'s `planned` and `pool.py`'s `Simulations`, with their
   programs' targets and the dependency tests that held them; it moves
   `flat_devices` to ledare/signoff/flat_devices.py, `use_of`, `conditions_of`
   and `declared` to electromigration/use.py, simulation_test.py's limits cases
   to limits_test.py and its simulated cases onto the Rust programs
   (simulated_test.py), and channels_test.py's simulated case to
   channel_readings_test.py. **8c** deletes bench.py and preparation.py's
   catalog, planning, reading and `local`, keeping `merge` and
   `check_read_back`, with their tests: preparation_test.py's StagesTest moves
   to stages_test.py, and what stays of it holds `merge`. **8d** drops
   `--input-paths`, which every sign-off planner now refuses, and the symmetry
   report program's `--plan` and `report::planned`, which only the Python
   planner asked; and the comments of the protos and of the Rust that named the
   deleted Python as current.

   The ledare/sim half is six MRs. The first three move the callers:

   - **commit 8a7366a5f** moves ngspice's lookup to kernel.py and the tests that
     simulated through `_Simulator` onto measured.py's `compiled`, `simulated`
     and `analysed`.
   - **commit 716cb8b5c** writes the LVS reference netlist by the crate's
     `subcircuits` (`//ledare/sim:reference_netlist`, dummies.py's `netlist`).
   - **commit fe26b0159** moves the tests outside ledare/sim that held its
     Python onto the crate (the test-only `_netlister`) or oracles of their own
     (raw_testing.py, framework_tests/private:pool_views_test).

   **commit 1f639bdc1** makes an `Activity` hold its transient's numbers.
   **commit 95a3a85d6** deletes simulator.py, netlister.py and spice_writer.py,
   cuts rawfile.py to `RawFileError` and gradient.py, mismatch.py, readback.py
   and tolerances.py to what their users read, and ports ledare/sim's own tests
   of them:

   - the decks to whole decks that simulator.py wrote (decks_test.py);
   - their behaviour in ngspice and the operating point's capture
     (decks_ngspice_test.py, captured_test.py);
   - the analyses' refusals to the API's (measurement_type_test.py).

   Python that stays goes over the Rust that the programs run, so that each has
   one implementation: **commit 0a6b525d8** put flat_devices.py over the
   readings' programs' walk (`signoff_devices::flat_devices`), and **commit
   81d3d61c2** preparation.py's `check_read_back`, for the sessions simulated in
   process, over the runner's `checked` (readback.rs), through the extension
   `ledare.spec._readback`, deleting readback.py's check, so that readback.py
   keeps `ReadbackError` and the docstring that explains the read-back. The
   check takes a session's limits as the pools do, which part from the deleted
   Python's only where no session reaches them, as preparation.py's `checked`
   and `seeds` state: a zero-width finger takes no shift, and passes where its
   delvto and mulu0 are 0 and 1; Unicode digits and text that isn't UTF-8 are
   refused; an output's name whose seed is beyond uint32 names no seed, as the
   pools' `seeds` drops it; and a seed or count given to the check that is
   negative or beyond uint32 raises an OverflowError at the extension. The
   conformance tests' `_dealt` (ledare/pdk/conformance_test.py) stays the tests'
   own copy of the dealing, an oracle that they hold the deck compiler to, not a
   second implementation.

   Step 8 finished with commit 81d3d61c2. The closing moved this proposal to
   `proposals/done`, and its citations with it but those that
   [What stays open](#what-stays-open) lists.

Each step that changes a guide changes it in the same MR:
[measurement_types.md](../../measurement_types.md) at steps 1 to 3, and
[simulations.md](../../simulations.md) at steps 1, 2, 4 and 7.

## What stays open

Each with the change that closes it:

- **The citations of this proposal at its old path:** two, which say
  proposals/measurement_api.md still, each to be rewritten on its own:
  - **ledare/pdk/estimates.py:36**, with the next MR that edits estimates.py. It
    is in the runfiles of 4,723 tests and of the PDKs' answers' actions
    (`_pdk_answers`, `bazel query`), so an edit of it reruns them all, with the
    same results.
  - **ledare/pdk/estimates_extension.rs:10**, with the next MR that edits that
    file, the own crate source of the PyO3 extension `ledare.pdk._estimates`. An
    edit of it, even of a comment, changes the extension's bytes, as the ids
    that PyO3's introspection embeds move with the crate's own sources, and
    reruns every action and test that loads it; an edit of estimates.py alone
    leaves them as they are.
- **`stress.shift` and the deck compiler's `shift`** (ledare/sim/stress.py,
  ledare/sim/compile/stress.rs) are two implementations of the estimate's
  formula. Since commit 81d3d61c2, Python's is only the tests' oracle
  (stress_subcircuits_test.py, stress_models_ngspice_test.py and
  readback_test.py) and stress.py's statement of what `lines` writes, which the
  crate's computes operation for operation. The next MR that edits stress.py
  moves it into the tests or binds the crate's.
- **session.proto's comment** names `plan_stage` and `data_of` of
  preparation.py, which 8c deleted with its planning (their Rust namesakes are
  ledare/signoff/measure/prepared.rs's). An edit of session.proto reruns every
  simulation (`//ledare/sim:kernel_closure_test`), so it waits for a change that
  edits session.proto anyway.
- **The deck compiler's names from the Python's lowering** (Decided 9):
  deck.rs's `Lowered` and `lowered`, which kept the name of the Python function
  that they port. A rename changes the deck compiler's bytes, which reruns every
  deck compilation and sign-off planning action, with the same outputs, so it
  waits for an MR that changes deck.rs's code anyway.
- **deck.rs's error that names `readback.SOURCE`:** `readback_for` refuses a PDK
  whose subcircuits take the scale of the stress's estimate where no source
  reads back what ngspice simulated of it, in words that end
  "(readback.SOURCE)", which commit 81d3d61c2 deleted with readback.py's
  sources. The words are in the deck compiler's binary, so a change reruns every
  deck compilation, with the same outputs. The next MR that changes deck.rs's
  code rewords it.
- **The Python that step 8 kept,** each with what takes it:
  - kernel.py's `execute` and session_cache.py, for the callers that simulate in
    process: a later proposal of ledare/sim's.
  - preparation.py's `merge`, which stages.py calls, and which runs the merge
    tool, Rust's `preparation_merge`, as a process: a binding that calls its
    crate in process, in a later proposal of ledare/spec's. `check_read_back`
    beside it, which sessions.py calls, is a wrapper of the runner's check since
    Commit 81d3d61c2, and goes with the loops that call it.
  - spec.py's `Spec` and data_spec.py's class, for their other importers (the
    requirements' message, the children test, the sweep, sampling_error.py's
    `Estimate` and three blocks' scripts): a later proposal of ledare/spec's.
  - pool.py, pool_measuring.py and programs.py, by which the sweep and the tests
    launch the checks' Rust programs: the sweep's port, ledare/sweep's proposal
    (layout_in_rust's Decided 18).

## Step 4: the deck compiler in Rust

Detailed from main `f0c6e76d8` (after step 3, `commit f0c6e76d8`). Where a
choice had to be made without the lead, this section takes the conservative
option and states it.

### Where the deck compiler's code stands after step 3

Every spec pool (`spec_simulations` in `ledare/spec/simulation.bzl`) runs
`LedareMeasurementCompile` via `//ledare/spec/measurements/framework:compile`
(`compile.py`), which takes `--inputs`, `--plans`, `--responses`,
`--read-back=show`, `--cell-devices`, and `--subset` (for rounds after round 0).
`RunnerPoolInfo` already exposes each pool's `first_inputs`
(`<type>_compile_inputs.binpb`) and `plans` (`round_<n>/<type>_plans.binpb` for
`stage < stages`), while `simulation.bzl:514-566` also invokes `_compiled` at
the terminal search round `stage == stages` (where types return real `done` and
error responses with `--subset`). In MR **4b**, `RunnerPoolInfo` exposes the
terminal round's `final_plans` (`stage == stages`) as an additional provider
field without altering any pool action, input, output or flag, giving every step
4 comparison target every real `CompileInputs` and plan file across all rounds
`0..=stages`. Because later rounds' plans (`stage > 0`) depend on earlier
stages' solver results, running the comparison targets takes a warmed cache as
an explicit precondition and checks `--execution_log_json_file` to prove no
solver action executed (see
[Budget for full-pool comparison runs](#budget-for-full-pool-comparison-runs)).

The Python being ported or swapped at `f0c6e76d8`:

| File | Lines | Ported in step 4 |
| -- | -: | -- |
| `ledare/sim/gradient.py` | 170 | whole (`Place`, `Gradient`, `Shifted`, `shifted`) |
| `ledare/sim/stress.py` | 140 | whole (`PARAMETER`, `THRESHOLD`, `MOBILITY`, `Coefficients`, `shift`, `lines`, `fingers`) |
| `ledare/sim/readback.py` | 502 | deck-writing side (~55 lines: `PARAMETERS`, `NEGATED`, `Shown.written`, `tags`, `named`); the reading/checking side is already Rust in `ledare/spec/runner/readback.rs` |
| `ledare/sim/mismatch.py` | 183 | whole (`SIGN`, `unit`, `normal`, `Draw`, `Estimated`, `Dealer`, `Unit`) |
| `ledare/sim/spice_writer.py` | 839 | whole (`module_lines`, `subcircuits`, `_stress`, `_counted`, `_shift`, diffusion geometry, `SourceValue` formatting, `_Names`, `_check_subckt`, `_check_nets`) |
| `ledare/sim/netlister.py` | 635 | whole (`_Mismatch`, `_per_instance`, `_placed`, `circuit`, `_lines_devices`, `_flattened`, `_placements`) |
| `ledare/sim/tolerances.py` | 64 | option constants (`STATIC_RELTOL_OPTION`, `DEFAULT_RELTOL_OPTION`, `GRADIENT_STATIC_OPTIONS`, `DEFAULT_VNTOL_OPTION`) |
| `ledare/pdk/section_files.py` | 18 | `section_file(library, section)` |
| `ledare/sim/simulator.py` | 1,754 | deck compilation (~950 lines: analyses' validation and commands, `_converged`, `corner_sections`, `pdk_passives`, `pdk_diodes`, `_structure`, `_sources`, `_source_commands`, `_places`, `_units`, `_stress_scales`, `_check_noise`, `_check_noise_resistors`, `_saved`, `_saves`, `_captured`, `_inner_nets`, `_nets_within`, `_spice_nodes`, `_noise_totals`, `load_cell_devices`, `_deck`, `lowered`) |
| `ledare/spec/conditions.py` | 535 | `_simulator` mapping (~35 lines: `mismatch_params`, `process_params`, `monte_carlo_session` seed chunking) |
| `ledare/spec/measurements/framework/protocol.py` | 563 | `condition_of`, per-field fixture annotation validation/walks, `driven`, `simulation_of`, `planned` (~300 lines) |
| `ledare/spec/measurements/framework/compile.py` | 255 | `_paired` call-id validation, per-call error isolation, CLI and byte-in/byte-out entrypoint |
| `ledare/spec/data_run.py` and `ledare/spec/measurements/framework/measured.py` | 626 + 258 | swapped from `compile.py` to the Rust PyO3 extension (`_compile`), lazily resolving `<pdk>_cell_devices.binpb` from runfiles only for plans containing a `Noise` analysis when `cell_devices` is omitted |

### Package layout, cache-key isolation and Decided 6

- **Subpackage `ledare/sim/compile/` (crate `sim_compile`).** The deck compiler
  library lives in its own subpackage beneath `ledare/sim` (like
  `ledare/sim/solver`), with its own `BUILD.bazel`, and carries **no dependency
  on `//ledare/spec`**. It compiles
  `(Fixture, Condition, Simulation, Pdk, CellDevices, ReadBack)` into a Rust
  `Compiled` value (holding `SessionRequest`, `shared`, `seams`, `commands`,
  `plot_prefixes`, `mismatch_models`, `estimates`, `added`, `stressed`,
  `read_back`, `mosfets`, `fingers`), and also exposes
  `spice_writer::subcircuits` for step 8's move of `ledare/layout/dummies.py`.
  Step 7's sign-off planners link `//ledare/sim/compile` directly.
- **Protocol adapter in `ledare/spec/measurements/framework/`.** The CLI binary
  `//ledare/spec/measurements/framework:compile_rust` (`compile_main.rs`) and
  the byte-in/byte-out PyO3 extension `:compile_extension`
  (`compile_extension.rs`, module `_compile`, mirroring `decode_extension.rs` /
  `_decode`) live in `framework/`, link `//ledare/sim/compile` and
  `//ledare/spec/runner:protocol_rust_proto`, perform `_paired` call-id
  validation, and pack each `Compiled` result into
  `protocol::PlannedSimulation`. Per Decided 9, every new target, package, proto
  and binary uses "compile".
- **Zero solver-kernel invalidation.** Every solver action's key holds the
  request's bytes, the models and the kernel (`//ledare/sim/solver:kernel`).
  Step 4 never edits `ledare/sim/session.proto`, `ledare/sim/BUILD.bazel`'s
  prost `session_rust_proto`, `ledare/sim/solver/*`, or `@crates`. Every MR runs
  `//ledare/sim:kernel_closure_test` in its gate.
- **Decided 6 — where the messages move.** Move the deck compiler's input
  messages out of `ledare/spec/measurements/protocol.proto` into
  `ledare/sim/compile/compile.proto` (`package ledare.sim`):
  - *Plan:* `Simulation`, `Analysis`, `Op`, `Dc`, `Ac`, `Tran`, `Noise`,
    `Drive`.
  - *Fixture:* `Fixture`, `Annotated`, `Places`, `Place`, `Units`, `Unit`.
  - *Condition:* `Condition`, `Gradient`, `Estimate`, and `Swept` at field 9
    (`string name = 1; ledare.Quantity quantity = 2 [(ledare.dimension) = "any"];`),
    wire-identical to `ledare.NamedQuantity` so `ledare/sim/compile` never
    imports `ledare/spec/measurement.proto`.
  - *What stays in `ledare/spec/measurements/protocol.proto`:* the measurement
    protocol's envelope (`Requests`, `Request`, `Plan`, `Advance`, `Extract`,
    `Show`, `Responses`, `Response`, `Planned`, `PlannedSimulation`,
    `CompileInputs`, `CompileCall`, `SimulationResult`, `AnalysisResult`,
    `Named`, `ProbedResult`, `Series`, `Packed`, `FixtureView`, `Source`,
    `Probe`), importing `ledare/sim/compile/compile.proto`.
  - *Wire compatibility:* protobuf binary wire encoding uses field numbers and
    wire types, not package names, and no code inspects `DESCRIPTOR.full_name`
    on these messages (`grep` at `f0c6e76d8` finds 0 dynamic lookups; 62 Python
    references across 16 files and 75 Rust/proto references across 18 Rust files
    plus `ledare/spec/dut/dut.proto`). Moving them changes **0 wire bytes**, **0
    pool identities**, and **0 solver requests**.
  - *Rust and public proto targets:* `//ledare/sim/compile:compile_rust_proto`
    and `:session_buffa_proto` (`buffa_rust_library`, `ordered_maps = True`,
    aliased or reused by `//ledare/spec/runner`, `//ledare/view/spec` and
    `//ledare/spec/measurements/framework` so one buffa crate owns
    `session.proto`, while `//ledare/sim:session_rust_proto` stays prost for the
    solver kernel), plus `//ledare/pdk:cell_devices_rust_proto`. None of the
    moved names collide with `session.proto`'s `SessionRequest`, `Output`,
    `Waveform` or `SessionResult` in `package ledare.sim`.
    `//ledare/sim/compile:compile_py_pb2` is `//visibility:public` (allowed by
    rule kind under `api_allowlist_test`, without widening
    `_API_ALLOWED_PACKAGES`, and exercised in `framework_tests/public_api` so
    external tests can construct or inspect `Simulation`/`Tran.Method`);
    `:compile_proto` stays `//ledare:users` because external `.proto` files
    import only `roles.proto` and `quantity.proto`. `protocol.proto` drops its
    now-unused direct imports of `quantity.proto` and `measurement.proto`.

### What the port reproduces

1. **Float spelling (`float_repr`).** Every SPICE number (`_number` in
   `gradient.py`, `spice_writer.py`, `simulator.py`, and `_written` in
   `stress.py`) uses `python_format::float_repr`
   (`//ledare:python_format_rust`); `mismatch.py`'s `scale:.6g` uses
   `python_format::format_g`; `Draw.value`'s 12-significant-digit rounding uses
   `python_format::format_general(x, 12)` parsed back as `f64` (preserving
   `-0.0` as Python does). `spice_writer.py`'s `round(Fraction(n, d))` for
   diffusion area and perimeter uses exact integer round-half-to-even in `u128`
   (zero float rounding, no external crate). Unit tests in 4b–4d explicitly
   cover signed zero (`-0.0` vs `0.0`), subnormals, scientific/fixed exponent
   boundaries (`1e-5`/`1e-4`, `1e6`/`1e12`/`1e15`/`1e16`), and half-to-even
   decimal and integer ties.
2. **Testbench content hashes (`canonical.rs`).** Both `driven` and `_structure`
   use `circuit::canonical::{module_hash, canonicalize}`
   (`//ledare/circuit:circuit_rust`), hashing the top module before renaming it
   (`<base>_<hash[:12]>`) and canonicalizing after rename in `driven` alone,
   matching Python's exact module and device order.
3. **Extracted netlist grammar (`external_spice.rs`).** Every module of
   `external_spice` is parsed and emitted through
   `external_spice::{parse, vocabulary, reserved_subcircuit, number, Spice::lines, NETLISTER}`
   (`//ledare/circuit:external_spice_rust`). In place of Python's process-global
   `_PARSED` cache keyed on `id(pdk)`, `sim_compile` holds a deterministic
   per-`CompileInputs`-batch `SpiceCache` keyed by `(module_name, spice_text)`
   for the batch's single `Pdk`, parsing each extracted subcircuit once per
   batch rather than once per call (preserving the 100x speedup on `current_dac`
   postlayout's 3,088 calls).
4. **Plan lengths in characters.** `PreparedSession.shared`,
   `PreparedSession.seams`, and `_SAVED_LONGEST` (500) count Unicode scalar
   values (`str::chars().count()`), matching Python's `len(str)` and
   `ledare/spec/merge/lib.rs`'s `offset`/`offsets`.
5. **Module traversal and emission order (`netlister.py:312, 397`).** In both
   `_per_instance` and `_placed`, Python inserts cloned modules into `written`
   in post-order DFS traversal order of `module.netlist.instances`, then emits
   `package.modules` in original order followed by the remaining
   `written.values()` in dict insertion order. That order determines both the
   `.subckt` emission order and the sequential `ledare_mm_0`, `ledare_mm_1`, ...
   numbering in `Dealer`. Rust preserves traversal/insertion order (never
   `BTreeMap` or `HashMap` iteration order), and 4e includes unit fixtures where
   DFS traversal order differs from lexical order.
6. **Single Rust probe walk (moved mechanically in 4a).** Today's `probed` walk
   in `ledare/spec/runner/lookup.rs` feeds first-round `Requests.views`
   (`plan.rs:295`), whose bytes feed pool identity (`rounds.rs:98`). Moving it
   during 4f-1 would alter a live planner dependency before the swap, where a
   regression could shift both compilers' inputs identically. Conservative
   choice: move `Probed`, `spice_nodes`, `probed_with` and `probed` verbatim
   into `ledare/sim/compile/probed.rs` (re-exported by `spec_decode::lookup`) in
   **MR 4a** under 4a's strict before-and-after 1,143-pool gate (0 identity
   diffs, 0 plan diffs, 0 request diffs, 0 `LedareSimulate`) and
   `//framework_tests/private:probed_parity_test`, leaving **4b–4f-2** with zero
   edits to live runner or planner code.

### Decided 4: inverse normal, isolated BLAKE2b and `pool_gate` pairing

- **BLAKE2b without touching `@crates`.** Per
  [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md),
  `//ledare/sim/solver:kernel` links `@crates//:sha2`, and adding a crate to
  `@crates` can unify features (e.g. `digest`/`cpufeatures`/`libc`) and
  invalidate every solver action. Conservative choice: pin `blake2` (RFC 7693,
  `default_features = False`) in its own isolated `crate_universe` repository
  (`@sim_crates`, `isolate = True`, lockfiles in `//third_party/rust/sim`),
  leaving `@crates` and the solver kernel untouched to the bit.
- **Inverse normal, exact sum and repository provenance.**
  - *Inverse normal:* implement `normal_inv_cdf` independently in pure Rust from
    the published three-region minimax rational-approximation method and
    coefficient tables of Michael J. Wichura, "Algorithm AS 241: The Percentage
    Points of the Normal Distribution," *Applied Statistics* 37(3), 1988, pp.
    477–484 (`PPND16`, ~1e-16 relative accuracy across `(0, 1)`), with zero
    third-party dependencies. **Write it directly from the published method and
    coefficient tables — never translated from the paper's printed Fortran
    listing and never translated from CPython's
    `statistics.NormalDist.inv_cdf`.** Record the source in
    `ledare/sim/compile/mismatch.rs` and add an entry for
    `ledare/sim/compile/mismatch.rs` under **`## Not translations`** in
    [third_party/licenses/README.md](../../../third_party/licenses/README.md) in
    **MR 4c**, as [docs/decisions.md](../../internal/decisions.md) ("Code that
    translates another project's code keeps its notice") requires.
  - *Exact summation:* do **not** reuse `//third_party/cpython:math`'s
    `cpython_math::fsum`. Decided 4 keeps the exactly rounded sum because "none
    of it needs CPython's code: an exactly rounded sum is one value"; building
    the new deck compiler on a CPython port goes against that and against the
    lead's principle to accept resimulation rather than carry CPython-derived
    code forward. Instead, implement a correctly rounded exact sum independently
    in pure Rust with zero third-party dependencies from the published algorithm
    (Jonathan R. Shewchuk, "Adaptive Precision Floating-Point Arithmetic and
    Fast Robust Geometric Predicates," *Discrete & Computational Geometry*
    18(3), 1997, pp. 305–363, adaptive floating-point expansion summation with
    exact round-to-nearest-even — never translated from CPython's `math_fsum`).
    Record the source in `ledare/sim/compile/mismatch.rs` and list it under
    **`## Not translations`** in
    [third_party/licenses/README.md](../../../third_party/licenses/README.md)
    beside AS 241's entry in **MR 4c**. Parity on Ledare's real inputs is shown
    by 4c's comparison targets (with unit tests on ill-conditioned vectors and
    ties), and any difference falls under Decided 4's exception anyway.
- **Which MR changes Monte Carlo requests:** **MR 4h** (swapping
  `spec_simulations._compiler` to `compile_rust`) is the **only** MR in step 4
  where any Monte Carlo request changes. No earlier MR touches any pool action,
  and MR 4i (`data_run` and `measured.py`) uses the exact same Rust crate so
  changes 0 pool requests.
- **What step 0's `//ledare/spec/gate:pool_gate` needs added (MR 4g, as noted in
  `commit 02399424d`):**
  1. **Expose current-build gate artifacts and bind the execution log.** Add
     `OutputGroupInfo(gate_artifacts = depset(stage_manifests + request_dirs + mismatch_request_dirs))`
     to `_pool` and `_runner_pool` in `ledare/spec/simulation.bzl` (touching
     zero actions, inputs, outputs, flags or `DefaultInfo`, verified by strict
     `pool_gate` across all 1,143 pools). Keep default strict `list` (`.txtpb`)
     and strict `compare` unchanged outside an allowed scope. Add
     `pool_gate list --pairing` (writing a binary `.binpb`
     `ledare.spec.gate.PoolListing`, since embedded plans hold binary
     `WorkflowState.payload` bytes) that:
     - refuses any caller-supplied `--execution_log_*` flag in
       `-- <bazel-options>`, passes `--output_groups=+gate_artifacts` and a
       fresh temporary `--execution_log_json_file` directly to its own
       `bazel build`, and only after `bazel build` and BEP parsing succeed
       records the BEP `started.uuid` in `PoolListing.invocation_id`, a field of
       the listing's own apart from the log record, and embeds
       `optional ExecutionLog execution_log` in `PoolListing` (`invocation_id`
       from the same BEP `started.uuid`, `queried_pools` matching the listing's
       pools, and every `LedareSimulate` entry's normalized `--request` output
       path, target label and `cache_hit` status, refusing any `LedareSimulate`
       action lacking a single `--request=...` argument);
     - extends `Stage` in `ledare/spec/gate/gate.proto` with:
       - `optional ledare.spec.Preparation plan`: the **full decoded**
         `stage_<n>.binpb` (`Preparation` with `identity` cleared, refusing
         unknown fields) — **presence of `Stage.plan` on every stage (never
         `mismatch_members` being non-empty) identifies a pairing listing**, so
         no field of `Preparation` (including `PreparedInvocation.state`,
         `complete`, `stages`, inactive-stage carried-forward `sessions`,
         `stressed`, `seen_requests`, `seen_mismatch_requests`, `combined`, or
         any future field) can ever be omitted;
       - `repeated MismatchMember mismatch_members`: one authenticated record
         per mismatch member digest active or introduced in that stage (empty
         when a stage has none, validated against the expected inventory),
         holding `digest`, `dealt_mc_eligible`, `dealt_values_stripped`,
         `normalized_request_sha256`, `normalized_shared`, and
         `normalized_seams`.
  2. **Authenticate both the current-build artifact inventory and the bytes** in
     `pool_gate list --pairing` without extra Bazel downloads beyond
     `DOWNLOAD_REGEX` and without rerunning `LedarePlan`:
     - **Current-build tree inventory vs plan inventory:** read every stage's
       `stage_<n>.binpb` and the **actual current-build tree contents** of
       `requests_<n>` and `mismatch_requests_<n>` directly from the current
       build's BEP `gate_artifacts` `namedSetOfFiles` (never scanning
       `bazel-bin` directories, so stale files left in a reused output base
       cannot stand in for current outputs), and require **exact set equality**
       between the plan-derived inventory (`stage_request_names`) and the
       current build's BEP tree inventory for both `requests_<n>` and
       `mismatch_requests_<n>` (and for every `stage < final_stage`, require
       `default`'s `results_<n>`/`mismatch_results_<n>` tree children to carry
       the exact same basenames as `_solve` maps one output per request child).
     - **Stage manifests by their BEP digest:** read every stage's
       `stage_<n>.binpb` by its BEP `uri` and verify
       `sha256_hex(raw_bytes) == bep_digest` *before* decoding it, failing the
       listing where BEP gives the manifest no digest, so that a stale or
       replaced manifest with the same request inventory can't supply other
       workflow state or session metadata to the full-plan comparison.
     - **Raw hash vs file name and BEP digest:** read each file by its BEP
       `uri`, verify `sha256_hex(raw_bytes) == bep_digest == stem`, decode
       `SessionRequest` (refusing unknown fields), and verify its canonical
       re-encoding equals `raw_bytes`.
     - **Combined mismatch session unmerge + re-merge authentication:** for
       every combined mismatch session
       `mismatch_requests_<n>/<combined.digest>.binpb`, unmerge it into its
       member requests using `CombinedSession.{members,shared_outputs}` and each
       member's `PreparedSession.{shared,seams}` (always non-empty for shared
       Monte Carlo mismatch decks since `seed > 0`, even for a single-seed
       session, as `simulator.py` records `ends[1:-1]` whenever
       `shares and _seeds != (0,)` and `merge/lib.rs` cuts every seed's `own`
       slice and writes each output once), verify
       `sha256_hex(reconstructed_member_bytes) == member_digest` for every
       member, **re-merge the authenticated members in that side's recorded
       sorted `CombinedSession.members` order** via
       `preparation_merge::combined_request` (`merge/lib.rs:279`), and require
       **exact byte equality with that side's combined file on disk** plus exact
       `shared_outputs` equality. This closes the output-group reordering gap
       while still allowing digest-driven member reordering between before and
       after.
  3. **Require positive dealt Monte Carlo eligibility before stripping values.**
     Decided 4 permits only dealt Monte Carlo samples to change, never arbitrary
     `mismatch_models == true` sessions. A mismatch member is marked
     `dealt_mc_eligible` only when the authenticated deck carries positive
     evidence of dealt mismatch parameters (`.param ledare_sign=1`, a declared
     `.param ledare_mm_<i>=0` for every stripped `ledare_mm_<i>`, and valid
     finite numeric `<val>` on lines matching
     `^alterparam ledare_mm_[0-9]+=(.+)$`), stripping **only** those numeric
     values `<val>` (never `ledare_sign`, other `alterparam` lines, `spiceinit`
     or `outputs`), counting `dealt_values_stripped`, and subtracting the
     removed character lengths preceding each offset from `shared` and `seams`.
     Any request lacking that evidence or with `dealt_values_stripped == 0` has
     zero values stripped and must keep its raw digest unchanged.
  4. **Add `pool_gate compare --allow-dealt-mismatch=<scope>`:**
     - **Allowed scopes:** only `spec` (`spec_simulations`, for step 4) or
       `symmetry` (`symmetry_simulations`, for step 7; never a broad `signoff`
       umbrella — `electromigration_simulations` and `channel_simulations` never
       deal Monte Carlo mismatch and are always strictly compared).
     - **Outside the allowed scope:** run the exact strict comparison
       (`plan_sha256`, `requests`, `mismatch_requests`, zero relaxation).
     - **Within the allowed scope:**
       - identify pairing listings solely by `Stage.plan` being present on every
         stage (refusing any listing missing `Stage.plan`), and validate every
         stage's `mismatch_members` against the exact expected mismatch member
         inventory derived from `Stage.plan` (which may be empty);
       - on every stage `s > 0` of each side independently, validate the raw
         carried-forward `combined` prefix against stage `s - 1`
         (`stage_s.combined[..stage_{s-1}.combined.len()] == stage_{s-1}.combined[..]`,
         matching `stage_request_names` at `gate/lib.rs:570`), and require
         `before_stage_s.combined.len() == after_stage_s.combined.len()` so
         stage-of-entry slice boundaries align across all stages `0..=s`;
       - pair every active-stage simulation by
         `(invocation_id, stage, position)` (where `inv.stages == stage + 1`),
         refusing any missing/extra pair;
       - require exact digest and `shared`/`seams` equality on every
         non-eligible simulation (`!mismatch_models` or `seed == 0`) and exact
         byte/name equality on every `requests_<n>` file (zero exception);
       - for every paired dealt Monte Carlo session (`mismatch_models == true`
         **and** `seed > 0` on both sides), require raw digest equality whenever
         `dealt_values_stripped == 0`, and otherwise require positive
         `dealt_mc_eligible == true` on both sides, equal
         `dealt_values_stripped > 0`, and identical `normalized_request_sha256`;
         build a strict pool-wide **1:1 digest bijection** across all paired
         eligible digests, and verify carried-forward sessions in inactive
         stages map cleanly through the same bijection;
       - **normalize the full decoded `Preparation` of every stage
         `s = 0..=final_stage`** by applying **only** the permitted
         digest/offset normalizations: clear `identity`; map `before`'s eligible
         `PreparedSession.digest` and `StressedSession.digest` through the
         bijection; replace both sides' eligible
         `PreparedSession.{shared,seams}` with their normalized counts; map and
         sort `seen_mismatch_requests`; and normalize **both the carried-forward
         `combined` prefix slices `0..s` and the newly added slice `s`** (within
         each stage-of-entry slice `k = 0..=s`, leave non-eligible
         `CombinedSession` entries untouched in exact order; for eligible
         dealt-MC `CombinedSession` entries, map `before`'s `members` through
         the bijection, sort `members`, clear `digest`, keep `mismatch_models`
         and `shared_outputs` exact, and sort eligible entries within slice `k`
         by their canonicalized `members`);
       - **compare the full normalized plans by deterministic encoded bytes**
         (`before_norm.encode_to_vec() == after_norm.encode_to_vec()`), never by
         decoded Rust `PartialEq` (which would accept `+0.0` for `-0.0` in
         `StressedModule.scales`, `preparation.proto:97`), leaving
         `PreparedInvocation.{id, state, complete, stages}`, inactive-stage
         carried-forward session metadata, non-eligible entries, and every
         remaining field bit-exact;
       - report changed Monte Carlo pair counts per pool, derive the exact set
         of expected after-side changed `--request` paths
         (`<pool_output_prefix>mismatch_requests_<stage>/<file_digest>.binpb`,
         including every combined mismatch file holding a changed member, never
         bare basenames), and verify it against the **after-side listing's own
         embedded `ExecutionLog`** (requiring `execution_log` to be present, its
         `invocation_id` to equal the listing's own `PoolListing.invocation_id`,
         so that a log record copied from another listing with the same pools
         and paths is refused, and `queried_pools` to match the compared pool
         inventory, requiring **exact 1-to-1 multiplicity** — exactly one
         `LedareSimulate` entry per expected `--request` path, zero extra, zero
         missing, zero duplicate entries — under the prescribed single-checkout,
         single-output-base, same-flags cache setup in
         [simulations.md](../../internal/simulations.md#comparing-pools-across-commits),
         and reporting `cache_hit: true` changed-key disk-cache hits separately
         from `cache_hit: false` actual solver executions).

### Decided 3: whether `LedareMeasurementCompile` stays its own action

Step 0 (`commit 02399424d`, `sky130A`, single-CPU) established the Python
baseline:

- Cold Python startup eliminated once compiled by Rust: **115.3–117.1 ms CPU**
  per non-empty planning or advance action.
- In-process Python deck compilation + `Responses` serialization CPU (and
  serialized response size):
  - `ota` prelayout (6 actions, 140 sims): **110.35 + 2.52 ms** (1.11 MiB);
    postlayout: **338.30 + 12.85 ms** (7.61 MiB).
  - `strongarm` prelayout (9 actions, 222 sims): **396.98 + 4.12 ms** (2.33
    MiB); postlayout: **454.72 + 15.96 ms** (9.12 MiB).
  - `current_dac` prelayout (2 actions, 3,448 sims): **4,790.14 + 99.86 ms**
    (35.70 MiB); postlayout: **46,736.93 + 3,582.99 ms** (**1.24 GiB**:
    `code_transfer` 1.12 GiB / 3,088 sims, `code_transition` 123.4 MiB / 360
    sims).

**Conservative choice and when it decides:** Keep `LedareMeasurementCompile` as
its own action throughout MRs **4a–4i** so the action swap (4h) changes one
variable at a time and keeps the exact per-type comparison boundary. In **4h**,
measure the Rust `compile_rust` binary on those same six `sky130A` pools (plus
one heavy `gf180mcuD` postlayout pool with read-back/stress, under
`SINGLE_CPU_ENV` and Bazel `--build_event_json_file` /
`--experimental_record_metrics_for_all_mnemonics` /
`--execution_log_json_file`):

1. Per-type, per-round Rust `compile_rust` CPU time, wall time (parse, compile
   and serialize breakdown) and **peak RSS** (comparing against Python's
   `:compile` peak RSS on `current_dac` postlayout's 1.12 GiB `code_transfer`
   file, where `compile.py:194-220` builds the full `Responses` in memory and
   then serializes a second full byte buffer);
2. Total Bazel action + I/O time of `LedareMeasurementCompile` plus `LedarePlan`
   (`spec_runner gather` reading back `*_responses.binpb`), capturing the 1.24
   GiB intermediate round-trip on `current_dac` postlayout and the 6–9 small
   actions on `ota` and `strongarm`;
3. The recompilation penalty if folded into `gather` (how long compiling
   `current_dac` postlayout's 3,088 `code_transfer` sims takes in Rust when only
   `code_transition`'s plan changes).

After 4h's figures are reviewed, **4j** either records keeping
`LedareMeasurementCompile` separate in
[specs.md](../../internal/decisions/specs.md) (if per-type caching on large
postlayout pools still pays off) or folds compilation into `spec_runner gather`
in its own MR (if Rust compilation is fast enough that eliminating the extra
actions and the 1.24 GiB intermediate file clearly wins).

### Budget for full-pool comparison runs

Across `//blocks/...`, `//ledare/...` and `//framework_tests/...`,
`commit 02399424d` recorded **1,143 pools** (**476** `spec_simulations`, **221**
`symmetry_simulations`, **223** `electromigration_simulations`, **223**
`channel_simulations`), **3,014 stages** and **11,026 request files** (**9,510**
`requests_<n>`, **1,516** `mismatch_requests_<n>`).

- **Per-check comparison targets (`<name>_compile_comparison`, MRs 4b–4f-2):**
  Tagged `["manual", "compile_comparison"]` so `bazel test //...` skips them.
  Because Bazel drops `manual` targets during wildcard expansion (and positive
  tag filters cannot add them back), every comparison run **must query the
  comparison labels explicitly, refuse an empty query result, and pass the
  queried labels to `bazel test`**:

  ```sh
  query_out=$(bazel query \
    'kind(".*_test rule", attr(tags, "\bcompile_comparison\b", //blocks/... + //ledare/... + //framework_tests/...))') || exit 1
  test -n "$query_out" || { echo "no compile_comparison targets found" >&2; exit 1; }
  mapfile -t targets <<< "$query_out"
  timeout -k 60 -s INT 3600 bazel test \
    --execution_log_json_file=/tmp/compile-comparison-exec.json \
    --jobs=<bounded-by-rss> --local_resources=cpu=16 --local_resources=memory=<bounded-by-rss> \
    -- "${targets[@]}"
  ```

  - **Cache-reuse precondition and zero-solver proof:** Because `stage > 0`
    plans (`round_<n>/*_plans.binpb`, including the terminal `stage == stages`
    round exposed by `RunnerPoolInfo.final_plans`) depend on earlier stages'
    solver results, `<name>_compile_comparison` runs **only** from a checkout
    and output base warmed against `~/.cache/bazel-disk` with matching Bazel
    flags. After `bazel test`, inspect `/tmp/compile-comparison-exec.json` and
    verify **zero executed `LedareSimulate` actions** (`!cacheHit`, and zero
    `LedareSimulate` entries in a local-action-cache-warmed output base),
    recording the queried target count and execution-log check in the MR
    description.
  - **Memory bounds (`current_dac` postlayout 1.12 GiB `code_transfer`):**
    Python's `compile.py:194-220` builds a whole `Responses` message in memory
    and serializes it to a second buffer before writing to disk. To keep memory
    bounded:
    - 4b–4f-1 iterate call-by-call / simulation-by-simulation and discard each
      result immediately (peak RAM ~1 simulation rather than 2 × 1.12 GiB);
    - 4f-2 runs `:compile` and `:compile_rust` **sequentially** (never
      simultaneously inside one test) and compares their output files with a
      Rust binary (`compare_responses`) using a raw-bytes fast path and
      per-response decoding;
    - 4f-2 measures **peak RSS** of Python `:compile`, Rust `:compile_rust`, and
      Rust `compare_responses` on `current_dac` postlayout's 1.12 GiB
      `code_transfer` file and uses that peak RSS to size `current_dac`
      postlayout's comparison target (`size = "large"`, `exclusive` if needed)
      and bound `--jobs` / `--local_resources=memory` on full-repo runs.

- **Full-repo `pool_gate` runs (1,143 pools):** Run on every MR that touches a
  pool rule, provider, live runner/planner dependency, or `pool_gate` itself
  (**4a**, **4b**, **4g**, **4h**, **4i**, and **4j** if taken), in one checkout
  and output base warming from `~/.cache/bazel-disk`
  ([simulations.md, Comparing pools across commits](../../internal/simulations.md#comparing-pools-across-commits)),
  wrapped in `timeout -k 60 -s INT 7200` with `--timeout=7000`. In **4h**, only
  changed spec-pool `mismatch_requests_<n>` sessions (at most a subset of the
  1,516 mismatch requests; with AS 241's ~1e-16 accuracy before 12-digit
  rounding, expected to be a small fraction or zero, though the timeout budgets
  for re-simulating changed MC sessions once) may have changed keys or execute
  `LedareSimulate`.

### The MRs of step 4

```mermaid
flowchart LR
  S3["Step 3 (commit f0c6e76d8)"] --> M4a["4a: compile.proto + probed.rs (Decided 6)"]
  M4a --> M4b["4b: gradient, stress, readback + final_plans + comparison rule"]
  M4b --> M4c["4c: mismatch (Decided 4)"]
  M4b --> M4d["4d: spice_writer"]
  M4c --> M4e["4e: netlister"]
  M4d --> M4e
  M4e --> M4f1["4f-1: deck compiler library"]
  M4f1 --> M4f2["4f-2: compile_rust binary"]
  S0["Step 0 (commit 02399424d)"] --> M4g["4g: pool_gate MC pairing + exec log"]
  M4f2 --> M4h["4h: swap LedareMeasurementCompile (MC requests change)"]
  M4g --> M4h
  M4h --> M4i["4i: swap data_run and measured.py (_compile)"]
  M4h -. "Decided 3" .-> M4j["4j (conditional): fold into gather or record separate"]
```

| MR | Scope | Approx. size | Comparison target (`manual`) | Depends on |
| -- | -- | -: | -- | -- |
| **4a** | Move plan, fixture and condition messages to `ledare/sim/compile/compile.proto` (Decided 6); mechanically move `probed.rs` out of `runner/lookup.rs`; add buffa/proto targets | ~700 lines (mechanical move) | none (pure move; held by strict `pool_gate` with 0 identity diffs + `probed_parity_test`) | Step 3 |
| **4b** | Port `gradient.rs`, `stress.rs` and `readback.rs` commands; expose `RunnerPoolInfo.final_plans` (`stage == stages`); add `<name>_compile_comparison` manual test rule | ~950–1,100 lines | `<name>_compile_comparison` (queried explicitly; leaves mode on every check's `CompileInputs` + `0..=stages` plans; strict `pool_gate` for `simulation.bzl`) | 4a |
| **4c** | Port `mismatch.rs` (`@sim_crates` `blake2`, pure-Rust AS 241 and Shewchuk exact sum from published methods + `third_party/licenses/README.md` `Not translations` entries) | ~650–800 lines | `<name>_compile_comparison` (adds BLAKE2b bit-parity + `Dealer` exact + `Draw` tolerance/count check) | 4b |
| **4d** | Port `spice_writer.rs` (`module_lines`, `subcircuits`, `SpiceCache`, exact `u128` rounding; natural split: schematic vs extracted) | ~1,200–1,400 lines | `<name>_compile_comparison` (adds byte-identical `module_lines` + `subcircuits` check) | 4b |
| **4e** | Port `netlister.rs` (`_Mismatch`, `_per_instance`, `_placed` preserving traversal/insertion order, `circuit`, flattened noise devices) | ~950–1,150 lines | `<name>_compile_comparison` (adds byte-identical `netlister.circuit` + `Dealer`/`Stressed`/`Mosfets`/devices check) | 4c, 4d |
| **4f-1** | Port `tolerances.rs` and `deck.rs` (`condition_of`, four per-field annotation walks, `driven`, `_structure`, `_deck`, `compile_simulation`, char-counted `shared`/`seams`; natural split: adaptation vs emission) | ~1,100–1,300 lines | `<name>_compile_comparison` (adds per-simulation Python vs Rust `PlannedSimulation` comparison across all rounds `0..=stages`, Decided 4 pairing for MC) | 4e |
| **4f-2** | Add `//ledare/spec/measurements/framework:compile_rust` CLI (`_paired`, per-call errors, `compile_rust_cell_devices_test`) and Rust `compare_responses`; measure peak RSS on 1.12 GiB `code_transfer` | ~600–750 lines | `<name>_compile_comparison` (switches to sequential end-to-end `:compile` vs `:compile_rust` across `0..=stages`, including `stage == stages` `done`/error responses) | 4f-1 |
| **4g** | Add `OutputGroupInfo(gate_artifacts)` to pools and extend `//ledare/spec/gate:pool_gate` (`list --pairing` with BEP tree-inventory authentication + bound `ExecutionLog`, raw hash + combined re-merge, positive dealt-MC eligibility, carried-forward prefix + deterministic-bytes full-plan compare, `--allow-dealt-mismatch=spec\|symmetry`) | ~950–1,150 lines | strict `pool_gate` for `simulation.bzl`; two-pass `list --pairing` + `compare` on `main` across all 1,143 pools + adversarial mutations | Step 0 (`commit 02399424d`) |
| **4h** | Swap `spec_simulations._compiler` (`LedareMeasurementCompile`) to `compile_rust`; measure Rust vs Step 0 times and peak RSS (Decided 3); update decision docs | ~100–150 lines | Every queried `<name>_compile_comparison` target green before swap (0 `LedareSimulate`) | 4f-2, 4g |
| **4i** | Add `_compile` PyO3 extension (`compile_extension.rs`); swap `data_run.py` and `measured.py` onto Rust (with lazy Noise-only runfiles `cell_devices`) | ~300–450 lines | `<name>_compile_comparison` / extension parity test holding `_compile.compile_bytes` byte-identical to `compile_rust` | 4h |
| **4j** | *(Conditional on 4h's Decided 3 measurements)* Record keeping `LedareMeasurementCompile` separate in `specs.md`, or fold into `spec_runner gather` | ~30 lines (doc) or ~450 lines (fold) | none (doc) or strict `pool_gate` across all 1,143 pools (fold) | 4h (and 4i if folding) |

#### Detailed per-MR plan

- **4a. Move compile input messages to `ledare/sim/compile/compile.proto`
  (Decided 6) and mechanically move `probed.rs`.**

  - *Scope, files and size (~700 lines):* create
    `ledare/sim/compile/compile.proto`, `ledare/sim/compile/probed.rs` and
    `ledare/sim/compile/BUILD.bazel` (`compile_proto`, public `compile_py_pb2`,
    `compile_rust_proto`, `session_buffa_proto`, `probed`); add
    `cell_devices_rust_proto` in `ledare/pdk/BUILD.bazel`; move `Simulation`,
    `Analysis`, `Op`, `Dc`, `Ac`, `Tran`, `Noise`, `Drive`, `Fixture`,
    `Annotated`, `Places`, `Place`, `Units`, `Unit`, `Condition`, `Gradient`,
    `Estimate` (and wire-identical `Swept`) out of
    `ledare/spec/measurements/protocol.proto` into `compile.proto` and have
    `protocol.proto` import it; mechanically move `Probed`, `spice_nodes`,
    `probed_with` and `probed` from `ledare/spec/runner/lookup.rs` into
    `ledare/sim/compile/probed.rs` (re-exported and called by
    `spec_decode::lookup`, with zero logic changes); update
    `ledare/spec/dut/dut.proto`, `ledare/spec/runner/BUILD.bazel` (aliasing or
    reusing `session_buffa_proto` and `compile_rust_proto` across `runner`,
    `view/spec` and `framework`),
    `framework_tests/public_api/{BUILD.bazel,dc_offset_test.py}` (exercising
    `compile_py_pb2`), and the 16 Python + 18 Rust files importing the moved
    messages.
  - *Comparison target (`manual`):* none (pure mechanical move; no Rust
    compilation logic yet).
  - *Gate:* strict solver gate (`pool_gate compare`, **0 pool, 0 plan, 0
    request, 0 identity diffs** — verifying `Requests.views` and pool identities
    are untouched by the `probed.rs` move — and 0 `LedareSimulate` executed
    across all 1,143 pools); `//framework_tests/private:probed_parity_test`,
    `//ledare/spec/runner:decode_test`, `//ledare/sim:kernel_closure_test`,
    `//ledare/spec/measurements:{api_allowlist_test,api_allowlist_found_test,programs_spec_test}`,
    `//framework_tests/public_api/...`, `//ledare/lint:every_proto`,
    `quantity_dimensions` and `bazel test //...` pass.
  - *Depends on:* Step 3 (`commit f0c6e76d8`).

- **4b. Leaf helpers (`gradient.rs`, `stress.rs`, `readback.rs`),
  `RunnerPoolInfo.final_plans`, and comparison target scaffold.**

  - *Scope, files and size (~950–1,100 lines):* create `ledare/sim/compile/`
    `{lib.rs,gradient.rs,stress.rs,readback.rs,leaves_tests.rs,compare_main.rs,compare.py}`;
    add `final_plans` (the `stage == stages` `round_<stages>/<type>_plans.binpb`
    files) to `RunnerPoolInfo` in `ledare/spec/simulation.bzl` without changing
    any action, input, output or flag; and add `<name>_compile_comparison`
    (tagged `["manual", "compile_comparison"]`) in `ledare/ledare.bzl` beside
    every `spec_simulations`, reading
    `RunnerPoolInfo.{first_inputs,plans,final_plans}` and `cell_devices`.
    `gradient.rs` ports `gradient.py` (`float_repr`); `stress.rs` ports
    `stress.py` and `spice_writer.py`'s `_stress`/`_counted` over
    `external_spice::Spice`; `readback.rs` ports `readback.py`'s `PARAMETERS`,
    `NEGATED`, `Shown.written`, `tags` and `named`. Leaves
    `ledare/spec/runner/readback.rs` untouched so no runner action reruns.
  - *Comparison target (`manual`):* explicitly queried
    `<name>_compile_comparison` labels (non-empty query result) across
    `//blocks/...`, `//ledare/...` and `//framework_tests/...` from a warmed
    cache with `--execution_log_json_file` proving **0 `LedareSimulate`
    executions**, holding Rust `gradient::shifted`,
    `stress::{apply_stress,count_mosfets}` and
    `readback::{named("show").written,tags}` identical to Python on every
    check's real fixtures (`places`, `stress_scale`, `external_spice`) and
    conditions.
  - *Gate:* every queried `<name>_compile_comparison` target passes (0 diffs, 0
    `LedareSimulate` executions); strict solver gate (`pool_gate compare` across
    all 1,143 pools: **0 diffs, 0 identity diffs, 0 `LedareSimulate`**, proving
    `RunnerPoolInfo.final_plans` changed no pool action); Rust unit tests cover
    `stress_test.py`, gradient tests (including float spelling edge cases:
    `-0.0`, subnormals, exponent boundaries) and `readback_test.py`'s
    command/tag/named refusals; `//ledare/sim:kernel_closure_test` and
    `bazel test //...` pass.
  - *Depends on:* 4a.

- **4c. Monte Carlo mismatch dealing (`mismatch.rs`).**

  - *Scope, files and size (~650–800 lines):* add isolated `@sim_crates`
    (`blake2`, `default_features = False`) in `MODULE.bazel` with lockfiles in
    `third_party/rust/sim/{BUILD.bazel,Cargo.lock,Cargo.Bazel.lock}`; port
    `mismatch.py` in `ledare/sim/compile/{mismatch.rs,mismatch_tests.rs}` with
    BLAKE2b-64 uniform extraction, pure-Rust AS 241 inverse normal written
    independently from Wichura's published method and coefficient tables (not
    from the paper's Fortran listing or CPython), an independently written
    pure-Rust correctly rounded exact sum from Shewchuk's published expansion
    algorithm (never reusing `//third_party/cpython:math` or translating
    CPython's `math_fsum`, per Decided 4; both sources recorded in
    `mismatch.rs`), 12-significant-digit rounding via
    `python_format::format_general(x, 12)`, and `Dealer` formatting with
    `python_format::format_g` for `scale:.6g`; add both independent
    implementations in `ledare/sim/compile/mismatch.rs` under
    `## Not translations` in
    [third_party/licenses/README.md](../../../third_party/licenses/README.md)
    per [docs/decisions.md](../../internal/decisions.md); extend
    `compare_main.rs`/`compare.py`.
  - *Comparison target (`manual`):* explicitly queried
    `<name>_compile_comparison` extended on every check's real Monte Carlo calls
    (warmed cache, 0 `LedareSimulate` executions): holds BLAKE2b uniform draws
    bit-for-bit identical, `Dealer::deal` expressions/order/`estimates`/`added`
    identical, and every `Draw::value(seed)` within `<= 1e-11` relative /
    `1e-12` absolute while logging exact counts and max delta of any draws whose
    12th significant digit differs under Decided 4 (including any difference in
    exact-sum tie behavior, which falls under Decided 4's exception).
  - *Gate:* every queried `<name>_compile_comparison` target passes (MR
    description reports the queried count, 0 `LedareSimulate`, and the count and
    max delta of any differing draws); `mismatch_tests` verify RFC 7693 BLAKE2b
    vectors, inverse normal symmetry/monotonicity/CDF accuracy, exact-sum
    correctness on ill-conditioned vectors and half-to-even ties, float spelling
    edge cases (`-0.0`, subnormals, exponent boundaries and `.6g`/`.12g` decimal
    ties), and `mismatch_test.py` properties; `//ledare/sim:kernel_closure_test`
    proves `@sim_crates` left the solver kernel unchanged; `bazel test //...`
    passes.
  - *Depends on:* 4b.

- **4d. SPICE writer (`spice_writer.rs`).**

  - *Scope, files and size (~1,200–1,400 lines):* port `spice_writer.py` in
    `ledare/sim/compile/{spice_writer.rs,spice_writer_tests.rs}` (`Sample`
    trait, `Names`, `micrometers`/`length`/`area` with exact `u128`
    round-half-to-even, `source_drain`, `source_value` using `float_repr`,
    `spice_name` and `device_line` matching `circuit::devices::Kind`
    exhaustively with no `_` arm, `mosfet_line`, `finger_lines`, `device_units`,
    `subckt_names`, `module_lines` over `external_spice` with per-batch
    `SpiceCache`, `check_subckt`, `check_nets`, `shift_external_spice`, and
    `subcircuits`); extend `compare_main.rs`/`compare.py`. *Natural split if it
    grows:* **4d-1** (schematic path: `Names`, diffusion geometry,
    `SourceValue`, `device_line`/`mosfet_line`/`finger_lines`, `subcircuits`)
    and **4d-2** (extracted SPICE path: `external_spice` + `SpiceCache`,
    `check_subckt`, `check_nets`, `shift_external_spice`, `module_lines`).
  - *Comparison target (`manual`):* explicitly queried
    `<name>_compile_comparison` (warmed cache, 0 `LedareSimulate` executions)
    extended to run both Python and Rust `spice_writer.module_lines` (with
    gradients and stress scales) and `spice_writer.subcircuits` (on
    manufacturable DUT modules) on every check's real fixtures, asserting **0
    byte diffs** in SPICE lines, `Stressed` and `Mosfets`.
  - *Gate:* every queried `<name>_compile_comparison` target passes with **0
    byte diffs** across both PDKs, prelayout and postlayout (0 `LedareSimulate`
    executions); Rust unit tests cover all `spice_writer` cases from
    `netlister_test.py` and `external_spice_ngspice_test.py` (refusals,
    `temper`/dotted-net checks, reserved subcircuits, exact half-to-even
    diffusion rounding ties, signed zero / subnormal / exponent-boundary float
    spelling, `SourceValue` waveforms); `//ledare/sim:kernel_closure_test` and
    `bazel test //...` pass.
  - *Depends on:* 4b.

- **4e. Netlister (`netlister.rs`).**

  - *Scope, files and size (~950–1,150 lines):* port `netlister.py` in
    `ledare/sim/compile/{netlister.rs,netlister_tests.rs}` (`Mismatch`
    implementing `spice_writer::Sample`, `varies`, `per_instance`
    `<module>__<path>` cloning preserving post-order DFS traversal / dict
    insertion order, `has_mosfets`, `placed` gradient cloning preserving
    traversal / insertion order, `circuit`, `lines_devices`, `flattened` noise
    devices, `placements`); extend `compare_main.rs`/`compare.py`. Because
    `netlister::circuit` writes symbolic `{ledare_sign*ledare_mm_k}` expressions
    rather than numeric draws, **even Monte Carlo mismatch netlists match Python
    byte-for-byte with zero exceptions**.
  - *Comparison target (`manual`):* explicitly queried
    `<name>_compile_comparison` (warmed cache, 0 `LedareSimulate` executions)
    extended to run Python and Rust `netlister.circuit` on every check's real
    fixtures and conditions (including gradients, Monte Carlo mismatch +
    estimates + declined estimates, stress scales and `Noise` `cell_devices`),
    asserting **0 byte diffs** in netlist text, `Dealer` draws/estimates/added,
    `Stressed`, `Mosfets` and flattened `devices`.
  - *Gate:* every queried `<name>_compile_comparison` target passes with **0
    byte diffs** (0 `LedareSimulate` executions); Rust unit tests port
    `netlister_test.py`'s cases (per-instance cloning, gradient+mismatch
    interaction, declined estimates, missing units or stress scale refusals,
    flattened noise devices) **plus dedicated fixtures whose DFS traversal order
    and lexical name order differ** (for both `_per_instance` + sequential
    `ledare_mm_*` numbering and `_placed`); `//ledare/sim:kernel_closure_test`
    and `bazel test //...` pass.
  - *Depends on:* 4c and 4d.

- **4f-1. Deck compiler library (`tolerances.rs`, `deck.rs`).**

  - *Scope, files and size (~1,100–1,300 lines):* add `tolerances.rs` and
    `deck.rs` (plus `deck_tests.rs`) calling `probed.rs` (already moved under
    strict gate in **4a**, so 4f-1 edits zero live runner/planner code) and
    porting `framework/protocol.py`'s `condition_of`/`driven`/`simulation_of`/
    `planned`, `conditions.py`'s `_simulator` mapping, `section_files.py`, and
    `simulator.py`'s deck compilation:
    - **`condition_of` (`framework/protocol.py:100`):** explicit quantity
      conversions via `value_in` (`temperature` in `"degC"`, `supply_scale` in
      `"1"`, `gradient.threshold` in `"V/m"` or `gradient.current_factor` in
      `"1/m"`), gradient polarity (`"nmos"`/`"pmos"`) and size presence
      validation, `swept` preservation, and explicit presence on
      `Estimate.scale` (distinguishing unset `None`, a declined estimate, from
      `Some(0.0)`, an active estimate with zero scale), feeding `_simulator`
      (`mismatch_params`, `process_params`, `monte_carlo_session` seed
      chunking);
    - **eager reachability validation + four independent per-field pruning
      walks** over `Fixture.testbench` + `Fixture.annotated` (matching
      `fixture_of` at `framework/protocol.py:243` and
      `simulator.py:1384-1454, 1600` without constructing `Block`s):
      1. *Eager validation of all reachable modules and annotations first:*
         starting from non-empty `testbench.top`, traverse every reachable
         module through `module.netlist.instances` without stopping early at
         annotated parents, verifying every referenced `instance.module` exists
         in `testbench.modules` and eagerly validating every reachable
         `Annotated` entry (`places`: `polarity` ∈ `{"nmos", "pmos"}`,
         `value_in(x, "nm")`, `value_in(y, "nm")`; `schematic`: valid top
         module), so an invalid child annotation beneath an annotated parent
         cannot escape;
      2. *Four independent per-field pruning walks:* descend
         `module.netlist.instances` from `testbench.top` independently for
         `places` (stopping only at a module with `HasField("places")`), `units`
         (stopping only at `HasField("units")`), `stress_scale` (stopping only
         at `HasField("stress_scale")`), and `schematic` (stopping only at
         `HasField("schematic")`), so a parent with `places` never masks a
         child's `units`, `stress_scale`, or `schematic`;
    - `driven` and `_structure` via
      `circuit::canonical::{module_hash, canonicalize}`;
    - `corner_sections`, `pdk_passives`, `pdk_diodes`, `soacheck`,
      `_check_noise`, `_check_noise_resistors`, `load_cell_devices`
      (`cell_devices_rust_proto`), `_saved`, `_saves` (`_SAVED_LONGEST` = 500
      chars), `_captured`, `_noise_totals`, `_deck`, `shared` and `seams`
      counted in Unicode scalar values (`chars().count()`), and SHA-256 `digest`
      of deterministic buffa `SessionRequest` bytes;
    - extend `compare_main.rs`/`compare.py` to compare `compile_simulation`
      simulation-by-simulation against Python's `framework.protocol.planned`.
    - *Natural split if it grows:* **4f-1a** (input adaptation: `condition_of`,
      four per-field annotation walks, `driven`, `simulation_of`, `_simulator`
      mapping) and **4f-1b** (deck emission: `tolerances`, `corner_sections`,
      passives/diodes/soacheck/noise, `_saved`/`_saves`/`_captured`/
      `_inner_nets`/`_deck`, char-counted `shared`/`seams`, `SessionRequest`
      digest).
  - *Comparison target (`manual`):* explicitly queried
    `<name>_compile_comparison` (warmed cache, 0 `LedareSimulate` executions)
    running Python and Rust simulation compilation call-by-call on every check's
    real `CompileInputs` and all rounds' plans (`0..=stages`): requires
    **byte-for-byte identical** `SessionRequest`, `PreparedSession` (`digest`,
    `shared`, `seams`, etc.) and `StressedSession` on every non-MC-mismatch
    call, and Decided 4 paired equality (identical stripped deck, `spiceinit`,
    `outputs`, normalized `shared`/`seams`, `PreparedSession` metadata and
    `StressedSession`) on every MC-mismatch call.
  - *Gate:* every queried `<name>_compile_comparison` target passes (0
    `LedareSimulate` executions; exact per-pool count of any differing
    MC-mismatch simulations logged); Rust unit tests cover `simulator_test.py`'s
    deck/validation/capture/noise/soacheck cases, `protocol_test.py`'s
    `condition_of` (including unset vs `0.0` `Estimate.scale` and unit
    conversions), eager validation + per-field annotation walks (including a
    parent carrying `places` above a child carrying
    `units`/`stress_scale`/`schematic`, and an **invalid child polarity or
    length unit beneath an annotated parent carrying `places`**),
    `driven`/`simulation_of` cases, and `SessionRequest` digest parity with
    Python `kernel.digest`; `//ledare/sim:kernel_closure_test` and
    `bazel test //...` pass.
  - *Depends on:* 4e.

- **4f-2. Deck compiler CLI binary (`compile_rust`) and end-to-end comparison.**

  - *Scope, files and size (~600–750 lines):* add
    `ledare/spec/measurements/framework/compile_main.rs` (`rust_binary`
    `:compile_rust`, using `lexopt`), implementing `compile.py`'s exact CLI
    (`--inputs`, `--plans`, `--responses`, `--read-back`, `--cell-devices`,
    `[--subset]`), strict `_paired` call-id validation, per-call compilation
    error isolation (`Response.error`, clean Rust error words without Python
    tracebacks), and fatal exit 1 on CLI/framing/I/O errors; add
    `compile_rust_test.py` (running `compile_test.py`'s full matrix including
    all 9 pairing refusal cases and `--subset` against `:compile_rust`) and
    `compile_rust_cell_devices_test` (`no_dependency_test` forbidding
    `//ledare/pdk:cell_devices` and `//third_party/ngspice` in `:compile_rust`'s
    runfiles); add Rust `ledare/sim/compile/compare_responses.rs` and switch
    `<name>_compile_comparison` to run `:compile` and `:compile_rust`
    **sequentially** end-to-end on every check's real `CompileInputs` and all
    rounds' `round_<n>/*_plans.binpb` files (`0..=stages`, including the
    terminal `stage == stages` round's `done` and error responses with
    `--subset`).
  - *Comparison target (`manual`):* explicitly queried
    `<name>_compile_comparison` (warmed cache, 0 `LedareSimulate` executions)
    invoking `:compile` then `:compile_rust` as standalone binaries on every
    check's real files across all rounds `0..=stages` (with `--subset` for
    `stage > 0`) and checking them with `compare_responses` (raw-bytes fast
    path, Decided 4 pairing for MC). Measure **peak RSS** of Python `:compile`,
    Rust `:compile_rust`, and Rust `compare_responses` on `current_dac`
    postlayout's 1.12 GiB `code_transfer` file and bound heavy comparison tests'
    concurrency (`size = "large"` / `--jobs` / `--local_resources=memory`) by
    that measurement.
  - *Gate:* every queried `<name>_compile_comparison` target passes across
    `//blocks/...`, `//ledare/...` and `//framework_tests/...` (0
    `LedareSimulate` executions; MR description reports peak RSS of both CLIs
    and `compare_responses` on `code_transfer`); `compile_rust_test` and
    `compile_rust_cell_devices_test` pass; `//ledare/sim:kernel_closure_test`
    and `bazel test //...` pass.
  - *Depends on:* 4f-1.

- **4g. Expose `gate_artifacts` and extend `//ledare/spec/gate:pool_gate` for
  Decided 4 Monte Carlo pairing and bound execution-log verification.**

  - *Scope, files and size (~950–1,150 lines):* add
    `OutputGroupInfo(gate_artifacts = ...)` to `_pool` and `_runner_pool` in
    `ledare/spec/simulation.bzl` (zero action changes); extend
    `ledare/spec/gate/{BUILD.bazel,gate.proto,lib.rs,cli.rs,tests.rs}` with
    `list --pairing` (`.binpb` listing identified by `Stage.plan` presence,
    capturing a fresh `--execution_log_json_file` directly from its own
    successful build and embedding `ExecutionLog` tied to `invocation_id` and
    `queried_pools`, authenticating exact current-build BEP `gate_artifacts`
    tree inventory vs plan inventory + `results_<n>`/`mismatch_results_<n>`
    children, raw file SHA-256 == BEP digest == stem + canonical re-encoding,
    combined-session unmerge + `preparation_merge::combined_request` re-merge
    equality, and positive dealt-MC eligibility),
    `--allow-dealt-mismatch=<scope>` (`spec` or `symmetry` only — never a broad
    `signoff` scope — keeping strict comparison outside scope, validating
    carried-forward `combined` prefixes on each side and normalizing both
    carried-forward and newly added `combined` slices, comparing normalized full
    `Preparation`s by deterministic encoded bytes `encode_to_vec()`, and
    matching `after.execution_log` with exact 1-per-path multiplicity and
    `cache_hit` reporting) as specified in
    [Decided 4](#decided-4-inverse-normal-isolated-blake2b-and-pool_gate-pairing);
    update
    [simulations.md](../../internal/simulations.md#comparing-pools-across-commits).
  - *Comparison target (`manual`):* strict `pool_gate` across all 1,143 pools
    (base vs 4g, observing unchanged plans and requests and zero logged solver
    work under the prescribed cache set-up; an output group that only names
    existing artifacts registers no action, by inspection); two-pass
    `pool_gate list --pairing` in one output base on `main` (pass 1 warming the
    local action cache from `~/.cache/bazel-disk`, pass 2 capturing a clean
    bound `ExecutionLog` with 0 `LedareSimulate` entries) and `compare` (strict,
    `--allow-dealt-mismatch=spec` and `--allow-dealt-mismatch=symmetry`) across
    all 1,143 pools (verifying BEP tree-inventory equality, raw-hash
    authentication, combined-session unmerge + re-merge byte equality and bound
    `ExecutionLog` verification on every real pool); plus adversarial unit/CLI
    tests:
    - changed dealt value passes with `--allow-dealt-mismatch=spec` (and
      `=symmetry` on a symmetry pool) and fails without it or with a mismatched
      scope, while `--allow-dealt-mismatch=signoff` / `electromigration` /
      `channel` are refused;
    - a `mismatch_models == true` session with `seed == 0` or lacking positive
      dealt-MC deck evidence (or `dealt_values_stripped == 0`) fails if its
      digest changes;
    - a stage with zero mismatch requests (`Stage.plan` present,
      `mismatch_members` empty) is accepted as a valid pairing listing, while
      missing/extra `mismatch_members` fail;
    - an extra request file in the current build's BEP tree inventory (or a
      mismatch against `results_<n>`/`mismatch_results_<n>`) fails inventory
      authentication;
    - digest-driven member reordering inside a re-merged combined session passes
      across both stage 0 and its carried-forward prefix in stage 1, while
      **reordered output groups inside a combined file fail re-merge
      authentication** and a mutated carried-forward prefix fails;
    - changed `PreparedInvocation.state`, `complete`, inactive-stage
      carried-forward session metadata, or **`+0.0` changed to `-0.0` in
      `StressedModule.scales`** fail deterministic-bytes full-plan comparison;
    - changed `ledare_sign`, non-dealt deck line, `shared`/`seams` off-by-one,
      non-MC request, or non-bijective digest collapse all fail;
    - bound `ExecutionLog` verification rejects a missing `execution_log`,
      mismatched `queried_pools`, duplicate `LedareSimulate` entries for the
      same `--request` path, a same-basename request from another pool or stage,
      or a missing expected path, and separates `cache_hit: true` from
      `cache_hit: false`;
    - a log record copied from another listing, with identical pools and paths
      (empty paths included) and a different invocation id, fails against the
      listing's own `PoolListing.invocation_id`;
    - a stage manifest whose bytes differ from its BEP digest, or one that BEP
      gives no digest, fails the listing before it is decoded.
  - *Gate:* `//ledare/spec/gate:pool_gate_test` passes; strict `pool_gate` (base
    vs 4g: 0 diffs, 0 identity diffs, 0 `LedareSimulate`) and full-repo two-pass
    `list --pairing` + `compare` across all 1,143 pools succeed;
    `//ledare/sim:kernel_closure_test` and `bazel test //...` pass.
  - *Depends on:* Step 0 (`commit 02399424d`; independent of 4a–4f).

- **4h. Swap `LedareMeasurementCompile` (`spec_simulations._compiler`) to Rust
  *(the MR where Monte Carlo requests change)*.**

  - *Scope, files and size (~100–150 lines):* change `_compiler` in
    `ledare/spec/simulation.bzl` (`spec_simulations`) from
    `//ledare/spec/measurements/framework:compile` to `:compile_rust`; update
    [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#the-simulator)
    ("Mismatch is dealt by device: ...") for Rust's own inverse normal (Decided
    4), [specs.md](../../internal/decisions/specs.md#the-runner) and
    [simulations.md](../../simulations.md) where they describe the deck compiler
    as Python.
  - *Comparison target (`manual`):* every queried `<name>_compile_comparison`
    target green before the swap (0 `LedareSimulate` executions).
  - *Gate:*
    1. Full-repo `pool_gate` in one checkout, one output base, and identical
       flags (base vs 4h): `list --pairing` at base warming the local action
       cache from `~/.cache/bazel-disk`, then `list --pairing` at 4h (which
       captures and embeds its own fresh `--execution_log_json_file` bound to
       that build's `invocation_id` and `queried_pools`), then
       `pool_gate compare --allow-dealt-mismatch=spec <before.binpb> <after.binpb>`:
       **0 pool, 0 kind, 0 stage, 0 identity diffs** across all 1,143 pools (all
       sign-off pools strictly 0 diffs); exact BEP tree-inventory equality on
       every pool and stage; **0 non-MC or non-eligible request diffs**; **0
       disallowed MC or deterministic-bytes normalized-`Preparation` diffs**
       (across both carried-forward and new `combined` slices); **exact 1-to-1
       multiplicity match** (exactly one `LedareSimulate` entry per derived
       pool+stage-qualified changed `--request` path, including combined
       sessions holding changed members, zero extras, zero missing, zero
       duplicates), with the report listing `cache_hit: true` (changed-key
       disk-cache hits) and `cache_hit: false` (actual solver executions)
       separately.
    2. Spec reports and spec views across the repo: every report/view of a pool
       with 0 changed MC requests is byte-identical; for any pool with changed
       MC requests, the MR description reports how many MC requests changed and
       which reported figures moved and by how much (every check passing).
    3. **Decided 3 measurement table** in the MR description comparing Rust
       `:compile_rust` vs Step 0 Python `:compile` (CPU time, wall time, and
       **peak RSS**) on the six `sky130A` pools (`ota`, `strongarm`,
       `current_dac`, prelayout and postlayout) plus one heavy `gf180mcuD`
       postlayout pool.
    4. `//ledare/sim:kernel_closure_test` and `bazel test //...` pass.
  - *Depends on:* 4f-2 and 4g.

- **4i. Swap in-process callers (`data_run.py` and `measured.py`) onto Rust
  (`_compile`).**

  - *Scope, files and size (~300–450 lines):* add byte-in/byte-out PyO3
    extension `ledare/spec/measurements/framework/compile_extension.rs`
    (`pyo3_module` `:compile_extension`, module `_compile`, mirroring
    `decode_extension.rs`), thin Python wrapper `compile_rust.py` whose runfiles
    fallback for `_main/ledare/pdk/<pdk>_cell_devices.binpb` is **lazy** — only
    resolving runfiles when `cell_devices is None` **and** the plans actually
    contain a `Noise` analysis (e.g. via
    `_compile.needs_cell_devices(plans_bytes)`, matching `simulator.py:906` so
    non-Noise callers never require `//ledare/pdk:cell_devices`, while keeping
    `//ledare/pdk:cell_devices` out of `:compile_rust`), and
    `compile_extension_test.py` (including a test proving non-Noise calls
    succeed without `cell_devices` in runfiles and Noise calls load it lazily);
    switch `ledare/spec/data_run.py` (`_plan_and_compile`, `compiled`,
    `answered_alone`) and `ledare/spec/measurements/framework/measured.py`
    (`_call`) onto it. Leave `compile.py` and `<name>_compile_comparison` in
    place for step 5's deletion MR so 4i stays minimal and reversible.
  - *Comparison target (`manual`):* `<name>_compile_comparison` mode (and
    `compile_extension_test.py`) asserting `_compile.compile_bytes` matches
    `:compile_rust` **byte-for-byte** on real `CompileInputs`/`plans` and all 9
    call-id pairing refusals + `--subset`.
  - *Gate:* strict solver gate (`pool_gate compare` against 4h: **0 diffs of any
    kind, 0 identity diffs, 0 `LedareSimulate`**); `compile_extension_test`,
    `data_run_test`, `//ledare/sweep/...`,
    `//ledare/spec/measurements/library/...` (all `measured.py` tests including
    `output_noise`), block `bench_calls` tests,
    `//ledare/spec/measurements:{api_allowlist_test,programs_spec_test}`,
    `//ledare/sim:kernel_closure_test`, and `bazel test //...` pass.
  - *Depends on:* 4h.

- **4j *(conditional on 4h's Decided 3 measurements)*. Action granularity
  decision.**

  - *Scope, files and size:* either a docs-only MR (~30 lines in
    [specs.md](../../internal/decisions/specs.md)) recording the decision to
    keep `LedareMeasurementCompile` separate with 4h's measured figures, or
    (only if 4h's measurements clearly favor folding and the lead approves) one
    MR (~450 lines across `ledare/spec/runner/{BUILD.bazel,rounds.rs,main.rs}`
    and `ledare/spec/simulation.bzl`) linking `//ledare/sim/compile` into
    `spec_runner gather` and removing `LedareMeasurementCompile`.
  - *Comparison target (`manual`):* none if docs-only; if folding, full-repo
    `pool_gate` across all 1,143 pools.
  - *Gate:* if folding, strict solver gate (**0 diffs, 0 identity diffs, 0
    `LedareSimulate`**), before/after build timings and peak RSS on `ota`,
    `strongarm` and `current_dac` in the MR description,
    `//ledare/sim:kernel_closure_test`, and `bazel test //...` pass.
  - *Depends on:* 4h (and 4i if folding).

## Step 7: sign-off's measuring in Rust

Detailed from main `e57cd53f6` (steps 0 to 5 merged, including step 5d
`commit e57cd53f6` and Deletion G `790d5f2b7`), incorporating the lead's step-6
decisions: one implementation of passive estimates in
`//ledare/pdk:estimates_rust` (wrapped by `estimates.py` via PyO3), strict gates
on **7d** and **7g** with no `pool_gate` `CalibrationState` pairing, and
deletion of the replaced Python sign-off measuring files left to step 8.

### Where sign-off's measuring stands after step 5

Every laid-out `(block, pdk)` pair in the repository (**221** live pairs: **59**
under `//blocks/...` \[30 `gf180mcuD`, 29 `sky130A`\], **3** under
`//framework_tests/...` \[2 `gf180mcuD`, 1 `sky130A`\], and **159** under
`//ledare/...` \[85 `gf180mcuD`, 74 `sky130A`\]) currently instantiates five
per-block Python `py_binary` tools in `ledare/ledare.bzl`:

- `name_<pdk>_electromigration_plan_tool`
  (`ledare/signoff/electromigration/plan.py`) for `electromigration_simulations`
  (**223** rules: 221 live + 2 `manual` analysis-test pools in
  `//ledare/tests/estimates_test`);
- `name_<pdk>_hot_carriers_plan_tool`
  (`ledare/signoff/hot_carriers/hot_carriers_plan.py`) for `channel_simulations`
  (**223** rules: 221 live + 2 `manual` analysis-test pools in
  `//ledare/tests/estimates_test`);
- `name_<pdk>_electromigration_readings_tool`
  (`ledare/signoff/pool_readings.py`) for `_pool_readings` (writes the readings
  files of all 9 pool checks; 221 live + 2 `manual` analysis-test targets);
- `name_<pdk>_symmetry_plan_tool` (`ledare/signoff/symmetry/plan.py`) for
  `symmetry_simulations` (223 rules: **221** live + 2 `fails_to_build_test`
  fixtures in `//ledare/tests/known_failure_test`);
- `name_<pdk>_symmetry_readings_tool` (`ledare/signoff/symmetry/read.py`) for
  `_symmetry_readings` (221 live targets).

`pool_gate`'s default query (`ledare/spec/gate/lib.rs:70`, excluding only
`deps(kind("fails_to_build_test rule", ...), 1)`) therefore returns **667**
sign-off pools (**223** `electromigration_simulations`, **223**
`channel_simulations`, **221** `symmetry_simulations`, including the four
`manual` `//ledare/tests/estimates_test` fixtures), alongside **476**
`spec_simulations` pools (**1,143** pools in all), and the 221 live pairs build
**1,105** per-block `py_binary` targets. Every block and variant across
`blocks/`, `framework_tests/` and `ledare/tests/` already uses a `.schi` or
`.schi.star` schematic file and either `spec_of_data` (`.bench` + `.spec`,
compiled into `name_hooks_spec.binpb`) or no spec at all, so none of the five
sign-off programs needs any block-specific Python code once ported.

**Closure of the five sign-off Python programs at `e57cd53f6`**
(`bazel query --noimplicit_deps`, main-repo `.py` files only): **82** files,
**22,949** lines (down from 84 files / 23,335 lines at `1832d75a7` and 82 files
/ 22,994 lines at `8388903a3` after Deletion G `790d5f2b7` trimmed
`ledare/layout` by 45 lines):

| Area | Files | Lines |
| -- | -: | -: |
| `ledare/signoff` | 26 | 5,889 |
| `ledare/sim` | 11 | 4,692 |
| `ledare/circuit` | 8 | 2,840 |
| `ledare/spec` | 6 | 2,740 |
| `ledare/layout` | 9 | 2,064 |
| `ledare/pdk` | 9 | 1,687 |
| `ledare/schematic` | 3 | 1,664 |
| `ledare` (top) | 9 | 1,009 |
| `ledare/quantity` | 1 | 364 |
| **Total** | **82** | **22,949** |

**Audit of `symmetry/plan.py --out` (resolving
[Sign-off's own measurements](#sign-offs-own-measurements)):** repo-wide search
confirms **zero** callers of `symmetry/plan.py` with `--out` across `blocks/`,
`ledare/`, `framework_tests/`, `tools/` and `docs/`. The branch has no callers
and is retired with `symmetry/plan.py` in step 8.

**Reconciliation of deletions between step 7 and step 8:** per
[The steps](#the-steps) item 8 ("Of sign-off: the measuring that step 7
replaced"), **step 7h deletes only step 7's temporary parity and comparison
scaffold** (added in **7a**–**7d**), leaving deletion of the 14 replaced Python
sign-off measuring files (**4,662 gross lines** across the files marked "deleted
in step 8" below, plus pruned functions in `pool_readings.py`,
`symmetry_program.py` and `pool.py`; **estimated ~4,200 net lines** after
extracting the small helpers below) to **step 8** once every live caller and
test has moved in **7e**–**7g**.

**Function-by-function audit of the 26 `ledare/signoff` files (plus
`ledare/pdk/estimates.py`) and what sweep, launchers, fixture generators and
tests still call after step 7** (resolving the note under
[Sign-off's measuring](#sign-offs-measuring)):

| File | Lines | Ported / replaced in step 7 | What still calls it after step 7 (kept until step 8 or beyond) |
| -- | -: | -- | -- |
| `signoff/symmetry/operating_point.py` | 712 | Whole (`flat_devices`, `current_probes`, `held_devices`, `metered`, `unit_bench`, `passive_bench`, `passive_analyses`, readers, `resting`, `unchecked_drops`; in-process `measure`/`unit_sigma`/`passive_spread` replaced) | Only `flat_devices` (~30 lines, zero simulator imports) is still called by `conformance_fixtures.py`, `resistor_currents_{fixtures,test}.py` and `hot_carriers_{fixtures,test}.py`; extract it to a tiny `flat_devices.py` (or `readings.py`) and delete `operating_point.py` in step 8 |
| `signoff/symmetry/calibration.py` | 566 | Whole (`identity`, `plan`, `_CalibrationBench`, `catalog`, `reduce`, `collected`, `reduced`; dead `batch` and `main` retired) | **None** after **7e**/**7g** — deleted in step 8 |
| `signoff/symmetry/plan.py` | 140 | Whole (`_catalog`, `main`, `--out` branch) | **None** after **7g** — deleted in step 8 |
| `signoff/symmetry/read.py` | 152 | Whole (`naming_problem`, `written`, `main`) | **None** after **7e**/**7g** — deleted in step 8 |
| `signoff/symmetry/taken.py` | 39 | Whole (`estimates`) | **None** after **7g** — deleted in step 8 |
| `signoff/electromigration/simulation.py` | 460 | Whole (`_DcTerminals`, `_ActivityTerminals`, `catalog`, `prepared`, `voltages`, `simulated`, `simulated_voltages`, `activity_terminals`, `dc_currents`, `dc_voltages`, `waveforms`, `voltage_waveforms`, `conditions_of`, `use_of`, `declared`, `_once`) | `conditions_of`, `use_of` and `declared` are still called by `pool_readings.py`'s synthetic fixture builder (`of_spec`/`base`), `sweep.py`'s non-simulating report metadata, `electromigration_fixtures.py` and `conformance_test.py` (move those ~75 pure-metadata lines into `readings.py` or a small `use.py`, and delete `simulation.py` in step 8) |
| `signoff/electromigration/plan.py` | 127 | Whole (`main`) | **None** after **7f** — deleted in step 8 |
| `signoff/hot_carriers/hot_carriers_plan.py` | 110 | Whole (`main`) | **None** after **7f** — deleted in step 8 |
| `signoff/channels.py` | 269 | Whole (`channel_deck`, `ChannelSimulation`, `channel_vector`, `channels_of`, `channels_from`, `catalog`, `bound`, `simulated`) | **None** after **7e**/**7f** — deleted in step 8 (`channel_readings.py` already constructs `Channels` directly) |
| `signoff/pool_simulations.py` | 56 | Whole (`Simulations`, `loaded`) | **None** after **7f** — deleted in step 8 |
| `signoff/pool_readings.py` | 677 | Bazel action & simulation paths (`main`, `written`, `_bound_once`, `_simulated_once`, `in_process`, `channel_reader`, `_channel_simulations`); live test callers (`sweep_test.py`, `pool_checks_test.py`, `readings_test.py`, `poly_currents_test.py`, `channel_readings_test.py`, `electromigration_report_test.py`) all migrated in **7c**/**7e**/**7f** | Synthetic fixture builders (`READERS`, `Reads`, `declared_part`, `children_of`, `base`, `_part`, `_channels_part`, `of_spec`, ~180 lines with zero simulator/preparation imports) stay for `electromigration_fixtures.py`, `conformance_fixtures.py`, `conformance_test.py`, `pool_measuring_test.py`, `high_voltage_wells_test.py`, `resistor_currents_test.py`, `readings_test.py` and `poly_currents_test.py`'s non-simulating cases; Bazel/simulation paths pruned in step 8 |
| `signoff/symmetry/symmetry_program.py` | 271 | `planned` (replaced by in-process `signoff_symmetry` link in Rust planner; pruned in step 8) | `symmetry_report`, `report_of`, `Asked`, `_asked`, `_readings`, `_run` stay for `sweep.py`, `check_test.py` and `mirror_test.py` (driving the Rust `symmetry_report` binary) |
| `signoff/symmetry/mirror.py` | 321 | `needs_operating_point`, `needs_units`, `unit_of`, `symmetric` (already in `signoff_symmetry` or ported into `signoff_measure`) | `OperatingPoint`, `PassiveUnit`, `MirrorError`, `NO_SPEC`, `UNMEASURED`, `refused`, `symmetric`, `unit_of` stay for `symmetry_program.py`, `group_comparisons.py`, `mirror_test.py` and `sweep.py` |
| `signoff/symmetry/mirror_rules.py` | 54 | Already in `signoff_symmetry` | `DROPS`, `RULES`, `COUPLING`, `group_name` stay for `mirror.py` and tests |
| `signoff/symmetry/symmetry_readings.py` | 298 | Proto assembly (`calibration_part`, `declared_part`, `netlist_part`, `drops_unchecked`) ported to Rust | `SymmetryReadings`, `Calibration`, `Units`, `calibration_part`, `declared_part`, `netlist_part`, `drops_unchecked`, `in_process` stay for `symmetry_program.py`, `sweep.py` and `symmetry_readings_test.py` |
| `signoff/readings.py` | 445 | Proto assembly (`condition_part`, `currents_part`, `voltages_part`, `described`, `stated_conditions`) ported to Rust | `Readings`, `VoltageReadings`, `VoltageWaveforms`, `Voltages`, `PoolPart`, `FAILURES`, `condition_part`, `currents_part`, `voltages_part`, `cycled`, `held_conditions`, `described`, `stated_conditions` stay for `pool_readings.py`'s synthetic builders, `recordings.py`, `sweep.py` and fixture tests |
| `signoff/hot_carriers/channel_readings.py` | 164 | `channels_part`, `recorded` ported to Rust | `ChannelReadings`, `channels_part`, `recorded`, `FAILURES` stay for `pool_readings.py`'s synthetic builders, `hot_carriers_fixtures.py` and `channel_readings_test.py` |
| `signoff/channel_values.py` | 36 | Rust equivalents in `signoff_measure` | `Channels`, `ChannelsError`, `Series` stay for `channel_readings.py`, `recordings.py` and tests |
| `signoff/electromigration/entering.py` | 117 | `period` ported to Rust (`extract.rs`) | `Currents`, `Measured`, `Waveforms`, `period` stay for `readings.py`, synthetic fixtures and `entering_test.py` |
| `signoff/electromigration/at.py` | 25 | Rust key struct in `signoff_measure` | `At` stays for `readings.py`, `channel_readings.py`, `pool_readings.py` and tests |
| `signoff/electromigration/shapes.py` | 140 | `ElectromigrationError` string formatting mirrored in Rust | `ElectromigrationError`, `Face`, `Flat`, `plates`, `regions` stay for `readings.py`, `limits.py` and `shapes_test.py` |
| `signoff/electromigration/limits.py` | 132 | Limits read from `DescriptorAnswers` via `signoff_readings::limit_column` | `Limits`, `limits_of`, `limited`, `derating`, `estimate_overrides`, `uncovered` stay for `electromigration_fixtures.py`, `pool.py`, `sweep.py` and `limits_test.py` (split from `simulation_test.py` in step 8) |
| `signoff/electromigration/__init__.py` | 47 | — | Package exports kept for surviving modules |
| `signoff/pool.py` | 132 | `Simulations` and `simulations_of` pruned in step 8 | `Given`, `planned_limits`, `filled_descriptor` stay for `sweep.py` and report launchers |
| `signoff/pool_measuring.py` | 126 | Error-class mapping mirrored in Rust | `ERRORS`, `count`, `declare`, `unchecked` stay for `pool_readings.py` and `pool_measuring_test.py` |
| `signoff/programs.py` | 273 | — | `run`, `ProgramError`, `located`, `raised` stay as the subprocess runner for all Rust sign-off binaries in `sweep.py`, fixture generators and tests |
| `ledare/pdk/estimates.py` | 241 | `taken`, `own_figure` and `dealt` move into `//ledare/pdk:estimates_rust` (**only** implementation); `estimates.py` becomes thin wrappers over `//ledare/pdk:estimates_extension` (`ledare.pdk._estimates`) in **7a** | Python runfiles/proto loader (`load`, `parsed`, `listed`, `library`, word tables) and thin wrappers over `_estimates` stay for `ledare/spec/dut`, `answers.py`, `planned_estimates.py`, `sweep.py` and `estimates_test.py` (zero duplicate `taken`/`own_figure`/`dealt` logic) |

### Package layout, crate order, cache-key isolation and shared binaries

Step 7 reuses the existing Rust crates built in `layout_in_rust` and steps 1–4
wherever they already own a responsibility:

- **`ledare/sim/compile` (existing crate `sim_compile`):**

  - `compile.proto`: add `repeated uint32 session_seeds = 12;` on `Condition`
    and `bool device_currents = 5;` on `Simulation` (per
    [Sign-off's own measurements](#sign-offs-own-measurements)).
  - `adapt.rs`: when `Condition.session_seeds` is non-empty, pass it directly
    into `SimulatorConfig.session_seeds` (validating that `seed` is present);
    when unset (every spec pool), preserve the exact `monte_carlo_session`
    chunking logic (**0 wire or deck byte changes** on all spec pools).
  - `deck.rs`: when `Simulation.device_currents` is true, refuse shared sessions
    (`"a channels' simulation shares no session"`) and emit
    `.options savecurrents_bsim4` immediately before `.control` (byte-identical
    to `channels.channel_deck`).

- **`ledare/pdk` (new library `//ledare/pdk:estimates_rust` and private PyO3
  extension `//ledare/pdk:estimates_extension`, ~240 lines combined):** the
  **single** implementation of `taken`, `own_figure`, `dealt` (returning plain
  `Dealt` structs with zero dependency on `ledare/sim/compile`), and the shared
  `resting` phrase formatter (`resting_words`,
  `firmness_words`/`estimated_words`, `resting_of_cell`) over
  `estimate_part_rust_proto`, `pdk_rust_proto`, `quantity_rust` (`"%*um"`), and
  `python_format_rust` (for exact Python `ValueError` float formatting).
  `ledare/pdk/estimates.py`'s `taken`, `own_figure`, and `dealt` become thin
  wrappers over `ledare.pdk._estimates` (`//ledare/pdk:estimates_extension`,
  private to `//ledare/pdk`, tested by `//ledare/pdk:estimates_extension_test`),
  and `ledare/spec/words.rs:223` (`resting`) calls
  `estimates_rust::resting_words` so spec pools, sweeps, reports and symmetry
  calibration share one implementation with zero duplicate logic (see
  [Passive units' estimates](#passive-units-estimates)).

- **`ledare/layout/extraction:marks_rust` (existing `marks.rs`, +20 lines):**
  adds `naming_error` and `naming_problem` (port of
  `extracted_marks.py:naming_error`) using the existing `UNNAMED` constant.

- **`ledare/spec/runner:decode` (existing crate `spec_decode`, +50 lines):**
  `Results::file` (`ledare/spec/runner/results.rs:113-141`) currently caches
  every decoded `SessionResult` in
  `self.read: BTreeMap<(String, bool), SessionResult>`, so building a streaming
  reader on `Results::result` would retain every post-layout transient waveform
  in memory. Instead, add an **uncached / single-entry-bounded** raw-plot reader
  on `Results` (e.g. `read_raw_plots_uncached` plus a 1-entry
  `last_combined: Option<((String, bool), SessionResult)>` cache for combined
  sessions): single-member transient sessions (`Tran` never combines because
  `shares([Tran]) == false`) bypass `self.read` completely and drop raw bytes +
  `raw_plot::Plot` immediately after slicing to `period`, while combined
  sessions (DC `Op`s) are read grouped by parent combined-session digest so each
  combined file is decoded once, every member extracted, and the `SessionResult`
  evicted immediately before loading the next session. Preserves
  combined-session unwrapping and `Unread::Data`/`Unread::Io` separation without
  touching `protocol.proto`.

- **`ledare/signoff/symmetry:symmetry_rust` (existing crate `signoff_symmetry`,
  +50 lines):** adds an in-process `Spreads::Collecting` mode and
  `report::plan_calibrations(...)` so the Rust symmetry planner links
  `signoff_symmetry` directly and collects all deduplicated MOSFET
  `(unit, amperes)` and passive `Device` requests in **one** call to
  `groups::compare_groups` (preserving exact request order and keeping pairs'
  refusals the report's, eliminating the 7 subprocess launches of
  `symmetry_report --plan` on `folded_cascode`).

- **`ledare/signoff/measure/` (new subpackage, crate `signoff_measure`):** owns
  the pure-Rust sign-off measurement logic with **no dependency on
  `//ledare/sim/solver`, `//ledare/pdk:cell_devices`, or the `spec_runner`
  binary**:

  - `identity.proto` (landed in **7b**, shared by **7c** and **7d**):
    `PoolIdentity` message built from each pool's immutable inputs (pool kind,
    block label, PDK descriptor bytes, placed circuit `Package` bytes, optional
    `DataSpec` `hooks_spec.binpb` bytes, parameters and requirements bytes,
    `DescriptorAnswers` or mismatch `EstimatePart` bytes + declined/override
    settings, and for symmetry the extracted SPICE text). Every planner writes
    `Preparation.identity = sha256(PoolIdentity.encode_deterministic())`,
    **including empty pools** (no spec, `no_dc_state` + `no_activity`, or
    symmetry with nothing to calibrate), so empty pools keep their binding to
    the PDK, circuit, spec/answers, and extracted netlist (matching
    `calibration.py:543-545`);
  - `transform.rs`: `flat_devices` (reusing `signoff_devices::flat_devices` from
    `ledare/signoff/voltages/devices.rs`), `current_probes`, `held_devices`,
    `metered`, `unit_bench`, `passive_bench`, `passive_analyses` over
    `circuit::Package`;
  - `extract.rs`: `read_currents`, `read_voltages`, `metered_currents`,
    `metered_voltages`, `passive_values`, `channel_vector`, `channels_of`, and
    `period` (linear boundary interpolation matching `entering.py:period` /
    `np.interp`, using the uncached/bounded `spec_decode` reader);
  - `hooks.rs`: `HooksSource` trait + `DataSpecHooks` wrapping
    `spec_fixtures::hooks::Hooks` directly on `name_hooks_spec.binpb`
    (`ledare.spec.DataSpec`) combined with the variant's own `Package`, `Pdk`,
    parameters and requirements bytes, plus `DeclaredSpec`, `use_of` (via
    `params::extract_lifetime`), and `conditions_of` (via
    `signoff_readings::limit_column`);
  - `prepared.rs` (crate `signoff_prepared`, landed in **7c**, adopted by
    **7d**): the one implementation of a sign-off pool's stages that every
    planner and reader shares, as `preparation.py` plans and reads them. It
    covers the stage transitions (`Measurement`, `plan_stage`), the plan's
    validation, the read-back of the stress before decoding (`data_of`), and
    `upb_maps.rs`, the map encoder in upb's key order. It converts a compiled
    deck to a plan's sessions through `compile_protocol.rs`'s one conversion,
    `prepared_session`;
  - `em_plan.rs`, `channels_plan.rs`, `pool_readings.rs` (crate
    `signoff_layout_pools`): 2-stage EM planner, 1-stage channel planner, and
    9-check `PoolReadings`/`HotCarriersReadings` writer. `children_of` reads
    `name_<pdk>_declarations.binpb` via `declarations_rust_proto` and
    `--child=<field>|<target>|<module:function>|<path>`. It names, as
    `pool_readings.py` does, the first child of the instance's own child's
    generator and parameters, valid because `ledare/params/merge.rs:477` forbids
    variants from overriding child parameter fields and
    `ledare.procedural.Instance` names only the child field;
  - `symmetry_plan.rs`, `symmetry_readings.rs`: 3-stage calibration planner
    (phase 0 typical DC state `Op` with probes — or jumping directly to phase
    2's passive units in `stage_0` when `needs_units` holds without a DC state —
    phase 1 `held_devices` `Op`, phase 2 `SAMPLES = 100` in complete 32-seed
    `session_seeds` chunks, phase 3 done) and `SymmetryReadings` writer
    (`naming_problem`, complete-sample validation in original sample order
    `1..=samples`, `statistics::sigma().lower` reduction, `compare::symmetric`
    refusal ordering, `declared_part`, `external_spice::parse`).

- **Five shared `rust_binary` targets (zero per-block `py_binary` tools):**

  - `//ledare/signoff/electromigration:plan_rust`
  - `//ledare/signoff/hot_carriers:plan_rust`
  - `//ledare/signoff:pool_readings_rust`
  - `//ledare/signoff/symmetry:plan_rust`
  - `//ledare/signoff/symmetry:read_rust`

  Switching `simulation.bzl` and `ledare.bzl` to these five binaries deletes all
  **1,105** per-block `py_binary` tool targets (`5 × 221`) and their
  `PyCompile`/`PythonZipper`/`RunfilesTree` actions, and drops `--generator`
  from every sign-off pool and readings action.

- **One shared in-process Python driver (`ledare/signoff/local_pool.py`, ~180
  lines):** mirrors `ledare/spec/preparation.py:local` stage for stage for
  `sweep.py`, the five simulating fixture generators, and surviving tests (with
  no PyO3 extension needed, matching `layout_in_rust`'s Decided 18 for report
  binaries):

  1. **Per-variant hook inputs:** `hooks_spec.binpb` (`DataSpec`) holds only the
     block's static `.bench`/`.spec`/descriptors/types. For each sweep variant
     (or test fixture), `local_pool.py` writes the variant's own `circuit.binpb`
     (`dut.package`), `pdk_descriptor.binpb`, `parameters.binpb`,
     `requirements.binpb`, `pool_answers.binpb` (or mismatch `EstimatePart`
     `.binpb`s + `--declined-estimate`/ `--estimate-override`), optional
     `declarations.binpb` + `--child`, and (for symmetry) `extracted.spice`,
     passing them beside `--spec-file=<hooks_spec.binpb>` so the Rust binaries
     build a fresh per-variant `spec_fixtures::load::Loaded`.
  2. **Simulated stages (`stage < stages`) — planning + `preparation_merge`:**
     for each simulated stage `0..stages`, runs the Rust planner binary with
     `--simulation-previous=stage_<stage-1>.binpb` (for `stage > 0`) and all
     earlier `results_*` / `mismatch_results_*` directories to write
     `plan_<stage>.binpb` (copying `previous.combined`, `seen_requests` and
     `seen_mismatch_requests` verbatim, matching `preparation.py:454-460`) and
     raw `requests_<stage>/`; then invokes
     `//ledare/spec/merge:preparation_merge` — the exact binary Bazel's
     `LedareMerge` runs — reading `plan_<stage>.binpb` and `requests_<stage>/`
     to write merged `stage_<stage>.binpb` (preserving earlier `combined` and
     appending this stage's newly combined sessions and `seen_*`),
     `sessions_<stage>/`, and `mismatch_sessions_<stage>/`.
  3. **Solving with session reuse, model roots, worker limits and timeout:**
     computes `fresh` sessions by subtracting `plan_<stage>.binpb`'s
     `seen_requests` / `seen_mismatch_requests` from `stage_<stage>.binpb`'s;
     schedules them via `session_cache.spread` and `map_conditions` under the
     caller's `LEDARE_WORKERS` budget; executes each session via
     `session_cache.execute(request, root, ngspice, environment, timeout=timeout)`
     using `pdk_lib.mismatch_root(pdk)` when `mismatch_models=True` and
     `pdk_lib.models_root(pdk)` otherwise, with a positive integer finite
     `timeout` (default 3600 s); wraps combined-session failures with the member
     invocation IDs (matching `preparation.local:717-724`); writes
     `<digest>.binpb` into `results_<stage>/` or `mismatch_results_<stage>/`;
     and advances to `stage + 1` with `stage_<stage>.binpb` as
     `--simulation-previous`.
  4. **Terminal stage (`stage == stages`), `combined` propagation & failure
     isolation:** at `stage == stages`, runs the Rust planner with
     `--simulation-final`, `--simulation-previous=stage_<stages-1>.binpb` (the
     last simulated stage's merged manifest, carrying every earlier stage's
     `combined` mappings and `seen_*`), all `results_0..stages-1` and
     `mismatch_results_0..stages-1` directories, an empty `requests_<stages>/`,
     and `--simulation-plan-out=stage_<stages>.binpb` — writing the terminal
     `Preparation` **directly** to the readers' manifest path
     `stage_<stages>.binpb` and skipping the no-op terminal merge (matching
     `preparation.local:655-657`, which returns the terminal `plan` directly).
     Because the Rust planner validates every invocation is `complete` under
     `--simulation-final`, copies `previous.combined`, `previous.seen_requests`
     and `previous.seen_mismatch_requests` verbatim from
     `stage_<stages-1>.binpb`, and emits zero new requests,
     `stage_<stages>.binpb` carries every earlier stage's `combined` mappings
     and complete terminal state (`CalibrationState`) — byte-identical to what
     Bazel's `_pool` writes after its no-op terminal `preparation_merge` on
     empty requests (`ledare/spec/merge/lib.rs:535-539`). `local_pool.py` passes
     `--simulation-manifest=stage_<stages>.binpb` (and
     `--channel-manifest=stage_1.binpb` for hot-carrier channels) together with
     every `results_0..stages-1` and `mismatch_results_0..stages-1` directory to
     `pool_readings_rust` / `symmetry:read_rust`, preserving cross-variant
     session reuse (`test_variants_alike_simulate_once`) and per-check failure
     isolation (`pool_measuring.ERRORS` -> `error`, `readings.FAILURES` ->
     `failure_type`/`failure`, `test_a_pool_that_fails_is_each_checks_error`).

**Cache-key isolation:**

- **Zero solver-kernel invalidation:** step 7 never touches
  `ledare/sim/session.proto`, `ledare/sim/BUILD.bazel`'s prost
  `session_rust_proto`, `ledare/sim/solver/*`, or `@crates`. Every MR runs
  `//ledare/sim:kernel_closure_test` in its gate.
- **`compile.proto` edit in 7a:** `compile.proto` is imported by
  `protocol.proto`, so adding optional fields `session_seeds` and
  `device_currents` recompiles `:compile_rust` and `:spec_runner` once,
  rerunning `LedareMeasurementCompile` and `LedarePlan` (~10 s total across the
  repo) to **identical bytes** (**0 `LedareSimulate` actions**).
- **Estimate isolation preserved:** `electromigration_simulations` and
  `channel_simulations` continue to read only `<name>_pool_answers.binpb`
  (preserving `ledare/tests/estimates_test/pool_estimates.bzl`'s
  `absent_inputs = ["estimated_licon_electromigration"]`);
  `symmetry_simulations` reads only the PDK's mismatch `EstimatePart` binary
  protos (`//ledare/pdk:<pdk>_<name>_read_binpb`), never unrelated EM/voltage
  estimates.
- **Split swaps with narrow identity scopes:** EM + channel pools swap in **7f**
  (`--allow-identity-changes=electromigration_simulations,channel_simulations`,
  strict 0-diff / 0-`LedareSimulate` gate) and symmetry pools swap in **7g**
  (`--allow-identity-changes=symmetry_simulations`, strict 0-diff /
  0-`LedareSimulate` gate), so neither swap can hide identity changes in the
  other kind or in `spec_simulations`.

### Passive units' estimates

Resolving the open choice in
[Sign-off's own measurements](#sign-offs-own-measurements) and following the
lead's requirement of **one implementation** (no duplicate Python and Rust
copies of `taken`/`dealt`): **move `estimates.py`'s `taken`, `own_figure`, and
`dealt` into `//ledare/pdk:estimates_rust` as the only implementation, wrap it
from `ledare/pdk/estimates.py` through a new private PyO3 extension
`//ledare/pdk:estimates_extension` (`ledare.pdk._estimates`), and have
`symmetry_plan.rs` read the already-built `//ledare/pdk:<pdk>_<name>_read_binpb`
(`ledare.EstimatePart`) files directly** via `--estimate=<path>`,
`--declined-estimate=<name>` and `--estimate-override=<name>|<value>`.

**Why one implementation (and audit of existing Rust helpers):**

1. **No silent divergence between spec pools and sign-off:** Python's
   `ledare/pdk/estimates.py` feeds every spec pool through `ledare/spec/dut`
   (and `planned_estimates.py`, `sweep.py`), while Rust feeds symmetry
   calibration. Two copies of `taken`/`dealt` could drift without any test
   noticing. Making `//ledare/pdk:estimates_rust` the sole implementation — with
   `ledare/pdk/estimates.py`'s `taken`, `own_figure`, and `dealt` as thin
   wrappers over `ledare.pdk._estimates` preserving every `ValueError` string
   (using `python_format::float_repr`, held by `estimates_extension_test.py`,
   `estimates_test.py`, `dut_test.py`, and `sweep_test.py`) — eliminates that
   risk completely.
2. **`ledare/listing.rs:405` `taken` is distinct:** `listing.rs`'s `taken` is a
   `judges`-tagged parser of CLI `--declined-estimate`/`--estimate-override`/
   `--estimate-figure` string arguments (checking that every figure has an
   override), whereas `estimates.py:170`'s `taken` validates a block's choices
   against loaded `EstimatePart` messages (unknown name, declined-and-overridden
   overlap, non-positive figure). They do different jobs and cannot be merged.
3. **Reuse one single implementation of `resting`'s four phrases:**
   `ledare/spec/words.rs:223` (`resting(&ChosenMismatch)`) produces the **exact
   same four phrases** as `operating_point.py:586` (`resting(pdk, cell, ...)`),
   but `//ledare/spec:reading_rust` (which owns `words.rs`) is tagged `judges`
   and forbidden from planners and `//ledare/spec/dut` (`reading_imports_test`,
   [verification.md](../../internal/decisions/verification.md)). Putting the
   single pure phrase formatter (`resting_words`,
   `firmness_words`/`estimated_words`, and `resting_of_cell`) in non-judging
   `//ledare/pdk:estimates_rust` lets **both** `ledare/spec/words.rs:223` (which
   already links `pdk_rust_proto`, `quantity_rust`, and `python_format_rust`)
   and `symmetry_plan.rs` share it with zero duplicate wording and without
   crossing the `judges` boundary.
4. **Why a new private PyO3 extension `//ledare/pdk:estimates_extension` is
   needed** (following
   [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md)):
   - `//ledare/pdk` currently has no `pyo3_module`.
   - pdks_and_tools.md keeps each extension to one purpose and its own package's
     Python, "an extension of its own" so that its importers load no other's:
     `//ledare/quantity:quantity_extension` only for `quantity.py`,
     `//ledare/spec:expectations_extension` for `spec.py`, the layout's `_core`
     for the layout. Hosting the estimates in another package's extension would
     have `ledare/pdk/estimates.py`, and through it `ledare/spec/dut` and the
     sweep, load that extension and all it links. It would also put PDK code in
     that package.
   - `//ledare/spec:reading_extension` is also tagged `judges` and kept out of
     `//ledare/spec/dut`.
   - `//ledare:parameters_extension` is private to `//ledare` (`parameters.py`/
     `requirements.py`) and pulls `params_rust` and `buffa-descriptor`
     reflection.
   - A small private extension `//ledare/pdk:estimates_extension`
     (`ledare.pdk._estimates`, `visibility = ["//visibility:private"]`, tested
     by `//ledare/pdk:estimates_extension_test`) links only `:estimates_rust`
     (which links only `:estimate_part_rust_proto`, `:pdk_rust_proto`,
     `//ledare/quantity:quantity_rust`, and `//ledare:python_format_rust` — zero
     `compile_rust_proto`, `estimates_rust_proto`, `signoff_rust_proto`, or
     `judges` dependencies), keeping every `no_dependency_test` green.
5. **Why symmetry reads `//ledare/pdk:<pdk>_<name>_read_binpb` directly:**
   - `DescriptorAnswers` (`ledare/pdk/answers.bzl`, `ANSWERS`) fills
     `Signoff`/`DescriptorSignoff` (EM/voltage/diode/poly limits), never
     `MismatchEstimate` — reusing it would require extending `answers.bzl` and
     adding a per-block answers action just to wrap a 2-field `EstimatePart`
     file the build already emits.
   - `BlockUnderTest` (`ledare/spec/dut`) exists only for blocks with a spec
     (`spec_simulations`), whereas symmetry runs on spec-less blocks (e.g.
     `blocks/dac_comparator`, `framework_tests/private:current_dac_bits`) and
     must not depend on `spec_simulations`.
   - Passing only the PDK's mismatch `EstimatePart` `.binpb` files keeps
     symmetry's action inputs narrow so edits to EM or stress estimates never
     rerun any symmetry planning action.

### Sign-off test fixtures' Python specs (Decided 8)

Complete per-fixture audit of every Python `Spec` class in the four shared
fixture libraries named in Decided 8 plus every sign-off unit/integration test
and `ledare/layout/check_test.py`:

| File | Python `Spec` class | Simulates? | Converts to `.spec`? | Reason / how exceptions feed the Rust planners |
| -- | -- | -- | -- | -- |
| `electromigration/inverters.py` | `BiasedSpec` | Yes | **Yes** (`inverter_biased.spec` + `inverter.bench`) | Standard `midway` DC state (`vdd/2` on `a`), `Use` requirements, `Length` parameters |
| `electromigration/inverters.py` | `LogicSpec` | Yes | **Yes** (`inverter_logic.spec` + `inverter.bench`) | Standard `cycling` pulse `0..vdd` into `20 fF` load, `period = 2 ns` (`PERIOD_S = 2e-9`) |
| `electromigration/inverters.py` | `IdleSpec` | No | **Yes** (`inverter_idle.spec` + `inverter.bench`) | `no_dc_state` + `no_activity` reasons |
| `diode_bias/diode_bias_fixtures.py` | `BothSpec` | Yes | **Yes** (`diode_both.spec` + `inverter.bench`) | Declares both `midway` DC state and `cycling` activity on `a, y, vdd, vss` |
| `diode_bias/diode_bias_fixtures.py` | `IdleSpec` | No | **Yes** (`diode_idle.spec` + `inverter.bench`) | `no_dc_state` + `no_activity` (`"idle"`) |
| `signoff/testing.py` | `LoadedSpec` | Yes | **Yes** (`loaded.spec` + `inverter.bench`) | Same ports `a, y, vdd, vss`, `midway` `vdd/2` DC state |
| `electromigration/electromigration_fixtures.py` | `_Steered` | No | **Yes** (`pair_steered.spec` + `pair.bench`) | `balanced` (`typical = True`), `high_inp` (`steered = "inp"`), `high_inn` (`steered = "inn"`) on `differential_pair` |
| `electromigration/electromigration_fixtures.py` | `_Slewing` | No | **Yes** (`pair_slewing.spec` + `pair.bench`) | `balanced` (`typical = True`), `slewing` (`activity(..., steered = ("inn", "inp"))`); never simulated |
| `electromigration/electromigration_fixtures.py` | `_OneWay` | No | **Yes** (`pair_one_way.spec` + `pair.bench`) | `balanced` (`typical = True`), `high_inp` (`steered = "inp"`) |
| `electromigration/electromigration_fixtures.py` | `_Wrong` | No | **Yes** (`pair_wrong.spec` + `pair.bench`) | `steered = "tail"` passes `spec_format::check` because `tail` is a port of `differential_pair` (`check.rs:3474` checks port existence, while `steering_problem` in the EM report catches that `tail` has no mirror pair) |
| `electromigration/electromigration_fixtures.py` | `_Balanced` | No | **Yes** (`pair_balanced.spec` + `pair.bench`) | `balanced` (`typical = True`), `no_steering = "a follower of a DC level"` |
| `symmetry/operating_point_test.py` | `_MirrorSpec`, `_UnbiasedSpec` | Yes | **Yes** (`mirror.spec`, `mirror_unbiased.spec` + `mirror.bench`) | Real `10 uA` into `iin`, `vdd/2` on `iout` testbench; replaced by Rust tests in **7b**/**7d** |
| `ledare/layout/check_test.py` | `_MirrorSpec`, `_MirrorSpecWithoutPoint` | Yes | **Yes** (reuse `mirror.spec`, `mirror_unbiased.spec`) | Identical mirror fixture (`check_test.py:210-228`) |
| `symmetry/calibration_test.py` | `_Undeclared` | No | **No (exception)** | Intentionally not a `Spec` subclass; per step 7's gate ([The steps](#the-steps)), replaced in Rust by a `DataSpec` whose hooks `spec_fixtures` refuses, asserting that refusal's literal words |
| `symmetry/calibration_test.py` | `BiasedSpec`, `UnbiasedSpec` | No | **Exception** (`BiasedSpec` returns `self.dut` directly without a `TESTBENCH` because currents are mocked; `UnbiasedSpec` converts trivially) | Rust unit tests in `signoff_measure` supply mocked currents and/or synthetic `compile::Fixture`s directly through the `HooksSource` trait |
| `symmetry/mirror_test.py` | `_BiasedSpec`, `_ClockedSpec`, `_PlannedSpec` | No | **Exception** (unit-test mocks raising `NotImplementedError` or returning `self.dut` to test `symmetry_program.py`) | Never reach the Rust planners; stay local to `mirror_test.py` |
| `symmetry/symmetry_readings_test.py` | `_Declaring`, `_Refusing` | No | **Exception** (`_Declaring`'s hook raises `AssertionError`; tests `declared_part` alone) | Never reach the Rust planners; Rust `symmetry_readings` tests use `HooksSource` / `DataSpec` |
| `signoff/readings_test.py` | `_Steering`, `_Following` | No | **Exception** (all hooks raise `AssertionError`; tests Python `declared_part` alone) | Never reach the Rust planners; stay local to `readings_test.py` |
| `poly_currents/poly_currents_test.py` | `LoadSpec`, `SwitchedSpec`, `BothSpec` | No (synthetic cases only; note `MainTest._run` simulates `BiasedSpec` from `inverters.py` via `pool_readings.in_process`) | **Exception** (`SwitchedSpec`/`BothSpec` raise `AssertionError("not simulated")` to verify `periods=False` never evaluates activities) | Synthetic cases stay local to `poly_currents_test.py` (while `MainTest._run` moves to `local_pool.py` + `inverter_biased.spec` in **7e**); Rust `pool_readings` tests verify the same `periods=False` guard via a panicking `HooksSource` |
| `symmetry/operating_point_test.py` | `_stack`, `_nested`, `_pulsed` clashing-net testbenches | No | **Exception** (hand-built `Package`s with deliberately clashing inner/outer net names to test `metered`'s `SchematicError`) | Constructed directly as `circuit::Package` fixtures in Rust `transform.rs` unit tests |

**Result:** every single one of the **11** Python `Spec` classes in the four
Decided 8 shared fixture libraries — and every fixture in the repository that
actually simulates — converts cleanly to real `.bench` + `.spec` files (checked
by `spec_fmt` and `spec_format::check`). Every CLI binary reads `DataSpec`
(`hooks_spec.binpb`) strictly through `spec_fixtures`; only unit tests inside
`signoff_measure` use the in-memory `HooksSource` trait for the non-simulating
mock/malformed exceptions above.

### Fixture generators', sweep's and surviving tests' moves

Auditing all seven sign-off fixture generators and all live callers of
`pool_readings.{main,written,in_process}` at `e57cd53f6` sharpens the table in
[Sign-off's own measurements](#sign-offs-own-measurements): **five** generators
actually simulate (all five via `SIMULATED` + `record_readings.py` +
`recordings_held.py`, holding checked-in `testdata/<case>_<pdk>.readings.txtpb`
exact on x86 and within `1e-12` off-x86), **two** never simulate, and **six**
test suites call `pool_readings.main`, `.written` or `.in_process` directly:

| Caller | Today (`e57cd53f6`) | In step 7 |
| -- | -- | -- |
| `voltages/voltages_fixtures.py` | `simulated_voltages` (2 cases, first 2 conditions) + `pool_readings.in_process` (`action`) | **7e:** runs `local_pool.py` (`em:plan_rust` + `preparation_merge` + `session_cache`/kernel + `pool_readings_rust`) on the new `.spec` files; `recordings_held` holds all existing `testdata/*.readings.txtpb` exact |
| `diode_bias/diode_bias_fixtures.py` | `simulated_voltages` (`simulated_dc`, `simulated_cycling`, 1st condition) + `pool_readings.in_process` (`action`) | **7e:** runs `local_pool.py` on `diode_both.spec` / `inverter_biased.spec`; `recordings_held` holds all existing recordings exact |
| `high_voltage_wells/high_voltage_wells_fixtures.py` | `simulated_voltages` (`activity_simulated`, first 2 conditions) + `pool_readings.in_process` (`simulated`) | **7e:** runs `local_pool.py` on `inverter_logic.spec` / `inverter_biased.spec`; `recordings_held` holds all existing recordings exact |
| `hot_carriers/hot_carriers_fixtures.py` | `pool_readings.in_process` (`simulated`, both EM pool and channels pool) | **7e:** runs `local_pool.py` (`em:plan_rust` + `hot_carriers:plan_rust` + `preparation_merge` + kernel + `pool_readings_rust`); `recordings_held` holds all existing recordings exact |
| `resistor_currents/resistor_currents_fixtures.py` | `pool_readings.in_process` (`simulated`) | **7e:** runs `local_pool.py` on `loaded.spec`; `recordings_held` holds all existing recordings exact |
| `electromigration/electromigration_fixtures.py` | **Does not simulate** (`pool_readings.of_spec` with made-up callbacks `_alike`, `_over`, `_split`, `by_corner`, `_unsimulated`) | **7e:** switches its `Spec` classes to the new `.spec` files (Decided 8) via `data_spec` / synthetic `pool_readings.of_spec`; zero simulations |
| `signoff/conformance_fixtures.py` (and `conformance_test.py:1217`) | **Does not simulate** (`pool_readings.of_spec` with made-up currents/voltages + `operating_point.flat_devices`) | **7e:** uses `loaded.spec` (via `data_spec`) and extracted `flat_devices`; zero simulations |
| `ledare/sweep/sweep.py` | `preparation.local` for EM + channel pools (:673); `operating_point.measure` (:949) and `operating_point.passive_units` (:958) for symmetry | **7e:** runs `local_pool.py` (all 5 Rust planner/readings binaries + `preparation_merge` + `session_cache` + Rust kernel) for EM, channels and symmetry, with per-variant `Loaded` inputs |
| `ledare/layout/check_test.py` | Calls `symmetry/read.py:main`, `calibration.catalog`, `preparation.local` on `_MirrorSpec` | **7e:** runs `local_pool.py` (`symmetry:plan_rust` + `preparation_merge` + kernel + `symmetry:read_rust`) on `mirror.spec` / `mirror_unbiased.spec` |
| `ledare/sweep/sweep_test.py` | Calls `pool_readings.main` (:1372) and `pool_readings.in_process` (:1396) | **7e:** migrates both to `pool_readings_rust` and `local_pool.py` |
| `ledare/sweep/pool_checks_test.py` | Calls `pool_readings.in_process` (:113) on `protected_inverter` with `BiasedSpec` | **7e:** migrates to `local_pool.py` + `inverter_biased.spec` |
| `ledare/signoff/poly_currents/poly_currents_test.py` | `MainTest._run` (:457) simulates `inverter` via `pool_readings.in_process` (not synthetic-only); earlier tests use synthetic `of_spec` | **7e:** migrates `MainTest._run` to `local_pool.py` + `inverter_biased.spec`; synthetic `of_spec` cases stay local |
| `ledare/signoff/readings_test.py` | Calls `pool_readings.written` (action error, missing/unparseable result, no-lifetime, no-hooks cases) and `pool_readings.in_process` (`test_the_action_writes_what_a_sweep_reads`) | **7c:** ports action/written error and exact-double cases to `pool_readings_tests.rs`; **7e:** migrates `test_the_action_writes_what_a_sweep_reads` to `pool_readings_rust` vs `local_pool.py` |
| `ledare/signoff/hot_carriers/channel_readings_test.py` | Calls `pool_readings.written` (:184), `pool_readings.main` (:302), `pool_readings.in_process` (:338) | **7c:** ports `written`/`main` isolation cases to `pool_readings_tests.rs`; **7e:** migrates `in_process` case to `local_pool.py` |
| `ledare/signoff/electromigration/electromigration_report_test.py` | Calls `plan.main` and `pool_readings.main` (:102) | **7f:** migrates to `em:plan_rust` + `pool_readings_rust` |

**Surviving behaviours of `operating_point_test.py` (all 24 cases accounted for
before step 8 deletes `operating_point_test.py`):**

- **Transformations & direct terminal reads (4 cases):**
  `test_a_mirrors_currents`, `test_the_bench_places_the_block_once`,
  `test_a_transient_of_the_devices_placed_in_the_bench`,
  `test_a_bench_with_a_net_named_as_one_inside` -> ported to `signoff_measure`'s
  `transform_tests.rs` / `extract_tests.rs` in **7b**.
- **Unit & passive physics / model spreads (`UnitSigmaTest` 2 cases +
  `PassiveUnitsTest` 4 cases = 6 cases):** `test_the_current_mirrors_unit`
  (GF180MCU NMOS 5.2 mV Pelgrom spread & 0.8963 lower/estimate ratio),
  `test_a_pmos_and_sky130`, `test_gf180mcuDs_poly_with_ledares_estimate` (6345
  Ω, 1.95 % spread vs declined 0 spread), `test_gf180mcuDs_mim` (54.5 fF),
  `test_sky130s_poly_by_its_models` (21,726 Ω, 1.880 %),
  `test_sky130s_mim_by_its_models` (19.96 fF, 1.331 %) -> ported to Rust
  integration tests driving `symmetry:plan_rust` + `//ledare/sim/solver:kernel`
  - `symmetry:read_rust` in **7d**.
- **Chunking, condition preservation, sample-order reduction & prefix reuse
  (`CalibrationConditionTest` 2 cases + `CalibrationSchedulingTest`'s
  chunking/order invariants 2 cases + `MeasureTest` 2 cases = 6 cases):**
  `test_preserves_dimensions_and_the_original_condition`,
  `test_respects_unbatched_and_larger_pdk_sessions` (0->1, 1->1, 8->32, 64->64),
  original-order reduction & canonical-chunk prefix reuse of
  `test_mosfet_requests_and_estimate_match_sample_order` and
  `test_passive_requests_estimate_and_mean_match_sample_order`, and
  `test_the_specs_operating_point` / `test_a_spec_that_declares_none` -> ported
  to `symmetry_plan_tests.rs` / `symmetry_readings_tests.rs` in **7d** and to
  `local_pool.py`'s session-cache prefix-reuse test in **7e**.
- **Retired in step 8 (8 cases):** only Python's `_map_samples` /
  `simulator._cache` LRU-scheduling tests (`SampleSchedulingTest` 6 cases +
  `CalibrationCacheTest` 2 cases) retire with `operating_point.py`.

Note on partial-condition cases (`voltages_fixtures.py`,
`diode_bias_fixtures.py`, `high_voltage_wells_fixtures.py` simulating the first
1 or 2 conditions): `em:plan_rust` and `pool_readings_rust` accept an optional
`--max-conditions=<n>` flag used only by those fixtures' recordings so they keep
their fast 1–2 condition runtime and match every checked-in
`testdata/<case>_<pdk>.readings.txtpb` byte-for-byte.

### What the port reproduces and step 4 review lessons carried over

**Exact semantics reproduced by `signoff_measure`:**

- **Deck bytes and options:** `unit_bench` (`units`, `M1`/`M2`, `I1`/`I2` signed
  by polarity), `passive_bench` (`passive_units`, `U1`/`U2`, `V1`/`V2` driven at
  **`1 V` DC** for resistors and **`0 V` DC plus `1 V` AC** at `1 MHz` for
  capacitors), `current_probes` (`<inst>.<net>`), `held_devices` (`held`,
  `VHELD<k>_<t>`, `HELD<k>`), `metered` (`metered`, `metered<k>_<t>`,
  `VMETERED<k>_<t>`, `METERED<k>`, inner-net clash refusal), 32-seed
  `session_seeds` chunks (`max(32, monte_carlo_session)` when
  `monte_carlo_session > 1` else `1`, simulating complete chunks including
  unused tail seeds `97..128` while reducing only `1..=100` in original sample
  order), and `.options savecurrents_bsim4` immediately before `.control`.
- **Waveform & channel extraction:** `period` slicing and linear endpoint
  interpolation matching `entering.py:period` (`np.interp`), BSIM4 static drain
  current vector match `channel_vector` (rejecting 0 or >1 matches), signed by
  `V_DS` (`v(d) - v(s)`).
- **Readings encoding, manifest state & error isolation:** exact `READERS`
  matrix for all 9 pool checks (`dut`, `currents`, `voltages`, `periods`,
  `channels`, `steering`, `children`), exact
  `PoolReadings`/`HotCarriersReadings`/ `SymmetryReadings` deterministic
  protobuf bytes, exact `PreparedInvocation.id`, `WorkflowState.type_name`
  (`ledare.CalibrationState`) and deterministic `CalibrationState` encoding
  across every stage including terminal stages, exact `pool_measuring.ERRORS`
  (`error` field) vs `readings.FAILURES` (`failure_type` + `failure` fields)
  isolation, exact `naming_problem` and `compare::symmetric` refusal ordering in
  `symmetry/read_rust`, and `statistics::sigma().lower` (95% chi-squared lower
  bound) in original sample order `1..=samples`.

**Step 4 review lessons carried directly into step 7:**

1. **Derive required pool, stage and readings label sets independently outside
   the comparison:** every comparison gate (**7c**, **7d**) derives its expected
   pool set from `bazel query` (matching `pool_gate`'s default query: **223** EM
   pools, **223** channel pools, **221** symmetry pools = **667** sign-off
   pools), its expected stage set `0..=final_stage` (**terminal stage
   included**), and its expected readings target set **by rule kind**
   (`kind("^_pool_readings rule$", (//blocks/... + //ledare/... + //framework_tests/...))`
   -> **223** `_pool_readings` targets × 9 checks = **2,007** files, and
   `kind("^_symmetry_readings rule$", (//blocks/... + //ledare/... + //framework_tests/...))`
   -> **221** `_symmetry_readings` targets — never by a target-name glob)
   independently of the comparison loop, failing on any missing or extra entry.
   Every `manual` parity and comparison target is invoked explicitly by label in
   its MR's gate.
2. **Carry over step 4's exact `pool_gate` recipe:** two-pass warmed-cache
   `pool_gate list --pairing` and strict `compare` in one checkout and one Bazel
   output base with identical Bazel flags (e.g.
   `--jobs=12 --local_resources=cpu=12 --local_resources=memory=8192`) and an
   invocation-bound `--execution_log_json_file` verified against the exact Bazel
   invocation ID, proving **0 `LedareSimulate`** (`0 cache_hit, 0 executed`) on
   every MR.
3. **Land Python-baseline smoke tests BEFORE swaps and deletions:** compact
   end-to-end smoke tests in `framework_tests/private` (with size comments, on
   real pools `ota`, `voltage_divider`, `cdac`, `double_tail`) capture their
   expected outputs from the live Python build and land in **7e** (before
   **7f**, **7g**, **7h** and step 8), so every swap and deletion is gated by
   independently recorded Python-baseline expectations.
4. **Whole results, literal words and narrow identity scopes:** every ported
   Rust unit test asserts whole decoded protos/strings and exact error words,
   tests independent error/refusal branches separately, and names the Python
   case it replaces. **7f** passes
   `--allow-identity-changes=electromigration_simulations,channel_simulations`
   (never `signoff`) and asserts the exact **446** changed identities; **7g**
   passes `--allow-identity-changes=symmetry_simulations` (never `signoff`) and
   asserts the exact **221** changed identities.
5. **Uncached/bounded raw reads and measured peak RSS:** `spec_decode` bypasses
   `Results::file`'s unbounded `self.read` cache for transient raw plots and
   uses a 1-entry eviction slot grouped by combined-session digest for combined
   sessions. **7c** measures single-CPU peak RSS (`/usr/bin/time -v`) of both
   `pool_readings_rust` and **7c**'s comparison binary on a large post-layout
   transient pool (`double_tail_sky130A` / `strongarm_sky130A` /
   `buck_stage_sky130A`) and sets test sizes and concurrency from those
   measurements.

### Calibration's mismatch phase: why the strict gate is enough

Every mismatch calibration bench contains two single-unit devices (`M1`/`M2` in
`units`, `U1`/`U2` in `passive_units`, unit index `0`), so `exact_sum` is a
singleton (`n = 1`) and every draw is a single `normal_inv_cdf(u)` rounded to
`.12g`. Direct evaluation of all **3,072** `(seed, device, parameter)` draws
across seeds `1..=128` for all 7 varying calibration classes (`gf180` MOSFET
`mis_k`/`mis_vth`, `sky130` MOSFET `nfactor`/`toxe`/`voff`/`vth0`, `gf180` MIM
`c_c0`, `gf180` `ppolyf_u` `mis_r`, `gf180` `ppolyf_u_1k` `r_rsh0`, `sky130`
`res_high_po_0p35` `res_match`/`rend`, `sky130` MIM `czero`) yields **0 `f64`
differences** and **0 `.12g` differences** between CPython 3.12's
`statistics.NormalDist.inv_cdf` and the AS 241 `PPND16` formula in
`ledare/sim/compile/mismatch.rs`, consistent with step 4h (`commit 446c1d3b0`, 0
changed requests across 12,642 spec-pool MC simulations).

Because the probe found zero dealt-value differences across every draw the 41
active symmetry pools make (≤ 58 calibrations, ≤ 232 pool-stage requests, ≤ 208
unique cross-pool sessions, ~2–2.6 CPU-minutes worst-case solver CPU), **7d**
and **7g** run **strict** comparison — any request or manifest difference fails,
with **0 `LedareSimulate`** (`0 cache_hit, 0 executed`), no `pool_gate` change,
and no `CalibrationState` pairing (see [Not chosen](#not-chosen)). That also
catches any bug in seed grouping or ordering, device identities, estimate
scales, compiler output, or `preparation_merge` membership unconditionally. If
the strict gate ever unexpectedly failed on a calibration dealt value anyway,
the MR stops and reports it: the author shows by hand what changed, and the lead
decides whether to accept the few CPU-minutes of resimulation without carrying
gate code for it.

### The MRs of step 7

```mermaid
flowchart LR
  S5["Main e57cd53f6 (Steps 0-5 merged)"] --> M7a["7a: compile.proto + estimates_rust/_estimates + marks + uncached raw_plots + symmetry collect"]
  M7a --> M7b["7b: signoff_measure core (identity.proto, transform, extract, hooks)"]
  M7b --> M7c["7c: EM & channel planners + pool_readings_rust + RSS check"]
  M7b --> M7d["7d: symmetry planner + read_rust + calibration & physics ports"]
  M7c --> M7e["7e: Decided 8 .spec + local_pool.py + sweep/fixtures + Python smoke baselines"]
  M7d --> M7e
  M7e --> M7f["7f: Swap EM & channel pools + pool_readings in Bazel"]
  M7e --> M7g["7g: Swap symmetry pool + symmetry_readings in Bazel"]
  M7f --> M7h["7h: Delete step 7 temporary parity & comparison scaffold"]
  M7g --> M7h
```

| MR | Scope | Approx. size | Comparison target (`manual`) | Depends on |
| -- | -- | -- | -- | -- |
| **7a** | `compile.proto` (`session_seeds`, `device_currents`) + `sim_compile`; `//ledare/pdk:estimates_rust` (sole implementation of `taken`, `own_figure`, `dealt` + shared `resting_words`/`resting_of_cell` reused by `ledare/spec/words.rs:223`) + private `//ledare/pdk:estimates_extension` (`ledare.pdk._estimates`) wrapped by `estimates.py` + `pdks_and_tools.md`; `marks::naming_error`; `spec_decode` uncached/1-entry-bounded `raw_plots`; `signoff_symmetry` single-pass `Spreads::Collecting` | ~650–850 lines | `//ledare/signoff/measure:step7a_parity_test` vs Python `operating_point.resting`, `channels.channel_deck`, `extracted_marks.naming_error`, `symmetry_program.planned` + strict `pool_gate` across all 1,143 pools (including all 476 spec pools fed by `estimates.py` -> `ledare/spec/dut`: **0** request diffs, **0 `LedareSimulate`**) | Main `e57cd53f6` |
| **7b** | `signoff_measure` core: `identity.proto` (shared `PoolIdentity` contract incl. empty pools), `transform.rs` (reusing `signoff_devices::flat_devices`), `extract.rs` (`period` + uncached channel/terminal readers), `hooks.rs` (`HooksSource`, `DataSpecHooks`, `use_of`, `conditions_of`) + ported unit tests | ~850–1,050 lines + ~600 test | `//ledare/signoff/measure:step7b_parity_test` on Ledare's fixtures and `//framework_tests/private:step7b_transform_parity_test` vs Python on real blocks (`ota`, `double_tail`, `cdac`, `voltage_divider`, `folded_cascode`, `dac_comparator`, `resistor_preamp`) (invoked explicitly in gate) | 7a |
| **7c** | EM 2-stage & channel 1-stage Rust planners + `pool_readings_rust` binary (`children_of` via `declarations.binpb`) + ported `simulation_test`/`channels_test`/`readings_test`/`channel_readings_test` cases + peak-RSS measurement on large post-layout transient | ~700–900 lines + ~450 test | Full-repo comparison across independently queried **223** EM pools (`stage_0..=2`), **223** channel pools (`stage_0..=1`) and **223** `_pool_readings` targets queried by rule kind (×9 checks = 2,007 files): whole manifests (terminal stage included), all requests, and all readings **byte-identical** | 7b |
| **7d** | Symmetry 3-stage calibration Rust planner + `symmetry:read_rust` binary linking `signoff_symmetry` + 1-to-1 Rust port of `calibration_test.py`'s 10 cases & `operating_point_test.py`'s surviving physics/chunking cases | ~800–1,000 lines + ~650 test | Strict full-repo comparison across independently queried **221** live `symmetry_simulations` pools (`stage_0..=3`, terminal stage included) & **221** `_symmetry_readings` targets queried by rule kind: whole manifests (ignoring only `Preparation.identity`), all requests, and all readings **byte-identical**, **0 `LedareSimulate`** | 7b |
| **7e** | Decided 8 `.bench`/`.spec` conversions (all 11 shared fixture `Spec`s + mirror specs); `local_pool.py` (per-variant `Loaded` inputs, `preparation_merge`, direct terminal manifest write carrying `combined`, model roots, worker limits, finite timeout, session reuse, failure isolation); swap `sweep.py`, all 5 simulating fixture generators, `layout/check_test.py`, `sweep_test.py`, `pool_checks_test.py`, `readings_test.py`, `poly_currents_test.py`, `channel_readings_test.py`; land Python-baseline `framework_tests/private` smoke tests | ~750–1,050 lines | All 5 `recordings_held` suites exact (0 golden edits) + Python-baseline whole-report sweep comparison (schematic-only, post-layout, overridden parameter, failed pool) + `framework_tests/private` smoke tests | 7c, 7d |
| **7f** | Swap `electromigration_simulations`, `channel_simulations` and `_pool_readings` in `simulation.bzl`/`ledare.bzl` onto 3 shared Rust binaries; delete 663 per-block `py_binary` tools; update `pool_estimates.bzl`, `known_failure_test/BUILD.bazel`, `electromigration_report_test.py`, `simulations.md`, `specs.md`, `netlists_and_simulation.md`, `verification.md` | ~300–450 lines | `pool_gate` across all **1,143** pools (`--allow-identity-changes=electromigration_simulations,channel_simulations`, exact **446** changed identities, **0** request diffs, **0** `LedareSimulate`, invocation-bound log) + byte-identical readings & reports | 7e |
| **7g** | Swap `symmetry_simulations` and `_symmetry_readings` in `simulation.bzl`/`ledare.bzl` onto 2 shared Rust binaries; delete 442 per-block `py_binary` tools; update `known_failure_test/BUILD.bazel`, `symmetry_readings_test.py`, `simulations.md`, `specs.md`, `netlists_and_simulation.md`, `verification.md` | ~250–400 lines | Strict `pool_gate` across all **1,143** pools (`--allow-identity-changes=symmetry_simulations`, exact **221** changed identities, **0** request/manifest diffs, **0 `LedareSimulate`**, invocation-bound log) + byte-identical `SymmetryReadings` & `SymmetryReport` | 7e |
| **7h** | Delete step 7's temporary parity & comparison scaffold from **7a**, **7b**, **7c**, **7d** (leaving deletion of the 14 replaced Python files [4,662 gross lines, est. ~4,200 net] to step 8 per [The steps](#the-steps) item 8) | ~-900 lines | Strict `pool_gate` vs 7g (**0** diffs of any kind, **0** `LedareSimulate`) + **7e** Python-baseline smoke tests pass | 7f, 7g |

#### Detailed per-MR plan

- **7a. `sim_compile` extensions, `estimates_rust` + `_estimates` PyO3 binding,
  `marks::naming_error`, uncached/bounded `spec_decode` raw plots, and
  `signoff_symmetry` single-pass collection.**

  - *Scope, files and size (~650–850 lines):*
    - `ledare/sim/compile/{compile.proto,adapt.rs,deck.rs,adapt_tests.rs,deck_tests.rs}`:
      add `repeated uint32 session_seeds = 12;` to `Condition` and
      `bool device_currents = 5;` to `Simulation`; honour explicit
      `session_seeds` (validating membership of `seed`); emit
      `.options savecurrents_bsim4` immediately before `.control` when
      `device_currents` is true and refuse shared sessions with
      `"a channels' simulation shares no session"`. Update
      [specs.md, Measurement types](../../internal/decisions/specs.md#measurement-types)
      for `session_seeds` on `Condition`.
    - `ledare/pdk/{estimates.rs,estimates_tests.rs,estimates_extension.rs,estimates_extension_test.py,estimates.py,BUILD.bazel}`,
      `ledare/spec/{words.rs,BUILD.bazel}`, and
      [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md):
      - New `//ledare/pdk:estimates_rust` as the **only** implementation of
        `taken`, `own_figure`, `dealt` (returning plain `Dealt` structs with no
        dependency on `ledare/sim/compile`), and the shared `resting` phrase
        formatter (`resting_words`, `firmness_words`/`estimated_words`,
        `resting_of_cell`), linking only `:estimate_part_rust_proto`,
        `:pdk_rust_proto`, `//ledare/quantity:quantity_rust`, and
        `//ledare:python_format_rust` (preserving exact Python `ValueError`
        wording and float formatting).
      - New private PyO3 extension `//ledare/pdk:estimates_extension`
        (`ledare.pdk._estimates`, `visibility = ["//visibility:private"]`,
        tested by `//ledare/pdk:estimates_extension_test` covering every
        `taken`, `own_figure`, and `dealt` success path and exact `ValueError`
        wording, including non-positive/NaN float formatting).
        `ledare/pdk/estimates.py`'s `taken`, `own_figure`, and `dealt` become
        thin wrappers over `_estimates` (keeping every error word held by
        `estimates_extension_test.py`, `estimates_test.py`, `dut_test.py`, and
        `sweep_test.py`), eliminating any duplicate Python copy. The wrappers
        keep today's contract exactly: `dealt` still returns
        `tuple[mismatch.Estimated, ...]`, built in Python from the Rust `Dealt`
        structs in their order, and the checks raise in today's order. That
        order is `taken`'s unknown names, then its declined-and-overridden
        overlap, then each override's figure in sorted name order, all before
        `dealt` checks each estimate's kind and the length unit.
        `estimates_extension_test.py` holds that order with inputs that fail two
        checks at once. Record `ledare.pdk._estimates` in
        [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md).
      - Update `ledare/spec/words.rs:223` (`resting(&ChosenMismatch)`) to call
        `estimates_rust::resting_words` so the four resting phrases live in one
        non-judging library while keeping `//ledare/spec:reading_rust` tagged
        `judges` (`reading_imports_test` stays green).
    - `ledare/layout/extraction/marks.rs`: add `naming_error` and
      `naming_problem` with unit tests.
    - `ledare/spec/runner/results.rs`: add an **uncached / 1-entry-bounded**
      raw-plot reader (`read_raw_plots_uncached` + 1-entry combined-session
      eviction slot) bypassing `Results::file`'s unbounded `self.read` cache so
      streaming transient readers never retain previous sessions in RAM, while
      preserving combined-session unwrapping and `Unread::Data`/`Unread::Io`
      separation. Add a unit test verifying uncached single-member reads leave
      `self.read` empty and combined-session reads hold at most one decoded
      parent `SessionResult`.
    - `ledare/signoff/symmetry/{calibration.rs,report.rs}`: add
      `Spreads::Collecting` and `report::plan_calibrations` collecting unique
      MOSFET `(unit, amperes)` and passive `Device` requests in one pass over
      `groups::compare_groups`.
  - *Comparison targets (`manual`, temporary parity scaffold, both deleted in
    **7h**; historical):* `//ledare/signoff/measure:step7a_parity_test` on
    Ledare's own fixtures, comparing `estimates_rust::resting_of_cell` vs
    `operating_point.resting`, `device_currents` decks vs
    `channels.channel_deck` and `marks::naming_error` vs `extracted_marks`; and
    `//framework_tests/private:step7a_calibration_parity_test`, comparing
    `report::plan_calibrations` request order vs `symmetry_program.planned` on
    the real blocks, as `ledare` may not depend on `blocks`.
  - *Gate (historical; the targets are gone after 7h):* explicitly invoke
    `bazel test //ledare/signoff/measure:step7a_parity_test //framework_tests/private:step7a_calibration_parity_test`;
    run two-pass warmed-cache **strict `pool_gate`** across all **1,143 pools**
    (explicitly verifying all **476 `spec_simulations`** pools alongside
    sign-off pools, since `estimates.py` now delegates `taken`/`dealt` to
    `estimates_rust` and feeds `ledare/spec/dut` -> the deck compiler) in one
    output base with identical flags and invocation-bound execution log (**0
    diffs, 0 identity diffs, 0 `LedareSimulate`** \[`0 cache_hit, 0 executed`\];
    `LedareMeasurementCompile` and `LedarePlan` rerun once to identical bytes);
    `//ledare/pdk:{estimates_rust_test,estimates_extension_test,estimates_test,estimates_imports_test,estimate_part_imports_test}`,
    `//ledare/spec:{reading_rust_test,reading_imports_test}`,
    `//ledare/spec/dut/...`, `//ledare/sim:kernel_closure_test`,
    `bazel test //...`.
  - *Depends on:* main `e57cd53f6` (step 5d merged).

- **7b. `signoff_measure` core: shared pool identity contract, testbench
  transformations, waveform/channel readers, and `DataSpec` hooks &
  conditions.**

  - *Scope, files and size (~850–1,050 lines + ~600 lines Rust tests):* create
    `ledare/signoff/measure/` (`BUILD.bazel`, `identity.proto`, `identity.rs`,
    `lib.rs`, `transform.rs`, `extract.rs`, `hooks.rs`, `*_tests.rs`).
    - `identity.proto` & `identity.rs`: shared `PoolIdentity` message and
      deterministic SHA-256 helper used by both **7c** and **7d**, binding each
      pool — **including empty pools** — to its pool kind, block label, PDK
      descriptor bytes, placed circuit `Package` bytes, optional `DataSpec`
      bytes, parameters and requirements bytes, `DescriptorAnswers` or mismatch
      `EstimatePart` bytes + declined/override settings, and (for symmetry)
      extracted SPICE text.
    - `transform.rs`: `flat_devices` (wrapping `signoff_devices::flat_devices`),
      `current_probes`, `held_devices`, `metered` (including inner-net clash
      `SchematicError` wording), `unit_bench`, `passive_bench` (`1 V` DC for
      resistors; `0 V` DC + `1 V` AC at `1 MHz` for capacitors),
      `passive_analyses`.
    - `extract.rs`: `read_currents`, `read_voltages`, `metered_currents`,
      `metered_voltages`, `passive_values`, `channel_vector`, `channels_of`, and
      `period` (exact linear boundary interpolation matching `np.interp`,
      reading via **7a**'s uncached/bounded `spec_decode` reader).
    - `hooks.rs`: `HooksSource` trait + `DataSpecHooks` wrapping
      `spec_fixtures::hooks::Hooks` on `DataSpec` (`hooks_spec.binpb`) plus
      per-variant `Package`/`Pdk`/parameters/requirements bytes, `DeclaredSpec`,
      `use_of` (`params::extract_lifetime`), and `conditions_of`
      (`signoff_readings::limit_column`).
    - Port unit cases from `operating_point_test.py` (all 4 transformation and
      direct-read tests), `entering_test.py` (`period` boundary & interpolation
      cases), and `channels_test.py` (`PartsTest`, `ChannelsTest`), naming each
      replaced Python case.
  - *Comparison target (`manual`):*
    `//ledare/signoff/measure:step7b_parity_test`, on Ledare's fixtures, and
    `//framework_tests/private:step7b_transform_parity_test` (temporary scaffold
    removed in **7h**) comparing Rust vs Python transformations,
    `conditions_of`, and readers on real block packages (`ota`, `double_tail`,
    `cdac`, `voltage_divider`, `folded_cascode`, `dac_comparator`,
    `resistor_preamp`).
  - *Gate:* explicitly invoke
    `bazel test //ledare/signoff/measure:step7b_parity_test //framework_tests/private:step7b_transform_parity_test`,
    `//ledare/sim:kernel_closure_test`, `bazel test //...` (no production build
    rules touched).
  - *Depends on:* 7a.

- **7c. Electromigration & hot-carriers Rust planners and `pool_readings_rust`
  binary.**

  - *Scope, files and size (~700–900 lines + ~450 lines tests):* add
    `ledare/signoff/measure/{em_plan.rs,channels_plan.rs,pool_readings.rs}` and
    three shared binaries: `//ledare/signoff/electromigration:plan_rust`,
    `//ledare/signoff/hot_carriers:plan_rust`, and
    `//ledare/signoff:pool_readings_rust`.
    - Implement `PoolIdentity`-based deterministic pool identity (from **7b**),
      2-stage EM planning (`Op` with probes + `Tran` on `metered` in stage 0;
      `held_devices` `Op` in stage 1; terminal stage 2), 1-stage channel
      planning (`Tran` on `metered` with `device_currents = true`; terminal
      stage 1), optional `--max-conditions=<n>` for partial-condition fixture
      recordings, uncached/bounded per-session `raw_plot` decoding (grouping
      combined Op sessions by parent digest), `children_of` from optional
      `--declarations` (`declarations.binpb`) + `--child=<field>=<target>`, the
      9-check `READERS` table, and exact `pool_measuring.ERRORS` /
      `readings.FAILURES` error isolation.
    - Port unit cases from `electromigration/simulation_test.py` (`_once` O(n)
      duplicate check, bare PDK refusal, `conditions_of`, `declared`),
      `readings_test.py` (`declared_part`, `written` error, missing/unparseable
      result, no-lifetime, no-hooks and exact-double cases), `channels_test.py`
      (`SimulatedTest` via `plan_rust` + Rust kernel), and
      `channel_readings_test.py` (`written`/`main` isolation cases).
  - *Comparison target (`manual`):*
    `//framework_tests/private:signoff_em_comparison` (temporary scaffold
    removed in **7h**): independently derives the required pool, stage and
    readings label sets via `bazel query` (**223** EM pools `stage_0..=2` and
    **223** channel pools `stage_0..=1`, each including the 2 manual pools of
    `//ledare/tests/estimates_test`'s `transistor_column_declined` and
    `transistor_column_overridden` fixtures, and **223** `_pool_readings`
    targets queried by rule kind —
    `kind("^_pool_readings rule$", (//blocks/... + //ledare/... + //framework_tests/...))`
    — × 9 checks = **2,007** files, including the 18 of the two targets that
    those pools feed,
    `//ledare/tests/estimates_test:{transistor_column_declined_readings,transistor_column_overridden_readings}`,
    which a `*_electromigration_readings` name glob would miss), fails on any
    missing or extra pool/stage/file, compares **whole `Preparation` manifests
    across every stage `0..=final_stage` (terminal stage included)** ignoring
    only `Preparation.identity`, compares every `SessionRequest`
    **byte-for-byte**, and compares every `PoolReadings` and
    `HotCarriersReadings` file **byte-for-byte**, checking an invocation-bound
    `--execution_log_json_file` on warmed cache to prove **0 `LedareSimulate`**
    executions.
  - *Memory measurement:* measure single-CPU peak RSS (`/usr/bin/time -v`) of
    `pool_readings_rust` and of `signoff_em_comparison` on a large post-layout
    multi-corner transient pool (`double_tail_sky130A` / `strongarm_sky130A` /
    `buck_stage_sky130A`), record the figures in the MR description, and set
    test `size` and concurrency from those measurements.
  - *Gate:* explicitly invoke `signoff_em_comparison` (0 diffs across all 223 EM
    pools, 223 channel pools and 2,007 readings files), peak-RSS figures
    recorded, `//ledare/sim:kernel_closure_test`, `bazel test //...`.
  - *Depends on:* 7b.

- **7d. Symmetry calibration Rust planner, `symmetry:read_rust` binary, and
  1-to-1 Rust ports of `calibration_test.py` and `operating_point_test.py`.**

  - *Scope, files and size (~800–1,000 lines + ~650 lines tests):* add
    `calibration_rust_proto` (`buffa_rust_library`, `ordered_maps = True`) to
    `ledare/signoff/symmetry/BUILD.bazel`,
    `ledare/signoff/measure/{symmetry_plan.rs,symmetry_readings.rs}`, and two
    shared binaries: `//ledare/signoff/symmetry:plan_rust` and
    `//ledare/signoff/symmetry:read_rust`.

    - Phase 0 (`stage_0`): typical DC state `Op` with probes — or jump directly
      to phase 2's passive units in `stage_0` when no typical DC state exists
      but `needs_units` yields calibrations. Phase 1: `held_devices` `Op`. Phase
      2: single-pass `signoff_symmetry::report::plan_calibrations` +
      `SAMPLES = 100` in complete 32-seed `session_seeds` chunks
      (`max(32, monte_carlo_session)` when `> 1` else `1`) dealing
      `estimates_rust::dealt` and recording `estimates_rust::resting_of_cell`.
      Phase 3: terminal `CalibrationState` written to manifest preserving
      `PreparedInvocation.id`,
      `WorkflowState.type_name = "ledare.CalibrationState"`, and deterministic
      encoding. Empty symmetry pools still write `Preparation.identity` from
      `PoolIdentity` (**7b**).

    - `read_rust`: exact refusal order of `symmetry/read.py` (`naming_problem`
      -> circuit/spec/pool/reduction -> `compare::symmetric` -> `declared_part`
      -> `external_spice::parse`), reducing complete populations in original
      sample order `1..=samples` via `statistics::sigma().lower`.

    - Port `mirror_test.py`'s `PlannerTest`, `symmetry_readings_test.py`'s
      `read.main` cases, `operating_point_test.py`'s 6 unit/passive physics
      cases (`UnitSigmaTest` + `PassiveUnitsTest`) and 6 chunking/condition/
      sample-order/measure cases (`CalibrationConditionTest`,
      `CalibrationSchedulingTest` order/chunking invariants, `MeasureTest`),
      plus all **10 cases of `calibration_test.py`** mapped 1-to-1 per
      [The steps](#the-steps):

      | `calibration_test.py` case | Rust port in `signoff_measure` (`symmetry_plan_tests.rs` / `symmetry_readings_tests.rs`) |
      | -- | -- |
      | `test_requests_are_deduplicated_and_comparisons_are_unchanged` | Ported: deduplicated MOSFET requests produce unchanged `groups::compare_groups` results against direct `sigma().lower` |
      | `test_declared_and_serial_calibration_requests_match` | Ported: declared phase-2 requests use complete 32-seed `session_seeds` chunks on both PDKs, covering MOSFET + passive units and incomplete final chunks (`samples = 35` -> chunks `1..32`, `33..64`) |
      | `test_sky130_sessions_stay_in_one_action` | Ported: 67 samples on `sky130A` emit 3 complete 32-seed sessions (`1..32`, `33..64`, `65..96`) and reduce only `1..=67` |
      | `test_no_operating_point_and_off_groups_need_no_samples` | Ported: no spec, `no_dc_state` spec, and off groups (`I_d = 0`) emit zero phase-2 calibrations while retaining `has_operating_point` when biased |
      | `test_incomplete_stale_and_misassigned_samples_fail` | Ported: missing, duplicate, misassigned or extra sample, stale `plan_digest`, and mismatched circuit/SPICE identity all fail reduction with literal error words (batch-index cases retired with `batch`) |
      | `test_capacitors_units_without_an_operating_point` | Ported: MIM capacitor group without DC state plans 1 passive unit in `stage_0` (phase 2) with `"with the `mim` mismatch..."` `resting` and reduces `spread` + `value` |
      | `test_capacitors_in_series_plan_no_units` | Ported: series capacitors share no common net, yielding empty `calibrations` and empty pool |
      | `test_the_specs_declarations_are_read_of_its_class` | Ported (both outcomes apart): `None` spec plans capacitor units; malformed `DataSpec` refused by `spec_fixtures` fails planning with `spec_fixtures`'s literal words (not treated as spec-less) |
      | `test_simulator_errors_fail_the_action` | Ported: a failed solver session in the pool fails stage advance / reading with the solver's literal words |
      | `test_only_this_batchs_samples_are_simulated` | Retired with dead `calibration.batch` (each pool session runs once in its own solver action) |

  - *Comparison target (`manual`):*
    `//framework_tests/private:signoff_symmetry_comparison` (temporary scaffold
    removed in **7h**): independently derives the required pool, stage and
    readings label sets via `bazel query` (**221** live `symmetry_simulations`
    pools `stage_0..=3`, terminal stage included, and **221**
    `_symmetry_readings` targets queried by rule kind —
    `kind("^_symmetry_readings rule$", (//blocks/... + //ledare/... + //framework_tests/...))`),
    fails on any missing or extra pool/stage/file, compares **strictly**: whole
    `Preparation` manifests across every stage `0..=3` (ignoring only
    `Preparation.identity`), every `SessionRequest`, and every
    `SymmetryReadings` file **byte-for-byte**, and checks the invocation-bound
    `--execution_log_json_file` on warmed cache to prove **0 `LedareSimulate`**
    (`0 cache_hit, 0 executed`). Any request or manifest difference fails; if an
    unexpected calibration dealt-value difference ever occurred, the MR stops
    and reports what changed by hand for the lead.

  - *Gate:* explicitly invoke `signoff_symmetry_comparison` (strict: **0** diffs
    across all 221 pools and readings, **0 `LedareSimulate`**), all ported
    `calibration_test.py` and `operating_point_test.py` cases pass,
    `//ledare/sim:kernel_closure_test`, `bazel test //...`.

  - *Depends on:* 7b (parallel with 7c).

- **7e. Decided 8 `.spec` conversions, standalone driver `local_pool.py`, swap
  of all in-process callers, and Python-baseline smoke tests.**

  - *Scope, files and size (~750–1,050 lines):*
    - Add the `.bench` + `.spec` fixture files (formatted with `spec_fmt` and
      held by `spec_format::check`) replacing all 11 Decided 8 shared fixture
      `Spec` classes (`inverters.py` with `period = 2 ns`,
      `diode_bias_fixtures.py`, `testing.py`, `electromigration_fixtures.py`)
      plus `mirror.bench`/`mirror.spec`/`mirror_unbiased.spec`.
    - Add `ledare/signoff/local_pool.py` (~180 lines) implementing the full
      per-variant standalone pool lifecycle: writes each variant's `circuit`,
      `pdk`, `parameters`, `requirements`, `pool_answers` / mismatch
      `EstimatePart`s, optional `declarations` + `--child`, and `extracted`
      beside `--spec-file=<hooks_spec.binpb>`; on simulated stages
      (`stage < stages`), invokes the Rust planner to write `plan_<stage>.binpb`
      and `requests_<stage>/`, runs `//ledare/spec/merge:preparation_merge` to
      produce merged `stage_<stage>.binpb` (`combined` + `seen_*`),
      `sessions_<stage>/`, and `mismatch_sessions_<stage>/`, schedules `fresh`
      sessions via `session_cache.spread` + `map_conditions` under
      `LEDARE_WORKERS`, and executes sessions via `session_cache.execute` with
      `models_root` / `mismatch_root` and finite `timeout` (wrapping
      combined-session failures with member invocation IDs); on the terminal
      stage (`stage == stages`), invokes the Rust planner with
      `--simulation-final --simulation-previous=stage_<stages-1>.binpb --simulation-plan-out=stage_<stages>.binpb`
      (writing directly to the readers' manifest path and skipping the no-op
      terminal merge, matching `preparation.local:655-657`, while the planner
      copies `previous.combined` and `seen_*` verbatim from
      `stage_<stages-1>.binpb` to match Bazel `_pool`'s terminal manifest
      byte-for-byte); passes `stage_<stages>.binpb` (and `stage_1.binpb` for
      channels) plus all result directories to `pool_readings_rust` /
      `symmetry:read_rust`; and preserves session reuse and per-check failure
      isolation. Include a unit test confirming canonical 32-seed prefix reuse
      in `session_cache` (carrying over `CalibrationSchedulingTest`'s prefix
      invariant).
    - Migrate `ledare/sweep/sweep.py` (EM, channels and symmetry readings), all
      **5 simulating fixture generators** (`voltages_fixtures.py`,
      `diode_bias_fixtures.py`, `high_voltage_wells_fixtures.py`,
      `hot_carriers_fixtures.py`, `resistor_currents_fixtures.py`),
      `ledare/layout/check_test.py`, `ledare/sweep/sweep_test.py`,
      `ledare/sweep/pool_checks_test.py`, `ledare/signoff/readings_test.py`
      (`test_the_action_writes_what_a_sweep_reads`),
      `ledare/signoff/hot_carriers/channel_readings_test.py` (`in_process`), and
      `ledare/signoff/poly_currents/poly_currents_test.py` (`MainTest._run`)
      onto `local_pool.py` / the Rust binaries.
    - Update `electromigration_fixtures.py` and `conformance_fixtures.py` to use
      the new `.spec` files (via `data_spec` + synthetic
      `pool_readings.of_spec`).
    - **Land Python-baseline smoke tests in `framework_tests/private`** (with
      size comments, mirroring step 5c): capture expected `PoolReadings`,
      `HotCarriersReadings` and `SymmetryReadings` baselines from the **live
      Python Bazel build** (still active before **7f**/**7g**) on real pools
      (`ota`, `voltage_divider`, `cdac`, `double_tail`) and pin `plan_rust`,
      `pool_readings_rust`, `read_rust` and `local_pool.py` against those
      independently recorded Python baselines.
  - *Gate:*
    1. All 5 `recordings_held` suites pass with **0 golden edits** to
       `testdata/*.readings.txtpb`.
    2. **Whole Python-baseline sweep comparison:** before vs after **7e**, whole
       sweep reports match on (a) a schematic-only variant, (b) a post-layout
       variant, (c) a variant with an overridden parameter, and (d) a
       failed-pool case (verifying per-variant hook inputs, session reuse, and
       per-check error isolation).
    3. New `framework_tests/private` Python-baseline smoke tests pass.
    4. Two-pass warmed-cache strict `pool_gate` (**0 diffs, 0 identity diffs, 0
       `LedareSimulate`**, invocation-bound log — Bazel pool rules unchanged),
       `//ledare/sim:kernel_closure_test`, `bazel test //...`.
  - *Depends on:* 7c and 7d.

- **7f. Swap `electromigration_simulations`, `channel_simulations` and
  `_pool_readings` in Bazel onto Rust.**

  - *Scope, files and size (~300–450 lines):*
    - `ledare/spec/simulation.bzl` & `ledare/ledare.bzl`: switch
      `electromigration_simulations`, `channel_simulations` and `_pool_readings`
      to the three shared Rust binaries
      (`//ledare/signoff/electromigration:plan_rust`,
      `//ledare/signoff/hot_carriers:plan_rust`,
      `//ledare/signoff:pool_readings_rust`); pass `--descriptor`,
      `--spec-file=<hooks_spec.binpb>`, optional `--declarations` and
      `--child=<field>=<target>`; remove `--generator` and delete the three
      per-block `py_binary` tool rules (`663` targets eliminated).
    - Update analysis tests in `ledare/tests/estimates_test/pool_estimates.bzl`
      (preserving `absent_inputs = ["estimated_licon_electromigration"]`) and
      `ledare/tests/known_failure_test/BUILD.bazel`
      (`mismatched_parent_readings_test`), plus
      `ledare/signoff/electromigration/electromigration_report_test.py`.
    - Update [simulations.md](../../simulations.md),
      [specs.md, The format of benches and specs](../../internal/decisions/specs.md#the-format-of-benches-and-specs)
      & [specs.md, The runner](../../internal/decisions/specs.md#the-runner)
      (EM/channel planners and `pool_readings_rust` now read hooks from
      `spec_fixtures` directly),
      [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md)
      and [verification.md](../../internal/decisions/verification.md) (EM pool
      rules, hot carrier `device_currents`, fixture generators).
  - *Gate:*
    1. Two-pass warmed-cache `pool_gate` across all **1,143 pools** (one output
       base, identical flags, invocation-bound `--execution_log_json_file`) with
       `--allow-identity-changes=electromigration_simulations,channel_simulations`
       (never `signoff`, and **no** `--allow-dealt-mismatch`): **0 request
       diffs**, **0 `LedareSimulate`** (`0 cache_hit, 0 executed`), and assert
       the exact set of changed identities equals the independently queried
       **446** EM + channel pools (**223** EM + **223** channel; 0 symmetry, 0
       spec).
    2. Every one of the 9 pool checks' readings files (`PoolReadings`,
       `HotCarriersReadings`) across all **223** `_pool_readings` targets
       (queried by rule kind: 2,007 files) and every pool check report across
       all blocks **byte-identical**.
    3. **7e**'s Python-baseline smoke tests, `//ledare/sim:kernel_closure_test`,
       `bazel test //...`, `bazel build --config=lint //...`.
  - *Depends on:* 7e.

- **7g. Swap `symmetry_simulations` and `_symmetry_readings` in Bazel onto
  Rust.**

  - *Scope, files and size (~250–400 lines):*
    - `ledare/spec/simulation.bzl` & `ledare/ledare.bzl`: switch
      `symmetry_simulations` and `_symmetry_readings` to the two shared Rust
      binaries (`//ledare/signoff/symmetry:plan_rust`,
      `//ledare/signoff/symmetry:read_rust`); pass `--descriptor`, mismatch
      `--estimate=<pdk>_<name>_read_binpb`, `--declined-estimate`,
      `--estimate-override`, and `--spec-file=<hooks_spec.binpb>`; remove
      `--generator` and delete the two per-block `py_binary` tool rules (`442`
      targets eliminated).
    - Update analysis tests in `ledare/tests/known_failure_test/BUILD.bazel`
      (`mismatched_symmetry_readings_test`, `wrong_layout_simulations`,
      `wrong_extraction_simulations`) and
      `ledare/signoff/symmetry/symmetry_readings_test.py`.
    - Revise the three
      [verification.md](../../internal/decisions/verification.md) decisions
      flagged under [Decisions to revise](#decisions-to-revise) (32-seed policy
      now in `symmetry_plan.rs`; planner links `signoff_symmetry` in-process in
      one pass instead of spawning `symmetry_report --plan`; in-process
      `_map_samples` scheduling retired while preserving original-order
      reduction), complete the hook/runner updates in
      [specs.md](../../internal/decisions/specs.md) (all sign-off pools now read
      hooks from `spec_fixtures` directly), and update
      [simulations.md](../../simulations.md) and
      [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md).
  - *Gate:*
    1. Two-pass warmed-cache **strict `pool_gate`** across all **1,143 pools**
       (one output base, identical flags, invocation-bound
       `--execution_log_json_file`) with
       `--allow-identity-changes=symmetry_simulations` (never `signoff`, and
       **no** `--allow-dealt-mismatch`): assert the exact set of changed
       identities equals the independently queried **221** live symmetry pools
       (0 EM, 0 channel, 0 spec), **0 request or manifest diffs**, and **0
       `LedareSimulate`** (`0 cache_hit, 0 executed`). Any difference fails the
       gate; if an unexpected calibration dealt-value difference ever occurred,
       the MR stops and reports what changed by hand for the lead.
    2. Every `SymmetryReadings` and `SymmetryReport` across all **221**
       `_symmetry_readings` targets (queried by rule kind) **byte-identical**.
    3. **7e**'s Python-baseline smoke tests, `//ledare/sim:kernel_closure_test`,
       `bazel test //...`, `bazel build --config=lint //...`.
  - *Depends on:* 7e.

- **7h. Delete step 7's temporary parity and comparison scaffold.**

  - *Scope, files and size (~-900 lines planned; -5,900 as done):* delete all
    temporary parity and comparison targets added during step 7, with what only
    they used:

    - **7a**'s `//ledare/signoff/measure:step7a_parity_test`, its
      `step7a_parity_extension` and `step7a_oracle` (operating_point.py's old
      `resting`), and `//framework_tests/private:step7a_calibration_parity_test`
      with ledare.bzl's `_symmetry_parity_inputs`;
    - **7b**'s `//ledare/signoff/measure:step7b_parity_test`, its
      `step7b_parity_extension` and `step7b_compare`, and
      `//framework_tests/private:step7b_transform_parity_test` with ledare.bzl's
      `_electromigration_parity_inputs`;
    - **7c**'s `//framework_tests/private:signoff_em_comparison`, its checks
      `signoff_em_gate` and their test, and `_pool`'s `planner_artifacts` output
      group (ledare/spec/simulation.bzl);
    - **7d**'s `//framework_tests/private:signoff_symmetry_comparison` with
      ledare.bzl's `_symmetry_comparison_inputs`, whose lines **7e**'s
      `_pool_inputs` shared through `_pool_files`, now inlined there.

    **7e**'s Python-baseline tests, their `_pool_inputs` export and their
    readings' aliases stay: they gate step 8.

    Deletion of the 14 replaced Python sign-off measuring files (**4,662 gross
    lines**:
    `symmetry/{plan,read,taken,calibration,calibration_test,operating_point,operating_point_test}.py`,
    `electromigration/{plan,simulation,simulation_test}.py`,
    `hot_carriers/hot_carriers_plan.py`, `channels.py`, `channels_test.py`,
    `pool_simulations.py`), pruning of dead Bazel/simulation functions in
    `pool_readings.py`, `symmetry_program.py` (`planned`) and `pool.py`
    (`Simulations`, `simulations_of`), and extraction of the tiny surviving
    helpers (`flat_devices`, `use_of`/`conditions_of`/`declared`,
    `limits_test.py`) — **estimated ~4,200 lines net** — remain in **step 8**
    per [The steps](#the-steps) item 8. Every production pool action has moved
    to Rust, and Rust plus the Python-baseline smoke tests cover them; but some
    files still have test callers that step 8 must retire or migrate first:
    `ledare/signoff/local_pool_test.py` runs `calibration.catalog`,
    `preparation.local` and `read.main` as Python oracles, with the BUILD
    dependencies they need.

  - *Gate:* two-pass warmed-cache strict `pool_gate` against **7g** (**0 diffs
    of any kind, 0 identity diffs, 0 `LedareSimulate`**, invocation-bound log),
    zero surviving references to the deleted scaffold targets via `rg` and
    `bazel query`, **7e**'s Python-baseline smoke tests pass,
    `//ledare/sim:kernel_closure_test`, `bazel test //...`,
    `bazel build --config=lint //...`, `bazel run //:format.check`.

  - *Depends on:* 7f and 7g.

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

See
[Where sign-off's measuring stands after step 5](#where-sign-offs-measuring-stands-after-step-5)
for the function-by-function inventory of what the sweep, launchers, fixture
generators and tests still call after step 7.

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
  now written by a Rust program, to the Python's bytes, as no dealt value of the
  symmetry calibration's differed
  ([Calibration's mismatch phase](#calibrations-mismatch-phase-why-the-strict-gate-is-enough))
  and `python_baselines_test` holds real blocks' readings to what the Python
  wrote. The spec's class that Python builds stays for its other readers (step
  8).
- **The Python cell model.** layout_in_rust's "What stays open" names the cell
  model's users that keep it: "sign-off's Python planners and readings, the
  blocks' under-test descriptions and the table launchers". Step 7 takes the
  first of the three, as the build runs them: 4 of sign-off's 36 importers stop
  importing it ([Sign-off's measuring](#sign-offs-measuring) lists them). It
  doesn't port the cell model: the blocks' under-test descriptions
  (ledare/spec/dut), the launchers, the fixtures and the sweep still read it.
  [cpython_shaped_helpers.md](../cpython_shaped_helpers.md)'s Open question 3
  says so now.
- **A later port of ledare/sim** starts from the deck compiler's files: what to
  simulate (a fixture, a condition, a plan) in, a request and its session's plan
  out. After step 8, ledare/sim's Python is the in-process kernel's wrapper and
  its cache (kernel.py, session_cache.py), and what the checks and tests read of
  the rest, which step 8 cut to its users: gradient.py, mismatch.py, rawfile.py,
  readback.py, stress.py and tolerances.py.
- **[cpython_shaped_helpers.md](../cpython_shaped_helpers.md)** asks whether
  Ledare spells a float as Python's `repr` does (its Open question 1). A deck's
  numbers are spelled so, and a deck's bytes are a solver action's key, so the
  Rust deck compiler is a user of `float_repr` for as long as the pools' results
  are to stay cached.

## Decisions to revise

A proposal isn't a decision. Each entry was edited in the step that made it
untrue, and the closing checked each against the code:

- [specs.md, Measurement types](../../internal/decisions/specs.md#measurement-types):
  "`MeasurementType` is an interface: ...", at step 3, `plan` and `advance`
  without a condition, the API's own analyses; "A measurement type is a program
  of its own, ...", at steps 1 to 4, the plan as data, the decoded results and
  the deck compiler's program and extension; "What a type sees of its fixture is
  a `FixtureView` ...", "A type's roles are ..." and "A type's modules are block
  code, ...", at step 3; "A condition crosses as every field of `Condition` in
  `CompileInputs.calls`, ...", at steps 3 and 7, with `session_seeds`; "A
  measurement type shows the figure that it judges, ...", at step 2. Done. "A
  simulation drives its fixture's sources otherwise than the fixture only by its
  drives, ...", at step 1, done; the closing drops its citation of
  netlists_and_simulation.md's "Operating points may update independent DC
  sources", which commit 95a3a85d6 removed, and adds Decided 2's rejected
  message; and "What a type sees of its fixture is a `FixtureView` ..." says, by
  Decided 2, that a source's value there is `SourceValue` too. The program
  entry's sentences on the API's packages and boundary moved to an entry of
  their own, below.
- [specs.md, The runner](../../internal/decisions/specs.md#the-runner): "The
  runner plans a spec check as calls on its types' programs: ...", "The runner's
  pool is the Python pool's rounds, ..." (a plan's identity of the first round's
  calls and compilation inputs), "Every session's result reaches a search's
  advance or an extraction ...", "A sweep runs a spec of data's tests through
  the runner's crate in process: ..." and "A block's test or script that
  measures beyond its spec ...", at steps 1 to 4; "The checks read a spec of
  data's DC states and activities through the runner's crate `spec_fixtures`,
  ...", at step 7. Done.
- [specs.md, The format of benches and specs](../../internal/decisions/specs.md#the-format-of-benches-and-specs):
  "A block's bench and spec are data, ...", at step 7, the sign-off checks' own
  measurements Rust programs that read the hooks through `spec_fixtures`. Done;
  the closing adds Decided 5 and Decided 8 to it.
- [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md):
  "Bench measurements declare solver work before checks run.", at steps 1 and 7;
  "A spec check's simulations and reports are rules that read the block's
  LedareBlockInfo, ...", at steps 1 and 4; "ngspice's raw plots are read for the
  tools and the runner by the crate `raw_plot` ...", at step 2 and by commit
  95a3a85d6. Done. "Mismatch is dealt by device: ...", at step 4, done; the
  closing drops mismatch.py's dealing, which commit 95a3a85d6 deleted, and
  states Decided 4's principle. "Probes walk the circuit.", at step 3, its
  second home; the closing makes the Rust walk its only one, as commit 95a3a85d6
  deleted simulator.py's.
- [verification.md](../../internal/decisions/verification.md), at step 7: the
  symmetry test's "Symmetry calibration uses fixed chunks of at least 32 seeds
  ...", the planner's `session_seeds`; "The symmetry calibration is planned by
  the group comparison itself, ...", the planner linking the comparison's crate,
  without layout_in_rust's Decided 16; "In-process symmetry calibrations start
  sessions before siblings ...", rewritten at step 8 as "A symmetry
  calibration's populations are reduced by original sample index, ..."; the
  reports' "The checks that read the electromigration check's pool, ..." and "A
  check that reads the electromigration check's pool has fixtures ...", the Rust
  planners and readings and local_pool.py; and the hot carrier check's "A MOSFET
  at its class's least channel length ...", the plan's `device_currents`. Done.
- decisions.md's "Python for block code, ...", at step 8: the sign-off checks'
  own measurements and pools are their Rust planners'. Done.

The closing records three decisions that had no entry: "The measurement API is
the package `ledare/spec/measurements`, self-contained and public, ..."
(specs.md, Decided 7 and 10), "The deck compiler is the crate `sim_compile` of
ledare/sim, ..." (netlists_and_simulation.md, Decided 6) and "The work that
writes a session's deck from a plan is the deck compilation, ..." (the same,
Decided 9). [specs.md, Benches](../../internal/decisions/specs.md#benches)' "A
bench holds its fixtures, its preparations and its readers apart: ..." stands,
as does decisions.md's "Bench solver work is declared before checks run."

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
    reported figures moved, and by how much, from the re-run. The exception is
    the spec checks' pools', at step 4. The symmetry calibration's deck
    compilation becomes Rust at step 7, but a probe of every value it deals
    finds none that differs, so step 7's gate makes no exception: a differing
    request stops its MR, and the lead accepts its resimulation by hand, as this
    decision allows. The rest of the dealing's definition is kept, the BLAKE2b
    hash, the exactly rounded sum and the rounding to 12 significant digits, as
    none of it needs CPython's code: the sum is an independently written,
    correctly rounded one, whose parity with `math.fsum` on Ledare's inputs step
    4's comparison of the decks shows, and a difference there falls under this
    decision too. Were one of them to need a translation, the same principle
    would apply. The principle isn't extended to a deck's float spelling, which
    is cpython_shaped_helpers.md's Open question 1, and whose change would
    simulate every pool again. *Rejected:* a translation of CPython's inverse
    normal (a quirk kept, under its licence's notice, to spare one
    re-simulation); the port held to the Python's `alterparam` text, the
    translation made only where it differs (the same quirk, kept by a test).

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
  [cpython_shaped_helpers.md](../cpython_shaped_helpers.md) plans the end of,
  and an edit of the netlister would still rerun every type's every call.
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
- **Decided 4 `CalibrationState` pairing in `pool_gate` for symmetry's mismatch
  phase (the former `7d-1`).** Adding phase-aware, seed-specific
  `CalibrationState` pairing and solver-result verification to `pool_gate` would
  have cost about 400–550 lines of permanent gate code to cover a worst case of
  only ~2–2.6 CPU-minutes of calibration resimulation, while the probe across
  all 3,072 `(seed, device, parameter)` draws found 0 differences. Strict gates
  on **7d** and **7g** — stopping to show any unexpected dealt-value difference
  by hand for the lead — avoid adding gate code that stays in `pool_gate`.
- **Two implementations of passive estimates' `taken`/`dealt`.** Keeping
  Python's `ledare/pdk/estimates.py` feeding spec pools (`ledare/spec/dut`)
  beside a separate Rust port feeding sign-off could diverge silently without
  any test noticing. Making `//ledare/pdk:estimates_rust` the sole
  implementation, wrapped by `estimates.py` via
  `//ledare/pdk:estimates_extension`, eliminates duplicate logic while keeping
  every spec pool byte-identical.
