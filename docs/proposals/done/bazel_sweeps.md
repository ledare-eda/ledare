<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: sweeps as Bazel targets, their sessions keyed by their requests

Status: implemented on 2026-12-03: steps 0 to 4 landed, step 5's proposal is its
own, gate M passed on 2026-12-03 (below), and step R is not done, by the lead's
decision of 2026-12-03: no remote execution has been tried for anything in
Ledare, so the proposal is done without it, and RBE's qualification is left to a
future proposal, once a remote executor is chosen. It was proposed on
2026-12-01, rewritten the same day around the lead's decisions on its first
draft, which proposed a driver of the build's programs for the in-process path
([Not chosen](#not-chosen) says why it went), and revised after Sol's three
reviews of the rewrite. It is the later proposal that
[measurement_api.md](measurement_api.md)'s "What stays open" names for the
Python that its step 8 kept. Steps 0, 1 and 2 are built (below); a prototype,
uncommitted, shows the parts that the design rests on
([The prototype](#the-prototype)). Figures were measured on 2026-12-01 at main
`a150faf0e`, on this machine: 32 CPUs, Bazel 9.3.3. The lead decided its
Decisions 1 to 8 on 2026-12-02 (below). Step 4's first part landed on
2026-12-02: the sign-off checks' fixtures' pools are the pool rules' targets,
their readings the same bytes as in process
([Sign-off's fixture tests that simulate in process](#sign-offs-fixture-tests-that-simulate-in-process));
local_pool.py and stages.py stay for the in-process sweep, which step 3 deletes.
Step 1's sweep without layout landed on 2026-12-02 (specs.md, "A sweep of Bazel
targets without layout, ..."): `ledare_sweep`'s `layout = False`, through
`_sweep_variant`'s `layout`; the spec pool's `without_cells`; and each variant's
circuit-only sign-off, the circuit's sign-off and the pool checks whose traits
state `cells = False`, whose pools are planned from the circuit from the
schematic, `LedareCircuitInfo`, which the pool rules, the readings and the pool
checks' reports take in the place of a layout (`circuit`); the table has no
column of a layout's checks, `sym`, `match` and `em` too, for such a sweep. Its
gate's second case is framework_tests/private/sweeps' `circuit_only`, whose
reachable actions a test holds to none of a layout's; its first case, a spec
through step 1's `verification`, is `circuit_selected` there, which came with
step 1's first part.

Step 2 landed on 2026-12-03 (netlists_and_simulation.md, "A solver session is
keyed by its request, ..." and "A pool's stages are declared by the number that
its block or its variant states, ..."): //ledare/sim/sessions:solve, its label
flag `which` and the transitions in and out of a round's configuration
(ledare/sim/sessions/sessions.bzl); each pool a target of each round,
`<pool>_plan_<n>`, the last its own, and of each stage's results,
`<pool>_results_<n>`, declared by the count that a block or a variant states;
`strongarm_four_tracks`' `simulation_stages = 4`; the two lines in this
repository's .bazelrc and commented out in project_template/.bazelrc; the
runner's `--test` and `ledare_sweep`'s `tests`; and the pool gate's pairing
listing of the moved results. Where it departs from the step as written: the
kernel and the copies of the models reach the solver target from the round,
entered in the build's configuration, rather than through forwarding rules of
their own, to the same effect; the solver target links the round's requests
rather than copying them; readers read each stage's results where the solver
target wrote them, as linking them back under the pool's paths fails where a
stage has no session (an empty `map_directory` leaves no directory); the judging
test's inventory is entered with `which` reset too, as its aspect follows every
attribute into each round's configuration; and the refused sweeps are held by a
script run by hand (ledare/tests/script_block_test/refused), as a refused
sweep's targets fail `bazel build //...`. Its rollout, at commit `9aca4e42f`
over main `999eeb1cd`, at `--jobs=20` under a shared load (1-minute load 3 at
its start, 23 at its end, 32 at its peak): 926.6 s for every pool's, readings'
and report's target of //blocks, //ledare and //framework_tests, 9,821 distinct
sessions run once each, 1,494 disk-cache hits and 141 deduplicated in flight of
11,456 asks, 17,419 s of solver time, the longest session 47.3 s; the tree's
10,654 distinct sessions, 833 of which earlier builds of this output base had
run; every plan, request, result, readings file and report the same bytes as
main's; a second build ran no session.

Since it was written, [symbolic_block_macros.md](symbolic_block_macros.md) made
`ledare_block` and `ledare_variant` symbolic macros. What that changes here,
each step adjusts as it lands: `ledare_sweep` is a symbolic macro too, which
names every target that it makes `<name>` or `<name>_...`, so a variant's values
are `<name>_values_<variant>`, not `values_<name>_<variant>`; the private
constructor is a private symbolic macro of ledare.bzl that shares
`ledare_variant`'s implementation and tags the variant's tests `manual` itself,
as the public macro takes no `tags`; a sweep's variant needn't declare the
per-check suites, `name_<check>_tests`, that every block and variant declares;
ledare.bzl's load visibility is public, and reviews of that proposal's steps
loaded `ledare_block` from downstream modules, so gate M waits on less than
[What this leaves open](#what-this-leaves-open) says; and the figures and line
numbers here are of an older main.

Step 0 landed on 2026-12-02: `ledare_sweep` and `grid` (ledare/sweep/sweep.bzl),
the private constructor, `sweep` in LedareBlockInfo checked at every edge, the
entries, the suite, `<name>_all`, the manifest and the reader, the table program
over `sweep.table` with `check_errors`, and its gate in
framework_tests/private/sweeps (blocks.md, "A sweep's variant is placed only by
its own sweep's variants, ..."). Where it departs from the step as written:
`variants`' values are dicts as `json.encode` gives them, as `ledare_values`'
are, as no attribute of a symbolic macro holds a nested dict, and `grid` returns
them so; the macro takes `has_layout`, as a variant states it, to sweep a block
without a layout (not Decision 6's `layout = False`); the manifest is a
`ledare.SweepManifest`, `<name>_manifest.txtpb`, which the reader carries; the
layout is an entry of its own, whose cells give the size and whose failure is
the size's `error`; the failure of a variant's own target, its analysis or its
action, as its values' merge of a field that the block doesn't expose, is the
variant's error where no report of the variant built, and otherwise the failure
of each report that it kept, as a failed merge of its requirements leaves its
layout's checks (the review); a spec report that failed to build is `error` in
its half of each measurement's cell, and a `spec` column where no measurement's
is left; the reader keeps Bazel's reason for an entry that it stopped without a
failure, as `SKIPPED`, keys each cause by its event's kind, label and
configuration, and names a report that built but that it can't read, as a remote
cache's `bytestream://` one; `sweep` is on a rule of its own, `_sweep_block`, as
`rules_for_tests` gives `_block` to every package; a block's code was checked by
an aspect of its own, `_swept`, through every attribute that forwards a
dependency, a filegroup's `srcs` and a genrule's `tools` among them, apart from
`_depended_on`, whose gathering stays as it was, until step 1's first part made
every target of a sweep's `testonly` in its place; `generator_file`'s children
and `ledare_values`' block are checked too; the constructor inherits
`ledare_variant`'s attributes, which `ledare_sweep` states each of; the edges
are refused by the rules that the macros use, made manual, as a refused
`ledare_block` would fail `bazel build //...`; and the forgeries that fail when
a BUILD file loads and the attribution of a build's failures are held by two
scripts run by hand, as no test can load such a file or run a build, beside unit
tests of the reader of event files shaped as Bazel 9.3.3's: the forgeries in a
temporary copy of the checkout, and the attribution on a fixture that is its
package's BUILD file for the script's run alone, so that no wildcard builds its
variants. The record's variants have no `parameters`, which each variant's
`_parameters` target holds; `volts` counts against the swept block's figures for
its transients, as the in-process sweep does. The case of a sweep of the same
name in another package placing another sweep's child came with step 1's
`children` (ledare/tests/estimates_test/elsewhere).

Step 1's first part landed on 2026-12-02: `ledare_variant`'s `verification`,
`children`, `clear` (`//ledare/params:merge_parameters --clear`) and
`inherit_estimates`; a sweep's variant's any field (Decision 4), through private
rules of ledare.bzl's own for its values and its merge, `_sweep_values` and
`_sweep_parameters`; and `ledare_sweep`'s `verification`, `children`,
`child_simulation_stages`, `clear` and own declines and overrides over the
block's, whose child variants its table and record name (blocks.md, "A variant
may put its own children and verification in place of its block's, ..."). Its
second part, `layout = False` (Decision 6), landed apart (above); `tests` and
the runner's `--test` land with step 2. Where it departs from the step as
written: `child_simulation_stages`' counts are strings, `{"load": "3"}`, as no
attribute of a symbolic macro holds a dict of ints; a sweep's own declines and
overrides are an exceptions file of its package's, its `exceptions`, of
`estimate_decline` and `estimate_override` entries alone, each with its reason,
as a block's are stated since symbolic_block_macros.md's step 7, which the sweep
extracts as a target's and merges over its block's extraction's files
(`<name>_estimates`), rather than the macro's dicts; its `clear` is a dict by
variant, as a sweep file's is a variant's; a child variant is
`<name>_<variant>_child_<field>-`, its values
`<name>_values_<variant>_child_<field>-`, so that no child's field names one of
its parent's targets, nor one child's targets another's (the field ends with
`-`, which no field's name holds), and is checked as of the code of the block's
child that it replaces, by its generator file, as the block's generator file
holds the child's; it states its own block's `has_layout`, a layout where
`children_without_layout` names not its field, whatever its parent's, as a
parent without a layout may place a child with one; a variant with
`inherit_estimates` names no exceptions file of its own; a required field can't
be cleared, as the merge checks the base that it clears; and the edges that a
child variant opens are held in ledare/tests/estimates_test, on the resistor and
its parent, by `rules_for_tests.sweep`'s `placements`, parents of the fixture's
own sweep given the children to place, manual, which only Ledare's own test
packages may declare, beside a sweep of the buffer in
framework_tests/private/sweeps/children whose variant places its child variant.
The sweep's merge of its estimates is a Rust binary of the exceptions crate
(ledare/exceptions/sweep_estimates.rs), and its reader reads them by the build's
events, as an entry of the sweep's suite, so that it runs where their extraction
failed; a sweep declines and overrides the estimates that its simulations and
the pool's planning read alone, and refuses one of a check's figure, which no
column of its would follow.

Step 3's first part landed on 2026-12-03: the table program, the reader of a
build's events and the renderer that both use are Rust, ledare/sweep/
sweep_table.rs, events.rs, record.rs and render.rs, which `<name>_all`'s action
and `<name>_table` run (specs.md, "A sweep of Bazel targets writes its table and
its record with a Rust program, ..."); sweep_table.py, events.py and their tests
are deleted, their cases ported to `sweep_table_rust_test`. Every fixture
sweep's `_all` table and record, the readers' outputs of the fixture sweeps' and
the attribution fixture's event files, before and after another command, and the
unit tests' tables and records are the bytes that the Python wrote; only the
fixture sweeps' table and reader actions reran, and no block's or variant's
action, by an `aquery` of the inverter before and after. Where it departs from
the step as written: sweep.py's `table` and its helpers stay, for the in-process
sweep, which step 3's second part deletes with them; the record is written by
`reports::text_format` with each map's entry an ordinary message, as that writer
finds a map's entry type only in its file's first message, which a fix there
would rerun every spec pool's runner actions for; the spec reports' shards and
the manifest are read by a reader of the text format of the crate's own, as
buffa's `text` feature would rebuild every Rust target; the reader is a rule of
ledare.bzl's, `_sweep_reader`, a script that runs the program on its file of
arguments, where it was a `py_binary`; the record of the in-process sweep's
undeclared cells, which no sweep of Bazel targets records, is refused by the
Rust renderer. With it came three follow-ups of step 1's first part: the
finalizer test of a sweep's targets counts as outputs only the attributes of
each rule's kind that are, refusing any other that names a file; and the docs'
words of a variant's names and of the alias's edge. The review's other
follow-up, that a sweep's check of its names see the package's other targets,
waits: only a finalizer may read them, and a finalizer sees no other finalizer's
targets, so a sweep made a finalizer would leave `sweep_targets_test`, itself
one, nothing to read.

Step 3's second part landed on 2026-12-03: the in-process sweep is deleted,
sweep.py and its main module, every target's `<target>_sweep` binary and
`_sweep_arguments`, the sweep file's messages, `schematic_only` among them, and
the blocks' 25 sweep files, whose READMEs keep their figures with their dates;
the Miller OTA's `sky130_passive_sweep`; data_run.py's `run` and its helpers;
session_cache.py's ranks, `spread` and `alone`; local_pool.py's sweep half; and
the Python baselines' in-process tests and `_pool_inputs`, their
`_actions_test`s and unit test kept (the lead's decision 13). The sweep's test
cases are the macro's or the renderer's, each held to what the Python recorded
before it went (ledare/sweep/in_process_tests.rs, whose records and tables are
its data in ledare/sweep/in_process_testdata with how they were recorded, and
the fixture sweeps of framework_tests/private/sweeps and ledare/tests), or
deleted with what they tested, the runner's workers and shared sessions;
docs/sweeps.md is `ledare_sweep`'s alone (specs.md, "Sweeps run the block's own
spec, through layout, as Bazel targets, ..."). Where it departs from the step as
written: the three block tests read Bazel targets, the double tail's coupling
its check after layout, and the OTA's plain pair and the Miller OTA's
sensitivity circuit spec checks of their own, whose program of the block under
test the test gives (`rules_for_tests.spec_check_report`'s `dut_module`;
specs.md, "A spec of data's tests run as a spec check's targets alone, ..."),
the sensitivity tool now that program, of the block's own extraction; clearing a
required field that the variant sets again needed no change, as clearing the
field's own unset fields is that (sweeps.md, "The variants"); a descendant
deeper than a child is a stated limit, with a hand-written chain of variants
(sweeps.md, "Children"); session_cache.py's `share` stays, within a test's
process, as the tests that call it share no process with another; the
StrongARM's and the current DAC's characterization tools take a `ledare_sweep`'s
variant's parameters, GDS and extracted netlist beside its record, or a saved
in-process sweep's directory as before; the datasheet renders a `ledare_sweep`'s
record's variant, whose spec reports name the variant's own target; a variant
without layout has a sign-off table without the layout's lines (specs.md, "A
sweep of Bazel targets without layout, ..."); and the comments of the parameter
and requirement files that cite a deleted sweep file stay, as an edit of them
reruns their blocks' merges.

Step 4's second part landed on 2026-12-03: `ledare/signoff/local_pool.py`,
`ledare/spec/stages.py`, their tests (`local_pool_test.py`, `stages_test.py`)
and testdata fixtures, `ledare/spec/preparation.py`'s `merge` and `_merge_tool`
(with `preparation_test.py`, whose standalone dual-model-set two-stage case and
exit-status checks moved to `ledare/spec/merge/merge_test.py`),
`ledare/spec/recorded_plans.py`'s `planning`, and
`ledare/spec/runner_extension.rs`'s sweep-only `Runner` methods (`gather`,
`advance`, `extract`, `report`) are deleted. `combined_test.py` and
`ledare/spec/merge/copy_test.py` invoke `//ledare/spec/merge:preparation_merge`
directly; `data_run.py` calls `kernel.execute` directly;
`reading_measuring_imports_found_test` depends on
`//ledare/spec/measurements/framework:sessions` in place of
`//ledare/spec:stages`; and `ledare/spec/merge/main.rs`'s comment drops
`preparation.merge` keeping its line count, leaving the `preparation_merge`
binary byte-for-byte identical. Where it departs from the step as written:
`ledare/sim/session_cache.py` stays, marked `testonly = True` with its
implementation untouched, for the three in-process tests that share sessions
(`conformance_test.py`, `stress_subcircuits_test.py`, and
`monte_carlo_test.py`), rather than duplicating multi-threaded single-flight
memoization into each test or colliding with
[arrow_waveforms.md](arrow_waveforms.md)'s step 3, which adapts
`session_cache.py` for directory-backed session results. Its gate: `pool_gate`
found 0 differences across 1,320 pools, 3,515 stages, and 13,099 requests, with
only `Rustc` on `//ledare/spec/merge:preparation_merge` (producing the
byte-identical binary) in the pass-2 execution log and zero `LedareSimulate` or
pool actions (and a 0-byte execution log on a repeat pass); `aquery` on
`//blocks/inverter:all` was unchanged; all 24 sign-off fixture targets' 53
reading `.binpb` files and 22 `.readings.*` recordings matched `main`
byte-for-byte; all 56 `tests(rdeps(//..., //ledare/sim:kernel_lib))` passed; all
150 `data_run.answered_alone` responses across the 6 block bench tests matched
their before-change SHA-256s byte-for-byte; and the three session-sharing tests
simulated each distinct shared request once (0 duplicate `kernel.execute`
calls).

Gate M passed on 2026-12-03 (blocks.md, "A sweep's targets are `testonly`,
..."), by framework_tests/downstream_sweep/check.sh, run by hand: it makes a
module from project_template/ as the template's quick start does, its files as
they are, with Ledare by a `local_path_override` to the checkout in place of the
`git_override`, the one step of the quick start that changes, and with the
fixture's packages, `gates`, a copy of the inverter on gf180mcuD, and `explore`,
which sweeps it, a 2 x 2 grid of its widths, its area and delay tests alone; and
builds them in a temporary directory with an output base of its own, which it
expunges. The block's 28 tests pass, its spec, sign-off, DRC and LVS among them;
the sweep builds with `--keep_going`; its reader's table, from the build's event
file, has each variant with its size, DRC 0, LVS `ok` and the spec's columns,
`wn1p2um_wp3p0um  3.5x8.1  0  ok ... 58.4ps / 65.6ps`; and the module's `//...`
builds. The module needs no line beyond the template's: its `.bazelrc` and its
MODULE.bazel, which since this proposal was written register the LLVM toolchain
and Python 3.12 as the default, as copied; and ledare.bzl's load visibility is
public. The first build took 7 minutes, building Ledare's tools under
external/ledare+/; a run after, about a minute, mostly from the disk cache.
Where it departs from the gate as written: the sweep of the module's at the
package path and name of Ledare's //ledare/tests/estimates_test:parent_swept,
placing that sweep's child variant, is refused by `placements`' check of its
caller's repository when the file loads, not by the comparison of the sweeps'
whole labels at analysis (`_swept_children`), which no module that uses Ledare
can reach, which the lead accepted on 2026-12-03 as the gate. Since step 1's
first part, `ledare_sweep`'s `children` makes a variant of the child that it
names, which its own variant places, rather than placing that child; so a
module's sweep can write the placement only with `rules_for_tests.sweep`'s
`placements`, the test-only means of Ledare's own tests, which
`_of_ledare_tests` refuses outside //ledare/tests/ of Ledare's repository,
naming the module's sweep, @@//ledare/tests/estimates_test:parent_swept, and
"the packages of Ledare's own tests alone (//ledare/tests/ in Ledare's
repository)". And the script's second case, a public `ledare_sweep` there whose
`children` names that child variant, is refused at analysis by the visibility of
Ledare's test targets, "target
'@@ledare+//ledare/tests/estimates_test:parent_swept_own_child_resistor-' is not
visible from ...", and, with them made visible in a trial, by the check of a
variant's block, `_swept_base`, which refuses any sweep's variant, wherever the
sweep is: "its block, ..., is a variant that the sweep
@@ledare+//ledare/tests/estimates_test:parent_swept made, which no variant can
be a variant of". The repository comparison guards placements within one
repository; no public fixture was added to reach `_swept_base` past the
visibility, as that would test that check, not the repository's.

The lead's decisions of 2026-12-01, which this proposal takes as given:

1. **Sweeps become Bazel targets,** declared in packages of the user's own that
   needn't be committed, so that they share the build's infrastructure and can
   run on remote execution (RBE).
2. **Sessions are keyed by their request's content, not by their pool's path,**
   so that an identical session is shared across variants, blocks and branches,
   in the local cache and a remote one. Rerunning every simulation once is
   accepted.
3. **Tests that simulate in their own process stay in process for now:** the
   bench tests, the characterization scripts, the measurement types' tests on
   fixtures of their own (measured.py), and the deck and conformance tests. The
   in-process path is trimmed to what they need once sweeps no longer use it,
   and revisited once Bazel sweeps exist.
4. **Ledare is a Bazel module that other projects use,** which may have no
   git-ignored `scratch/` folder: that is this repository's convention, not
   Ledare's. No rule, macro, visibility, tool or check of Ledare's names a
   package for sweeps. A setting that this proposal needs is a line of
   [project_template/.bazelrc](../../../project_template/.bazelrc), the settings
   that a project adopting Ledare takes, which this MR adds, each marked
   required, without which Ledare's module doesn't load, or optional, which
   Ledare works without, at worst without a sharing. This MR records the
   principle as a decision ([decisions.md](../../internal/decisions.md), "Ledare
   is a Bazel module that other projects use, so none of its tools, ...";
   blocks.md, "All blocks"). That a module outside this repository can use
   Ledare at all waits on its packaging
   ([What this leaves open](#what-this-leaves-open)); until a downstream fixture
   module builds a sweep, no step claims it.

And the lead's decision of 2026-12-01 on this proposal's Decision 9, which it
records as decided:

5. **A variant states its pools' number of stages where its block's isn't
   Ledare's default, as it states `has_layout`, and its analysis checks the
   count against its block's provider,** failing with the block's count and what
   to state. The macro declares each stage with ordinary labels and transitions;
   no setting is required of an adopting project. *Why:* the alternative, the
   stages walked at analysis through the block's provider, needs Bazel's dormant
   dependencies, `--experimental_dormant_deps`, a flag that every project that
   uses Ledare would have to set, and Bazel's compatibility policy lets an
   experimental API change or go in any release. *Rejected:* that walk, with its
   cost ([Not chosen](#not-chosen)); padding to a cap, which covers no block
   past it.

And the lead's decisions of 2026-12-02 on this proposal's Decisions 1 to 8,
which it records as decided ([Decisions for the lead](#decisions-for-the-lead)
keeps each one's options):

06. **Decision 1: a session is keyed by its request through a configuration per
    pool stage, stage-independent directories in a solver target of Ledare's,
    and path mapping (B).**
07. **Decision 2: forwarding rules on the kernel and the model copies keep the
    stage's setting out of the exec configuration,** with no line required of a
    module's `.bazelrc`.
08. **Decision 3: both path-mapping lines in this repository's `.bazelrc`, at
    step 2, and in project_template/.bazelrc commented out,** as they act on an
    adopting project's own actions too.
09. **Decision 4: a sweep's variant is a sweep's by its `sweep`, which
    `ledare_sweep` alone assigns:** it may set any field of the block's
    parameters, and only its own sweep's variants place it, checked on its
    provider at every edge.
10. **Decision 5: the sign-off checks' fixture tests that simulate pools in
    process move onto the pool rules, and local_pool.py and stages.py are then
    deleted,** at step 4, where this proposal leaned to keeping them as tests'
    code.
11. **Decision 6: a sweep without layout, `layout = False`,** whose spec pools
    plan without the layout's cells and whose variants have a circuit-only
    sign-off target, at step 1.
12. **Decision 7: the spec classes as data are a proposal of their own, with
    conditions.py, which step 5 of this one writes,** so that it isn't
    forgotten.
13. **Decision 8: the Python baselines' `_actions_test`s stay,** as goldens of
    the sign-off readings.

## What

- **A sweep is a package of the user's.** Its BUILD file calls `ledare_sweep`,
  which makes a `ledare_variant` of the block for each variant, a target of each
  report, a suite of those, and a table of them. `bazel build` checks every
  variant through layout, DRC, LVS and post-layout simulation, as the block's
  own checks do, because they are the block's own checks, each report whatever
  another's fails. A sweep's variant is placed by no block, and by no variant
  but its own sweep's, wherever their package is; only `ledare_sweep` makes a
  variant a sweep's.
- **A session is keyed by its request.** Each pool's stage is solved by one
  target in a fixed package of Ledare's, built in a configuration that names the
  stage, whose solver actions use Bazel's path mapping. Every pool's and every
  stage's solver action for a request then has the same paths, so the same key:
  the request's bytes, the models, the kernel and its environment. A session
  that one block's check simulated is a cache hit for every variant, block,
  stage and branch that asks for it again, locally and remotely. A pool has the
  stages that its schedule declares, any number; a variant states its block's
  where it isn't Ledare's default, checked at analysis (the lead's decision 5).
- **The in-process sweep goes:** local_pool.py's sweep half, data_run.py's
  `run`, preparation.py's `merge`, the parts of ledare/sweep that check a
  variant in process, and the 148 `<target>_sweep` binaries. What stays of
  ledare/sweep is its table.
- **The in-process path that tests use stays, trimmed** to what they call.

## Why

- **One implementation, by construction.** A sweep's variant is a target whose
  actions are the block's own; no Python sequences a pool beside simulation.bzl,
  and no test is needed to hold a sweep's numbers to the build's. No test does
  today: the one that sweeps.md cites for it (sweeps.md:394-401,
  `//blocks/ota:ota_sweep_data_test`) checks what tests read of the layout and a
  changed limit (blocks/ota/ota_sweep_data_test.py:76-149).
- **The build's infrastructure:** its caches, across runs, branches and
  machines; remote execution; its scheduling and its failure reports; its views
  of a target (the sign-off, parameters and spec views), which a variant has
  already.
- **Sessions shared by content** spare the simulations that variants, blocks,
  stages and branches repeat. In the prototype's four variants of the inverter,
  55 of 320 sessions repeat another variant's, and 135 the block's own build's
  ([The prototype](#the-prototype)). In this repository's current pools, 11,026
  solver actions are about 9,392 distinct sessions, an estimate that step 2
  counts by their actions' keys
  ([What reruns once](#sessions-keyed-by-their-requests)).

## How a sweep is used

### A sweep is a BUILD file

A block author or an agent writes a package of their own: any package, for
instance a git-ignored one, as this repository's `scratch/` is. Here
`scratch/sweeps/inverter/BUILD.bazel`:

```starlark
load("//ledare/sweep:sweep.bzl", "grid", "ledare_sweep")

# The inverter's widths on gf180mcuD: a 4 x 2 grid of NMOS and PMOS
# widths, each variant checked through layout as the block is.
ledare_sweep(
    name = "widths",
    block = "//blocks/inverter",
    pdk = "gf180mcuD",
    variants = grid(
        wn = [{"um": 1.0}, {"um": 1.2}, {"um": 1.4}, {"um": 1.6}],
        wp = [{"um": 2.5}, {"um": 3.0}],
    ),
)
```

From another module, once Ledare is packaged as one, the load names Ledare's
module, this repository's, `ledare`: `@ledare//ledare/sweep:sweep.bzl`. `grid`
makes every combination of its axes, each variant named by its fields and
values, a quantity's unit with its number (`wn1p2um_wp3p0um`), so that
`grid(wn = [{"um": 1}, {"nm": 1}])` is two variants, `wn1um` and `wn1nm`, where
the rewrite's names, without units, made one of them silently. Two values that
would still name one variant, as `1` and `"1"`, fail when the BUILD file loads,
naming both. `variants` takes a dict too: a name for each variant, and the
fields that it changes over the block's parameters on the PDK, as
`ledare_variant`'s `parameters` merge (schematics.md, "A variant states its
parameters as what differs from its block's, ..."):

```starlark
load("//ledare/sweep:sweep.bzl", "ledare_sweep")

# The OTA's input pair and tail on gf180mcuD, without Ledare's estimate of
# the diffusion's stress, which its extracted fingers take on gf180mcuD.
ledare_sweep(
    name = "pair",
    block = "//blocks/ota",
    pdk = "gf180mcuD",
    variants = {
        "base": {},
        "wide_pair": {"input": {"w": {"um": 16}, "fingers": 8}},
        "long_pair": {"input": {"l": {"um": 3}}},
        "tail_3": {"tail_ratio": 3},
    },
    tests = ["test_offset", "test_frequency_response", "test_area"],
    declined_estimates = {"estimated_diffusion_stress": "what it moves of the offset"},
)
```

The second example needs step 1: today a variant outside its block's package may
set only the fields that the block exposes (`(ledare.variant) = true`), which
the OTA has none of, and the inverter three
(blocks/inverter/inverter.proto:21-43); a sweep's variants may set any field
(Decision 4).

### Running it

```sh
# Every variant, through layout: `widths` is a suite of one target a
# report, which Bazel analyses and builds apart; --keep_going so that one
# report's failure, at analysis or after, leaves the others.
bazel build --keep_going --build_event_json_file=/tmp/widths.json \
  //scratch/sweeps/inverter:widths //scratch/sweeps/inverter:widths_manifest

# The table: of what built, and each failure in its variant's row, read
# from the sweep's own targets, which its manifest lists.
bazel run //scratch/sweeps/inverter:widths_table -- --events=/tmp/widths.json \
  --manifest=$PWD/bazel-bin/scratch/sweeps/inverter/widths_manifest.txt

# Or, where every variant built, the table as a build output.
bazel build //scratch/sweeps/inverter:widths_all
```

On RBE, the same commands with the module's remote configuration, once one
exists. None is configured here; [RBE](#rbe) lists what stands in the way. Bazel
schedules the work: `--jobs` bounds it, as for any build, and no sweep flag
does. A variant runs its actions as the block's do, one CPU each.

### Reading it

- **The table** is what the reader writes, or `widths_all.txt` in `bazel-bin`: a
  row for each variant, its layout's size, DRC, LVS, symmetry, matching,
  electromigration, `signoff` and `volts` columns, and each expectation's worst
  value before and after layout, as `sweep.table` writes it today
  (ledare/sweep/sweep.py:1682). A check that failed to build shows in its column
  as today's sweep shows a check that couldn't measure, or a spec check among
  the spec errors under the table, its words in the record, and the variant's
  other columns stand; a variant that failed to analyse is a row of its error,
  naming the target that failed it.
- **The record** is the table's `.txtpb`, a `ledare.SweepReport` with every
  measurement at every condition, as today's `report.txtpb`, which
  `//ledare/spec:datasheet -- --sweep-variant <name>` renders.
- **Each variant's own reports** are its targets', under
  `bazel-bin/<package>/widths_<variant>_gf180mcuD_*`: the spec reports
  (`_report_0.txtpb`, `_postlayout_report_0.txtpb`), the GDS (`_gds`), DRC, LVS,
  extraction and every sign-off check's report.
- **Each variant's views** are its manual targets, as a block's:
  `bazel build //scratch/sweeps/inverter:widths_wn1p2um_wp3p0um_gf180mcuD_signoff_view`,
  `_parameters_view`, `_spec_view`, `_render`.
- **Its parameters,** to adopt, are `widths_<variant>_gf180mcuD_parameters`, and
  the variant's dict in the BUILD file is what differs from the block's.

### How an agent iterates

1. Write the package's BUILD file: a grid, or variants by name.
2. `bazel build --keep_going` it, and run its table.
3. Read the table, and the record where a figure needs its conditions.
4. Edit the BUILD file: narrow the grid, add variants near the best, drop the
   failures. Build again: the variants that stayed are cached whole, and a new
   variant simulates only the sessions that no variant, block, stage or branch
   simulated before.

A sweep's package is the agent's: it can hold several sweeps, each a
`ledare_sweep`, and a generator script of the agent's own that writes the BUILD
file, as an optimizer writes its next population.

### Today's features, and what replaces each

| Today (docs/sweeps.md, ledare/sweep) | As Bazel targets |
| -- | -- |
| A sweep file's `variants`, and `axes`, each value a variant's part (sweep.py:141-187) | `variants`, a dict, or `grid(...)` |
| `clear`: a field of the base cleared before a variant merges, a singular one too (sweep.py:205-217) | `ledare_variant` gains `clear`, the fields that `//ledare/params:merge_parameters` clears before it merges the variant's file and dict (step 1); its dicts can't unset a singular field (schematics.md:847-873, "no value unsets a field") |
| `tests`, `--tests`: the tests that a variant runs, selected before planning | `tests = [...]` on the macro, which its variants' spec checks plan alone: the runner gains `--test`, which selects them before planning, as `ledare.spec._runner`'s constructor does (ledare/spec/runner_extension.rs:300-324) |
| `--spec=`: another spec of data | `verification = "<label of a ledare_verification>"` on the macro: `ledare_variant` gains it |
| The sweep file's `declined_estimates` and `estimate_overrides`, over the block's (`taken`, sweep.py:429-474) | the macro's, given to each variant with a reason that names the sweep, over the block's own, which a variant doesn't inherit today (ledare/ledare.bzl:5028-5031): `ledare_variant` gains `inherit_estimates`, which passes the block's extraction's files of what it takes of Ledare's estimates (`name_exceptions_extract`: the names and figures that the simulations read, of each kind, and the reasons that the tests and tables read), from its LedareBlockInfo at analysis, in place of the variant's own, as the macro can't read them when BUILD files load, and a variant has an extraction of its own whose files are empty where it names no exceptions; the sweep's own declines and overrides, which the macro states, then need files of their own beside them (proposals/done/symbolic_block_macros.md, step 7) |
| The block's `transient_figure` entries from its exceptions file for `volts` (extracted `transient_figures.binpb`, `--transient-figures`) | the same: `ledare_variant`'s `inherit_estimates` takes the block's extracted transient figures too, accounting for target-scoped entries in shared exceptions files |
| A variant that changes a child's field, placing a cell that no target declares, drawn in process (`undeclared`) | the macro makes a `ledare_variant` of the child at those fields and gives the parent's variant it as that child: `ledare_variant` gains `children`; nothing is undeclared, and the record names each child variant |
| The table (`sweep.table`) | the reader, `<name>_table`, over the build's events, and the all-success action, `<name>_all`: both assemble a `SweepReport` from the variants' reports and call the same function |
| The record, rewritten as each variant finishes (sweeps.md:330-331) | each variant's reports land in `bazel-bin` as it finishes, and the event file grows as the build goes; the table is the reader's at the end, or of the event file at any point, run from `bazel-bin` while the build holds the server. A record that rewrites itself is lost |
| `--out`: the output directory, `scratch/sweeps/<block>_<file>/` by default, locked by its run | `bazel-bin/<package>`, which Bazel's lock guards; the reader's `--table` and `--record` write where the caller says |
| `schematic_only` | `layout = False` (Decision 6) |
| A variant's error, recorded, the others checked (`report.error`) | `--keep_going` over the suite's targets, one a report, so that a report whose analysis or build fails stops no other; the reader takes every report that the event file says built, and each failure into the report whose own target's events name it as a root cause, as its check's error in its own column, the variant's other columns standing (`error`, an LVS report's `result`, a spec or sign-off report's `errors`, or, for a report with no such field, as DRC's and symmetry's, the record's `check_errors`), as sweep.py's `_failed` records a check that couldn't measure (sweep.py:1043-1052); the analysis failure of one of the variant's own targets is the variant's error, once |
| The hot carrier check's pool failing alone (`Written.channels_failure`, ledare/signoff/local_pool.py:252-266) | by construction: that pool is a target of its own, and its failure fails the hot carrier report alone, which the reader records |
| `--jobs`, `--workers`, retries of dead workers | Bazel's `--jobs` and its scheduling; RBE |
| Sessions shared within a run (session_cache.py) | sessions keyed by their requests, shared across runs, variants, blocks, stages, branches and machines |
| The dut's `cases=False` (sweep.py:591) | the build's: a variant's report records the determinism and places cases, as the block's does |
| No `unsimulated` (runner_extension.rs:357) | the variant's `unsimulated`, the build's policy: a sweep that leaves out Monte Carlo says so on the macro |
| `--max-conditions`, a fixture's recording's first conditions (local_pool.py:295-388) | not a sweep's: the sign-off fixtures' (Decision 5) |
| The Miller OTA's `sky130_passive_sweep`, which runs `sweep.main` with a PDK whose descriptor puts a passive corner in place of the typical one, and writes that descriptor beside the record as its provenance (blocks/miller_ota/sky130_passive_sweep.py:60-110) | the block's tests now name the passive corners (specs.md:1057, "A test names the passive corners at which it measures, ..."; blocks.md, "The Miller OTA's AC and slewing tests name all five passive corners, ..."), which landed before step 3; the tool goes with the in-process sweep |

## How it works

### What the macro expands to

For each variant, a variant of the block, as `ledare_values` and
`ledare_variant` make one:
`ledare_values(name = "values_<sweep>_<variant>", block = block, kind = "parameters", values = {pdk: json.encode(...)})`
writes the variant's values to a file, which
`ledare_variant(name = "<sweep>_<variant>", block = block, parameters_files = {pdk: ":values_<sweep>_<variant>_" + pdk}, ...)`
names (proposals/done/symbolic_block_macros.md, step 2, which took the dicts
from the block macros). The public `ledare_values` checks what a variant states
as a variant's merge does, so that outside the block's package it refuses a
field that the block doesn't expose (ledare/values.bzl), before the variant's
merge could let a sweep's variant set it ([Running it](#running-it)): the
sweep's own, private, construction carries the sweep's authorized exposure into
the values' writer, as it does into the merge, rather than calling it as shown.
The variant makes its parameters and requirements on the PDK, its block
forwarded with them, and every check of the block at it (`_block_checks` in
ledare/ledare.bzl): the schematic's circuit, the layout, fill, DRC, LVS,
extraction, the spec checks' pools and reports before and after layout, every
sign-off pool and report, the tables' and views' targets. In the prototype, one
variant of the inverter declares about 155 targets, 27 of them tests; a table of
200 variants configures about 37 a variant. A child variant, where a variant
changes a child, is another variant of the child, in the same package.

A sweep's variant is a sweep's by its `sweep`, the label of the `ledare_sweep`
that made it, which does three things, wherever the package is:

- **The variant may set any field** of the block's parameters, where another
  variant outside its block's package may set only the exposed ones.

- **Only its own sweep's variants place it.** Its LedareBlockInfo carries
  `sweep`, which an alias forwards as it forwards every provider and can't
  remove, and every edge that builds a block on another checks it, naming the
  variant and its sweep:

  - **children:** a sweep's variant is a child only of a variant of the same
    sweep, as the macro makes a parent's variant that places a child's variant;
    every rule that takes `children` (`_block`, ledare/ledare.bzl:2562, the
    others at :759 and ledare/schematic/procedural/script.bzl:443) refuses a
    child whose `sweep` is set and isn't its own;
  - **a variant's base (`block`):** no variant is a variant of a sweep's, as the
    macro makes each variant of the block itself. Every rule that reads a
    variant's base refuses one whose LedareBlockInfo has `sweep`: `_block`, and
    `_variant_block` (ledare/ledare.bzl:544-580), the check of the base's spec,
    processes and layout of which its docstring says "Each rule that builds a
    variant's files from its block calls this first", which `_block_parameters`,
    `_block_requirements` and `_block_proto_binary` call. So a variant's targets
    built directly, as its `name_<pdk>_parameters`, which reads its base and not
    the variant's `name`, are refused too, where the review built one past a
    guard in `_block` alone. Its `name_measurement_types` depends on the base's
    measurement types' library, the block's own code, which carries no
    LedareBlockInfo;
  - **every other dependency:** every target that the sweep declares is
    `testonly`, so Bazel refuses it to every target that isn't, through any
    attribute at any depth: a block's code, its verification, a variant's
    parameters and values' files, and a file that a rule generates of a sweep's.
    `ledare_block` and `ledare_variant` take no `testonly`. The checks above are
    of the edges between sweeps, whose `testonly` targets may depend on each
    other. An aspect that followed a block's inputs, `_swept`, did this at steps
    0 and 1 until four reviews kept finding inputs that it didn't follow
    (decisions/blocks.md, "A sweep's targets are `testonly`, ...").

  Visibility isn't the guard: the review aliased a sweep's private library in
  its own package, made the alias public and built a public variant on it. The
  prototype's edge toy refuses that, and every other edge, through aliases,
  libraries and `data`, while a sweep's own parent variant places its child
  variant ([The prototype](#the-prototype)). The variant's name, its reports and
  its views stay addressable by name, as any variant's.

- **Its tests are tagged `manual`,** so that `bazel test //...` and other
  wildcards skip them, where the prototype's four variants put 108 tests into
  `tests(:all)` (60 `_reading_test`, 24 `py_test`, 12 `no_dependency_test`, 4
  each of `no_judging_test`, `_bench_scenes_test` and
  `signoff_table_consistency_test`); each runs by its label.

**Who assigns membership: `ledare_sweep` alone, with its own label.** The review
found the previous revision's public `ledare_variant(sweep = ...)` let any
consumer claim a sweep's label, and so place its variants. So the public
`ledare_variant` takes no `sweep`; both it and `ledare_sweep` call a private
constructor in ledare.bzl, `_variant`, which only ledare.bzl's own code can
call, and `ledare_sweep` passes the label that it is declared at,
`native.package_relative_label(name)`, its repository and package included;
ledare/sweep/sweep.bzl re-exports `ledare_sweep` and `grid` for any package to
load. That is how Ledare keeps a rule's attribute to its macros already: a rule
or function whose name starts with `_`, as `_block`, is private to its `.bzl`
file, and a provider whose file only Ledare's packages can load, as
LedareBlockInfo's (ledare/block_info.bzl:14, `visibility(["//ledare/..."])`,
which ledare.bzl loads but doesn't re-export), can't be built or read outside
them. Every way to forge membership that the revision found, and how each is
refused, all of which the edge toy shows:

| Way | Refused by |
| -- | -- |
| `ledare_variant(sweep = ...)` naming another sweep's label, the review's | the public macro takes no `sweep`: "unexpected keyword argument" when the BUILD file loads |
| Loading the constructor, or `_block` | a name that starts with `_` is private: "symbol '\_variant' is private and cannot be imported" |
| A rule of the user's that returns LedareBlockInfo with a sweep's label | the provider's file is loadable from `//ledare/...` alone: "is not visible for loading" |
| A `ledare_sweep` of the same name in another package | its label is its own package's, so the other sweep's variants are refused as any other's |
| A sweep of the same package path and name in another module | its label holds its repository's name, so the labels differ: refused at analysis, where the toy of the revision before, which compared package and name alone, let it through (the review) |
| Two sweeps of one label in one package | a package holds one target of a name: the second `ledare_sweep` fails when the file loads |
| A `ledare_sweep` whose variant names another sweep's variant as a child | that variant is this sweep's, so the child is refused at analysis |

What a rule of the user's can still do is drop the provider rather than forge
it: forward a variant's code, its PyInfo alone. That carries no LedareBlockInfo,
so the target can be no child and no base, and the code that it carries is the
block's own, which a variant forwards unchanged (`_forwarded`, :2266-2299); and
the rule's target, which depends on a sweep's, must be `testonly` too, so no
block or variant can depend on it. Membership is what the checks between sweeps
read; a target of no sweep's can't depend on a sweep's target at all.

What one variant runs, measured on the inverter on gf180mcuD (170 actions, 9.7 s
of action time): 80 `LedareSimulate`, 18 `LedareMeasurementCalls`, 13
`LedarePlan` and 13 `LedareMerge`, 12 `LedareMeasurementCompile`, 2 each of
`LedareBlockUnderTest`, `LedareRunnerPlan`, `LedareRunnerAdvance`,
`LedareRunnerExtract`, `LedareRunnerCollect` and `LedareRunnerReport`, and one
each of its parameters, requirements, schematic, stick front end and expansion,
layout, fill, reference netlist, DRC and its adapter, LVS, extraction, matching,
symmetry readings and report, pool readings, electromigration, voltage and
sign-off reports.

And the sweep's own targets:

- **`<name>_<variant>_<check>_entry`, one a report,** whose default output is
  that report, the table's entry in the variant's row and the check's column. It
  is a test, whose run passes where its report built, only so that a suite can
  name it.
- **`<name>`, a `test_suite` of the entries,** which Bazel expands, when it
  parses the command's target patterns, into one top-level target a report
  (`--expand_test_suites`, on by default), for `bazel build` as for
  `bazel test`. So each report is analysed and built apart, and the build's
  events name each one's own root causes: under `--keep_going`, a report whose
  analysis or build fails stops no other. The rewrite's one target of every
  report built none when one variant failed to analyse, as a target whose
  dependency fails to analyse fails whole; and its revision's one target a
  variant named a variant's causes together, so that the reader couldn't tell
  which report each had stopped (the review).
- **`<name>_all`,** the table as an action over every report, which builds where
  every report did.
- **`<name>_table`,** the reader, a binary that depends on no report.

*Note (PDK packages, step 2):* A block's PDK-listed sign-off checks now live in
one target, `<block>_<pdk>_signoff_reports`, and a sweep's sign-off entries
(`<name>_<variant>+<key>_entry` and `<name>_<variant>+_runs_entry`) project each
key's run's report from its provider rather than analysing each report as a
separate target; separately, `<name>_pdk_entry` emits the sweep's PDK metadata
(`SweepPdk`) and optional block transient figures rather than a check report.
Under `--keep_going`, the per-report isolation guarantee narrows to each
failure's scope: a failing run action or a fault the sign-off rule finds in one
check (`LedareSignoffFault`) fails that run's keys' entries alone; a
prerequisite's failure fails what reads it; a variant's exceptions' failure
fails its sign-off whole; and an analysis failure of `ledare_pdk` or one of a
PDK's tool targets fails every report on the PDK, while `<name>_table`
(depending on no `PdkInfo`) still renders the table with each failed sign-off
key named by itself. See [specs.md](../../internal/decisions/specs.md#sweeps),
"Sweeps run the block's own spec, through layout, as Bazel targets: ..." and "A
sweep's entries of the sign-off are one for each key ...".

### The table

`<name>_all` and the reader write the table by one program, in Rust since step
3's first part (ledare/sweep/sweep_table.rs), which assembles a `SweepReport`
from the variants' reports and renders it as sweep.py's `table` does, to the
byte (render.rs); that Python renderer stays only for the in-process sweep, and
goes with it. The spec reports are read as text (`_report_0.txtpb`, a sharded
check's shards merged as `reading.merge` merges them), the others as binary. The
reader runs it on a build's event file (`--build_event_json_file`), by each
entry's own events. Which targets are the sweep's, it takes from the sweep's own
list, `<name>_manifest`, which the macro writes and the reader's arguments name:
each entry's label, its variant and its check, and each variant's own targets,
its `name`, its code without its layout's, its parameters and its requirements.
It takes those labels and no other, so that another sweep's entries in the same
event file are none of its, where the revision before read them by their names'
prefix, and a sweep `single` read `single_other`'s variant `bad` as its own
`other_bad` (the review).

- **An entry that built:** its report, the file of its default output group.
- **An entry whose build failed:** its root causes, which its `targetCompleted`
  event names as its children, the failed actions that it waited on: its
  report's own, or a target's that names no variant, as a pool's shared solver
  stage. Their words go into its report and no other. So a failed solver stage
  that two variants share is in each of their reports that waited on it, though
  its action's label is the solver target's, which names neither, and two stages
  that a variant's two reports wait on are each in its own column.
- **An entry whose analysis failed:** its `targetConfigured` event is `aborted`
  (`ANALYSIS_FAILURE`) and names the target that failed it, whose own `aborted`
  event has the words, which go into its report. Bazel may send an entry's abort
  twice, once without the target; the reader takes the target from whichever
  names it.
- **The analysis failure of one of a variant's own targets,** which every entry
  of the variant names, is the variant's error, once, and in no column. Any
  other cause is its entry's report's, though it be the variant's one entry, as
  in a sweep without layout, whose spec check before layout is its only report,
  and whose failed action the revision before made the variant's error (the
  review).
- **Where a check's failure goes:** into its own report, which its column reads:
  a report's `error` (matching, electromigration, voltages); an LVS report's
  `result`, which makes its column `FAIL`; a repeated `errors`' new element, a
  spec report's test error or a sign-off report's reason, which the sign-off
  column shows as `error`; and for a report with no such field, DRC's and
  symmetry's, a field of the record that step 0 adds, `VariantReport`'s
  `check_errors`, from the check's field to its words, which `sweep.table` shows
  as `error` in that column and lists under the table. And the table takes a
  variant's layout from its layout's targets rather than from its DRC report
  being there, as `sweep.table` does today (sweep.py:1729), so that a failed DRC
  doesn't blank its size and its LVS. None of it is the variant's `error`, which
  hides the row: the revision before made a failed DRC or sign-off action the
  variant's error, and each row hid its successful checks (the review).
- **The words of a failed action** are what it wrote to its stderr. Bazel keeps
  that in a temporary file, which the next command deletes, so the reader takes
  them from the console's text in the event file's progress events, after the
  failure's own message, which the action's event holds, up to Bazel's next line
  of its own.

The prototype's reader, on a sweep of nine variants of the inverter: one
healthy; one whose LVS action fails; one whose DRC action fails; one whose
sign-off action fails; one whose LVS report fails to analyse; two whose spec
report before layout waits on a shared target, in another package, that fails,
standing for a solver stage that they share; one whose spec reports before and
after layout wait on two such targets, the review's case; and one every one of
whose reports waits on a target whose analysis fails, standing for the variant's
own. The build exits 1 and builds every report that it can. The table has the
healthy row whole; the LVS action's failure as its LVS report's `result`, with
the netgen stand-in's words, and the LVS analysis's as the other variant's; the
DRC action's failure as `error` in its DRC column, its words under "Check
errors", and the sign-off action's as `error` in its sign-off column, its words
in that report's `errors`; each row's other columns standing, the DRC row's LVS,
`em`, `signoff` and figures among them; the shared target's words,
`ngspice stopped: ...`, among the spec errors of both variants that share it;
the two-cause variant's two targets each in its own report, the spec before
layout's and the spec after layout's; and the last variant's analysis failure
once, as its error, in no column. And two sweeps of one package, `single` and
`single_other`, each of the spec check before layout alone and with a variant
`bad` whose one action fails, built in one build with the others: the reader of
each, by its manifest, has its own variants alone, and `bad`'s failure as its
spec report's, not the variant's. Its base row's DRC, LVS, `em`, `signoff` and
every expectation's column equal what the in-process sweep printed of the
inverter at its own parameters (26.4 µm², 64.5 ps / 72.7 ps, 169 fJ / 192 fJ,
...); its size and `volts` columns are blank, which the prototype leaves out.
The prototype's program stands in for `check_errors` and the table's layout
columns by rendering the check columns itself, with `sweep.table`'s helpers, and
listing the unheld words under the table. What the real program adds: the
layout's size from the variant's cells; the `volts` column, which counts the
pool checks' shortfalls by the tests' program (`PoolCheck.count`,
sweep.py:329-368); `check_errors` in the record and `sweep.table`; and the
estimates' legend.

### Sessions keyed by their requests

**The constraint.** A solver action is a `map_directory` template over a stage's
merged requests (ledare/spec/simulation.bzl:211-224, :256-283): its spawns read
`<pool>/requests_<n>/<digest>.binpb` and write
`<pool>/results_<n>/<digest>.binpb`, under the pool's package, its name and the
stage's number. Bazel's action key, and a remote cache's key, hold those paths,
so a request that two pools make, or one pool at two stages, is two actions
(specs.md, "The runner's pool is the Python pool's rounds, ...": "A solver
action's key holds its pool's paths, so another pool's actions can't share it").
The requests are known only at execution, so no action can be declared per
request at analysis.

**The options,** each tried on Bazel 9.3.3 where it could be:

- **A. Remote cache key scrubbing** (`--experimental_remote_scrubbing_config`),
  which rewrites arguments and omits inputs from the cache key. Tried: a toy
  pool in each of two packages, the solver's request omitted from the key and
  its path stripped from the arguments; the second pool's solver action for the
  request that the first had simulated ran again, as the output's path stays in
  the key, which scrubbing can't rewrite. And Bazel's help says: "Scrubbed
  actions are incompatible with remote execution, and will always be executed
  locally instead." Not chosen.
- **B. A configuration per pool stage, and path mapping (my leaning).** Each
  stage's sessions are solved by one target in a fixed package of Ledare's,
  `//ledare/sim/sessions:solve`, built in a configuration that a label flag,
  `which`, makes the stage's: each planning round is a target of the pool's own,
  declared by the macro for each stage ([How many stages](#how-many-stages)),
  and the stage's results are the solver target reached through a transition
  that sets `which` to the round's label. The solver target reads the round's
  requests through `which`, and the round is entered with `which` reset by an
  incoming transition, so that it is analysed once whoever asks. Inside the
  solver target, nothing names a stage: its directories are `requests` and
  `results` (and `mismatch_requests` and `mismatch_results`, the sessions with
  the models that deal mismatch); the stage's number stays on the pool's own
  targets and their edges. Its solver actions declare `supports-path-mapping`
  and pass every path as a `File` through `Args`, so that with path mapping on
  Bazel gives every pool's and every stage's spawn the same paths,
  `bazel-out/cfg/bin/ledare/sim/sessions/solve/requests/<digest>.binpb` and
  `.../results/<digest>.binpb`.
- **C. One store for every pool's stage `n`,** a target in a fixed package that
  merges every pool's requests of that stage. Its keys are content's, but every
  pool's stage `n` waits for every other's stage `n - 1`, and a block's build
  analyses every block's. Not chosen.
- **D. A solver action that caches by content itself,** looking a request up in
  a store of its own before it runs ngspice. A store outside Bazel: on RBE, a
  service that actions call. Not chosen: it leaves Bazel's caches for one of
  Ledare's own.
- **E. Iterated builds:** a driver that builds a stage, writes a target for each
  of its requests, named by its digest, in a fixed package, and builds those.
  Content-keyed and remote-executable, but a sweep's alone, as a block's build
  is one graph. Not chosen.

**What B proved in the prototype** (`scratch/ca`), the solver a `map_directory`
template as simulation.bzl's, its requests named by their content's SHA-256:

- **Across pools and stages:** pool `s0` asks for request "x" at its stage 0;
  pool `s1`, in another package, at its stage 1, after a stage 0 of its own.
  With path mapping, `s1`'s solver action for "x" was a disk-cache hit of `s0`'s
  (`--request=bazel-out/cfg/bin/scratch/ca/store/solve/requests/2d711642...`),
  and its own requests ran. With the stage's number in the solver target's
  directories, as the first rewrite had them, the review found that a stage-1
  pool ran again what a stage-0 pool had run.
- **Over 200 pools that share a request,** it ran once: 192 disk-cache hits and
  7 deduplicated in flight of 200 asks.
- **The tool built once.** A Starlark flag propagates into the exec
  configuration, so every pool's configuration rebuilt the solver's tool
  (`k8-opt-exec-ST-<hash>`); a forwarding rule whose incoming transition resets
  `which` builds it once, in plain `k8-opt-exec`, for every pool (`reset_tool`).
  The leaning puts one on the kernel and one on each model copy, the solver
  target's only inputs but its requests; the review found the kernel and the
  model copy each configured once across pools. The alternative is
  `--incompatible_exclude_starlark_flags_from_exec_config`, with
  `--experimental_propagate_custom_flag` for the flags that should reach exec
  (Bazel 9.3.3 deprecates
  `--experimental_exclude_starlark_flags_from_exec_config` for it): one line of
  a module's `.bazelrc`, but for every Starlark flag of every rule set that the
  module uses.
- **Without path mapping it still works:** the same packages built without the
  flag simulated every request, keyed by its configuration's paths
  (`bazel-out/k8-fastbuild-ST-<hash>/...`), and shared none. So a module without
  the setting gets correct sessions, per pool and stage, as today.
- **Path mapping needs a sandboxed or remote spawn.** With
  `--spawn_strategy=local`, the build failed: "ToySimulate spawn, which requires
  sandboxing due to path mapping, cannot be executed"; the default strategy,
  sandboxed, ran it, and the review found that an HTTP remote cache hit too.

**What the key holds:** the request's bytes (its file, at a path that its digest
names); the model tree that the session takes, the PDK's copy or the one that
deals mismatch, each file by its content at a mapped path; the kernel's closure,
the binary and its runfiles, ngspice, its launcher and its init file
(//ledare/sim:kernel_closure_test); the action's environment (`SINGLE_CPU_ENV`)
and its command line, whose paths are mapped; and the execution platform. Not
the pool, the stage, the block, the package or the configuration that named the
stage.

**Settings.** What a module's `.bazelrc` carries for this, which this repository
adds to its own at step 2, and which
[project_template/.bazelrc](../../../project_template/.bazelrc) carries
commented out, for an adopting project to choose, with what they buy and what
they cost:

```text
# Sessions keyed by their requests: path mapping, for the solver alone, so
# that no other action's output changes for it.
build --experimental_output_paths=strip
build --modify_execution_info=^(?!LedareSimulate$).*$=-supports-path-mapping
```

- **Without either line,** sessions are keyed by their stage's configuration:
  correct, simulated again in every pool and stage, as today. No rule can refuse
  it: a transition can't read `--experimental_*` options ("Cannot transition on
  --experimental\_\* or --incompatible\_\* options", tried).
- **With the first alone,** every action that declares `supports-path-mapping`
  maps its paths: in the four-variant graph, 3,674 action keys changed (2,057
  `CcAutoconfCheck`, 1,591 `Rustc`, 18 `Clippy` and 8 others), and a Rust tool's
  binary changed its bytes (`//ledare/params:merge_parameters`, rebuilt in 76 s:
  `ba1d5e2e...` without, `fec18c0c...` with), which reruns every action that it
  runs in, for any module that uses Rust or C++ rules that declare it.
- **With both,** the same 3,671 actions' local keys change, as execution info is
  in Bazel's action key, but not their cache keys: the tool's 152 Rust actions
  were disk-cache hits, in 2.4 s, and its bytes are the same. So the cost is a
  lookup each, once.
- **They act on the whole build.** In a module that adopts Ledare, the second
  line turns path mapping off for the module's own actions that opt into it, and
  its rule sets': the review's fresh module had an action of its own that opts
  in, whose output `bazel-out/cfg/bin/mapped.txt` the filter moved to
  `bazel-out/k8-fastbuild/bin/mapped.txt`, before any change of Ledare's solver.
  So the template comments both out, saying so, and that a project keeps its own
  mapped by adding their mnemonics to the second line's exception; this
  repository, whose actions the measurements above cover, sets both at step 2.
- **The flag is experimental** (Bazel issue 6526). Ledare pins its Bazel
  (`.bazelversion`), and step 2's test that two pools at two stages share a
  session runs in `bazel test //...`, so an upgrade that changes path mapping
  fails it, before the cache's sharing quietly ends. If Bazel drops or changes
  it, the sessions fall back to per-stage keys, correct and unshared, until a
  replacement: Bazel's path mapping by package, if it comes, or option C.

**What reruns once.** Every solver session, as every solver action's key
changes: the current tree's pools hold 11,026 request entries, which are about
9,392 distinct sessions (`scratch/in_process_audit/distinct_sessions.py`, over
`pool_gate list`'s listing and the cache's action results). That is an estimate:
it groups the entries by their request's SHA-256 and their model kind, where a
session's key is its whole action's (above), the models' and the kernel's bytes,
the environment and the command line too, which step 2 counts by the actions'
digests. The review found no practical collision in the grouping, and a request
that differed by a byte made another digest. Every one of the 9,392 has a
recorded run in this machine's disk cache: 7.23 h of execution as they ran, the
longest 71.5 s. And every action whose inputs move: each stage's copy of its
requests into the solver target (a new action each), each planning round after
the first, the runner's advances and extractions, and every readings and report
action of a pool, whose results' paths change. The cache can't time those for
the current tree, as its entries of their kinds hold many commits' runs. So step
2 measures the rollout's makespan itself: on an idle machine, at a stated
`--jobs`, a build of every pool's and every report's target at the step's
commit, after the base commit's build warmed the same output base, with
`--experimental_record_metrics_for_all_mnemonics` and an execution log, whose
wall time is the figure and whose per-mnemonic times say where it went. The
solver work alone is 7.23 h of CPU: about 14 minutes of 32 CPUs if nothing
waited.

### How many stages

A pool's schedule says how many result-dependent stages it has
(`simulation_stages = n`, any positive number, on `ledare_block` and
`ledare_variant`), and today a variant that states none takes its block's, at
analysis, from the block's LedareBlockInfo (ledare/ledare.bzl:2491). Today one
rule declares every stage's actions, so it reads the number when it needs it.
Here each stage is a configuration of the solver target, reached from a round of
the pool's own, so the macro declares the rounds when the BUILD file loads, and
a variant's BUILD file can't read its block's. The rewrite padded a variant's
spec pools to 4, the most that any block declares; the review showed a base of
five stages, whose variant would plan a fifth solve stage and a sixth round that
the padding never declares.

**Decided (the lead's decision 5): the variant states the count, as it states
`has_layout`.** A block states its schedule, as today. A variant whose block's
isn't Ledare's default, one stage, states it too, with the `simulation_stages`
that it has today: `simulation_stages = 5` for a block of five. The macro
declares the pool's rounds and stages by the count that the variant states, or
the default where it states none. Its `_block` rule, which reads its base's
LedareBlockInfo, checks the count against the base's schedule and fails, at
analysis, where they differ, naming the block, its count and what to state;
every round of the variant's pools reads the variant's own `name`, so none is
built past the check:

> //scratch/stages:wrong_v states `simulation_stages = 4` but its block,
> //scratch/stages:five, has 5 stages: state `simulation_stages = 5`, as a
> variant states `has_layout`

and, for one that states none, "states no schedule, so its pools have Ledare's
default, 1 stage, but its block, ..., has 5 stages: state ...". A variant of a
variant states the count of the variant, which is its block's. Each round is a
target of the pool's (`<pool>_plan_<n>`), the last the final one, and each
stage's results the solver target in the configuration that names its round
(`<pool>_results_<n>`): ordinary labels and transitions, which the reviewer
confirmed suffice where a rule validates the provider's count after its
dependencies are chosen, as only generating dependencies from a provider needs a
materializer. What a round reads that isn't the round's own, the block, the
PDK's files, the planner and the tools, is entered in the build's configuration,
as the solver target's tools are, so that the rounds share one analysis of each.

Two changes follow for variants. Today a variant's `simulation_stages` replace
its block's; under the decision they state the block's, which the check holds
them to, so a variant can no longer schedule its pools otherwise than its block,
which none of the repository's 38 variants does. And a variant of a block whose
schedule isn't the default states it: in this repository one,
`//blocks/strongarm:strongarm_four_tracks`, of the StrongARM's four stages,
which step 2 adds. Adding a stage to a block then breaks each variant of it in
every package until it says so, as adding a layout does.

**A sweep states the counts for the variants that it makes.**
`ledare_sweep(..., simulation_stages = 5)` states the swept block's count, which
the macro gives each variant that it makes of the block as its
`simulation_stages`. Where a variant changes a child's fields, the macro makes a
variant of the child (step 1), whose block the sweep names by the parent's
field, `children = {"load": "//blocks/inverter"}`, as no macro can read a
block's children when BUILD files load; the child's count is
`child_simulation_stages = {"load": 3}`, by the same field, which the macro
gives each variant of that child. A count that is missing or wrong fails each
such variant's analysis as any variant's does, naming the sweep and the argument
to state:

> //scratch/stages:deep_child_none_b_load states no schedule, so its pools have
> Ledare's default, 1 stage, but its block, //scratch/stages:three, has 3
> stages: state `child_simulation_stages = {"load": 3}`, on the sweep
> @@//scratch/stages:deep_child_none

`simulation_stages` is the macro's from step 0, which forwards it, and
`child_simulation_stages` with `children` at step 1; until step 2 the pools read
a schedule at analysis as today, so the arguments change nothing, and from step
2 they declare the stages.

**What the prototype showed** (`scratch/stages`, toy planning rounds and the
solver template of `scratch/ca`, with path mapping): a block of five solve
stages, a variant of it that states 5, and a variant of that variant that states
5 each ran six planning rounds, the last the final one, and five solver stages;
so did the variants of a sweep of it that states 5, and the variant of its
three-stage child that the sweep made, with `child_simulations` stating 3, ran
four and three. The variant's request at its stage 1, which the block's pool
asked at its stage 4, was a disk-cache hit of the block's; without path mapping,
it ran again. A variant that states 4 and one that states none failed at
analysis with the words above, as did a sweep that states no count for the
block, and one that states none for the child, each naming the sweep and its
argument. The solver's tool was configured once.

**What it costs at analysis.** This repository's pools, by `pool_gate list` at
`a150faf0e`: 1,147 pools, 3,030 planning rounds, of which 1,883 are solve stages
(539 of 476 spec pools, 451 of them of one stage, 3 of two, 6 of three and 16 of
four; 446 of 223 electromigration pools, 223 of 223 channel pools, and 675 of
225 symmetry pools), and 393 had any request. A toy of the same 1,147 pools,
each at its exact number of stages, 76 of the spec pools variants' of one-stage
blocks that state none, has 1,883 configurations of the solver target and 3,030
planning rounds, by `cquery`, and analysed in a new server, after one pool of
its own, in 1.9 to 2.0 s and 77 MB more retained heap, twice alike, configuring
10,973 targets: no padding, so no stage that no schedule declares, and no
setting of an adopting project's. Step 2 measures the real graph, both model
kinds included, and holds it under a stated bound.

### RBE

None is configured: this repository's `.bazelrc` names no remote executor, and
the only execution platform is the host's. What would stand in the way, found by
`bazel aquery` of the four-variant prototype's 36,230 actions and a build of one
variant under `--experimental_use_hermetic_linux_sandbox`:

- **No action is local-only:** none states `no-remote`, `local`, `no-sandbox`,
  `requires-network` or `no-remote-exec`.
- **Every binary links the host's C library dynamically.** The hermetic sandbox
  failed at the first action,
  `execvp(.../merge_parameters): No such file or directory`: `ldd` shows
  `/lib64/ld-linux-x86-64.so.2`, libc, libm, libgcc_s and libpthread, as the
  LLVM toolchain builds against Chromium's sysroot (MODULE.bazel:148-162). A
  worker image needs a glibc at least the sysroot's.
- **Shell actions run `/bin/bash`:** genrules, and the rules that use
  `run_shell` (descriptor sets, ty, the parameters' descriptors, copies,
  protobuf's authenticity check).
- **The default shell environment's `PATH`, `/bin:/usr/bin:/usr/local/bin`,** in
  every C++ and Rust compile and link, and in Ledare's DRC, LVS, fill and
  extraction actions, whose tools are Bazel's own builds (Magic, KLayout's
  `strmrun`, netgen): what their scripts take from `PATH` is to find on a
  worker, as the hermetic sandbox stopped before them.
- **An execution platform for RBE,** with its container image and its
  `exec_properties` (a session of SKY130's models takes about 0.8 GB,
  sweeps.md:301), is to define.
- **Path mapping runs remotely,** as Bazel designed it for that; scrubbing's
  keys wouldn't. That the real solver gives the same result bytes on the
  intended worker image as on this machine is unverified, and step R qualifies
  it.

### What is Ledare's, and what is this repository's

| Ledare's: works in any module | This repository's setup |
| -- | -- |
| `ledare_sweep`, `grid` and the sweep's rules, loadable from any package (`visibility("public")` on ledare/sweep/sweep.bzl) | `scratch/`, git-ignored, where this repository's sweeps and probes live (AGENTS.md, "Scratch code") |
| `ledare_variant`'s `sweep`, which only its own sweep's variants place, wherever its package is, checked on its provider at every edge | `//blocks/...`, the example blocks that the examples sweep |
| The solver target, its label flag, its transitions and its forwarding rules; the rounds and stages that the macro declares, and the check of a variant's stated count | The `.bazelrc` lines above, which this repository adds at step 2, and project_template/.bazelrc carries for a project that adopts Ledare, optional |
| The reader, which takes an event file's path | `--disk_cache=~/.cache/bazel-disk` and its limits, in this machine's `~/.bazelrc`, not the repository's |
| The table, which names no path | The merge train's full run, after which step 2 is scheduled |
|  | `pool_gate`'s default query, `//blocks/...`, `//ledare/...` and `//framework_tests/...` |

Ledare already names this repository's packages in places that a module that
uses it would meet: `INTERNAL` (ledare/internal.bzl:12-19), which previously
limited who may load ledare.bzl to `//ledare/...`, `//blocks/...`,
`//framework_tests/private/...`, `//tools/format` and `//scratch/...`;
`_UNFINISHED_USERS` (ledare/ledare.bzl:3617-3620), `//framework_tests/private`
and `//scratch`; and visibility lists in ledare/layout's packages that name
`//scratch/...`. They are this proposal's only where its targets need them:
sweep.bzl is public, and a sweep's variants are guarded by their provider, not
by visibility. The rest is [left open](#what-this-leaves-open), and until it is
done no package of another module can load ledare.bzl: the review's downstream
module, which declared `//sizing`, couldn't (`INTERNAL`). So step 0 claims
sweeps from any package of this repository, and a module's own sweeps wait on a
downstream fixture module that builds one ([The steps](#the-steps)), which gate
M's did on 2026-12-03, ledare.bzl's load visibility public by then.

## The prototype

Uncommitted, in this repository's `scratch/`; its files are in
[The prototype's files](#the-prototypes-files).

**A sweep as targets** (`scratch/sweeps/`): `sweep.bzl`'s `ledare_sweep` and
`grid`, which make a `ledare_variant` of the inverter for each variant on
gf180mcuD, a top-level target of each report, the suite of them and the table of
them all; `sweep_table.py`, which assembles a `SweepReport` and calls
`sweep.table`, from reports given or from a build's event file. It sets no
`sweep` on its variants, which `ledare_variant` hasn't. A `failing` variant's
reports fail by stand-ins: its LVS, DRC or sign-off report's action (`lvs`,
`drc`, `signoff`), or its LVS report's analysis (`analysis`); its spec report
before layout, waiting on a target in `scratch/sweeps/shared` that two variants
wait on and that fails, standing for a solver stage that they share (`shared`);
that, and its spec report after layout on another such target (`two`); or every
report, waiting on a target whose analysis fails, standing for the variant's own
(`whole`). Measured with `--jobs=4` until Sol's reviews ended, then `--jobs=16`,
and `--loading_phase_threads=4` for analysis; the entries of 200 variants, and
the nine-variant sweep's failures, with this revision's macro, the rest with the
rewrite's aggregate of every report, which the entries replace:

| What | Figure |
| -- | -- |
| Targets declared | about 155 a variant: 1,575 for 10, 7,775 for 50, 31,025 for 200 |
| Analysis of the table, after the block's own targets were analysed, in a new server | 10 variants: 0.51 s, 498 targets configured, 4 MB more heap; 50: 0.62 s, 1,938, 16 MB; 200: 1.07 s, 7,338, 58 MB |
| Analysis of the suite of 200 variants' 1,800 entries, in the same way | 1.20 s, 9,001 targets configured, 73 MB more heap |
| Analysis of everything 200 variants declare (`:all`) | 2.24 s, 24,601 targets configured, 162 MB more heap |
| Four variants, cold, `--jobs=4` | 27 s; 717 actions ran, the table program's first build among them, 70 s of action time, 320 `LedareSimulate` of 12.1 s |
| Ten variants, cold, `--jobs=16` | 14.7 s; 1,701 actions, 97 s of action time, 800 `LedareSimulate` of 36.9 s and 180 `LedareMeasurementCalls` of 17.8 s |
| Either, warm | 1.8 s and 2.4 s |
| Nine variants, one healthy and eight failing seven ways, `--keep_going` | 81 entries; the build exits 1 in 9.8 s, mostly cached; the reader's table: [The table](#the-table) |
| Seven of them, with the two sweeps of `single`, in one build | each sweep's reader, by its manifest, has its own variants alone, and `single`'s `bad` failure in its spec column |
| Four variants, all built, `<name>` and `<name>_all` | 2.9 s, cached; `inv_all.txt` the four rows as before |
| `grid(wn = [{"um": 1}, {"nm": 1}])` | `wn1nm` and `wn1um`; `grid(mode = ["1", 1])` fails: "mode's values "1" and 1 both name the variant `mode1`" |

**What is shared between variants today, and what keying by content would
share.** The four variants: the inverter's own parameters (`base`); the same
circuit with a well tap between its rows, a change of the layout alone (`tap`);
a wider NMOS; a wider PMOS. Their 320 solver actions are 265 distinct requests:
`tap` repeats 55 of `base`'s (the spec before layout's and the electromigration
and hot carrier pools', whose circuit is the same), and none ran once for both,
as each pool's actions have its paths. Against the block's own pools
(`//blocks/inverter:inverter_gf180mcuD_*simulations`, 80 distinct requests),
`base`'s 80 are all the block's, and `tap`'s 55. Keyed by content, the four
would simulate 185 sessions, where they simulate 320 today, and an in-process
sweep 265.

**Sessions keyed by content** (`scratch/ca/`): `store.bzl`'s toy pools, a
planning target of a stage that writes requests named by their content's
SHA-256, then the solver target in `scratch/ca/store`, reached by the
transition; `s0` and `s1`, a request at stage 0 and at stage 1; `defs.bzl`, the
same pool solved in its own package, which `scrub.txtpb` scrubs.

**A pool's stages by a stated count** (`scratch/stages/`): `stages.bzl`'s toy
blocks and variants, whose variant checks the count that it states against its
base's provider, and its pools, a round and a stage's results a target each,
declared by the count, the solver target reached by the transition; its BUILD
file's block of five stages, a variant that states 5, a variant of that variant
that states 5, and the two that are refused; `toy_sweep`, which states its
block's count and its children's for the variants that it makes, a sweep of the
five-stage block with a three-stage child, and the two sweeps that are refused;
`m/generate.py`, which writes the 1,147 pools at this repository's numbers of
stages. The rejected walk's toy is `scratch/depth_walk/`, whose files are in
this MR's previous revision.

**Which edges may consume a sweep's variant, and who assigns membership**
(`scratch/edges/`): `edges.bzl`'s private `_edge_block`, standing for `_block`,
which forwards its code and returns a provider with `sweep`, and refuses a child
of another sweep, a base of any, and a sweep's variant in its code's
dependencies, gathered by an aspect through `deps` and `data`; its private
`_edge_parameters`, standing for `_block_parameters`, which reads a variant's
base directly; `_check_base`, which both call, standing for `_variant_block`;
its private constructor, `_variant`; its public macros, `edge_block` and
`edge_variant`, which take no `sweep`, and `edge_sweep`, which assigns its own
whole label, repository included; `internal/info.bzl`, the provider, loadable
from `//scratch/edges` alone; `blocks/`, a parent and a child of no sweep's;
`sweep/`, a sweep's child variant and the parent variant that places it, another
sweep's parent variant that places it, and the review's public aliases with a
variant built on one; `use/`, consumers in another package; `forge_*/`, one
package for each way to forge membership, as a package that fails to load fails
whole; `check.sh`, which analyses each case alone. Of its 22 cases, the 4
allowed build (the sweep's own parent variant, a block and a variant of no
sweep's, and that variant's parameters built directly); the 13 refused edges
fail, naming the sweep: a child of another sweep's parent variant, of a block,
and through an alias; a base, directly, through an alias, and the review's
public variant on the alias, each variant's `name` and its `name_parameters`
built directly; and a library dependency, directly, through an alias, through
another library, and as `data`; and the 5 forgeries fail as the table in
[What the macro expands to](#what-the-macro-expands-to) says: the review's
`sweep` argument, the private constructor loaded, the provider built by a rule
of the user's, a sweep of the same name in another package, and two sweeps of
one name in a package. The review found its own extra cases refused too: a child
chosen by `select` through an alias, and a `filegroup` whose `data` holds a
variant.

**Across modules** (a downstream module in a directory of its own, outside this
workspace, deleted after: `bazel_dep(name = "ledare")`, a `local_path_override`
to this checkout, project_template/.bazelrc): `scratch/edges/sweep/BUILD.bazel`
of its own, at the upstream sweep's package path, whose
`edge_sweep(name = "widths")` places `@ledare//scratch/edges/sweep:pub_child`.
Refused at analysis, "is a variant that the sweep
@@ledare+//scratch/edges/sweep:widths made", as the labels' repositories differ.
With the toy's label of the revision before, package and name alone, the same
build passed, as the review found.

**A project that adopts Ledare** (in a directory of its own, outside this
workspace, deleted after): a MODULE.bazel with `bazel_dep(name = "ledare")`, a
`local_path_override` to this checkout, and `bazel_dep`s on `rules_cc` and
`rules_python` for its own targets; project_template/.bazelrc copied as is; a
`cc_binary` and a `py_binary` of one line each, rebuilt with this revision's
template, whose path-mapping lines are commented out. Both built and ran, on
this machine's host compiler and its GNU gold linker. With Python 3.12 as its
default interpreter,
`python.toolchain(python_version = "3.12", is_default = True)`, the Quantity
aspect's and the bootstrap's lines, uncommented, built too; without it, the
aspect's analysis fails ("No matching wheel for current configuration"), which
is why the template comments them out with that condition. Its files are in
[The prototype's files](#the-prototypes-files).

To run them, rename the packages' `BUILD.bazel.disabled` to `BUILD.bazel` first:
the sweep packages, so that this checkout's `bazel test //...` runs none of
their variants' tests, which the prototype doesn't tag `manual` (step 0's
`sweep` does); and `names_dup`, which fails to load by design. `check.sh`
enables the `forge_*` packages that fail to load for its run alone.

```sh
# The sweep: four variants of the inverter, and their table.
bazel build --jobs=16 //scratch/sweeps/four:inv //scratch/sweeps/four:inv_all
cat bazel-bin/scratch/sweeps/four/inv_all.txt

# Nine variants, eight failing seven ways, and the two sweeps of `single`,
# built together; then each one's table, by its manifest.
bazel build --jobs=16 --keep_going --build_event_json_file=/tmp/attr.json \
  //scratch/sweeps/attr:inv //scratch/sweeps/attr:inv_manifest \
  //scratch/sweeps/single:single //scratch/sweeps/single:single_manifest \
  //scratch/sweeps/single:single_other \
  //scratch/sweeps/single:single_other_manifest
for s in attr/inv single/single single/single_other; do
  bazel run //scratch/sweeps:sweep_table -- --events=/tmp/attr.json \
    --manifest=$PWD/bazel-bin/scratch/sweeps/${s}_manifest.txt \
    --block=//blocks/inverter --pdk=gf180mcuD \
    --table=/tmp/$(basename $s)_table.txt --record=/tmp/$(basename $s).txtpb
done

# Sessions by content: stage 0 of s0, then stage 1 of s1, which share "x".
F="--jobs=16 --disk_cache=/tmp/ca_dc --experimental_output_paths=strip"
for p in s0 s1; do
  bazel build $F //scratch/ca/$p:pool --execution_log_json_file=/tmp/ca_$p.json
done
# s1's ToySimulate for request 2d711642... has "cacheHit": true.

# A five-stage block's pool and its variants' (scratch/stages): six planning
# rounds and five solver stages each; five_v's request at stage 1, the
# block's at stage 4, a cache hit; wrong_v's and none_v's pools refused.
F="--jobs=16 --disk_cache=/tmp/stages_dc --experimental_output_paths=strip \
  --modify_execution_info=^(?!ToySimulate$).*$=-supports-path-mapping"
for p in five_pool five_v_pool five_vv_pool; do
  bazel build $F //scratch/stages:$p --execution_log_json_file=/tmp/$p.json
done
bazel build --nobuild //scratch/stages:wrong_v_pool  # fails, saying what to state

# A sweep of the five-stage block and its three-stage child; and the two
# sweeps that state no count, refused.
for p in deep_a_pool deep_b_pool deep_b_load_pool; do bazel build $F //scratch/stages:$p; done
bazel build --nobuild //scratch/stages:deep_child_none_b_load_pool  # fails

# Each edge and each forgery, allowed or refused.
scratch/edges/check.sh
```

## Where the code stands

### What goes

| What | Lines | Its users today | Why it can go |
| -- | -: | -- | -- |
| ledare/signoff/local_pool.py's use by the sweep | 502 in all | the sweep (sweep.py, sweep_test, pool_checks_test), framework_tests' python_baselines, and its own local_pool_test; the sign-off fixtures, through recordings.py and 7 tests, moved onto pool targets at step 4's first part | the sweep's pools are its variants' targets; the fixtures' tests are on pool targets (the lead's decision 10) |
| ledare/spec/stages.py's use by data_run.py | 197 in all | data_run.py, local_pool.py, recorded_plans.py, stages_test, local_pool_test, and blocks/miller_ota/sky130_overlap_sensitivity_plan_test.py, which runs `data_run.run` with `stages._simulated` patched | its spec loop is the variants' targets; local_pool.py's goes at step 4 (the lead's decision 10) |
| ledare/sim/session_cache.py's sharing between a sweep's processes | 200 in all | stages.py, data_run.py, the sweep; conformance_test, stress_subcircuits_test and monte_carlo_test share sessions with it | sessions keyed by content; what stages.py calls stays until step 4 (Decision 5), and the three tests memoize within their process |
| ledare/spec/data_run.py's `run`, `answered`, `_plan_and_compile` and `compiled` | 489-551, 126-188 | the sweep, data_run_test, and three blocks' tests: blocks/double_tail/double_tail_coupling_test.py, blocks/ota/ota_gradient_test.py and blocks/miller_ota/sky130_overlap_sensitivity_plan_test.py | the variant's spec checks; the three blocks' tests ported first (step 3) |
| preparation.py's `merge` and `_merge_tool` | 173-228 | stages.py | the pools' merge actions; kept until stages.py goes at step 4 (Decision 5) |
| ledare/sweep/sweep.py but its table | 2,165, of which about 480 stay | its 148 binaries, 15 tests | the variants' targets; Bazel's scheduling |
| The `<target>_sweep` binaries and their `_sweep_arguments` | 148, 31 under //blocks | `bazel run` | the macro |
| framework_tests/private's in-process Python baselines | python_baselines.py 227, python_baselines_test.py 51, python_baselines_unit_test.py 232; 8 tests of 0.7 to 68.8 s each and up to 1,550 MB (framework_tests/private/BUILD.bazel:3982-4006), and the unit test | they hold local_pool.py's readings to the actions', which the sweep's local_pool.py made two | their `_actions_test`s stay, as goldens of the readings (Decision 8) |

What stays of ledare/sweep: the table and its helpers (`quantity`, the columns'
words, `table`, `estimated_columns`, sweep.py:1538-1893), the pool checks'
counting (`shortfalls`, `counted`, `PoolCheck`, :249-368), sweep.proto's
`SweepReport`, the macro and the reader.

### What stays for the in-process tests, trimmed

The tests that the lead keeps in process: the blocks' bench tests and
characterization scripts (data_run.py's `calls`, `call`, `with_parameters`,
`answered_alone`, `measured`), the measurement types' tests on fixtures of their
own and the deck and conformance tests (measured.py). What they need:

| Module | Lines | Kept | Goes |
| -- | -: | -- | -- |
| ledare/sim/kernel.py | 135 | all: `execute`, `ngspice`, `digest`, the errors and the constants | nothing |
| ledare/spec/measurements/framework/sessions.py | 94 | all | nothing |
| ledare/spec/measurements/framework/measured.py | 330 | all, `shown`'s terminal state and decoded results with it (:291-318, `_executed`) | nothing |
| compile_rust.py, decode.py, framework/protocol.py | 133, 122, 128 | all: wrappers of `_compile` and `_decode`, and the protos of Python's blocks and conditions | nothing |
| ledare/spec/preparation.py | 160 | `check_read_back`, `checked`, `seeds`, `raise_problems` over `_readback` | `merge` and `_merge_tool` (deleted at step 4) |
| ledare/spec/data_run.py | 424 | `measurement_types`, `layout_reads`, `test_names`, `calls`, `answered_alone`, `call`, `_at`, `parameters_of`, `with_parameters`, `measured` | `run` and its helpers (deleted at step 3); `session_cache` dispatch (deleted at step 4) |
| ledare/sim/session_cache.py | 155 | `testonly = True` single-flight `share`/`execute` for `conformance_test.py`, `stress_subcircuits_test.py`, and `monte_carlo_test.py` | ranks, `spread`, and `alone` (deleted at step 3); production callers (deleted at step 4) |

After step 4's second part, 1,681 lines stay across these nine modules (1,526
excluding `testonly` `session_cache.py`), for the 56 tests that still carry
`//ledare/sim:kernel_lib` (originally 115 before step 3 and step 4's deletions).
Revisited once Bazel sweeps exist (decision 3).

### Sign-off's fixture tests that simulate in process

local_pool.py has users beyond the sweep that the lead's decisions don't name:
the sign-off checks' fixtures, whose recordings (ledare/signoff/recordings.py,
the five `record_readings` binaries) and whose tests simulate the
electromigration, channels and symmetry pools in process. By
`tests(rdeps(//... - //scratch/..., //ledare/signoff:local_pool))` less the
sweep's and the baselines', 31 tests carry it; those that simulate are the five
`*_recordings_test`s and recordings_held_test, simulated_test,
electromigration_report_test, channel_readings_test, poly_currents_test,
readings_test, local_pool_test and ledare/layout's two check_tests. Their
fixtures are `.spec` files of their own (measurement_api.md, Decided 8), of
circuits that Python builds, not blocks. Decided (the lead's decision 10): they
move onto the pool rules at step 4, and local_pool.py and stages.py go, with
preparation.py's `merge` and what session_cache.py keeps for stages.py.

Step 4's first part moved them: each simulated fixture's circuit, parameters and
requirements are a test-only generator's outputs (ledare/signoff/
pool_inputs.py), its spec the fixture spec's hooks target; the electromigration,
channel and symmetry rules take it in a block's place, with `max_conditions` as
the planners' `--max-conditions` (ledare/signoff/fixture_pools.bzl); and the
tests above, the five recorders and recordings tests among them, read their
readings as files. Every reading and recording is the bytes that the pools run
in process wrote. Step 4's first part left only `local_pool.py`'s and
`stages.py`'s own tests (`local_pool_test.py`, `stages_test.py`) in process;
step 4's second part deleted both with the files.

## The spec classes as data

spec.py's `Spec`, its decorators and their checks, and data_spec.py's class of a
spec of data (970 and 457 lines) were how Python specs declared hooks; no Python
but tests declares a spec now. What reads the classes after this proposal: the
children test (`children.benches`), the requirements' and parameters' tools (the
requirements' message type), block_spec.py, sign-off's fixtures, and
sampling_error.py (`Estimate`); the sweep no longer. The change: those readers
read the `DataSpec` message and each hook's testbench as a `Fixture` from
`_hooks`; `Estimate`, `sigma` and `mean` move to a module of their own over
`_expectations`; and the program that writes the spec of data in 116
`LedareSpecData` actions, data_spec.py's `bundled` and `main`, becomes Rust,
whose protobuf is buffa (pdks_and_tools.md, "Ledare's Rust reads and writes
protobuf with buffa, but the solver kernel and the merge tool, which keep prost,
..."), held to the Python's bytes. Its writer first, so that removing the
classes reruns no build action. Decided (the lead's decision 12): a proposal of
its own, with conditions.py, which repeats ledare/spec/runner/conditions.rs (548
lines; conditions.rs:4, "resolved as ledare/spec/conditions.py resolves them"),
and which step 5 of this one writes.

## Cost

| Step | Build actions that rerun | Tests that rerun |
| -- | -- | -- |
| 0, the macro, its targets and the reader | none: new targets; `sweep` on the variants that `ledare_sweep` makes, set through the private constructor, not on the public `ledare_variant`, which changes no action of a target that no sweep made; the refusal of a sweep's variant as a base in `_variant_block` and `_block`, which reads what they read already; and `_depended_on` on `_block`'s `deps`, whose applications the children and matching tests make already, which declares no action | the macro's |
| 1, the variant's options for sweeps | `merge_parameters`' `clear` changes its binary, which reruns every parameters' merge once, with the same outputs, so nothing after them; the runner's `--test` changes the runner's binary, which reruns every spec pool's runner actions, so it lands with step 2, which reruns them anyway; the spec pool's attribute that plans without cells (Decision 6) reruns nothing of a pool that doesn't set it; the rest are new attributes and targets | those of the variants' rules |
| 2, sessions keyed by content | every solver session, about 9,392 distinct now, 7.23 h of execution as they ran; a copy of each stage's requests; every planning round after the first, advance, extraction, readings and report action of every pool; with the `.bazelrc` lines, a cache lookup for each of some 3,670 Rust, autoconf and Clippy actions; `strongarm_four_tracks`' new `simulation_stages` line, which changes none of its actions, as its schedule is its block's already; no layout, DRC, LVS or extraction, and no setting required of an adopting project | all that read reports |
| 3, the in-process sweep deleted | none | 15 sweep tests become the macro's; the baselines' 8 in-process tests and their unit test go |
| 4, the sign-off fixtures on the pool rules, and the in-process path trimmed | the fixtures' pool targets, new; the five sign-off fixtures' generators, if they carry what changes, their outputs unchanged | the fixtures' tests that move onto pool targets; those that carry session_cache.py, preparation.py or data_run.py, within the 115 |
| R, RBE qualified | none in the build; the solver's sessions run on the worker image | none |
| 5, the spec classes' proposal written (Decision 7) | none: a proposal | none |

Step 2 is the deliberate one. Schedule it, in this repository, when no other
thread's build needs the machine, after the merge train's full run, with
`--jobs=32`: its solver work is about 14 minutes of 32 CPUs if nothing waited,
and its readers' and the stage barriers' time is what the step measures; at
`--jobs=16`, the solver work alone is about 27 minutes. Every later build reads
the sessions from the cache by content.

Rust comment edits keep their files' line counts, so that no binary that a pool
runs changes for a comment, as in the first draft: the runner's, the merge
tool's and signoff/measure's files that name data_run.py or `preparation.merge`
are rewritten so in the step that deletes what they cite; session.proto's and
data_spec.proto's comments wait for a change to their files that reruns their
readers anyway.

## The steps

Each is one MR unless it says otherwise. Every gate has the strict two-pass
`//ledare/spec/gate:pool_gate` (simulations.md, "Comparing pools across
commits"), with no `LedareSimulate` entry in the second pass's execution log but
in step 2; the same bytes where nothing should change; `bazel test //...` and
`bazel test //framework_tests/...`; and `bazel run //:format.check`,
`bazel build --config=lint //...` and `//tools/lint:markdown_links`. A test case
that a step deletes or moves is first recorded from the Python, its literal
words and whole results, then ported against that recording as an independent
oracle, with a negative check on a modified copy of its input.

0. **The macro, its targets and the reader.** `ledare_sweep` and `grid`, which
   ledare/sweep/sweep.bzl re-exports from ledare.bzl and whose load visibility
   is public; `ledare_sweep`'s `simulation_stages`, which it forwards to each
   variant; the entries, `<name>` the suite of them, `<name>_all`,
   `<name>_manifest`, and `<name>_table`, the reader of an event file, which the
   manifest's path is an argument of; the table program over `sweep.table`, with
   the layout's size, the `volts` column and the estimates' legend; the private
   constructor `_variant`, which `ledare_variant` and `ledare_sweep` call, its
   `sweep` assigned by `ledare_sweep` alone, its own whole label, which tags the
   variant's tests `manual` and marks its LedareBlockInfo; and the check of each
   edge that consumes a block: the children's rules, a variant's base in
   `_block` and in `_variant_block`, and `_block`'s `deps` through
   `_depended_on`. Its gate, by tests in framework_tests of sweeps in packages
   that aren't `scratch/`:

   - a sweep of the inverter at its own parameters, whose record's measurements
     are the block's reports';
   - failures attributed by each report's own entry: a sweep built with
     `--keep_going` of a healthy variant, one whose report's action fails, one
     whose report's analysis fails, two whose pools share a solver stage that
     fails, whose label names neither, one whose spec checks before and after
     layout wait on two such stages, the review's case, and one whose own target
     fails to analyse; the reader's table has the healthy row whole, each
     failure in the column of each report whose entry names it and in no other,
     the shared stage's in both variants' and the two stages each in its own,
     the other columns standing, and the last variant's failure once, as its
     error;
   - a failed check in its own column: a sweep with one variant whose DRC action
     fails and one whose sign-off action fails, whose table has `error` in each
     one's column, the DRC's words in `check_errors` and the sign-off's in its
     report's `errors`, and every other column of both rows shown, the DRC row's
     size and LVS among them;
   - two sweeps of one package, built in one build, the one's name a prefix of
     the other's, each with a variant of the spec check before layout alone
     whose one action fails: the reader of each has its own variants alone, and
     the failure as that check's, not the variant's (the review's two cases);
   - the edges that need no `children` of a variant, each refused one by
     `fails_to_build_test`, naming the sweep: a sweep's variant as a block's
     child, directly and through an alias; a variant's base, directly and
     through a public alias in the sweep's package, each target of that variant
     built directly, its `name`, `name_schematic`, `name_<pdk>_parameters`,
     `name_<pdk>_requirements` and `name_<pdk>_parameters_file_binary`, as the
     review built `_parameters` past a guard in `_block` alone; and a block's
     library dependency, directly, through an alias, through another library and
     as `data`, which Bazel refuses since step 1's first part, as every target
     of a sweep's is `testonly`, the provider's checks then of `testonly`
     fixtures, as another sweep's targets would be;
   - forged membership, each refused: `ledare_variant(sweep = ...)`, the
     review's, when the file loads; the constructor loaded; a rule of the user's
     that loads block_info.bzl; two sweeps of one name in a package;
   - `grid`: a unit in every quantity's name, and two values of one name
     refused;
   - `tests(<sweep>:all)` holding no test that a wildcard runs.

   docs/sweeps.md gains the macro beside the binaries, its packages "any of this
   repository's, for instance a git-ignored one", until gate M.

1. **The variant's options for sweeps.** `ledare_variant`'s `verification`,
   `children`, `clear` and `inherit_estimates`, and a sweep's variant's any
   field (Decision 4); `ledare_sweep`'s `children`, the child block of each
   field whose child a variant changes, of which it makes a child variant, and
   `child_simulation_stages`, which it forwards to each; the runner's `--test`,
   which lands with step 2. The tests of each, and their negative checks: a
   variant that no sweep made, outside its block's package, setting an unexposed
   field, refused. And the edges that a variant's `children` opens, each refused
   one by `fails_to_build_test`, naming the sweep: a sweep's parent variant
   placing its own child variant, built; another sweep's variant placing it; a
   `ledare_sweep` of the same name in another package placing it; and one of the
   same package path and name in another module, a fixture module of gate M's,
   placing it, which the label's repository refuses. And a sweep without layout
   (Decision 6): `ledare_sweep`'s `layout = False`, the spec pool's attribute
   that plans before layout without the layout's cells, and the circuit-only
   sign-off target of each variant: the circuit's sign-off (`circuit_signoff`,
   sweep.py:1145) and the pool checks that read no drawn cells, those whose
   traits in ledare.bzl's `_POOL_CHECKS` state `cells = False` (today diode
   bias, hot carriers, preferred resistor currents, resistor currents and
   voltages), as today's `schematic_only` sweep runs them; a check that reads
   cells (today electromigration, high-voltage wells, narrow poly and poly
   currents) has no place in it. Its gate, two fixtures of the inverter, a block
   with a layout:

   - a `layout = False` sweep whose `verification` (step 1's override) is a spec
     of the inverter's tests that read no cells: its execution log has no
     `LedareLayout`, `LedareScriptLayout` or Stick front end action; its spec
     reports before layout build and hold each selected test's measurements and
     no error; its circuit-only sign-off reports build, the eligible pool
     checks' among them; and its table shows the circuit's sign-off and those
     checks' `volts`;
   - a `layout = False` sweep of the inverter's own spec, whose `test_area`
     reads `layout().area`: its report before layout builds with the runner's
     error for that test, as the runner writes one where the layout's cells are
     missing (ledare/spec/runner/report_tests.rs:1487), and the table lists that
     error among the spec errors under it, as `sweep.table` writes them today
     ([Reading it](#reading-it)): no variant measures an area, so the table has
     no `area` column for it. A successful build alone isn't the gate: the
     reports' contents are.

2. **Sessions keyed by content.** The solver target, its label flag and
   transitions, the forwarding rules of the kernel and the model copies, the
   pools' rounds and stages declared by the count that a block or a variant
   states, and the variant's check of it against its block's (the lead's
   decision 5), the stage-independent directories, the optional `.bazelrc` lines
   in this repository's, and `strongarm_four_tracks`' `simulation_stages`; the
   pool gate's listing of the moved results. ledare.bzl's docstring of a
   variant's `simulation_stages`, docs/writing_a_block.md and
   docs/simulations.md say that a variant states its block's schedule. Gate:
   every request and every plan the same bytes but the plans' results' paths;
   every report and readings file the same bytes; `LedareSimulate` once for each
   distinct session; a second build of everything with no `LedareSimulate`; the
   analysis of every pool's target, measured in a new server, under a bound that
   the MR states with what it measured (time and retained heap); the `.bazelrc`
   lines' own delta, measured apart on the base commit, every changed action's
   output the same bytes; the rollout's makespan, measured as above; the
   distinct sessions counted by their actions' digests, against the estimate; a
   test in `bazel test //...` that two pools, at stage 0 and at stage 1, share a
   session, with a negative check of two requests that differ by a byte, and one
   built without the path-mapping lines that shares none and passes; a fixture
   block of five solve stages, whose pool, whose variant's that states 5 and
   whose variant of that variant's that states 5 each plan six rounds and solve
   five stages, and whose variants that state 4 and none are refused at
   analysis, by `fails_to_build_test`, naming the block's 5 and what to state;
   and a sweep of it whose `simulation_stages` states 5, whose variants each
   plan six rounds and solve five stages, and the variant that it makes of a
   three-stage child, by `child_simulation_stages`, four and three, beside a
   sweep that states no count, and one that states none for the child, each
   refused at analysis, naming the sweep and its argument.

3. **The in-process sweep deleted.** sweep.py's variant checking, its runner,
   workers and its use of the run's shared sessions, the binaries and their
   arguments, local_pool.py's and stages.py's sweep half (Decision 5),
   data_run.py's `run`, the Python baselines' in-process tests; the sweep's 15
   tests ported to the macro's, case by case. Before `run` goes, its callers
   beyond the sweep are ported so that the deletion keeps their coverage:
   blocks/double_tail/double_tail_coupling_test.py,
   blocks/ota/ota_gradient_test.py and
   blocks/miller_ota/sky130_overlap_sensitivity_plan_test.py, which patches
   stages.py's `_simulated` too. docs/sweeps.md rewritten. The Miller OTA's
   tests now name the passive corners (landed before step 3), and its tool goes
   here. The sweep file's `schematic_only` goes with the rest, once step 1's
   gate has shown `layout = False` drawing no layout and giving the circuit's
   sign-off. As the in-process sweep goes, its table program
   (ledare/sweep/sweep_table.py), its reader of a build's events (events.py) and
   the renderer that both use (`sweep.table`) are ported to Rust (decided by the
   user on 2026-12-02); that first part landed (above), and `sweep.table` goes
   with the in-process sweep. And before the in-process sweep goes, what it does
   that `ledare_sweep`'s `clear` and `children` don't yet is accounted for (step
   1a's review): its clearing of a required field that its variant then sets
   again, which `clear` refuses, and its changing a descendant deeper than a
   child, which a child variant of the sweep's can't, as its own children are
   its block's.

4. **The sign-off fixtures on the pool rules, and the in-process path trimmed**
   (the lead's decision 10). In this order: each simulated fixture's circuit,
   `.spec` hooks, parameters and requirements exposed as test-only inputs that
   the pool rules take; the shared pool rules run on them, with the planners'
   `--max-conditions` as today's `max_conditions` selection, as each fixture's
   targets; their readings given to the recorder and the golden tests as files;
   the tests that run a pool directly (simulated_test,
   electromigration_report_test, channel_readings_test, poly_currents_test,
   readings_test, local_pool_test and ledare/layout's check_tests) moved onto
   those targets; then local_pool.py and stages.py deleted, with
   preparation.py's `merge` and what session_cache.py keeps for stages.py, and
   the rest of the in-process path trimmed to the table above. It may be more
   than one MR. The first part, the fixtures on the pool rules, landed; what it
   left: local_pool_test.py's cases of local_pool.py's own behaviour and
   stages_test.py, which go with the files, and
   blocks/miller_ota/sky130_overlap_sensitivity_plan_test.py's patch of
   stages.py (step 3's port). The recorder's header template
   (ledare/signoff/recordings.py's `written`) still says that a fixture's
   generator simulated its readings in its process, which the recordings' bytes
   keep: correct it at their next refresh. Its gate: every fixture's readings
   and recordings the same bytes as recorded before the move; the 115 tests; the
   bench tests' figures the same bytes as recorded before; and the three tests'
   sessions simulated once each, as their execution counts show.

5. **The proposal of the spec classes as data, written** (the lead's decision
   12): a proposal of its own, with conditions.py, of what
   [The spec classes as data](#the-spec-classes-as-data) describes, the spec of
   data's writer in Rust first, so that removing the classes reruns no build
   action. This step is the writing of it, so that it isn't forgotten; its steps
   are its own.

**Gate M, sweeps in another module,** before any doc or MR says that a module
that uses Ledare can sweep: a downstream fixture module, with a MODULE.bazel of
its own, `bazel_dep(name = "ledare")` and a `local_path_override` to this
checkout, kept out of this workspace's packages (`.bazelignore`), whose
`.bazelrc` is project_template/.bazelrc and the lines that it says its
MODULE.bazel needs; which declares a block of its own and sweeps it from a
package of no special name; built, and its table read, by a command that the
gate names, as no test of this workspace can build another. And in it, a sweep
declared at the package path and name of a sweep of Ledare's repository, whose
variant places that sweep's child variant: refused at analysis, as the sweeps'
labels differ in their repository, as the prototype's downstream module showed.
It depends on the packaging that this proposal leaves open
([What this leaves open](#what-this-leaves-open)): ledare.bzl's load visibility
(`INTERNAL`, which refused the review's `//sizing`), the module's C++ toolchain
(Ledare's registers LLVM as a dev dependency, MODULE.bazel:125-166), Python 3.12
as the default interpreter, and the repository name in the template's labels.
Until it passes, sweeps are claimed for any package of this repository. What it
can stand on already: the template, copied as is, builds a C++ and a Python
target of such a module, as the prototype's adopting module showed. Passed on
2026-12-03 (the head of this proposal says how, and how its last case departs
from this).

**Step R, RBE qualified,** when a remote executor is chosen: an execution
platform and its image, with a glibc at least the sysroot's, bash and what the
DRC, LVS, fill and extraction scripts take from `PATH`; the solver's sessions of
every pool of one block per PDK run there, their results the same bytes as this
machine's, and the remote cache's hits by content shown, as the review showed an
HTTP cache's. Not done, by the lead's decision of 2026-12-03: no remote
execution has been tried for anything in Ledare, so the proposal is done without
it, and RBE's qualification is left to a future proposal, once a remote executor
is chosen.

## Decisions for the lead

Each is decided: the lead's decisions 6 to 13 at the head of this proposal. The
options stay below as their record.

1. **How a session is keyed by its request.** A configuration per pool stage,
   stage-independent directories in the solver target, and path mapping (B);
   scrubbing (A, no hit in the prototype, and local execution only); a store per
   stage across pools (C); a store outside Bazel (D); iterated builds (E). My
   leaning: B, which the prototype showed sharing a session across packages and
   stages, and building the tools once.

2. **Keeping the pool's setting out of the exec configuration.** Forwarding
   rules on the kernel and the model copies, or
   `--incompatible_exclude_starlark_flags_from_exec_config` with an opt-in list.
   My leaning: the forwarding rules, which are Ledare's, touch the solver
   target's edges alone, and need no line in a module's `.bazelrc`.

3. **The path-mapping lines:** the two above, path mapping for the solver alone;
   or `--experimental_output_paths=strip` alone, which changes every Rust and
   C++ binary's bytes once; or neither, keyed by stage. My leaning: the two
   lines in this repository's `.bazelrc` at step 2; in project_template/.bazelrc
   commented out, an adopting project's choice, as they act on its own actions
   that opt into path mapping too.

4. **What a sweep's variant may set, and which edges may consume it.** `sweep`,
   the sweep's label, which `ledare_sweep` alone assigns, through a private
   constructor, on the variants that it declares: any field of the block's
   parameters, wherever the package is; placed only as a child of a variant of
   the same sweep, and refused as any other child, as a variant's base and in a
   block's code's dependencies, by the mark in its LedareBlockInfo, which every
   such edge checks ([What the macro expands to](#what-the-macro-expands-to)).
   Or only the exposed fields, as today. Not chosen: the rewrite's `name`
   unusable and library private, which an alias in the sweep's package bypassed;
   and its revision's public `ledare_variant(sweep = ...)`, by which any
   consumer could claim a sweep's label. My leaning: `sweep`, assigned by
   `ledare_sweep` and checked on the provider.

5. **Sign-off's fixture tests that simulate pools in process,** which the lead's
   list of what goes didn't name. My leaning: keep local_pool.py and stages.py,
   some 700 lines, as tests' code for now, revisited with the bench tests, as
   their fixtures are `.spec` files of circuits that Python builds and their
   recordings are re-made by hand; this departs from the list, so it is the
   lead's to confirm. Removing them later would take, in this order:

   - each simulated fixture's circuit, `.spec` hooks, parameters and
     requirements exposed as test-only inputs, which the pool rules take;
   - the shared pool rules run on them, with today's `max_conditions` selection
     (the planners' `--max-conditions`), as a fixture's targets;
   - their readings fed to the recorder and the golden tests, as files;
   - the tests that run a pool directly (simulated_test,
     electromigration_report_test, channel_readings_test, poly_currents_test,
     readings_test, local_pool_test and the check_tests) moved onto those
     targets first; then local_pool.py and stages.py deleted.

   Decided (the lead's decision 10): removed, in that order, at step 4.

6. **A sweep without layout,** at step 1. `layout = False` on the macro: its
   variants' spec checks before layout plan without the layout's cells, a new
   attribute of the spec pool's rule where today `spec_cells` requires them of a
   block with a layout (ledare/spec/simulation.bzl:76-106), so no layout is
   drawn where the selected tests read no cells, as today's `schematic_only`
   sweep; a selected test that reads the layout (`test_area`) gives the runner's
   error for it in the report, as the runner writes one where the layout's cells
   are missing (ledare/spec/runner/report_tests.rs:1487), which the table lists
   among the spec errors under it, where today's sweep draws the layout for it,
   so the sweep's author leaves it out or keeps the layout. And a circuit-only
   sign-off target of each variant, as today's `circuit_signoff`
   (sweep.py:1145), with the pool checks that read no drawn cells, those whose
   traits in `_POOL_CHECKS` state `cells = False`, as today's `schematic_only`
   sweep runs them; those that read cells (today electromigration, high-voltage
   wells, narrow poly and poly currents) are left out. Or the layout's sign-off
   report alone, which draws the layout. My leaning: both of the first.

7. **The spec classes as data:** here, as steps of this proposal, or a proposal
   of their own with conditions.py. My leaning: one of their own, as nothing
   here needs them gone. Decided (the lead's decision 12): one of their own,
   which step 5 writes.

8. **The Python baselines' `_actions_test`s:** kept as goldens of the sign-off
   readings, until a standing check covers the same readings; or deleted with
   the in-process tests. Kept, they hold every readings file of four blocks on
   both PDKs to a recording in every `bazel test //...`, where the pool gate
   compares plans and requests, not readings, and runs only when someone runs
   it; deleted, a change of a readings file is seen only in the reports that it
   moves. My leaning, which the review shares: kept.

9. **How a pool covers its stages, which a variant takes from its block.**
   Decided by the lead, as the lead's decision 5 above: the variant states the
   count where its block's isn't Ledare's default, as it states `has_layout`
   (ledare/ledare.bzl:4965-4971), and its analysis checks it against its block's
   provider ([How many stages](#how-many-stages)). Rejected: the stages walked
   at analysis, by dormant dependencies, which required
   `--experimental_dormant_deps` of every adopting project
   ([Not chosen](#not-chosen)); and padding to a cap.

## Decisions to revise

Each in the step that makes it untrue:

- [specs.md, Sweeps](../../internal/decisions/specs.md#sweeps): "Sweeps run the
  block's own spec, through layout." (specs.md:5592), which rejected "a Bazel
  target per variant, which builds one at a time and can't be generated from a
  grid" (:5659); and "A sweep's variants share their sessions' results within a
  run, ..." (:5766), which rejected "the sweep's sessions as Bazel actions,
  through a nested `bazel build`" (:5799). Steps 0, 2 and 3.
- [specs.md, The runner](../../internal/decisions/specs.md#the-runner): "A sweep
  runs a spec of data's tests through the runner's crate in process: ..."
  (:5136), which rejected "the sweep's own Bazel actions" (:5180), at step 3;
  "The runner's pool is the Python pool's rounds, ..." (:4931), whose solver
  actions' keys hold their pool's paths, at step 2.
- [specs.md, Measurement types](../../internal/decisions/specs.md#measurement-types):
  "A measurement type is a program of its own, ..." (:1873), whose in-process
  callers of `_compile` are data_run.py and measured.py (:1903-1913), at step 3.
- [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel):
  "A pool's stages run in process through one loop, ledare/spec/stages.py, ..."
  (:1290), narrowed to the sign-off fixtures' tests at step 3 and gone at step 4
  (Decision 5); "A solver action runs the kernel alone, ..." (:1032), its key,
  at step 2; "Merging is a Rust program, ..." (:1257), its stages.py, at step 3.
- [signoff.md](../../internal/decisions/signoff.md): "A symmetry calibration's
  populations are reduced by original sample index, ..." (:2806), whose
  calibrations in process run in the loop of a pool's stages; and "The checks
  that read the electromigration check's pool, ..." (:603), "A sweep and a test
  write the same readings in process by the same programs" (:654-657). At step
  3\.
- [schematics.md](../../internal/decisions/schematics.md): "A variant states its
  parameters as what differs from its block's, and outside the block's package
  only the fields that the block exposes." (:847), at step 1, for a sweep's
  variants, and its "no value unsets a field" (:872), with `clear`.
- [blocks.md, All blocks](../../internal/decisions/blocks.md#all-blocks): a new
  entry at step 0, that a sweep's variant is placed only by its own sweep's
  variants, checked on its provider at each edge, and that `ledare_sweep` alone
  makes a variant a sweep's, with the alias that visibility didn't stop and the
  public `sweep` argument that a consumer could claim as the rejected
  alternatives; rewritten at step 1's first part, "A sweep's targets are
  `testonly`, ...", the provider's checks then those of the edges between
  sweeps, and the aspect that followed a block's inputs rejected.
- [blocks.md](../../internal/decisions/blocks.md), at step 2, as the lead's
  decision 5 makes a variant state its block's schedule: "A variant is made from
  its block's target: ..." (:847), whose "Its simulations' schedule, which is in
  the provider, is the block's unless it states its own" (:872) becomes that a
  variant states its block's count where it isn't the default, checked as
  `has_layout` is, and whose rejected "its block's schedules copied at loading
  time" (:899), "as no target's existence depends on them", goes, as the stages'
  targets now do; and "A block is its schematic, bench and spec, and its layout
  once drawn." (:71), whose variant may "state its own schedule (`simulations`)"
  (:107).
- [Netlists and simulation, Running bench measurements in Bazel](../../internal/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel):
  a new entry at step 2, the lead's decision 5, that a variant states its pools'
  number of stages where its block's isn't Ledare's default and its analysis
  checks it, with the stages walked at analysis, its required experimental flag
  and its cost, as the rejected alternative.
- [decisions.md](../../internal/decisions.md)'s "Bench solver work is declared
  before checks run. ... Canonical requests share solver actions across callers"
  (:207), which step 2 makes true across pools and stages.

## What this leaves open

- **The rest of `project_template/`,** which the lead populates: its
  [`.bazelrc`](../../../project_template/.bazelrc), which this MR adds, carries
  the settings that this proposal needs (the two path-mapping lines, optional,
  and why `--spawn_strategy=local` can't run `LedareSimulate`), the disk cache
  as a line to uncomment, and those of this repository's `.bazelrc` that a
  project using Ledare needs or gains from, each marked required or optional,
  with what it needs of the project's MODULE.bazel. Active, as safe in any
  project with `bazel_dep(name = "ledare")`, which the prototype's adopting
  module showed by building a C++ and a Python target with the file as copied:
  the isolated extension usages, required; the macOS baseline; Python's
  packages; the runfile links; and the tests' one CPU. Commented out, each with
  its condition: path mapping, which acts on the project's own actions that opt
  into it, with what it buys and costs; the C++ toolchain's detection turned
  off, which needs a toolchain that the project registers; the Quantity fields'
  aspect and the script bootstrap, which need Python 3.12 as the project's
  default and its own `rules_python`; the linker's one thread, which needs a
  linker that takes `--threads=N`, as LLD does and GNU gold doesn't; and
  rustc's, which needs its own `rules_rust`. Gate M settles which of the
  untested ones Ledare needs: none beyond the template's, whose MODULE.bazel and
  `.bazelrc` it took as copied. Its head says that it assumes the packaging
  below and how to name Ledare's repository otherwise than `@ledare`. Beside it,
  main has since given the template a `.bazelversion`, this repository's, and a
  `.gitignore` that ignores `/scratch/`, where a project's sweeps can live as
  this repository's do. A `MODULE.bazel`, and a remote cache's or executor's
  configuration, are the template's later.
- **Ledare's packaging as a module,** which gate M needs: ledare.bzl's load
  visibility, `INTERNAL`, and `_UNFINISHED_USERS` and the visibility lists that
  name `//scratch/...`, `//blocks/...` or `//framework_tests/...`, which a
  module that uses Ledare can't be in; what a module registers that Ledare's
  registers as a dev dependency, its LLVM toolchain; Python 3.12 as the root's
  default; and the module's name, `ledare`, which the template's labels use.
  Apart from sweeps.
- **The in-process path of the tests,** to revisit once Bazel sweeps exist (the
  lead's decision 3); the sign-off fixtures' part of it is step 4 (the lead's
  decision 10).
- **RBE's configuration** and step R, left to a future proposal (the lead's
  decision of 2026-12-03).
- **conditions.py and the block under test's program** (ledare/spec/dut, Python
  that 476 actions run, which carries conditions.py through
  framework/protocol.py): a proposal of ledare/spec's.
- **What measurement_api.md left open beside this:** the citations at its old
  path, `stress.shift`'s two implementations, session.proto's comment and
  deck.rs's names and words, untouched here.

## How it relates to other work

- **[decisions.md](../../internal/decisions.md)'s "Ledare is a Bazel module that
  other projects use, so none of its tools, ...",** which this MR adds with its
  full entry in blocks.md's "All blocks": the sweep's mechanisms are properties
  of their targets, not of a package's path, and its settings are
  project_template/.bazelrc's, the one that the module needs to load marked
  required, the others optional.
- **[measurement_api.md](measurement_api.md):** its "The Python that step 8
  kept" gave kernel.py's `execute` and session_cache.py, preparation.py's
  `merge`, stages.py, the spec classes and the sweep's launchers to later
  proposals; this one takes the sweep's part of them and leaves the tests'.
- **[layout_in_rust.md](layout_in_rust.md)**'s Decided 18 kept the sweep Python
  and running the checks' programs as processes; as targets, it runs them as the
  build does, with no command line of its own.
- **[cpython_shaped_helpers.md](../cpython_shaped_helpers.md):** nothing moved
  here reproduces CPython. Its Open question 3, the cell model's port, loses one
  of its readers: the sweep draws no layout in process (sweep.py:912-924).
- **[framework_feedback.md](../framework_feedback.md):** "A sweep's report names
  no commit" is answered by a build's outputs, which are the commit's; "A
  `schematic_only` sweep fails every test of a variant whose layout doesn't
  draw" is answered by Decision 6, where the selected tests read no cells; "No
  tool says what a change reruns" is what step 2's gate measures; "The Miller
  OTA's passive-corner checks are a tool that patches the descriptor" landed
  before step 3; "Coupling is coarse to control under `auto`" asks for "a layout
  override per variant of a sweep", which a variant target can take as a block
  does.

## Not chosen

- **A driver of the build's programs from a script that each pool's rule writes,
  run in process** (the first draft's leaning), with the exec-configured
  programs forwarded into a sweep's runfiles: a second description of every
  pool's sequence, which the rule's analysis test would hold to the rule's, and
  Ledare's own scheduler, session cache and failure handling beside Bazel's; and
  no remote execution. Targets give all three of Bazel's, one description.
- **The pool scripts** went with it, as did **the forwarded exec binaries,**
  which existed to make an in-process run use the actions' files: a target's
  actions are those files.
- **Bindings of the pools' programs into Python,** the in-process loop kept: two
  sequences and another build of each crate.
- **Scrubbing the solver actions' cache keys** (A above): no hit across
  packages, as an output's path stays in the key, and never remote execution.
- **The stage's number in the solver target's directories,** as the first
  rewrite had them: a request at two stages was two keys.
- **A store of sessions outside Bazel** (D) and **iterated builds** (E): above.
- **`--experimental_output_paths=strip` for every action:** it changes the bytes
  of every Rust binary once, for no sharing that sweeps need.
- **A rule that refuses a build without path mapping:** no rule can read the
  option, and sessions without it are correct.
- **A sweep's variants allowed any field by their package's path** (`scratch/`):
  a convention of this repository's, which a module that uses Ledare needn't
  have.
- **A sweep file as a `.txtpb` that a macro reads:** a macro can't read a file
  when BUILD files load; the BUILD file is the sweep file, which an agent writes
  as easily, and a generator of the agent's own can write it from any format.
- **One label for the table that builds where all reports did and that reads the
  event file,** as the first rewrite had it: a binary that depends on the
  reports fails to build when a report fails, which is when it must read the
  events.
- **One target of every variant's reports,** as the revised rewrite had it: a
  variant whose analysis fails fails the target whole, so under `--keep_going`
  no variant's reports built, and the event file had the analysis's aborts and
  no failed action to attribute (the review). The entries, a target a report in
  a suite, build apart.
- **One target a variant in the suite,** as the second revision had it: the
  build's events name a variant's root causes together, so the reader gave a
  cause that it couldn't tie to a report to every report missing, and with two
  stages failing, one stage's words filled both columns and the other's were
  lost (the review's two-cause table). One target a report ties each cause to
  the report that waited on it.
- **A public `sweep` argument of `ledare_variant`,** as the second revision had
  it: a consumer in another package passed a sweep's label and placed its child,
  though no sweep was declared at that label (the review).
- **The stages walked at analysis** (the second revision's leaning), rejected by
  the lead's decision 5: a schedule target, a link of dormant labels and a walk
  for each pool, whose materializers read the block's provider and the stage
  that the configuration names, and choose the next stage. The prototype showed
  it: a variant that states none took its block's five stages, and the 1,147
  pools analysed in 1.9 s and 78 MB more retained heap, about what the stated
  count costs. But it needs `--experimental_dormant_deps` on every adopting
  project's command line, without which the `.bzl` file fails to load
  (`'attr' value has no field or method 'dormant_label'`), and turning it on
  reloads every package once; and Bazel's compatibility policy lets an
  experimental API change or go in any release. Its toy is
  `scratch/depth_walk/`.
- **A sweep's variant guarded by visibility and an unusable `name`,** as the
  revised rewrite had it: an alias in the sweep's package re-exports its private
  library, and a variant built on the alias is public (the review).
- **A variant's stages padded to the most that any block declares,** as the
  revised rewrite had it: a block may declare more, whose variant then plans
  stages that the padding never declares (the review's five-stage base).
- **`grid`'s names without units:** `{"um": 1}` and `{"nm": 1}` named one
  variant, which kept one of the two silently (the review).

## The prototype's files

The prototype predates step 2 of
[symbolic_block_macros.md](symbolic_block_macros.md), which took the dicts from
`ledare_block` and `ledare_variant`: its macro below states a variant's
parameters as `parameters = {pdk: parameters}`, which now reach the variant as
the file that a `ledare_values` writes, named in its `parameters_files`
([What the macro expands to](#what-the-macro-expands-to)).

`scratch/sweeps/BUILD.bazel`:

```starlark
load("@rules_python//python:py_binary.bzl", "py_binary")

py_binary(
    name = "sweep_table",
    srcs = ["sweep_table.py"],
    tags = [
        "manual",
        "no-typecheck",
    ],
    visibility = ["//scratch:__subpackages__"],
    deps = [
        "//ledare/sweep",
        "//ledare/sweep:sweep_py_pb2",
        "//third_party/python:protobuf",
    ],
)
```

`scratch/sweeps/sweep.bzl`:

```starlark
"""A sweep as Bazel targets (prototype): each variant a `ledare_variant` of
the block, on one PDK, with a top-level target of each of its reports,
`<name>_<variant>_<field>_entry`, whose output is the report; `<name>`, a
test suite of the entries, which Bazel expands into one top-level target a
report, so that each report is analysed and built whatever another does,
and the build's events name each one's own root causes; and `<name>_all`,
the table of them all, built where every report did."""

load("//ledare:ledare.bzl", "ledare_variant")

def _part(value):
    return ("%s" % value).replace(".", "p").replace("-", "m").lower()

def _leaf(value):
    """A quantity, a dict of one unit and a number, as its number and its
    unit, so that `{"um": 1.5}` is `1p5um` and `{"nm": 1}` `1nm`; a scalar
    as itself; else None."""
    if type(value) == "dict":
        if len(value) == 1:
            unit, number = value.items()[0]
            if type(number) in ("int", "float"):
                return _part(number) + unit.lower()
        return None
    return _part(value)

def _name(value):
    """A part of a target's name for a parameter's value: a quantity or a
    scalar as `_leaf` names it; a message's fields as each field's name and
    value, in their order (`fingers8_w16um`). A message within a message
    fails: name such variants in a dict."""
    found = _leaf(value)
    if found != None:
        return found
    parts = []
    for key in sorted(value):
        part = _leaf(value[key])
        if part == None:
            fail("grid: %r nests a message, which grid can't name; name the variants in a dict" % (value,))
        parts.append(key + part)
    return "_".join(parts)

def grid(**axes):
    """Every combination of `axes`, each a list of a field's values, as
    {variant name: parameters}, the name made of the fields and values.
    Two values that would name one variant fail, naming both."""
    variants = {"": {}}
    for field in sorted(axes):
        made = {}
        for name, params in variants.items():
            for value in axes[field]:
                variant = (name + "_" if name else "") + field + _name(value)
                if variant in made:
                    fail("grid: %s's values %r and %r both name the variant `%s`; give the values in one unit, or name the variants in a dict" % (
                        field,
                        made[variant][field],
                        value,
                        variant,
                    ))
                made[variant] = dict(params, **{field: value})
        variants = made
    return variants

# The reports of a variant on a PDK that the table reads, by its record's
# field, and each target's suffix.
_REPORTS = {
    "drc": "drc_report",
    "electromigration": "electromigration_report",
    "extracted": "postlayout_report",
    "lvs": "lvs_report",
    "matching": "matching_report",
    "schematic": "report",
    "signoff": "signoff_report",
    "symmetry": "symmetry_report",
    "voltages": "voltages_report",
}

def _wanted(reports):
    # Each report target's report file, by its target's name.
    found = []
    for target in reports:
        wanted = (target.label.name + ".binpb", target.label.name + "_0.txtpb")
        found += [file for file in target[DefaultInfo].files.to_list() if file.basename in wanted]
    return found

def _entry_impl(ctx):
    # A test only so that the suite expands it into a top-level target of
    # its own, whose events name its report's root causes; it passes where
    # its report built, which its outputs are.
    reports = _wanted([ctx.attr.report])
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(run, "#!/bin/sh\nexit 0\n", is_executable = True)
    return [DefaultInfo(
        executable = run,
        files = depset(reports + [run]),
        runfiles = ctx.runfiles(files = reports),
    )]

_sweep_entry_test = rule(
    implementation = _entry_impl,
    test = True,
    attrs = {"report": attr.label()},
)

def _all_impl(ctx):
    reports = []
    args = ctx.actions.args()
    table = ctx.actions.declare_file(ctx.label.name + ".txt")
    record = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    args.add("--table", table)
    args.add("--record", record)
    args.add("--block", ctx.attr.block)
    args.add("--pdk", ctx.attr.pdk)
    for target, variant_field in ctx.attr.reports.items():
        variant, field = variant_field.split("|")
        for found in _wanted([target]):
            reports.append(found)
            args.add("--report=%s|%s|%s" % (variant, field, found.path))
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [args],
        inputs = reports,
        outputs = [table, record],
        mnemonic = "SweepTable",
    )
    return [DefaultInfo(files = depset([table, record]))]

_sweep_all = rule(
    implementation = _all_impl,
    attrs = {
        "block": attr.string(),
        "pdk": attr.string(),
        "reports": attr.label_keyed_string_dict(),
        "_tool": attr.label(default = "//scratch/sweeps:sweep_table", executable = True, cfg = "exec"),
    },
)

def _manifest_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "\n".join(ctx.attr.lines) + "\n")
    return [DefaultInfo(files = depset([out]))]

# The sweep's own targets, by label, which the reader reads the event file
# by: each entry's label, its variant and its check; and each variant's own
# targets, whose analysis failing is the variant's. Labels as strings, so
# that it depends on none of them and builds whatever they do.
_sweep_manifest = rule(
    implementation = _manifest_impl,
    attrs = {"lines": attr.string_list()},
)

def _broken_impl(ctx):
    fail(ctx.attr.reason)

# Stands in for a target whose analysis fails.
_broken = rule(implementation = _broken_impl, attrs = {"reason": attr.string()})

def _stand_in(report, field, srcs = [], cmd = "cp $< $@"):
    # A report's stand-in, `report` without its `:`, named as the reader
    # places it, which waits on `srcs` or fails by `cmd`.
    native.genrule(
        name = report,
        srcs = srcs,
        outs = [report + ("_0.txtpb" if field in ("schematic", "extracted") else ".binpb")],
        cmd = cmd,
        testonly = True,
        tags = ["manual"],
    )

def ledare_sweep(name, block, pdk, variants, has_layout = True, failing = {}, fields = None):
    """A sweep of `block` on `pdk`: a `ledare_variant` for each of
    `variants`, {name: parameters}, named `<name>_<variant>`; a top-level
    target of each of its reports, `<name>_<variant>_<field>_entry`;
    `<name>`, the suite of the entries; and `<name>_all`, the table.
    `failing` maps a variant to how its reports fail, to show it in the
    table: "lvs", "drc" or "signoff", that report's action fails, the
    LVS report's holding the words in its `result`, the sign-off report's in
    its repeated `errors`, the DRC report's in no field; "analysis", its LVS
    report's analysis fails; "shared", its spec report before layout waits
    on a shared target, in another package, that fails, as a solver stage
    that variants share would; "two", that, and its spec report after
    layout on another shared target that fails; "whole", every report waits
    on a target whose analysis fails, as a variant's own would. `fields`,
    if given, are the checks that it makes entries of, as a sweep without
    layout has its spec check before layout alone; and `<name>_manifest`
    lists the sweep's own targets for the reader."""
    entries = []
    every = {}
    lines = []

    def label(target):
        return str(native.package_relative_label(target))
    for variant, parameters in variants.items():
        target = name + "_" + variant
        ledare_variant(
            name = target,
            block = block,
            parameters = {pdk: parameters},
            has_layout = has_layout,
            visibility = ["//visibility:private"],
        )
        how = failing.get(variant)

        # The variant's own targets: its `name`, its parameters and
        # requirements, its code without its layout's.
        own = [target, target + "_schematic", "%s_%s_parameters" % (target, pdk), "%s_%s_requirements" % (target, pdk)]
        if how == "whole":
            own.append(target + "_broken")
        lines += ["own %s %s" % (label(found), variant) for found in own]
        if how == "whole":
            _broken(
                name = target + "_broken",
                reason = "a stand-in for a variant whose analysis fails",
                tags = ["manual"],
            )
        for field, suffix in _REPORTS.items():
            if not has_layout and field != "schematic":
                continue
            if fields != None and field not in fields:
                continue
            report = "%s_%s_%s" % (target, pdk, suffix)
            if how == "lvs" and field == "lvs":
                report += "_failing"
                _stand_in(report, field, cmd = "echo 'netgen stopped: a stand-in for an LVS action that fails' >&2; exit 1")
            elif how in ("drc", "signoff") and field == how:
                report += "_failing"
                _stand_in(report, field, cmd = "echo '%s stopped: a stand-in for a %s action that fails' >&2; exit 1" % (field, field))
            elif how == "analysis" and field == "lvs":
                report += "_failing"
                _broken(
                    name = report,
                    reason = "a stand-in for a report whose analysis fails",
                    tags = ["manual"],
                )
            elif how in ("shared", "two") and field == "schematic":
                report += "_failing"
                _stand_in(report, field, srcs = ["//scratch/sweeps/shared:stage"])
            elif how == "two" and field == "extracted":
                report += "_failing"
                _stand_in(report, field, srcs = ["//scratch/sweeps/shared:post_stage"])
            elif how == "whole":
                report += "_failing"
                _stand_in(report, field, srcs = [":" + target + "_broken"])
            every[":" + report] = variant + "|" + field
            _sweep_entry_test(
                name = "%s_%s_entry" % (target, field),
                report = ":" + report,
                tags = ["manual"],
            )
            entries.append(":%s_%s_entry" % (target, field))
            lines.append("entry %s %s %s" % (label("%s_%s_entry" % (target, field)), variant, field))
    native.test_suite(name = name, tests = entries, tags = ["manual"])
    _sweep_manifest(name = name + "_manifest", lines = lines, tags = ["manual"])
    _sweep_all(name = name + "_all", block = block, pdk = pdk, reports = every, tags = ["manual"], testonly = True)
```

`scratch/sweeps/sweep_table.py`:

```python
"""The table of a sweep's variants, as a SweepReport assembled of their
reports and rendered by the sweep's own `table`: given the reports
(`--report`), as the table's action is; or read from a build's event file
(`--events`) of the sweep's suite, whose entries, a top-level target of each
report, Bazel analyses and builds apart. The sweep's manifest (`--manifest`)
lists its own targets by label, each entry with its variant and its check,
and each variant's own targets: the reader takes those labels and no other,
so another sweep's entries in the same event file are none of its. Of each
entry, its report where it built, and where it didn't, its own root causes,
which its events name: the target whose analysis failed it (`aborted`), or
the failed actions that it waited on, a report's own or a shared solver
stage's. A cause goes to the report of each entry that names it, and to
nothing else, but the analysis failure of one of a variant's own targets,
which is the variant's error, once."""

import argparse
import json
import sys
from pathlib import Path
from urllib.parse import unquote, urlparse

from google.protobuf import text_format

from ledare.sweep import sweep, sweep_pb2

def canonical(label: str) -> str:
    """A label as the event file writes one of the main repository's:
    without Starlark's `@@` before `//`."""
    return label[2:] if label.startswith("@@//") else label


def read_manifest(path: Path) -> tuple[dict[str, tuple[str, str]], dict[str, str]]:
    """The sweep's entries, {label: (variant, check)}, and its variants'
    own targets, {label: variant}, from its manifest."""
    entries: dict[str, tuple[str, str]] = {}
    own: dict[str, str] = {}
    for line in path.read_text().splitlines():
        kind, *rest = line.split()
        if kind == "entry":
            label, variant, field = rest
            entries[canonical(label)] = (variant, field)
        elif kind == "own":
            label, variant = rest
            own[canonical(label)] = variant
    return entries, own


def _words(action: dict, console: str) -> str:
    """A failed action's words: its stderr, which Bazel keeps in a
    temporary file that the next command deletes, so as the console printed
    it, after the failure's own message, in the event file's progress; else
    the failure's message."""
    message = action.get("failureDetail", {}).get("message", "")
    uri = action.get("stderr", {}).get("uri", "")
    if uri.startswith("file://"):
        found = Path(unquote(urlparse(uri).path))
        if found.exists():
            return found.read_text().strip() or message
    at = console.find(message) if message else -1
    if at >= 0:
        said = []
        for line in console[at + len(message) :].splitlines()[1:]:
            # Bazel's own lines, which follow the action's in the console.
            if line.startswith(("[", "INFO:", "ERROR:", "WARNING:", "DEBUG:", "Analyzing:", "Loading:", "Computing", "Fetching", "Target ")):
                break
            said.append(line)
        if "\n".join(said).strip():
            return "\n".join(said).strip()
    return message.splitlines()[0] if message else ""


def from_events(
    path: Path, manifest: Path
) -> tuple[list[tuple[str, str, str]], dict[tuple[str, str], str], dict[str, str]]:
    """Of a build's event file, for the sweep whose manifest is `manifest`:
    the reports that it made, each (variant, check, path); each report's
    failure, by variant and check, from its own entry's root causes; and
    each variant's own failure, the analysis failure of one of its own
    targets."""
    entries, own = read_manifest(manifest)
    sets: dict[str, dict] = {}
    built: dict[tuple[str, str], list[str]] = {}
    # Each entry's root causes: ("action", label, output) or ("analysis",
    # label), in the order that its events name them.
    causes: dict[tuple[str, str], list[tuple[str, ...]]] = {}
    aborted: dict[str, str] = {}
    actions: dict[tuple[str, str], dict] = {}
    unnamed: set[tuple[str, str]] = set()
    console: list[str] = []
    for line in path.read_text().splitlines():
        event = json.loads(line)
        console.append(event.get("progress", {}).get("stderr", ""))
        key = event.get("id", {})
        kind = next(iter(key), "")
        found = key.get(kind, {})
        label = canonical(found.get("label", "")) if isinstance(found, dict) else ""
        if kind == "namedSet":
            sets[found["id"]] = event.get("namedSetOfFiles", {})
        elif kind == "actionCompleted":
            actions[(found.get("label", ""), found.get("primaryOutput", ""))] = event.get("action", {})
        elif kind == "configuredLabel" and "aborted" in event:
            aborted[label] = event["aborted"].get("description", "")
        # The sweep's own entries alone, by their exact labels.
        where = entries.get(label) if "aspect" not in found else None
        if where is None:
            continue
        named = causes.setdefault(where, [])
        if kind == "targetConfigured" and "aborted" in event:
            # Bazel may send an entry's abort twice, once without the target
            # that failed it: the placeholder goes where no event names one.
            for child in event.get("children", []):
                if "configuredLabel" in child:
                    cause = ("analysis", canonical(child["configuredLabel"]["label"]))
                    if cause not in named:
                        named.append(cause)
            unnamed.add(where)
        elif kind == "targetCompleted":
            for group in event.get("completed", {}).get("outputGroup", []):
                if group.get("name") == "default":
                    built.setdefault(where, []).extend(fileset["id"] for fileset in group.get("fileSets", []))
            for child in event.get("children", []):
                if "actionCompleted" in child:
                    found_cause = child["actionCompleted"]
                    cause = ("action", found_cause.get("label", ""), found_cause.get("primaryOutput", ""))
                    if cause not in named:
                        named.append(cause)
    for where in unnamed:
        if not any(cause[0] == "analysis" for cause in causes[where]):
            causes[where].append(("analysis", ""))
    reports: list[tuple[str, str, str]] = []
    for (variant, field), ids in built.items():
        # An entry's report is the report file among its own outputs.
        seen: set[str] = set()
        pending = list(ids)
        while pending:
            found_id = pending.pop()
            if found_id in seen:
                continue
            seen.add(found_id)
            files = sets.get(found_id, {})
            pending += [nested["id"] for nested in files.get("fileSets", [])]
            for file in files.get("files", []):
                uri = file.get("uri", "")
                if file.get("name", "").endswith((".binpb", ".txtpb")) and uri.startswith("file://"):
                    reports.append((variant, field, unquote(urlparse(uri).path)))
    printed = "".join(console)

    def said(cause: tuple[str, ...]) -> str:
        if cause[0] == "analysis":
            lines = aborted.get(cause[1], "").strip().splitlines()
            return f"analysis of {cause[1] or 'its target'} failed: {lines[-1] if lines else ''}"
        action = actions.get((cause[1], cause[2]), {})
        return f"{cause[1]} ({action.get('type', 'action')}) failed: {_words(action, printed)}"

    failed: dict[tuple[str, str], str] = {}
    errors: dict[str, list[str]] = {}
    for (variant, field), named in causes.items():
        mine = []
        for cause in named:
            if cause[0] == "analysis" and own.get(cause[1]) == variant:
                # One of the variant's own targets failed to analyse: the
                # variant's error, once, whichever entries name it.
                if said(cause) not in errors.setdefault(variant, []):
                    errors[variant].append(said(cause))
            else:
                mine.append(said(cause))
        if mine:
            failed[(variant, field)] = "; ".join(mine)
    return reports, failed, {variant: "; ".join(said_) for variant, said_ in errors.items()}


# A check's column, by its record's field.
COLUMNS = {
    "drc": "DRC",
    "lvs": "LVS",
    "symmetry": "sym",
    "matching": "match",
    "electromigration": "em",
    "signoff": "signoff",
    "voltages": "volts",
}


def record_failure(variant: sweep_pb2.VariantReport, field: str, error: str, unheld: dict[tuple[str, str], str]) -> None:
    """A check that failed to build, `field` of `variant`, as its own report
    says a check that couldn't measure, so that its column says so and the
    variant's other columns stand: its `error`; an LVS report's `result`;
    a repeated `errors`' element, a spec report's test error or a sign-off
    report's reason; or, for a report that has none of these, as DRC's and
    symmetry's, in `unheld`, which the table marks and lists."""
    message = getattr(variant, field)
    named = message.DESCRIPTOR.fields_by_name
    if "error" in named and named["error"].type == named["error"].TYPE_STRING:
        message.error = error
    elif "result" in named:
        # An LVS report's words, as an LVS that couldn't be verified
        # records them (sweep.py's `extracted.UnverifiedError`).
        message.result = error
    elif "errors" in named and named["errors"].message_type is not None:
        element = message.errors.add()
        fields = element.DESCRIPTOR.fields_by_name
        if "test" in fields:
            element.test = "(its build)"
        for name in ("message", "reason"):
            if name in fields:
                setattr(element, name, error)
                break
    else:
        unheld[(variant.name, field)] = error


def table(report: sweep_pb2.SweepReport, unheld: dict[tuple[str, str], str]) -> str:
    """`sweep.table`'s, with each check in `unheld` "error" in its column,
    the variant's other columns standing, and the words listed under the
    table; and a variant's layout's columns shown where any of its layout's
    checks has a report or failed, not only where its DRC report is. What
    step 0 makes of `sweep.table` itself, with a field of the record for
    the words."""
    text = sweep.table(report, [], {})
    if not unheld:
        return text
    _, _, rest = text.partition("\n\n")
    expectations: list[tuple[str, str]] = []
    for variant in report.variants:
        for spec_report in (variant.schematic, variant.extracted):
            for summary in spec_report.expectations:
                if (summary.test, summary.label) not in expectations:
                    expectations.append((summary.test, summary.label))
    header = ["variant", "size µm", *COLUMNS.values(), *(label for _, label in expectations)]
    rows = [header]
    for variant in report.variants:
        if variant.error:
            rows.append([variant.name, "error: " + variant.error.splitlines()[-1]])
            continue

        def failed(field: str, name: str = variant.name) -> bool:
            return (name, field) in unheld

        has_layout = any(variant.HasField(field) or failed(field) for field in ("drc", "lvs", "extracted"))
        row = [
            variant.name,
            f"{variant.width_um:.1f}x{variant.height_um:.1f}" if has_layout else "-",
            "error" if failed("drc") else str(variant.drc.violations) if variant.HasField("drc") else "-",
            ("ok" if variant.lvs.netlists_match and variant.lvs.properties_match else "FAIL") if variant.HasField("lvs") else "-",
            "error" if failed("symmetry") else sweep._symmetry(variant.symmetry) if variant.HasField("symmetry") else "-",
            sweep._matching(variant.matching) if variant.HasField("matching") else "-",
            sweep._electromigration(variant.electromigration) if variant.HasField("electromigration") else "-",
            sweep._signoff(variant.signoff) if variant.HasField("signoff") else "-",
            sweep._volts(variant, [], {}),
        ]
        for test, label in expectations:
            cell = sweep._cell(variant.schematic, test, label)
            if variant.HasField("extracted"):
                cell += " / " + sweep._cell(variant.extracted, test, label)
            row.append(cell)
        rows.append(row)
    widths = [max(len(row[i]) for row in rows if i < len(row)) for i in range(len(header))]
    lines = ["  ".join(cell.ljust(widths[i]) if i < len(widths) else cell for i, cell in enumerate(row)).rstrip() for row in rows]
    listed = [f"  {name}, {COLUMNS.get(field, field)}: {error.splitlines()[-1]}" for (name, field), error in sorted(unheld.items())]
    return "\n".join(lines) + "\n\n" + rest + "\n\nCheck errors:\n" + "\n".join(listed)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--table", required=True)
    parser.add_argument("--record", required=True)
    parser.add_argument("--block", default="")
    parser.add_argument("--pdk", default="")
    parser.add_argument("--report", action="append", default=[])
    parser.add_argument("--events", type=Path)
    parser.add_argument("--manifest", type=Path, help="the sweep's `<name>_manifest.txt`, with --events")
    args = parser.parse_args(argv)
    report = sweep_pb2.SweepReport(block=args.block, pdk=args.pdk)
    given = [tuple(found.split("|")) for found in args.report]
    failed: dict[tuple[str, str], str] = {}
    errors: dict[str, str] = {}
    if args.events is not None:
        from_build, failed, errors = from_events(args.events, args.manifest)
        given += from_build
    variants: dict[str, sweep_pb2.VariantReport] = {}

    def of(name: str) -> sweep_pb2.VariantReport:
        if name not in variants:
            variants[name] = report.variants.add(name=name)
        return variants[name]

    for name, field, path in sorted(given):
        message = getattr(of(name), field)
        data = Path(path).read_bytes()
        if path.endswith(".txtpb"):
            text_format.Merge(data.decode(), message)
        else:
            message.MergeFromString(data)
    # A check that failed to build is that check's, in its own column, as
    # the sweep records a check that couldn't measure (sweep.py's
    # `_failed`), and the variant's other columns stand; the variant's own
    # error is the analysis failure of one of its own targets alone.
    unheld: dict[tuple[str, str], str] = {}
    for (name, field), error in sorted(failed.items()):
        record_failure(of(name), field, error, unheld)
    for name, error in sorted(errors.items()):
        of(name).error = error
    Path(args.table).write_text(table(report, unheld) + "\n")
    Path(args.record).write_text(text_format.MessageToString(report))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
```

`scratch/sweeps/four/BUILD.bazel`, `scratch/sweeps/attr/BUILD.bazel`,
`scratch/sweeps/single/BUILD.bazel` and `scratch/sweeps/shared/BUILD.bazel`:

```starlark
load("//scratch/sweeps:sweep.bzl", "ledare_sweep")

# Four variants of the inverter on gf180mcuD: its own parameters; the same
# circuit with a well tap between its rows, which changes the layout alone;
# a wider NMOS; a wider PMOS.
ledare_sweep(
    name = "inv",
    block = "//blocks/inverter",
    pdk = "gf180mcuD",
    variants = {
        "base": {},
        "tap": {"well_tap_between_rows": True},
        "wn1p5": {"wn": {"um": 1.5}},
        "wp3p0": {"wp": {"um": 3.0}},
    },
)
```

```starlark
load("//scratch/sweeps:sweep.bzl", "ledare_sweep")

# Nine variants of the inverter on gf180mcuD: one healthy; one whose LVS
# action fails; one whose DRC action fails; one whose sign-off action fails;
# one whose LVS report fails to analyse; two whose spec
# report before layout waits on a shared stage that fails; one whose spec
# reports before and after layout wait on two shared stages that fail; and
# one whose every report fails to analyse, as a variant's own analysis would.
ledare_sweep(
    name = "inv",
    block = "//blocks/inverter",
    pdk = "gf180mcuD",
    failing = {
        "tap": "lvs",
        "drc": "drc",
        "signoff": "signoff",
        "wn1p5": "analysis",
        "wp3p0": "shared",
        "wp3p5": "shared",
        "wn2p0": "two",
        "wp4p0": "whole",
    },
    variants = {
        "base": {},
        "tap": {"well_tap_between_rows": True},
        "drc": {},
        "signoff": {},
        "wn1p5": {"wn": {"um": 1.5}},
        "wp3p0": {"wp": {"um": 3.0}},
        "wp3p5": {"wp": {"um": 3.5}},
        "wn2p0": {"wn": {"um": 2.0}},
        "wp4p0": {"wp": {"um": 4.0}},
    },
)
```

```starlark
load("//scratch/sweeps:sweep.bzl", "ledare_sweep")

# Two sweeps of one package, built together, the one's name a prefix of the
# other's: `single`, and `single_other`, whose variant `bad` makes the
# entries `single_other_bad_*`, which a reader of `single` by name prefix
# took for a variant `other_bad` of `single`. Each has the spec check before
# layout alone, as a sweep without layout has, and a variant whose one
# action fails, which is that check's failure, not the variant's.
ledare_sweep(
    name = "single",
    block = "//blocks/inverter",
    failing = {"bad": "shared"},
    fields = ["schematic"],
    pdk = "gf180mcuD",
    variants = {
        "bad": {"wp": {"um": 3.0}},
        "ok": {},
    },
)

ledare_sweep(
    name = "single_other",
    block = "//blocks/inverter",
    failing = {"bad": "shared"},
    fields = ["schematic"],
    pdk = "gf180mcuD",
    variants = {"bad": {"wn": {"um": 1.5}}},
)
```

```starlark
# Stands in for a shared solver stage that fails: a target in a package of
# no variant's, which two variants' reports wait on.
genrule(
    name = "stage",
    outs = ["stage.txtpb"],
    cmd = "echo 'ngspice stopped: a stand-in for a shared solver stage that fails' >&2; exit 1",
    tags = ["manual"],
    testonly = True,
    visibility = ["//scratch/sweeps:__subpackages__"],
)

# Another shared stage that fails, which a spec report after layout waits
# on, beside a spec report before layout that waits on `stage`.
genrule(
    name = "post_stage",
    outs = ["post_stage.txtpb"],
    cmd = "echo 'ngspice stopped: a stand-in for a post-layout solver stage that fails' >&2; exit 1",
    tags = ["manual"],
    testonly = True,
    visibility = ["//scratch/sweeps:__subpackages__"],
)
```

`scratch/sweeps/names/BUILD.bazel` and `scratch/sweeps/names_dup/BUILD.bazel`:

```starlark
load("//scratch/sweeps:sweep.bzl", "grid")

# The review's grid: one value in micrometers, one in nanometers.
print(sorted(grid(wn = [{"um": 1}, {"nm": 1}]).keys()))

print(sorted(grid(
    input = [{"w": {"um": 16}, "fingers": 8}],
    wp = [{"um": 2.5}, {"um": 3.0}],
).keys()))
```

```starlark
load("//scratch/sweeps:sweep.bzl", "grid")

# Two values that would name one variant.
print(grid(mode = ["1", 1]))
```

`scratch/sweeps/n10`, `n50` and `n200` are the same call as `four`'s with
`variants = grid(wn = [...], wp = [...])` of 5 x 2, 10 x 5 and 20 x 10 widths.

`scratch/ca/BUILD.bazel`, `plan.sh` and `solve.sh`:

```starlark
exports_files(["plan.sh", "solve.sh"])

# The solver tool as an output, built in the exec configuration, to see
# whether a pool's configuration reaches it.
genrule(
    name = "solve_built",
    srcs = ["solve.sh"],
    outs = ["solve_built.sh"],
    cmd = "cp $< $@",
    executable = True,
    visibility = ["//visibility:public"],
)

load(":store.bzl", "reset_tool")

reset_tool(
    name = "solve_reset",
    tool = ":solve_built",
    visibility = ["//visibility:public"],
)
```

```sh
#!/bin/sh
# Writes each content as a request named by its SHA-256.
out=$1; shift
mkdir -p "$out"
for c in "$@"; do
  d=$(printf %s "$c" | sha256sum | cut -c1-64)
  printf %s "$c" > "$out/$d.binpb"
done
```

```sh
#!/bin/sh
# Stands in for the kernel: its result is a function of the request alone.
for a in "$@"; do
  case $a in
    --request=*) req=${a#--request=} ;;
    --output=*) out=${a#--output=} ;;
  esac
done
{ echo solved; cat "$req"; } > "$out"
```

`scratch/ca/store/BUILD.bazel`, `scratch/ca/s0/BUILD.bazel` and
`scratch/ca/s1/BUILD.bazel`:

```starlark
package(default_visibility = ["//visibility:public"])

load("//scratch/ca:store.bzl", "toy_store_solve")

# Which pool the solver target is built for, set by a transition.
label_flag(
    name = "which",
    build_setting_default = ":none",
)

filegroup(name = "none")

toy_store_solve(
    name = "solve",
    plan = ":which",
    tags = ["manual"],
)
```

```starlark
load("//scratch/ca:store.bzl", "toy_plan", "toy_results")

package(default_visibility = ["//visibility:public"])

# A pool whose stage 0 asks for "x".
toy_plan(
    name = "plan",
    contents = ["x", "y"],
    tags = ["manual"],
)

toy_results(
    name = "pool",
    plan = ":plan",
    tags = ["manual"],
)
```

```starlark
load("//scratch/ca:store.bzl", "toy_plan", "toy_results")

package(default_visibility = ["//visibility:public"])

# A pool whose stage 1, after a stage 0 of its own, asks for "x".
toy_plan(
    name = "plan_0",
    contents = ["q"],
    tags = ["manual"],
)

toy_results(
    name = "results_0",
    plan = ":plan_0",
    tags = ["manual"],
)

toy_plan(
    name = "plan_1",
    after = [":results_0"],
    contents = ["x", "w"],
    stage = 1,
    tags = ["manual"],
)

toy_results(
    name = "pool",
    plan = ":plan_1",
    tags = ["manual"],
)
```

`scratch/ca/store.bzl`:

```starlark
"""Content-addressed sessions by a configuration per pool and path mapping:
a pool's planning writes its requests in its own package; the solver step is
one target in a fixed package, //scratch/ca/store:solve, built in a
configuration that names the pool (`which`), whose actions support path
mapping, so that with --experimental_output_paths=strip their paths are
bazel-out/cfg/bin/scratch/ca/store/solve/... for every pool, and a session
keyed by its request alone."""

WHICH = "//scratch/ca/store:which"
NONE = "//scratch/ca/store:none"

def _to_pool_impl(_settings, attr):
    return {WHICH: str(attr.plan)}

# Into a pool's configuration: the solver target's `which` names its plan.
_to_pool = transition(implementation = _to_pool_impl, inputs = [], outputs = [WHICH])

def _reset_impl(_settings, _attr):
    return {WHICH: NONE}

# Back to the base configuration, as a plan is entered, so that a plan and
# what it reads are analysed once, whoever asks.
_reset = transition(implementation = _reset_impl, inputs = [], outputs = [WHICH])

def _toy_plan_impl(ctx):
    # A stage's requests, under the stage's number in the pool's own
    # package, after the stage before's results where there is one.
    requests = ctx.actions.declare_directory("%s/requests_%d" % (ctx.label.name, ctx.attr.stage))
    after = ctx.files.after
    ctx.actions.run(
        executable = ctx.executable._plan,
        arguments = [requests.path] + ctx.attr.contents,
        inputs = after,
        outputs = [requests],
        mnemonic = "ToyPlan",
    )
    return [DefaultInfo(files = depset([requests]))]

toy_plan = rule(
    implementation = _toy_plan_impl,
    cfg = _reset,
    attrs = {
        # The results of the stage before, which a later stage plans after.
        "after": attr.label_list(),
        "contents": attr.string_list(),
        "stage": attr.int(default = 0),
        "_plan": attr.label(default = "//scratch/ca:plan.sh", executable = True, cfg = "exec", allow_single_file = True),
    },
)

def _solve(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    for request in input_directories["requests"].children:
        output = template_ctx.declare_file(request.basename, directory = output_directories["results"])
        args = template_ctx.args()
        args.add(request, format = "--request=%s")
        args.add(output, format = "--output=%s")
        template_ctx.run(
            executable = tools["solve"],
            inputs = [request],
            outputs = [output],
            arguments = [args],
        )

def _store_solve_impl(ctx):
    (found,) = ctx.attr.plan[DefaultInfo].files.to_list()
    # No stage's number: the configuration names the stage, and the solver's
    # paths, mapped, are the same for every pool and stage.
    requests = ctx.actions.declare_directory(ctx.label.name + "/requests")
    copy = ctx.actions.args()
    copy.add_all([found], expand_directories = False)
    copy.add_all([requests], expand_directories = False)
    ctx.actions.run_shell(
        command = "cp -r \"$1\"/. \"$2\"",
        arguments = [copy],
        inputs = [found],
        outputs = [requests],
        mnemonic = "ToyCopy",
    )
    results = ctx.actions.declare_directory(ctx.label.name + "/results")
    ctx.actions.map_directory(
        input_directories = {"requests": requests},
        output_directories = {"results": results},
        tools = {"solve": ctx.attr._solve[DefaultInfo].files_to_run},
        additional_inputs = {},
        additional_params = {},
        mnemonic = "ToySimulate",
        execution_requirements = {"supports-path-mapping": "1"},
        implementation = _solve,
    )
    return [DefaultInfo(files = depset([results]))]

toy_store_solve = rule(
    implementation = _store_solve_impl,
    attrs = {
        # The label_flag `which`, resolved in the pool's configuration.
        "plan": attr.label(),
        "_solve": attr.label(default = "//scratch/ca:solve_reset", executable = True, cfg = "exec"),
    },
)

def _toy_results_impl(ctx):
    (solved,) = ctx.attr._solve
    return [DefaultInfo(files = solved[DefaultInfo].files)]

toy_results = rule(
    implementation = _toy_results_impl,
    attrs = {
        "plan": attr.label(),
        "_solve": attr.label(default = "//scratch/ca/store:solve", cfg = _to_pool),
    },
)

def _reset_tool_impl(ctx):
    found = ctx.attr.tool[DefaultInfo]
    link = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = link, target_file = ctx.executable.tool, is_executable = True)
    return [DefaultInfo(
        executable = link,
        runfiles = ctx.runfiles(files = [ctx.executable.tool]).merge(found.default_runfiles),
    )]

# A tool entered without the pool's setting, so that every pool's
# configuration builds it once, in the plain exec configuration.
reset_tool = rule(
    implementation = _reset_tool_impl,
    cfg = _reset,
    executable = True,
    attrs = {"tool": attr.label(executable = True, cfg = "target", allow_files = True)},
)
```

The scrubbing test, `scratch/ca/defs.bzl`'s `toy_pool` (the same planning and
template in the pool's own package, its arguments as strings) in `scratch/ca/a`
and `b`, built with
`--experimental_remote_scrubbing_config=scratch/ca/scrub.txtpb`:

```text
rules {
  matcher { mnemonic: "ToySimulate" }
  transform {
    omitted_inputs: "^bazel-out/[^/]+/bin/scratch/ca/[^/]+/pool/requests_0/.*"
    arg_replacements { source: "^--request=.*/" target: "--request=" }
    arg_replacements { source: "^--output=.*/" target: "--output=" }
  }
}
```

`scratch/stages/stages.bzl`:

```starlark
"""A pool's stages, as many as its schedule says, declared when BUILD files
load (Decision 9, decided): a block states its schedule; a variant whose
block's isn't Ledare's default, 1 stage, states its count too, as a variant
states `has_layout`, and its analysis checks the count against its block's
provider, failing with the count to state.

A pool `<name>` is a planning round of each stage, `<name>_plan_<n>`, in
the pool's package, and the solver target, in a fixed package, built in a
configuration that names a round (`which`), for each stage but the last,
`<name>_results_<n>`. Ordinary labels and transitions: no materializer."""

# Ledare's default schedule, `simulation_schedule()`'s.
DEFAULT_STAGES = 1

WHICH = "//scratch/stages:which"
NONE = "//scratch/stages:none"

ScheduleInfo = provider(fields = ["block", "stages"])

def _named(label):
    return "//%s:%s" % (label.package, label.name)

def _toy_block_impl(ctx):
    return [ScheduleInfo(block = _named(ctx.label), stages = ctx.attr.stages)]

# A block, with its schedule, as `ledare_block(simulations = ...)`.
toy_block = rule(
    implementation = _toy_block_impl,
    attrs = {"stages": attr.int(mandatory = True)},
)

def _stated(stages, argument):
    return "`%s`" % (argument % stages)

def _toy_variant_impl(ctx):
    base = ctx.attr.base[ScheduleInfo]
    stated = ctx.attr.stages or DEFAULT_STAGES

    # The check: the count that the macro declared the variant's stages
    # by, against its block's schedule, which the variant takes. A sweep's
    # variant names the sweep and its argument, which states the count for
    # every variant of that block that the sweep makes.
    if stated != base.stages:
        said = (
            "states %s" % _stated(ctx.attr.stages, ctx.attr.argument) if ctx.attr.stages else "states no schedule, so its pools have Ledare's default, %d stage," % DEFAULT_STAGES
        )
        where = "on the sweep %s" % ctx.attr.sweep if ctx.attr.sweep else "as a variant states `has_layout`"
        fail("%s %s but its block, %s, has %d stages: state %s, %s" % (
            _named(ctx.label),
            said,
            base.block,
            base.stages,
            _stated(base.stages, ctx.attr.argument),
            where,
        ))
    return [ScheduleInfo(block = base.block, stages = base.stages)]

# A variant, of a block or of a variant, as `ledare_variant`: its schedule
# is its block's, whose count it states unless it is Ledare's default.
toy_variant = rule(
    implementation = _toy_variant_impl,
    attrs = {
        # How the count is stated, with `%d` for it: the variant's own
        # `simulations`, or the sweep's argument that states it.
        "argument": attr.string(default = "simulations = simulation_schedule(stages = %d)"),
        "base": attr.label(mandatory = True, providers = [ScheduleInfo]),
        "stages": attr.int(),
        "sweep": attr.string(),
    },
)

def _reset_impl(_settings, _attr):
    return {WHICH: NONE}

# Back to the build's configuration, as a round is entered, so that a round
# and what it reads are analysed once, whoever asks.
_reset = transition(implementation = _reset_impl, inputs = [], outputs = [WHICH])

def _to_round_impl(_settings, attr):
    return {WHICH: str(attr.plan)}

# Into the configuration that names a round: the solver target's.
_to_round = transition(implementation = _to_round_impl, inputs = [], outputs = [WHICH])

def _plan_impl(ctx):
    found = ctx.attr.block[ScheduleInfo]
    if found.stages != ctx.attr.stages:
        fail("%s: declared for %d stages, but %s has %d" % (ctx.label, ctx.attr.stages, found.block, found.stages))
    final = ctx.attr.stage == ctx.attr.stages
    requests = ctx.actions.declare_directory(ctx.label.name + "/requests")
    contents = ctx.attr.contents or ["%s-%d" % (ctx.label.package + ":" + ctx.label.name, ctx.attr.stage)]
    args = ctx.actions.args()
    args.add_all([requests], expand_directories = False)
    args.add("final" if final else "stage")
    args.add_all(ctx.files.after, expand_directories = False)
    args.add("--")
    args.add_all([] if final else contents)
    ctx.actions.run(
        executable = ctx.executable._plan,
        arguments = [args],
        inputs = ctx.files.after,
        outputs = [requests],
        mnemonic = "ToyPlan",
    )
    return [DefaultInfo(files = depset([requests]))]

# A pool's planning round at `stage`, after the results of the stage before.
toy_plan = rule(
    implementation = _plan_impl,
    cfg = _reset,
    attrs = {
        "after": attr.label_list(),
        "block": attr.label(mandatory = True, providers = [ScheduleInfo]),
        "contents": attr.string_list(),
        "stage": attr.int(mandatory = True),
        "stages": attr.int(mandatory = True),
        "_plan": attr.label(default = "//scratch/stages:plan.sh", executable = True, cfg = "exec", allow_single_file = True),
    },
)

def _solve(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    for request in input_directories["requests"].children:
        output = template_ctx.declare_file(request.basename, directory = output_directories["results"])
        args = template_ctx.args()
        args.add(request, format = "--request=%s")
        args.add(output, format = "--output=%s")
        template_ctx.run(
            executable = tools["solve"],
            inputs = [request],
            outputs = [output],
            arguments = [args],
        )

def _store_solve_impl(ctx):
    (found,) = ctx.attr.plan[DefaultInfo].files.to_list()

    # No stage's number and no pool's name: the configuration names the
    # round, and the solver's paths, mapped, are the same for every one.
    requests = ctx.actions.declare_directory(ctx.label.name + "/requests")
    copy = ctx.actions.args()
    copy.add_all([found, requests], expand_directories = False)
    ctx.actions.run_shell(
        command = "cp -r \"$1\"/. \"$2\"",
        arguments = [copy],
        inputs = [found],
        outputs = [requests],
        mnemonic = "ToyCopy",
    )
    results = ctx.actions.declare_directory(ctx.label.name + "/results")
    ctx.actions.map_directory(
        input_directories = {"requests": requests},
        output_directories = {"results": results},
        tools = {"solve": ctx.attr._solve[DefaultInfo].files_to_run},
        additional_inputs = {},
        additional_params = {},
        mnemonic = "ToySimulate",
        execution_requirements = {"supports-path-mapping": "1"},
        implementation = _solve,
    )
    return [DefaultInfo(files = depset([results]))]

store_solve = rule(
    implementation = _store_solve_impl,
    attrs = {
        # The label flag `which`, resolved in the round's configuration.
        "plan": attr.label(),
        "_solve": attr.label(default = "//scratch/stages:solve_reset", executable = True, cfg = "exec"),
    },
)

def _toy_results_impl(ctx):
    (solved,) = ctx.attr._solve
    return [DefaultInfo(files = solved[DefaultInfo].files)]

# A stage's results: the solver target, in the configuration of `plan`.
toy_results = rule(
    implementation = _toy_results_impl,
    attrs = {
        "plan": attr.label(mandatory = True),
        "_solve": attr.label(default = "//scratch/stages:solve", cfg = _to_round),
    },
)

def _reset_tool_impl(ctx):
    found = ctx.attr.tool[DefaultInfo]
    out = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = out, target_file = ctx.executable.tool, is_executable = True)
    return [DefaultInfo(
        executable = out,
        runfiles = ctx.runfiles(files = [ctx.executable.tool]).merge(found.default_runfiles),
    )]

# A tool entered without `which`, so that it is built once.
reset_tool = rule(
    implementation = _reset_tool_impl,
    cfg = _reset,
    executable = True,
    attrs = {"tool": attr.label(executable = True, cfg = "target", allow_files = True)},
)

def toy_pool(name, block, stages, contents = {}, **kwargs):
    """A pool of `stages` stages, its block's or variant's count, which
    the macro knows when the BUILD file loads: `name_plan_<n>` for each
    round, the last the final one; `name_results_<n>` for each stage's
    results; and `name`, every round's and stage's files."""
    files = []
    for stage in range(stages + 1):
        plan = "%s_plan_%d" % (name, stage)
        toy_plan(
            name = plan,
            after = [":%s_results_%d" % (name, stage - 1)] if stage else [],
            block = block,
            contents = contents.get(str(stage), []),
            stage = stage,
            stages = stages,
            **kwargs
        )
        files.append(":" + plan)
        if stage < stages:
            toy_results(
                name = "%s_results_%d" % (name, stage),
                plan = ":" + plan,
                **kwargs
            )
            files.append(":%s_results_%d" % (name, stage))
    native.filegroup(name = name, srcs = files, **kwargs)

def toy_variant_with_pool(name, base, stages = None, contents = {}, sweep = "", argument = None):
    """A variant and its pool, as `ledare_variant` declares its checks: the
    pool's stages by the count that the variant states, or Ledare's
    default."""
    toy_variant(
        name = name,
        base = base,
        stages = stages or 0,
        sweep = sweep,
        tags = ["manual"],
        **({"argument": argument} if argument else {})
    )
    toy_pool(
        name = name + "_pool",
        block = ":" + name,
        stages = stages or DEFAULT_STAGES,
        contents = contents,
        tags = ["manual"],
    )

def toy_sweep(name, block, variants, simulations = None, children = {}, child_simulations = {}):
    """A sweep, as `ledare_sweep`: a variant of `block` for each of
    `variants`, {variant: {"children": [field, ...]}}, and of the child
    block of each field that a variant changes (`children`, {field: child
    block}), each with its pool. `simulations` states `block`'s count, and
    `child_simulations`, {field: count}, each child's, for every variant of
    it that the sweep makes; a block that the sweep states none for has
    Ledare's default, which its variants' analysis checks."""
    sweep = str(native.package_relative_label(name))
    for variant, given in variants.items():
        target = name + "_" + variant
        for field in given.get("children", []):
            toy_variant_with_pool(
                name = target + "_" + field,
                base = children[field],
                stages = child_simulations.get(field),
                sweep = sweep,
                argument = "child_simulations = {\"%s\": simulation_schedule(stages = %%d)}" % field,
            )
        toy_variant_with_pool(
            name = target,
            base = block,
            stages = simulations,
            sweep = sweep,
        )
```

`scratch/stages/BUILD.bazel`, and `plan.sh` (`solve.sh` is `scratch/ca`'s):

```starlark
load(":stages.bzl", "reset_tool", "store_solve", "toy_block", "toy_pool", "toy_sweep", "toy_variant_with_pool")

package(default_visibility = ["//visibility:public"])

exports_files(["plan.sh", "solve.sh"])

# Which round the solver target is built for.
label_flag(
    name = "which",
    build_setting_default = ":none",
)

filegroup(name = "none")

store_solve(
    name = "solve",
    plan = ":which",
    tags = ["manual"],
)

genrule(
    name = "solve_built",
    srcs = ["solve.sh"],
    outs = ["solve_built.sh"],
    cmd = "cp $< $@",
    executable = True,
)

reset_tool(
    name = "solve_reset",
    tool = ":solve_built",
)

# A block of five solve stages, as simulation_schedule(stages = 5), whose
# pool asks for "x" at its stage 4.
toy_block(
    name = "five",
    stages = 5,
    tags = ["manual"],
)

toy_pool(
    name = "five_pool",
    block = ":five",
    contents = {"4": ["x"]},
    stages = 5,
    tags = ["manual"],
)

# A variant that states 5, asking for "x" at its stage 1, and a variant of
# that variant that states 5.
toy_variant_with_pool(
    name = "five_v",
    base = ":five",
    contents = {"1": ["x"]},
    stages = 5,
)

toy_variant_with_pool(
    name = "five_vv",
    base = ":five_v",
    stages = 5,
)

# Refused at analysis: a variant that states 4, and one that states none,
# whose block's isn't Ledare's default.
toy_variant_with_pool(
    name = "wrong_v",
    base = ":five",
    stages = 4,
)

toy_variant_with_pool(
    name = "none_v",
    base = ":five",
)

# A block of three stages, a child of the five's in the sweeps below.
toy_block(
    name = "three",
    stages = 3,
    tags = ["manual"],
)

# A sweep of the five-stage block, which states its count and its child's:
# each variant's pool has five stages, the child variant's three.
toy_sweep(
    name = "deep",
    block = ":five",
    child_simulations = {"load": 3},
    children = {"load": ":three"},
    simulations = 5,
    variants = {
        "a": {},
        "b": {"children": ["load"]},
    },
)

# Refused at analysis: a sweep of it that states no count, and one that
# states none for the child that a variant changes.
toy_sweep(
    name = "deep_none",
    block = ":five",
    variants = {"a": {}},
)

toy_sweep(
    name = "deep_child_none",
    block = ":five",
    children = {"load": ":three"},
    simulations = 5,
    variants = {"b": {"children": ["load"]}},
)
```

```sh
#!/bin/sh
# A stage's planning round: writes each content as a request named by its
# SHA-256 (none in the final round, which writes `final`), after the
# results of the stage before.
out=$1; kind=$2; shift 2
mkdir -p "$out"
while [ "$1" != "--" ]; do
  ls "$1" > /dev/null; shift
done
shift
[ "$kind" = final ] && echo final > "$out/final"
for c in "$@"; do
  d=$(printf %s "$c" | sha256sum | cut -c1-64)
  printf %s "$c" > "$out/$d.binpb"
done
```

`scratch/stages/m/generate.py`, which writes `scratch/stages/m/BUILD.bazel`:

```python
"""Writes BUILD.bazel here: this repository's pools at a150faf0e as toy pools,
each with the stages that its block or variant states: 476 spec pools (451
of one stage, 3 of two, 6 of three, 16 of four), 76 of them variants' of
one-stage blocks, which state none; 223 electromigration pools of two; 223
channel pools of one; 225 symmetry pools of three. Run from the workspace's
top."""

out = [
    'load("//scratch/stages:stages.bzl", "toy_block", "toy_pool", "toy_variant_with_pool")',
    "",
]
count = 0


def pool(kind: str, stages: int) -> str:
    global count
    name = f"{kind}{count}"
    count += 1
    out.append(f'toy_block(name = "{name}", stages = {stages}, tags = ["manual"])')
    out.append(f'toy_pool(name = "{name}_pool", block = ":{name}", stages = {stages}, tags = ["manual"])')
    return name


ones = [pool("spec", 1) for _ in range(375)]
for stages in [2] * 3 + [3] * 6 + [4] * 16:
    pool("spec", stages)
for block in ones[:76]:
    out.append(f'toy_variant_with_pool(name = "spec{count}", base = ":{block}")')
    count += 1
for _ in range(223):
    pool("em", 2)
for _ in range(223):
    pool("channel", 1)
for _ in range(225):
    pool("symmetry", 3)
with open("scratch/stages/m/BUILD.bazel", "w") as found:
    found.write("\n".join(out) + "\n")
```

`scratch/edges/edges.bzl`:

```starlark
"""Which edges may consume a sweep's variant, checked by a mark in the
block's provider, which an alias forwards and can't remove, and which only
the sweep's macro assigns.

`_edge_block` stands for ledare.bzl's `_block`: a block's `name` (its code in
`deps`) or a variant's (its block's target in `deps`), which forwards the
code and returns EdgeBlockInfo, LedareBlockInfo's stand-in, with `sweep`:
the label of the sweep that made the variant, or "" for every other block
and variant. A sweep's variant may be consumed only as a child of a variant
of the same sweep. `_edge_block` refuses:

- a child marked by another sweep, or by any sweep for a block that no
  sweep made (`children`);
- a block, as a variant's base, that a sweep made (`deps` of a variant);
- a sweep's variant anywhere in its code's dependencies, which the
  `_closure` aspect gathers through `deps` and `data`, as `_depended_on`
  gathers the blocks that a block's code depends on.

Membership: `_edge_block` and `_variant` are private, so no BUILD file can
call them; `edge_block` and `edge_variant`, the public macros, take no
`sweep`; `edge_sweep` assigns its own whole label, repository included,
which no other sweep can have; and EdgeBlockInfo's file is loadable from
this package alone."""

load("@rules_python//python:py_info.bzl", "PyInfo")
load("//scratch/edges/internal:info.bzl", "EdgeBlockInfo")

_ClosureInfo = provider(fields = ["marked"])

def _closure_impl(target, ctx):
    marked = []
    if EdgeBlockInfo in target and target[EdgeBlockInfo].sweep:
        found = target[EdgeBlockInfo]
        marked.append((found.block, found.sweep))
    transitive = []
    for attribute in ("deps", "data"):
        value = getattr(ctx.rule.attr, attribute, [])
        if type(value) == "list":
            transitive += [dep[_ClosureInfo].marked for dep in value if _ClosureInfo in dep]
    return [_ClosureInfo(marked = depset(marked, transitive = transitive))]

# Every sweep's variant in a library's dependencies.
_closure = aspect(implementation = _closure_impl, attr_aspects = ["deps", "data"])

def _check_base(label, base):
    """A variant's base, `base`, its EdgeBlockInfo: no sweep's variant, of
    any sweep, as a sweep makes each variant of the block itself. Every
    rule that reads a variant's base calls this first, as ledare.bzl's
    `_variant_block` checks a variant's block for every rule that builds
    the variant's files from it, so that no target of a variant, built
    directly, reaches a sweep's variant around the check."""
    if base.sweep:
        fail("%s: its block, %s, is a variant that the sweep %s made, which no variant can be a variant of" % (label, base.block, base.sweep))

def _edge_block_impl(ctx):
    (code,) = ctx.attr.deps
    base = code[EdgeBlockInfo] if EdgeBlockInfo in code else None
    sweep = ctx.attr.sweep
    if base:
        _check_base(ctx.attr.block, base)

    # Its code's dependencies, and a variant's base's: no sweep's variant.
    for block, of_sweep in code[_ClosureInfo].marked.to_list():
        fail("%s: its code depends on %s, a variant that the sweep %s made, which no block's code can use" % (ctx.attr.block, block, of_sweep))

    # Its children: a sweep's variant only as a child of a variant of the
    # same sweep, compared by the sweep's whole label, its repository's
    # name included.
    for field, child in ctx.attr.children.items():
        found = child[EdgeBlockInfo]
        if found.sweep and found.sweep != sweep:
            fail("%s: its child `%s`, %s, is a variant that the sweep %s made, which only that sweep's own variants can place" % (ctx.attr.block, field, found.block, found.sweep))
    return [
        EdgeBlockInfo(block = ctx.attr.block, sweep = sweep),
        DefaultInfo(default_runfiles = code[DefaultInfo].default_runfiles),
        code[PyInfo],
    ]

_edge_block = rule(
    implementation = _edge_block_impl,
    attrs = {
        "block": attr.string(mandatory = True),
        "children": attr.string_keyed_label_dict(providers = [EdgeBlockInfo]),
        "deps": attr.label_list(mandatory = True, providers = [PyInfo], aspects = [_closure]),
        "sweep": attr.string(),
    },
)

def _edge_parameters_impl(ctx):
    # A variant's parameters, which read its base's provider directly, as
    # `_block_parameters` reads the base's parameters file, not through the
    # variant's `_edge_block`.
    _check_base(ctx.attr.variant, ctx.attr.base[EdgeBlockInfo])
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "parameters of %s over %s\n" % (ctx.attr.variant, ctx.attr.base[EdgeBlockInfo].block))
    return [DefaultInfo(files = depset([out]))]

_edge_parameters = rule(
    implementation = _edge_parameters_impl,
    attrs = {
        "base": attr.label(mandatory = True, providers = [EdgeBlockInfo]),
        "variant": attr.string(mandatory = True),
    },
)

def _named(label):
    return "//%s:%s" % (label.package, label.name)

def _block(name, deps, children, sweep, tags, visibility):
    _edge_block(
        name = name,
        block = _named(native.package_relative_label(name)),
        children = children,
        deps = deps,
        sweep = sweep,
        tags = tags,
        visibility = visibility,
    )

def _variant(name, base, children, sweep, tags, visibility):
    # A variant: its `name`, and its parameters, which read its base.
    _block(name, [base], children, sweep, tags, visibility)
    _edge_parameters(
        name = name + "_parameters",
        base = base,
        variant = _named(native.package_relative_label(name)),
        tags = tags,
        visibility = visibility,
    )

def edge_block(name, deps, children = {}, tags = ["manual"], visibility = None):
    """A block of no sweep's, as `ledare_block`: its code in `deps`."""
    _block(name, deps, children, "", tags, visibility)

def edge_variant(name, base, children = {}, tags = ["manual"], visibility = None):
    """A variant of no sweep's, as `ledare_variant`: no `sweep`, which only
    `edge_sweep` assigns."""
    _variant(name, base, children, "", tags, visibility)

def edge_sweep(name, variants, visibility = None):
    """A sweep, as `ledare_sweep`: `name`, which holds its label, and a
    variant `name_<variant>` of each of `variants`, {variant: {"base":
    label, "children": {...}}}, each marked with the sweep's own label, its
    repository's name included, as `str` of a Label gives it."""
    sweep = str(native.package_relative_label(name))
    for variant, given in variants.items():
        _variant(
            name + "_" + variant,
            given["base"],
            given.get("children", {}),
            sweep,
            ["manual"],
            visibility,
        )
    native.filegroup(name = name, srcs = [":%s_%s" % (name, variant) for variant in variants], tags = ["manual"])
```

`scratch/edges/internal/info.bzl` (its package's BUILD file holds a comment
alone):

```starlark
"""The block's provider, as LedareBlockInfo: no file outside the package of
the macros can load it, so none can build one or read one
(ledare/block_info.bzl: `visibility(["//ledare/..."])`)."""

visibility(["//scratch/edges"])

EdgeBlockInfo = provider(fields = ["block", "sweep"])
```

`scratch/edges/BUILD.bazel`, `blocks/BUILD.bazel`, `sweep/BUILD.bazel` and
`use/BUILD.bazel` (the `.py` files are empty):

```starlark
# The edge toy: edges.bzl, and check.sh, which analyses each case.
exports_files(["edges.bzl"])
```

```starlark
load("@rules_python//python:py_library.bzl", "py_library")
load("//scratch/edges:edges.bzl", "edge_block")

package(default_visibility = ["//visibility:public"])

# Two blocks of no sweep's: `parent`, whose child `load` is `child`.
py_library(
    name = "child_code",
    srcs = ["child.py"],
    tags = ["manual"],
)

edge_block(
    name = "child",
    deps = [":child_code"],
    tags = ["manual"],
)

py_library(
    name = "parent_code",
    srcs = ["parent.py"],
    tags = ["manual"],
)

edge_block(
    name = "parent",
    children = {"load": ":child"},
    deps = [":parent_code"],
    tags = ["manual"],
)
```

```starlark
load("//scratch/edges:edges.bzl", "edge_sweep", "edge_variant")

# Public, to show that visibility isn't what refuses an edge.
package(default_visibility = ["//visibility:public"])

# What `ledare_sweep(name = "widths", block = "//scratch/edges/blocks:parent",
# ...)` makes of a variant that changes the child: the child's variant and
# the parent's, which places it. Allowed: a sweep's own parent variant.
edge_sweep(
    name = "widths",
    variants = {
        "child_v": {"base": "//scratch/edges/blocks:child"},
        "v": {
            "children": {"load": ":widths_child_v"},
            "base": "//scratch/edges/blocks:parent",
        },
    },
)

# Refused: another sweep's parent variant placing it.
edge_sweep(
    name = "other",
    variants = {
        "v": {
            "children": {"load": ":widths_child_v"},
            "base": "//scratch/edges/blocks:parent",
        },
    },
)

# The review's bypass: public aliases, in the sweep's own package, of its
# variants, and a variant of no sweep built on one.
alias(
    name = "pub",
    actual = ":widths_v",
    tags = ["manual"],
)

alias(
    name = "pub_child",
    actual = ":widths_child_v",
    tags = ["manual"],
)

edge_variant(
    name = "pub_variant",
    base = ":pub",
)
```

```starlark
load("@rules_python//python:py_library.bzl", "py_library")
load("//scratch/edges:edges.bzl", "edge_block", "edge_variant")

# Consumers in another package. Each `no_*` must fail to analyse, naming
# the sweep; each `ok_*` must build.

py_library(
    name = "other_code",
    srcs = ["other.py"],
    tags = ["manual"],
)

# Children.
edge_block(
    name = "ok_child",
    children = {"load": "//scratch/edges/blocks:child"},
    deps = [":other_code"],
    tags = ["manual"],
)

edge_block(
    name = "no_child",
    children = {"load": "//scratch/edges/sweep:widths_child_v"},
    deps = [":other_code"],
    tags = ["manual"],
)

edge_block(
    name = "no_child_alias",
    children = {"load": "//scratch/edges/sweep:pub_child"},
    deps = [":other_code"],
    tags = ["manual"],
)

# Variant bases: each variant's `name`, and its `name_parameters`, which
# reads the base directly.
edge_variant(
    name = "ok_base",
    base = "//scratch/edges/blocks:parent",
)

edge_variant(
    name = "no_base",
    base = "//scratch/edges/sweep:widths_v",
)

edge_variant(
    name = "no_base_alias",
    base = "//scratch/edges/sweep:pub",
)

# Library dependencies: direct, through an alias, through another library,
# and as data.
py_library(
    name = "uses_variant",
    srcs = ["other.py"],
    deps = ["//scratch/edges/sweep:widths_v"],
    tags = ["manual"],
)

py_library(
    name = "uses_alias",
    srcs = ["other.py"],
    deps = ["//scratch/edges/sweep:pub"],
    tags = ["manual"],
)

py_library(
    name = "uses_library",
    srcs = ["helper.py"],
    deps = [":uses_variant"],
    tags = ["manual"],
)

py_library(
    name = "uses_data",
    srcs = ["helper.py"],
    data = ["//scratch/edges/sweep:widths_child_v"],
    tags = ["manual"],
)

edge_block(
    name = "no_library",
    deps = [":uses_variant"],
    tags = ["manual"],
)

edge_block(
    name = "no_library_alias",
    deps = [":uses_alias"],
    tags = ["manual"],
)

edge_block(
    name = "no_library_transitive",
    deps = [":uses_library"],
    tags = ["manual"],
)

edge_block(
    name = "no_library_data",
    deps = [":uses_data"],
    tags = ["manual"],
)
```

The forgeries: `scratch/edges/forge_arg/BUILD.bazel`,
`forge_private/BUILD.bazel`, `forge_provider/forge.bzl` and its BUILD file,
`forge_name/BUILD.bazel` and `forge_dup/BUILD.bazel`:

```starlark
load("//scratch/edges:edges.bzl", "edge_block")

# The review's forgery: a consumer that claims the sweep's label. Refused
# when the file loads: the public macro takes no `sweep`.
edge_block(
    name = "claimed_sweep",
    children = {"load": "//scratch/edges/sweep:pub_child"},
    deps = ["//scratch/edges/use:other_code"],
    sweep = "//scratch/edges/sweep:widths",
)
```

```starlark
# The private constructor, which assigns membership. Refused when the file
# loads: a name that starts with `_` is private to its .bzl file.
load("//scratch/edges:edges.bzl", "_variant")

_variant(
    "claimed_sweep",
    "//scratch/edges/blocks:parent",
    {"load": "//scratch/edges/sweep:pub_child"},
    "//scratch/edges/sweep:widths",
    ["manual"],
    None,
)
```

```starlark
"""A rule of the user's that returns the provider with the sweep's label.
Refused when it loads: the provider's file is loadable from the macros'
package alone."""

load("//scratch/edges/internal:info.bzl", "EdgeBlockInfo")

def _forged_impl(ctx):
    return [EdgeBlockInfo(block = str(ctx.label), sweep = "//scratch/edges/sweep:widths")]

forged = rule(implementation = _forged_impl, attrs = {"children": attr.label_list()})
```

```starlark
load(":forge.bzl", "forged")

forged(
    name = "claimed_sweep",
    children = ["//scratch/edges/sweep:pub_child"],
    tags = ["manual"],
)
```

```starlark
load("//scratch/edges:edges.bzl", "edge_sweep")

# A sweep of the same name in another package: its label is its own, so
# placing the other sweep's child is refused at analysis.
edge_sweep(
    name = "widths",
    variants = {
        "v": {
            "children": {"load": "//scratch/edges/sweep:pub_child"},
            "base": "//scratch/edges/blocks:parent",
        },
    },
)
```

```starlark
load("//scratch/edges:edges.bzl", "edge_sweep")

# Two sweeps of one label: refused when the file loads, as a package can't
# hold two targets of one name.
edge_sweep(
    name = "widths",
    variants = {"a": {"base": "//scratch/edges/blocks:child"}},
)

edge_sweep(
    name = "widths",
    variants = {"b": {"base": "//scratch/edges/blocks:child"}},
)
```

`scratch/edges/check.sh`:

```sh
#!/bin/sh
# Analyses each case of the edge toy alone: `ok` ones must build; refused
# edges must fail naming the sweep; forged memberships must fail as each
# says. Run from the workspace's top.
flags="--jobs=16 --nobuild"
status=0

# The forgeries that fail to load are kept disabled, so that `//...` loads;
# enabled for this run alone.
forged="forge_arg forge_private forge_provider forge_dup"
for d in $forged; do mv scratch/edges/$d/BUILD.bazel.disabled scratch/edges/$d/BUILD.bazel; done
trap 'for d in $forged; do mv scratch/edges/$d/BUILD.bazel scratch/edges/$d/BUILD.bazel.disabled; done' EXIT
for t in //scratch/edges/sweep:widths_v //scratch/edges/use:ok_child //scratch/edges/use:ok_base //scratch/edges/use:ok_base_parameters; do
  if bazel build $flags "$t" > /dev/null 2>&1; then echo "ok   $t builds"; else echo "FAIL $t doesn't build"; status=1; fi
done

# expect <target> <words that its failure must hold>
expect() {
  said=$(bazel build $flags "$1" 2>&1 | grep -E 'Error in [a-z_]+: |Error: |ERROR: .*(not visible|private)' | head -1)
  case $said in
    *"$2"*) echo "ok   $1 refused: $(echo "$said" | sed 's/^.*Error in fail: //; s/^.*Error: //; s/^ERROR: [^ ]*: //' | cut -c1-200)" ;;
    *) echo "FAIL $1: ${said:-built}"; status=1 ;;
  esac
}

# The edges; a variant's `name_parameters`, built directly, reads its base
# without its `name`.
for t in //scratch/edges/sweep:other_v //scratch/edges/sweep:pub_variant \
    //scratch/edges/use:no_child //scratch/edges/use:no_child_alias \
    //scratch/edges/use:no_base //scratch/edges/use:no_base_alias \
    //scratch/edges/sweep:pub_variant_parameters \
    //scratch/edges/use:no_base_parameters //scratch/edges/use:no_base_alias_parameters \
    //scratch/edges/use:no_library //scratch/edges/use:no_library_alias \
    //scratch/edges/use:no_library_transitive //scratch/edges/use:no_library_data; do
  expect "$t" "the sweep @@//scratch/edges/sweep:widths"
done

# Forged membership.
expect //scratch/edges/forge_arg:claimed_sweep "unexpected keyword argument"
expect //scratch/edges/forge_private:claimed_sweep "private"
expect //scratch/edges/forge_provider:claimed_sweep "not visible"
expect //scratch/edges/forge_name:widths_v "the sweep @@//scratch/edges/sweep:widths"
expect //scratch/edges/forge_dup:widths "conflicts with existing"
exit $status
```

The downstream module of the cross-module case, in a directory of its own: its
`.bazelrc` and `.bazelversion` the template's, an empty top `BUILD.bazel`, and
its `MODULE.bazel` and `scratch/edges/sweep/BUILD.bazel` these:

```starlark
module(name = "downstream")

bazel_dep(name = "ledare")
local_path_override(
    module_name = "ledare",
    path = "<this checkout>",
)
```

```starlark
load("@ledare//scratch/edges:edges.bzl", "edge_sweep")

# A sweep declared in another module at the upstream sweep's package path
# and name, placing the upstream sweep's child variant: refused, as its
# label's repository differs.
edge_sweep(
    name = "widths",
    variants = {
        "v": {
            "base": "@ledare//scratch/edges/blocks:parent",
            "children": {"load": "@ledare//scratch/edges/sweep:pub_child"},
        },
    },
)
```

The adopting module, in a directory of its own: its `.bazelrc` is
project_template/.bazelrc as copied, its `.bazelversion` 9.3.3, the template's,
and its `MODULE.bazel`, `BUILD.bazel`, `probe.cc` and `probe_py.py` these. For
the opt-in check, its MODULE.bazel gained
`python = use_extension("@rules_python//python/extensions:python.bzl", "python")`
and `python.toolchain(python_version = "3.12", is_default = True)`, and the
Quantity aspect's and the bootstrap's lines were uncommented.

```starlark
module(name = "adopter")

bazel_dep(name = "ledare")
local_path_override(
    module_name = "ledare",
    path = "<this checkout>",
)

bazel_dep(name = "rules_cc", version = "0.2.17")
bazel_dep(name = "rules_python", version = "1.7.0")
```

```starlark
load("@rules_cc//cc:cc_binary.bzl", "cc_binary")
load("@rules_python//python:py_binary.bzl", "py_binary")

cc_binary(
    name = "probe_cc",
    srcs = ["probe.cc"],
)

py_binary(
    name = "probe_py",
    srcs = ["probe_py.py"],
)
```

```cpp
#include <cstdio>

int main() {
  std::puts("a C++ target of an adopting project");
  return 0;
}
```

```python
print("a Python target of an adopting project")
```

The figures of the disk cache are `scratch/in_process_audit/solver_time.py`,
which reads each action result under the cache's `ac` (its outputs' paths and
`ExecutedActionMetadata`'s execution timestamps), and
`scratch/in_process_audit/distinct_sessions.py`, which reads `pool_gate list`'s
listing (`bazel run //ledare/spec/gate:pool_gate -- list --output=<file>`),
counts its requests by their bytes' SHA-256 and model kind, and sums each one's
recorded run.
