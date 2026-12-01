<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: public testonly facades for a block's own tests

Status: proposed on 2026-12-02, for the lead's review. Nothing here is
implemented. It plans how the last six block packages leave `//ledare:internal`
without moving their own tests into `framework_tests`, and how the block tests
that #15 moved there come back.

The figures are of main `840be915a` (2026-12-02), with #22 (`//blocks`,
`//blocks/buffer` and `//blocks/resistor_preamp` out of `INTERNAL`) under
review.

## Why

The drain of `blocks/` out of `//ledare:internal` (#11, #13, #15, #16) met block
tests that use internal targets, and handled them in two ways:

- **#16 kept them in their blocks.** It added a public `testonly` facade,
  `//ledare/spec/measurements/testing`, that exposes what a measurement type's
  unit test needs without exposing the simulator, the PDK internals or the deck
  compiler. A downstream project can write the same tests.
- **#15 moved them out.** It moved 18 layout and check tests into
  `framework_tests/private/block_layouts` and reworded "Tests of Ledare that
  need real blocks are in framework_tests" in decisions/blocks.md so that tests
  that use Ledare's internal drawers live there "so `blocks/` stays outside
  `//ledare:internal`". #21, now closed, did the same for the bench tests and
  study tools of six blocks.

The second way misplaces the tests. By their own docstrings, #15's tests check
the block: that each port has a pin, that the diagram refuses finger counts that
it isn't written for, where the StrongARM's outputs cross, over which range the
buffer's stages join. Most of their docstrings end "The tests of Ledare that use
the diagram are in framework_tests", setting themselves apart from the very
package that now holds them. framework_tests/README.md still says that "a
block's own tests stay in its package (... tests of its own rules and of a
construction that its layout draws)". The same is true of #21's bench tests,
which check a block's bench, its offset under gradients, its reset history and
its coupling after extraction.

The cause is a gap in the public API, not in where tests go. A block's author
can declare a block with public macros but can't write a test that runs its
bench beyond its spec, or draws its layout at parameters that no target
declares, without `data_run`, the device-under-test helpers and the diagram
drawers, all internal. docs/measurement_types.md already tells readers to use
`data_run` for such tests, which a downstream project can't do. This repository
is where the gap shows first.

## The rule

**Where a test lives follows what it tests, not what it imports.** A test of a
block's own rules, bench or construction lives in the block's package. A test of
Ledare that takes a real block as its specimen lives in `framework_tests`. When
a block's test needs something internal, Ledare grows a public `testonly` facade
for it, as #16 did, rather than the test moving. A facade exposes concepts that
a block's author needs (run the bench as the spec calls it; draw the layout at
these parameters; read the drawn cell), not the internal modules behind them.

## What goes where

Every test and tool that the drain has met, by what it tests. "Bench" and
"layout" name the facade that it would use (below).

| Test or tool | Tests | Goes to | Uses |
| -- | -- | -- | -- |
| `current_dac_bench_test`, `strongarm_bench_test`, `mirror_bank_bench_test` | the block's bench, its fixtures at a finer step, skewed edges, other samples | its block | bench (and #16's for the DAC's decoded samples) |
| `strongarm_offsets_test`, `double_tail_offsets_test` | the block's offset under gradients against its decisions | its block | bench, with gradients |
| `strongarm_history_test`, `double_tail_sky130A_coupling_test` | the block after extraction: reset history, coupling | its block | bench, on the extracted block |
| `ota_gradient_test` | the low-offset OTA's quads against a plain pair | its block | bench, with gradients and the drawn places |
| `bench_calls.py` (current DAC, double tail, StrongARM) | helpers of the above | its block, much shorter | bench |
| `ota_sweep_data_test` | Ledare's sweep on a real block | `framework_tests/private` | internal, unchanged |
| #15's other 15 layout tests (all of `block_layouts` but the three rows below) | the block's diagram or script: pins, refusals, widths, crossings, grids | its block | layout |
| `double_tail_procedural_layout_test` | the block's script, and that the host's run in a test's process writes what its actions wrote | split: the host's consistency to `framework_tests/private`, the rest to the block | layout |
| `inverter_guideline_drc_arguments_test` | the arguments that `ledare_block` writes for a listed guideline | stays in `framework_tests/private` | internal |
| `strongarm_intents_test` | the StrongARM's intentional output-load exceptions against its symmetry report | its block | layout (the symmetry report) |
| #13's spec-format tests | the format checker's refusals, on real files; and each file's canonical text and check | stay in `framework_tests/private/spec_format`: the build and `format.check` already check each block's files | internal |
| characterization tools (current DAC, StrongARM), `double_tail_inspection`, the Miller OTA's `sky130_passive_sweep` and `sky130_overlap_sensitivity`, and their unit tests | nothing of Ledare: each is a block's own analysis | [open question 1](#open-questions) | extraction, parasitics, SPICE editing, routing inspection, `ledare.sweep` |

## The bench facade

`//ledare/spec/testing`, a public `testonly` `py_library`, for a block's test
that runs its bench's instances as its spec's tests call them. The survey of the
tests above gives what it needs:

- **The block under test.** `under_test(...)` builds what the runner reads of a
  block on a PDK: its schematic, or its extracted netlist with a passing LVS
  report, at its requirements, with Ledare's estimates of the mismatch that the
  PDK's models don't draw, and optionally its drawn cell for the places that
  gradients read and its recorded stress. Today the tests assemble this from
  `dut.block_under_test`, `mismatch_estimates.load`, `stress_estimates`,
  `dut.block.read_cell`, `with_stress` and `extracted.from_files`; each block's
  `bench_calls.py` is mostly this assembly.
- **The spec's calls.** `spec(path)` reads a spec of data.
  `call(spec, block, test, pdk, ...)` and `calls(...)` give a test's planned
  calls at a condition, `with_parameters` and `parameters_of` change and read a
  call's parameters, and `measured(...)` runs one alone and returns its result.
  These wrap `data_run`'s functions of the same names and the spec-of-data
  proto.
- **Conditions and gradients.** `Condition` and `nominal`, and the gradient
  types that an offsets test applies (`Gradient`, `Parameter`, `Polarity`,
  `Place`, `Places`), with the spec's default gradients. These wrap
  `ledare.spec.conditions`, `ledare.sim.gradient` and two constants of
  `ledare.spec.spec`.
- **Parallel conditions.** The offsets tests map conditions over workers inside
  a Bazel CPU reservation (`parallel_py_test` and `map_conditions`). Either the
  facade re-exports `map_conditions` and `parallel.bzl` becomes public, or the
  tests use plain shards. [Open question 3](#open-questions).

It exposes no runner internals, preparation protos, deck compiler or simulator
session cache. A test that needs a decoded raw sample, as the DAC's bench test
does, uses #16's facade for that part.

## The layout facade

`//ledare/layout/testing`, a public `testonly` `py_library`, for a block's test
that draws its layout in the test's process at parameters that no target
declares, or reads the cell that its layout action drew:

- **Drawing.** `draw_diagram(...)` draws a block's stick diagram, and
  `draw_script(...)` its procedural layout, at given parameters and PDK, and
  return the drawn layout (its cell, and the rows that it declared and placed).
  They wrap `DiagramLayout` and `ScriptLayout`. The library carries Stick's
  programs and the drawing program as its own data, so a test no longer passes
  five `--stick-*`/`--draw` arguments; it names the block's diagram, its
  parameters descriptors and its schematic generator.
- **Refusals.** The error types that a test asserts: the diagram's refusal, a
  layout error, the drawing's refusal.
- **Reading cells.** `read_cell(path)` reads a drawn `cells.binpb` into a cell
  that tests query (pins, fingers against the schematic's package, rectangles,
  tech), wrapping `ledare.layout.cell`, `ledare.layout.fingers`,
  `ledare.layout.geometry` and the cell proto.
- **Parents.** Drawing a parent diagram over a block's drawn cell (the
  resistor-load preamplifier's and the divider's parent tests), wrapping
  `child_cells`, and `schematic_script` for a script parent.
- **Reports.** The symmetry report that the StrongARM's intents test reads and
  the measurement of the inverter's well distance, if those tests keep reading
  them in process rather than from the block's own sign-off report.

## The block tools

The characterization tools, the double tail's inspection and the Miller OTA's
passive-corner sweep and overlap sensitivity aren't tests. Each is a block's own
analysis, run by `bazel run`, and each reaches far into Ledare: extraction,
parasitic capacitances, SPICE editing for diagnostic copies, routing inspection,
`ledare.sweep`'s internals. A facade wide enough for them would make most of
Ledare public.

Recommended: a top-level `studies/<block>/` package for each, in `INTERNAL`,
with a README that says what it is (a block's analysis tools that need Ledare's
internals) and a decision that no test of a block or of Ledare goes there. It
keeps `blocks/` free of internal dependencies and `framework_tests` free of
things that aren't tests of Ledare. The `bazel run` labels in the block READMEs
change once.

## Steps

Each step is one PR, ready to merge on its own.

1. **The bench facade**, with a test of it in `framework_tests/public_api`, and
   the bench tests and `bench_calls.py` of the six blocks ported to it in their
   blocks. Measure each ported test's figures against main before the port, as
   #16 did. `ota_sweep_data_test` moves to `framework_tests/private`.
2. **The block tools** to `studies/` (or as open question 1 decides), with the
   READMEs' `bazel run` labels. After steps 1 and 2, current_dac, mirror_bank,
   ota and miller_ota leave `INTERNAL`.
3. **The layout facade**, with its public-API test, and #15's block tests moved
   back into their blocks on it, `double_tail_procedural_layout_test` split. The
   double tail and the StrongARM leave `INTERNAL`, which then names no package
   under `//blocks`.
4. **The decisions.** "Tests of Ledare that need real blocks are in
   framework_tests" in decisions/blocks.md gets back its rule that a block's own
   tests stay in its package, now with "a block's test that needs Ledare's
   internals uses a public testonly facade". The public-surface entry lists the
   two facades. framework_tests/README.md drops block_layouts. The
   measurement-types guide's paragraph on measuring beyond a spec names the
   bench facade instead of `data_run`. Parts of this land with each step.

No step re-adds a block to `INTERNAL`: a test moves back only after its facade
exists.

## Rejected

- **Moving block tests into `framework_tests`** (#15, #21). It misdescribes
  them, contradicts the README, and leaves a downstream project with no way to
  write the same tests.
- **Making the internal targets public as they are** (`data_run`,
  `dut.block_under_test`, `DiagramLayout`, ...). Their signatures carry the
  runner's and the drawers' internals (eighteen arguments for the block under
  test, the Stick and drawing programs' paths for a diagram), which would freeze
  them.
- **Keeping the six blocks in `INTERNAL`.** They would no longer check Ledare's
  public surface, which is the point of the drain.
- **Declaring a variant for each size that a layout test draws.** Each variant
  runs a block's whole suite, simulations and checks, for a test that only needs
  the drawn cell.
- **Per-block macro targets in place of the facades** (`<block>_bench_testing`
  made by `ledare_block`, bundling the block's spec, parameters and cells). They
  could come later as a convenience over the facades, but the facades are what a
  downstream test needs first. [Open question 2](#open-questions).

## Open questions

1. **Where the block tools go:** a top-level `studies/` in `INTERNAL`
   (recommended), `framework_tests/private/block_studies` with a decision that
   says plainly they aren't tests, or their blocks with the facades widened to
   cover them.
2. **Per-block macro targets:** should `ledare_block` also make a `testonly`
   target that bundles a block's spec of data, parameters and drawn cells for
   the facades, so a test needs no `data` or `env` of its own?
3. **Parallel conditions:** make `parallel_py_test` and `map_conditions` public
   as testing utilities, or run the offsets tests' conditions in plain shards?
4. **The order:** bench first (more tests, and the guide's paragraph is wrong
   today), or layout first (#15's tests are already merged in the wrong place)?
