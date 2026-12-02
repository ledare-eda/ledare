<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a PDK is a package of its own, with its tools and its checks

Status: proposed on 2026-11-30, from a design discussion with the user, whose
decisions are recorded in [The user's decisions](#the-users-decisions). Nothing
is built. The figures were counted at main `79865681c`, and again at `a150faf0e`
on 2026-12-01, after [measurement_api.md](done/measurement_api.md) was done and
Commit 39f1a5b42, commit 4867140b2 and commit c36513f8b merged
([Scope](#scope)); no build was run and nothing was prototyped, so each step's
cost is an estimate from reading the code. Revised on 2026-12-01 after an
independent review, which found readers of a PDK's facts that the design had
given no place
([What crosses the boundary today](#what-crosses-the-boundary-today)).

## What

A PDK becomes a package that Ledare's framework doesn't name. The package states
the PDK's facts, supplies the tools that simulate, extract and check a layout on
it, and lists the checks that sign a block off. Ledare reaches all of it through
one target and its provider:

- **`ledare_pdk` and `PdkInfo`.** A PDK is a target of the rule `ledare_pdk`,
  which returns `PdkInfo`. A block names the PDKs that it supports by label.
  Nothing in `ledare` builds a label from a PDK's name.
- **The simulator is the PDK's.** `PdkInfo` names programs that simulate a
  circuit stated in Ledare's protobuf formats. How the request becomes a SPICE
  deck, and how mismatch and stress reach the models, is the PDK's business.
- **The layout tools are the PDK's.** DRC, extraction, LVS and fill are programs
  that `PdkInfo` names.
- **The checks are the PDK's.** A PDK lists its sign-off checks. The sign-off
  table lists those and Ledare's own invariants, and nothing else.
- **Ledare keeps a toolbox.** The ngspice simulator, the Magic extraction, the
  netgen LVS, the DRC runner and the sign-off checks that exist today stay in
  the repository as tools that a PDK's package may use. The two PDKs here use
  all of them.

## Why

- **Adoption.** The aim is that someone can pull in Ledare, bring a PDK that
  Ledare has never heard of, and write blocks. Today a new PDK is added by
  editing `ledare/pdk`, `ledare/listing.bzl`, `third_party/pdk`,
  `third_party/drc` and `MODULE.bazel`.
- **"A new PDK is added by data alone" holds only for PDKs shaped like the two
  that exist.** The descriptor states how Ledare rewrites a PDK's model text:
  which parameters a cell draws with `agauss`, the literal `delvto` and `mulu0`
  expressions of GF180MCU's subcircuits, a mismatch to add to a MIM capacitor
  and one to restore to a resistor (`MismatchCell`, `StressSubcircuits`,
  `AddedMismatch`, `RestoredMismatch` in `ledare/pdk/pdk.proto`). These are
  logic specific to one PDK and one simulator that Ledare's format has absorbed
  as data. A PDK whose models are shaped differently needs a change to Ledare.
- **SPICE syntax differs subtly between tools**, so it makes a poor interface. A
  request in Ledare's own format has one meaning; each simulator's translator
  owns its dialect.
- **Rules and guidelines are a PDK's.** Which hazards matter on a process, and
  which a foundry publishes rules for, differs by process. A fixed list in
  Ledare, drawn from two bulk CMOS processes, forces every other PDK to answer
  questions that may mean nothing on it.

## Scope

In scope: the boundary between `ledare` and a PDK inside this repository, the
two PDKs moved behind it, and the formats and tools that cross it.

Out of scope:

- **Loading Ledare from another Bazel module.** That is a project of its own.
  Three parts of it have merged since this was proposed: Ledare's block macros
  bind their own labels with `Label(...)` (commit 4867140b2;
  [blocks.md](../internal/decisions/blocks.md#all-blocks), "Block macros bind
  their own dependencies in Ledare's repository."), Ledare's programs find their
  runfiles in the repository that owns them, not under `_main/` (commit
  39f1a5b42), and a downstream module can build the pinned OR-Tools without an
  override (commit c36513f8b). What remains of it, visibility and the root
  module's patches and `.bazelrc` at least, is no part of this proposal, which
  doesn't make any of it worse.
- **A second simulator, extractor or DRC engine.** The interfaces allow one. No
  step builds one.
- **Choosing a PDK by configuration.** See [Not chosen](#not-chosen).

## Where the code stands

| Tie | Where | Size |
| -- | -- | -- |
| Labels built from a PDK's name, `Label("//ledare/pdk:%s_..." % pdk)` | `ledare/ledare.bzl`, `ledare/pdk/answers.bzl`, three test `.bzl` files | 56 lines of `ledare.bzl` name `//ledare/pdk:` |
| References to `//ledare/pdk:` written out, in labels, loads and comments | BUILD and `.bzl` files | 1,665 in 126 files, 89 of them in 16 blocks' BUILD files |
| The list of PDKs | `PDKS` and `REPOSITORIES` in `ledare/pdk/pdks.bzl` | 2 PDKs |
| Per-PDK tables read at loading time | `CHECKS`, `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES`, `ESTIMATES` and `ESTIMATE_READERS` in `ledare/listing.bzl`; `ANSWERS` in `ledare/pdk/answers.bzl` | 29 checks |
| A PDK's file found by its name | `pdk.load(name)` reads `ledare/pdk/<name>.binpb` from the runfiles of Ledare's repository; `signoff.py` and `estimates.py` alike | 234 Python files call it, as `pdk.load` or `pdk_lib.load`, 39 of them outside test paths |
| The catalogue of hazards | `Signoff` in `ledare/pdk/signoff.proto`, one field per hazard, which `pdk_catalogues_test` holds every PDK to | 33 fields |
| ngspice in the descriptor | `Simulation` in `pdk.proto`; `<pdk>_cell_devices.txtpb` | see below |
| Magic, netgen and KLayout in the descriptor | `Verification` in `pdk.proto`: `magicrc`, `netgen_setup`, `extraction_magicrc`, the fill generator | one message |
| The DRC package names its PDKs | `third_party/drc/BUILD.bazel` names `@sky130` and `@gf180mcu`; `drc_check`'s `pdk` takes one of two strings | 2 directories |
| The PDKs' sources and patches | `third_party/pdk`, declared in `MODULE.bazel` | 2 repositories, 17 patches |

Three things are already in place:

- **PDK selection is per target.** A block has targets of its own for each PDK
  that its parameter files are keyed by
  ([pdks_and_tools.md](../internal/decisions/pdks_and_tools.md#pdks), "PDK
  selection per target, not a global flag").
- **Ledare's Python names no PDK,** which an aspect holds (the same file,
  "Ledare's Python names no PDK: ...").
- **The deck compilation is a step of its own.** A measurement type plans in
  data, a Rust program compiles the plan into a deck in an action of its own
  (`LedareMeasurementCompile`), and the runner decodes the results
  ([measurement_api.md](done/measurement_api.md), every step built). That
  program is the one deck compiler; the Python simulator is gone. The
  simulator's boundary in this proposal is that step and the solver's, given to
  the PDK.

### How the descriptor is tied to ngspice

`Simulation`'s fields are of three kinds:

| Kind | Fields | Any SPICE simulator's, or ngspice's? |
| -- | -- | -- |
| Facts about the PDK's cells and cards | `mosfet_form`, `length_unit_m`, `SpiceGeometry`, `DiodeSpice`, `mosfet_parameters`, `mosfet_parallel_param` | Any SPICE-family simulator's, and LVS's |
| The PDK's ngspice flavour | `includes`, `always`, `corners`, `diodes` (files and sections of the ngspice library), `mismatch_params`, `process_params`, `spiceinit`, `fingers_as_devices`, `monte_carlo_session`; `<pdk>_cell_devices.txtpb` | ngspice's |
| How Ledare rewrites the model text | `mismatch_cells`, `AddedMismatch`, `RestoredMismatch`, `stress_subcircuits` | ngspice's, and each PDK's own |

Four facts about the models are neutral and stay facts of the PDK:
`nominal_temperature`, `diffusion_stress`, `diffusion_sheet_resistance` and
`ResistorNoise.thermal`.

### What crosses the boundary today

The design below has to give each of these a place. Each is a reader of a PDK's
facts that isn't the tool that the facts would move to.

| What | Where | Its place in the design |
| -- | -- | -- |
| The PDKs' names at loading time | `block_attributes.bzl` holds a block's keys to `PDKS`; the exceptions' rule passes `PDKS` as the known PDKs; `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES` and `ESTIMATES` in `listing.bzl` name the two | [How a block names its PDKs](#how-a-block-names-its-pdks) |
| The PDKs' names and families in an aspect | `pdk_names` reads them from a fixed dependency, `//ledare/pdk:descriptors` | The same section |
| A check's metadata | `CHECKS`' struct: `figure`, `layout`, `opt_out`, `opt_out_follows`, `deck`, `spec`, `unfinished`; a guideline's basis by item, as matching and a deck have items of both kinds | [The checks](#the-checks) |
| The checks' keys beyond the block's macro | The rules index's validator parses `CHECKS`; `ledare.bzl` dispatches tests and suites by fixed lists of the checks' families | The same section |
| The pools | Eight checks read the electromigration check's pool, and the hot carrier check plans one of its own beside it; the pool's planning reads the PDK's figures and a block's chosen estimates; one opt-out, the electromigration check's, is theirs all | The same section |
| The extraction's inputs and what its netlist carries | It reads the layout's cells beside the GDS and the circuit, for the dummies and a turned MIM capacitor's plates. Its netlist's header holds the GDS's hash, which ties it to a passing LVS report, the devices' points, the naming's diagnostics, and the fill's and the diffusions' estimates. A circuit's `Mosfet` holds no extracted geometry | [The layout tools](#the-layout-tools) |
| The fill's policy | `Verification.fill`'s layers, rings, marks and conductors are read by the drawing and the extraction, not by the generator alone; the fill program reads the cells and the circuit beside the GDS | [What stays in the descriptor](#what-stays-in-the-descriptor) |
| Files made from the simulator's models, read elsewhere | The device sizes' check reads the model bins; the layout views read KLayout's layer properties | [`PdkInfo`](#a-pdks-package-and-pdkinfo) |
| The simulator's configuration, read at planning | `monte_carlo_session` by the conditions and the symmetry calibration; `length_unit_m` to convert a block's mismatch override; sign-off's planner links the deck compiler's crate | [The simulator](#the-simulator) |
| The models' copy by request | The merge writes the requests that deal mismatch by device apart, so that the other solver actions don't depend on that copy of the models | The same section |
| What the runner decodes | Sweeps and saved voltages and currents; input and output noise spectra; each device's noise totals and the operating point's captures, which the spec view shows; the static channel current that the hot carrier check reads; which tests used each modelled or estimated mismatch | The same section |
| The stress read-back | The runner refuses a round whose read-back fails, before it advances, and the spec report records its counts, scales and problems | The same section |
| A PDK's files by its name at run time | The extraction's program finds the descriptor by `--pdk` and the PDK's root by its family; `pdk.py` finds the roots of the installed files and of both copies of the models; the sweep chooses its PDK at run time, and its library depends on both PDKs' sign-off files | [How a program finds its PDK's files](#how-a-program-finds-its-pdks-files) |

## The design

### A PDK's package and `PdkInfo`

A PDK's package holds its files and one call:

```starlark
ledare_pdk(
    name = "sky130A",
    descriptor = "sky130A.txtpb",
    simulator = ":ngspice",
    checks = ":checks",
    ...
)
```

`ledare_pdk` compiles the PDK's textprotos to binary, as `ledare/pdk`'s BUILD
file does today, and returns `PdkInfo`. Each field is a file or a tool of its
own, so that an action takes what it reads and an edit of one file reruns its
readers alone, as today's separate targets arrange
([pdks_and_tools.md](../internal/decisions/pdks_and_tools.md#pdks), "DRC, LVS
and extraction depend on the PDK's files that their tools read, ...").

| Field | What |
| -- | -- |
| `name` | The PDK's name, which a block's files and targets are keyed by |
| `descriptor` | The compiled descriptor |
| `simulator` | The simulator's programs and the files that they read ([The simulator](#the-simulator)) |
| `extraction`, `lvs`, `fill` | The layout tools, each a program and its files ([The layout tools](#the-layout-tools)) |
| `checks` | The PDK's list of checks and pools, each with its tool and configuration ([The checks](#the-checks)) |
| `estimates` | What the package estimates where the PDK publishes nothing ([Estimates](#estimates)) |
| `model_bins` | The sizes that the PDK's models cover, in Ledare's format, which the device sizes' check reads. The toolbox's ngspice simulator makes them from the models, as today |
| `layer_properties` | What the layout views draw the layers with, KLayout's `.lyp` files today |

Rules read `PdkInfo`. Ledare's macros also create Python targets, which need
labels at loading time, so `ledare_pdk` is a macro over the rule that creates
the PDK's libraries beside it, under names that follow from its own
(`<name>_descriptor`, ...). Ledare's macros derive those labels from the PDK's
label with one helper, in place of today's string formatting. The helper doesn't
wrap them in `Label(...)`, which would bind them to Ledare's repository: a PDK's
label is the caller's, and resolves in the caller's package, as the entry of
[blocks.md](../internal/decisions/blocks.md#all-blocks) named under
[Scope](#scope) has a caller's label strings do.

The PDK's own tests move with it, each a macro of Ledare's that the package
calls: the descriptor's file test, the conformance suite, and the tests of the
toolbox tools that it uses.

### How a block names its PDKs

A project lists its PDKs once, and each block passes the list. A PDK's package
states in a `.bzl` file what loading needs of it, as `listing.bzl`'s tables are
Starlark today, and the project's list carries that:

```starlark
# pdks/sky130A/pdk.bzl
SKY130A = struct(
    label = "//pdks/sky130A",
    checks = ...,
    estimates = ...,
)

# blocks/pdks.bzl
PDKS = {
    "gf180mcuD": GF180MCUD,
    "sky130A": SKY130A,
}

# blocks/strongarm/BUILD.bazel
ledare_block(
    name = "strongarm",
    pdks = PDKS,
    parameters_files = {
        "gf180mcuD": "parameters/gf180mcuD.txtpb",
        "sky130A": "parameters/sky130A.txtpb",
    },
    ...
)
```

A block still supports the PDKs that its parameter files are keyed by, and its
targets keep their names, `<block>_<pdk>_...`. `ledare/pdk/pdks.bzl` goes.

- **Why a `.bzl` file.** `ledare_block` creates targets for each check and each
  estimate, and Bazel fixes a package's targets before any provider exists. So
  what decides which targets exist is Starlark data: the checks' keys and
  metadata, and the estimates' names and units. A check's figures stay
  textproto, read by actions.
- **Every loading-time reader takes the block's `pdks`.** The validation of a
  block's keys, the exceptions' rule's known PDKs, and the tables that name a
  PDK today read the list that the block passes, and nothing of `ledare` names
  the two.
- **The name is checked three ways.** The key in the project's list, `PdkInfo`'s
  `name` and the descriptor's own name are the same, or `ledare_pdk` and the
  block's targets fail to build.
- **The `pdk_names` aspect** can't read a block's attribute. Its descriptors
  become a label flag, whose value is one target, a filegroup of descriptors.
  The project's `.bazelrc` sets it to a filegroup of its PDKs' descriptors,
  beside the line that applies the aspect. The flag's default is an empty
  filegroup of `ledare`'s, with which the aspect checks nothing.
- **The test that a program carries no PDK's files** takes them from the block's
  `pdks` too: from every PDK of the project's list, which is what a block
  passes, and not only from those that the block's parameter files are keyed by,
  as it reads all of `PDKS` today. It holds, at analysis, that the programs of a
  block's checks carry no PDK's installed tree and no copy of its models, which
  `REPOSITORIES` and built labels name today. Each PDK's `.bzl` file states
  those labels.

`ledare` depends on a PDK's package only from tests, which use the two real PDKs
as specimens. A dependency test holds that direction, as visibility holds that
`ledare` never depends on `blocks`.

### How a program finds its PDK's files

No program but a test finds a PDK by its name. The build writes, for each block
and PDK, a manifest in Ledare's format of what `PdkInfo` holds: the descriptor,
the checks' configurations and the estimates, the PDK's installed root, each set
of the simulator's models, and the tools. A program is given the manifest, or
the files of it that it reads, as arguments. So the extraction's `--pdk`, the
roots that `pdk.py` finds by a PDK's name and family, and the sweep's choice of
a PDK at run time read the manifest of the block that they run on, and the
sweep's library depends on no PDK's files. Tests of Ledare that want a real PDK
by name use a `testonly` helper beside the fixtures that need it.

### What stays in the descriptor

What Ledare's own code reads to draw and to state a circuit stays data in
Ledare's schema:

- the device classes by role, their cells and their sizes;
- the layers, the grid and `LayoutRules`;
- the figures that drawing and planning read: the tap distance, the voltage
  figures, the electromigration limits and the matched cuts' rules
  (`DescriptorSignoff` today);
- the fill's policy, which the drawing and the extraction read: the fill layers
  with their rings, spaces and boundaries, the conductor that the extraction
  reads each as, and the marks (`FillLayer`, `FillMark`); whether a block that
  declares mirror images gets mirrored fill (`Fill.mirrored`), which the fill's
  planning reads; and the words by which a result names the fill
  (`Fill.reading`), which the Spec line reads;
- the four neutral facts about the models named above.

The lowering and the rows place by the PDK's rules, so these can't sit behind a
check's program. A PDK therefore states some rules twice over: as data, by which
Ledare draws, and as a check, which judges what was drawn. The rows refuse a
descriptor without tap distance figures whether or not the PDK lists a tap
distance check.

`Simulation` and the tools' part of `Verification` leave `pdk.proto`: `magicrc`,
`netgen_setup`, `extraction_magicrc`, and the fill generator's script or style
with its passes and keep-outs. Each becomes the configuration of the toolbox
tool that reads it. The facts about the PDK's cells and cards, which the ngspice
simulator and the netgen LVS both write netlists by, are one configuration that
both tools take.

### The checks

A PDK lists its checks. Each entry states:

- its key, by which a block's exceptions file names it, and its words for the
  sign-off table;
- what `CHECKS` states of a check today: whether it holds a figure, so that an
  accepted shortfall states a ratio to it; whether it reads a layout, and
  whether it reads the spec's reports; whether a block may opt out of it, and
  whose opt-out it follows; whether DRC's action runs it, so that the DRC test
  reads it, which is the PDK's choice by hazard, as a hazard may be a deck's on
  one PDK and a toolbox check's on another; and whether a listed shortfall of it
  marks a block unfinished;
- for each of its items, whether its basis is a rule or a guideline. An item
  keeps the name that the check's failure gives it, which is what an exceptions
  file lists. The matching check has items of both kinds, and so has a deck,
  whose guidelines keep their published identifiers and their outputs' counts;
- one of:
  - **a toolbox check and its configuration**, the figures that the check reads,
    each with its source;
  - **a deck and its rules**, or a program of the PDK's own;
  - **unimplemented, with a reason**: the PDK says that the check matters and
    that nothing checks it.

The sign-off table lists the PDK's entries and Ledare's own invariants. It has
no line for something that the PDK doesn't list.

An unimplemented entry has no verdict. The table shows it with the PDK's reason,
no exceptions file lists a shortfall of it, and it marks no block unfinished. So
a PDK that lists DRC as unimplemented, or doesn't list it, has blocks that build
and that other blocks use, with that gap in their tables. LVS and the
post-layout spec gate a block's use on every PDK, as Ledare's invariants.

**A pool is listed on its own.** The measurements that several checks read
aren't one check's: the electromigration pool, and the channel pool that the hot
carrier check plans beside it. The PDK's list names each pool that its checks
read, with the figures that its planning reads, the estimates among them, and
the key of its opt-out. A check's entry names the pool that it reads. So a PDK
may list the voltage check without the electromigration check, and a list whose
check reads a pool that it doesn't name is refused at loading. The opt-out's key
stays `electromigration`, which exceptions files name today.

Ledare's own invariants are not a PDK's to list, as they are the block's
contract: LVS against the schematic, shorts, opens and floating conductors, the
symmetry and matching intents, and the post-layout spec. The PDK supplies the
tools that they run on, and the matching check the PDK's figures.

A check's program is of one of two shapes:

- **Geometric.** A layout and the circuit in, findings out. A deck is one, and
  so are most of `ledare/signoff`'s checks. This shape is open to a PDK's
  author.
- **Simulation-backed.** The electromigration, voltage, hot carrier, poly
  current, resistor current and diode bias checks declare measurements to a pool
  before they judge. These stay toolbox checks, which a PDK configures with its
  figures, until someone needs to write one of their own.

Every check reports in a format of Ledare's: the sign-off report's, or, of a
deck, the DRC package's, which keeps the deck's identity, its rules' and
guidelines' names, their outputs' counts and each marker's place. The sign-off
data joins the two, as today. A report tells three results apart: the check ran
and found nothing, it had nothing to read, and it couldn't measure. A check that
the PDK lists with a tool, that the block doesn't opt out of and that has
something to read must run: where it doesn't, its test fails, and no table shows
it as a result. An unimplemented entry and an opt-out have no run to miss. The
exceptions file, `unfinished`, the table and the sign-off view read these
formats and nothing of the check's own.

The checks' keys have readers beyond the block's macro: the rules index's
validator, and the dispatch of tests and suites by the checks' families. Each
reads the PDK's list and the invariants' keys.

What goes: `Signoff` as one message with a field per hazard, the reflection that
finds the hazards, `pdk_catalogues_test`, and the PDK-keyed tables of
`listing.bzl`. The typed messages of each hazard's figures stay, as the
configuration formats of the toolbox checks that read them. The fixture that
breaks a hazard to prove that its check fires becomes a macro that a PDK calls
for the checks that it lists.

### The layout tools

`PdkInfo` names a program for each, with the files that it reads:

| Tool | In | Out | Toolbox implementation |
| -- | -- | -- | -- |
| DRC | A layout | Findings | The DRC package's runner, with the PDK's deck configuration |
| Extraction | A layout, its cells, the circuit | The extraction's result ([below](#the-extractions-result)) | Magic |
| LVS | A layout, the circuit | A verdict in Ledare's format, and the tool's own report beside it | netgen |
| Fill | A drawn layout, its cells, the circuit | The filled layout, and the counts of what it left out of each placed block | The PDK's KLayout script or Magic style |

The DRC package splits along a line that it already has. Its runner, its report
format and its ledger's machinery are the tool. Its `sky130A/` and `gf180mcuD/`
directories are each PDK's deck configuration, which the PDK's package hands to
the tool; the tool's BUILD file names neither. The directories stay under
`third_party/`, as they hold material adapted from the foundries' sources.
`third_party/pdk`'s repository rules and patches stay there for the same reason,
and the PDK's package depends on them.

The fill tool's request and result are what
[fill_under_parents.md](done/fill_under_parents.md) builds: the tool fills each
block with its placers' shapes in view. The fill's policy stays in the
descriptor ([What stays in the descriptor](#what-stays-in-the-descriptor)), and
the extraction's refusal of a fill square that touches drawn metal is Ledare's
own check of the tool's result, on any PDK.

#### The extraction's result

An extracted netlist is SPICE text in the circuit today (`ExternalSpice.spice`),
in a strict grammar that the netlister parses and writes again, under a header
of comment lines that carry what else the extraction found. The extraction tool
writes one typed message instead, and no format of Ledare's holds SPICE text. It
holds:

- **the devices,** each with its cell, its nets and the parameters that the
  extraction measured of it, by the names that the PDK's cell takes them by. A
  circuit's `Mosfet` has no place for a finger's extracted geometry, so these
  are a message of the result's own;
- **the parasitic resistors and capacitors,** by their nets;
- **what the header's lines say today,** as fields: the hash of the GDS, each
  device's points, the naming's diagnostics, the count of the fill's nodes that
  were taken out, and the diffusions' estimates.

The hash still ties the result to the LVS verdict of the same layout, and a
reader refuses a result whose layout didn't pass. Step 3 moves the readers of
the header and of the netlist to the message, the deck compiler among them,
which writes the same cards from it; that the decks' bytes are the same is what
step 3's MR shows.

### The simulator

A simulator is two programs, each an action of its own:

| Program | In | Out |
| -- | -- | -- |
| Compile | A session in Ledare's format | A solver request, opaque to Ledare |
| Solve | The solver request | Results in Ledare's container |

Compile and solve are apart so that an edit of a translator reruns the
compilation alone, and a simulation only where its request's bytes changed. A
solver action's key holds its request's bytes, the models and the solve program,
as today
([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel),
"A solver action runs the kernel alone, ...").

The solve program writes its results in a container of Ledare's, so that they
are stored once, no step of Ledare's runs a program of the PDK's to read them,
and the simulator's own output format stays inside the simulator. The solve
program's closure then holds its conversion, and an edit of the conversion
reruns every simulation of the PDK. Two rules keep that edit rare:

- **The container states no meaning.** It holds, for each analysis, the sweep's
  values and named vectors of real or complex numbers, and text. What a vector
  means, an operating point's quantity or a noise analysis's total, is read from
  it by Ledare's code, which changes without a simulation running again.
- **The names are Ledare's, and the request carries them.** The compile program
  knows which of the simulator's outputs each probe and each device's quantity
  is, and writes that table into the request. The solve program renames by the
  table and reads nothing else of what it converts.

So a new quantity is a new vector that a request asks for, which changes the
request, and a simulation runs again only for that. The kernel does a part of
this today: it validates and normalizes each raw plot before it returns it. If
edits of a conversion turn out to rerun simulations often, the decoding moves
([Not chosen](#not-chosen) gives the two other places).

**The session's format** is mostly what the deck compiler reads today
(`ledare/sim/compile/compile.proto`): the fixture's circuit with what its blocks
carry beside it (the fingers' places, an extracted block's units, its scale of
the stress), the condition (corner, temperature, supplies, a gradient), and each
simulation's analyses, probes and drives. It gains what makes a session: the
members that share one reading of the circuit, each with its seed and its
sources' values.

**The results' format** is what the runner decodes today, by Ledare's names and
in stated units, each result with its member and seed:

- per analysis, the sweep's values and each saved voltage and current by the
  fixture's names;
- a noise analysis's input and output spectra, and each device's noise totals;
- the operating point's devices, with the captures that the spec view shows;
- what the sign-off checks ask for by name, never by a simulator's option: each
  MOSFET's terminal currents, and its static channel current, which is another
  quantity;
- which modelled or estimated mismatch each simulation used, which the compile
  program knows and the report names.

**The toolbox's ngspice simulator** is today's code, moved to a package of its
own:

- **its compile program** is the deck compiler (`ledare/sim/compile`);
- **its solve program** is the kernel (`ledare/sim/solver`) with the raw plot
  reader, the conversion to Ledare's container and the read-back;
- **its models** are the copies with their rules (`ledare/pdk`'s `models.py`,
  `sections.py`, `mismatch_models.py`, `stress_models.py`, `model_cards.py`),
  from which it also makes the model bins.

`Simulation` and the cell devices' file become its configuration, which each
PDK's package writes. The deck compiler stays out of the solve program's
closure, as it is out of the kernel's today (the same entry, "A solver action
runs the kernel alone, ...").

**Which models a request reads.** A simulator names its sets of models, each
with its files; the ngspice simulator has two, the ordinary copy and the one
that deals mismatch by device. A compile program writes each request into the
directory of the set that it reads, as the merge writes two directories today,
so that Bazel gives each solver action its set alone without reading a request.

**What planning reads of a simulator.** Two things that Ledare's planning reads
from `Simulation` today get neutral forms:

- **How many samples a session takes.** The simulator states it, as a figure of
  `PdkInfo`'s `simulator`, and the conditions and the symmetry calibration read
  it there.
- **A block's choice of an estimate.** The session carries the estimate's name
  and the block's decline or its own figure in physical units. The names of the
  models' parameters and the scaling to the simulator's units, which
  `compile.proto`'s `Estimate` holds today, are the translator's.

**Mismatch.** Ledare keeps what must not differ between PDKs: a device's random
values in sample k depend on k and the device's identity alone. The session
carries the seed and the units; Ledare supplies the dealing function as a
library; a compile program deals with it and applies the values to its models in
whatever way those models take them. Gradients stay as they are, as they name
nothing inside a PDK's subcircuits.

**Stress.** The session carries each finger's geometry and the block's scale.
The simulator applies the PDK's model of it. What holds that the model reached
the simulation, today the read-back of ngspice's state, is the ngspice
simulator's own to compute. Its solve program doesn't fail on it: it writes what
it found into the results, as a list of problems and a table of named counts and
scales that Ledare shows and doesn't interpret. The runner refuses a round whose
results hold a problem, before it advances, as today, and the spec report keeps
the record.

**Session sharing.** Requests that differ only in their testbenches' DC values
share a solver session today. The deck compiler says which decks may share one,
operating points and AC analyses alone, and marks the regions of each deck that
a session's members must have alike (`PreparedSession.shared` and `seams`); the
merge tool compares those regions. With an opaque request, what shares a session
is decided on the plans' data, before compilation, and the compile program is
given the session with its members. This is the largest redesign of the
proposal, and step 5 details it before building it: which simulations may share
a session (today those whose marked regions agree, on one copy of the models),
how a member's results are found in a session's, and how a later round of an
adaptive check reuses an earlier round's sessions.

**In-process callers.** Sweeps, the conformance suite and some tests simulate in
their own process through `kernel.execute` and `session_cache.py`, which
measurement_api.md kept for them and left to a later proposal of `ledare/sim`'s
([What stays open](done/measurement_api.md#what-stays-open)). They run the PDK's
two programs instead, in step 6.

### Estimates

Where a PDK publishes nothing, an estimate keeps its meaning: a named figure
with its basis and how firm it is, on by default, which a block declines or
overrides with a reason, and which every result that rests on it names. What
changes is whose it is. An estimate of a mismatch or of the stress is the
simulator's configuration, and an estimate of a check's figure is that check's;
both are the PDK package's author's, and the package's `.bzl` file lists them so
that a block's `estimate_decline` and `estimate_override` entries are checked
against the list by its exceptions' extraction, as today. A result says "with
the PDK package's estimated resistor mismatch" where it says "with Ledare's"
today.

The principle stands: no figure that the package's author chose is presented as
the foundry's.

### Conformance

Once a PDK owns how it simulates, Ledare can hold it only to what it answers.
The conformance suite becomes a macro that a PDK's package calls, and it tests
through the two programs alone:

- the corners' names: "fs" is a fast NMOS with a slow PMOS, and each passive
  corner moves the resistors and the capacitors as its letters say, alike at
  every MOSFET corner, and leaves the MOSFETs as they are;
- that resistors and capacitors are typical at every corner and match the
  descriptor's estimates;
- that fingers match parallel devices, and mismatch scales with parallel
  devices;
- that mismatch is present, and that a sample's results depend on its seed and
  its devices' identities, and not on the netlist's order or on what shares its
  session;
- a core MOSFET's noise, 1/f above a thermal floor within its physical bounds;
- the neutral facts: the stress, the diffusion's sheet resistance and each
  resistor class's thermal noise;
- that results before and after a session is shared are the same.

These are today's suite's cases
([pdks_and_tools.md](../internal/decisions/pdks_and_tools.md#pdks), "Every PDK
passes a conformance suite."), with the two on what shares a session added.

The tests that read the models' text, as today's suite partly does, are the
ngspice simulator's own.

## Steps

Each step leaves `bazel test //...` green and is one merge request or a few.
Step 3 follows step 2, whose list is what hands a PDK's deck configuration to
the DRC runner; step 4 is independent of both. A step that moves a file every
action reads reruns everything once; no step is shaped to avoid that.

1. **`ledare_pdk`, `PdkInfo` and the PDKs' packages.** The two PDKs' files move
   from `ledare/pdk` to `pdks/<pdk>`. `ledare_block` and `ledare_variant` take
   `pdks`, and every loading-time reader of the PDKs' names reads it. Every
   label built from a PDK's name comes from the helper. Each PDK's package
   states its `.bzl` file with what `listing.bzl` holds by PDK today, in today's
   shapes: `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES`, and which estimates
   it has. `CHECKS`, which is keyed by no PDK, and the descriptor's messages
   stay as they are. The `pdk_names` aspect reads its label flag. Every program
   outside tests takes the manifest or its files
   ([How a program finds its PDK's files](#how-a-program-finds-its-pdks-files)).
2. **The PDK's list of checks.** The list's format, with the pools; each toolbox
   check takes its configuration from it; the table, the exceptions' validation,
   `unfinished`, the rules index's validator and the tests' dispatch read it;
   the catalogue and its test go. A deck's entry runs the DRC package's check by
   the PDK's name, as today, until step 3 gives it the runner with the PDK's
   configuration.
3. **The layout tools.** The DRC package's runner apart from the PDKs' deck
   configurations; extraction, LVS and fill named by `PdkInfo`; the tools' part
   of `Verification` out of `pdk.proto`; the extraction's result as a typed
   message, and its readers on it. The fill tool's interface is what
   [fill_under_parents.md](done/fill_under_parents.md) builds, which is built
   first.
4. **The ngspice simulator as a package.** `Simulation`, the cell devices and
   the models' copies move to it, with the estimates of mismatch and stress. No
   interface changes yet: the deck compiler and the kernel are the same
   programs, named by `PdkInfo`. Until step 6, three of Ledare's planners still
   read the package's configuration or link its compiler: the conditions and the
   symmetry calibration, for the samples in a session and the length's unit, and
   sign-off's planner, which compiles its decks in its own process. These depend
   on the toolbox's ngspice package, not on a PDK's package, which `ledare` uses
   from tests alone from step 1 on. The test that the framework doesn't depend
   on the toolbox names the three as its exceptions, and step 6 removes them.
5. **Detail step 6**, as a section here: the session's and the results' formats,
   with everything that [The simulator](#the-simulator) lists of them, and how
   sessions are shared on the plans' data.
6. **The simulator's two programs.** Compile and solve behind `PdkInfo`, the
   solve program writing Ledare's container; the runner and the sign-off checks'
   pools on them, the in-process callers too, and step 4's three exceptions
   gone. It waited for [measurement_api.md](done/measurement_api.md)'s steps 7
   and 8, which have since left one deck compiler, so it waits only for steps 4
   and 5.

## Acceptance

- After step 1, no file of `ledare` outside tests names a PDK or a PDK's
  package, and the sign-off and qualification tables of every block, rendered
  before and after, are the same.
- After each of steps 2 to 4 and 6, the rendered tables are the same but for
  what the step says it changes: step 2 drops the lines of hazards that a PDK
  doesn't list, and the estimates' words change with their owner.
- After step 2, a fixture's list with the voltage check and its pool, and
  without the electromigration check, builds and runs its check; and a list
  whose check reads a pool that it doesn't name is refused.
- After step 3, every deck that the compiler writes of an extracted block has
  the bytes that it had before, so nothing is simulated again for it.
- Step 5 is done when its section, the formats and the sharing, is reviewed and
  merged into this proposal.
- After step 6, `pdk.proto` names no tool, and no format of Ledare's holds SPICE
  text. Beside the tables, the step shows the same results for: an adaptive
  check that reaches a late round; a Monte Carlo session that its samples share;
  a sweep that shares results, and one whose simulation fails; a spec view's
  capture; and the conformance suite's cases, each through the two programs.

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [decisions.md](../internal/decisions.md), "Ledare's reusable framework logic and tools live in `ledare`; ..." | Adds that a PDK is a package of its own, which `ledare` uses only from tests | 1 |
| "Ledare's Python names no PDK." | Its rule stands. Its reason, that a new PDK is added by data alone, is replaced: a new PDK is a package, with data and the tools that it names. `ledare/pdk`'s BUILD file holds no PDK's targets, and the aspect reads the names from its label flag | 1 |
| "Every PDK answers every hazard of `Signoff`: ..." | Replaced: a PDK lists its checks, and may list one as unimplemented with a reason. The second sentence, on figures that the foundry didn't publish, stands | 2 |
| "A block without a spec, or that lists a shortfall of `drc`, ... is unfinished" | The PDK's list says which checks' shortfalls mark a block unfinished; an unimplemented check marks none. A shortfall of `postlayout` does on every PDK, as Ledare's invariant | 2 |
| "Every layout is checked by signoff DRC and LVS." | By LVS, and by the DRC that its PDK lists | 2 |
| "A PDK's rules index moves with its checks, drawable features and techniques." | Its validator reads the PDK's list, not `CHECKS` | 2 |
| [signoff.md](../internal/decisions/signoff.md), "The DRC package configures each PDK's decks and its own rules; Ledare checks every layout with all of them." | Ledare checks every layout with the decks that its PDK's list names; the package's runner configures no PDK | 2, 3 |
| "A check's accepted shortfalls and opt-outs live in the target's exceptions file; ..." | Stands. The file is validated against the PDK's list, not `CHECKS` | 2 |
| "What a PDK doesn't publish, Ledare estimates ..." | The estimates are the PDK package's, in its files, and results name them so | 2, 4 |
| "Ledare writes the external SPICE that ngspice reads, ..." | The ngspice simulator's. The circuit holds structured devices | 3, 6 |
| "What holds Ledare's estimate of each finger's stress is what ngspice simulated: ..." | The ngspice simulator computes it and writes it into the results; the runner still refuses a round on it and the report keeps it, as a record that Ledare doesn't interpret | 6 |
| [specs.md](../internal/decisions/specs.md), "The runner plans a spec check as calls on its types' programs: ..." | The deck compilation is the PDK's compile program, of a session, after what shares it is decided | 6 |
| [netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md), "Requests that differ only in their testbenches' own sources' DC values ..." | What shares a session is decided on the plans' data, not on the decks' lines | 6 |
| "Results are reproducible, including mismatch and extraction." | Stands, and becomes part of the simulator's contract, which conformance holds | 6 |

The area entries that these summarize, in
[pdks_and_tools.md](../internal/decisions/pdks_and_tools.md) and
[netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
change with them. The entries about how ngspice's decks and models are written
become the ngspice simulator's own decisions, in a file of its package, as the
DRC package keeps its own. `third_party/drc/docs/decisions.md` changes in step
3: the package names no PDK.

## Risks

- **An interface with one implementation.** Both PDKs use ngspice, Magic, netgen
  and KLayout, so the formats will hold assumptions of those tools that nobody
  saw. No step tests for them. The user accepts that: each step makes an honest
  attempt at formats that name no tool, and what a later PDK or tool shows of
  them is fixed then ([The user's decisions](#the-users-decisions), 10). A third
  PDK, which would show them sooner, is [left for later](#left-for-later).
- **The session sharing's redesign.** It moves a decision from the decks' text
  to the plans' data, and the merge tool's and the runner's code with it. If the
  shared sessions come out differently, every result is simulated again and the
  spec reports may move within their solver tolerances.
- **`ledare.bzl` is 9,010 lines of macros keyed by a PDK's name.** Step 1
  touches most of it. The rendered tables and the layout goldens are what holds
  that nothing moved.
- **A PDK's `.bzl` file and its textprotos can disagree.** The checks' keys and
  the estimates' names are stated in Starlark for loading, and their figures in
  textproto for actions. A test of the PDK's package holds the two to each
  other, as the conformance test holds `GUIDELINE_CHECKS` to the files today.

## Open questions

1. **How do the 195 test files that load a PDK by name change?** 234 Python
   files call the module's `load`, 195 of them in test paths. The 39 others take
   the manifest
   ([How a program finds its PDK's files](#how-a-program-finds-its-pdks-files)).
   Proposed for the tests: a `testonly` helper that finds a real PDK by name,
   beside the fixtures that need it, so that most tests change one import.

2. **Under which licence are the two PDKs' packages?** `ledare/pdk`'s files are
   GPL-3.0-only, and the example blocks are Apache-2.0 so that a proprietary
   project can reuse them. A PDK's package is closer to an example than to the
   framework.

3. **Where does the toolbox live?** Proposed: under `ledare`, in packages that
   the framework's own don't depend on, which a dependency test holds. A
   top-level directory would say it more plainly and move more files.

## Not chosen

- **A Bazel toolchain, resolved by configuration.** A PDK supplies tools and
  files as a toolchain does. But resolution selects by configuration, where
  Ledare selects by target so that one build checks every PDK; building for two
  PDKs at once would need a transition on every per-PDK target, which forks the
  output tree and builds the Python and the extensions once a PDK. A block is
  not built for several PDKs from one target either: its parameters, targets and
  results are each PDK's own. A `toolchain()` can wrap a `ledare_pdk` target
  later if tools ever need choosing by execution platform, as a licensed
  simulator on its own machines would.

- **A list of hazards that every PDK must answer,** kept in Ledare, with an
  unanswered hazard shown in the table. It makes a silent gap visible and tables
  comparable across PDKs. The user decided against it: what a PDK doesn't call a
  check is not Ledare's to list, and a PDK that thinks a check matters says so,
  as unimplemented.

- **One target for a PDK's whole list of checks,** whose rule makes an action
  for each check from `PdkInfo`, so that no `.bzl` file states the list. A
  block's checks on a PDK would then be one test, where each is a test of its
  own today, with its own tag, size and cached verdict.

- **The stress read-back failing the solver action.** The spec report would not
  be written for a session that fails, where today the runner refuses the round
  and the report records what the read-back found.

- **One simulator program,** request in and results out. Every edit of a PDK's
  translator would rerun all of that PDK's simulations.

- **Decoding elsewhere than in the solve program.** The user wants results
  stored once, no cost on every read, and no simulation that runs again for a
  change in the PDK, and no place gives all three:

  | Where | Stored | A read | An edit of the decoder |
  | -- | -- | -- | -- |
  | In the solve program (chosen) | Once | Reads Ledare's container | Reruns the PDK's simulations |
  | In each reader's action | Once | Runs the PDK's decoder | Reruns the readers |
  | An action after solving | Twice | Reads Ledare's container | Reruns the decoding |

  The chosen one costs something only when a conversion changes, which the
  container's two rules keep rare. Nothing was timed, so what a read would cost
  in the second, a process started and a conversion a read, is no measured
  figure.

- **The simulator's interface as SPICE text.** It is what the kernel takes
  today. Each tool reads it a little differently, and the PDK-specific rewriting
  would stay in Ledare.

- **Splitting `Simulation` in the descriptor into a neutral part and an ngspice
  part,** and leaving the model rewriting until a second simulator exists. It
  keeps GF180MCU's and SKY130's model shapes in Ledare's format, which is what
  stands between Ledare and a third PDK.

- **Steps shaped to rerun nothing.** The provider introduced with the files in
  place, or the solver's request kept byte for byte. The user's decision: a
  rerun that an architectural change forces is acceptable; a design that reruns
  on every edit is not.

## Left for later

- Loading Ledare from another module ([Scope](#scope)).
- A fixture PDK of Ledare's own, so that `ledare`'s tests need no real one. It
  would need models to simulate with.
- Checks of a PDK's own that are simulation-backed, written on the measurement
  API.
- A third PDK, through the interfaces alone, with no edit of `ledare`: a block
  built on it through layout, DRC, LVS and the post-layout spec, with every
  change in the PDK's own package. Both PDKs here share one toolchain, so it is
  what would show whether each interface is one. The user decided against it for
  now, as a third PDK has to be maintained
  ([The user's decisions](#the-users-decisions), 9). One whose models are shaped
  unlike the two here would test the simulator's interface hardest; IHP's SG13G2
  is a candidate, of which nothing was checked.

## The user's decisions

All of 2026-11-30, but the last two, of 2026-12-01.

01. **A rule and a provider, not toolchain resolution.** "Maybe just a
    ledare_pdk rule making a PdkInfo is basically all I want/need here."
02. **The simulator is a tool of the PDK's that takes Ledare's format.** "It
    exposes a tool that simulates netlists that are described in a Ledare
    protobuf format. The PDK must then include a translator that exec:s into the
    spice tool. I'm not very fond of spice syntax because of its subtle
    differences between tools."
03. **Mismatch and stress are the PDK's to implement.** "Ledare shouldn't
    implement the how wrt mismatch and stress, it should just ask the PDK for
    it."
04. **Sign-off and DRC are the PDK's, and Ledare supplies tools.** "Ledare can
    supply a set of tools that PDKs can choose to use, various signoff checks,
    an ngspice simulator, etc. But rules and guideline checks are the PDKs."
05. **The table lists what the PDK lists.** "The sign-off table should just not
    list what the PDK doesn't list as a check. A PDK should be able to state
    that some check matters but is unimplemented."
06. **Reruns are not a constraint; thrashing is.** "We shouldn't thrash cache
    reruns but if it helps to change the architecture in a way that forces it,
    it's not such a big deal."
07. **Loading from another module is a separate project.**
08. **Results are stored once, and the solve program writes them in Ledare's
    container.** Against a decoding action of its own: "It is nice to avoid
    re-running simulation actions, but it is not so nice to always cache the
    data twice." Against decoding in every step that reads them: "We're still
    paying a cost in the hot always-on path to make it cheap to change something
    in the PDK." Of the solve program's decoding: "I think we should go for the
    first option and change it only if it turns out to be a problem."
09. **No third PDK for now.** This proposal's last step was a third PDK through
    the interfaces alone. "It would be nice to validate this work with a third
    PDK, but I don't want to pay the maintenance price of a third PDK at this
    time."
10. **The interfaces are an honest attempt, corrected later.** "I'm sure there
    will be ngspice, Magic, netgen and KLayout-isms in the API, we're going to
    have to hammer those out as we go later. For now we can just do an honest
    attempt to make the API agnostic."
