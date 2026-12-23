<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: GPL-3.0-only
-->

# Framework tests

Tests in [`private/`](private/BUILD.bazel) use blocks as realistic specimens to
check Ledare. The dependencies run from these tests to `blocks` to `ledare`.
Visibility enforces that direction (`//blocks:users`). See "Tests of Ledare that
need real blocks are in framework_tests" in
[decisions/blocks.md](../docs/internal/decisions/blocks.md).

The [public API tests](public_api/BUILD.bazel) exercise custom measurement
types, a symbolic macro of the package's own that wraps `ledare_block` and
`ledare_variant`, and standalone public tools/views from a subpackage outside
`//ledare:internal`; real blocks outside `//ledare:internal`
(`//blocks/buck_stage`, `//blocks/current_mirror`, `//blocks/dac_comparator` and
`//blocks/rc_lowpass`) directly guard Ledare's public block-authoring surface.

[`downstream_sweep/`](downstream_sweep/check.sh) is a module that uses Ledare,
which `.bazelignore` keeps out of this workspace's packages, as no test of this
workspace can build another module: `check.sh`, run by hand, makes it from
`project_template/` as the template's quick start does, with Ledare by a
`local_path_override` to the checkout, and builds its block, a copy of the
inverter (`gates`), and a sweep of it from a package of no special name
(`explore`), whose table it reads, builds the parameters of a variant of it in
its own package that sets a field that it doesn't expose and holds the same
variant in `explore` to its refusal, and holds a sweep of it at the package path
and name of one of Ledare's that would place that sweep's child variant to its
refusal.

Tests in [`private/spec_format/`](private/spec_format/BUILD.bazel) exercise
`//ledare/spec/format` on each block's `.bench` and `.spec` files (canonical
text, schema checking, and error diagnostics on malformed edits).

What belongs here, for any block:

- what the lowering completes, or `finish` reports, on a block's layout: the
  orders that `draw` completes, a shield checked in the drawn cell, a replay of
  the routing, the symmetry check's report, an error that Ledare raises for the
  block's parameters;
- a real block's figures with reduced wiring, and a parent's with a child's
  reduced wiring, against those on the full extraction (`private/pex/`);
- the wiring that a simulation leaves out of real blocks' extractions, against
  their cards edited by hand (`wiring_ablation_test`), and the cases that a
  look's `wiring_ablation(...)` makes of them (`wiring_cases_test`);
- that a block's layout draws the same whatever its objects or its diagram's
  labels are called;
- variants of a block's diagram that the block doesn't draw, over its schematic
  and placement, as `current_mirror_case.py`'s m3 collector is, with their DRC,
  LVS and golden;
- a block's diagram cut into subcells, a snapshot that may drift from the
  block's, which the block doesn't draw: `folded_cascode_cut`, a block of this
  package over the folded cascode's schematic and parameters, its diagram cut
  between its tap rows (`folded_cascode_cut.stk`), which the build draws by its
  subcells' chains and checks by its DRC, LVS, sign-off, matching, parasitic
  symmetry and golden, with no spec and so no simulation, and what its cut holds
  that the flat golden can't see, the subcells' pins at the cut and their joins,
  and the one parasitic that its own solve of the input crossing makes differ,
  held to what it was measured at (`folded_cascode_cut_test`);
- a block at a count that its own layout doesn't draw, drawn by a script's array
  of subcells: `current_dac_bits`, the current DAC's schematic and parameters at
  `bits` = 5 (`//blocks/current_dac:current_dac.schi.star`), each bit a call of
  `bit(i)` in one row of cells (`current_dac_bits.stk.star`), its sources'
  precise group split across the slices and the block's own rows, stated in part
  by each slice and whole by the block on gf180mcuD, held by the split group's
  default hold on sky130A, checked as `folded_cascode_cut` is, with no spec as
  the DAC's bench measures three bits; what the slices fall short of beside the
  block's common centroid is in `current_dac_bits_exceptions.txtpb`;
- a block's layout at sizes that no block or variant declares: the size variants
  of the stick diagrams' and of the double tail's procedural layout, each drawn
  from its target's parameters, a variant's where its parameters choose the
  diagram's crossing (`strongarm_four_tracks`), and the procedural layout's
  through its block's reference, `script:` (`double_tail_procedural`)
  (`<layout>_size_variants_golden`, made by `layout_golden_test` with `changes`,
  its golden file in `golden/`), each `ledare.MosfetSize` field with one more
  finger, twice the fingers, each half as wide, or twice the length; and the
  procedural layout's DRC and LVS at the variants that take its routes' other
  sides, and at the block's switches on sky130A, each drawn through
  `ScriptLayout` (`double_tail_procedural_variants_check_test_<pdk>`); and that
  the lowering draws its host's graph the same whatever its objects are called
  (`double_tail_procedural_test`). A block's own golden pins its parameters
  only. See "The stick-diagram and procedural layouts' size variants are
  Ledare's tests, of three changes" in
  [decisions/layout_library.md](../docs/internal/decisions/layout_library.md);
- sweeps of a real block as Bazel targets (`ledare_sweep`), in
  [`private/sweeps/`](private/sweeps/BUILD.bazel), a package of no special name:
  the inverter at its own parameters, whose record's measurements are the
  block's reports', and at a width that no target declares, through layout and
  post-layout simulation of its delay and area tests alone; the OTA without
  layout, of a variant whose layout can't be drawn, and by its own spec and one
  of another limit; each edge between sweeps that builds a block on another,
  refusing its variant on its provider, through an alias and in `ledare_values`
  too; the targets that aren't `testonly` that Bazel refuses it to, a block's
  code through a library, `data`, a filegroup's sources and a genrule's tools,
  its verification, a generated spec and schematic, a variant's parameters and
  values, and a sweep's output file named by its own label; that each sweep
  declares the targets and outputs whose names its variants' are checked
  against; that each sweep's `<sweep>_check` is the only one of its tests that a
  wildcard selects directly, though a suite that isn't `manual` may name
  another, as `private/sweeps/children`'s `stages_children` names a variant's
  children test, and that no target of a sweep's that a wildcard of rules
  reaches draws or simulates (`wildcard.bzl`); and in
  [`private/sweeps/children/`](private/sweeps/children/BUILD.bazel), the buffer
  whose variant widens its second stage, a child's field, of which the sweep
  makes a variant that the buffer's variant places, so that its children test
  passes, and the buffer on sky130A without layout, each variant's circuit-only
  sign-off checked. Two scripts there, run by hand or by the merge train as no
  Bazel test can run a nested build, hold how its reader attributes each failure
  of sweeps under `--keep_going` (`attribution/check.sh`, run as
  `BAZEL_STARTUP_OPTIONS=--host_jvm_args=-Xmx4g framework_tests/private/sweeps/attribution/check.sh --local_resources=cpu=8`,
  covering stand-in failures, a failing multi-key run action on
  `signoff_reports`, a misconfigured check's `LedareSignoffFault`, a broken PDK
  failing `<sweep>_pdk_entry` with keys named by themselves, unlisted and
  unimplemented status entries, and a whole-variant failure while status entries
  build; its fixture is its package's BUILD file for the script's run alone, so
  that no wildcard builds its variants or fails on the broken PDK), and that
  each way to claim a sweep's label that fails when a BUILD file loads is
  refused (`forgeries/check.sh`, in a temporary copy of the checkout);
- what a check's reader makes of a real block's report that no fixture of
  Ledare's is like, as `buck_stage_forward_bias_test` holds the voltage check's
  statements of forward-biased junctions on the buck stage's;
- the stick diagrams of real blocks, each in its block's package, which draws
  from it (`_STICK_FILES`), each read with its block's parameters descriptor and
  PDKs, which print back to themselves and pass every check in each declared
  variant of their blocks, against each variant's circuit from its schematic,
  and the points that their symmetry statements leave without an image, which
  `stick/<block>_unpaired.commented.txt` pins (`stick_diagrams_test`;
  docs/proposals/done/stick.md, "Steps"); and each drawn from its diagram in
  those variants by the harness (stick_layouts.py): its rows placed from the
  declarations that Stick's expansion writes of it after the statements that
  they draw by, its graph expanded, its statements stated, the graph lowered and
  the cell finished, and its cell checked by DRC and LVS
  (`stick_<block>_check_test_<pdk>`), each variant passing or failing as the
  list pins it (stick_layouts_failures.py) and each cell that it lowers held to
  the test's golden; their expansions pinned in `.stkexp` files, without
  lowering (`stick_expansions_golden`); the same expansions, and the same
  declarations, written by the build's actions that draw a block from its
  diagram, run as the actions run them (`stick_chain_test`; stick_blocks.md,
  step 3). Until its block drew from it, each diagram written from its block's
  picture was held to it here, its declarations and what it asked of the
  lowering, which went with the last picture (stick_blocks.md, step 7). A change
  that is meant to change what a variant draws follows the steps in
  stick_layouts_check_test.py's docstring: run the block's check tests, edit the
  variant's entry in the list by hand to what they print, and write the golden
  files with `bazel run //ledare/layout:golden_update -- //framework_tests/...`;
- a block that draws from its own stick diagram as a specimen of what a
  picture's test held on it, as `mirror_bank_stick_test` holds the mirror bank's
  shield, the refusal of a symmetry over part of its array, its derived gaps'
  symmetry and that names don't move what it draws, `buck_stage_stick_test` the
  buck stage's rings, which its parameters choose, and that names don't move
  what it draws, `current_dac_stick_test` the current DAC's rows kept clear, its
  vss widths and its derived gaps' symmetry, `power_switch_stick_test` the power
  switch's widths, a width of the graph and arrays of cuts where its wide wires
  meet, and that names don't move what it draws, `ota_stick_test` the OTA's rows
  and pins, an input's stub refused without its image and its rows kept clear,
  `miller_ota_stick_test` the Miller OTA's frames per PDK, its rows kept clear
  and that names don't move what it draws, `ota_low_offset_stick_test` the
  low-offset OTA's rows and pins, its quads kept clear and that names don't move
  what it draws, `folded_cascode_stick_test` the folded cascode's rows, the gaps
  that its one lowering derives, its crossings' outer tracks mirrored and that
  names don't move what it draws, and `resistor_preamp_stick_test` the
  resistor-load preamplifier's rows, the gaps that its one lowering derives, its
  quad kept clear, its crossings' outer tracks mirrored by the axis and that
  names don't move what it draws;
- what a check's rule writes of a real block that no fixture of Ledare's is
  like: `buffer_children_arguments_test`, the children test's arguments of a
  parent whose children state lifetimes, which its `cooler` reads.

A test here may take an unfinished target as its specimen, through its
`<name>_library`, which no other block can use, as a test here relies on none of
its results: the size variants' goldens take
`//blocks/strongarm:strongarm_four_tracks_library` and
`//blocks/double_tail:double_tail_procedural_library`, whose spec checks leave
their Monte Carlo and gradients out.

A test here that reads a check's report of a block takes it through a testonly
alias in the block's package that only this package sees, as the macros keep
every report private to its block's package: `buck_stage_forward_bias_test`
holds the buck stage's voltage report, with the block's statement of a
forward-biased junction, without it and with a stale one added.

Every block's layout view, `name_<pdk>_view`, is visible to this package, as the
macro declares it: `layout_view_regions_test` reads them all, and holds each
free item, as the lowering placed it, within the region drawn for it.

A test here that reads a block's parameters or requirements depends on the
block's parameters library, `//blocks/<block>:<block>_parameters` (a variant's
is its own, such as `//blocks/current_mirror:current_mirror_ratio1_parameters`),
and calls it, not the block's files: `parameters(process)` and
`requirements(process)` read the block's built `:<block>_<pdk>_parameters` and
`_requirements`, which its targets use, and are typed by its messages:

```python
from blocks.ota import ota_parameters

p = ota_parameters.parameters("gf180mcuD")  # an OtaParameters
```

What doesn't: a block's own tests stay in its package (the targets that
`ledare_block` makes, its bench's test, tests of its own rules and of a
construction that its layout draws), and a test of Ledare that a fixture of
Ledare's own can serve, one that copies no block, stays in `ledare`.

A change to a block's diagram, or to Ledare, can fail a test here that pins what
the diagram means or draws; the change updates the pinned values, saying why,
and `bazel run //ledare/layout:golden_update` writes the golden files here as it
does the blocks'. `//ledare/...` doesn't run these tests: after a change to
Ledare or to a block's diagram, run `bazel test //framework_tests/...` too.
