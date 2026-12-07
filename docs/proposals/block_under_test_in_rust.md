<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the block under test built in Rust

Status: proposed on 2026-12-07, at the user's request, together with
[child_forms.md](child_forms.md), and revised the same day after five reviews of
#288. On 2026-12-07 the user decided to build it, reopening
[cpython_shaped_helpers.md](cpython_shaped_helpers.md)'s Decided 3 for the block
under test, dropped the determinism case, and chose a `.txtpb` data file for the
gradients ([The user's decisions](#the-users-decisions)); step 1 is under way.
child_forms.md does not wait on it ([Why](#why)). The figures are of main
`8d3e1dd98`.

Before a spec check plans anything, a Python program writes what the runner,
which is Rust, reads of the check's block: the block under test, from its
schematic or extracted from its layout, with its fingers' places, its units and
its scale of the stress; its parameters and requirements; the PDK's descriptor;
the estimates that it takes; and what the report records of it (`BlockUnderTest`
of ledare/spec/dut/dut.proto, written by ledare/spec/dut/dut.py). This proposal
replaces that program with one Rust program that the checks share, which writes
the same message byte for byte, and then deletes the Python that only it used.

## Why

The case is what a spec check's path holds, not its time, which isn't measured
([Not measured](#not-measured)).

- **Every spec check starts a Python program of its own.** `_spec_check_report`
  declares a `py_binary` for each check, `<check>_block_under_test`: 593 of them
  in this repository (`bazel query 'kind(py_binary, //...)'`). Each depends on
  the block's own Python and on `//ledare/spec/dut`, whose Python is 52 files
  and 14,896 lines (`bazel query 'kind("source file", deps(...))'`), and loads
  five of Ledare's Rust extensions (`_core`, `_estimates`, `_parameters`,
  `_quantity`, `_literals`).
- **It builds a circuit that the build also builds.** A target's circuit on each
  process is an output of the build, `<name>_<pdk>_schematic_circuit.binpb`,
  which Ledare's two schematic programs write. The Python builds one by running
  those two programs from its runfiles (ledare/schematic/procedural/script.py),
  and twice more for the determinism case. A test of each block holds the two
  alike (`<name>_generated_module_test`); a variant has no such test
  ([The circuit that it reads](#the-circuit-that-it-reads)).
- **Its logic exists twice.** Six pieces that this program runs in Python have a
  Rust implementation that other programs run: an extraction's cards, the net
  names of a flat netlist, the wiring's capacitance by pair of nets, symmetry,
  validation and the canonical hash. The Python side is the one that decides
  what a spec check simulates.
- **It is one of the groups that the cell model's port waits on.**
  cpython_shaped_helpers.md lists what read cells as Python's on 2026-12-01:
  sign-off's 31 files, "the blocks' under-test descriptions (ledare/spec/dut)",
  the sweep, and the cell model itself. The sweep's own checking in process has
  been deleted (proposals/done/bazel_sweeps.md, step 3): a sweep's variants are
  checked by the ordinary checks' actions, so this program is their reader of
  cells too. The retirement of `_core`'s registry waits on the groups that are
  left.
- **The reason that kept it Python has mostly gone.** decisions/specs.md, "What
  only Python builds of a spec check's block, ...", rejected porting "the
  extraction's reader and the places" as "much of the layout's Python". Since
  then the extraction's result is a typed message whose cards Rust reads
  (ledare/circuit/cards.rs), and the fingers are a Rust crate that sign-off
  reads from the cells' message without Python (ledare/signoff/cells/cells.rs).
  What is left to port is listed under
  [What it writes anew](#what-it-writes-anew).

**It is not needed for child_forms.md.** That proposal's first sketch put a
per-child swap in this program, which would have meant writing new Python here
or porting first. Its design now splices the children's built messages in a
program of its own, in Rust, after this one, whichever language this one is in.
So this proposal stands on the reasons above alone.

## What

**One program of Ledare's, `block_under_test`, in Rust, which a spec check's
pool runs in place of its own Python program, and which writes the
`BlockUnderTest` that the Python wrote, byte for byte, while step 1 holds the
two alike; from step 2, without the determinism case, which the owner dropped
([The user's decisions](#the-users-decisions), 4).** A check's inputs, outputs
and reports stay as they are, but for that case's entry in `cases` and the
report's "determinism" test; the runner reads the same message otherwise.

For a block's writer one thing changes, at step 2: `ledare_verification`'s
`process` names a `.txtpb` data file holding the two gradient figures per PDK
([The user's decisions](#the-users-decisions), 3). Nothing else of a BUILD file,
a bench or a spec changes.

It ends:

- the `py_binary` of each check, and with it the block's Python in the check's
  first action;
- the three builds of the schematic in that action;
- ledare/spec/dut/dut.py, ledare/layout/places.py and most of
  ledare/spec/dut/block.py, about 1,500 lines, with their tests.

It does not end the Python that other programs still import
([The other callers](#the-other-callers)), and no extension loses its last
caller.

## Where the code stands

- **The program and its action.** ledare/spec/dut/dut.py (497 lines) is each
  check's program's main module; the pool's rule runs it
  (ledare/spec/simulation.bzl, mnemonic `LedareBlockUnderTest`) and gives its
  file to the runner's planning (`spec_runner plan --block=...`). A test may
  give a check a program of its own, `dut_module`, which takes dut.py's
  arguments; three checks do, of two programs
  ([The other callers](#the-other-callers)).
- **Its inputs are files already.** The generator file, the parameters and the
  requirements as deterministic binary (`LedareBlockInfo.parameters_files`,
  `requirements_files`), the verification's descriptors, the PDK's manifest and
  its estimates, what the block takes of them (`TakenEstimates`), and after
  layout, or where a test gives a layout, the cells (`cell.proto`'s `Library`),
  the extraction's typed result and the LVS report.
- **Two inputs are Python.** The requirements' class is found by importing the
  block's `_pb2` module. The gradients are constants of a Python module that the
  verification names (`process = "//blocks:process"`, docs/bench_format.md),
  imported by name (`--process`).
- **What it reads and checks.** The parameters and the requirements, each
  decoded, held to its required fields, its numbers' ranges and its quantities'
  dimensions (ledare/parameters.py, `read_binary`), and written again; the
  cells' top, held to the schematic's name; what the block takes of the
  estimates, held to those that the PDK has; the PDK's simulator's facts.
- **What it computes.** The extracted block, checked against its LVS report and
  its GDS's hash (ledare/layout/extracted.py, `of_extraction`); the places of
  its fingers and its units (ledare/layout/places.py, `drawn`, `extracted`,
  `units`); the scale of the stress, what the netlist rests on and the records
  of the estimates (ledare/spec/dut/block.py); the wiring's coupling into each
  sensitive net, the layout's size, the gradients as quantities, and the message
  (dut.py).
- **It finds everything when it writes.** `places.attach` defers the places
  until a simulation asks, but the program asks when it writes the fixture
  (`fixture_proto` calls `block.places()`), so nothing is deferred in the
  action. Places that can't be found fail the action there: the places case
  records its error first, in a report that is then not written, as
  ledare/sim/gradient.py's `Places` keeps no failure. Units that can't be found
  fail it there too.
- **Two cases of the block's code.** The determinism case builds the schematic
  twice more and compares the hashes; the places case asks for an extracted
  block's places. A case that raises anything else is recorded with Python's
  traceback (`run_cases`).
- **Its tests.** About 3,300 lines of Python pin its behaviour:
  ledare/layout/places_test.py (1,473), ledare/spec/dut's four tests (939),
  ledare/layout/extracted_test.py (278), and four tests that read places and
  units, ledare/layout/extraction_fingers_test.py,
  framework_tests/private/mismatch_units_test.py,
  blocks/ota/ota_gradient_test.py and
  ledare/tests/parallel_passives_test/parallel_caps_units_test.py (658).
- **A sweep's parts name the programs.** ledare/sweep/sweep_parts.bzl lists
  `{pdk}_block_under_test` and `{pdk}_postlayout_block_under_test` among the
  targets that a sweep's variant has.

## The design

### The program and its arguments

A `rust_binary` in ledare/spec/dut, one target, which the pool's rule names as
it names the runner. It takes dut.py's arguments, with these differences:

- `--circuit=<path>`, the target's `<name>_<pdk>_schematic_circuit.binpb`, in
  place of `--generator`. It runs no generator
  ([The circuit that it reads](#the-circuit-that-it-reads)).
- `--parameters-type=<message>`, as the runner's planning is given it
  (`data.parameters_message`): the generator gave the parameters' class, and a
  circuit names none. `--requirements-type` stays.
- The parameters and the requirements are decoded by the descriptors and checked
  as `parameters.read_binary` checks them, by `//ledare/params:params_rust`;
  nothing is imported. The Python writes each again from the decoded message.
  Whether that is always the bytes as read is for step 1's comparison to show;
  until it does, the program writes them again as the Python does.
- The gradients come as data, a `.txtpb` message compiled to binary
  ([The user's decisions](#the-users-decisions), 3).

It stays an action of its own, before the planning, so that an edit of the
runner reruns no block under test and an edit of this program reruns no planning
whose block came out the same.

### The circuit that it reads

The program would read the circuit that the build wrote, where the Python builds
one in its process. For a block the two are held alike by its
`<name>_generated_module_test`. For a variant nothing holds them: it shares its
block's generator file, whose children's generators are the block's children's,
and the Python builds each child from the parameters that the variant's merge
filled in; the build's circuit reads each of the variant's own children's built
circuits. The two take the same route where a child's parameters say everything
of its circuit, which is the claim that a variant's "same programs on the same
file" rests on, and no test of a variant, of one with its own `children`, or of
a sweep's, checks it. A drawn schematic's two builds differ in one input more:
the build's action gives the front end its children's symbols (`--child-symbol`,
ledare/schematic/procedural/script.bzl), and the Python gives it their circuits
alone.

Step 1's comparison is that test: it holds the two programs' messages alike for
every check that names no program of its own, variants' and sweeps' among them,
so a circuit that differs shows there, by its module's name. If one does, it is
settled before the switch, and the built circuit is the one to keep, as it is
what the layout's action and a parent's schematic read.

### What it reuses

| What | In Rust today |
| -- | -- |
| The cards of an extraction | ledare/circuit/cards.rs, `of_extraction` |
| The fingers of a cell, from the cells' message | the crate `fingers` (ledare/layout/devices), as sign-off's `Cells` reads them |
| Net names, flat devices, extracted devices matched to the schematic's | ledare/circuit/net_names.rs |
| Symmetry, the canonical hash, validation | ledare/circuit/symmetry.rs, canonical.rs, validate.rs |
| What a block takes of the estimates, the stress's cells and coefficients | ledare/pdk/estimates.rs |
| The PDK's manifest and descriptor | ledare/pdk/manifest.rs |
| The wiring's capacitance by pair of nets | ledare/signoff/symmetry/parasitics.rs, which reads sign-off's cards and is to be moved where both can read it |
| Parameters and requirements held to their descriptors | `//ledare/params:params_rust` |

The review of #288 confirmed that each exists and does this. None was written
against ([Not measured](#not-measured)).

### What it writes anew

About 1,500 lines of Python have no Rust counterpart:

- **Places and units** (places.py, 535 lines): the drawn fingers' places; each
  extracted device given the finger whose channel holds its point, with the
  refusals of a device in no channel, two in one, other nets than its channel's,
  no point, and a channel without a device; and the units, a MOSFET's fingers
  ranked by place and the passives dealt from their pools.
- **The extraction held to its layout** (extracted.py, about 130 lines): LVS
  passing, the report's cell, the GDS's hash, the names' problem, the
  subcircuit's name and ports; the module of cards named
  `<schematic module>_extracted`.
- **The records** (block.py, about 350 lines): the scale of the stress, the
  words of what the netlist rests on (the diffusion's squares, the block's own
  fill, the stress taken, declined or scaled), each estimate's record, and the
  layout's size.
- **The fingers that an estimate of the stress shifts** (ledare/sim/stress.py,
  `fingers`): the cards of the estimate's cells whose lengths are above 0, a
  card without its lengths refused. The compile program has the same count
  (ledare/toolbox/ngspice/compile/writer/stress.rs, `fingers`), but of the
  writer's lowered cards; the port needs it of the typed cards, or the lowering
  where it can reach it. `count_mosfets` there is another count, of the PDK's
  MOSFET classes.
- **The message** (dut.py, about 500 lines): the coupling by aggressor, the
  record of each estimate of a mismatch, what the block takes of them, the
  stress's coefficients by cell, the simulator's facts, the gradients, the
  fixture, the check of the cells' top, and the arguments.

### Held byte for byte

The message is deterministic protobuf. The floats that the program computes are
few: a place, half of a sum of whole nanometres; a size, whole nanometres made
metres, and the area, the product of two; a coefficient converted to `%*um`; an
estimate's ohms rounded to six figures; and the coupling, femtofarads summed in
the cards' order, scaled and differenced, which the symmetry check's Rust
already sums as the Python does. The rest are read from a message and written
back. The words that hold numbers are written by Python's `.2g` and `g`, which
the crate `python_format` writes for other programs. Step 1 holds every ordinary
check's two files to each other, so a difference shows where it is, before
anything reads the Rust program's.

The determinism case doesn't stand in the way of comparing whole messages. Its
entry in `cases` says that the case exists; what it finds is an error in the
report. In step 1 the Rust program writes the entry as the Python does and runs
nothing, and the Python stays the one that decides determinism while the two are
compared. So a case that passes leaves no difference of its own between the two
messages, and step 1's test establishes the rest. Where a generator isn't
deterministic, the Python records its error, and the circuit that it built may
differ from the build's as well, so the messages differ and the check fails as
it does today. In step 2 the determinism case is dropped
([The user's decisions](#the-users-decisions), 4). What a failure prints is not
held alike either: it is decided, not found.

### What it doesn't carry over

- **The determinism case** ([The user's decisions](#the-users-decisions), 4). A
  program that reads the built circuit has no generator to run again; in step 2
  the Rust program writes no "Determinism" case in `cases`, and the report's
  "determinism" test goes with it.
- **A traceback as an error's words.** A case that raises something that it
  doesn't expect is recorded with Python's traceback, its paths made portable.
  In Rust, places that can't be found fail the action, as they do today, with
  the words that the places case gives them as its message, and any other
  failure fails it with its own. The determinism case is dropped in step 2.
- **Finding the places later.** Nothing was deferred in the action
  ([above](#where-the-code-stands)), so nothing changes.

### The other callers

Python that calls this code outside the ordinary checks' actions:

- **Two programs of checks' own** (`dut_module`), of three checks: the OTA's
  plain pair on both PDKs and the miller OTA's on sky130A.
  blocks/ota/plain_pair_dut.py runs dut.py's `main` and then deals the fingers'
  places anew in the message that it wrote, which it could do after any program.
  The miller OTA's, blocks/miller_ota/sky130_overlap_sensitivity.py, builds the
  block under test of cards that it changed, with no LVS, no places, no coupling
  and no cases, which the usual program's arguments can't say.
- **Three benches' scripts** (blocks/double_tail/bench_calls.py,
  blocks/strongarm/bench_calls.py, blocks/current_dac/bench_calls.py) call
  `block_under_test(...)` for calls that they make and answer in process
  (ledare/spec/data_run.py).
- **Tests.** blocks/mirror_bank/mirror_bank_bench_test.py and
  ledare/spec/data_run_test.py call `block_under_test(...)`;
  ledare/spec/chosen_test.py and `//ledare/spec/dut:chosen_records`, which
  writes the files that the runner's tests hold their records to, call
  `chosen_mismatch`.
- **Two characterization scripts** (blocks/strongarm/characterize.py,
  blocks/current_dac/characterize.py) and ledare/layout/verified.py read an
  extraction through extracted.py, and the scripts take a checked netlist's
  stress from its report (`with_recorded_stress`).

[Open](#open), 1, is what becomes of the first three groups. The last keeps
extracted.py and that helper until those scripts move.

## Steps

1. **The program, beside the Python's, held to it.** The crate and its binary;
   the pool's rule runs both and keeps the Python's file as the runner's; a test
   of each check that names no program of its own holds the two files byte for
   byte, whole ([Held byte for byte](#held-byte-for-byte)), made by the macro
   for the length of this step. For a verification that names `process`, the
   gradients' data is added beside the module as a `.txtpb` message
   (`ledare.spec.ProcessGradients`, `ledare/spec/process.proto`), compiled to
   binary ([The user's decisions](#the-users-decisions), 3), and reaches the
   pool as a declared input beside the module's name, with a test that holds the
   module's constants to it; the Rust program reads the data, and every Python
   caller that reads gradients keeps the module. The Python tests' cases that
   pin words and refusals are written as Rust tests, the places' cases over
   cells that a test-only Python program writes as libraries, as sign-off's
   fixtures are written. No check's output changes. A variant whose two circuits
   differ is found here and settled
   ([The circuit that it reads](#the-circuit-that-it-reads)).

2. **The switch, for the checks without a program of their own.** The pool's
   rule runs the Rust program alone for them; their `py_binary`, the parity
   tests and the sweep's two parts go; `ledare_verification`'s `process` names
   the `.txtpb` data file directly and the transitional attribute goes;
   decisions/specs.md's entry is rewritten, and docs/bench_format.md where it
   describes `process`. The three checks that name a `dut_module` keep their
   Python programs, and dut.py with them, until step 3; those of them that read
   gradients, the OTA's plain pair's, and the benches' scripts go on naming the
   gradients' module, which step 1's test still holds to the data. A
   verification no longer names it, so the test macro that declares those checks
   (`rules_for_tests.spec_check_report`) names the module and its library
   itself, its library in `process_libraries` as today and its name for
   `--process`; only Ledare's own test macro still names a Python module, and a
   downstream BUILD changes once, its `process`. Dropping the determinism case
   ([The user's decisions](#the-users-decisions), 4) removes its entry in
   `cases` and the report's "determinism" test, which changes the message of
   each check that switches here and so reruns its planning, so this step goes
   to the merge train when no other rerun of the pools is queued. The plain
   pair's two checks keep the case as long as they keep their Python program,
   which runs dut.py's `main`; the miller OTA's program writes no cases.

3. **The callers, the tests and the deletion.** The three checks' programs, the
   benches' scripts and the tests that call this code move as [Open](#open), 1,
   decides; `chosen_records` is written anew or its files kept; dut.py,
   places.py and block.py's builders go, with their tests; the gradients' module
   goes with its last reader, and the test that held it to the data;
   cpython_shaped_helpers.md's list of what waits on the cell model's port loses
   this group.

4. **The copies folded.** So that step 1 reran no existing action, its crates
   copy code that the crates of other programs keep private, or compute again
   what such a crate computes, each copy listed in its crate's doc. Each goes
   into one place that every reader depends on, before this proposal closes, and
   the merge request that folds it says what it reruns:

   - **upb's map order and wire helpers**, `ledare/spec/dut/upb_maps.rs`, a copy
     of `ledare/signoff/measure/upb_maps.rs`, whose crate (`prepared_rust`) the
     block under test can't see: into a crate of their own that sign-off's
     planners and the block under test both depend on, which rebuilds those
     planners.
   - **The net names of a flat netlist**, `ledare/spec/dut/net_names.rs`, a copy
     of `flat_nets`, `net` and `capacitors` of `ledare/circuit/net_names.rs` and
     of the pair capacitances of `ledare/signoff/symmetry/parasitics.rs`: the
     records crate depends on `net_names_rust` as the places crate does, through
     a visibility entry, which reruns nothing; and the pair capacitances, the
     places crate's adapter of a typed card to `net_names::Card`
     (`TypedDeviceCard`) and the records crate's `capacitors` of typed cards go
     into `net_names`, which rebuilds the extraction tool and sign-off's
     programs.
   - **The cell's bounding box**, computed three times:
     `ledare/spec/dut/cell_box.rs` of a cells `Library`,
     `ledare/spec/dut/places/bbox.rs` of a `cell_tree::Tree`, and the cell
     model's own (`ledare/layout/draw/finishing_cells.rs`'s `bounds`, which
     skips an empty child, and the cell model's Python binding's): the program
     that step 1 assembles reads one of the first two and deletes the other, and
     that one then goes into the cell model's crate.

   What the step 1 PR that assembles the program can fold without a rerun, it
   folds there; this step folds the rest.

## Acceptance

- After step 1, the two files are equal, whole, for every spec check of this
  repository that names no program of its own, before and after layout, on both
  PDKs, variants' and sweeps' among them.
- After step 2, `bazel query 'kind(py_binary, //...)'` names only the three
  checks' own programs among `_block_under_test`, the `LedareBlockUnderTest`
  action of every other check starts no Python, and every check's report is the
  report that it was, but for the dropped determinism case
  ([The user's decisions](#the-users-decisions), 4).
- After step 3, no `py_binary` is a block under test's, and nothing outside
  tests imports `ledare.layout.places` or `ledare.spec.dut.dut`.
- After step 4, the crates of `ledare/spec/dut` list no copies in their docs,
  `ledare/spec/dut/upb_maps.rs`, `ledare/spec/dut/net_names.rs` and one of
  `cell_box.rs` and `places/bbox.rs` are gone, and the block under test, the
  extraction tool and sign-off's programs each read the one place of each.

## The user's decisions

On 2026-12-07:

1. **A proposal of its own.** The user asked for this proposal and
   child_forms.md as two documents, after being told that this one takes the
   spec's part of what cpython_shaped_helpers.md's Decided 3 put off. Asking for
   the proposal is not a decision to build it.
2. **Build it (reopening Decided 3 for the block under test).** The user asked
   for this proposal to be implemented. That reopens
   [cpython_shaped_helpers.md](cpython_shaped_helpers.md)'s Decided 3 for the
   spec's part (and with it a sweep's variants'), while leaving Decided 3
   standing for sign-off's 31 files and the cell model itself.
3. **The gradients as a data file.** In the end state, `ledare_verification`'s
   `process` names a small `.txtpb` message holding the two figures per PDK
   (`ledare.spec.ProcessGradients`, `ledare/spec/process.proto`), compiled to
   binary; downstream repositories change their BUILD once, at step 2. From step
   1 to step 3 the data and the module both exist, held alike by a test, so that
   no Python caller changes before it moves.
4. **The determinism case: dropped.** In step 2 the Rust program writes no
   "Determinism" case in `cases`, and the report's "determinism" test goes with
   it. The places case stays: the Rust program writes its entry in `cases` as
   the Python does, by which the runner deals it to a shard and keeps its error
   (ledare/spec/runner/report.rs).

## Open

1. **The callers.** A binding of the Rust program, bytes in and bytes out, is
   one new function between Python and Rust and leaves the scripts and tests as
   they are. Making them actions over the program's output adds none:
   plain_pair_dut.py already only edits the message. The miller OTA's needs the
   program to take changed cards without their LVS, or a binding. This is
   settled before step 3, and the three checks' programs before their
   `py_binary` can go.

## Rejected

- **Extending the Python for a new feature first.** child_forms.md's first
  sketch would have added a per-child swap, places and stress to dut.py and
  places.py, in every check's path, to be ported later.
- **The Python kept as a wrapper of a Rust library.** It would keep a
  `py_binary` and Python's start in every check, for a program that then has no
  Python of its own.
- **Folding it into the runner's planning.** An edit of the runner would then
  rebuild every block under test, the kind of cost that the same entry of
  decisions/specs.md records of these helpers when they lived in the Python
  check's module.
- **The whole cell model's port at once.** Sign-off's 31 files and the cell
  model are each larger than this, and Decided 3 stands for them.

## Left for later

- **The Python that tests and scripts still import.** names.py, parasitics.py,
  symmetry.py, validate.py, canonical.py, stress.py and extracted.py keep their
  other importers. After this proposal no spec check runs them; they remain for
  the tests and scripts that import them.
- **`<name>_generated_module_test`.** It holds the generator that Python runs to
  the build's circuit. It stays while any Python runs a generator.

## Not measured

- **The action's time**, today and in Rust. The case above doesn't rest on it,
  and no benefit of time is claimed.
- **A variant's two circuits.** Whether the circuit that the Python builds of a
  variant is the build's for every variant here; step 1's comparison is the
  measurement.
- **The Rust crates' interfaces.** Each counterpart was found by its module's
  documentation and its callers, and confirmed by the review; none was written
  against. Step 1 finds what must be moved or made public.
- **Byte equality.** Argued above from the kinds of floats that the message
  holds, and for the parameters' bytes not argued at all; step 1's test is the
  measurement.

## Sources

- ledare/spec/dut/dut.py, block.py, dut.proto, BUILD.bazel;
  ledare/layout/places.py, extracted.py; ledare/sim/stress.py;
  ledare/spec/simulation.bzl (the `LedareBlockUnderTest` action);
  ledare/ledare.bzl (`_spec_check_report`, a variant's shared generator);
  ledare/schematic/procedural/script.py, script.bzl.
- docs/internal/decisions/specs.md, "What only Python builds of a spec check's
  block, ...".
- [cpython_shaped_helpers.md](cpython_shaped_helpers.md), "Decided", 3, and
  "What waits on the cell model's port"; proposals/done/bazel_sweeps.md, step 3.
