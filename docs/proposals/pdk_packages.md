<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a PDK is a package of its own, with its tools and its checks

Status: proposed on 2026-11-30, from a design discussion with the user, whose
decisions are recorded in [The user's decisions](#the-users-decisions). Nothing
is built. Revised on 2026-12-01 after an independent review, which found readers
of a PDK's facts that the design had given no place
([What crosses the boundary today](#what-crosses-the-boundary-today)).

Revised again on 2026-12-03, as three pieces of work have landed since:

- [symbolic_block_macros.md](done/symbolic_block_macros.md) made `ledare_block`
  and `ledare_variant` symbolic macros, whose attributes are typed. The dict of
  Starlark structs that this proposal had every block pass, `pdks = PDKS`, can't
  be such an attribute.
- [bazel_sweeps.md](bazel_sweeps.md) made sweeps Bazel targets. It deleted the
  in-process sweep, `local_pool.py` and `stages.py`, kept `session_cache.py` as
  `testonly` for three tests, made every sweep's target `testonly`, and keyed a
  solver session by its request's content: through `sessions_solve`, one
  configuration per pool stage, and path mapping. Its gate M, PR #75, not merged
  at this revision, has a downstream module build and sweep a block of its own.
- [arrow_waveforms.md](arrow_waveforms.md) makes a session's results a directory
  of a `session.binpb` and an Arrow file for each plot, which the kernel writes.
  Its steps 1 and 2 landed, step 3 is PR #74, and step 4 follows. Its format is
  much of the container of Ledare's that [The simulator](#the-simulator) asked
  for.

The revision records the user's decisions 11 to 17, of 2026-12-03: blocks stay
multi-PDK; the design is rule-oriented, a block's targets by stage, so that
nothing of a PDK's is read when BUILD files load; Ledare's tests may depend on a
real PDK; the PDKs' packages are `pdks/<pdk>`, under Apache-2.0; the toolbox is
`ledare/toolbox/<tool>`; a block is given its project's table of PDKs, `pdks`, a
dict from a short name to a label, and keeps the short names everywhere else;
and a pool that a PDK doesn't list is declared and makes no action. It rewrites
[How a block names its PDKs](#how-a-block-names-its-pdks),
[The checks](#the-checks), [The simulator](#the-simulator) and the
[Steps](#steps) for them, adds
[A block's targets on a PDK](#a-blocks-targets-on-a-pdk), and moves what wasn't
chosen to [Not chosen](#not-chosen).
[Where the code stands](#where-the-code-stands) is recounted at main
`aa9f748c4`, with `git grep` over the tracked files and `bazel query` of `//...`
and of `//blocks/inverter:all`, the only measurements made. Nothing was built or
prototyped, so each step's cost is an estimate from reading the code. The first
two versions' figures were counted at `79865681c` and `a150faf0e`.

## What

A PDK becomes a package that Ledare's framework doesn't name. The package states
the PDK's facts, supplies the tools that simulate, extract and check a layout on
it, and lists the checks that sign a block off. Ledare reaches all of it through
one target and its provider:

- **`ledare_pdk` and `PdkInfo`.** A PDK is a target of the rule `ledare_pdk`, in
  a package of its own, `pdks/<pdk>`, which returns `PdkInfo`. A block is given
  its project's table of PDKs, a dict from each PDK's short name to its label,
  and keys its files and names its targets by the short names, as today. Nothing
  in `ledare` builds a label from a PDK's name, and nothing of a PDK's is read
  when BUILD files load.
- **A block's targets are by stage.** What decides whether a target exists is
  known when BUILD files load: on each PDK, a block declares a fixed set of
  targets, its values, schematic, layout, extraction, LVS, spec before and after
  layout, Ledare's invariants' checks and the pools' stages. What a PDK defines,
  its list of checks, becomes actions that analysis decides from `PdkInfo`,
  inside one target, the block's sign-off on the PDK, which one test judges.
- **The simulator is the PDK's.** `PdkInfo` names two programs: one compiles a
  session stated in Ledare's protobuf formats into a request, the other solves
  the request into results in Ledare's files, a session's protobuf and its Arrow
  files. `sessions_solve` runs the second, keyed by its request's content. How a
  request becomes a SPICE deck, and how mismatch and stress reach the models, is
  the PDK's business.
- **The layout tools are the PDK's.** DRC, extraction, LVS and fill are programs
  that `PdkInfo` names.
- **The checks are the PDK's.** A PDK lists its sign-off checks. The sign-off
  table lists those and Ledare's own invariants, and nothing else.
- **Ledare keeps a toolbox, `ledare/toolbox/<tool>`.** The ngspice simulator,
  the Magic extraction, the netgen LVS, the fill, the DRC runner and the
  sign-off checks that exist today become tools that a PDK's package may use.
  The two PDKs here use all of them.

## Why

- **Adoption.** The aim is that someone can pull in Ledare, bring a PDK that
  Ledare has never heard of, and write blocks. A downstream module can load
  Ledare and sweep a block of its own on one of Ledare's PDKs (gate M, PR #75),
  but a new PDK is still added by editing `ledare/pdk`, `ledare/listing.bzl`,
  `third_party/pdk`, `third_party/drc` and `MODULE.bazel`.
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
- **Ledare's lists of checks decide a block's targets.** A block declares a
  test, its arguments and its report of each of 11 families of checks on each
  PDK, and a suite of each of 23 families; a PDK's own list can't decide what a
  macro declares as BUILD files load
  ([A block's targets on a PDK](#a-blocks-targets-on-a-pdk)).

## Scope

In scope: the boundary between `ledare` and a PDK inside this repository, the
two PDKs moved behind it, the toolbox, and the formats and tools that cross it.

Out of scope:

- **Loading Ledare from another Bazel module.** Gate M of
  [bazel_sweeps.md](bazel_sweeps.md) (PR #75) shows it: a module of its own,
  made from `project_template/`, with Ledare by `local_path_override`, declares
  a block on gf180mcuD and sweeps it, which
  `framework_tests/downstream_sweep/check.sh` builds by hand. This proposal
  keeps that script passing, an acceptance item of step 1, as its block comes to
  be given a table of Ledare's PDKs' labels.
- **A PDK of a downstream module's own**, with files, models and decks of its
  own. The design needs no edit of Ledare for one, and step 2 shows the cheap
  case: gate M's module declares a `ledare_pdk` of its own over Ledare's
  gf180mcuD files, with a list of its own. A whole PDK of a module's is
  [left for later](#left-for-later).
- **A second simulator, extractor or DRC engine.** The interfaces allow one. No
  step builds one.
- **Choosing a PDK by configuration.** See [Not chosen](#not-chosen).

## Where the code stands

Counted at main `aa9f748c4` with `git grep` over the tracked files.

| Tie | Where | Size |
| -- | -- | -- |
| Labels built from a PDK's name, `Label("//ledare/pdk:%s_..." % pdk)` | `ledare/ledare.bzl`, `ledare/pdk/answers.bzl`, `ledare/signoff/fixture_pools.bzl` and three tests' `.bzl` files | 53 lines of `ledare.bzl` build one; 59 name `//ledare/pdk:` |
| References to `//ledare/pdk:` written out, in labels, loads and comments | BUILD and `.bzl` files | 1,628 lines in 127 files, 63 of them in 15 blocks' BUILD files |
| The list of PDKs | `PDKS` and `REPOSITORIES` in `ledare/pdk/pdks.bzl`, which 21 BUILD and `.bzl` files load, among them `block_attributes.bzl`'s `processes_of` and `ledare/values.bzl` | 2 PDKs |
| Per-PDK tables read at loading time | `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES`, `ESTIMATES` and `ESTIMATE_READERS` in `ledare/listing.bzl`, which 23 files load; `ANSWERS` in `ledare/pdk/answers.bzl` | 18 estimates, each with the PDKs that have it |
| The checks' keys and families at loading time | `CHECKS` in `listing.bzl`; `_DRC_CHECKS`, `_SIGNOFF_CHECKS`, `_POOL_CHECKS`, `_TABLE_CHECKS`, `_READING_PROGRAM_CHECKS` and `BLOCK_TEST_CHECKS` in `ledare.bzl` | 29 keys; 14 families of a layout's checks, 23 of tests |
| A PDK's file found by its name | `pdk.load(name)` reads `ledare/pdk/<name>.binpb` from the runfiles of Ledare's repository; `signoff.py` and `estimates.py` alike | 224 Python files call it, as `pdk.load` or `pdk_lib.load`: 183 tests, 26 tests' fixtures and helpers, and 15 others |
| A sweep names its PDK | `ledare_sweep`'s `pdk`, a string, and its rules' | one attribute |
| The catalogue of hazards | `Signoff` in `ledare/pdk/signoff.proto`, one field per hazard, which `pdk_catalogues_test` holds every PDK to | 34 fields |
| ngspice in the descriptor | `Simulation` in `pdk.proto`; `<pdk>_cell_devices.txtpb` | see below |
| Magic, netgen and KLayout in the descriptor | `Verification` in `pdk.proto`: `magicrc`, `netgen_setup`, `extraction_magicrc`, the fill generator | one message |
| The DRC package names its PDKs | `third_party/drc/BUILD.bazel` names `@sky130` and `@gf180mcu`; `drc_check`'s `pdk` takes one of two strings | 2 directories |
| The PDKs' sources and patches | `third_party/pdk`, declared in `MODULE.bazel` | 2 repositories, 17 patches |

The 29 keys of `CHECKS` are of four kinds: the 14 hazards that the sign-off
program answers in one action (`_SIGNOFF_CHECKS`), the 2 that DRC's action
answers (`drc`, `antenna`), the 9 checks of the electromigration check's pool
(`_POOL_CHECKS`), and Ledare's 4 invariants that an exceptions file may name
(`symmetry`, `drops`, `matching`, `postlayout`).

What is in place:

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
  program is the one deck compiler. The simulator's boundary in this proposal is
  that step and the solver's, given to the PDK.
- **The block macros are symbolic.** Bazel types and checks their attributes
  before their implementations run, and none is configurable
  ([symbolic_block_macros.md](done/symbolic_block_macros.md)).
- **A session is keyed by its request's content.** Every pool's stage's sessions
  are solved by `//ledare/sim/sessions:solve`, in a configuration that names the
  stage's round, under paths that name no pool and no stage, with path mapping
  where a module's `.bazelrc` turns it on, as this repository's does
  ([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
  "A solver session is keyed by its request: ..."). So a step that plans again
  and writes the same requests reruns no simulation: each solver action is a
  cache hit by its request's bytes.
- **Results are leaving protobuf.** arrow_waveforms.md's step 3 makes a
  session's plots Arrow files that the kernel writes, and its step 4 makes the
  readings name their rows.

### A block's targets by PDK

`bazel query //blocks/inverter:all`, at `aa9f748c4`: 300 targets, 116 on each of
its two PDKs and 68 of the block's own, 23 of them its suites of the families of
checks (`inverter_<check>_tests`). Of each PDK's 116:

- 42 are the test, the arguments and the report of 14 families: DRC, the
  sign-off program's, LVS, symmetry, matching, and the 9 that read the
  electromigration check's pool;
- 21 are pools' targets, each pool's own and its stages' rounds and results: the
  spec's before and after layout, of 3 each; the symmetry check's, of 7; the
  electromigration check's, of 5; the hot carrier check's channels', of 3;
- the rest are the values, the schematic's circuit, the layout and its drawing's
  filegroups, the extraction, the pools' readings and answers, the spec checks'
  programs and tests, and 15 views.

`bazel query //...`: 49,486 targets. Among them 2,822 tests of the 11 families
that a PDK would list (the 9 of the pool, DRC's and the sign-off program's) with
as many arguments and reports, which 262 pairs of a block or variant and a PDK
declare; 254 answers files of the electromigration check's; 1,801 suites of
those families but the sign-off program's; and 4,555 pools' rounds and stages'
results.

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
| The PDKs' names at loading time | `processes_of` holds a block's and a variant's keys to `PDKS`, and `ledare/values.bzl` a `ledare_values`'; the exceptions' rule passes `PDKS` as the known PDKs; `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES` and `ESTIMATES` in `listing.bzl` name the two; Ledare's fixtures loop over `PDKS`; a sweep's `pdk` is a name | [How a block names its PDKs](#how-a-block-names-its-pdks) |
| The PDKs' names and families in an aspect | `pdk_names` reads them from a fixed dependency, `//ledare/pdk:descriptors` | The same section |
| A check's metadata | `CHECKS`' struct: `figure`, `layout`, `opt_out`, `opt_out_follows`, `deck`, `spec`, `unfinished`; a guideline's basis by item, as matching and a deck have items of both kinds | [The checks](#the-checks) |
| The checks' keys beyond the block's macro | The rules index's validator parses `CHECKS`; `ledare.bzl` declares tests, arguments, reports and suites by fixed lists of the checks' families | The same section |
| The pools | Eight checks read the electromigration check's pool, and the hot carrier check plans one of its own beside it; the pool's planning reads the PDK's figures and a block's chosen estimates; one opt-out, the electromigration check's, is theirs all | The same section |
| The extraction's inputs and what its netlist carries | It reads the layout's cells beside the GDS and the circuit, for the dummies and a turned MIM capacitor's plates. Its netlist's header holds the GDS's hash, which ties it to a passing LVS report, the devices' points, the naming's diagnostics, and the fill's and the diffusions' estimates. A circuit's `Mosfet` holds no extracted geometry | [The layout tools](#the-layout-tools) |
| The fill's policy | `Verification.fill`'s layers, rings, marks and conductors are read by the drawing and the extraction, not by the generator alone; the fill program reads the cells and the circuit beside the GDS | [What stays in the descriptor](#what-stays-in-the-descriptor) |
| Files made from the simulator's models, read elsewhere | The device sizes' check reads the model bins; the layout views read KLayout's layer properties | [`PdkInfo`](#a-pdks-package-and-pdkinfo) |
| The simulator's configuration, read at planning | `monte_carlo_session` by the conditions and the symmetry calibration; `length_unit_m` to convert a block's mismatch override; sign-off's planners link the deck compiler's crate | [The simulator](#the-simulator) |
| The models' copy by request | The merge writes the requests that deal mismatch by device apart, which the solver target solves in directories of their own, `mismatch_requests` and `mismatch_results`, so that the other solver actions don't depend on that copy of the models | The same section |
| What the runner decodes | Sweeps and saved voltages and currents; input and output noise spectra; each device's noise totals and the operating point's captures, which the spec view shows; the static channel current that the hot carrier check reads; which tests used each modelled or estimated mismatch | The same section |
| The stress read-back | The runner refuses a round whose read-back fails, before it advances, and the spec report records its counts, scales and problems | The same section |
| A PDK's files by its name at run time | The extraction's program finds the descriptor by `--pdk` and the PDK's root by its family; `pdk.py` finds the roots of the installed files and of both copies of the models; the characterization scripts and the bench tests' `data_run.py` load a PDK by its name | [How a program finds its PDK's files](#how-a-program-finds-its-pdks-files) |

## The design

### A PDK's package and `PdkInfo`

A PDK's package holds its files, its list of checks, and one target of
`ledare_pdk`:

```starlark
# pdks/sky130A/BUILD.bazel
ledare_pdk(
    name = "sky130A",
    descriptor = "sky130A.txtpb",
    simulator = ":ngspice",
    extraction = ":extraction",
    lvs = ":lvs",
    fill = ":fill",
    checks = [
        ":drc",
        ":antenna",
        ":tap_distance",
        # ...
    ],
    pools = [":electromigration_pool"],
    ...
)
```

`ledare_pdk` compiles the PDK's textprotos to binary, as `ledare/pdk`'s BUILD
file does today, and returns `PdkInfo`. Each field is a file or a tool of its
own, so that an action takes what it reads and an edit of one file reruns its
readers alone, as today's separate targets arrange
([pdks_and_tools.md](../internal/decisions/pdks_and_tools.md#pdks), "DRC, LVS
and extraction depend on the PDK's files that their tools read, ...").

**Where the packages live.** Each PDK's package is a top-level `pdks/<pdk>/`,
under Apache-2.0, as `blocks/` is, so that a project may copy one as the start
of its own PDK, as it copies a block, and the rule that a directory decides a
file's licence stays simple (`SPDX_DIRECTORIES` in `tools/lint/spdx_policy.bzl`
gains `pdks`). `ledare/` stays GPL-3.0-only, and what is adapted from the
foundries stays in `third_party/`, under its upstream licences
([The user's decisions](#the-users-decisions), 14).

**The PDK's name.** `PdkInfo.name` is `ledare_pdk`'s `pdk_name`, by default the
target's name, and a validation action of `ledare_pdk` holds the descriptor's
own name to it. A PDK's target may have any name, `@foundry//tsmc180:pdk` as
well as `//pdks/sky130A`, as a block calls each PDK by a name of its own table
that analysis holds to `PdkInfo.name`
([How a block names its PDKs](#how-a-block-names-its-pdks)).

| Field | What |
| -- | -- |
| `name` | The PDK's name, which a block's files and targets are keyed by |
| `label` | The label of the `ledare_pdk` target, by which a parent and its children are held to one PDK of a name |
| `descriptor` | The compiled descriptor |
| `simulator` | The simulator's programs and the files that they read ([The simulator](#the-simulator)) |
| `extraction`, `lvs`, `fill` | The layout tools, each a program and its files ([The layout tools](#the-layout-tools)) |
| `checks`, `pools` | The PDK's list: each entry's key, the tool that answers it and what that tool reads, as Starlark values of the entries' providers; and the list as a file in Ledare's format ([The checks](#the-checks)) |
| `estimates` | What the package estimates where the PDK publishes nothing ([Estimates](#estimates)) |
| `model_bins` | The sizes that the PDK's models cover, in Ledare's format, which the device sizes' check reads. The toolbox's ngspice simulator makes them from the models, as today |
| `layer_properties` | What the layout views draw the layers with, KLayout's `.lyp` files today |
| `installed` | The labels of the PDK's installed tree and of the simulator's copies of its models, which the test that a program carries none of them reads ([How a block names its PDKs](#how-a-block-names-its-pdks)) |

**What analysis reads, and what actions read.** Rules read `PdkInfo` at
analysis, and analysis can't read a file's content. So what decides an action is
a Starlark value: which entries the PDK lists, which tool answers each, and what
that tool reads. Those are attributes of the entries' targets, of small rules of
Ledare's (`ledare_check`, `ledare_pool`, `ledare_estimate`), typed, which
`ledare_pdk` gathers. What a program reads of an entry, its words, whether it
holds a figure, its opt-out, whether a listed shortfall marks a block
unfinished, its items' basis, are attributes too, which `ledare_pdk` writes into
one file in Ledare's format, the list, so that the exceptions' validator, the
tables and the sign-off view read a file, not a command line. The figures stay
textproto, each a tool's configuration, read by actions.

**`ledare_pdk` is a rule, not a macro.** The first version made it a macro over
the rule, which declared the PDK's Python libraries under names that follow from
its own (`<name>_descriptor`, ...), because Ledare's macros declared Python
targets whose dependencies were those libraries, and derived their labels with a
helper. Here no target of a block's depends on a PDK's own target but through
the PDK's label: a program or a test that reads a PDK's file is given it by a
rule that reads `PdkInfo`, as an argument and in its runfiles
([How a program finds its PDK's files](#how-a-program-finds-its-pdks-files)), as
`_children_arguments` gives the children test its arguments today. The helper
goes with the string formatting that it replaced.

The PDK's own tests move with it, each a macro of Ledare's that the package
calls: the descriptor's file test, the conformance suite, the test that its
entries' attributes agree with their configurations' files, and the tests of the
toolbox tools that it uses.

### How a block names its PDKs

A block is given its project's table of PDKs, a dict from a PDK's short name to
its package's label, and keeps today's short names everywhere else
([The user's decisions](#the-users-decisions), 16):

```starlark
# blocks/pdks.bzl, once per project
PDKS = {
    "gf180mcuD": "//pdks/gf180mcuD",
    "sky130A": "//pdks/sky130A",
}

# blocks/strongarm/BUILD.bazel
ledare_block(
    name = "strongarm",
    pdks = PDKS,
    parameters_files = {
        "gf180mcuD": "parameters/gf180mcuD.txtpb",
        "sky130A": "parameters/sky130A.txtpb",
    },
    requirements_files = {
        "gf180mcuD": "requirements/gf180mcuD.txtpb",
        "sky130A": "requirements/sky130A.txtpb",
    },
    ...
)
```

- **`pdks` is `attr.string_keyed_label_dict`,** typed and not configurable, as
  every attribute of the macros is. A symbolic macro takes it, a project's
  constant may list more PDKs than a block uses, and the parameter files stay
  labels (probed on Bazel 9.3.3 in the discussion of 2026-12-03). It is the
  project's table of where each name's package is, the same constant in every
  block, which `project_template/` carries. It is the first version's
  `pdks = PDKS`, which a symbolic macro takes now that it holds labels alone and
  the PDK's data comes from `PdkInfo` at analysis.
- **A block's PDKs are still the keys of its parameter files,** and its
  `processes`, as today. When the BUILD file loads, the macro holds every key of
  the block's per-PDK attributes to a key of `pdks`, where `processes_of` holds
  them to `PDKS` today, and passes the labels of the PDKs that the block uses to
  its rules. At analysis, `_block` holds each key to its `PdkInfo`'s `name`, so
  a PDK has one name across the project's files.
- **Everything else keeps today's short names:** `parameters_files`,
  `requirements_files`, `processes`, `unfinished`, `ledare_values`' `files` and
  `values`, a sweep's `pdk`, exceptions files, the reports' and the tables'
  words, and the targets' names, `<block>_<pdk>_...`.
- **Only `ledare_block` takes `pdks`.** A variant's PDKs' names come from its
  own files' keys and its `processes`, when its BUILD file loads, as today;
  their `PdkInfo` come from its block's provider at analysis, as
  `LedareBlockInfo` carries each name's `PdkInfo`, and `_block` holds each of
  the variant's names to one of its block's. A `ledare_values` and a sweep are
  checked the same way, by the block that reads them. So variants, values and
  sweeps don't restate `pdks`.
- **A PDK's target may have any name,** `{"tsmc180": "@foundry//tsmc180:pdk"}`,
  as the short name is the table's key
  ([A PDK's package](#a-pdks-package-and-pdkinfo)).
- **A parent and its children mean one PDK by a name.** Each block is given a
  table, so two blocks could map one name to two PDKs' targets, as a project's
  block and a child of another module's. `_block` holds each child's PDK of a
  name to be the parent's, by the label of the target that gave its `PdkInfo`,
  at analysis, and fails naming both, where a parent would otherwise read a
  child's cells drawn on another PDK without a word. Two `ledare_pdk` targets of
  one name, as a project's own list over Ledare's files, are different PDKs to
  it.
- **Every loading-time reader of the names reads the keys:** `processes_of`,
  `ledare_values`' check of its keys, which reads its block's at analysis, the
  exceptions' rule's known PDKs, and the fixtures that loop over `PDKS`, which
  loop over a table of Ledare's tests' own. `ledare/pdk/pdks.bzl` goes.
- **The `pdk_names` aspect** can't read a block's attribute. Its PDKs become a
  label flag, whose value is one target, a rule of Ledare's that names PDK
  targets and gives their compiled descriptors, from which the aspect's action
  reads the names and the families, as it reads `//ledare/pdk:descriptors`
  today. The project's `.bazelrc` sets it beside the line that applies the
  aspect. Its default is an empty target of `ledare`'s, with which the aspect
  checks nothing.
- **The test that a program carries no PDK's files** reads the forbidden labels
  from the `PdkInfo` of the target's PDKs (`installed`), at analysis: that the
  programs of a block's checks carry no PDK's installed tree and no copy of its
  models, which `PDKS`, `REPOSITORIES` and built labels name today. Today it
  forbids every PDK's; a block's test now forbids its own PDKs', and the
  repository's blocks together cover every PDK that they use.

`ledare` depends on a PDK's package only from tests, which use the two real PDKs
as specimens ([The user's decisions](#the-users-decisions), 13). A dependency
test holds that direction for every target of `ledare` that isn't `testonly`, as
visibility holds that `ledare` never depends on `blocks`.

*Rejected:*

- **Every per-PDK dict keyed by the PDK's label,**
  `parameters_files = {"//pdks/gf180mcuD": "parameters/gf180mcuD.txtpb"}`, which
  the user leaned to first. Bazel has no attribute of a dict from a label to a
  label, so the files would be strings that the macro resolves; the targets'
  names would take the label's name, so a PDK's target would have to be named
  after its PDK; and every per-PDK dict of every block, variant, values target
  and sweep would be keyed anew.
- **A list of the PDKs' labels beside dicts keyed by the PDK's name,** the names
  taken from the labels' names: a block would name a PDK two ways, and a PDK's
  target would have to be named after it too.

### A block's targets on a PDK

On each of its PDKs, a block with a layout and a spec declares a fixed set of
targets, `<block>_<pdk>_...`, whatever the PDK lists. Each name is today's but
those of the sign-off:

| Stage | Targets | On the inverter's PDK |
| -- | -- | -- |
| Values | `parameters`, `requirements`, their `_binary` aliases and `_file_binary` | 6 |
| Schematic | `schematic_circuit`, `children` and its arguments | 3 |
| Spec before layout | the test, `<block>_<pdk>`; `report`, `arguments`, `block_under_test`, `report_text_test`; `simulations` and its round and results | 8 |
| Layout | `layout`, `gds`, `layout_reference` and its drawing's filegroups | 10 |
| Extraction | `extraction` | 1 |
| LVS | `lvs`, `lvs_report`, `lvs_arguments` | 3 |
| Symmetry | `symmetry`, its report, arguments, readings and their baseline; its pool, of 3 stages | 12 |
| Matching | `matching`, its report, arguments, origins and their tool | 5 |
| The toolbox's layout pools | `electromigration_simulations`, of 2 stages, `hot_carriers_simulations`, of 1, `electromigration_readings` and its baseline, `pool_answers` | 11 |
| Spec after layout | `postlayout` and the same as before layout | 8 |
| Sign-off of the PDK's checks | `signoff_reports` and `signoff`, its test ([The checks](#the-checks)) | 2, where today 34 |
| Views | the layout's, the schematic's, the bench's, the spec's, the parameters', the sign-off's and the info view, with their data | 15 |

The 34 that the sign-off folds are the test, the arguments and the report of
each of the 11 families that a PDK lists, and the electromigration check's
answers file. The block's suites of 10 families go with them
([Suites and tags](#suites-and-tags)). So the inverter's 300 targets become 226:
84 on each PDK and 58 of its own. Over `//...` that is 8,466 tests, arguments
and reports, 254 answers files and 1,801 suites, less 2 for each of 262 pairs of
a block and a PDK: about 10,000 of 49,486 targets, a fifth. These are counts of
today's targets, at `aa9f748c4`, of which the design folds those named; no query
of the step's result was made, which step 2 makes.

The decision's table put "by stage" at about 15 to 25 targets on a PDK. The
count here keeps what decision 12 lists as declared, stage targets, invariants,
pools' stages, views and the values, at today's grain, and folds only what a
PDK's list decides. Folding the rest further, as a stage's arguments, tests and
filegroups into fewer targets, is [Open questions](#open-questions), 3.

A block without a layout has the values, the schematic and the spec before
layout; a sweep's variant that draws no layout has a circuit-only sign-off
target and its test, `circuit_signoff_reports` and `circuit_signoff`, in place
of today's circuit-only checks.

### How a program finds its PDK's files

Ledare's production code finds no PDK by its name or its path; Ledare's tests
may ([The user's decisions](#the-users-decisions), 13). The build writes, for
each block and PDK, a manifest in Ledare's format of what `PdkInfo` holds: the
descriptor, the list and the checks' configurations, the estimates, the PDK's
installed root, each set of the simulator's models, and the tools. A program is
given the manifest, or the files of it that it reads, as arguments, with the
files in its runfiles or its inputs. So the extraction's `--pdk`, the roots that
`pdk.py` finds by a PDK's name and family, and the characterization scripts' and
the bench tests' choice of a PDK read the manifest of the block that they run
on. The macro's Python programs and tests that depend on a PDK's library today,
the spec's block under test, the matching origins' tool, the children test, the
generated module's test and the layout golden test, take the manifest from a
rule of the block's instead.

**Tests depend on a real PDK directly.** At least one real PDK stays in this
repository, so a test of Ledare's may name one. A `testonly` helper in `ledare`,
which depends on the real PDKs' packages, gives a test a PDK's files by its
name, as `pdk.load` does today, so that most of the 209 tests, fixtures and
helpers that load a PDK by name change an import (counted at `aa9f748c4`: 224
Python files call `pdk.load` or `pdk_lib.load`, 183 tests, 26 tests' fixtures
and helpers, and 15 others, which take the manifest). Each PDK's package
declares the `testonly` library that the helper depends on, beside its
`ledare_pdk`; the dependency test lets only `testonly` targets of `ledare`
depend on it.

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

#### The list

A PDK lists its checks, each a target of `ledare_check`. Each entry states:

- its key, by which a block's exceptions file names it, and its words for the
  sign-off table. The key is the entry's name; `ledare_pdk` refuses one that
  begins with `_`, which Bazel hides as an output group, or that is an output
  group that Ledare's rules and aspects give (`pdk_names`, `gate_artifacts`);
- what `CHECKS` states of a check today: whether it holds a figure, so that an
  accepted shortfall states a ratio to it; whether it reads a layout, and
  whether it reads the spec's reports; whether a block may opt out of it, and
  whose opt-out it follows; and whether a listed shortfall of it marks a block
  unfinished. Whether DRC's action runs it becomes which tool answers it, the
  PDK's choice by hazard, as a hazard may be a deck's on one PDK and a toolbox
  check's on another;
- for each of its items, whether its basis is a rule or a guideline. An item
  keeps the name that the check's failure gives it, which is what an exceptions
  file lists. The matching check has items of both kinds, and so has a deck,
  whose guidelines keep their published identifiers and their outputs' counts;
- one of:
  - **a tool,** a target of `ledare_check_tool`: a program, its configuration
    files, the figures that it reads, each with its source, and what it reads of
    a block, the layout's cells, the circuit, the extraction, a pool's readings,
    the spec's reports. A toolbox check (`ledare/toolbox/signoff`), the DRC
    runner with a deck and its rules (`ledare/toolbox/drc`), or a program of the
    PDK's own;
  - **unimplemented, with a reason**: the PDK says that the check matters and
    that nothing checks it.

The sign-off table lists the PDK's entries and Ledare's own invariants. It has
no line for something that the PDK doesn't list.

An unimplemented entry has no verdict. The table shows it with the PDK's reason,
no exceptions file lists a shortfall of it, and it marks no block unfinished. So
a PDK that lists DRC as unimplemented, or doesn't list it, has blocks that build
and that other blocks use, with that gap in their tables. LVS and the
post-layout spec gate a block's use on every PDK, as Ledare's invariants.

Ledare's own invariants are not a PDK's to list, as they are the block's
contract: LVS against the schematic, shorts, opens and floating conductors, the
symmetry and matching intents, and the post-layout spec. The PDK supplies the
tools that they run on, and the matching check the PDK's figures. Their keys
(`symmetry`, `drops`, `matching`, `postlayout`) and their targets stay Ledare's,
declared by the macro for every PDK
([A block's targets](#a-blocks-targets-on-a-pdk)).

A check's program is of one of two shapes:

- **Geometric.** A layout and the circuit in, findings out. A deck is one, and
  so are most of `ledare/signoff`'s checks. This shape is open to a PDK's
  author.
- **Simulation-backed.** The electromigration, voltage, hot carrier, poly
  current, resistor current and diode bias checks read a pool's readings before
  they judge. These stay toolbox checks, which a PDK configures with its
  figures, until someone needs to write one of their own.

Every check reports in a format of Ledare's: the sign-off report's, or, of a
deck, the DRC package's, which keeps the deck's identity, its rules' and
guidelines' names, their outputs' counts and each marker's place. The sign-off
data joins the two, as today. A report tells three results apart: the check ran
and found nothing, it had nothing to read, and it couldn't measure. A check that
the PDK lists with a tool, that the block doesn't opt out of and that has
something to read must run: where it doesn't, the test fails it, and no table
shows it as a result. An unimplemented entry and an opt-out have no run to miss.
The exceptions file, `unfinished`, the table and the sign-off view read these
formats and the list, and nothing of the check's own.

#### The block's sign-off on a PDK

For each of a block's PDKs the macro declares two targets, whatever the PDK
lists:

- **`<block>_<pdk>_signoff_reports`,** a rule that reads `PdkInfo` at analysis
  and makes an action of each run of a tool that the PDK's list names.
- **`<block>_<pdk>_signoff`,** a test of them all.

**A run is an action.** The entries that name one tool target are answered by
one run of it, as the DRC package's decks answer `drc` and `antenna` in one
action today, and the sign-off program fourteen hazards in another. Each run's
report is its own action's output, cached on its own: an edit of one tool's
configuration reruns that run alone. A run's inputs are what its tool's target
says that it reads. Today's 25 entries of the two PDKs are 11 runs on each, as
they are 11 actions today ([Open questions](#open-questions), 1).

**An output group of each entry,** named by its key, holds the report of the run
that answers it, so that

```shell
bazel build //blocks/inverter:inverter_gf180mcuD_signoff_reports --output_groups=drc
bazel build //blocks/... --output_groups=drc
```

run DRC alone, of one block or of every block on every PDK that lists it. A
target without the group builds nothing of it. The default outputs are every
run's report.

**The test judges every entry.** It reads the reports and a file of arguments
that the reports' target writes, by the tests' Rust program, which judges each
check by what the block's exceptions file lists, as the 14 tests of a layout's
checks each judge one today. It writes the JUnit file that Bazel names in
`XML_OUTPUT_FILE`, with a test case for each entry of the list, in its order:
passed; failed, with the check's findings; or skipped, with the reason, of an
unimplemented entry, of a check that the block opts out of, and of one that the
filter leaves out. It passes where every case does. It is small, as every test
of a check is today, since it reads reports and runs nothing. Its tag stays
`ledare_check_signoff`, so `//blocks:signoff_tests` runs every block's.

**`--test_filter`** reaches a test as `TESTBRIDGE_TEST_ONLY`. The test reads it
as check keys, separated by commas, a key with a leading `-` left out, as
`--test_tag_filters` reads tags, and judges the others as skipped. A key that
the PDK doesn't list judges nothing there and says so in the log, so that one
filter runs across blocks whose PDKs list different checks
([Open questions](#open-questions), 2). Bazel gives the filter to every test of
the invocation, so a run of one check across blocks names the sign-off tests
alone:

```shell
bazel test //blocks:signoff_tests --test_filter=drc
```

**Two targets, not one.** The tables, the views and a sweep's table read the
reports' target, as they read each report's target today, and none of them
depends on a test; the test's runfiles are the reports and their arguments.

**The name.** `<block>_<pdk>_signoff` is today the test of the sign-off
program's fourteen hazards. It becomes the test of every entry that the PDK
lists.

#### Pools

A pool is listed on its own, as a target of `ledare_pool`. The measurements that
several checks read aren't one check's: the electromigration pool, and the
channel pool that the hot carrier check plans beside it. A pool entry names its
kind, the figures that its planning reads, the estimates among them, and the key
of its opt-out. A tool names the pool whose readings it reads. So a PDK may list
the voltage check and the electromigration pool without the electromigration
check, and a list whose tool reads a pool that it doesn't name is refused at
analysis, by `ledare_pdk`. The opt-out's key stays `electromigration`, which
exceptions files name today.

A pool's stages must be targets declared when BUILD files load: each stage is a
configuration of the solver target, reached by a dependency edge from a round of
the pool's own
([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
"A pool's stages are declared by the number that its block or its variant
states: ..."). A PDK's list is read at analysis. So:

- **The macro declares each of the toolbox's pool kinds for every PDK of a block
  with a layout** ([The user's decisions](#the-users-decisions), 17), as it
  declares both today, under today's names, with the stages that the toolbox
  states of each kind: the electromigration pool's 2 and the channel pool's 1.
  Each round, the readings and the answers read `PdkInfo`, and where the PDK
  lists no pool of their kind they make no action and give empty results.
  Nothing reads them then, and they are manual, as every pool's target is today,
  so they cost the loading and the analysis of targets that exist today, and no
  action. A new pool kind of the toolbox's is declared for every PDK too.
- *Rejected:* a pool of a kind that the PDK states, its stages chosen at
  analysis. Its stages would be the PDK's data, needed when BUILD files load. A
  PDK's own pool kind is [left for later](#left-for-later), with the
  simulation-backed checks of a PDK's own. And slots of pools that the PDK fills
  at analysis, `pool_0`, `pool_1`: the same need, for each slot's stages.

The symmetry check's pool and the spec's pools are Ledare's, declared as today.

#### What reads the list at analysis

- **The exceptions' extraction** takes the `PdkInfo` of the target's PDKs, from
  the block's `pdks` or its block's provider, and reads each PDK's list file as
  an input: it validates each process's entries against that PDK's list and
  Ledare's invariants' keys, where it reads `CHECKS`' arguments today, and gives
  a guideline's basis by item from the list, where `GUIDELINE_CHECKS` and
  `GUIDELINE_MATCHING_RULES` give it today. A `ledare_exceptions` file whose
  readers are on different PDKs is validated by process, each against its PDK's
  list.
- **Estimates.** The extraction validates a block's `estimate_decline` and
  `estimate_override` entries against the PDK's estimates, from the list file,
  where it reads `ESTIMATES` today. Its files of what a block takes are declared
  at analysis: per process, one of each kind that an action reads (mismatch,
  stress, planned), as today, and one of the reasons of each reader: the spec's,
  the tables', and the sign-off test's, which reads the reasons of every
  estimate of its checks' figures where today each check's test reads its own
  ([Estimates](#estimates)).
- **`unfinished`** stays an attribute of the block, as it decides whether `name`
  is usable, which is chosen when BUILD files load. The extraction holds it to
  the exceptions file by the list's entries whose listed shortfall marks a block
  unfinished, where it holds it by `CHECKS`' today. `postlayout` marks a block
  unfinished on every PDK, as Ledare's invariant.
- **The sign-off table and the sign-off view** read the sign-off reports'
  target's provider: each entry's key, words, report or reason, and the items'
  basis. Their lines are the PDK's entries, in the list's order, then the
  invariants', whose reports they find by the targets' fixed names. The
  qualification table reads the spec's reports and the spec's file of reasons,
  as today.
- **The rules index's validator** reads the PDK's list, not `CHECKS`.
- **The `pdk_names` aspect** reads the PDKs of its label flag
  ([How a block names its PDKs](#how-a-block-names-its-pdks)).

#### Suites and tags

The tags `ledare_check_<check>` and the suites `<name>_<check>_tests` of the 10
families that the sign-off test now judges go: `drc`, `electromigration`,
`voltages`, `resistor_currents`, `preferred_resistor_currents`,
`high_voltage_wells`, `poly_currents`, `narrow_poly`, `hot_carriers` and
`diode_bias`, with `//blocks:<check>_tests` of each. A block and a variant keep
13 of today's 23: the invariants' (`lvs`, `symmetry`, `matching`, `spec`,
`postlayout`), the framework's (`children`, `circuit_parity`,
`generated_module`, `layout_golden`, `purity`, `signoff_imports`,
`check_imports`) and `signoff`, which tags the sign-off test.

What replaces running one check across blocks: `--test_filter` on the sign-off
tests, which judges it, and `--output_groups` on any targets, which builds its
runs without judging them (above).

#### What it loses, and what it gains

The user's decision 12 accepts these, recorded here so that a step doesn't
rediscover them:

- **Per-check test targets, tags and suites,** and a size and a timeout per
  check, for the checks that a PDK lists. Every such test is small today.
- **`bazel test --test_filter=drc` still builds every other run's report
  first,** as the sign-off test depends on them all. `--output_groups=drc`
  builds DRC's run alone, but judges nothing.
- **One line per check in `bazel test`'s summary:** there is one per block and
  PDK, with the checks in its `test.xml` and its log.
- **A cached verdict per PDK, not per check:** a change of one run's report
  reruns the judging of every entry, which reads reports and runs nothing.

What it gains: far fewer targets, about a fifth of the repository's
([A block's targets on a PDK](#a-blocks-targets-on-a-pdk)), so faster loading
and analysis, which step 2 measures; and a PDK that is just a target with a
provider, so that a PDK that nobody told Ledare about needs no change to Ledare.

#### What goes

`Signoff` as one message with a field per hazard, the reflection that finds the
hazards, `pdk_catalogues_test`, the PDK-keyed tables of `listing.bzl`, and of
`CHECKS` and of ledare.bzl's lists of families all but the invariants' keys. The
typed messages of each hazard's figures stay, as the configuration formats of
the toolbox checks that read them. The fixture that breaks a hazard to prove
that its check fires becomes a macro that a PDK calls for the checks that it
lists.

### The layout tools

`PdkInfo` names a program for each, with the files that it reads:

| Tool | In | Out | Toolbox implementation |
| -- | -- | -- | -- |
| DRC | A layout | Findings | The DRC package's runner, with the PDK's deck configuration |
| Extraction | A layout, its cells, the circuit | The extraction's result ([below](#the-extractions-result)) | Magic |
| LVS | A layout, the circuit | A verdict in Ledare's format, and the tool's own report beside it | netgen |
| Fill | A drawn layout, its cells, the circuit | The filled layout, and the counts of what it left out of each placed block | The PDK's KLayout script or Magic style |

DRC is a tool that the PDK's list names, run by the sign-off reports' target
([The checks](#the-checks)); extraction, LVS and fill are the stages' targets'
own. Each is a package of the toolbox, `ledare/toolbox/<tool>`
([The user's decisions](#the-users-decisions), 15): `extraction` (Magic), `lvs`
(netgen), `fill`, and `drc`.

The DRC package splits along a line that it already has. Its runner, its report
format and its ledger's machinery are the tool, and stay in `third_party/drc`,
as they hold third-party code; `ledare/toolbox/drc` holds an alias of the
runner, by which a PDK's package names it, and the DRC logic that Ledare writes,
as the arguments of DRC's run and its reading of the package's report. The
package's `sky130A/` and `gf180mcuD/` directories are each PDK's deck
configuration, which the PDK's package hands to the tool; the tool's BUILD file
names neither. The directories stay under `third_party/`, as they hold material
adapted from the foundries' sources. `third_party/pdk`'s repository rules and
patches stay there for the same reason, and the PDK's package depends on them.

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

A simulator is two programs, run by Ledare's rules:

| Program | In | Out | Run by |
| -- | -- | -- | -- |
| Compile | A session in Ledare's format | A solver request, opaque to Ledare, and the names of the plots that solving it writes | The planning of a pool's round |
| Solve | The solver request | A session's results in Ledare's files | `sessions_solve`'s template, an action a session |

Compile and solve are apart so that an edit of a translator reruns the
compilation alone, and a simulation only where its request's bytes changed. A
solver action's key holds its request's bytes, the set of models that it reads,
the solve program's closure, its environment and its command line, whose paths
path mapping maps: no pool, stage, block or package
([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
"A solver session is keyed by its request: ..." and "A solver action runs the
kernel alone, ...").

**The solve program behind `sessions_solve`.** The solver target's template
(`_solve` in `ledare/spec/simulation.bzl`) runs, for each request of a round's
directory, the program that the round's `_SessionsInfo` names: today the kernel,
the round's `_kernel`. A round takes it from its PDK's `PdkInfo` instead,
entered in the build's configuration as the kernel is, so that the stage's
setting stays out of the exec configuration and every round shares one analysis
of it. What the template gives the program is its interface, the same for every
PDK's: the request, the results' files that the template declared, and the model
set's directory, each a `File` argument that path mapping maps; one CPU and
`SINGLE_CPU_ENV`; and `supports-path-mapping`. A solve program that reads a path
of its own breaks the sharing of sessions across pools and stages, which
[Conformance](#conformance) tests, as the sharing test holds it of the kernel
today (`ledare/sim/sessions/sharing_test`).

**The models' sets.** A simulator names its sets of models, each a directory;
the ngspice simulator has two, the ordinary copy and the one that deals mismatch
by device. `sessions_solve` has the two as fixed directories today, `requests`
and `mismatch_requests` with their results; it comes to have a pair of each set
that the simulator names, `<set>_requests` and `<set>_results`, chosen at
analysis from `PdkInfo`. A compile program writes each request into the
directory of the set that it reads, as the merge writes two today, so that Bazel
gives each solver action its set alone without reading a request.

**The compile program behind the planning.** Today a measurement type's round
plans in data, the deck compiler (`ledare/sim/compile`) compiles the plans in an
action of its own (`LedareMeasurementCompile`, `_compiled` in simulation.bzl),
the runner writes the requests, and the merge tool (`LedareMerge`) gathers a
stage's requests into sessions, named by their digests. Sign-off's planners
compile their decks in their own processes, linking the compiler's crate. The
PDK's compile program takes the deck compiler's place in the first, and the
planners give it their sessions instead of linking it. It writes, beside each
request, the names of the plots that solving it writes, which the solver
target's template declares before the solve program runs; the merge tool writes
them today, from the decks, which it reads (`plots/<digest>/`,
arrow_waveforms.md's [Results](arrow_waveforms.md#results)).

**The results: what Arrow's format already gives.** From arrow_waveforms.md's
step 3, a session's results are a directory: `<digest>/session.binpb`, with the
request's digest and the text outputs, and `<digest>/<plot>.arrow` for each
plot, which the kernel writes a batch at a time. A plot's columns are float64, a
complex vector two of them, each with its vector's name and kind in its
metadata, the plot's name and the format's version in the schema's; the writer's
options and version fix the bytes; and two crates alone name an Arrow type, the
writer, which the kernel links, and the reader, which it doesn't, so that an
edit of the reader reruns no simulation. A session of several members names each
member's outputs `m<position>_...`. That is the container's layout and encoding,
and it holds the two rules that this proposal asked of the container, as it
holds only named vectors of numbers and text, and states no meaning. What it
doesn't give, which step 5 designs:

- **Ledare's names.** The vectors carry ngspice's names, `v(...)`, `i(...)` and
  a device's `@m...[...]`, which Ledare's readers parse. The compile program
  knows which of the simulator's outputs each probe and each device's quantity
  is, and writes that table into the request; the solve program names each
  column by Ledare's name from it, and reads nothing else of what it converts.
- **Units,** which a column's metadata doesn't state: in the table, by a kind of
  Ledare's.
- **The read-back's record.** Ledare's readers read the stress read-back from
  the text outputs and hold a session to it. The solve program writes what it
  found into `session.binpb`, as a list of problems and a table of named counts
  and scales.
- **Each member's seed, and which modelled or estimated mismatch it used,**
  which the plans name today.
- **Which plots a request writes,** stated by the compile program, as above.

So a new quantity is a new vector that a request asks for, which changes the
request, and a simulation runs again only for that. The solve program's closure
holds its conversion, and an edit of the conversion reruns every simulation of
the PDK; the table and the container's two rules keep that edit rare. If edits
of a conversion turn out to rerun simulations often, the decoding moves
([Not chosen](#not-chosen) gives the two other places).

**The session's format** is mostly what the deck compiler reads today
(`ledare/sim/compile/compile.proto`): the fixture's circuit with what its blocks
carry beside it (the fingers' places, an extracted block's units, its scale of
the stress), the condition (corner, temperature, supplies, a gradient), and each
simulation's analyses, probes and drives. It gains what makes a session: the
members that share one reading of the circuit, each with its seed and its
sources' values.

**The results' format** holds what the runner decodes today, by Ledare's names
and in stated units, each result with its member and seed:

- per analysis, the sweep's values and each saved voltage and current by the
  fixture's names;
- a noise analysis's input and output spectra, and each device's noise totals;
- the operating point's devices, with the captures that the spec view shows;
- what the sign-off checks ask for by name, never by a simulator's option: each
  MOSFET's terminal currents, and its static channel current, which is another
  quantity;
- which modelled or estimated mismatch each simulation used, which the compile
  program knows and the report names.

**The toolbox's ngspice simulator** is today's code, as a package,
`ledare/toolbox/ngspice`:

- **its compile program** is the deck compiler, from `ledare/sim/compile`;
- **its solve program** is the kernel, from `ledare/sim/solver`, with the Arrow
  writer that it links, and, at step 6, the renaming by the table and the
  read-back;
- **its models** are the copies with their rules, from `ledare/pdk`'s
  `models.py`, `sections.py`, `mismatch_models.py`, `stress_models.py` and
  `model_cards.py`, from which it also makes the model bins.

What Ledare's framework keeps of `ledare/sim`, the session's and the results'
formats, the Arrow crates and the readers of a result, stays there.

`Simulation` and the cell devices' file become its configuration, which each
PDK's package writes. The deck compiler stays out of the solve program's
closure, as it is out of the kernel's today.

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
it found into the results, which Ledare shows and doesn't interpret. The runner
refuses a round whose results hold a problem, before it advances, as today, and
the spec report keeps the record.

**Session sharing.** Two sharings are apart now. Across pools, stages and
branches, a session is found again by its request's content, whatever made the
request; that holds of an opaque request too. Within a stage, requests that
differ only in their testbenches' DC values are merged into one session: the
deck compiler says which decks may share one, operating points and AC analyses
alone, and marks the regions of each deck that a session's members must have
alike (`PreparedSession.shared` and `seams`); the merge tool compares those
regions. With an opaque request, what is merged into a session is decided on the
plans' data, before compilation, and the compile program is given the session
with its members. This is the largest redesign of the proposal, and step 5
details it before building it: which simulations may share a session (today
those whose marked regions agree, on one copy of the models), how a member's
results are found in a session's, and how a later round of an adaptive check
reuses an earlier round's sessions.

**In-process callers.** Tests and tools still simulate in their own process
through `kernel.execute` (`ledare/sim/kernel.py`), which arrow_waveforms.md's
step 3 has write a session's directory where its caller says:

- `ledare/spec/data_run.py`, for the bench tests and the characterization
  scripts of five blocks: the current DAC, the double tail, the mirror bank, the
  OTA and the StrongARM;
- `ledare/spec/measurements/framework/measured.py` and
  `ledare/spec/measurements/testing/testing.py`, for the measurement types'
  tests on fixtures of their own;
- `ledare/spec/measurements/framework/sessions.py` with `session_cache.py`,
  `testonly`, for the conformance, stress subcircuits and Monte Carlo tests,
  which share sessions within their process;
- twelve test files that call it directly, the kernel's, the decoder's and the
  deck tests among them.

The sweeps proposal kept them in process for now (its decision 3). At step 6
they run the PDK's two programs, compile and then solve, as processes, through
one helper in `kernel.execute`'s place.

### Estimates

Where a PDK publishes nothing, an estimate keeps its meaning: a named figure
with its basis and how firm it is, on by default, which a block declines or
overrides with a reason, and which every result that rests on it names. What
changes is whose it is. An estimate of a mismatch or of the stress is the
simulator's configuration, and an estimate of a check's figure is that check's;
both are the PDK package's author's. Each is a target of `ledare_estimate`,
whose attributes state what `ESTIMATES` states of it today, what it fills, its
figures' names, its unit and whether the pool's planning reads it, and which the
check's tool or the simulator names. `ledare_pdk` gathers them into `PdkInfo`
and writes them into the list's file, against which a block's `estimate_decline`
and `estimate_override` entries are checked by its exceptions' extraction, as
today. A result says "with the PDK package's estimated resistor mismatch" where
it says "with Ledare's" today.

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
- that results before and after a session is shared are the same;
- that the solve program's action for a request is a cache hit across two pools
  at two stages, as `sessions_solve`'s sharing test holds of the kernel.

These are today's suite's cases
([pdks_and_tools.md](../internal/decisions/pdks_and_tools.md#pdks), "Every PDK
passes a conformance suite."), with the three on what shares a session added.

The tests that read the models' text, as today's suite partly does, are the
ngspice simulator's own.

## Steps

Each step leaves `bazel test //...` and `bazel test //framework_tests/...`
green, and is one merge request or a few. A step that moves a file that every
action reads reruns everything once; no step is shaped to avoid that. With
sessions keyed by content, a step that plans again and writes the same requests
reruns no simulation: each solver action is a cache hit.

The order: step 1 waits until arrow_waveforms.md's step 4 has merged, as both
edit the pool rules and step 1 reruns every simulation once by moving the PDK's
files. Steps 2 and 4 follow step 1, step 3 follows step 2, whose list hands a
PDK's deck configuration to the DRC runner, and step 6 follows steps 4 and 5.
Steps 4 to 6 are written on Arrow's results.

1. **`ledare_pdk`, `PdkInfo`, the PDKs' packages, and blocks that name them by
   label.** The two PDKs' files move from `ledare/pdk` to `pdks/<pdk>`, under
   Apache-2.0, each with its `ledare_pdk` target and its `testonly` library;
   `SPDX_DIRECTORIES` and LICENSING.md gain `pdks`. `ledare_block` takes `pdks`,
   which every block's call passes, from `blocks/pdks.bzl` here, from a table of
   Ledare's tests' own in a fixture, and from `project_template/` in a new
   project; `LedareBlockInfo` carries each name's `PdkInfo`, from which a
   variant, a `ledare_values` and a sweep take theirs. Every loading-time reader
   of the PDKs' names reads the keys of `pdks`, and `ledare/pdk/pdks.bzl` goes.
   Every label built from a PDK's name goes: the rules take the PDK's target, or
   the block's provider, and read `PdkInfo`. What `listing.bzl` holds by PDK,
   `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES` and which estimates each PDK
   has, moves into `PdkInfo` in today's shapes, attributes of `ledare_pdk`.
   `CHECKS`, which is keyed by no PDK, and the per-check targets stay as they
   are until step 2. The `pdk_names` aspect reads its label flag. Every program
   outside tests takes the manifest or its files, and the tests that load a PDK
   by name take the `testonly` helper
   ([How a program finds its PDK's files](#how-a-program-finds-its-pdks-files)).
   Gate M's module passes its block
   `pdks = {"gf180mcuD": "@ledare//pdks/gf180mcuD"}`. Reruns every action that
   reads a PDK's file, every simulation among them, once.
2. **The PDK's list of checks, and the sign-off by stage.** `ledare_check`,
   `ledare_check_tool`, `ledare_pool` and `ledare_estimate`; each PDK's list,
   with its pools; each toolbox check's configuration from its tool's target;
   `<block>_<pdk>_signoff_reports` and the sign-off test, with their output
   groups, JUnit cases and `--test_filter`; the 11 families' per-check targets,
   the electromigration check's answers target, and 10 families' tags and suites
   go; the layout pools declared for every PDK and planning nothing where
   unlisted; the exceptions' validation, `unfinished`, the tables, the sign-off
   view, the rules index's validator and a sweep's table read the list; the
   catalogue and its test go. The toolbox's sign-off checks, with the planners
   and the readings' program of its pool kinds, move to
   `ledare/toolbox/signoff`. A deck's entry runs the DRC package's check by the
   PDK's name, as today, until step 3 gives it the runner with the PDK's
   configuration. Reruns every report of the PDK's checks, whose outputs move
   into the sign-off target, whose figures move from the catalogue into the
   tools' configurations and whose programs move; every planning round of the
   layout pools, whose answers and planners move; the readings, the tables and
   the views. No simulation: the planning writes the same requests.
3. **The layout tools.** The DRC package's runner apart from the PDKs' deck
   configurations; extraction, LVS and fill named by `PdkInfo`, and moved to
   `ledare/toolbox/extraction`, `lvs` and `fill`; `ledare/toolbox/drc`, the
   alias of the runner and Ledare's DRC logic; the tools' part of `Verification`
   out of `pdk.proto`; the extraction's result as a typed message, and its
   readers on it. The fill tool's interface is what
   [fill_under_parents.md](done/fill_under_parents.md) builds, which is built
   first. Reruns DRC, LVS, extraction and fill, every reader of an extraction,
   and the deck compilations; no simulation, as the decks keep their bytes.
4. **The ngspice simulator as a package, behind `PdkInfo`.** The deck compiler,
   the kernel and the models' rules move to `ledare/toolbox/ngspice`, and
   `Simulation`, the cell devices and the models' copies become its
   configuration, with the estimates of mismatch and stress;
   `kernel_closure_test` pins the kernel's new paths. `PdkInfo` names its
   compile program, the deck compiler, and its solve program, the kernel: the
   compile actions run the first, and `sessions_solve`'s template the second,
   which a round takes from its PDK ([The simulator](#the-simulator)), with a
   pair of directories for each set of models that the simulator names. No
   interface changes: the programs are today's. Until step 6, three of Ledare's
   planners still read the package's configuration or link its compiler: the
   conditions and the symmetry calibration, for the samples in a session and the
   length's unit, and sign-off's planners, which compile their decks in their
   own processes. These depend on the toolbox's ngspice package, not on a PDK's
   package, which `ledare` uses from tests alone from step 1 on. The test that
   the framework doesn't depend on the toolbox names the three as its
   exceptions, and step 6 removes them. The step also mends a known transient
   error of the solver's wiring, which waits for a change of the solver's rule:
   in a fresh output base with Build without the Bytes, a pool's "Removing stale
   results" action and the solver's template expansion both fetch the pool's
   `requests_<n>` directory, the one directly and the other through the solver
   target's `requests` link to it; the two downloads write the same files under
   two names, one fails with `Permission denied`, and Bazel reports a remote
   cache error and retries, which succeeds and overwrites the failed attempt's
   execution log. Gate M's downstream run and the Arrow waveforms work saw it on
   main. The mend is for both to read one artifact, which changes the solver's
   rule in `ledare/spec/simulation.bzl`. Reruns every simulation once, by the
   accounts of those who saw the error, for the mend; the compile actions where
   the compiler's path or its configuration's changes; and no reader of a
   result, whose bytes don't change.
5. **Detail step 6**, as a section here, on arrow_waveforms.md's results: the
   session's and the results' formats, with everything that
   [The simulator](#the-simulator) lists of them and what Arrow's format leaves
   to them, and how sessions are merged on the plans' data. Reruns nothing.
6. **The simulator's two programs.** Compile and solve behind `PdkInfo`, the
   solve program writing Ledare's names, units and read-back into the session's
   directory; the runner and the sign-off checks' pools on them, the in-process
   callers too, and step 4's three exceptions gone. It waited for
   [measurement_api.md](done/measurement_api.md)'s steps 7 and 8, which have
   since left one deck compiler, so it waits only for steps 4 and 5. Reruns
   every simulation and every reader of a result.

## Acceptance

- **After step 1,** no file of `ledare` outside tests names a PDK or a PDK's
  package, `ledare/pdk/pdks.bzl` is gone, and the sign-off and qualification
  tables of every block, rendered before and after, are the same.
  `framework_tests/downstream_sweep/check.sh` passes, its block given
  `pdks = {"gf180mcuD": "@ledare//pdks/gf180mcuD"}` and its sweep's `pdk` still
  `"gf180mcuD"`.
- **After each of steps 2 to 4 and 6,** the rendered tables are the same but for
  what the step says it changes: step 2 drops the lines of hazards that a PDK
  doesn't list, and the estimates' words change with their owner.
- **After step 2:**
  - a fixture's list with the voltage check and the electromigration pool, and
    without the electromigration check, builds and runs its check; a list whose
    tool reads a pool that it doesn't name is refused at analysis; and a PDK
    that lists no layout pool has pools that make no action;
  - the sign-off test writes a JUnit case for each entry, passed, failed or
    skipped, judges only the checks that `--test_filter` names, and passes a
    filter of a key that its PDK doesn't list; `--output_groups=<key>` builds
    that entry's run alone;
  - every solver action of the step's build is a cache hit;
  - the step records `bazel query //...`'s count of targets, and a new server's
    loading and analysis of `//blocks/...`, before and after;
  - gate M's module declares a `ledare_pdk` of its own over Ledare's gf180mcuD
    files, with a list that leaves out a check, and its block on it builds and
    passes its sign-off test, with no edit of Ledare's for it.
- **After step 3,** every deck that the compiler writes of an extracted block
  has the bytes that it had before, so nothing is simulated again for it.
- **After step 4,** every session's results are the bytes that they were, though
  every solver action ran again; a fresh output base with Build without the
  Bytes builds a pool with no remote cache error.
- **Step 5** is done when its section, the formats and the merging, is reviewed
  and merged into this proposal.
- **After step 6,** `pdk.proto` names no tool, and no format of Ledare's holds
  SPICE text. Beside the tables, the step shows the same results for: an
  adaptive check that reaches a late round; a Monte Carlo session that its
  samples share; a session shared by two pools at two stages, a cache hit; a
  sweep's variant whose simulation fails; a spec view's capture; and the
  conformance suite's cases, each through the two programs.

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [decisions.md](../internal/decisions.md), "Ledare's reusable framework logic and tools live in `ledare`; ..." | Adds that a PDK is a package of its own, `pdks/<pdk>`, a target with a provider, which `ledare` uses only from tests; and that the tools that a PDK may use are the toolbox, `ledare/toolbox/<tool>`, which the framework's packages don't depend on | 1, 2 to 4 |
| [LICENSING.md](../../LICENSING.md) and `SPDX_DIRECTORIES` | `pdks/` is Apache-2.0, as `blocks/` is | 1 |
| "Ledare's Python names no PDK." | Its rule stands. Its reason, that a new PDK is added by data alone, is replaced: a new PDK is a package, with data and the tools that it names. `ledare/pdk`'s BUILD file holds no PDK's targets, and the aspect reads the names from its label flag | 1 |
| [pdks_and_tools.md](../internal/decisions/pdks_and_tools.md), "PDK selection per target, not a global flag." | Stands: a block supports the PDKs that its parameter files are keyed by, each a name of its project's table, `pdks` | 1 |
| [blocks.md](../internal/decisions/blocks.md), "`ledare_block` states a block's loading-time facts, and makes its checks from its target." | A block is given its project's table of PDKs; a variant's come from its block's provider; what a PDK lists is decided at analysis, inside the sign-off's target, and decides no target | 1, 2 |
| blocks.md, "Generated checks have a tag per check and aggregate suites over the real blocks and their variants." | The checks that a PDK lists have no tag or suite of their own: one sign-off test per block and PDK, tagged `ledare_check_signoff`, judges them, and one check across blocks is `--test_filter` on `//blocks:signoff_tests`. The invariants' and the framework's tags and suites stand | 2 |
| "Every PDK answers every hazard of `Signoff`: ..." | Replaced: a PDK lists its checks, and may list one as unimplemented with a reason. The second sentence, on figures that the foundry didn't publish, stands | 2 |
| [signoff.md](../internal/decisions/signoff.md), "Every check of a layout is a build action that writes its report, whether or not the layout passes, and a test that reads it." | For a PDK's checks: a run of each tool is an action of the block's sign-off target, in an output group of each entry that it answers, and one test reads them all. Ledare's invariants keep a test each | 2 |
| signoff.md, "A block that lists what a foundry or its use rejects is unfinished: ..." | The PDK's list says which checks' shortfalls mark a block unfinished; an unimplemented check marks none. A shortfall of `postlayout` does on every PDK, as Ledare's invariant | 2 |
| decisions.md, "Every layout is checked by signoff DRC and LVS." | By LVS, and by the DRC that its PDK lists | 2 |
| "A PDK's rules index moves with its checks, drawable features and techniques." | Its validator reads the PDK's list, not `CHECKS` | 2 |
| signoff.md, "The DRC package configures each PDK's decks and its own rules; Ledare checks every layout with all of them." | Ledare checks every layout with the decks that its PDK's list names; the package's runner configures no PDK | 2, 3 |
| "A check's accepted shortfalls and opt-outs live in the target's exceptions file; ..." | Stands. The file is validated against its PDK's list, process by process, not `CHECKS` | 2 |
| [netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md), "A pool's stages are declared by the number that its block or its variant states: ..." | Stands. The toolbox's layout pools are declared for every PDK, and plan nothing where the PDK lists none | 2 |
| "What a PDK doesn't publish, Ledare estimates ..." | The estimates are the PDK package's, targets of its own, and results name them so | 2, 4 |
| netlists_and_simulation.md, "A solver session is keyed by its request: ..." | The solver target runs the PDK's solve program, with a pair of directories for each set of models that its simulator names | 4 |
| "A solver action runs the kernel alone, ..." | Runs the PDK's solve program alone, the kernel the ngspice simulator's | 4, 6 |
| "Stale results are removed from a pool's results' directories by a workaround ..." | The removal and the solver read one artifact of a round's requests | 4 |
| "Ledare writes the external SPICE that ngspice reads, ..." | The ngspice simulator's. The circuit holds structured devices | 3, 6 |
| "A simulated series is an Arrow IPC file, ..." | The solve program writes it, its columns named by Ledare's names from the request's table | 6 |
| "What holds Ledare's estimate of each finger's stress is what ngspice simulated: ..." | The ngspice simulator computes it and writes it into the results; the runner still refuses a round on it and the report keeps it, as a record that Ledare doesn't interpret | 6 |
| [specs.md](../internal/decisions/specs.md), "The runner plans a spec check as calls on its types' programs: ..." | The deck compilation is the PDK's compile program, of a session, after what shares it is decided | 6 |
| netlists_and_simulation.md, "Requests that differ only in their testbenches' own sources' DC values ..." | What is merged into a session is decided on the plans' data, not on the decks' lines | 6 |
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
- **The session merging's redesign.** It moves a decision from the decks' text
  to the plans' data, and the merge tool's and the runner's code with it. If the
  merged sessions come out differently, their requests' bytes differ, every
  result is simulated again, and the spec reports may move within their solver
  tolerances.
- **`ledare.bzl` is 11,153 lines of macros keyed by a PDK's name.** Steps 1 and
  2 touch most of it. The rendered tables and the layout goldens are what holds
  that nothing moved.
- **What the sign-off test loses,** which the user accepts
  ([What it loses, and what it gains](#what-it-loses-and-what-it-gains)): a
  test, a tag, a suite, a size and a summary line per check, and a
  `--test_filter` that builds every run first.
- **`--test_filter` reaches every test of an invocation.** A check's key given
  with other tests reaches their programs, which may read it as a filter of
  their own and run nothing. The guides say to filter the sign-off suites alone.
- **Analysis does more.** Each sign-off target dispatches the PDK's entries at
  analysis, where today's targets each make one action. Fewer targets should
  load and analyse faster, but nothing was timed; step 2 measures both.
- **A sweep's table attributes a failure by its report's target today,** which
  names the check. With a PDK's checks' runs inside one target, a failed run
  fails the target, and the reader attributes it by the failed action's outputs
  in the build's events, which it keys causes by already. Step 2 holds the
  attribution fixture's records.
- **A PDK's entries' attributes and its textprotos can disagree.** An estimate's
  figures are named in its target's attributes for the extraction and in its
  file for actions. A test of the PDK's package holds the two to each other, as
  the conformance test holds `GUIDELINE_CHECKS` to the files today.
- **The transient error of the solver's wiring stays until step 4.** A fresh
  output base with Build without the Bytes reports a remote cache error and
  retries; the retry succeeds, but overwrites the failed attempt's execution
  log, which a measurement that reads one must allow for.
- **Links to the sweeps proposal move.** This proposal links `bazel_sweeps.md`,
  which PR #75 moves to `done/`; whichever merges second updates the other's
  links.

## Open questions

Each is the user's, with a recommendation. The first version's three, how the
tests that load a PDK by name change, the PDKs' packages' licence and where the
toolbox lives, were decided on 2026-12-03
([The user's decisions](#the-users-decisions), 13 to 15).

1. **One action for each entry, or one for each run of a tool?** *Recommended:*
   a run of each tool, answering the entries that name it, as today's two
   grouped actions do, the DRC package's decks and the sign-off program's
   fourteen hazards. An action for each entry caches each alone, but the
   sign-off program would read the layout's cells fourteen times, and every
   report would run again.

2. **What does `--test_filter` do with a key that a PDK doesn't list?**
   *Recommended:* judge nothing on that PDK, say so in the log, and pass, so
   that one filter runs across blocks whose PDKs list different checks. A
   misspelled key then passes everywhere; failing it would fail every block
   whose PDK doesn't list the check.

3. **Should more of a block's targets on a PDK fold?** This design keeps 84 on
   each of the inverter's PDKs, where the decision's table had about 15 to 25 by
   stage: the views, the drawing's filegroups, the spec checks' arguments,
   programs and text tests, and each invariant's test, arguments and report stay
   targets. *Recommended:* not in this proposal. Step 2 measures what folding
   the PDK's checks gains, and a later proposal folds by stage what it shows to
   be worth it.

## Not chosen

- **The PDKs' lists as Starlark data that a block passes,** `pdks = PDKS`, a
  dict from a name to a struct of each PDK's checks' keys and metadata and its
  estimates' names, from a `.bzl` file of each PDK's package, so that the macro
  could declare a target of each check (this proposal's first two versions). A
  symbolic macro's attribute can't hold a dict of structs. More fundamentally, a
  macro runs when BUILD files load and can't read a PDK's `PdkInfo`, which
  exists only at analysis, and `load()` is static: the lists would be stated
  twice, in Starlark for loading and in the PDK's files for actions. The shape,
  `pdks = PDKS`, stays, holding labels alone (decision 16).

- **The same data `json.encode`d into string attributes,** as `ledare_sweep`'s
  `variants` are. It passes the typed attributes, but it is the same
  loading-time data, beside the PDK and held to it by a test, encoded at every
  call.

- **A module extension that generates `@ledare_pdks//:pdks.bzl`,** which the
  macros load. A repository rule can't read `PdkInfo` either, so the data is
  still stated for loading, and a project needs Ledare's extension and its
  setting.

- **A factory in Ledare that returns a block macro with a project's PDK data
  baked in.** It works: probed on Bazel 9.3.3 in the discussion of 2026-12-03, a
  `.bzl` file outside Ledare exported such a macro, and it declared one target
  per check. But what it bakes in is loading-time data, stated by the project
  beside its PDKs, and every project writes and loads a block macro of its own.

- **One PDK per block, with the other PDKs as variants.** Each block's
  parameters are each PDK's anyway, but a hierarchy would need every level's
  variant wired by hand to its children's variants of the same PDK. And a
  project's block macro bound to one PDK falls into a combinatorial explosion,
  as Ledare's examples support one PDK, the other, or both
  ([The user's decisions](#the-users-decisions), 11).

- **A block's per-PDK dicts keyed by the PDK's label, and a list of the PDKs'
  labels beside dicts keyed by name.** The first makes the files strings, binds
  a PDK's target's name to the PDK's, and keys anew every per-PDK dict of every
  block, variant, values target and sweep; the second names a PDK two ways
  ([How a block names its PDKs](#how-a-block-names-its-pdks)).

- **The toolbox in place, or at the top level.** In place, under the packages
  where its code is today, the framework and the tools would be told apart by a
  dependency test alone, which this revision first recommended so as to move no
  program that a simulation's key holds; at the top level, a directory of its
  own beside `ledare/`. The user chose `ledare/toolbox/<tool>`, each move made
  in a step that reruns what it moves anyway
  ([The user's decisions](#the-users-decisions), 15).

- **The finest grain: a test, its arguments and its report for each check that a
  PDK lists,** near today's 116 targets on each of the inverter's PDKs. It keeps
  a target per check only with the list at loading. And **the coarsest, a few
  targets of a block,** which would lose the stages' targets that the views, the
  tables and a parent's checks read, and the pools' stages, which must be
  targets. The user chose by stage: "Spamming Bazel targets has drawbacks too"
  ([The user's decisions](#the-users-decisions), 12).

- **Pools whose kind and stages a PDK's list states.** The stages are targets,
  declared when BUILD files load ([Pools](#pools)).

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
  | In the solve program (chosen) | Once | Reads Ledare's files | Reruns the PDK's simulations |
  | In each reader's action | Once | Runs the PDK's decoder | Reruns the readers |
  | An action after solving | Twice | Reads Ledare's files | Reruns the decoding |

  The chosen one costs something only when a conversion changes, which the
  container's two rules keep rare. arrow_waveforms.md made the same choice for
  its own reason, its Decision 6: an action after the kernel's that writes a
  result's Arrow files would hold every result on disk twice.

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

- A PDK of a downstream module's own, with files, models and decks of its own,
  beyond step 2's list over Ledare's files ([Scope](#scope)).
- A fixture PDK of Ledare's own, so that `ledare`'s tests need no real one. It
  would need models to simulate with.
- Checks of a PDK's own that are simulation-backed, written on the measurement
  API, and pool kinds of a PDK's own, whose stages a block would have to
  declare.
- Folding more of a block's targets by stage ([Open questions](#open-questions),
  3).
- A third PDK, through the interfaces alone, with no edit of `ledare`: a block
  built on it through layout, DRC, LVS and the post-layout spec, with every
  change in the PDK's own package. Both PDKs here share one toolchain, so it is
  what would show whether each interface is one. The user decided against it for
  now, as a third PDK has to be maintained
  ([The user's decisions](#the-users-decisions), 9). One whose models are shaped
  unlike the two here would test the simulator's interface hardest; IHP's SG13G2
  is a candidate, of which nothing was checked.

## The user's decisions

All of 2026-11-30, but 9 and 10, of 2026-12-01, and 11 to 17, of 2026-12-03.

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
07. **Loading from another module is a separate project.** Gate M of the sweeps
    proposal has since shown it; this proposal keeps it working.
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
11. **Blocks stay multi-PDK.** The user considered one PDK per block, with
    variants for the other PDKs. Against it: a hierarchy would need every
    level's variant wired by hand to its children's variants of the same PDK,
    and a block's parameters are each PDK's anyway. "Your point about hierarchy
    seems valid." Of a project's block macro bound to a single PDK, the user saw
    a "combinatorial explosion trap", as Ledare's examples support one PDK, the
    other, or both.
12. **A rule-oriented design, with a block's targets by stage.** The first two
    versions had `ledare_block(..., pdks = PDKS)` pass a dict of Starlark
    structs, so that the macro could declare a target per check when BUILD files
    load, which a symbolic macro's attribute can't hold and which `PdkInfo`
    can't give a macro. What decides whether a target exists is known when BUILD
    files load: the macro declares the block's library, binaries and views; on
    each PDK a fixed set of stage targets, Ledare's invariants' targets, and the
    pools' stages, whose counts are stated and whose configurations need
    dependency edges. What a PDK defines becomes actions, decided at analysis
    from `PdkInfo`: its checks are actions inside one sign-off target per PDK,
    each report an action of its own in its own output group, judged by one test
    per PDK that writes a JUnit case per check and honours `--test_filter`.
    Blocks name their PDKs by label, which analysis checks against
    `PdkInfo.name` (decision 16 settles how). No PDK data at loading time, and
    no project `.bzl` data, factory or module extension. Of the grain, from a
    table of the finest (a target per check, near today's), by stage, and the
    coarsest (a few targets), by stage recommended: "I think this feels right.
    Spamming Bazel targets has drawbacks too." It loses per-check test targets,
    tags, suites, sizes and timeouts for the checks that a PDK lists, a
    `--test_filter` that builds only its check, and a summary line per check; it
    gains far fewer targets and a PDK that is just a target with a provider. The
    first version had not chosen one target for a PDK's whole list, for the
    per-check tests that it loses.
13. **Ledare's tests may depend on a real PDK directly.** "I plan to keep at
    least one real PDK inside of the Ledare repository, so I think it's ok for
    tests to refer directly to a PDK. Ledare itself should not depend on a PDK
    but its test could." Ledare's production code finds no PDK by its name or
    its path; a `testonly` helper that depends on the real PDKs' packages gives
    a test a PDK's files by its name, so that most tests change an import.
14. **The PDKs' packages are top-level, `pdks/<pdk>/`, under Apache-2.0, as
    `blocks/` is.** "As long as these files are not under ledare/ and pollute
    the simple directory structure->license rule we're good." `ledare/` stays
    GPL-3.0-only, and what is derived from the foundries stays in
    `third_party/`, under its upstream licences.
15. **The toolbox is `ledare/toolbox/<tool>`.** "I like the word toolbox for
    this. I think we could use ledare/toolbox." It holds the ngspice simulator,
    its compile and solve programs and its models' copies, the Magic extraction,
    the netgen LVS, the fill, and the toolbox's sign-off checks, which move
    there in the step that configures them from the PDK's list. Of DRC: "an
    option to consider is to just use an alias under ledare/toolbox or, if
    applicable, to put Ledare-written logic in there too, while keeping the
    third party code in the right place." So `ledare/toolbox/drc` holds an alias
    of the DRC package's runner and the DRC logic that Ledare writes, and the
    third-party code stays in `third_party/drc`. Each move is made in a step
    that reruns what it moves anyway, so it costs no rerun of its own.
16. **A block is given its project's table of PDKs, `pdks`, a dict from a short
    name to a label, and keeps the short names everywhere else.** The user
    leaned first to keying every per-PDK dict by the PDK's label: "My lean is
    actually B, because then you don't need to understand how a block has two
    ways to name PDKs. It just seems more straightforward." Given that option's
    costs, the files as strings, a PDK's target named after its PDK, and every
    per-PDK dict keyed anew: "These together almost make me feel that my
    proposed option of having the pdks attribute be a dict is more attractive."
    And of the dict: "I like it, let's do that." Only `ledare_block` takes it; a
    variant's, a values target's and a sweep's PDKs come from the block's
    provider at analysis, and a PDK's target may have any name.
17. **The toolbox's pool kinds are declared for every PDK, and those that a PDK
    doesn't list make no action.** "Sgtm, this sounds like something that's
    likely to work and if it breaks in the future we can fix it then."
