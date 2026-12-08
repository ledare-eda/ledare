<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a PDK is a package of its own, with its tools and its checks

Status: done on 2026-12-07: every step built, 1 to 6, and step 6.8. Originally
proposed on 2026-11-30, from a design discussion with the user, whose decisions
are recorded in [The user's decisions](#the-users-decisions). What remains is
under [Left for later](#left-for-later). Step 1 is done (#85, #87, #93, #95,
#96, #97 and #99): `ledare_pdk` and `PdkInfo`, per-PDK packages in `pdks/<pdk>/`
under Apache-2.0, `pdks = PDKS` on blocks, compiled `PdkManifest`, production
code off PDK-by-name loading, descriptor-driven seam spaces/MIM cuts/latch-up
citations, explicit `PDK_TARGETS` in tests, and the hardened `pdk_names` aspect
and scanner. Step 2 is done (#100 2.1 layout inventories on
`//blocks:lvs_tests`, #101 2.2 check-list rules and `PdkList`, #103 2.3 PDK
lists and toolbox sign-off tools, #106 2.4 exceptions/validation/`unfinished` on
`PdkInfo.list`, #105 2.6 Rust sign-off judge, #107 2.5
tables/views/`rules_index` on `PdkList`, #109 unimplemented entries folded to
the bottom section, hyphenated PDK names and decisions 27–30, #110 2.7
`signoff_reports` folding, #113 2.8 unified sign-off test and deletion of
per-check tests/tags/suites, #116 2.12 `ledare_estimate`, #115 2.10 sweeps on
`signoff_reports` with per-key entries and transitional runs gone, #114 2.9
unlisted layout pools declaring zero actions, #126 2.11 sweep attribution
fixture and failure-scope docs, #140 2.13 toolbox split map, #141 2.13 pool
planners and readings program to `ledare/toolbox/signoff`, #148 2.14
voltages/diode bias/high-voltage wells to the toolbox, #151 follow-up parity and
`ledare_estimate` doc check, #150 2.17 sign-off program and config to the
toolbox, #153 2.15a resistor currents to the toolbox, #163 2.15b poly currents,
narrow poly and `poly_rust` to the toolbox, #167 2.16 hot carriers and
electromigration main to the toolbox with typed readings kind and
`_LEDARE_POOL_PROGRAMS` removed, #169 analysis-time check of tool-config
estimates and tightened doc validators, #188 2.18 matching and DRC judge
configurations and removal of the sign-off catalogue and `ANSWERS`, and #195
2.19 Gate M's custom `ledare_pdk` over Ledare's `gf180mcuD` tools and simulator
leaving out `poly_currents`, public `:root` PDK aliases with
`//LICENSES:no_source` metadata, and after-step-2 measurements; see
[Step 2 measurements](#step-2-measurements)). Step 2's departures from the plan:
2.15 split into 2.15a (#153) and 2.15b (#163) around #125's mesh work; readings
files carry their kind in a typed protobuf field in 2.16 (#167); #169 added an
analysis-time check refusing mismatches between a tool configuration's
`estimates` and the PDK's estimates for the hazards it fills; and 2.18 (#188)
kept `Signoff` as the estimates-only format until 6.3, stopped writing
`PdkManifest.signoff` while keeping its schema field until 6.3, and kept
`answers.py`'s two remaining fills (`LedarePoolAnswers` and
`LedareSignoffConfig`) in Python (later ported to Rust in #217) while giving
`matching` a Rust filler. Step 3 is done (#118 3.1
`ledare_layout_tool`/`PdkInfo`, #129 3.2 typed extraction, #132 3.5 LVS, #134
3.6 fill, #133 3.3 typed extraction readers, #137 3.4 re-scoped extraction crate
move with SPICE text kept until step 6, #159 3.7 PDK-independent DRC runner and
`ledare/toolbox/drc`, and #162 3.8 docs, measurements and `exec_compatible_with`
refusal; see [Step 3 measurements](#step-3-measurements)). Step 4 is done (#154
4.1 `ledare_simulator` and `PdkInfo.simulator`, #155 4.2 solve program to
`ledare/toolbox/ngspice/solver` — the one full simulation rerun, byte-identical
results, #158 4.3a deck compiler, merge, and models' rules to
`ledare/toolbox/ngspice`, #172 4.3b the descriptor strip — `Simulation` a file
of its own, `pdks/<pdk>/<pdk>_simulation.txtpb`, the ngspice simulator's
`config` and the extraction/LVS tools' `simulation`, and `Verification`'s dead
tool fields removed, with no simulation rerun — and #177 4.4 docs, ngspice
decisions moved to `ledare/toolbox/ngspice/docs/decisions.md`, status, measured
counts, and step 6 corrections, plus #89 mending the stale-results wiring; see
[Step 4 measurements](#step-4-measurements)). Step 5 is done (#88,
[Step 6 in detail](#step-6-in-detail)). Step 6 is done (#187 6.1 `pool_gate`'s
held-equal listing, old-format lister, independent resolver and `compare-held`;
#192 6.2 `SimulatorFacts` and typed passive sizes in nm on `ledare.Extraction`;
#208 6.3 the circuit without SPICE text as a typed body of cards, shared
`ledare.toolbox.spice.CardFormat` (`spice_card_format`), `Signoff` renamed to
estimates-only `HazardAnswers`, `PdkManifest.signoff` removed, and `Simulation`
unhooked from the PDK loader, stacked on #192 with its post-layout rerun all
cache hits; #185 6.4 `//ledare/sim/names` and step 6's interface protobuf
formats; #209 6.5 the ngspice batch compile program and solve-side conversions;
#241 to #245 6.6 "the switch", a stack of five layers on one solo train — the
one full simulation rerun, moving `ledare.toolbox.ngspice.Simulation` into the
ngspice toolbox as its own format and removing the last dependency-test
exception; #275 6.8 the Rust driver `//ledare/sim:driver` for in-process callers
in place of `kernel.py`'s Python adapter, added before the close from
[Left for later](#left-for-later), with `facade_pool_test` for acceptance case
10; follow-ups #178 `pool_gate` hardening, #199 Gate M matching-rule names and
`pool_gate` scope, #217 `answers.py` fills in Rust, #253 refusing saved
top-level `save`-keyword nets and allowing plain-write single-vector plots, and
#276 end-to-end tests of acceptance cases 5, 6 and 11; and 6.7 this close, which
updates `docs/internal/decisions.md`, records step 6's departures and
measurements, and moves this proposal to `docs/proposals/done/`; see
[Steps](#steps) and [Step 6 measurements](#step-6-measurements)). Revised on
2026-12-01 after an independent review, which found readers of a PDK's facts
that the design had given no place
([What crosses the boundary today](#what-crosses-the-boundary-today)).

Revised again on 2026-12-03, as three pieces of work have landed since:

- [symbolic_block_macros.md](symbolic_block_macros.md) made `ledare_block` and
  `ledare_variant` symbolic macros, whose attributes are typed. The dict of
  Starlark structs that this proposal had every block pass, `pdks = PDKS`, can't
  be such an attribute.
- [bazel_sweeps.md](bazel_sweeps.md) made sweeps Bazel targets. It deleted the
  in-process sweep, `local_pool.py` and `stages.py`, kept `session_cache.py` as
  `testonly` for three tests, made every sweep's target `testonly`, and keyed a
  solver session by its request's content: through `sessions_solve`, one
  configuration per pool stage, and path mapping. Its gate M (#75) has a
  downstream module build and sweep a block of its own
  (`framework_tests/downstream_sweep/check.sh`).
- [arrow_waveforms.md](arrow_waveforms.md) makes a session's results a directory
  of a `session.binpb` and an Arrow file for each plot, which the kernel writes.
  Its steps 1 to 4 landed, step 3 (#74) the results' directory and step 4 (#79)
  readings that name a result's rows. Its format is much of the container of
  Ledare's that [The simulator](#the-simulator) asked for.

The revision records the user's decisions 11 to 23, of 2026-12-03: blocks stay
multi-PDK; the design is rule-oriented, a block's targets by stage, so that
nothing of a PDK's is read when BUILD files load; Ledare's tests may depend on a
real PDK; the PDKs' packages are `pdks/<pdk>`, under Apache-2.0; the toolbox is
`ledare/toolbox/<tool>`; a block is given its project's table of PDKs, `pdks`, a
dict from a short name to a label, and keeps the short names everywhere else;
and a pool that a PDK doesn't list is declared and makes no action. A later
revision the same day records decisions 18 to 20, that the PDK's compile program
decides which simulations share a session, that the solve program renames its
outputs to Ledare's names, and that `project_template/` turns the `pdk_names`
aspect's PDKs on where it can; and it answers Sol's review of `9b023579b`: an
acyclic source of a variant's PDKs for shared exceptions, sweeps' entries kept
apart, the sources of the keys that each validator reads, the solver's two model
roles kept until step 6, and the estimates made conditional on what they assume.
A third, the same day, answers Sol's re-check of `316fba7a7`: a fault that the
sign-off rule finds in one check fails that check's sweep entries alone; step 6
compares sessions, decks and decoded results, not requests' bytes; status
entries are no report; the `pdk_names` aspect's scope in each setting; and the
facts of a base named by its `name_library` or an alias. It records decisions 21
to 23, which settle the three open questions as they were recommended; the one
it raised, whether the template sets the `pdk_names` flag, the user decided in
decision 20 ([Open questions](#open-questions)). A fourth, after the re-check of
`6ea473b00`, states each failure's scope in a sweep, the run as the boundary of
a check's, and a sweep's reader that depends on no `PdkInfo`. It rewrites
[How a block names its PDKs](#how-a-block-names-its-pdks),
[The checks](#the-checks), [The simulator](#the-simulator) and the
[Steps](#steps) for them, adds
[A block's targets on a PDK](#a-blocks-targets-on-a-pdk), and moves what wasn't
chosen to [Not chosen](#not-chosen).
[Where the code stands](#where-the-code-stands) is recounted at main
`30a446840`, with `git grep` over the tracked files and `bazel query` of `//...`
and of `//blocks/inverter:all`, the only measurements made; at `aa9f748c4`,
before #74 and #75, they were the same but for `//...`'s 49,486 targets, which
the review reproduced. Nothing was built or prototyped, so each step's cost is
an estimate from reading the code. The first two versions' figures were counted
at `79865681c` and `a150faf0e`.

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
  Ledare and sweep a block of its own on one of Ledare's PDKs (gate M, #75), but
  a new PDK is still added by editing `ledare/pdk`, `ledare/listing.bzl`,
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
  [bazel_sweeps.md](bazel_sweeps.md) (#75) shows it: a module of its own, made
  from `project_template/`, with Ledare by `local_path_override`, declares a
  block on gf180mcuD and sweeps it, which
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

Counted at main `30a446840` with `git grep` over the tracked files.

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
  ([pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md#pdks), "PDK
  selection per target, not a global flag").
- **Ledare's Python names no PDK,** which an aspect holds (the same file,
  "Ledare's Python names no PDK: ...").
- **The deck compilation is a step of its own.** A measurement type plans in
  data, a Rust program compiles the plan into a deck in an action of its own
  (`LedareMeasurementCompile`), and the runner decodes the results
  ([measurement_api.md](measurement_api.md), every step built). That program is
  the one deck compiler. The simulator's boundary in this proposal is that step
  and the solver's, given to the PDK.
- **The block macros are symbolic.** Bazel types and checks their attributes
  before their implementations run, and none is configurable
  ([symbolic_block_macros.md](symbolic_block_macros.md)).
- **A session is keyed by its request's content.** Every pool's stage's sessions
  are solved by `//ledare/sim/sessions:solve`, in a configuration that names the
  stage's round, under paths that name no pool and no stage, with path mapping
  where a module's `.bazelrc` turns it on, as this repository's does
  ([netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "A solver session is keyed by its request: ..."). So a step that plans again
  and writes the same requests reruns no simulation: each solver action is a
  cache hit by its request's bytes.
- **Results are leaving protobuf.** arrow_waveforms.md's step 3 made a session's
  plots Arrow files that the kernel writes, and its step 4 makes the readings
  name their rows.

### A block's targets by PDK

`bazel query //blocks/inverter:all`, at `30a446840`: 300 targets, 116 on each of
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

`bazel query //...`: 49,490 targets. Among them 2,822 tests of the 11 families
that a PDK would list (the 9 of the pool, DRC's and the sign-off program's) with
as many arguments and reports, which 262 pairs of a block or variant and a PDK
declare, 252 with a layout and 10 of sweeps' variants that draw none; 254
answers files of the electromigration check's; 1,801 suites of those families
but the sign-off program's; and 4,555 pools' rounds and stages' results. The
filters, over `bazel query //... --output=label_kind`, a line a target:

```shell
P='(gf180mcuD|sky130A)'
C='(drc|signoff|electromigration|voltages|resistor_currents|preferred_resistor_currents|high_voltage_wells|poly_currents|narrow_poly|hot_carriers|diode_bias)'
S='(drc|electromigration|voltages|resistor_currents|preferred_resistor_currents|high_voltage_wells|poly_currents|narrow_poly|hot_carriers|diode_bias)'
grep -E '^_reading_test ' all.txt | grep -cE "_${P}_${C}\$"            # tests
grep -E '^(_drc_arguments|_signoff_arguments|_pool_arguments) ' all.txt |
  grep -cE "_${P}_${C}_arguments\$"                                     # arguments
grep -E '^(layout_drc|layout_signoff|_pool_report) ' all.txt |
  grep -cE "_${P}_${C}_report\$"                                        # reports
grep -E '^_planned_answers ' all.txt | grep -c '_electromigration_answers$'
grep -E '^test_suite ' all.txt | grep -cE ":.*_${S}_tests\$"            # suites
grep -E '^_reading_test ' all.txt | grep -cE "_${P}_voltages\$"         # pairs
grep -cE '^(_stage_results|_spec_round|_symmetry_round|_electromigration_round|_channel_round) ' all.txt
```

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
([pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md#pdks), "DRC, LVS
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
  own files' keys and its `processes`, when its BUILD file loads, as today, and
  their `PdkInfo` from its block's facts at analysis (below). So variants,
  values and sweeps don't restate `pdks`.
- **The map of a target's PDKs is on its facts, which depend on no exceptions.**
  Every block and variant declares `name_facts` today, `_FactsInfo`, which
  depends on nothing, so that a shared `ledare_exceptions` can read every
  reader's facts while each reader's extraction depends on the shared target,
  and the reader's `LedareBlockInfo` on its extraction. A variant can't take its
  PDKs from its block's `LedareBlockInfo`: where a block and its variant share
  one exceptions target, as the StrongARM and `strongarm_four_tracks` do, the
  variant's facts would depend on the block's provider, which depends on the
  shared exceptions, which depend on the variant's facts. So the map from each
  name to its `PdkInfo` is on the facts: a block's facts depend on its `pdks`'
  targets, which depend on no block, and a variant's on its block's facts,
  `<block>_facts`, a label that it derives as it derives `<block>_schematic`
  today, with its own names, each held to one of its block's. `LedareBlockInfo`
  forwards the map from the facts, and every later rule of the target reads it
  there. The derived label follows the companions' rules of today
  ([symbolic_block_macros.md](symbolic_block_macros.md), "Visibility"): a base
  named by its `name_library`, as an unfinished block's variant names it, has
  `name_library_facts`, an alias of its facts that the block's macro declares,
  as it declares `name_library_schematic`; and a hand-written alias of a block
  that a variant names as its base declares `<alias>_facts` beside its other
  companions' aliases, `<alias>_schematic` among them, with `//ledare`'s package
  in its visibility, as they state it.
- **A shared exceptions file is validated by reader and process.** Two readers
  of one file may mean two PDKs by one name, as two blocks of a package may be
  given two tables. The shared extraction validates each reader's entries on
  each of its processes against the list of the `PdkInfo` that that reader's
  facts give for the process, not against one map of the file's.
- **`ledare_values` has two forms, checked in two places.** A variant's, with
  `block` and `kind`, depends on its block's `LedareBlockInfo` already, and
  holds its names to the block's map there. A block's own, with `message` and
  `deps`, is an input of the block, which it can't depend on; so the block that
  names one of its files under a key holds that file's process to the key, which
  the values' provider (`LedareValuesInfo`) comes to state. A sweep's `pdk` is
  held to its block's map by the sweep's rules, which read the block's provider.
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
- **Every loading-time reader of the names reads the keys:** `processes_of`, the
  exceptions' rule's known PDKs, and the fixtures that loop over `PDKS`, which
  loop over a table of Ledare's tests' own. `ledare_values`' check against
  `PDKS` goes to analysis, in the two places above. `ledare/pdk/pdks.bzl` goes.
- **The `pdk_names` aspect** can't read a block's attribute. Its PDKs become a
  label flag, whose value is one target, a filegroup of PDKs' compiled
  descriptors, from which the aspect's action reads the names and the families,
  as it reads `//ledare/pdk:descriptors` today
  ([The user's decisions](#the-users-decisions), 20). The flag is optional, so
  that Ledare's module loads without it: its default is an empty filegroup of
  `ledare`'s, with which the aspect makes no action, as the scanner refuses a
  call with no descriptor today (`ledare/lint/pdk_names.py`'s `names`).
- **What the aspect scans, in each setting.** It reads the Python of a
  `py_library` or `py_binary` in a `ledare` package of the main repository that
  isn't `testonly`, a test or a block's code (`_in_ledare` in
  `ledare/lint/pdk_names.bzl`), and nothing of another repository. In this
  repository, whose `.bazelrc` applies it and points the flag at a filegroup of
  `pdks/`' descriptors, it holds Ledare's own Python to naming no PDK, as it
  does today. In a module that uses Ledare, Ledare's Python is the external
  `@ledare`'s, which it skips, and the module has no `ledare` package, so it
  would scan nothing: `project_template/`'s `.bazelrc` neither applies it nor
  sets the flag today, and a line that set the flag there would make no
  scanner's action. So the template doesn't carry one, and decision 20's "on by
  default in the project_template if possible" isn't possible with the aspect's
  scope as it is ([The user's decisions](#the-users-decisions), 20). The
  optional flag works across two modules, which the review of this proposal
  checked, so a project that gives the aspect a scope of its own later can set
  it.
- **The test that a program carries no PDK's files** reads the forbidden labels
  from the `PdkInfo` of the target's PDKs (`installed`), from its facts' map, at
  analysis: that the programs of a block's checks carry no PDK's installed tree
  and no copy of its models, which `PDKS`, `REPOSITORIES` and built labels name
  today. Today it forbids every PDK's; a block's test now forbids its own PDKs',
  and the repository's blocks together cover every PDK that they use.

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
([Suites and tags](#suites-and-tags)). So the inverter's 300 targets would
become 226: 84 on each PDK and 58 of its own. Over `//...` that is 8,466 tests,
arguments and reports, 254 answers files and 1,801 suites, less 2 for each of
262 pairs of a block and a PDK: about 10,000 of 49,490 targets, a fifth. These
are projections: counts of today's targets by the filters of
[A block's targets by PDK](#a-blocks-targets-by-pdk), at `30a446840`, less those
that the design folds, plus those that it adds. Step 2's measured before and
after counts are now recorded in [Step 2 measurements](#step-2-measurements)
(the inverter went from 302 targets at the step-2 baseline `4ca5585b3` to 230,
86 on each PDK and 58 of its own; `//blocks/...` from 9,005 to 6,856; `//...`
from 50,276 to 44,613). A sweep's entries became per-key in 2.10 (#115), adding
per-key, PDK and runs status entries rather than keeping the pre-step-2 count.

The decision's table put "by stage" at about 15 to 25 targets on a PDK. The
count here keeps what decision 12 lists as declared, stage targets, invariants,
pools' stages, views and the values, at today's grain, and folds only what a
PDK's list decides. Folding the rest further, as a stage's arguments, tests and
filegroups into fewer targets, is decided after step 2, by the targets and the
analysis time that it measures ([The user's decisions](#the-users-decisions),
23).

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

*Step 1 departure:* Step 1 writes one `ledare.PdkManifest` per PDK (in two path
forms, `EXEC_PATH` and `RLOCATION_PATH`, compiled by `ledare_pdk`) rather than
one per block and PDK, because the PDK's check list, checks' configurations and
tools do not move onto `PdkInfo` until steps 2 to 4. Block-specific files—such
as the answers compiled for a variant's chosen estimates—are passed separately
as their own arguments, so `PdkManifest` holds PDK-level paths only. A manifest
per block and PDK carrying the check list, the checks' configurations and the
tools arrives with step 2.

**Tests depend on a real PDK directly.** At least one real PDK stays in this
repository, so a test of Ledare's may name one. A `testonly` helper in `ledare`,
which depends on the real PDKs' packages, gives a test a PDK's files by its
name, as `pdk.load` does today, so that most of the 209 tests, fixtures and
helpers that load a PDK by name change an import (counted at `30a446840`: 224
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
  sign-off table (`title`). The key is the entry's target name unless `key`
  gives another, and is lowercase letters, digits and `_`, beginning with a
  letter, so that `--test_filter` and an output group can name it. `ledare_pdk`
  refuses a key that Ledare owns: its invariants' (`symmetry`, `drops`,
  `matching`, `postlayout`), the keys that the rules index takes beside them
  (`lvs`, `extraction`, `Layout.finish`), and `spec` and `signoff`, which name a
  block's spec checks and the sign-off test; one that begins with `_`, which
  Bazel hides as an output group; and one that is an output group that Bazel or
  Ledare's rules and aspects give (`default`, `pdk_names`,
  `quantity_dimensions`, `ty`, `gate_artifacts`). A key may be a declared pool's
  opt-out key only where the entry is the check that plans that pool, as
  `electromigration` is today;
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
    that nothing checks it;
  - **held by the block's spec** (`spec_held`), with no tool: a guideline that
    the block's spec holds, as today's `spec_held_guidelines` are.

The sign-off table lists the PDK's entries and Ledare's own invariants. It has
no line for something that the PDK doesn't list.

An unimplemented entry has no verdict and never appears as a row among a block's
findings. Both the Markdown sign-off table and the sign-off view list each of
the PDK's unimplemented entries with its title and reason only in their closed
folded section at the bottom ("Unchecked by the PDK"), no exceptions file lists
a shortfall of it, and it marks no block unfinished
([The user's decisions](#the-users-decisions), 27). So a PDK that lists DRC as
unimplemented, or doesn't list it, has blocks that build and that other blocks
use, with that gap recorded only in the folded bottom section. LVS and the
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

**A run is an action, or a few.** The entries that name one configured tool
target are answered by one run of it, as the DRC package's decks answer `drc`
and `antenna` in one action today, and the sign-off program fourteen hazards in
another. Each run's report is its own actions' output, cached on its own: an
edit of one tool's configuration reruns that run alone. A run's inputs are what
its tool's target says that it reads. A tool may state its run as more than one
action, each explicit in the action graph: DRC's is two, as the sign-off reports
target declares them today (`_drc_run` in `ledare/signoff_reports.bzl`, through
`drc_actions` in `ledare/layout/layout.bzl`; `layout_drc` keeps them for the DRC
variants fixture alone), the DRC package's run of its decks, `LedareDrc`, and
Ledare's adaptation of that run's output into the report, which the table and
the test read. Today's 25 entries of the two PDKs are 11 runs on each, as they
are 11 reports today ([The user's decisions](#the-users-decisions), 21).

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
as check keys, separated by commas, as `--test_tag_filters` reads tags: the keys
without a `-` are the entries that it judges, and a key with a leading `-` is
one that it doesn't. A filter of `-` keys alone, `--test_filter=-drc`, judges
every entry but those. The entries that it doesn't judge are skipped cases. A
key that the PDK doesn't list judges nothing there, so that one filter runs
across blocks whose PDKs list different checks
([The user's decisions](#the-users-decisions), 22), at the cost that a misspelt
key passes everywhere. That is once the test runs: every report that it reads,
and what each report needs, builds first, whatever the filter names, so a report
that fails to build fails the test before any filter applies. A run that judges
no entry passes, and says so where a user looks: its log's last line, "judged
none of the 25 entries of gf180mcuD: the filter `drc` names no entry that it
lists", and its `test.xml`, whose suite counts every case skipped. Bazel gives
the filter to every test of the invocation, so a run of one check across blocks
names the sign-off tests alone:

```shell
bazel test //blocks:signoff_tests --test_filter=drc
```

**Two targets, not one.** The tables, the views and a sweep's entries read the
reports' target's provider, as they read each report's target today, and none of
them depends on a test; the test's runfiles are the reports and their arguments.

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
exceptions files name today, whether or not the PDK lists the electromigration
check: a block on the PDK of the voltage check alone still opts out of the pool
by `electromigration`
([Where each reader's keys come from](#where-each-readers-keys-come-from)).

A pool's stages must be targets declared when BUILD files load: each stage is a
configuration of the solver target, reached by a dependency edge from a round of
the pool's own
([netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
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
So are the layout pools of a sweep's variant that draws no layout
(`ledare_sweep`'s `layout = False`), which `_circuit_checks` declares today,
planned from the schematic's circuit: the electromigration and channel pools,
their readings and their answers stay declared for every PDK, under today's
names, and the variant's circuit-only sign-off target reads them.

#### Sweeps

A sweep's table needs each report's result apart from the others'. Today each of
a sweep's entries, `<sweep>_<variant>_<check>_entry`, is a test whose default
outputs are one report's files, so that the sweep's suite expands into a
top-level target of each report, and the build's events say which entry built
and which failed (`_sweep_entry_test` in `ledare/ledare.bzl`). An entry that
asked for the sign-off target's default outputs would fail with any of its runs,
and the build's events would give none of the reports that its other runs wrote.
So the entries stay:

- **An entry for each key that a sweep tabulates,** each projecting its key's
  files from the sign-off reports' target's provider: the report of the run that
  answers it. Under `--keep_going`, projections of one target's outputs get
  completion events of their own when one of the target's actions fails (shown
  on Bazel 9.3.3 by the review of this proposal), so a failed run fails the
  entries of its own keys alone. The boundary is the run, not the key: two keys
  that one run answers, as `drc` and `antenna`, project the same report, and
  both fail when the run does, which follows from one action for each run
  ([The user's decisions](#the-users-decisions), 21).
- **The keys that a sweep tabulates** are named when its BUILD file loads, as
  its entries are targets: Ledare's invariants', the keys that the toolbox's
  tools answer, which are today's, and any that the sweep's `checks` adds, as of
  a PDK's own program.
- **The reader depends on no `PdkInfo`.** The manifest of the sweep's entries'
  labels is built from what the BUILD file states, as `_sweep_manifest` is
  today, so that an analysis failure of a PDK doesn't keep the reader from
  opening the event file. What the PDK gives, each key's words, the entries'
  statuses and the keys that it lists and the sweep doesn't tabulate, is a file
  of its own, which the reader reads where it built and does without where it
  didn't, naming the keys by themselves.
- **An entry of a key that the PDK doesn't list,** or lists as unimplemented,
  builds a small status file of its own that says so, with the PDK's reason
  where it gives one. The table reads it as no result, never as a pass or a
  failure. The reader carries the status into the record and doesn't count it as
  a report that the variant built: a variant whose own target failed before any
  report built fails whole, its error once, though its status entries built, as
  the reader takes the parameters' entry today (`NOT_REPORTS` in
  `ledare/sweep/events.rs`), so that no status file splits a variant's failure
  into its checks'.
- **A sweep that draws no layout** keeps its circuit-only entries, of the
  circuit's sign-off and of the checks that read the layout pools and no cells,
  projected from its circuit-only sign-off target, and the pools above.

**Each failure's scope.** Bazel resolves a target's dependencies and their
mandatory providers before the target's rule runs, and aborts every projection
of a target whose analysis fails, so the completion events that the reader
attributes by (`events.rs`) would name no healthy report of it. The sign-off
reports' rule can keep apart only what it finds itself. So, where each check is
validated and what a failure takes with it:

- **Isolated to its check:** a problem that the sign-off reports' rule finds in
  one entry's configuration, or in what the block gives that check. The rule
  declares that check's outputs from an action that fails with the message, in
  place of `fail()`, so only that check's projections fail, each with the
  message, and the reader attributes it to that check; with the run's other
  keys, where the run answers several.
- **Fails what depends on it, as today:** a failure of a prerequisite, as a
  pool's planning or solving, or an input of a pool that is the variant's. It
  fails every check that reads that prerequisite, and the reader attributes a
  shared stage's failure to each report that waited on it, as it does today.
- **Fails the variant's sign-off whole:** an error of meaning in the variant's
  exceptions, which the extraction finds as its action runs, which every check
  of the variant reads. Where no report of the variant built, the reader shows
  it once, as the variant's error.
- **Fails every report on the PDK:** an analysis failure of `ledare_pdk` itself,
  as a list whose tool reads a pool that it doesn't name, or of one of the PDK's
  tool targets. Neither is a variant's own fault.

The sweep's guarantee narrows to that list: today each report is a target of its
own, analysed apart, and one report's failure "at analysis or after, leaves the
others" ([bazel_sweeps.md](bazel_sweeps.md), "What the macro expands to"). Step
2 states the list in the sweep decision (specs.md, "Sweeps run the block's own
spec, through layout, as Bazel targets: ...") and in `docs/sweeps.md`, and notes
it in done/bazel_sweeps.md's "What the macro expands to".

#### Where each reader's keys come from

The PDK's list alone doesn't give every reader its keys: Ledare's invariants are
keys of no PDK's list, the matching check's items are classified by the PDK, and
a pool's opt-out outlives a check that a list drops. Each reader takes its keys
from stated sources:

- **The exceptions' extraction** takes each reader's PDKs from the reader's
  facts' map and reads each PDK's list file as an input, where it reads
  `CHECKS`' arguments today. On each process it validates an entry against:

  - the PDK's implemented entries, their metadata and their items' basis, where
    `GUIDELINE_CHECKS` gives the basis today; a shortfall of an unimplemented
    entry is refused;
  - Ledare's invariants' keys and their items' metadata, which Ledare states,
    with the PDK's classification of the matching check's items, which the PDK's
    matching configuration states, as `GUIDELINE_MATCHING_RULES` and the
    sign-off file's `matching.guideline_rules` do today;
  - the opt-out keys of the pools that the PDK declares, so that a block on a
    PDK that lists the electromigration pool without its check opts out by
    `electromigration`.

  A `ledare_exceptions` file is validated by reader and process, each against
  the PDK that that reader's facts give for the process
  ([How a block names its PDKs](#how-a-block-names-its-pdks)).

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

- **The rules index's validator** takes the PDK's implemented entries' keys and
  Ledare's own keys, the invariants' and those that its `check_keys` adds today
  (`lvs`, `extraction`, `Layout.finish`), where it parses `CHECKS` today. So
  gf180mcuD's index, whose references name `matching` 25 times and `postlayout`
  4, still validates, and a reference to an unimplemented entry is refused, as
  nothing checks it.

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

Two callers of the DRC suite move with it:

- **The framework's inventories of layouts.** `framework_tests/private`'s
  `gds_layouts` and `blocks_missing_layout_goldens` find every block's layout
  through `deps(//blocks:drc_tests)`, as every layout has a DRC test today. A
  layout whose PDK lists no DRC would escape them. They query
  `deps(//blocks:lvs_tests)` instead: LVS is Ledare's invariant, so every layout
  has its test on every PDK.
- **The public command** of `docs/writing_a_block.md`,
  `bazel test //blocks:drc_tests //blocks:lvs_tests`, becomes
  `bazel test //blocks:signoff_tests --test_filter=drc` and
  `bazel test //blocks:lvs_tests`, and layout_library.md's decision that cites
  the DRC suite cites the LVS suite.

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

`PdkInfo` names a configured tool for each of `extraction`, `lvs`, and `fill`
(`ledare_layout_tool` / `PdkLayoutToolInfo`, closed by `kind`, replacing the
`PdkInfo.physical_verification` and `fill_files` depsets that step 1 had added),
with its executables, external EDA tools (`cfg = "exec"`), PDK files, and tool
configuration:

| Tool | In | Out | Toolbox implementation |
| -- | -- | -- | -- |
| DRC | A layout | Findings (`DrcReport` and `drc.lyrdb`) | The PDK-independent DRC package runner (`//third_party/drc:check` via `ledare/toolbox/drc:drc_program`) with `drc_tool(decks = ..., config = ...)` and `drc_adapt` |
| Extraction | A layout, its cells, the circuit | The extraction's typed result (`ledare.Extraction`, [below](#the-extractions-result)), plus its SPICE text until step 6 | Magic (`magic_extraction`, `ExtractionConfig`) |
| LVS | A layout, its drawn circuit (`LedareLayoutInfo.drawn_circuit`) | Reference netlist (`<name>.spice`), a verdict in Ledare's format (`LvsReport`), and netgen's own report beside it | Reference netlist writer + Magic and netgen (`netgen_lvs`, `LvsConfig`) |
| Fill | A drawn layout, its cells, the circuit | The filled layout, counts of what it left out of each placed block, and mirrored-fill counts (`mirrored_program`) | The PDK's KLayout script or Magic style (`pdk_fill`, `FillConfig`) |

DRC is a check tool (`ledare_check_tool(shape = "drc")`, wrapped by `drc_tool`
in `ledare/toolbox/drc/defs.bzl`) that the PDK's list names, run by the sign-off
reports' target (`signoff_reports.bzl`, rather than a standalone `layout_drc`
target; [The checks](#the-checks)). Extraction, LVS, and fill are optional
attributes on `ledare_pdk` for the stages' targets (`layout_extraction`,
`layout_lvs`, and `block_layout`'s fill actions); a circuit-only PDK needs none,
and a layout rule on a PDK that omits its kind fails at analysis. Each is a
package of the toolbox, `ledare/toolbox/<tool>`
([The user's decisions](#the-users-decisions), 15): `extraction` (Magic), `lvs`
(netgen, including `LedareReferenceNetlist`, moved from `block_layout` into
`layout_lvs` as its first action), `fill` (both fill and mirrored-fill
programs), and `drc`. The shared EDA tool-runner crate
(`//ledare/layout:eda_rust`) stays in the framework, which the toolbox packages
depend on.

The DRC package splits along a line that it already has. Its runner
(`//third_party/drc:check`), its report format and its ledger's machinery are
the tool, and stay in `third_party/drc`, as they hold third-party code;
`ledare/toolbox/drc` holds the runner's alias (`drc_program`), the report
adapter (`drc_adapt`, moved from `ledare/signoff/drc`), and `drc_tool`, while
`DrcReport` and `drc_actions` (the closed shape's action declaration) stay in
the framework. The package's `sky130A/` and `gf180mcuD/` directories each expose
a `drc_config` target bundling their decks, output kinds, own decks, PDK root
marker, and only the PDK files the decks read; `drc_tool` passes it via `decks`
to the runner separately from the judge's `config` (the compiled `drc.Decks`
proto that the sign-off judge already read), so a file that only the judge reads
can change without rerunning DRC, and `third_party/drc/BUILD.bazel` names no
PDK. The bundled PDKs pass the same compiled decks through both attributes
today, so an edit of their `decks.txtpb` reruns DRC and the judge; 2.18 gives
the judge configuration of its own. The directories stay under `third_party/`,
as they hold material adapted from the foundries' sources. `third_party/pdk`'s
repository rules and patches stay there for the same reason, and the PDK's
package depends on them.

The fill tool's request and result are what
[fill_under_parents.md](fill_under_parents.md) builds: the tool fills each block
with its placers' shapes in view. The fill's policy (`layers`, `marks`,
`mirrored`, `reading`) stays in the descriptor
([What stays in the descriptor](#what-stays-in-the-descriptor)), while the
generator (`klayout` or `magic`) lives in the fill tool's `FillConfig`, and the
extraction's refusal of a fill square that touches drawn metal is Ledare's own
check of the tool's result, on any PDK.

#### The extraction's result

An extracted netlist was SPICE text in the circuit (`ExternalSpice.spice`), in a
strict grammar that the netlister parsed and wrote again, under a header of
comment lines that carried what else the extraction found. The extraction tool
writes a typed `ledare.Extraction` message (`ledare/circuit/extraction.proto`, a
framework proto because framework code reads it), and generates the SPICE text
from that message via the shared card writer so the two agree by construction.
It holds:

- **the devices,** each with its cell, its nets and the parameters that the
  extraction measured of it, by the names that the PDK's cell takes them by. A
  circuit's `Mosfet` has no place for a finger's extracted geometry, so these
  are a message of the result's own;
- **the parasitic resistors and capacitors,** by their nets;
- **what the header's lines say today,** as fields: the hash of the GDS, each
  device's points, the naming's diagnostics, the count of the fill's nodes that
  were taken out, and the diffusions' estimates.

The hash still ties the result to the LVS verdict of the same layout, and a
reader refuses a result whose layout didn't pass. Step 3 moved the readers of
the header and of the netlist—the block under test (including finger placement,
coupling, and resting marks), the deck compiler (receiving the message through
`compile.proto`'s `Annotated.extraction` rather than a `Module` body on
`circuit.proto`), the runner's probe walk, and the symmetry check—onto the typed
message, so symmetry no longer links the extraction crate (which moved to
`ledare/toolbox/extraction` in #137), and the deck compiler writes the same
cards from it; step 3's #133 verified that every compiled deck's and planning
request's bytes stayed identical.

Until step 6, an extracted block's module keeps its SPICE text, the card
writer's of the message, beside the message. Every testbench's name is a hash of
its circuit, the module's text included, so a module without it would rename
every post-layout testbench and simulate it again; and a body of the message in
`circuit.proto` would run every program that reads the circuit (extraction, LVS,
and every sign-off report) again, for the same outputs. Step 6 simulates
everything again anyway, and drops `ExternalSpice` and the text.

### The simulator

A simulator is two programs, run by Ledare's rules:

| Program | In | Out | Run by |
| -- | -- | -- | -- |
| Compile | A stage's simulations in Ledare's format | Their sessions, each a solver request, opaque to Ledare, with its members and the names of the plots that solving it writes | The planning of a pool's round |
| Solve | The solver request | A session's results in Ledare's files | `sessions_solve`'s template, an action a session |

Compile and solve are apart so that an edit of a translator reruns the
compilation alone, and a simulation only where its request's bytes changed. A
solver action's key holds its request's bytes, the set of models that it reads,
the solve program's closure, its environment and its command line, whose paths
path mapping maps: no pool, stage, block or package
([netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
"A solver session is keyed by its request: ...", and
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md),
"A solver action runs the kernel alone, ...").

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

**The models' sets.** The ngspice simulator reads two sets of models, each a
directory: the ordinary copy and the one that deals mismatch by device. Two
fixed roles carry them through the solver's wiring today: the merge tool's
command line (`--requests-output` and `--mismatch-requests-output`,
`ledare/spec/merge/main.rs`), the stage's providers (`results` and
`mismatch_results` of `_SessionsInfo`, `_SolvedInfo` and `_StageResultsInfo`),
the solver target's directories (`requests`, `mismatch_requests` and their
results) and every reader's arguments (`--results`, `--mismatch-results`). Step
4 keeps the two roles and their paths, as it keeps the programs' interfaces: a
PDK's simulator then reads two sets, ordinary and mismatch, which is what the
ngspice simulator needs. A map of sets that a simulator names, `<set>_requests`
and `<set>_results` chosen at analysis from `PdkInfo`, is step 5's to design and
step 6's to migrate to, with the merge's, the providers' and the readers' roles
([The map of model sets](#the-map-of-model-sets)). Either way a compile program
writes each request into the directory of the set that it reads, as the merge
writes two today, so that Bazel gives each solver action its set alone without
reading a request.

**The compile program behind the planning, deciding the sessions.** Today a
measurement type's round plans in data, the deck compiler (`ledare/sim/compile`)
compiles the plans in an action of its own (`LedareMeasurementCompile`,
`_compiled` in simulation.bzl), the runner writes the requests, and the merge
tool (`LedareMerge`) groups a stage's requests into sessions, named by their
digests, by comparing the regions of the decks that the compiler marks
(`PreparedSession.shared` and `seams`). Sign-off's planners compile their decks
in their own processes, linking the compiler's crate. The PDK's compile program
takes the deck compiler's and the grouping's place: it is given a stage's
simulations in Ledare's format and returns them grouped into sessions, each a
request with its members ([The user's decisions](#the-users-decisions), 18). The
planners give it their simulations instead of linking it. The ngspice
simulator's compile program keeps today's grouping, so what shares a session
doesn't change. A simulator of another kind may return one simulation per
session. The compile program also writes, beside each request, the names of the
plots that solving it writes, which the solver target's template declares before
the solve program runs; the merge tool writes them today, from the decks, which
it reads (`plots/<digest>/`, arrow_waveforms.md's
[Results](arrow_waveforms.md#results)).

**The results: what Arrow's format already gives.** Since arrow_waveforms.md's
step 3 (#74), a session's results are a directory: `<digest>/session.binpb`,
with the request's digest and the text outputs, and `<digest>/<plot>.arrow` for
each plot that the merge marked, which the kernel writes a batch at a time. A
plot's columns are float64, a complex vector two of them, each with its vector's
name and kind in its metadata, the plot's name and the format's version in the
schema's; the writer's options and version fix the bytes; and two crates alone
name an Arrow type, the writer, which the kernel links, and the reader, which it
doesn't, so that an edit of the reader reruns no simulation. A session of
several members names each member's outputs `m<position>_...`. That is the
container's layout and encoding, and it holds the two rules that this proposal
asked of the container, as it holds only named vectors of numbers and text, and
states no meaning. What it doesn't give:

- **Ledare's names.** A column's metadata holds its vector's name as ngspice
  writes it, in lower case, `v(out)`, `i(vmeter)` or a device's `@m...[...]`,
  and its kind as ngspice writes it, `voltage`
  (`ledare/sim/waveforms/write.rs`), which Ledare's readers parse. The compile
  program knows which of Ledare's vectors each of the simulator's outputs is,
  and writes that table into the request; the solve program names each column by
  Ledare's name from it, and reads nothing else of what it converts
  ([The user's decisions](#the-users-decisions), 19). It does so at step 6,
  which changes the solve program anyway.
- **Units,** which a column's metadata doesn't state: in the table, by a kind of
  Ledare's.
- **The read-back's record.** Ledare's readers read the stress read-back from
  the text outputs and hold a session to it. The solve program writes what it
  found into `session.binpb`, as a list of problems and a table of named counts
  and scales.
- **Each member's seed, and which modelled or estimated mismatch it used,**
  which the plans name today.
- **Which plots a request writes,** stated by the compile program, as above.

Step 5 designs these, with the compile program's batch interface and the map of
model sets ([Step 6 in detail](#step-6-in-detail)).

So a new quantity is a new vector that a request asks for, which changes the
request, and a simulation runs again only for that. The solve program's closure
holds its conversion, and an edit of the conversion reruns every simulation of
the PDK; the table and the container's two rules keep that edit rare. If edits
of a conversion turn out to rerun simulations often, the decoding moves
([Not chosen](#not-chosen) gives the two other places).

**The simulations' format** is mostly what the deck compiler reads today
(`ledare/sim/compile/compile.proto`): the fixture's circuit with what its blocks
carry beside it (the fingers' places, an extracted block's units, its scale of
the stress), the condition (corner, temperature, supplies, a gradient), and each
simulation's analyses, probes and drives, with its seed and its sources' values.
What the compile program returns adds what makes a session: the members that
share one reading of the circuit.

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

- **its compile program** is the deck compiler, from `ledare/sim/compile`, with
  the merge tool's grouping of a stage's decks into sessions, from
  `ledare/spec/merge`;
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
regions. With an opaque request, the PDK's compile program decides it, as it
groups a stage's simulations into sessions, and the ngspice simulator's keeps
today's comparison of the marked regions, so step 6 redesigns nothing of what
shares a session. What step 5 designs of it is the interface: how the compile
program is given a stage's simulations and returns their sessions, how a
member's results are found in a session's, and how a later round of an adaptive
check finds an earlier round's sessions. A library of Ledare's that helps
another simulator group its sessions, under `ledare/toolbox`, waits for a second
simulator; it would add to the interface and break none of it.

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
- `ledare/sim/session_testing.py`, which Arrow's step 3 added, for tests that
  read ngspice's own plots beside the kernel's files;
- nine test files that call it directly, the kernel's, the conformance and the
  measurement library's tests among them (counted at `30a446840`).

The sweeps proposal kept them in process for now (its decision 3). At step 6
they run the PDK's two programs, compile and then solve, as processes, through
`kernel.execute`, which becomes a thin adapter over them
([In-process callers](#in-process-callers)).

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
([pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md#pdks), "Every
PDK passes a conformance suite."), with the three on what shares a session
added.

The tests that read the models' text, as today's suite partly does, are the
ngspice simulator's own.

## Steps

Each step leaves `bazel test //...` and `bazel test //framework_tests/...`
green, and is one merge request or a few. A step that moves a file that every
action reads reruns everything once; no step is shaped to avoid that. With
sessions keyed by content, a step that plans again and writes the same requests
can rerun no simulation: each solver action is a cache hit where its request's
bytes are the same and its other inputs, the models, the kernel and its
environment, keep their bytes and their mapped paths. A step that reruns a
simulation and gets the same results reruns no reader of them where the results
keep their paths and the reader's other inputs stay as they were. Each step's
reruns below say which of those it keeps; its gate shows them.

The order: step 1 waits until arrow_waveforms.md's step 4 has merged, as both
edit the pool rules and step 1 reruns every simulation once by moving the PDK's
files. Steps 2 and 4 follow step 1, step 3's DRC PR (3.7, #159) merged ahead of
step 2's 2.18 by adding `decks` beside `drc_tool`'s existing judge-only
`config`, and step 6 follows steps 4 and 5. Steps 4 to 6 are written on Arrow's
results.

1. **`ledare_pdk`, `PdkInfo`, the PDKs' packages, and blocks that name them by
   label.** The two PDKs' files move from `ledare/pdk` to `pdks/<pdk>`, under
   Apache-2.0, each with its `ledare_pdk` target and its `testonly` library;
   `SPDX_DIRECTORIES` and LICENSING.md gain `pdks`. `ledare_block` takes `pdks`,
   which every block's call passes, from `blocks/pdks.bzl` here, from a table of
   Ledare's tests' own in a fixture, and from `project_template/` in a new
   project. A target's facts carry each of its names' `PdkInfo`, a block's from
   its `pdks` and a variant's from its block's facts, and `LedareBlockInfo`
   forwards them, so that a shared exceptions target still depends on no
   reader's provider; a shared file is validated by reader and process, and a
   block holds the process of a `ledare_values` file that it names to its key.
   Every loading-time reader of the PDKs' names reads the keys of `pdks`, and
   `ledare/pdk/pdks.bzl` goes. Every label built from a PDK's name goes: the
   rules take the PDK's target, or the target's facts, and read `PdkInfo`. What
   `listing.bzl` holds by PDK, `GUIDELINE_CHECKS`, `GUIDELINE_MATCHING_RULES`
   and which estimates each PDK has, moves into `PdkInfo` in today's shapes,
   attributes of `ledare_pdk`. `CHECKS`, which is keyed by no PDK, and the
   per-check targets stay as they are until step 2. The `pdk_names` aspect reads
   its label flag, makes no action of an empty catalogue, and runs on a
   populated one in this repository's build, which sets the flag;
   `project_template/` carries no line for it, as the aspect scans nothing of a
   module that uses Ledare ([The user's decisions](#the-users-decisions), 20).
   Every program outside tests takes the manifest or its files, and the tests
   that load a PDK by name take the `testonly` helper
   ([How a program finds its PDK's files](#how-a-program-finds-its-pdks-files));
   as a step-1 departure, `ledare_pdk` writes one manifest per PDK (in
   `EXEC_PATH` and `RLOCATION_PATH` forms) while block-specific files, such as
   the answers for a variant's chosen estimates, stay separate arguments until
   step 2 brings the per-block-and-PDK manifest with the check list and tools.
   In part 3, when the per-PDK files move out of `ledare/pdk/`,
   `ledare/pdk/answers.bzl`'s `answers_inputs`—which still builds descriptor,
   sign-off and estimate labels under `//ledare/pdk` from a PDK's name for the
   public answers targets in `ledare/pdk/BUILD.bazel`—must move those labels
   with the files. Gate M's module passes its block
   `pdks = {"gf180mcuD": "@ledare//pdks/gf180mcuD"}`. Reruns every action that
   reads a PDK's file, every simulation among them, once: the models' copies
   move.

2. **The PDK's list of checks, and the sign-off by stage (done: #100, #101,
   #103, #105, #106, #107, #109, #110, #113, #114, #115, #116, #126, #140, #141,
   #148, #150, #151, #153, #163, #167, #169, #188, and #195 2.19).**
   `ledare_check`, `ledare_check_tool`, `ledare_pool` and `ledare_estimate`;
   each PDK's list, with its pools; each toolbox check's configuration from its
   tool's target. `ledare_check_tool`'s shapes in step 2 are closed to today's
   three toolbox programs (`drc`, `signoff`, and `pool_check`); a generic
   program interface for a PDK's own checks, the per-block-and-PDK manifest
   (which nothing in step 2 would read), and a public `checks` attribute on
   `ledare_sweep` are deferred. Every hazard that is unchecked today is listed
   by its PDK as unimplemented (`unimplemented_reason`) with today's reason
   during step 2 so every sign-off table stays identical (pruning per PDK is a
   separate later PR for review); `spec_held_guidelines` becomes `ledare_check`
   entries of kind `spec_held` ("held by the block's spec", with no tool), and
   `left_out` becomes each entry's omission words (`left_out` /
   `left_out_guidelines` on `ledare_check`, plus `PdkList.invariant_left_out`
   via `matching_left_out` / `matching_left_out_guidelines` on `ledare_pdk` for
   invariants' omissions). Check and pool opt-out keys follow `[a-z][a-z0-9_]*`
   so every key works in `--test_filter` and as a Bazel output group.
   `<block>_<pdk>_signoff_reports` and the sign-off test, with their output
   groups, JUnit cases and `--test_filter`; the 11 families' per-check targets,
   the electromigration check's answers target, and 10 families' tags and suites
   go; the layout pools declared for every PDK and planning nothing where
   unlisted, and kept for a sweep that draws no layout; a sweep's entries, per
   tabulated key, each projecting its key's report from the sign-off target, a
   fault that the sign-off rule finds in one check declared as a failing action
   rather than a failed analysis, status entries that are no report, a reader
   that depends on no `PdkInfo`, and the sweep's guarantee narrowed to each
   failure's scope, in specs.md, `docs/sweeps.md` and a note in
   done/bazel_sweeps.md ([Sweeps](#sweeps)); the exceptions' validation,
   `unfinished`, the tables, the sign-off view and the rules index's validator
   on the sources of
   [Where each reader's keys come from](#where-each-readers-keys-come-from); the
   framework's inventories of layouts on `//blocks:lvs_tests`, and the guide's
   command; the catalogue and its test go. The toolbox's sign-off checks, with
   the planners and the readings' program of its pool kinds, move to
   `ledare/toolbox/signoff`. A deck's entry runs the DRC package's check by the
   PDK's name, as today, until step 3 gives it the runner with the PDK's
   configuration. The reports' targets fold first, into
   `<block>_<pdk>_signoff_reports` (and a sweep's variant without layout's
   `<block>_<pdk>_circuit_signoff_reports`), whose runs keep today's command
   lines, inputs, outputs and mnemonics, so that no report reruns; while the
   per-check tests and a sweep's per-report entries last, a family of today's
   that a PDK's list answers by no tool, as gf180mcuD's unimplemented
   high-voltage wells and preferred resistor currents, is a transitional run of
   the toolbox's own tool, which goes with them. Reruns every report of the
   PDK's checks, whose outputs move into the sign-off target, whose figures move
   from the catalogue into the tools' configurations and whose programs move;
   every planning round of the layout pools, whose answers and planners move;
   the readings, the tables and the views. No simulation, where the planning
   writes the same requests: the step moves no model, kernel or path of a solver
   action. What moves to the toolbox and what stays, PR by PR, is
   [Step 2's toolbox split](#step-2s-toolbox-split). Gate M
   (`framework_tests/downstream_sweep`) declares its own `ledare_pdk`
   (`//pdk:gf180mcuD`) over `@ledare//pdks/gf180mcuD`'s files, tool targets,
   pools, simulator (`:ngspice`), estimates, and public `:root` aliases (with
   `//LICENSES:no_source` metadata), leaving out `poly_currents`, and verifies
   that `poly_currents` is neither run nor reported as missing. Departures from
   the plan:

   - **2.15 split into 2.15a (#153) and 2.15b (#163):** `#125` (quadtree mesh)
     edited `ledare/signoff/poly_currents` tests while open, so resistor
     currents and preferred resistor currents moved first in 2.15a (#153) and
     poly currents, narrow poly, and `poly_rust` moved in 2.15b (#163) once
     `#125` merged.
   - **Typed readings kind in 2.16 (#167):** each pool readings protobuf carries
     a typed kind field (`PoolReadings` / `HotCarriersReadings`) rather than an
     undeclared tag, with every toolbox pool-check program refusing missing or
     mismatched kinds and `_LEDARE_POOL_PROGRAMS` deleted.
   - **Estimates-consistency check (#169):** a follow-up added analysis-time
     validation in `ledare_pdk` refusing mismatches between a tool
     configuration's `estimates` and the PDK's estimates for the hazards it
     fills, and tightened the doc-example validators.
   - **2.18's (#188) scope decisions:** `Signoff` stayed as the estimates-only
     format until step 6 (`6.3`); `PdkManifest.signoff` stopped being written
     while its schema field stays until `6.3` so manifest readers don't rebuild;
     and `answers.py` stayed in Python (minus catalogue mode) for the
     `LedarePoolAnswers` and `LedareSignoffConfig` fills while `matching` got a
     Rust filler.

   Before-and-after counts, analysis profiles and heap usage are in
   [Step 2 measurements](#step-2-measurements).

3. **The layout tools (done: #118, #129, #132, #134, #133, #137, #159, and #162
   3.8).** The DRC package's runner apart from the PDKs' deck configurations
   (`decks` on `drc_tool` beside its existing judge-only `config`, merged in
   #159 ahead of step 2's 2.18 because nothing in 3.7 needed 2.18 first);
   extraction, LVS and fill named by `PdkInfo` (`ledare_layout_tool` with closed
   `kind`, replacing step 1's `PdkInfo.physical_verification` and `fill_files`),
   and moved to `ledare/toolbox/extraction`, `lvs` (with
   `LedareReferenceNetlist` moved from `block_layout` into `layout_lvs`) and
   `fill`; `ledare/toolbox/drc`, holding the runner alias, `drc_adapt` and
   `drc_tool`, while `DrcReport` and `drc_actions` stay in the framework and
   DRC's run stays two actions in `signoff_reports.bzl`; the extraction's result
   as a typed `ledare.Extraction` message (`ledare/circuit/extraction.proto`,
   passed to the deck compiler via `Annotated.extraction` in `compile.proto`),
   with the block under test, deck compiler, runner probes and symmetry check on
   it so symmetry no longer links the extraction crate. Two departures from the
   original sketch:

   - **3.4 re-scoped (#137):** the extraction crate moved to
     `ledare/toolbox/extraction` and the DUT's remaining text readers switched
     to the typed message, while `ExternalSpice` and the extracted module's
     SPICE text stay in the circuit until step 6 because testbench names hash
     the circuit text (removing it would rerun every post-layout simulation) and
     `circuit.proto` is linked by extraction, LVS and every sign-off report
     ([The extraction's result](#the-extractions-result)).
   - **`Verification`'s dead tool fields stay in `pdk.proto` until step 4.3b:**
     stripping them changes the compiled descriptor's bytes (~13,200 non-runfile
     actions, every layout drawing among them), so they leave together with
     `Simulation` in step 4.3b (one rerun for both), held equal to the tools'
     configurations by `descriptor_agreement_test` in
     `ledare/toolbox/{extraction,lvs,fill}`. Their readers outside the tools
     move to the tools' configuration before the strip: `extraction_check.py`'s
     `descriptor_config` (it feeds the mirror calibration's
     `LedareFixtureInputs`), and `lvs_check.py`'s `descriptor_config`, the
     fallback that `//framework_tests/private:stick_draw_report -- --check` and
     the stick tests reach. The fill tool's interface is what
     [fill_under_parents.md](fill_under_parents.md) builds, which was built
     first. Reran DRC, LVS, extraction and fill (one tool per PR, byte-identical
     outputs), every reader of an extraction, and the deck compilations, with no
     simulation rerun. Before-and-after counts are in
     [Step 3 measurements](#step-3-measurements).

4. **The ngspice simulator as a package, behind `PdkInfo` (done: #154 4.1, #155
   4.2, #158 4.3a, #172 4.3b, and #177 4.4, plus #89).** The deck compiler, the
   merge tool, the kernel and the models' rules moved to
   `ledare/toolbox/ngspice` (`ngspice_simulator` in
   `ledare/toolbox/ngspice/defs.bzl`, public `:compile`, `:merge`, and `:kernel`
   aliases, and `pdk_models`/`pdk_model_bins` under
   `ledare/toolbox/ngspice/models`), and `Simulation`, the cell devices and the
   models' copies became its configuration (`pdks/<pdk>/<pdk>_simulation.txtpb`,
   compiled as `ngspice_simulator(config = ...)`), with the mismatch and stress
   estimates declared on `ledare_simulator.estimates`; `kernel_closure_test`
   moved to `ledare/toolbox/ngspice` and pins the kernel's new paths and each of
   `+http_archive+ngspice`'s eight files by name (#158). `PdkInfo.simulator`
   (`ledare_simulator`, closed by `kind = "ngspice"`) names its compile, merge
   and solve programs, its two model sets (`models` and `mismatch_models`, kept
   as the two roles in the merge's command line, stage providers, solver target
   and readers), its `cell_devices`, its `config`, and its estimates: the
   compile actions run `simulator.compile`, stage merges run `simulator.merge`,
   and `sessions_solve`'s template runs `simulator.solve`
   ([The simulator](#the-simulator)). No interface changed: the programs are
   today's. The ngspice-owned decisions (netlisting, model copies, model bins,
   decks, mismatch, deck compiler, stage merging, and solver kernel) moved to
   [ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md)
   in 4.4. Until step 6, framework code still reads `ledare.Simulation` (in a
   framework format) and the symmetry calibration still links `sim_compile` via
   `//ledare/signoff/measure:prepared_rust`, the dependency test's one exception
   (#158), which step 6 removes; the toolbox's layout pool planners and LVS
   reference netlist link `sim_compile` as one toolbox package depending on
   another. The mend of the solver's wiring landed separately (#89):
   `LedareRemoveStaleResults` reads the solver target's link to `requests_<n>`,
   the artifact that the solver's template reads, keeping every solver action's
   key; a transient remote cache error with Build without the Bytes was put down
   to the two reading it under two names, which is unconfirmed, as it didn't
   reproduce. Departures from the original plan:

   - **4.3a and 4.3b rode separate solo trains** rather than stacking onto one
     train: holding 4.3a's ~900-line move across step 2's tail rebases was
     avoided at the cost of one extra rerun of 4.3a's 9,935 identical-output
     actions (with zero simulations).
   - **4.3b did not wait for 2.18:** "What stays in the descriptor" keeps the
     four sign-off figures (`DescriptorSignoff`), so 4.3b stripped `Simulation`
     and `Verification`'s dead tool fields (`magicrc`, `netgen_setup`,
     `extraction_magicrc`, and the fill generator oneof, moving `KlayoutFill`
     and `MagicFill` to `ledare/toolbox/fill/config.proto`) as soon as step 3
     closed (#162).
   - **Extraction and LVS tools take `ledare.Simulation` themselves, and
     `ledare_pdk` refuses mismatched files:** `ledare_layout_tool`
     (`magic_extraction`, `netgen_lvs`) takes `simulation` directly (refused on
     `fill`), so a layout-only PDK without a simulator still extracts and checks
     LVS (naming its tools' file in `PdkManifest.simulation`), while
     `ledare_pdk` refuses a PDK whose simulator and extraction/LVS tools take
     different `ledare.Simulation` files.
   - **`Simulation` stayed framework-owned through step 4**
     (`ledare/pdk/simulation.proto`, with neutral `nominal_temperature`,
     `diffusion_stress`, and `diffusion_sheet_resistance` moved to the
     descriptor's top level) so its framework readers
     ([What planning reads of the simulator](#what-planning-reads-of-the-simulator))
     need no toolbox exception until step 6 splits it; `probed`,
     `compile.proto`, `cell_devices.proto`, `model_bins.proto`, and the planning
     copy tool (`ledare/spec/merge:preparation_copy`/`preparation_plan`) stayed
     framework-owned, while `ledare/layout:dummies` split `reference_netlist`
     (`testonly`) so the DUT links no compiler, and `kernel_lib`, `readback`,
     `preparation`, `sessions`, `compile_rust_library`, and `pool_gate` became
     `testonly`.
   - **The descriptor strip's rerun was added to step 4's rerun accounting:**
     stripping `Simulation` and `Verification`'s tool fields changes the
     compiled descriptor's bytes and every layout/symmetry pool's identity (and
     `CompileInputs`' bytes), rerunning every reader of the descriptor once with
     zero simulations: drawn GDS, filled GDS, extraction, LVS, compile outputs,
     merged requests, readings, reports, sign-off tables, and sweep outputs
     (plus the model directories and model bins) stayed byte-identical, while
     pool plans changed in their bound identity only (in #172's final gate at
     `5aa47196f`, 1,088 identity changes across 1,443 pools — 218 spec, 301
     electromigration, 287 channel, 282 symmetry — and 112 identity-bound
     symmetry calibration plans, with zero request, stage, or plain-plan
     differences; two layout test goldens embedding the descriptor and
     `bench_geometry_test`'s pinned manifest SHA-256 updated).

   Remaining follow-ups from step 4:

   - #155's `kernel_closure_test` named-file tightening was already completed in
     #158 (`_EXTERNAL` pins each of `+http_archive+ngspice`'s eight files by
     name).
   - Stale `ledare/sim/solver` comments in `ledare/sim/session.proto` and
     `third_party/ngspice/ngspice.sh.tpl` are deferred to step 6, because both
     enter every solver action's key and editing them reruns every simulation
     (minor stale comments also remain in `ledare/spec/stale_results/lib.rs` and
     `ledare/layout/eda.rs`, whose binaries did not rerun in 4.3b).
   - Renaming the `Signoff` message to an estimates-only format (2.18's
     decision) is deferred to step 6.
   - Two #172 review follow-ups are tracked separately ahead of step 6's gate:
     teaching `pool_gate compare` to re-verify embedded calibration batch
     digests on older `list --pairing` artifacts and hash the merged decoded
     `plan` rather than the raw last field occurrence, and having
     `symmetry_report.rs` and `group_lines` refuse a missing `--simulation`
     where a parallel passive needs sizing instead of defaulting to
     `length_unit_m = 0`.

   Reran every simulation once in 4.2 (byte-identical results at the same paths,
   no reader of a result reran), the compile/plan/merge/models actions in 4.3a,
   and every descriptor reader in 4.3b (zero simulations in 4.1, 4.3a, 4.3b, and
   4.4). Measured counts are in [Step 4 measurements](#step-4-measurements).

5. **Detail step 6 (done: #88)**, as a section here, on arrow_waveforms.md's
   results: the compile program's batch interface, how it is given a stage's
   simulations and returns their sessions, with how a member's results are found
   in a session's and how a later round finds an earlier round's sessions; the
   simulations' and the results' formats, with Ledare's names, units, the
   read-back's record, seeds and plots that [The simulator](#the-simulator)
   lists; and the map of model sets that replaces the two fixed roles. What
   shares a session isn't redesigned: the ngspice simulator's compile program
   keeps today's grouping. Reruns nothing. The section is
   [Step 6 in detail](#step-6-in-detail).

6. **The simulator's two programs (done: #187 6.1, #192 6.2, #208 6.3, #185 6.4,
   #209 6.5, #241 to #245 6.6, #275 6.8, and 6.7 close; follow-ups #178, #199,
   #217, #253 and #276).** Compile and solve behind `PdkInfo`, the compile
   program grouping a stage's simulations into sessions and the solve program
   renaming its outputs to Ledare's names by the request's table and writing
   their units and the read-back into the session's directory; the map of model
   sets (`PdkInfo.simulator.model_sets`) in the merge's, the providers' and the
   readers' places; the runner and the sign-off checks' pools on them, the
   in-process callers too (through the Rust driver `//ledare/sim:driver`), and
   step 4's one dependency-test exception (`_TOOLBOX_EXCEPTIONS`) gone; and the
   extracted module without its SPICE text, which step 3 kept
   ([The extraction's result](#the-extractions-result)). What landed per
   sub-step:

   - **6.1 (#187):** `pool_gate`'s held-equal listing
     (`ledare/spec/gate/held.proto`), its lister of the old format (`held`), its
     independent std-only resolver (`//ledare/spec/gate:resolve`), and
     `compare-held` (including `--pair-sessions-by-place`).
   - **6.2 (#192):** `ledare.SimulatorFacts` (derived from the ngspice
     configuration by `LedareSimulatorFacts`) for planning readers that don't
     compile, and typed passive sizes in whole nanometres on
     `ledare.Extraction`.
   - **6.3 (#208, stacked on #192):** `ExternalSpice` replaced in
     `circuit.proto` by a typed body of cards (`Cards`); shared SPICE card facts
     moved to the toolbox message `ledare.toolbox.spice.CardFormat` (attribute
     `spice_card_format`); `Signoff` renamed to estimates-only `HazardAnswers`
     and `PdkManifest.signoff` removed; `Simulation` unhooked from
     `//ledare/pdk:pdk`.
   - **6.4 (#185):** Ledare's simulator-independent vector names crate
     (`//ledare/sim/names`) and step 6's interface protobuf formats
     (`vector.proto`, `kept.proto`, `simulations.proto`, `result.proto`,
     `index.proto`, and `ledare/toolbox/ngspice/request.proto`) added beside the
     existing formats.
   - **6.5 (#209):** the ngspice batch compile program (`ngspice_compile`) and
     solve-side conversions (`ngspice_convert`), plus the zero-dependency
     `//ledare/sim/names:label` split, added beside the existing programs with
     zero simulation or compile reruns.
   - **6.6 (#241 to #245, one solo train):** "the switch", stacked in five
     layers — #241 (a) pool rules, `PdkInfo.simulator.model_sets`, format
     cutover and planners; #242 (b) solve program and Arrow version 2; #243 (c)
     runner's and sign-off's readers on each stage's index; #244 (d) views; and
     #245 (e) the in-process adapter, the `ledare.toolbox.ngspice.Simulation`
     configuration split, the cards-only `spice_cards` crate for
     `reference_netlist`, the pool gate's new side, tests, docs and deletion of
     the old compile and merge binaries (`compile_main.rs`,
     `compile_protocol.rs`, `prepared_session.rs`, `compile_extension.rs`, and
     the merge binary). This was the one full simulation rerun.
   - **6.8 (#275):** a Rust driver of the PDK's two programs
     (`//ledare/sim:driver`, crate `sim_driver`), bound via `_decode` in place
     of `kernel.py`'s Python adapter, requested by the user before the close
     (originally the first item of [Left for later](#left-for-later)), plus
     `//framework_tests/private:facade_pool_test` closing acceptance case 10.
   - **Follow-ups:** #178 (`pool_gate` calibration-batch check hardening and
     requiring `--simulation` in `group_lines`), #199 (Gate M matching-rule
     names and `no-pool-gate` scope on `layout_manual` drawn-layout pools), #217
     (`answers.py`'s remaining fills rewritten in Rust), #253 (from the
     fixture-switches thread: refusing saved top-level nets named with ngspice's
     `save` keywords, and allowing single-vector plain-write plots), and #276
     (end-to-end tests of acceptance cases 5, 6 and 11).
   - **6.7 (this close):** updates `docs/internal/decisions.md` summaries,
     records step 6's done-list, departures and measured counts, updates
     [Left for later](#left-for-later), verifies no old compile/merge binaries
     remain, and moves the proposal to `docs/proposals/done/pdk_packages.md`
     with a stub at `docs/proposals/pdk_packages.md`. The stub was removed on
     2026-12-07, every citation pointed here.

   Departures from the plan:

   - **6.3 ran as its own PR before the switch, stacked on 6.2 on one solo
     train:** dropping `ExternalSpice` renames every post-layout testbench and
     deck, so at the user's choice (2026-12-05) it landed before 6.6 so that
     6.6's stage-0 deck firewall could hold every session's deck byte for byte.
     6.3 stacked on 6.2 (#192) on solo train 706 because both rerun
     `extraction.proto`/`circuit.proto` linkers, and also folded in 2.18's
     deferred `Signoff` → `HazardAnswers` rename and `PdkManifest.signoff`
     removal; its post-layout rerun was all disk-cache hits on the train (0
     `LedareSimulate` executed).

   - **Author-facing names confirmed by the user (2026-12-06):**
     `ledare.toolbox.spice.CardFormat` and attribute `spice_card_format` for the
     shared cards' facts; `HazardAnswers` for the estimates-only format;
     `ledare_simulator.model_sets` (renamed from the proposed `sets`);
     `ordinary` and `mismatch` for the ngspice simulator's two sets; and
     `LedareCompile`, `compile_files`, `compile_program`/`solve_program`, and
     `compiled_<n>.binpb`/`--compiled` kept as proposed. Minor schema
     adjustments in 6.2 and 6.4 nested `SimulatorFacts.Corner`/`.Added`, renamed
     `class` to `device_class` on `Device` and `ListedDevice` (avoiding Python's
     keyword), and placed `Kept` in `ledare/sim/kept.proto` to avoid a proto
     import cycle.

   - **The configuration split landed in layer (e) (#245):** `Simulation` moved
     out of `ledare/pdk` into `ledare/toolbox/ngspice/simulation.proto`
     (`ledare.toolbox.ngspice.Simulation`) as the ngspice simulator's own
     format, reserving all `CardFormat` fields so it holds none of them; the
     compile program and model copy tools read `CardFormat` beside it, and
     `reference_netlist` moved onto a cards-only crate (`spice_cards`) that
     links no `Simulation`.

   - **The two-current refusal names Ledare's labels, not ngspice's names:** in
     the hot carrier reader (`extract.rs`), a metered device bound to two
     currents is refused in Ledare's labels (`METERED6.m0[channel_current]`)
     rather than ngspice's spelling, because the framework's reader sees the
     simulator's table only through each stage's index (recorded in
     [Left for later](#left-for-later) if the old wording is ever wanted back).

   - **Acceptance case 5's D1/DD1 pair is two members, not one:** the schematic
     diode `D1` and the extracted-cards diode `DD1` lower to distinct decks and
     two members rather than one for four reasons:

     1. every deck names its testbench by a SHA-256 of the typed circuit (in the
        title `* ledare testbench <name>` and `* testbench <name>`, via
        `structure` in `ledare/toolbox/ngspice/compile/deck.rs` for shared
        analyses and `module_hash` in `ledare/spec/runner/testbench.rs` for the
        rest), and a netlist child and a cards child are different protos so
        they never hash alike (uniting them would change the name in every
        request—15,802 on `main`—and rerun every session);
     2. a MOSFET card cannot give `nf`, `m` or `par`/`mult` (which the netlister
        writes on every schematic MOSFET), and gf180mcuD's MOSFET cards carry
        `ledare_stress`, so MOSFET children could never share in any case;
     3. `pdk_passives` counts any module of cards as holding passives, so a
        passive-free card module uses its condition's passive corner where its
        schematic uses the typical one; and
     4. on top of these, 6.3's card writer emits bare `.ends` against the
        schematic netlister's `.ends <name>`, and schematic PDK-passive cards
        carry `m=1`.

     The user chose to keep the departure, since fixing it would rerun every
     simulation while only ever uniting diode and passive children. Ledare's
     card identity (`["DUT", "D1"]`) holds on both, verified end-to-end from
     solve through view join and declined-estimate report in #276.

   - **`noisy=0` resistors inside PDK cells are a recorded limitation:**
     `ngspice_compile` reads `noisy=0` of the deck's own cards alone (such as
     switches' control resistors) and holds a PDK cell's pieces noisy because
     `cell_devices` does not record per-piece noiselessness. Neither bundled
     PDK's ngspice models write `noisy=0` on a piece today; where one does, the
     solve program fails the session loudly naming the plot role and missing
     total (see [Left for later](#left-for-later)).

   - **Compile-program table refusals, `onoise*` scoping, and #253:** in 6.5
     (#209), a survey of all 13,055 requests across 391 active pools at
     `aaaa2a7d9` found 0 bare `save` lines and at least 2 saves per analysis and
     capture, so `ngspice_compile` refuses bare `save` lines, unfiltered
     analyses, and ordinary single-vector `op`/`capture` plots (`v(all)`) with
     exit 1 instead of modeling ngspice's default save. The bare-before /
     wrapped-after top-level `onoise*`/`inoise*` rule is scoped strictly to
     `deck.rs`'s `noise` form (refusing other forms in both `deck_tables.rs` and
     `resolve.rs`, after tests showed ngspice's integrated-noise phase rather
     than opening `noise1` flips the spelling). #253 (from another thread)
     refused saved top-level nets named with ngspice's `save` keywords (`all`,
     `allv`, `alli`, `nosub`, `nointernals`) and allowed single-vector
     plain-write (`set plainwrite`) plots of switch fixtures while refusing
     empty plain writes. In 6.6b (#242), merged sessions whose members' captures
     save different inner nets also gained per-member capture tables (keeping
     one shared table where saves match).

   - **Acceptance case 14 used the disk cache in place of a remote cache:** this
     machine has a shared disk cache and no remote cache, so the two fresh-base
     minimal-download runs (`--remote_download_outputs=minimal`) ran against the
     disk cache (all 13,055 solves disk-cache hits in each).

   - **The estimates cache check allows `LedareElectromigrationConfig` after an
     override of a planned estimate:** the electromigration filler reads
     `planned_estimates.binpb` (`--taken-estimates`) to write the block's
     electromigration configuration, so `tools/estimates_cache` admits
     `LedareElectromigrationConfig` in those steps (verified on `rc_lowpass`).

   - **Main moved under the 6.6 stack (#259 and #261 changed extraction):** #259
     (joining extracted resistors under 1 mΩ) and #261 (Magic resistor figures)
     changed every post-layout deck after 6.6's first Phase 2 gate at
     `3733461ca`, leading to a full re-gate at the final base (`df6415a6b` /
     `2d3e33d7c`) and to the merge train's hold policy on simulation-pipeline
     PRs until the stack merged.

   - **Step 6.8 (#275) added before the close:** at the user's request, the Rust
     driver of the two programs (`//ledare/sim:driver`) for in-process callers
     landed immediately after 6.6 and before 6.7's close, dropping it from
     [Left for later](#left-for-later).

   - **Netlist-modules-once proposed and shelved (#257):** storing each netlist
     module once per stage as a shared solver input (planned as a layer (f) on
     the 6.6 train) was proposed and shelved as #257: saving ~0.5 GiB across 418
     MiB of requests was not worth the added concept once 6.6 had cut the
     planning side from 2,407 MiB to 46 MiB.

   Gate evidence and after-step-6 analysis counts are in
   [Step 6 measurements](#step-6-measurements).

## Step 2 measurements

Before-and-after measurements taken on the shared Linux host (`nproc = 32`,
Bazel `9.3.3`, `--host_jvm_args=-Xmx4g`, `--local_resources=cpu=12`, fresh
server via `bazel shutdown` before each timed `--nobuild` run). Baseline
("Before") was taken at `4ca5585b3` (#99, end of step 1); "After" was taken at
`318ef14b7` (#188, end of 2.18) plus 2.19's two public `:root` aliases in
`pdks/{gf180mcuD,sky130A}/BUILD.bazel` (0 actions). Steps 3, 4, #125, #185 and
parallel block/variant work also merged between `4ca5585b3` and `318ef14b7` (+21
block/variant-PDK pairs, +182 transitioned pool stages), so repository-wide
totals reflect both step 2's folding and parallel growth.

Because `bazel analyze-profile` was removed in Bazel 9.3.3, phase timings below
are extracted from `--profile` Chrome-trace JSON (`build phase marker` events).
The after-step-2 measurement window ran under sustained shared-machine load
(1-minute load 38.5–79.5 across all runs); every timed run was repeated across
two steady-state passes, and every run's `uptime` before and after is recorded
verbatim. Deterministic metrics (target counts, configured targets, aspect
applications, `used-heap-size-after-gc`, and sampled Starlark CPU) are
load-independent, whereas after-step-2 wall times reflect host contention
(`Launch Blaze` alone rose from 0.54 s when quiet to 1.5–4.2 s).

### Target counts (`bazel query //... --output=label_kind`)

Filters match [A block's targets by PDK](#a-blocks-targets-by-pdk)
(`P = (gf180mcuD|sky130A)`, `C` the 11 folded check families, `S` the 10
families' suites):

| Category | Proposal (`30a446840`) | Before (`4ca5585b3`) | After (`318ef14b7` + 2.19) | Delta vs before | Notes |
| -- | -: | -: | -: | -: | -- |
| Targets of `//...` | 49,490 | 50,276 | **44,613** | −5,663 | 248 → 296 rule classes; includes +2 `:root` aliases in 2.19 |
| Targets of `//blocks/...` | — | 9,005 | **6,856** | −2,149 | −23.9% across all blocks |
| Tests of the 11 families (`^_reading_test` `_${P}_${C}$`) | 2,822 | 2,822 | **272** | −2,550 | Unified `_signoff` tests (+**11** `_circuit_signoff` = 283 pairs) |
| Arguments of the 11 families | 2,822 | 2,822 | **0** | −2,822 | Replaced by **285** `signoff_arguments` on `gf180mcuD`/`sky130A` (290 total incl. fixtures) |
| Reports of the 11 families (+ `circuit_signoff`) | 2,822 | 2,822 (+10) | **0** (+0) | −2,832 | Replaced by **295** `signoff_reports` on `gf180mcuD`/`sky130A` (304 total; 1 `layout_drc` fixture remains) |
| Electromigration answers (`_electromigration_answers`) | 254 | 254 | **0** | −254 | All `_planned_answers`: 518 → **285** (`_pool_answers` only) |
| Suites of the 10 families (`:.*_${S}_tests$`) | 1,801 | 1,831 | **0** | −1,831 | All `test_suite`: 4,267 → **2,624** (`*_signoff_tests`: 183 → **198**) |
| Pairs of block/variant and PDK | 262 | 262 | **283** | +21 | `_voltages` test before; `_signoff` (272) + `_circuit_signoff` (11) after |
| PDK check-list & estimate targets | 0 | 0 | **334** | +334 | `ledare_check` 161, `ledare_check_tool` 92, `ledare_estimate` 58, `ledare_pool` 23 |
| Pools' rounds and stage results | 4,555 | 4,559 | **4,911** | +352 | Parallel block/variant growth |
| View targets (7 view rules) | — | 2,745 | **2,917** | +172 | `_verification_view` 569, `layout_view` 544, `_info`/`_parameters`/`_schematic`/`_signoff_view` 369 each, `_bench_view` 328 |
| Sweeps (`_sweep_all`) / entry tests | — | 24 / 271 | **26** / **638** | +2 / +367 | 116 `_sweep_entry_test` + 469 `_sweep_key_entry_test` + 27 `_sweep_pdk_entry_test` + 26 `_sweep_runs_entry_test` (per-key entries from 2.10) |
| `//blocks/inverter:all` | 300 (proj. 226) | 302 | **230** | −72 | −23.8%: 86 `sky130A` + 86 `gf180mcuD` + 58 own (13 check suites, down from 23); 4 above the 226 projection (+1/PDK `signoff_arguments`, +1/PDK step-1 `_pdk_descriptor_file`) |
| `//blocks/strongarm:all` | — | 655 | **511** | −144 | −22.0% (2 layouts × −72) |
| `//blocks/cdac:all` | — | 311 | **239** | −72 | −23.2% |
| `//blocks/buck_stage:all` | — | 310 | **238** | −72 | −23.2% |

### Fresh-server `bazel build --nobuild` wall time and heap

Steady-state fresh-server runs (`output_base/external/` materialized;
`--local_resources=cpu=12`, `--host_jvm_args=-Xmx4g`):

| Target pattern & run | Uptime load before (1m / 5m / 15m) | Load after (1m) | Top-level | Packages | Configured targets | Aspect apps | Launch | Init | Eval | Load + Analyze | Elapsed | `VmHWM` | `used-heap-size-after-gc` |
| -- | -- | -: | -: | -: | -: | -: | -: | -: | -: | -: | -: | -: | -: |
| `//blocks/...` before (run 2) | 10.87 / 20.95 / 19.38 | 11.98 | 3,357 | 2,087 | 82,828 | 42,115 | 0.851 s | 0.805 s | 0.236 s | **5.365 s** | **7.257 s** | 2.71 GiB | **356 MB** |
| `//blocks/...` before (run 3, quiet) | 2.76 / 15.34 / 17.54 | 5.31 | 3,357 | 2,087 | 82,828 | 42,115 | 0.542 s | 0.737 s | 0.213 s | **5.380 s** | **6.873 s** | 2.35 GiB | **356 MB** |
| `//blocks/...` after (pass 1, high load) | 75.53 / 62.50 / 61.87 | 73.53 | **2,767** | 2,104 | **81,061** | **38,131** | 2.664 s | 3.548 s | 0.836 s | 15.760 s | 22.808 s | 2.74 GiB | **348 MB** |
| `//blocks/...` after (pass 2, high load) | 54.98 / 48.06 / 55.58 | 67.45 | **2,767** | 2,104 | **81,061** | **38,131** | 4.160 s | 3.620 s | 0.931 s | 18.844 s | 27.556 s | 2.86 GiB | **347 MB** |
| `//...` before (run 2, quiet) | 3.06 / 11.22 / 15.73 | 11.73 | 20,967 | 2,336 | 161,456 | 167,991 | 0.538 s | 0.762 s | 0.810 s | **10.355 s** | **12.466 s** | 4.21 GiB | **801 MB** |
| `//...` before (run 3, quiet) | 3.28 / 9.72 / 14.77 | 10.58 | 20,967 | 2,336 | 161,456 | 167,991 | 0.544 s | 0.747 s | 0.665 s | **11.648 s** | **13.604 s** | 4.20 GiB | **799 MB** |
| `//...` after (warm Starlark profile, lowest load) | 38.52 / 51.08 / 59.31 | 42.53 | **20,418** | 2,359 | **166,181** | **162,477** | 1.718 s | 2.670 s | 1.768 s | 17.729 s | 23.887 s | 4.28 GiB | **803 MB** |
| `//...` after (pass 1, high load) | 73.01 / 63.07 / 62.08 | 79.54 | **20,418** | 2,359 | **166,181** | **162,477** | 2.210 s | 3.263 s | 2.366 s | 32.003 s | 39.842 s | 4.44 GiB | **797 MB** |
| `//...` after (pass 2, high load) | 66.70 / 51.82 / 56.56 | 77.97 | **20,418** | 2,359 | **166,181** | **162,477** | 2.933 s | 3.307 s | 2.323 s | 33.928 s | 42.491 s | 4.31 GiB | **796 MB** |
| Targeted DRC before (`inverter_sky130A_drc_report`, quiet) | 3.05 / 15.56 / 19.93 | 4.42 | 1 | 1,671 | **47,420** | 5,165 | 0.543 s | 0.745 s | 0.075 s | **3.361 s** | **4.724 s** | 1.34 GiB | **205 MB** |
| Targeted DRC after (`inverter_sky130A_signoff_reports --output_groups=drc`, pass 1) | 66.37 / 58.87 / 60.72 | 75.56 | 1 | 1,918 | **58,193** | 5,982 | 2.232 s | 3.536 s | 0.335 s | 12.128 s | 18.231 s | 2.12 GiB | **226 MB** |
| Targeted DRC after (`--output_groups=drc`, pass 2) | 76.69 / 56.44 / 57.89 | 77.50 | 1 | 1,918 | **58,193** | 5,982 | 2.009 s | 3.130 s | 0.362 s | 9.410 s | 14.911 s | 1.97 GiB | **226 MB** |
| `//blocks/strongarm:all` before (run 3) | 12.86 / 13.14 / 18.11 | 12.73 | 232 | 2,068 | 72,961 | 18,303 | 1.448 s | 1.061 s | 0.107 s | **4.141 s** | **6.757 s** | 2.10 GiB | **283 MB** |
| `//blocks/strongarm:all` after (pass 1 / pass 2) | 76.45 / 65.50 / 62.95 & 76.58 / 58.03 / 58.38 | 72.55 / 77.82 | **192** | 2,085 | **72,940** | 18,334 | 1.483 / 1.611 s | 3.177 / 2.993 s | 0.458 / 0.502 s | 11.679 / 12.048 s | 16.798 / 17.155 s | 2.55 / 2.41 GiB | **283 MB** |
| `//blocks/cdac:all` before (run 2, quiet) | 5.47 / 12.91 / 18.43 | 7.20 | 125 | 2,067 | 72,456 | 17,105 | 0.545 s | 0.775 s | 0.075 s | **4.150 s** | **5.545 s** | 2.09 GiB | **278 MB** |
| `//blocks/cdac:all` after (pass 1 / pass 2) | 70.19 / 64.97 / 62.85 & 76.39 / 59.21 / 58.76 | 70.10 / 78.36 | **105** | 2,084 | **72,494** | 17,291 | 1.624 / 1.721 s | 3.103 / 2.875 s | 0.387 / 0.303 s | 11.660 / 12.053 s | 16.775 / 16.953 s | 2.26 / 2.23 GiB | **279 MB** |
| `//blocks/buck_stage:all` before (run 1) | 11.95 / 21.62 / 22.17 | 12.85 | 124 | 2,067 | 72,445 | 16,939 | 0.544 s | 0.739 s | 0.074 s | **4.288 s** | **5.644 s** | 2.14 GiB | **279 MB** |
| `//blocks/buck_stage:all` after (pass 1 / pass 2) | 68.09 / 64.83 / 62.85 & 76.73 / 60.64 / 59.25 | 69.21 / 76.87 | **104** | 2,084 | **72,483** | 17,123 | 1.470 / 1.602 s | 3.102 / 2.881 s | 0.459 / 0.310 s | 10.730 / 10.195 s | 15.761 / 14.990 s | 2.32 / 2.50 GiB | **279 MB** |

### Starlark CPU profile and `bazel dump --rules` on `//...`

Fresh-server `--nobuild --starlark_cpu_profile` (10 ms sampling, warm
`output_base/external/`) and `bazel dump --rules` on `//...` (total Starlark CPU
**27.760 s → 25.290 s**; external/non-Ledare roots—including BCR `MODULE.bazel`
and `/virtual_builtins_bzl/`—18.310 s / 65.96% → 15.820 s / 62.55%; Ledare-repo
roots 9.450 s / 34.04% → 9.470 s / 37.45%; rule CTs 118,233 → 122,901; rule
actions 248,196 → 247,278; all aspect apps 168,178 → 162,687):

| Target / rule group | Before Starlark CPU | After Starlark CPU | Before rule CTs (actions) | After rule CTs (actions) | Notes |
| -- | -: | -: | -: | -: | -- |
| Folded per-check / sign-off rules (`_reading_test`, `_pool_*`, `layout_drc`, `layout_signoff`, `*_arguments`, `_planned_answers`, `signoff_reports`, `signoff_arguments`, `signoff_report`, `test_suite`) | 0.120 s (0.43%) | **0.110 s (0.43%)** | 9,576 (23,847) | **2,039** (9,822) | −7,537 CTs, −14,025 rule actions; `_signoff_reports_impl` 0.050 s + `_signoff_arguments_impl` 0.060 s (no quadratic regression) |
| Block/variant macro loading (`_ledare_block_impl`, `_ledare_variant_impl`) | 1.640 s (5.91%) | **1.020 s (4.03%)** | — | — | −38% (`_ledare_block_impl` 1.180 → 0.740 s, `_ledare_variant_impl` 0.460 → 0.280 s) |
| PDK package rules (`ledare_pdk`, `ledare_check`, `ledare_check_tool`, `ledare_pool`, `ledare_estimate`, `ledare_layout_tool`, `ledare_simulator`) | \<0.010 s | **0.050 s (0.20%)** | 23 (111) | **1,109** (461) | `_ledare_check_impl` 0.030 s, `_ledare_pdk_impl` 0.020 s |
| Pool rounds, stage results, `sessions_solve`, readings | 0.160 s (0.58%) | **0.400 s (1.58%)** | 11,027 (35,714) | **11,909** (38,002) | `_stage_results` 2,283 → 2,465; `sessions_solve` 2,285 → 2,467 (+182 stages) |
| Transition-multiplied infra (`toolchain`, `config_setting`, `pdk_names_runtime`, `judging_libraries`, `toolchain_type`, `constraint_value`) | \<0.010 s | \<0.010 s | 42,202 (0) | **48,932** (0) | +6,730 CTs (`toolchain` 31,536 → 36,792), now **39.8%** of all rule CTs |
| Views (7 view rules) | 0.120 s (0.43%) | **0.090 s (0.36%)** | 1,065 (3,415) | **1,125** (3,595) | 0.92% of rule CTs (most of the 2,917 query targets are `manual`) |
| Global aspects (`pdk_names`, `_judging_aspect`, `quantity_dimensions`, `ty_aspect`) | 3.570 s (12.86%) | **3.870 s (15.30%)** | 147,907 apps | **141,223** apps | `_pdk_names_impl` 2.310 → 2.720 s (65,492 → 62,975 apps); `_judging_aspect_impl` 1.010 → 0.860 s (32,790 → 31,867 apps) |

### Takeaways for decision 23

- **Sign-off folding paid off as expected without Starlark regressions.**
  Removing the 11 per-check families cut 7,537 configured rule targets (−72 per
  single-layout block; `//blocks/...` 9,005 → 6,856 query targets and 82,828 →
  81,061 configured targets), reduced `//blocks/...` post-GC heap from 356 MB to
  347–348 MB and held `//...` post-GC heap slightly below baseline (799–801 MB →
  796–797 MB) despite +4,725 configured targets added in parallel, cut
  block/variant macro loading CPU by 38% (1.64 s → 1.02 s), and kept sign-off
  `_impl` CPU flat at 0.11 s (0.43%).
- **Targeted DRC analyses more, as predicted.** Building
  `//blocks/inverter:inverter_sky130A_signoff_reports --output_groups=drc`
  executes only DRC's two actions, but analyses the full sign-off target graph
  (47,420 → 58,193 configured targets; `cquery deps` 37,401 → 48,167; post-GC
  heap 205 MB → 226 MB), pulling in the layout pools (`_electromigration_round`,
  `_channel_round`, `sessions_solve`) and the other toolbox Rust/ngspice tool
  dependencies.
- **For decision 23, `sessions_solve` transitions—not views—dominate remaining
  graph size.** Views are only 1,125 configured rule targets (0.92%) because
  most are `manual`. By contrast, +182 transitioned pool stages added +6,730
  transition-multiplied infrastructure configured targets (`toolchain` alone
  grew from 31,536 to 36,792), bringing transition-multiplied infrastructure to
  **48,932 / 122,901 (39.8%)** of all configured rule targets in `//...`.

## Step 3 measurements

Target and action counts over `//...` and `aquery deps(//...)`, counted before
step 3 at `origin/main` `fb37a1c97` (step 2.8 merged) and after step 3.7 at
`origin/main` `4e6f156b1` (step 3.1–3.7, step 2.9–2.14, 2.15a and 2.17, and step
4.1–4.3a merged, with 2.15b and 2.16 waiting on #125; solver actions
`LedareSimulate` are `map_directory` templates expanded at execution and are not
counted by `aquery`):

| What | Before (`fb37a1c97`) | After (`4e6f156b1`) |
| -- | -- | -- |
| Targets of `//...` (`bazel query //... --output=label_kind`) | 41,102 | 43,428 |
| Top-level targets analysed by `aquery deps(//...)` | 18,928 | 19,857 |
| `block_layout` / `layout_extraction` / `layout_lvs` / `layout_gds` targets | 255 / 253 / 253 / 255 | 270 / 267 / 267 / 266 |
| `signoff_reports` targets (each runs DRC where its PDK lists it) | 274 | 295 |
| `layout_drc` (DRC variants fixture) / `_drc_check` (DRC package's own) | 1 / 3 | 1 / 3 |
| `LedareExtract` | 255 | 267 |
| `LedareLvs` | 253 | 264 |
| `LedareReferenceNetlist` (moved from `block_layout` into `layout_lvs` in #132) | 303 | 264 |
| `LedareFill` / `LedareFillMirrored` | 303 / 303 | 318 / 318 |
| `LedareDrc` / `LedareDrcAdapt` / `DrcCheck` / `LedareDrcFixture` | 270 / 270 / 3 / 1 | 283 / 283 / 3 / 1 |
| `LedareMeasurementCompile` (total: post-layout / before layout) | 1,055 (416 / 639) | 1,091 (432 / 659) |
| `LedarePlan` / `LedareMerge` | 3,636 / 3,636 | 3,779 / 3,779 |
| Readers of `*_extracted.spice` | `LedareBlockUnderTest` 228, `LedareSymmetryReadings` 257, `LedarePlan` 1,031 (symmetry), 12 `RunfilesTree`, 1 `Genrule` | 0 `Ledare*` actions (1 `Genrule`, 14 `PythonZipper`, 15 `RunfilesTree`; 30 total) |
| Readers of block `*_extraction.binpb` (excluding PDK `ExtractionConfig` inputs of `LedareExtract`) | — | `LedareBlockUnderTest` 236, `LedareSymmetryReadings` 268, `LedarePlan` 1,079, 1 `RunfilesTree` (1,584 total) |
| Readers of `block_under_test.binpb` (before and after layout) | `LedareRunnerPlan` 544, `LedareRunnerExtract` 543, `LedareRunnerReport` 544, `LedareRunnerAdvance` 273, `LedareFigureRequests` 23, bench views 40 | `LedareRunnerPlan` 562, `LedareRunnerExtract` 561, `LedareRunnerReport` 561, `LedareRunnerAdvance` 291, `LedareFigureRequests` 23, bench views 40, 1 `PythonZipper`, 1 `RunfilesTree` (2,040 total) |
| Readers of `*_lvs_report.binpb` | `LedareBlockUnderTest` 228, `LedareSignoffData` 14, `LedareSweepTable` 6, 685 `RunfilesTree` | `LedareBlockUnderTest` 236, `LedareSignoffData` 14, `LedareSweepTable` 7, 15 `PythonZipper`, 722 `RunfilesTree` (994 total) |
| Readers of the PDKs' compiled descriptors (`gf180mcuD.binpb`, `sky130A.binpb`) | 18,345 total (~12,900 excl. `RunfilesTree`, `PythonZipper`, `PdkNames`: `LedareLayout` 303, `Stick*` 648, `Script*` 174, 317 subcell templates, `LedarePlan` 2,444, `LedareBlockUnderTest` 544, `LedareModels` 16, ...) | 18,711 total (13,204 excl. `RunfilesTree` 2,341, `PythonZipper` 1,275, `PdkNames` 1,891: `LedareLayout` 321, `Stick*` 690, `Script*` 182, 337 subcell templates, `LedarePlan` 2,551, `LedareBlockUnderTest` 562, `LedareModels` 16, ...) |

Overall target and action counts grew between `fb37a1c97` and `4e6f156b1` from
other PRs landing in parallel (step 2.9–2.17, step 4.1–4.3a, and new
fixtures/blocks), while step 3's structural shifts are directly visible:
`LedareReferenceNetlist` dropped from 303 (equal to `LedareFill`, inside
`block_layout`) to 264 (equal to `LedareLvs`, inside `layout_lvs`, 54 fewer than
`LedareFill`'s 318); all `Ledare*` readers of `*_extracted.spice` dropped from
1,516 to 0 as they moved onto `*_extraction.binpb` (1,583 `Ledare*` actions);
and descriptor readers remain at 13,204 non-runfile/lint actions until step 4.3b
strips the retained dead `Verification` tool fields together with `Simulation`.

## Step 4 measurements

Measured counts across step 4's five PRs on the shared x86 machine
(`--local_resources=cpu=8`, one output base per gate).
`LedareRemoveStaleResults` is a local uncached action (`no-cache`) that runs on
every clean build and is listed separately from cached build reruns:

| PR | Scope | `LedareSimulate` executed | Other `Ledare*` / build reruns | Local uncached `LedareRemoveStaleResults` | Byte-identity gate |
| -- | -- | -: | -- | -- | -- |
| 4.1 (#154) | `ledare_simulator`, `PdkInfo.simulator`, toolbox aliases | 0 (13,034 cache hits) | 0 `linux-sandbox` executions; 0 changed `actionKey`s across `LedareMeasurementCompile` (1,085), `LedareMerge` (3,737), `LedarePlan` (3,737), `LedareModels` (16), `LedareModelBins` (8), `LedareRemoveStaleResults` (4,680) | 4,618 executed (`bazel clean && bazel build //...`) | 6/6 PDK manifests & lists, 62/62 tables identical; Gate M & attribution fixture passed |
| 4.2 (#155) | Solve program (`kernel`) moved to `ledare/toolbox/ngspice/solver` (solo train) | **10,850 distinct sessions executed** of 13,029 `LedareSimulate` (2,009 hits + 170 deduplicated via path mapping) in **2,193 s (36 min 33 s)** at 8 CPUs, critical path 2,145 s (round 1 at `bc0555843`); round 2 at `a9c3aa3ec` executed 4 newly added sessions + 13,033 hits from round 1's moved-kernel cache | 0 other `Ledare*` or `Runner*` actions | 0 in PR builds (same server, unchanged inputs; 44 in round 2 parent build) | Round 1: **222,406 files** (111,203 results in 13,034 sessions) byte-identical. Round 2: **223,006 files** (**111,503 results** in 13,042 sessions: 13,042 `session.binpb`, 98,461 `.arrow`) byte-identical; `pool_gate` (1,390 pools, 3,715 stages, 13,123 requests) & 62/62 tables identical; `sharing_test`, Gate M & attribution fixture passed |
| 4.3a (#158) | Deck compiler, merge, and models' rules moved to `ledare/toolbox/ngspice` (solo train) | 0 | **9,935 `Ledare*` actions** (9,529 executed, 406 hits from the four-block pre-check / pre-gate build): `LedareMeasurementCompile` 1,089, `LedarePlan` 3,725, `LedareMerge` 3,725, `LedareBlockUnderTest` 561, `LedareSymmetryReadings` 270, `LedarePoolReadings` 289, `LedareReferenceNetlist` 264, `LedareModels` 8, `LedareModelBins` 4; plus 1 `Genrule` (`chosen_records_files`); 0 `Runner*` | 0 (same server) | **171,811 output files** across every `Ledare*` and `Genrule` spawn byte-identical; `pool_gate` (1,407 pools, 3,760 stages, 13,142 requests, after #157) & 62/62 tables identical; Gate M passed |
| 4.3b (#172) | Descriptor strip: `Simulation` to `ledare/pdk/simulation.proto` and `<pdk>_simulation.txtpb`; `Verification` tool fields stripped (solo train) | 0 (in `//...`, `bazel test //...`, and merge train 671) | **8,920 actions executed + 15,438 disk-cache hits** (24,358 spawns) in the gate's `//...` build against `37afab05d` (all descriptor readers: layouts, fills, DRC, LVS, extractions, plans, compiles, merges, readings, reports, views); on merge train 671: 0 `LedareSimulate`, 0 `LedareMerge`, 82 `LedareLayout` with byte-identical drawings | Covered in the gate's same-server build | Four-block firewall (16 GDS, 8 extractions, 8 extracted SPICE, 16 LVS/netgen reports, 8 `layout.spice`, 4 model dirs & bins) byte-identical; across `//...`, compile (29,820), merged requests (13,233), readings (2,529), reports (5,376), tables (853), sweeps (2,968), spec extractions (572), and #170's `parallel_resistor_drops_test` (570) byte-identical; `pool_gate` (1,443 pools, 3,856 stages, 13,258 requests): 0 request/stage/plain-plan diffs (plans changed in bound identity only: 1,088 identity changes, 112 identity-bound symmetry plans); Gate M & attribution fixture passed |
| 4.4 (#177) | Docs, ngspice decisions moved to `ledare/toolbox/ngspice/docs/decisions.md`, status & step 6 updates | 0 (13,158 cache hits) | 0 `Ledare*` sandboxed actions (docs and lint actions only: 1 `ExtractDocTextproto` in `bazel clean && bazel build //...`, plus `MarkdownLinks`, `//docs:public_docs_manifest`, `//docs:agents_md_test`, and 6 doc-reading tests) | 4,778 executed (`bazel clean && bazel build //...`) | `//tools/lint:markdown_links`, `format.check`, `//docs/...`, and `bazel test //...` pass |

## Step 6 measurements

Gate measurements below come from each PR's gate description (#187, #192, #208,
#185, #209, #241, #275 and #276) and the corresponding merge-train runs; the
after-step-6 target and `aquery` action counts were measured directly at `main`
`8d3e1dd98` without building or simulating anything.

### PR-by-PR gate counts

| PR | Scope | `LedareSimulate` executed | Gate & byte-identity evidence |
| -- | -- | -: | -- |
| 6.1 (#187) | `pool_gate` held-equal listing, old-format lister, independent resolver, `compare-held` | 0 | Zero-rerun `aquery`: 13,703/13,703 identical keys (`LedarePlan` 3,875, `LedareMerge` 3,875, `LedareMeasurementCompile` 1,099, `LedareRemoveStaleResults` 4,854). Initial `held` run across `//...`: 1,443 pools (11 unlisted skipped), 3,856 stages, 50,235 simulations, 13,258 sessions, 185,522 files, 31,279 records (177 MB, byte-identical across two runs in ~10 min 48 s each; `compare-held` equal in 6–9 s); 84 `pool_gate_test` tests |
| 6.2 (#192) | `SimulatorFacts` (`LedareSimulatorFacts`), typed passive sizes in nm on `ledare.Extraction` | 0 | Solo gate vs `6c94e33f4`: 16,668 spawns executed, 10,191 disk-cache hits, 0 `LedareSimulate`; four-block firewall 495 files, 0 unexpected diffs (cdac extractions gain 32 sizes each); `pool_gate compare --allow-identity-changes=signoff` 0 diffs (1,443 pools, 3,856 stages, 13,258 requests); 62/62 tables identical; Gate M & attribution fixture (104 checks) passed |
| 6.3 (#208, stacked on #192, train 706) | Typed `Cards` replacing `ExternalSpice`, `CardFormat` (`spice_card_format`), `HazardAnswers`, `PdkManifest.signoff` removed, `Simulation` unhooked | 0 (12,955 disk-cache hits) | Re-gated vs `2ea0cb1af` (and train 706 green, 6,462 tests, 0 `LedareSimulate`/`LedareMerge`/`LedareLayout` executed): deck firewall 373 pre-layout pools / 7,324 requests byte-identical, 124 post-layout pools / 4,135 requests equal modulo testbench/module names; `compare-held --pair-sessions-by-place` equal across 1,452 pools, 30,992 records (12,056 member keys renamed); reports, readings, tables and sweeps byte-identical; Gate M (12/12) & attribution fixture (104 checks) passed |
| 6.4 (#185) | `//ledare/sim/names` crate and step-6 interface protobufs beside existing formats | 0 | Zero-rerun `aquery`: 13,703/13,703 identical keys; 6,402/6,402 tests passed (all 13,158 `LedareSimulate` disk-cache hits in cold-cache run) |
| 6.5 (#209) | `ngspice_compile` batch compile program and `ngspice_convert` beside existing programs | 0 | Zero-rerun `aquery` vs `aaaa2a7d9`: 13,831/13,831 identical keys (`LedareMeasurementCompile` 1,125, `LedareMerge` 3,907, `LedarePlan` 3,907, `LedareRemoveStaleResults` 4,892); dual-binary equivalence tests across stages and shapes; train 709 green (6,465 tests, 0 `LedareSimulate`/`LedareMerge`/`LedareLayout`/`LedarePlan` executed) |
| 6.6 (#241–#245, solo train 747) | The switch (5 layers): pool rules, `model_sets`, solve program & Arrow v2, index-based readers, views, adapter, `ledare.toolbox.ngspice.Simulation`, pool gate new side, old binaries deleted | **One full rerun** (4,604 executed + 8,523 disk-cache hits at final base `df6415a6b`) | **First Phase 2 gate (`3733461ca`, #241):** 1,452 pools (11 unlisted skipped), 3,877 stages, 49,773 simulations, 13,055 sessions, 184,360 files; stage-0 deck firewall 391 pools / 11,486 sessions equal (0 stops); `compare-held` equal (30,992 records, decoded values bit for bit); two fresh output bases (`--remote_download_outputs=minimal`, `--modify_execution_info=^LedareCompile$=+no-cache`) ran all **2,425 `LedareCompile`** actions with all **13,055 solves** disk-cache hits and **125,595 compile outputs** (2,425 indexes, 2,425 states, 13,055 requests, 99,936 plot markers, 3,877 simulation files, 3,877 plans) byte-identical; 580 spec reports, 559 sign-off reports, 2,357 resolved readings, 13 views, 278 tables and 24 sweep files byte-identical; re-check replay of 2,425 `LedareCompile` actions matched all 117,841 outputs byte for byte. **Final gate at train base (`df6415a6b` / `2d3e33d7c`, #241):** **1,530 pools** (11 unlisted skipped), **4,099 stages**, **49,905 simulations**, **13,127 sessions**, **184,822 files**; stage-0 deck firewall 409 pools / 11,528 sessions equal (0 stops); `compare-held` equal (**31,094 records**, identities and values bit for bit); byte-identical against `2d3e33d7c` across 3,543 report/view/table/sweep files, 3,898 report-target files (except 183 raw readings files differing only in `Stored` session/plot names and Arrow-v2 sizes, whose 140 resolved baselines and sign-off reports are byte-identical), and 2,533 resolved readings (296 targets); Gate M (15/15) & attribution fixture (107/107) passed; train 747 green (6,705/6,705 tests in 33 s from cache: 0 `LedareSimulate`, 5 `LedareCompile`) |
| 6.8 (#275) | Rust driver `//ledare/sim:driver` for in-process callers, `facade_pool_test` (case 10) | 0 | Zero-rerun `aquery` vs `33816e0f5`: all 36,089 `Ledare*` keys and 8,490 solver-target actions preserved (only `reused_pool`'s 2 `LedareCompile`, 4 `LedareRemoveStaleResults`, 2 solver templates and 4 symlinks added); 13 `execute` runs + `compile_batch` listing byte-identical to Python adapter (334 entries, 237 files, 15 sessions); `facade_pool_test` bit-for-bit parity across 3 pools / 15 simulations; train 755 green (6,806 tests, 0 `Ledare*` executed) |
| Follow-ups (#178, #199, #217, #253, #276) | `pool_gate` hardening, Gate M names & scope, `answers.py` in Rust, `save`-keyword refusal & plain writes, acceptance tests 5, 6 and 11 | 0 | #217: 286 pool answers, 6 sign-off configs and 74 EM configs byte-identical, 0 sims; #253: kernel closure unchanged, 0 sims; #276: tests only, train 751 green (6,721 tests, 0 sims) |

### Analysis-only counts before and after step 6

Measured at `main` `8d3e1dd98` with `bazel query //... --output=label_kind` and
`bazel aquery --local_resources=cpu=8` (`--host_jvm_args=-Xmx4g`, no builds or
simulations). Before-6.6 counts are taken from step 6.5's gate at `aaaa2a7d9`
(#209) and step 3's measurements at `4e6f156b1` above; growth in total pools,
stages and targets reflects parallel block, variant and fixture additions (such
as #270 and #275's `reused_pool`). `LedareSimulate` actions are expanded at
execution from `StarlarkMapActionTemplate` on `//ledare/sim/sessions:solve` and
are counted in #241's gate above rather than by `aquery`.

| What | Before 6.6 (`4e6f156b1` / `aaaa2a7d9`) | After step 6 (`8d3e1dd98`) | Source / notes |
| -- | -: | -: | -- |
| Targets of `//...` (`bazel query //... --output=label_kind`) | 43,428 (`4e6f156b1`) | **48,654** | `bazel query` at `8d3e1dd98` (44,613 at step 2 close) |
| Top-level targets analysed by `aquery deps(//...)` | 19,857 (`4e6f156b1`) | **21,602** | 170,712 configured targets, 174,100 aspect applications |
| Pool targets (`spec` / `symmetry` / `electromigration` / `channel`) | — | **1,737** (598 / 309 / 422 / 408) | `bazel query` at `8d3e1dd98`; 2,884 non-final rounds, 2,891 `_stage_results` |
| `LedareMerge` | 3,907 (`aaaa2a7d9`, #209) | **0** | Removed in 6.6 (#241); stage grouping moved into `LedareCompile` |
| `LedareMeasurementCompile` | 1,125 (`aaaa2a7d9`, #209) | **0** | Removed in 6.6 (#241); per-type compilation replaced by `LedareCompile` |
| `LedareCompile` | 0 | **2,830** | Added in 6.6 (#241); one compile action per active non-final pool stage |
| `LedarePlan` | 3,907 (`aaaa2a7d9`, #209) | **4,524** | Every active round (including final rounds, which run no `LedareCompile`) |
| `LedareMeasurementCalls` | — | **1,644** | `aquery` at `8d3e1dd98` |
| `LedareRemoveStaleResults` | 4,892 (`aaaa2a7d9`, #209) | **5,658** | 2 × 2,829 listed stage results (one per model set: `ordinary`, `mismatch`) |
| `LedareSimulatorFacts` | 0 | **11** | Added in 6.2 (#192) |
| Solver target actions (`filter("^//ledare/sim/sessions:solve$", deps(//...))`) | — | **11,328** | 2,832 `StarlarkMapActionTemplate` + 8,496 `Symlink` (13,127 `LedareSimulate` sessions at #241's final gate) |
| Runner & DUT actions (`LedareBlockUnderTest`, `LedareRunner{Plan,Extract,Collect,Report,Advance}`) | — | **3,277** | `BlockUnderTest` 594, `Plan` 594, `Extract` 593, `Collect` 593, `Report` 592, `Advance` 311 |
| Readings actions (`LedarePoolReadings`, `LedareSymmetryReadings`, `LedareResolvedReadings`) | — | **818** | 403 / 304 / 111 |
| Layout, extraction, LVS, DRC & sign-off report actions | — | **5,645** | `Layout` 356, `Extract` 299, `Lvs` 296, `ReferenceNetlist` 296, `Drc` 313, `DrcAdapt` 313, `Signoff` 307, `CircuitSignoff` 90, `MatchingReport` 294, `SymmetryReport` 294, pool reports 2,787 (`Voltages` 394, `ResistorCurrents` 391, `HotCarriers` 391, `DiodeBias` 391, `Electromigration` 305, `PolyCurrents` 302, `NarrowPoly` 302, `PreferredResistorCurrents` 172, `HighVoltageWells` 139) |
| Total `Ledare*` / `Runner*` actions (`aquery` summary over `deps(//...)`) | — | **36,095** | `aquery` at `8d3e1dd98` (`Ledare.*` and `Runner.*` mnemonics) |

## Step 2's toolbox split

Step 2 ends with five PRs that move the toolbox's sign-off programs out of
`ledare/signoff`, each in the PR that reruns what it moves
([The user's decisions](#the-users-decisions), 15). The decisions cite them by
number:

| PR | Moves to `ledare/toolbox/signoff` | Configuration |
| -- | -- | -- |
| 2.13 | The pool kinds' two planners and the readings' program | The pool's entry |
| 2.14 | Voltages, diode bias, high-voltage wells | Each tool's own |
| 2.15 | Resistor currents and their guideline, poly currents and narrow poly | Each tool's own, `poly_resistance` among the poly tools' |
| 2.16 | Hot carriers, electromigration's main | Each tool's own |
| 2.17 | The sign-off program, three of its hazards' checks, its circuit mode | The sign-off tool's own |

This section was mapped at main `94ae8d5cc` with `bazel query`'s `deps`, `rdeps`
and `somepath`, and with `bazel aquery --output=summary` for each mnemonic's
count of actions over `//...`. It was revised after a review that checked it the
same way and against the source. Nothing was built.

### The split map

A target stays the framework's where a framework target that stays links it. The
rest of a program's own code moves with the program. Moving a crate changes the
bytes of every binary that links it: its paths are in their panic messages, and
LLD keeps the exception tables of the functions that it drops (signoff.md, "The
extraction writes a typed result, ..."). So a shared crate that moved would
rerun its framework readers too, every block's symmetry planning for `measure`,
and every table, view and sign-off test for a report's format.

| Of `ledare/signoff` | Side | PR | Why |
| -- | -- | -- | -- |
| `measure:layout_pools_rust`, the crate `signoff_layout_pools` (`em_plan`, `channels_plan`, `layout_pool`, `pool_readings`, `spool`), and its three one-line mains, `electromigration:plan_rust`, `hot_carriers:plan_rust` and `:pool_readings_rust` | Toolbox | 2.13 | The pool kinds' planners and the readings' program. No other program links the crate, though it sits in `measure` |
| `voltages:voltages_report` and `voltages_rust`; `diode_bias:diode_bias_report`, `diode_bias_rust` and `protected`; `high_voltage_wells:high_voltage_wells_report` and `high_voltage_wells_rust` | Toolbox | 2.14 | The diode bias check links `voltages_rust`, the crate's one other user, so the two move together |
| `resistor_currents:resistor_currents_report`, `preferred_resistor_currents_report` and `resistor_currents_rust`; `poly_currents:poly_currents_report`, `narrow_poly_report` and `poly_currents_rust`; `electromigration:poly_rust` | Toolbox | 2.15 | `poly_rust` is the poly checks' alone. It links the network, which stays |
| `hot_carriers:hot_carriers_report`, `hot_carriers_rust` and `channels_part_proto`; `electromigration:electromigration_report` | Toolbox | 2.16 | The electromigration check's main. Its logic, `check_rust`, stays (below) |
| `program:signoff` and `program_rust`; the hazards' crates of `device_sizes`, `mos_capacitors` and `speed_critical_fanout` | Toolbox | 2.17 | The sign-off program's. The other eleven hazards' crates stay (below) |
| Each moving program's `exec_program`, its Python front (`<family>_program`, `electromigration`, `poly_currents`, `:measuring`), its fixtures and its tests | Toolbox | Its program's | They run the program for the conformance and fixture tests. None has a user that isn't a test |
| The reports' formats: each family's `<family>_report_proto`, `:report_proto`, `:reports_proto`, `:report_golden_proto`, `lvs:lvs_report_proto` | Framework | — | The table, the judge, `reading_tests`, the sweep's record, the goldens and the views read them, as `DrcReport` stays the framework's |
| The readings' formats: `:readings_proto`, `hot_carriers:channel_readings_proto`, `electromigration:simulation_proto` | Framework | — | The toolbox writes and reads them, and `measure`, the symmetry and matching programs, the resolved readings, the judge and the sweep table link them |
| The words: each family's `<family>_reading_rust`, `guidelines`, `:pool_reading_rust`, `:holding_rust` | Framework | — | The judges (`//ledare:judges`), the table and `reading_tests` link them |
| Shared code: `measure`'s other crates, `voltages:devices_rust`, `cells`, `command`, `sparse`, `records`, and the package's own crates (`readings_rust`, `pool_program_rust`, `items_rust`, `exact_rust`, `passive_units_rust`, `signoff_file_rust`, `boxes_rust`, `python_int_rust`, and `hazards_rust` until 2.18); the Python readers `electromigration`'s `at`, `entering`, `use` and `limits`, `hot_carriers:channel_readings`, `:pool`, `:pool_readings` and `:readings` | Framework | — | The symmetry and matching checks, the flat devices' extension and the framework's Python link them too |
| The judge, the table, `answers_tests`, `reading_tests`, `symmetry`, `matching`, `lvs` | Framework | — | Ledare's judging and its invariants |
| `drc:drc_adapt` | Toolbox | Step 3 | Ledare's DRC logic, `ledare/toolbox/drc` |

Thirteen crates are shared by a moving program and a framework target that
stays, and they stay. The matching program (`matching:matching_report`) reaches
every one of them; the judge, the table and the sign-off view reach none:

- **`electromigration:network_rust`** (`em_network`), which the electromigration
  and poly checks link, and the matching check's `matching_cell_rust`,
  `matching_check_rust` and `matching_measures_rust`.
- **`electromigration:check_rust`** (`signoff_electromigration`), the
  electromigration check itself, whose `Flat`, `cell_of`, `rules` and
  `inlets_holding_with_modules` the matching check uses. So 2.16 moves the
  check's main, `electromigration_report.rs`, its Python front and its fixtures,
  and the check's logic stays.
- **Eleven of the fourteen hazards' crates,** which `cells:cells_rust` links, as
  a cell runs their checks as methods of its own (`cells/rings.rs`'s
  `u_shaped_diffusion`, for one), and the matching check links `cells`
  (`matching_check_rust`): `butted_taps`, `contact_coverage`, `guard_rings`,
  `matched_cuts`, `redundant_cuts`, `resistor_routing`, `source_taps`,
  `tap_contacts`, `tap_distance`, `u_shaped_diffusion` and `well_bias`. So 2.17
  moves the sign-off program with the three hazards' crates that `cells` doesn't
  link, and the eleven checks' code stays.

Splitting what the matching check uses out of the two electromigration crates,
or the hazards' checks out of `cells`, edits a crate that the matching program
links, and reruns every matching report (261). The electromigration crates are
the mesh stream's too ([scalable_signoff_mesh.md](scalable_signoff_mesh.md)).
Each split is a change of its own, after step 2
([What is left to decide](#what-is-left-to-decide), 3).

A family keeps two packages: `ledare/signoff/<family>`, of its format, its words
and what it shares, and `ledare/toolbox/signoff/<family>`, of its program. The
pools' crate and mains go to `ledare/toolbox/signoff/pools`, the sign-off
program to `ledare/toolbox/signoff/program`, and each of the three hazards to
`ledare/toolbox/signoff/<hazard>`. The aliases of `//ledare/toolbox/signoff`
keep their names and point at the moved targets, so a PDK's package changes
nothing for a move. `POOL_KINDS`, `POOL_READINGS` and ledare.bzl's
`_POOL_CHECKS` stay the framework's, as names and no dependency: the macro
declares the toolbox's pool kinds for every PDK
([The user's decisions](#the-users-decisions), 17), and step 2's shapes are
closed.

### The dependency test

No target of `ledare` outside `ledare/toolbox` depends on the toolbox unless it
is `testonly`. 2.13 adds the test of it in two halves, as step 1's rule on the
PDKs' packages has them (pdks_and_tools.md, "Ledare's non-test code names no PDK
or PDK package, ..."):

- **Edges.** The `pdk_names` aspect's dependency half follows every attribute,
  `data` and generated files, through targets outside `ledare` and external
  repositories, and exempts `testonly` targets and targets outside `ledare`. It
  also fails the analysis of a target in `ledare` outside `ledare/toolbox` that
  reaches one in `ledare/toolbox`, the toolbox's own targets exempt. Where the
  aspect stops at a PDK's target (`_pdk_names_impl` in
  `ledare/lint/pdk_names.bzl` returns the target's own label as its closure),
  the PDK half already fails a non-test framework target that reaches it, so a
  path to the toolbox through a PDK fails as a PDK edge, and the toolbox's
  closure needn't pass that return. A path through any other target outside
  `ledare` carries both closures. A reader can run the half's query:
  `attr(testonly, 0, kind(rule, //ledare/... - //ledare/toolbox/...)) intersect rdeps(//ledare/..., //ledare/toolbox/...)`.
- **Labels in rules.** A framework rule's private attribute is an edge of the
  targets that the rule makes, which are in the blocks' packages, where the
  aspect exempts them. So a sibling of `pdk_bzl_names_test` reads every `.bzl`
  of `ledare` but the toolbox's and the test files that it exempts, and refuses
  a label of `//ledare/toolbox`. Its cases include the one that the aspect
  misses: a framework rule with a literal private default,
  `attr.label(default = "//ledare/toolbox/…")`, whose target a package of
  `blocks/` makes. Today's such labels are the pools' rounds' `_planner`
  (`ledare/spec/simulation.bzl`) and the readings' `_runner`
  (`ledare/ledare.bzl`), which 2.13 takes from the pool's entry
  (`PdkPoolInfo.planner` and `readings_program`); the block macro's lists of
  programs for its import tests (`ledare/ledare.bzl`'s `pools`, `readers`,
  `layout_pools` and `_POOL_CHECKS`), which 2.13 to 2.16 empty
  ([The moves](#the-moves)); and `_LEDARE_POOL_PROGRAMS`
  (`ledare/pdk_checks.bzl`), which empties family by family.

It has two limits, as step 1's rule has: a label that a `.bzl` computes, as
`Label("//ledare/" + name)` or a formatted string, escapes the literal scan; and
the aspect sees an alias's resolved destination, so a framework target that
depends on a toolbox alias of a framework target, as
`//ledare/toolbox/signoff`'s aliases of `ledare/signoff`'s programs are until
each moves, is seen as depending on that target.

At `94ae8d5cc` the query gives seven targets. Two are LVS's and the extraction's
Python fronts, `//ledare/layout:verified` and `:extraction_check`, which only
tests use; 2.13 marks them `testonly`. Five are `manual` fixtures that fail to
build by design, which reach a PDK's package and through it the toolbox:
`//ledare/lint:pdk_dep_fixture_*` and
`//ledare/tests/variant_test:parameters_user`. The test has fixtures of its own:
a framework target that reaches the toolbox fails to build, and a `.bzl` that
names it fails the test.

**Exceptions:** none in step 2. Test-only edges are allowed, not listed: the
layout's tests of the extraction (`//ledare/layout:extraction_fingers_test` to
`//ledare/toolbox/extraction:diffusion_probe`), the stick cases' checks, the
fixture PDKs and tools of `//ledare/tests/pdk_packages_test`, `ledare/signoff`'s
conformance tests and fixture pools, the agreement tests, and every test that
uses a real PDK, whose package uses the toolbox
([The user's decisions](#the-users-decisions), 13). Step 4 names one exception,
the symmetry calibration, framework code that links the ngspice simulator's
compiler (#158). The spec's conditions read the simulator's configuration in a
framework format and need none. The layout pools' planners link the compiler
too, but they are the toolbox's own from 2.13, one toolbox package depending on
another.

### The moves

Each PR is gated as step 2's others are. A build of `//...` against a disk cache
that `main` filled executes no `LedareSimulate` and no mnemonic but those below,
and the rendered tables are the same. A count is the number of actions of a
mnemonic over `//...`. Moving a program changes its path in every action that
runs it, as only `LedareSimulate` maps paths, so those actions rerun with the
move; what a gate holds is their outputs' bytes, compared with the parent's.

**2.13, the pools' planners and the readings' program.**

- **Moves** the pools' crate and its three mains. The rounds take the planner,
  and the readings their program, from the PDK's pool entry, in place of their
  private attributes. The planning's figures and estimates come from the entry
  (`figures`, `estimates`) in place of the `pool` answers set's choice of
  `PdkInfo`'s. With no framework default left to hold a PDK's planner to,
  `ledare_pool` refuses a planner of another kind, which the toolbox's planners
  state in a provider of the framework's, as the report programs state their
  readings from 2.14. A pool's identity hashes the descriptor's and the pool
  answers' raw bytes (`identity` in `ledare/signoff/measure/layout_pool.rs`), so
  each block's planned answers keep their encoding, their estimates' order, and
  the block's overrides and declines.
- **Retargets what names the moved targets:** the crate's three Rust tests
  (`layout_pools_rust_test`, `layout_pools_physics_test`,
  `pool_readings_memory_test`), which move with it;
  `//ledare/signoff:reports_read_no_rust_benches_test` and its `_found_test`,
  which name the crate (`_RUST_BENCHES`); the fixture readings rule's `_runner`
  (`ledare/signoff/fixture_pools.bzl`); `electromigration_report_test` and
  `pool_programs_crates_test` in `electromigration/BUILD.bazel`; the agreement
  test's expected programs (`ledare/tests/pdk_packages_test`); and the block
  macro's import tests, which name the three programs by `Label`. Each program
  gets import tests of its own in the toolbox, as every block runs the same one,
  and a block's keep its own programs.
- **Narrows the readings** to the listed tools. gf180mcuD's readings action
  writes 7 files, without the unimplemented `high_voltage_wells` and
  `preferred_resistor_currents`. `pool_readings_outputs_test` and docs/pdks.md
  say so.
- **Adds the dependency test**, and marks `//ledare/layout:verified` and
  `:extraction_check` `testonly`.
- **Reruns** every layout pool's round, `LedarePlan` 1,425, as the planning
  tool's first argument is the planner's path, and every readings action,
  `LedarePoolReadings` 290. The blocks' planned answers, `LedareAnswers` 272,
  rerun only where an input of their action changes: its command line, its
  files, or the answers tool, which every `LedareAnswers` action runs (615), so
  an edit of `answers.py` reruns them all.
- **Keeps the bytes** of every round's plan and request tree, so no
  `LedareMerge` or `LedareSimulate` runs; of every planned answers file; and of
  every readings file that stays, so no `Ledare*Report` runs.

**2.14 to 2.17, each family's program and its configuration.**

| PR | Reports that rerun | Configuration that moves |
| -- | -- | -- |
| 2.14 | `LedareVoltagesReport` 281, `LedareDiodeBiasReport` 278, `LedareHighVoltageWellsReport` 126 | `voltages` (the descriptor's), `diode_bias`, `high_voltage_wells`; the `voltages` answers set |
| 2.15 | `LedareResistorCurrentsReport` 278, `LedarePreferredResistorCurrentsReport` 129, `LedarePolyCurrentsReport` 269, `LedareNarrowPolyReport` 269 | `resistor_currents`, `preferred_resistor_currents`, `poly_currents`, `narrow_poly`, `poly_resistance`; the poly checks' answers sets |
| 2.16 | `LedareHotCarriersReport` 278, `LedareElectromigrationReport` 270 | `hot_carriers`, `electromigration` (the descriptor's); their answers sets, the electromigration check's filled for each block |
| 2.17 | `LedareSignoff` 274, `LedareCircuitSignoff` 10 | The fourteen hazards, `tap_distance` and `matched_cuts` among them the descriptor's, with what the report carries of the catalogue (below); the `signoff` answers set |

- **The program moves** with what the map gives it, and its import tests leave
  the block macro's `_POOL_CHECKS` for the toolbox, as 2.13's do.
- **Its configuration.** Each tool's figures are a textproto of the PDK's,
  `pdks/<pdk>/<pdk>_<tool>.txtpb`, of the hazard's typed message, or of the
  sign-off tool's message of its fourteen. The filler fills it with the PDK
  package's estimates into the tool's `config`, in place of the family's
  `ANSWERS` set, and the program reads it in place of `SignoffAnswers` or
  `DescriptorAnswers`. The electromigration check's is filled for each block,
  with the planned estimates that the block takes, as its answers are today, so
  its run keeps compiling one of each block's. The typed messages stay the
  framework's, as the table reads each run's configuration from 2.18. The filler
  is today's `answers.py`, edited; one rewritten would be Rust.
- **The descriptor and the catalogue keep their bytes.** The descriptor's
  `voltages`, `electromigration`, `tap_distance` and `matched_cuts` are copied
  into their tools' files, not moved, as a pool's identity hashes the raw
  descriptor: removing them would change every pool's identity, plans and
  readings. The catalogue's fields stay too, for its readers until 2.18 (below).
  A test of each PDK holds each tool's file to the fields that it copies, as
  step 3's `descriptor_agreement_test` holds a layout tool's. Moving the fields
  out would have the table read each run's configuration family by family,
  2.18's change over four PRs, with every table rerun in each.
- **What reads the catalogue.** The four checks of `reads_signoff`, the resistor
  currents, their guideline, the high-voltage wells and the diode bias, are
  given the PDK's compiled catalogue (`--signoff=…/<pdk>_signoff.binpb`), not
  the sign-off report. 2.14 and 2.15 give them their tools' configurations in
  its place, which their moves rerun; until then the catalogue's unchanged bytes
  keep them cache hits.
- **The sign-off report's bytes (2.17).** Both of the sign-off program's modes
  seed the report's `unchecked` with every hazard that the whole catalogue
  answers as unchecked, in its order, those outside the fourteen among them, as
  gf180mcuD's `high_voltage_wells` and `aging` (`begun` in
  `ledare/signoff/program/program.rs`). They judge the matched cuts by
  `package_guidelines.matched_cuts`, and record the estimates that the fills
  used in the catalogue's order (`record_estimated`). So the sign-off tool's
  configuration carries the fourteen hazards' answers; the catalogue's unchecked
  entries in their order, as a projection that 2.18 replaces or drops with the
  report's field; the package's matched-cut guidelines; and the fills' records
  in their order. The gate compares the layout and the circuit reports byte for
  byte, so their readers, the table, the sign-off test, the views and the
  sweeps' entries, don't rerun.
- **The program states its readings.** The toolbox's target of a report program
  states its readings in a provider that `ledare/pdk_checks.bzl` defines, which
  `ledare_check_tool` checks in place of the program's entry in
  `_LEDARE_POOL_PROGRAMS`. The map empties family by family, and goes in 2.16.
  Each readings file states its kind too, which its family's program checks:
  how, and so what that reruns, is
  [What is left to decide](#what-is-left-to-decide), 2.
- **The reports keep their names**
  ([What is left to decide](#what-is-left-to-decide), 1).
- **Reruns** the family's reports above, the few actions of each PDK that
  compile and fill the tools' configurations, and the readings as choice 2 has
  them. 2.17 reruns no readings, as its program reads none.
- **Keeps the bytes** of the family's reports, so no table, view, sign-off test
  or sweep's reader reruns; of the other families' readings; and of the
  descriptor and the catalogue.

The four merge one at a time, as they share the PDKs' BUILD files and
`tools.bzl`, in any order after 2.13.

**What 2.18 gives a home first.** When 2.17 is done, these still read the
catalogue, an `ANSWERS` set or the descriptor's sign-off fields, and 2.18 gives
each its input before it deletes them:

- **The matching report** reads the `matching` set, and opens the catalogue for
  `poly_resistance` (`poly_ohms` in
  `ledare/signoff/matching/matching_report.rs`). The invariant needs a
  configuration of the framework's, on `ledare_pdk`, with its figures and
  `poly_resistance`; the poly tools' copy is the toolbox's.
- **The table's `table` set**, which each run's configuration and the
  invariant's replace.
- **The sign-off test**, which carries the catalogue in its runfiles through the
  PDK's manifest (`ledare/signoff_test.bzl`).
- **The sign-off tool's projection of the unchecked entries.**
- **The descriptor's four sign-off fields**, whose removal changes every pool's
  identity, and so reruns every layout pool's planning, readings and reports: a
  change of its own, which simulates nothing where the requests keep their
  bytes.

2.18 gave them their homes: the matching report and test read the matching
configuration on `ledare_pdk.matching` (`ledare_matching_config`, filled by the
Rust `fill_matching`, held to `check_estimates.filled` by a parity test); the
DRC tool's antenna rules and the package's guidelines are its judge
configuration (`drc_tool(judge = ...)`, `DrcJudgeConfig`), which the DRC run
doesn't read; the table reads each run's configuration and the matching
configuration; the sign-off test reads each run's configuration (`--config`, the
DRC run's `--decks`); the sign-off tool's unchecked projection stays, held by
its agreement test to the PDK's list and the tools' own answers; `left_out` is
each list entry's words and `spec_held_guidelines` the list's entries held by
the block's spec; and the hazard-breaking fixture is a macro that each PDK's
package calls for the checks that its list names (`hazard_conformance_test`).
`PdkManifest.signoff` is no longer written, its field kept in the schema, as
dropping it would rebuild every program that links the manifest and rerun their
actions. `Signoff` stays the format of an estimate's figures until step 6
renames it.

### #125 and the order

#125, the mesh stream's quadtree mesh, edits `electromigration`'s `mesh/`,
`network.rs`, `footprint.rs`, `measuring.rs`, `exact.rs` and `poly.rs` with
their tests; `electromigration/BUILD.bazel`, in `network_rust`'s sources;
`matching/wiring.rs`; the poly checks' tests; and the electromigration and
conformance pool reports' goldens. It reruns the electromigration, poly and
matching reports.

- **2.13 proceeds independently of #125, on a separate train.** It moves nothing
  that #125 edits. In `electromigration/BUILD.bazel` it deletes `plan_rust`'s
  target and retargets `electromigration_report_test`'s and
  `pool_programs_crates_test`'s programs, all some 500 lines or more from #125's
  hunk; a three-way merge of the three edits with #125's file has no conflict.
  None of its reruns, the planning and the readings, is #125's. Whichever merges
  second rebases over the other's hunks. The two can't share a train, as each's
  gate would show the other's reruns.
- **2.14 and 2.17** touch no file of #125's.
- **2.15** moves `electromigration/poly.rs` and the poly checks' tests, which
  #125 edits, and **2.16** reruns the electromigration reports whose goldens
  #125 changes. Both wait for #125.

The order: 2.13, 2.14 and 2.17 when each is ready, on trains without #125; then
2.15 and 2.16, after #125 merges.

### What is left to decide

1. **The reports' names.** Step 2's plan let 2.14 to 2.17 rename each family's
   report to `<target>/<key>.binpb`, as the report reruns anyway. But its
   readers, the tables, the views, the sign-off tests and the sweeps' readers,
   have its path in their actions' keys, and would rerun with each move.
   Recommended: today's names, until 2.18, which reruns the tables anyway, or
   for good.
2. **How a readings file states its kind, the user's to decide.** Either closes
   the hole that a wrapper of a program hides, and neither simulates anything,
   as every plan's requests keep their bytes:
   - **A typed field of the formats,** the review's recommendation: `kind` in
     `PoolReadings` and `HotCarriersReadings`, their other fields keeping their
     encoding. The readings' program fills it, and a family's program refuses a
     file whose kind is missing or another's. The formats' code is linked by
     every program that plans a sign-off pool or reads readings, and by the
     judge and the sweep table, so the PR that adds it reruns once: the sign-off
     pools' `LedarePlan`s (2,512 at 2.16's gate, of the symmetry,
     electromigration and channel pools), not the spec and post-layout pools',
     whose planner links no readings format (their 1,231 plans at the gate's
     first run stayed cached), `LedarePoolReadings` 290,
     `LedareSymmetryReadings` 271, `LedareSymmetryReport` 261,
     `LedareMatchingReport` 261, `LedareResolvedReadings` 119,
     `LedareSweepTable` 18, every pool report (2,178), the 279 sign-off tests
     and the 5 answers tests. The reports keep their bytes, so no table reruns.
     Landed with 2.16, the last pool family's move, it fills every kind and
     every moved program refuses there: 2.14's and 2.15's reports (1,630) rerun
     twice, and the electromigration and hot carrier reports, the heaviest,
     once. Landed with 2.13, every pool report reruns twice.
   - **A field that neither format declares,** which a message of the toolbox's
     decodes, written for a family's kinds in the PR that moves it. The readings
     rerun in three more PRs (870 actions of 12 MB at most), and nothing else.
     But the framework's format then carries a number that it doesn't own: a
     reader that decodes and encodes it again keeps or drops it as its library
     does, and a later field could take the number unless the format reserves
     it, which changes the format's code as the first option does.
   - Recommended, after the review: the typed field, landed with 2.16. Its one
     rerun simulates nothing and is made once on purpose, which decision 6
     allows, and the format stays one that its owner declares whole.
   - Decided: the typed field, the user's choice of the review's recommendation,
     landed with 2.16 (signoff.md, "Each check's readings file states its kind,
     ..."). The resolved readings leave it out, so that their outputs and their
     readers keep their bytes. Every pool family's program refuses a file of no
     kind or another's, the poly checks' among them, moved by 2.15b.
3. **The shared crates.** Recommended: the two electromigration crates and the
   eleven hazards' crates that `cells` links stay the framework's through step
   2, with the electromigration check's logic and those hazards' checks in
   `ledare/signoff`. Splitting them reruns the matching reports, and the
   electromigration crates' split meets the mesh stream.

## Step 6 in detail

Step 5's design of step 6, on arrow_waveforms.md's results as they landed (#74
and #79), from the code at main `93c8a1c2b`, revised after the reviews of
`ec64bde75`, `81a00f0be`, `0f72e063b` and `768d47995` and for the user's
decisions 24 to 26. Nothing was built or prototyped, and each count is `rg`'s
over the tracked files at that commit. A format is sketched as protobuf
messages, numbered for the sketch, which step 6 writes into `.proto` files; a
field that keeps today's says where it was. Of what shares a session, this
designs the interface alone: the ngspice simulator's compile program groups a
stage's simulations as the merge tool groups its requests today, by the same
keys and in the same order ([The user's decisions](#the-users-decisions), 18),
so that step 6 can hold each stage's sessions' members, its decks and its
decoded results to what they were. Where an implementation must keep a behaviour
of today's, the section states it and the gate's case that holds it, and leaves
the mechanism to step 6 ([The user's decisions](#the-users-decisions), 10). Step
6 is as small as holds its gate: what can come later without breaking a format
is [left for later](#left-for-later).

### A stage's actions

| Pool | Today (`ledare/spec/simulation.bzl`) | At step 6 |
| -- | -- | -- |
| A spec check's | `LedareMeasurementCalls`, each type's program's plans; `LedareMeasurementCompile`, the deck compiler, of each type's plans (`_compiled`); `LedarePlan`, the runner's `gather`, the stage's plan and requests; `LedareMerge` (`_merged_stage`); `LedareSimulate`, a session each | `LedareMeasurementCalls`; `LedarePlan`, the runner's `gather`, the stage's plan and simulations; `LedareCompile`; `LedareSimulate` |
| A sign-off check's, and the symmetry calibration's | `LedarePlan`, the planner, which compiles in its own process (`Compiler` in `ledare/signoff/measure/prepared.rs`); `LedareMerge`; `LedareSimulate` | `LedarePlan`, the planner, its plan and simulations; `LedareCompile`; `LedareSimulate` |

`LedareCompile` runs the PDK's compile program, one action a stage, as
`LedareMerge` is one today, in the round's rule, which takes the program and its
files from its PDK's `PdkInfo` as it takes the solve program from step 4 on. It
takes the place of the deck compilation of a spec's types, of a sign-off
planner's own, and of the merge.

- **A round whose previous plan is complete,** which the planning tool copies
  (`ledare/spec/merge/copy.rs`), writes an empty file of simulations where it
  writes an empty directory of requests today. Its compile action writes an
  empty index, no request, and the state that it was given.
- **The last round,** which reads the pool's last results and plans nothing,
  runs no compile action, as Bazel declares no solver for it today (`_planned`
  in `ledare/spec/simulation.bzl`). Its planning refuses an invocation that
  isn't complete, and so one that plans a simulation, as `gather`
  (`ledare/spec/runner/rounds.rs`) and the sign-off planners' `last_stage`
  (`ledare/signoff/measure/prepared.rs`) refuse it today.

### The compile program's batch interface

```text
<compile program> <the simulator's own arguments, from PdkInfo>
    --simulations=<pool>/simulations_<n>.binpb
    --stage=<n>
    [--state=<pool>/compile_state_<n - 1>.binpb]
    --compiled=<pool>/compiled_<n>.binpb
    --next-state=<pool>/compile_state_<n>.binpb
    --requests=<set>=<pool>/<set>_requests_<n>    (each set, in the simulator's order)
    --plots=<pool>/plots_<n>
```

- **What it reads.**

  - The stage's simulations in Ledare's format
    ([The simulations' format](#the-simulations-format)), and the stage's
    number, which its index records.
  - Of each stage after the first, the state that the stage before's compile
    action wrote, `--state`: its own record, which Ledare reads nothing of
    ([The index](#the-index)).
  - Its configuration: the arguments and the files that `PdkInfo.simulator`
    names for it, each a `File` input of `LedareCompile`, so that a remote
    worker has each file that it reads; no other path, runfile or file found by
    a name. Of the ngspice simulator: the PDK's compiled descriptor; the facts
    about the PDK's cells and cards that it shares with the netgen LVS
    ([What stays in the descriptor](#what-stays-in-the-descriptor)), the PDK's
    vocabulary of cells and parameters among them; the rest of today's
    `Simulation` and the cell devices; its estimates' coefficients; and the
    simulator's facts
    ([What planning reads of the simulator](#what-planning-reads-of-the-simulator)),
    so that planning and compiling read one figure of a session's samples.

  So an edit of any of these, the simulations, the state or its program reruns
  the compile actions, and a simulation only where a request's bytes change.

- **What it writes.**

  - The stage's index, `--compiled` ([The index](#the-index)).
  - Its state, `--next-state`, which the pool's next compile action reads, and
    no reader and no solver action.
  - Each session's request, in the directory of the set of models that it
    simulates with, as `<session>.binpb`: the simulator's own protobuf, which
    Ledare doesn't decode, named by the SHA-256 of its bytes in lower-case hex,
    as the merge names one today (`digest` in `ledare/spec/merge/lib.rs`). The
    name names files and orders nothing (below).
  - Of each session that writes plots, an empty marker of each plot's Arrow
    file, `<plots>/<session>/<file>.arrow`, by which the solver's template
    declares its outputs, where today's marker names `<name>.raw` (`_solve`).
  - Each directory that it is given, though it holds nothing.

- **What fails it, and how it exits.** Its exit status says whose a failure is,
  as the kernel's does (`ledare/sim/solver/main.rs`), so that a caller outside
  Bazel keeps its classes of failure
  ([In-process callers](#in-process-callers)):

  - **1, a simulation that doesn't compile,** as one that drives a source that
    its fixture lacks: the data's. It prints the error of every such simulation,
    naming its invocation and position and then the compiler's words, today's.
  - **2, a command line or a file that isn't what the interface says,** or a set
    that the simulator doesn't have: its caller's.
  - **4, a file that it can't read or write:** the machine's. The kernel's 3, a
    deadline passed, has no use here.

  Bazel keeps no output of a failed action, so no solver, later round, planner
  or reader meets a stage of which a simulation failed. A spec check's round
  fails with every failing call's error, where `gather` collects each call's
  `Response.error` today (`compile_one_response` in
  `ledare/spec/measurements/framework/compile_protocol.rs`); a sign-off pool's,
  with the compile program's words, where its planner fails with the compiler's
  today (`plan_stage` in `ledare/signoff/measure/prepared.rs`).

- **Its failure's scope is its round's.** `LedareCompile` is one action a pool's
  round, as `LedareMerge` is, so a simulation that doesn't compile fails that
  round, the pool's later rounds and what reads the pool, and no other pool or
  report, as a merge's failure fails today ([Sweeps](#sweeps), "Each failure's
  scope"). One action of several pools or rounds would fail them all. Step 6's
  sweep fixture holds it ([Step 6's gate](#step-6s-gate)).

- **Who holds each batch.** The compile action holds every simulation of a stage
  but the last's, all or none; the last round's planning holds that it plans
  nothing. A reader refuses a simulation that a plan names and its stage's index
  lacks as the data's error, as it refuses a missing result today.

- **Bytes and CPUs.** What it writes is a function of its inputs' bytes,
  whatever the directories' paths, and it uses one CPU
  ([decisions.md](../../internal/decisions.md#specs-and-simulation), "Every
  Bazel action and test uses one CPU unless it declares more.").

- **What it decides:** which simulations are one member, which members share a
  session and in what order, which set each simulates with, and whether a member
  that an earlier stage simulated is simulated again. The ngspice simulator's
  compile program decides each as today's code does, in today's order:

  - **A member** is a request as the deck compiler lowers a simulation to it
    today, `SessionRequest`'s deck, `.spiceinit` and outputs, which the program
    keeps and writes nowhere, with the set that it simulates with. It is keyed
    by both, the request's SHA-256 and the set, as the merge keys a request by
    its digest and its models today (`digest`, and `named` in `merge`).
    Simulations of one key are one member: those of several invocations or
    fixtures that lower alike, and the Monte Carlo samples of one chunk of
    seeds. Its tables of names are functions of its deck
    ([Ledare's names](#ledares-names)), so its simulations share them, and no
    member is split or refused for what its simulations name differently. What
    else a simulation's lowering finds, the estimates that its results rest on
    and the identities of the names that its readers bind, stays the
    simulation's ([The index](#the-index), `Located`), as two simulations of one
    request may rest on different estimates and spell one node differently.
  - **A session** groups the members of a set that the stage doesn't find at an
    earlier one, as `sessions` groups them today, by `key` of the regions of
    their decks that the deck compiler marks (`PreparedSession.shared` and
    `seams` today): its members in the order of their keys, and the stage's
    sessions in the order of their first members' keys. Its deck is
    `combined_request`'s, the member of rank k in that order writing its own
    outputs as `m<k>_<name>`, and the outputs that the shared lines write once,
    unprefixed. Its members' circuits differ only in their sources' values, so
    their tables are one, the session's.
  - **The session's request** is built last, from that deck, with the tables of
    names and the read-back's expectations
    ([The request's table, and the renaming](#the-requests-table-and-the-renaming)),
    and its SHA-256 names the session and nothing more. Ordering members by
    those digests, or by the simulations' order, would change decks and prefixes
    where the marked regions are the same, so a member's rank stays its key's.
  - **The set** follows from the condition's mismatch
    (`SimulatorConfig.mismatch_models` in `ledare/sim/compile/adapt.rs`).
  - **A member that an earlier stage simulated** with the same set, which the
    state holds, is located in that stage's session and not simulated again, as
    `Preparation.seen_requests`, `seen_mismatch_requests` and `combined` have it
    today.

  A simulator of another kind may give each simulation a member and a session of
  its own, and simulate a member again: a solver action of a request that an
  earlier stage simulated with the same models is a cache hit, keyed by content,
  so that costs a stage's directory a session and no simulation.

`LedareCompile` declares no `supports-path-mapping`: its paths name its pool and
its stage, and no other pool asks for its outputs.

### The simulations' format

The stage's simulations are what the deck compiler reads today,
`compile.proto`'s `Fixture`, `Condition` and `Simulation`, which stay Ledare's,
in `ledare/sim`, in one file a stage:

```proto
// A pool's stage's simulations, which its round's planning writes and the
// PDK's compile program reads (`--simulations`).
message StageSimulations {
  // The fixtures that they simulate, each once, by position.
  repeated Fixture fixtures = 1;
  repeated StageSimulation simulations = 2;
  // The block's choices of its simulator's estimates of a mismatch, by
  // their names, in their names' order.
  repeated TakenEstimate estimates = 3;
}

message StageSimulation {
  // Its invocation's id, and its position among that invocation's
  // simulations of the stage, which the compile program's words name.
  string invocation = 1;
  uint32 position = 2;
  // Its fixture's position in `fixtures`.
  uint32 fixture = 3;
  Condition condition = 4;
  Simulation simulation = 5;
  // The choices of `estimates` that its Monte Carlo sample deals, by their
  // positions there; none where it deals none.
  repeated uint32 estimates = 6;
}

// A block's choice of one of its simulator's estimates.
message TakenEstimate {
  string name = 1;
  // Its exceptions file declines it (`estimate_decline`).
  bool declined = 2;
  // Its own figure, in the estimate's unit (`estimate_override`); unset
  // where it takes the estimate's.
  ledare.Quantity figure = 3 [(ledare.dimension) = "any"];
}
```

What step 6 changes of `compile.proto`'s messages
(`ledare/sim/compile/compile.proto`):

- **`Simulation.device_currents` goes,** an ngspice option, for what the hot
  carrier check asks by name, which the channels' planner
  (`ledare/signoff/measure/channels_plan.rs`) asks of each metered device:

  ```proto
  // A quantity of a device that a simulation keeps at each point of its
  // analyses: `channel_current`, a MOSFET's static drain current.
  message Kept {
    // The device, by its instances from the testbench and then its own
    // name, as the fixture spells them: `METERED3`, a device of the
    // metered testbench's own.
    repeated string device = 1;
    string quantity = 2;
  }
  ```

  `Simulation` takes `repeated Kept kept = 6` in its place, and reserves 5. The
  ngspice compile program resolves each against the simulation's own fixture, as
  the probe walk resolves a probe's instances, by exact names, refuses one that
  isn't a MOSFET (exit 1), and gives each simulation the vectors that each
  became (`Bindings.kept`, [The index](#the-index)). It writes
  `.options savecurrents_bsim4` for a simulation that keeps any, as
  `DEVICE_CURRENTS_OPTION` is written today (`ledare/sim/compile/deck.rs`), and
  shares no session of it, so that its deck is today's. That option makes
  ngspice save more than was asked: eleven currents of every MOSFET of the deck,
  and additional currents for the other device kinds that `inp_savecurrents`
  handles (ngspice's `src/frontend/inp.c`), which the table names
  ([Ledare's names](#ledares-names)).

- **`Condition.estimated` goes, and each simulation names the choices that apply
  to it.** `Estimate`'s cell, parameter, parallel and coefficient in the
  netlist's unit of length are the translator's
  ([The simulator](#the-simulator), "What planning reads of a simulator"): the
  block's choices are the file's `estimates`, in physical units, where the block
  under test and the symmetry calibration convert them today by
  `Simulation.length_unit_m` (`dealt` in `ledare/pdk/estimates.py` and
  `estimates.rs`). Which choices a simulation deals stays the planner's,
  simulation by simulation: the spec runner gives each simulation every choice
  of its block, as each condition carries `BlockUnderTest.estimated` today, and
  the symmetry calibration gives a passive unit's samples every choice and a
  MOSFET unit's none, in one stage (`samples_of` in
  `ledare/signoff/measure/symmetry_plan.rs`). A simulation without a Monte Carlo
  sample deals none, as `simulator_config` drops a nominal condition's
  `estimated` today. A block's choice of the stress estimate stays the scale
  that an extracted block carries (`Annotated.stress_scale`).

- `Condition.session_seeds` stays: the symmetry calibration's chunks of a
  session, of at least 32 seeds where the simulator batches samples
  ([What planning reads of the simulator](#what-planning-reads-of-the-simulator)).

- The PDK's descriptor leaves the spec's compile inputs (`CompileInputs.pdk` in
  `ledare/spec/measurements/protocol.proto`), as the compile program has it
  among its files. `PlannedSimulation`, the deck compiler's response of a
  simulation today, keeps its `probes`, takes the simulation in Ledare's format,
  a `StageSimulations` of it alone, with its fixture and its choices of
  estimates, and reserves `request`, `session` and `stressed`, which held
  ngspice's request and today's plan's entries. Only the in-process callers fill
  `Planned.simulations` ([In-process callers](#in-process-callers)): the
  runner's `gather` reads the types' `plans` itself.

The runner's `gather` writes the file from each type's plans and its first
round's compile inputs, where it reads the deck compiler's responses today; a
sign-off planner's `plan_stage` writes it where it compiles. A stage's
simulations are in its invocations' order, and each invocation's in its own.

### The index

What the compile program made of a pool's stage, in Ledare's format, which the
pool's later rounds and its readers read:

```proto
// What a pool's compile program made of one stage (`--compiled`).
message Compiled {
  uint32 stage = 1;
  // The members that the stage's simulations are, each once, in the order
  // of their first simulations.
  repeated Member members = 2;
  // Each of the stage's simulations, in its simulations' file's order.
  repeated Located simulations = 3;
  // Each distinct `Bindings` of its simulations once, in the order of
  // their first simulations.
  repeated Bindings bindings = 4;
}

// What the simulator simulates as one, which several simulations may be.
message Member {
  // The compile program's key of it, which with its set names it across
  // the pool's stages: of the ngspice simulator, the SHA-256 of its request
  // as the deck compiler writes one today. Ledare compares keys and reads
  // nothing of them.
  string key = 1;
  string set = 2;
  // The stage whose results directory holds its session, this stage or an
  // earlier one, and the session's name.
  uint32 stage = 3;
  string session = 4;
  // Every seed that its session simulates of it, in increasing order: 0
  // alone where it deals none, and of a Monte Carlo sample its chunk's
  // seeds, those that no simulation names among them.
  repeated uint32 seeds = 5;
  // What the compile program wrote of its netlist that its read-backs are
  // held to (`StressedSession` today); unset where its netlist holds none
  // of it.
  Record netlisted = 6;
  // The records of its read-backs in its session's result: first what the
  // read-back holds of its whole netlist, before any seed, and then each
  // seed's, in `seeds`' order; none where its deck reads nothing back.
  Covered whole = 7;
  repeated Covered records = 8;
}

message Covered {
  // Its name in the session's result (`Record.name`), and of a seed's
  // record the seed whose read-backs it holds.
  string record = 1;
  uint32 seed = 2;
  // Whether the session's other members rest on it too: written in the
  // lines that they share, not in this member's own, or of the whole
  // netlist, which they share.
  bool shared = 3;
}

message Located {
  // Its member, by its position in `members`.
  uint32 member = 1;
  // Its Monte Carlo sample, from 1, one of its member's seeds; 0 of none.
  uint32 seed = 2;
  // Its results' names in its member's session's directory and result.
  Outputs outputs = 3;
  // The simulator's estimates that its results rest on, by name, and the
  // cells whose mismatch the models add from the PDK's documented matching,
  // as its own lowering found them (`PreparedSession.estimates` and `added`
  // today): a declined estimate writes nothing into the deck, so two
  // simulations of one member may differ in them.
  repeated string estimates = 4;
  repeated string added = 5;
  // Its bindings, by their position in `bindings`.
  uint32 bindings = 6;
}

// The identity that a simulation's deck gives each name that its readers
// bind (Ledare's names), as the compile program lowered it.
message Bindings {
  // Each of its simulation's `probes`, in order, `name` the probe as its
  // type spelled it; and its testbench's own nets and voltage sources.
  repeated Bound probes = 1;
  repeated Bound nets = 2;
  repeated Bound sources = 3;
  // Of each of its simulation's `kept`, in order, the vectors that hold
  // it: one of each MOSFET that its cell builds.
  repeated Vectors kept = 4;
  // The cards by which the views join its block under test to the
  // schematic: before layout the schematic's device and instance cards;
  // after it the cards that the block's places and units name.
  repeated Bound parts = 5;
  // The schematic's nets that its capture shows, each bound to its lowered
  // path, before layout and after, unprobed nets inside instances among
  // them: after layout the net `mid` of `X1` to the extracted node
  // `XX1.mid`, and no net to a wire's node such as `XX1.mid.n0`.
  repeated Bound part_nets = 6;
}

message Bound {
  // Its instances from the testbench and then its own name, as the
  // fixture spells them, and its identity's path.
  repeated string name = 1;
  repeated string path = 2;
}

message Vectors {
  repeated ledare.sim.Vector vectors = 1;
}

message Outputs {
  // Each analysis's plot's file, in the order of the simulation's
  // analyses, and of each, by position, its noise totals' plot's file, ""
  // of one that is no noise analysis.
  repeated string analyses = 1;
  repeated string noise_totals = 2;
  // The operating point captured after them: its plot's file and its
  // listing's name in the session's result. Empty where the simulator
  // captures none.
  string capture = 3;
  string devices = 4;
}
```

**A stage's own entries.** Each stage's index holds its own simulations and the
members that they are, among them a member that an earlier stage simulated,
located there, and nothing else of an earlier stage's. A reader is given every
stage's index, in order, as it is given every stage's results. So an index grows
with its stage's simulations, not with the pool's; simulations that bind alike,
as one fixture's under one type's probes, share one `Bindings`, so that a
block's parts are in it once a distinct binding, not once a simulation. A later
index changes with an early stage only where one of its members is located in an
earlier session that the change regroups or renames, as its `stage` and
`session` point there. A member that two stages use is in both indexes, under
one key, which a reader that counts members counts once
([The read-back's record](#the-read-backs-record)).

**The compile program's state** is what carries on from stage to stage, opaque
to Ledare: of the ngspice simulator, each member that it has located so far, by
its set and key, with its stage, its session, its rank there and the outputs
that the session's members share, as the plan's `seen_requests`,
`seen_mismatch_requests` and `combined` carry them today. It is the next compile
action's input alone.

- **Its bound.** Each stage's state copies the stage before's and adds the
  stage's new members, so of a pool of `S` stages that each add `M` members the
  states hold `M·S(S+1)/2` entries in all: quadratic in the stages, as the
  plans' `seen_*` and `combined` are today. That is accepted of the state alone,
  which one action a stage reads; the index, which every reader reads, stays
  linear in its stage's simulations.
- **What a change to it reruns.** A changed member of an early stage changes
  every later state, and so reruns every later compile action, as a changed plan
  reruns every later merge today, and no solver action whose request and
  declared outputs keep their bytes.

**Neither is a solver's input.** A solver action reads its request and its set's
models, and the template the solver target's link to the round's requests and
the markers ([The solver's contract](#the-solvers-contract)). So a later solve
is a cache hit wherever those, the solve program and its mapped arguments keep
their bytes, whatever an index or a state holds. That is sound because the state
only locates results that an earlier stage made, and enters no request and no
marker: a stage that simulates the same members anew writes the same requests
and markers. The gate's early-stage edit holds that a later stage's unchanged
requests are cache hits ([Step 6's gate](#step-6s-gate)).

**How a member's results are found in a session's.** By the names that its
simulation's `Outputs` and its member's `whole` and `records` give, which the
compile program chose: Ledare joins no prefix and builds no name of a seed and
an analysis. The ngspice compile program keeps today's names of its plots'
files, `<seed>_<k>.arrow`, `<seed>_op.arrow` and `<seed>_<k>_noise.arrow`, and
names a listing `<seed>_devices`, where its text output is `<seed>_devices.show`
today, a seed's read-backs' record `read_back_<seed>`, where its text outputs
are `stress_<seed>.show` and the negated circuit's beside it today, and the
whole netlist's record `read_back`; a member's own of a session of several are
prefixed `m<k>_` by its rank. So `SessionFiles::member` and its prefixes
(`ledare/spec/runner/results.rs`) go, with `Preparation.combined`, and a reader
opens the file that the index names.

**How a later round finds an earlier round's sessions.** A plan names an
invocation's simulations by the stage that planned them and their positions
there (below), so that a planner or a reader finds each in that stage's index,
its member there, and the member's session in the results directory of the
member's set and stage, `Member.stage`, where `Results::session` searches a
set's stages in order today.

What changes of the plan, `ledare/spec/preparation.proto`:

- `PreparedInvocation.sessions` (`PreparedSession`) and `stressed`
  (`StressedSession`, `StressedModule`) go. It gains `history`, each stage that
  it simulated, earliest first, with its simulations' positions in that stage's
  file, in order:

  ```proto
  message Simulated {
    uint32 stage = 1;
    repeated uint32 simulations = 2;
  }
  ```

  Its last entry is the stage whose results its measurement reads, which an
  advance appends where it replaces `sessions` today. The entries hold every
  stage's simulations in order, a superset of `stressed`'s, so that the spec
  report finds the members in today's order
  ([The read-back's record](#the-read-backs-record)).

- `Preparation.seen_requests`, `seen_mismatch_requests` and `combined`, and
  `CombinedSession`, go to the compile program's state.

- `PreparedSession`'s fields go where step 6 gives them: the digest to
  `Member.key`, the key of the request that the deck compiler writes today;
  `mismatch_models` to `Member.set`; `seed` to `Located.seed`; `commands` and
  `plot_prefixes`, by which the runner's decoder checks a plot today
  (`analysis_outputs`, `name_analysis`), to the plot's role
  ([Ledare's names](#ledares-names)); `shared` and `seams` to the ngspice
  compile program alone; `estimates` and `added` to `Located`; `read_back`,
  `mosfets` and `fingers` to the request's read-back
  ([The read-back's record](#the-read-backs-record)). `StressedSession` goes to
  `Member.netlisted`.

The merge no longer writes the plan again, so a pool's later round reads its
round before's plan and that stage's index, `stage_<n>_plan.binpb` and
`compiled_<n>.binpb`, and its compile action the state. `SimulationsInfo` gives
a pool's readers its last plan, and every stage's index and simulations, in
order.

### The solve program's names, and the results' format

#### Ledare's names

A plot's vector is identified by what it is in the deck that its member
simulates: its plot's role, its quantity and its path. **Every identity is a
function of the deck as the compile program writes it,** case and all, and of
the compile program's configuration, and of nothing else that a simulation
gives, so that identical decks have identical identities whatever fixtures made
them. A column is a vector, or of a complex plot one of a vector's two parts.

- **The plot's role** is an analysis's, `op`, `dc`, `ac`, `tran` or `noise`, of
  its spectra; the operating point captured after the analyses, `capture`; or a
  noise analysis's totals, `noise_totals`. It is the plot's name in its file,
  where ngspice's is today.
- **The quantity** is what the vector measures, of the table below: a name of
  lower-case letters, digits and `_`.
- **The path** is a list of components, never one joined string: the instance
  cards from the deck's top level that hold the net, the source or the device,
  outermost first, each by the card rule below, and then its own name inside the
  innermost subcircuit. A quantity of a whole analysis, as `time`, has none.
  - **A net or a node** is its name as the deck writes it, whole: a schematic's
    net may hold `.`, `[` and `]` (`is_net_name` in `ledare/circuit/names.rs`),
    and a node inside an external SPICE body is the body's name of it, as Magic
    names the net `mid` of the block's instance `X1` the node `XX1.mid`, one
    component ([The user's decisions](#the-users-decisions), 26).
  - **A card,** an instance's or a device's, is its name without SPICE's element
    letter, if what remains is a name of Ledare's, `[A-Za-z_][A-Za-z0-9_]*`
    (`is_name`), and no other card of the same subcircuit, or of the top level,
    gives the same by its whole name or its name without its letter, case
    folded; otherwise it is its name whole. Ledare's lowering writes a circuit's
    card as a letter and the element's name (`spice_name` in
    `ledare/sim/compile/spice_writer.rs`), and a module's names are distinct, so
    a schematic's instance or device mostly keeps its name: `XDUT` is `DUT`,
    `XX1` is `X1`, `VVDD` is `VDD`, and a MOSFET `M1` is `M1` whether the PDK's
    cell makes its card `XM1` or `MM1`. Not always, as the PDK's lowering picks
    a neighbour's letter: an instance `DD1`, `XDD1`, is `XDD1` beside a diode
    `D1` that gf180mcuD writes `DD1`, and `DD1` beside sky130A's `XD1`. An
    external body's cards are read by the same rule: its card `DD1` is `D1`, as
    a schematic's diode `D1` is on gf180mcuD, and cards that their letters alone
    tell apart keep their names, an extraction's `X0`, `C0` and `R0`, and
    `Ckeep` beside `Rkeep` (`blocks/strongarm/characterize_test.py`). A card
    that the lowering adds, as a gradient's source (`shifted_with_names`), is
    one more card under the rule, whose fallback to whole names keeps identities
    distinct: `VX0_gradient` beside an extracted `RX0_gradient` leaves both
    whole, as today's allocator, which compares whole names, lets them be.
  - **A device that a PDK's cell builds** inside a card is that card where the
    cell builds one, and the card and then the cell's device's name where it
    builds several (`<pdk>_cell_devices.txtpb`).

So the simulations of one member, which today's grouping keeps as one
([The user's decisions](#the-users-decisions), 18), have one table, and none is
split off or refused: not for a probe's spelling, a schematic that annotates an
extracted block, the units by which a view joins its cards, which a deck that
deals no mismatch doesn't write (`units` in `emit_deck`,
`ledare/sim/compile/deck.rs`), or a child that one fixture gives as a schematic
and another as the same subcircuit in external SPICE.

**The compile program binds a simulation's own names.** The index's tables and
the session's result hold identities, and no alias and no join. As a card's
identity turns on its neighbours' letters, no reader makes one of a fixture's
name: the compile program gives each simulation the identity that its deck gives
each name that a reader binds (`Bindings`, [The index](#the-index)), and readers
take those.

- **A probe,** as its type spelled it, the compile program resolves by the probe
  walk (`probed`, `ledare/sim/compile/probed.rs`) to a node, as it resolves it
  to save it today, and binds the node's identity. In an extracted block,
  `DUT.X1.mid` and `DUT.XX1.mid` both resolve to the node `XX1.mid` inside
  `DUT`, so both bind `[DUT, XX1.mid]`, and the runner gives each probe's values
  under its own `inside` and `net`, as today. The runner's planning still walks
  each probe for its refusals, as of a probe of the testbench's own net, which
  is always saved, and needs no fact of the PDK's: it reads an external body's
  nodes from its cards' nets, which a card's form places, of SPICE text or of
  step 3's typed extraction. The check of each card's cell and parameters
  against the PDK's vocabulary (`vocabulary` in
  `ledare/circuit/external_spice.rs`) is the compile program's, so a body that
  it refuses fails its stage's compile action, where the runner's planning
  refuses it today.
- **The testbench's own nets and voltage sources,** which the runner and
  sign-off read, it binds by their names.
- **A kept device** it resolves against its simulation's fixture into
  `Bindings.kept` ([The simulations' format](#the-simulations-format)). The hot
  carrier check's reader takes the one vector of its metered device, and refuses
  one of several, as a cell of two MOSFETs gives, or of none, in the words of
  `channel_vector` (`ledare/signoff/measure/extract.rs`), which list labels
  where they list ngspice's names today.
- **A schematic's net or device,** which the views show, it binds by the names
  that the views' join (`Join` in `ledare/view/spec/op.rs`) reads of the block
  under test, its schematic's before layout and its annotations' cards after,
  and the views join each listed card's path to its schematic device by those
  (`Bindings.parts`). The schematic's nets that the capture shows it binds
  apart, to their lowered paths (`Bindings.part_nets`): after layout an unprobed
  net `mid` of `X1` to the extracted node `XX1.mid`, as the view maps it today,
  and no net to a wire's node.

So two vectors can't be taken for one:

- The testbench's own net `DUT.mid` has the path `[DUT.mid]`, and the net `mid`
  inside the instance `DUT` has `[DUT, mid]`, as ngspice tells `v(dut.mid)` from
  `v(xdut.mid)`.
- A fixture's net `onoise_total` is the quantity `voltage` of the path
  `[onoise_total]` in the analyses' and the capture's plots, and the total
  output noise is `output_noise_total` in the plot of the totals, though ngspice
  names both `v(onoise_total)`: the table of names is a role's
  ([The request's table, and the renaming](#the-requests-table-and-the-renaming)).

**A label of every identity.** A vector's label is its identity written out, by
one function of Ledare's, which the compile program uses too
([The user's decisions](#the-users-decisions), 24). A path is written in SPICE's
notation: its components joined by `.`, with a `\` before each `\`, `.`, `(`,
`)`, `[` or `]` inside a component. Each quantity takes one of four forms:

| Quantity | Label |
| -- | -- |
| Any, without a path | its name: `time`, `output_noise_total` |
| `voltage` | `v(<path>)` |
| `current` | `i(<path>)` |
| Any other, with a path | `<path>[<quantity>]` |

So the net `mid` inside `DUT` is `v(DUT.mid)`, the testbench's own net `DUT.mid`
is `v(DUT\.mid)`, the node `XX1.mid` inside `DUT` is `v(DUT.XX1\.mid)`, and a
MOSFET's static drain current is `METERED3[channel_current]`. A quantity's name
holds no character that a component escapes, a label without a path holds none
of them, and each other form ends in an unescaped character of its own, so two
identities never have one label. A quantity that a later step adds takes its
form by whether it has a path, and no form changes.

The label names a vector, not a column. In a plot's file:

- **A field's name** is its vector's label, and of a complex plot's two columns
  of a vector `real(<label>)` and `imag(<label>)`, as the writer names the parts
  today (`field_name` in `ledare/sim/waveforms/write.rs`).
- **A field's metadata** holds the label, `ledare.waveforms.name`, the kind, the
  unit, and of a complex plot the part, `real` or `imaginary`, as today. A
  reader finds a vector by its label and its part, as it finds them by ngspice's
  name today; it makes a label by the function above and compares it whole, and
  never parses one.
- **One vector that ngspice writes twice in a plot** is two columns of one
  label, kind and unit, and two fields of one name, as today's format keeps a
  name that a plot repeats: the kernel writes what ngspice writes, and no column
  moves. It is the only case of duplicate Arrow field names in one plot. Each
  reader takes the first or the last of a label as it takes the first or the
  last of a name today
  ([Results, as landed](arrow_waveforms.md#results-as-landed)): the runner's
  decoder and sign-off the last, the operating point's reader and the curves' x
  axis the first.

| Vector | Quantity | Path | Label | Kind | ngspice's, today |
| -- | -- | -- | -- | -- | -- |
| A transient's time | `time` | none | `time` | `time` | `time` |
| An AC or noise analysis's frequency | `frequency` | none | `frequency` | `frequency` | `frequency` |
| A DC sweep's source's value | `sweep` | none | `sweep` | its source's, `voltage` or `current` | its sweep's vector |
| A net's voltage | `voltage` | the net's: `[DUT, X1, mid]` | `v(DUT.X1.mid)` | `voltage` | `v(xdut.xx1.mid)` |
| A testbench's voltage source's current | `current` | the source's: `[VDD]` | `i(VDD)` | `current` | `i(vvdd)` |
| A MOSFET's static drain current | `channel_current` | the device's: `[METERED3]` | `METERED3[channel_current]` | `current` | `i(@m.xmetered3.<its cell's device>[id])` |
| Any other current that `savecurrents_bsim4` saves of a device | `saved_<ngspice's word>` | the device's: `[DUT, M1]` | `DUT.M1[saved_igidl]` | `current` | `i(@m.xdut.xm1.<its cell's device>[igidl])` |
| A noise analysis's spectra | `output_noise_spectrum`, `input_noise_spectrum` | none | the quantity's name | `voltage_density` | `onoise_spectrum`, `inoise_spectrum` |
| A noise analysis's totals | `output_noise_total`, `input_noise_total` | none | the quantity's name | `voltage` | `v(onoise_total)`, `v(inoise_total)` |
| A device's share of them | `noise_total`, and of a MOSFET's channel `thermal_noise_total` and `flicker_noise_total` | the device's: `[DUT, M1]` | `DUT.M1[noise_total]` | `voltage` | `v(onoise_total.<device>)` with `.id` and `.1overf`, `v(onoise_total_<device>)` |
| The capture of a solve that failed | `no_operating_point` | none | `no_operating_point` | `none` | `no_operating_point` |

A kind has one unit, of the registry's (`ledare/quantity`):

| Kind | Unit |
| -- | -- |
| `time` | `s` |
| `frequency` | `Hz` |
| `voltage` | `V` |
| `current` | `A` |
| `voltage_density` | `V/Hz^(1/2)` |
| `none` | `1` |

**Readers.** Each makes a label of a binding's identity alone, where it takes
ngspice's name today: the runner's `Lookup` (`ledare/spec/runner/lookup.rs`),
sign-off's `Analysis` and `Columns` (`ledare/signoff/measure/extract.rs`), and
the spec view and the operating point's reader (`ledare/view/spec/op.rs`,
`ledare/sim/op_point.rs`), which join the listing's cards by them where they
parse ngspice's names and their `x` prefixes today. The curves take their
columns by position. The views take a simulation's fixture, condition and
analyses from its stage's simulations, by the plan's `history`, and skip a
simulation whose condition deals mismatch, a sample with `Condition.mismatch`,
where they skip a session of `mismatch_models` today (`op.rs`, `curves.rs`):
which set that is, they don't ask, as a set's name is the simulator's.

#### The request's table, and the renaming

The ngspice simulator's request is a message of its own, in
`ledare/toolbox/ngspice`, from `session.proto`'s `SessionRequest` and `Output`,
which leave Ledare's format at step 6, with what its solve program reads to name
its outputs and to hold its read-backs:

```proto
// The ngspice simulator's request (ledare/toolbox/ngspice).
message SessionRequest {
  string deck = 1;
  repeated string spiceinit = 2;
  repeated Output outputs = 3;
  // The tables of names, one of each plot role that the deck writes.
  repeated Table tables = 4;
  // The devices that the capture's listings show, alike in each.
  repeated ListedDevice devices = 5;
  // What each read-back is held to; unset where the deck reads nothing
  // back.
  ReadBack read_back = 6;
}

message Output {
  // The file that the deck writes, as it writes it: `3_0.raw`,
  // `m1_3_devices.show`, `stress_3.show`.
  string name = 1;
  // What ngspice writes it as: a binary raw plot, the capture's listing,
  // or a read-back.
  Kind kind = 2;
  // Of a plot: the prefix of its name, which the solve program checks; its
  // role (Ledare's names), its file's plot name; and its role's table, by
  // its position in `tables`.
  string plot_prefix = 3;
  string role = 4;
  uint32 table = 5;
  // Of a read-back: its seed, and whether it reads the seed's circuit with
  // every dealt value negated.
  uint32 seed = 6;
  bool negated = 7;
  // What the solve program writes of it, as the index gives it: a plot's
  // file in the session's directory, `3_0.arrow`; a listing's name in the
  // session's result, `m1_3_devices`; or the name of the record of its
  // seed's read-backs, both of a seed's alike, `read_back_3`.
  string result = 8;
}

message Table {
  // Each vector that a plot of its role holds: ngspice's name of it, in
  // lower case as ngspice writes it, and Ledare's identity of it, with its
  // kind and its unit (`ledare.sim.Vector`).
  repeated Named vectors = 1;
}

message Named {
  string ngspice = 1;
  ledare.sim.Vector vector = 2;
}

message ListedDevice {
  // As ngspice names it in a listing, in lower case.
  string ngspice = 1;
  // Its card, its piece and its class (The session's result).
  repeated string card = 2;
  string piece = 3;
  string class = 4;
}

message ReadBack {
  // The scales of the stress estimate that the netlist carries, each
  // cell's BSIM4 coefficients, and the netlist's MOSFET instances and the
  // fingers that the estimate applies to, which each read-back is held to.
  repeated double scales = 1;
  repeated Coefficients cells = 2;
  uint32 mosfets = 3;
  uint32 fingers = 4;
  // The name of the record of what the whole netlist is held to, before
  // any seed's, as the index gives it (`Member.whole`): `read_back`.
  string whole = 5;
}
```

`ledare.sim.Vector` is Ledare's, beside the Arrow crates: a vector's quantity,
its path, a list of components, its kind and its unit. A table names vectors,
not columns: a complex plot's two parts of a vector are its two columns.

- **A table is a role's.** Each plot names its role's table, so that one name of
  ngspice's is one vector in the plots of one role, and may be another vector in
  another role's. A session of several members has one table of each role, which
  they share, as members differ only in their sources' values and in the nets
  inside instances that their captures keep; where the captures keep different
  ones, each member's capture names a capture table of its own, as one of every
  member's would name nets that a member's plot lacks (step 6.6's review).
- **A table is its deck's,** by the rules of [Ledare's names](#ledares-names),
  and names every vector that the deck makes ngspice save.
- **No name of ngspice's is two vectors.** The compile program refuses a table
  that gives one identity two of ngspice's names, or one name two identities,
  and fails the action naming the simulation; the card rule gives none of a deck
  that ngspice simulates as written.

**The solve program renames by it,** and reads nothing else of what it converts
([The user's decisions](#the-users-decisions), 19). Each column of a plot keeps
its place, its values and its part, and takes the label, the kind and the unit
that its plot's role's table gives its vector, in its field's metadata and its
field's name ([Ledare's names](#ledares-names)); the plot takes its role as its
name, `ledare.waveforms.plot`. A vector that ngspice writes twice takes its one
identity twice. A column whose vector its role's table doesn't name fails the
session, exit 1, naming the vector and the plot, as the kernel fails a plot
whose header it refuses today; so no plot keeps a name of ngspice's, and no
column moves: a reading that names a column by its position names the same
column after step 6 as before.

**Version 2, a cutover.** The Arrow format's version becomes 2, as what its
metadata means changes, and Ledare's reader refuses 1
([The user's decisions](#the-users-decisions), 25). `pinned_bytes_test`'s two
files are written again. The gate needs no reader of 1 in Ledare's readers: it
lists the commit before with that commit's own ([Step 6's gate](#step-6s-gate)).

#### The session's result

`ledare/sim/session.proto` keeps Ledare's `SessionResult`, a session's
`session.binpb`, beside its plots' files, and its text outputs, ngspice's own,
give way to typed ones:

```proto
message SessionResult {
  string request_digest = 1;
  reserved 2;
  reserved "waveforms";
  repeated Devices devices = 3;
  repeated Record records = 4;
}

// A captured operating point's devices, which the spec view shows.
message Devices {
  // Its name, as the index gives it (`Outputs.devices`).
  string name = 1;
  // Whether the capture's solve converged; where not, it has no device, as
  // the listing's "no operating point" has none today.
  bool solved = 2;
  repeated Device devices = 3;
}

message Device {
  // The card that the simulator built it of, by its path (Ledare's
  // names): a netlist's device or instance, or a card of an extracted
  // block.
  repeated string card = 1;
  // The device inside the card that a PDK's cell builds, by the cell's
  // name of it, where the cell builds several; "" where the card is the
  // device. Its path is the card's and then the piece's, where it has one.
  string piece = 2;
  // Its class, Ledare's word, as the circuit or the extraction gives the
  // card: `mosfet`, `resistor`, `capacitor`, `diode`, `source` or `other`.
  string class = 3;
  // The simulator's words for its kind and its model, which a view shows
  // and nothing reads: `BSIM4v5`, `sky130_fd_pr__nfet_01v8`.
  string kind = 4;
  string model = 5;
  // Its quantities in the listing's order, each by the listing's word for
  // it, its value unset where its kind has none (ngspice's `?????????`).
  repeated DeviceValue values = 6;
}

message DeviceValue {
  string quantity = 1;
  optional double value = 2;
}
```

The listing keeps the devices that the simulator built, not the schematic's, and
keeps apart the two things that the spec view tells apart today by the listing's
names (`device_point` in `ledare/view/spec/op.rs`):

- **Several pieces of one card,** which a PDK's cell puts in series, as
  sky130A's resistor's `brend` and `brhrpoly_0p35`, share a `card` and differ in
  `piece`. The view shows a passive's current where its pieces are of one card.
- **Several cards of one schematic device,** as an extraction splits one, differ
  in `card`. The view shows no passive current of them, as they may be in series
  or in parallel, and sums a MOSFET's, whose pieces are of class `mosfet`.

The listing holds no schematic parent, which would come of units that a deck
that deals no mismatch doesn't write. The view joins each card to its
schematic's device from its own simulation's fixture, as its `Join` joins them
today, and lists a card of the block under test that the join doesn't find as
unjoined, as today. The compile program writes each listed device's card, piece
and class into the request, and the solve program names each device of the
listing by it: one that the request doesn't name fails the session, as a vector
does. The quantities keep the listing's words, `id`, `vgs`, `gm`, as numbers; a
vocabulary of Ledare's own for them, with their units, and the models' metadata
are [left for later](#left-for-later).

The ngspice solve program converts the listing of `show`, which `devices` in
`ledare/sim/op_point.rs` parses today, so the parsing of ngspice's listings
moves into its closure, and no format of Ledare's holds ngspice's text.

#### The read-back's record

```proto
// What a simulator found of what it was asked to hold, which Ledare shows
// and doesn't interpret.
message Record {
  // Its name, as the index gives it (`Covered.record`).
  string name = 1;
  // Each problem, in words that name the instance and what the simulator
  // had.
  repeated string problems = 2;
  // Its counts and its values, by name, in their names' order.
  repeated Count counts = 3;
  repeated Values values = 4;
  // Why a read-back couldn't be read, where it is text that the solve
  // program's parser of it rejects. A record that holds it holds nothing
  // else.
  string unread = 5;
}

message Count {
  string name = 1;
  uint64 count = 2;
}

message Values {
  string name = 1;
  repeated ledare.Quantity values = 2 [(ledare.dimension) = "any"];
}
```

- **The solve program's, of the whole netlist and then of each seed.** The
  ngspice solve program holds the read-backs to the request's `ReadBack` as
  `check` in `ledare/spec/runner/readback.rs` holds a session's today, and keeps
  its scope:

  - **The whole netlist's record,** `read_back`, holds what concerns the netlist
    apart from any seed: where it carries several scales of the stress estimate,
    which no read-back tells apart, that one problem, as `check` returns it
    before it visits a seed; otherwise nothing.
  - **A seed's record,** one of each seed's read-backs that the deck writes,
    both of them where the deck reads the seed's circuit with every dealt value
    negated too, named as the request's outputs say. Where `shown` rejects their
    text, it holds `unread`, in `shown`'s words, whatever the whole netlist's
    record holds, as `checked` reads every seed's files before `check` runs.
    Otherwise its counts are `instances` and `fingers`, its values `scale`, each
    distinct scale once, and its problems those of `check` for that seed, or
    nothing where the whole netlist's record holds a problem, as `check` visits
    no seed then; it is written either way.
  - **A read-back that is absent, or isn't UTF-8,** is no record's: it fails the
    session, exit 1, and nothing is published, as the kernel fails a declared
    output today (`outputs` in `ledare/sim/solver/lib.rs`), in its words.

  So a problem of the whole netlist is in one record, not in each seed's, and a
  seed whose read-back `shown` rejects is that seed's alone. `check` and `shown`
  move into the solve program, so that an edit of them reruns every simulation
  of the PDK, which [The simulator](#the-simulator) accepts. What a record holds
  fails no session ([Not chosen](#not-chosen)).

- **A member's own, or shared, as the deck writes it.** A read-back in a
  member's own lines is that member's record, and one in the lines that a
  session's members share is a record that each names, `Covered.shared`. So a
  merged session of operating points, whose read-back of seed 0 follows each
  member's analyses, gives each member its own, `m<k>_read_back_0`, and a Monte
  Carlo session reads each seed back in shared lines, `read_back_<seed>`, as the
  merge names `stress_<seed>.show` today. The whole netlist's record is the
  session's, shared.

- **The compile program's,** `Member.netlisted`: of the ngspice compile program,
  its netlist's MOSFET instances and those that carry a scale of the stress
  estimate, `instances` and `scaled`, and its values `scale`, as
  `StressedSession`'s modules hold them today, and no problem. Ledare's rules on
  them stay the spec test's (`estimate_problems` in `ledare/spec/words.rs`).

- **The check of each sample, which can stop an advance.** The runner before it
  advances or extracts (`stage_results` in `ledare/spec/runner/rounds.rs`), and
  a sign-off planner and the readings action before they read a session
  (`data_of` and `check_read_back` in `ledare/signoff/measure/prepared.rs`),
  hold each simulation to its own seed's record and its member's whole record,
  as `checked` of the session's own seed holds them today: first the seed's
  `unread`, as `checked`'s error; then the problems of the whole record and of
  the seed's, in that order, in the words of `problems` in `readback.rs`. They
  refuse the session where its result lacks either record, or on the first that
  fails, naming the invocation and the member by its key, which is today's
  request's digest, so the words are today's. Another seed's `unread` refuses no
  sample but its own. A member whose deck reads nothing back names no record,
  and passes.

- **The report's aggregate, which stops nothing.** The spec report counts the
  pool's distinct members, by set and key, never a simulation, so that one
  member's simulations count once, and it visits them in today's order, as its
  problems are kept up to a count in that order:

  - **The order.** The plan's invocations in their order, each one's `history`
    in its order, each stage's simulations in theirs, and each simulation's
    member, the first of each set and key alone, of those with a netlisted
    record: the order in which `record_netlisted_stress` and `record_read_back`
    (`ledare/spec/runner/report.rs`) walk each invocation's `stressed` today.
    Walking the stages' indexes in stage order would change which problems
    survive the count.
  - **The records.** Of each member that names records it reads every seed's, in
    `Member.seeds`' order, those that no simulation of the plan names among
    them, and fails the report's action on the first `unread`, as `checked`
    fails it today on a seed's file that `shown` rejects; then the whole
    record's problems and each seed's, each prefixed `session <key>`, as it
    prefixes today's digest. So the problems are today's, in today's order, and
    the first `READ_BACK_PROBLEMS`, 10, that the report keeps, and the count of
    the rest, are today's.

  A record that a session's members share counts once for each of them, as each
  request counts its session's shared read-back today (`read_back_sessions` in
  `ledare/spec/spec_report.proto`). A record that the index names and the result
  lacks fails the report's action, as a missing `stress_<tag>.show` does today.
  A member with a netlisted record and none of a read-back is counted, so the
  spec test's words for sessions that read nothing back stay.

- **The spec report's fields.** Step 6 fills `ChosenStress`'s fields 11 to 19
  from those, by their counts' and values' names: `sessions`, the members with a
  netlisted record, and their counts and scales; `read_back_sessions`, those of
  them that name records, and the records' counts and scales; and
  `read_back_problems`, as above. So `estimate_problems` reads the fields that
  it reads today. A report's schema of records is
  [left for later](#left-for-later).

#### Seeds, estimates and plots

- **Seeds.** A simulation's sample is `Located.seed`, one of its member's
  `seeds`, which are every seed that its session simulates of it, in increasing
  order: a Monte Carlo session simulates its chunk's seeds, some of which no
  simulation of the plan may name.
- **Estimates.** `Located.estimates` and `added` say which of the simulator's
  estimates, and which cells' documented matching, a simulation's results rest
  on, from which the runner's `record_chosen` says which tests rest on each, of
  each invocation's last stage's simulations, as it says it of each
  `PreparedSession` today. So one member's simulations of two tests, one of
  which declines an estimate whose unit only its fixture shows the dealer, name
  it of the first test alone. The coefficient that the report quotes of a cell
  whose mismatch the models add is `SimulatorFacts.added`'s
  ([What planning reads of the simulator](#what-planning-reads-of-the-simulator)),
  where `record_chosen` reads `Pdk.simulation.mismatch_cells` today.
- **Plots.** The compile program's markers, `plots_<n>`, name each session's
  plots' files, and the template declares them with `session.binpb`, as it
  declares them of the merge's markers today
  ([The solver's contract](#the-solvers-contract)).

### The map of model sets

The ngspice simulator reads two sets of models, the copy of the PDK's models and
the copy that deals mismatch by device. Step 6 replaces the two fixed roles with
the sets that `PdkInfo.simulator` lists, in order, each a name and a directory
of models; the ngspice simulator's are `ordinary` and `mismatch`, in that order.

| Place | Today | At step 6 |
| -- | -- | -- |
| `PdkInfo` (`ledare/pdk.bzl`) | `models`, `mismatch_models` | `simulator.model_sets`, a list of `struct(name, models)` |
| The merge's command line (`ledare/spec/merge/main.rs`) | `--requests-output`, `--mismatch-requests-output` | the compile program's `--requests=<set>=<directory>`, a set's each |
| A round's requests (`_merged_stage`) | `<pool>/requests_<n>`, `<pool>/mismatch_requests_<n>` | `<pool>/<set>_requests_<n>` |
| `_SessionsInfo` | `models`, `mismatch_models`, `requests`, `mismatch_requests` | `sets`, a list of `struct(name, models, requests)` |
| The solver target (`_sessions_solve_impl`) | its links `requests` and `mismatch_requests`, and `results` and `mismatch_results` | `<set>_requests`, a link, and `<set>_results`, a pair a set |
| `_SolvedInfo` (with #89) | `requests` and `mismatch_requests`, the solver target's links, `results` and `mismatch_results` | `sets`, a list of `struct(set, requests, results)` |
| `_StageResultsInfo` | `results`, `mismatch_results` | `results`, a list of `struct(set, directory)` |
| The removal of stale results (`_stage_results_impl`), with #89 | reads `solve/requests` and `solve/mismatch_requests`; stamps `<pool>/results_<n>.stale_removed` and `<pool>/mismatch_results_<n>.stale_removed` | reads `solve/<set>_requests`; stamps `<pool>/<set>_results_<n>.stale_removed` |
| `_RoundInfo`, `SimulationsInfo` | `request_dirs`, `mismatch_request_dirs`, `results`, `mismatch_results` | `request_dirs` and `results`, each by set and stage, and every stage's index |
| `LedareReadingsInfo.results` (`ledare/ledare.bzl`) | `pool`, `mismatch`, `channels` | `pool` and `channels`, each by set and stage |
| A reader's arguments | `--results`, `--mismatch-results`; `--simulation-results`, `--simulation-mismatch-results`; `--<kind>-results`, `--<kind>-mismatch-results` (`read_results_args`, `pool_reading_files`) | `--results=<set>=<directory>`, `--simulation-results=<set>=<directory>`, `--<kind>-results=<set>=<directory>`, and `--compiled=<index>` of each stage |
| `Results` (`ledare/spec/runner/results.rs`) | `directories`, `mismatch` | each set's directories by stage, and the indexes |

**The order.** A reader's list of a pool's results directories is the sets' in
the simulator's order, each set's in its stages' order: today's order, where the
ngspice simulator lists `ordinary` first. The hot carrier check's channels are a
list of their own (`--channel-results`), as today. A reader keeps its repeated
flags in their order on its command line, which `read_results_args` and
`pool_reading_files` write, and refuses a set whose directories aren't given
together. So a `Stored` reading's position (`ledare/signoff/readings.proto`)
names the directory that it names today, though every `Stored` is written again,
as it names its session, its plot's file and its footer's SHA-256; the gate
compares each `Stored`'s directory and columns by position
([Step 6's gate](#step-6s-gate)). A set that a simulator adds later is added
after its others; a simulator that reorders its sets changes what readings mean,
as `ledare_pdk`'s documentation says. Every reader is given every set's
directories, the hot carrier report too, which is given its channels' with the
PDK's models alone today (`pool_reading_files(..., mismatch = False)`): the sets
after the first leave the first's positions as they are.

**Every set has its pair at every stage,** whether or not its sessions use it,
as every stage has `mismatch_requests_<n>` today; a `map_directory` of no
request makes no action.

**A set's name** enters paths and `<set>=<directory>` arguments. So `ledare_pdk`
refuses at analysis a set whose name isn't lower-case letters and digits,
beginning with a letter, or that two sets share, and every rule and program that
takes a set's name holds it to the same before it makes a path or splits an
argument of it.

### The solver's contract

Step 6 keeps what the solver's wiring guarantees today, and states it of any
PDK's solve program:

- **One artifact of a round's requests.** The solver target links each set's
  directory of a round's requests under its own path, `solve/<set>_requests`,
  and its template and the removal of stale results both read that link, as #89
  makes them read `solve/requests` and `solve/mismatch_requests`, never the
  compile action's own directory. The transient `Permission denied` remote cache
  error that this was meant to mend has an unconfirmed cause, as it didn't
  reproduce on main, before #89 or after it
  ([netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "Stale results are removed ..."); step 6 keeps the one artifact all the same.
- **The removal's stamps order whatever reads the results.** Each set's removal
  writes a stamp of its stage, `<pool>/<set>_results_<n>.stale_removed`, which
  every action of the pool that reads a stage's results or a later plan takes as
  an input, as `round.stale` gives them today; a reader outside the pool reads
  the last plan, written after every stamp. No solver action and no
  `LedareCompile` takes a stamp, so that none enters a solver action's key.
- **The removal stays local,** outside the sandbox and uncached, on this
  machine's platform (`ledare/spec/stale_results/stale_results.bzl`), and spares
  a solve program's staging directory, `.<pid>-<n>.writing` (`is_staging`).
- **Ledare checks the requests and the markers,** which a PDK's compile program
  names. The template fails its expansion, naming the round and the entry,
  before any solve program runs and before it makes a path of a name: where an
  entry of a set's requests isn't a file directly in the directory named
  `<64 lower-case hexadecimal digits>.binpb`; or where a marker isn't directly
  in its session's directory, isn't `<name>.arrow` with `<name>` one component,
  or differs from another of its session's in the case of ASCII letters alone.
- **What a solve program guarantees,** as the kernel does today (`Files`,
  `Session::publish` and `opened` in `ledare/sim/solver/lib.rs`), which
  [Conformance](#conformance) holds of every PDK's: it writes exactly the files
  that it was given, `session.binpb` and each `--plot`, each once, exclusively,
  and refuses a command line otherwise before it simulates; it publishes the
  session's directory whole, by one rename of `.<pid>-<n>.writing` into an
  absent or empty destination; and as its last act it opens each file at the
  path that it was given. The toolbox's ngspice solve program is the kernel.
- **Path mapping and remote execution.** The solver target names no pool and no
  stage, so a request of one set has one key for every pool and stage that asks
  for it, as today; a solve program is given its set's models, `--model-root`,
  each `File` argument mapped. A compile action's inputs are every file that it
  reads, and a solver action's its request and its set's models, so either runs
  on a remote worker ([Step 6's gate](#step-6s-gate)).

### What planning reads of the simulator

Step 4.3b moved `Simulation` out of `pdk.proto` into
`ledare/pdk/simulation.proto` and each PDK's `<pdk>_simulation.txtpb`, keeping
it a framework-owned format through step 4 because framework code and
non-ngspice tools read more of it than the three planners originally listed. At
the end of step 4, the readers of `ledare.Simulation` (or of `sim_compile`)
outside `ledare/toolbox/ngspice` are:

- **Spec conditions** (`ledare/spec/conditions.py`): reads `monte_carlo_session`
  (via `pdk.simulation_of`).
- **Symmetry calibration** (`ledare/signoff/measure/symmetry_plan.rs` and
  `symmetry_readings.rs`, framework code and the dependency test's one exception
  via `//ledare/signoff/measure:prepared_rust`): reads `monte_carlo_session` and
  `length_unit_m` (converting a block's mismatch override and, through
  `report::plan_calibrations`, sizing parallel passives), hashes `Simulation`
  into `identity_digest`, and links `sim_compile`.
- **Symmetry drops' sizing** (`ledare/signoff/symmetry/allocation.rs`, added in
  #170 and reached by `symmetry_report.rs`, `groups.rs`, `report.rs`,
  `group_lines.rs`, and `symmetry_plan.rs`): reads `length_unit_m` to match
  extracted passive cards' widths and lengths to schematic devices in whole
  nanometers.
- **Toolbox layout pool planners**
  (`ledare/toolbox/signoff/pools/layout_pool.rs`, one toolbox package depending
  on another): links `sim_compile` (for corner checks, `deck::pdk_passives`, and
  deck compilation) and binds `Simulation` bytes in `PoolIdentity.simulation`.
- **Spec report** (`ledare/spec/runner/report.rs`, reading
  `BlockUnderTest.simulation` written by `ledare/spec/dut/dut.py`): reads
  `mismatch_cells` (`added` documented matching coefficients in
  `record_chosen`).
- **DUT's places and passive units** (`ledare/layout/places.py`, called by
  `ledare/spec/dut/dut.py`): reads `mismatch_cells` (the cells with modelled
  mismatch, `varying`) and `length_unit_m` (converting extracted passive card
  sizes to whole nanometers in `_card_size`).
- **Sign-off table's spec-held matching line**
  (`ledare/signoff/table/spec_held.rs`): reads `mismatch_cells` (the cells with
  modelled mismatch, `drawn`).
- **Spec and bench views** (`ledare/view/spec/fill.rs`, reached by
  `bench_view.rs`, `card_names.rs`, `figure_requests.rs`, `samples_fixture.rs`,
  and `tab_curve_fixtures.rs`): reads `mosfet_form` (whether a schematic MOSFET
  lowers to an `X` subcircuit or `M` model card in operating-point views) and
  forwards `Simulation` to `probed` / `external_spice` for extracted netlists.
- **Estimates helpers** (`ledare/pdk/estimates.py` and
  `ledare/pdk/estimates.rs`): `estimates.py` reads `length_unit_m` (scaling
  mismatch estimate coefficients into netlist units), and `estimates.rs`
  (`resting_of_cell`) reads `mismatch_cells` (`Form::Added` for resting words of
  documented matching).
- **External SPICE grammar** (`ledare/circuit/external_spice.{py,rs}`, also
  reached by `ledare/sim/compile/probed.rs`,
  `ledare/spec/runner/{lookup,plan,main}.rs`, and the spec views): reads
  `mosfet_parameters` (allowed MOSFET card parameters in SPICE text).
- **Extraction and LVS tools** (`ledare/toolbox/extraction/{extract,readers}.rs`
  and `ledare/toolbox/lvs/{lvs,reference_netlist}.rs`): read `length_unit_m`
  (passed on their own `ledare_layout_tool.simulation` attribute;
  `reference_netlist` also links `sim_compile::spice_writer`).

Step 6 splits `ledare.Simulation` into `SimulatorFacts` (framework) and the
ngspice simulator's own configuration (toolbox), and removes the framework's
SPICE-card readers:

- **A session's samples, the simulator's corners, the cells with modelled
  mismatch, and the matching that its models add.** `ledare_pdk` writes, from
  its simulator's attributes, a small framework-format file of what Ledare reads
  of the simulator:

  ```proto
  message SimulatorFacts {
    // How many Monte Carlo samples the simulator simulates in a session, its
    // batches' base size; 1 where it batches none.
    uint32 samples = 1;
    // Its MOSFETs' corners, each with its passive corners, by name.
    repeated CornerNames corners = 2;
    // The cells whose mismatch its models add from the PDK's documented
    // matching, each with the coefficient that they deal.
    repeated AddedMismatch added = 3;
    // The cells whose mismatch the simulator's models draw, add, or restore.
    repeated string mismatch_cells = 4;
  }

  message AddedMismatch {
    string cell = 1;
    // A unit's relative standard deviation times the square root of its
    // area.
    ledare.Quantity coefficient = 2 [(ledare.dimension) = "%*um"];
  }
  ```

  - `samples`: each reader takes it as it takes `Simulation.monte_carlo_session`
    today, the spec's conditions (`Condition::monte_carlo_session` in
    `ledare/toolbox/ngspice/compile/adapt.rs`, and `ledare/spec/conditions.py`),
    the symmetry calibration, which raises it to at least `CHUNK`, 32, where it
    is above 1 (`session_size` in `ledare/signoff/measure/symmetry_plan.rs`),
    and its reducer (`reduce` in `symmetry_readings.rs`); and the ngspice
    compile program, among its files.
  - `corners`: the layout pools' planner
    (`ledare/toolbox/signoff/pools/layout_pool.rs`) holds a condition to them
    where it calls `deck::corner_sections`.
  - `added`: `record_chosen` in the spec report (`ledare/spec/runner/report.rs`)
    reads and reports each cell's `added` coefficient (the cell's class stays
    the descriptor's, `device_class` in `report.rs`). `resting_of_cell` in
    `ledare/pdk/estimates.rs` (called by the symmetry planner in
    `ledare/signoff/measure/symmetry_plan.rs`) only checks for `Form::Added` and
    returns the documented-matching wording without reading the coefficient.
  - `mismatch_cells`: `places.py` (`varying`) and `spec_held.rs` (`drawn`) read
    the cells with modelled mismatch here instead of from `ledare.Simulation`.

- **Physical units and typed extraction remove `length_unit_m` and
  `external_spice` from framework readers (planned for step 6).** A block's
  choice of an estimate is in physical units
  ([The simulations' format](#the-simulations-format)), so neither
  `estimates.py` nor `symmetry_plan.rs` converts it by `length_unit_m`. Today
  `ledare/circuit/extraction.proto` still stores extracted device parameters as
  PDK-named strings (`Device.parameters`), which `places.py` (`_card_size`) and
  #170's `ledare/signoff/symmetry/allocation.rs` convert with
  `Simulation.length_unit_m`. The plan for step 6 is:

  - the extraction tool writes each passive's and device's dimensions as typed
    fields in nanometers on `ledare.Extraction`, converting with the card facts'
    unit of length when it writes `ledare.Extraction`;
  - `places.py` (`_card_size`) and #170's `allocation.rs` (`symmetry_report.rs`,
    `groups.rs`, `report.rs`, `group_lines.rs`) read those typed nanometer
    fields and no longer read the simulator's configuration;
  - a device whose dimension is missing or not positive is refused, as #170's
    allocation refuses one today;
  - dropping SPICE text from extracted circuits removes `external_spice`
    (`mosfet_parameters`, and `probed.rs` / `lookup.rs`'s `Simulation`
    parameter).

- **Ledare's own operating-point names remove `mosfet_form` from the spec
  views.** Once step 6's solve program renames operating-point device outputs to
  Ledare's schematic device names, `ledare/view/spec/fill.rs` (and
  `bench_view.rs`, `card_names.rs`, `figure_requests.rs`, `samples_fixture.rs`,
  `tab_curve_fixtures.rs`) no longer reconstructs SPICE `X`/`M` card prefixes
  from `Simulation.mosfet_form`.

- **Extraction and LVS keep their SPICE-card facts toolbox-side.**
  `ledare/toolbox/extraction` and `ledare/toolbox/lvs` are toolbox packages, not
  framework code: their `length_unit_m` (and `reference_netlist`'s SPICE card
  writing) stay on toolbox-side configurations (`ExtractionConfig` / `LvsConfig`
  or a shared SPICE-card configuration with the ngspice simulator) and never
  cross back into the framework.

- **The planners write simulations,** not requests: `plan_stage`'s `Compiler`
  goes, and `deck::pdk_passives`, which the layout pools' grouping reads, moves
  to a crate of Ledare's, as a fact of the circuit.

So `ledare.Simulation` leaves the framework for `ledare/toolbox/ngspice`, and
the test that the framework doesn't depend on the toolbox has no exception.

### In-process callers

Tests and tools that simulate in their own process keep `kernel.execute`
(`ledare/sim/kernel.py`), which becomes a thin adapter over the PDK's two
programs, made by editing the Python modules that exist; no production Python
module is added.

- **`kernel.execute`** is given a batch of simulations, the PDK's manifest (its
  compile program and files, its sets' models and its solve program) and a
  directory. It runs the compile program once and then the solve program on each
  request, each a process, and leaves the index and each session's directory,
  `<set>/<session>/`, in the directory. Its callers give it simulations where
  they give it a request today (`ledare/spec/data_run.py`,
  `ledare/spec/measurements/framework/measured.py` and `sessions.py`,
  `ledare/spec/measurements/testing/testing.py`), and `decode.py` and the
  runner's extension read a result through the index. The deck compiler's
  extension (`_compile`, `compile_extension.rs`) goes.

- **Its failures keep their classes,** by the two programs' exit statuses: a
  compile program's 1, a simulation that doesn't compile, and a solve program's
  1, a session that fails, are `SimulationError`; the solve program's 3, a
  deadline passed, `SimulationTimeout`; either's 2, its caller's mistake,
  refused before it simulates, `ValueError`; and either's 4, or a signal that
  stops it, `OSError`, the machine's, as it maps the kernel's exits today. A
  deadline stays the in-process callers': the solve program takes `--timeout-s`
  from the adapter, never from a solver action, as the kernel does today.

- **The testing facade keeps its documented interface**
  (`docs/measurement_types.md`, "Testing a type"), which a type's own tests
  outside Ledare use:

  - `call` and `planned` still return the type's response, compiled. The facade
    runs the compile program on that call's simulations alone, as
    `compile_responses` compiles one call today, so a simulation that doesn't
    compile, its exit 1, is that call's `Response.error`, in the compile
    program's words, and a call fails no other. Its exit 2 or 4 raises, as
    above.
  - `planned.simulations` holds a `PlannedSimulation` of each simulation, a
    `StageSimulations` of it alone, with its fixture and its choices of
    estimates, and its probes
    ([The simulations' format](#the-simulations-format)), which `simulate` takes
    as it takes one today: it writes them into one file of simulations, each
    fixture and each choice once, equal by their bytes, and each simulation's
    positions renumbered into them, and compiles and solves that.
  - Compiling a call alone, or several calls as a pool's stage does, may give
    other sessions, decks, prefixes and files, as members merge and earlier
    rounds' sessions are reused; it gives each simulation the same member key,
    the same labels of what it reads and the same decoded values, which the gate
    compares ([Step 6's gate](#step-6s-gate)).
  - `simulate_plans`, `executed`, `measured` and `shown` keep their arguments
    and their results.

  What a test can no longer read is ngspice's: a `PlannedSimulation`'s
  `request`, `session` and `stressed`, which no documented call needs, and which
  three of Ledare's own tests of its measurement library read
  (`library_test.py`, `comparator_latch_test.py`, `comparator_cycles_test.py`),
  which step 6 rewrites. `docs/measurement_types.md` says so where it describes
  the deck compiler's responses, which become these.

- **`sessions.py` and `session_cache.py`** keep the cache of sessions that a
  test's simulations share in its process, each under its request's bytes and
  its set's models (`key`), which the adapter asks of each request once it is
  compiled; and `sessions.py` keeps holding a session to every seed's record
  that it simulated, not only its simulation's seed, as it passes `seeds` of
  every output to `check_read_back` today, raising on the first `unread`, then
  on the whole record's problems and each seed's.

- **`session_testing.py`** keeps its replay of ngspice: `ran` runs ngspice on
  the ngspice request's deck, and `replayed` runs the solve program with the
  stand-in for ngspice, as it runs the kernel today.

A Rust driver of the two programs in the adapter's place is
[left for later](#left-for-later); it changes no format.

### What a person sees change

Each change shows Ledare's names where ngspice's were, as decisions 19 and 24
have it, and each takes its facts from Ledare's formats, as no plan holds
ngspice's commands or plots' names any more (`PreparedSession.commands` and
`plot_prefixes` go):

- **A plot's Arrow file.** Its fields' names and `ledare.waveforms.name` are
  labels, `v(DUT.out)` where `v(xdut.out)` and `real(v(DUT.out))` where
  `real(v(xdut.out))`; its kinds are Ledare's, each with its unit; its plot's
  name is its role, `tran` where `Transient Analysis`; and its version is 2.
- **The spec view's curves.**
  - A series' legend is its vector's label, as the view keeps no display policy
    of its own.
  - The vectors that a measurement's roles name, which the curve tab lists
    first, it finds by their labels, which the view's Rust writes of each role
    from the simulation's `Bindings`; the script builds ngspice's names today,
    `v(<name>)` in lower case (`roleVectors` in
    `ledare/view/spec/js/tab_curve.mjs`), which match no probe inside an
    instance. A noise analysis's first is `output_noise_spectrum`.
  - A DC sweep's title and its x axis name its source as the fixture names it,
    `DC sweep of VDD` where `DC sweep of vvdd`, of the source of the
    simulation's `Dc` analysis in the stage's simulations, where `kind_of`
    (`ledare/view/spec/curves.rs`) takes it of ngspice's command today. An
    analysis's kind is its plot's role, where it is matched by the prefix of
    ngspice's plot name today.
- **The operating point's view.** Its sources and its nets by the fixture's
  names, in their case, `VDD` where `vvdd`; and a device that it can't join by
  its card's path, `DUT.X7` where `m.xdut.x7.msky130_fd_pr__nfet_01v8`.
- **The decoders' words** of a plot that lacks a vector, or that isn't its
  analysis's (`missing_vector_error` and `not_one_plot` in
  `ledare/spec/runner/results.rs`): they name the analysis by its role and its
  position, and a DC sweep's by its source too, `dc analysis 1, of VDD`, where
  they quote ngspice's command, `dc vvdd 0 1.8 0.01`, and they list the plot's
  labels. A report that holds such words, a test's refusal, changes with them;
  the gate lists any apart.
- **The testing facade's `PlannedSimulation`,** which holds the simulation in
  Ledare's format, not ngspice's request
  ([In-process callers](#in-process-callers)).

What stays: every sign-off report's bytes and every spec report's but for the
words above; the read-back's problems among them, which name a member by its
key, today's request's digest; and the rendered tables.

### Which code changes

At `93c8a1c2b`, 32 Rust files outside tests and 8 `.bzl` files name one of the
two roles of models (`mismatch_results`, `mismatch_requests` or
`mismatch_models`, of either spelling). By area:

| Area | Where | What changes |
| -- | -- | -- |
| The formats | `ledare/sim/session.proto`, `ledare/sim/compile/compile.proto`, `ledare/spec/preparation.proto`, `ledare/spec/measurements/protocol.proto`, and the interface's new messages in `ledare/sim` | As above: the stage's simulations, the index, the session's result, the record, `Vector`, the plan's `history`, `PlannedSimulation`; the request leaves Ledare's format |
| The Arrow format | `ledare/sim/waveforms` | Version 2: labels, Ledare's kinds and units |
| The labels | A crate of Ledare's beside `probed` | The label of an identity, a card's component, and the probe walk's node by its path, reading no PDK's vocabulary |
| The pool rules | `ledare/spec/simulation.bzl`, `ledare/sim/sessions` and its `sharing_test`, `ledare/spec/stale_results` | `LedareCompile` in place of `_compiled` and `_merged_stage`; the providers by set; the template's checks of requests and of markers that name files; the removal by set, of the solver target's links, its stamps on what reads results |
| `PdkInfo` | `ledare/pdk.bzl` | `simulator.model_sets`, their names checked; the compile program's files; `SimulatorFacts` |
| The ngspice simulator | `ledare/toolbox/ngspice`: its compile program (`compile/batch_main.rs`, `batch.rs`, `bindings.rs`, `deck_tables.rs`, on `sim_compile` and `merge/lib.rs`, replacing the deleted `compile_main.rs`, `compile_protocol.rs`, `prepared_session.rs`, `compile_extension.rs` and merge binary); its solve program (`solver/`, on `convert/`) | The batch interface, the members, the state, the bindings; the tables, the listed devices and the read-back's expectations; the renaming, the listing and the records |
| The runner | `ledare/spec/runner` (`results.rs`, `lookup.rs`, `readback.rs`, `report.rs`, `rounds.rs`, `plan.rs`, `main.rs`), `ledare/spec/runner_extension.rs` | `Results` by set and index; labels; the decoders' words; the check of each sample; the report's members in the plans' history and `SimulatorFacts.added` |
| Sign-off | `ledare/signoff/measure` (`prepared.rs`, `extract.rs`, `symmetry_plan.rs`, `symmetry_readings.rs`), `ledare/toolbox/signoff/pools` (`layout_pool.rs`, `pool_readings.rs`, `channels_plan.rs`, `em_plan.rs`), `ledare/signoff` (`plots.rs`, `pool_program.rs`, `resolved_readings.rs`), the reports that read a pool's results, `ledare/signoff/symmetry` (`plan_rust.rs`, `read_rust.rs`, `calibration_files.rs`) | Simulations, not requests, with the choices of estimates by simulation; Ledare's identities; results by set |
| Readers and views | `ledare/sim/op_point.rs`, `ledare/view/spec` (`curves.rs`, `figure_requests.rs`, `op.rs`, `html.rs`, `js/tab_curve.mjs`) | Labels, the roles' among them; a DC sweep's source of the simulations; `Devices`, joined to the schematic by card |
| The rules that pass results | `ledare/ledare.bzl`, `ledare/signoff_reports.bzl`, `ledare/spec/report.bzl`, `ledare/spec_check_test.bzl` | By set, and every stage's index |
| The spec report and its test | `ledare/spec/runner/report.rs`; `ledare/spec/spec_report.proto`, `ledare/spec/words.rs` and `ledare/spec/reading.py` unchanged | `ChosenStress`'s fields from the members' records |
| Python | `ledare/sim` (`kernel.py`, `session_cache.py`, `readback.py`, `session_testing.py`), `ledare/spec` (`preparation.py`, `data_run.py`, `conditions.py`, `dut`), `ledare/pdk/estimates.py`, `ledare/spec/measurements` (`framework/sessions.py`, `framework/decode.py`, `framework/measured.py`, `testing/testing.py`) | The adapter over the two programs and the index; the facade's calls compiled one at a time; the estimate's choice unconverted |
| The pool gate | `ledare/spec/gate` | Lists the plans, the simulations, the indexes, every session's files and the requests, with a resolver of its own of the old names from the decks; step 6's comparison ([The gate](#step-6s-gate)) |
| Documentation | `docs/simulations.md` ("What every simulation keeps of its operating point"), `docs/measurement_types.md` (the deck compiler's responses, "Testing a type"), `docs/internal/simulations.md` | The outputs by labels; the facade's `PlannedSimulation`; the pool gate |

Besides the decisions that
[What it changes of the decisions](#what-it-changes-of-the-decisions) lists of
step 6, it rewrites these of
[netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md):
"ngspice's raw plots are read by the solver's kernel, ..." (the readers find a
column by Ledare's identity, and a member's results by the index); "Bench
measurements declare solver work before checks run." and "A spec check's
simulations and reports are rules ..." (the PDK's compile program,
`LedareCompile`); "A planning round whose previous plan has every invocation
complete is copied ..." (an empty file of simulations); and "Stale results are
removed ..." (a pair of directories a set, the removal reading each set's link).
It also rewrites these of
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md):
"Every simulation keeps an operating point once a request and seed, ..." (its
listing is `Devices`, its names Ledare's); and "The deck compiler is the crate
`sim_compile` ..." and "Merging is a Rust program, ..." (the PDK's compile
program, `LedareCompile`).

### What reruns, and what is held equal

**Reruns:** every action of every pool: its planning, its compile actions, which
are new, every solver action, as every request's bytes and the solve program
change, and every reader of a result, as every result's bytes change with its
names. Arrow's step 3 measured such a rerun, every session, 10,825 executed and
the rest shared, in 15 minutes at 20 jobs
([Results, as landed](arrow_waveforms.md#results-as-landed)). Nothing reruns
that reads no pool and links none of the formats that change: the layouts, the
extractions, LVS, DRC, the geometric checks and the models' copies.

**Held equal:** what the format leaves alone ([Risks](#risks), "The compile
program's batch interface"):

- **Each stage's members and sessions:** of every pool, stage and set, each
  member by its key and the simulations that are it; which members share each
  session, in what order; and which earlier stage's session holds a member that
  its stage didn't simulate again.
- **Each session's deck:** its `deck` and its `spiceinit`, the same text, and
  its outputs, the files that the deck writes, the same in the same order.
- **Seeds and outputs:** each simulation's seed, estimates and added cells, each
  member's seeds in order, and the files and records that each simulation's
  outputs name, by its member's rank, its seed and its analysis.
- **Every session's decoded values,** of every file that it holds, those of a
  Monte Carlo chunk's seeds that no simulation reads among them: each plot's
  columns in the same order, each column's values the same bits, its identity,
  kind, unit and part those that the gate finds of its name before; each
  listing's devices' values; and each read-back's counts, scales and problems,
  in the same order.

Not the requests' bytes, their digests, the sessions' directories' names, the
plots' files' bytes, whose metadata changes, or the readings' `Stored` entries,
which name sessions and footers.

### Step 6's gate

- **The pool gate across the format.** `//ledare/spec/gate:pool_gate`
  ([Comparing pools across commits](../../internal/simulations.md#comparing-pools-across-commits))
  gains a listing of what is held equal, which it writes at the commit before
  step 6 from what its `gate_artifacts` hold today, each stage's plan, the
  merged plans and the requests, and at step 6 from the plans, the simulations,
  the indexes and the ngspice simulator's requests. Its `compare` holds the two
  equal. It runs as `list` does today, in one output base with the results
  downloaded. The listing's format and the old side's lister land before step 6
  in a change of the gate alone, a manual tool's, which reruns nothing, so that
  the commit before lists its side with its own readers of version 1. The old
  side needs no fixture, which today's artifacts don't hold of a spec pool's
  calls or of what a sign-off planner builds as it advances: everything that it
  lists is in the plans, and an identity is a function of the deck, which the
  requests hold ([Ledare's names](#ledares-names)). Of every pool that `list`
  finds, every stage and set, it lists:
  - **Simulations by their places.** Each simulation by its pool, its stage, its
    invocation and its position among the invocation's simulations of the stage:
    of the commit before, each stage's plan's (`stage_<n>.binpb`) invocations
    that planned that stage, their sessions in order; at step 6, each stage's
    simulations file. `compare` pairs the two sides by place, never by a
    member's key, which may be several simulations', and asserts of each pair
    that the old request's digest is the new `Member.key`. Of each, its seed,
    its estimates and added cells, and each plot, listing and record that it
    reads, by its member's rank or as shared, its seed and its analysis.
  - **Members and sessions.** Each session's members in order, each by its key,
    the digest of the request that the deck compiler writes, which the plans
    name today (`PreparedSession.digest`, `CombinedSession.members`) and
    `Member.key` names at step 6; each member's seeds, in order; and each
    session's deck's and `spiceinit`'s SHA-256 and its outputs' names. Grouping
    that drifts changes a session's members or its deck's hash, whatever its
    simulations.
  - **Every file of every session.** Each session's declared plots, listings and
    records, enumerated of the session itself, of every seed that it simulates,
    and not only those that a simulation reads, so that a Monte Carlo chunk's
    seeds that no simulation names are compared too. A session is paired with
    its other side by its set and its members' keys, and a file by its name,
    which step 6 keeps (`<seed>_<k>.arrow`, `m<k>_` of a member's). Of each
    plot, its role, and each column by its identity, its kind, its unit, its
    position in its file and its part, with the SHA-256 of its values; of each
    listing, each device's card, piece and class and its values; of each record,
    its counts, values and problems.
  - **Identities named independently.** Of the commit before, a column's
    identity is a resolver's of the gate's own, which computes it of ngspice's
    name from the session's deck and outputs and the PDK's cell devices at that
    commit, and takes the kind and the unit from the quantity. It shares no code
    with the compile program's tables, so a label that a table swaps differs
    from it. Its tests hold it to vectors of each kind, among them the
    testbench's net `DUT.mid` beside the net `mid` of `DUT`, a fixture's net
    `onoise_total` in a noise analysis's plots, a complex vector's two parts, an
    extracted block's node, cards that their letters alone tell apart, and the
    currents that `savecurrents_bsim4` adds.
  - **Words that name sessions,** where it lets digests change: before it
    compares the reports' and the runner's words, it replaces each session's
    name in them with its members' keys, on each side.
- **The bytes of step 6's own outputs:** two builds, each in a fresh output base
  with `--modify_execution_info=^LedareCompile$=+no-cache`, so that each runs
  every compile action, write every request, index, state and marker byte for
  byte.
- **The reports, the readings and the tables:** every sign-off report and table
  is the same bytes; every spec report is, once each session's name in its words
  is replaced as above, but for the decoders' words of an analysis
  ([What a person sees change](#what-a-person-sees-change)), which the gate
  lists apart; each readings file resolves
  (`//ledare/signoff:resolved_readings`) to the bytes that it resolved to
  before, each `Stored` entry naming the directory and columns by position that
  it named before; and every block's rendered tables are the same.
- **The cases of [Acceptance](#acceptance)'s step 6,** each through the two
  programs:
  - an adaptive check that reaches a late round;
  - a Monte Carlo session that its samples share, whose chunk holds seeds that
    no simulation names, each of whose read-backs the report reads;
  - a merged session of operating points whose members each read back their own;
  - **read-backs that fail,** of a spec check of several members and
    invocations, through `session_testing.py`'s stand-in for ngspice, whose
    read-backs differ from the netlist in more than ten places: the report's
    `read_back_problems`, its first ten in their order and the count of the
    rest, and its refusals' words, as recorded at the commit before step 6,
    beside the totals of a check whose read-backs pass; a fixture whose netlist
    carries two scales of the stress estimate, whose one problem each of its
    samples' refusals and the report give once; a Monte Carlo session of such a
    netlist one of whose seeds' read-backs `shown` rejects, whose good seeds'
    samples are refused by the scale problem alone, whose rejected seed's by
    `shown`'s words, and whose report fails with them; and two such sessions,
    one of whose seeds' read-backs is absent and one's not UTF-8, each failing
    its solve in the kernel's words with nothing published; each as at the
    commit before;
  - **one member of two fixtures:** a stage of simulations whose lowered
    requests are byte for byte one: of a child given as a schematic with the
    diode `D1` and as external SPICE with the card `DD1`; of an extracted
    block's node probed as `DUT.X1.mid` and as `DUT.XX1.mid`; and of fixtures
    that differ in an extracted block's units alone. Each pair is one member of
    one table, with the identities that the deck gives, `[DUT, D1]` of both
    diodes, each simulation reading its own values by its own names, and the
    view joining each to its schematic. Where the schematic child holds a unit
    of an estimate that the block declines, which writes nothing into the deck,
    its simulation's `Located.estimates` name it and the other's don't, and the
    report names it of the first's test alone;
  - **a card that a neighbour's letter decides:** a block under test whose
    instance `DD1` holds the net `mid`, beside its diode `D1`, on both PDKs,
    gf180mcuD's lowering giving `v(DUT.XDD1.mid)` and sky130A's
    `v(DUT.DD1.mid)`: the probe `DUT.DD1.mid`, the testbench's nets and sources,
    and the views' join of the instance and the diode each find their columns
    and devices on both;
  - a session that two pools share at two stages, a cache hit (`sharing_test`,
    by set), and an edit of one set's models, which reruns that set's sessions
    alone;
  - **an edit of an early stage that changes the compile state** while a later
    stage's requests keep their bytes, as of a one-stage invocation in a pool
    beside an adaptive one that shares no session with it: the later stage's
    compile action runs again, and its solver actions are cache hits;
  - a sweep's variant whose simulation fails to solve, and one whose simulation
    fails to compile, each failing the entries that read its pool in the failing
    program's words, while a report of the same variant that reads no such pool,
    its DRC's, builds, beside a healthy variant whose entries all build;
  - the testing facade: `call` of a simulation that doesn't compile, its error
    that call's alone; `simulate` of `planned.simulations` of several calls, as
    `framework_tests/public_api/dc_offset_test.py` and the blocks' measurement
    tests call them; and a spec check's calls of an adaptive pool, each through
    the facade alone and all as the pool's stages, each simulation's member key,
    labels and decoded values the same on both;
  - a spec view's capture of an extracted block, with several cards of one
    schematic device, several pieces of one card, and a card of none; an
    unprobed schematic net `X1/mid` that takes its voltage from the extracted
    node `XX1.mid` through `Bindings.part_nets`, while the wire's node
    `XX1.mid.n0` gets no reading; and its curves of a pool with Monte Carlo
    runs, which it skips as today;
  - the hot carrier check's pool, whose readers find each metered device by
    `Bindings.kept`, and its reader's test of a kept device of two vectors,
    refused in today's words;
  - a symmetry calibration that samples a passive unit and a MOSFET unit in one
    stage, the first dealing the block's estimates and the second none;
  - pools built in a fresh output base with Build without the Bytes against a
    populated remote cache, every solve a cache hit, and any remote cache error
    that the build reports recorded with the case, as #89 addressed its supposed
    cause without confirming it;
  - the conformance suite's cases, the compile program's exit statuses among
    them.
- **The tests:** `bazel test //...` and `bazel test //framework_tests/...`;
  `kernel_closure_test`, of the solve program's files; gate M's downstream run
  (`framework_tests/downstream_sweep/check.sh`); and the test that the framework
  doesn't depend on the toolbox, with no exception.
- **What goes:** `pdk.proto` names no tool; no format of Ledare's holds SPICE or
  ngspice text; no production Python file is added.

### Risks of the design

- **A vector or a device that the request doesn't name fails its session.** The
  ngspice compile program must name every vector that its deck makes ngspice
  save, those that `.options savecurrents_bsim4` adds among them, and every
  device of the listing. Step 6's rerun of every pool shows one that it misses,
  as the session fails.
- **The identities are Ledare's for good.** Readings' and reports' words come to
  hold them, so that changing them later reruns every reader, as step 6 does
  once. The `saved_<word>` quantities carry ngspice's words, which no reader
  reads, to be renamed if a reader comes to.
- **An identity must follow from its deck alone.** Were the compile program to
  take one of something that a simulation gives and its deck doesn't write, two
  simulations of one member would read one table that suits one of them. The
  gate's case of one member of two fixtures holds it.
- **A card's identity may change with its neighbours.** It is its name whole
  where another card's letter alone tells it apart, so an edit of a body that
  adds `Cload` beside `Rload` renames `Rload`'s vectors from `load` to `Rload`,
  and a PDK's lowering of a neighbour decides an instance `DD1`'s. Readers
  follow it by their bindings; a label in a report changes with it.
- **The gate's resolver is a second implementation of the names.** Where it and
  the compile program's tables agree on a wrong rule, as both misreading one of
  ngspice's spellings, the gate passes; its tests on vectors of each kind are
  what hold it.
- **A compile program's exit status is its classes' only carrier.** One that
  exits 1 where it couldn't read a file makes the machine's failure a call's
  error in the facade. Conformance holds the statuses of each PDK's.
- **A simulator that reorders its sets** changes what readings mean, which no
  check of Ledare's sees.

## Acceptance

- **After step 1,** no file of `ledare` outside tests names a PDK or a PDK's
  package, `ledare/pdk/pdks.bzl` is gone, and the sign-off and qualification
  tables of every block, rendered before and after, are the same.
  `framework_tests/downstream_sweep/check.sh` passes, its block given
  `pdks = {"gf180mcuD": "@ledare//pdks/gf180mcuD"}` and its sweep's `pdk` still
  `"gf180mcuD"`. The StrongARM and `strongarm_four_tracks`, which share one
  exceptions target, build; a fixture's shared file read by two blocks given two
  PDKs under one name is validated against each one's; and a block that names
  another process's `ledare_values` file under a key is refused. The `pdk_names`
  aspect makes no action under the flag's default, and scans Ledare's Python in
  this repository's build. Gate M's module, made from `project_template/`, has a
  scanner's action exactly where the template means one: none, as decided
  ([The user's decisions](#the-users-decisions), 20). A variant whose base is
  named by its `name_library`, and one whose base is a hand-written alias, find
  their base's facts.
- **After each of steps 2 to 4 and 6,** the rendered tables are the same but for
  what the step says it changes: step 2 drops the lines of hazards that a PDK
  doesn't list, and the estimates' words change with their owner.
- **After step 2:**
  - a fixture's list with the voltage check and the electromigration pool, and
    without the electromigration check, builds and runs its check; a list whose
    tool reads a pool that it doesn't name is refused at analysis; and a PDK
    that lists no layout pool has pools that make no action;
  - the sign-off test writes a JUnit case for each entry, passed, failed or
    skipped, judges only the checks that `--test_filter` names, every check but
    those of a filter of `-` keys alone, and passes a filter of a key that its
    PDK doesn't list, saying in its log that it judged none;
    `--output_groups=<key>` builds that entry's run alone;
  - a sweep's attribution fixture, under `--keep_going`, records:
    - of a variant whose one run's action fails, the failure in the entries of
      that run's keys alone, both keys of a run that answers two among them, and
      the other entries' reports;
    - of a variant that misconfigures one check, which the sign-off rule finds,
      that check's failure, with the rule's message, in its own run's entries
      alone, and every other report of the variant intact;
    - of a sweep whose PDK-derived file failed to build, the table of its
      entries all the same, its keys named by themselves;
    - of an entry of a key that the PDK doesn't list, or lists as unimplemented,
      its status, not a report;
    - of a variant whose own target fails before any report builds, while its
      status entries build, one failure of the whole variant, not one of each
      check;
  - the sweeps that draw no layout plan their pools and tabulate their
    circuit-only checks as before;
  - `gds_layouts` and `blocks_missing_layout_goldens` find the layouts that they
    found, through `//blocks:lvs_tests`;
  - every solver action of the step's build is a cache hit;
  - the toolbox's sign-off programs, planners and readings' program are in
    `ledare/toolbox/signoff`; the formats and words that the framework reads,
    and the code that the programs share with the matching check, stay in
    `ledare/signoff`; and no target of `ledare` outside `ledare/toolbox` that
    isn't `testonly` depends on the toolbox, which a test holds
    ([Step 2's toolbox split](#step-2s-toolbox-split));
  - the step records `bazel query //...`'s count of targets by the filters of
    [A block's targets by PDK](#a-blocks-targets-by-pdk), and a new server's
    loading and analysis of `//blocks/...`, before and after, in place of this
    proposal's projections;
  - gate M's module declares a `ledare_pdk` of its own over Ledare's gf180mcuD
    files, with a list that leaves out a check, and its block on it builds and
    passes its sign-off test, with no edit of Ledare's for it.
- **After step 3,** every deck that the compiler writes of an extracted block
  has the bytes that it had before, so nothing is simulated again for it.
- **After step 4,** every session's results are the bytes that they were, at the
  paths that they had, though every solver action ran again, and no reader of a
  result ran again.
- **Step 5** is done when its section, the compile program's batch interface,
  the formats and the map of model sets, is reviewed and merged into this
  proposal.
- **After step 6,** `pdk.proto` names no tool, and no format of Ledare's holds
  SPICE text. Every request's bytes change with its format, which carries the
  table of names, so the step compares, before and after, each stage's members
  and sessions, each simulation by its place with its seed, estimates and
  outputs, and every session's files' decoded values, every seed's, its columns
  named from the decks by a resolver of the gate's own, not the requests' bytes;
  two builds of its own outputs, each running every compile action, are the same
  bytes. Beside the tables, the step shows the same results for: an adaptive
  check that reaches a late round; a Monte Carlo session that its samples share,
  with seeds that no simulation names; a merged session of operating points
  whose members each read back their own; read-backs that fail or can't be read,
  with the report's retained problems and their count; one member of two
  fixtures, each simulation with its own estimates; a session shared by two
  pools at two stages, a cache hit, by set; an early stage's edit that leaves a
  later stage's requests cache hits; a sweep's variant whose simulation fails to
  solve, and one whose simulation fails to compile, beside its unrelated report
  and a healthy variant; the testing facade's calls, alone and as a pool's
  stages; a spec view's capture of an extracted block; the hot carrier check's
  kept devices; a symmetry calibration that samples passive and MOSFET units in
  one stage; pools built in a fresh output base against a populated remote
  cache; and the conformance suite's cases, each through the two programs
  ([Step 6's gate](#step-6s-gate)).

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [decisions.md](../../internal/decisions.md), "Ledare's reusable framework logic and tools live in `ledare`; ..." | Adds that a PDK is a package of its own, `pdks/<pdk>`, a target with a provider, which `ledare` uses only from tests; and that the tools that a PDK may use are the toolbox, `ledare/toolbox/<tool>`, which the framework's packages don't depend on | 1, 2 to 4 |
| [LICENSING.md](../../../LICENSING.md) and `SPDX_DIRECTORIES` | `pdks/` is Apache-2.0, as `blocks/` is | 1 |
| "Ledare's Python names no PDK." | Its rule stands. Its reason, that a new PDK is added by data alone, is replaced: a new PDK is a package, with data and the tools that it names. `ledare/pdk`'s BUILD file holds no PDK's targets, and the aspect reads the names from its label flag, optional and empty by default, which this repository's `.bazelrc` sets; it scans the main repository's `ledare` packages alone | 1 |
| [pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md), "PDK selection per target, not a global flag." | Stands: a block supports the PDKs that its parameter files are keyed by, each a name of its project's table, `pdks` | 1 |
| [blocks.md](../../internal/decisions/blocks.md), "`ledare_block` states a block's loading-time facts, and makes its checks from its target." | A block is given its project's table of PDKs, whose `PdkInfo` its facts carry; a variant's come from its block's facts; what a PDK lists is decided at analysis, inside the sign-off's target, and decides no target | 1, 2 |
| blocks.md, "Generated checks have a tag per check and aggregate suites over the real blocks and their variants." | The checks that a PDK lists have no tag or suite of their own: one sign-off test per block and PDK, tagged `ledare_check_signoff`, judges them, and one check across blocks is `--test_filter` on `//blocks:signoff_tests`. The invariants' and the framework's tags and suites stand | 2 |
| [layout_library.md](../../internal/decisions/layout_library.md), "A block's golden test is opt-in via `layout_golden`, ..." | The layouts that must opt in are found through `//blocks:lvs_tests`, not `//blocks:drc_tests` | 2 |
| [specs.md](../../internal/decisions/specs.md), "Sweeps run the block's own spec, through layout, as Bazel targets: ..." | A sweep's entries project their keys' reports from the sign-off target; each failure's scope is stated: a fault that the sign-off rule finds in one check fails that check's run's entries, a prerequisite's fails what reads it, the variant's exceptions' fail its sign-off whole, and an analysis failure of `ledare_pdk` or a PDK's tool fails every report on the PDK; a status entry is no report; the reader depends on no `PdkInfo` | 2 |
| "Every PDK answers every hazard of `Signoff`: ..." | Replaced: a PDK lists its checks, and may list one as unimplemented with a reason. The second sentence, on figures that the foundry didn't publish, stands | 2 |
| [signoff.md](../../internal/decisions/signoff.md), "Every check of a layout is a build action that writes its report, whether or not the layout passes, and a test that reads it." | For a PDK's checks: a run of each tool is an action of the block's sign-off target, in an output group of each entry that it answers, and one test reads them all. Ledare's invariants keep a test each | 2 |
| signoff.md, "Finished-block checks live in `ledare/signoff`, one Bazel package per check with several files; ..." | A toolbox check's program, its own crates and its tests are in `ledare/toolbox/signoff/<check>`; its report's format, its words and the code that a framework target shares with it stay in `ledare/signoff/<check>` ([The split map](#the-split-map)) | 2 |
| pdks_and_tools.md, "Ledare's non-test code names no PDK or PDK package, ..." | The `pdk_names` aspect also refuses a target of `ledare` outside the toolbox that isn't `testonly` and reaches `ledare/toolbox`, and a test refuses a toolbox label in the framework's non-test `.bzl` files ([The dependency test](#the-dependency-test)) | 2 |
| signoff.md, "A block that lists what a foundry or its use rejects is unfinished: ..." | The PDK's list says which checks' shortfalls mark a block unfinished; an unimplemented check marks none. A shortfall of `postlayout` does on every PDK, as Ledare's invariant | 2 |
| decisions.md, "Every layout is checked by signoff DRC and LVS." | By LVS, and by the DRC that its PDK lists | 2 |
| "A PDK's rules index moves with its checks, drawable features and techniques." | Its validator reads the PDK's list, not `CHECKS` | 2 |
| signoff.md, "The DRC package configures each PDK's decks and its own rules; Ledare checks every layout with all of them." | Ledare checks every layout with the decks that its PDK's list names; the package's runner configures no PDK | 2, 3 |
| "A check's accepted shortfalls and opt-outs live in the target's exceptions file; ..." | Stands. The file is validated against its PDK's list, process by process, not `CHECKS` | 2 |
| [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md), "A pool's stages are declared by the number that its block or its variant states: ..." | Stands. The toolbox's layout pools are declared for every PDK, and plan nothing where the PDK lists none | 2 |
| "What a PDK doesn't publish, Ledare estimates ..." | The estimates are the PDK package's, targets of its own, and results name them so | 2, 4 |
| netlists_and_simulation.md, "A solver session is keyed by its request: ..." | The solver target runs the PDK's solve program, with the two roles of models at step 4, and a pair of directories for each set of models that its simulator names at step 6 | 4, 6 |
| [ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md), "A solver action runs the kernel alone, ..." | Runs the PDK's solve program alone, the kernel the ngspice simulator's (moved from `netlists_and_simulation.md` in step 4.4) | 4, 6 |
| "Stale results are removed from a pool's results' directories by a workaround ..." | The removal and the solver read one artifact of a round's requests | 4 |
| "Ledare writes the external SPICE that ngspice reads, ..." | The ngspice simulator's. The circuit holds structured devices | 3, 6 |
| "A simulated series is an Arrow IPC file, ..." | The solve program writes it, its columns named by Ledare's names from the request's table | 6 |
| "What holds Ledare's estimate of each finger's stress is what ngspice simulated: ..." | The ngspice simulator computes it and writes it into the results; the runner still refuses a round on it and the report keeps it, as a record that Ledare doesn't interpret | 6 |
| [specs.md](../../internal/decisions/specs.md), "The runner plans a spec check as calls on its types' programs: ..." | The deck compilation and the merge are the PDK's compile program, given a stage's simulations and returning their sessions | 6 |
| [ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md), "Requests that differ only in their testbenches' own sources' DC values ..." | The PDK's compile program decides what shares a session; this rule becomes the ngspice simulator's, which keeps it (moved from `netlists_and_simulation.md` in step 4.4) | 4, 6 |
| "Results are reproducible, including mismatch and extraction." | Stands, and becomes part of the simulator's contract, which conformance holds | 6 |

The area entries that these summarize, in
[pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md) and
[netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
change with them. The entries about how ngspice's decks and models are written
moved in step 4.4 to the ngspice simulator's own decisions file,
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md),
as `third_party/drc/docs/decisions.md` keeps the DRC package's.
`third_party/drc/docs/decisions.md` changed in step 3: the package names no PDK.

## Risks

- **An interface with one implementation.** Both PDKs use ngspice, Magic, netgen
  and KLayout, so the formats will hold assumptions of those tools that nobody
  saw. No step tests for them. The user accepts that: each step makes an honest
  attempt at formats that name no tool, and what a later PDK or tool shows of
  them is fixed then ([The user's decisions](#the-users-decisions), 10). A third
  PDK, which would show them sooner, is [left for later](#left-for-later).
- **The compile program's batch interface.** Step 6 puts the deck compiler and
  the merge behind one interface, given a stage's simulations and returning
  their sessions. Its requests change their format: each carries the table of
  Ledare's names for the solve program (decision 19), and the merge names a
  request by the SHA-256 of its encoding (`digest` in
  `ledare/spec/merge/lib.rs`), so every request's bytes and digest change, and
  every result is simulated again. What holds that nothing else moved is what
  the format leaves alone: across step 6, each stage's sessions have the same
  members, each session's deck is the same text, and each result decodes to the
  same values, by Ledare's names where it had ngspice's; the spec reports could
  still move within their solver tolerances where a deck didn't hold. Bytes are
  compared only of requests in the same format, as a second build of step 6's
  own.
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
- **A sweep's entries rest on Bazel's completion events of a projection.** Each
  entry projects its key's report from the sign-off target, and a failed run
  fails the entries of its own keys alone only because Bazel 9.3.3 gives each
  projection of a target's outputs a completion event of its own under
  `--keep_going`, which the review showed. A Bazel that changed that would fail
  every entry of a variant with one run. Step 2's attribution fixture holds it.
- **The figures here are projections.** The targets that the design removes and
  adds are counted from today's by name; the caches' reuse assumes that a
  request's or a result's other inputs and paths stay as they are. Each step's
  gate measures what it claims.
- **A PDK's entries' attributes and its textprotos can disagree.** An estimate's
  figures are named in its target's attributes for the extraction and in its
  file for actions. A test of the PDK's package holds the two to each other, as
  the conformance test holds `GUIDELINE_CHECKS` to the files today.
- **The transient error of the solver's wiring may recur.** A fresh output base
  with Build without the Bytes reported a remote cache error and retried; the
  retry succeeded, but overwrote the failed attempt's execution log, which a
  measurement that reads one must allow for. #89 made the removal of stale
  results and the solver's template read one artifact, to which the error was
  put down; it didn't reproduce, before or after, so whether that mends it is
  unconfirmed.

## Open questions

None remain. Step 5's section raised three, which the user has decided: how a
column is identified, whether Arrow's format version 2 is a cutover, and how a
node inside an extracted block is named
([The user's decisions](#the-users-decisions), 24 to 26).

The earlier ones are decided too: the first version's three, how the tests that
load a PDK by name change, the PDKs' packages' licence and where the toolbox
lives ([The user's decisions](#the-users-decisions), 13 to 15); this revision's
three, one action for each run of a tool, what `--test_filter` does with a key
that a PDK doesn't list, and when to fold more of a block's targets (21 to 23);
and the one that the review of decision 20 raised, whether `project_template/`
carries the `pdk_names` aspect's flag, which it doesn't, as the aspect would
scan nothing of a module that uses Ledare (20). A project that wants its own
Python held to naming no PDK would need the aspect's scope widened first; the
optional flag lets it set the flag then.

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

- **What shares a session decided on the plans' data, before compilation,** as
  this proposal's first versions had it. It is a redesign of what shares, which
  would move results within their tolerances and rerun every simulation, for no
  simulator but ngspice, whose decks' marked regions decide it today. And **no
  sharing within a stage**, a session for each simulation: every Monte Carlo
  sample's session and every DC sweep's would run alone, and every result would
  be simulated again. The user chose the compile program's grouping
  ([The user's decisions](#the-users-decisions), 18).

- **The `pdk_names` aspect's flag required,** so that every module that uses
  Ledare names its PDKs to it: Ledare's module wouldn't load without a line of
  the project's, for an aspect that scans nothing of a module that uses Ledare.
  The user chose an optional flag ([The user's decisions](#the-users-decisions),
  20), which only this repository's `.bazelrc` sets.

- **A stress read-back record's problems, or its `unread`, failing the solver
  action.** The spec report would not be written for a session that fails, where
  today the runner refuses the round and the report records what the read-back
  found.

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

- **Of step 6's interface,** as step 5 first sketched it
  ([Step 6 in detail](#step-6-in-detail)):

  - *Sessions ordered and named by the final request's digest.* Grouping is
    today's by the key of today's request, and a session's members are in that
    key's order; ordering by the digest of a request that carries the tables, or
    by the simulations' order, would change decks and prefixes where the marked
    regions are the same.
  - *A cumulative index,* each stage's carrying every earlier stage's entries.
    With stages of like size its bytes over a pool grow as the square of its
    stages, and an early entry that changes is in every later index and every
    later compile action's input, though the later requests keep their bytes.
    Each stage's index is its own, and only the compile program's state, of
    digests and places, carries on.
  - *A simulation's compile error recorded in the index beside the others'
    requests.* Solves would start on a stage of which a simulation failed, and a
    later planner or reader could skip the error or meet a missing result in
    place of the compile program's words.
  - *One table of names for a whole request.* A fixture's net `onoise_total` and
    the noise totals' total output noise are both `v(onoise_total)` to ngspice,
    in two roles' plots; a table of the request's could only refuse the net or
    name one of the columns wrong.
  - *The paths joined by `.` as identities,* without escaping or components: the
    testbench's net `DUT.mid` and the net `mid` inside `DUT` would be one name,
    and a reader that takes the first or the last of a name would take either.
  - *The block's choice of its estimates stage by stage.* The symmetry
    calibration deals the estimates in its passive units' samples and not in its
    MOSFETs', in one stage.
  - *One shared read-back record a seed, whatever wrote it.* A merged session of
    operating points reads seed 0 back in each member's own lines, which a
    shared record would merge into one; and counting the records of simulations,
    not of members, would count one member's simulations twice and miss the
    seeds that no simulation names.
  - *A Rust helper, `//ledare/sim:simulate`, in `kernel.execute`'s place.* The
    adapter in the Python that exists keeps the in-process callers' failure
    classes, cache and replay with no new module; the driver was initially left
    for later and then built before the close as `//ledare/sim:driver` in step
    6.8 (#275), bound via `_decode`.

- **Of step 6's interface,** after the section's second review, most of them as
  its second version had them:

  - *A simulation's own names in its session's table.* Two simulations of one
    member, whose lowered requests are one, may spell a probe two ways, or carry
    an extracted block's units that a nominal deck doesn't write. One table
    could only take one simulation's names and misbind the other's; refusing the
    two would fail a pool that runs today; and splitting the member by its names
    would change today's grouping (decision 18). Each reader binds its
    simulation's own names instead ([Ledare's names](#ledares-names)).
  - *A device's schematic parent in the listing.* The same: it comes of units
    that a nominal deck doesn't write. The view joins each card, as today.
  - *A form of a label for each quantity of its own,* as `noise(output)`. A rule
    by whether a quantity has a path gives every quantity its label, a later one
    too, with no table to keep.
  - *A whole netlist's problem in each seed's record.* It would repeat once a
    seed in a chunk's records and in the report's count, where `check` gives it
    once.
  - *The report's members walked by the stages' indexes, in stage order.* It
    would change the problems' order, and so which ten the report keeps.
  - *Simulations paired by a member's key in the gate.* A key names a lowered
    request, which simulations of several fixtures can share, so a resolver
    could take one simulation's circuit for another's. Pairing by place can't.
  - *Only the plots that simulations read, in the gate.* A Monte Carlo chunk's
    seeds that no simulation names would go unchecked.
  - *A test's calls compiled as one batch in the facade, with one error.* One
    simulation that doesn't compile would fail each call of the test, where
    today it is its own call's error.
  - *The facade's `PlannedSimulation` dropped, `call` returning the type's
    response uncompiled.* A test that passes `planned.simulations` to
    `simulate`, as `docs/measurement_types.md` documents, would break, for
    nothing that step 6 needs.
  - *A reader of Arrow's version 1 beside version 2* (decision 25). It would
    open plots archived from before step 6, which pyarrow opens anyway, and
    still read no old result, whose `session.binpb` holds ngspice's text and
    whose plan binds by `PreparedSession`.

- **Of step 6's interface,** after the section's third review:

  - *A card's element letter always dropped.* SPICE tells cards apart by their
    letters alone, as an extraction's `X0`, `C0` and `R0`, and `Ckeep` beside
    `Rkeep` in the StrongARM's and the current DAC's characterization fixtures,
    which would each be one identity, and their tables refused.
  - *The letter dropped where what remains is a name, alone,* with a deck
    refused where two cards then collide. It is local, but would refuse those
    fixtures, which run today.
  - *A card's name always whole.* Every label would carry SPICE's letters,
    `v(XDUT.out)` and `i(VVDD)`, and a MOSFET's its PDK's form, `XM1` or `MM1`.
  - *A member's estimates.* A declined estimate writes nothing into the deck, so
    two simulations of one member may rest on different estimates, and the
    report names each of its own test.
  - *A simulation's probes bound by the compile program.* The runner binds a
    call's probes at planning, before any compile action, to give its type the
    fixture's view, so the walk stays Ledare's, reading no PDK's vocabulary.

## Left for later

- A PDK of a downstream module's own, with files, models and decks of its own,
  beyond step 2's list over Ledare's files ([Scope](#scope)).
- A fixture PDK of Ledare's own, so that `ledare`'s tests need no real one. It
  would need models to simulate with.
- Checks of a PDK's own that are simulation-backed, written on the measurement
  API, and pool kinds of a PDK's own, whose stages a block would have to
  declare.
- Folding more of a block's targets by stage, decided after step 2 by what it
  measures ([The user's decisions](#the-users-decisions), 23).
- A third PDK, through the interfaces alone, with no edit of `ledare`: a block
  built on it through layout, DRC, LVS and the post-layout spec, with every
  change in the PDK's own package. Both PDKs here share one toolchain, so it is
  what would show whether each interface is one. The user decided against it for
  now, as a third PDK has to be maintained
  ([The user's decisions](#the-users-decisions), 9). One whose models are shaped
  unlike the two here would test the simulator's interface hardest; IHP's SG13G2
  is a candidate, of which nothing was checked.
- Of step 6's results, what can come after it without breaking its formats (a
  follow-up PR on `t3/pdk-proto-names-no-tool` resolved the earlier `pdk.proto`
  item by removing and reserving `klayout_layer_properties`, replacing
  `DeckRules.Deck` with `DeckRules.id` while moving `DrcDeck.Deck` to
  `drc_report.proto`, and neutralizing tool-naming comments; `SpiceGeometry` and
  `DiodeSpice` stay because SPICE is a format):
  - per-piece noiselessness in the cell devices file (`cell_devices`), for
    `noisy=0` resistors inside PDK subcircuit cells: `ngspice_compile` reads
    `noisy=0` of the deck's own cards alone and holds every PDK cell piece
    noisy, which holds on both bundled PDKs today and fails loudly at solve time
    if a cell ever writes a noiseless piece;
  - the two-current refusal's ngspice-name wording, if it is ever wanted back
    (step 6's hot carrier reader refuses a metered device bound to two currents
    in Ledare's labels, such as `METERED6.m0[channel_current]`, rather than
    ngspice's spelling);
  - the spec report's stress records as `Record`s, in place of `ChosenStress`'s
    fields 11 to 19, which step 6 fills from them
    ([The read-back's record](#the-read-backs-record));
  - a vocabulary of Ledare's own for a listing's quantities, with their units,
    and the models' metadata, where step 6 keeps the listing's words
    ([The session's result](#the-sessions-result));
  - a way for the views to show an extracted block's node by its schematic's
    path in a curve's legend, where its label is the extraction's name
    ([The user's decisions](#the-users-decisions), 26);
  - names of Ledare's for the currents that `.options savecurrents_bsim4` saves
    beside what was asked, which step 6 names `saved_<ngspice's word>`
    ([Ledare's names](#ledares-names)).

## The user's decisions

All of 2026-11-30, but 9 and 10, of 2026-12-01, 11 to 25, of 2026-12-03, and 26
to 30, of 2026-12-04.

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

Of three more points that the orchestrating agent raised, with its
recommendations, the user said "everything you say here sgtm", and added to
each:

18. **The PDK's compile program decides which simulations share a session.** It
    is given a stage's simulations and returns them grouped into sessions. The
    ngspice simulator's keeps today's grouping, by the decks' marked regions, so
    step 6 redesigns nothing of what shares; a simulator of another kind may
    return one simulation per session. "I think this sounds reasonable. Ledare
    could provide a Rust library under ledare/toolbox with logic to help other
    PDKs do this also. But for now that seems unnecessary since only ngspice is
    used, and if we add another simulator (say VACASK) we could handle that then
    without breaking any API." Not chosen: the decision on the plans' data, and
    no sharing.
19. **The results use Ledare's names.** The solve program renames its outputs by
    a table that the compile program writes into the request, at step 6, which
    changes the solve program anyway, as this proposal had it.
20. **The `pdk_names` aspect's flag is optional, and only this repository's
    `.bazelrc` sets it.** Ledare's module loads without it; the template was to
    gain a filegroup of its PDKs' descriptors and a `.bazelrc` line, not
    commented out, that points the flag at it. "Ok. I don't like .bazelrc lines
    but I don't see a way to do without this so I'll accept it. Even though it
    is optional I would still have it on by default in the project_template if
    possible." The re-check of `316fba7a7` found that the aspect reads only the
    main repository's `ledare` packages: it holds Ledare's own Python to naming
    no PDK, and in a project made from the template, where Ledare is an external
    repository, it would scan nothing. So the template gets no line, which the
    user decided on 2026-12-03 ("sgtm" to leaving it out of the template and
    keeping it in this repository's `.bazelrc`); a project that wants its own
    Python checked would need the aspect's scope widened first.

Of the three open questions that remained, the user said "The recommendations
sgtm":

21. **One action for each run of a tool, not for each check.** The entries that
    name one configured tool target share one run, as the DRC package's decks
    and the sign-off program's checks do today.
22. **`--test_filter` of a key that a PDK doesn't list judges nothing on that
    PDK,** says so in the log and in `test.xml`, and passes, so that one filter
    runs across blocks whose PDKs list different checks; a misspelt key then
    passes everywhere, the trade-off accepted. It passes once the test runs:
    every report that the test reads, and what each report needs, builds first,
    whatever the filter names.
23. **Whether to fold more of a block's targets is decided after step 2,** by
    the targets and the analysis time that it measures.

Of the two open questions of step 5's section, the user said on 2026-12-03 "Me
too, please go with those", agreeing with the orchestrating agent, which had
agreed with both recommendations:

24. **A column's visible name is its identity, escaped.** Its label, SPICE's
    notation over its path, with a `\` before each `\`, `.`, `(`, `)`, `[` or
    `]` inside a component of the path, is its metadata's
    `ledare.waveforms.name` and its field's name, which of a complex plot's two
    parts is `real(<label>)` and `imag(<label>)`, as the writer names the parts
    today; so what a person sees on opening a plot's Arrow file is what a reader
    matches, and no two vectors show one name. A vector that ngspice writes
    twice in one plot is two columns of one name, as today. (The two last points
    clarify the decision's wording, after the section's third review; they
    change nothing that the user decided.) Not chosen: the identity as metadata
    keys of its own, the quantity and one key for each component of the path,
    with the label unescaped, under which two columns may show one label, and
    every reader compares several keys.
25. **Arrow's format version 2 is a cutover.** The writer writes 2 and Ledare's
    reader refuses 1. Step 6 rebuilds every result in Bazel's outputs; a copy
    kept from before still opens in pyarrow, and building the commit before step
    6 makes it again. Not chosen: a reader of both, which would keep ngspice's
    names beside Ledare's identities in every reader that finds a column.

Of the open question that the second review of step 5's section raised, the user
said on 2026-12-04 "Sgtm" to the first option as the orchestrating agent put it,
with the reviewer's argument against the second:

26. **A node inside an external SPICE body keeps the body's name of it, whole,
    as one component of its path.** Magic names the net `mid` of the block's
    instance `X1` the node `XX1.mid`, whose voltage inside `DUT` is
    `v(DUT.XX1\.mid)`. Not chosen: the name read as the schematic's path, each
    leading `X<instance>.` a component, `v(DUT.X1.mid)`, which would give such a
    node the same label before and after layout, but would show a flat net that
    happens to be named `XX1.mid`, of no instance `X1`, as the net `mid` inside
    `X1`.

Of four questions on step 2's details raised on 2026-12-04, the user decided the
first in their own words and agreed with the orchestrating agent's
recommendations on the other three ("For the rest I think your recommendations
are good"):

27. **A PDK's unimplemented entries are not shown among a block's findings.** "I
    think it would be good if these unchecked things are not shown prominently.
    It's not the fault of the block that this is unchecked, and someone who
    works in a PDK will quickly start seeing this as repeated noise in the
    report. Not at all is preferable to showing it alongside other findings imo.
    But it could be good to show it at the very bottom of the report under the
    folded thingy there or something along those lines." Both the sign-off view
    (inside its closed bottom `left-out` `<details>`) and the Markdown sign-off
    table (inside a closed `<details>` at its end) list each of the PDK's
    unimplemented entries with its title and reason under "Unchecked by the
    PDK", never as rows among findings.
28. **A PDK's name may contain a hyphen,** as IHP's open PDK is named
    `ihp-sg13g2`, widening the `pdk_name` grammar to `[A-Za-z][A-Za-z0-9_-]*` in
    `ledare/pdk.bzl` and `ledare/pdk/validate_pdk_name.rs`. The user agreed with
    the orchestrating agent's recommendation.
29. **The list rules' attribute names stand,** as they are: `title`,
    `reads_layout`, `reads_spec`, `shortfall_uses_figure`,
    `unimplemented_reason`, `ledare_pool.opt_out_key`, `ledare_pdk.checks` and
    `pools`, and so on. The user agreed with the recommendation.
30. **`narrow_poly` is a guideline on both bundled PDKs** (`gf180mcuD` and
    `sky130A`), accepted by `guideline_decline`; a downstream PDK may still
    declare `narrow_poly` as a rule. The user agreed with the recommendation.
