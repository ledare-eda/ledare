<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions

## Required decisions

- **Keep the framework reusable.** Ledare works with blocks in other projects
  and takes process-specific behavior from pinned PDK data. A block depends on
  each child's declared target, with its own parameters, requirements, checks
  and fixed pins. See [Language and formats](#language-and-formats),
  [Schematics and circuits](#schematics-and-circuits), [PDKs](#pdks-and-tools)
  and [Layout](#layout).
- **Keep changes reproducible.** Block code is side-effect-free, simulation is
  declared before checks run, and tools and PDKs are pinned. Check reports are
  explicit build outputs. Render tables from those outputs outside the source
  tree. See [Specs and simulation](#specs-and-simulation).
- **Keep design choices, requirements and exceptions explicit.** A sweep varies
  parameters against fixed requirements. Give figures units and dimensions
  through `ledare.Quantity`. Use `ledare.Length` and `ledare.Ratio` for exact
  layout sizes. The schematic declares intent and the layout states how it meets
  it. Keep matching intent at the level the design requires when a layout falls
  short. Passing simulation cannot waive a declared intent or physical check. A
  target records accepted shortfalls and opt-outs with reasons in its exceptions
  file. A layout must pass LVS before post-layout simulation. See
  [Schematics and circuits](#schematics-and-circuits),
  [Specs and simulation](#specs-and-simulation) and [Sign-off](#sign-off).
- **Preserve layout behavior unless the change intends to alter it.** Authored
  layouts specify topology, layers and local order. Lowering draws within the
  declared freedoms. Preserve golden hashes when drawing should stay the same
  and account for intended changes when updating them. See [Layout](#layout).

## What to read for a change

[Design principles](design_principles.md) gives questions for reviewing a new
abstraction, especially one that crosses block boundaries or representations.

[AGENTS.md](../../AGENTS.md#before-changing-ledare) explains how to select
entries. Use the rows that apply to the change. Links to long sections identify
where to look for the governing decisions.

| Kind of change | Guide | Where to find decisions |
| -- | -- | -- |
| Add a block, change parameters or requirements, or declare a variant | [Writing a block](../writing_a_block.md) | [All blocks](decisions/blocks.md#all-blocks), [Requirements](decisions/specs.md#requirements), [Quantities and units](decisions/specs.md#quantities-and-units) |
| Write or edit a drawn schematic (`.schi`) | [Drawn schematics](../schematic_format.md), [Symbols](../schematic_symbols.md) | [Drawn schematics' files](decisions/schematics.md#drawn-schematics-files), [BUILD schematic](decisions/blocks.md#block-schematic) |
| Write or edit a schematic script (`.schi.star`) | [Schematic scripts](../schematic_scripts.md) | [Scripts](decisions/schematics.md#scripts), [BUILD schematic](decisions/blocks.md#block-schematic) |
| Declare symmetry, matching or coupling intent | [Intents](../intents.md) | [Intents](decisions/schematics.md#intents), [Symmetry and matching](decisions/schematics.md#symmetry-and-matching), [Sign-off](decisions/signoff.md) for the corresponding checks |
| Change the circuit format or netlister | [Drawn schematics](../schematic_format.md) where applicable | [Circuits and drawings](decisions/schematics.md#circuits-and-drawings), [Netlists](decisions/netlists_and_simulation.md#netlists), [ngspice netlists](../../ledare/toolbox/ngspice/docs/decisions.md#netlists) |
| Change the simulator, solver kernel or mismatch | [Simulations](../simulations.md), [Simulation pool internals](simulations.md) | [The simulator](decisions/netlists_and_simulation.md#the-simulator), [ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md), [Worker budgets](decisions/netlists_and_simulation.md#in-process-worker-budgets) |
| Write a bench or spec | [Bench and spec format](../bench_format.md), [Simulations](../simulations.md) | [Bench and spec formats](decisions/specs.md#the-format-of-benches-and-specs), [Expectations](decisions/specs.md#expectations), [Spec hooks](decisions/specs.md#hooks-dc-states-and-activities) |
| Write a measurement type | [Measurement types](../measurement_types.md), [API allowlist tests](simulations.md#measurement-api-boundary-tests) | [Measurement types](decisions/specs.md#measurement-types), [Benches](decisions/specs.md#benches) |
| Change simulation planning, pools or caching | [Simulations](../simulations.md), [Simulation pool internals](simulations.md) | [Bazel measurements](decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel), [ngspice compile and solve programs](../../ledare/toolbox/ngspice/docs/decisions.md#compile-program-and-solve-program), [The runner](decisions/specs.md#the-runner) |
| Place passives or child blocks, or change cells and pins | [Layout](../layout.md), [Layout internals](layout.md) | [Passives](decisions/layout_library.md#resistors-capacitors-and-diodes), [Hierarchy and pins](decisions/layout_library.md#hierarchy-and-pins), [Composition](decisions/layout_library.md#composition) |
| Edit a block's stick diagram (`.stk`) or cut it into subcells | [Stick format](../stick_format.md), [Drawing a block](../layout.md#drawing-a-block-from-its-stick-diagram), [Subcells](../layout.md#subcells), [Searching for a better track order](layout.md#searching-for-a-better-track-order) | [Stick diagrams](decisions/routing.md#stick-diagrams) for the authored constructs being edited, [BUILD layout and subcells](decisions/blocks.md#block-layout) |
| Change the Stick format, front end, expansion or build actions | [Stick format](../stick_format.md), [Drawing a block](../layout.md#drawing-a-block-from-its-stick-diagram), [Searching for a better track order](layout.md#searching-for-a-better-track-order) | [Stick diagrams](decisions/routing.md#stick-diagrams) for the stages being changed, [Routing on placed terminals](decisions/routing.md#routing-on-placed-terminals) for the IR contract |
| Write or edit a procedural layout (`.stk.star`) | [Procedural layouts](../procedural_layouts.md) | [Procedural layouts](decisions/routing.md#procedural-layouts) for the authored constructs, [BUILD layout](decisions/blocks.md#block-layout) |
| Change the procedural layout format, host or build actions | [Procedural layouts](../procedural_layouts.md) | [Procedural layouts](decisions/routing.md#procedural-layouts) for the stages being changed, [Routing on placed terminals](decisions/routing.md#routing-on-placed-terminals) for the IR contract |
| Change native rows, frames, fingers, taps or dummies | [Rows](../layout.md#rows), [Layout internals](layout.md) | [Native rows and frames](decisions/routing.md#native-rows-and-frames), [Rows' placement](decisions/rows.md#rows) |
| Change the lowering or the draw program's lowering calls | [Lowering](../lowering.md), [Lowering internals](lowering.md) | [Routing on placed terminals](decisions/routing.md#routing-on-placed-terminals), [The lowering](decisions/routing.md#the-lowering) |
| Review layout technique coverage or roadmap gaps | [Layout coverage](../layout_coverage.md), [Layout coverage review notes](layout_coverage.md) | [Techniques](decisions/layout_library.md#techniques) |
| Change DRC, LVS, extraction, matching or another layout check in Ledare | [Layout checks](../layout.md#checks) | [Sign-off](decisions/signoff.md) for the check and [report contract](decisions/signoff.md#reports-and-their-tests) |
| Explore parameters with a sweep | [Sweeps](../sweeps.md) | [Sweeps](decisions/specs.md#sweeps) |
| Change sign-off or qualification tables, reported areas, or their renderer | [Rendering the tables](../writing_a_block.md#rendering-the-tables), [Sign-off tables](../writing_a_block.md#sign-off-tables), [Qualification tables](../writing_a_block.md#qualification-tables) | [Sign-off table](decisions/signoff.md#the-sign-off-table), [Qualification tables](decisions/specs.md#qualification-tables) |
| Change GDS reading or writing | [Layout](../layout.md) | [GDS and rendering](decisions/layout_library.md#gds-and-rendering) |
| Change a view or its renderer | The guide for the artifact, such as [Looking at a layout](../writing_a_block.md#looking-at-a-layout) or [The interactive schematic view](../schematic_format.md#the-interactive-view) | As applicable, [GDS and rendering](decisions/layout_library.md#gds-and-rendering), [Drawn schematics' files](decisions/schematics.md#drawn-schematics-files), [All blocks](decisions/blocks.md#all-blocks) for block views, [The runner](decisions/specs.md#the-runner) for bench and verification views, or [The sign-off table](decisions/signoff.md#the-sign-off-table) for the sign-off view |
| Change PDK descriptors or EDA tooling | [Adding a PDK](layout.md#adding-a-pdk) | [PDKs and tools](decisions/pdks_and_tools.md) |
| Change a block macro or a layout golden | [BUILD](../writing_a_block.md#build), [Changing what layout code draws](../layout.md#changing-what-layout-code-draws), [Internal golden suites](layout.md#internal-golden-suites-and-repo-block-updates) | [All blocks](decisions/blocks.md#all-blocks), [Golden tests](decisions/layout_library.md#golden-tests) |
| Other changes | The guide for the area | [Decision areas](#decision-areas) |

## Decision areas

- [Blocks](decisions/blocks.md) covers block macros, parameters, variants,
  framework test placement and individual block designs.
- [Schematics](decisions/schematics.md) covers circuits, schematic formats,
  scripts, intents and the schematic view.
- [Specs](decisions/specs.md) covers requirements, benches, measurements,
  checks, the runner, sweeps and qualification.
- [Netlists and simulation](decisions/netlists_and_simulation.md) covers
  external SPICE and extraction netlists, probes, Arrow waveforms, vector names,
  Bazel simulation pools, the in-process Rust driver, worker budgets and test
  sizes; the toolbox's ngspice simulator keeps its own decisions (netlisting,
  model copies, model bins, decks, mismatch, compile program, stage grouping,
  model sets and solve program) in
  [ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md).
- [Layout library](decisions/layout_library.md) covers cells, passives,
  hierarchy, pins, GDS, rendering and golden tests.
- [Routing](decisions/routing.md) covers the routing IR, lowering, native rows
  and frames, Stick and procedural layouts.
- [Rows](decisions/rows.md) covers row placement, fingers, wells, taps and
  dummies.
- [Sign-off](decisions/signoff.md) covers extraction, DRC, LVS, sign-off checks,
  exceptions, reports and tables.
- [PDKs and tools](decisions/pdks_and_tools.md) covers descriptors, estimates,
  rule coverage, toolchains and tool execution.

The cross-area reference starts at
[Language and formats](#language-and-formats). Its entries link to the full
decisions, including their rationale and rejected alternatives.

## Language and formats

**Ledare's reusable framework logic and tools live in `ledare`; `blocks`
contains example block implementations and their project configuration.** The
library must work with blocks in other projects. Each PDK is a top-level
Apache-2.0 package of its own, `pdks/<pdk>`, declaring a `ledare_pdk` target
returning `PdkInfo`, which `ledare` depends on only from tests and `testonly`
targets ([PDKs](decisions/pdks_and_tools.md#pdks)). The tools that a PDK may use
are the toolbox, `ledare/toolbox/<tool>`, which the framework's packages depend
on only from tests and `testonly` targets, with no exception since step 6 of
proposals/done/pdk_packages.md gave the symmetry calibration the PDK's compile
program ([PDKs](decisions/pdks_and_tools.md#pdks), "Ledare's non-test code names
no PDK or PDK package, ..."): the layout tools (`extraction`, `lvs`, `fill`),
the sign-off checks' programs (`signoff`), and the ngspice simulator (`ngspice`:
its compile program — deck compiler and stage grouping — and solve program, the
solver kernel, plus the rules that copy a PDK's models and extract model bins,
whose own decisions live in
[ledare/toolbox/ngspice/docs/decisions.md](../../ledare/toolbox/ngspice/docs/decisions.md)).
The simulator's configuration, `ledare.toolbox.ngspice.Simulation`, is a file of
each PDK's own, `<pdk>_simulation.txtpb`, in the ngspice simulator's own format,
which no framework code reads, so that an edit of it reruns no drawing, DRC or
fill ([PDKs](decisions/pdks_and_tools.md#pdks), "`Simulation` is the ngspice
simulator's own format"). The cards' facts that it shares with extraction and
LVS, how the PDK's devices are written as cards and the netlists' unit of
length, are a toolbox file of their own, `ledare.toolbox.spice.CardFormat`,
which the simulator's compile program reads beside the configuration and the
extraction and LVS tools take as `spice_card_format`, so a layout-only PDK still
extracts and checks LVS; `ledare_pdk` refuses two such files, and a simulator
without one beside tools that take one (the same, "The cards' facts that
extraction, LVS and a SPICE simulator share are a toolbox configuration of their
own"). The DRC package lives in `third_party/drc/` and depends on no circuit or
framework package, nor names any of its users, Ledare included; its runner names
no PDK either, taking each PDK's `drc_config` as input. Ledare's DRC runner
alias, report adapter, `drc_tool` macro and the DRC tool's judge configuration
(`drc_judge_config`, `DrcJudgeConfig`) live in `ledare/toolbox/drc` and
`ledare/signoff/drc`, while `DrcReport` and `drc_actions` stay in the framework.
Each toolbox tool reads its PDK's answers from its own configuration, which the
PDK's package declares with the tool's macro, and no tool or reader loads a
PDK's whole set of answers: the sign-off catalogue, its reflection and the
answers sets that filled it went in step 2's 2.18 of
proposals/done/pdk_packages.md, the matching invariant's figures going to a
configuration of the framework's on `ledare_pdk.matching`
(`ledare_matching_config`), as matching is Ledare's invariant on every PDK, not
a check that a PDK lists ([PDKs](decisions/pdks_and_tools.md#sign-off), "A
sign-off answer is in a file that only its readers load, ..."). Internal
framework targets default to `//ledare:internal`, while the public
block-authoring, measurement, formatting, and tool surface is explicitly
`//visibility:public`. `ledare_block` and `ledare_variant` are symbolic macros,
with typed attributes, whose every target states its visibility, with the
calling package, and is visible to //ledare, which defines them.
[Details](decisions/blocks.md#all-blocks).

**Ledare is a Bazel module that other projects use, so none of its tools, rules,
macros, visibility or checks names or requires this repository's conventions
(its `scratch/`, `//blocks/...`, `.bazelrc` or CI), which its docs may use in
examples.** `project_template/` holds what an adopting project sets: a setting
that Ledare's module needs to load, marked required, and any other, which Ledare
works without, at worst without what it buys. Targets declare their Python
version and Rust edition instead of depending on the consuming project's
language defaults. [Details](decisions/blocks.md#all-blocks), "Ledare is a Bazel
module that other projects use, ...";
[toolchains](decisions/pdks_and_tools.md#tools).

**Python for block code, but a schematic or a layout in code is a Starlark
script, and a drawn schematic, a bench and a spec are data.** Measurement types
are Python; tools that work only on protos may use another language. A block's
layout is never Python: it is its stick diagram or its procedural layout. A
schematic in code is a script, `<block>.schi.star`, which a Rust host evaluates
in a build action, and a drawn schematic a file, `<block>.schi`, which a Rust
front end reads in one; a layout in code is a procedural layout, a script,
`<block>.stk.star`, which a Rust host evaluates in a build action, writing the
layout's IR, which the drawing step lowers as it lowers a stick diagram's;
Python that builds a block's schematic reads the generator file that the block's
rule writes, through one loader, and the build writes no Python module of a
block; a block's code makes no generator in Python, which the guides teach and
no check enforces. A block's bench and spec are files in the format of benches
and specs (`<block>.bench`, `<spec>.spec`), which the runner, in Rust, reads and
checks, and checks the block against, each type's program answering its calls;
Ledare has no Python bench or spec, its own fixtures' included, and the sign-off
checks' own measurements and pools are their Rust planners', no bench API for
blocks. A block's stick diagram is no Python either: a `.stk` file, which people
and agents read and write and Stick's front end, in Rust, types and checks. A
drawn schematic's file, a diagram, a bench and a spec are written in Python's
syntax, with none of Python's meaning. Measurement types stay a user-facing
Python API, which a user writes without compiling code. The framework takes on
part of a measurement only for a reason of that measurement's own, not to make a
type's Python smaller: a loop's break runs both injections in one simulation,
and Tian's combination of them is exact arithmetic beside the cut, tested once
in Rust, so the framework returns T and BrokenLoopGain's Python turns it into
figures. [Details](decisions/blocks.md#all-blocks);
[measurement types](decisions/specs.md#measurement-types), "A measurement type
is a program of its own, ..."; [scripts](decisions/schematics.md#scripts), "A
schematic in code is a script, ...", "Python reads a block's generator from its
generator file, ..." and "A block's code makes no generator in code, ...";
[drawn schematics' files](decisions/schematics.md#drawn-schematics-files);
[benches and specs](decisions/specs.md#the-format-of-benches-and-specs), "A
block's bench and spec are data, ...";
[the runner](decisions/specs.md#the-runner);
[stick diagrams](decisions/routing.md#stick-diagrams);
[procedural layouts](decisions/routing.md#procedural-layouts).

**What an authored file names of a circuit says its kind,** `net("tail")`,
`term("M1.d")`, `part("M1")`, so that a reviewer needs no word's signature to
tell what a name is of. Schematics, benches, specs, looks, stick diagrams and
layout scripts are written so
([the proposal](../proposals/done/explicit_references.md)).
[Details](decisions/schematics.md#scripts), "What a schematic names of its
circuit is a reference that says its kind, ...";
[stick diagrams](decisions/routing.md#stick-diagrams), "A diagram names what its
block's circuit names by a reference that says its kind, ..." and "A script
names what its block's schematic names by the diagram's words, ...".

**Strict scope, enforced by the build.** Block code has no side effects, and
generators never simulate: simulation is declared to the framework, and sizing
searches live outside block code. A purity test (an import allowlist, which
admits no layout module, as a block's layout is never Python, and banned calls)
and ty enforce it. A schematic script's purity is its host's, which gives it no
file, clock or environment, so it has no purity test, nor has a procedural
layout, whose host gives it no more, nor a drawn schematic's file, data that
calls nothing. [Details](decisions/blocks.md#all-blocks), "Strict scope, ..."
and "Optimizers live outside generators".

**Protobuf for Ledare's own data formats.** Text, named `.txtpb`, where people
read or write the file, and binary, named `.binpb`, where only programs do. A
series of numbers that a program reads a part of is an Arrow IPC file, named
`.arrow`, which a protobuf names: a simulated plot, a file of its session's
directory beside the session's protobuf, which the request's output names; the
solver writes it a batch of points at a time and a reader maps it and reads the
columns that it needs, copying none, where a protobuf is decoded whole, and
other tools read it, where a format of Ledare's own would be its alone; a
request of a type's calls names each analysis's plot and holds none of its
values, whoever makes it, but the loop gain at a break, which the framework
computes of two plots and no plot holds, and a caller in the type's own process
holds the vectors that it reads in memory, behind the plots' reader, never in a
message. Nothing else of Ledare's is an Arrow file. Block parameters and
requirements use protobuf editions, so that a field can be required or have a
default, where proto3 reads an unset number as 0; the framework's own protos
stay proto3. A PDK's files reach programs compiled to binary, private to their
package, and a block's parameters and requirements merged, so that an edit that
changes no value, as a comment's, reruns that action alone. A block's stick
diagram, `<block>.stk`, isn't protobuf: people and agents read and write it, as
a text in Python's expression syntax; nor is a schematic script,
`<block>.schi.star`, or a procedural layout, `<block>.stk.star`, Starlark that
its host evaluates, nor a drawn schematic's file, `<block>.schi`, in Python's
syntax, which its front end reads. [Details](decisions/blocks.md#all-blocks),
"Ledare's own data formats are protobuf, ..." and "Block parameters and
requirements use protobuf editions, ...";
[compiled](decisions/pdks_and_tools.md#pdks);
[stick diagrams](decisions/routing.md#stick-diagrams);
[plots](decisions/netlists_and_simulation.md#the-simulator), "A simulated series
is an Arrow IPC file, ..." (version 3, carrying Ledare's escaped vector labels
and units: "A vector is identified by its plot's role, its quantity and its
path; ..."); [one form](decisions/specs.md#measurement-types), "A request of a
type's calls has one form of a result, ...".

<a id="third-party-translations"></a>

**Code that translates another project's code keeps its notice.** Rust ports
live in their upstream project's package under `third_party`, with Ledare's
callers in their own packages depending directly on the port's targets. Each
Rust port names its upstream source and copyright, carries an SPDX identifier in
its source header, and attaches the licence text through Bazel package metadata.
[The inventory](../../third_party/licenses/README.md) links the licence text and
describes what each translation changed. An inventory alone was rejected: a file
copied or moved out of the repository would lose its notice. Code that gives
another's results by its own method lists itself there too, as no translation.
Ledare translates no GPL-licensed code, as a translation would put every binary
that Ledare distributes under the GPL: the corner check, held to the answers of
KLayout, which is GPL-licensed, is written from its geometry
([details](decisions/layout_library.md#the-layout-library), "The corner check is
the decks' checks' geometry in exact integer arithmetic, ...").

**Ledare writes floats and names as literals of its own, which no toolchain's
version changes.** A float is the shortest digits that read back, with Python's
switch points and exponent spelling (`1e-05`, `1e+16`, `100.0`), in messages,
goldens, decks and the text that the shared format writes; a name is in single
quotes, with `\`, `'`, the ASCII controls and DEL escaped and every other
character as it is. Neither is Rust's `{:?}` or a Unicode table, whose output
may change with a toolchain; a writer of a format of its own, as the parameters
view's, keeps its format's rule.
[Details](decisions/layout_library.md#the-layout-library), "Ledare writes floats
and names as literals of its own, ...".

**C and C++ follow Google's C++ Style Guide,** which the pinned LLVM's
clang-format formats and its clang-tidy checks in `--config=lint`; errors are
`absl::Status`, never exceptions. Code that uses OR-Tools builds in its own
configuration (third_party/ortools/native.bzl).
[Details](decisions/pdks_and_tools.md#tools), "C and C++ follow Google's C++
Style Guide, ..." and "OR-Tools' CP-SAT is built from source by Bazel, ...".

**A data file keeps the form in which people read and write it; a program that
needs a part of it reads that part, which a build step extracts**, rather than
the file split by what each reader needs, so that an edit of what a program
doesn't read reruns the extraction alone, whose output stays the same. A PDK's
estimates are extracted so. [Details](decisions/pdks_and_tools.md#estimates), "A
program reads the part of a PDK's file that it needs, ...".

**Tests and tools read built parameters and requirements, and a block's
generator, through the block's description.** Depend on `:<name>_description`
and read it with ledare/block.py, `block.load("//<package>:<name>")`, naming the
messages' classes, so merged target values are respected.
[Details](decisions/blocks.md#all-blocks), "A test or a tool reads a block's
parameters, requirements and generator from its description, ...".

## Schematics and circuits

**Circuits are fully elaborated, with geometry in integer nanometers.** No
parameters or expressions remain in them: generators compute, and sweeps and
Monte Carlo belong to simulation requests. MOSFET width is stored per finger.
Ideal elements belong only in testbench modules, including through instances.
[Details](decisions/schematics.md#circuits-and-drawings);
[netlisting](../../ledare/toolbox/ngspice/docs/decisions.md#netlists).

**Every use of a block depends on a declared target, whose whole suite runs at
that use's parameters and requirements.** The parent declares children and the
build fills their parameter fields from their targets; blocks do not compute
another block's sizes themselves. [Details](decisions/blocks.md#all-blocks).

**A block at other sizes, or for another use, is a variant of it; another block
only where its measurements or layout differ.** A variant runs its block's suite
at its own parameters and requirements.
[Details](decisions/blocks.md#all-blocks).

**Schematic intents combine additively before hashing.** Structural, geometric
and electrical declarations are independent; a preset expands into explicit
properties, which checks read without inferring anything from a level. An
override narrows only its own contribution. Provenance does not affect the
circuit hash. [Details](decisions/schematics.md#intents).

**Intent is the schematic's; techniques are the layout's.** Passing simulation
does not waive a declared mirror relationship or matching property. Each block
declares its groups at the presets that their roles and its target ask for,
never lowered to what its layout meets. Geometric checks read the drawn cell;
electrical checks read its extraction. Intentional shortfalls are listed with
reasons, and checks reject both unlisted shortfalls and obsolete exceptions.
[Intents](decisions/schematics.md#symmetry-and-matching),
[blocks](decisions/blocks.md#all-blocks) ("Blocks declare their groups at the
levels their targets ask for, ...") and [checks](decisions/signoff.md).

**Code that branches on a device's kind matches every kind, ending in
`assert_never`, and what is a kind's alone is in `devices.KINDS`,** so that ty
names each site in layout, simulation and sign-off that a new kind must reach,
and a new kind states each of its facts; in Rust, a `match` with an arm for each
kind and no `_`, which the compiler names.
[Details](decisions/schematics.md#circuits-and-drawings).

## Specs and simulation

**Every figure that a spec compares or a block is given is a `ledare.Quantity`,
a value and its unit, whose field states its dimension and its kind
(`[(ledare.dimension) = "F"]`, `"dB"`, `"dBm"`), and code reads it through
`value_in` in the unit that it names.** A new proto field of a figure, anywhere
in Ledare, is one: an aspect fails the build on a `Quantity` field without its
dimension, the loader refuses a quantity of another dimension or of another
kind, `dB` for a field of `V/V`, and expectations take nothing else, a
functional check aside. On a measurement type's result message,
`(ledare.dimension)` also states the exact unit string the type returns, and
neither the result message nor any message reachable through its fields may
declare an extension range (enforced at `--describe`, `extract`, and `show` in
`program.py`, at description and schema loading in `spec_format`, and at the
runner's shared extraction boundary in `figures.rs` for evaluation,
`figure_requests`, and spec views; parameters, requirements, and PDK messages
keep their extensions), so the spec checker types a measure's quantity figures
in their exact units. Exact sizes that layout code reads stay `ledare.Length`
and `ledare.Ratio`. [Details](decisions/specs.md#quantities-and-units);
[expectations](decisions/specs.md#expectations).

**Specs record values, limits and margins at declared conditions, or at groups
of them.** Expectations collect results instead of aborting at the first
failure, so reports also serve qualification, sweeps and optimization. An
expectation that reads a reduction over its test's conditions, which names the
axes that it collapses and those that it keeps, is evaluated once a group of
them and records a measurement a group, or of `each(...)` a measurement a key
within each group. [Details](decisions/specs.md#expectations).

**A check's reports are build outputs, and a table is rendered only through
targets that depend on them, into a directory, never into the source tree.** A
spec check, as DRC, LVS and the matching, symmetry, electromigration, voltage,
resistor current, poly, high-voltage wells', hot carrier and diode bias checks
of a layout, is a build action that writes its report whether or not the block
passes, those that a PDK lists the runs of one target, the block's sign-off
reports on the PDK, one run of each tool that the list names; its test, the
writers of every block's and variant's sign-off and qualification tables and any
other reader read that report, never one that an earlier build left in
`bazel-testlogs` or `bazel-bin`. What a block lists reaches the test, the table
and the sign-off view's manual data action (`name_<pdk>_signoff_data`), never a
check's action. No table is in the source tree, nor a test that holds one there,
as they conflicted between merge requests (the user's decision of 2026-11-05):
`//ledare/tables:render` renders them into a directory when an agent judges it
useful, as to say what a change moved. What a block takes of Ledare's estimates
of a model's data, or of a figure that planning reads, is no check's listing and
reaches the planning, as `unsimulated`'s kinds reach the spec checks' actions:
the names that it declines and the figures that it gives in their place, as what
it simulates changes, in a file of its exceptions' extraction that holds nothing
else, never their reasons, so that an edit of a reason reruns no check's action.
[Details](decisions/specs.md#qualification-tables);
[the layout's checks](decisions/signoff.md#reports-and-their-tests);
[the sign-off table](decisions/signoff.md#the-sign-off-table).

**Bench solver work is declared before checks run.** A test names each
measurement that it reads in its `measures`, and reads its result by that name;
checks cannot start simulations. Each pool takes its compile and solve programs
(`PdkInfo.simulator.compile`, `PdkInfo.simulator.solve`), its compile program's
files (`compile_files`) and its declared sets of models
(`PdkInfo.simulator.model_sets`, in the simulator's order: ngspice's `ordinary`
and `mismatch`) from its PDK's declared simulator (`PdkInfo.simulator`). Each
non-final stage compiles its `StageSimulations` file in one `LedareCompile`
action into the stage's index (`compiled_<n>.binpb`), compile state, per-set
session requests (`<set>_requests_<n>`) and plot markers (`plots_<n>`), grouping
requests into sessions in one process; the final round runs no compile action.
Canonical requests share solver actions across callers: every pool's sessions
are one solver target's (`//ledare/sim/sessions:solve`), under paths that name
no pool and no stage (`solve/<set>_requests`, `solve/<set>_results`), so that
with path mapping a session is keyed by its request and shared by every pool,
stage, block and branch that asks for it. Under the solver's contract, the
template validates request names and plot markers across every set before any
solve program runs, and the PDK's solve program solves one session's request
into its directory whole or not at all (`SessionResult` with listed devices and
read-back records, plus Arrow version 3 plot files named by Ledare's escaped
vector labels and units) with defined exit statuses (1 session failure, 2 caller
mistake, 3 in-process deadline, 4 machine fault). Every reader locates results,
bindings and records through each stage's index and `--results=<set>=<dir>`
(with sign-off readers that index `Stored` readings by position also taking
`--model-set`), never by simulator-specific names. In-process callers
(`data_run.py`, `measured.py`, the testing facade and tests) drive the PDK's two
programs through the Rust driver `//ledare/sim:driver` (`sim_driver`, bound via
`_decode` for `kernel.py`), which links no simulator format or toolbox code. A
spec check's pool is one name, a target of each planning round, which the runner
plans, as a sign-off check's pool is its program's, declared by the number of
stages that its block, or a variant of a block of more than one, states; a pool
of a look's own is the spec pool's rule given the look, of its queries that
simulate, declared by the number that the look's target states.
[Details](decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel)
("Bench measurements declare solver work before checks run.", "A solver session
is keyed by its request: ...", "A pool's stages are declared by the number that
its block or its variant states: ..." and "In-process callers drive a PDK's two
programs through a driver in Rust, `sim_driver`, ...");
[a look's own pool](decisions/specs.md#the-format-of-benches-and-specs) ("A
query of a look's that simulates is planned in a pool of the look's own, ...");
[vector names](decisions/netlists_and_simulation.md#the-simulator) ("A vector is
identified by its plot's role, its quantity and its path; ...");
[ngspice compile and solve programs](../../ledare/toolbox/ngspice/docs/decisions.md#compile-program-and-solve-program)
("The compile program compiles a stage's file of simulations, ...", "A stage's
index is how every reader finds a simulation's results: ...", "A PDK's sets of
models are the ones its simulator lists, ..." and "A PDK's solve program solves
one session's request into the directory that its caller gives, ...");
[by name](decisions/specs.md#a-specs-class);
[the runner's pool](decisions/specs.md#the-runner) ("Compilation is one action a
stage, the PDK's compile program's (`LedareCompile`), ...").

**The hooks that a check reads are declared, never found by overriding a method
or by a name.** A spec says whether its block has DC states, its `dc_states`
with one `typical`, or `no_dc_state = "why"`, and whether it switches, its
`activities`, or `no_activity = "why"`; one that answers either neither way
fails when checked. Sign-off's Rust planners and readers build its hooks from
its hooks' bundle with the runner's crate `spec_fixtures`, and a check's Python
reads the class of `Spec` that data_spec.py makes of it. A block opts out of a
check by naming it, with a reason, in its exceptions file. A check finds a
requirement that it reads, as a use's lifetime (`ledare.Lifetime`), by its type,
never by a field's name.
[Details](decisions/specs.md#hooks-dc-states-and-activities);
[requirements](decisions/specs.md#requirements).

**Every Bazel action and test uses one CPU unless it declares more.** Tools that
would start threads of their own are capped to one (ty, Ruff, rustc, the linker,
Rust's test harness, BLAS and OpenMP); a pool that runs work in process declares
its CPUs with its workers.
[Details](decisions/netlists_and_simulation.md#in-process-worker-budgets).

**Results are reproducible, including mismatch and extraction.** A sample's
random values depend on the sample and device identity; unchanged devices keep
their draws across a layout change, and a sample whose condition masks which
devices draw (`Condition.mismatch_mask`) deals each that draws the same values.
Extraction writes the same netlist in every run, tools run in UTC, and no golden
hash depends on the order of drawing or on `PYTHONHASHSEED`.
[Simulation](../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
[extraction](decisions/signoff.md#extraction),
[tools](decisions/pdks_and_tools.md#tools) and
[golden](decisions/layout_library.md#golden-tests) details.

**Ledare writes the SPICE that ngspice reads of an extracted block from its
typed cards, held to a strict grammar whose vocabulary is its producers'**
(ledare/circuit/magic_netlist.rs, ledare/toolbox/ngspice/compile/body.rs),
rather than passing a module's text through: an allowlist of cards, of each
cell's parameters, which the PDK's descriptor and cards' facts state, and of
values. Code that reads an extracted netlist reads its typed result, the
extraction's message, and a block made of it is a module of its cards, a body of
circuit.proto's `Cards`, which names its module; no format of the circuit holds
SPICE text since the proposal's step 6 (proposals/done/pdk_packages.md, "The
extraction's result"), which renamed every testbench of an extracted block once.
Code that reads the PDKs' model text reads the cards of ngspice's own reader, a
program built from ngspice's source (ledare/toolbox/ngspice/models/
model_cards.py), never the text by rules of its own.
[Details](decisions/netlists_and_simulation.md#netlists);
[model card reader](../../ledare/toolbox/ngspice/docs/decisions.md#netlists).

**What holds Ledare's estimate of each finger's stress is what ngspice
simulated: each deck of a PDK whose subcircuits take its scale reads back every
BSIM4 instance from ngspice's state after each seed's analyses, which the solve
program checks into each session's `Record`s (`SessionResult.records`) and the
runner holds each round to and records in the spec report without interpreting
ngspice text; the checks of the text give early errors.** A change to a deck,
the netlister's MOSFETs, the copies of the models, the kernel or ngspice keeps
the read-back true of what the analyses simulated: nothing after it, or between
the analyses, alters an instance.
[Details](../../ledare/toolbox/ngspice/docs/decisions.md#netlists), "Ledare's
estimate of a PDK's diffusion's stress is written into ...".

**Monte Carlo statistics are checked by their confidence bounds.** The common
confidence level is 95 %. A statistic whose samples do not spread is refused
because it measures no mismatch; of several held to one limit (`worst`), the one
that the check records. A test holds a statistic to what it expects within the
interval that its samples' number gives at 99.9 % (`spec/sampling_error.py`),
never to a tolerance chosen by hand.
[Details](decisions/specs.md#monte-carlo-statistics).

**What a use requires of a block is data, which its spec reads.** A sweep varies
parameters while keeping requirements and the block's tests fixed; the same spec
checks schematic and extracted circuits, but the check before layout reads none
of the block's layout and leaves the tests that need the drawn layout, its
area's and its gradients', to the check after layout, Unchecked before it, and
Unchecked of a target without a layout, which has a circuit-only sign-off in
place of its layout's checks. A test may run a subset of its conditions, or
fewer Monte Carlo samples, after layout, which it states with its reason and
every report and table shows. A spec bounds power, and area once the block has a
layout, with limits independent of the sizes being explored.
[Requirements](decisions/specs.md#requirements),
[costs](decisions/specs.md#area-power-and-delay) and
[sweeps](decisions/specs.md#sweeps).

**A block without a spec, or that lists a shortfall of `drc`, of a hazard that a
deck answers, of `tap_distance`, of `device_sizes` or of `postlayout`, is
unfinished: no other block can use it.** Where a target lists such a shortfall,
its `BUILD.bazel` states those processes in `unfinished`, which its exceptions
file is held equal to, and its `name` and those processes' GDS targets fail to
build, naming its exceptions file; a block without a spec is marked unfinished
by its lack of a `verification` alone, and its `name` and GDS targets fail to
build pointing to `verification` in `BUILD.bazel`. In either case its tests stay
green and its incomplete or failing checks explicit, while the build refuses any
target that would hide that state. A shortfall of another check that it lists is
a trade-off that a finished block accepts.
[Spec](decisions/specs.md#a-block-without-a-spec) and
[sign-off](decisions/signoff.md#reports-and-their-tests) details.

## PDKs and tools

**Devices are selected by role, and PDKs by target via `ledare_pdk` and
`PdkInfo`.** Each PDK is a `ledare_pdk` target in `pdks/<pdk>` (under
Apache-2.0) returning `PdkInfo`. A block is given its project's PDK table via
`pdks = PDKS` (short name to `ledare_pdk` label), keeps short names everywhere
else, and carries its `PdkInfo` map on its `_facts` target and `LedareBlockInfo`
so variants and sweeps inherit it without restating `pdks`. A block asks the PDK
for a device class; one that names a PDK-specific cell supports only that PDK.
Each target is for one PDK, not a global flag, so one build checks every
supported process. Corners vary MOSFETs only, and mixed corners are named NMOS
first: "fs" is a fast NMOS with a slow PMOS. The resistors' and capacitors'
corners are a dimension of their own, the resistance's letter first ("hl"), as
SKY130 pairs them; a condition that names none has typical resistors and
capacitors, and a circuit without the PDK's resistors or capacitors simulates
the absent kind at the typical passive corner whichever it names (collapsing all
five corners when neither kind is placed, and per-kind equivalence groups where
a PDK tags sections by passive kind), which holds while no placed device's model
reads an absent kind's parameters (a conformance case on each PDK).
[Details](decisions/pdks_and_tools.md#pdks).

**Ledare's Python names no PDK.** What differs between PDKs is in their files,
so that a new PDK is added by data alone, and the DRC package's readings in its
ledger, which its report carries; an aspect (`//ledare/lint:pdk_names.bzl`)
reading compiled descriptors from the label flag `//ledare/lint:pdk_descriptors`
(empty by default for downstream modules; set to `//pdks:descriptors` in this
repository's `.bazelrc`) fails the build on a PDK's name, or its family's, in a
string of Ledare's Python but its tests', `testonly` fixtures and blocks.
[Details](decisions/pdks_and_tools.md#pdks).

**A PDK answers each check that its list names, in the configuration of the tool
that runs it: by a deck and its rules in the DRC tool's judge configuration, by
the figures that Ledare's check reads, each with its source, or as unimplemented
in the list, with a reason. Ledare never presents a figure that it chose as the
PDK's.** A PDK answers in its descriptor what a program that draws or simulates
reads, and every other answer in the configuration of the tool that checks it,
which only that tool's runs and its judging read, with its message in
signoff.proto, which pdk.proto doesn't import; the matching invariant's figures
are a configuration of the framework's on `ledare_pdk`. No program loads a PDK's
whole set of answers: the sign-off catalogue went in step 2's 2.18 of
proposals/done/pdk_packages.md, and an estimate's figures are a message of their
own, `HazardAnswers`, since step 6.3.
[Details](decisions/pdks_and_tools.md#sign-off).

**A PDK's rules index moves with its checks, drawable features and techniques.**
Its per-rule answers and Ledare's coverage test use the DRC package's complete
manual ledger and the PDK's compiled `PdkList` (`:list`); the index names each
case Ledare still needs to hold or except, and check references must name an
implemented entry in that PDK's list or one of Ledare's own invariant checks.
[Details](decisions/pdks_and_tools.md#sign-off).

**What a PDK doesn't publish, the PDK package estimates where anything gives a
basis, in a file of its own per PDK and declared as `ledare_estimate` targets
(sign-off estimates on `ledare_pdk.estimates`, mismatch and stress estimates on
`ledare_simulator.estimates`, gathered by `ledare_pdk` without duplicates), each
estimate with its basis and how firm it is: on by default, declined or
overridden by a block one at a time with a reason, in its exceptions file, and
named in every result that rests on one. A PDK's own figure always wins; an
estimate loosens no figure that Ledare holds or changes what a layout draws.** A
drawing may use Ledare's stated reading of a figure that the PDK itself
publishes, as G13 uses GF180MCU's 5.3 item 2 (decisions/pdks_and_tools.md,
"Estimates"). The file is `pdks/<pdk>/<pdk>_estimates.txtpb`, beside the PDK's
descriptor and sign-off file, which hold the PDK's answers alone; each estimate
is a binary of its own wrapped in a `ledare_estimate` target on
`ledare_pdk.estimates` or `ledare_simulator.estimates` and compiled into
`PdkList.estimates` (`PdkInfo.list`), and its messages are estimates.proto's,
which neither pdk.proto nor signoff.proto imports. A result that rests on one
says so in its words, "with the PDK package's estimated resistor mismatch", as
one that rests on Ledare's reading of a PDK's figure says that.
[Details](decisions/pdks_and_tools.md#estimates).

**Tools and PDKs are pinned and hermetic.** Simulation, DRC and LVS use the same
PDK files; host tools and machine-local paths cannot define a build's result.
Each PDK names its layout tools (`extraction`, `lvs`, and `fill` via
`ledare_layout_tool` / `PdkLayoutToolInfo`, closed by `kind`, refusing
`exec_compatible_with` at analysis, wrapped by `magic_extraction`, `netgen_lvs`,
and `pdk_fill` in `ledare/toolbox/{extraction,lvs,fill}` with their own
`ExtractionConfig`, `LvsConfig`, and `FillConfig` files, plus
`spice_card_format`, the PDK's cards' facts, on `extraction` and `lvs` so
layout-only PDKs extract and check without a simulator), its DRC check tool
(`drc_tool` in `ledare/toolbox/drc`, with `decks` taking a
`third_party/drc/<pdk>:drc_config` for the PDK-independent runner separately
from judge-only `config`), and its simulator (`ledare_simulator` /
`PdkSimulatorInfo`, wrapped by `ngspice_simulator` in `ledare/toolbox/ngspice`,
with its ordered `model_sets`, its `facts` — `ledare.SimulatorFacts` derived
from the simulator's configuration for planning — and its `compile_files`,
passing its `ledare.toolbox.ngspice.Simulation` configuration and the cards'
facts to its compile program; `ledare_pdk` refuses a simulator and layout tools
taking different files of the cards' facts, and a simulator without one beside
tools that take one) on `ledare_pdk`; the descriptor holds none of the tools' or
the simulator's settings. [Details](decisions/pdks_and_tools.md) ("`Simulation`
is the ngspice simulator's own format" and "What Ledare's planning reads of a
simulator is `SimulatorFacts`, ...").

## Layout

**Layouts are cells of net-labelled shapes, made from the schematic's
parameters.** Each circuit module has its cell, with placements for child
modules. Drawing needs only the PDK's descriptor, no PDK files. Connectivity is
checked as shapes are drawn; `finish` reports shorts, opens, floating
conductors, one net's facing gaps under its layer's least space and where its
merged metal meets itself corner to corner under the space or the least width,
as the decks' engine finds it, which a test holds it to, and a piece of a
routing conductor's merged metal under its layer's least area, before physical
verification. [Details](decisions/layout_library.md#the-layout-library).

**A child's layout never depends on its parent.** The parent places the cell
that the child's own layout drew, given to it as data, never drawn in its
process, and connects the child's fixed pins; a different arrangement is a
variant. Nothing is solved across that hierarchy. A parent's stick diagram
places its children in rows of cells, each found by its module's name, which its
rows' step and its drawing are given; no cell reaches its front end or its
expansion, which read a subcell's part, a cut of the block's own circuit. A
subcell of a diagram is drawn alike, by a chain of its own on its own files
alone, and its placer's steps are given its part and its cells, never the rest
of it, so an edit of a subcell that changes neither reruns none of them.
[Details](decisions/layout_library.md#composition);
[cells as data](decisions/layout_library.md#hierarchy-and-pins);
[a diagram's](decisions/routing.md#stick-diagrams).

**A block carries its own fill, and a parent routes over a block on `m1` to
`m5`, where the block's fill gives way to its metal.** The PDK's own generator,
configured on the PDK's fill tool (`PdkInfo.fill`, `FillConfig`; fill policy
stays in the descriptor), fills each block's cell; its extraction reads the fill
as floating metal, and every check and post-layout spec includes it. Where the
block declares mirror images, its fill is mirrored about its axes; in a layout
of several frames, each frame's strip about its own, left to right where its
rows mirror a pair or its statements state its wiring mirrored, and top to
bottom where its statements turn the whole frame over, about a height that they
establish. Marks over the box keep a parent's fill and a chip's off it. A placed
block's fill gives way to the metal that its placers draw over it on the metals
that blocks route on, in a fill cell of the placement's own, which the top's
fill cell places, and the extraction refuses a fill square that touches its
conductor; the parent's sign-off table lists the squares that each placement
gave up. `finish` refuses a parent's shape over a block's fill on the other
layers that the PDK fills, diffusion, poly and sky130A's li. Where the PDK's
rules cap the top plate over one merged bottom plate (gf180mcuD's MIMTM.11;
sky130A has none), `finish` merges the bottom plate's metal of the whole layout,
its placed blocks' with it, as the deck does, and refuses a piece whose top
plate passes the cap, naming the blocks that it joins. The lowering reads a row
of cells' cells' own shapes on `m1` to `m5` as objects of their own, with their
spaces, of their own net the decks' space alone, and holds no routing off a
cell's fill; a row's own tracks may complete over it. No block leaves a layer
open: every block has its fill and its marks on every layer that the PDK fills,
and a block states nothing for its parents.
[Details](decisions/layout_library.md#composition);
[the plates'](decisions/layout_library.md#resistors-capacitors-and-diodes);
[the lowering's](decisions/routing.md#the-lowering);
[the extraction's](decisions/signoff.md#extraction).

**Routing is authored on placed terminals, and automatic routing is to be
rebuilt on top of it.** Stick diagrams, texts of a block's rows and routing, a
parent's children placed as cells in its rows, which its BUILD names as its
layout and the framework's build actions draw, are the default where they can
state the construction; a procedural layout, a script that builds the same IR by
a program, which the same actions draw, complements them where a diagram can't
state a construction; a block's layout is a diagram or a script, one of them,
never Python. The lowering sizes and places it by the PDK's rules. It makes up
no topology, layer or detour of its own, and chooses only among the
constructions that the IR offers for a place. It preserves stated orders and
moves only within the placement freedoms that the layout declares. A block
adopts it once qualified against its unchanged spec.
[Details](decisions/routing.md#routing-on-placed-terminals);
[stick diagrams](decisions/routing.md#stick-diagrams);
[procedural layouts](decisions/routing.md#procedural-layouts).

**The lowering's input, the IR and the statements, and its objective are a
stable contract.** A block states what its specs need, as the lowering models no
spec; where a change to the lowering hurts a block, the block states the choice
that it needs. [Details](decisions/routing.md#routing-on-placed-terminals).

**A drawer places shapes at Ledare's drawn space and proves them legal at the
PDK's least.** `Tech.drawn_space` is where shapes are placed: on gf180mcuD two
nets' metal and the rows' poly to COMP stand at Ledare's relaxed figures,
derived from the PDK's, where no `allow_min_space` statement keeps the least, a
via's second cut's included, and the lowering keeps the room of G13's end pads
at its vias' cuts so, unless `no_end_pads` releases it; `Tech.space`, the PDK's
least, is what a check of legality reads. The descriptor holds the PDK's figures
unchanged. [Details](decisions/layout_library.md#the-layout-library);
[the end pads' room](decisions/routing.md#routing-statements).

**Layout techniques need a statement, drawing rule, independent check and reward
before a search chooses them.** Intent can supply the requirement while a
physical model is missing. [Details](decisions/layout_library.md#techniques).

**Golden hashes pin what layout code draws where opted in.** `layout_golden` is
optional on `ledare_block` and `ledare_variant`, so downstream block projects
aren't forced to maintain geometry hashes alongside DRC, LVS, sign-off and
post-layout specs, while Ledare's own blocks under `blocks/` and its framework
tests pin them explicitly. A change intended to draw the same must preserve
pinned golden hashes; an intended drawing change updates them for review. A
block's checks read what its layout action drew, so that they judge the same
cells without drawing them again.
[Details](decisions/layout_library.md#golden-tests).

**A row draws a shared region without a contact where its net is a series node
that nothing else joins, at the descriptor's length or as the heads beside it
need, its heads placed as one problem over the row, and the cell records it,
which sign-off reads; `.` between the two keeps the contact, and a join on such
a net is refused where it is resolved.** The rows decide when they place a row,
of the block's module, a subcell's rows too, and the descriptor's figures, never
of the routing: no port, two terminals, each the source or drain of a MOSFET of
one gate, shared at one width with no mark or `~`, no dummy, not at an axis, a
mirrored row's image alike, and no wider than the PDK's published widest. The
rows place the heads by one exact rule, which sign-off's drawing again repeats
from the record; where the contact coverage's figure is Ledare's estimate, it
leaves the recorded regions out. Such a region's net has no metal, so the GDS
writer labels it on its diffusion, by which the extraction names its node where
it is, in a placed block too. A diagram's expansion and a script's `contacts()`
refuse a join on its net, naming the region and the `.` that keeps its contact;
a subcell's refusal names nothing of the parent's, and where the net is a port
of the subcell's part, says so, as metal outside its cut makes it; and `finish`
gives an open of such a net the region's words.
[Details](decisions/rows.md#rows),
[the cut's ports](decisions/routing.md#stick-diagrams),
[the figures](decisions/pdks_and_tools.md#pdks),
[the contact coverage](decisions/signoff.md#the-tap-contacts-the-contact-coverage-the-redundant-cuts-and-the-matched-cuts),
[the node's name](decisions/signoff.md#net-names).

**A row draws flared ("dog-bone") diffusion pads around contacts where a finger
is narrower than its region's contact-column height (`w < region_pad_height`),
down to `tech.width("diff")` in `mos_row`, leaving every straight row bit for
bit unchanged.** Flaring is upward-only (`y = 0` flush) and driven purely from
`Tech` rules for both ordinary and `butted=True` rows (flaring tap-butting outer
ends and their abutted taps to `tap_pad_h` and non-tap-butting regions to
`run_pad_h`, keeping bare uncontacted joins straight), while schematic
construction continues enforcing each device class's `min_finger_width_nm`.
Pre-layout `ad`/`as`/`pd`/`ps` uses a class-scoped
`DeviceClass.flared_source_drain` bridge (populated on qualified classes such as
gf180mcuD `core`, omitted on `thick_oxide` and `sky130A`, held equal to
`mos::flared_dimensions` by test). Sign-off retains `u_shaped_diffusion`
(`SH.6`) without a dog-bone exemption (blocks decline by exact U count,
including generated dummies `"dummy1"`, etc.), keeps `contact_coverage`
unchanged, and adds zero-direct-cut same-net `"diff"` fallbacks in
`matched_cuts` and `matching` so matched narrow Case A steps reach `wide`'s cut
while straight stepped rows stay bit for bit unchanged.
[Details](decisions/rows.md#rows),
[the descriptor bridge](decisions/pdks_and_tools.md#pdks),
[U-shaped diffusion](decisions/signoff.md#the-u-shaped-diffusion),
[matched cuts](decisions/signoff.md#the-tap-contacts-the-contact-coverage-the-redundant-cuts-and-the-matched-cuts),
[matching](decisions/signoff.md#the-matching-test).

## Sign-off

**A check's accepted shortfalls and opt-outs live in the target's exceptions
file; no check adds an attribute of its own for either.** A target names its
textproto file (`ledare.Exceptions`, `exceptions = "<block>_exceptions.txtpb"`
on `ledare_block` and `ledare_variant`), or, where several targets read one
file, the `ledare_exceptions` target that names them, which reads their facts
(`name_facts`) and fails for a target of its list that doesn't name it, as each
reader's extraction fails where the list lacks the reader. The file has
`known_violation` entries for rules, `guideline_decline` entries for guidelines
(items or a package deck's guideline ID with output counts), `unchecked` entries
for checks that have nothing to read, the same on every PDK, `transient_figure`
entries for a block's own figure for a device class's transients by PDK (stating
the figure that holds the items and accepting no shortfall), and
`estimate_decline` and `estimate_override` entries for what a block takes of the
PDK package's estimates, by PDK, each refused where nothing in the block rests
on the estimate; each entry states its `why` once over its items, each item as
the check's failure names it, with `at_most` where the check holds a PDK's
figure (or an exact count for `redundant_cuts` and `u_shaped_diffusion`). One
build action per target (`name_exceptions_extract`) validates the file against
each reader's PDKs' compiled `PdkList` (`PdkInfo.list`, including checks, pools,
and `ledare_estimate` entries) plus Ledare's invariants and extracts a binary
file per process and check (plus one for deck guidelines, one for transient
figures, one of each kind of estimate that an action reads, of the names and
figures alone, and one of each reason reader's — `spec`, `table`, and `signoff`
— reasons of estimates per process), so editing a reason reruns only that
check's tests (or, for a transient figure, the sign-off test, sweep, tables and
`name_<pdk>_signoff_data` on that process, and for an estimate, the tests and
tables that read it), the tables and any sign-off view data
(`name_<pdk>_signoff_data`) that someone builds, but the electromigration
opt-out's reason also those of the checks that follow it (`opt_out_follows`),
and never simulations or report actions. Every block and variant has an
extraction, of no file where it names none, whose files of estimates are then
empty at the same paths, so that its first exceptions file reruns no simulation.
A check that they serve is strict both ways and keeps running, and `unfinished`
in `BUILD.bazel` is held equal to the file's unfinishing processes. For
`redundant_cuts`, `well_bias`, `matched_cuts`, `tap_contacts`,
`contact_coverage`, `routing_over_resistors`, `mos_capacitor_area`,
`speed_critical_fanout`, the eight participating pool checks
(`electromigration`, `voltages`, `hot_carriers`, `resistor_currents`,
`preferred_resistor_currents`, `poly_currents`, `narrow_poly`, and
`high_voltage_wells`; `diode_bias` excluded), and package-deck guidelines
(excluding `package.judged`, `DFM.2`, and unexplained `BLOCK` `DMF.5`) plus
unexplained `G13` findings, a parent inherits measured shortfalls of verified
direct tested children under matching reason-free `EffectiveInputs` (compared
once in `answers_reading::inheritance`, `pool_inheritance`, or
`guidelines::inheritance` across judge, table, and view via
`<name>_<pdk>_child_baselines`, keeping a placement's baseline when the parent
only pruned its fill for checks that read no fill, and refusing package-deck
guideline baselines when `removed_fill` touches that placement), listing and
pinning only what it adds or worsens; a parent's own sign-off verdict is then
provisional, and the manual `<name>_<pdk>_signoff_tree` judges every distinct
target in its effective hierarchy once.
[Details](decisions/signoff.md#reports-and-their-tests);
[declines and overrides](decisions/blocks.md#all-blocks).

**Every layout is checked by signoff DRC and LVS.** DRC runs the PDK's
configured `drc_tool` (`decks` for the PDK-independent runner, separate from
judge-only `config`, plus `ledare/toolbox/drc:drc_adapt`) in
`:<block>_<pdk>_signoff_reports` (`--output_groups=drc`) and is judged by
`:<block>_<pdk>_signoff` (`//blocks:signoff_tests --test_filter=drc`); LVS runs
the PDK's configured `lvs` tool (`PdkInfo.lvs`: reference netlist writer plus
Magic/netgen comparison) and is judged as Ledare's own invariant
(`:<block>_<pdk>_lvs`, `//blocks:lvs_tests`), which any warning of Magic's
extraction fails, for no block to except. Post-layout results require passing
LVS for the layout from which they were extracted; simulation alone cannot
establish that the circuit is the intended one.
[Details](decisions/signoff.md#post-layout-specs).

**A layout's wires and cuts are held to the PDK's electromigration limits**, and
to Ledare's estimates of those that its source leaves out, at the DC states and
over the periods of the activities that its spec declares, at the junction
temperature and each supply that its use states and every MOSFET corner with
every passive corner, the worst taken wire by wire, the current split over a
mesh of each net's drawn metal, and a wire held to its limit at its
cross-sections, a current that reverses by the figures that the PDK's source
gives, a block of blocks flat; a wire over its limit fails unless the block
lists its net and layer, with the worst ratio accepted, or, in a child's cell,
inherits it from the child.
[Details](decisions/signoff.md#the-electromigration-test).

**A block's devices are held to the PDK's voltage figures at its use's
supplies**: the highest supply that the use states against every class of its
devices, and each device's terminals at the DC states that its spec declares and
at every time of its activities' periods, by the same figures unless the block
gives its own for a class's transients, a peak and a time past the DC figure in
a period, which the check measures, with why, read from the electromigration
check's simulations, each a magnitude against a figure that the PDK publishes,
GF180MCU's for a device's life, SKY130's where its models are valid, or, where
it publishes none, Ledare's estimate, as sky130A's |V_GB|. So a sky130A use
states supplies of at most 1.083 of nominal, 1.95 V, or lists the shortfall, and
a supply that a spec's test or a measurement instance's explicit
`at = pvt(supply = ...)` states above the figure is simulated at it, which the
spec's report states. [Details](decisions/signoff.md#the-voltage-check), with "A
block may hold its devices' transients to a figure of its own, ...";
[figures](decisions/pdks_and_tools.md#sign-off);
[tests' supplies](decisions/specs.md#expectations).

**Every connection is two cuts at least, unless the block states that its nets,
or the vias of the routing or the rows' gate heads on them that it names, keep
single cuts, with a reason, or the size of what the rows' cut contacts holds
one.** The lowering makes room for a second cut at each via that it draws,
keeping one where it finds none, which the check then holds, and the rows' gate
heads hold two but those that a statement names by their pins (a diagram's
`head_cuts`); the redundant cuts' check holds every single cut, and those on the
nets that the block's parameters state (`single_cuts`, each variant its own), or
of the vias and heads that they name (`at`), are shortfalls that it accepts,
which the sign-off table rates Not followed with the reason. So are the cuts
that the rows record where a source's, a drain's, a tap's or a resistor's head's
size holds one, with a reason that names what holds it (`Geometry.sized_cuts`).
Any other single cut fails, listed or not, and the failure names the routing's
via that drew it, or else its net in the drawing that drew it, to state. In a
parent block, stated single cuts belonging to verified direct tested children
are inherited per cut rect, so the parent pins only its own residual count on
each item (while unstated single cuts always fail at every level). A block drawn
from a stick diagram states them in the diagram instead, its parameters'
refused, and its exceptions file's `redundant_cuts` entries give the reasons,
which its table gives.
[Details](decisions/signoff.md#the-tap-contacts-the-contact-coverage-the-redundant-cuts-and-the-matched-cuts);
[the lowering](decisions/routing.md#routing-statements),
[the rows](decisions/rows.md#rows),
[the statement](decisions/blocks.md#all-blocks),
[a stick diagram's](decisions/routing.md#stick-diagrams).

**The extracted netlist retains schematic net names and wiring parasitics.**
Extraction runs the PDK's configured `extraction` tool (`PdkInfo.extraction`,
`ExtractionConfig`, `spice_card_format`) and writes a typed `ledare.Extraction`
result (`<name>_extraction.binpb`, including typed passive sizes in whole
nanometres, read by the post-layout block under test — which turns it into a
module of typed `Cards` with no SPICE text — deck compiler, runner, and symmetry
check; the block under test's annotation gives a passive's card the drawn unit
that holds its point, and the symmetry check reads the layout's cells beside the
extraction and binds a block's pool to them, its drops telling passives in
parallel apart by the same lookup). Benches probe the circuit alike before and
after layout; extraction retains coupling capacitance and wire resistance. A
bench breaks a loop inside the block alike too, at a MOSFET's terminal
(`ledare.Terminal`): before layout the device's terminal, and after it every
finger's that the extracted block's places name, split from its net at the exact
cut nearest them, or refused where no such cut exists. A net that its parent
draws nothing of, as a block's port left open with `no_connect()`, is named at
the block's port. Each placed block's pin is recorded beside the netlist, which
doesn't change for it, at points of its net's network, each a weighted mean of
the netlist's nodes (`Extraction.pins`; Magic is patched to carry them), and so
is a point of each passive's card, its device's corner, a resistor's joined to
its card by its size as ext2spice prints it, of the terms that the PDK's
descriptor states (`Extraction.passives`).
[Details](decisions/signoff.md#net-names);
[extraction](decisions/signoff.md#extraction);
[a break](decisions/netlists_and_simulation.md#the-simulator), "A break moves a
device's terminal onto a node of its own, ...".
