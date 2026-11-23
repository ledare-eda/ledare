# Proposal: cleanups that building blocks left

Status: a list of steps, none built. Written on 2026-11-23 from the entries of
[framework_feedback.md](framework_feedback.md) that asked for no new feature.
When a step is done, remove it here; git keeps the list's history.

## What belongs here

A step here leaves Ledare's code smaller, in one place rather than two, or
harder to misuse, and adds nothing that an author or a maintainer must learn: no
syntax, no parameter, no tool, no report and no check. One step adds a test, A9,
which replaces a check that is run by hand today, and one, A10, revises a
recorded decision, as the user decided on 2026-11-23. A cleanup that turns out
to need any of the others isn't this proposal's: stop, remove the step, and say
why in the merge request.

None of these is urgent, and none fixes a wrong result. They are worth doing
because each is small and has a clear end.

## Taking a step

- **Confirm it first.** The entries were written over two months, before the
  layout code moved to Rust and the benches and specs became data. Each step was
  checked against the code on 2026-11-23, by the names that it cites and no
  further; six other entries had already been done or no longer described the
  code. If a step no longer applies, remove it.
- **Show that nothing moved**, or say what did. A step that touches a layout or
  a check renders the tables before and after
  ([Rendering the tables](../writing_a_block.md#rendering-the-tables)) and says
  in its merge request that the goldens and the tables are the same, or which
  lines differ and why.
- **Say what reran.** What each group below reruns is expected from where its
  files are used, not measured. The merge request gives the count of solver
  actions (`LedareSimulate`) that ran, which should be none except where a step
  says that a layout may move.
- **Record no decision** unless the step makes a choice that later changes must
  respect (CLAUDE.md, "Recording decisions").

The groups are by what a step reruns, as that is what a step costs:

| Group | Steps | How to run it |
| -- | -- | -- |
| [A](#a-steps-that-stand-alone) | Each reruns tests, or one check's reports | Any order, in parallel, a merge request each |
| [B](#b-one-rerun-of-every-blocks-python-actions) | Each reruns every block's layout or planning actions, with the same bytes out | One merge request, a commit a step, so that main pays the rerun once |
| [C](#c-one-rerun-of-every-layouts-checks) | The cells' bytes change and the metal doesn't | One merge request, as B |
| [D](#d-one-at-a-time) | A layout or a figure may move | One at a time, a merge request each |

## A. Steps that stand alone

- **A1. One helper for a test's fragment of a circuit.** A fixture that needs
  only devices builds a module whose every net is a port, which switches the
  floating-gate check off. `devices` in ledare/layout/rows/testing.py does it
  and says why; 16 other places write the same list of ports inline, as
  `netlist.build(name, [inout(net) for net in netlist.nets])`: nine in
  signoff/matching/matching_test.py, three in layout/fingers_test.py, two in
  signoff/fixtures.py, and one each in signoff/passive_units_test.py and
  layout/cell_rows_test.py. There a reader can't tell a fragment from a fixture
  that is meant to meet the rule. *Step:* a named helper in a testing module of
  ledare/schematic that builds the fragment and says why, which they all call.

- **A2. Judging a voltage report twice gives the same answer.**
  `voltages_reading.as_taken_issues` sets an overridden estimate's items'
  figure, ratio and `over` on the report that it is given, `own_figures` clears
  `over`, and `known_problems` marks what each entry accepts.
  `table.voltages_lines` judges a copy for that reason, and any other caller
  that compares two listings must copy too. *Step:* the measured `over` is kept
  apart from the judged one, so that the passes are idempotent and the copy
  goes. It reruns the tests that carry the checks' reading program, every
  block's, and no action.

- **A3. The conformance test measures voltages through the check's own
  function.** signoff/conformance_test.py calls `supply_findings`,
  `terminal_findings` and `transient_findings` on its fixture's devices (line
  700), as `measure_target` in signoff/voltages/voltages.py calls them on a
  block's, so a change of what they take edits both. *Step:* one function in
  voltages.py that measures devices from readings at given conditions, which
  `measure_target` calls after it reads the pool, and the test with its
  fixture's readings. It reruns the voltage reports, with the same bytes.

- **A4. `_children_of` keeps a child's `LedareBlockInfo` whole.** It copies 14
  of the provider's fields into a struct (ledare/ledare.bzl, line 371), and each
  rule that reads one more field of a child widens the copy. *Step:* the struct
  holds the provider, beside the three things that aren't the provider's
  (`cells`, `circuits`, `symbols`), and each rule reads what it needs. No
  action's command line should change.

- **A5. The macros' loading checks return their problems.** `_processes` and
  `_check_children` (ledare/ledare.bzl, lines 1968 and 2066) call `fail()`,
  which no analysis test can exercise, so their cases and messages are untested.
  *Step:* each returns its problems, the macro fails on them, and Skylib unit
  tests hold the cases.

- **A6. The aggregate suites in a package of their own.** blocks/BUILD.bazel
  defines a `<check>_tests` suite of every block's tests for each check (line
  108), so `//blocks:all`, named for the root package's own tests, runs every
  block's: 1515 tests with it against 834 without, when measured for !380.
  *Step:* the suites in `//blocks/suites`, with docs/writing_a_block.md's
  examples of them. The suites find the blocks with `subpackages`, which is
  relative to their own package, so the move needs another way to list them; if
  that takes a second list of the blocks, drop the step.

- **A7. The sweep's workers: `spawn`, and a default from the machine.**
  ledare/sweep/sweep.py forks its workers (`get_context("fork")`), and Python
  3.12 warns that a fork of a process that holds threads may deadlock the child.
  The run's lock on its output reaches the workers by the fork, and sweep_test
  counts their simulations by a patch that they inherit. `--workers` defaults to
  4 whatever the machine (line 1679): two one-variant sweeps ran 4 simulations
  at a time on a 32-way machine until restarted with `--workers=28` (!304).
  *Step:* every worker's state comes with its task, the context is "spawn", with
  its start's cost measured; and the workers default to the CPUs that the
  variants at once leave.

- **A8. A size-variants golden keeps an error's first paragraph.** The goldens
  in framework_tests/golden (`*_size_variants_golden.txtpb`) keep each refused
  variant's error in full, with the placement's listing. So a change of a
  message's wording moves them with every hash the same: 30 entries of nine
  goldens at !230. *Step:* the golden keeps what can't hold, the error's first
  paragraph, and leaves the listing out.

- **A9. A test holds that no action's program contains judging code.**
  decisions/verification.md's "No action's program contains a test's judging
  code" is held by a cquery that a merge request's author runs by hand, and !281
  broke it without a failure. *Step:* an analysis test over the actions'
  programs, with an aspect that collects their dependencies and fails on any
  library tagged `judges`. No library carries the tag today.

- **A10. The electromigration check's opt-out covers the checks that read its
  pool** (the user's decision of 2026-11-23). Eight checks read one pool of
  simulations: the electromigration check, the voltage check, the resistor
  currents' and their guideline's, the high-voltage wells', the poly currents',
  narrow poly's and the hot carrier check. A block whose spec declares no DC
  state and no activity has nothing to simulate, and opts out of each of them
  that holds something it has, by an `unchecked` entry with a reason in its
  exceptions file. So rc_lowpass and dac_comparator carry six entries each and
  most of Ledare's fixtures five, the same reason in other words: 129 entries in
  about 29 files, and each new check of the pool adds one to each. *Step:* the
  other seven follow the electromigration check's entry, whose reason their
  lines of the sign-off table give, and their 103 entries go; `CHECKS` in
  ledare/listing.bzl says which check's opt-out a check follows. A check of the
  seven needs an opt-out only where the electromigration check does
  (`opt_out_problem` in signoff/pool_reading.py: where nothing declares a DC
  state or an activity, the block has what the check holds, and the PDK answers
  the hazard); confirm that the electromigration test holds its own by the same
  rule. The drops' opt-out, of the symmetry check's pool, stays its own, and
  whether the diode bias check's follows is the step's to settle. The merge
  request revises decisions/verification.md's "The checks that read the
  electromigration check's pool, ... share one pair of rules and their tests one
  verdict on an opt-out, ...".

- **A11. The tests' and the tables' words name the exceptions file.** A target's
  accepted shortfalls and opt-outs moved from its BUILD.bazel to its exceptions
  file ([exceptions_file.md](done/exceptions_file.md)), whose port kept the
  tables' text as it was, to check itself by. So a failing test still says
  "remove it from its BUILD.bazel" (signoff/pool_reading.py), and a table
  "Unchecked, as its BUILD.bazel lists: ..." (signoff/table.py, and two other
  readers, signoff/reading.py and signoff/voltages/voltages_reading.py). *Step:*
  they name the exceptions file. Every table with a listed entry changes, by
  those words alone.

## B. One rerun of every block's Python actions

Each step edits a file that the layout generators or the pools' planners load,
so each alone would rerun every block's layout or planning actions. Their
outputs should be the same bytes, so nothing after them reruns and nothing
simulates. The steps touch different files: several agents can each write one,
on one branch.

- **B1. `variant_origin` loses its `variant` flag.** ledare/parameters.py, line
  422\. It was for `parameters_library`'s parameters at other sizes, which is
  gone, and neither caller (requirements.py, merged_parameters.py) passes it.

- **B2. A block's spec is built from its references in one place.** `_import`,
  which imports a generator or a spec class by `module:name`, is written in
  sweep/sweep.py, signoff/pool.py, signoff/symmetry/check.py,
  signoff/electromigration/main.py, signoff/hot_carriers/hot_carriers_main.py
  and layout/generate.py; the electromigration program adds `_spec_class` and
  `_spec`, which parse the parameters, build the schematic and read the
  requirements, as the others do their own way. *Step:* one module that builds a
  block's spec from its references and files, which each calls.

- **B3. One spatial index and one union-find.** layout/connectivity.py's
  `_Index` and `_Sets`, with which `Layout.finish` finds shorts and opens, and
  signoff/electromigration/shapes.py's `Index` and `Sets` are the same
  structures, rectangles by the squares of a grid and disjoint sets over
  indices. They differ in small ways: `near` gives a set in one and a sorted
  list in the other, and the sets have a size in one and grow in the other.
  circuit/floating.py has a third `_Sets`. *Step:* one module in ledare/layout
  that both import, and floating.py's too if `ledare/circuit` may depend on
  where it goes.

- **B4. A finger carries its source's and drain's diffusion.**
  layout/fingers.py's `Finger` gives its channel and the side that its source is
  on. The electromigration check, which puts each finger's current into its
  source's and drain's diffusion, finds those shapes again (`entering._beside`),
  and must recognise them as the fingers' own code does. *Step:* the finger
  carries the two shapes, and `entering._beside` goes.

- **B5. `measure_entering` is two functions.**
  signoff/electromigration/measure.py records the check's DC states and its
  activities in one function, component by component, and two merge requests
  that each changed one of them conflicted in it (!254, !255). *Step:* a
  function for a DC state's figures and one for an activity's, each taking a
  component's solutions.

- **B6. A check's program run by hand keeps the thread caps.** .bazelrc caps
  BLAS and OpenMP to one thread for tests, and the report actions get the caps
  from their environment, but a check's program run with `bazel run` took up to
  31 threads on a shared machine (!271). Only ledare/sweep/main.py hands its
  command line to `threads.run`. *Step:* the checks' and their tests' main
  modules do too.

- **B7. The layout writer doesn't carry the netlister.** layout/dummies.py
  imports `ledare.sim.netlister` to write a layout's schematic SPICE, so every
  layout action carries the Monte Carlo netlister, and ledare/ledare.bzl gives
  every block's code `//ledare/sim:simulator`, its Python layout generator's too
  (`_FRAMEWORK_DEPS`, line 49). *Step:* the sample dealing moves out of the
  writer's dependencies, and the generators that don't simulate lose the
  simulator.

- **B8. `Furthest` states its tolerance.** The tap distance's search gives a
  ceiling up to `TOLERANCE_NM` above a row's furthest point (layout/taps/taps.py
  and its mirror in taps.rs). A slack taken whole from it failed the same
  measure again by 1 to 3 nm (!291), and decisions/rows.md now leaves the
  tolerance in each reach by hand. *Step:* `Furthest` carries its tolerance
  beside its value, so that whoever derives a slack from it reads both.

- **B9. One function gives a name in the flat netlist.** `_flat_name` is written
  twice, in signoff/electromigration/entering.py from a path and a name and in
  layout/places.py from a finger; both apply `names.inside` over the path's
  instances. *Step:* one function in layout/names.py, which both call. The
  reports keep naming a net inside a child by its path, `XC/M1.d`, which reads
  better than the flat netlist's `XXC.M1.d`.

## C. One rerun of every layout's checks

These change what a cell's file holds, so DRC, LVS, extraction and the sign-off
checks of every layout rerun. The metal is the same, so the extracted netlists,
and with them the simulations, shouldn't.

- **C1. The fill between two pads on one run goes where the wire covers it.**
  `pad_joins` in layout/routing/lowering/realization.rs fills the gap between
  two via pads side by side on a run whatever covers it, as where the run's wire
  is as tall as the pads. The fill between any two shapes of one conductor,
  which follows it in `filled`, would fill each such gap that is open. The loop
  stayed so that no golden moved. *Step:* drop it, after confirming that every
  such pair shares its run's join. The goldens' shapes move; the union of each
  net's metal doesn't.

- **C2. A well carries its net.** `Shape.net` is "" for wells, so the
  high-voltage wells' check finds a well's net from the taps in it, by the layer
  names "tap" and "nwell" that both PDKs happen to use (`TAP` and `WELL` in
  signoff/high_voltage_wells/high_voltage_wells.py), as `_ties` in
  layout/connectivity.py does to find shorts through a well. *Step:* `finish`
  gives each well the net that `_ties` already computes, and the check reads it.
  A net on a well's shape must reach neither the GDS's labels nor the
  extraction.

## D. One at a time

Each of these can move a layout, a message or a figure. Each is a merge request
of its own, which says what moved.

- **D1. One room solver.** layout/routing/lowering/least_gaps.rs finds the
  frames' room by `frames_room` beside `lowest_room`, kept so that every
  one-frame layout's room stayed what it was; a fix in one misses the other.
  *Step:* one solver, a one-frame layout being one frame. It may move one-frame
  rooms' tie-breaks and messages, with the goldens as its check.

- **D2. A strap stack's cuts are drawn from the straps' final shapes.**
  `strap_stack` in layout/devices/mos.rs puts the cuts between two strap layers
  in the pad over the contacts below, before the straps take their extents, and
  `strip_cuts` refills a tap's afterwards, which SKY130's x.18 needed. The rows'
  sources, drains and gate heads draw theirs the first way; nothing finds them
  short today. *Step:* the cuts between two straps are drawn in one place, from
  the final shapes, as many as fit.

- **D3. Stacking keeps a passive row's clearance on its own layer.**
  `passive_gap` in layout/rows/stacking.rs keeps a passive row's clearance from
  the bounding box of the other row's shapes on every layer, where the frames'
  packing and the lowering keep a capacitor's plate's space on the plate's layer
  only. So rows stand 1.2 to 1.4 µm from a capacitor where no rule asks it.
  *Step:* stacking keeps the clearance as the other two do. Every layout with a
  passive row beside another row gets smaller. The old entry's other half, one
  NDMY over capacitor rows nearer than their space, is a feature and not this
  step's.

- **D4. Mirror images' vias are thinned together.** `contact_cuts` in
  layout/routing/lowering/cuts.rs drops a via's furthest cuts until its metal
  keeps its space from what stands beside it. Two vias drawn as mirror images
  with unlike neighbours would keep unlike counts, which only the symmetry test
  would find. *Step:* the vias of a correspondence are thinned to the count that
  both keep. No layout has such a pair today, so none should move.

- **D5. The electromigration check's two thresholds agree.** `FLOOR`, 1 pA
  (signoff/electromigration/entering.py), says when a device draws current, and
  `_ROUNDING`, 1e-9 of a figure (worst.py), when one condition puts more through
  a wire than another. Nothing ties them: a capacitor's DC rounding of 0.1 pA
  moved a figure by 2.7e-9 and changed the condition that a report named (!256).
  Passives' currents under the floor are left out since; a MOSFET's leakage
  under it is still placed. *Step:* every device's current under `FLOOR` counts
  as none, or the rounding is scaled to the net's current.
