<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the block under test built in Rust

Status: done on 2026-12-08. Proposed on 2026-12-07, at the user's request,
together with [child_forms.md](../child_forms.md), and revised the same day
after five reviews of #288. On 2026-12-07 the user decided to build it,
reopening [cpython_shaped_helpers.md](../cpython_shaped_helpers.md)'s Decided 3
for the block under test, dropped the determinism case, chose a `.txtpb` data
file for the gradients, and chose running the Rust binary as a subprocess for
the remaining Python callers in step 3
([The user's decisions](#the-users-decisions)). All steps are done: step 1 (all
588 runnable parity tests byte-equal, with no variant circuit difference), step
2 (the switch, #313), step 3 (the callers, the tests and the deletion), step 4a
(the four non-extraction copy folds: `upb_maps_rust`, `cell_box_rust`,
`capacitances_rust`, and `format_um_rust`), and step 4b (folding `device_cell`
and `devices_with_paths` into `net_names_rust` as one unified walk).
child_forms.md did not wait on it ([Why](#why)). The figures are of main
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
  been deleted (bazel_sweeps.md, step 3): a sweep's variants are checked by the
  ordinary checks' actions, so this program is their reader of cells too. The
  retirement of `_core`'s registry waits on the groups that are left.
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
| The wiring's capacitance by pair of nets | ledare/circuit/capacitances.rs (`//ledare/circuit:capacitances_rust`, folded in step 4a and shared with `ledare/signoff/symmetry/parasitics.rs`) |
| The fingers of a cell tree as fingers.py gives them, and its dummies | ledare/signoff/cells/tree_fingers.rs |
| A cells message read as a tree | ledare/layout/model/cell_tree.rs |
| Python's numbers' words and integer division | ledare/python_format.rs |
| The words of an estimate's basis | ledare/pdk/planned_estimates.rs, `basis_words` |
| Parameters and requirements held to their descriptors | `//ledare/params:params_rust` |

The review of #288 confirmed that each exists and does this. Step 1's crates
(#294, #295) read the cards, the fingers, the net names, symmetry, validation,
the estimates, the cell tree, Python's numbers' words and the basis's words;
step 1's program reads the canonical hash, the manifest, and the parameters and
requirements; and step 4a folded the wiring's capacitance by pair into
`//ledare/circuit:capacitances_rust` alongside the other non-extraction copies
([Steps](#steps), 4).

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

One difference is known and not met here: a map in a block's parameters or
requirements. Python decodes them and writes them again, its maps in upb's
order, which writes a key before any key that is its prefix (`clkb` before
`clk`); the Rust program writes them as `//ledare/params:params_rust` does, by
the keys' order. No parameters or requirements message of this repository has a
map, and on every chosen check the bytes as read are Python's. After step 2
nothing compares the two programs' bytes, and the runner decodes these messages
by their descriptors, so a downstream block with such a map changes only its
message's bytes, once, at step 2, whose dropped determinism case reruns every
check's planning anyway.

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
- **A circuit nested past 300 levels.** places.py and names.py walked a
  hierarchy to Python's recursion limit, about 494 levels from a shallow caller.
  The Rust program refuses one of more than 300 levels, the top among them, with
  Python's RecursionError's words, as the net-name walk that it reuses does
  (ledare/circuit/net_names.rs, `LEVELS`), which the extraction tool and
  sign-off's symmetry check read, and as the drawing program does
  (ledare/layout/draw/row_cells.rs, `LEVELS`); circuit validation and other
  walks take deeper hierarchies. Walking deeper in the block under test alone
  would take a second copy of the net-name walk. No block or fixture of this
  repository's spec checks nests near it, the longest chain of children being
  three targets; a check reaches it only where a test draws and extracts a
  shallower circuit than its block's schematic, with the same flat netlist.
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

[The user's decisions](#the-users-decisions), 5, decides what becomes of the
first three groups. The last keeps extracted.py and that helper until those
scripts move.

## Steps

1. **The program, beside the Python's, held to it (done).** The crate and its
   binary (`//ledare/spec/dut:block_under_test`); the pool's rule declares both
   actions (writing the Rust file into the unread `rust_block_under_test` output
   group) and keeps the Python's file as the runner's; a per-check parity test
   (`<check>_block_under_test_parity_test`, made by `_spec_check_report` via
   `//ledare/spec/dut:parity.bzl` and running the shared Rust comparator
   `//ledare/spec/dut:parity`) holds the two files byte for byte, whole
   ([Held byte for byte](#held-byte-for-byte)), for the length of this step. The
   parity tests are this repository's: they are opt-in through the build setting
   `--//ledare/spec/dut:parity_tests` (default false, turned on by this
   repository's `.bazelrc`), so downstream repositories upgrading Ledare during
   step 1 skip them as incompatible. A check whose pool is `layout_manual` tags
   its parity test `manual` too, and sweeps' variants keep their `manual` tag,
   with
   `//framework_tests/private/sweeps/children:sweeps_block_under_test_parity_tests`
   exposing sweep-with-children checks to wildcards. For a verification that
   names `process`, the gradients' data is added beside the module as a `.txtpb`
   message (`ledare.spec.ProcessGradients`, `ledare/spec/process.proto`),
   compiled to binary ([The user's decisions](#the-users-decisions), 3), and
   reaches the pool as a declared input beside the module's name, with a test
   that holds the module's constants to it; the Rust program reads the data, and
   every Python caller that reads gradients keeps the module. The Python tests'
   cases that pin words and refusals are written as Rust tests, the places'
   cases over cells that a test-only Python program writes as libraries, as
   sign-off's fixtures are written. No check's output changes. Every runnable
   parity test in this repository (588 of 589; the 589th is a `layout_manual`
   check's, whose layout is undrawable by design) passed byte for byte equal;
   the low-offset OTA's two `quads` checks, which test the gradients before
   layout with `--cells`, inherit `manual` from their checks and run only when
   named, with no variant whose two circuits differed
   ([The circuit that it reads](#the-circuit-that-it-reads)).

2. **The switch, for the checks without a program of their own (done).** The
   pool's rule runs the Rust program alone for them; their `py_binary`, the
   parity tests and the sweep's two parts go; `ledare_verification`'s `process`
   names the `.txtpb` data file directly and the transitional attribute goes;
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

3. **The callers, the tests and the deletion (done).**
   `//ledare/spec/dut:block_under_test` gained `--dut-circuit`,
   `--stress-scale`, `--no-cases`, `--no-coupling`, and `--no-area`, wrapped for
   Python callers by `//ledare/spec/dut:program`; the two custom `dut_module`
   programs (`plain_pair_dut.py`, `sky130_overlap_sensitivity.py`), the three
   benches' `bench_calls.py`, and the remaining Python tests
   (`mirror_bank_bench_test.py`, `ota_gradient_test.py`, `data_run_test.py`,
   `chosen_test.py`, `parallel_caps_units_test.py`, `mismatch_units_test.py`,
   `check_test.py`) invoke it via subprocess from runfiles
   ([The user's decisions](#the-users-decisions), 5); `spec_pool` and
   `_spec_check_report` always take `circuit` and drop `process_module`,
   `process_libraries`, and `schematic`; `chosen_records` is rewritten in Rust
   (`ledare/spec/dut/chosen_records.rs`); `ota_places_test.rs` replaces the
   Python-backed OTA places parity test; `ParallelPassivesUnitsTest` and MOSFET
   ranking cases are ported to `ledare/spec/dut/places/places_tests.rs`;
   `dut.py`, `places.py`, `block.py`'s builders (leaving only
   `with_recorded_stress`, `with_stress`, and `stress_scale`),
   `blocks/process.py`, `process_parity.py`,
   `ledare/tests/verification_test/gradients.py`, and all step-1 parity fixtures
   and tests are deleted; and cpython_shaped_helpers.md's list of what waits on
   the cell model's port loses this group.

4. **The copies folded (done).** Step 1's crates were written to rerun no
   existing action, so where reuse would have meant editing a crate that another
   program links, they copied its code, most copies listed in their crates' docs
   with their sources and the rest named here. This step folds the copies:
   before this proposal closes, each copy and the code it was copied from become
   one implementation that both read, keeping what each reader gives, its
   refusals, its limits and its orders. Code of the two crates that computes
   again what another crate computes, without copying it, is listed with its
   twins under [Left for later](#left-for-later), as is every twin that no copy
   came from. The step needs step 1's program, not steps 2 or 3, and may land
   before or after either.

   Step 1's program, which assembles the two crates, folds what the two crates
   duplicate between them and what a visibility entry reaches, which changes no
   other program's action (the records crate's own build and tests rerun):

   - **The extraction's points and passive sizes by card**: the places crate's
     `points_of` and `sizes_of`, and the maps that the records crate's
     `extracted` builds, each keeping the last entry of a name: one of each.
   - **The cell's bounding box over a cell tree**: the places crate's `bbox.rs`
     and the records crate's `cell_box.rs`, with the latter's copies of
     `geometry`'s `Rect` and `Transform` and of `cell_tree`'s reading of a
     library: one walk, over `cell_tree` itself.
   - **The records crate's `net_names.rs` `flat_nets` and `net`**, copies of
     `net_names`' own, which `net_names_rust` gives the records crate through a
     visibility entry like the places crate's.
   - **The records crate's two `top_module`s** (block.rs, coupling.rs): one.

   This step folds the copies of other programs' code, each into a small crate
   of its own beside its source's where it can, as adding it to the source's
   crate would rebuild every program that links that crate (`cell_tree_rust` the
   drawing, `net_names_rust` the extraction tool, `python_format_rust` many
   more); the merge request that folds each says which readers it rebuilds and
   what reruns:

   - **upb's map order and wire helpers (done, step 4a)**:
     `ledare/spec/dut/upb_maps.rs` and the duplicate helpers in
     `ledare/spec/gate/lib.rs` are deleted;
     `//ledare/signoff/measure:upb_maps_rust` is the one crate that sign-off's
     planners and readings, the pool gate and the block under test read, which
     rebuilds those.
   - **The schematic's devices with their paths and cells (done, step 4b)**: the
     places crate's local `device_cell` and `devices_with_paths` copies are
     deleted; `//ledare/circuit:net_names_rust` exposes `device_cell`,
     `walk_schematic_with_paths` (returning `WalkedSchematic` of
     `SchematicDevice`s plus any deferred missing-netlist refusal), and
     `schematic_devices_with_paths` over one unified depth-first walk with
     `schematic_devices` and `dummy_devices`, keeping the 300-level limit
     (`LEVELS`), cycle guard, empty-module memoization, and `Raised` refusals;
     `dut_places::units` calls `walk_schematic_with_paths` once directly instead
     of walking twice and zipping. Because `net_names_rust` is linked by the
     extraction tool, this fold rebuilds extraction, the symmetry check, and the
     block under test.
   - **The cell's bounding box (done, step 4a)**:
     `ledare/spec/dut/places/bbox.rs` and
     `ledare/layout/golden/block_golden.rs`'s `cell_box` are folded into
     `//ledare/layout/model:cell_box_rust` beside `cell_tree`, which the golden
     runner and the block under test read, each keeping its refusal of an empty
     cell and 64-bit overflow, which rebuilds the golden runner and block under
     test. The Python binding's `bounds` (ledare/layout/core_extension.rs),
     which the places crate's box follows, walks Python's cell objects, not a
     tree, and goes with the cell model's port.

   And it folds two pairs that are no copies of each other's Rust but two Rust
   ports each of one Python function, which their docs name:

   - **The wiring's capacitance by pair of nets (done, step 4a)**,
     ledare/layout/parasitics.py's `capacitances`:
     `ledare/spec/dut/net_names.rs` is deleted, and
     `//ledare/circuit:capacitances_rust` beside `net_names` holds the shared
     typed-card capacitor reader and pair summation in cards' order;
     `dut_records` keeps its sorted-tuple map and
     `ledare/signoff/symmetry/parasitics.rs` keeps its first-seen list of sets,
     which rebuilds the symmetry check and block under test.
   - **Whole nanometres in micrometres (done, step 4a)**, places.py's `_um`: the
     places crate's `format_um` and sign-off's symmetry check's `allocation.rs`
     `um` are folded into `//ledare/quantity:format_um_rust`, which both read,
     rebuilding the symmetry check and block under test. (The places crate's
     `um_g`, `f"{nm / 1000:g}"`, composes `python_format`'s functions, as
     sign-off's tables do, and is neither.)

## Acceptance

- After step 1, the two files are equal, whole, for every spec check of this
  repository that names no program of its own, before and after layout, on both
  PDKs, variants' and sweeps' among them.
- After step 2, `bazel query 'kind(py_binary, //...)'` names only the three
  checks' own programs among `_block_under_test`, the `LedareBlockUnderTest`
  action of every other check starts no Python, and every check's report is the
  report that it was, but for the dropped determinism case
  ([The user's decisions](#the-users-decisions), 4).
- After step 3, `ledare/layout/places.py`, `ledare/spec/dut/dut.py`,
  `ledare/spec/dut/block.py`'s builders, and `blocks/process.py` are deleted;
  every remaining Python caller (including the three custom `dut_module` test
  checks, per [The user's decisions](#the-users-decisions), 5) invokes
  `//ledare/spec/dut:block_under_test` as a subprocess from runfiles, and no
  ordinary spec check declares a `py_binary`.
- After step 4, the crates of the block under test hold no copy of another
  crate's code, and list none in their docs: `ledare/spec/dut/upb_maps.rs`,
  `ledare/spec/dut/net_names.rs`, `ledare/spec/dut/cell_box.rs`, the places
  crate's `device_cell` and `devices_with_paths`, and one of each pair that step
  1's program folds are gone. One implementation each of upb's order and wire
  helpers (read by the block under test, sign-off's planners and readings and
  the pool gate), of a schematic's devices with their paths and cells (the block
  under test and `net_names`' other readers), of the cell's bounding box over a
  cell tree (the block under test and the golden runner), of the sum of the
  wiring's capacitance by pair (the block under test and sign-off's symmetry
  check) and of nanometres in micrometres (the same two) is read by each.

## The user's decisions

On 2026-12-07:

1. **A proposal of its own.** The user asked for this proposal and
   child_forms.md as two documents, after being told that this one takes the
   spec's part of what cpython_shaped_helpers.md's Decided 3 put off. Asking for
   the proposal is not a decision to build it.
2. **Build it (reopening Decided 3 for the block under test).** The user asked
   for this proposal to be implemented. That reopens
   [cpython_shaped_helpers.md](../cpython_shaped_helpers.md)'s Decided 3 for the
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
5. **The remaining Python callers: subprocess.** For step 3, the Python callers
   outside the ordinary spec checks (the three benches' `bench_calls.py`, the
   two tests, and the two custom `dut_module` programs) write their inputs to
   files and invoke `//ledare/spec/dut:block_under_test` as a subprocess from
   runfiles, matching how `ScriptGenerator` runs the schematic programs. No new
   Python/Rust binding is added; the program's CLI is the interface, gaining one
   input for a changed module of cards without LVS (for diagnostics and the
   Miller OTA sensitivity check).

## Open

None (Open 1 was settled by decision 5 above).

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

- **The recomputations and the twins of step 4's helpers.** Code of step 1's
  crates that computes again what another crate computes, without copying it:
  the places crate's `TypedDeviceCard`, an adapter of a typed card to
  `net_names::Card`; its `extracted_cells`, the capacitor classes' schematic
  cells by extracted cell, which sign-off's symmetry check
  (`report::extracted_cells`) and the extraction tool (extract.rs,
  `extracted_cells`) build too; and the records crate's count of the fingers
  that an estimate of the stress shifts, of typed cards, which the compile
  program counts of its lowered cards
  (ledare/toolbox/ngspice/compile/writer/stress.rs, `fingers`), reading a card's
  first duplicate parameter where the typed-card count reads the last. And the
  twins that no copy came from: the cell's bounding box over a cell tree in the
  drawing (`finishing_records.rs`' `cell_box`, `finishing_cells.rs`' `bounds`,
  which skips an empty child, `row_cells.rs`'), and sign-off's rings, and over
  the wire records that `cell_library::read_library` reads, the sweep's records'
  (`record.rs`' `bounds`, whose move rebuilds the sweep's records' reader); the
  passives' sizes by card in sign-off's symmetry check (`allocation.rs`'
  `sizes`); and nanometres in micrometres in the rows (`instances.rs`' `um`) and
  sign-off's tables, matching check and U-shaped diffusion check. Each could
  read the one implementation, keeping its own treatment of an empty cell, of
  depth and of a duplicate; moving the drawing's or the rows' reruns every
  layout, the extraction tool's every extraction, the compile program's every
  deck's compilation.

- **A channel whose width or height passes `i64::MAX`.** The shared finger
  recognition (ledare/layout/devices/fingers.rs) panics, as `Rect::height` or
  `width` refuses a length past `i64::MAX`, where, of several candidate devices
  that are all dummies, it matches a channel's size against theirs, of a cell
  that `cell_tree` reads, whose channel's ends fit in 64 bits but whose width or
  height doesn't; the fourth review of #295 found it. The drawing, the rows,
  sign-off's checks, Python's `_core` and so today's Python program, and the
  places crate all reach that code, so the port keeps parity: both fail on such
  a cell. No drawing writes such coordinates. Computing the extents in 128 bits
  there rebuilds every reader of `fingers_rust` and reruns every layout.

## Not measured

- **The action's time**, in Python and in Rust. The case above doesn't rest on
  it, and no benefit of time is claimed.
- **Historical (resolved in step 1)**:
  - **A variant's two circuits.** Step 1's parity comparison verified that every
    runnable check's built circuit matched Python's (588 of 588 runnable checks,
    with no variant whose two circuits differed).
  - **The Rust crates' interfaces.** Verified against the canonical hash,
    manifest, parameters, and requirements readers in step 1's program (#308).
  - **Byte equality.** Confirmed byte for byte across all 588 runnable checks in
    step 1 before step 2 switched ordinary checks onto Rust (#313).

## Sources

- ledare/spec/dut/dut.py, block.py, dut.proto, BUILD.bazel;
  ledare/layout/places.py, extracted.py; ledare/sim/stress.py;
  ledare/spec/simulation.bzl (the `LedareBlockUnderTest` action);
  ledare/ledare.bzl (`_spec_check_report`, a variant's shared generator);
  ledare/schematic/procedural/script.py, script.bzl.
- docs/internal/decisions/specs.md, "What only Python builds of a spec check's
  block, ...".
- [cpython_shaped_helpers.md](../cpython_shaped_helpers.md), "Decided", 3, and
  "What waits on the cell model's port"; bazel_sweeps.md, step 3.
