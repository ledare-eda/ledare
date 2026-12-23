<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: blocks

Rules that every block's design follows ("All blocks"), then decisions that one
block's design needed. A block's README has more of its measurements and
alternatives.

For a block change, start with [All blocks](#all-blocks) and the block's own
section if it has one. Read the entries that govern the edit.
[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## All blocks

**Reusable framework logic and tools live in `ledare`; `blocks` contains block
implementations and their project configuration.** Ledare is a library for other
projects too. A project's BUILD targets may select its blocks and call Ledare's
tools, but those tools and their tests belong in Ledare and accept the caller's
target patterns. *Rejected:* framework algorithms in an example block package,
or a reusable tool that assumes all blocks live under `blocks`.

**Ledare is a Bazel module that other projects use, so none of its tools, rules,
macros, visibility or checks names or requires this repository's own
conventions: its `scratch/`, its `//blocks/...`, its `.bazelrc` or its CI.** Its
docs may use them in examples, as this repository's, and `project_template/`
holds what a project that adopts Ledare sets. A project that uses Ledare has its
own packages, its own `.bazelrc` and its own way of building, and may have no
git-ignored `scratch/` and no `blocks/`. So a rule that lets a target in
`scratch/` do what others may not, a tool whose default target pattern is
`//blocks/...`, or a check that holds only because this repository's `.bazelrc`
sets a flag, works here and fails there, or holds here and not there, silently.

What Ledare asks of a build's settings is of two kinds, which
`project_template/.bazelrc` marks, each with what it needs of the project's
MODULE.bazel, and this repository's `.bazelrc` carries both:

- **A setting that Ledare's module needs to load,** marked required, as
  `--experimental_isolated_extension_usages` for the isolated extension usages
  of its MODULE.bazel. Ledare adds one only where no design without it does what
  Ledare needs, and says so beside it.
- **Any other setting,** an optimization or a check of the project's own, which
  Ledare works without, at worst without what it buys, as path mapping for
  sessions keyed by their requests (proposals/done/bazel_sweeps.md). No result
  of Ledare's depends on one.

A tool takes the caller's target patterns (above). A mechanism that Ledare needs
of a package, as that no block may use a sweep's variants, is a property of the
targets that the package declares, not of its path. No change adds a name of
this repository's packages to Ledare; those that Ledare has (`INTERNAL` and
`INTERNAL_BLOCKS` in ledare/internal.bzl, `_UNFINISHED_USERS` in ledare.bzl, and
visibility lists that name `//scratch/...`) are for this repository's own
packages, and go as Ledare is packaged as a module. *Rejected:* a convention
required of every user, as a `scratch/` package that Ledare treats otherwise (a
project's layout is its own, and a requirement that only this repository meets
fails every other's build, or holds a check there to nothing); and a result that
depends on an optional setting, which a project without it would get otherwise,
silently.

**Block macros bind their own dependencies in Ledare's repository.** Use
`Label(...)` in the defining `.bzl` file for framework targets and Ledare's
external dependencies. Where an argument embeds a path expansion, use the same
label as the dependency. A label string supplied by the caller, or naming a
target declared beside the block, resolves in the caller's package. Bare
framework label strings in macro calls were rejected because they resolve in the
calling BUILD file and can select a target of the same name in another
repository.

**Internal framework targets default to `//ledare:internal`, and Ledare's public
surface is explicitly `//visibility:public`.** Packages under `ledare/` set
`default_visibility = ["//ledare:internal"]` (defined in `ledare/internal.bzl`
as `INTERNAL` for `.bzl` load `visibility()`). That keeps `third_party/drc/`
independent of Ledare and keeps `framework_tests/public_api/` outside internal
visibility so in-repo tests exercise the same visibility boundary as downstream
Bazel modules. The public surface — block-authoring and PDK macros
(`//ledare:ledare.bzl`, `//ledare:pdk.bzl`, `//ledare:values.bzl`,
`//ledare/layout/stick/frontend:stick.bzl`, `//ledare/spec/runner:runner.bzl`,
`//ledare/tables:tables.bzl`, `//ledare/layout/golden:spdx.bzl`), formatting and
lint macros (`//ledare/format:defs.bzl`), measurement macros and built-in
library (`//ledare/spec/measurements:measurement.bzl`,
`//ledare/spec/measurements/library/...`), block protos, user CLI tools and
views, what a project's table writer uses (`//ledare/tables:table_file`, and
`//ledare/layout:golden_py_pb2` to read its blocks' layout goldens), and the
targets that public legacy macros pass through public rule attributes — is
marked `//visibility:public` (`visibility("public")` on public `.bzl` files).

`ledare_block` and `ledare_variant` are Bazel symbolic macros, `macro(...)`,
with no legacy wrapper (the user's decision of 2026-12-02;
proposals/done/symbolic_block_macros.md, step 9). Each attribute is typed and
none is configurable, as the macros read each to choose their targets, so Bazel
refuses a value of another type before the implementation runs, which checks
what a type can't say (ledare/block_attributes.bzl, ledare/layout_file.bzl and
`schematic_problems`), and a label reaches it as a `Label` of the calling
package. Every target that they make states its visibility, those that their
helpers and other `.bzl` files' rules make for them too, with the calling
package in it (the proposal's step 8): one that took its package's default takes
`native.package_default_visibility()`, `name` and what other packages may name
beside it the macros' `visibility`, which Bazel gives with the calling package
in it, and as the package's default where the BUILD file gives none, and every
other what it stated with the calling package,
`native.package_relative_label(":__pkg__")`, so that a `//visibility:private`
target is the calling package's, and a stated list (an unfinished target's
`name_library`'s `_UNFINISHED_USERS`, the grants to `//framework_tests/private`
and the facts' to `//ledare`) gains it (`_private` and `_package_default` in
ledare.bzl). A legacy macro's target was visible to its own package whatever it
stated, and a symbolic macro's is visible to what it states alone and to the
package that defines the macro, so the conversion kept each target's visibility
exactly (the user's decision of 2026-12-02), as steps 8 and 9 showed: every rule
of the two macros' has the visibility that it had, its stated list or its
package's default, with its own package, and each is named `name` or `name_...`.
The exception in this repository is a block's layout file: the macros export no
source file (`native.exports_files` of the layout and of `srcs` went in step 8,
as a symbolic macro can't export a file that its name doesn't prefix), so the
file takes its package's default, as the block's other files do, which the user
accepted after step 8's review ("A block's layout is its stick diagram or its
procedural layout, ...", below). No block here has `srcs`; a project's block
that has them finds them at its package's default too.

What the conversion gives is that //ledare's package sees every target that the
macros make, in any package, where a legacy macro's targets were what they
stated and their package's alone. A block's targets name another block's by
labels that they derive from a child's or a variant's block's label, which Bazel
checks from //ledare, where the macros are defined: a child's `name_schematic`,
`name_schematic_circuits`, `name_cells` and `name_schematic_views`, and a
variant's or sweep's block's `name_facts`, `name_schematic` and
`name_measurement_types` (unfinished and no-spec blocks alias
`name_library_facts` to `name_facts`). So a hand-written alias of one of those,
which a BUILD file declares where it names an alias as a child or as a variant's
or sweep's block, grants `//ledare:__pkg__` its visibility
(ledare/tests/parameters_view_test's `leaf_alias_schematic` and
`leaf_alias_schematic_circuits`; docs/writing_a_block.md, "Blocks of blocks"),
as a measurement type's `name_library` and a target's `name_facts` grant it
theirs. And a framework target that only the macros bind can be tightened to
//ledare alone, and a generated target that no BUILD file names needs no
visibility of its own, which comes after (the proposal's "Visibility"). A
symbolic macro of a project's own can call them, as a sweep's will
(proposals/done/bazel_sweeps.md; framework_tests/public_api's `wrapped_block`);
under one, `native.package_default_visibility()` is still the BUILD file's
package's, so the targets that take it export what the wrapper may leave
private, which the user accepts for a sweep, whose targets are scratch (the
proposal's "The user's decisions", 14). `ledare_look` is a symbolic macro
defined in //ledare too, in a file of its own beside ledare.bzl,
ledare/look.bzl, which other packages load through //ledare/spec/look:look.bzl,
as a sweep's macro through //ledare/sweep:sweep.bzl (proposals/done/looks.md,
step 3): a look's `<name>_check` names its block's pools, private to the block's
package, by labels that it derives from the block's and the PDK's names, by the
functions of ledare/block_targets.bzl that ledare.bzl declares them by, of an
unfinished block's `<name>_library` from `<name>` ("A target whose name ends in
`_library` is ...", below), which Bazel checks from //ledare, and a look's pool
of its own names so what it takes of the block, its circuit from its schematic,
its `<name>_block_under_test_files` and after layout its layout, its extraction
and its LVS report (step 8); the block's own label, which the look's BUILD file
passes, it checks from that file's package, which the block's visibility grants
(ledare/tests/look_test, whose analysis test holds that its look reaches a pool
that a target of its own can't). Its `<name>_python` (step 5) is a `py_binary`
that it declares beside the look's rules, of a main that a rule of its own
writes, its dependency on the look's Python named by `Label`, which Bazel checks
from //ledare too. Every target of a look's is `testonly`, and `<name>_check`,
its one test that isn't `manual`, reads of the block's pools their providers at
analysis, its pool after layout's where the look is after layout and reads a
test or plans a pool of its own, so that a block without a layout fails to build
it, naming the pool, and of its spec pool before layout the block under test as
it is before its children's forms are spliced into it, which plans nothing and
draws nothing (decisions/specs.md, "A look's check holds it to the bench and the
spec of its block, ..."). *Rejected:* making `//ledare:internal` itself
`//visibility:public` (would expose every internal helper, test fixture and
implementation detail, let `third_party/drc/` depend on Ledare, and remove
`framework_tests/public_api/`'s visibility boundary); keeping `ledare_block` and
`ledare_variant` legacy macros, as they were until the proposal's step 9 (a
legacy macro's targets are its package's, so every framework target that the
macros bound had to be public and none that they made could be hidden; a
symbolic macro can't call one that looks the package over or registers a
finalizer, as a sweep's must; and its arguments were checked by hand-written
type checks; it was the only way while the macros relied on what a symbolic
macro refuses, Starlark `struct` arguments, which `spec_of_data` and
`simulation_schedule` were until `ledare_verification` and `simulation_stages`
replaced them, `native.existing_rule`, `native.exports_files`, `native.glob`,
and package test suites whose names the block's doesn't prefix, which the
proposal's steps 4 to 8 removed); a legacy wrapper around a symbolic core (no
BUILD file would change, but the public symbol would stay a legacy macro, which
a symbolic macro can call only where it neither looks the package over nor
registers a finalizer); converting one macro first (a symbolic variant can't
name a legacy block's targets by a derived label, which Bazel checks from
//ledare, where the legacy block's private targets aren't visible); tightening
the macros' targets as they are converted (a target that a BUILD file names
would become invisible only where it is used, which is the conversion's risk; it
comes after, as the proposal's "Visibility" says).

**A block is its schematic, bench and spec, and its layout once drawn.** Its
schematic is a file, a drawing, `<block>.schi`, or a script,
`<block>.schi.star`, of which the block's rule writes its generator file ("A
block's schematic is a file: ..."); its bench and spec are `<block>.bench` and
`<spec>.spec`, data (specs.md, "A bench file is `<block>.bench` and a spec file
`<spec>.spec`, ..."), as every block's are since its port, where they were
`<block>_bench.py` and `<block>_spec.py`; and its layout is `<block>.stk`, its
stick diagram, or `<block>.stk.star`, its procedural layout; with their tests,
beside the proto of its parameters and requirements and their files
(`parameters/`, `requirements/`). A second block of a package that lays out the
first's schematic another way, as `double_tail_procedural` lays out the double
tail's, names its layout for the schematic: `double_tail.stk.star`, beside
`double_tail.stk`, since the extension tells the layouts apart (the user's
decision of 2026-11-20; rejected: the file named for its block,
`double_tail_procedural.stk.star`, whose suffix says again what `.star` says).
Ledare accepts a block with only a schematic, a bench and a spec (`ledare_block`
without `layout`, and its variants with `layout = False`), which is useful work,
though not silicon-ready: it has the checks before layout and the circuit-only
sign-off of its circuit from its schematic (signoff.md, "A target without a
layout has a circuit-only sign-off, ..."), its sweep draws no layout, and its
spec bounds its power, and its area once it has a layout (specs.md); the blocks
in blocks have layouts, as examples. A block with a layout places its children's
cells, as their own tests check them, so each of its children has a layout too:
its parameters, which every target of it reads, fail to build, naming the child
and both fixes (a layout for the child, or none for the parent), for one
without. A block that keeps another layout, its circuit drawn another way, keeps
it as a technique that its layout's parameters choose, an enum (the StrongARM's
`output_crossing`), which a sweep can vary, and checks it as a `ledare_variant`
that chooses it, whose whole suite runs, as "A block at other sizes, or for
another use, is a variant of it; ..." (schematics.md) takes a layout that the
block's layout draws. A layout of another kind than the block's, a procedural
layout beside its stick diagram, is a block of its own over the same schematic,
spec and parameters' message, as a block's layout is one kind (the double tail's
and the voltage divider's, "The double tail's procedural layout is a block of
its own, ..."). Its layout is one file, its diagram or its script, which holds
each technique that its parameters choose. A variant may leave its spec's Monte
Carlo and gradients unsimulated, which marks it unfinished (specs.md, "A target
may leave its spec's tests of Monte Carlo samples ..."), and states its block's
schedule where it isn't Ledare's default (`simulation_stages`; "A variant is
made from its block's target, ..."). The tests are a file per layout file, the
alternative's beside the default's where they are written against them, as the
StrongARM's are. A variant of its parameters that the block qualifies is a
`ledare_variant` with parameters of its own that runs the whole spec, as the
current mirror's are, and a sweep explores the rest. Another module needs a
reason that these files can't meet. A layout that a better one replaces goes,
with its comparisons: git keeps them. The blocks are examples of the API as well
as its tests, and a new block copies their shape. *Rejected:* a picture module
beside the layout, which splits one layout over two files and belongs to no
layout; layout cases and check tests of a block's own, which a variant with the
spec replaces; another layout that a block keeps checked by tests of its own,
`layout_golden_test` given its generator, `layout_matching_test`, DRC and LVS
tests in the block's package and in the original `layout_signoff_test`, as it
was (each check was added one at a time, so the sign-off checks' was missing
until the original sign-off test, each drew the layout again, four times, and
the checks that a variant gets, the electromigration test and the spec after
layout among them, found what those didn't: the divider's construction over
GF180MCU's limits, the four tracks over the block's ceiling on the clock's
coupling; the user, 2026-10-31: "I see those alternative layouts as legit blocks
still, it's strange to introduce alternative APIs for them"); a `ledare_block`
of its own for each (a layout generator of its own, the use's requirements
written again, and a technique that no sweep of the block can choose), of a
layout that the block's layout draws; a layout generator per alternative, named
by a variant (a variant draws its block's layout, which is what keeps it the
block's); keeping a replaced layout to compare against; requiring a layout, as
commit 93dec1937 did of a variant's block (work before layout is useful); a
parent with a layout that draws a child without one itself, or leaves the error
to its matching test (the cell would be one that no test of the child's draws,
and the matching test's "place it as a child's target draws it" points at
another fix).

**A block's default layout is a stick diagram wherever a diagram can state it,
and a procedural layout the complement where a diagram can't state a
construction.** Each block draws from its stick diagram wherever the language
can state its layout, so that the blocks prove, through DRC, LVS and their
specs, that the language is expressive enough to draw real layouts, and show
where it isn't, as gaps for it to close (proposals/done/stick_blocks.md; Stick's
open questions in proposals/done/stick.md). Routing pictures in a block's
`<block>_layout.py` were the default until the diagrams replaced them, and went
(proposals/done/routing_pictures.md; stick_blocks.md, steps 5 and 7). A diagram
is also a layout that its reader can see, which people and agents read and
write. A construction in code, a procedural layout, a script that builds the
same IR by a program (routing.md, "Procedural layouts"; its Python API,
`Design`, deleted at proposals/done/procedural_layouts.md's step 8), is a
complement for what a diagram can't state, and two blocks' constructions are its
examples, each a block of its own beside the block that its diagram draws
(proposals/done/procedural_layouts.md, steps 5 and 6): the double tail's, for
complex routes that depend on the parameters, `double_tail_procedural` (step
6b), and the voltage divider's, small, on the terminals of a row of resistors,
`voltage_divider_procedural` (step 5b). A block's layout is one kind. A block
that a diagram can't draw yet is drawn by a script; once a diagram can, the
diagram becomes its default. *Rejected:* constructions in code as the defaults
wherever they already pass (the language would be proven only on the blocks that
happened to be ported, and the same routing takes many more lines that no reader
takes in at a glance: the double tail's some 450 against the three pictures of
26 lines that its diagram replaced, the mirror bank's some 300 against a picture
of 37); more examples in code than these two (another would be a second
construction of what a diagram draws, kept and checked beside it, showing
nothing of the API that these two don't).

**Every use of a block depends on a declared target, whose whole suite runs at
that use's parameters and requirements.** A use is an instance of a block in
another block's schematic, layout or bench: a parent names the block's target,
or a variant of it at the sizes that it needs and with the requirements of its
use (`ledare_variant`), as a child, and its `name_<pdk>_children` test fails for
another block's module at parameters that no child has (schematics.md, "A parent
names its children's targets, ..."), as its matching test does for a cell of
another block's code that no test of its own checks (signoff.md, "A cell placed
that another block's code made ..."). So every cell placed is one whose own
spec, layout and checks pass at those parameters, before and after layout, and
its spec holds it to the use's conditions and limits: the buffer's second stage,
three times the inverter, is drawn by no test of the inverter's, and fails the
inverter's energy budget, which is for 10 fF, where it drives 100 fF. A module
made by the parent's own code (an array's unit cell) is the parent's, which its
tests check; sweeps, searches, scratch code and tests that draw a block at other
sizes to check its layout generator aren't uses, and a sweep's winner becomes a
target. It is a guideline: a package could bypass `children` with a plain
`py_library`, which isn't the intended use. The parent judges whether a target's
requirements cover its use, and says why in a comment beside its `children`,
with what settles it: the use and its conditions are the parent's, and the
comment stands where a reviewer reads the choice of target. The buffer's first
stage drives 15.8 fF on gf180mcuD, against the inverter's 10 fF, and is the
inverter's own target, as at that load it meets the inverter's energy budget
too, and the inverter's delay rule applied there, a quarter over what the stage
takes, as the inverter's limit is at 10 fF; its second stage is `inverter_x3`,
with the buffer's load and limits of its own there. Of what a use requires, the
children test checks one thing itself: that each child's lifetime is no cooler
than the parent's, and covers its supplies where it joins them (specs.md, "A
child's use runs no cooler than its parent's, ..."), as a die has one
temperature. *Rejected:* a qualified grid of a block's parameters, as for a
pcell (most points sizes that nobody uses, at a whole suite each, and nothing
between the points checked); composition with unqualified child parameters, as
it was (no test of the child draws the cell placed, and the parent's spec checks
the parent's conditions, not the child's); running a child's spec at the sizes
that a parent gives it, by the parent's opt-in per test (the child's limits
assume its own load; a variant states the use's); a variant for every use whose
conditions differ from its target's (a whole suite again for a cell that the
target's own tests check, at conditions that differ in nearly every parent); the
judgement in the child's requirement files (the child would name its parents'
uses, and change with each of them).

**Tests of Ledare that need real blocks are in framework_tests.** A block's
package holds what a production block would have: the tests that `ledare_block`
makes (the spec before and after layout, DRC, LVS, matching, parasitic symmetry,
optional golden, parameters and purity), its bench's test, tests of its own
rules (the mirror bank's refusal of other than four reference fingers) and of a
construction that its layout draws, its variants, an alternative layout's among
them, its custom measurement types, and its author's tools (render, sweep,
characterize). A block's own test or tool that needs Ledare's internal targets
stays in its package, and its block stays in `INTERNAL_BLOCKS`
(`ledare/internal.bzl`). A test checks a block or Ledare whatever it imports, so
it moves to `framework_tests` only if it tests Ledare. A test that checks Ledare
with a block as a realistic specimen is in `framework_tests`: what the lowering
completes or `finish` reports on it, an error that Ledare raises for it, that
names don't move what it draws, a diagram of the test's own over its schematic
and placement (the current mirror's m3 collector, its diagram changed in
memory), its layouts at sizes that no block declares (the golden of the
stick-diagram and procedural layouts' size variants, and the DRC and LVS of the
double tail's procedural layout at the variants that take its routes' other
sides; layout_library.md, "The stick-diagram and procedural layouts' size
variants are Ledare's tests, of three changes"), a sweep of it. Where a fixture
of Ledare's own that copies no block serves (the Stick cases' crossings, the
routing IR's units), the test stays in Ledare. Standalone fixture block packages
live under `ledare/tests/` to keep the framework's top-level directory focused
on its implementation. The one narrow exception is
`framework_tests/public_api/`, which verifies declaring, purity-checking and
running custom measurement types, wrapping `ledare_block` and `ledare_variant`
in a symbolic macro of its own, and accessing standalone public CLI tools/views
through Ledare's public surface alone. It sits outside `//ledare:internal` and
`measurement.bzl`'s `_FRAMEWORK`. Real blocks outside `//ledare:internal`
(`//blocks/buck_stage`, `//blocks/current_mirror`, `//blocks/dac_comparator` and
`//blocks/rc_lowpass`, which aren't in `INTERNAL_BLOCKS` in
`ledare/internal.bzl`, and `//blocks` itself) directly guard Ledare's public
block-authoring visibility. Internal visibility grants access to
`//framework_tests/private/...` so `public_api` exercises the same visibility as
outside callers. The dependencies run from `framework_tests/private` to `blocks`
to `ledare`, tests included. A block's package gives its targets the visibility
of `//blocks:users` (`//blocks/...`, `//framework_tests/private/...` and
`//scratch/...`), and `framework_tests/private`'s are private, so the build
refuses a dependency the other way. An unfinished target's `name_library`, which
no other block can use, is visible here too, as these tests rely on none of a
block's results (signoff.md, "A block that lists what a foundry or its use
rejects is unfinished, ..."). So the blocks stay examples of production blocks,
and Ledare's tests stay independent of them. A change to a block's diagram, or
to Ledare, can then fail a framework test that pins what the diagram means,
which the change updates. *Rejected:* tests in Ledare that depend on blocks, as
`ledare/sweep`'s `sweep_inverter_test` did (a block's change would fail Ledare's
tests, and Ledare would depend on what it is the framework of); a block's own
tests in `framework_tests` because they import Ledare's internals, so that the
block can leave `INTERNAL`, as commit 97db2ee82 did until its revert (they would
read as tests of Ledare, and a downstream project still couldn't write them);
framework tests in the blocks' packages (a block would carry tests that a
production block wouldn't, and an example would read as a test of the
framework); fixtures in Ledare that copy a block's schematic, parameters,
picture or placement, as the current mirror's did (commit aa2864437): the copy
drifts from the block, so the framework is tested on a specimen that no block
draws; the package inside `blocks` (it would read as a block, and `//blocks/...`
would run its tests as the blocks').

**Standalone fixture packages under `ledare/tests/` default to `testonly`.**
Their code and generated targets are for tests, so production targets must not
depend on them. A private target may opt out to test that Bazel rejects a
production dependency on a testonly target. *Rejected:* marking only individual
exported targets (new generated targets could escape the boundary).

**One of Ledare's fixtures, under //ledare/tests, may edit what its stick
diagram drew, by a `testonly` program of its own that its BUILD names
(`ledare_block`'s `layout_edit`, a `ledare_layout_edit`), to add shapes that
break a rule on purpose and that no diagram or script draws; no block may, and
no tool draws such a fixture in its process.** A known failure's fixture must
break what Ledare's drawing never breaks: every width that a diagram or a script
states is its layer's least at the least, and a well stands only where the rows
draw one, so the unfinished block's m1 stub under the least width and its n-well
between a transistor and its tap can't be stated
(ledare/tests/known_failure_test, unfinished.stk and unfinished_edit.py). The
block's diagram draws the rest, and its layout action writes what the drawing
wrote, the cells, the drawn GDS and the golden's Drawing, under names of their
own, which the edit reads with the block's parameters and the PDK's descriptor
and writes again as the layout's, before the fill and every check read them
(layout.bzl, `_edit_action`); the edit places its shapes by what the cells
record, as the gate's run and the rows' records, so that it follows the
lowering. The golden test holds the Drawing to the cells, and reads no GDS, so
the fixture's own test holds what the GDS gains to what the cells gain, layer,
datatype and rectangle (`unfinished_edit_test`). The boundary is enforced, not
stated: `ledare_layout_edit` alone makes an edit, which it and its program are
`testonly`, and whose rule fails to build where it isn't or stands outside
//ledare/tests; `layout_edit` takes nothing but its provider, so that Bazel
refuses one to a block that isn't `testonly`; and a block's `name` outside
//ledare/tests fails at analysis where it names one (`_block`). LedareBlockInfo
carries it, and a variant takes its block's. A diagram's layout alone takes one,
as its reference carries it (`edited=true`): the sweep refuses at once a sweep
that checks a layout, and a drawing in a tool's process refuses, each naming the
layout's targets, as either would check another layout (diagram_drawer.py,
`DiagramLayout.edited`; references.py, `refused`). `finish` doesn't check the
shapes that it adds: the fixture's own checks, DRC's among them, read them. It
goes when a block may give its layout as a GDS, which Ledare then reads and
checks (proposals/done/layout_in_rust.md, Decided 10): a fixture's GDS would
then carry such shapes whole. *Rejected:* keeping the fixture's layout in Python
(Python layout generators are deleted, layout_in_rust.md, Decided 5); the
fixture's cells given whole as data, written by a test-only program (it would
write by hand every record that `finish` writes and the checks read, per PDK);
shapes as data at fixed coordinates (they would come apart from the wires that
they stand on whenever the lowering moves them); a GDS as the fixture's layout
now (it needs the nets and the cells' records rebuilt from the GDS, which no
block yet needs); a sweep or a drawing in a tool's process that runs the edit
too (a program of the tests' own in every tool's process, for one fixture that
no sweep explores).

**The example blocks simulate less than all of their extracted wiring, by levels
that `blocks/pdks.bzl` names.** Nobody tapes them out, so what their checks
after layout give is a test of Ledare, and all of the wiring would cost time for
nothing. A new block takes the first of these that its spec allows:

- `EXAMPLE_PEX`, `"capacitance_only"`: the default.
- `EXAMPLE_PEX_WITH_RESISTANCE`, `"aggressively_reduced"`: a block whose spec
  fails without its wires' resistance, as `resistor_preamp`'s, whose supply
  current it lowers, or that holds a small drop along them (`current_dac`).
  `strongarm` and `strongarm_four_tracks` have it because their energy failed
  without the resistance, which damps their edges' ringing under the trapezoidal
  rule. Since the energy leaves the ringing out (specs.md, "The charge that a
  source drives into a circuit is counted by the time step, ..."), both pass
  with the capacitance alone.
- `EXAMPLE_PEX_REDUCED`, `"reduced"`: a block that is about its wires'
  resistance (`power_switch`, `buck_stage`) or about how alike its outputs are
  (`mirror_bank`), which the coarser levels change by more than its layout does.

Five have all of the wiring. The inverter, its variant in the buffer and the
buffer are what a reader copies first, and cost nothing. The OTA runs as a block
for a chip does. The capacitor array takes as long without its resistance. So
each level has blocks that run at it. LVS, DRC and the symmetry check read the
full extraction of every block, so uneven wiring still fails, but a route that
only grows longer no longer fails a spec whose block has the capacitance alone.
*Rejected:* the level written in each BUILD file (an agent that copies the file
copies the level, where a name from this repository's `pdks.bzl` fails to load);
one level for all (`resistor_preamp`'s spec fails with the capacitance alone,
and most of the others would pay for resistance that they don't need).

**Generated checks have a tag per check and aggregate suites over the real
blocks and their variants.** Each block and variant declares
`<name>_<check>_tests`, a `test_suite` with the check's tag
(`ledare_check_<check>`) and no `tests`, which Bazel fills after the package
loads with every test of the package with the tag, its other blocks' and
variants' too, later ones included (`_check_suites` in ledare.bzl), but those
tagged manual: a sweep's variant, whose tests are, declares none ("A sweep's
targets are `testonly`, ...", below). `//blocks:<check>_tests`, such as
`signoff_tests` or `postlayout_tests`, names the suite of the block that each
package under `blocks/` is named after, which each has. After step 2's 2.8
folded the PDK-listed checks into `name_<pdk>_signoff`
(`//ledare/signoff/judge`), `BLOCK_TEST_CHECKS` holds the 13 stage and invariant
families (`lvs`, `matching`, `symmetry`, `signoff`, `spec`, `postlayout`,
`children`, `circuit_parity`, `generated_module`, `layout_golden`, `purity`,
`signoff_imports`, `check_imports`), removing the 10 per-check tags and suites
(`drc_tests`, `electromigration_tests`, `voltages_tests`, and the rest); one
PDK-listed check is run across all blocks via
`bazel test //blocks:signoff_tests --test_filter=<key>` (for example
`--test_filter=drc`, alongside `//blocks:lvs_tests`). The aggregate discovers
block packages, so adding a block or variant needs no second list. It selects
tests without analyzing an unfinished block's unusable `name`. The aggregates
are `manual`: named, each still expands; but `bazel test //blocks:all`, and
`//blocks/...`'s root package, run only that package's own tests, as `//...` and
`//blocks/...` reach each block's tests through its own package. Every block and
variant also declares, per process (for both laid-out and layoutless targets),
`<name>_<pdk>_child_baselines` (`testonly`, `manual`, with the block's
visibility, plus `<name>_library_<pdk>_child_baselines` aliases for unfinished
and spec-less blocks, carrying the target's reason-free `EffectiveInputs`, its
`LedareSignoffReportsInfo` when laid out or `None` when layoutless, its sign-off
arguments for tree runs, and its merged effective children's baselines),
`<name>_<pdk>_matching_evidence` (alike, with
`<name>_library_<pdk>_matching_evidence` aliases, carrying the target's tested
index for the matching check, `<name>_<pdk>_matching_index`, those of the
targets below it, and, when laid out, the matching evidence that its matching
report writes, which its direct parents' reports read, `None` when layoutless;
signoff.md, "A matching report knows which cells blocks' own tests check from a
tested index of each target, ...", "A matching report's action writes the
target's matching evidence beside its report, ..." and "A parent compares a
placed block's groups with the block's own matching evidence, ...") and
`<name>_<pdk>_signoff_tree` (`manual`, declared directly via `_reading_test`
without the `ledare_check_signoff` tag so it stays outside
`<name>_signoff_tests` and `//blocks:signoff_tests`): running
`//ledare/signoff/judge` in `--tree` mode over every distinct target in the
effective hierarchy, deduplicated by canonical repository-qualified `Label`
(judging each laid-out target with its layout judge and each layoutless target
with its circuit-only judge, in isolated output subdirectories with one JUnit
`<testsuite>` per target), so `bazel test //...` judges each in-repo level once
while naming `<name>_<pdk>_signoff_tree` signs off one block together with its
entire hierarchy including children from external repositories
(proposals/done/inherited_shortfalls.md, step 2). *Rejected:* lists of variants
or PDKs maintained beside their declarations, or a `cquery` of every package's
`:all` that fails on those unusable targets; the aggregates in a package of
their own (it would need a second list of the blocks, as a package's
`subpackages` finds only its own); one suite of a package,
`ledare_<check>_tests`, which the macros declared until
proposals/done/symbolic_block_macros.md's step 8, its first block's call finding
with `native.existing_rule` whether another had (a symbolic macro can neither
look the package over nor declare a target that its name doesn't prefix, and two
of its instances can't both declare one name); a block package's suite stated in
its BUILD file (a line in every package for what the macros can declare, and
what `//blocks` needs matters less than what each block's package states, the
user's decision of 2026-12-02).

**A test or a tool reads a block's parameters, requirements and generator from
its description, `:<name>_description`, with one loader, ledare/block.py
(proposals/done/symbolic_block_macros.md, step 1).** `ledare_block` and
`ledare_variant` make it, from the LedareBlockInfo of the target that the checks
read, `name`, or `name_library` for a block that isn't finished: a rule writes
`name_description.binpb`, the label, the path of the generator file (a variant's
its block's), the messages' full names, and the built `:<name>_<pdk>_parameters`
and `_requirements` on each process, which every target of the block uses, by
their paths in the runfiles, and carries them all; and `:<name>_description` is
a testonly library of it, the block's code, whose protos' modules and programs
the generator needs, and the loader. A test or a tool depends on it, and BUILD
passes it nothing: `block.load("//blocks/ota:ota")` finds the description by the
label in the runfiles and gives the generator, the processes,
`parameters(process, OtaParameters)` and
`requirements(process, OtaRequirements)`, each a message of its own, read from
the built file on each call and refused for a class of another message, and the
files' paths. So a BUILD file states a test without stringing files and
arguments to it, and the test reads what the block's targets check, also where
values merge over the files. The files reach only the tests and tools that
depend on the description, not what depends on the block, and a tool run by hand
at other parameters keeps an optional flag for them. Block code may read no
files, and a parent takes a child's parameters through `children`, so the
description is testonly and the purity test refuses the loader's import. The
caller names the messages' classes, which ty inferred from the generated module
that the parameters library imported, until both went. *Rejected:* the
parameters library, `:<name>_parameters`, a module that the build wrote of each
target, which imported the generated schematic module for the generator's class,
and so a Python module that the build writes of a block (the user's decision of
2026-12-02: the build writes none); each file as an argument,
`--parameters-file=<pdk>=$(rlocationpath ...)` with the target in `data`, taken
out of `sys.argv` (boilerplate in every BUILD file, and a library that a test
used had to get the files from the test); parsing the arguments in each test's
`__main__`, as the check tests do with their tools' paths (each test would
repeat it, setting globals that the module's own code reads as empty until
`main` runs); runfiles paths that the code builds, to `parameters/<pdk>.txtpb`
(the checked-in file, not what the block's targets use) or to the built file
(the code would depend on BUILD's naming); the description's values embedded in
it, the parameters' bytes (a tool that reads a file would need one written).

**A block's or variant's parameters and requirements view is a manual target per
process (`<name>_<pdk>_parameters_view`) built in two stages from view-only
metadata, giving structured treatments to Ledare's built-in types and keeping
non-view cache keys and judging imports untouched.** `_block` emits a separate
view-only `_BlockParametersViewInfo` provider (carrying string metadata only,
adding zero label dependencies to `_block` so existing checks keep their prior
configured dependency graph), while `_parameters_view` reads the root target's
automatic binary targets directly and attaches view-only `_proto_sources` and
`_parameters_view_binaries` aspects that collect transitive `.proto` files and
compile ancestor/child `.binpb` inputs on demand so the pure-Rust
`//ledare/view/parameters:collect_data` binary can run
`protoc --include_source_info` (falling back to `--descriptor_set_in` for
cross-repository imports) for field and message docstrings, compute per-field
provenance (`file`, `BUILD`, `variant`, `default`, child target) and
base-vs-variant diffs from a compiled binary `CollectManifest` and compiled
`.binpb` parameter/requirement inputs, and write binary `ParametersViewData`
without invoking a Python interpreter in any view action (`_block_proto_binary`,
`_parameters_view_binaries`, manifest `binary_proto`, `collect_data`, or
`parameters_view`), importing block code, or modifying any non-view action's
inputs (consuming the block's and PDK's existing pre-view `.binpb` producers
just as `_bench_view`, `_verification_view`, and `_schematic_view` do). A
pure-Rust binary (`//ledare/view/parameters:parameters_view`) then applies
optional enrichment from the PDK descriptor (`"core"` class `nominal_supply`
voltages on `ledare.Lifetime`, matching `ledare/spec/conditions.py`), the
elaborated circuit protobufs of the root block and its recursive children
(`<name>_<pdk>_schematic_circuit.binpb`, read from the block's own circuit and
its existing `LedareBlockInfo.children` / `_BlockCircuitsInfo` without adding
view-only sibling dependencies to `_block`, for device validation), and drawn
`.schi` schematics (parsed by `schematic_format::read_shape` for MOSFET
polarity, part names, and dummy-switch `Ratio` parts) and renders a Declarative
Shadow DOM standalone page plus a composable `fragment` output group (for
`//ledare/view/tabs:tab_view`) with inline fold drawers matching
`verification_view` and `signoff_view`, a `Diff` tab for variants, and a
`.txtpb` tab of the canonical merged textprotos. Neither program links any
library tagged `judges`, which every block's `name_judging_imports_test` and
`//ledare/tests/turned_passives_test:views_judging_imports_test` enforce with no
exemption. *Rejected:* a uniform flat field table (hides Ledare's built-in
types' structure); putting spec-derived figures in a hero banner or splitting
requirements into guessed "Conditions" vs "Limits" buckets (blurs the relation
between the view and the parameter/requirement files it renders); adding
`--include_source_info` to non-view `proto_library` descriptors or putting raw
inputs on `LedareBlockInfo` (comment edits or view metadata would invalidate
simulation, layout, or check actions); static AST analysis of procedural
`.schi.star` scripts (brittle against arbitrary Starlark control flow when the
elaborated `ledare.Package` already gives authoritative ports and devices); a
bottom-docked inspector or floating popover (diverges from `verification_view`
and `signoff_view`'s inline fold drawers); parsing free-form `.txtpb` comments
(fragile until needed).

A file that `ledare_values` wrote is from that target's own file and its dict, a
BUILD file's, which the view tells apart as it did the block's file from its
inline dict before step 2 of proposals/done/symbolic_block_macros.md moved every
dict there: `ledare_values` returns `LedareValuesInfo`, its own file compiled,
that file's path and the dict, as `json.encode` gave it, and the Stage-1 rules
that pass its file through (`_block_proto_binary`, `_block_parameters`,
`_block_requirements`) give them to the view in their providers (`_origins`), in
place of the file that it wrote, so a value of the dict is still `BUILD`
(`BUILD.bazel`, or `variant BUILD.bazel`) and one of the file the file's, by its
path, and the page and its data are the bytes that they were; only the manifest,
which names the compiled files by their paths, changed. A literal dict that step
2 made a file is that file's, by its path. *Rejected:* the view naming the file
that `ledare_values` wrote (a generated path where the value is the BUILD file's
or a source file's, which would say less than the view said); the dict on the
block's provider (a dependency of `_block` that no check needs, as the view-only
metadata adds none).

**Every block and variant declares a manual tabbed info view per process
(`<name>_<pdk>_info_view`) composing all of its available views via
`//ledare/view/tabs:tab_view` without adding dependencies to `_block` or failing
analysis on schematic scripts.** Each target is `testonly = True`,
`tags = ["manual"]`, writes `<name>_<pdk>_info_view.html` (and
`<name>_<pdk>_info_view_fragment.html` in its `fragment` output group), and
composes available view fragments in fixed order: **Schematic** (first and
active by default, for drawn `.schi` blocks and their variants only),
**Parameters & Requirements** (`<name>_<pdk>_parameters_view`), **Layout**
(`<name>_<pdk>_view`), **Verification** (`<name>_<pdk>_verification_view`, which
aliases `_prelayout_verification_view` when layoutless), and **Signoff**
(`<name>_<pdk>_signoff_view`, which exposes its composable fragment in
`fragment` with `--probe-group=<block>@<pdk>`). Because `ledare_variant` cannot
inspect its base block's schematic file extension at load time and
`<name>_<pdk>_schematic_view` fails analysis on `.schi.star` scripts,
`ledare_block` wires `schematic_view = :<name>_<pdk>_schematic_view` only when
`schematic` ends with `.schi`, while `ledare_variant` leaves `schematic_view`
unset and `_info_view` inspects `_SchematicCircuitInfo.scene` at analysis time
to run `//ledare/view/schematic:schematic_view --fragment` via the shared
`_schematic_view_action_spec` helper only when a drawn scene exists. Thus
`<name>_<pdk>_info_view` succeeds analysis on every block and variant shape
(drawn `.schi`, `.schi.star`, layoutless, specless, unfinished) while keeping
`<name>_<pdk>_schematic_view`'s explicit failure on scripts and leaving
`_block`'s configured dependency graph and non-view cache keys untouched.
Neither `//ledare/view/tabs:tab_view` nor `_info_view` links any judging library
(`//ledare/tests/turned_passives_test:views_judging_imports_test` holds
`<name>_<pdk>_info_view` under the existing two manual-view exemptions for its
upstream `verification_view` and `signoff_view`). *Rejected:* naming the target
`<name>_<pdk>_view` (already the layout view) or `<name>_<pdk>_block_view`
(confuses with `ledare/view/spec/fixture_view.rs`'s `block_view` and reads
awkwardly on variants); unconditionally depending on
`<name>_<pdk>_schematic_view` from `_info_view` (fails analysis on every
`.schi.star` block and variant); relaxing `<name>_<pdk>_schematic_view` to emit
an empty fragment on `.schi.star` scripts (loses the explicit analysis error
telling users why a script has no schematic drawing and pointing them to
`<name>_<pdk>_schematic_render`); adding view dependencies onto `_block`
(invalidates non-view checks' configured dependency graphs).

**A .bzl file of blocks' values holds data and simple composition, never sizing
logic.** A value that several blocks' BUILD files share is a constant of a
`.bzl` file, which they load: the budget that the SAR ADC gives the blocks
around its capacitor array, `SAR_ADC` in `blocks/cdac/requirements/sar_adc.bzl`,
which reach their requirements through `ledare_values`, a file on each process
that it writes from their dicts over the block's own files (specs.md, "What a
use requires of a block is data"; "A block's parameters and requirements are
compiled to deterministic binary protos ...", below). A value that only one
BUILD file uses is a constant there: the buffer's load, `_LOAD` in
`blocks/buffer/BUILD.bazel`, which the buffer and its second stage, declared
beside it, both take. A file that declares requirements lives in the
`requirements/` directory of the block whose use it states, beside that block's
requirement files: the SAR ADC's budget, as the converter is no block yet, with
the capacitor array that it is for. A shared value that no one block owns lives
in `blocks` (such as `blocks/users.bzl`). Values compose by plain dicts and
small functions, such as one for a shared default, with nothing like GCL's
inheritance or late binding, so that a value is what its dict says; a wrong one
fails when the block's parameters or requirements are built, naming its field's
path. Sizing, a value that a designer's rule computes from others, is block
code: Starlark is a full language, but the purity lint, ty and the tests check
Python, and a generator, a spec or an optimizer computes sizes there. Such a
file states its load `visibility()` as the packages of `//blocks:users`, from
`blocks/users.bzl`, which the package group takes too. *Rejected:* sizing logic
in Starlark (nothing checks it as block code is checked, and it would compute
what an optimizer is to search); a Python module that the specs import, as
`sar_adc.py` was (specs.md); the users listed in each file (a copy of the
package group, which could drift from it); the file beside the package's BUILD
file, as the SAR ADC's first was (it declares requirements, which a block keeps
in `requirements/`).

**A block's name is a rule that forwards its code and returns LedareBlockInfo.**
`ledare_block`'s `name` (`name_library` where an unfinished block's `name` fails
to build) is a rule of ledare.bzl, not a `py_library`. It forwards what
rules_python reads of a dependency from `name_code`, the block's `py_library`
(PyInfo, the runfiles, PyCcLinkParamsInfo, InstrumentedFilesInfo and the output
groups, but no default files, so that `$(locations ...)` of a block names none
of its private sources), so that a parent, test or binary that depends on it
imports the block's code as before. It returns `LedareBlockInfo`, whose fields
ledare/block_info.bzl lists: what the block states, its built files on each
process, and the metadata and descriptors that build actions need. A check can
then be a rule that builds its actions at analysis time from what the block
states, as every check of a block's is (the spec checks' pools,
`spec_simulations`, and reports, `spec_report`, the layout's rule,
`block_layout`, the symmetry test's pool, `symmetry_simulations`, and the rules
that write the tests' arguments, the matching test's through an aspect too;
signoff.md, "A block's layout, LVS and extraction are rules that read its
LedareBlockInfo, ..." and "The symmetry and matching tests' simulations and
arguments are rules ..."), rather than a macro that formats arguments from its
own, and a variant's `name` returns the same provider with its own files, so
that its checks depend on the block's targets, not its sources ("A variant is
made from its block's target, ...", below). The library is in the rule's `deps`,
a list of one, as the aspects that follow a library's dependencies (ty's,
`_depended_on`) follow `deps`; a variant lists the block in its `deps` and
forwards it alike, and a rule that reads the provider reads the code's providers
from the same target, so the provider doesn't repeat them. None of the
provider's files reach the runfiles of what depends on the block. Parameter and
requirement building use the shared native `binary_proto` and
`//ledare/params:merge_parameters` tools (with no per-block Python binaries),
schematic-circuit generation uses the schematic file's native actions ("A
block's parameters and requirements are compiled to deterministic binary protos
by a two-stage native pipeline, ...", below), and for a block with a layout,
`LedareBlockInfo` supplies its stick diagram or procedural layout script and
metadata, which `block_layout` draws with shared Rust tools. The programs of the
spec checks' and the symmetry test's simulations aren't among them: each is a
`py_binary` that `ledare_block` (and `ledare_variant`) makes, depending on the
block's `name_schematic`, its code without its layout's (next entry), a target
rather than its sources, and the check's pool takes it as its own
(`spec_simulations` for the spec checks, whose program builds the block under
test, netlists_and_simulation.md, "A spec check's simulations and reports are
rules that read the block's LedareBlockInfo, ...", and `symmetry_simulations`
for the symmetry test). In the provider, such a program would be a cycle (`name`
would depend on what depends on it), it is testonly, which `name` can't depend
on, and it depends on its PDK's files, which would reach the closure of
everything that depends on the block: the buffer's gf180mcuD DRC test, whose
layout generator places the inverter, would map sky130A's repositories in its
runfiles, and rerun. *Rejected:* `name` as a `py_library` with the provider on a
target in its `data`, as `_block_parameters` carried the layout and parameter
files for the matching test (a check would reach it only through an aspect, and
a variant's `name`, which returns its own files, must be a rule anyway); a
provider target beside the library, `name_info` (a second label per block that
checks and variants would name by convention, where parents already depend on
`name`); a rule with the block's `srcs` that does what `py_library` does
(rules_python's precompiling, imports and runfiles would be Ledare's to keep
alike); the library under an attribute of another name (ty would no longer check
a block's code through what depends on it); the code's PyInfo and runfiles as
fields of the provider, for a variant to forward (it would drop the other
providers, and the aspects would no longer reach the code).

**A target whose name ends in `_library` is the library of an unfinished block
or variant, whose other targets are declared under the name without the suffix,
so no block's or variant's own name ends in `_library`.** An unfinished block or
variant, or one without a spec, is `<name>_library`, and `<name>` fails to build
(`_library` in ledare.bzl), while its checks, pools, layout, extraction and LVS
report, which a look reads, keep their names, `<name>_...`. `ledare_look`
derives the labels of a block's pools, circuit, layout, extraction, LVS report
and `<name>_block_under_test_files` from the block's name ("`ledare_block` and
`ledare_variant` are Bazel symbolic macros, ...", above), and strips the suffix
first (`block_name`, ledare/block_targets.bzl), so that a look of
`:<name>_library` reads what the target's checks build, as a budget of an
unfinished block needs (proposals/done/mismatch_budget.md, "The look's part").
The rule is unambiguous because `ledare_block` and `ledare_variant`, a sweep's
variants among them, refuse a name that ends in `_library` when their BUILD file
loads (`library_name_problem`, ledare/block_attributes.bzl), and `ledare_sweep`
refuses a variant whose target, `<sweep>_<variant>`, would end in it, naming the
variant (`sweep_problem`); no block or variant was named so. A look of a block
without a spec still fails to build, as it has no test or activity to read.
*Rejected:* aliases under `<name>_library`, as an unfinished target declares
`<name>_library_facts`, `<name>_library_block_under_test_files`,
`<name>_library_<pdk>_child_baselines` and
`<name>_library_<pdk>_matching_evidence` for a variant or sweep of it (seven
more on each process, each declared only where its actual is, which depends on
the layout and on the PDK's checks, and one more for every target that a look
comes to read); a provider field or an attribute naming the target that the
checks are under (a macro chooses its labels when the BUILD file loads, before
any provider exists, and an attribute that the user states would repeat the
block's label and could disagree with it); declaring an unfinished target's
checks under `<name>_library` (every report, table and command that names a
block's checks would change with the target's status).

**A block's layout code is apart from its other code: a block has none, as its
layout is a file, its diagram or its script, that only the framework's drawing
steps read, and the programs that draw nothing depend on its `name_schematic`,
which forwards its code with its children's `name_schematic` and the block's
LedareBlockInfo.** `ledare_block` makes `name_code` of `srcs`, with `deps` and
its children's `name`, which `name` forwards, and `name_schematic_code` of
`srcs` with `deps` and its children's `name_schematic` in place of their `name`,
which `name_schematic` forwards (`_schematic` in ledare.bzl), with the provider,
so that the `_depended_on` aspect still finds whose code a block that depends on
it uses; a variant's forwards its block's. The programs that read the cells that
the layout's action drew, and draw nothing, depend on it: a spec check's planner
and its reports' program. The sign-off checks' pools' planners and readings'
programs are Rust programs that carry no block's code, and their reports'
programs read the readings (proposals/done/measurement_api.md, step 7). The
matching check, which finds the block's schematic generator through its layout's
reference, the sweep and the tests depend on `name`. A block's layout is its
stick diagram or its procedural layout ("A block's layout is its stick diagram
or its procedural layout, one of them: ...", below), which the drawing steps
read: its layout actions, and the tools that draw it in their own process at
parameters that no target declares, the sweep and a standalone golden test
(routing.md, "A tool that draws a diagram block at parameters that no target
declares runs the same steps in its process, ..."). No program that draws
nothing carries it: each block's `name_check_imports_test`, judged at analysis,
holds that the programs of its checks carry neither the file, which it names by
its label, so that it matches the file's own short path, which is
`../<repository>/...` of another module's block, where a path from the
workspace's root would match nothing, nor what draws a diagram or a script
(`//ledare/layout/stick:diagram`, `//ledare/layout/procedural:script`), nor the
routing or CP-SAT, with which the routing's lowering, the program `lower`,
solves (routing/lowering/solve/cpsat.h), nor any PDK's files or Ledare's copies
of the models; and `name_planner_imports_test` that the shared Rust program
building the block under test carries no scipy (netlists_and_simulation.md, "A
spec check's simulations and reports are rules that read the block's ..."). So
an edit of what draws reruns none of those programs. An unfinished block's
`name_schematic` fails to build, as its `name` does, and its checks depend on
`name_library_schematic`. A block that uses another's code other than as a child
depends on its `name_schematic` in `deps`, as the resistor preamp's bench
extends the preamp's. No check draws the other block's cells (layout_library.md,
"A placed block's cell is the one that its own layout drew, ..."). The
`_depended_on` aspect counts the two as one where a block depends on both, as
`name_schematic` names the block's modules as its `name` does. And the programs
that draw a layout, `stick_steps`, `place_rows`, the procedural layouts' host
and the drawing program, are Rust's, carrying no Python and so no spec library,
as no block's code does, so that an edit of spec.py redraws no layout. A layout
of Python's was code of the block's own, `layout_py_srcs` and `layout_deps`, in
`name_code` alone, which the split kept out of the checks' programs (measured
where the lowering was Python that solved with SciPy, about 1,300 actions of a
sign-off rebuild, SciPy's 1,538 files in each), until step 1 of
proposals/done/layout_in_rust.md deleted it: the two libraries now hold the same
files and differ in their children's targets alone. *Rejected:* `name` without
the layout, with `name_layout` beside it (every parent, test and binary that
draws would name a second target, where the programs that draw nothing are a few
of Ledare's); the planners on `name`, as they were (each carried the routing,
scipy and HiGHS, and an edit of its block's layout code reran every planning
action of the block).

<a id="block-layout"></a>

**A block's layout is its stick diagram or its procedural layout, one of them:
`layout = "<block>.stk"` or `layout = "<block>.stk.star"`, which the framework's
build actions draw with no Python of the block's; a diagram or a script places
its children and its subcells too, the levels of which `subcell_depth` bounds,
and no layout is Python (proposals/done/stick_blocks.md, step 3;
proposals/done/procedural_layouts.md, step 4; proposals/done/stick_hierarchy.md,
steps 5 and 11, and Phase 3; proposals/done/layout_in_rust.md, Decided 5 and
step 1).** `ledare_block`'s `layout` names the diagram or the script in the
block's package, told apart by its extension, as `schematic` tells its kinds
apart, and its BUILD file fails to load for a file of neither; its `name` fails
at analysis, saying why, where it names a diagram and a script both (`_block`,
ledare/ledare.bzl). A diagram places the children that its BUILD names in
`children`, in rows of cells (stick_format.md, "Rows of cells"), each as the
cell that its own layout action drew, which the build gives the diagram's rows'
step and its drawing alone (routing.md, "A block's stick diagram is drawn by a
chain of build actions, ..."); a script places them so too, in rows of cells of
its own words, the build giving the cells to its host's action and its drawing
(procedural_layouts.md, "Rows of cells"; routing.md, "A block's procedural
layout is drawn by two build actions, ..."). A diagram places its subcells too,
`def`s of its own that its rows of cells call (stick_format.md, "Subcells"),
which no BUILD names: the build learns them from the front end's output, at
execution, and draws each by a chain of its own, one `map_directory` template
per level (routing.md, "A diagram's subcells are drawn by chains of their own,
..."); a script places its own alike, functions of its top level that its rows
of cells place (procedural_layouts.md, "Subcells"), which the build learns from
its host's plan. Bazel must know the number of levels at analysis, before the
diagram or the script is read, so the block states it,
`ledare_block(subcell_depth = ...)`, 1 by default, where a subcell calls none, 2
where one calls a subcell that calls none, and so on; LedareBlockInfo's
`diagram`, or its `layout_script`, holds it, and a variant draws as many levels
as its block, sharing it as it shares the layout. Its BUILD file fails to load
where `subcell_depth` is given without a diagram's or a script's `layout`, and
its `name` at analysis for a depth below 1, saying so; a depth too small for the
layout's calls fails its front end's action, or its host's plan, at the call
that would nest deeper, naming the depth that the block needs, as only that
action reads the layout (routing.md, "A subcell's part is a cut of its block's
circuit, ..." and "A script's subcell is a call of a top-level function ..."); a
level that no subcell reaches expands to no action, so a deeper block costs only
its analysis. A block draws only what its diagram or its script can say, and
what neither can is a gap of theirs to close, as diode rows were, the last that
Ledare's fixtures drew in Python (proposals/done/layout_in_rust.md, step 1). A
block states nothing for its parents: a parent routes over it on `m1` to `m5`,
where its fill gives way in the parent's layout (layout_library.md, "A block
carries its own fill, and a parent routes over a block on `m1` to `m5`, ..."),
so neither its diagram nor its script says which layers a parent may cross.
LedareBlockInfo says the layout is a diagram or a script: its `layout` is the
file's short path, so every rule that asks whether a block has a layout (its
tables, a variant's `layout`, `name_cells`, the checks) treats it as one that
has, and its `diagram`, or its `layout_script`, holds the file, the descriptor
set of the protos of the block's code, which type the diagram's formulas and
read the script's parameters, the block's PDKs, its label and Stick's programs,
or the host's, from which `block_layout` makes its actions and a tool's
reference to it is written (routing.md, "A block's stick diagram is drawn by a
chain of build actions, ...", "A block's procedural layout is drawn by two build
actions, ..." and "A tool that draws a diagram block at parameters that no
target declares runs the same steps in its process, ..."). A `ledare_variant` of
it draws with its block's diagram or script at its own parameters, in its own
actions. The descriptor set is `name_parameters_descriptors`, every proto that
the block's code depends on, which an aspect gathers through its
`py_proto_library`s, as the build compiled them (gathered from its `deps` and
children: "A block's schematic is a file: ...", below); the parameters message's
full name is `parameters_message` in the block's `LedareBlockInfo`, which the
layout actions write as a `# proto-message:` header file
(`parameters_message.txtpb`) for the steps that expect `--parameters-text` and
pass directly as `--message` to `name_stick_edit`, so the BUILD names the
diagram alone. Other packages use a block's layout through its target,
`name_<pdk>_gds` and `name_cells`, and the layout's other targets are its
package's alone but for the grants that framework_tests' specimens need
(`name_<pdk>_gds_files` and the like); the file itself takes its package's
default visibility, as the block's other files do (`//blocks:users` under
`blocks/`), where `ledare_block` exported it private until
proposals/done/symbolic_block_macros.md's step 8. A symbolic macro can't export
a file that the block's name doesn't prefix, and the user decided, after that
step's review on 2026-12-02, that the file is visible so rather than each
block's BUILD file stating a line to keep it private (the proposal's user's
decision 16). So a target of a package that the default admits could name
another block's layout file, as data of a tool or a test, which none does. A
block's `layout` refuses a label of another package (`layout_problem`,
ledare/layout_file.bzl), but not a target of its own package that resolves to
another's file, an `alias` or a `filegroup`, which the default admits and none
writes. A known limitation follows: the stick edit of a block of the main
repository whose `layout` is such a target, of another module's diagram, is
given the target's path in the main repository (`--source`), not its file's, and
its `--repository` refusal, which the macro gives from the block's own
repository when its BUILD file loads, doesn't reach it; the macro can't resolve
the target then, and a check at analysis that resolved it would either fail the
build of the block's `name_stick_edit`, and with it its package's `:all`, for a
layout that this decision admits, or need a rule and a file of its own for every
block's edit, for a layout that none states. *Rejected:* a layout function that
draws the diagram in its process, `diagram.draw(layout)`, with a file of the
diagram's arguments found by the layout's generator in the runfiles and the
parameters' descriptors written from Python's (a Python parent, a sweep and a
test drew the child again in their own process, which children placed as data,
layout_library.md, "A placed block's cell is the one that its own layout drew,
...", made needless; block code that ran programs needed the purity test's
exceptions; and every ancestor solved the child's lowering again); a diagram
beside a layout of Python's (two ways of one cell to keep in step, which no
first-ported block needs); a layout of Python's beside the two, `layout_py` with
`layout_py_srcs`, which drew in the build's process on `Layout` (deleted at step
1 of proposals/done/layout_in_rust.md, so that what a block's build runs to draw
is no Python of the block's and `Layout`'s own drawing API need never be ported,
its Decided 1 and 5); the block's proto target named in its BUILD (a second name
of what its code's dependencies state); `diagram_variants`, which listed a
block's variants for its edit tool (each variant's own build checks it, "A block
on a stick diagram has `name_stick_edit`, ..."); the subcells listed in the
BUILD, as targets of their own (`ledare_subcell`), or the levels found from the
diagram (an editor of a block's layout would edit BUILD files, and the build
needs no list: it learns the subcells at execution, and only their levels'
number at analysis, which the diagram can't give before it is read);
`subcell_depth` by variant (a variant draws its block's diagram, whose calls are
its block's); keeping the layout file private by a line of each block's BUILD
file, `exports_files(["<block>.stk"], visibility = ["//visibility:private"])` (a
line in every block package for a boundary that no block crosses, which a new
block must remember); a lint that refuses a target naming another package's
layout file (a check of its own for what no block does, where the package's
default already bounds who could).

**A block on a stick diagram has `name_stick_edit`, which checks a track edit
against the block's own declaration, its parameters on each of its PDKs; each
variant's build checks the variant.**
`bazel run :name_stick_edit -- [--in-place] EDIT...` runs `stick_edit`
(stick_format.md, "Editing tracks") on the diagram in the source tree with the
block's schema and its built files on each PDK, `name_<pdk>_parameters_binary`
and `name_<pdk>_schematic_circuit` (ledare/layout/stick/edit.py): a merge's
wires as the block stands them, and the result's checks. A variant's own actions
read the edited diagram, and fail at its places where the edit breaks it there.
It edits the diagram in the workspace that `bazel run` runs in, the main
repository's, so of a block of another module's repository, whose sources aren't
there, the macro gives it the repository (`--repository`), and it refuses before
it reads anything, rather than read and write the main repository's file at that
path (//ledare/tests/other_repository_test). *Rejected:* the edit made in every
declared variant, which the block listed (`diagram_variants`: a BUILD can't see
the variants declared after it or in other packages, and each variant's files
were made in the tool's process from its parameters library).

<a id="block-schematic"></a>

**A block's schematic is a file: `schematic = "<block>.schi"`, a drawn
schematic, or `"<block>.schi.star"`, a script, with `parameters_message`; its
circuit is written by two actions of its own, and its generator file by its
rule, the block's own (proposals/done/procedural_schematics.md, step 4;
proposals/done/schematic_format.md, "The build";
proposals/done/symbolic_block_macros.md, step 1).** Every `ledare_block`'s
schematic is a file (proposals/done/schematic_format.md, steps 5 and 7;
schematics.md, "A block's code makes no generator in code, ..."), including
Ledare's fixture blocks and `framework_tests` specimens; `ledare_block` has no
`generator` attribute and no `name_circuit_writer`. The attribute tells the two
kinds of file by their extension, `SCHEMATIC_KINDS` in
ledare/schematic/procedural/script.bzl, which gives each its front end, the
program that writes a variant's declarations of it: a drawn schematic's
`schi_declarations` (schematics.md, "A drawn schematic is a file,
`<block>.schi`, ...") and a script's host, which take the same flags and exit
alike. `ledare_block` fails when its BUILD file loads (`schematic_problems`) on
a missing `schematic`, a `schematic` whose resolved Bazel label is neither kind
of file (a later format of schematic is another extension of the same attribute;
a schematic file may live in the block's package or another package's exported
file, as `framework_tests` specimens reference blocks' schematics), and a
missing `parameters_message`; a file's name needn't name a module, as the build
writes none. `parameters_message` is the parameters message's full name, as the
runner's rule takes `requirements_message` for a spec of data, since a file
names no class. LedareBlockInfo's `script` holds the file, the descriptor set
and `parameters_message`, and a variant's is its block's, so a variant has its
block's file at its own parameters. `name_<pdk>_schematic_circuit` always makes
the front end's action, its extension's, which writes
`name_<pdk>_declarations.binpb`, and the finish's, which writes the circuit and
the net images, from `name_<pdk>_parameters_binary` and the PDK's descriptor. A
parent takes its children's circuits through their `name_schematic_circuits`,
which every block and variant has beside `name_cells` (schematics.md, "A parent
names its children's targets; ..."). Its `name_parameters_descriptors` is
gathered from its `deps` and children. The block's rule, `_block`, writes its
generator file, `name_generator.binpb` (`name_library_generator.binpb` where
that rule is `name_library`, as for a block that isn't finished), from the file,
the descriptor set and its children's generator files, which it has already, and
LedareBlockInfo's `generator` is that File, a variant's its block's
(schematics.md, "Python reads a block's generator from its generator file,
..."); `name_code` and `name_schematic_code` carry the front end's and the
finish's programs, which the generator runs, in their runfiles. Two blocks of a
package that name one file, as the OTA's `ota` and `ota_low_offset`, each write
their own, of which the loader makes one generator, so no target is the file's;
they may differ in `parameters_message` or `children`, which makes two
generators. `name_generated_module_test` holds the circuit that the generator
builds from the block's parameters, both read through its description, to the
actions' on each process. *Rejected:* `procedural_schematic` as an attribute of
its own (a block has one schematic, and two attributes need a check that one is
set, as `layout` and `layout_py` did), nor one for a drawn schematic's file (the
same); the children's circuits by their targets' labels, which the parent's
macro would write (a variant of the parent has only its block's provider, and a
child without the process would be a missing target rather than an error that
says why); the descriptor set through `name_code`, as a diagram's is (a cycle);
a test of the generator in each variant (a variant runs the same programs on the
same file, which the block's test holds); the module that the build wrote of the
file, `<stem>.py`, the file's target's, `<stem>_schematic_module`, which the
first block of a package that named the file made and a later one found
(`native.existing_rule`, which a symbolic macro can't call, and a Python module
that the build writes, which the user decided against on 2026-12-02; it also
needed a descriptor set of its own, `<stem>_schematic_descriptors`, which a
cycle through a block's code ruled out of the block's `deps`, and a file's name
that names a module); a target of the schematic's that owns the generator (the
user's decision of 2026-12-02: a schematic gets no target of its own); the later
block naming the first's generator, `generator = "ota:ota"`, as the low-offset
OTA did of the OTA's Python (its circuit would be the circuit writer's, its
Python in the path from its parameters to its circuit again).

**A block's parameters and requirements are compiled to deterministic binary
protos by a two-stage native pipeline, from files, of which `ledare_values`
writes those that a BUILD file composes, and its circuit from its schematic
alone by its schematic file's actions.** A block's and a variant's values are
files (proposals/done/symbolic_block_macros.md, step 2): a dict that a BUILD
file composes, of a `.bzl` file's constants or shared by several targets,
reaches a target through `ledare_values` (ledare/values.bzl), a symbolic macro
whose `<name>_<pdk>` writes `<name>_<pdk>.binpb` on each process by
`//ledare/params:write_values`, from the dict, as `json.encode` gives it, merged
over its own file, compiled alone first, by the message's descriptor
(`with_values`): a block's whole file, from `message` and `deps`, or, from a
variant's `block` and `kind`, an overlay of what the dict and the file set,
whose message and descriptors the block's provider gives, which it checks of
what the variant states (schematics.md, "A variant states its parameters as what
differs from its block's, ..."). The block names that file in `parameters_files`
or `requirements_files`, as it names any, which Stage 1 passes through. So the
merge of a dict is `ledare_values`', before the block's first stage, and the
block's second stage merges files alone; a target with no file on a process
names it in `processes`. On each process, whenever a block or variant names a
raw `parameters_files` or `requirements_files` `.txtpb` input, Stage 1 compiles
it to `name_<pdk>_parameters_file_binary` or
`name_<pdk>_requirements_file_binary` via `tools/proto/binary_proto.bzl` (with
`allow_partial = True` and `allow_extensions = True`, so comment-only edits
produce identical bytes and downstream actions read only binary protos; as
`binary_proto` requires for every compiled textproto, expanded
`google.protobuf.Any` syntax `[type/Name] {...}` is refused in favor of explicit
`type_url` and `value`, and no block proto uses `Any`). Stage 2 runs
`//ledare/params:merge_parameters` (`_block_parameters` and
`_block_requirements`) to merge the optional base `.binpb` (for a variant),
Stage-1 raw `.binpb` and children's built `.binpb` parameters, check fields,
quantities, variant exposure, and required fields, and write deterministic
`name_<pdk>_parameters.binpb` (`name_<pdk>_parameters`) and
`name_<pdk>_requirements.binpb` (`name_<pdk>_requirements`), with
`name_<pdk>_parameters_binary` and `name_<pdk>_requirements_binary` as aliases
to them. Wire serialization matches C++ `binary_proto`'s `CanonicalizeMaps`
(ascending field numbers including extensions, UTF-8 byte order for string map
keys, ascending numeric/bool key order), replacing Python upb's map-key ordering
(no production parameter or requirement proto declares a map field, so all
production `.binpb` digests remain unchanged). Every consumer — schematic/layout
actions, spec checks, sign-off checks, sweeps, parameters libraries, and
`parameters_view` — reads `.binpb` directly, with no per-block Python
parameter/requirement binaries (`name_merged_parameters`,
`name_parameters_encoder`, `name_requirements_check`).
`name_<pdk>_schematic_circuit` writes the Package that the schematic builds from
`name_<pdk>_parameters` as `name_<pdk>_schematic_circuit.binpb`, for a block and
a variant alike, with a layout or without one. Every block's circuit is written
by its schematic file's front end and finish actions, which read the parameters
in binary and run no Python of the block's (no `name_circuit_writer` exists).
The schematic's circuit is the same bytes as the layout's,
`name_<pdk>_circuit.binpb`, in every variant of the seven blocks of Stick's
fixtures, which their MR compared; the layout's checks keep reading the
layout's, which its action writes from the schematic that it draws. The
circuit's action also writes the images of the circuit's nets under the
schematic's pairs, `name_<pdk>_net_images.binpb`, a `NetImages`
(ledare/circuit/net_images.proto), from `symmetry::partial` for Stick's front
end; where the pairs form no symmetry, the message holds none and says why. The
drawing-time statement checks (`statements/state.rs`) compute the same map from
the circuit with `symmetry::partial`, so that one function defines them for the
layout and the front end, and likewise use no images when the pairs form no
symmetry. *Rejected:* per-block Python binaries (`name_merged_parameters`,
`name_parameters_encoder`, `name_requirements_check`) emitting `.txtpb` and
re-encoding it to `.binpb` (every block built three Python binaries and
parsed/re-encoded textproto twice, forcing Python into the critical path before
native schematic, layout, and parameters-view actions); the layout's circuit for
these programs (they would wait for the layout, and a layout drawn from a stick
diagram would read what its own action writes); the images in a field of
circuit.proto (every action that reads a circuit would rerun); the images
computed in Rust from the pairs (two definitions of one function); the dicts on
the block macros, `parameters` and `requirements`, merged by the second stage
from `--values` (no symbolic macro's attribute holds a nested dict, and a value
that a file can state is a file's, with its comments; the user's decision of
2026-12-02, proposals/done/symbolic_block_macros.md, decision 6); `write_values`
as a mode of `merge_parameters` (two binaries share the flags' and files'
handling, `//ledare/params:cli_rust`, and neither runs the other's checks); the
variant's check of what it states moved into the params crate that both binaries
link (the sign-off planners and the Python extension link that crate too, whose
bytes any change of it changes, so that every planning and readings action of
every block would rerun, with the same results, which a check in `write_values`,
on the crate's public API, and a test that holds it equal to the merge's,
avoid); a textproto that `ledare_values` writes, which a person could read (the
merge reads binary, and the view shows the dict and the file that it came from).

**`ledare_block` states a block's loading-time facts, and makes its checks from
its target.** Every check of a block is a rule that builds its actions from the
LedareBlockInfo of the block's `name` (and a layout's checks from its
LedareLayoutInfo), so `_block_checks` in ledare.bzl makes them all, and the
sweep, from the block's `name` (`name_library` for an unfinished block) and what
is chosen when BUILD files load: the targets' names, the block's processes and
whether it has a layout, which decide which targets exist, whether it has a
spec, which a block may lack and without which it has no spec checks and no
sweep, and can't be used (specs.md, "A block may lack a spec; ..."), the spec
checks' shards, the layout's tests' size, the qualification table, and
`unfinished`, the processes on which the target's exceptions file lists what
marks it unfinished (which `name_exceptions_extract` holds equal to the file,
and with which `name` and `name_<pdk>_gds` fail, naming the file); no listing
tags a test manual. A parent's children are in its LedareBlockInfo, which its
children test reads, and from which a variant's parameters are built
(schematics.md, "A parent names its children's targets, ..."). A variant's
checks are made in any package from its target and whether it has a layout,
which no other package can read of its block, so the variant states it
(`layout`), and its parameters and requirements check it against the block's
provider where it has one ("A variant is made from its block's target, ...",
below). Both are symbolic macros, whose attributes Bazel types before they run,
none configurable, as each chooses targets ("Internal framework targets default
to `//ledare:internal`, ...", above), so what they check is what a type can't
say: a key of a PDK of Ledare's, a layout's or a schematic's extension, a file
of the package. A variant's `simulation_stages` is 0 where it states none,
Ledare's default, as an int attribute has no None. Beside checking its
attributes, `ledare_block` itself makes only what a variant makes another way,
or not at all: the block's code (`name_code`); the built binary parameters and
requirements on each process (`_block_proto_binary` for Stage 1 raw `.txtpb`
inputs, and `_block_parameters` / `_block_requirements` running
`//ledare/params:merge_parameters` for Stage 2), whose `.binpb` files `name`
returns, so that they can't read `name` (a variant builds its own from its
block's provider, with `_block_parameters` and `_block_requirements` given the
block, below), and which always compile raw `.txtpb` files through Stage 1 also
where a block merges no values, so that an edit of it that changes no value, as
a comment's, reruns Stage 1 alone and none of the many actions that read its
output (commit 333a32fbf; pdks_and_tools.md, "A PDK's descriptor and sign-off
file are compiled to binary protos, ..."); `name`, and for an unfinished block
or one without a spec the target that fails to build in its place; and the
purity test of the block's own sources, which a variant, without sources, has
none of. Since step 2's 2.7 and 2.8, PDK-listed checks are no longer enumerated
at loading time (`_DRC_CHECKS`, `_SIGNOFF_CHECKS`, `_TABLE_CHECKS`, and
`_READING_PROGRAM_CHECKS` are deleted): `_block_checks` declares only the stage
targets (`name_<pdk>_signoff_reports`, `name_<pdk>_signoff`, and of a target
without a layout `name_<pdk>_circuit_signoff_reports` and
`name_<pdk>_circuit_signoff`) plus Ledare's own invariants, and rules read
`PdkInfo.checks` and `PdkInfo.list` at analysis. *Rejected:* the built files as
rules that read the block's own provider (a cycle, as `name` returns them); the
purity test as a rule (it checks the files that the BUILD file names, and a
variant has none); the sweep's arguments in its `args`, formatted by the macro
(a variant's sweep, which the proposal gives every variant, would name its
block's entry points, which only the block's BUILD file states); a block's file
itself where it merges no values, an alias, as it was until commit 333a32fbf (a
comment in the StrongARM's gf180mcuD file reran 180 actions, 167 of them
planning, in a build of every sign-off table).

**A variant is made from its block's target: the block's code, its own files and
loading-time facts.** `ledare_variant` and `ledare_block` share one
implementation. A variant's `name` is `_block`, the rule of a block's `name`,
with the block's target in its `deps` in place of `name_code`: it forwards that
target as a block's forwards its code, so that a parent imports the block's code
through the variant, and returns LedareBlockInfo with the block's entry points
(generator, spec, layout) and children, read from the block's provider, and the
variant's own label, processes, built `.binpb` files and extracted exceptions.
Its built files, `name_<pdk>_parameters` and `_requirements`, are
`_block_parameters` and `_block_requirements` given `block`, which run
`//ledare/params:merge_parameters` over the block's built `.binpb` files (with
Stage 1 `_block_proto_binary` for any raw variant `.txtpb` overlays), passing
the block's children so that their fields are filled in again after the
variant's values, which may not set them. `_block_checks` makes its checks from
its `name`, as a block's, and its `name_schematic`, which forwards the block's.
So a variant has no code, binaries or purity test of its own, and in another
package it depends on the block's targets, never on its sources. What BUILD
files choose when they load is the variant's own, as they can't read another
package's: its processes, the keys of its files and its `processes`; whether it
has a layout (`layout`, below); its spec checks' shards and its layout's tests'
size; and its `exceptions` and `unfinished`, with Ledare's defaults (a variant
may share its block's file through a `ledare_exceptions` target that names both,
whose file names both targets; signoff.md, "A check's accepted shortfalls and
opt-outs live in the target's exceptions file; ..."). No entry is inherited from
the block, as each is a claim about sizes and the use (the current mirror's "the
cell 31 % larger, past its area limit" isn't true of its `ratio1`), and
`unfinished` makes its `name` fail to build, as a block's. Its simulations'
schedule is the block's, as it follows the spec, which it shares; its number of
stages, which its pools' rounds are declared by when BUILD files load, it states
where it isn't Ledare's default, and its `name` fails to analyse where it
differs from the block's provider (netlists_and_simulation.md, "A pool's stages
are declared by the number that its block or its variant states, ..."). Its
targets are a block's fixed set, known before its block is analysed: those of a
layout, unless it states `layout = False`, and the children test, which reads
the children from the provider. A variant without a layout, `layout = False`, is
of a block with one or without: of one with, a model of the block at other sizes
that nothing draws, such as the sizes at which the block's extraction gives its
currents, for a parent that is still a schematic. Its targets are a block's
without a layout, the checks before layout and the circuit-only sign-off
(signoff.md, "A target without a layout has a circuit-only sign-off, ..."); it
takes no `layout_golden`, and `name_exceptions_extract` refuses in its
`exceptions` the checks that read a layout's cells. Its `name`, `_block` with
`layoutless`, gives none of its block's layout in its LedareBlockInfo (`layout`,
`diagram`, `layout_script` and `layout_edit` are None), so that every rule that
asks whether a target has a layout takes it for one without: a parent with a
layout refuses it as a child, as it refuses a block without one, and a parent
without one places it; its sign-off table is a block's without a layout; and its
spec check leaves the tests that need the drawn layout Unchecked (specs.md, "A
spec check before layout reads none of the block's layout, ..."). Its parameters
and its requirements, which every target of it needs, fail to build, naming the
block and the fix, where it has a layout, as `layout` defaults, and its block's
provider has none. That is what it costs: removing a layout from a block breaks
every variant of it, in every package, until each states `layout = False`; and
adding one breaks none, its variants without a layout staying so, unchecked
after layout, until each drops `layout = False`, which a parent with a layout
that places one asks for. They fail so too on a process that the block lacks,
and for a block without a spec, which nothing can judge and which can't be used,
also as `name_library`, as a parent's parameters do for such a child; both rules
check the block alike (`_variant_block`). Whether it is in the package of the
block whose parameters message it is, which decides what it may set
(schematics.md, "A variant states its parameters as what differs from its
block's, ..."), the rule that builds its parameters reads from its own label and
LedareBlockInfo's `owner`, that block's Label, which a block makes of its
`block` in its own target's repository and a variant copies from its block,
compared by repository and package (block_info.bzl, `exposed_by`); the children
test takes no target of the same owner's code for another block's. *Rejected:* a
rule of its own for a variant's `name` (two rules that forward a target and fill
in one provider alike); a variant's parameters merged over the block's without
its children's filled in again (the block's unfilled parameters are no target;
and the merger would take the children's fields that the base has for the
variant's own); its own merger and checker, as a block per size had (a binary of
the block's code per variant, which only the block's package can make); a
variant's own schedule, otherwise than its block's (no variant of this
repository's had one, and the count that it states can only be checked against
the block's); refusing a variant of a block without a layout, as commit
93dec1937 did (such a block is accepted, and its variants are as useful); the
layout's targets for it, passing trivially (a DRC of nothing that passes
misleads); `has_layout`, a fact of its block's that a variant stated, held to
the block's provider both ways, beside a sweep's own `layout`, whether a variant
of a block with a layout drew it, as both were until the user's decision of
2026-12-06 (two attributes of one choice of targets, and a variant of a laid-out
block could be no schematic's model: a downstream converter's model of a
laid-out child at the sizes that its extraction gives took a copied block, and
one of each parent above it, 2026-12); a variant without a layout of a laid-out
block that keeps the block's layout in its LedareBlockInfo, as a sweep's did (a
parent with a layout would take it for a child with one, and fail where its
layout action found no cell); the block's known failures for the variant
(reasons about other sizes); the package compared in the macro (a flag that the
action would trust, where the rule's labels say it); the package of the target
that the variant names (a variant of a variant or of an alias in its own
package, outside the block's, would set any field); the owner found by comparing
modules (exact only by the label); `owner` as the `block` string,
`//<package>:<name>`, made a Label in ledare.bzl, which resolves it in Ledare's
repository, so that in a project that uses Ledare every variant was taken for
another package's, also in its block's own (reported from a downstream
converter, 2026-12).

**A variant or a sweep without a layout names the blocks below it whose
extractions it simulates by their targets, each with a level of `pex`
(`pex_overrides`), at any depth, and nothing of it is inherited or taken from a
child.** `checked_pex_overrides` (`ledare/block_info.bzl`) walks the target's
effective children and refuses, by name, a target that isn't below it, one
without a layout, and one that stands only inside a named block's extraction.
`"none"` is what every unnamed block has. It is refused on a target with a
layout, whose extraction is one flat netlist with its children's wiring in it.

- **By target, not by field or path.** A block two levels down has to be named,
  as the downstream converter's comparator's children are, and a label is how a
  BUILD file names a block already. A path of fields (`"comparator/preamp"`)
  would be one more syntax for an identifier, and a path of instances
  (`"XCMP/XA"`) is known only once the schematic is built, when it is too late
  to say which layouts to build. Two places of one target have one level; a
  variant tells them apart, as it does for their sizes, also one that changes
  nothing: `splice` names each target's extracted module after the target, not
  after its circuit alone.
- **The simulated target decides.** A child that states `pex_overrides` states
  them for its own checks. Its parents start from its schematic
  (`RunnerPoolInfo.unspliced_block_under_test`), and a variant of it states its
  own.
- **A block without a layout is refused, not searched for drawn blocks below
  it,** so that each line says what is simulated.

It replaces `child_forms` (`docs/proposals/done/child_forms.md`), whose fields
took `"extracted"` or `"schematic"`, the latter for a child that itself carried
forms: a parent needed another variant of a child to reach below it, and had to
restate that it was one. *Rejected:* one level that children inherit from a
parent without a layout (`pex = "reduced"` would mean the block's own extraction
of one target and whatever is drawn below it of another); on a `ledare_block`
(it would change what a block's check before layout means).

**A sweep's targets are `testonly`, which Bazel refuses to every target that
isn't, and a sweep's variant is placed only by its own sweep's variants, checked
on its provider where one sweep's target builds on another's; `ledare_sweep`
alone makes a variant a sweep's; and nothing of a sweep's that a wildcard of
rules reaches draws a layout or simulates, but its check, which plans its
variants' first round (the lead's decision 4 on proposals/done/bazel_sweeps.md;
its step 0; the user's decision of 2026-12-03 on the check of step 1's first
part; proposals/done/looks.md, step 14).** `ledare_sweep`, which
ledare/sweep/sweep.bzl gives any package, makes each of its variants through
`_sweep_variant`, a private symbolic macro of ledare.bzl that shares
`ledare_variant`'s implementation, whose `name` is `_sweep_block`, `_block` with
`sweep`, the sweep's whole label, `native.package_relative_label(name)`, its
repository's name included, which LedareBlockInfo carries and an alias forwards.
Every target that a sweep declares is `testonly`: each variant's and every
target of its checks, which the implementation declares `testonly` where `sweep`
is set, as `_sweep_variant` alone sets it (`_block_checks`' and
`_layout_targets'` `testonly`; None, the package's default, for every other
block and variant); its child variants' and their values; and the sweep's own,
its variants' values, its exceptions' extraction and merge, its entries, its
suite, its table, its manifest and its reader. `ledare_block` and
`ledare_variant` take no `testonly`, as they inherit no common attribute, so
Bazel refuses a sweep's target to every block and variant that no sweep made,
and to every target of theirs, through any attribute at any depth, as it refuses
a layout's edit ("One of Ledare's fixtures, under //ledare/tests, may edit what
its stick diagram drew, ...", above): a block's code, its verification and what
its checks read, a variant's parameters and values' files, and a schematic's or
a layout's file, a genrule's of a sweep's among them, naming the first target
that isn't `testonly` and the sweep's that it depends on. A label of a sweep's
target's output file, as `<sweep>_<variant>_<pdk>_parameters.binpb`, is held so
too where `--incompatible_check_testonly_for_output_files` is set, as this
repository's .bazelrc sets it, which Bazel 9 leaves unset, and
project_template/.bazelrc recommends: a project that adopts Ledare without it
can still name a sweep's output file directly, from a target that isn't
`testonly` (the review of `testonly` in step 1's first part, which named one
from a variant's overlay, a filegroup and an alias). `testonly` targets may
depend on each other, so the edges between sweeps are checked on the provider,
naming the variant and its sweep: a child, of `_block`, `_block_parameters` and
`generator_file`, refused but of a variant of the same sweep; and a variant's
block, of `_block` and `_variant_block`, which the rules of a variant's
parameters, their file and its requirements call, and of `ledare_values`,
refused of any sweep, as a sweep makes each variant of the block itself, so that
no target of a variant, built directly, reaches a sweep's variant around the
check. The other edges between `testonly` targets are open: a block of a package
whose targets default to `testonly`, as Ledare's fixtures' do ("Standalone
fixture packages under `ledare/tests/` default to `testonly`.", above), may
depend on a sweep's target through its code or its verification, and so may a
sweep's own verification, which may be `testonly` as the sweep's targets are; no
target that isn't `testonly` depends on either, so nothing kept builds on a
sweep's variant. A sweep's tests are tagged `manual`, so that no wildcard runs
them, and its variants declare no suite of a check ("Generated checks have a tag
per check ...", above); and so is every target of its variants that draws a
layout or reads a report (`_block_checks`' `swept`): the layout's build targets,
its LVS and extraction, and the tables' binaries, which then have no launchers,
as `//ledare/tables:render` finds launchers by their tag, manual or not, and
selects `//...` by default. So nothing of a sweep's that `bazel build //...`
reaches draws or simulates, nor a build of any wildcard of rules, `:all` too; a
wildcard of every target, `:*` or `//...:*`, selects the files that rules
generate as well, the `manual` ones' among them, a variant's GDS, LVS report and
extraction (`_layout_targets`), and so builds them, which no tag prevents. A
sweep that a block's README or a decision cites may be kept beside the block,
with a comment that says what question it answers (docs/sweeps.md, "Keeping a
sweep"), at the cost of its check, `<sweep>_check`, its one test that isn't
`manual`: it builds the first planning round of each variant's spec pool before
layout on the sweep's PDK (`first_round_name`), with the sweep's `tests`, which
builds the variant's parameters and netlist, needs no layout and solves nothing,
so that a change of the block that a kept sweep no longer builds or plans
against fails `bazel test //...`. It doesn't prove a variant's layout, its pool
after layout or what a search plans in a later round; building the sweep by its
name does, as its suite names its entries, unchanged.
framework_tests/private/sweeps holds both of a sweep with a layout and of one
without (`sweep_tests_manual_test`): every test of the sweep's but its check
`manual`, and its targets that aren't reaching no action of a layout and none of
a solve, `LedareSimulate`. A test's sweep (`rules_for_tests.sweep`) whose
variant's layout can't be drawn says so (`undrawable`), which tags the pools
that read the layout `no-pool-gate`, so that `pool_gate` skips them, a tag that
the gate refuses outside //ledare/tests/; so a fixture whose layout can't be
drawn, `ledare/tests/layout_size_test`'s `gapped_pinned`, has every target that
`_block_checks` declares, and its check before layout's test holds it, while
`bazel build //...` draws none of it. *Rejected:* a sweep's reports built under
a wildcard, as docs/sweeps.md promised users until proposals/done/looks.md, step
14, withdrew it with the lead's agreement: a package that held a sweep drew each
variant and ran its checks on every `bazel build //...`, through the tables'
binaries and launchers, which hold every report in their runfiles, so a sweep
worth keeping beside its block couldn't be, and `//ledare/tables:render`
rendered every sweep's variants' tables; the test's switch, `layout_manual`, set
for every sweep, which tagged the layout's pools `no-pool-gate` too, which
`pool_gate` refuses outside //ledare/tests/ (it is `undrawable` now, which says
that alone); a sweep's variants' launchers kept and tagged `manual` (the
renderer finds them, manual or not, so its default `//...` still built every
sweep's reports); a later planning round, or the pool, as the check (a later
round reads what an earlier stage solved); no check at all (a change of the
block that broke a kept sweep would show only where the sweep was built by its
name); the fixture's check wired by hand beside no layout (it held nothing of
`_block_checks`, which could give the check before layout the layout again
unseen); `target_compatible_with` on the layout (its incompatibility reaches
every target that depends on it, so a regression that gave the check before
layout the layout would skip its tests silently rather than fail them).
Membership can't be forged: the public `ledare_variant` has no `sweep`, which
Bazel refuses when the file loads; `_sweep_variant` and `_sweep_block` are
private to ledare.bzl, and `rules_for_tests.block`, `_block`, has no `sweep`;
LedareBlockInfo's file loads from `//ledare/...` alone; two sweeps of one label
are two targets of one name; and a sweep of the same name in another package or
module has another label. A rule of a project's can still drop the provider,
forwarding a variant's code alone, which is then no child and no variant's
block, and `testonly` as the variant is. A sweep's variant may set and clear any
field of its block's parameters, wherever its package is (decision 4; the
proposal's step 1): its values' writer and its parameters' merge are rules of
ledare.bzl's own, private, with `sweep`, `_sweep_values` and
`_sweep_parameters`, which share `ledare_values`' and `_block_parameters`'
implementations and run without `--exposed-by`; the values' rule's
implementation is in values_rule.bzl, which only Ledare's packages load, as
values.bzl, which any package loads, can't hold what ledare.bzl reads of it
privately. A variant that no sweep made, outside its block's package, still sets
only what the block exposes. A child variant that a sweep makes, where a variant
changes a child's fields (`ledare_sweep`'s `children`), is a variant of that
sweep's, placed by its parent variant, of the same sweep, and by no other
sweep's, of the same name in another package too, as that one's label is its own
package's. No two of a sweep's targets, nor of the files that they name as
outputs, have one name, which Bazel would refuse when the BUILD file loads:
`sweep_problem` compares the names of the targets and outputs that the sweep
declares on its process, with its layout drawn, not drawn or none
(`sweep_targets`, ledare/sweep/sweep_parts.bzl), and refuses a variant by which
two would have one, as `x` beside `x_facts`, whose `<name>_x_facts` `x`
declares, or beside `x_gf180mcuD_parameters.binpb`, a file of `x`'s;
`sweep_targets_test`, a finalizer that reads its package's targets and the files
that they name, holds those names to what each of Ledare's sweeps declares.
framework_tests/ private/sweeps holds the edges between sweeps of step 0, each
refused on the provider of a `testonly` target of the rule that the macros use,
as another sweep's would be; the targets that aren't `testonly` that Bazel
refuses, a block's code through each attribute that forwards it, its
verification, a spec and a schematic that a genrule wrote of a sweep's, a
variant's parameters and values whose file is a sweep's, and a sweep's output
file named by its own label, from a variant's overlay, a filegroup, and a
filegroup that names it through an alias, which Bazel refuses at the filegroup's
edge rather than the alias's, as the alias forwards the file; and the forgeries
that fail when a file loads, the values' and the merge's `sweep` among them.
ledare/tests/ estimates_test holds the edges of a child variant, by
`rules_for_tests.sweep`'s `placements`, which declare parents of the fixture's
own sweep, `_sweep_block` and `_sweep_parameters` directly, and so refuse a
caller outside the packages of Ledare's own tests, //ledare/tests/..., compared
by its label's repository too, as ledare.bzl is any module's to load (the review
of step 1's first part, which declared them from a module of its own). So the
comparison of the sweeps' whole labels in a child's check (`_swept_children`)
guards placements within one repository, and no module that uses Ledare can
reach it, as the proposal's gate M showed with a module of its own
(framework_tests/downstream_sweep/check.sh): since step 1's first part,
`ledare_sweep`'s `children` makes a variant of the child that it names, which
its own variant places, rather than placing that child, so a sweep of the
module's, at the package path and name of one of Ledare's, can write a placement
of that sweep's child variant only with `placements`, which `_of_ledare_tests`
refuses when the file loads, by its repository; and naming Ledare's child
variant as `children`' child, which the sweep would make a variant of, is
refused at analysis by the visibility of Ledare's test targets, and were they
visible, by the check of a variant's block (`_swept_base`), which refuses any
sweep's variant, wherever the sweep is. *Rejected* for the gate: a public
fixture in Ledare's test packages, so that the module's case reached
`_swept_base` past the visibility, which would test that check, not the
repository's (the lead's decision of 2026-12-03). *Rejected:* an aspect that
followed each attribute through which a block's code and its verification reach
a sweep's variant (`_swept`, of step 0 and step 1's first part), as
`_depended_on`, through `deps` and `data`, had before it: four reviews each
found inputs that it didn't follow, a filegroup's sources, a verification's
libraries, a spec that a genrule wrote, then a variant's parameters and values'
files, a schematic's and a layout's files that a genrule wrote of a sweep's, a
descriptor's `option_deps`, a standalone verification and requirements, and a
fixture's layout edit and golden notice; and it was applied to every block's
code and verification, 3,835 applications in an analysis of `//...`, whose
removal took it from 8.0 s to 7.6 s, the median of six; refusing a `testonly`
block or verification (a project's fixtures' package may default to `testonly`,
as Ledare's do); visibility, as a variant's `name` unusable and its library
private, which an alias in the sweep's package re-exported (the proposal's
review); a public `sweep` attribute of `ledare_variant`, by which any consumer
could claim a sweep's label and place its variants; `sweep` on `_block` itself,
which `rules_for_tests` gives every package that loads ledare.bzl; a sweep's
variants by their package's path, as `scratch/`'s, a convention of this
repository's ("Ledare is a Bazel module that other projects use, ...", above);
the sweep's package and name without its repository (a module's sweep at the
same path would pass); for a sweep's values and merge, a public `sweep` of
`ledare_values` or of the rules that `rules_for_tests` gives, by which any
package could claim a sweep's authority; a variant's name compared with the
prefixes of the sweep's other names, which refused `values_x_custom` beside `x`,
whose values are `<name>_values_x_<pdk>` alone, and passed `x_facts` beside `x`.

**A variant may put its own children and verification in place of its block's,
clear fields of its block's parameters, and inherit what its block takes of
Ledare's estimates, as a sweep's variants need them
(proposals/done/bazel_sweeps.md, step 1).** `ledare_variant`'s `children`, a
dict from a field of the block's children to the variant's child there, puts it
in place of the block's, the block's other children staying: the variant's
`name` and its parameters' merge take it (`_child_variants`), its parameters
fill that field from it, its layout places its cell, from its `name_cells`, and
its checks read it, as a parent's do its children. Its per-PDK sign-off
baselines (`<name>_<pdk>_child_baselines`) and its laid-out sign-off arguments
(`signoff_arguments`) likewise merge its base block's
`<base>_<pdk>_child_baselines` with its replacements' at analysis by field
(`effective_child_baselines`, checking canonical repository-qualified `Label`
and process name against `LedareBlockInfo.children`, without creating a cycle
through `<name>_<pdk>_child_baselines`), as its matching index merges
`<base>_<pdk>_matching_evidence` (`effective_matching_evidence`): unchanged
fields keep the base's baselines, replaced fields take their replacements', and
neither the base block's own verdict nor a replaced child enters its merged
baselines, its sign-off arguments, or its `<name>_<pdk>_signoff_tree`
(proposals/done/inherited_shortfalls.md, step 2). It must be in place of a child
of the block's, of that child's code, its generator file the same File, as the
block's generator file, which the variant shares, holds its child's generator;
with a spec; and with a layout where the variant has one. `verification` names a
`ledare_verification` whose spec of data, hooks and libraries the variant's
`name` gives its checks in place of its block's (`_variant_verification`), of
the block's parameters message and of its requirements message, as the variant's
requirements merge over its block's; its `name_measurement_types` is then the
verification's. `clear` names paths of fields of the block's parameters that
`merge_parameters` clears of the block's built file before the variant's merges
over it (schematics.md, "A variant states its parameters as what differs from
its block's, ..."); the clearing is the merge binary's own, in
merge_parameters.rs, so that the params crate, which the sign-off planners and
the Python extension link, is unchanged, and the binary's change reran every
parameters' merge once, with the same outputs. `inherit_estimates` gives the
variant's LedareBlockInfo its block's extraction's files of what it takes of
Ledare's estimates, of each kind and with their reasons, and of its figures for
its devices' transients, on the variant's processes, in place of its own
(`_inherited_estimates`), read at analysis, as no macro can read them when BUILD
files load; such a variant names no exceptions file of its own, which the macro
refuses, as the block's would hide its declines and overrides. A sweep's
variants inherit so, with the sweep's own over them: its exceptions file, of
`estimate_decline` and `estimate_override` entries alone, extracted as a
target's by the sweep's own facts, whose files `_sweep_estimates` merges over
the block's, the sweep's in place of the block's of the same estimate, each of
its reasons naming the sweep (ledare/exceptions/sweep_estimates.rs), refusing
any other entry, as a sweep's variant lists no shortfalls, and any estimate of a
check's figure, which no kind of the simulations' files holds and the sweep's
checks hold as the block's actions do, so that no column would follow it (the
review of step 1's first part, whose decline of the hot carriers' was dropped
without a word): a Rust binary beside the extraction's, on its crate's public
parser, so that the extraction's own program is unchanged, as the build's
programs move from Python. The sweep's reader takes the sweep's files of them by
the build's events, as an entry of its suite of no variant's, not by its
runfiles, so that it runs where their extraction failed, and names the failure,
every check that reads no estimate standing. A sweep's child variant has a
layout where its sweep has one (`ledare_sweep`'s `layout`), as a parent with a
layout places its children's cells, and none in a sweep without layout, whatever
its block has. *Rejected:* a child's fields set in its parent's values, which
the build fills in from the child's target and refuses, and which would place a
cell that no target declares, as a sweep file's variant does; a child of another
code, whose cell the block's generator wouldn't make; a verification of another
requirements message (the variant's requirements merge over its block's);
clearing in `write_values`, whose overlay can't unset a field, or in the params
crate (every planning action would rerun); clearing a required field (the merge
checks its base whole); a sweep's estimates as dicts of its macro (the last JSON
of a BUILD file's for what an exceptions file states for every other target,
symbolic_block_macros.md's decision 7) or without reasons (the extraction
refuses a blank one, and a variant's tests read them); inheriting beside a
variant's own exceptions file (two files of one target's estimates, which no
extraction merges); the merge in Python, a new program of a block's build path;
the sweep's estimates in its reader's runfiles (a failed extraction kept
`bazel run` of it from starting); a child variant of its own block's layout,
which a sweep stated of each child without one (`children_without_layout`), as
it was until the user's decision of 2026-12-06 (it drew the child variants of a
parent that draws none, which a sweep of the child draws as well, at the cost of
an attribute that only restated each child's layout).

**A block declines one of Ledare's estimates in its exceptions file
(`estimate_decline`), with why, or gives its own figure in its place
(`estimate_override`), by PDK, with why; each is the target's own, and a
parent's spec follows the parent's alone, for its children's devices too
(decided by the user: proposals/done/estimates.md, decisions 5 and 6;
proposals/done/symbolic_block_macros.md, decision 7).** An `estimate_decline`
names an estimate of `ESTIMATES` (ledare/listing.bzl) and why, and an
`estimate_override` the estimate, its figure and why, each scoped by `target`
and `pdk` as the file's other entries are, an entry without `pdk` on each of the
target's processes that has the estimate:

```
estimate_decline {
  estimate: "estimated_resistor_mismatch"
  why: "..."
}
estimate_override {
  pdk: "sky130A"
  estimate: "estimated_gate_body_voltage"
  figure { name: "core: pmos" value: 2.45 }
  why: "..."
}
```

They are no check's listings (signoff.md, "A check's accepted shortfalls and
opt-outs live in the target's exceptions file; ..."), so that a writer may "make
the call about how conservative they want to be", as the user asked. Each works
as `unchecked` does, a name and a reason, strict both ways, under its own rule:
it is refused where nothing in the block rests on the estimate, as its reports
record it, which each PDK's spec test judges of its own, and of a check's figure
the check's test, by how many items its report says that the check held to the
estimate, until an estimate of two PDKs comes (then the sign-off table, which
reads every PDK's reports, could judge a decline, which holds on each). A
decline of a check's figure leaves the check's line Unchecked, with the reason;
an override gives, in the estimate's unit, `value` of an estimate of one figure,
and of one of several, as |V_GB| per class and polarity, a `figure` for each
that it gives, by the figure's name ("core: pmos"); a rule, as the well bias,
takes none, and a block declines it or lists what falls short. The target's
extraction (`name_exceptions_extract`) refuses what loading a BUILD file refused
of the attributes before them (`check_estimates`, which went with them): an
estimate that the process lacks, a mismatch in a target without a spec, a
finger's stress without a spec and a layout, a check's figure without a layout
but where a check that runs on a circuit alone reads it, on each process of the
entry, which its circuit-only sign-off runs (signoff.md, "A target without a
layout has a circuit-only sign-off, ..."), one estimate both declined and
overridden on a process, an override of a rule or of a figure that isn't above
0, a figure of one that the estimate doesn't have, and a blank or line-breaking
reason. Of a column of the electromigration limits above the PDK's hottest,
which the pool's planning reads, an override gives the block's own derating of
the hottest, at most 1, and a decline can't pass (the coordinator's calls on
commit 9e5cdc518): at a use's temperature that the PDK covers, as sky130A's
uses' 90 °C, nothing rests on the column, and the test refuses the decline; at
one above the hottest, as the inverter's 125 °C there, the use is then
uncovered, and its checks fail (pdks_and_tools.md, "A check's figure that the
PDK leaves out is filled from Ledare's estimate ..."). A variant's are its own,
as its listings are; a shared file's entry scoped to the block (`target:`)
doesn't reach its variant, unless it inherits its block's whole
(`inherit_estimates`), as a sweep's variants do, with the sweep's own over them
("A variant may put its own children and verification in place of its block's,
...", above). A parent's planning reads the parent's own alone, though its spec
simulates its children's devices flat, so a child's decline or override, given
for its own use, reaches its own tests and no parent's: a parent that takes none
rests on Ledare's estimate for its children's devices too, the safe direction.

What a simulation reads of them is a file of the extraction's, per process and
kind (`ESTIMATE_KINDS`: a mismatch, a finger's stress, and what the pool's
planning reads), holding the names declined and each override's value, sorted,
and nothing else (`TakenEstimates`); the tests, the tables and the sign-off
view's data read the reasons, and of a check's figures the block's figures, from
files of their own, per process and reader (`ESTIMATE_REASON_READERS`: the
spec's, each check's that reads a figure, and the table's). So an edit of a
reason, a comment, an entry of another process or of an estimate that an action
doesn't read changes no byte of what any action reads, and reruns the extraction
and the tests and tables that read the reasons alone. Every block and variant
has an extraction, of no file where it names none, whose files of the kinds of
estimates are then empty, at the same paths, so that a block's first exceptions
file changes neither a path nor a byte of a simulation's inputs; and every block
compiles its own answers files of the pool's programs and of the
electromigration report from its file of what the planning reads, whose bytes
are the PDK's own where it takes none (pdks_and_tools.md, "A check's figure that
the PDK leaves out is filled from Ledare's estimate ..."). In the same
extraction action, every target with an exceptions file also writes two
reason-free `EffectiveInputs` files per process (exposed on `LedareBlockInfo` as
`effective_inputs` and `inheritable_effective_inputs`, producing 0 bytes when
the file states no effective inputs on that process); where a target names no
exceptions file, `_exceptions_extract` writes 0-byte empty `EffectiveInputs`
proto3 files directly at the same paths without running `exceptions_extract`, so
gaining a first exceptions file that changes no effective inputs changes neither
path nor bytes. `effective_inputs.binpb` holds every declined estimate, every
scalar (`name == ""`) and named multi-figure estimate override across simulation
and check estimates, every transient figure, and every opted-out check key on
that process (expanding `opt_out_follows` followers), each sorted canonically so
edits to `why`, comments, `known_violation` or `guideline_decline` leave its
bytes unchanged; `inheritable_effective_inputs.binpb` is identical with
`unchecked` cleared. A variant with `inherit_estimates = True` takes its base
block's `inheritable_effective_inputs` filtered to the variant's own `processes`
as both `effective_inputs` and `inheritable_effective_inputs` (overlaid by
`_sweep_estimates` in `ledare/exceptions/sweep_estimates.rs` for sweeps with
their own exceptions file, preserving the base's transient figures and empty
`unchecked`), so inheriting estimates never leaks a base block's `unchecked`
opt-outs while giving downstream readers a single `EffectiveInputs` file per
target and process (proposals/done/inherited_shortfalls.md, step 1). *Rejected*
(decision 5): one attribute by PDK for both, an entry without a value declining
(a missing value would be the difference); the declines as keys of `unchecked`,
with the opposite rule for those keys (a reader would have to tell the rule by a
key's prefix); the overrides in `known_violations`' `at_most` (it accepts a
ratio to a figure that stays the estimate's, and a model's data has no shortfall
to list). *Rejected* (decision 6): each child's following its devices into the
parent's simulation, or a unit left at nominal if either declines (a child's
reason, for its own use, would change a parent's results unnamed by the parent);
a parent that must repeat its children's, which the BUILD file checks (it would
force a call that may not apply to the parent). *Rejected*
(symbolic_block_macros.md): the two left as attributes of `ledare_block` and
`ledare_variant` (the last JSON of a block's BUILD file, for what the exceptions
file states the same way for every other claim); the simulations reading the
exceptions file, or one file of the extraction with the reasons (an edit of a
reason would rerun them); each reader filtering a process's one file of reasons
by the estimates that it reads (an edit of a reason would rerun every test of
the process, where a file per reader reruns those that read the estimate);
choosing the PDK's shared answers file at analysis where a block takes no
planned estimate (a rule can't read the extraction's file, and choosing by
whether the block has exceptions would rerun its pools when it gained its
first). *Rejected* (proposals/done/inherited_shortfalls.md, step 1): passing a
base block's full `EffectiveInputs` to `inherit_estimates` variants (would leak
the base's `unchecked` opt-outs onto variants that do not inherit opt-outs), or
stripping `unchecked` in a separate action per variant (adds an extra action
where the extraction already writes all target outputs).

**Blocks declare their groups at the levels their targets ask for, and list what
their layouts fall short of, each with why.** Every block whose transistors must
match declares them (the current mirror, the three OTAs, the preamplifier, the
StrongARM, the double tail, the mirror bank and the folded cascode; the
capacitor array and the divider have declared theirs since groups got levels),
at the level that the group's role and the block's target ask for, the spec's
limits or a use the block is drawn for: precise for comparators' input pairs,
the low-offset OTA's pair and load, the folded cascode's pairs that make its
offset, and the mirror bank's array, drawn for a DAC's sources as well as for
the bias that its spec covers; moderate for the input pairs and loads of
amplifiers whose spec limits the offset that their mismatch makes (the base and
the fast OTA's), latches, loads, ratioed mirrors (among them the folded
cascode's that set its sinks' current against its tail's) and switches whose
mismatch is a fair part of an offset; minimal for tail and bias mirrors that set
only a current, cascodes and reset switches. Each README's "Matching" says why
each group has its level and what its layout meets. The layouts are as they
were: what they fall short of is in their targets' exceptions files, under
`matching` and `symmetry`, rule by rule (`M3+M4: end_dummies`), with a reason of
its own (which nets' columns, which end of which run of diffusion, which layout
would meet the rule and what it cost), and every matching test passes. The
parasitic rules of step 5, which came before this step, hold the groups too: the
spec of each block with a DC operating point declares the one that its tests
simulate (`@operating_point`: the current mirror at 10 µA in, the OTAs as the
followers that `test_operating_point` measures, the preamplifier with its inputs
equal, the mirror bank at its reference current, the folded cascode with its
output where it idles), at which every group's drops are within their limits,
the folded cascode's MB1 and MB2 nearest (199 of 262 µV); the clocked
comparators, which have none, name `drops` in their targets' exceptions files
(`unchecked`); and two groups fall short of the same coupling: the mirror bank's
bank, whose outputs' drain wiring doesn't follow their fingers, and the folded
cascode's mirror M9, M10, with `x` beside one's drain and `out` beside the
other's. Every symmetry test passes. Of the 57 groups and PDKs, the 17 minimal
ones meet their level and none of the 24 moderate or 16 precise ones does:
dummies are missing in every block but the mirror bank, whose dummies were then
the schematic's (now its rows'), and some not only at a row's end; other nets'
columns cross 15 of the 16 precise cases' gates; the OTAs' moderate pairs and
loads and the StrongARM's and the double tail's input pairs are plain pairs;
mirrored single fingers face opposite ways; and a ratioed mirror's ends have
shorter diffusion. proposals/done/matching.md's steps 6 and 7, dummies and gates
clear of columns, are what most of the entries wait on. *Rejected:* levels
lowered to what the layouts meet (the tests would pass and say nothing of what a
layout lacks, and steps 6 and 7 would have nothing to show), such as the fast
OTA's pair and load minimal because its plain pairs keep `x` and `out` short for
its bandwidth (its spec limits the offset that their mismatch makes, 23.8 of 30
mV on SKY130, and the reason why its layout falls short belongs in its target's
exceptions file); changing the pictures in the same change (what is drawn, the
post-layout results and the READMEs' measurements would change with it, and a
picture is a trade-off that a sweep compares, as the StrongARM's and the double
tail's were); one reason per rule for every block (a rule falls short for
different reasons in different groups, a missing dummy at a row's end, at the
axis or beside fingers of another width, and the reason is what tells a reader
what would fix it); one change per block, as proposals/done/matching.md planned
(the same declarations and reasons nine times over, reviewed more easily
together); the drops listed as unchecked in the blocks that have a DC operating
point, rather than declared (a spec that could declare one and doesn't is what
the symmetry test fails, so that a forgotten one shows, and the benches build
the testbenches already).

**The blocks offer their precise groups kept clear, and adopt it where it costs
little.** The Miller OTA (`pair_columns` and `load_columns`, its pair's row and
its mirror's) offered its precise groups' rows in a group whose columns are
clear, by a parameter (`ledare.Stack.Group.Columns`; unset, or `ANY`, drew the
rows without a group), as the StrongARM did (`input_pair_columns`), until their
rows-engine layouts went; the Miller OTA's diagram states the rows clear. A
sweep of each on each PDK through layout, DRC, LVS, the matching test, the
symmetry test and the spec after layout weighed the two sides (the blocks'
READMEs; after layout, worst over each test's conditions; "metal" is other nets'
`m3` over each member's gate area, the matching test's "no unrelated
conductors", whose limit is 1 %):

| Block, PDK: groups kept clear | Cell | Spec after layout | Metal over the precise gates | What else moves | Adopted |
| -- | -- | -- | -- | -- | -- |
| StrongARM, sky130A: the pair | 155 → 194 µm², over the limit of 193.75 µm² | passes but for the area; decides in 388 rather than 386 ps, with 0.412 rather than 0.403 pJ | 12.5 % → none | the clock's wiring 4.07 → 7.20 fF, its coupling to each input 0.169 → 0.227 fF | no |
| StrongARM, gf180mcuD: the pair | 257 → 309 µm², 20 % more (limit 321 µm²) | passes; 689 rather than 695 ps, 1.52 rather than 1.51 pJ | 2.67 % → none | the clock's wiring 3.55 → 6.65 fF, to each input 0.029 → 0.212 fF | no |
| Miller OTA, gf180mcuD: the pair and the mirror | 2930 µm², the same | 0.8 % or less | 4.5 % and 10 % → none | `out`'s coupling to each input 1.12 → 0.33 fF | yes |
| Miller OTA, sky130A: the pair and the mirror | 1366 → 1443 µm², 5.6 % more (limit 3500 µm²) | 0.3 % or less, over the passive corners too | 14.1 % and 5.5 % → none | `out`'s coupling to each input 1.02 → 0.37 fF | yes |

A block adopts clear where the spec after layout passes, the metal over its
precise groups' gates falls, the cell grows by less than an eighth (half of the
quarter more than the cells' areas that most specs' area limits allow, commit
c4fadabc0), and it adds little to a coupling that the block's README counts as a
cost. What clear buys, metal kept off a gate, no model here simulates (the
gate's coupling to that metal is in the extraction, but stress and the
interface's passivation are in no model), so it shouldn't take most of the room
that the limits leave for a search and for the layout's changes, nor what the
block measures against. A diagram states the rows that it keeps clear
(`keep_clear`) rather than offering a group: the low-offset OTA's keeps both its
quads clear at no cost, as its pins are pieces of its routing and its inputs
cross beside its pair, so nothing but each quad's own nets crosses them. The
Miller OTA kept its pair and its mirror clear on both PDKs: on gf180mcuD the
columns kept off fit within the width that its second stage's row set, and on
both `out`, which steps by the full scale, no longer crossed its first stage;
its diagram keeps them clear too. The StrongARM states nothing clear. Its
default layout, the routing picture, couldn't: its clock, an aggressor, rose
from the tail's gate over the pair on two columns, mirror images that couple it
to both inputs alike (see the keep-out rejected below), drawn within the pair's
brackets, over 5.4 % of each member's gate area on sky130A; on gf180mcuD, at the
gaps that its rows took, they stood between the pair's gates, which met the rule
there without stating it. The picture refused the pair kept clear, whose cost
was measured in the rows-engine layout, the alternative until it was removed.
There, on sky130A, the cell was over its area limit, and on gf180mcuD it took 20
% more area, four fifths of that room, when the outputs crossed on four tracks,
for `vdd`'s metal over 2.67 % of the pair's gates, a quiet net (1.33 % on the
two tracks that the parameter file chose). Its clock's column, on the axis over
the pair's tail, can't stand inside the pair's diffusion, so it stands as two,
one beside each end of the pair. `vdd`'s metal over the pair, all of it on
gf180mcuD and most of the 12.5 % on sky130A, is its pin's, which spans the cell,
so that a parent joins the supplies at any height: a scratch layout of the same
rows with `vdd`'s pin reaching the top edge only, where its tap row and the PMOS
are, has none of other nets' metal over the pair on gf180mcuD and the clock's
1.04 % on sky130A, in the same cells; but a parent could then join `vdd` at the
top edge only, which the schematic would declare, as the StrongARM's README
weighs. The 3-sigma offsets of the specs' 30 to 100 Monte Carlo samples don't
rank the layouts: clear changes no device, and the samples deal each device's
values by its identity (ledare/toolbox/ngspice/docs/decisions.md, "Mismatch is
dealt by device, ..."), so the layouts' offsets differ by what their wiring
does, within a small part of the samples' own error. *Rejected:* adopting clear
wherever the spec passes within its area limit (the StrongARM on gf180mcuD took
four fifths of that room, for a rule that nothing simulates); judging by the
specs' 3-sigma offsets (they don't rank the layouts, as above); a keep-out on
the comparators' inputs alone, of the clock (an aggressor is intent of its own,
for another proposal; clear keeps every other net off, and the clock couples to
both inputs alike, as mirror images, so it moves their common mode and not their
difference); the gates' extent rather than the rows' diffusion as the span (it
would still take the axis between a mirrored pair's halves, where the
StrongARM's clock stands over its tail, so that only a refinement of rule 5,
columns over a row's sources and drains between its gates, would keep the clock
there).

**Python for block code, but a schematic or a layout in code is a Starlark
script, and a drawn schematic, a bench and a spec are data.** Measurement types
are Python. A block's layout is not: it is its stick diagram, data, or its
procedural layout, a script ("A block's layout is its stick diagram or its
procedural layout, one of them: ...", above). Layout generators of Python's,
first written with glayout, the only primitive library covering both SKY130 and
GF180MCU, which is Python, and then on Ledare's own `Layout` (layout_library.md,
"Ledare draws layouts itself, and layouts are data"), were deleted at step 1 of
proposals/done/layout_in_rust.md, once every block and fixture drew from a
diagram or a script. A schematic in code is a script, `<block>.schi.star`,
Starlark that a Rust host evaluates in a build action (schematics.md, "A
schematic in code is a script, ..."): it is pure by construction, needs neither
the numerics, which are the measurement types', nor the layout library, and lets
Ledare's programs build a block's circuit without its Python. A second language
gives a block with a script two mental models, which weighs little: its BUILD
file and the dicts of its parameters and requirements are Starlark already, and
a schematic in code is the exception. A drawn schematic is a file,
`<block>.schi`, its ports, its drawing, its parts and its intents in Python's
syntax with none of Python's meaning, which a Rust front end reads and types and
writes the declarations of in a build action, so that no Python of the block's
stands between its parameters and its circuit (schematics.md, "A drawn schematic
is a file, `<block>.schi`, ..."), the user's decision of 2026-11-19
(proposals/done/schematic_format.md, "The user's decisions", 01), which ported
all thirteen drawn blocks (its steps 5 and 7). Python also brings numpy and
scipy for the types' extractions. A block's bench and spec are data,
`<block>.bench` and `<spec>.spec` in the format of benches and specs, which
state what to measure and what to require of it, not how (specs.md, "A bench
file is `<block>.bench` and a spec file `<spec>.spec`, ..."); the runner, Rust,
reads and checks them and checks the block against them, and each measurement
type, Python, plans and extracts its measurements in a program of its own
(specs.md, "The runner plans a spec check as calls on its types' programs, ..."
and "A measurement type is a program of its own, ..."). So a bench and a spec
are typed before anything simulates, and a measurement that several blocks make
is one type of the library, the user's decisions of 2026-11-16 and 2026-11-18
(proposals/done/measurements.md, "Why"). The OTA's are data since step 5 of
proposals/done/measurements.md; every other block keeps its Python bench and
spec, a block's `<block>_bench.py` and its spec's class, until its port (step
6). Tools that only work on Ledare's data (protos in and out) needn't be Python:
the merging of a stage's plan, the copy of a planning round whose work is done
(ledare/toolbox/ngspice/docs/decisions.md, "Merging is a Rust program, ..." and
netlists_and_simulation.md, "A planning round whose previous plan has every
invocation complete is copied by a Rust program, ...") and the solver kernel
(ledare/toolbox/ngspice/docs/decisions.md, "A solver action runs the kernel
alone, ...") are Rust. A block's stick diagram, `<block>.stk`, states its rows
and routing in Python's expression syntax with none of Python's meaning: people
and agents read and write it, and Stick's front end, in Rust, types and checks
it, as Python never runs it, so that a view and later an editor read and write
the same document (routing.md, "A stick diagram is written in Python's
expression syntax with none of Python's meaning, ..."). *Rejected:* Rust for
block code (strong typing, but no layout ecosystem and heavy for circuit
authoring); benches and specs in Python for good (typed only as they run, so
that a limit of the wrong dimension fails at the end of its pool, and much of
each bench written twice, proposals/done/measurements.md, "Why"); drawn
schematics in Python until the format with geometry (thirteen blocks would keep
their Python until its editor, and all of a `.schi` file but its drawing is what
that format states too, proposals/done/schematic_format.md, "Not chosen"). A
layout in code is a script too, a procedural layout, `<block>.stk.star`,
Starlark that a Rust host evaluates in a build action, data in and data out,
which writes the layout's IR, as a diagram's expansion does, for the drawing
step to lower (routing.md, "A layout in code is a procedural layout, ...", the
user's direction "eventually eliminate most of the Python in Ledare, and only
keep it as a block API surface when necessary" and decision 7 of
proposals/done/procedural_layouts.md): pure by construction, as a schematic
script, with the schematic scripts' conventions; the drawing program that lowers
and finishes it (`ledare/layout/draw`) is Rust, shared with a diagram.

**Strict scope, enforced by the build.** Block code may compute anything but has
no side effects (AGENTS.md, "Conventions"), so that the framework can cache and
parallelize its generators and simulations. Each block's purity test
(`ledare/lint/purity.py`) admits imports from an allowlist, which holds no
layout module, as a block's layout is its diagram or its script, never Python,
and refuses calls such as `open` and `eval` and the simulator's immediate API;
code that reads files is testonly, which block code can't depend on; and ty
checks it, warnings as errors. (The spec's determinism case was dropped when the
block under test moved to Rust in step 2 of
`docs/proposals/done/block_under_test_in_rust.md`, as every block's schematic is
now built by Ledare's deterministic Rust front ends, and
`<name>_generated_module_test` still holds any Python generator run to the
build's circuit.) The checks catch mistakes, not determined circumvention. The
rule is block code's, which the purity test reads: Ledare's own code that a
block calls may run a program that is a deterministic function of its input, run
hermetically from the runfiles, as the layout's lowering of its routing runs the
lowering's program on each request (routing.md, "The lowering is a pure function
from data to data, ..."), which is no breach of it, as the action that draws the
layout stays a function of its inputs, which Bazel caches. A schematic script's
purity is its host's: it can call only what the host gives it, no file, clock or
environment (schematics.md, "A schematic in code is a script, ..."), so it has
no purity test, which reads Python, and the host and the finish are Ledare's
programs, deterministic functions of their inputs. A drawn schematic's file has
none either: it states its module and nothing else, data that its front end
reads, and calls nothing (schematics.md, "A drawn schematic is a file,
`<block>.schi`, ..."). A procedural layout's purity is its host's alike: the
host gives it no file, clock or environment, nor any result of the lowering,
which runs in an action of its own (routing.md, "A layout in code is a
procedural layout, ..."), so it has no purity test either. *Rejected:* relying
on convention (a side effect breaks caching silently, far from the code that
caused it).

**Optimizers live outside generators.** Sizing is an external search over the
parameters that a block declares, ranked by its spec's margins. Generators never
simulate: a bench declares its simulations to the framework
(netlists_and_simulation.md, "Bench measurements declare solver work before
checks run"). *Rejected:* BAG-style design scripts that encode a designer's
procedure (a search can't explore a procedure, and nothing but the spec checks
it).

**Ledare's own data formats are protobuf: text, named `.txtpb`, where people
read or write the file, and binary, named `.binpb`, where only programs do.**
Parameters, requirements, sweeps, PDK descriptors and sign-off files, goldens,
and spec and sweep reports are text; check reports are binary, with text copies
in the tests' outputs; cells, circuits, drawings, the PDK files that programs
load, and simulation plans, requests and a session's results but its plots are
binary; a simulated plot, a series of numbers that a program reads a part of, is
an Arrow IPC file, `.arrow`, beside its session's protobuf
(netlists_and_simulation.md, "A simulated series is an Arrow IPC file, ...").
GDS, SPICE netlists, rendered PNGs and markdown tables, which other tools and
people read, keep their own formats, and so does a block's stick diagram,
`<block>.stk`, which people and agents read and write and Stick's front end
types and checks (routing.md, "A stick diagram is a stored text of a block's
rows and routing, ..."), whose model is the front end's types, not a proto, and
so does a block's schematic script, `<block>.schi.star`, Starlark that people
and agents write and its host evaluates (schematics.md, "Scripts"), whose
declarations are a proto, and so does a block's drawn schematic, `<block>.schi`,
in Python's syntax with a drawing and formulas, which people and agents read and
write and its front end types (schematics.md, "Drawn schematics' files"), whose
declarations are the same proto, and so does a block's procedural layout,
`<block>.stk.star`, Starlark that people and agents write and its host evaluates
(routing.md, "Procedural layouts"), whose outputs are protos, the rows'
declarations and Stick's `Expanded`. The extensions are protobuf's
recommendation: "`.txtpb` is the canonical text format file extension and should
be preferred to the alternatives", for its brevity and its consistency with the
wire format's `.binpb`
([Text Format Language Specification](https://protobuf.dev/reference/protobuf/textformat-spec/#text-format-files),
"Text Format Files";
[Techniques](https://protobuf.dev/programming-guides/techniques/#suffixes),
"Common Filename Suffixes"). "Textproto" still names the format in prose.
*Rejected:* keeping `.textproto`, protobuf's legacy canonical extension, still
widely supported: it is longer than `.txtpb` and unlike `.binpb`, and keeping it
would save only a one-time rerun.

**Block parameters and requirements use protobuf editions, not proto3.**
Editions let a parameter or a requirement declare that it is required
(`LEGACY_REQUIRED`, checked when its file is loaded) or has a default
(`[default = 1]`). In proto3 an unset number reads as 0, which forced
`p.fingers or 1` in generators and silently turned an explicit 0 into 1.
Required fields make evolving a message harder, but parameter files are written
for one version of a block. The framework's internal protos stay proto3.

**A parameter's field states the range of numbers that it means.**
`[(ledare.at_least) = 1]` and `(ledare.at_most)` (parameters.proto) bound a
number field of a block's parameters or requirements, and the framework refuses
a value outside them, naming the field, wherever it checks required fields: a
file read, a `ledare_variant`'s values, a sweep's variant, and a generator's
call, whatever made its parameters (`Generator._check`, which a test's or a
parent's direct call reaches), so that the current DAC's `bits = 9` isn't drawn
as its letters' eight nor 0 failed far from the field. The voltage divider's
schematic read `top_units: 0` as one unit, so a 0 + 2 variant failed its spec
before layout as if the circuit were wrong (33 % off a ratio of 1, against a
limit of 0.1 %), far from the cause (commit 0799d6898). The range is the field's
meaning, which the proto states beside its comment, and one check names the
field for every block. In a message that is set, a field that isn't is checked
at its default. Integer and double fields only: a float isn't the decimal that
its file states, and a message can't be bounded, a quantity's field stating its
dimension instead, which the loader checks. *Rejected:* refusing in each
generator (each block writes its own check and message, and the error comes from
the schematic or the layout, not the parameters); protobuf's own field
constraints (protovalidate, an extra dependency for one rule).

**A parameter that no layout of the block draws is deleted from its proto, with
no `reserved` entry.** When the layout that drew a choice goes, or drops it, its
field goes too, with any enum or message of the block's own that only it used,
and the block's README says what went. A block's parameters are never persisted
outside Bazel: its parameter files, its variants and sweeps over it are
textprotos of the block's own version, and their binary forms are build outputs.
So no old file needs to parse, and a textproto that names the field fails to
parse, which keeps a sweep over it from drawing the same layout for each
variant. *Rejected:* keeping the field, deprecated, for the layout to refuse
when set, as the StrongARM's did at first (the same failure, by code and tests
of its own); keeping it and ignoring it (a sweep over it would draw the same
layout for each variant, and pass); `reserved` entries, as the double tail, the
OTA and the mirror bank had (they keep a later field from misreading data
written before it, which a block's parameters never are, and Python's
text_format, which reads the parameter files, rejects a reserved name as it does
any unknown one).

**A block's parameters state the nets whose connections keep single cuts, or the
vias of the routing on them that keep one, by name, in one field of
`ledare.SingleCuts` that each variant sets for its own layout on each PDK, and
its procedural layout's host states them before the script draws (the form the
author's, reviewed and kept by the user, 2026-11-06; the vias by name, `at`,
agreed with the user, 2026-11-01).** Each block's parameters message has one
repeated field, `single_cuts`, of `ledare.SingleCuts` (parameters.proto), each
its nets, the reason and the vias that it names, if any, marked
`(ledare.variant) = true`; the host finds the field by its type and states each
before the script draws (procedural/host.rs, `parameters_statements`), as a
`single_cuts` statement does (lowering.md, "Single cuts"). A block on a stick
diagram states them in its diagram instead, each item's reason in its exceptions
file, and its layout's actions refuse parameters of it that state any
(routing.md, "A stick diagram states cuts in the forms of today's statements,
..."). A statement of vias, `at`, names them as the routing objects are named,
which errors and the lowering's report of the vias that it kept use: a diagram's
and a script's by their own (an access's `sink1.f1.sd.access.5.via`). Every
other connection of its nets then holds two cuts, where a statement of a net
whole accepts every single cut of the net for the few vias that can't take two
(commit d360b33d6 gives the folded cascode's figures). Several statements of
vias may name one net, each with its reason; a net stated whole and by its vias,
a via named twice, and one whose mirror image isn't named too, as the lowering
takes images alike, are refused, as is `at` on a layout that lowers no routing.
A name decides which vias the lowering doesn't try, and an edit of a layout can
move it: onto nothing, which `finish` refuses; onto a wire, a via of another net
or one whose image isn't named, which the lowering refuses; or onto another via
of the statement's nets, which then keeps one cut in the named one's place,
under a reason that isn't its own, even where it could take two, and nothing
reports it. That is the cost of naming. The rows' contacts are no routing
objects, and since the user's decision of 2026-12-06 a contact that its size
holds at one, or a cut of its straps up to "m1", needs no statement: the rows
record it and the redundant cuts accept it by that size (signoff.md, "The
redundant cuts hold every connection to two cuts ..."). Which connections keep
one cut is a fact of the layout that the sizes draw: inverter_x3 on sky130A
keeps its gates' contacts single for its area, where the inverter at its own
sizes keeps none, and a statement by PDK alone in the layout's code had the
inverter draw those single too, for inverter_x3's needs (commit 725557e22). In
the parameters, each variant states its own as it states its sizes: a block's
parameter file per PDK, a `ledare_variant`'s values (`"single_cuts": [...]`,
which replace the block's, `[]` none), a sweep's variant (sweeps.md, "Things to
know"), and the redundant cuts' check holds each to its own. A sweep's size that
leaves a new single cut so fails the check, naming the via, until the variant
states it: the user's strict default working (signoff.md, "The redundant cuts
hold every connection to two cuts ..."). *Rejected:* a table by PDK in the
layout's code, as commit 725557e22 first had (above); a table by the variant's
name (the layout doesn't know it, and a sweep's variants have none that a block
could list); derived in the layout's code from the sizes (a rule per block of
which sizes need which nets, which only drawing them finds, and which a sweep's
sizes outrun); a field of each block's own type (one type of Ledare's lets the
layout generator find and state it for every block alike). For the vias that
keep one cut: a count per net, `at_most` (it accepts any single cuts up to the
count wherever they stand, so a change that moves one from a via that can't take
two to one that can passes, and it tells the lowering nothing of where not to
make room); a via's position (every change of the sizes or of the solve moves
it, where a name moves only with an edit of the picture); a glyph in the picture
(the picture is one text for every PDK and variant, where which vias can't take
two is a fact of each variant's sizes, as the statement is the parameters'); a
cut layer, the check's item (`f1: via1` would still accept every single via1 of
the net).

**Where one construction draws a block on both PDKs, its tap rows go on both;
where each PDK has a construction of its own, a tap row goes only on the PDK
that needs it; and where a block needs a second construction for a tap row, a
parameter chooses it on that PDK alone.** A PDK needs a tap row where its tap
distance does (proposals/done/signoff.md, step 5): sky130A's 6 µm, and
gf180mcuD's figures only where a row is beyond them. The user decided it on step
5b: the low-offset OTA, whose one construction draws both PDKs, has its two tap
rows on both (5b-1, commit 5f5f96911), though gf180mcuD's 20 µm needs neither,
its cell 3.5 % larger; the Miller OTA, which has a construction per PDK, has its
well tap between the tail and the pair on sky130A alone (5b-2, commit
3b891e2f4); on 2026-10-30 (5b-5, commit 4f51b3de7), the inverter, whose one
construction draws it on both PDKs, has a second with a well tap between its
rows, which only inverter_x3, three times as wide, needs, and only on sky130A,
where inverter_x3 sets the field of the inverter's parameters that chooses it
("The inverter draws a well tap between its rows where its parameters ask,
..."); and the same day (5b-4, commit 45c93f246, "Ledare fix, one picture"), the
power switch, whose one construction draws it on both PDKs, has its two tap rows
on both, though gf180mcuD's 20 µm needs neither: its cell 10 % larger, 423
rather than 384 µm², once commit 2b321a94c let the column that joins them stay
narrow (15 % before), and its least-width alternative at 300 µm no longer passes
its drop. A construction that serves both PDKs stays one, as a construction per
PDK costs every later edit twice, and filled explain's comparison of the PDKs
with their differences while pictures drew them (the low-offset OTA's crossing
entry rejects one): a few percent of gf180mcuD's area doesn't outweigh that, nor
does the power switch's 10 %, which leaves its cell within its limit by 12 %,
its alternative a size that its parameters don't take. Where the constructions
are already a PDK's each, a tap row on a PDK that doesn't need it saves no edit,
and costs area, extracted resistors and the reruns of its simulations after
layout for nothing. So too where a block needs a second construction for a tap
row anyway, as the inverter does, whose own sizes keep its plain construction,
which they need without the tap row: the second construction is there whether it
draws one PDK or both, so that reason doesn't separate them, and drawn on the
PDK that needs it alone it costs the other nothing: gf180mcuD saves 8.9 % of
inverter_x3's area and of the buffer's. Where every size and use of a block
needs the tap row on one PDK, as the power switch's does on sky130A, a second
construction would be there only to save the other PDK's area, which is the
construction per PDK that the first reason weighs. The parameter is stated, by
the variant that a parent places, not derived from the descriptor's tap distance
(below). *Rejected:* the same tap rows on both PDKs always (the Miller OTA's
gf180mcuD cell 2071 µm² rather than 1977, 1.47 µm taller, for a row that its 20
µm doesn't need; inverter_x3's and the buffer's 8.9 % larger, 1.21 µm taller,
for one that its 15 µm doesn't); a picture per PDK to save gf180mcuD's area (two
pictures where one serves, for 3.5 % of the low-offset OTA's and 10 % of the
power switch's, with its 300 µm alternative); the tap row in a block's one
picture where only some of its sizes need it (the inverter's own cell 9.7 %
larger on sky130A and 20 % on gf180mcuD, for a row that its PMOS, 2.38 µm from
its tap, doesn't need); the choice derived from the descriptor's tap distance,
the second picture where the rows find one tap row too far (it would give one
layout per circuit on each PDK, so never two cells of one name, but the layout
would need to ask the rows, before placing them, whether one tap row holds the
PMOS, or a figure of the PDK's in the layout, which the inverter's entry rejects
as a bound on `wp`).

## StrongARM and double tail

**The comparators keep their plain input pairs.** The StrongARM and the double
tail offered their input pairs as cross-coupled quads, which their rows-engine
layouts drew, crossing above the rows, between the quad's rows or below them
(above), and their specs now measure what a quad buys, the offset per unit of a
gradient across the die ("A clocked comparator's offset under a gradient is
found from where its regeneration starts, with cycles centred on it"). A sweep
of each over `input_pair` and `quad_crossings`, through layout and the spec
after it, weighed the two sides (their READMEs' "Plain pair or quad"; after
layout, worst over each test's conditions):

| Block, PDK | Input pair | Area | Decision | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient |
| -- | -- | -- | -- | -- | -- | -- | -- |
| StrongARM, sky130A | Plain | 155 µm² | 386 ps | 643 µV | 0.403 pJ | 4.71 µm | 2.10 µV per %/mm |
|  | Quad, next to it | 321 µm² | 405 ps | 459 to 463 µV | 0.434 pJ | 0.088 to 0.089 µm | 0.24 µV per %/mm |
| StrongARM, gf180mcuD | Plain, six multipliers | 257 µm² | 695 ps | 160 µV | 1.51 pJ | 6.34 µm | 10.0 µV per %/mm |
|  | Quad, next to it, eight multipliers | 363 µm² | 717 to 722 ps | 153 to 157 µV | 1.81 pJ | 0.25 µm | 2.8 µV per %/mm |
| Double tail, gf180mcuD | Plain | 271 µm² | 628 ps | 181 µV | 2.95 pJ | 6.92 µm | 9.64 µV per %/mm |
|  | Quad, next to it | 589 µm² | 697 to 698 ps | 304 to 308 µV | 3.35 pJ | 1.33 to 1.34 µm | 11.5 to 11.7 µV per %/mm |
| Double tail, sky130A | Plain | 223 µm² | 877 ps, over the limit at 6 of 60 conditions | 436 µV | 1.01 pJ | 4.00 µm | 1.02 µV per %/mm |
|  | Quad, next to it | 560 µm² | over the limit or not made at 12; wrong at 1 | 644 to 649 µV | 1.28 pJ | 0.23 to 0.24 µm | 0.93 to 0.94 µV per %/mm |

(The StrongARM's kickback, which its spec doesn't measure, is a scratch probe's,
with its inputs on the DAC's top plates as the double tail's bench drives them;
its quad can't be drawn on gf180mcuD at the block's six multipliers, which four
places can't split, so the sweep drew it at eight.) Everywhere the plain pair
passes the gradient limits by 40 to 75 times, and the quad fails the area limit,
a quarter more than the plain pair's cell, at 1.4 to 2.5 times the plain pair's
area; it decides 3 to 11 % later and takes 7 to 27 % more energy, and the double
tail's on sky130A fails its decisions, its precharge and its energy limit too,
as the plain pair fails only its decisions' time there. On sky130A the
StrongARM's quad kicks back less, 460 rather than 643 µV, as each input's wiring
couples to the other side's internal node too, which neutralises part of its
coupling to its own side's; the double tail's kicks back 1.5 to 1.7 times as
much on both PDKs, its inputs' pins beside the outputs' columns. So the
StrongARM's parameter files stated `input_pair: PLAIN` on both PDKs, and no quad
wins anywhere; each block's quad went with its rows-engine layout, and its
parameters with it, as no layout of either draws one. The choice would turn only
where a spec assumed a threshold gradient at which the plain pair fails its
limit (300 µm at a tenth of the 30 mV budget): about 640 mV/mm for the StrongARM
on sky130A and 470 mV/mm on gf180mcuD, 750 and 430 mV/mm for the double tail, or
more; and then only with the quad's area allowed. No gradient of current factor
below 300 %/mm turns it, and on gf180mcuD none turns the double tail's, whose
quad's figure is the larger: it leaves the switches' and the latch's parts
whole, which the plain pair's partly cancels. That is as the netlist models a
current factor's gradient, by the fingers' multipliers, which scale their
charges with their currents, as a gradient of width or of the oxide's
capacitance would; a clocked comparator's offset depends on its nodes' charges
too, which a gradient of mobility alone would leave as they are, so for one the
latches' and the switches' parts could weigh otherwise. *Rejected:* the quad
crossing next to it, on either block and PDK (above); a pair of eight
multipliers on gf180mcuD, so that the StrongARM's quad can be drawn (the plain
pair at eight is over the area limit already, 335 µm², and decides no faster
than at six); raising the area limits to the quads' cells (the limits are what
the blocks took, and what a quad buys at the gradients that the specs assume
doesn't pay for up to 2.5 times the area).

**The StrongARM's pins reach the edges where a SAR ADC joins them, one per
output.** The first block to choose its pins: its schematic declares that the
DAC joins its inputs at its bottom edge and the SAR logic its outputs and clock
at its top, and three parameters chose, for its rows-engine layout (since
removed, and they with it), how far the outputs' and the inputs' pins reach and
whether each output has a pin on one of its columns or both. A sweep on both
PDKs (its README, "Pins"): the outputs' pins reaching the top take a fifth of
each output's capacitance (0.93 fF on SKY130, 0.75 fF on GF180MCU) and 3.0 % and
2.9 % off the worst decision (398 to 386 ps, 715 to 694 ps); the inputs'
reaching the bottom take 22 % and 31 % off each input's (0.89 and 1.11 fF),
which is on the DAC's top plates, and with the outputs', `inn` and `outp` couple
0.010 rather than 0.303 fF on SKY130 (0.005 rather than 0.049 fF on GF180MCU);
on SKY130 the cell is 9.9 rather than 12.0 µm wide, 18 % less, as the internal
nodes' columns take x above the inputs' shorter pins and the tail's and the
supplies' columns, placed after them, follow them towards the axis. Both columns
of each output as pins, over the cell's height as before commit b2553ac84, add
about as much to each output as the second pin did to the preamplifier's then
(1.54 fF on SKY130 and 1.30 fF on GF180MCU, against 1.45 fF), but here most of
it is between the outputs, which regenerate against each other: each output's
second pin runs beside the other output's first over the whole cell, so they
couple 2.53 rather than 1.37 fF on SKY130, and the worst decision takes 504 ps,
too slow at one of the 20 conditions (788 ps on GF180MCU). Reaching the top,
they add 0.06 to 0.07 fF to each output and 2 to 4 ps, and make the outputs'
resistances from the latch's gates to a pin alike (to 0.01 of the symmetry
test's tolerance, rather than 0.39 on GF180MCU and 0.03 on SKY130), which the
spec doesn't see. Each net's capacitance here is every capacitor on any node of
its resistor network, its terminals' included, as the README's critique sums it.
The block adopts the outputs' pins reaching the top and the inputs' the bottom,
one per output, on both PDKs. Every entry of its golden file changes, as the
edges are part of the circuit and so of its cells' names; all but the two that
can't be drawn change their pins and columns too. *Rejected:* pins on both of
each output's columns (2 to 4 ps slower, for alike resistances that the symmetry
test passes without and the spec doesn't measure); the outputs' pins alone
reaching the top (as fast, but the inputs keep their capacitance on the DAC and
their coupling to the outputs, and on SKY130 the wider cell); the clock's pin
reaching the top (not tried: its column runs from the tail's gates, above the
bottom tap row, to the PMOS row's, so only the stretch below the tail's gates
would go).

**StrongARM accepts unequal output-to-supply capacitances through its electrical
contract.** Its five structural pairs and geometric/group requirements stay.
`ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"), ("outp", "vss")))`
removes exactly the two output-to-supply equalities and retains every other
capacitance and resistance comparison. The contract is fixed across PDKs and
crossing styles. A small StrongARM regression checks the exceptions and retained
couplings; framework tests cover composition, validation, identity, resistance
and independent group requirements. The earlier inclusion-list implementation
needed an exhaustive net inventory and a guard against extraction-only nodes;
named exceptions remove that dependency.

The extracted circuit's ordinary Spec bounds the effect of unequal output loads
with unchanged decision, delay, energy, Monte Carlo, gradient and
systematic-offset checks. The ±1.5 mV threshold endpoint and 150 µV half-width
limits remain provisional regression guards, not an ADC allocation. Numerical
refinement tested both crossing styles explicitly, until it went with the
rows-engine layout. Raw imbalances and the clock/load cancellation diagnostics
stay in the README; accepting the trade-off does not establish history
independence or performance under different source, clock, load or reset
conditions.

Both retained sweeps pass DRC, LVS, the selected mirror checks and every
schematic/extracted Spec condition. GF180 adopts two tracks: area 240.66 rather
than 257.09 µm², worst decision 653.2 rather than 695.3 ps, greatest energy
1.468 rather than 1.508 pJ, and greatest systematic-offset bracket magnitude 350
µV rather than 1.05 mV. SKY130 retained four: two tracks save 2.9 % area but
worsen delay, energy and the offset bracket, with input-history dependence in
the retained near-threshold probe. The rows engine's default was four tracks.
These crossings were the rows-engine layout's, the alternative until it was
removed: the default layout is the stick diagram, which crosses on three levels,
and the parameter that chose the crossing went with that layout (below). This
closes the intentional-asymmetry part of proposals/done/rows_scaffolding.md's
step 4 using commit 19655312d's intents with named capacitance exceptions.

*Rejected:* removing all capacitance requirements (would lose useful regression
checks on inputs, clock and internal nodes); selecting outputs or supplies in
the capacitance intent (the selector includes every comparison touching those
nets, restoring the two equalities being removed); a contract conditional on
`outputs_crossing` (a technique must meet the circuit's requirements, not choose
them); fitted capacitance budgets or a global tolerance relaxation (the measured
cancellation has a circuit-specific effect); an attribute that tagged the
symmetry test manual by PDK, as `known_asymmetries` did (would disable the
entire ordinary symmetry test); enumerating every non-exempt net in an inclusion
list (obscures the contract and can omit new couplings); adopting two tracks on
both PDKs for uniformity (the measured trade-offs differ).

**The StrongARM's default layout is its stick diagram, which crosses its outputs
on three levels between `vdd` tracks, the crossing its own image under a half
turn.** Its diagram, `strongarm.stk`, draws both crossings, the three levels and
the four tracks, which `when` on the tracks of each chooses, since its port
(proposals/done/stick_blocks.md, step 5), where its picture drew them before.
The diagram states the three levels' crossing a half turn, `half_turn` within
`[t_outp, t_outn]`, which the picture's drawing held without a statement:
without it the lowering stood the crossing's tracks and steps unlike, and the
extracted comparator's threshold stood at -6.65 mV on gf180mcuD and -1.9 mV on
sky130A, past the spec's ±1.5 mV, and on gf180mcuD it decided the smaller inputs
wrongly; with it, 0.13 to 0.73 mV and -0.16 to 0.11 mV. *Rejected:* orders of
the crossing's steps and trunks (they hold sides, not mirror places, which the
threshold rests on). At its original adoption the picture passed the
then-unchanged spec after layout, DRC, LVS, the symmetry test and the matching
test on both PDKs, falling short of the same matching rules as the rows-engine
layout (with the clock's columns over the pair), so it is the block's layout, as
blocks adopt routing on placed terminals one at a time once their specs qualify
it (routing.md, "Routing is authored on placed terminals, ..."). The rows-engine
layout was the alternative until it was removed, as the blocks are there to
exercise the API and to be examples of its use, with one layout each and an
alternative only where it shows a pattern (the four tracks' picture, a picture's
other crossing, which `output_crossing: FOUR_TRACKS` chooses and the variant
`strongarm_four_tracks` checks): what only it drew, the quad, the pair kept
clear, pins other than at the edges a parent joins, and the outputs crossing on
two tracks, which gf180mcuD's parameters chose, has no layout now, as the
pictures draw their own, the plain pair, pins at the edges a parent joins and
three levels (four tracks in the alternative), and the README keeps what it
cost. The parameters' fields that chose them went with it, as a parameter that
no layout draws does ("A parameter that no layout of the block draws is deleted
from its proto", above). The picture's other limits are in the README's "The
picture's layout". *Rejected:* keeping the rows-engine layout as the alternative
(a second layout that the block's tests keep alive for choices that no parameter
file makes, while the rows engine's routing gave way to pictures); keeping it
the default: it decides 14 ps sooner on GF180MCU and has other nets' metal over
1.33 % (`vdd`) rather than 9.33 % (the clock) of the pair's gates there, but it
decides 10 ps later on SKY130, is 9.9 µm² larger on GF180MCU and 5.7 µm² larger
on SKY130, has 12.5 % (the clock and `vdd`) rather than 2.5 % over the pair on
SKY130, and its thresholds without mismatch spread wider (-25 to 350 rather than
25 to 175 µV on GF180MCU, -50 to 500 rather than -50 to 250 µV on SKY130);
blocks adopt routing on placed terminals once their specs qualify it, and the
picture's offset rests on no cancellation.

The gates' columns end on the middle track; `outp` steps up and `outn` down from
it to cross the axis to their trunks, so that `outn`'s route is `outp`'s turned
half a turn. Two `vdd` tracks above and below, joined by `vdd` columns that land
on the rail just beyond the PMOS row's outermost straps, give each crossing
track the other output on one side and `vdd` on the other.

The picture's first crossing, on two tracks, failed the parasitic-symmetry
intent, as the clock coupled 17 to 20 aF more to `outp`. Of the crossings tried
that passed the intent, three failed the spec's threshold on GF180MCU: the clock
rerouted outside the crossing with `outn`'s track stepping to `outp`'s line, and
two tracks between `vdd` tracks, with or without a step that ends both gates'
columns alike. Four tracks with each net's outer tracks joined by a column
outside the gates' columns passed the spec on both PDKs in a smaller cell, but
decided later, as its outputs coupled more to each other, and its threshold
rested on the clock's and the supplies' differences cancelling. Three levels
pass the intent and the spec with no difference to cancel: equalizing the
clock's or the supplies' couplings moves the threshold by at most 0.23 mV. They
cost a cell 2 µm higher and decisions 2.4 to 2.5 % slower than two tracks.
Measurements: the block's README, "The picture's layout".

The rows-engine layout's crossing on GF180MCU cancelled too, its clock's
difference within the symmetry test's tolerance, and the electrical contract
above accepts that. This choice doesn't change it, and sets no rule against a
cancellation: the picture needed another crossing because its own failed the
intent.

*Rejected:* the two tracks between the tap and the PMOS row that the port drew
first (`outn` loaded more, failing the threshold on both PDKs); the clock on two
columns outside the crossing (failing the intent the other way, as its column
beside `outn`'s gates' column, which reached one track higher, coupled more to
`outn`); that with `outn`'s track stepping, and the two tracks between `vdd`
tracks (above); four tracks with the joining columns outside the gates' columns
(above), between the trunks and the axis (they don't draw on SKY130), or between
the gates' columns and the trunks (not simulated: `outp` had 102 to 116 aF more
to `vss`, a cancellation larger than the outer columns'); excluding the clock's
couplings from the intent, or a larger tolerance (the intent is the circuit's
requirement, which a layout must meet rather than choose, as the contract entry
above argues against a contract conditional on `outputs_crossing`).

**The StrongARM keeps its clock no further from its outputs than the rules ask,
and its spec has no ceiling on that coupling.** Its pictures stated that the
clock's metal stood twice each layer's least spacing from the outputs'
(`spacing("clk", ("outp", "outn"), times=2)`), and a ceiling on the clock's
coupling into each output (`max_clock_coupling`), a regression limit halfway
between the layout's coupling with the technique and without it, held them to
it, the four tracks with a ceiling of their own by the same rule. With the dummy
switches, `clkb`'s track runs between the clock's track and the outputs' gate
accesses in the gates' channel, and takes most of the field that the spacing
kept off them: the technique took 4.2 to 4.5 aF of each output's coupling, under
1 %, where it took 25.4 to 89.2 aF before the dummies, and the ceilings that its
rule re-derived fell below three of the four layouts' coupling as drawn. So the
technique went, with the ceilings and the four tracks' own requirements, as the
user chose on 2026-11-04, and so did the gap that the ceiling set ("The
StrongARM's rows are as near as its routing lets them"). The block's README
gives the coupling ("The clock and the outputs"). *Rejected:* the ceilings
re-derived by their rule (below the coupling of three layouts, which would fail
for want of 4 aF); rounded to 1 aF rather than 10 aF (a limit 2 aF from its
layout, which any change near the outputs moves); the ceilings of before (no
longer what their rule derives, so they would state nothing of the picture).

**The StrongARM's rows are as near as its routing lets them.** Both crossings of
its diagram leave the rows' gaps to the lowering, which widens each to the room
that its routing needs, but for gf180mcuD's gap between `vss2` and the pair,
pinned at 0 (`exact_gap(vss2, pair, 0 if gf180 else None)`). On GF180MCU the
channel of the latch's drains and the clock's jog, between the latch and the tap
row below it (`vss2`), was `at_least(1200)` while the ceiling on the clock's
coupling into each output set it, not the routing, and the gates' channel
`at_least(1100)` from step 8c until commit 5e67809eb; with the ceiling gone
("The StrongARM keeps its clock no further from its outputs ..."), nothing that
the spec states asks for either. Measurements: the block's README, "The rows'
gaps". *Rejected:* keeping the jog's channel at 1200 nm (the cell 301.4 rather
than 295.7 µm², for a gap that nothing asks for: a gap that the spec doesn't
need is one that the routing should set).

**On GF180MCU the StrongARM's clock keeps its metal three times each layer's
least spacing from the tail's, so that the clock's columns stand over the input
pair's drains, off its gates (commit 5e67809eb).** The clock's columns C and D
rise from the tail's gate past the pair to the jog, and nothing but the orders
fixes their x: under 8c's rows the order that `draw` added between C's foot and
the input's column E's top held them 1.12 um from the axis, between the pair's
gates; since the first via1s on the matched rows' metal enclose their cuts by
0.12 um (routing.md, "A matched device's first vias, ..."), `draw` keeps the
jog's vias below the latch's outputs' vias by line instead, C's and E's pads no
longer face, and the columns stood 0.56 um from it, against the tail's column,
over the pair's gates: 9.33 % of each member's gate area under the clock's m3,
past the matching test's 1 % of no unrelated conductors (signoff.md).
`spacing([net("clk")], [net("tail")], times = 3, when = gf180)` in its diagram
stands them at 1.12 um again, over the drains, where both crossings pass their
matching tests. *Rejected:* the columns over the gates (the matching test fails,
and listing it would make the block unfinished, which the DAC comparator uses);
twice the spacing (0.84 um from the axis, over the gates' edges); a picture edit
moving the clock's columns or the reset switches' clock track from the latch
gates' vias (unscoped; the latch gates' vias add 16.1 aF of the clock's coupling
into the outputs); the statement on sky130A too (its columns run over the gates,
a listed shortfall, and its layout would move for none).

**On GF180MCU the StrongARM with four tracks draws its outputs' `m2` 310 nm
wide, so that every cut keeps G13's relaxed enclosure.** Since the lowering's
lengths are one level (proposals/done/lowering_objective.md, step 7), the
crossing's two middle tracks stand 540 nm nearer than under the rows' span's
strict order, and `outn`'s pin column's two vias onto them leave their `m2` pads
280 nm apart: G13's extra 10 nm of enclosure at the lower pad's end would draw a
corner step in the notch between them (same-net notch spacing at a corner, which
no fill closes), so that cut and its half-turn image, `outp`'s, kept 60 nm where
the relaxed figure asks 70, and the sign-off table rated the relaxed cut
enclosure Not OK. The diagram states
`min_width([net("outp"), net("outn")], 310, layers = ["m2"])` on that variant
alone (`when = gf180 and four_tracks`), the user's decision of 2026-11-21, to
follow the guideline and pay the height: the tracks stand apart by the wider
wire's pitch, and every cut keeps its relaxed enclosure, for 90 nm of the cell's
height, 317.5 rather than 316.1 µm². Since the outer tracks' free ends stand at
the other output's steps' mirror places (below), the cuts keep their relaxed
enclosure without the statement too, in a cell 60 nm shorter, 322.9 rather than
323.8 µm², but the relaxed line width falls Not OK there: 4 lines with room left
at the least width, whose net's mirror image has no drawn line to widen alike;
so the statement stays, for the guideline. *Rejected:* the rating left Not OK,
which signoff.md allows, as both findings carry their recorded blocker (the user
preferred the guideline); dropping the outputs' `m2` end pads (it loses the
pads); two cuts at those vias (against the outputs' stated single cuts); a
statement on the crossing's middle tracks alone (a `width` sizes a net's metal
on a layer, and no statement sizes one track); the statement on the three
levels' cell or on sky130A (neither has the finding).

**The StrongARM's four tracks place their outer tracks' free ends at the mirror
places of the other output's steps, by a `mirror_x` of each outer track alone.**
`high` and `low` each carry one output's free end facing the other output's step
across the axis; the frame's `mirror_x` pairs the steps and the half turn pairs
the ends with each other, which places neither, so the lowering drew each where
its objective put it, on gf180mcuD `outn`'s end on `low` a stub at its join.
Each outer track's own `mirror_x`, pairing the gates' columns and leaving the
steps unpaired, the crossings cases' form (stick_format.md, "Free ends"), stands
each end at the step's mirror place: on gf180mcuD the threshold without mismatch
after layout from -0.775 to -0.156 mV to -0.100 to -0.019 mV, for 420 nm of the
cell's height, 323.8 µm² from 317.5 within the use's 345, the worst decision
1.023 ns from 989.3 ps and the outputs' wiring resistances' nearest symmetry
comparison 0.382 of the limit from 0.336; on sky130A the same cell, its steps
140 nm nearer the axis. *Rejected:* the middle tracks' ends placed alike (each
would stand at the other output's step's mirror place, inside that output's run
on its track); the ends left unplaced (the threshold above).

**The StrongARM's diagram has a tap row between the latch and the pair, on both
PDKs, which holds every diffusion within sky130A's 6 µm of a tap.** sky130A
holds blocks to 6 µm (proposals/done/signoff.md, decision 4), which the NMOS
latch, 7.85 µm from the ground's tap below the tail, didn't meet. One substrate
tap row, `vss2`, below the clock's jog and above the pair, holds every row
within 0.38 of 6 µm, the latch 2.30 µm from its taps, so the block needs no
other; the channel above it holds the latch's drains and the jog. As no other
column of the diagram is `vss`'s, two columns at the cell's sides, beyond the
pair's ends, join its rail to the ground's. One diagram draws both PDKs, so
gf180mcuD, whose 20 µm the ground's tap met, has the row as well ("Where one
construction draws a block on both PDKs, its tap rows go on both, ..."): its
cell is 0.54 µm taller, 268.9 rather than 260.9 µm² (3.1 %), and no wider. The
columns of `vss` are `m2` rather than `m3`, the other columns' layer, as the
picture had them to work around a gap in its tests
(proposals/framework_feedback.md, "The edits check misses an order that a row's
bracket implies"): on `m3` they drew cells of the same size, each input 30 to 31
aF and the clock 42 (gf180mcuD) and 60 aF (sky130A) less coupled to `vss`, the
clock's coupling into each output the same, but the check reported a line
inserted between `vss2` and the pair as changing the routing. *Rejected:* a
picture per PDK, the row on sky130A alone (the tap rows' entry in All blocks
rejects it: two pictures to edit alike, for 3.1 % of gf180mcuD's area); the row
between the outputs' drain tracks and the jog (its rail would stand between the
clock and the outputs, which the stated gap's measurements don't cover); between
the PMOS row and the latch (the outputs' trunks and gates' columns would cross
its rail); below the inputs' tracks (the clock reaches the tail's gate on `m1`,
which can't cross the rail); a column of `vss` over the pair (on gf180mcuD no
other net's metal crosses its gates, which the matching test checks).

**A clocked comparator's offset under a gradient is found from where its
regeneration starts, with cycles centred on it.** The comparators' specs find
their offset by a step search over decisions, good to the step, 2 mV, where a
gradient's offset is microvolts (the StrongARM's plain pair: 4.7 µm, 47 µV at 10
mV/mm). So their benches find it from the regeneration's start
(`regeneration_offset`, from `analysis.regeneration_offset`), as
proposals/done/gradient.md's probe did: three cycles, after one that starts from
the initial operating point; the outputs' difference in each at the time when
the first of them to do so reaches a twentieth of the supply, so that none is
read beyond it; and where a line through them crosses zero, against the inputs'
difference at the clock's edge in the double tail, whose inputs are on the DAC's
floating capacitors. The cycles are first 10 mV apart about zero, which finds an
offset within 10 mV of it, past the 5 mV that the StrongARM's spec allows its
mean offset, the 1 mV that the double tail's allows without mismatch, and the 3
mV that a gradient at the limits adds; then a millivolt apart about what they
found, and again about what they find until it is within 50 µV of their middle,
three times at most, so that the cycles either side of it are read alike. (The
double tail's first cycle is at their middle, as the DAC's top plates start at
the sources.) It costs two transients of four cycles a condition, thirty-two a
test: with three at once, 1 to 5 s on gf180mcuD and 80 to 95 s on sky130A,
before and after layout. Under each polarity's threshold and current-factor
cases of the declared gradient population along x, it moves as the input at
which the decisions change does, which a scratch probe found by bisection to
0.03 µV: within 0.07 to 0.3 % of the NMOS's threshold figure, 0.005 µm of the
PMOS's, which is a tenth of it or less, and 0.08 µV per %/mm of the current
factor's; with a source of ±5 mV at an input's gate, it is that source's within
0.08 µV; and under a threshold gradient a hundred times the specs', which moves
it 6.3 to 6.4 mV on gf180mcuD, the decisions changed 4.5 and 13 µV from it, the
same 0.07 and 0.2 % of the figure as at the specs' gradient. Each block's bench
test checks, in one transient more a condition, that under those gradients and
with that source the decisions change within a microvolt of it, which bounds a
threshold figure's error by 0.1 µm, 2.5 % of the plain pairs' smallest, and a
current factor's by 1 µV per %/mm (the bisection's agreement, not the test's
bound, resolves sky130A's figures of 0.2 to 2.1 µV per %/mm); that with the
source it is the source's within 0.2 µV; that the NMOS's threshold gradient
moves it 20 µV or more, either way, so that the test can't pass with nothing
shifted; and that the symmetric schematic's offset is within 0.1 µV of zero. It
isn't a Monte Carlo sample's offset: the latches' own mismatch acts later than
it reads, and the decisions of eight samples tried changed 5 to 124 µV from it.
*Rejected:* the step search (its 2 mV step is forty times a gradient's offset);
a finer step search (steps of 20 µV are still half the plain pair's offset at
the reference gradient, and covering the ±1 mV that an extracted netlist's
offset without mismatch can be takes a hundred cycles); bisection over decisions
as the measure (twelve transients of two cycles a condition, three times the
cycles, for what the line gives within 0.3 %), or as the bench tests' check (on
sky130A each transient loads the models, and the twelve took the tests 110 s
alone and past 300 s at a load average of 100, where the cycles a microvolt
either side take a transient more a condition); three fixed cycles at -1, 0 and
1 mV, as first built (they find an offset only within a millivolt of zero, less
than the specs allow, so that a StrongARM 1 to 5 mV from zero without mismatch,
which its other tests pass, would fail its gradient test with an error rather
than a figure; and read when the 1 mV cycle's difference reaches the level, an
offset a few tenths of a millivolt from zero reads the -1 mV cycle at 1.5 to 4
times it); the cycles 10 mV apart alone, or a wider step for the three (their
figures were 0.02 to 0.13 µm, and 0.1 to 0.6 µV per %/mm, off the decisions' on
gf180mcuD); centring on the offset without a gradient, measured once for the
sixteen conditions (a gradient at the limit moves it by 3 mV, past the cycles'
millivolt); reading later, at a fifth of the supply (the figures fell 0.9 to 3.5
% short of the decisions', as the latch saturates); steps of 0.3 mV (the same
within 0.3 %).

**StrongARM's deterministic threshold is checked separately from capacitance
intent, its bracket's ends each found to 6.25 uV.** The `decision_threshold`
scan returns resolved negative and positive endpoints, widening the bracket for
undecided cycles and rejecting absent or nonmonotonic transitions. After its
coarse and fine scans (25 uV), a scan at 6.25 uV about each end, from a fine
step below it to a fine step above, raises the lower end to its last negative
decision and lowers the upper to its first positive one where they stand inside,
else keeps the fine scan's: at the fine step alone each end stood up to a step
outside, and the four tracks' half-width read 150 uV on sky130A after layout, at
its guard, once each finger had its diffusion's stress, where its ends found so
give 134 uV. The two scans of 9 cycles add 18 to each measurement's 104 (17.3
%), and a stage, on both variants and PDKs; the DAC comparator has no spec, and
its comparator is the StrongARM's own target. *Rejected:* a fine scan at 6.25 uV
over its whole span (it found 128 uV, for 180 cycles more a measurement); one
scan across the bracket from a fine step below to one above (on sky130A after
layout, where the bracket is wide and mostly undecided, it found no resolved
transition at any of the 30 conditions). `test_systematic_offset` checks both
endpoints against a provisional 1.5 mV regression guard and the half-width
against 150 uV over five corners, three temperatures and two common modes,
before and after layout (125 uV until the dummy switches, which slow the latch
near metastability, widened the four tracks' bracket to 137.5 uV at ss, -40 °C
and half the supply; raised by the user, 2026-11-04). Monte Carlo and gradient
checks remain separate. These values cover the retained experiment with
headroom; they are not an ADC allocation. The README records source, clock,
load, deadline and history limitations. The behavior check and numerical
evidence can be reviewed and used without the proposed capacitance-balance
declarations or bounds. *Rejected:* returning a midpoint without its unresolved
interval (would hide lost precision); deriving an application offset allocation
from the measured layouts; making the circuit check depend on an intent API (the
physical comparison and the resulting circuit behavior guard different things).

**StrongARM numerical refinement uses the public transient API on extracted
circuits.** Its bench optionally accepts a maximum step and integration method,
forwarding them to the simulator API introduced by commit 6aa08e4b0. The
production default stays trapezoidal with 400 steps per period. Selected cases
exercised both PDKs and crossing styles, the largest GF180 systematic offset and
its cancellation example, and SKY130's widest brackets, all in the rows-engine
layout, and the regression went with that layout when it was removed; the README
keeps those results. The block-local history regression below covers a selected
case on the production layouts, separately from those old threshold refinements.
The historical checks compared 400, 800 and 1600 steps per period and Gear at
1600, preserving negative/positive threshold endpoints and native output
samples. Its checks drew and verified their own GDS/LVS/extraction, allowed at
most one 25 uV scan bin of endpoint movement relative to refined trapezoidal
integration, and compared refined native waveforms within 2 % of supply,
including equal decision classifications (undecided included) at 800 and 1600
steps and Gear. Near-threshold traces may remain undecided after a short input
history; they must separate by a quarter-supply with the expected polarity and
no later sign reversal. This is a regression criterion for these cases, not a
universal simulator accuracy claim. SKY130's widest two-track case also exposes
input-history dependence: at ss, -40 C, CM 0.8 and 1600 steps, -950 uV resolves
after -10 mV but not after +10 mV; repeating it resolves on the second cycle. A
ramp bracket is conditional on its sequence. Native trace decisions, including
unresolved ones, are retained explicitly. The short-history -550 uV probe
resolves at 400 steps but is undecided with all three refined settings.
Retaining the production default does not certify that marginal classification.
Application acceptance needs preceding-input/decision and reset coverage; scan
resolution, timestep/method sensitivity and application allocation remain
separate.

*Rejected:* copying the DAC's private transient command (duplicates an API
already proposed in commit 6aa08e4b0); switching the framework's default to Gear
(would change all benches); validating only schematic DUTs (misses extracted RC
networks); accepting matching scalar midpoints while ignoring metastability or
raw samples; copying the DAC's 100 ohm application boundary into a comparator
without an application requirement.

**StrongARM keeps an offset-centred opposite-history regression on both
production layouts, using built requirements and refined integration; internal
reset traces are diagnostic, not a threshold criterion.** The block-local
`strongarm_history_test` reads the production geometry, extraction and passing
LVS with each target's built parameters and requirements, so a scratch clock or
size override cannot certify the block. It guards the opposite-history window
rather than the static offset, which `test_systematic_offset` holds to
`±max_systematic_offset` (±1.5 mV) over the full PVT grid. At SKY130 fs, 27 °C,
nominal supply and common mode 0.8 of the supply, each shard first locates the
layout's static offset `V_off` with its own integration settings — the midpoint
of the coarsely bisected `[+10 mV, x]` and `[−10 mV, x]` thresholds — and
asserts `|V_off| ≤ max_systematic_offset`. Then `V_off ± 0.25 mV` must decide
`sign(x)` after both +10 and −10 mV histories, with 800 and 1600 steps per
period in trapezoidal integration and 1600 in Gear. Centring on `V_off`
decouples the reset-history check from benign microvolt offset drift while still
failing both signs on both layouts for the old 2 ns incomplete-reset clock,
where the history window is 1,238 µV on three levels (1,328 µV on four tracks)
versus 4.4 µV (5.0 µV) at 3 ns. The README records the 2 ns negative control and
the 3 ns results. This regression supplements the normal threshold, timing, PVT,
mismatch and gradient checks; it is no universal reset or history-independence
claim. *Rejected:* a fixed zero-centred probe at ±0.25 mV (three-levels'
built-in crossing asymmetry already left only 2.6–4.3 µV of margin between
`V_th(−10 mV)` and +0.25 mV, so the +6.8 µV offset shift under frame-fill step
14 crossed +0.25 mV even though the 4.4 µV history window did not widen);
treating an output-reset level or a ramp threshold bracket as proof of
independence from earlier inputs; bounding internal-root residuals as though
they were input-referred offset; a zero-input polarity requirement or a new
sub-mV timing limit; changing the framework's default integrator for this
block-local case.

**The StrongARM's reset switches have dummy switches on `clkb`, whose ratios its
parameters require.** As the clock turns the reset switches off, their channels'
charge kicked the internal nodes' and the outputs' PMOS junctions into forward
bias in the activities' transients, up to 0.25 V on gf180mcuD and 0.36 V on
sky130A against the voltage check's 0.1 V (gf180mcuD's estimate is 0.3 V since
2026-12-05, which the undummied 0.25 V would meet; sky130A's 0.1 V is
SkyWater's, and the dummies stay on both); each now has a dummy switch on its
node (`DummySwitch`, schematics.md), gated by `clkb`, the clock's complement, a
port that its requirements allow to be half a hundredth of a period late
(`clkb_delay_period_fraction`), which `test_late_clkb` checks. The outputs'
dummies are half their switches' width, and the internal nodes' twice M9's and
M10's, as the input pair's channel kicks the internal nodes too (on gf180mcuD
3/2, one finger, until the internal nodes' columns stepped in: two fingers
didn't fit beside them, and twice puts the winning output at 0.0886 rather than
0.0905 V); M9 and M10 have a size of their own (`internal_reset`). The ratios
are required rather than unset for none, as schematics.md allows where the
block's own port is the complement ("A dummy switch is a device of the schematic
..."): `clkb` is a port of the drawn schematic in every variant, which needs
gates to drive, and its diagram draws the dummies. Each dummy shares its
switch's node's diffusion (`~`). On gf180mcuD M7 and M8 are two fingers, so that
their dummies, half as wide, are one finger as wide as theirs, and no group of
the PMOS row is narrower than both its neighbours, a U of diffusion that
GF180MCU's SH.6 advises against (the user's choice, 2026-11-04); M7's first
finger and MD7, one width, still make a run narrower than M9 and M5 either side,
a shallow U 0.2 µm deep on M9's side, which the deck's SH.6 leaves out and the
U-shaped diffusion's check finds, and which the block declines:
`MD9 ~ M9 ~ M7 ~ MD7 ~ M5 ~ M7 | ...`, MD7 between M7's first finger and the
PMOS latch, M7's second finger beside the latch's source and at the axis, where
each output's drain faces the other's. Two-finger switches can't stand as
one-finger ones do, the switch beside M9 on `vdd` and beside its dummy on the
output, as both ends of two fingers are on one net, so each output has three
regions of diffusion rather than two. That row reaches 5.45 µm from the axis on
gf180mcuD, past the pair's outermost drains at 5.10 µm, so the internal nodes'
columns step in, in the gates' channel, to land on the row's tracks of those
nodes. On sky130A M7 and M8 are one finger, as before, and its MD7 and MD8 draw
two Us, which no sky130A deck checks: in two fingers, after layout, a decision
followed the one before by over 1 mV at fs, 125 °C and a common mode of 0.8 of
the supply, which the schematic's didn't, for a reason not found. The row
follows the switches' fingers (`pmos_row`), under one diagram. The README,
"Dummy switches", has the measurements. *Rejected:* M7 and M8 in one finger on
gf180mcuD, MD7 and MD8 0.5 µm wide between them and the PMOS latch, which SH.6
finds (that layout, with the clock kept from the outputs, decided in 751.6 ps at
worst in 302.8 µm²); two fingers on sky130A too, until what gives its layout the
memory above is found and fixed; with two fingers, M7's beside each other with
MD7 at the axis or beside M5 (each output three regions too, M5 moved beside M9,
and on sky130A the same memory), a `/` between M9 and MD7 that keeps `vdd`
shared at the axis (the row 5.75 µm from the axis on gf180mcuD, a `vdd` region
of its own, and on sky130A the same memory), and M5's drain at the axis (a 2 µm
region of each output where the others put 0.5 µm); the internal dummies at 3/2
on gf180mcuD, one finger (the winning output at 0.0905 rather than 0.0886 V, and
needed only while the internal nodes' columns stood beside the row); M9 and M10
at 0.5 µm on gf180mcuD, one width with the run, which leaves no U (after layout
the threshold scan is nonmonotonic, a negative decision at a larger input than a
positive one, in both layouts, and every test after layout fails with it);
`MD9 ~ M9 / M7 ~ MD7 ~ M5 ~ M7`, which ends the narrower run at a gap (with the
internal dummies at twice M9's width, the row reaches past where the internal
node's column steps in); lighter internal dummies on sky130A, 3/2 of their
switches (no faster, and the threshold's bracket wider, 150 µV); ratios unset
for none (a second schematic without `clkb` and pictures without the dummies);
keeping `clkb` from the outputs (the four tracks' cell 325.4 µm², past the
321.25 µm² that the use allows, for coupling that takes back some of the
clock's).

**The double tail's layout is its stick diagram, whose outputs each pass under
their own side's clock riser on both crossing lines, and whose outputs' vias
keep one cut on both PDKs.** `double_tail.stk` declares the two stages' rows,
their gaps `auto`, and routes them as the three pictures that it was written
from did (proposals/done/stick_blocks.md, step 5): the latch stage and the input
stage, and the outputs' `m4` crossing on the latch's lines `high` and `low`.
outp crosses on `low` to its gates' spine and outn on `high`; each also runs on
the other line from its trunk, turning at `T` and `U`, and on to an end at
nothing, which the crossing's `half_turn` holds, the lowering standing each end
as near the axis as the other output's via on its spine lets it. The ends
balance the outputs' coupling to `clkb`: the pictures' drawing found that
without them `clkb` coupled 0.249 fF to outn and 0.236 fF to outp on sky130A,
past the symmetry test's tolerance, and 0.2527 and 0.2521 fF with them (the
authored construction's: 0.2511 and 0.2497). The outputs' vias keep one cut on
sky130A too, though two fit there in a cell of the same size: two cuts widen the
crossing's `m4` via on P, which stands outn's free end on `low` further out, so
that outn's `m4` covers less of `clkb`'s jog to MD4's gate than outp's covers of
the jog to MD3's, and `clkb`'s couplings to the outputs differed by 1.64 of the
tolerance (0.919 against 0.888 fF), against 0.79 with one cut (the README's "The
stick diagram"). At its port it passed the spec after layout, DRC, LVS and the
symmetry, matching and electromigration tests on both PDKs, with the pictures'
shortfalls. *Rejected:* keeping the authored construction the default (the same
routing in some 450 lines that neither the edit tools nor explain read, against
three pictures of 26 lines, and a diagram that Stick's tools read); the crossing
without the ends (above); the outputs' second cuts on sky130A (above); the jogs
of `clkb` to the dummy switches between the crossing's lines, where the half
turn would balance them (four `m3` columns, E, N, P and H, then stand within the
1.5 µm between MD3's and MD4's gates on sky130A, which they can't), or below the
NMOS latch (the cells 4.6 % and 8.7 % smaller, but `clk`'s couplings to the
outputs, and on gf180mcuD `vss`'s, then failed the symmetry test); the direct
crossing, each output on one line only (on GF180MCU its offset without mismatch
was 1.186 mV, past the 1 mV limit, and on SKY130 two pairs failed the symmetry
test, commit 53f4d0154); the free ends placed as the crossings cases place
theirs, by a `mirror_x` of each end line's own that leaves the steps N and P
unpaired, so that each end stands at the other output's step's mirror place
(here each step stands on the other output's side, N carrying outn left of the
axis and P outp right of it, so that place lies within the other output's own
`m4` run on the same line, and the lowering refuses the diagram, 1.375 µm
lacking on gf180mcuD and 1.125 µm on sky130A); excluding the clock's couplings
from the intent, or a larger tolerance (the intent is the circuit's requirement,
which a layout must meet rather than choose).

**The double tail's procedural layout is a block of its own,
`double_tail_procedural`, the example of routes that depend on the parameters,
and Ledare's tests check those routes beyond its sizes (proposals/done/
procedural_layouts.md, step 6b).** Its layout is a script,
`double_tail.stk.star`, which the framework's actions draw with no Python of the
block's (routing.md, "Procedural layouts"): the construction that the double
tail's pictures were drawn from, on the pictures' rows, which it declares as
`place_double_tail` did, with routes that it chooses from the placed rows and
the PDK's figures: a supply's via beside the rail's outer strap where the rail
has room, else beyond the rail on an `m1` extension; the feedback's branches
between the latch's gates where both minimum areas fit, else from the axis side;
a ground joint where two rows' straps meet the rail at one x; reflections about
corresponding extreme contacts, so that collected drains may have several; and,
where the parameters choose the dummy switches, their clocks' routes ("The
double tail's dummy switches are half its precharge switches and half its
latch's tail, ..."). Only the first was beyond a picture, which can draw either
landing but states one for every size (proposals/done/routing_pictures.md, gap
17): the pictures, which land beside the outer strap, failed at the supply's via
where the PMOS latch's or its tail's fingers double, which the rail left no room
for beyond the PMOS row's outer strap, and with the dummy switches at that row's
ends they draw them. Of the 42 size variants of each that Ledare's tests pin
(layout_library.md, "The picture layouts' size variants are Ledare's tests, of
three changes"), the pictures drew 21 and the procedural layout 22, ten and
twelve fewer than before the input pair's keep-off refused a clock column over
its gates, neither the precharge switches in two fingers with the dummy
switches, and the stick diagram that replaced the pictures draws the same 22 as
the procedural layout; the pictures drew the feedback wherever the procedural
layout takes the axis side (their spine may stand over a gate's access), and the
joints wherever it does. Its value is in those routes, which the double tail's
sizes take one side of, so its checks reach the other sides too, at little cost.
It is a block over the double tail's schematic (`double_tail.schi`, whose module
the double tail makes), spec, parameters' message, parameter files and
requirements, which the BUILD file states once for both, as the low-offset OTA
is a block over the OTA's schematic ("`ota_fast` is a variant of the OTA;
`ota_low_offset` is a block of its own."), and states its own single cuts in its
parameters, as a script's block does. A block's layout is one kind ("A block's
layout is its stick diagram or its procedural layout, one of them: ..."), and a
variant draws with its block's, so a script can't be a variant's layout beside
the double tail's stick diagram (proposals/done/stick_blocks.md, Decided, 8):
the variant `double_tail_authored`, which drew the construction in Python where
its parameters chose it, `routing: AUTHORED`, went with the parameter, and the
block took its sizes, its listings and its goldens, which draw the same cells,
byte for byte. Its whole suite runs on both PDKs, the spec after layout, the
sign-off checks and the electromigration test among them, but for its spec's
Monte Carlo and gradients, which it leaves unsimulated, which marks it
unfinished (specs.md, "A target may leave its spec's tests of Monte Carlo
samples ..."): nothing places it, and it routes the double tail's rows at the
double tail's sizes, whose offsets the double tail's own tests measure. A sweep
of its sizes is its own, `double_tail_procedural_sweep`. The Python that it was
ported from, `double_tail_authored_layout.py`, was the block's test code
(`testonly`), to which a parity test held the script's graph, rows' declarations
and statements, byte for byte but for the rows' sources, at its sizes and each
size variant whose rows place, until step 8 deleted it with `Design`; the script
is the block's only layout, which its goldens, DRC, LVS, sign-off and spec hold.
Ledare's tests, in `framework_tests`, as they check a procedural layout at sizes
that no target uses: DRC and LVS of the five size variants that take the
extension, the axis-side branches and joints off the axis, each drawn through
`ScriptLayout` and checked to take its branches by the host's graph
(`double_tail_procedural_variants_check_test_<pdk>`), those that take the
extension without the dummy switches, as with them MD11's contacts end the PMOS
row and the rail always has room for the landing; and a golden of its size
variants. Before the dummy switches its own sizes were the double tail's but on
SKY130 the switches in one 3 µm finger, at which it was qualified as the double
tail's layout (the qualification README), as at the double tail's two its
outputs' capacitances to ground differed by 0.95 of the symmetry test's
tolerance; with them, that difference is 0.70 of it, its nearest pair (0.74 on
GF180MCU, to `tail2`), and its sizes are the double tail's. At that adoption it
passed its spec's nominal tests after layout on both PDKs, and every check of
its layout, with the matching test's shortfalls of its sizes and the block's
voltage listing. Later 2 ns failures and the revised 3 ns qualification are
recorded in the README. *Rejected:* removing it (no block would show routes on
rows that depend on the sizes, which a diagram can't state); a variant of the
double tail whose layout is the script (a variant draws with its block's layout,
and a block's layout is one kind); keeping it the double tail's in Python, as a
technique that its parameters choose (`Design` goes for procedural layouts,
proposals/done/procedural_layouts.md, the user's decision 5, and Python beside a
diagram would be two layouts of one block once the double tail's pictures are a
diagram); its requirements written again in its BUILD (one use, stated once);
checking it at its sizes alone (they reach one side of each route, and the notch
that the lowering fills beside the `m1` extension, which DRC backs, only a
variant draws); tests of its own in the block's package, DRC, LVS, the symmetry,
matching and golden tests, as the authored construction had (a block's suite
runs every check, and they missed the sign-off checks: "A block is its
schematic, bench and spec, and its layout once drawn"); its Monte Carlo and
gradients run (about a third of the solver actions of a spec check, for the
offsets of rows that the double tail's own tests measure); keeping its one 3 µm
switch finger on SKY130 with the dummy switches (its worst decision then took
524 ps, past the 500 ps limit, and 1.366 pJ); keeping its other crossings, the
direct and the reversed, and the single supply trunk, which only compared
crossings, and the rows engine's layout, with its quad (a block keeps an
alternative only where it shows a pattern: "A block is its schematic, bench and
spec, and its layout once drawn"); selecting another route silently after a
lowering error, or claiming that the nominal qualification covers every size
(Ledare's tests pin the variants' drawings and their DRC and LVS, not their
electrical results); checking its symmetry at one sizing and its matching and
golden at another (one target, one statement of its sizes); giving its crossing
the pictures' ends, so that it might pass at two fingers before the dummy
switches (not a small change: the other output's via pad on its spine, 0.505 to
0.835 µm from the axis, would stop an end at about 1.1 µm, against its turn's
1.27, so its spines would have to move too, which is another crossing than the
one qualified, and with the cause unknown nothing shows that it would pass);
listing the mismatch as known (`ParasiticSymmetry` is the schematic's
requirement, which a layout meets rather than waives).

**The double tail's SKY130 latch is 7/28 µm, and its switches two 1.5 µm
fingers, for the decision time.** SKY130 keeps the input stage and uses a 7 µm
PMOS latch with a 28 µm tail and switches in two fingers. In the historical 2 ns
sizing run the then-unchanged spec passed, at 473.0 ps worst decision and 1.180
pJ supply and clock energy against 500 ps and 1.2625 pJ (later 1.33 pJ for the
dummy switches, then 1.60 pJ with the authorized 3 ns budget below), in 173.6
µm². A sweep of the pictures' layout measured the latch's alternatives with
one-finger switches, as one of the authored construction had (the qualification
README): 4/16 µm, the size before, takes 597 ps and 6/24 µm 515 ps; 7/28 µm 495
ps; 8/32 µm decides in 479 ps, and took 1.267 pJ, 4.1 fJ over the energy limit,
at 1.98 V, 1.1 of the supply, which the spec now caps at 1.95 V (specs.md, "A
supply that a test states is capped ..."). The whole spec through layout then
compared the switches: one 3 µm finger, the size before, 495.4 ps and 1.216 pJ
in 187.3 µm²; two 1.5 µm fingers, which share their drain, so that the outputs'
junctions are about half as large, 473.0 ps and 1.180 pJ, with the same offset
(26.3 against 26.6 mV); two of 1.25 µm 32.1 mV, over the 30 mV limit (the spec's
verdict, though 30 samples can't tell it sharply from 26.3 mV), and two of 1.75
µm 501 ps and 1.30 pJ. *Rejected for that sizing choice:* relaxing the
then-required timing or energy, or changing parasitic intent; the 8/32 µm latch
with one-finger switches (it decides later, in 479.4 ps, than 7/28 µm with
two-finger switches, 473.0 ps, 471.6 at the gaps that the rows now derive, and
in more energy, 1.267 against 1.180 pJ at 1.98 V); narrower or wider two-finger
switches (above); the 6/24 µm latch with two-finger switches, which decides in
491.8 ps in 1.118 pJ and 169 µm² (the latch sweep; not through the whole spec):
7/28 µm keeps 27 ps of the 500 ps limit against its 8 ps, within the energy and
area limits still.

**The SKY130 SAR comparator budget allows a 3 ns period and 750 ps decision,
with 1.60 pJ for double tail and the unchanged 0.50375 pJ for StrongARM; reset
correctness is required even at a performance cost.** The user authorized this
relaxation on 2026-11-18. The longer period gives internal reset and
near-threshold regeneration more time without adding reset-device loading. The
budget stays shared in `SAR_ADC`, so both comparators and the preamplifier use
the same period. The 1.5 ns evaluation phase leaves 750 ps for SAR logic; ten
cycles take 30 ns of the 50 ns conversion phase. This preserves room for the
nominal 10 MS/s target but is not qualification of complete ADC timing. Clock
edges and late-`clkb` allowances scale with the period: 60 ps edges, 15 ps late
`clkb` for StrongARM and 30 ps for double tail. The resistor preamp's bandwidth
minimum follows `4.6 / (pi * period)` and its recovery deadline half the period;
inverter and buffer activity rates follow its inverse.

This requirement change keeps loads, schematic intent, matching, physical limits
and the StrongARM's ±1.5 mV threshold and 150 µV half-width guards.
Qualification must use the normal schematic and extracted specs and sign-off
checks at the built requirements. A focused screen cannot establish adoption,
and removing a formerly applicable shortfall listing cannot substitute for those
reports; the listings must match the actual remaining failures. Alternative
layouts that omit Monte Carlo or gradients remain unfinished even if their
deterministic tests pass (specs.md, "A target may leave its spec's tests of
Monte Carlo samples ..."). The comparators' READMEs retain the 2 ns failures and
the period/reset experiments as historical evidence, with the 3 ns qualification
status separate. *Rejected:* retaining 2 ns and 500 ps solely because relaxation
was previously unauthorized (the user has now authorized it); increasing reset
sizes to retain that period (the measured candidates failed the unchanged
precision and energy guards); taking 2.5 ns as sufficient from one history case
(both layouts failed the half-width guard); moving intent, precision or physical
limits to fit a screen; treating spare conversion-phase time as proof of full
ADC timing.

**The SKY130 StrongARM tail and double-tail regeneration tail use 160 nm
channels, with their widths, fingers and dummy ratios retained.** At the 3 ns
clock the 150 nm devices exceeded their existing minimum-length hot-carrier
listings. A bounded 160 nm trial retained timing, energy and precision in both
layouts of each block; their READMEs record normal qualification separately.
StrongARM changes M0; double tail changes M11 and its length-inheriting dummy
MD11. The minimum-length guideline no longer applies to those devices, so their
obsolete listings are removed. This does not quantify an aging margin: the check
screens only devices exactly at the class minimum, and is not a lifetime model
(signoff.md, "The hot carrier check"). Remaining physical caps and listings stay
fixed. *Rejected:* raising the tail-device caps to fit the longer clock;
decoupling MD11's length from its switch; claiming that 10 nm beyond minimum
proves reliability.

**The double tail's dummy switches are half its precharge switches and half its
latch's tail, each beside its switch at its row's ends, and its stick diagram
states `fn` and `fp` whole on gf180mcuD when it draws the dummies.** The
precharge switches M3 and M4 kick `fn` and `fp` above the supply as `clk` rises,
and M11 kicks `tail2` as `clkb` rises, which forward-biased the PMOS junctions
on those nodes past 0.1 V in the voltage test (up to 0.29 V on GF180MCU and 0.33
V on SKY130), which the block listed (gf180mcuD's estimate is 0.3 V since
2026-12-05, which 0.29 V would meet; sky130A's 0.1 V is SkyWater's, and the
dummies stay on both). The parameters choose `DummySwitch`es (schematics.md, "A
dummy switch is a device of the schematic that `DummySwitch` names ..."),
`dummy_switches { precharge: 1/2, tail2: 1/2 }` on both PDKs, one message with a
ratio each so that a sweep varies either: MD3 and MD4 on `fn` and `fp`, gated by
`clkb`, and MD11 on `tail2`, gated by `clk`. With them the worst forward bias is
0.074 and 0.075 V, and the block lists only the nodes' overshoots. The rows put
each beside its switch: `MD3 ~ M3 | M4 ~ MD4`, each a 0.5 µm finger stepped onto
its switch's 1 µm drain (rows.md, the marks), and `MD11 M11 M9 | M10 M11 MD11`,
at M11's width. `clkb` reaches MD3 and MD4 from M11's risers, which jog to
columns that drop between the input pair and its tail, crossing the inputs as
mirror images, and `clk` reaches MD11 from the axis on `m4`; a layout without
them stays a choice of its parameters (`dummy_switches` unset), for a sweep to
compare. Their gates and the clocks' longer wiring cost SKY130's energy: after
layout a decision took 1.311 pJ, against 1.166 pJ without them and the 1.2625 pJ
limit, a quarter above what a decision took when it was set; the user raised the
limit to 1.33 pJ on 2026-11-04, before the 3 ns budget above. MD3's and MD4's
outer terminals, 0.5 µm wide, hold one contact. The pictures stated `fn` and
`fp` whole on both PDKs ("A block's parameters state the nets whose connections
keep single cuts, ..."), their vias one cut each where the room for two took the
cell from 230.9 to 271.8 µm² on GF180MCU and from 171.7 to 179.2 µm² on SKY130.
The diagram states them whole on gf180mcuD where it draws the dummies
(`single_cuts([net("fn"), net("fp")], when = gf180 and dummies)`); on sky130A
the routing's vias take two cuts, and the redundant cuts accept the terminals'
single `mcon` by their width, one each, which the exceptions pin
(double_tail_exceptions.txtpb; by size since the user's decision of 2026-12-06,
before which the exceptions listed them unstated). The README's "Dummy switches"
has the measurements. *Rejected:* the PMOS row reordered,
`M9 M11 MD11 | MD11 M11 M10`, `clk` on one column on the axis (on SKY130 1.2647
pJ, but its worst decision 500.8 ps, past the 500 ps limit, and the latch's pair
at the row's ends falls short of the dummies rule; on GF180MCU it doesn't draw);
`tail2: 1/4` on SKY130 (1.2648 pJ, but `tail2`'s forward bias 0.123 V); no dummy
switches on SKY130 alone (the forward bias listed on one PDK, and the PDKs'
layouts apart); `clkb`'s columns straight down from M11's (on GF180MCU a column
would stand over latch_n's outer `outp` contact, which a picture can't draw),
down over the input pair's gates (`clkb` covered 14 % of them on GF180MCU and
8.3 % on SKY130, against the precise pair's 1 %), or outside the clock's risers
with the pair's metal stated (`same_metal`), which grew the cells to 318 and 237
µm²; stating `fn`'s and `fp`'s contacts alone (a statement can't name a row's
contact); a Ledare change that lets it, which would keep their vias at two cuts,
or a precharge wide enough for two contacts at the dummies' outer terminals
(each the user's, outside this change).

**The double tail holds how much its kickback depends on the input's common
mode: at each corner, temperature and supply of its `decisions` test, the
peak-to-peak over the two common modes of each run's greatest kickback, from the
test's own calls (proposals/done/spec_reductions.md, step 7).** The test sweeps
the common mode at half the supply and 0.8 of it over 30 corners, temperatures
and supplies; it derives `kick := greatest(cycles.cycles.kickback)` and holds
`peak_to_peak(kick, over = "common_mode", per = ["corner", "temperature", "supply"])`,
30 groups of two, to `max_kickback_variation_per_smallest_input` times
`smallest_input`, as `max_kickback_per_smallest_input` is a fraction of it. The
kickback is the largest magnitude by which the differential input moves before
the latch commits, and every cycle's was positive at every condition, so a run's
greatest is its largest, and the limit bounds how much that worst magnitude
changes between the two common modes, not how alike every decision moves the
input. The converter gives the figure no budget, so it is a regression limit, as
the block's energy, area and coupling limits are: a quarter above the most
measured before and after layout in both layouts' blocks, rounded outwards,
0.015 of the smallest input (75 µV) on gf180mcuD and 0.035 (175 µV) on sky130A,
so that a change that makes the worst spread a third larger fails. The
requirement files state the reason, and the
[qualification record](../../../blocks/double_tail/qualification/README.md#the-kickback-over-the-common-mode)
the figures. Both blocks' spec holds it, `double_tail`'s and
`double_tail_procedural`'s, and it adds no simulation, as it reads the test's
calls. *Rejected:* a share of the kickback's own limit, a fifth of the smallest
input (the converter's READMEs give the dependence no budget, and the
requirement files call the limit no allocation of the kickback's); the spread
over the common mode and the test's other axes together, one group of 60 (the
kickback's spread over parts, temperatures and supplies, another requirement
than its dependence on the common mode, as the proposal's worked examples tell
the groupings apart); a test of its own (new calls, where the `decisions` test's
are read again).

## OTA

**The OTA and the fast OTA draw one stick diagram, its m3 trunk the output, at
the gaps that it needs.** `ota.stk`, which the OTA's BUILD names
(`layout = "ota.stk"`), declares the rows, each turned as stated, no gap stated,
which the lowering widens to the room that the routing needs, and their routing,
as the routing picture that drew the block until its port stated them;
`ota_fast` draws the same diagram at its sizes, and derives its own gaps. The
output's pin is on the m3 column that joins the load's `out` collector to the
pair's, the mirror image of `x`'s, so it adds no metal. The picture's other
outputs, an m3 branch from the trunk's foot and its lift to m4, passed the same
spec, but each adds a run to `out` that `x` has no image of, and buys only
another place for the pin, which no parent asks for. Sizes that the diagram
can't draw fail with the lowering's or the rows' error, which the layout golden
records. *Rejected:* keeping the rows engine's layout, or the branch outputs, as
alternatives (a layout that a better one replaces goes; the double tail's
crossing shows an overlay over labels); relaxing area or electrical limits;
falling back to the rows engine for sizes the picture can't draw; the gaps that
a sweep of eight through the spec had chosen, 600, 1000, 1200 and 600 nm, the
tightest that fit on both PDKs, stated (the derived gaps take 18 and 17 % from
the cell's area on GF180MCU and SKY130, and the spec passes); `routing_gaps_nm`,
the parameter by which that sweep varied them, kept as lower bounds (`at_least`)
for sweeps of wider gaps: wider gaps bought nothing that the spec rewards, as
the sweep's eight passed alike, and a variant below the derived gaps would draw
the same cell as the others under its name, so the parameter went with its
sweep.

**The OTA's layout is its stick diagram, which keeps one cut on `x`'s and
`out`'s vias for the area that two cost.** `ota.stk` states what the picture
stated, `keep_clear` over the load's and the pair's rows and the frame's
`mirror_x`, which leaves the diode, `x`'s run on to it and the output's pin
without an image, as the picture's `Expansion.asymmetric` listed them, and
`stick_pictures_test` held it to the picture before the port with three
differences pinned: `ibias`'s pin, on an m2 stub over the bias row's gate strap,
as a diagram's strap took no pin then, and since a strap takes one, the diode's
strap, as the picture's was, the stub gone and the cell on gf180mcuD 225 nm
lower; the supplies' pins, their rails' metal rather than a strap's; and no
single cut of the tail in `ota_fast` on gf180mcuD, where the lowering lands two.
`x`'s and `out`'s vias keep one cut, partners under the `mirror_x`, as the
picture's parameters kept them, for another reason: two made the cells on
gf180mcuD 520 nm taller (4.6 %) at the port and the fast OTA's on sky130A 320 nm
(3.5 %), where the load's same metal, the reason that the picture's parameters
gave, holds either way. It was ported from its picture in
proposals/done/stick_blocks.md's step 5: its cells were 2.0 % larger on
gf180mcuD (225 nm of it `ibias`'s stub's via on the gate strap) and 0.8 % for
the fast OTA, 3.4 and 2.1 % since the lowering keeps the room of DMF.5's end
pads, and are within 0.05 % on sky130A; its checks and its spec pass with the
shortfalls that its picture's had, but the load's same wiring on gf180mcuD,
which it meets with `vdd`'s pin the whole rail, and the fast OTA's DMF.5 route
end pads on gf180mcuD, 8 landings without a pad. *Rejected:* the single cuts
dropped (every via takes two, and the sign-off's redundant cuts are OK, but the
cells grow, the OTA's on sky130A alone the same); `ibias`'s stub on the bias
row's `ibias` contact below the row (the fast OTA's cell on gf180mcuD 515 nm
taller); a column of `ibias` to an edge (it passes the tail's column on the
axis); `x`'s and `out`'s columns over the pair's innermost drains alone (the
load's landing among its drains, which the picture held on the innermost, but
drawn at any length of the pair and the load).

**The OTA keeps its signal pins on the same routes, for now, and exports its
supplies on their rails.** Its pins are pieces of its routing, which its stick
diagram exports where its picture did, as near as a diagram can: `out`'s m3
trunk between the load and the pair, the inputs' m2 stubs, `ibias`'s m1 diode
strap, as the picture's was, and the supplies' rails. The ports declare no edge,
so they promise a parent none, and these pins serve few (layout_library.md,
"Where a parent joins a port is the schematic's"): `ibias`'s pin is the strap's
m1 between the diode's contacts and its gate strap, too narrow to hold a via1's
pad on sky130A (the window 140 nm across against the pad's 260), so a parent
continues it on m1 out of the pin before it changes layers, as an enclosed via1
can't land inside the pin's rectangle; placed in a parent, `connect` found no
room for `ibias`'s wire on either PDK when the pin was an m2 stub over the gate
strap, and couldn't run one wire across the inputs' stubs, 0.14 µm tall, on
SKY130, and in a follower couldn't join `inn` to `out` on either, as their pins
don't overlap in height (Python's `Layout.connect`, until stick_hierarchy.md's
step 9 deleted it). `vdd`'s pin, the strap on M3's side as the picture exported
it, also moved the load's drops apart, 24.1 and 30.9 µV on GF180MCU and SKY130
rather than 0.06 and 1.55 µV, against limits of 170 and 215 µV; the diagram's
pin is the rail. The low-offset OTA's diagram exports its pins so too (`inp`'s
and `inn`'s on their outer columns beside the pair), which keeps the bias's and
the supplies' columns off its quads, so that both are kept clear, but for the
supplies', which are its rails, the top one `vdd`'s and the bottom one `vss`'s,
each its own mirror image: on the load's first strap, `vdd`'s pin gave M3's
sources 2.7 ohms less between them on SKY130 than M4's with the metals' width
bias, past what the symmetry test allows, and they are equal without it. The
symmetry holds for that interface, each rail one ideal connection, not for a
supply joined at one point of a rail. No block places the OTA. When one does,
the OTA's signal ports declare the edges where it joins them in `PortSpec.edge`,
the diagram runs their pins there, short, which `finish` checks, and its
supplies stay rails and straps. *Rejected:* full-height m3 columns drawn after
the picture for every port (they served a follower that only a test built, were
drawn by coordinate arithmetic outside the picture, and crossed the load and the
pair, so that the layout couldn't state those rows kept clear; the fast OTA,
whose rows-engine layout had such columns, has half the wiring on `out` and
`inn` with the picture's pins, and 2.5 % (GF180MCU) and 3.3 % (SKY130) more
worst-case bandwidth after layout); edges and arrows now (deciding the interface
for a parent that does not exist yet).

**The low-offset OTA's layout crosses its inputs above its pair, with an `m2`
strip of `vss` between the crossing and the well.** Each input has a gate on
both sides of the axis in both rows of the pair's quad, so the inputs cross on
four `m2` tracks between the substrate tap and the pair's upper row, on a column
per input and side standing on that row's gates, whose feeds below it reach the
lower row's. A four-track crossing's middle tracks and steps are images under a
half turn, not mirror images: next to the substrate tap's rail, with the well
beyond it, the crossing coupled the inputs to `vdd` 0.43 and 0.49 fF on SKY130,
13 % apart, which the symmetry test fails, so a strip of `vss` on `m2` stands
between: the picture drew it over that rail, where they coupled 0.161 fF each
when it was written and 0.4791 and 0.4805 fF before its port, 10 % of the test's
limit apart; its stick diagram writes it on a track of its own just below the
rail, as a track stands between bands, never on one, and they couple 0.3655 and
0.3678 fF, 17 % of the limit apart. The upper row's gates are accessed on a line
of their own below the crossing, so that each input's path between its gates
takes as many vias as the other's. *Rejected:* the crossing above the load, as
the rows engine drew it (the inputs' columns over the load's gates); the
crossing without the strip (above); a track of `vss` between the rail and the
crossing (as symmetric, a track higher); the upper row's gates accessed on the
crossing's own vias (a line lower, but `inp`'s path between its gates then takes
four via2s more than `inn`'s, 8 to 14 Ω apart, which the symmetry test fails); a
picture or a diagram per PDK (one serves both, the load's gates joined by a
diode connection rather than a landing, as their contacts stand in another order
against `x`'s column on each PDK).

**The low-offset OTA's layout has a tap row between each quad's rows, on both
PDKs, which holds every diffusion within sky130A's 6 µm of a tap.** sky130A
holds blocks to 6 µm (proposals/done/signoff.md, decision 4), which the quads'
rows, 6 and 6.25 µm tall there, meet only between two tap rows: a well tap
between the load's rows (`vdd_load`), and a substrate tap between the pair's,
below the upper row's tracks and above the feeds to the lower row's gates
(`vss_pair`). The load's lower row's gates, which a channel line joined to the
upper row's (`x.g↕`), are strapped to that row's own `x` drains (`x.sd+g`), as
the upper row's are, as `vdd_load` stands between them. The worst diffusion on
sky130A is then the pair's lower row's, 5.92 µm from its taps, where it was
10.62 µm. One layout draws both PDKs, so gf180mcuD, whose 20 µm its four tap
rows met, has the two as well ("Where one construction draws a block on both
PDKs, its tap rows go on both, ..."): its cell is 1.11 µm taller, 924 µm² rather
than 893 (3.5 %), and its worst 6.22 µm (the picture's figures). *Rejected:* a
picture per PDK, the two tap rows on sky130A alone (that entry rejects it); a
third, between the pair's lower row's tracks and the bias transistor (the pair's
lower row 4.52 µm from its taps rather than 5.92, a margin that cost a third of
the resistors that the tap rows add to sky130A's extraction, 1,687 of 5,383);
the load's lower row's gates joined to the upper row's across `vdd_load` (a
join's straps are `m1`, as the rail is).

**The low-offset OTA's layout is its stick diagram, which keeps one cut at its
upper pair row's drain landings on sky130A, so that the pair's drains couple to
the tail alike.** `ota_low_offset.stk`, which the block's BUILD names
(`layout = "ota_low_offset.stk"`), was written from the picture that drew the
block until its port in proposals/done/stick_blocks.md's step 5, and states what
the picture's Python stated beside it: `keep_clear` over each quad with its tap
row, the frame's `mirror_x` and three of its five half turns, gf180mcuD's
`allow_min_space` of `x`'s and `out`'s `m3` and its per-via `no_end_pads`, the
lower pair row's gate joins' two cuts along x there, sky130A's rings and two
rows of contacts in its outer tap rows, and the single cuts, each re-measured:
`x`'s, `out`'s, the tail's and `vss`'s on gf180mcuD (two make the cell 2.37 µm,
965 nm and 60 nm taller, `vss`'s also 12 more landings without DMF.5's pads),
and none of the tail's and `vdd`'s on sky130A, which take two cuts in the same
cell. `stick_pictures_test` held it to the picture with two differences pinned,
`ibias`'s pin on an `m2` stub over the bias row's gate strap, as a strap took no
pin then, and since a strap takes one, the diode's strap, as the picture's was,
the stub gone and the cell on gf180mcuD 170 nm lower, and `vss`'s strip on a
track below its rail (above). Two of the picture's half turns aren't stated, of
the channel above the upper load row and of the one below the lower pair row: on
each, both tracks' contacts reach the same row and `O`'s and `X`'s ends there
leave one way only, so they pair nothing; a window that reaches another channel
pairs nothing that the expansion keeps either, as the rows' contacts don't stand
at the images that the nets' swap asks, and finds no centre on sky130A where it
pairs only columns, and `X` and `O` run past those tracks cross `T` on the axis,
which the lowering refuses on gf180mcuD. They held nothing, the frame's
`mirror_x` and the half turns over `[out_low, x_low]` and `[x1, out1]` holding
the columns, and the symmetry test passes without them; its stick test holds
each half turn stated a correspondence of the expanded graph. A half turn can't
pair two rows' contacts that escape the same way, though a column landing
mid-run there pairs. The lowering, which no level of its objective tells where
across, stands `x`'s and `out`'s columns at ±4.62 µm on sky130A, beside the
other net's innermost drain contacts of the upper pair row, where the picture
drew them at ±0.515 µm; two cuts side by side at their landings there held that
row's drain tracks 410 nm apart, where the lower row's stand 350, so that M2's
drain coupled 0.0109 fF a finger more to the tail than M1's, 72 % of the
symmetry test's limit, against the picture's 39 %: one cut at those two landings
(`pair1_cuts`), which the `mirror_x` keeps alike, takes both channels to 350 nm
and the difference to 0.0049 fF, 32 %. Its cells are 2.2 % smaller on gf180mcuD
(1066 µm²) and 4.0 % on sky130A (3417 µm²); its checks and its spec after layout
pass with the same shortfalls, but gf180mcuD's relaxed cut enclosure (G13), 8
cuts at a corner beside a same-net pad, and its figures move by at most the
unity-gain frequency's last digit and the gradients' noise. *Rejected:* two cuts
at the upper pair row's landings (above); `left_to_right` between those columns
and the contacts beside them (it holds a column's run, not its joins' pads, and
the columns already stand right of them); two cuts on gf180mcuD's `vss`, for 14
cuts doubled at the cost above.

**`ota_fast` is a variant of the OTA; `ota_low_offset` is a block of its own.**
A target for another use is a variant of its block, and a block of its own only
where its measurements or its layout differ (decisions.md, "A block at other
sizes, or for another use, is a variant of it; ..."). The OTA's spec measures as
both the OTA and `ota_fast` need: the unity-gain frequency and the phase margin
on the follower's own loop (ota.bench's `loop`), with `inn` joined to `out` as
in use, so that what `inn` adds to the output's load is in it, which the
open-loop bench, as it holds `inn`, leaves out; and the output range over 200 mV
of input either way in steps of 0.1 mV, enough for `ota_fast`'s gain of about 30
dB and fine enough for the OTA's 51 dB. So `ota_fast` is a `ledare_variant` of
`ota`, with its parameters and an `OtaRequirements` of its own.
`ota_low_offset`'s spec measures more, the offset's drift over the supply and
its offset per unit of a gradient, and it draws its own layout, so it is a
block, with `OtaLowOffsetRequirements`; it reads the unity-gain frequency and
the phase margin from the loop too, so that the whole family measures them
alike, and its 1 MHz, the OTA's 10 MHz at ten times the load, is on the
measurement that the OTA's limit is. The open-loop bench gives only the
open-loop gain at DC, with the offset and the supply current. *Rejected:* the
OTAs' specs reading the open-loop bench, and `ota_fast` a block of its own with
a copy of the OTA's five tests that measured the loop (the loop's unity-gain
frequency is 2.4 to 7.0 % below the bench's on the OTA, 7.8 to 11.3 % on
`ota_fast` before layout and 0.9 to 8.5 % on `ota_low_offset`, so the bench
overstates what a follower in use has; and the copy differed from the OTA's spec
in those two measurements only); a requirement that chose the bench and the span
(how a test measures is the spec's, not a use's); a span per target (the span is
how the test measures, and one for both measures the OTA's range as before,
within 5 nV, where `ota_fast`'s 0.25 mV steps gave way to finer ones, which move
its range by up to 7 mV).

## Current-steering DAC

**The current-steering DAC opens the two-dimensional array gate with a working
circuit and measured alternatives.** `blocks/current_dac` is a three-bit
binary-weighted NMOS sink DAC, using complementary controls supplied by its
parent and a current receiver. Three bits give an exhaustive transfer and a
major carry, 3 to 4, while leaving its post-layout Monte Carlo and gradient
measurements affordable. A fixed dummy LSB is permanently steered to the
negative output, making eight LSBs of output current and zero differential
current at code four; it is an electrical load, distinct from the nonconducting
row-end dummies. The 5 µA reference gives a 45 µA design current with the
reference included. The example interface updates at 1 MS/s, with 1 ns
complementary edges and a 500 ns recovery allowance. Its numerical accuracy
allocation is explicitly a chosen coarse-trim target, not a requirement of the
SAR ADC. Static transfers cover ideal voltage clamps and the loaded receiver's
complete transfer; updates see 100 ohms to an ideal source at the middle of the
receiver's range, half the supply, at each output, with the same resistance in
the independent final DC point. The loaded static case prevents that target from
hiding code-dependent DC drops. The block stays three bits; its schematic's
`bits` parameter, three by default and stated by no parameters file, exists for
Ledare's specimen of a script's array of subcells
(`//framework_tests/private:current_dac_bits`), which draws five, as the
specimen is drawn over the block's own circuit rather than a copy, which would
drift from it ("Tests of Ledare that need real blocks are in framework_tests",
above). Its bench, spec and diagram are written for three, which the diagram's
`require` holds, naming `bits`. At another count, the bits that it keeps keep
their names, a further bit takes the next source's name and letter (M4 and `e`
for the fourth), and the dummy LSB is always the source after the bits',
`M<bits+1>`, on `xd` with MD, so that the bits' letters skip `d`; its generator
refuses a count outside 1 to 8, the field's range, however it is called. Ideal
current clamps exposed trapezoidal ringing in GF180MCU, which interpolation at
one sample could hide; the last-excursion and raw-sample checks caught it. A
finite input impedance defines the receiver boundary without claiming its
bandwidth or a closed-loop TIA response.

The six controls and the permanently high gate of MD, the dummy LSB's switch,
have 100-ohm drivers. Their supply cost is charged separately from the 45 µA DC
current: a nonrecovering driver takes charge from its supply and discharges to
ground, so signed net charge would understate that cost. The fixed energy budget
is one extra 5 µA reference branch over the 1 µs update period at nominal
supply, independent of a variant's bias. Transient analyses select Gear
integration through the public `Tran.method` option. Even finite drivers leave
trapezoidal current ringing in the extracted RC network; integrating only
positive driver current counts that numerical oscillation as supply charge. Gear
removes it. The long observation uses a 600 ps maximum step, a thousandth of its
600 ns, which the bench keeps as a ceiling for longer windows, checked against
50 ps for sampled recovery and drive energy; fast bias peaks use 20 and 10 ps.
Refined Gear and trapezoidal edge measurements agree. The coarse energy is an
estimate, not a conservative bound; the budget has ample margin for the measured
few-percent discretization error.

Those automated 600/50 ps recovery/energy and 20/10 ps edge refinements,
including the refined Gear/trapezoidal comparison, use schematic DUTs on both
PDKs; the raw-tail regression uses the GF180MCU schematic at tt and 1.1 supply.
They do not establish extracted-network convergence. The selected extracted
design passes the broad PVT spec at its production step; the retained nominal
routing characterization reports Gear at 20 ps. That is the scope of those
measurements, not a refined PVT acceptance claim for the alternatives.

The spec bounds every signed endpoint-fitted DNL and INL entry, before and after
layout, and separately bounds absolute gain, offset and current. Each Monte
Carlo sample keeps one physical array over its eight codes' operating points,
each of its own testbench, which merging simulates in one session, on one
reading of the circuit a seed ("Requests that differ only in their testbenches'
own sources' DC values ..." in ledare/toolbox/ngspice/docs/decisions.md), whose
currents are, to the bit on SKY130, those of one testbench whose controls
`Op(sources=...)` set between its points. Sharing the model load cut SKY130's
nominal transfer from 64.7 to 7.5 seconds. Gradient finite differences operate
on the signed entries before taking a worst direction; differentiating a maximum
absolute error could hide its response. The layout is a stick diagram of its
hand-written common centroid, with end dummies and the sources' rows kept clear
of other nets' metal. The rows engine's layout offered a grouped source
placement and other alternatives beside it, which sweeps measured without
changing the circuit; their fields went with it, as a parameter that no layout
draws does ("A parameter that no layout of the block draws is deleted from its
proto", above), their results in its README. Precise matching intent stays
precise, with geometric and parasitic shortfalls named individually. Groups
steps 6 to 8, their claims, named helpers and dummy rows, follow from this
block's evidence; this block does not implement them. *Rejected:* a complete DAC
with decoder and receiver (their design would obscure the source-array
experiment); reusing the mirror bank's ratio spec as a linearity spec (reference
error can be gain error, whereas a DAC's codes depend on its outputs relative to
each other); checking only the fitted transfer (would hide gain and offset);
eight independently sampled DAC instances for Monte Carlo codes (would measure
eight arrays instead of one); claiming receiver settling from voltage-clamped
outputs; loading the device models for every code despite an identical circuit
and one correlated mismatch sample (eight times the SKY130 startup cost);
declaring the switched LSB symmetric with the fixed dummy (their roles in the
circuit differ); building gated pattern APIs before this second array can test
their design; a schematic of the five-bit specimen's own (a copy of the block's,
which drifts from it); `bits` as a number whose 0 means three (the default is
the field's, so that no parameters file states it and an unset field reads
three).

**The current DAC's layout crosses its sources' gates with vss's tracks alone,
within the matching test's 1 %, and feeds M0 up ibias's column on the axis.**
Each source row's sources are collected on one m2 track over the row, fed at
both ends to vss's columns beside the array, so that every finger of every
member has the same metal over its gate, which the rows engine's columns of the
bits' drains through the array fell short of. The bits' drains leave each pair's
channel, off the gates, for columns beside the array. ibias's column stands on
the axis, over the middle drains' contacts, and lands on every row's gates there
and on M0's drains, each accessed over its row, so that the reference current
reaches M0 up that column and crosses no row's gates' access; its edges cross
the middle members' gates, over at most 0.736 % of their area on gf180mcuD and
0.571 % on sky130A, drawn from the diagram. vss's pin is its column beside the
middle rows, between whose halves the sources' current divides. Its wires are as
wide as the parameters state (`vss_width`), 0.5 µm on both PDKs: at each layer's
least width, the sources' drops on gf180mcuD came nearer the symmetry test's
limits than the rows engine's layout's did, and the static DNL and INL rose past
that layout's; on sky130A the width takes the drops well within their limits
(its README's finding 8). *Rejected:* ibias's column beside the array, each
row's gates fed to it, M0's drains strapped to its gates (the reference current
crossed the top and bottom rows' feeds, past the same drops' limit on sky130A);
M0's drains strapped to its gates on the axis (the reference current then
crossed the top and bottom rows' gates' accesses and straps, whose drop moved
those rows' gates of M0 and M3 enough to show in the nominal DNL); M0's drains
accessed in their pairs' channels (the lowering can't prove a drain's escape
there apart from the notch of the gates' access above its row, at one x, which
no order of the picture relates: routing_pictures.md, gap 18); vss's pin on the
bottom tap row's rail (the sources' 45 µA along its `m1` put them about six
times as far above it as the rows engine's layout did); vss's wires at each
layer's least width on gf180mcuD (a ninth of the lowerings, for the drops and
static error above).

**The current DAC's layout is its stick diagram.** `current_dac.stk`, which its
BUILD names (`layout = "current_dac.stk"`), declares the three switch rows, the
six source rows between four tap rows, no gap stated, and their routing, as the
routing picture stated them, which `stick_pictures_test` held it to before the
port with no difference pinned: `keep_clear` over the array, vss's wires as wide
as `vss_width`, the array's symmetry top to bottom about the middle channel's
track of `xd` (its frame's `mirror_y`), so that the derived gaps keep the
members' centroids together, and the four reference fingers and two of each LSB
switch that it is written for, which its `require`s hold. It states no single
cut: the via of `outn`'s on sky130A that the picture's parameters kept to one
cut (`single_cuts`'s `at`) takes two in the lowering, in a cell of the same
size. It is the second block ported from its picture
(proposals/done/stick_blocks.md, step 5): it drew a cell 4.8 % smaller on
gf180mcuD and 18.3 % on sky130A (4368 against 4588 µm², 2601 against 3184;
gf180mcuD's 4407 µm², 3.9 % smaller, since the lowering keeps the room of
DMF.5's end pads), as the lowering packs the switches' gaps, the outer pairs'
channels and the controls' columns tighter where the diagram binds less than the
picture's drawing did, with the same shortfalls of the matching and symmetry
checks, the same drops' margins (20 % and 48 % of their limits), and passes DRC,
LVS and the unchanged spec after layout on both PDKs; its MR gives the tables.
On gf180mcuD, 44 of the lowering's landings went without the end pad that DMF.5
asks for at the port, where the picture's all had one; since the lowering keeps
their room, every landing has its pad, and that guideline is OK in its sign-off
(the README's "The diagram against the picture"). The picture, with its layout
module and `picture_explain`, is gone. *Rejected:* keeping the picture until
every block can port (two clients of the lowering for one block); holding the
port to the picture's area (keeping a layout the same isn't a goal of a port,
proposals/done/stick_blocks.md, "What a port may move", and the checks and the
spec decide).

## Current mirror

**On sky130A the unity-ratio current mirror draws a dummy at each end of its
row, under a second `vss` tap row, with `vss` a column over the cell's height
beside it that their gates join, as without them its ratio falls under its limit
after layout; its other variants, the block and gf180mcuD, which meet theirs,
keep the row without dummies.** Since each extracted finger's mobility takes its
diffusion's stress (third_party/ngspice/README.md, "Patches"), M2's two fingers,
one at each end of the row with its diffusion ending beside it, carry less than
M1's inside it, and the unity mirror's mean ratio's bound after layout fell to
0.899 and its ratio to 0.887 at −40 °C, under the 0.9 that its requirements
allow; the ratio-2 mirrors stay within theirs, by 16 % at least. Its row ends on
`iout`, so the dummies' gates, on `vss`, need joining: strapped down to the tap
row below, they cross `iout`'s collector, which the lowering can't order. With
them, drawn, its mean ratio's bound is 0.979 and its ratio 0.988 at worst, in
38.4 µm² from 20.5 (37.0 µm² as its diagram draws it), within 45.75 µm²; the
parameters' `dummies` chooses the construction (the diagram's `dummied`), whose
dummies' gates join `vss`'s column by an m2 wire over the row, as a diagram's
rail takes no gate straps. *Rejected:* listing the shortfall (a dummy at each
end passes with margin within the area); the dummies on every variant and PDK
(the others pass without them, and gf180mcuD's models leave the stress out);
their gates strapped down to the tap row below (above).

**The current mirror's layout is its stick diagram, which states equal metal
over M1's and M2's gates.** `current_mirror.stk`, which its BUILD names
(`layout = "current_mirror.stk"`), declares the `M2 M1 M2` row over its tap, no
gap stated, and with dummies the tap row above, and their routing, as the
routing picture stated them, which `stick_pictures_test` held it to before the
port: `vss`'s contacts strapped to the rail, `iout` collected on m2 below the
row, `iin`'s diode on m1, and `vss`'s column with dummies. It was written at its
port, as the block had no diagram before (proposals/done/stick_blocks.md, step
5), and differs from the picture in four points that the test pinned: `iin`'s
pin, an m3 column on the gate strap's via, which holds gf180mcuD's gates' same
wiring within its limit, as no wire on the diode's contact and gate strap has
length; `vss`'s pin, the rail's metal where the picture's pinned strap lands;
with dummies, their gates fed on m2 from `vss`'s column, as a rail takes no gate
straps; and `same_metal([part("M1"), part("M2")], coverage = "equal")`, which
the picture's drawing met without stating it, by where it placed the collector:
without the statement the lowering packs the collector against the row, its pads
over M2's gates, up to 0.864 % of their area against the matching test's 1 %. At
the port it drew cells 8.7 to 9.0 % smaller on gf180mcuD, and about 3 % larger
since the lowering keeps the room of DMF.5's end pads, and within 0.6 % of the
picture's on sky130A, whose cells the statement makes 85 nm taller; its spec
after layout was unchanged to four figures, and its checks pass with the same
shortfalls but gf180mcuD's same wiring, which its pin on the column meets:
`vss`'s wiring is then the nearest the limit, 83 to 92 % of it. Every landing
has the end pad that DMF.5 asks for. The picture, with its layout module and
`picture_explain`, is gone. *Rejected:* `coverage = "none"` (the rows' own li
covers 12 to 14 % of both members' gates on sky130A); `iin`'s pin on the diode's
m1 strap, as the picture pinned it, which a strap's own pin
(`strap(..., pin = True)`) says: it puts gf180mcuD's gates' same wiring over its
limit of 10 % on all six variants, 10.8 to 17.8 % apart; keeping `vss`'s pin and
the dummies' gates as the picture drew them (a diagram can't say them); holding
the port to the picture's area (keeping a layout the same isn't a goal of a
port, proposals/done/stick_blocks.md, "What a port may move").

## Mirror bank

**The mirror bank measures an output step before it has a DAC budget.** Its own
type OutputStep (`blocks/mirror_bank/measurements/output_step.py`), of the
bench's `output_step`, ramps any output's voltage either way, its ammeter
driven, holding the other outputs at one voltage, the outputs' nominal voltage
in the spec, with an ideal reference current. Its result keeps the waveforms and
measures the peak `ibias` kick, signed fractional current errors at chosen times
and recovery within a band of each output's current before the step. Time starts
at the ramp's end; recovery uses the first sample after the last excursion, as
`analysis.settling_time` does, and is infinite if the current is still outside
the band when observation ends. A zero initial current has no fractional error
and is refused. The spec checks the documented 1 V ramp on `outd` in 1 ns,
either way, at tt, 27 C and the nominal supply on both PDKs, before and after
layout: the kick, each other output's current error after 20 ns, and recovery
within 1 % and 0.2 %, over 400 ns. Its fixed ceilings are what the layout of the
time took with about a quarter more, rounded outwards; the block's README gives
the baselines and a time-step refinement. They protect against regressions, as
the area limit does, and give a sweep a measured reward for shielding. A DAC
will supply its actual voltage steps, loads, source impedance and error budget
at sampling; the bench can be reused then. This brings the coupling proposal's
step 6 forward in part, independently of its declaration and shields.
*Rejected:* waiting for a DAC before retaining the spike's experiment (loses a
checked measure of what shielding buys); using the extracted coupling alone as
its reward (its effect depends on the circuit and time); measuring recovery to
the final current (a permanent disturbance would appear to recover); treating
the regression ceilings as DAC requirements (no sampling budget exists);
applying nominal ceilings at every PVT condition (their baselines characterise
only nominal operation).

**The mirror bank's dummies are the rows', with each pair of rows turned to face
each other.** Each of the six rows has a dummy finger at each end,
`row(..., dummies=1)`, all its terminals on `vss`, tied where it is, and the two
rows of each pair between tap rows face each other, sharing the channel between
them. A sweep through layout, DRC, LVS, the matching test and the spec after
layout compared these on both PDKs, on the rows engine's layout, before the
authored layout replaced it, with MD, a schematic dummy that the rows named at
their ends, and with two other turnings. All passed and fell short of the same
matching rules. The rows' dummies with the pairs facing drew MD's layout but for
the dummies' ties, and moved the ratios as MD's did, within 1 ppm. Turned by the
engine, the outer pairs' sources on the tap rails and the reference's pair
facing itself, the cell was 3.4 to 3.9 % smaller, but `outc` and `outd` moved
1.9 to 3.3 times as far after layout (up to +454 ppm on gf180mcuD and +569 ppm
on sky130A, against +165 and +305 ppm), from the sources' drops. With every
row's sources towards its tap row, the cell was 6.9 to 7.8 % smaller, but `outd`
moved 1.8 times as far on sky130A, and less on gf180mcuD only through the
extraction's tie of the tap rails' middles through the substrate, at 0.072 Ω
each: with those ties at 1 kΩ, the order of the substrate between two rails, it
moved up to +513 ppm, against +178 ppm with the pairs facing. The parameters
chose among these (`dummies`, `turning`) until the picture became the layout;
its diagram turns each pair to face each other (its rows' `sd`), and the
parameters no longer offer the others. *Rejected:* the rows turned by the engine
(3.4 to 3.9 % of the area for ratio errors two to three times as large, from the
sources' drops, in a bank whose ratios are its spec); every row's sources to its
tap row (6.9 to 7.8 % of the area, for ratios that hold on gf180mcuD only while
the substrate ties the tap rails as the extraction does, and move further on
sky130A); MD (a part and a parameter for the layout alone, which the same layout
doesn't need); keeping the choices as parameters (the picture draws one turning,
and a parameter that only refuses its other values gives a sweep nothing to
compare).

**The mirror bank's layout is its stick diagram.** `mirror_bank.stk`, which its
BUILD names (`layout = "mirror_bank.stk"`), declares the six rows between four
tap rows, no gap stated, and their routing, and states the array's symmetry top
to bottom (its frame's `mirror_y()`), so that the derived gaps keep the members'
centroids together (without it, 3.6 µm units on GF180MCU derived the middle pair
35 nm off the array's middle, failing common centroid): each row's gates,
sources and drains collected on `m2` and fed to six `m3` columns right of the
array, `ibias` between two `vss` shields, then `vss`, `outc` and `outd`; the
facing rows' sources joined on `m1`; `outa` and `outb` crossing between the
middle rows on `m4`, each of the crossing's `m3` columns held beside its own
contacts (`left_to_right` with `inner`). The lowering now stands them there
unstated too, and the two orders stay as hints that halve its solve's work, as
their `why` says (routing.md, "A statement that the lowering would meet unstated
may stay, ..."). It is the first block ported from its routing picture
(proposals/done/stick_blocks.md, step 4): it states what the picture stated,
held to it by `stick_pictures_test` before the port, and draws a cell 2.3 %
smaller on gf180mcuD and 5.4 % on sky130A (2127 against 2177 µm², 1472 against
1555; gf180mcuD's 2123 µm² at the port, before the lowering kept the room of
DMF.5's end pads), as the lowering packs the outer pairs' channels tighter, and
sky130A's middle one, where the diagram binds less than the picture's drawing
did, with the same shortfalls of the matching, symmetry and sign-off checks, and
passes DRC, LVS and the unchanged spec before and after layout on both PDKs; its
MR gives the tables. The picture, which had replaced an authored Python layout
(commit 815ed4e94), is gone with its layout module and `picture_explain`.
*Rejected:* keeping the picture until every block can port (two clients of the
lowering for one block, and no real block would draw from a diagram); holding
the port to the picture's area (keeping a layout the same isn't a goal of a
port, proposals/done/stick_blocks.md, "What a port may move", and the checks and
the spec decide).

**The mirror bank separates its output crossing from the bias feeds while
keeping a separate path for reference-drain current.** Equal access dimensions
and via counts alone do not balance `outa` and `outb` electrically. The
crossing's accesses are each other's images across the axis, the lower ones the
upper ones turned half a turn about their own column, and the middle rows' bias
and ground collectors are each other's images in y (the diagram's `mirror_x`,
`half_turn` and `mirror_y`). The crossing tracks span each other's spans
mirrored, through those columns, but no statement holds them at mirror heights:
on both tracks the outer column runs down to `r2` and the inner one up to `r3`,
which no half turn pairs. The collectors' rightward feeds are not half-turn
images. The output tracks run on `m4`, lifted from the four `m2` accesses on
`m3`, above those `m2` feeds and landing pads. With the updated Magic and PDKs
this leaves bias-coupling differences using 25 % and 61 % of the unchanged
limits on SKY130 and GF180MCU, drawn from the diagram (21 and 31 % from the
picture; README, "The shield"). The feeds keep reference current off the gate
connections: local diode ties improve coupling but fail SKY130's gate-wiring and
voltage-drop checks.

Each row has a ground collector of its own, the outer pairs' as well as the
middle pair's: a second ground feed in the middle pair alone passes the unit
outputs' parasitic comparisons but fails the bank-wide wiring-drop requirement.
The construction keeps the original electrical limits and parasitic tolerances,
without unrelated-metal exceptions. The ratioed bank's unequal diffusion, second
moments, gate-metal coverage and per-finger coupling remain explicit shortfalls;
unit-output balance does not establish matching of differently weighted outputs.
*Rejected:* excluding bias/ground capacitances from schematic intent; increasing
comparison tolerances; treating selected electrical tests as full qualification;
adding a wiring-drop exception for a middle-only ground feed's imbalance or the
local diode ties; changing the generic lowerer's objective to balance this
block; a `half_turn` of the crossing tracks about the block's centre, with the
nets swapped or not, with or without a map of the columns (none pairs a point,
as the tracks' columns leave them the same way, and the cells are the same
without it).

**The bank's diagram is written for four reference fingers, one a place, and
refuses others before placement.** The rows split a device's fingers evenly
between its places, and the diagram's crossing joins one contact of each net a
place: with four reference fingers each output has one source/drain contact in
each middle row. A unit's fingers times its multiplier times the reference's
units other than 4 fail the diagram's `require` in its front end, before any row
is declared, which the block's layout test and Ledare's size variants of the
bank record (`//framework_tests/private:mirror_bank_size_variants_golden`),
where twice the length draws. Widths and lengths draw; the qualification sweep
checks five sizes through the whole spec on demand, and only the parameter
files' size is checked by `bazel test //...`. *Rejected:* choosing an arbitrary
contact of a resized output; claiming every parameter value is qualified because
the nominal layout passes.

**The bank keeps its shield, as the block that exercises a layout's `shield`.**
Its layout states `shield(net("ibias"), by = net("vss"))`, which buys the bank
little. Against neither, measured through the sweep after layout on the routing
picture that the bank drew then without the shield's columns, it takes 0.04 and
0.03 fF from the outputs' coupling to `ibias` on gf180mcuD and sky130A (0.7 and
0.3 %), up to 0.02 mV from the step's kick and 0.2 ns from its recovery, for 1.6
and 1.9 % more area: `outd`'s column already stands beyond the neighbours
between which the extraction finds sidewall coupling. The bank keeps it because
the blocks are examples and tests of the API as well as designs, and it is the
block whose layout states a shield, now its stick diagram's: the front end's and
`finish`'s checks of one, and a swap of its columns that breaks it
(framework_tests/private/mirror_bank_stick_test.py), run on a real layout
through DRC, LVS and the spec. A spacing, `spacing("ibias", "outd", times=k)`,
took nothing on sky130A up to 16 times; on gf180mcuD, at 12 times, it took a
little more than the shield (5.44 against 5.47 fF, 50.5 against 50.9 ns), in a
cell 1.1 % larger and with larger gradient sensitivities after layout. Neither
changes `equal_metal_coverage`, as the columns stand beside the rows (the
README's "The shield"). *Rejected:* neither (the gains above are small, but no
block would then exercise a layout's shield); a spacing instead (nothing on
sky130A, as little as the shield on gf180mcuD in a larger cell, and the
StrongARM's picture already exercises `spacing`).

**The bank holds each output's ratio's drift over temperature of each part, a
test of the matching test's tt conditions alone, whose calls the pool simulates
once (proposals/done/spec_reductions.md, step 6).** Its `drift` test measures
the matching test's instance, 100 Monte Carlo samples at tt and -40, 27 and 125
C, derives each output's ratio's spread over the temperatures of each sample,
one a key of `normalized_ratios`, as a derived value keeps no collection, and
holds `each` of a dict of their 3-sigma spreads, as the fully differential OTA
holds its outputs', one group, a measurement a key. Its calls are the matching
test's at tt again: with it, the four pools' session requests are byte for byte
the ones without it, so no solver action runs again and the reports gain its
measurements alone. `max_ratio_drift_3sigma` is a regression ceiling, as no use
gives the bank a drift budget, whose value and reason its requirement files
state; like the matching test's, it bounds the population's spread, not each
part, and its 95 % bound is nominal, as the chi-square bound assumes normal
samples and a part's range over temperature need not be. *Rejected:* the
matching test's own conditions (its ff and fs at -40 C would make groups of one
point, unlike tt's three, which a reduction over conditions refuses); more
temperatures or corners (new calls, which the step adds none of); a share of the
6 % budget (that budget's 3.5 % is the population's spread at each condition,
and how far the parts' errors move between temperatures is no share of it that
any use states).

## Miller OTA

**The SKY130 Miller OTA is sized against independent passive model corners.**
When this sizing was done, the spec's tests named no passive corner, so they
measured with typical resistors and capacitors (specs.md, "A test names the
passive corners at which it measures, ..."); the spec's AC and slewing tests now
name all five passive corners directly (next entry). Re-sizing for the stage's 1
pF load exposed phase margins below 40° in the original design at the model
library's independent resistor/capacitor extremes. A block-local sweep tool put
each of the descriptor's passive corners in place of the typical one at every
MOSFET corner, so that the spec's tests ran at it, saved its exact PDK
descriptor and also checked endpoint phase margins. The selected geometry uses
three longer parallel RZ strips: their smaller relative head contribution
reduces global resistance spread at the desired total resistance; parallel
strips do not average correlated process errors. Its compensation geometry and
`compensation_gap` are decided below. The ordinary spec, PDK descriptor and
matching waivers stay unchanged. The known SKY130 MIM overlap artifact also
needs a conservative AC check: the explicit MIM model is retained while all
extracted capacitance between its plates' nets is removed. Three 3.9 µm strips
passed the ordinary extraction, but then had only 59.70° at the high output
endpoint; 4.3 µm strips retain margin in this check. The block-local tool
verifies and saves its source GDS/LVS/netlist, gives the perturbed circuit a
different name and removes its extraction-origin marker; its reports
deliberately make no LVS claim. *Rejected:* accepting the new input/output
coupling mismatch under an existing group waiver (it is a different comparison);
accepting only the uncorrected extraction despite its known overlap artifact;
tuning only nominal RZ (still below 50° at a passive corner); reducing
second-stage current alone (loses stability or high-capacitance bandwidth);
treating arbitrary geometry percentages as process bounds; adding general
passive-corner infrastructure before a second block needs it (step 8 of
proposals/done/electromigration.md added it for the electromigration test, and
the spec's tests now name the passive corners directly, next entry).

**The Miller OTA's AC and slewing tests name all five passive corners, and
gf180mcuD widens CC to 7.2 × 47 µm to clear 60° phase margin across them
(decided by the user, 2026-12-02).** `frequency_response`, `output_swing` and
`slewing` in `miller_ota.spec` sweep `pvt * passive_corners()` (`tt`, `ll`,
`lh`, `hl`, `hh` across all 45 MOSFET-corner, temperature and supply conditions,
225 conditions each, 2,613 measurements per report), on both `sky130A` and
`gf180mcuD`, because RZ and CC directly move phase margin (worst at `ll`),
unity-gain frequency (worst at `lh`), slew rate (worst at `lh`/`hh`) and
settling time (worst at `hh`/`lh`). `operating_point`, `offset` and `area` stay
at typical passives: RZ and CC sit in series between `y` and `out`, so they
carry no DC current (`max |ΔI_VDD| ≤ 5.1e-13 A` and `max |ΔV_os| ≤ 6.3e-10 V`
across all five passive corners on both PDKs), and keeping `operating_point` at
typical passives keeps the 15 typical-passive AC/OP sessions shared. Each spec
pool grows from 67 to 307 sessions (75 merged AC/OP, 225 transients, 7 Monte
Carlo batches; 4.58×, about 33 CPU-minutes across the four spec pools), which
replaces the SKY130-only descriptor-patching tool `sky130_passive_sweep` before
step 3 of proposals/done/bazel_sweeps.md deletes the in-process sweep;
`sky130_overlap_sensitivity` drops its per-corner loop and runs the spec's AC
tests once across all five passive corners. Naming the passive corners on the
shared spec exposed a post-layout phase-margin shortfall on `gf180mcuD` at the
previous `6.805 × 47 µm` CC (`662.1 fF`, `rz_length = 1.5 µm`): `output_swing`'s
`phase_margin_at_output_high` fell to 59.94° (59.9356°) against 60° at `sf`,
`ll`, 125 °C and 2.97 V (schematic 60.20°; midpoint 60.22° and low endpoint
60.36° after layout). Widening `gf180mcuD`'s `cc_width` to 7.2 µm (`7.2 × 47`
µm, 699.2 fF, +5.6 % CC, keeping `cc_length = 47 µm`, `rz_length = 1.5 µm` and
the stick diagram unchanged) clears 60° monotonically at every passive corner
with about 2° to spare after layout (61.96° high, 62.25° midpoint, 62.38° low at
`sf`, `ll`, 125 °C, 2.97 V; 67.11° at the opposite `ff`, `hl`, −40 °C, 3.63 V
corner), preserves CC's 2.3 µm `m4` clearance below the cell's top edge, costs
22 µm² (+0.69 %, 3219 µm² against 3197 µm², 57.64 × 55.85 µm), and keeps
`slew_rate_rising` at 94.86 V/µs (against 90.75 V/µs), `unity_gain_frequency` at
75.19 MHz (against 66.19 MHz) and `settling_time_rising` at 43.78 ns (against 50
ns), with DRC, LVS, matching, symmetry, electromigration and voltages all clean.
`sky130A`'s sizing stays unchanged and passes all 2,613 measurements before and
after layout (63.92° high-output phase margin, 70.86 MHz bandwidth, 41.18 ns
rising settling after layout). *Rejected:* leaving the passive corners unnamed
in the spec (keeps the SKY130-only descriptor-patching tool, leaves `gf180mcuD`
unchecked at passive corners, and blocks deleting the in-process sweep);
`slewing` at the high-capacitance corners only (`tt`, `lh`, `hh` at 3.24×
sessions, or `tt`, `ll`, `lh`, `hh` at 3.91×, or `tt` alone at 1.90×: all
observed worst `slewing` figures fell at `hh` and `lh`, but the user accepted
4.58× so `slewing` checks every passive corner alike and guards against low-PM
ringing at `ll` or `hl` after future edits); lengthening `gf180mcuD`'s
`rz_length` instead of widening CC (`1.7 µm` fails at the opposite corner `ff`,
`hl`, −40 °C and 3.63 V at 59.2° schematic low-output because over-cancelling
the zero pushes unity gain into the nondominant poles; `1.6 µm` clears both
corners at zero area cost, 61.04° at `sf`, `ll` and 62.15° at `ff`, `hl` after
layout, but sits on a ridge narrower than 0.1 µm); widening `gf180mcuD`'s
`cc_width` to 7.0 µm (680.4 fF, 3208 µm², only 0.91° margin at 60.91°
high-output after layout) or 7.4 µm (718.0 fF, 3230 µm², 62.90°, spending more
area, bandwidth and rising settling margin than needed).

**The Miller OTA's layout is its stick diagram, a construction per PDK by frames
per variant: frames side by side on gf180mcuD, a stack and its compensation on
sky130A.** Its diagram, `miller_ota.stk`, holds both PDKs' constructions, which
its pictures drew one each: gf180mcuD's `core` and sky130A's are alternatives of
one label, each under its `when`, the second stage's frame is gf180mcuD's alone,
and the compensation is shared (routing.md, "A frame takes `when`, as an entry
does, ..."). Beside its pictures, it writes three things otherwise. On sky130A
the strap that levels the core's ground rail with RZ's tap's is `m2`, where the
picture's run from `vss`'s column to RZ's tap was `m4`: a strap that lists a
rail of each frame lands on the ground rail's end by a stack of its own, and an
`m1` to `m4` stack there left `out`'s `m3` column no room within the rail.
`vdd`'s columns stand beyond the tail's ends, as the rows place the tail
narrower than the pair, and are unordered against it. And on sky130A it states
`same_metal([part("M3"), part("M4")], coverage = "equal")`, which the picture's
drawing held without a statement: without it the lowering stood `x`'s track over
M3's gates' ends, the same metal 85 % of its tolerance apart. And in both cores
it states each outer track of the inputs' crossing its own mirror image
(`mirror_x` within `[t3, t3]` and `[t0, t0]`, the step columns left out), which
the picture's drawing held: without them the inputs' couplings to `out` on
sky130A were 94 % of the tolerance apart, and to `vss` on gf180mcuD 90 %, where
with them they were 11.6 % and are 13.7 % (sky130A's two figures as its
compensation stood 5 µm from the core, and 55.9 % since it stands at the gap
that the routing needs, decided below; 38.9 % on gf180mcuD at the port, before
the lowering kept the room of DMF.5's end pads; the picture's 12.5 % and 59 %);
orders of the step columns and the free ends against `ibias`'s column moved both
past their tolerance, and a `mirror_x` over all four tracks contradicts the
geometry (the README's "The stick diagram"). The columns that only pass a row,
or stand on its gates, are `unordered` against it, `vdd`'s, the inputs' and
sky130A's `out`'s, but never against the mirror or the driver, nor `out`'s
against the input row, which `keep_clear` keeps to their own nets: the side of a
band's end that `columns` would state follows from the rows' widths, which the
sizes change, and written so the diagram drew 3 of the 24 size variants,
gf180mcuD's driver's, where its pictures drew 11
(proposals/done/stick_column_places.md, step 2). Freed, it drew 11, the pair's
and the bias devices' at twice their fingers or length too, gf180mcuD's cell the
same and sky130A's but `y_lane`, 45 nm away at equal levels; with the quads
(below) it draws 13, the mirror's at twice its fingers or length on both PDKs
now, and sky130A's pair at twice its fingers or length no longer. It still draws
fewer than its pictures in kind (accepted by the user, 2026-11-20): a load or
driver wider than the rails that `vdd`'s columns join reverses their side of
those rails' ends, which a column's `unordered` doesn't free. The constructions
are proposals/done/composition.md's section 3 pictures (decisions 1 and 5): on
gf180mcuD the core, the second stage in a well of its own and the compensation,
aligned at their bottom rails (below); on sky130A one stack, the second stage
split across its axis, and the compensation beside it, aligned at the ground
rail and the resistor's tap's (`align=("ground", "rz")`), so that one `vss` run
lands on both. The core's declarations hold its frame (`frame="core"`), and the
pair and the mirror are kept clear. Where the paper drew otherwise: M8 and M3
are diode-connected in their rows (`ibias.sd+g`, `x.sd+g`), so that no column
but `y`'s, held on the axis, crossed the mirror (since the quads none does:
columns beside the mirror's rows carry `x` and `y`, and `y`'s column in the
pair's channel stands off the axis, within the pair's `y` contacts, over the
lower row's contacts, which the pair's same metal holds alike with `x`'s, and
stops at a link track above the mirror); and sky130A's `y` lane passes the
capacitor's lines as well as the resistor's, which orders it left of the
capacitor at any resistor length. `stage_gap` keeps the wells as far apart as
the rows engine's frames did; sky130A's compensation shape and closed
`compensation_gap` are decided below. The README's "Layout" gives the figures.
*Rejected:* one construction for both PDKs (it redraws a qualified layout:
routing.md's entry above); the paper's access to M8's drain on the axis (`draw`
can't order its escape against the gates' access); `x`'s column across the
mirror (over one of M3's gates on sky130A, which same metal refuses); `y`'s
column off the axis in the single row's layout (nothing held it over a contact);
`y`'s lane beside the resistor alone (unproven against the capacitor at short
resistors); the ground rail drawn taller to meet the resistor's (`rail_widths`,
a number for one PDK's implant); a step between the two rails' lines or a `vss`
track below them (a column shorter than a spacing, or a track's height);
`stage_gap` at the rows engine's value between envelopes (the wells nearer);
`compensation_extra_gap` kept as an addition (the lowering derives the room).

**On sky130A the Miller OTA lays RZ across (`turned = {part("RZ"): 90}`) and
closes `compensation_gap` to 0, and on both PDKs it draws CC tall and narrow, at
its square's capacitance (decided by the user, 2026-11-26 and 2026-12-01).**
Laying RZ's three strips across lowers the resistor band under CC, letting CC
take the freed height at the same capacitance and narrowing the compensation
frame; closing `compensation_gap` to 0 lets routing set the gap, where the
inputs' couplings to `out` pass the symmetry test. CC's sides follow the cores'
height: since the input pair and the mirror are quads (below), which made both
cores taller, CC on sky130A is two units of 16.4 × 11.51 µm in parallel
(`cc_multiplier`, 14.615 × 26 µm in one unit before), 773.4 fF by SkyWater's
model as the 19.5 µm square was, and 6.805 × 47 µm on gf180mcuD (the 18 µm
square before), 662.1 fF by GF's model against the square's 661.9; each matched
on the 5 nm grid by the model's area and perimeter terms, and each the user's
suggestion (2026-12-01). A unit of SkyWater's MIM is at most 30 µm a side (33 µm
broke it), so sky130A's two units stand one above the other on one bottom plate,
turned a quarter (`turned = {part("CC"): 270}`), its bottom plate's strip along
their top, which an `m4` strap from `out`'s column joins, above the source row's
`out` track (`top_to_bottom`); `y`'s lane down to RZ beside CC is `m2`, as CC's
top plate's `m4` faces it there, which nothing orders against a passive's plate.
CC's `m4` stands 1.11 µm below the cell's top edge on sky130A (1.09 µm before
the quads) and 2.3 µm on gf180mcuD, which keeps an `m4` lane there for a
parent's trunk across the top pins. gf180mcuD's CC was 11.2 µm narrower than the
square (then widened on 2026-12-02 to 7.2 × 47 µm, 699.2 fF, 3219 µm², for
passive-corner phase margin, above); its cell, drawn with the square beside the
quads' core, was 3474 µm², 0.7 % under the area limit, against 3197 µm² on
2026-12-01. gf180mcuD keeps `turned = {part("RZ"): 180}`. The README's "Layout"
and "Results" record the area, spacing sweep, passive-corner sweep and overlap
check of the 14.615 × 26 µm CC, and "The common-centroid quads" the figures
since. *Rejected:* keeping the 19.5 µm square CC over an upright (180°) RZ
(wider compensation frame, larger cell); keeping the 5 µm `compensation_gap`
(costs width when the closed gap passes symmetry on today's layout); CC as tall
as the core, on sky130A past the MIM's most length, and on gf180mcuD within a µm
of the top edge (too little `m4` clearance below it for a parent's trunk);
sky130A's CC in one unit as long as the MIM allows, 12.655 × 30 µm (the core's
height unused above it, the cell 1.1 µm wider); its two units with 16.5 µm sides
(0.91 µm of `m4` clearance below the top edge); gf180mcuD's square kept beside
the taller core (3474 µm², 0.7 % below the area limit).

**On gf180mcuD the Miller OTA's supplies and output are 0.9 µm wide, and the
rails that carry their current as tall, as electromigration asks of a landing's
cuts.** Its parameters state the width of `vdd`'s and `vss`'s wires from `m2` up
and of `out`'s on `m2` and `m3` (`wire_width`, `min_width(...)` in its stick
diagram, `layers = ["m2", "m3"]` for `out`'s), and the tap rows' rails' height
(`rail_width`, each rail's `width`), 0.9 µm on gf180mcuD and unset on sky130A,
whose least widths pass, but for a rail that carries no current, the second
stage's middle well tap's since 8b-1, at its least (`well_mid`, which its
diagram writes without a width; "The Miller OTA's gf180mcuD second stage has a
third well tap, ...") (decided on commit b542cbaf7, step 7 of
proposals/done/electromigration.md). A parent may join a supply at one strap,
which then carries up to 0.521 mA, and where it lands on a rail 0.43 mA, more
than two cuts of `via1` or `via2` carry at 0.18 mA a cut: 0.9 µm is the least in
which the lowering draws a landing between two such wires, or on a rail as tall,
as 2 x 2 cuts, and its strap then carries 0.58 mA per µm, 0.86 of the limit.
`out`'s strap and its drains' tracks carry the second stage's 0.377 mA, whose
landings need 2 x 2 cuts too, but its run onto CC's bottom plate is `m5`, within
the plate's 0.44 µm window, which carries no DC current: so its width names its
layers (`layers=`, commit c6f0367c9). `vdd`'s run, now its step, between the
frames' top rails lands on the core's rail beyond its bracket, where the two
landings' wide pads within it didn't fit beside `inp`'s column. The cell was
15.1 % larger, 2226 µm² against 3500 µm²; the README's "Electromigration" gives
the figures. `out`'s lane to CC (its feed from M6's drains' track and its column
K) is `m4`, which the width leaves at its least, as it carries only what charges
CC, 0.06 of its limit while the stage slews, and its via up to CC's terminal on
`m5` stands on K: at 0.9 µm on `m2` and `m3` the cell was 1.415 µm wider, 2021
rather than 1977 µm² (commit b69545f62; the README's "`out`'s lane on m4").
*Rejected:* the hop from K on `m4` to a via of its own (1993 µm²: a completed
order keeps its via from K); the whole lane on `m5` (1977 µm² too, with a `via4`
more at the track); a width per column or row, which would leave the lane at its
least on `m2` and `m3` (1995 µm²), and M7's drain tracks too, a further 11 µm²
less, only with arrays over a wide column's overlap with a narrower track
(routing.md, "A width is a statement on nets, ..."); 0.88 µm or less (each
landing one cut, 2.38 of the limit); 0.9 µm wires on 0.38 µm rails (a landing 1
x 2 cuts, about 0.21 mA a cut); a width of `out`'s whole net (the lowering
refuses its `m5` in the plate's window); `out` at its least width, its current
split over several columns (the tracks' labels leave no room for them, and each
one-cut landing's share would be the solve's); taller rails only where the
current is most (the core's well rail, which carries least, drawn at its least
leaves the cell as tall, and the frames' top rails, which one run joined while
the frames aligned at their tops, had to stand as tall alike); one parameter per
net (each of the three needs 0.9 µm for its arrays).

**On gf180mcuD the Miller OTA's frames align at their bottom rails, and `vdd`
steps between their top rails.** The diagram's straps that join a rail of each
frame (`strap(net("vss"), ground, vss_right, ground2, layer = "m2")` and
`strap(net("vss"), ground2, ground3, layer = "m2")`), as its pictures' layout's
`align=("ground", "ground2", "rz")` did, stand the core's ground rail, the
second stage's and RZ's tap's level, which one `vss` run along their line joins,
and each frame as tall as its own routing needs: the second stage, the tallest,
sets the cell's height, its top rail 2.4 µm above the core's, and `vdd` steps
between them on a lane of its own (G, `m3`), from a landing beyond the core's
top bracket to the second stage's top rail taken on to it. Aligned so, the cell
was 2021 µm² (1977 µm² since `out`'s lane to CC is `m4`, commit b69545f62), 9.2
% less than aligned at their tops (2226 µm²), at the same widths, without an
electromigration shortfall, with the matching and symmetry checks as before and
every requirement met (decided on commit 18d176680; the README's "The bottom
rails on one line" gives the figures). *Rejected:* aligned at their tops with
the bottom rails on one line too (2149 µm²: the core's gaps widen to stand it as
tall as the second stage, to meet the second stage's ground rail and its bias's
gates); `vss`'s step from the second stage's ground rail to the core's, as
commit b542cbaf7 drew it (2226 µm²); the step G right of `vss`'s strap W, which
would leave W, and S as its image, 0.33 µm further in, or on `m2` under W
(either way nothing orders G's landing on the core's rail against the second
stage's straps to its top rail, which the proof lacks apart); G on `m4` (2019
µm², a third level of cuts for 1.6 µm²); `vdd`'s run on the second stage's top
rail's line from V, the core's strap (the run crosses the core's columns there,
below the inputs' crossing, which goes above it: 2160 µm²); `y` into RZ by its
lane J (RZ's terminal, level with the bottom rails' line, stands within 0.2 µm
of where `vss`'s run below holds `y`'s, and a step between two lines' runs needs
0.56 µm); the core's gap below its tail stated `at_least(825)`, which keeps the
size variant with M8's fingers doubled drawing (the cell 2047 µm², 26 more; 800
fails): a number that holds one size's proof, where the general fix is
framework_feedback.md's ("`draw` can't order an access's escape"). So that
variant no longer draws on gf180mcuD, as on sky130A: aligned at the tops, the
routing held the core's gap below its tail 1.11 µm wide, which kept the access
to M8's gates apart from its diode's bus.

**The Miller OTA's sky130A core has a well tap between the tail and the pair,
which holds every diffusion within sky130A's 6 µm of a tap, and since the quads
gf180mcuD's core has one too, for LU.7's tap contacts and LU.8's butted tail.**
sky130A holds blocks to 6 µm (proposals/done/signoff.md, decision 4), which the
tail's row, M5 with M8, the middle of the sky130A core's three PMOS rows between
its top tap row and the well tap below the pair, didn't meet: 8.18 µm. A well
tap between the tail and the pair (`well_tail`), its rail landing on `vdd`'s
straps D and V, holds it at 4.85 µm and the pair at 2.91; the worst is then the
driver's 5.21 µm, as before, between the substrate tap and the ground tap. It
stands between the tail's gates' access, on `ibias`, and the pair's, on the
inputs, which cross it on their columns, and shields them: each input couples
0.99 fF to `ibias` rather than 1.38. The cell is 0.57 µm taller, 1263 µm² rather
than 1240 (1.9 %). gf180mcuD, whose tap rows meet its 20 µm, had none until the
quads (below): its core has one since (2026-12-01), for three things that the
quads brought, not its tap distance: the pair's well held 2.58 % of tap contacts
against GF180MCU's LU.7's 3 % without it (5.35 % with it); it lets the tail's
row be butted, whose neighbour had been the pair's PMOS row, which LU.8's butted
taps then found unbutted; and it keeps `ibias`'s gate access apart from the
inputs'. The README's "The well tap between the tail and the pair" and "The
common-centroid quads" give the figures. *Rejected:* a tap row above the tail
instead, between it and M7's row (it would hold the tail too, but leave the pair
at 4.97 µm and its gates' access beside the tail's); another tap row for margin
(the worst, the driver's, is where it was); on gf180mcuD, two rows of contacts
in the top tap alone (`contact_rows`, which holds LU.7 but not LU.8).

**The Miller OTA's gf180mcuD second stage has a third well tap, between M7's
rows, its rail at its least, for GF180MCU's LU.7 (decided by the user,
2026-10-30).** LU.7 asks that a region's tap contacts be more than 3 % of the
area of the channels in it, a guideline that the sign-off check holds in each
n-well (signoff.md, "The tap contacts are held per region, ..."). M7's well held
its 144 µm² of channel with the taps above and below its two rows, 80 contacts,
2.69 %, 0.90 of the figure, the only region of any block that fell short
(proposals/done/signoff.md, step 8b's probe). A well tap between the rows
(`well_mid`), its rail landing on `vdd`'s strap Q, gives it 120 contacts, 4.03
%, 1.34 of it; the worst region is then the core's well, 3.26 %, as before, and
M7's furthest point is nearer its taps (the tap distance's worst is M5's 9.19
µm, 0.46 of 20, where M7's was 9.48). Its rail carries no current, as M7's
sources strap to the taps above and below, so `rail_width` leaves it at its
least (`well_mid`, written without a width): the cell is 1.07 µm taller, 2046
µm² rather than 1977 (3.5 %), where at the stated 0.9 µm it was 2079 µm². Every
expectation of the spec still passes after layout, each figure within 0.2 % of
what it was. sky130A needs none, as SKY130 answers LU.7 unchecked (its latch-up
rules beyond the tap distance are under NDA), and its construction is its own
("Where one construction draws a block on both PDKs, its tap rows go on both,
..."). The README's "The third well tap of gf180mcuD's second stage" gives the
figures. *Rejected:* listing the shortfall, a guideline's trade-off (the user
chose the tap, at 3.5 % of the cell); two rows of contacts in the taps above and
below (a tap that the rows didn't draw until G17's `contact_rows`, rows.md, "A
tap row draws as many rows of contacts as it states, ..."); the middle rail as
tall as the others (0.52 µm taller for a rail that carries nothing).

**The Miller OTA's input pair is 0.56 µm long on gf180mcuD, twice the least, as
GF180MCU's MP.9 asks of a matched group from moderate up, its width kept
(decided by the user, 2026-10-30).** The matching test holds MP.9 as its
`non_minimum_size` (signoff.md, "A matched group from moderate up asks for
non-minimum sizes, ..."), which the pair, 0.5 µm long, 1.79 times GF180MCU's
0.28 µm, fell short of; the mirror, 1 µm, meets it, and the bias mirror is
minimal, which doesn't ask for it. At 0.56 µm every expectation of the spec
passes after layout: the unity-gain frequency at least 89.5 MHz rather than
94.3, the phase margin 67.1° rather than 66.6°; the cell is 2073 µm² rather than
2046 (1.3 %). The README's "The input pair at twice the least on gf180mcuD"
gives the figures. *Rejected:* listing the shortfall (the user lengthened the
blocks whose schematic met its spec at 0.56 µm); the pair's W scaled with its L,
its W/L kept (the probe's sweep scaled the bias mirror's too, which needn't
lengthen: 2233 µm², for a unity-gain frequency before layout of 95.3 MHz rather
than 91.3).

**The Miller OTA's bias mirror asks for the same well of M8 and M5 alone: M7 is
held with them to minimal without the same well, unit devices, gate direction
and distance, but not one n-well (decided by the user, 2026-11-05).** That is
the level that M7's role asks for, as "Blocks declare their groups at the levels
their targets ask for, ..." requires: M7's ratio against M5's moves the offset
without mismatch only through the first stage's gain, so M7 needs M8's units,
drawn one way and near them, not M8's well. The layout's two wells on gf180mcuD,
M7 in the second stage's own well, which `stage_gap` keeps from the core's so
that the input pair's well-edge sums match ("The Miller OTA's layout is its
stick diagram, ..."), were the occasion for asking, not the reason: the user
asked whether the intent was wrong rather than the layout. The same well is one
connected n-well (signoff.md, "Every matched group asks for the same well,
..."). The intents are the circuit's, so sky130A, whose M7 stands in the core's
well, asks the same. *Rejected:* the three at minimal, with the layout's wells
joined by a band of n-well across the gap, made taller, or the gap closed, or
M7's rows moved into the core's well (the README's Layout gives what each
measured); listing the shortfall at minimal (the level would ask for what M7's
role doesn't need).

**Every row of the Miller OTA has a dummy at each end, on gf180mcuD but the
driver's (gf180mcuD's decided by the user, 2026-11-08).** Since each extracted
finger has its diffusion's stress, which SKY130's models read
(proposals/done/diffusion_stress.md), the pair's and the mirror's end fingers,
0.27 µm from their diffusion's end, moved its mean offset's bound after layout
on sky130A to 1.12 mV, 3.9 % over its limit, and its gain at a low output to
53.60 dB, 1.1 % under, at sf, 125 °C and 0.9 of the supply. A dummy at each
row's end, drawn, brings them to 4.4 % and 1.0 % inside, in 1455 µm² from 1376,
5.7 % more, within 3500 µm²; two, to 7.0 % and 1.5 %, in 1518 µm². On gf180mcuD,
Ledare's estimate of its stress (pdks_and_tools.md, "gf180mcuD's diffusion's
stress is Ledare's rough estimate, ...") moved its supply current after layout
to 564 µA at ff, −40 °C and 1.1 of the supply, 0.8 % over its 560 µA budget;
with a dummy at each end of every row but the driver's, drawn, it is 531 µA, 5.2
% inside, every test passing after layout, in 2371 µm² from 2207, 7.4 % more.
The pair's rows end on `tail`, so their dummies' gates go to `vdd`: straps to
the well tap beside each row's gates, the upper row's above it and the lower's
below it (its diagram's `gate(quad1)` and `gate(quad2)` on the `vdd` rails; a
single row's, `gate(input)` on sky130A and a track of accesses on gf180mcuD,
`t_vdd_input`, before the quads, below); the other rows end on their bulk. Both
groups then meet the dummies rule on both PDKs. *Rejected:* two dummies (one
passes, in less area; on gf180mcuD the pair's dummies' gates don't fit the
picture's accesses); none (the specs fall short); the driver's dummies on
gf180mcuD (tied to `vss` on `m1` round its row's ends, the lowering can't prove
them apart from `y`'s `m1` run into RZ, and every test passes without them).

**The Miller OTA's input pair and mirror are quads, two rows each, at the
precise level that they declare, met on both PDKs (2026-12-01).** The pair is
`M1 M2 | M1 M2` over `M2 M1 | M2 M1`, two fingers a place: four places a member,
a common centroid with equal second moments. Its upper row turns its sources and
drains down and its lower row up, to one channel of five tracks between them,
`x1`, `y1`, `tail`, `x2`, `y2`, each row's drains on its own side of `tail`,
which a `mirror_y` over the two rows, `x` paired with `y`, holds alike; so each
drain runs beside `tail` once near and once far, and M1's drain and M2's couple
to it alike (0.4187 and 0.4186 fF per finger on sky130A, 0.4956 and 0.4951 on
gf180mcuD, against a tolerance of about 0.015), where the single row's channel,
`x` between `y` and `tail`, had `x` 20 % above `y`. `x`'s and `y`'s columns land
in the channel's middle, leave it down through the lower row over its contacts
to a link track below the pair, and columns beside the mirror carry them on. The
pair states `same_metal([part("M1"), part("M2")], coverage = "equal")`, without
which, every via at two cuts, the lowering stood `x`'s column over M1's gates in
the lower row on sky130A. The mirror is `M3 | M4` over `M4 | M3`, two fingers a
place sharing their drain, with a `vss` tap row between its rows (`mid`), for
sky130A's 6 µm, and on gf180mcuD because its butted rows can't stand beside each
other. With them the exceptions file lists no rule's shortfall on either PDK:
the common centroids, the pair's same coupling and the single cuts that it
listed are gone (the diagram states no `single_cuts`, at 2.6 µm more of
gf180mcuD's height), and so are gf180mcuD's butted taps, its tail's row and M7's
now butted. It costs area: 3197 µm² on gf180mcuD (2346 before) and 1211 on
sky130A (1051), within the 3500 µm² that the spec allows, every test passing
after layout. On gf180mcuD `ibias`'s run to the second stage, beside the inputs'
gate accesses over the core's right half, has a mirror image over the left half,
a free end that the core's `mirror_x` places, without which `inn` coupled 0.37
fF to `ibias` against `inp`'s 0.32; and `tail`'s columns stand outside the
inputs', which screens them alike from the columns beyond. The input pair's
sources stand 3.38 µm from their taps on gf180mcuD, 1.98 of the guideline's
figure (5.1 before), which the exceptions file still declines: the inputs' two
gate accesses stand between each row and its tap row. *Rejected:* ABBA BAAB in
one row (the pair's eight fingers a finger a place break its diffusion at the
axis, and the mirror's four are too few for eight places); the mirror's
`M3 M4 | M3 M4` over `M4 M3 | M4 M3` (a finger a place: every finger ends a
diffusion, which the end dummies refuse); three tracks between the pair's rows
(a `y` contact of the upper row stands over an `x` contact of the lower, and
their escapes cross); `x` and `y` carried out of the channel sideways, to
columns beside the pair (`x2` and `y1`, images under the `mirror_y`, then run
opposite ways, and `x` coupled 0.03 fF a finger more); `x`'s and `y`'s columns
on across the mirror's rows (`y` over M3's gates, which no unrelated conductors
refuses, and the mirror's same metal); no metal over the pair's gates
(`coverage = "none"`: sky130A's rows draw `li` over them); the pair's bodies on
`tail` (the next entry).

**On sky130A the Miller OTA holds its core PMOS's |V_GB| to 2.45 V, the measured
worst rounded up, in place of Ledare's estimate, V_GS's 1.95 V (the user asked
whether the rule or the block was wrong, 2026-12-01).** The switched-capacitor
stage's step holds `inn` below `vss` for up to 13.6 ns of each 100 ns period
while it slews, the stage's own, not the bench's: the plate's step divides onto
`inn` before the amplifier can answer. That puts M1's gate up to 2.411 V from
its n-well, 1.24 of Ledare's rough estimate, SKY130's V_GS figure held to the
body. Throughout, M1 conducts most of the tail current (at its least share M2
drew 17.4 of M5's 111.3 µA) and its |V_GS| stays at most 1.508 V, within the
1.95 V that the check holds apart, and SkyWater's ranges for pfet_01v8 give V_GB
no figure of their own: the estimate borrows GF180MCU's and IHP's limits for a
device's life, which hold a gate to its body whatever its channel, into a line
of model validity, so here the rule is too strict for the block rather than the
block wrong. The block gives the estimate a figure of its own for its core PMOS
alone (an `estimate_override` of its exceptions file), which a larger excursion
fails, and every other figure stays as it was, SkyWater's or, for the core
NMOS's V_GB, Ledare's estimate; the simulations give terminal voltages and
currents, not the oxide's field, and no lifetime was computed, which its reason
says. The check holds to the figure only the largest, over every sample, of each
of the five core PMOS's |V_GB| less that sample's tolerance, at DC and in
transients: the 13.6 ns, the longest that M1's V_GB stands past the 1.95 V
estimate in a period (at ss with passives lh, not the peak's corner), is
evidence for the judgment, and nothing enforces it, as an override gives an
estimate one figure per device class and polarity and no duration. *Rejected:*
the estimate overridden to 3.9 V, the V_GB that SkyWater's V_GS and V_BS ranges
allow together (the descriptor holds both already, so the figure could never
fail: a check in name only, which the PR's first review found); a figure of the
block's own for its core devices' transients (`transient_figure` in its
exceptions file, 1.25 of the DC figures for 15 % of a period: it held M1's V_GB
to its peak and its time, but relaxed every quantity of every core device in
transients with it, V_DS among them, which its second review found); the pair's
bodies on `tail`, as the folded cascode's, which keeps V_GB within the estimate
as V_SG (the body effect that it removes is what keeps M2's drain out of its
linear region with the output at its range's low end, where `y` stands high: the
gain there fell to 51.3 dB at sf, 125 °C and 1.62 V before layout, against 54.2;
and it puts an n-well on a signal net, which the well bias's LU.9 asks against);
listing the excursion (the block judges it no shortfall); changing the estimate
for every sky130A block here (a decision of the estimate's own, left as a
follow-up: holding V_GB only where the channel isn't inverted).

## Fully differential Miller OTA

**`fd_ota` is drawn twice, by two stick diagrams of a subcell per frame: left to
right in five frames side by side, each mirrored about its own vertical axis,
and top to bottom in eight, seven of them mirrored about one horizontal axis
that `align_axes(...)` shares, beside the unmirrored bias
(proposals/done/frame_fill.md, the user's decisions 3, 5 and 17).** Ledare's own
blocks had never met the limit that the proposal lifted, a layout of several
frames' fill mirrored about the first frame's axis alone: only the Miller OTA
had several frames, and its pairs all stood in its first. `fd_ota`'s halves, its
CMFB pair and its Miller capacitors are pairs in frames among several, each way,
so the block exercises each frame's fill mirrored about its own axes, and each
layout met a gap of Ledare's that a step of the proposal closed:
`capacitor_units` in a diagram, rows of cells in frames side by side, resistor
rows as top-to-bottom images, `mirror_y`-only subcells,
`mirror_y(columns = {...})` and `align_axes`. Both layouts pass DRC, LVS,
matching, symmetry with no exception that the fill causes, and sign-off on both
PDKs, and their specs after layout; the block's README gives their figures.
*Rejected:* one layout, with fixtures for the other direction (the user's
decision 5); a procedural layout for the left-to-right one (a diagram that needs
a left-right capacitor pair would have had to become a script, the rough edge
that the proposal's `capacitor_units` removes; decision 4); the frames drawn
flat (the left-to-right diagram exceeded the lowering's limits on both PDKs,
with a bus under every frame and joined only in the gaps alike; decision 17).

**`fd_ota`'s sky130A post-layout spec runs `slewing` and `common_mode_loop` at
25 of their 225 conditions; gf180mcuD runs all 225, and every other test runs in
full on both (proposals/done/frame_fill.md, the user's decision 25).** The 25
are the nominal condition, and `ss` and `fs` at the lowest supply and `ff` and
`sf` at the highest, each at -40 and 125 °C and at three passive corners, `hl`
and `lh` among them for the nulling zero's shift (`postlayout_transient` in
`fd_ota.spec`). On sky130A's extracted netlist the two tests' 900 transients
took about 10.8 CPU-hours when the subset was chosen, even after extraction's
pruning and KLU's ladder without `0.1`, where gf180mcuD's take 48 CPU-minutes;
KLU's matching of step 23 later cut four of sky130A's from 248.9 to 53.2 s of
CPU. The AC tests after layout, `frequency_response` and `output_swing`, keep
all 225 conditions, so the phase margin is read at every corner and the
transients at the corners that bound slewing and settling. Each of the two tests
states its subset by
`after_layout(conditions = ..., pdks = ["sky130A"], why = "...")` (specs.md, "A
test may narrow its post-layout conditions or Monte Carlo sample count ..."),
and the sign-off table rates `Spec` `OK` with "after layout, 25 of 225
conditions". *Rejected:* the full grid on sky130A (its cost); the subset on both
PDKs (gf180mcuD needs none); the AC tests narrowed too (they are fast, and read
the stability at the corners that the transients leave out); the pre-layout
report's worst corners, or conditions drawn at random (specs.md's entry).

**`fd_ota`'s CMFB loop is held to the stage's 60° phase margin,
`min_phase_margin`, as the differential loop is, through sense capacitors across
the sense resistors, a shorter CMFB pair, a faster pole at M13's diode and
shorter drivers (the user's request of 2026-12-11;
proposals/done/loops_inside_blocks.md, its status note).**
`common_mode_loop_gain`, a BrokenLoopGain broken at M11's gate, reads the margin
at all 225 conditions before layout and after it. `SAR_ADC` states
`min_phase_margin` for the stage's amplifier at unity feedback
(blocks/cdac/requirements/sar_adc.bzl); holding the CMFB loop, a loop inside the
block, to the same figure is fd_ota's own choice, and `common_mode_loop` checks
the common mode's settling separately. When the loop was redesigned its worst
was 74.1° and 68.9° before layout on gf180mcuD and sky130A, and after layout
64.1° and 65.7° in `fd_ota`, 64.8° and 63.2° in `fd_ota_top_to_bottom`, where
the first design read 57.0° and 39.5°, then 43.4° and 33.3°, 39.8° and 31.4°;
the block's README gives the current figures, which the frames' later compaction
moved by under a degree. The sense's pole (sky130A) and M13's node (gf180mcuD),
each loaded by wiring after layout, set the first design's margin. A MIM
capacitor across each sense resistor, CSa and CSb, holds the divider at the
crossover; the CMFB pair at 0.5 µm on sky130A and 0.56 µm on gf180mcuD puts half
the gate on `cm`; on sky130A the CMFB tail doubles, so that M13 carries 40 µA at
its unit's density and M16's 80 µA is two units of a unit twice as wide: M16
keeps its sixteen fingers while M13 grows from four to eight, so the node
carries 24 fingers' gate where it carried 20, but M13's diode conductance
doubles with its current and width, which raises the node's pole, for 40 µA more
supply, 598 of 616 µA; on gf180mcuD M16 halves to two units, halving the loop's
transconductance; and the drivers at 0.6 µm and 0.4 µm raise the second pole of
both loops, which pays for the sense capacitors' load. On gf180mcuD the halved
transconductance doubles the loads' and M5's mismatch over the loop: each
output's spread at the full scale's ends rises from 38.6 to 60.4 mV before
layout (60.7 mV at the final sizes), and `max_output_3sigma` is set again, from
48.3 to 75.5 mV, 60.4 mV with a quarter more, as its definition states, from the
window: each output's mean keeps about 248 mV of room within the range, and the
use states no spread of its own. On gf180mcuD the bias rows take two dummies a
side, M8 M9's and M10's: after layout gf180mcuD's estimate of the
diffusion-length stress took M5 18 % below its 120 µA against M8, whose row of
four fingers had none, and the loads 15 % above theirs against M10, which the
halved loop couldn't take up (M16 left saturation and the output range's samples
latched); two dummies put M8's mean inverse diffusion length nearest M5's, 0.45
against 0.47 per µm, the left-to-right layout's twelve-finger M5 row. The
top-to-bottom layout's M5 rows, six fingers without dummies, stand at 0.73:
there M5 carries 130.8 µA and M16 34.3 µA at typical, 27 °C and 3.3 V, against
119.0 and 47.1 µA left to right, and each output's spread reads 63.7 mV against
55.4, where without the stress the two read 58.1 and 58.8 mV (the README's
figures). Both layouts keep their frames' order. M16 moves beside the CMFB
loads, the tail travelling rather than `cmfb`, where the worst after layout
stands below 62°, the redesign's own threshold: gf180mcuD's top-to-bottom layout
read 60.5° with M16 in the input frame, and 64.6° with it in the compensation
frame, a unit above the Miller capacitors and one below, each with three dummies
a side of M8 M9, and 64.8° with two; sky130A's, at 63.2°, keeps it in the input
frame. The block's README gives what set the margin and the levers' figures
("The CMFB loop's phase margin"). *Rejected:*

- The guard of 38° on gf180mcuD and 30° on sky130A, held below the worst after
  layout until a redesign, as it was: a margin that the stage's use, a
  switched-capacitor stage settling to half an LSB, asks of both loops alike.
- A resize alone. Lowering the loop's transconductance raises the spread with
  the margin: on sky130A every sizing above 60° that a sweep found took the
  spread past 33.6 mV, and the window leaves sky130A little room for the mean's
  systematic error, which grows with it.
- Sense capacitors alone, in the first design: 50 fF left the CMFB loop at 43.0°
  to 49.5° after layout, and the differential loop, at 60.2°, had no load to
  spare for more.
- A smaller sense resistance on sky130A: half of it costs about 3.5 dB of the DC
  gain, nearly all that sky130A has above its 60.2 dB.
- Sensing by a differential-difference pair, each output on a pair of its own:
  on sky130A the pairs' tail has no room below `vcm` for a pair linear over the
  outputs' swing.
- M12's drain into the tail directly, without M13's mirror: M11's and M12's
  drains then stand about 1 V apart, and their channel-length modulation offsets
  the common mode by tens of mV.
- A lag network in the CMFB amplifier, for gain at DC: its doublet settles too
  slowly for the kick of `common_mode_loop`.
- For gf180mcuD's spread within 48.3 mV, a 16 µm CMFB pair with 2 µm NMOS units:
  41.0 mV, but 65.5° before layout, too little for the top-to-bottom layout
  after it, and a wider input frame. sky130A's approach, the CMFB tail doubled,
  wasn't evaluated on gf180mcuD: it would cost about 40 µA over its 792 µA
  budget.
- M16 in a frame of its own beside the CMFB loads, as the rule named it: about
  15 µm more width, where the compensation frame had the height to spare.
- M16 in the CMFB loads' frame: its mirror pairs `cmfb` with `cmr`, and M16's
  gates are all on `cmfb`; a mirror held within the loads' rows leaves the frame
  no axis for `align_axes`.
- Shorter M13, M14 and M16, 0.35 µm, and 50 fF more sense capacitance instead of
  the move: 63.8° on gf180mcuD's top-to-bottom layout, but a resize of both
  layouts for one.
- Three dummies a side of M8 M9: 0.36 per µm, further from M5's, and 2 µm wider.
- 60° held with the block listing a shortfall until a redesign: a `postlayout`
  shortfall leaves the block unfinished (decisions.md, "A block without a spec,
  or that lists a shortfall ...").
- `min_common_mode_phase_margin` kept as a requirement of the block's own, set
  to 60°: it would say again what `min_phase_margin` says, and could drift from
  the SAR ADC's figure.

**`fd_ota`'s frames stand as close as each mirrored frame's symmetry allows, and
its Miller capacitors stand upright where their frame has the height, all but
sky130A's top-to-bottom layout (the user's request of 2026-12-11 to minimise its
wasted area).** In the left-to-right layout each frame is mirrored about its own
vertical axis, so what couples across a gap between frames reaches one member of
a pair alone. Each gap is as narrow as keeps every comparison of the symmetry
test at or below 0.9 of its tolerance: `bias` to `input` and `compensation` to
`cmfb` 3 µm on both PDKs, `input` to `output` 5.5 µm on gf180mcuD, where at 5.25
µm the input frame's `tail` couples to `outp` alone (0.92), and 4.5 µm on
sky130A, where at 3.75 µm its `xb` couples to `outp` more than `xa` to `outn`
(0.96), and `output` to `compensation` 5 µm on gf180mcuD and 4.5 µm on sky130A,
where the output frame's `vdd` couples to `na` more than to `nb`: with the sense
resistors' strips (below), 1.46 at 4 µm on gf180mcuD and 1.03 at 3.5 µm on
sky130A, which read 1.32 at 3 µm with the one strip. In the top-to-bottom layout
the mirrored frames share one axis and face their neighbours alike above and
below it, so they stand 2 µm apart, but for the unmirrored bias frame and
`cmfb_loads` beside `compensation`: the symmetry test pairs `na` with `nb` but
neither `cmfb` nor `cmr`, and across a narrower gap each couples to `na` and
`nb` unequally (`cmfb` still 0.2251 against 0.2126 fF at 4 µm on gf180mcuD). The
Miller capacitors stand upright: on gf180mcuD as two 10 × 15.1 µm units a side,
the area of the one 10 × 30.4 µm unit that they replace, upright left to right
and one above the other top to bottom; in sky130A's left-to-right layout turned
a quarter, after which the sense resistors, 45 µm strips at the least width side
by side, set the compensation frame's width until they were split (below). The
boxes fell by 19.0 % and 9.8 % on gf180mcuD and sky130A left to right, and 15.5
% and 6.3 % top to bottom (the block's README, "Layout"). *Rejected:*

- One upright 10 × 30.4 µm unit a side on gf180mcuD: the compensation frame
  stood 15.5 µm taller than the input frame, 13,367 µm² against 12,577 at the
  same gaps.
- The gaps narrower still where the symmetry test passes but near its tolerance:
  5.25 µm from `input` to `output` on gf180mcuD reads 0.92, and a review's set
  of narrower gaps reached about 0.95 there, too little margin for a layout
  whose couplings move with small changes.
- The sense resistors moved out of the compensation frame, beside the CMFB
  amplifier: another gap to pay for in a frame of their own, or, below the CMFB
  frame's subcell, rows that no statement mirrors.
- sky130A's bias rows split, M8 and M9 in rows of eight fingers: about 10 µm
  narrower, but their mean inverse diffusion length rises from 0.42 to about
  0.71 per µm against M5's 0.42, shifting the tail against the loads where each
  output's mean has 9.3 mV of room. Matching M7's 0.22 instead would take a row
  of about 46 µm.
- One dummy a side on gf180mcuD's top-to-bottom M5 rows, which would bring their
  0.73 per µm near M8's 0.45 at no width: the input pair's couplings to `xa` and
  `xb` then fail the symmetry test, 1.3 to 2.3 times its tolerance, at every
  bias-to-input gap tried from 6.5 to 9 µm.
- sky130A's top-to-bottom Miller units turned upright: their bottom plates, on
  m3, meet the parent's `vss` column over the compensation frame.

**`fd_ota`'s sense resistors are each three strips in series, six resistors of
the schematic, laid out as each layout's frame allows (the user's request of
2026-12-12).** Each strip is a resistor of its own, `RCa1` to `RCa3` and `RCb1`
to `RCb3`, joined by nodes of their own (`m1a`, `m2a`, `m1b`, `m2b`), each pair
symmetric and matched at `minimal`, the sense capacitors across the whole of
each; `sense_length` is a strip's length, 14.63 µm on sky130A and 11.56 µm on
gf180mcuD, which keeps each side's resistance with the joints' heads (50.36
against 50.37 kohm, 36.20 against 36.19). The long strips sized the
left-to-right compensation frame, its width on sky130A and its height on
gf180mcuD, where they kept the Miller units in one row of four. Left to right,
sky130A's strips lie across in three rows, one a side each, joined at alternate
ends, and gf180mcuD's stand upright in one row of six, joined at their tops and
bottoms, the Miller units two by two above them: 5.9 % and 16.9 % less area,
with `output` 4.5 and 5 µm from `compensation` (above). Top to bottom each
side's strips lie end to end in one row of the resistors frame, 1.6 %
(gf180mcuD) and 3.0 % (sky130A) more area than the one strip, as each joint adds
two heads. gf180mcuD's row of six holds the symmetry test only because the test
leaves a resistor's body out of its resistances (signoff.md, "The mirror images
of nets must have the same parasitics.", the user's decision of 2026-12-12): the
outer strips' bodies read 174.6 against 165.2 ohms from the CMFB's tail through
the extracted substrate. *Rejected:*

- A layout construct for one resistor drawn as strips in series: a resistor's
  multiplier is its strips in parallel, which the matched cuts, LVS and the
  sign-off's matching count a unit to a strip; teaching them a series unit, for
  one block, against six resistors that the schematic already says.
- Top to bottom, three rows a side in the resistors frame (15,258.2 and 12,393.0
  µm²): matching's `proximity` holds each pair within 20 µm across the frame's
  tie, and the rows between push the outer pairs apart, the nulling resistors to
  28.8 µm on sky130A and the sense capacitors to 31.5 µm on gf180mcuD.
- Top to bottom, the strips in a frame of their own: 0.9 % more area on
  gf180mcuD, and on sky130A 0.3 % less, where `inn`'s capacitance to `vss`
  failed the symmetry test against `inp`'s (1.72 of its tolerance).
- On gf180mcuD left to right, three rows lying across, as on sky130A: 3 % more
  area than the row of six, and their landings at the axis shorted until the
  resistor row kept m1's drawn space between turned units' pads
  (layout_library.md, "A row's units turned a quarter keep m1's drawn space
  between the pads of two nets that meet end to end."); the strips stacked as
  upright pairs by the axis, 5 % more area than the one strip.
- The split on sky130A alone, which leaves gf180mcuD's 16.9 % (the user's
  choice).

## Folded cascode

**The folded cascode draws from its stick diagram, each crossing's outer tracks
its own mirror image.** Its diagram, `folded_cascode.stk`, draws the rows and
routing that its picture drew, since its port (proposals/done/stick_blocks.md,
step 5). Each of its three crossings is its own image under a half turn, and on
each crossing's outer tracks one net's wire runs from its column to a step and
the other's from a free end; the diagram states each outer track its own mirror
image (`mirror_x(..., within = [fc3, fc3])` and so on), pairing the nets'
columns and leaving the steps out, which the picture's drawing held without a
statement. Without them the lowering stood the free ends where it chose, and the
capacitances between `f1` and `ibias`, whose diode track stands above the
folding nodes' crossing, and between `f2` and `ibias` came 86 % of the symmetry
test's tolerance apart; with them 24.5 % (the picture's 12.4 %). The outer
tracks shield the two that cross only where their runs end near the axis: once
the lowering's draw pass held the bounds that its decide pass read
(proposals/done/lowering_objective.md, step 2), `fc3` stood too near `ibias`'s
diode vias' pads to pass under them, its ends stepped out from under them, and
the two came 107 % apart, as the pads faced `f2`'s crossing run; so the diagram
holds the pads above `fc3`'s wires, by two orders
(`top_to_bottom(ibias_left_diode, fc3_f1, layers = ["m2"])` and its mirror
image), 23.0 %, for 11 µm² more area. It holds the folding nodes' crossing's
lowest track above `tail1`'s vias' pads as a guard,
`top_to_bottom(fc0, tail1_left, layers = ["m2"])` and its mirror image, the
order that Ledare's crossings cases state, which the lowering keeps unstated
today: the cell draws the same shapes and circuit with it, its GDS file but the
order of 42 elements. The middle tracks' free ends stay unplaced, as their
tracks' own `mirror_x` would stand each inside the other net's run across the
axis, which the lowering refuses. The diagram states none of the 244 vias' two
cuts that the picture's layout stated, as its solve had chosen them: without
them no connection keeps a cut that it doesn't state, and electromigration's
worst and the matching and symmetry tests' ratings are as they were (its README,
"The stick diagram"). *Rejected:* a `mirror_x` over all four tracks of a
crossing (not tried here: the Miller OTA's contradicted its geometry, as on the
inner tracks a wire crosses the axis to a step that only the half turn pairs);
the 244 two cuts stated in the diagram, each at its join (a diagram can name
every one: a contact or gate strap within a set by nested parts' `cuts`, a
column's landing by `via(column, cuts = )`; but they pinned the picture's
solve's choices, and without any of them nothing measured suffers); the
asymmetry accepted as a known violation (the crossing is drawn to prevent it);
one cut at the diode vias (the smallest cell, 3,807 µm², but two more single
cuts for the redundant cuts' guideline to decline); two cuts along x there
(3,846 µm², the accepted post-layout shortfalls slightly worse); waiting for the
lowering to decide the sides once (step 3 of
proposals/done/lowering_objective.md: its tie-breaking alone draws the same
cell).

**The folded cascode's pairs cross the axis each in the channel of its
contacts.** Each pair crosses on four `m2` tracks, as the rows engine's
crossings did: `p1` and `p2`, the mirror's drains, between the mirror and the
PMOS cascodes; the folding nodes between the lower sink row's tracks and the
input pair's, where all four of their columns pass; the inputs below the input
pair. The rows engine crossed all three pairs above the top row, which ran the
folding nodes' and the inputs' columns up past the cascodes and the mirror (its
README's finding 1): with each pair in its channel, the folding nodes have 21 %
less wiring and the inputs 16 % less, and the cell is 6.1 % lower, with its
supplies wider (below; 8.6 % at the least widths). The folding nodes' crossing
first stood between the substrate's tap and the lower sink row, which all four
of their columns pass too, but it set that row's ground track four tracks
further from the tap, and MB1's and MB2's sources' drops on `vss` 267 µV apart,
past their 262 µV limit (165 µV where it stands, at the least widths).
*Rejected:* every pair above the top row, as the rows engine crossed them
(above); the folding nodes between the substrate's tap and the lower sink row
(above).

**The folded cascode's `ibias` has a strap each side of the axis.** The mirror's
gates are one contact on the axis, `x`, which its access reaches in the channel
above the mirror; a strap on the axis would pass over that access, which a
picture drew only in an overlay. So `ibias`'s pin is two straps, mirror images,
which join the sinks' gates on the axis on short tracks. *Rejected:* one strap
on the axis, drawn over x's access in an overlay (a second picture to keep
aligned with the first, for one pin where a parent can take either of two).

**The folded cascode's supplies are as wide as electromigration asks of one
strap and its vias.** Its parameters state the width of `vdd`'s and `vss`'s
wires from `m2` up (`supply_width`, `width` in its diagram): 0.90 µm. A parent
may join a supply at one strap, which then carries the 557 µA that the supplies
carry at 125 °C, under GF180MCU's 0.67 mA per µm (its design manual, section
14.2) from 0.831 µm, and its vias what each rail and track collects from both
sides of the axis, up to about 280 µA where it lands on the tail's supply rail
and the upper sinks', which need two cuts at each level at 0.18 mA a cut; the
width's arrays hold two from 0.90 µm. The width is the block's to state, with
its arithmetic in the parameter file, and the electromigration test checks it
(signoff.md, "A layout's wires and cuts are held to the PDK's electromigration
limits ..."): at worst a strap joined at one end carries 0.622 mA per µm on
average over the spec's slewing, and a landing's `via1` 0.165 mA a cut, 0.93 and
0.92 of their limits at 125 °C, at ff and 1.1 of the supply, the most of every
MOSFET corner, passive corner and supply of its use, on the schematic; after
layout, which the test simulates since 2026-12, the strap is at 0.99, at rest.
The width sizes the tracks that collect the mirror's sources and the lower sink
row's too, which a statement on nets can't leave narrower. *Rejected:* 0.84 µm,
the strap's own need (each via where the supplies meet one cut at each level, up
to 1.6 times the limit); 0.42 µm, for the current split evenly between the two
straps (a parent needn't join both); the least width, 0.28 µm, as the rows
engine drew them (2.0 mA per µm in one strap; a design error, which the
electromigration test now fails); taller rails (`rail_widths`), which leave a
landing one cut at each level where the strap's width allows one.

**The folded cascode's input pair, its mirror and its tail's group are 0.56 µm
long on gf180mcuD, twice the least, as GF180MCU's MP.9 asks of a matched group
from moderate up, their widths kept (decided by the user, 2026-10-30); and the
user "would accept increased area within the spec limit to follow the PDK rule
for the folded cascode" (2026-10-31).** The pair (M1/M2, precise), the mirror
(M9/M10, precise) and the tail with its diode (M0/MB3, moderate) were 0.5 µm
long, 1.79 times GF180MCU's least; at 0.56 µm every expectation of the spec
passes after layout, the unity-gain frequency at least 67.7 MHz and the phase
margin 73.5°, DRC and LVS pass, and the cell is the same, 40.74 × 79.93 µm. But
M0/MB3 fell short of the same metal, a tolerance of Ledare's own, 1 % of the
gate area: MB3, the tail's diode, two fingers, has no `m3` of its own, so its
coverage is wherever the bias columns, `bnc`'s and `bp`'s, which the lowering
placed by wire length against MB3's drain contact, cross its gate, and M0's, of
24 fingers, is the supplies' and the ports' straps' near the axis. At 0.5 µm
they covered 24.0 % of MB3's gate area and 23.3 % of M0's, which passed by
coincidence; at 0.56 µm MB3's gate grows away from that contact, under `bnc`'s
column, 42.9 % against 21.3 %. The PDK rule is MP.5, identical surroundings,
which the matching test's same metal holds for a group from moderate up
(gf180mcuD's sign-off file). MB1/M3/M4's shortfall of the same rule, which equal
coverage can't hold without a diagram change, stays listed until the user
decides. Its layout states equal coverage over MB3 and M0
(`same_metal([part("MB3"), part("M0")], coverage = "equal")` in its diagram, as
in its picture before; routing.md, "A statement of the same metal by equal
coverage, ..."), which holds it at no area (README.md, Matching). *Rejected:*
the same metal listed, as the block did from 2026-10-30 (the user would accept
increased area within the spec limit to follow the PDK rule); a picture edit
that keeps them within 1 % (a picture places a free column by orders and wire
length, not by a distance; widening `bp`'s column moves `bnc`'s with it, 180 nm
over MB3 either way, and the edit tool refuses to reorder the two); the same
metal kept off both (`same_metal("MB3", "M0", coverage="none")`, which the
lowering refuses: the supplies' straps, 0.9 µm wide, fit between none of M0's
gates); the tail's row reordered, `MB3 MB4 M0 | M0 MB4 MB3`, MB3 at its ends (no
`m3` over it, 0 % against 21.3 %, the same cell, DRC and LVS clean); only the
pair and the mirror lengthened (the rows' new widths move the columns, MB3 at 56
% against 23.3 %); wider supply straps, for more of M0's area (tried on
2026-10-31: 29.6 % at 1.43 µm, the widest that draws, for 3.8 % more area, where
matching MB3 would take about 2.3 µm, extrapolated linearly from 0.9 and 1.43
µm, the straps beyond the mirror's and the NMOS cascodes' drain accesses);
listing MP.9 for the three groups instead (they lengthen with the spec met at no
area).

**On gf180mcuD the folded cascode lists seven figures after layout as
shortfalls, its gains, its offsets without mismatch and its settling, at today's
sizes and without the rows' dummies, which makes it unfinished (decided by the
user, 2026-11-08).** Ledare's estimate of gf180mcuD's diffusion's stress
(pdks_and_tools.md, "gf180mcuD's diffusion's stress is Ledare's rough estimate,
...") puts its gain at 49.60 dB, at the output's ends 49.88 and 43.47 dB,
against 54.19 dB; its settling at 61.5 and 63.4 ns, against 50 ns; its offset
without mismatch at −2.08 mV, against 1.815 mV; and its mean offset's bound at
2.12 mV, against 1.65 mV, where without the estimate each passed (72.41, 64.72
and 63.90 dB, 37.6 and 41.5 ns, −0.28 and 0.87 mV). Measured to answer it,
through the block's sweep, with each row's end fingers' diffusion lengthened as
one or two dummies at each end would: the gains 50.31 and 50.69 dB, 48.60 and
48.61 dB, 46.10 and 47.01 dB, the settling 63.8 and 63.4 ns, 66.0 and 65.7 ns,
and the mean offset's bound 2.01 and 1.95 mV, all short, and the offset without
mismatch −1.85 and −1.75 mV, inside its limit with two alone. So its sizes and
layout stay as they were, and the listing names the measurements (its
BUILD.bazel, `postlayout`; README.md, Results). They rest on a rough estimate,
whose extrapolation of SKY130's coefficients to GF's process and to long
diffusions is uncertain (pdks_and_tools.md, the same entry). No other block uses
it. *Rejected:* dummies at the rows' ends (six of the seven stay short); moving
a requirement's limits (the use's, which the user didn't move); declining or
scaling the estimate (the user ruled both out).

## Preamplifier

**The preamplifier's outputs cross the axis next to the supply's rail, and its
inputs above them.** Each pair crosses on four `m2` tracks, whose middle tracks
and steps aren't mirror images, so the pair next to the rail couples to it
unalike, by about 9 aF in either order. Both orders passed the symmetry test on
its picture, which took the one that the test rated lower, and its diagram keeps
it: 0.41 of its tolerance for the outputs' capacitances to `vdd` (1.333 against
1.324 fF), against 0.74 for the inputs' (0.274 against 0.265 fF) in the rows
engine's order, as the tolerance's 1 % weighs the outputs' larger capacitance.
The bandwidth after layout differs by 0.2 % (409.1 against 408.2 MHz).
*Rejected:* the rows engine's order, the inputs next to the rail (above).

**The preamplifier's tail rises on a column each side, not on the axis.** The
axis carries `ibias`'s pin, which joins the tail's gate there and the bias
diode's drains on a track below the tail's. So the tail's columns join its track
between the first and second drains and the fifth and sixth. *Rejected:* the
tail's column on the axis, rising from the gap between its middle drains, which
a collector draws (`ibias`'s pin would need two columns, one each side, or
another place).

**The preamplifier's layout is its stick diagram, which holds its crossings'
outer free ends at the mirror places of the other net's steps, and states
`vss`'s `m3` 310 nm wide.** It was written from the picture that drew the block
(blocks/preamp/README.md, "The diagram against the picture"), whose mirror image
held each free end on a crossing's outer tracks at the image of the other net's
step. The diagram's `mirror_x` of the whole frame pairs the steps with each
other, so it gives those ends no image; three more `mirror_x` statements, over
`i3`, over `i0` and `o3`, and over `o0`, leave the steps unpaired and so hold
the ends there. Without them the lowering ran `outn`'s wire on `o3` past the
axis, beside `inn`'s on `i0`, and the inputs' capacitances to the outputs
differed by 0.75 of the symmetry test's tolerance, against 0.49 at worst with
them (0.56 since the lowering keeps the room of DMF.5's end pads, the outputs'
capacitances to `vdd`). `min_width([net("vss")], 310, layers = ["m3"])` keeps
`vss`'s column 0.31 µm across where it leaves its landing's two cuts on the
ground rail, which the picture's drawing gave by standing the column over its
pad: at the least width the column carried 0.91 of its electromigration limit
with the inputs held apart, against 0.82, in a cell of the same size.
*Rejected:* the steps unpaired in the one `mirror_x` (it would hold the free
ends on the middle tracks, `o2` and `i2`, at the steps' images too, over the
other net's wire on their track); the margins taken as the lowering drew them (a
regression that a statement of the picture's own technique avoids, at no cost).

## Resistor-load preamplifier

**The SKY130 resistor-load preamplifier uses an input-pair replica to bias its
tail.** `resistor_preamp` takes the shared SKY130 preamplifier requirements; its
bandwidth and recovery deadline follow the comparator period, as the "The SKY130
SAR comparator budget allows a 3 ns period ..." above states. Its load, gain,
common-mode, current, offset and physical limits are unchanged by that timing
relaxation. A plain diode-referenced tail mirror loses too much current at the
low input common mode, particularly at sf, -40 °C and 0.9 of the supply. M6/M7
copy the input pair at `1 / tail_ratio` of its fingers, with the same finger
width and length, and place M5's drain near the main tail's voltage. The
selected ratio is eight, with 50 µA reference current; shorter bias devices
reduce the loop's capacitance. Each load is three parallel 4.9 µm poly strips,
about 2.01 kΩ by the descriptor, so that one load carries the whole tail, as the
input pair steers it, within SKY130's 500 µA per µm of `res_high_po`
(signoff.md, "The resistor current check"); the strips' width is the class's
fixed 0.35 µm, so only their number widens a load. The paired Magic/PDK update
led to shorter loads and a 56/0.16 µm input pair to recover bandwidth without
retaining the least-length hot-carrier shortfall; the README records that
qualification. The former 5.38 µm loads matched the 2.19 kΩ of one 1.4 µm strip
or two of 3.4 µm. Parallel strips also reduce modeled body/contact mismatch: the
single 1.4 µm strip's hot-corner offset exceeded 15 mV. The model's `mult`
scales mismatch; SPICE `m` scales conductance. The block's README gives the
figures of each. Bias-node voltages are checked at balanced DC and throughout
recovery, since an ideal reference source hides impossible compliance. Current
and area exploration ceilings are 507 µA, 500 µA until the stress on the
mobility (below), and 1000 µm², explicitly provisional rather than allocated ADC
budgets. The width is limited by the capacitor-array column. The block's README
records the verification and the passive-model and ADC-integration limits.
*Rejected:* widening the input pair and plain mirror until the tail behaves
(adds capacitance and loses recovery/bandwidth); accepting a schematic-only pass
(extracted capacitance invalidated the first candidates); reducing the load or
gain, or bypassing the recovery requirement instead of using its shared
clock-derived deadline; widening the input pair alone to fix resistor-dominated
offset at the cost of speed; calling a load-length sensitivity sweep a foundry
resistor-process-corner validation; two strips a load with their 1.16 of the
current figure listed in `known_violations` (a load over the figure wherever the
tail is steered through it, for the 1.98 µm of height that a third strip costs).

**The resistor-load preamplifier lists its loads for SKY130's preferred 100 µA
per µm of `res_high_po`, a guideline (decided by the user,
proposals/done/signoff.md, decision 17).** Steered, a load carries the whole
tail, after layout 414 µA per µm of its three strips, 0.83 of the 500 µA that
the models hold and 4.13 of the 100 µA that SKY130 prefers, listed at 4.2 of it.
The user's decision listed 3.9, of the schematic's 386 µA, which the check
simulated until 2026-12 (signoff.md, "Sign-off simulates the netlist that a
target's spec check simulates after layout ..."). The guideline's check holds it
(signoff.md, "The current that a PDK prefers in a resistor is a hazard of its
own, ..."). The earlier comparison used twelve strips of 23.18 µm a load to keep
the former loads' 2.19 kΩ at 96 µA per µm. The layout draws three, and that
probe measured the schematic's bandwidth with them at 786 MHz, where it is 980
with three; their capacitance, which would cause it, would take the bandwidth
after layout, as layout took the three strips' 980 to 779 MHz, to about 625 MHz,
an estimate, as no layout of them could be drawn to extract, against the 732 MHz
that the use then required at 2 ns. That estimate does not qualify twelve strips
at the revised 488.075 MHz requirement: no such layout was extracted, and the
authorized timing relaxation changes no geometry or physical listing.
`known_violations` retains R1 and R2 for `preferred_resistor_currents` on
sky130A. *Rejected:* adopting twelve strips a load on the estimate alone (the
earlier user decision weighed its bandwidth and the need for a picture; any
reconsideration needs a drawn, qualified alternative); and, by this step's
author's reasoning, which decision 17 doesn't state, a smaller tail (steered, a
load carries all of it, whatever its resistance, so the guideline would hold the
tail to 105 µA, a quarter of the current at which the gain and the bandwidth
were sized).

**The resistor-load preamplifier's layout keeps every input's and output's
column beside its quad, an input's between the outputs'.** Its layout, its stick
diagram since its port and a routing picture before it, routes the rows that the
rows engine drew for the parameter file's circuit, the loads a row of resistors
above them (proposals/done/composition.md, step 2 and decision 4). Each side's
columns of `outp`, `inp`, `outn` and `inn`, from the cell's edge in, stand
beside the quad and cross the axis above the rows, so that no other net's metal
than the quad's own stands over it (`keep_clear`) and the input pair meets its
precise level, where the rows engine's columns over it covered 10.6 % of each
member's gates with the other's nets. The outputs' coupling to each other counts
twice in their difference, so an input's column stands between their columns,
and the tail's track between their tracks above each quad row. `vss`'s straps
stand over the quad, landing on every tap's rail and fed from the loads' rail's
ends, and `ibias`'s pin is a column on the axis from the replica's drains to the
bottom edge. The inputs' and `ibias`'s pins reach the bottom edge and the
outputs' the top, as in the SAR ADC the capacitor array stands below the
preamplifier and the comparator above it. The diagram is written for the
parameter file's tail ratio and finger counts, which its `require` refuses
otherwise by name, as the folded cascode's does: other counts order the
replica's and the tail rows' widths otherwise than the tail's and the supplies'
columns stand within and beside them, which its expansion or the lowering would
refuse. The tail's columns stand over the upper tail row's outer tail contacts
and are unordered against the replica's and the reference's rows
(proposals/done/stick_column_places.md, step 2), which the tail rows outgrow
where the bias devices are longer: so it draws the bias devices twice as long, 2
of the framework's 6 size variants, as its picture did, where it drew 1 while it
wrote the columns within the replica's ends and beside the reference's. The
picture refused one strip a load too, which its two landings a terminal couldn't
stand on; the diagram draws it. The picture's cell was larger than the rows
engine's layout, wider by the columns beside the quad, and its bandwidth after
layout lower (its README's "Layout" and "Verification"). *Rejected:* the inputs'
and outputs' columns over the quad, as the rows engine drew them and the
preamplifier's diagram draws its inputs' (on sky130A an `m3` column on a contact
covers the edges of the gates beside it, 0.8 % of a member's gate area for each
of its rows that the column crosses, against the precise level's 1 %); the two
outputs' columns side by side, and their tracks next to each other (3.51 fF
between the outputs, against the rows engine's 2.36 fF and 1.65 fF as built, and
775.4 MHz after layout); `vss`'s strap on the axis and `ibias`'s each side, as
composition.md drew them (a column more each side); the reference's drain joined
to the replica's source by a join (`ref.sd↕`), which the lowering's proof can't
keep apart from the via of the collector that takes that source
(proposals/done/routing_pictures.md, gap 18); the lower tail row's gate below
it, which left `ibias`'s pin 0.99 µm tall, too short for `Layout.connect` to
find a height for a parent's wire on it; the inputs and `ibias` drawn to the
bottom edge with no edge in the schematic, as this picture first had them, which
promised a parent none (layout_library.md, "Where a parent joins a port is the
schematic's, on the port, ...").

**The resistor-load preamplifier's loads are left on `m2` by one landing of two
cuts on each terminal, each output's `m2` strap to its load is 170 nm wide by
its own `width`, the outputs' crossings' and the quads' tracks at `m2`'s least
width, and its parameters state `vdd`'s width (`vdd_width`, 0.3 µm), which its
layout requires.** Where a parent joins `vdd` at one strap alone, the tail's
current, 0.422 mA at most on sky130A at 90 °C, reaches the loads through one end
of `vdd`'s strap; and where the inputs are held apart, as a SAR holds them while
its residue is large (the spec's steered states), the whole tail, 0.406 mA, runs
through one load and its output. On `m1`, which a `width` doesn't size, at its
least width, 0.14 µm, `vdd`'s run carried 1.08 of SKY130's limit and each
output's 1.04, and the one `via1` where each landed 1.45 and 1.40
(proposals/done/electromigration.md, step 7). So each of the loads' terminals is
left on `m2` by a landing of two cuts of `via1`, at 0.70 of the limit steered
(0.75 after layout). The routing picture left each by two landings of a cut
each, one each side of its label, at 0.37 and 0.34, and each output by two runs
at `m2`'s least width, one from each landing, at 0.55: a stick diagram joins a
terminal by one via, whose `cuts` is its room (proposals/done/stick_blocks.md,
"What a picture says that a stick diagram can't"), so each output's one strap
carries the whole tail, 1.03 of the limit at `m2`'s least width, and each
output's strap is 0.17 µm wide, its own `min_width`
(`strap(..., min_width = 170)`), at 0.85 of the limit (0.91 after layout), which
leaves their crossings' and the quad's tracks at `m2`'s least width; a
`min_width` of the outputs' `m2`, 0.2 µm, at 0.72, widened those too, for 0.18
µm of the cell's height, before a strap took a width of its own (commit
51e725f22). `vdd`'s strap goes from strap to strap through the upper terminals'
landings, one wire, as the picture's overlay over each label made its run. A
width is a size of the PDK, so a parameter (stick_format.md, "Other
statements"), which the layout requires, as the folded cascode's `supply_width`:
sky130A is the block's only PDK, and at each layer's least width `vdd`'s run
carries 1.08 of the limit. It is 0.3 µm, the least that a width of `vdd` takes,
as its straps are `m3`: the strap carries 0.50 of its limit, the straps and the
cell keep their widths, and the straps' `via2` is one cut at 0.48. The straps'
0.17 µm is the diagram's, the least on `m2`'s 10 nm steps that keeps 15 % of the
limit (0.16 µm is 0.90), as no strap but the outputs' needs a width of its own.
*Rejected:* a landing of one cut on each terminal (steered, its cut carries its
load's whole current, 1.40 of the limit); the outputs' straps on `m4`, at its
least width, 0.3 µm, which drew a cell 0.18 µm shorter, within 0.70 of the
limits (a stack of vias up to `m4` at each end, and metal on a layer that the
block otherwise leaves to its parents); the picture's two landings a terminal
(no diagram can say them); 0.78 µm of `vdd`, the least at which the straps'
`via2` is an array of four cuts (the picture's cell 0.86 µm wider, 6.2 % more
area, for a `via2` far within its limit); 0.6 µm (the run at 0.25, the cell 0.5
µm wider, the `via2` still one cut); `vdd_width` optional, the least where
unset, as the divider's (a size that the framework would pick, which fails only
in the electromigration test, far from its cause); listing the shortfalls as
gaps in Ledare (decision 17 of proposals/done/electromigration.md: the block
states the fix); a width that sizes `m1` runs, a framework change that the block
doesn't need.

**The resistor-load preamplifier's crossings' steps stand within the quad's tail
contacts second from its axis, where the lowering's objective places them at K =
100, which breaks even near K = 180.** The picture drew each crossing's steps
with their centres 0.14 µm from the axis, and the free ends of its outer tracks,
the steps' mirror images, as near it, each step's `m2` 0.14 µm from the other
net's free end across the axis, so that the outer tracks covered the middle
ones' runs across the axis from above and below. A diagram's step stands where
the lowering puts it: under the objective's strict order, the rows' span before
the wire length, it stood 3.26 µm from the axis, saving 260 nm of the span for
47.5 µm of wire, which the port read as a tie of the wire length, and the outer
tracks then left those runs open, the outputs' to the loads' body above them and
the inputs' to the top tap's rail below, so that the inputs' and the outputs'
capacitances to each other and to `vss` stood up to 5.0 times the symmetry
test's tolerance apart. So the port ordered each step right of the quad's upper
row's left tail contact second from the axis, or left of its image
(`left_to_right`), 0.66 µm from the axis; the lowering then stood each step's
`m2` 0.14 µm from the other net's free end across the axis, as the picture drew
them, the inputs' steps' centres 0.14 µm from the axis and the outputs', 0.2 µm
wide ("The resistor-load preamplifier's loads are left on `m2` by one landing of
two cuts on each terminal, ..."), 0.17 µm from it; and the nearest of the 851
parasitics that the test compared was 19.1 % of its tolerance apart, the
picture's 17.4 %, for 0.26 µm of the cell's height. Since the lowering's lengths
are one level at K = 100 (proposals/done/lowering_objective.md, step 7), the
objective places the steps there unstated, the same cell, and the diagram states
none of the four orders. The margin is K's: the place is worth 260 nm of height
against 47.5 µm of wire, which breaks even near K = 180, so a change of K past
that needs the orders again, or `max_centre_distance`'s distance from the axis
(proposals/done/stick_column_places.md, step 5). The diagram holds the outer
tracks' free ends at the steps' images as the preamplifier's does, by a
`mirror_x` over each outer track. *Rejected:* the innermost drains, 0.58 µm from
the axis, which an input's step can't stand beside with its centre farther from
the axis than 0.08 µm, where the free ends' room needs 0.14 µm (a
contradiction); the steps as `m3` columns, ordered within the `vss` straps over
the quad (which holds them no nearer the axis than the straps, 2.7 µm from it);
a column of the steps' own on the axis (a column on another layer orders
nothing, and one on theirs would cross the middle tracks); the steps where the
lowering stood them (the symmetry test fails).

**On sky130A the resistor-load preamplifier's supply current may stand within
12.5 % of its bias's, and `SAR_ADC`'s sky130A preamplifier may draw 507 µA, the
least that leaves 1 % of each bound beyond its worst after layout, as each
extracted finger's mobility takes its diffusion's stress, which took it past
both.** Since a patch of ngspice's BSIM4 applies it
(third_party/ngspice/README.md, "Patches"), the tail, eight copies of the
reference M5, carries more than eight times its current: the supply current
after layout reaches 501 µA at tt, −40 °C and 0.9 of the supply, where it was
493 µA, above its window, 10 % about 450 µA, at 6 of 45 conditions, and over its
500 µA budget at 1. Each limit is relaxed by the least that leaves 1 % of its
bound beyond that, the window's top to 506.25 µA, 2.3 % above 495, and the
budget 1.4 %; the power switch's load on sky130A, which sums the budget with the
stage's, follows, to 1067 µA. The preamplifier on gf180mcuD keeps its 10 %, a
copy in its own spec, and its 184.8 µA. Measured through the block's sweep
first: a bias current of 48 µA, from 50, put it at 483 µA, inside the budget but
above its window, which scales with it, 389 to 475 µA, at 6 conditions; bias
devices 4.6 and 5 µm wide, from 4.8, which scale M5 and the tail alike, at 500
and 502 µA, above the window at 4 and 6; and a second dummy at each end of the
reference's row, to set M5's fingers as the tail's are set, didn't fit the
picture, column B standing between that row and the tail's collector.
*Rejected:* a trim of the bias current or the bias devices (neither moves the
tail's ratio to the reference); listing both limits after layout as shortfalls
(the block unfinished, for 1.2 and 0.2 % over them).

## Capacitor array

**The capacitor array is a common-centroid grid, with shielded channels.**
`blocks/cdac` puts its units on an odd-by-odd grid, as square as possible: the
LSB's unit in the centre and every other bit's in pairs of cells mirrored
through it, so that each bit's centroid is the centre and a linear gradient
changes every bit in proportion. The dummy LSB and the empty cells take the
corners. Pairs are dealt ring by ring from the centre out, and round each ring,
each to the bit furthest behind its share, so that each bit has units at the
edges in proportion to its size (half of each bit's from two units up, with 5
bits). Every unit has a bottom plate of its own, at one pitch. Below each row, a
channel has a track for each bottom plate net in the row, on the metal above the
bottom plates, reached by wires on the plates' metal that pass under the other
tracks; the rows' top plate wires, on the same metal, run left, and the tracks
right, so they never cross. Tracks on vss at the edges of every channel shield
the tracks from the top plates' wires beside them: without them, the nets on the
outer tracks had about 1 % more capacitance per unit to the top plate, and the
post-layout DNL was 0.06 LSB on SKY130 instead of 0.005. Its script,
`cdac.stk.star`, draws the grid as rows of capacitor units
(decisions/routing.md, "A row of capacitor units is a script's word, ..."): its
channels are pinned, as the bits stand in the rows in unequal shares, at a
height that follows from `bits`, a base per PDK and a track's pitch, also the
PDK's, for each track of the row with the most nets (gf180mcuD's is 1.06 µm and
sky130A's 0.615 µm, more than their metals' width and space, as the lowering
keeps the room of a track's landing via's pad, a figure that `rules()` doesn't
give, so the parameters state it); each channel's lower shield is held the
plate's space from the row below with its pads, and its upper shield by its own
shapes alone, beside the feet; the shields reach the cell's left edge, past the
top plate's column; and each variant states its own single cuts, the column
landings, by name. It replaced the Python layout with the user's acceptance
(2026-11-23) of sign-off figures further from the Python's
(proposals/done/expressivity_gaps.md, decision 12): the rows' plates 8.98 µm
apart on gf180mcuD against 8.79, the top plates' wiring spread 49.9 % and 48.3 %
against 48.7 and 46.3 %, the bits' worst coupling spread 6.22 and 3.12 times its
limit on sky130A and gf180mcuD against 5.97 and 3.09, sky130A's gain 0.9714
against 0.9738, CO.6iii's findings outside the matched cuts' scope from the
tie's contacts, and gf180mcuD's top pin 0.06 µm further in from the cell's edge.
The spec passes, and each shift is within a rule that already fell short or
outside its check's scope; a change that moves them further, or takes the gain
under its limit, is the user's to accept again. *Rejected:* dummy units around
the array (a top plate over a bottom plate is a capacitor to LVS, and on
GF180MCU one without CAP_MK fails MIMTM.7; the schematic would need them);
routing on the metal below the bottom plates (GF180MCU's MIMTM.10 allows bottom
plates to be reached only from the metal above); tracks on the bottom plates'
metal alone (a unit's wire would cross the other nets' tracks); the upper shield
held the plate's space from its row too (taller channels, which took the rows'
plates 0.7 to 0.8 µm further apart and the top plates' wiring and coupling
further from alike, for 0.002 of sky130A's gain); shields that end left of the
array, right of the top plate's column (on sky130A the worst spread of the bits'
coupling per unit to the top plate rose from 6.9 to 11.3 times its limit); top
plates' runs twice as wide (their end pads stood the top plate's pin further in
from the cell's edge, which the DAC comparator's seam reads); a track's pitch
read from `rules()` as the tracks' metal's width and space (on gf180mcuD it is
0.11 µm short and on sky130A 15 nm, which the base's calibration at 5 bits
absorbed for four tracks and at 6 bits on gf180mcuD did not: the array did not
draw), or a figure for a via's end pad's room in `rules()` (it is the lowering's
reading of G13's pad, which would move with it).

## Voltage divider

**The voltage divider's layout is its stick diagram, written for the chains that
its targets declare; its procedural layout is a block of its own,
`voltage_divider_procedural`, the small example of a script's routing on passive
terminals.** `voltage_divider.stk`, which its BUILD names
(`layout = "voltage_divider.stk"`), declares the units in one row of resistors
above their body and their routing, as the routing pictures that drew it until
its port stated them ("On GF180MCU, each head that the divider's chain leaves is
left by two landings, ...", and the two entries after it), for the parameter
files' 2 + 1 units and `voltage_divider_units2_2`'s 2 + 2, which is the other
side of the one choice of both layouts that depends on the parameters, which
units turn over (`turned`): the last unit upright for every chain length, the
first turned over when the chain is even. Its `require` refuses another chain,
naming `voltage_divider_procedural`, as each picture drew one chain and the user
accepted that (commit f3db4c8a9): it draws the chains that its targets' whole
suites qualify. It keeps no single cut, with two where `vss`'s strap feeds the
body, landing on it side by side on GF180MCU (`two_x`) and meeting `vss`'s
column one above the other on SKY130, where the pictures' parameters kept one at
each for reasons that its cells don't bear out, both fitting and passing DRC and
LVS; two at each head's landing on GF180MCU (`two_x`), which the pictures drew
as two landings, a gap that no diagram can say and that costs nothing here; and
two one above the other on SKY130 where the heads' straps join `vin`'s and
`vss`'s columns, as the pictures' drawing had them. It states the two on
GF180MCU. On SKY130 it stated both axes (`two_y`) while the lowering weighed the
cell's width in no level: the solve stood them side by side, and the 2 + 1 cell
was 96.78 µm², past its 93 µm² limit (the README's "Layout"); since the
lowering's lengths are one level, which count the width, it takes them one above
the other unstated, the same cells (proposals/done/lowering_objective.md, step
7). It is ported from its pictures (proposals/done/stick_blocks.md, step 5): it
draws cells 3.6 and 2.9 % smaller on gf180mcuD (50.89 against 52.77 µm², 63.28
against 65.15, 10 nm taller since the lowering keeps the room of DMF.5's end
pads) and 5.4 and 4.9 % on sky130A (87.69 against 92.68, 85.65 against 90.08),
with the same shortfalls of the matching check and the same electromigration
ratios, every connection two cuts, and passes DRC, LVS and the unchanged spec
after layout on both PDKs; its MR gives the tables. The pictures, with their
layout module and `picture_explain`, are gone. `voltage_divider.stk.star` places
the units in the pictures' row of resistors (`place_rows`, as `place_divider`
did), joins them on the row's terminals (`chain.R0.a`, `chain.rail`), and writes
the routing IR, which the framework's drawing step lowers on the row's pins and
objects, with no Python of the block's (proposals/done/procedural_layouts.md,
step 5b); it draws a chain of any length. The authored construction in Python
that it replaced, `voltage_divider_authored_layout.py`, which wrote the same
graph since it placed its units on the row (step 5a), was the block's test code
(`testonly`), whose parity test held the script's graph, rows and statements to
it byte for byte until step 8 deleted it with `Design`. The script is the layout
of a block of its own, `voltage_divider_procedural`, with its variant
`voltage_divider_units2_2_procedural` at the even chain, over the divider's
schematic, spec and parameters' message, whose files its BUILD names rather than
copies, as the low-offset OTA names the OTA's, its parameters the divider's with
no single cuts merged over them (proposals/done/stick_blocks.md, Decided, 8: a
procedural layout is a block of its own beside the block drawn from its diagram,
never a variant of it); the parameter `routing`, which chose it in the divider's
variants `voltage_divider_authored` and `voltage_divider_units2_2_authored`,
went with them. Their whole suites check it (their spec has no gradients, and
its Monte Carlo test takes eight sessions of an operating point on each PDK
before layout and eight after), and a sweep's variants may. Its matching test
measures the units' group, which falls short as the block's does, and its
symmetry test compares the units' drops, as the block's does. On GF180MCU it
runs the chain as the pictures did, each head left by two landings and the chain
on `m2` ("On GF180MCU, each head that the divider's chain leaves is left by two
cuts and the chain runs on `m2`: ..."), as its `m1` at the least width carried
1.66 of the limit at 2 + 1 there, which its electromigration test, which its own
tests lacked, found. *Rejected:* a picture generated from the parameters (a
block's pictures are module constants, which the edit tools, the formatter,
explain and the picture test read, and a generator of them would be a
construction in code again in another form); a picture for every chain that the
qualification sweep visited (1 + 1, 1 + 2, 3 + 1, 4 + 3), each another picture
to draw, test and keep for sizes that no target uses; a parameter naming the
picture (it would restate the chain that `top_units` and `bottom_units` give,
and could disagree with them); dropping `voltage_divider_units2_2` (no target
would take the even side of the turning); keeping the authored construction the
default ("A block's default layout is a routing picture wherever pictures can
draw it, ..."); replacing it with the picture (no block would show a procedural
layout's routing on passive terminals); its units drawn by `Layout`'s own
`resistors`, since deleted, at the origin, as it first drew them (a passive
drawn directly, which a procedural layout can't draw; on the row the cells keep
their areas, centred on the axis, and on SKY130 the terminals are the row's, as
large as a via's pad, a drawing change that the user accepted, decision 11 of
proposals/done/procedural_layouts.md); a path around the row for even chains,
which would need an order and a detour where turning the units differently needs
neither; the research program's restriction to odd chains; a notation that names
no unit, labels by net (`vin.t`) and an annotation that straps neighbouring
resistors' terminals on one net (`↔`), as commit 0799d6898 built (it worked
unlike the rest of the notation, the picture showing neither the units nor which
joints were strapped, which the schematic's nets decided; here the `m3` pins
still took four pictures, one for each pair of the legs' parities, as `out`'s
column rises from its joint, whose line the bottom leg's parity decides); layout
cases with DRC and LVS checks of the block's own, which a declared variant with
the spec replaces ("A block is its schematic, bench and spec, and its layout
once drawn").

**The divider's pins are m3, at the cell's edges, which a parent reaches from
outside the cell; its procedural layout draws the same.** A parent must be able
to join the divider, and on SKY130 the block fills every layer, m3 and m4
included, so when it was drawn a parent routed over it nowhere and continued
each pin from outside the cell, on its own layer, as a diagram parent does, an
`m3` column standing on the pin, out of an edge that the pin reaches, to a track
beyond it (`voltage_divider_parent.stk`, which both layouts' tests draw over
their cells). Since step 2 of proposals/done/fill_under_parents.md a parent
routes over it on `m1` to `m5`, its fill giving way (layout_library.md, "A block
carries its own fill, ..."), and the pins at its edges still let one join it
from outside. A pin in the row would have needed a layer left open above it and
a via's pad within it ("A block whose pins a parent lands on draws its pin
columns a via's pad wide, ..."), which no `m1` run at a unit's head holds, 0.23
and 0.14 µm tall. So `vin`'s and `vss`'s pins are `m3` straps
(`to = ["top", "bottom"], pin = True`) from the bottom edge to the top, beside
the row, outside its brackets, so that no metal of theirs stands over a unit, as
the units' moderate match asks the same metal over each; `vin`'s is joined to
the first unit's free terminal, and `vss`'s to the last unit's end, on SKY130 by
`m1` runs and on GF180MCU on `m3` from the heads' landings, the rail fed on `m2`
from a via at its end. `out`'s is an `m3` column from a via on the joint between
the legs to the nearer edge. `m3` is the layer of the supplies' straps, which an
abutting neighbour's continue, and of the pins that other blocks draw to their
edges. The block declares no single edge for them. The straps widen the cell by
0.61 µm on GF180MCU, where they are 0.46 µm wide, and 0.66 µm on SKY130, and the
vias between the chain and the `vin` and `vss` pins move the ratio after layout,
at 2 + 1 by +0.012 % on both PDKs (+0.046 % on SKY130 with 5 µm units; the
block's README, "Layout"); at 2 + 2 the two legs' vias balance.

`voltage_divider_procedural`'s script draws the same pins, for a chain of any
length: `vin`'s strap left of the row and `vss`'s right of it, from edge to
edge, and `out`'s column from a via that parts the joint between the legs to the
edge on the joint's side, the top where the last unit of the top leg is turned
over. Each strap meets its pin's `m3` at a junction, its via up from the chain
standing at the head, not on the strap, so that the order that keeps the strap
beside the row holds its own metal alone, as a diagram's own orders do: a via's
pads at the strap's ends took the 2 + 1 cell 0.43 µm wider on GF180MCU and 0.30
µm on SKY130. On SKY130 the via is at the head, two cuts one above the other. On
GF180MCU every head is left by two landings, the first unit's free head too, and
the vias up to `m3` stand on the first and last heads' bridges, so that the
matched units' heads are landed alike: landing the first and last heads by one
via up to `m3` each, as the diagram does, left 6 route end pads undrawn (DMF.5,
a guideline: its matched group's pads not filled alike) against 2 before, where
the bridges' vias leave 2, and two `m2` lines of `vin` and `vss` at the least
width, the vias' pads beyond a bridge too short to hold them centred, which G13
finds with no partner line to widen alike (3 lines against 1). Its pins in the
row, which it drew until then, no parent could join: on SKY130 `out`'s joint and
`vss`'s wire on `m1` at 0.14 µm, under a via1 cut, and on both PDKs a pin inside
a cell that fills its layers. It takes its cells from 43.49 to 49.15 µm² on
GF180MCU at 2 + 1 (55.87 to 61.53 at 2 + 2) and from 76.75 to 85.44 µm² on
SKY130 (76.73 to 83.62), within the spec's 67 and 93 µm², its ratio, spread and
current staying within their limits after layout, moved in their last digit (the
block's README), and its electromigration ratios as they were.
`voltage_divider_procedural_layout_test` draws the divider's diagram parent from
the cells that the script drew, on both PDKs at both chains, which reaches every
pin from outside the cell and finishes.

*Rejected:* `m1` pins at the units' heads, as the pictures first drew them (no
parent reaches them); keeping them and documenting that a parent can't join them
(a layout of a block that no parent could place); `m2` straps and column (one
cut fewer in the chain's path, +0.033 % and +0.022 % at 2 + 1, and the cell 0.14
and 0.05 µm narrower, against the straps' layer that an abutting neighbour
continues); the straps within the row's brackets (no wider, but each then stood
over its end unit, as only its via, which the lowering puts at the unit's head,
places it); the tap's rail as `vss`'s pin (its two vias, 9.6 Ω on GF180MCU,
stood in the lower leg, 0.14 % of the ratio at 2 + 1); edges declared on the
ports; for the procedural layout, its pins in the row made pad-sized with `m3`
and `m4` left open, as a block could state then, which a parent would land on
from above: on GF180MCU its cells, 4.92 and 6.32 µm wide, are within the fill's
12 µm edge exemption, so a parent could route over them, but on SKY130 the block
would leave its box's m3 and m4 to each parent's fill, and pins of each PDK's
own form would ask each parent two constructions where the diagram's ask one.

**On GF180MCU, each head that the divider's chain leaves is left by two cuts and
the chain runs on `m2`: its stick diagram lands each head once with room for two
cuts (`cuts = "two_x"`), where the pictures left it by two landings, joined over
its label by an overlay on `m2`, and the chain's end heads' by a second on
`m3`.** A diagram's join on a terminal makes one via, whose `cuts` is its room,
so it can't say the pictures' two landings; the one via of two cuts carries what
they carried, its `via1` and `via2` at 0.72 of their limit at 2 + 1. At 125 °C,
across the supply, a head's current falls short of GF180MCU's limits in an `m1`
run from it at its least width, 1.99 of the limit with 5 µm units, and in one
cut where it lands, 1.70 (proposals/done/electromigration.md, steps 7 and 8); a
picture's `width` sized wires from `m2` up, and a via that landed on a terminal
was one cut. So each head was left by two landings, one each side of its label,
a cut of `via1` each, and the chain ran on `m2`, in the pictures and in the
authored construction alike, whose `m2` was `wire_width` wide too. In the
construction, now the procedural layout, an `m1` wire at the least width joins
the last head to the tap's rail, carrying the tap's current alone, as a wire
wider than the rail's 0.38 µm can't land on it, and the first unit's free head,
`vin`'s, is left by two landings too, the vias up to its pins' `m3` on the end
heads' bridges ("The divider's pins are m3, at the cell's edges, ..."). It
orders a head's two landings on `via1`, as an order on `m1` doesn't prove their
cuts apart (framework_feedback.md, "An order's layers can't name a cut layer").
In the pictures, the label stood between them, so an overlay joined them over it
on `m2` (`HEADS2_*_GF180MCUD`); `vin`'s and `vss`'s heads' landings rose to the
straps' `m3`, and a second overlay joined them on `m3` too
(`ENDS2_*_GF180MCUD`): joined on one layer only, the lowering kept the stacks'
pads apart, and a head's 0.81 µm of `m1` didn't hold them. Every wire and cut is
then within its limit, the landings' cuts at 0.72. sky130A keeps its `m1` chain:
its heads, 0.35 µm wide, hold one landing, and its current is within SKY130's
limits, 0.12 of them at worst with its 19 µm units (0.42 with 5 µm units).
*Rejected:* longer units with one landing on each head (one `via1` at its limit
takes 9 µm units, about 69 µm² at 2 + 1, over the 67 µm² that the requirements
allow); a width per net and column, so that the strap's `via2` is a 2 × 2 array
and one overlay does (0.8 µm straps, by their widths about 67.3 µm² at 2 + 2);
`m3` loops in the picture below to join an end head's landings (the lowering
keeps a loop's legs a space from the other landing, which the head doesn't
hold); one overlay, with `m3` feeds from the end heads to tees on the straps
(68.6 µm² at 2 + 2); listing the shortfalls as gaps in Ledare (decision 17 of
proposals/done/electromigration.md: the block can state each fix).

**The divider's units are 6 µm on GF180MCU, for its heads' contacts.** A head
holds one row of contacts across its strip, so a wider strip draws as much more
current as it holds contacts, and only a longer chain lowers a contact's share:
with 6 µm units each contact carries 0.92 of its limit at 125 °C, with 5 µm
units it carried 1.09. The chain then draws 187 µA rather than 224, and its
cells, 1 µm taller, stay within the requirements' area. sky130A's are longer,
for another reason (next entry). *Rejected:* wider strips (as much more current
as contacts); 5.8 µm (0.95 of the limit, for about 1.1 µm² less area); listing
the contacts as a gap in Ledare (the block states the length).

**The divider's units are 19 µm on sky130A, and the even chain's
(`voltage_divider_units2_2`) 14 µm, for SKY130's preferred 100 µA per µm of
`res_high_po`; its use's area there is 93 µm² (lengths decided by the user,
proposals/done/signoff.md, decision 16; area, 2026-11-02).** With 5 µm units the
chains carried 345 and 258 µA per µm at the use's highest supply and low
resistances, 3.5 and 2.6 of what SKY130 prefers, a guideline that the
guideline's check holds (signoff.md, "The current that a PDK prefers in a
resistor is a hazard of its own, ..."). At 19 and 14 µm they carry 97.7 and 98.3
µA per µm, 0.98 of it, at 1.083 of the supply, 90 °C and `ll`, and draw 28.5 and
28.6 µA where they drew 99.6 and 74.2 µA, every expectation met, the ratio after
layout +0.0202 % and +0.0005 % from its target in the 2026-11-02 refresh. Their
former cells, 79.65 and 73.86 µm², used 0.21 µm strip spacing, which broke
licon.2c, npc.5 and poly.9. At 0.48 µm spacing the cells take 92.68 and 90.08
µm². The user set their shared `max_area` to 93 µm² on 2026-11-02, the 2 + 1
cell rounded up, on the same basis as the previous 80 µm². Any change that grows
that cell fails `test_area`, and the limit goes back to the user; 20 µm units
take 96.52 µm². Each chain states its own length, as it carries its own current:
the variant states 14 µm on sky130A beside its units. *Rejected:* listing them
(decided by the user); wider strips (the class's width is the PDK's least, and a
wider strip at the same current per µm is as much longer, so the area grows as
the width's square); one length for both chains (four 19 µm units take 113.43
µm² with 0.48 µm strip spacing, above the 93 µm² limit, while three 14 µm units
carry about 130 µA per µm, above the preferred 100; four 14 µm units have 56 µm
of resistor body, close to three 19 µm units' 57 µm).

**The divider's parameters state its chain's width from `m2` up (`wire_width`),
0.46 µm on GF180MCU, where its wires are no nearer their limit than its heads'
contacts.** A width is a size of a PDK, so a parameter (stick_format.md, "Other
statements"), which `width` gives every net of the chain, as each carries its
current, on sky130A only the nets that its layouts draw from `m2` up. At 0.46 µm
the joints and straps carry 0.83 of their limit, below the contacts' 0.92, which
no width reaches; no use asks for more margin. 0.62 µm is the widest with which
two landings fit beside another net's head. *Rejected:* 0.56 µm, twice the
least, which no requirement asks for (0.68 of the limit, about 1.8 µm² more area
at each chain, 2 + 2's margin on its area 5.9 % rather than 8.6 %); a constant
in the picture (the same on every PDK, and no sweep could vary it); a width per
net and column (above).

**The divider's spec holds its ratio's 3-sigma spread from its units' mismatch,
by Monte Carlo, to a limit of its requirements, on both PDKs, on gf180mcuD
through Ledare's estimate of `poly_high`'s mismatch (decided by the user:
proposals/done/estimates.md, step 2).** It takes 64 samples at the nominal
condition, eight of each PDK's sessions. The units set the ratio, which
`test_ratio` holds within 0.1 % over corners and temperatures without mismatch;
SKY130's models vary res_high_po, and GF's draw no mismatch of ppolyf_u_1k,
which Ledare's estimate fills (pdks_and_tools.md, "Estimates"), so that on both
PDKs a search that shrinks the units meets their spread in what it ranks by. The
spread is relative to the target, as the ratio's error is. No use gives the
divider one, so its limit is the block's own, as its area's and current's are:
on each PDK, a quarter more than the larger of the 95 % bound that its samples
gave when the limit was set and the bound that 64 samples give of Pelgrom's
figure for the ratio's spread, 1.174 times it. The samples' bound is one draw,
which a change that deals them again moves by its sampling error, where an area
or a current is the same in every run; Pelgrom's figure is the arithmetic of
what the netlists deal, taken as the population's. On sky130A this draw fell at
0.89 of it, so a quarter over the draw's bound alone, 4.24 %, would fail a
redraw about one time in ten, where the larger, 4.78 %, fails one about 0.3 % of
the time, and on gf180mcuD, 5.21 %, 0.06 %. The even chain,
`voltage_divider_units2_2`, shares the limits, as it shares the area's and the
current's: a limit is the use's requirement, not a size's, and the variant is
the same use at another chain (the requirements' comments give the figures, and
the README weighs them against Pelgrom's law). *Rejected:* a quarter over the
samples' bound alone (one draw, as above); a quarter over the bound of Pelgrom's
figure alone (it is a model of what the netlists deal, not what the block took,
as its other limits are, and the larger keeps both); a round figure, as 5 % on
both PDKs (no basis that the requirements could state); a limit of its own for
`voltage_divider_units2_2` (a limit is the use's, and at a quarter over its own
bound, 2.97 % on sky130A, a redraw would fail it about 13 % of the time); a
limit from the 0.1 % (the spread is 29 to 36 times it, and by Pelgrom's law a
ratio that held 0.1 % at 3 sigma would take units of more than 1000 times the
area, which no use asks for); a check of the samples' mean within 0.1 % (at 64
samples its 95 % bound is 0.14 % or more from the mean by sampling alone, and
`test_ratio` checks the ratio without mismatch); the test on gf180mcuD alone
(SKY130's models draw the mismatch, and its units' spread is its own).

## Inverter

**On sky130A the inverter's NMOS is 1.3 µm wide and its PMOS 2.1 µm, the
narrowest NMOS of its sweep that leaves its switching threshold more than 15 %
of its window's half inside both ends, before layout and after, as the stress on
the mobility took it past the window's top; gf180mcuD's widths stay, as its
threshold didn't move.** Since each extracted finger's mobility takes its
diffusion's stress (third_party/ngspice/README.md, "Patches"), the threshold
after layout on sky130A rose by about 0.045 of the supply, to 0.653 at sf, 125
°C and 0.9 of the supply, past the window's 0.65, with the NMOS 0.84 µm wide;
the buffer, whose first stage it is, followed, at 0.655. The window's lower end,
at fs, −40 °C and 0.9 of the supply, where the inverter switches near its
threshold voltages, hardly moves with the widths, 0.397 to 0.393 of the supply
before layout, so the widths buy the upper end: at 1.3 µm the threshold is 0.393
to 0.581 before layout and 0.432 to 0.624 after, 17.1 % of the window's half
inside its upper end and 28.6 % inside its lower, the delay after layout 43.6
ps, from 51.9, and the cell 22.3 µm², from 21.0, of 30.5. The buffer's threshold
is 0.393 to 0.580 and 0.431 to 0.623; `inverter_x3`, at its own widths, three
times the earlier ones, passes as it is, 14.9 % inside. gf180mcuD's models leave
the stress out, so its threshold after layout didn't move. *Rejected:* an NMOS a
few percent wider (1.0 µm leaves 5.5 %); a wider one (1.4 µm leaves 21.1 %, a
larger change of the qualified widths); a narrower PMOS alone (2.0 and 1.9 µm
leave 0.646 and 0.648 after layout), or with the NMOS 1.2 µm (16.9 %, two widths
changed); moving the window (the use's).

**The inverter's signal pins reach its top edge, with `vdd`'s strap between
them, and its supplies' pins are straps, not its rails.** Its schematic declares
that a parent joins its input and its output at its top edge, and its diagram
exports each signal column's whole `m3` run as its pin (`pin = True`): the
input's from the bottom edge to the top (`to = ["top", "bottom"]`), left of
`vdd`'s strap, and the output's from its NMOS's drain up to the top edge
(`to = "top"`). At one edge, a chain's pins overlap: the buffer's `mid` wire
joins its first inverter's output to its second's input for the second inverters
that `buffer_layout_test` measures, the range that its docstring gives, on
sky130A with the well tap between the second's rows that inverter_x3 has there
("The inverter draws a well tap between its rows where its parameters ask,
..."). `vdd`'s strap keeps the input's column from running beside the output's:
in the extraction they couple 0.10 fF on sky130A and 0.05 fF on gf180mcuD. The
taps' rails go on to the left and right edges, which keep the boundary rule
(`abut`) so that a parent may abut the cell there. None does yet: the buffer's
row of cells places its stages by the spaces between their shapes, and the
margins cost 0.26 µm of the cell's width on sky130A and 1.26 µm on gf180mcuD,
for the buffer's port, which is to abut them. Each supply has a strap from the
bottom edge to the top, its one pin: a parent's wire lands on every pin of a net
at one height, and the rails of two stages of different sizes stand at different
heights. *Rejected:* the input at the bottom edge and the output at the top (the
input's pin is shorter and the buffer 0.4 to 0.9 % faster after layout, but its
stages' pins overlap only from a second stage 3.0 times as wide as the first on
sky130A and 2.25 times on gf180mcuD, and the input runs beside the output's
column over the NMOS: 0.17 and 0.12 fF, the inverter 0.4 and 0.8 % slower); both
at the bottom (no size joins: the overlap is under the first's NMOS drain, where
`vss`'s and the input's wires already are); both at the top with the input's
column beside the output's (0.29 and 0.24 fF; the inverter 1.8 and 2.0 % and the
buffer 1.2 to 1.5 % slower after layout); the input at the left edge and the
output at the right (a parent's wire joins pins where they overlap in height,
and side pins would stand at each stage's own gates' and drains' heights); the
rails as pins too (the buffer's Python `connect` couldn't join its supplies);
the cell without margins at its sides (abutted, two inverters' straps would
stand 0.07 µm apart on sky130A, where `m3` needs 0.3 µm).

**The inverter draws a well tap between its rows where its parameters ask, which
inverter_x3 does on sky130A, so that its PMOS has a tap on each side.**
inverter_x3's PMOS, 6.3 µm wide on sky130A, is 6.575 µm from its one tap row at
its furthest, beyond sky130A's 6 µm (proposals/done/signoff.md, decision 4), and
the buffer's with it, which places it. Its stick diagram draws a well tap
between the PMOS and the NMOS where the parameters ask (`well`,
`when = well_tap`), its rail landing on `vdd`'s strap; the rail stands between
the rows' gates, which then face each other on no wire, so each row's gates have
their own via and wire to the input's column, which crosses the rail on `m3`, so
that its pin reaches down to the NMOS's gates as without the tap ("The
inverter's layout is its stick diagram, ...", below). inverter_x3's PMOS is then
3.715 µm from its taps, 0.62 of 6 µm. As its picture drew it when this was
decided, the cell was 0.525 µm taller, 29.76 µm² rather than 28.44 (4.7 %), the
buffer's 61.18 µm² rather than 58.46, and after layout inverter_x3's delay 0.6 %
longer, the buffer's slower edge 1.1 %, and its cycle took 0.3 % more energy.
The choice is a field of `InverterParameters`, `well_tap_between_rows`, which
the inverter exposes to variants in other packages and inverter_x3 sets on
sky130A alone (All blocks, "Where one construction draws a block on both PDKs,
..."): it is the parent's, by its use's PDK and the stage's widths, and the
layout doesn't take it from the descriptor's tap distance, which that entry
rejects. inverter_x3 stays a variant of the inverter: a parameter that chooses
an arrangement of the block's own layout for the consumer that needs it, as the
StrongARM's stated `pins` do, makes a variant, not another block
(layout_library.md, "A child's layout never depends on its parent, ...";
schematics.md, "A block at other sizes, or for another use, is a variant of it,
..."). The well tap doesn't change the circuit, whose hash names the cell, so
one cell can't place the inverter at one size both with it and without: a buffer
whose second stage has the first's widths and the well tap fails to finish, with
two cells of one name (`buffer_layout_test`). With it the buffer's stages join
over the whole range of second stages that the inverter draws: from 0.35 times
the first's widths up to 4.4 times on sky130A, its first stage's NMOS 1.3 µm
wide ("On sky130A the inverter's NMOS is 1.3 µm wide ...", above), where from
4.45 times the rows' reach rule (rows.md, "As a lowering spreads the rows, ...")
refuses the stage at sky130A's 6 µm, and from 0.6 up to 7.8 times on gf180mcuD,
at its 20 µm: both signal pins export their whole `m3` columns (`a_pin` from
bottom to top, `y_pin` from the NMOS's drain to the top edge,
`to = "top", pin = True`), so the buffer's straight `m4` joins meet across sizes
whatever height either stage takes — wide second stages, where once at the
input's pin at the top edge alone they met only up to 4.3 and 5.5 times (and
with the NMOS 0.84 µm wide up to 5.1 times), and narrow step-down second stages
on sky130A (`0.35` to `0.45` times with the well tap), where tighter per-layer
lane and order spacing (proposals/done/frame_fill.md, step 14) shrank the
shorter stage below the first's PMOS drain. *Rejected:* extending `y_pin` to the
bottom edge too (`to = ["top", "bottom"], pin = True`, which widens gf180mcuD's
inverter and `inverter_x3` by 120 nm and buffer by 240 nm); splitting
`buffer.stk` into two `align = "top"` frames with inter-frame `m3` columns
(widens nominal buffer by 505 to 970 nm, or step-down buffers by 1.5 to 2.4 µm
if gated); narrowing sky130A's range to 0.5 times; the input's column from the
via above the well tap (its pin then starts above the tap row, and the stages
join only up to 3.55 times); the PMOS folded into two fingers, which needs no
tap row (another circuit, which moves the buffer's spec before layout too, and
`ROUTING` doesn't take it: the drains' contacts no longer stand in one column);
a bound on `wp` in the layout that chose the picture (a figure of one PDK's in a
layout that draws both, which a parent couldn't override).

**The inverter's layout is its stick diagram, `inverter.stk`, which shares one
via between its two rows' gates, and with the well tap gives each row's gates a
wire of its own.** It is written from its two pictures, `ROUTING` and
`WELL_TAP`, and held to them by `stick_pictures_test` before it became the
layout (proposals/done/stick_blocks.md, step 5). Two of the pictures'
constructions needed Stick to say more: the layers left open for the buffer's
wires over it, `m3` and `m4`, by a statement that the diagram made until a
parent routed over any block on `m1` to `m5`
(proposals/done/fill_under_parents.md, step 3), when the inverter's GDS gained
its marks there; and the one via between the rows on which both rows' gates
join, which their gate straps, facing each other on `a`'s wire, share
(routing.md, "Two rows' contacts, or two rows' gate straps, that face each other
on one wire are joined as the construction catalogue offers, ..."); without the
second, a track for each row's gates made gf180mcuD's cells 0.295 µm taller,
inverter_x3's 95.9 % of its area limit. Two it can't say: `WELL_TAP`'s `m2` link
from the PMOS's gates across the tap's rail, which a diagram can't write beside
the gates' via of an `m2` wire, so the PMOS's gates take a wire of their own to
the input's column, on sky130A a second single via2 of `a`'s; and the brackets
that stood the input's column and `vdd`'s strap beyond `vdd`'s tap but within
the transistor rows and `vss`'s tap, where the rows place both taps' ends at one
place and the NMOS's within them, so the input's column and `vss`'s strap stand
beyond every row's end, and `vdd`'s strap within them on gf180mcuD, where the
picture's stood 0.185 µm within its rail's end, and beyond them on sky130A, its
column written for each PDK under `when`. The cells: on gf180mcuD 3.845 × 7.44
µm, 28.61 µm² (+3.8 %, 0.14 µm wider), and inverter_x3's 50.82 µm², 87.8 % of
its 57.875 µm² limit, against the picture's 92.7 %, as the lowering draws them
since it keeps the room of DMF.5's end pads (at the port, 27.97 and 54.44 µm²);
on sky130A 18.50 µm² (−17 %) and 31.20 µm² (−9.5 %, 87.9 % of 35.5 µm², against
97.2 %), its pin columns a via's pad wide since commit 65b6f54fb (at the port,
18.36 and 30.96 µm²). The single cuts that the parameters stated are the
diagram's `single_cuts`: on gf180mcuD the lowering keeps `vdd`'s one cut
unstated too, and on sky130A inverter_x3's second cuts would cost its cell 3.2 %
for `vdd`'s and 3.5 % for `a`'s. The spec after layout moved by at most about
1.1 % at the port (sky130A's energy budget, 79.4 % to 80.3 % of its limit); on
gf180mcuD, `y`'s two cuts at each drain contested their pads' room there
(DMF.5's route end pads, already Not OK, and the relaxed cut enclosure, G13, Not
OK, 8 cuts each), the end pads' room that the lowering keeps since commit
f52b666f5, where G13 is OK. *Rejected:* a track for each row's gates (above);
two cuts along x at `y`'s vias, or single cuts there, which the README weighs
("End pads"), as the port changes no technique of the picture's.

## Buffer

**The buffer's layout is its stick diagram, `buffer.stk`: its stages in a row of
cells under five `m4` tracks, its ports' from edge to edge, with `mid`'s track
on top where the second stage's NMOS and PMOS widths together are no more than
the first's, and third, below `y`'s and `vdd`'s, where they are more.** A track
keeps its written order (stick_format.md, "What the order binds"), and each wire
stands where every pin that it lands on reaches: `vdd`'s below the shorter
stage's top, `y`'s on the second stage's output pin, along its `m3` column from
its NMOS's drain up, and `mid`'s on the first's output pin and the second's
input pin ("The inverter's signal pins reach its top edge, ..."). Where the
second stage is the taller, `y`'s wire goes above the first's top, over `vdd`'s;
where it is the shorter, its top stands below the first's output pin's lowest
via plus a track's pitch, so `mid`'s wire goes on top and `y`'s and `vdd`'s
within the second's height. A diagram reads no child's height, so the condition
is a selection rule on the widths, not the geometry: over the range of second
stages that the buffer draws, on a grid of 0.05 times the first's widths,
measured in scratch code at this change: `mid` on top draws from the narrowest
up to 2.3 times on sky130A and 2.85 on gf180mcuD, and `y` on top from 0.75 times
on sky130A up to the widest, and over the whole range on gf180mcuD, so the two
overlap around the first's widths, where the rule switches. `buffer_layout_test`
draws the range's ends and checks the order at the tie, just past it, and at
2.35 times on sky130A, where `mid` on top draws nothing, so that a switch moved
out of the overlap fails it. *Rejected:* one order: the proposal's, `vdd` on
top, draws only from 0.75 to 2.3 times on sky130A and up to 2.95 on gf180mcuD,
so not the buffer's own second stage there, 3 times, whose `vdd` wire, below the
first stage's top, and `y` wire, on the second's output pin, can't stand a pitch
apart in that order; `y` on top fails below 0.75 times on sky130A, and `mid` on
top from 2.35 on sky130A and 2.9 on gf180mcuD; the ports' tracks on `m5` (no
order with the `m4` tracks, but two vias on each pin, and `m5` over cells that
would then have had to leave it open); keeping Python's `connect`, which
searched each net's height (proposals/done/stick_hierarchy.md, step 7, a
parent's wires the lowering's).

## Power switch

**The power switch has a well tap beyond each row's gates, on both PDKs, which
holds every diffusion within sky130A's 6 µm of a tap, and a column of `vdd` of
its own, W, on `m4` at its least, joins them to the rail between the rows.**
sky130A holds blocks to 6 µm (proposals/done/signoff.md, decision 4), which the
switch's rows, either side of the tap between them, `mid`, didn't meet: each
row's gate side was 7.48 µm from it, as the fingers are 5 µm wide and the
channel of `vvdd`'s track between each row and the rail, which the routing
needs, keeps the row 1.68 µm from it. A tap row beyond each row's gates,
`vdd_upper` and `vdd_lower`, the fewest, one a row, holds every point within
4.15 µm, 0.69 of 6 µm. W stands beside `vdd`'s column V, away from `sleep`'s
column G, and lands on all three rails; it carries no current, so it is on `m4`,
which the width, on `m2` and `m3`, leaves out (routing.md, "A width is a
statement on nets, ..."), while V's landing on `mid` keeps its arrays of cuts.
One picture drew both PDKs, as one diagram does since ("The power switch's
layout is its stick diagram, ...", below), so gf180mcuD, whose 20 µm `mid` met
(7.43 µm), has the two tap rows as well ("Where one construction draws a block
on both PDKs, its tap rows go on both, ...", the user's decision of 2026-10-30
for this block): its worst is 4.13 µm, and its cell 1.62 µm taller, 423 rather
than 384 µm² (10.1 %), where sky130A's is 1.52 µm taller, 544 rather than 497
µm² (9.4 %), both within their limits. The spec after layout moves within its
last digits, but on gf180mcuD the switch at 300 µm with its wires at their least
no longer passes its drop (29.9 of 29.7 mV; the block's README, "Widths").
*Rejected:* a picture per PDK, the tap rows on sky130A alone, which would keep
gf180mcuD's 384 µm² and its 300 µm alternative, for a second picture of the same
rows and routing, every later edit made twice and explain's comparison of the
PDKs filled with their differences, where the 10 % leaves gf180mcuD 12 % of its
area limit (that entry); a second picture that a parameter chooses on sky130A,
as the inverter's was (that entry): the inverter keeps its plain construction
for its own sizes, which need no tap row between its rows, but every size and
use of the switch needs these tap rows on sky130A, so the plain picture would be
there only for gf180mcuD's area, the picture per PDK above under another name; W
on `m3` at the net's width, 1.5 µm, as this entry first had it (its ends the
cell's top and bottom edges: 0.97 µm of sky130A's height and 0.82 µm of
gf180mcuD's, 23 and 20 µm² more than on `m4`, where its landings' pads on `m3`
still set 0.22 µm of sky130A's); V going on down to land on all three rails (its
landings stood beside G's via to each row's gate contact, which held the tap row
15 nm further from the row than sky130A's 6 µm let the lowering move it, so the
cell didn't draw; at 15 µm it was 0.40 µm taller than with W on `m3`, 0.85 µm on
gf180mcuD).

**The power switch's layout is its stick diagram, which ties its substrate to
`vss` with a row of the substrate's taps above its rows, `vss_tie`, and lands
vvdd's column O wherever the lowering puts it among each row's drains.**
`power_switch.stk`, which its BUILD names (`layout = "power_switch.stk"`), is
one diagram for both PDKs, transcribed from the picture and held to it by
framework_tests' `stick_pictures_test` before the port (proposals/
stick_blocks.md, step 5). Its transistors are PMOS alone, so no row of theirs
ties the substrate, which `vss`, a ground port that no device's terminal is on,
names: the picture's layout drew a substrate tap left of the rows after its
routing (`layout.substrate_tap`), which a diagram, drawing nothing after the
lowering, can't, so its tie is a rail of `vss`, a tap row of no transistor's
bulk, which the rows place as the substrate's (rows.md, "Taps are rows. ..."),
its rail `vss`'s pin. It costs a row's height where the tap cost a column's
width: 416.7 µm² on gf180mcuD and 503.1 on sky130A, where the picture drew 451.6
and 537.1. O lands among the drains' contacts, where the picture stood it on
each row's last: a diagram names one contact of a set only as a part of a
half's, and `MP` has no `|`. The lowering lands it in the middle of the right
half, which feeds each track from both sides: `vvdd`'s tracks on `m2` carry
0.287 of their electromigration limit on gf180mcuD rather than 0.382, and the
drop after layout falls by 0.09 mV, while O's run to its pin carries the whole
current wherever it lands, at 0.797 of its limit as before. Its checks and its
spec pass with the same shortfalls; gf180mcuD's sign-off rates G13's relaxed cut
enclosure and DMF.5's route end pads lower, landings that the lowering left
without a pad (the block's README, "The diagram against the picture"). The
layout module's single cuts at the drains' tracks' ends, at least wire width on
sky130A, aren't stated: drawn there, the diagram's lowering lands two cuts at
every connection. *Rejected:* a ring of the substrate's taps around a ring of
the well's, which a diagram could say before the tie (638.5 µm² on gf180mcuD,
past its 481 µm² limit); the tie drawn after the lowering (rows.md, "Taps are
rows. ..."); keeping the picture until Stick could land O on the last contact
(two clients of the lowering for one block, for a place that the spec doesn't
reward, its drop smaller with O in the middle).

## Buck stage

**The buck stage's switches are core devices, and MP's voltages past their
figures, by MN's body diode's drop below vss in each dead time, are listed on
both PDKs (the user's decision on the block's first part, 2026-11-06).** While
both switches are off the inductor's current pulls `lx` below vss until MN's
diode carries it, so MP's drain-source and gate-drain voltages are the supply
and the diode's drop: on gf180mcuD 4.31 V at 1.1 of the supply, 1.19 of
GF180MCU's 3.63 V, for about 5 % of each period, which GF180MCU gives no
transient figure for; on sky130A past the models' range, as its forward bias is.
Its reason in `blocks/buck_stage/buck_stage_exceptions.txtpb` states the cause
and the measurement (the block's README, "Beyond the drain-source figure").
*Rejected:* the 6 V devices, which the rows can't draw yet, a step of its own; a
lower supply (the peak is the supply and the diode's drop, so about 2.85 V, no
longer the core supply that the converter is from); a transient figure of the
block's own (no source to base one on).

**The buck stage's layout is its stick diagram, which draws MP's rows over MN's
row in its guard ring, in a second ring where its parameters ask
(`second_ring`), and stands MN's drains' track between its row and MP's.**
`buck_stage.stk`, which its BUILD names (`layout = "buck_stage.stk"`), is one
diagram for both PDKs: on gf180mcuD `finish` requires a second ring around the
stated junction's ring, and sky130A's deck refuses an n-well around the
substrate's ring (nwell.6), so the second ring's rails are a PDK's, under
`when = second_ring` ("Where one construction draws a block on both PDKs, ...",
above), and MP's rows need none of it. A rail's `ring` names the ring by its top
rail, so the guard ring is `ringtop` and the second `outer_top`, which the guard
rings' check and the block's exceptions file name. IO.1 (b) holds PMOS diffusion
within 15 um of a marked NCOMP to 2 um of an n-well tap's contact, which MP's 5
um fingers beside their tracks can't meet, so MN's 8 um `lx` track, which its
pin's current needs, stands on the side of MP and keeps MP beyond the 15 um:
5009 um^2 on gf180mcuD, where the track below MN's row and a 10 um gap stated in
its place drew 5548 um^2, in a sweep of the picture at MP's 0.30 um. The diagram
states the guard ring's vss landing left of the outer ring's vdd landing on `m2`
and `m3`, `left_to_right(ring_landing, outer_landing)` under `second_ring`, the
order that the picture's layout stated beside it (there also on `via2`, which a
landing's `m2` and `m3` pads hold): the written order doesn't bind two columns
whose heights don't overlap, and with W's landing left of S's, vss's `m1` rail
carries 1.03 of its electromigration limit on gf180mcuD. The port from the
picture (proposals/done/stick_blocks.md, step 5) drew a cell 3.8 % smaller on
gf180mcuD and 0.7 % on sky130A (4764 against 4953 um^2, 2529 against 2546;
gf180mcuD's 4768 um^2 since the lowering keeps the room of DMF.5's end pads), as
the lowering packs the rows' channels tighter where the diagram binds less than
the picture's drawing did, with the same shortfalls listed, and its spec passes
after layout on both PDKs; gf180mcuD's sign-off rates DMF.5's route end pads Not
OK, 12 landings without a pad, which the picture's drawing had none of. Its MR
gives the tables. *Rejected:* a diagram per PDK (MP's rows twice); narrower MP
fingers between taps on both sides (the tracks beside the rows keep the taps
beyond 2 um); the keep-out as a stated gap (the 11 % above); keeping the picture
until every block can port (two clients of the lowering for one block).

**On sky130A the buck stage's MP is 2200 µm, in 550 fingers of 4 µm, the least
swept that leaves 10 % of the high side's drop limit after layout within the
area's limit (the user's decision, 2026-11-20).** At 1800 µm the drop left 10 %
until the models gained the diffusion's stress (commit a2f888119, commit
b9e1813c8), which left it 2 %, the cell unchanged. A sweep of MP from 1800 to
2600 µm measured the trade: the extracted wiring adds about 16 mV whatever MP's
size, half of the 32.4 mV limit, so each 200 µm more buys 1.7 to 0.9 mV for
about 277 µm², 8.7 % of the area's limit. At 2200 µm the drop is at 88.4 % of
its limit, the cell at 96.9 % of its limit and the energy at 80.5 % of its own;
gf180mcuD's MP, whose drop leaves 11.6 %, stays at 900 µm. *Rejected:* 2400 µm,
which leaves 15 % and fails the area's limit; raising the area's limit, the
cell's when it was set with a quarter more, for a margin that no use asks for;
wider wiring, which the rows' reach to their tap and the arrays of `via2` hold
at 1.5 µm (the block's README, "Sizes" and "Electromigration").

## Deferred

- **Names for the StrongARM's internal nodes.** Its drawing doesn't label them,
  so they are `M1.d` and `M10.d`, which is what reports and probes call them.
