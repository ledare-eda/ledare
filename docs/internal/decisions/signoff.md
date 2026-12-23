<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: sign-off

DRC, LVS, extraction, post-layout specs, the symmetry, matching and
electromigration tests, the voltage, resistor current (with its guideline), poly
(with its guideline) and high-voltage wells' checks, the hot carrier and diode
bias checks, floating conductors, the report of the checks of what sign-off
checks, the sign-off table, the tap distance, the well bias, the device sizes,
the tap contacts, the contact coverage, the redundant cuts, the matched cuts,
the butted taps, the source's distance to its taps, the guard rings, the
U-shaped diffusion, the MOS capacitors' gate area, the speed-critical fanout and
the routing over resistors.

For a new or changed layout check, also scan
[Reports and their tests](#reports-and-their-tests) for the applicable report,
exception and test contracts.
[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## Reports and their tests

**Finished-block checks live in `ledare/signoff`, one Bazel package per check
with several files, and the toolbox's programs that a PDK names in
`ledare/toolbox/signoff` (with DRC's runner alias, report adapter, and
`drc_tool` in `ledare/toolbox/drc`); drawing, extraction and drawing-time checks
stay in `ledare/layout`.** Shared sign-off code and single-file checks stay at
signoff's top level. A program that a PDK's tool or pool entry names is the
toolbox's, with its own crates, its fixtures and its tests: a check's program in
`ledare/toolbox/signoff/<check>`, and the layout pools' planners, their
readings' program and their crate, `signoff_layout_pools`, in
`ledare/toolbox/signoff/pools`. The sign-off program of the fourteen hazards of
the cells and the circuit is in `ledare/toolbox/signoff/program`, with its
Python front (`measuring`) and its tests, and the crates of the three hazards
that only it links, `device_sizes`, `mos_capacitors` and
`speed_critical_fanout`, each in `ledare/toolbox/signoff/<hazard>`; the other
eleven hazards' crates stay in `ledare/signoff`, as the cells (`signoff/cells`),
which the matching check links, run them as checks of their own. What a
framework target reads or links stays in `ledare/signoff/<check>`: the reports'
and the readings' formats, the words, and the code that the framework shares
with a program, as the measuring that the symmetry and matching checks' pools
share with the layout pools (`signoff_measure`, `signoff_prepared`), so that no
framework target depends on the toolbox (pdks_and_tools.md, "Ledare's non-test
code names no PDK or PDK package, ..."). A report program still in
`ledare/signoff` moves there with the PR that configures it from its tool
(proposals/done/pdk_packages.md, "Step 2's toolbox split"). A module that draws
as well as checks, or that drawing imports, stays in layout without being split:
`layout/finish`'s `latchup` crate draws the markers and checks the rings in
`finish`. Only the non-test layout library `extracted` depends on signoff,
through `signoff/lvs`, as the test-only `verified` does too: extraction runs LVS
first. Drawing libraries have no such dependency; layout's tests may run
sign-off checks on their fixtures. The block's own dummy fill lives in
`layout/fill`. The drawing program's `finish` uses the independent
`fill_exclusion` crate in `layout/finish`. Floating-metal extraction and G13's
same-net notch fill stay with extraction and drawing. This separates what makes
a block from what judges it, and keeps each check findable. *Rejected:* checks
under layout (the directory mixes making a block with judging it); a flat
signoff directory (a check's files are spread among unrelated checks); moving
drawing-time checks out of layout (drawing would depend on its finished-block
checks); moving a crate that a framework target links with the program that also
links it (the crate's paths are in every binary that links it, in its panic
messages and the exception tables that the linker keeps, so its framework
readers would rerun too: the symmetry planning for `signoff_measure`, the tables
and views for a report's format); a program of the toolbox's left in
`ledare/signoff` behind an alias (the framework could depend on it unseen).

**Every check of a layout is a build action that writes its report, whether or
not the layout passes, and a test that reads it.** DRC
(`name_<pdk>_drc_report.binpb`), the sign-off checks that read the cells or the
circuit (`_signoff_report.binpb`), the symmetry check (`_symmetry_report`), the
matching check (`_matching_report`), the electromigration check
(`_electromigration_report.binpb`), the voltage check
(`_voltages_report.binpb`), the resistor current check
(`_resistor_currents_report.binpb`) and its guideline's
(`_preferred_resistor_currents_report.binpb`), the poly current check
(`_poly_currents_report.binpb`) and its guideline's
(`_narrow_poly_report.binpb`) and the high-voltage wells'
(`_high_voltage_wells_report.binpb`), the hot carrier check
(`_hot_carriers_report.binpb`) and the diode bias check
(`_diode_bias_report.binpb`) are each an action, as LVS (`_lvs_report`) and the
spec checks are (netlists_and_simulation.md, "A spec check is a build action per
shard, ..."), which writes its report, binary, `<target>.binpb` in `bazel-bin`.
The checks that a PDK lists are actions of one target of the block's on the PDK,
its sign-off reports, `name_<pdk>_signoff_reports` (`signoff_reports`,
ledare/signoff_reports.bzl), which reads the PDK's list (`PdkInfo.checks`) at
analysis and groups its entries into runs, one for each configured tool target
that they name (proposals/done/pdk_packages.md, the user's decisions 12 and 21):
DRC's run is its two actions and answers `drc` and `antenna`, the sign-off
program's answers its fourteen hazards, and each pool check's its own. Each
run's actions are those that the per-check targets declared, the same command
lines, inputs, outputs, mnemonics and output names, which its tool's traits and
the block's files give (`ledare/toolbox/signoff/tools.bzl`), so that folding the
targets reran no report (step 2's 2.7: of building every block's reports and
their readers' arguments, none ran, every one an action cache hit). A run's
report family is its tool's, `drc`, `signoff`, or of a pool check the readings
that its tool states (`readings`), never the key of the first entry that names
the tool, so that the list's order changes no run. The readings are one of those
that the pools' readings program writes (`POOL_READINGS`), and of a tool around
one of Ledare's programs that program's own, as the tool's analysis holds them
by the target that builds its executable, through aliases and Ledare's
`exec_program` symlinks (`LedareProgramInfo`): a program given another check's
readings, of the same message, would find nothing in them and pass with nothing
checked. Another wrapper of the executable hides the program from that check;
closing it for good needs the readings file to state its kind and the program to
refuse another's, which reruns the family's reports and so rides a family's move
to the toolbox (2.14 to 2.17). Of each family, the run that answers the family's
own key (`drc`, or a pool check's), or else the one that answers most keys, then
by its tool's label, writes under today's names, `name_<pdk>_<family>_...`,
which today's readers read; another run of the family, as a second DRC tool's,
writes in a directory of its own under the target's, named by the lowest of its
keys, `name_<pdk>_signoff_reports/<key>/report.binpb` (and of DRC `files`,
`report_run.binpb` and `report_run_files`), as the list's keys are unique and of
`[a-z][a-z0-9_]*`, so that every tool that the list names runs, no two runs'
paths meet, and the list's order renames none. The DRC run reads none of its
tool's configuration, as what a deck's rules mean is its judge's. The sign-off
program's run reads its tool's one configuration file since step 2's 2.17, the
sign-off tool's filled (`--config`; pdks_and_tools.md, "The sign-off program
reads its tool's own configuration, ..."), under today's names. The target gives
an output group of each key that a run answers, named by the key, holding that
run's report, so that `--output_groups=drc` builds DRC's run alone, every run's
report as its default outputs, and a provider, `LedareSignoffReportsInfo`, of
each key's run, status and words, and of each run, which the tables, the tests'
arguments and a sweep's entries read in place of each per-check target, an entry
of each key by its run's report's projection (specs.md, "A sweep's entries of
the sign-off are one for each key ..."). A fault that the rule finds in one run,
a reading that the pool has no file of, an answers' set that the PDK has none
of, a memory that no action may reserve of a tool of any shape, negative ones
among them, which the tool's own analysis leaves to the rule, declares that
run's outputs from an action that fails with the message (`LedareSignoffFault`),
naming the run's keys, in place of failing the target's analysis, so that the
other runs and their readers build. A target without a layout has its
circuit-only sign-off reports, `name_<pdk>_circuit_signoff_reports`, the runs of
the tools that have a circuit's mode ("A target without a layout has a
circuit-only sign-off, ...", below). A report family that the list answers by no
tool, as gf180mcuD's unimplemented high-voltage wells and preferred resistor
currents, has no run and no report: from step 2's 2.7 to its 2.10, while the
per-check tests and the sweeps' per-report entries read every family's report,
such a family was a transitional run of the toolbox's own tool
(`transitional_<family>_tool`), which went with them. *Rejected:* a target per
run, declared when BUILD files load (the PDK's list is read at analysis, and a
target per check is what the folding saves: −2,825 targets); one action for
every check (decision 21, as the decks answer two keys in one run and an edit of
one tool's configuration would rerun every check); dropping an unimplemented
family's report in 2.7 (its per-check test and its sweep's entry would need what
2.8 and 2.10 give, a test of every entry and status entries); a run's family or
its output names by the list's order (an entry put before another of one tool
would read readings that the pool has none of, and a second tool of one family
would fault the first, against decision 21); a secondary run's outputs named by
a suffix to its first key (two runs' names met, `secondary_density`'s run's
files and `secondary_density_report_run`'s, and reordering a run's keys renamed
them); private toolbox aliases of the programs behind symbolic macros, to hold a
tool's readings (the programs are public targets, which a tool may name
directly); the tool's configuration as an input of its run (DRC's would rerun on
an edit of a deck's rules, which only the judge reads, and every report would
rerun for a file that its program doesn't read yet). In step 2's 2.8, the 10
per-check test families (`drc`, `electromigration`, `voltages`,
`resistor_currents`, `preferred_resistor_currents`, `high_voltage_wells`,
`poly_currents`, `narrow_poly`, `hot_carriers`, `diode_bias`) and their argument
rules and suites are folded into one small test per block and PDK,
`name_<pdk>_signoff` (and `name_<pdk>_circuit_signoff` of a target without a
layout), running `//ledare/signoff/judge` over `signoff_arguments`
(`ledare/signoff_test.bzl`), which reads `LedareSignoffReportsInfo`,
`PdkInfo.list`, listed exceptions, estimate reasons (emitting explicit
`--owns-estimate` ownership for shared `estimates_signoff.binpb`, including
layout-only owners in circuit-only mode), transient figures, and DRC deck
configurations (`drc_tool.config`, wired to `//third_party/drc/<pdk>:decks` on
each real PDK; separate from `drc_tool.decks`, which carries the runner's
`drc_config`, so that a file only the judge reads can change without rerunning
DRC; the bundled PDKs' `decks.txtpb` reaches both). The judge writes one JUnit
case per entry of the PDK's list (marking unimplemented and spec-held entries
skipped with their reason per decision 27), prints what the reports say, writes
them as textproto to its undeclared outputs with KLayout's `drc/drc.lyrdb`, and
honours `--test_filter=<key>` (a filter naming no listed key passes per decision
22). Ledare's own invariants (`lvs`, `symmetry`, `matching`) keep their own
report and test targets (`name_<pdk>_<check>`, small, reading their reports and
writing textproto and netgen's report to their undeclared outputs). So a check
runs once, for its test and for whatever else reads its report: the sign-off
table ("Ledare renders every block's and variant's sign-off table, ..."), a
parent's test that reads its children's (framework_feedback.md). A test judges
as the check in a test did, so making a check an action changes no verdict. As
of a spec check, `bazel build` of a test runs its check. A sweep's variants are
checked by their own targets, the block's actions of each check, whose reports
its table reads (specs.md, "Sweeps run the block's own spec, ..."); the
in-process sweep, whose variants had no targets, called the functions that the
actions call, and went at proposals/done/bazel_sweeps.md's step 3. *Rejected:*
the checks in their tests, writing to the undeclared outputs (no other target
can read a test's outputs, so the table could be checked only by hand, from
`bazel-testlogs`, which keeps the last report that passed); a test that measures
again what the action measured (each check twice); textproto reports (LVS's are
binary, as programs read them; people read the test's); keeping a per-check test
target for each PDK-listed check (about 7,400 targets across tests, arguments
and suites, and tied to loading-time check lists).

**A target without a layout has a circuit-only sign-off, the checks of the PDK's
list that run on a circuit alone, of its circuit from its schematic, whose
shortfalls and opt-outs its exceptions file lists (the user's decision of
2026-12-06).** A block without `layout`, a variant with `layout = False`, of a
block with a layout or without, and a sweep's variant of a sweep without layout
have it, with a spec or without: `_block_checks` declares `_circuit_checks` for
every target without a layout, the runs of `name_<pdk>_circuit_signoff_reports`
of the tools that have a circuit's mode (`circuit_mode` of the list's entry and
its tool), judged by `name_<pdk>_circuit_signoff` (`--circuit-only`): the
circuit's sign-off, the well bias, the device sizes, the MOS capacitors' gate
area and the speed-critical fanout, and the checks that read the
electromigration check's pool and no drawn cells, the pool planned from the
circuit at the DC states and activities that its spec declares, as a sweep's
variant without layout had them first (specs.md, "A sweep of Bazel targets
without layout, ..."). A spec that declares no DC state and no activity, and a
target without a spec, plan nothing and need no opt-out: the checks that read
the pool follow the electromigration check's opt-out, which a target with a
layout states there, as that check holds the conductors that every layout has
("The checks that read the electromigration check's pool, ..."), and a target
without a layout has none, so that its judge reads the spec's reasons, or its
want of a spec, in the opt-out's place (`circuit_opt_out` in
ledare/signoff/reading_tests/checks.rs, of the judge's `--circuit-only`). A use
that states no lifetime, of a spec that declares a DC state or an activity,
fails the voltage check, as it fails a target with a layout's electromigration
check, so that such a target states its use's lifetime. Its exceptions file's
extraction (`ledare/exceptions/validate.rs`) takes of a target without a layout
the entries of a check that runs on a circuit alone (`CheckSpec::circuit`,
refusing those of a check that reads a layout's cells, `needs_layout`), the
opt-out of a pool that such a check reads (`PdkChecks::circuit_pool_opt_outs`),
a transient's figure where its voltage check runs so, and a decline or an
override of a check's figure that such a check reads (`EstimateEntry.readers`).
Its sign-off table and views are a block's without a layout and read no
circuit-only report, as a sweep's variant's don't: the test judges them. A
target without a layout gives its parents no sign-off baseline and inherits
nothing from its children; its `<name>_<pdk>_signoff_tree` runs its circuit-only
judge together with the effective hierarchy's judges. The cost is the pool
before layout, which a screening sweep paid first, for the inverter 15 sessions,
0.3 to about 1.3 s a variant on gf180mcuD and 2.3 s to between 7 and 9.5 s on
sky130A (proposals/done/signoff.md, step 9). Of Ledare's own fixtures without a
layout, three simulate for it, the bench geometry's two inverters and the gate
driver's NAND, which state a use's lifetime and list what their benches' ideal
edges put over the voltage figures; the others state `no_dc_state` and
`no_activity`, or have no spec. *Rejected:* the opt-out required of a target
without a layout where nothing declares a DC state or an activity, as of one
with a layout (49 of Ledare's fixtures would list it, of a check that they don't
have, and a variant that inherits its block's estimates, which names no
exceptions file, couldn't); the circuit-only sign-off of a sweep's variant
alone, as it was (one attribute, `layout`, chooses a target's targets when BUILD
files load, which can't tell a variant without a layout of a laid-out block from
one of a block without one; and a block without a layout met the voltage figures
only after layout, which decision 8 rejects of a screening sweep); an attribute
of the BUILD file that turns it off (an opt-out is the exceptions file's, "A
check's accepted shortfalls and opt-outs live in the target's exceptions file;
...", and a spec's `no_dc_state` and `no_activity` already simulate nothing).

**A check's action measures, and its test judges by what the block lists.** What
the block lists, and what its children list (in their exceptions files), reaches
the tests alone, as extracted per-check binary files (`--listed`,
`--listed-child`, `--listed-guidelines`), never an action but the sign-off
view's manual data action (`name_<pdk>_signoff_data`; "No action's program
contains a test's judging code"), so that editing a listing reruns only the
target's extraction, the tests that read that check, the tables, and any
sign-off view data that someone builds. A test needs none of the block's code:
the electromigration test judges the spec's declarations from the report too,
which records what the spec declares and refuses (`declared`,
`no_operating_point`, `no_activity`), by which the test holds the opt-out
(`opt_out_problem`), and what is wrong with its steered states (`steering`, from
`steering_problem`), as its action finds them, from the spec's class and the
circuit; and the symmetry test holds the drops' opt-out to its report's
`typical_state` and `no_operating_point` (`drops_opt_out_problem`), which its
action records from the spec's hooks, as its readings give it
(`check.report_of`; signoff/symmetry:read). The action measures what the spec
declares, as the pool has simulated it, also where the steered states are wrong,
which fails the test alone. An action does take what isn't a listing but a fact
of the build: which cells blocks' own tests check and whose code each module is
(the matching action's tested indices, `--self-index` and `--tested-index`, and
`--other` of its origins' action), and a parent's children (the electromigration
action's `--child`, by which it names the child whose cell holds a wire over its
limit, `WireCurrent.child`). What a block takes of Ledare's estimates of a
model's data, or of a figure that planning reads, is no check's listing
(blocks.md, "A block declines one of Ledare's estimates ..."), and reaches the
spec checks' planning and reports, as `unsimulated`'s kinds do (below), or, of a
column of the electromigration limits above the PDK's hottest, which the pool's
planning reads, that planning and the actions of the checks that read the pool,
which find the use's temperature covered by it: the names that it declines and
the figures that it gives in their place, its extraction's file of them per
process and kind (`TakenEstimates`, `--taken-estimates`), which holds nothing
else, as the samples must deal them so, or the pool's conditions and the check's
limits follow them; their reasons reach the tests, the tables and
`name_<pdk>_signoff_data` alone, from files of the extraction's own
(`EstimateReasons`, `--estimates`), so that an edit of a reason changes no byte
of what an action reads (proposals/done/estimates.md, "A model's data" and "A
check's figure"; proposals/done/symbolic_block_macros.md, "Exceptions"). What a
block takes of Ledare's estimates of a check's figure is a listing as any other:
the names, the reasons and the block's own figures reach the check's test, the
table and `name_<pdk>_signoff_data` alone (`--estimates`, its extraction's file
of what the check reads), as the action measured against every estimate and its
report keeps each item's value where an estimate holds it, so that a decline or
an override reruns no check (pdks_and_tools.md, "A check's figure that the PDK
leaves out is filled from Ledare's estimate ..."). A block's own figure for its
devices' transients reaches the block's sweep too, never a check's action ("A
block may hold its devices' transients to a figure of its own, ..."; specs.md,
"A sweep has two sign-off columns, ..."). For checks that support parent-child
inheritance (`redundant_cuts`, `well_bias`, `matched_cuts`, `tap_contacts`,
`contact_coverage`, `routing_over_resistors`, `mos_capacitor_area`, and
`speed_critical_fanout` from steps 2–3, plus the eight pool checks
`electromigration`, `voltages`, `hot_carriers`, `resistor_currents`,
`preferred_resistor_currents`, `poly_currents`, `narrow_poly`, and
`high_voltage_wells` from step 4 of proposals/done/inherited_shortfalls.md),
each laid-out target's `<name>_<pdk>_child_baselines` delivers its children's
measured reports and reason-free `EffectiveInputs` (`--self-inputs`,
`--child-inputs`, `--child-report`, and `--signoff-report` on pool entries for
verified `SignoffReport.tested_children`) to the sign-off judge, sign-off table,
and sign-off view alone, never to a check's measuring action and never reading a
child's listing. All three readers call the same comparison
(`answers_reading::inheritance` for sign-off checks and the standalone
`judges`-tagged crate `//ledare/signoff:pool_inheritance_rust`, which carries no
`:configs_rust` dependency so `reading_program_rust` keeps its separation from
sign-off configs, for pool checks), so a parent's own verdict is provisional
whenever it inherits from a child (the judge prints which children's verdicts it
takes as given), and `<name>_<pdk>_signoff_tree` (manual) judges every distinct
target in the effective hierarchy once. *Rejected:* the listing in the action
(each edit would rerun the check, an activity's minutes, and step 2d would rerun
every check); simulating every block with and without each estimate, so that a
decline reached the tests alone (twice the Monte Carlo work for what few blocks
decline); the reasons of a decline or an override in the planning's arguments
(an edit of a reason would rerun every Monte Carlo sample whose plan changed);
an action that judges and writes its verdict in the report (the report would say
what the block lists rather than what the layout is; the sign-off table reads
the listing from the block's LedareBlockInfo beside it); the electromigration
test importing the block's spec to judge its declarations (a test that reads a
report would need the block's code, and an edit of it would rerun the test).

**No action's program contains a test's judging code.** The tests of a layout's
checks run the tests' Rust programs: signoff/answers_tests for those whose
verdicts read the PDK's sign-off answers (next entry), and signoff/reading_tests
for every other. Their verdicts are their judges' crates'
(signoff/layout_reading.rs's LVS's and the symmetry check's, the answers'
crates' DRC's and the sign-off checks', each other check's `*_reading` crate's,
and signoff/pool_reading.rs's, which the tests of the checks that read the
electromigration check's pool share), crates that no action's program depends
on: DRC's actions run the DRC package's `//third_party/drc:check` (via
`//ledare/toolbox/drc:drc_program`) and the adapter toolbox/drc/adapt.rs, LVS's
toolbox/lvs/lvs_main.rs, the sign-off checks' Rust program
toolbox/signoff/program, the symmetry check's
signoff/symmetry/symmetry_report.rs, the matching check's
signoff/matching/matching_report.rs, the electromigration check's
toolbox/signoff/electromigration/electromigration_report.rs, the voltage check's
toolbox/signoff/voltages/voltages_report.rs, the resistor current check's and
its guideline's toolbox/signoff/resistor_currents/resistor_currents_report.rs,
each of its hazard, and the high-voltage wells'
toolbox/signoff/high_voltage_wells/high_voltage_wells_report.rs, which hold what
measures and none of what judges, and the action's report records what a verdict
needs of the check's code, or a library that both share and that judges nothing
holds it, as signoff/matching/matching_rules.py and its Rust, matching_rules.rs,
hold the matching check's rules and the names of its groups. So an edit of how a
test judges, or of how it reads a listing, reruns its tests alone, as an edit of
what the block lists does ("A check's action measures, and its test judges by
what the block lists"), where the steps that move the listings to
`known_violations` and add hazards (proposals/done/signoff.md, 2d to 8) would
otherwise rerun every check's action. Nor does a test's program carry what
measures, which brings numpy, scipy, gdstk and ngspice, which each of these
tests, about ten a block on each PDK, would load and hold in its runfiles to
read a report: what a check and its test share that the check's measuring holds
is in a library of its own, which measures nothing, as
signoff/symmetry/mirror_rules.py holds the symmetry check's rules and the names
of its groups, signoff/drc/klayout_report.rs the rules that a KLayout deck
checked, which the DRC test reads, and signoff/holding.rs, with
ledare/sim/tolerances.py's, a node's tolerance, which the voltage test reads;
`//ledare/signoff:reading_measuring_imports_test` holds it. And the DRC test
depends on the crate `signoff_configs` (`claims`, `decked`;
ledare/signoff/configs.rs), a library of its own, which no action's program
contains, so that a check of the signoff package that the rows call (step 5 of
proposals/done/signoff.md), a library of its own, brings it into no layout's;
and on the DRC tool's judge configuration, by which it tells a hazard's rules,
which the DRC run doesn't read (pdks_and_tools.md, "A sign-off answer is in a
file that only its readers load, ..."). Until step 2's 2.18 of
proposals/done/pdk_packages.md it read them from the PDK's sign-off catalogue
(`catalogue.claims`, `//ledare/signoff:catalogue`). A library that holds a
test's judging code, as a check's test's reader, the sign-off table's crate
(`signoff_table`), `//ledare:listing` or the spec test's with its Rust, is
tagged `judges` and listed in the inventory `//ledare:judges`, which a new one
joins. Each block's `name_judging_imports_test`, judged at analysis, holds that
none of its actions' programs contains a tagged library, nor names as a file of
its own (a `data` file, say) a source of a listed library or of the tagged
targets of its package that it is made of: an aspect follows every attribute of
its layout's, its layout's render's, its checks' reports', its circuits' and its
parameters' targets, and through a generated file to the rule that generates it,
so through the executables and tools of the actions before them too, and names a
path to each one that it finds (ledare/dependency_test.bzl, `no_judging_test`);
a check's new tool is held with no edit of the test. A schematic's render and
view, whose programs are their rules' own, are held once, on a fixture
(`//ledare/tests/schi_block_test:schematic_render_judging_imports_test`), as
they fail analysis for a variant of a block without a schematic file. Two
programs that link judges are exempt, each a manual view's, by name in `exempt`
of `//ledare/tests/turned_passives_test:views_judging_imports_test`, which holds
the view rules' programs:

- the sign-off view's data program, `//ledare/signoff/table:signoff_data`, which
  `name_<pdk>_signoff_data` runs and which links the table's crate and the
  judges it composes from (the user's decision of 2026-11-26);
- the verification and bench views' `//ledare/view/spec:bench_view`, which links
  `//ledare/spec:reading_rust` for its merge of a check's shards and for the
  words of a condition, of the supply's cap and of the chosen and the stressed
  mismatch, so that the page says them as the spec test and the tables do (the
  user's decision of 2026-11-28, on finding it linked since `4c190f126`: kept,
  rather than moving what it uses to a library that judges nothing, as an edit
  of that crate reruns no more than the view actions below).

No check's action depends on either: each block's `name_judging_imports_test`
holds its checks' actions with no exemption. Besides its tests, an edit of a
judge reruns the views that someone builds, and the view actions that tests of
the views read: the data, sign-off, and info views of two fixtures
(`signoff_data_test`, `signoff_view_test`, `tab_view_test`), the sign-off and
info views of one block (`signoff_view_blocks_test` and `tab_view_blocks_test`
on `inverter`, whose reports `framework_tests` already builds via
`inverter_signoff_table`), the sign-off view of the framework's
`folded_cascode_cut` (`signoff_view_blocks_test`, for its layout list's folds;
its reports are built via `folded_cascode_cut_signoff_table`), and the bench-
and verification-view actions of five blocks and one variant
(`framework_tests`). None of those view actions adds a simulation or drawing
action beyond the reports that those suites already build. `no_judging_test`
takes `exempt`, refusing any target that is tagged `judges` or isn't executable,
dropping any judge reachable only through an exempt program, and failing if an
exempt program contains no judge or is reached by no target of `actions`, so
that an exemption cannot go stale. `//ledare/signoff:judging_imports_found_test`
holds that every listed library carries the tag. The aspect doesn't follow a
rule's resolved toolchains (the Python interpreter, the compilers, protobuf's),
which hold none of Ledare's code, nor find a copy of a judging source made under
another name; a judge in either would pass unseen. A tag enters no action, so
tagging a library reruns nothing. *Rejected:* a test program per check (five
programs for one way of reading a report); the judges in the actions' programs
behind commands of their own, as they were (an edit of a judge reran every
action of its check); the tests' programs on what measures, as
signoff/reading.py was on signoff/symmetry/mirror.py, the simulator and the
electromigration check, and signoff/answers_reading.py on eda.py (each test
loaded numpy and scipy, or gdstk, and held them in its runfiles, to read a
report); a cquery that a merge request's author ran by hand, as it was (commit
912a971ca broke the rule without a failure); a list of the actions' programs in
the test (each check's new tool would need its edit, which nothing reminds its
author of); the inventory alone, without the tag (a judging library's tag sits
beside its comment, and the scan finds a tagged library that the inventory
misses); moving the table's composing out of the judging crates (would duplicate
every check's verdict and listing logic, or require every judge to expose a
structured CLI mode across a subprocess boundary); a sign-off view composed by a
`bazel run` binary as the table is (would need no action and no exemption, but
the views are pages that a build writes); a sign-off view that parses the
rendered markdown table (its regular expressions read a reason's words as
structure, and the user decided on 2026-11-26 that the view reads protobuf data
with no major logic).

**A sign-off check's tests read fixtures that a test-only generator of its
package writes as a build's action: its Rust tests read the fixtures' cells as
the program does, the part of the program's reports of them that its checks
write is a golden file of the package, and a test of a verdict reads a fixture's
report.** A check's crate is in Rust, and the cells that its tests need are
drawn by Ledare's Python API, the layout's (proposals/done/layout_in_rust.md,
step 15j). The package's generator, a `testonly` py_binary, draws them and
writes, as a genrule's outputs, each fixture's cells, circuit and descriptor,
the PDKs' catalogues, and the reports that the sign-off program writes of them
(signoff/fixture_files.py, signoff/check_fixtures.bzl). The check's Rust tests
read them through `signoff_cells::Cells` (signoff/fixture_reading.rs), and
compute what they hold the check to apart from it, through the crates that
measure (`taps`); they read the whole reports too, where a test held what the
program writes of several checks, as each check that reads the fingers errs on a
cell whose fingers aren't the circuit's. The golden test
(`<check>_reports_golden_test`, signoff/report_goldens.py, tagged
`layout_golden`) holds each report's part that the package's checks write to
`testdata/<check>_reports_golden.txtpb`, message by message: the fixture's cell
and PDK; of each list whose messages name a hazard (the findings, the unchecked
hazards, the errors, the estimates) and of the hazards that ran, those of the
package's hazards, each one of the catalogue's; and the report's records that
its checks write, each named (`records`), one of the runner's classified
records, whole, as the report's own structure gives them, nothing of another
check. A field of the report that the runner doesn't classify is refused, so
that what a check's new field holds is never left out of a golden file unseen.
The file and the reports are compared as protobuf's text format writes them, as
the file holds them, so that a report that `--update` wrote passes on the same
input, a NaN of any sign or payload among its figures. `--update` writes the
file, so that a change of what the program writes of the check shows as that
file's diff in its MR; a change of another check's output leaves it as it is.
The runner judges the program's output against what a package expects, so it is
tagged `judges` and listed in //ledare:judges. The program's test holds the
whole reports of the conformance fixtures, which run every check
(toolbox/signoff/program/program_test.py). A test of the sign-off test's
verdict, a Rust test of the check's package, runs the sign-off judge on a
fixture's report by a PDK's real list and its sign-off tool's configuration
(signoff/judge/verdict_test.bzl, `signoff_verdict_test`), without drawing or
measuring. A fixture is a build's output: a change of the drawing, or of the
program, writes it again, and no file goes stale unseen. The generator is an
action's program, so it may contain no judging code, which
`<name>_judging_imports_test` holds. The generator and its genrule are
`testonly` and private to their package: `testonly` alone lets any test-only
target depend on a fixture, a block's sign-off report among them. *Rejected:*
whole reports in each package's golden file (each would hold every check's
findings of its fixtures, so that a change of one check would rewrite every
package's golden file, and fail their tests, for changes not theirs, drowning a
review in diffs that aren't its MR's); fixtures checked in as binary files (a
change of the drawing would leave them stale without a failure;
toolbox/signoff/program/testdata holds main.py's reports as fixed values for
another purpose, the program's parity); expected values written by the generator
(its action would hold the test's expectations); the tests drawing and running
the program in their own process, as they did (each test's program carried the
drawing and the measuring).

**A check that reads the electromigration check's pool has fixtures of what its
program reads, its readings above all, and the reports that its own program
writes of them, which its Rust tests read and a golden test holds whole, through
the same means as the sign-off checks'.** Each such check has a program of its
own (proposals/done/layout_in_rust.md, step 16j). Its package's generator
writes, of each fixture (signoff/fixture_files.py's `PoolFixture`), the circuit,
the descriptor, the readings (signoff/readings.proto), made up in its Python as
readings.py records them or simulated by its pools' targets ("A sign-off check's
test fixture's pools are the pool rules' targets, ..."), once, recorded
(signoff/recordings.py, `testdata/<case>_<pdk>.readings.txtpb`), which the
generator reads in their place, so that a fixture's inputs, and so its reports
and their golden, are the same bytes on every CPU, as a simulation's last digits
are its CPU's (the voltages' golden failed on arm64 when its generator
simulated); a package's recorder writes them by hand on x86 of its pools'
readings (record_readings.py), laid out by the repository's textproto formatter,
and its recordings test holds each to its pools' readings as a parsed message,
exactly on x86 and within `RTOL` of each repeated field's largest figure
elsewhere (recordings_held.py), so that a recording can't outlive the spec,
bench or models that made it (signoff/fixture_pools.bzl's
`signoff_fixture_recordings`). *Rejected:* the generator simulating, its golden
of x86's bits; its figures rounded before its programs read them (that moves
x86's reports, and a figure at a rounding's edge still rounds apart); the PDK's
sign-off file, the case's answer in place of the PDK's where it changes it, and,
of a check that reads the drawn cells too, as the high-voltage wells' does, the
cells (`Program.cells`, check_fixtures.bzl's `pooled_cells`), and, of the hot
carrier check, which reads answers and activity channel readings from the
electromigration pool, its `HotCarriersReadings` and its answers file, the
case's or the PDK's (`PoolFixture.answers`, `Program.answers`); and the report
that each check's program writes of them, run as its action runs it, through
programs.py, the program in the generator's runfiles, on the PDK's answers file
of the pool's programs (`pool_report`), but the electromigration check's own,
whose answers of the PDK's limits, the case's as check.py's `answers` makes
them, which `measure_target` gives the program too, hold them in its place
(`Program.pool_answers`). A fixture whose readings leave out the pools' parts
tells the program so, of each part that it reads (`--pool-part=deferred`,
`--channels-part=deferred`, `Program.parts`), and is refused where its check
reads one, so that its report holds that the check read nothing of the pool, as
a test's readings that raised where they were read held it. Its Rust tests read
the reports, of the report's type, and the inputs (signoff/fixture_reading.rs's
`pool_report`, `readings`, `signoff_file`, and `tree` of the cells). The golden
test, `<check>_pool_reports_golden_test`, is report_goldens.py of each hazard's
reports' type (`--message=<hazard>=<type>`, check_fixtures.bzl's `messages`),
each report held whole in `testdata/<check>_pool_reports_golden.txtpb`, as a
pool check's report is its check's alone: in the field of `ReportGolden` of its
type, one for each, which report_goldens.py finds by reflection, so that one
file holds the reports of several checks' programs, as the conformance suite's
holds the resistor currents' and the high-voltage wells'; a report that holds a
field that its schema doesn't name, which the text would leave out, is refused.
The generator is given the same types, and refuses one that isn't its program's
own, the type that the program's module reads its report as (`REPORT`,
`Program.report`), so that two hazards' types swapped fail the build, where
reports that hold only their types' shared fields, the cell and the PDK, would
read as either, and a golden written again by the swapped types would pass. The
conformance suite's fixtures of the pool checks are the suite's generator's
alike (signoff/conformance_fixtures.py). A check's Python test reads its
fixtures' reports itself where it holds them to what Python keeps, a figure of
spec/conditions.py's or the circuit's kinds of devices, or judges them with its
test's verdict, as the voltage check's and the diode bias's do; their other
assertions, which a Rust test would hold alike, stay beside those. A fixture
whose figures the check finds, the suite's voltage fixture, is drawn from the
figures that the check's program reports of it at rest
(conformance_fixtures.py's `_voltage`). A crate's constants that copy Python's
are held to Python's by a file that the build writes of Python
(voltages/python_constants.proto), which a Rust test reads. *Rejected:* a golden
runner for each check (a runner and its tests for each report's type, where one
runner reflects on every type); one type for a package's pool reports (the
conformance suite reads the reports of several checks' programs, each of its own
type); the report in a `google.protobuf.Any` (the well-known type's Python
module would be generated by Ledare's protobuf toolchain beside the wheel's,
which keeps out descriptor.proto's alone); a golden message built at run time
(the golden file's header would name a schema that no file holds); the fixtures'
reports written by the check's Python binding (the binding that the move
deletes); a Python copy of a check's figures for the fixtures that need them (a
copy that only tests exercise, which a change of the check's figures leaves
behind); the type held by the golden test alone (a swap passes once the golden
is written again); the generator writing each report's type beside it for the
golden test to read (a file of one name beside every report, where the program's
module names its type already).

**A sign-off check's test fixture's pools are the pool rules' targets, the
fixture in a block's place, and its tests and recorder read their readings as
files.** A fixture is a circuit that a test's Python builds, not a block: its
package's module gives each case's spec on a PDK (`POOLS`,
signoff/pool_inputs.py), and a test-only generator, an action's program that
holds no judging code (`signoff_pool_inputs`), writes its circuit, parameters
and requirements, and of a symmetry fixture its extracted netlist, by Magic
where the case is drawn, and what it takes of the estimates; its spec's hooks
are the fixture spec's `<spec>_verification_hooks_spec`, which the generator
holds the case's class to. The electromigration and symmetry pool rules
(spec/simulation.bzl) take it in a block's place (`fixture`,
`SignoffFixtureInfo`), with the planners' `--max-conditions` (`max_conditions`,
a fixture's alone), so that its stages are planned, merged, simulated and read
by the actions that a block's are, and its readings are written by the readings'
programs that a block's readings' actions run, of the checks that its test names
(signoff/fixture_pools.bzl). The tests and the recordings read the files
(signoff/fixture_pools.py, recordings.py); the readings were the bytes that the
pools run in process wrote when they moved (proposals/done/bazel_sweeps.md, the
lead's decision 10). *Why:* one implementation of a pool's lifecycle, Bazel's,
so that the in-process pool code can go with the in-process sweep; and a
fixture's simulations cached as a block's are, which no test reruns. *Rejected:*
the pools run in process (signoff/local_pool.py, spec/stages.py), which the
lead's decision 10 removed; a forged `LedareBlockInfo` and layout of a fixture
(a fixture would pass as a block at every edge that consumes one); rules of the
fixtures' own beside the pool rules (two implementations of the pools'
arguments); a fixture's readings written by a block's readings' rule
(`_pool_readings`), which writes every check's always, where a fixture's test
names its checks and its planning's bound, as the pools in process did.

**The tests of a layout's checks whose verdicts read the PDK's sign-off answers
have a program of their own, which the other tests' doesn't contain.** The DRC
test tells a hazard's rules from DRC's own by the DRC tool's judge configuration
(`claims` of the crate `signoff_configs`), and the sign-off test prints the
hazards' sources of the sign-off tool's configuration: their judging is the
answers program's (signoff/answers_tests), given each run's configuration
(`--config`), the DRC test's its command `drc` and the sign-off test's the
`judge_report` that the sign-off judge calls of each hazard (below, "The answers
program judges no whole sign-off report, ..."). The other twelve tests' program,
the tests' program (signoff/reading_tests), judges their reports alone, by no
PDK's answers, and links none of signoff.proto's code nor the configurations'
crate (`//ledare/signoff:reading_signoff_crates_test` holds it of the crates):
nor signoff/matching/matching_report.rs's, which reads the non-minimum size's
multiple of `matching.sizes` and poly's resistance from the PDK's matching
configuration (`--config`, `ledare_matching_config`), as the matching test's
verdict takes the check's rules and the names of its groups from
signoff/matching/matching_rules.py, whose Rust the check's program shares; nor
through the high-voltage wells' report, whose rule, the PDK's answer, is a
message of a file of its own, high_voltage_well_rule.proto, which signoff.proto
imports too, in its package, so that the configurations and the reports read and
write as they did. The two programs share how a test reads its files and writes
what it read (the crate `report_files`), and neither contains the other; both
behave as native Rust programs on UTF-8 standard streams and ignore CPython's
startup and text-I/O environment variables (layout_library.md, "The Rust
programs behave as Rust programs: ..."). So a new hazard, or an edit of a
hazard's message, reruns two of the ten tests of each layout's checks: in
//ledare/..., //framework_tests/... and the blocks' packages, signoff_pb2.py is
in the runfiles of 210 tests, the 134 of DRC and the sign-off checks among them,
where it was in 759, every one of the 670 tests of the 67 layouts' checks among
them (an aquery, commit 333a32fbf, commit 9a33bab31). *Rejected:* one program
for every test, as it was (every test loaded the catalogue for two verdicts, and
signoff.proto's code through signoff/matching/matching.py and the high-voltage
wells' report too); the high-voltage wells' test with the DRC and sign-off
tests, for its report's message (its verdict reads no answer, and it parted the
four pool checks' tests, which share one verdict's shape); the rule's fields
copied into the high-voltage wells' report, so that it imports no sign-off
message (two schemas of one answer); a test program per check (above).

**The answers program judges no whole sign-off report: the sign-off judge judges
each hazard by the PDK's list.** The answers program's `signoff` command judged
a whole `SignoffReport` by the sign-off tool's configuration alone, with no PDK
list, and no build action, block test or sweep ran it: a block's
`name_<pdk>_signoff` runs the sign-off judge (`//ledare/signoff/judge`), which
judges each sign-off entry of the PDK's list through `judge_report`
(signoff/answers_tests/signoff.rs), and a sweep reads the program's `counts`.
The command is deleted, and the program keeps `drc` and `counts`. Its users
moved to the judge. Each check's test of the sign-off test's verdict is a Rust
test of its package that runs the judge in its process on a fixture's report, by
the PDK's real list and its sign-off tool's filled configuration, judging the
entries that it names and skipping the list's others by its filter
(signoff/judge/verdicts.rs, the crate `signoff_verdicts`; verdict_test.bzl,
`signoff_verdict_test`). The recorded conformance reports keep their verdicts
per entry (signoff/judge/recorded_parity_test.rs, `RECORDED_SIGNOFF_FAILURES`),
the failing hazards that the mode gave each before it went, whose every problem
the judge printed too; the test refuses a report of which a hazard that can
fail, a block's statements' among them, or an expected failure, has no sign-off
tool entry of its declared list that the judge runs, so that none is skipped
unseen, as an unimplemented entry is, and one that doesn't mark each judged
check `checked`, so that an expected failure is the check's and not the judge's
of a check that never ran, whose error of measuring the judge would take for a
run. It takes each case's expectation once; refuses a report whose payload
repeats another's byte for byte, one of another PDK than its name's suffix, and
one whose errors of measuring aren't exactly those that its expectation pins
(`RECORDED_ERRORS`, none today); and holds how many problems of each kind each
failing entry's failure names, and the redundant cuts' stated single cuts, each
item with its count (`RECORDED_STATED_CUTS`). A sign-off problem carries its
kind, given where it is built (`answers_reading::Problem` and `ProblemKind`),
and a stated cut's its item and its count summed over its statements:
`signoff_problems`' (an unlisted finding, one beyond its pin, a count's pin, a
stale listing, a stated single cut and its pin, a stale matched-cuts statement,
an error of measuring), `as_taken`'s of what the target takes of the estimates
(a stale decline or override, an override of the estimate's own figure), the
entry to paste, which `judge_report` adds, and the judge's own lines of a check
that the report doesn't hold, marks unchecked, has no report of or ran though
the target opted out. The judge carries a sign-off entry's typed problems
through its verdict into its result (`EntryVerdict::SignoffFailed`,
`CaseOutcome::Failed`'s `signoff`), and renders their words alone into what it
prints and its JUnit failure, as before; the callers that want words alone take
each problem's text, which is the words that the failure prints, unchanged. The
test runs the judge in its process (`judge_list`) and counts the kinds and reads
the stated cuts of the problems in the judge's own result, whose words it holds
to be the failure's message and details, so that no problem's words, a line
break or another kind's words among them, nor a copy of a failure in a report's
name, can make it count twice or as another, nor a kind change in the judge's
result pass behind unchanged words, and a failing entry's problems can't shrink
or grow, nor one kind stand for another (an error for a finding, a stated cut
for a shortfall, a stale statement for a finding), unseen. Two cases whose
expectations are all alike may still swap payloads under their names, a
near-copy that changes no verdict, count of a kind, stated cut or error passes,
as does a failing finding swapped for another of its kind in its entry, and a
passing entry's findings may still change within their figures: holding those
would pin the reports' words and places, which the conformance golden rewrites
with the sign-off program's output. `judge_report` requires the list's entry, so
an item's part of the exceptions file is the list's alone ("A sign-off, pool, or
matching check's failure names the part of the exceptions file that the PDK's
list gives its item"). *Why:* the mode was the one judge that guessed an item's
part of the exceptions file from the configuration's `guideline`, which says how
a source is worded, and that judged hazards that a PDK's list may not name, so
its tests held a verdict that no block's test gives; a test of the judge holds
the block's own. Its Python tests ran it as a process, where Rust tests read the
same fixtures through `signoff_fixtures`. *Rejected:* keeping the mode for tests
(two judgements of one report, one of which no block runs); the mode reading a
PDK list (a second judge of the same entries); the Python tests running the
judge as a process (Python kept in the check's tests to drive a Rust judge); the
recorded reports held to the mode's words, recorded as text (the judge printed
each of them, and its entries' outcomes hold the verdicts); a test of a check
judging the report's every hazard, as the mode did (each check's test then lists
the other checks' shortfalls, as the guard rings' did, and breaks when one of
them changes).

**A report action has no deadline of its own, and keeps to one CPU by its
environment.** As a pool's actions and a spec check's report actions have none
(netlists_and_simulation.md, "... have no deadline of their own"), nothing
replaces the limit of the test that ran the check: a command's outer timeout
stops one that hangs, and Bazel's progress lines list the longest-running. So a
test that reads a report is small, and no attribute sizes a check's test,
however long its check takes. Each action runs through `single_cpu_action`,
reserving one CPU, with `LEDARE_WORKERS`, BLAS and OpenMP at one thread, which
the tests got from `--test_env` and an action doesn't: numpy's BLAS took up to
31 threads outside a test (framework_feedback.md, commit 7a7faac7a). It reserves
512 MB, and the electromigration check's and the poly checks' 1024: the
electromigration check's action's peak in Bazel's execution log was at most 553
MB over the 57 reports when it was chosen (the Miller OTA's on gf180mcuD, commit
1ac7d29a4), and the poly checks' are at most 828 MB. That is too low for the
electromigration check now: its report of the buck stage on sky130A peaks at
about 2.3 GiB of resident memory (2,327 MB in Bazel's execution log, 2026-12-03,
and 2,355 MB before the network's solver changed in #78), its meshing's, as much
before its activities' periods named their plots' rows as after (2,355 MB of the
same readings held whole); raising its reservation is a change of its own.
*Rejected:* a deadline in the check's code (a loaded machine exceeds one that a
quiet one meets, failing a build for the load, as "... have no deadline of their
own" found of simulations); the programs capping their own threads (the
environment caps every action alike; of the programs run outside Bazel, the
in-process sweep's capped its own, netlists_and_simulation.md, "Every Bazel
action and test uses one CPU unless it declares more", and a check's run by hand
is framework_feedback.md's proposal).

**A report action fails where its check can't run; what the check finds of the
block, its errors among them, is in its report, which the test fails on.** DRC's
action fails, printing the decks' logs, where a deck does or the GDS hasn't one
top cell; the symmetry action where the extracted netlist doesn't name its nets
as the schematic does, as its planning does; the matching action for cells of
another module than the schematic's; the electromigration action for pool
results that aren't its plan's. Outputs of a failed action are dropped, so
nothing reads a report of a check that didn't run. What the reports said of the
block stays in them, as a sweep counts it: the electromigration report's
`error`, for the errors that say so of the use, the layout, the circuit or the
descriptor alone (`ElectromigrationError`, `FingerError`, `RequirementError`,
`TechError`: a use that states no lifetime, a PDK without limits, a layout that
it can't measure, current with no way out as drawn), the matching report's
fingers that can't be recognised, which the test fails on alone, as what the
block lists names nothing measured. A test refuses a report that names no cell,
and one that measured nothing and names no error fails, saying so: an action
writes its report whole, so an empty one is a bug, which mustn't pass. A
sign-off pool's simulation that failed, as its session records it
(proposals/done/looks.md, step 11), is a check that can't run, and it is the
report's action that fails, while the pool's planning and readings go on: a
planner of an entry of several stages marks the stored entry failed, keeps its
history and doesn't advance it (prepared.rs's `failure_of`), and the pool's last
round accepts it; an activity, planned once and complete as planned, is read by
no planner, so its failure is its session's record alone; the readings action
writes the failure's words, ngspice's, at each condition that the stored entry
stands for (readings.proto's `Reading.failed`, a group's later logical entries
naming it), where it once held one failure of the pool's part, and reads every
other entry, a check that reads the DC states alone reading no activity's
failure; and a check that reads a failed reading fails its action with a
RuntimeError of its state, its condition and the words (signoff/readings.rs's
and readings.py's `failed`), a class that the readings' recorded failures don't
hold. The symmetry check's calibration, one measurement of several stages, is
alike: its planner marks it failed where a stage's simulation failed, its
readings action records the failure's words in place of the calibration and
still writes the spec's declarations and the netlist (symmetry_readings.proto's
`failed`, signoff/measure/symmetry_readings.rs's `written`), and its report's
action fails with a RuntimeError where it reads the calibration
(signoff/symmetry/calibration.rs's `calibrated` and symmetry_readings.py's
`_calibration`). So one failed entry stops no other's reading, and a look reads
what was stored. *Rejected:* an empty or partial report where the check fails (a
test would read it as a pass); failing the action for what the reports say today
(a test's failure would become the build's, and the electromigration report
would lose what it measured beside current with no way out); a failed simulation
recorded as the check's error in its report (the check couldn't run, and a
report of a check that ran in part would read as one that judged the block).

**A report says what ran and what it left out, as a hazard's answer names it.**
DRC's says each deck that drc configures, with the options that it runs with and
what it found (`DrcDeck`), as the sign-off table's line does ("KLayout's
`sky130A_mr.drc` with `feol`, ...; the package's `own.drc`"). The optional Magic
runner retains its antenna figure and place (`AntennaViolation`) for older
reports. A deck's kind is `DrcDeck.Deck` of
`ledare/signoff/drc/drc_report.proto`, mapped to the package's deck ids, by
which a hazard's answer (`DeckRules.id` in `pdk.proto`) names the deck that
checks it. The package's `own` deck answers SKY130's antenna hazard. Each rule
has its name in the deck's report (`DrcRule.name`, a KLayout category, "ANT.1";
Magic names its rules by description alone), as the answer's `rules` name them.
A deck's rule also carries where its violations are, so that the sign-off view
can show a failing rule on the layout (the owner's decision of 2026-11-28):
every place of them that has geometry, a KLayout marker's bounds or Magic's
rectangle, in nm in its cell's frame, without the marker's string
(`DrcRule.places`); a rule's item in the sign-off table keeps the first 100
(`RULE_PLACES`, signoff/table/drc.rs), as a deck can report thousands, and its
words count them all; where it leaves some out, it says how many places it has
in all (`Item.places_in_all`), as places can outnumber violations, so the words'
count doesn't tell whether all are shown (the owner's decision of 2026-11-28).
DRC stays hierarchical, and a marker that a deck reports in a variant of a cell
is shown at the one placement of the variant that the package's report lists
(the owner's decision of 2026-11-28): a hierarchical run, as both PDKs' decks
run, reports a marker inside a cell that the layout places at several
orientations, as dac_comparator places cdac, in a variant of the cell, which the
package's report names (`Place.variant`) with one placement of it
(`Place.first_placement`) and not the others. The table places such a marker's
box at that placement, in the top cell's frame, and its place names the cell and
the variant (`Place.variant_cell` and `Place.variant` of signoff_table.proto),
so that a view says that it is at one placement of a variant that may be placed
elsewhere too, where the marker holds as well (`deck_place`); one whose report
lists no placement has no box, and its item counts it without placing it. A
marker in a cell with no variant is framed in that cell, which a view shows at
each of its placements. Counts are the hierarchical run's: a violation in a
child's cell counts once for each variant that the deck reports it in, and a
marker that the parent's shapes cause near a child may count twice, in the top
and in the child's variant, as `gf180mcu.drc` writes one
(third_party/drc/docs/decisions.md, "A KLayout place names the GDS cell of its
marker's frame ..."). For Step 5 package-deck guideline inheritance
(`docs/proposals/done/inherited_shortfalls.md`), `drc_adapt` also records the
top cell's direct level-1 placements sorted by instance name on
`DrcReport.placements` (reusing `PlacementTransform` plus each placement's
sorted distinct reachable `subtree_cells`; empty for leaf blocks), without
changing `cell.proto`, `report.proto`, or `third_party/drc/`. Empirically on
`//blocks/dac_comparator` (`gf180mcuD`: 2,378 / 2,378 flat markers, 2,366 /
2,366 child markers matched across `XC`, `XN`, and mirrored `XP`, leaving
exactly 12 parent-drawn markers; `sky130A`: 0 guideline findings) and synthetic
D4-orientation fixtures on both PDKs (`gf180mcuD`: 64 / 64 flat markers across
`DF.1b`, `DFM.2_Metal1`, `PL.3b_LV`, `SH.4`; `sky130A`: 40 / 40 flat markers
across `PRECISION_ROUTING_m2`, `x.23f`, `x.18_via`, and `floating_m2.drc`'s
`m2.3c`), both PDKs' package guideline decks run flat and preserve exact
unrounded KLayout marker primitives (`box`, `polygon`, `edge`, `edge-pair` with
`|` and `/`) in `Place.value`; any deep-mode `variant != ""` marker fails
closed, and deep non-variant markers require `place.cell` to appear in
`subtree_cells` of only one direct placement across the entire layout.
*Rejected:* checking flattened, so that every marker is in the top cell at each
placement where it applies (it checks a cell once per placement and reports its
markers per placement, giving up the work that the hierarchy saves at scale; it
changes what a violation counts; and it defeats a deck's selection of cells by
name, a sky130A fuse cell having no `791_m1.4` finding deep and four flattened
in a review's probe; "Hierarchical DRC is really not a bad thing, it can avoid a
lot of work", the owner); a flat run as a fallback for placing alone, where a
report has a marker in a variant (machinery for a case that hasn't occurred: no
layout's report has one); no box, with words alone (a failing rule with no place
on the layout, where the report gives one); the box framed in the variant's base
cell (a view would show it at the placements of the cell's other variants, where
nothing is wrong). The sign-off table, the conformance suite and step 2d match a
hazard to the rules of the deck that ran it exactly. The electromigration report
says the spec's reasons for declaring no DC state or no activity
(`no_operating_point`, `no_activity`), and the symmetry report the typical DC
state at which it took the groups' drops, or the spec's reason for declaring
none (`typical_state`, `no_operating_point`). The decks' string (`deck`) stays
as it was, for people. Of the decks' files, the action keeps KLayout's native
reports (`<name>_drc_files/drc.lyrdb` for the PDK's deck, `own.lyrdb` for the
package's), the GDS named by its file's name and each deck by its configured
path, so that they are the same wherever they ran; the logs, which name the
run's paths and time, print where a deck fails. *Rejected:* a deck's tool as a
string ("klayout"), which a reader would map to an answer's deck by a table of
its own; an enum in `pdk.proto` (originally `DeckRules.Deck` lived in
`pdk.proto` and `drc_report.proto` imported it, but naming tool-specific runners
in `pdk.proto` violated "pdk.proto names no tool", so `DeckRules` now holds the
deck's configuration ID string `id` and `DrcDeck.Deck` lives in
`drc_report.proto`, mapped by `signoff_configs`, with `drc_report.proto` no
longer importing `pdk.proto`); rules by description alone (a hazard's rules
would be found by their descriptions' prefixes); the decks' whole directory (its
logs and Magic's script differ from run to run).

**A report is in a file that only its readers load.** Each check's report is in
a file of its own, which its check's program and the readers of reports load:
signoff/drc/drc_report.proto, signoff/lvs/lvs_report.proto (which
spec_report.proto imports, for the spec checks after layout),
signoff/symmetry/symmetry_report.proto, signoff/matching/matching_report.proto
and signoff/electromigration/electromigration_report.proto; the sign-off report
is ledare/signoff/report.proto's, and the voltage check's its
signoff/voltages/voltages_report.proto, the resistor current check's
signoff/resistor_currents/resistor_currents_report.proto, its guideline's too,
the high-voltage wells'
signoff/high_voltage_wells/high_voltage_wells_report.proto, the poly checks'
signoff/poly_currents/poly_currents_report.proto, and the hot carrier check's
signoff/hot_carriers/hot_carriers_report.proto. signoff/reports.proto imports
them all publicly, so that Python that reads every check's report finds each as
before, `reports_pb2.SymmetryReport`. A spec check's report is
spec_report.proto's, which only the spec checks' programs and the readers of
reports import; each measurement at its condition against its limit is
measurement.proto's, which spec_report.proto imports, so that a field of the
report, as `ChosenMismatch`'s, reruns no layout and no check of one (commit
9b1205e30), and block code carries neither, as it carries no spec library. Each
check's program loads its own report alone and holds no other check's code:
DRC's actions run the DRC package's `//third_party/drc:check` (via
`//ledare/toolbox/drc:drc_program`) and the adapter toolbox/drc/adapt.rs, LVS's
toolbox/lvs/lvs_main.rs, of its crate toolbox/lvs/lvs.rs, the symmetry check's
signoff/symmetry/symmetry_report.rs, the matching check's
signoff/matching/matching_report.rs, the electromigration check's
toolbox/signoff/electromigration/electromigration_report.rs, of its crate
signoff/electromigration/check.rs, the voltage check's
toolbox/signoff/voltages/voltages_report.rs, the resistor current check's and
its guideline's toolbox/signoff/resistor_currents/resistor_currents_report.rs,
each of its hazard, the high-voltage wells'
toolbox/signoff/high_voltage_wells/high_voltage_wells_report.rs, the poly
current check's and narrow poly's
toolbox/signoff/poly_currents/poly_currents_report.rs, each of its hazard, and
the hot carrier check's toolbox/signoff/hot_carriers/hot_carriers_report.rs, and
each imports its own report's module; their Python wrappers, which run them as
processes for the tests, share signoff/pool.py, which holds what they measure
from (`Given`), and no check's code. The voltage check reads the
electromigration check's pool through its readings, which the pool's readings
action writes of it (`_pool_readings`), apart from the rest of that check, whose
report it doesn't load ("The voltage check reads the electromigration check's
simulations, ..."). So an edit of a check's report or its code reruns its own
check's actions and the tests and sweep that read reports, no other check's
action, no layout and no spec check; and its pool's planning only where the
pool's planner carries the edited code, as each planner is a program apart from
its report's (proposals/done/layout_in_rust.md, step 16b; "The symmetry,
matching and electromigration checks' simulations, reports and arguments are
rules ..."). An edit of code or a message that only the report's program carries
reruns no planning (each of the electromigration and hot carrier checks'
`pool_programs_crates_test` names what its planner and the readings' program
don't link); one of code that both carry, as the crate of the readings that the
planners and the reports share (`signoff_readings`) or the symmetry check's
program, which its planner's calibration runs to ask what the comparison uses
("The symmetry calibration is planned by the group comparison itself, ..."),
reruns the planning too, which writes the same requests where the edit leaves
them, so that no simulation reruns. When one program planned and reported, a
field added to the symmetry report reran the current mirror's symmetry pools'
planning and reports alone, its DRC, LVS, matching and electromigration actions
cache hits (commit ea179842d). When every report was in
signoff/verification.proto, which every check's program loaded, commit
ea179842d's two fields of the symmetry report reran every layout's DRC, LVS,
matching and electromigration actions too; and when spec_report.proto imported
it for LvsReport, commit 4042632f8's fields reran every layout and every spec
check's planning and reports, 1170 s of planning on three blocks, though none of
their outputs changed. A PDK's answers to what sign-off checks are held to the
same rule, a check's figure in a file that only its readers load
(pdks_and_tools.md, "A sign-off answer is in a file that only its readers load,
..."). *Rejected:* every report in signoff/verification.proto, as it was (each
step of proposals/done/signoff.md that changes one check's report would rerun
every check of every layout); DRC and LVS in the symmetry check's program beside
the symmetry check, as they were (an edit of the symmetry check's code or report
reran every layout's DRC and LVS, and the DRC and LVS tests of every picture's
and block's layout that run them in their own process); a reader importing each
report's module (five imports where one serves, and a reader of every report
reruns with any of them anyway).

**The checks that read the electromigration check's pool, that check among them,
share one pair of rules and their tests one verdict on an opt-out, the
electromigration check's, which each of the others follows and which a block
without what a check holds doesn't need of it, and those that read it beside it
one program's shape; what each reads, measures and judges is its own.** The
eight are the electromigration check, the voltage check, the resistor currents',
their guideline's (since 8b-3: "The current that a PDK prefers in a resistor is
a hazard of its own, ..."), the high-voltage wells', the poly currents' and
their guideline's, narrow poly's (G2: "The current in a layout's poly is held to
the PDK's figure per µm of a run's width ..."), and the hot carrier check (G21:
"A MOSFET at its class's least channel length that ..."), which plans a pool of
its own beside it (`channels` in `_POOL_CHECKS`). Their actions are runs of one
rule, the block's sign-off reports (`signoff_reports`), of each check's tool,
whose traits hold what differs (`ledare/toolbox/signoff/tools.bzl`): its
report's program, its mnemonic and memory, whether it plans the pool
(`plans_pool`), what it reads beside the circuit, the block's spec and the pool;
their sign-off test's arguments one rule, `signoff_arguments`
(`ledare/signoff_test.bzl`), over the block's sign-off reports; and
`_POOL_CHECKS` (ledare.bzl) holds what loading reads of each. Each reads the
spec and the pool through its readings (signoff/readings.proto;
proposals/done/layout_in_rust.md, step 16c): one action of the pool's,
`name_<pdk>_electromigration_readings` (`_pool_readings`; the program that the
PDK's electromigration pool entry names, the toolbox's
`//ledare/toolbox/signoff:pool_readings`,
toolbox/signoff/pools/pool_readings.rs, one for every block and PDK, which
builds the spec's hooks of its file and carries no block's code), reads the pool
once, at the conditions that its planning finds, a reading for each logical
entry, a group's of one stored entry ("A sign-off pool of a check of a layout
plans, simulates and reads one stored entry ..."), and writes each check's file
of what it reads: what the spec declares and refuses, the conditions of the use
apart from the PDK's limits, which each check holds to its own as
`conditions_of` does, the spec's block under test where the check reads its
devices, the DC states' currents or the terminals' voltages, of the DC states
alone of a check that holds no activity, as the poly checks, of the hot carrier
check both, of its DC states alone, and its activities' channels from the same
activity transients, and, of the electromigration check, its steered states and
the children's targets. What fails as a check reads the pool, of a class of
readings.py's `FAILURES`, is recorded in that check's file, as its own reading
failed it, and the action writes every file: a manifest of another pool or of no
identity, or a result that it lacks or that doesn't parse, in each reader's, so
that a check that reads nothing there, of a block without what it holds, still
reports, and what a check reports (pool_measuring.py's `ERRORS`) stays its
report's error. Anything else fails the whole action, which then writes none of
the nine files, so that every check's report and test fails to build with it, as
a fault of the build's, not of the block: a file that it is given and that isn't
there, the pool's manifest that doesn't parse, which it reads before any check,
a session whose read-back of the stress doesn't hold, and its command line
(toolbox/signoff/pools/pool_readings.rs and its tests). The report's program
carries none of the block's code nor the pools' benches
(`reports_read_no_benches_test`, and of the benches in Rust, the pools'
measuring crates, `reports_read_no_rust_benches_test`; the limits that the
reports hold are signoff/electromigration/limits.py, apart) and reads its file
in place of the spec and the pools, and, of a check whose readings hold the
activities' periods, the results directories whose plots they name ("A check's
readings name an activity's period in its result's own plot, ..."), so that
Bazel keys the report on the file's bytes and those directories, and an edit of
the block's code, its spec or the pools' benches that leaves a check's file and
the pools' results the same reruns nothing of that check. A sweep's variant's
are its pools' targets', as a block's are; a test's fixture's are its pools'
targets' ("A sign-off check's test fixture's pools are the pool rules' targets,
..."); and a fixture's made-up readings are built by the Python's functions
(`of_spec`). The seven that read the pool beside the electromigration check each
define `measure`, their function of what they measure from (signoff/pool.py's
`Given`), which runs their Rust program, the action's, as a process on the files
that the action reads (signoff/pool_program.py), and share
signoff/pool_measuring.py's steps of measuring and signoff/holding.rs's rule of
tolerance; the eight tests share signoff/pool_reading.rs's verdict on an
opt-out, which names the check by its key, as the diode bias test does.

The opt-out is the electromigration check's entry alone (the user's decision of
2026-11-23): the pool simulates nothing where nothing declares a DC state or an
activity, so that no check of it has anything to read there, and a target says
so once, in `unchecked` for `electromigration`. Each other check of the pool,
the diode bias check's included, follows that entry, as `opt_out_follows` in the
PDK's compiled `ledare.PdkList` (`ledare_check`) says: the exceptions'
extraction (`name_exceptions_extract`) gives the check's own file that entry's
reason, so that its test and its line of the sign-off table give it, as the
check's ("Unchecked, as its exceptions file lists: ..."), and an edit of the
reason reruns their tests, the tables and any sign-off view data
(`name_<pdk>_signoff_data`) that someone builds, as an edit of any reason does.
The extraction refuses an `unchecked` entry of a check that follows, saying to
remove it and to add an `electromigration` entry only for a target that needs
one and has none, as a stray entry would otherwise mean nothing, and an entry of
`known_violation` or `guideline_decline` of one beside the opt-out that it
follows, as of a check both listed and unchecked. signoff/pool_reading.rs names
the check that they follow (`OPT_OUT`), which
`//ledare/signoff/reading_tests:reading_program_rust_test` holds to `CHECKS`.
The diode bias check follows it too, as it reads each diode's terminals from the
same pool at the same DC states and activities, so that it has nothing to read
exactly where the voltage check hasn't; its rule, whose shortfall no block
lists, is no reason for an opt-out of its own, which would say nothing else. The
drops' opt-out stays their own ("The symmetry test reads `symmetry` and `drops`,
..."): they read the symmetry check's pool at the typical DC state alone, so a
spec that declares activities and no DC state, as a comparator's, needs it where
the electromigration check needs none. *Rejected:* an entry per check, as it was
(rc_lowpass and dac_comparator carried six entries each and most of Ledare's
fixtures five, the same reason in other words: 129 entries of the eight checks
and one of the diode bias check's, in 26 files, and each new check of the pool
would have added one to each); a follower's test reading the electromigration
check's extracted file beside its own (its runfiles would hold that check's
items, an edit of whose every reason would rerun it, and its table's line would
read another check's listing); the diode bias check's opt-out its own (above).

That verdict asks first whether the block has what the check holds, as the check
reads it, flat, children included, which the check's action counts whatever else
its report holds, so that the test decides from the report: the hot carrier
check's MOSFETs (`mosfets`), the resistor currents' and their guideline's PDK
resistors (`resistor_count`), the high-voltage wells' n-wells, the touching
shapes of the cell's `nwell`, tied by a tap or not (`well_count`), the poly
checks' shapes of the cell's poly, gates and resistors' heads among them, as
they mesh it (`poly_shapes`), the voltage check's PDK devices (`device_count`)
and the diode bias check's diodes (`diodes`). A block without it has nothing at
risk, with a spec or without one: the action reads nothing, once it has held the
PDK's answer to the form that the check reads, and the test passes, whether the
target opts out of the electromigration check or not, which changes nothing
there, and refuses every entry of `known_violations`, as the diode bias test did
first ("Each diode of a block, at every level, ..."). A count of zero hides no
error of what the block draws: a well that no tap ties is a well, whose error
the check reports where it reads the cell. Otherwise the opt-out is required
where nothing declares a DC state or an activity, as the use then states no
lifetime whose supplies the pool would simulate, but where the PDK answers the
hazard unchecked, which the report records (`unanswered`), as the line is then
the PDK's, whatever the target lists ("A line of the sign-off table is rated
..."); and refused where the spec declares one, so that it can't go stale, by
every check that reads the entry, which names it in its failure. So a check that
follows needs the opt-out only where the electromigration check does, and only
where the block has what it holds and the PDK answers the hazard. The
electromigration check holds the conductors that carry the block's current,
which every layout has, and every PDK gives its limits, so it asks nothing of
the kind: its test requires the entry wherever nothing declares a DC state or an
activity, and refuses it elsewhere, by the same verdict. A target without a
layout has no conductors, so that the checks that follow need no opt-out there:
the spec's reasons, or its want of a spec, stand in its place ("A target without
a layout has a circuit-only sign-off, ..."). *Rejected:* the opt-out required
wherever the spec declares nothing, whatever the block has, as it was (a block
of a resistor and a capacitor named the hot carrier check, a check of MOSFETs,
in its BUILD.bazel, and the capacitor DAC six checks of what it doesn't have,
which the user found noise); an opt-out refused where the PDK answers the hazard
unchecked, as on a PDK that answers it (the electromigration check, whose limits
every PDK gives, needs it there all the same); the n-wells that a tap ties
alone, so that a fixture that draws a well on no net on gf180mcuD alone, to
break the tap distance's rule, is without one on both PDKs (a cell whose only
well no tap ties passed as one without a well, where the check reports its
error, as the rule's independent review found: what the checks validate isn't to
be narrowed so that every PDK has the same opt-outs); the wells and the poly
counted from the circuit (the checks read the cell, where a drawn well or a run
of poly need no device).

Another check that reads the pool adds its key to `CHECKS`, with `opt_out` and
`opt_out_follows = "electromigration"`, and to `_POOL_CHECKS`, and writes its
report, its measuring and its `measure`, where it holds what a block may not
have the count of it and the name that its verdict gives the shared one
(`absent`), its verdict with a command of the tests' program
(signoff/reading_tests), or of the answers program (signoff/answers_tests) where
its verdict reads the PDK's sign-off answers, and its line of the sign-off table
(`_TABLE_CHECKS`), as the guideline of a resistor's current did, with the
resistor current check's report, measuring and verdict, given its key; and, for
a sweep's `volts` column, which runs and counts every check of `_POOL_CHECKS`
but the electromigration check without naming one, has its report's shortfalls
as `known_violations` keys them counted by the tests' program's mode of its key
(`reading counts`, signoff/reading_tests/counts.rs), and gives its report a
field of the sweep's record by its key (VariantReport in
ledare/sweep/sweep.proto), whose report the table reads of its variant's target
(specs.md, "A sweep has two sign-off columns, ..."). *Rejected:* each check its
own copy, as 6c left the voltage check's (four copies of the opt-out's verdict,
two of the program and two pairs of rules, which differed only in their names);
the electromigration check's program on signoff/pool.py (it reads what no other
reader does, its own set of answers, and, until step 16b of
proposals/done/layout_in_rust.md, it planned the pool too, so that an edit of
how a reader reads the pool would have rerun every block's planning); one
readings file for every check (an edit of what one check reads, a voltage or the
steering, would rerun every check's report), or a readings action for each (the
pool bound and read eight times); its measuring on signoff/pool_measuring.py
(its `declare` records the steered states too, every PDK gives its limits, its
errors include `FingerError`, and its figures hold no tolerance); one skeleton
of `measure_target` (the checks differ in what they read before the pool and in
what stops them early: a skeleton would take a hook for each); one skeleton of
the tests' verdicts beyond the opt-out (the electromigration test's steered
states, a report that measured nothing, its children); a name for people beside
the key in the opt-out's failure (two names for one check, where the key is what
the target writes); the tolerance in one module with the measuring steps (the
voltage test, which holds a node within its tolerance, would load the checks'
measuring).

**Each check's readings file states its kind, the check's key, in a typed field
of the framework's formats, which every pool family's program holds to its own
and refuses a file whose kind is missing or another check's.** The kind is
`PoolReadings.kind` (field 12, readings.proto), and of the hot carrier check's
file, a `HotCarriersReadings`, its own `kind` (field 5, channel_readings.proto),
its `pool` stating none; their other fields keep their encoding. The readings
program writes it as each file's last field
(toolbox/signoff/pools/pool_readings.rs's `Written`), and each program of the
toolbox's pool families, the voltage check's, the diode bias's, the high-voltage
wells', the resistor currents' and their guideline's, the poly currents' and
narrow poly's, the hot carriers' and the electromigration check's, refuses
another kind right after it decodes the file, a ValueError that fails its action
and writes no report (`held_kind` in toolbox/signoff/pool_config.rs;
//ledare/toolbox/signoff:kind_refusal_test) (proposals/done/pdk_packages.md,
"Step 2's toolbox split", What is left to decide, 2, the user's choice of the
review's recommendation, landed with 2.16). A program given another check's
readings, of the same message, would find nothing in them and pass with nothing
checked; a `pool_check` tool's `readings`, held to what the program states
(`PdkCheckProgramInfo`), can't catch a wrapper of the program that states
nothing, which the file's kind does, wherever the program runs. What stands in
for the readings action states the kind of the check that it runs:
fixture_files.py's `invocation` and passive_corner_testing.rs's
`at_each_passive_corner`, of the program's hazard, as one fixture's readings
serve the resistor currents and their guideline alike, and the poly checks', and
pool_program.py's `run`, of each family's `kind`, as one set of readings built
in process serves the diode bias and the voltage checks alike. The resolved
readings leave it out (signoff/plots.rs's `resolved`): they are the file as the
readings action wrote it before periods named their rows, for the Python that
holds readings to recordings that predate both, and no report program reads
them, so that their bytes, and their readers', stay. Adding the field reran
once, on purpose, every program that links the readings' format code: the
sign-off pools' planning (the symmetry, electromigration and channel pools',
2,512 plans at 2.16's gate), the readings, the symmetry and matching reports,
the resolved readings and the sweep tables among them, which simulated nothing
and kept every report's bytes, as every plan's requests kept theirs
(proposals/done/pdk_packages.md, The user's decisions, 06). The spec and
post-layout pools' planner links no readings format, so their plans (1,231 at
the gate's first run) didn't rerun. *Rejected:* a field that neither format
declares, which a message of the toolbox's would decode, written family by
family (the readings would rerun in three more PRs, and the framework's format
would carry a number that it doesn't own, which a reader that decodes and
encodes it again keeps or drops as its library does, and which a later field
could take unless the format reserved it, changing its code as this does); the
tool's `readings` alone, by a map of Ledare's programs (`_LEDARE_POOL_PROGRAMS`,
ledare/pdk_checks.bzl, which held the unmoved programs' readings until 2.16),
which a wrapper of a program hides; a message of each check's readings (every
reader and test of them would change, for a guard that one field gives); the
readings program's stating no kind of a check whose file is its own message, the
hot carrier check's (a program of another family would still refuse it only
where the messages' wire types collide); and the resolved readings keeping the
kind (their 119 actions' outputs and every test that holds them to a recording
would change for a field that no reader of them reads).

**The sign-off pool reader spools its three readings sequences of the
activities' periods to anonymous temporary files beside its declared outputs so
those records do not accumulate in memory.** Since periods name their plots'
rows ("A check's readings name an activity's period in its result's own plot,
..."), a record of a period is a few hundred bytes, of its names and columns,
and a period held whole, where its rows aren't a range of its plot, the only one
that carries waveforms; the spool stays for those, and for a pool of many
entries, whose records still add up: peak RSS was 12.0 MB at most over the 282
pools (StrongARM's four tracks on sky130A, 2026-12-03), and the 2,376 readings
files of this repository's blocks and sweeps together 20.3 MB, where they were
1,296 MB. The readings' program
(`ledare/toolbox/signoff/pools/pool_readings.rs`, `_pool_readings` in
`ledare/ledare.bzl`) decodes one session's result at a time, but cannot write
each check's file directly while reading the pool: any failed logical entry
discards its sequence's earlier records, duplicate `(state, condition)` pairs
are rejected across the whole pool before a reading failure is reported,
`voltages` places every DC state before every activity while the pool is read
condition by condition, several checks share the same sequences with different
surrounding fields, and `HotCarriersReadings` wraps its pool part in a
length-prefixed field. Spooling the encoded `Reading` records of `currents`,
`cycled_voltages`, and the hot carrier check's `channels` through
`ledare/toolbox/signoff/pools/spool.rs` keeps those three sequences' records
bounded to at most one entry's decoded result, period, and encoded record in
memory at once; the small DC-only sequences (`held_currents`, `held_voltages`)
and per-entry bookkeeping (`ats`, `seen`, and the pool plans) still grow with
the pool. Each spool file is created lazily on the first record written to a
sequence that a requested check actually reads (skipping unused waveform
sequences) in the directory of the first declared `--readings` output, opened
with `create_new` and unlinked immediately while keeping the open handle so no
named file remains on disk outside that short create-to-unlink window to collide
with an output or need cleanup on exit, and the OS reclaims the inode when the
last handle closes. Only a kill inside that window, or an unlink that fails,
which fails the action, can leave an empty named file. Each check's file is
assembled at the end using each spool's tracked byte length and positional reads
(`FileExt::read_at`, with a per-copy offset so shared pieces can be copied
repeatedly or concurrently without sharing a cursor) through a bounded 64 KiB
buffer. A spool I/O error fails the action as a fault of the machine
(`Fault::Io`, like `Unread::Io`) so Bazel caches nothing of it; the outputs'
directory must therefore be writable, which Bazel provides. Each sequence keeps
the position in its field of each reading of values that it wrote, which a later
logical entry of a group names in place of its own (`same_as`; "A sign-off pool
of a check of a layout plans, simulates and reads one stored entry ..."). On the
largest pools in this repository (StrongARM and double tail on `gf180mcuD`, 450
electromigration pool entries and 450 channel pool entries, then each stored
apart, 623.8 MB across nine files), peak RSS fell from 260,780 kB to 13,204 kB
on StrongARM and from 260,360 kB to 12,892 kB on double tail with byte-identical
outputs. *Rejected:* keeping every sequence's encoded records in memory (memory
grew with the pool's entries, reaching ~260 MB in this repository and 52 GB on a
downstream block, out-of-memorying a 48 GB machine); spooling in the system
temporary directory (`TMPDIR` / `/tmp`, which is memory-backed tmpfs on some
machines and would defeat the fix); named spool files removed on `Drop` (a
permission change or matching output path could leave stale files behind,
truncate a live spool, or unlink a requested output); a second pass over the
simulation results (decodes and extracts every transient raw plot twice,
doubling I/O and CPU on large pools while still needing a length pass for
length-prefixed wrappers).

**A sign-off pool of a check of a layout plans, simulates and reads one stored
entry for the conditions that differ only in their passive corner, where the
passive corner changes nothing; its readings still hold a reading for every
logical entry, in its order, a group's later ones naming the reading that holds
their values (`same_as`), which every decoder gives them, so that every check's
report and the sign-off tables are what they were.** A pool's *logical* entries
are one for each bench's call at each condition of the use, in the order of the
use's conditions, `bench/<n>` (`catalog` in toolbox/signoff/pools/em_plan.rs).
Its *stored* entries hold them (`Pooled`, `pooled` in
toolbox/signoff/pools/layout_pool.rs): a group's logical entries, conditions
that differ only in their passive corner (the corner, the temperature and the
supply the same) and compile to identical decks, share the stored entry of the
first of them in the use's order, its own, whose condition it is simulated at
and whose id names it in words (`Measurement::named`, and `data_of`'s name, so
that a failure's words name the logical `bench/<n>` as before); a logical entry
of no group is a stored entry of its own. The plan holds the stored entries
alone, named by their position among them, `bench/<k>`, densely, for its lookup;
the merge orders a session's members by their digests, so the invocations' names
move no request. A group exists only where the passive corner changes nothing,
which four things hold, each stated where the code relies on it and held by a
test that fails if it stops being true:

- **The decks.** Grouping inspects which PDK passive kinds stage 0's packages
  place (`pdk_passive_kinds` in `ledare/circuit/devices.rs`, treating any module
  of SPICE cards as placing both resistors and capacitors, but the modules of an
  extraction under test, which place the kinds of the schematic's devices that
  their cards are units of: `passive_kinds`, transform.rs):

  - When stage 0 places no PDK passive (`PassiveKinds::NONE`), all five passive
    corners simulate at the typical passive corner (`tt`) and share one stored
    entry.
  - When stage 0 places only PDK resistors or only PDK capacitors, passive
    corners in the same `SimulatorFacts.Corner` equivalence group
    (`resistor_only_groups` or `capacitor_only_groups`, computed from
    `LibSection.only_for` by `ngspice_simulator_facts`) compile to identical
    decks (ledare/toolbox/ngspice/docs/decisions.md, "A circuit without the
    PDK's resistors or capacitors ..."), an extraction's but for library
    sections that none of its cards uses, and share one stored entry (collapsing
    5 to 3 passive corners on GF180MCU, while SKY130 leaves all 5 distinct).
  - When stage 0 places both resistors and capacitors, or any other module of
    SPICE cards, every passive corner stays its own stored entry.

  A DC state's second stage, which can't be built before the first's results,
  places copies of the block's devices held by ideal sources alone
  (transform.rs's `held_devices`), so its passive kinds are always a subset of
  stage 0's (`PassiveKinds::subset_of`); and `Catalog::submitted` refuses any
  stage of a grouped stored entry whose passive kinds exceed what its group
  allows, so that a change that broke it fails the planner rather than reading
  one simulation for conditions that differ. And every condition of a
  `(measure, corner, temperature, supply)` set must be held to the PDK
  (`held_to_pdk`) and its corner must declare `"tt"`. Grouping reports nothing:
  where any of these checks fails, a first stage that doesn't build among them,
  the entries form no group, each stored apart as every logical entry was, so
  that the pool's planning and binding meet what failed in their own order and
  words, as before: a passive corner that the PDK lacks is refused by the
  planner at the first entry of it in the logical order, and a plan of another
  pool is refused where it is bound, before anything is read. Its tests:
  layout_pool_tests.rs's `a_bench_with_a_pdk_passive_stores_an_entry_each`,
  `a_dc_states_second_stage_places_a_pdk_passive_only_where_its_first_does`,
  `a_groups_stage_that_places_a_pdk_passive_is_refused` and
  `grouping_reports_nothing_where_the_pdk_lacks_a_passive_corner`, and
  pool_readings_tests.rs's
  `grouping_reports_nothing_where_the_pool_fails_to_bind`.

- **The hooks.** What a spec's hooks read of a condition has no passive corner:
  an expression reads its supply, its temperature, its supply's scale, its
  sample and the block's own axes (ledare/spec/runner/scope.rs), so that a
  group's benches, transients, periods' starts and stops and steered inputs are
  one. Its tests: the runner's `the_scope_reads_no_passive_corner`, which
  refuses `condition().passive_corner`, and hooks_tests.rs's
  `a_hooks_bench_is_the_same_at_each_passive_corner`.

- **The checks.** None of the nine checks that read the pools has a limit, a
  supply or a choice of conditions of the passive corner: the current limits are
  chosen by the temperature, the voltage check's by the supply, the high-voltage
  well check's conditions by the supply's scale. Each check's program, run on a
  fixture of it at one condition relabelled to each passive corner, the same
  readings at each, writes one report, the condition's words aside, so that its
  selection, its limits and its verdict are the same at each
  (signoff/passive_corner_testing.rs: `pool_checks_passive_corners_test` of the
  conformance suite's fixtures, of the voltage, resistor current, high-voltage
  wells and poly checks and the guidelines; and `passive_corners_test` of the
  electromigration, diode bias and hot carrier checks' packages). And, a second
  line, their sources name a passive corner only where the readings record a
  condition and describe it for people (readings.rs), which
  `//ledare/signoff:pool_checks_passive_corner_test` holds of every check's
  package and what they share, so that a check that came to read one says there
  how the groups still hold, or stops them.

- **The reading.** The devices' placement in a bench and what a session reads
  back of the stress are its package's, which a group shares: its logical
  entries, planned apart, compile to its stored entry's sessions, request,
  read-back and stress alike (layout_pool_tests.rs's
  `a_groups_logical_entries_compile_to_its_stored_entrys_sessions`).

The plan is bound to the catalog that made it: the pool's identity
(identity.proto's `PoolIdentity`) carries the grouping's version (`GROUPING`, 2:
1 grouped passive-free benches; 2 adds per-kind passive-corner grouping), how
many of the use's conditions the pool plans (a fixture's `--max-conditions`,
counted before they are grouped) and the logical entries in their order, each
with its condition and the position of its stored entry, so that a plan of
entries made the old way, or of another logical catalog or other groups of the
same stored entries' names, is another pool's, refused where it is bound, at
every stage and at the last (prepared.rs's `validate`;
`a_plan_of_another_catalog_is_refused_at_every_stage`, and pool_readings_tests'
program test). The planner and the readings action both make the catalog, of the
same files, so a readings action of another grouping fails to bind; making it
fails nothing, as grouping reports nothing.

The electromigration check's pool publishes which conditions each stored entry
of an activity stands for, and of each stored entry the vector of each path into
the block, so that a reader of its plots, a look, rebuilds neither with the
planner's code (proposals/done/looks.md, step 7; a look's activity's query reads
them, specs.md, "An activity's query reads the block's electromigration pool
through what its first round publishes of its entries, ..."). Its planner writes
them in the pool's first round, `<pool>/entries.binpb`
(`ElectromigrationEntries`, signoff/electromigration/entries.proto; em_plan.rs's
`entries_of`), once the stage is planned, which changes neither the plan nor the
simulations, so no request changed: of each activity, in the spec's order, each
condition of the use in its order, with its logical entry and its stored entry;
and of each stored entry of an activity, its activity, the condition that it is
simulated at, its own logical entry's, and each path's vector in its metered
testbench (transform.rs's `metered_paths`): a net that the block's devices
connect, by its path inside the block, "DUT/X1/mid", the testbench's net that
the metered copy gives it, "DUT.X1.mid", or the net that a port of the block is
on; and a device's terminal, "DUT/X1/M1.d", its 0 V source,
`VMETERED<k>_<terminal>`, whose current is into the terminal. A net named for a
terminal, as the StrongARM's "M1.d", has the terminal's path, which the vector's
kind tells apart, as a look's `v(...)` and `i(...)` do. A reader finds the
plot's column through the stage's index's bindings of that net or source, as
every reader of a pool's plots does; the testbench's ground has none, and is at
0 V. A DC state's entries are left out, as a look reads an activity's. The paths
are published of each stored entry, of the testbench that its first stage
meters, rather than once of an activity, so that they are its own simulation's
whatever its condition. Its tests: em_plan_tests.rs's
`a_stored_entry_publishes_the_conditions_that_it_stands_for`,
`each_published_path_is_bound_in_the_stages_index` and
`physics_each_published_path_names_its_vector_in_the_stored_plot`. *Rejected:*
the conditions and the paths rebuilt by the reader with the planner's code and
the testbench as it was, as the readings' program does (a look is the
framework's, which names no PDK's planner, and the toolbox's planner is a
dependency that only `testonly` targets outside the toolbox may have,
pdks_and_tools.md); the conditions in the plan (`Preparation` is every pool's,
and the plan's bytes are what a later round copies and the gate compares); the
vectors' labels (they are the compile program's, which the planner doesn't
know).

The readings action walks the logical entries in their order (pool_readings.rs's
`bind`). It reads a stored entry's result once, where the walk first reaches one
of its logical entries, which is always its own, and gives the group's later
ones its reading. What it decided in the pool's order it decides of the logical
entries: which reading failed first, as a sequence keeps the first failure
alone; that nothing is at one condition twice, `once`, as entries come; and an
activity's failure that the checks reading the DC states alone take. Each
check's file holds the readings that it held, in their order. A later logical
entry of a group holds, in place of its values, `same_as` (readings.proto's
`Reading`, a case of `measured`): the position of the reading that holds them in
the same repeated field of the file as it is written, an earlier one, as a
group's first logical entry is its stored entry's own; it keeps its own state
and condition. So the voltages, which hold every DC state's reading before every
activity's, name an activity's position past the DC states'; the checks that
read the DC states alone hold no activity's reading, though the walk counts the
activities for them; a sequence that fails holds none, and its error or failure;
and the hot carrier check's channels are a field of their own, in its file, read
from the electromigration pool's activity entries and sharing its groups. Every
decoder gives a reading that names one the values that it names, in both of the
Rust decoder's paths, the readings' part and the fetch of a device's waveforms
(readings.rs's `holder`, `holding`), the channels' (hot_carriers/channels.rs),
and the Python that reads readings (shared_readings.py's `holding`, which
readings.py and channel_readings.py call); one that names no earlier reading of
values is a ValueError where the check reads it, which no readings action
writes. Where fresh readings are recorded or held to what was recorded, the
fixtures' recordings (recordings.py), the compressed fixture goldens
(fixture_pools_test.py) and the framework tests' baselines (python_baselines.py,
which hashes each whole reading as it is made, of the mapped file, so that it
holds no more than a record however many readings share it), they are given
whole first, each period held whole by the readings' resolver
(//ledare/signoff:resolved_readings, "A check's readings name an activity's
period in its result's own plot, ...") and each shared reading given its values
(shared_readings.py's `resolved`), so that what was recorded tests the readings
as the decoders give them; the fixtures' generators write readings whole.

*Why every logical entry, not one reading for a group:* no report's code
changes, so each report's order, its ties, its counts and the error that it
reports first are what they were, the hot carrier check's frontier and the
condition that it names among them, and every report and sign-off table is the
same bytes; a report still computes at every condition, and computing once for a
group is a later change, a check at a time (proposals/done/arrow_waveforms.md,
step 1). No simulation reran: the merged requests of every pool, every stage and
both models were the same bytes at the same paths. *Rejected:* groups by what a
deck reads of a condition (two conditions of one deck can differ for a check: by
their supply, as the voltage check holds each condition to its own supply and
the high-voltage well check chooses conditions by their supply's scale, or by
the period that the hooks give, which read the supply); sharing found by a key
in the readings action, the sessions' digests, the period's start and stop and
the devices' placement (the pool would still plan and bind every entry, and the
key must hold everything that a reading is computed from); a report that names
one condition of a group (every check's words, counts and ties would move, and
its tables with them); the electromigration check's planner simulating the
typical passive corner alone for a block without passives, which
ledare/toolbox/ngspice/docs/decisions.md rejects (the groups are the deck
compiler's own test's, of each package submitted, and every condition is still
held to the PDK and read).

**A check's readings name an activity's period in its result's own plot and hold
none of its waveform (readings.proto's `Stored`); a check's report reads the
period's rows of the plot, which its action is given with every other result of
its pool, and opens no plot that its readings don't name.** The readings action
binds each stored entry and holds its sessions to their read-back of the stress
as before, then maps the activity's plot (extract.rs's `session_plots`) and
names, of a period that its plot's rows give: the plot, by the results directory
that holds its session, its position in the list of the pool's results
directories that the readings action and the report are given in one order (the
electromigration check's pool's stages' directories of the sessions with the
PDK's models, then those with the models that deal mismatch), the session's
directory, of a session of several the merged session's, and the plot's file, of
a member its own, `m<position>_` before it, or the members' shared one
(`SessionFiles::found_in`, `plot_file`); the time's column, the last vector of
the plot's first vector's name, as `Analysis::x` reads it; the first row after
the period's start; and each series, in the order that a `Cycled` holds them, as
a recipe over the plot's columns, by a column's position, as the readings action
found it by the vector's name (a current's or a voltage's column, or `zero`
where the terminal sits on the testbench's ground at 0 V; a channel's current
its static drain current's column, a magnitude, signed at each row by its
drain's column less its source's, `channel_current`, with
`drain_zero`/`source_zero` where either side is ground, the one calculation of a
channel held whole and named), with its first point, the value at the start
interpolated over the plot's whole time column by `period`'s own calculation
(`interpolated_after`). A period names its rows where the rows whose times are
at or before its start are a prefix of the plot, those whose times are after it
a suffix, either possibly empty, and every row between the two, if any, has a
time that isn't a number, which belongs to neither (`rows_of`, the readings'
crate's, which `stored_rows` scans by; the times [0, NaN, 1, 2] at a start of
0.5), so that the partition point of the times at or before the start, which the
first point is interpolated at, is the same for any search; where they aren't,
as where a time decreases to the start or below after one past it, or a time
that isn't a number comes before a row at or before the start or after a row
after it (the times [0, NaN, 0.2, 1] at a start of 0.5, whose rows after the
start, the last alone, are a suffix, but whose rows at or before it, 0 and 2,
aren't a prefix), the readings action writes the period whole, a `Cycled`, as
before, chosen row by row as `period` chooses (no pool of this repository has
one). What a period finds wrong is found and recorded as before, in its order
and its words, of the plot's columns and its times read of the map: a vector
that the plot lacks, a period outside its transient, a channel's vector missing
or twice; and the checks that read the DC states alone take an activity's
failure as before. The decoders give a period named or held alike: of the
currents and the voltages, `PoolPart::timed` reads each period's times for the
checks that hold them and `device`/`current_device` its devices' series, and of
the channels `hot_carriers/channels.rs` names them (`Values::Stored`), each read
of the report's `Plots`, which keeps each plot that it opens mapped, its
metadata alone allocated; the plot, its columns past what a recipe names, or a
row past its points, refused, as a fault of the build's, which fails the action.
The readings action records each named plot's shape, its file's length, its
points, its columns and its footer's SHA-256 (the Arrow file's schema and its
record batches' places, `shape_of`), and a report holds the plot that it opens
to the readings before it uses a period of it: the shape; the period's first
row, found by the readings action's own scan of the plot's time column
(`rows_of`), once for each plot and start; and, of each series that it reads,
its value at the start, interpolated of the plot by the readings action's own
calculation (`first_point`), against its first point: the same bits, or both
NaN, as of a period that starts among samples that aren't numbers, whose NaN's
sign and payload the code that computes it leaves open. In a build, Bazel gives
a report the very results that its readings were read of. The check refuses, in
words that say that the readings and the results aren't of one build, naming the
plot, a plot that differs from what the readings action saw in its shape, in the
row at which its rows after the start begin, its time column no longer
qualifying at the start among that, or in the value at the start of a series
that the report reads, as readings of one build and results of another after a
change of a PDK's models, which leaves the requests' digests and the plots'
names as they were, mostly would; a plot that agrees in all of those and differs
elsewhere isn't detected, as at a later sample, or in its rows before that row
where they qualify still (the times [0.5, NaN, 1, 2] and [0.5, 0.5, 1, 2] at a
start of 0.5 both begin at row 2). Its evidence is the plot's shape and the
values that a first point depends on, read where a report reads anyway, and not
a digest of the plot's values, which a report would read whole to compute. It
costs a report the scan of the time column, about 1 ms a million points, and two
rows of each series that it reads, each record batch that holds them decoded
once (`Waveforms::values`): of a plot of 8 columns and 2,000,000 points, 0.6 µs
a series, where reading its 200,000 rows after the start takes 177 µs; of a plot
of 4,096 columns in 16 batches, 13 µs a series, where reading its 410 rows takes
30 µs (an optimized build, the plots in the page cache, 2026-12-03). The
electromigration check and the hot carrier check read such a period where they
measure it and keep of it what they reduce it to: the electromigration check
derives what enters a net's regions of the devices' columns, read a batch at a
time, for the regions that it measures (`StoredEntering`, measuring.rs's
`Derive`), checked first in `entering_of`'s order and words, and keeps of each
period, net by net, what it carries and which regions it enters, reading it
again for a piece's balance and its figures, a period that several states are
integrated once (`Derive::key`), its records in their order, so that its ties
are today's; the hot carrier check reads each period's samples a batch at a time
into its frontier's points (`frontier_of`), which it gathers and sorts as
before. What each allocates of the periods' waveforms doesn't grow with them:
the hot carrier check a record batch of a period's series at a time; the
electromigration check one period at a time, series of that period's length and
none of another period's, as many for each region that it measures of it as its
code makes and no more for more periods: among them what enters each region
(three sums a region) and, as it adds an inlet's, its terminal's whole series,
its copy scaled by its part and the sum that the new one replaces
(`StoredEntering::regions`); the period's times and a copy of the sums laid out
by region (measuring.rs's `wave`); and what carrying and integrating the period
copy of them and work in (`carried_over`, `figures_over`); and the readings
action none of a period that names its rows, where of one that falls back to a
`Cycled` it reads the period whole and copies it into its record, as before.
What still grows with the periods is each plot's metadata, which a report keeps
mapped, what a check reduces each period to (the electromigration check's, about
25 KB a period in its test), and the hot carrier check's frontier's candidates,
each period's samples that conduct beyond the tolerance, which it gathers and
sorts as before. The readings action allocated 64 KB at most of the mirror's
pools at one condition and 108 KB at 25, of transients of 6.08 MB
(`pool_readings_memory_test`); the electromigration check 5.06 MB at most of the
inverter cycling at one condition and 5.63 MB at 24, where held whole it took
5.60 and 24.31 MB (`check_memory_test`); the hot carrier check's frontier 167 KB
of one period and 293 KB of 24, each of 20,000 times
(`hot_carriers_memory_test`). Resident memory counts the plots' mapped pages,
which the page cache gives back: the hot carrier report peaked at 152 MB at most
in Bazel's execution log (StrongARM's four tracks on sky130A), where of its
readings held whole it peaked at 106 MB; the electromigration report's peak,
about 2.3 GiB on the buck stage on sky130A, is its meshing's, as much of its
readings held whole, and above what its action reserves ("A report action has no
deadline of its own, ..."). A report's action takes the results directories of
the pool whose periods its readings can name, every stage's, as Bazel gives an
action its inputs before the readings exist: the electromigration, resistor
current and its guideline's, voltage, diode bias, high-voltage well and hot
carrier checks the electromigration check's pool's (`_POOL_CHECKS`' `periods`),
and the poly checks none (`LedareReadingsInfo.results`); its key holds every
session of them, and it reruns where any changes. The Python that reads a file's
readings is given them with each period held whole, the bytes that the readings
action would have written before periods named their rows
(`signoff_readings::resolved` and its program,
//ledare/signoff:resolved_readings, run by the fixtures' readings,
fixture_pools.bzl, whose `stored` output group keeps them as written, and by the
framework's baselines, ledare.bzl's `_resolved_readings`), which decodes each
reading as a report's program decodes its readings, without buffa's default
budget of the memory of a message's elements, which a block's readings pass by
their terminals' names alone (`build_decode::options`, the one policy of both);
and shared_readings.py's `holding` refuses a period that names its rows. *Why:*
the readings repeated the results' waveforms, a period's currents and voltages
each on disk three times, which took a downstream block's readings action 52 GB
(proposals/done/arrow_waveforms.md, "Why", and the lead's Decision 4 there);
this repository's 2,376 readings files of blocks and sweeps are 20.3 MB where
they were 1,296 MB, and every check's report and sign-off table's data is the
same bytes. *Rejected:* the period copied into the readings, as it was (the
waveforms on disk again in each check's file, and in the action's memory);
waveform files of the readings' own (the proposal's Decision 7: built to be
removed); the plot named by a boolean of its models (a further set of models
would change the readings' schema, where a list's position doesn't); a recipe by
the vector's name (larger, a lookup to resolve, and moved by a rename of the
solver's outputs, where the readings action and the report read one file); a
report given the plots that its readings name alone (Bazel gives an action its
inputs before the readings exist); a plot opened again for each read (a large
plot's checks repeated for each device and period, where its metadata kept is
small); Rust's own binary search replicated over a column of batches for a time
column that isn't partitioned at the start (a translation of the standard
library's code; such a period is held whole); a report that trusts the plot at a
period's path (readings and results paired outside a build would give a figure
of two builds); a digest of each plot's values, recorded and checked (a report
would read every plot that it names whole, which naming the rows is to spare
it); the Python reading the plots through a binding (its callers are tests and
recordings, which an action of the readings' resolver serves without mapping
files in Python).

**A metered activity's transient omits its 0 V sources' device-side nets
(`metered<k>_<terminal>`) from its saves and reads each terminal's voltage from
its circuit net (`flat_net`, or 0 V for ground).** `metered` (`transform.rs`)
inserts a 0 V voltage source `VMETERED<k>_<terminal>` from each device
terminal's circuit net (`flat_net(at)`) to a synthetic device-side net
`metered<k>_<terminal>`. Saving every top-level net duplicated every shared net
once per connected terminal (dozens to hundreds of identical uncompressed
float64 columns of `vdd`, ground, clocks, and shared nodes in every session of
both pools). `metered_with_unsaved` returns the newly created
`metered<k>_<terminal>` nets and `em_plan.rs`'s `metered_transient` passes them
in `Simulation.unsaved_nets` (compile.proto), so the deck compiler omits them
from `.save` and `Bindings.nets` without altering any non-metered deck.
`metered_voltages`, `metered_voltage_columns`, and `channel_recipes`
(`extract.rs`) read each terminal's voltage from `flat_net(at)`, or identically
`0.0 V` (`Recipe::Zero`, `StoredTerminal.zero`, `Signed.drain_zero`/
`source_zero`) where the terminal is connected to a `Role::GROUND` port of the
testbench. Adopting this changes every metered activity pool request once
(re-simulating those sessions once) and makes ground-side readings exact
`+0.0 V` rather than ngspice's near-zero residual across a 0 V source.
*Rejected:* stripping all negative-side nets of 0 V sources implicitly in the
deck compiler (could break user benches that read the negative node of a
deliberate 0 V ammeter); keeping ground terminals as saved zero columns (wastes
an uncompressed column per ground-tied terminal).

**A layout-less target's circuit-only electromigration pool meters only PDK
resistors, stays on KLU when no 0 V meter is inserted, and writes only
`circuit_mode` readings.** Every check that runs in circuit-only sign-off
(`_circuit_checks` in `ledare/ledare.bzl`) supports `circuit_mode = True`:
`voltages` and `diode_bias` read only terminal voltages (from `flat_net` or
ground `0 V`), `hot_carriers` reads DC states' `held_devices` currents plus
activity MOSFET `[channel_current]` and drain/source voltages, and
`resistor_currents` / `preferred_resistor_currents` read only `PdkResistor`
currents. None reads MOSFET, capacitor, or diode activity terminal currents, yet
inserting four 0 V voltage sources per transistor on a large layout-less block
(2,000 MOSFETs = 8,000 extra voltage sources and 8,000 saved `i(vmetered*)`
columns per transient) dominated Arrow plot disk usage and expanded the circuit
matrix with meter-only rows that also forced SPARSE instead of KLU. When
`electromigration_pool` or `_pool_readings` is planned from `circuit` rather
than `layout`, Starlark passes `--circuit-only`, which:

- binds `PoolIdentity.circuit_only` (`identity.proto`) so layout and
  circuit-only plans never collide;
- plans activities with `Metering::ResistorsOnly` (`transform.rs`,
  `em_plan.rs`), connecting MOSFETs, capacitors, diodes, and ideal devices
  directly to their `flat_net` nets as `METERED<k>` (preserving `flat_devices`
  indices for `kept_channels` and `metered_voltages`) while metering only
  `PdkResistor`s through 0 V sources;
- leaves `Tran.solver` at the deck's default (KLU) whenever no 0 V meter source
  was inserted (`!has_meters`, since no meter-only matrix rows exist), and
  selects SPARSE whenever at least one 0 V meter was inserted (so a circuit-only
  block with even one `PdkResistor` conservatively stays on SPARSE;
  ledare/toolbox/ngspice/docs/decisions.md, "An activity's metered transient
  solves on SPARSE ...");
- publishes `MeteredVector::Source` in `ElectromigrationEntries` only for
  metered devices (refusing unmetered `i(term("DUT/..."))` terms in looks of
  layout-less activities);
- restricts `_pool_readings` (`_listed_readings(..., circuit_only = True)`) to
  `circuit_mode` checks, refuses `readings = "electromigration"` with
  `circuit_mode = True` in `pdk_checks.bzl`, and refuses
  `--readings=electromigration=...` under `--circuit-only` in
  `pool_readings.rs`, reading activity `currents` with
  `Metering::ResistorsOnly`.

Because layout-less and laid-out pools now produce different decks, a
`layout = False` sweep variant at a laid-out block's own parameters no longer
shares activity sessions with the laid-out block's fully metered pool.
*Rejected:* omitting `electromigration_pool` on layout-less targets (would break
`voltages`, `diode_bias`, `hot_carriers`, and `resistor_currents` on targets
without a layout); sharing the laid-out fully-metered pool with layout-less
targets (forces 4× extra 0 V sources and 4× extra saved current columns per
MOSFET on layout-less blocks and sweeps that never run wire electromigration).

**A check's accepted shortfalls and opt-outs live in the target's exceptions
file; no check adds an attribute of its own for either (decided by the user:
proposals/done/signoff.md, decision 1, updated 2026-11-22 in
proposals/done/exceptions_file.md; a shared file's target decided by the user on
2026-12-02, proposals/done/symbolic_block_macros.md, decision 8).** Each
`ledare_block` and `ledare_variant` that lists anything names a textproto file,
`exceptions = "<block>_exceptions.txtpb"` (`ledare.Exceptions`,
`ledare/exceptions.proto`), whose top-level `target` lists every target that
reads it (a block and its variants may share one file, or each may have its own;
no entry is inherited), or, where several targets read one file, the
`ledare_exceptions` target that names them. Entries are `known_violation`
(rules), `guideline_decline` (guidelines, either a Ledare check or a package
deck's `guideline` ID with `output` counts), and `unchecked` (checks that have
nothing to read in the block, independent of PDK). Each entry states its `why`
once over all of its `item`s (or `output`s), scoped by `pdk` (empty means all of
the target's processes) and `target` (empty means all targets named at the top;
an item's `target` narrows its entry's).

- A file that one target reads is named as a file; one that several read is a
  target, `ledare_exceptions(name, src, targets)`, which each of them names,
  `exceptions = ":strongarm_shared_exceptions"`. The macros tell the two apart
  by the label's extension, `.txtpb` for a file. Each block and variant declares
  its facts, `name_facts`, a target without dependencies that holds its
  processes, whether it has a layout and a spec, its `unfinished`, and the label
  of the exceptions that it names, as a string. `ledare_exceptions`, a symbolic
  macro, reads the facts of its `targets`, which it derives from their labels,
  so a facts target is visible to `//ledare`; it can't read the targets
  themselves, which depend on their extractions, and those on it. It fails for a
  target of its list whose facts name other exceptions or none, and each
  extraction fails for a shared target whose list lacks its own target, so the
  readers are held both ways. A listed target's facts must name the target
  itself (`_FactsInfo`'s `label`), so that an alias of another target's facts in
  their place lists no target under another's name; a shared target's name
  doesn't end with `.txtpb`, which a file's label does; and its `src` is the
  source file itself, not a filegroup or an alias of it. Each target still
  extracts the file for itself, its own entries on its own processes into its
  own files, which no other reader shares: the shared target gives each
  extraction the file and every reader's facts, against which the validator
  checks it, as it holds the file's `target:` lines equal to its readers. So a
  file is read one way: where one target names it directly and others through a
  shared target, each sees the others' lines as targets that don't read it
  (`ledare/exceptions/tests.rs`,
  `file_named_directly_and_through_a_shared_target_fails`). The extraction is
  `name_exceptions_extract`, which leaves `name_exceptions` free. A shared
  target is named after its file, `<stem>_shared_exceptions`, as
  `strongarm_shared_exceptions` for `strongarm_exceptions.txtpb`, as no reader's
  target then begins with its name. *Why:* a package-wide finalizer that found
  every extraction of a file with `native.existing_rules()` gave each its
  readers until 2026-12-02, which a symbolic macro can neither call nor
  instantiate, and `ledare_block` and `ledare_variant` become symbolic macros
  (proposals/done/symbolic_block_macros.md, step 5). *Rejected:* the finalizer,
  kept (above); `ledare_package()`, a finalizer that each package of blocks
  calls (a line in every package for what two targets of it need);
  `exceptions_readers` on each reader (the same list, stated once a reader);
  each reader validating the file from its own view (no new API, but a `target:`
  line for what no longer reads the file would stand, and a variant that forgot
  its `exceptions` would fail its checks without saying why); one extraction of
  a shared file for its readers (two readers may list different shortfalls and
  take different estimates on one process); `ledare_exceptions` depending on its
  readers' targets (a cycle).
- A check is named by one key. An item is the shortfall as the check's failure
  names it, so that an author copies it from the failure: a net and a layer,
  `vdd: m3`, for `electromigration`. An item carries `at_most` where the check
  holds a PDK's figure (the worst ratio to the figure that the block accepts,
  above 1) or an exact count (`redundant_cuts` and `u_shaped_diffusion`).
- An item that names a device, a net or a group of devices names it as a
  reference does (proposals/done/names_and_terminals.md, "References", step 2;
  the crate `circuit_references`): a device of the block's own module by its
  name, `M3`, and one of a placed block by the path of its instances, as
  `Cell.flat` gives it, and the device, "/" between them, `X1/M3`, `X1/X3/M3`; a
  net alike, `X1/mid`; a matched group by its members joined by "+", after a
  placed block's path, `M1+M2`, `X1/M1+M2`; so the voltage check's
  `X1/M3: V_GS`, and the tap distance's (step 5 of proposals/done/signoff.md).
  Not by the flat netlist's name (`XX1.M3`), which ngspice's flattening gives
  and the simulations key, so that one device has one name in every check's
  items, and the one that a layout's statements and a bench's probes give it.
  `ledare/exceptions/` reads each by the crate and refuses a text of no
  reference's form in the crate's words, which show the forms; the spelling that
  this entry took until 2026-12-12, `X1:M3`, `X1:M1/M2`, gets that refusal and
  none of its own (proposals/done/names_and_terminals.md, decision 10).
  *Rejected:* each check its own form (three were in flight: the flat netlist's,
  a cell's path and the matching test's, which a block author would learn by
  check); the matching test's form, `X1:M3`, `X1/X3:M1/M2`, which this entry
  took until 2026-12-12 (a parent's author met one device as `DUT/X1/M3` in a
  bench, `X1/M3` in the layout's statements and `X1:M3` in the exceptions file;
  the colon marked where a path ended before a group whose members a slash
  joined, which `+` makes needless; the user's decisions 3, 4 and 8 of
  proposals/done/names_and_terminals.md).
- `unchecked` names a check that has nothing to read in the block, the same on
  every PDK: the check requires it there and refuses it where it has something
  to read, so that it can't go stale, and reports "unchecked: <why>". A check
  that follows another's opt-out (`opt_out_follows` in `CHECKS`), as each check
  that reads the electromigration check's pool follows that check's, takes no
  entry of its own: its file gets the followed entry's reason, which changes
  nothing for it where the block has none of what it holds, which has nothing at
  risk ("The checks that read the electromigration check's pool, ...").
- `transient_figure` states a block's own figure for a device class's transients
  on a PDK, in place of the voltage figures that hold them at DC ("A block may
  hold its devices' transients to a figure of its own, ..."): `peak`, `duty`,
  and `why`, scoped by `target` (when shared) and `pdk` as the file's other
  entries are. It is not a check's shortfall listing: it states the figure that
  holds the items and accepts no shortfall, so that a line within it is OK.
- `estimate_decline` and `estimate_override` state what a target takes of
  Ledare's estimates (blocks.md, "A block declines one of Ledare's estimates in
  its exceptions file ..."), scoped by `target` and `pdk` as the file's other
  entries are, one without `pdk` on each of the target's processes that has the
  estimate. They aren't a check's listing: each is refused where nothing in the
  block rests on the estimate (the opposite of `unchecked`'s rule), and the
  extraction checks each against `ESTIMATES` in `listing.bzl`, `CHECKS`' sibling
  (`--estimate`), as loading a BUILD file checked the attributes
  `declined_estimates` and `estimate_overrides` before them. The extraction
  writes, per process, a file of each kind that an action reads
  (`ESTIMATE_KINDS`: a mismatch, a finger's stress, what the pool's planning
  reads), of the names declined and each override's value alone, sorted, and a
  file of each reader's reasons (`ESTIMATE_REASON_READERS`); every target has an
  extraction, of no file where it names none, whose files of the kinds are then
  empty at the same paths, so that a target's first exceptions file reruns no
  simulation.
- What stays in `BUILD.bazel` isn't a check's listing: `unsimulated`, the spec's
  tests that a target's spec checks leave out, is a choice that changes what the
  checks' actions run, so its kinds reach them (specs.md, "A target may leave
  its spec's tests of Monte Carlo samples ...").
- A check that they serve is strict both ways, and keeps running: it fails on a
  shortfall that isn't listed, on a listed one beyond its `at_most` or that no
  longer falls short, and on an entry that names nothing that it measures; a
  listing tags no test manual, so the block's other items stay checked.
- One build action per target, `name_exceptions_extract`
  (`//ledare/exceptions:exceptions_extract`, Rust), reads each reader's PDK's
  compiled `ledare.PdkList` (`PdkInfo.list`, via `--list=<reader>|<pdk>|<path>`)
  together with Ledare's four invariants (`drops`, `matching`, `postlayout`,
  `symmetry`), validates the file process by process, and extracts one binary
  `CheckExceptions` file per process and implemented check (including the four
  invariants), one `GuidelineDeclines` file per process for package-deck
  guidelines, one `TransientFigures` file per process for the target's transient
  figures, and `electromigration_opt_out.binpb` for the children test (when the
  target's PDKs declare an `electromigration` opt-out, either as a check or as a
  pool's `opt_out_key`). It fails, naming the file's line, on a check absent
  from the reader's PDK's list (or unimplemented or spec-held on that PDK), an
  item out of its check's form, an entry without `why`, `at_most` where the
  check takes none or its absence where it does, a rule's item in
  `guideline_decline` or a guideline's in `known_violation` (including per-item
  `item_basis` overrides and `PdkList.guideline_matching_rules`), duplicate
  items for one target/PDK/check, a check that reads a layout's cells in a
  target without a layout (one that runs on a circuit alone it takes, "A target
  without a layout has a circuit-only sign-off, ..."), `postlayout` in a block
  without a spec, an `unchecked` entry of a check that follows another's
  opt-out, a check both listed and unchecked, or listed beside the opt-out that
  it follows, a malformed or duplicate `transient_figure` (of a target without a
  layout on a process whose voltage check runs of a layout alone, unknown
  process, invalid device class, peak not above 1, duty not strictly between 0
  and 1, blank or multi-line `why`, or beside an `unchecked` entry for
  `electromigration`), an unknown target or PDK, or a mismatch with the target's
  `unfinished` attribute. Because each check and each process's transient
  figures get their own binary output, editing one entry's reason changes only
  that check's file (and those of the checks that follow its opt-out) or that
  process's `transient_figures.binpb`, and reruns only its readers (tests,
  tables, sweeps, and any `name_<pdk>_signoff_data` that someone builds), never
  simulations or report actions. Its program contains no test's judging code and
  no check's measuring code, and no other action's program contains it.
- One mechanism serves every check: a PDK declares its checks and pools on its
  `ledare_pdk` target (`ledare_check` and `ledare_pool`, compiled into
  `PdkInfo.list`), with each check's `basis` (and optional `item_basis`),
  `shortfall_uses_figure`, `opt_out`, `opt_out_follows`, `reads_layout`,
  `reads_spec`, and `unfinished`, while Ledare holds the four invariants
  (`drops`, `matching`, `postlayout`, `symmetry`) and each check's item-form
  validator in `ledare/exceptions/` (which `//ledare/exceptions:exceptions_test`
  holds in parity with the real PDKs' lists and invariants). Each test reads its
  checks' extracted binary files via `--listed=<check>|<rlocation>`, the
  children test reads each child's electromigration opt-out via
  `--listed-child=<target>|electromigration|<rlocation>`, and DRC and the
  sign-off table read deck declines via `--listed-guidelines=<rlocation>`, from
  `LedareBlockInfo`'s `exceptions`, `guideline_files`,
  `electromigration_opt_out` and `children` structs. The judges' crate `listing`
  (`ledare/listing.rs`) parses them into entries, each its `why` and `at_most`,
  for the checks that the test names, refusing another check's file: the
  electromigration test reads `electromigration`, the voltage test `voltages`,
  the symmetry test `symmetry` and `drops`, the matching test `matching`, and
  the children test the parent's `electromigration_opt_out`. It is in the tests'
  and the tables' programs alone (`//ledare/signoff/table:signoff_data`'s under
  the manual-view exemption, "No action's program contains a test's judging
  code"), so an edit of how a test reads a listing reruns no check's action.

*Rejected:* keeping the three dicts (`known_violations`, `guideline_declines`,
`unchecked`) in `BUILD.bazel` (they grew to half the blocks' BUILD files,
repeated shared reasons across items, and grew Starlark helper programs); a
`.bzl` file per block or a custom Python-like syntax (the user chose textproto,
2026-11-22); one mixed list of rules and guidelines (hides whether a bypassed
Not OK is a rule or a guideline); compiling the whole file into one binary for
every test (editing one reason would rerun every check's test on the target); an
attribute per check, as `known_overcurrents` and `no_electromigration_check`
were; an item as a structure of the check's own.

**A sign-off, pool, or matching check's failure names the part of the exceptions
file that the PDK's list gives its item.** Where a check's test or table failure
names where a shortfall belongs, whether it is unlisted, beyond its pin, a
stated count, an entry that falls short of nothing, an inner-cell entry, an
unknown item, or a listed item of an opted-out check, it says
`guideline_declines` (an entry, `guideline_decline`) of an item that the PDK's
list gives a guideline's basis on the process, else `known_violations`
(`known_violation`). For listed checks (both `CHECK_TOOL_SHAPE_SIGNOFF` and
`CHECK_TOOL_SHAPE_POOL_CHECK`), the item's basis is its own where the list gives
one (`CheckEntry.item_basis`), else its check's (`basis`), read through the
shared `pool_reading::Section::listed` (re-exported by `answers_reading`); for
`matching`, a rule is a guideline when it is `non_minimum_size` or named in
`PdkList.guideline_matching_rules`, shared through
`match_properties::is_guideline_rule` between `ledare/exceptions/validate.rs`
and `matching_reading`. `signoff_judge` gives both `judge_report` and
`judge_pool` the list's `CheckEntry`, while `_matching_arguments` passes each
rule in `PdkInfo.guideline_matching_rules` as `--guideline-rule=<rule>` to
`reading matching` (so edits to unrelated entries in `PdkList` do not invalidate
`_matching` tests), and the sign-off table passes the same list entry or
`guideline_matching_rules` to its line builders. Production judging
(`signoff_judge`, `reading matching`, and `signoff_table`) never takes the
section from a tool configuration's or report's `guideline` flag, which
describes how a hazard's source is worded and may differ from the list's basis;
the answers program's whole-report `signoff` mode, which read no list and fell
back to it, is gone ("The answers program judges no whole sign-off report,
..."). *Why:* a block copies a check's failure into its exceptions file ("each
item as the check's failure names it"), and a failure that names the wrong part
sends it a round of the build that the extraction refuses — as happened for
gf180mcuD's `well_bias` and `source_tap_distance`, `matching`'s
`non_minimum_size` and guideline rules, and sky130A's
`preferred_resistor_currents`, while `narrow_poly` hardcoded singular
`guideline_decline` and `hot_carriers` said "the exceptions file". *Rejected:* a
check's part by its key (it differs between PDKs and between items); passing the
whole `PdkList` file to `reading matching` (would re-run every block's matching
test on edits to unrelated checks in `PdkList`); the configuration's `guideline`
(it says how a source is worded, and it has no item's basis); the finding's
`guideline` (the configuration's, copied).

The judge's failure of a check also ends with one entry to paste that declines
every item that falls short, that the target doesn't list and that the list
gives a guideline's basis,
`guideline_decline { check: … pdk: … target: "<target>" why: "<why>" item { name: … at_most: … } … }`
(`answers_reading::guideline_decline_entry`,
`matching_reading::guideline_decline_entry`, and the pool checks'
`guideline_decline_entry` helpers over the shared
`pool_reading::guideline_decline_snippet`, `ratio_bound`, and
`textproto_string`), each name a quoted textproto string, its `at_most` as the
exceptions' validation takes one (`check_at_most`): of a check whose list entry
holds a figure (`shortfall_uses_figure`), the ratio rounded up to two decimals
across the whole finite range, its exact value cut to hundredths where that
parses to the ratio, else the hundredth above, so that pasting it can't fail,
and `<at_most>` where the ratio isn't a finite number above 1, which the
validation refuses; of a counted check (`signoff_checks::finding_counted`), the
exact count; of any other (including `matching`), none. Inherited child findings
(and `matching`'s `inner` shortfalls) are omitted so a parent declines only its
own residual items. For these checks, a rule's items get no entry, and the
redundant cuts' findings get none either: a single cut that no statement covers
has no count for a pin, and a listing accepts none of it. The redundant cuts'
entry declines instead the stated single cuts that the file doesn't, a
statement's or a size's (`SignoffReport.stated`), each item with its exact
count, summed over its reasons, which the stated cuts' problem asks for and
names the reasons of without an entry of its own, so that one entry covers the
check (the user's decision of 2026-12-06; "The redundant cuts hold every
connection to two cuts ..."). By exception, `hot_carriers` and `voltages` keep
their own pre-existing multi-line `to_list_with_section` suggestions (which
include the block's real `target`, tolerance-padded `at_most` bounds, update
lines for pinned items, and `voltages`'s `ForwardBiased` / `transient_figure`
guidance), splitting unlisted items into `guideline_decline` and
`known_violation` blocks according to `Section::listed` with textproto-quoted
strings. Only the judge and matching test print pasteable entries: the sign-off
table, which reads the list's entry for each item's statement, prints none. The
user decided on 2026-12-06 the guidelines alone for the single-line paste
entries, the rounded-up figure, the placeholder and one entry per check. The
sign-off table names the entry that accepts a sign-off check's listed item by
the same part: its `Item.accepted_by` and its acceptance's statement are
`guideline_decline` of an item that the list gives a guideline's basis, else
`known_violation` (`accepts::accepts_as`, a sentence each statement and reason).
The gate holds each item to its acceptance's statement, each such acceptance to
naming its items and counting none, and takes a bound and its words of a
sign-off check's finding's decline (`accepts::bounds`, `of_entries`), so that a
guideline's item declined with an `at_most` passes and the view reads it
"declined". G13's and a guideline deck's declines still count their findings and
bound none, and the other families still name every entry of the file
`known_violation`. *Why:* the failure is what a block copies into its file, and
a whole entry with a bound that holds saves a round of the build per item; the
table and the view say the part that the block's file lists the item in.
*Rejected:* a single-line `known_violation` paste entry for rule-only checks (a
rule's shortfall is read and fixed, not pasted; `voltages` and `hot_carriers`
already have their multi-line `to_list` guidance with tolerance padding and
update items); the ratio as the failure prints it, to the nearest hundredth
(pasted below the ratio, it fails); a placeholder for every bound (each needs a
look-up); an entry of each item (one `why` is written over the check's items);
`known_violation` of every sign-off item (the view read a guideline's decline as
a known violation); the check's basis for the table's statement (an item's own
basis may differ).

**A block that lists what a foundry or its use rejects is unfinished: no other
block and no chip can use it.** A listed shortfall of `postlayout` (an
invariant) or of any check whose PDK list (`PdkInfo.list`) marks `unfinished`
(`drc`, `antenna`, `tap_distance`, and `device_sizes` on today's PDKs;
proposals/done/signoff.md, decisions 10 and 12, the tap distance's decided by
the user on commit 30a628178: a foundry's rule, which GF180MCU's deck doesn't
code and the foundry rejects all the same; the device sizes' since G27 of
proposals/done/pdk_rules.md, "A device's sizes are held to what its class
allows, ...", where only a generator states the size too, as the user decided on
Commit f94f932eb), keeps the block's tests green and its other checks running,
so that it can be worked on in main. Otherwise a parent would build on a block
that isn't finished, and the only record of that would be an entry in the
child's exceptions file, which nobody reading the parent would look at. Because
Bazel decides when a BUILD file loads whether `name` is the block or a failing
target and who may see `name_library`, `BUILD.bazel` declares
`unfinished = ["<pdk>", ...]` for the processes on which the exceptions file
lists an unfinishing check, and `name_exceptions_extract` fails unless
`unfinished` matches the file's unfinishing processes both ways. `name` is then
a target that fails when anything depends on it, naming the processes and the
exceptions file ("... is unfinished on gf180mcuD: its exceptions file,
unfinished_exceptions.txtpb, lists what a foundry or its use rejects, ..."), and
the library is `name_library`, visible only to the block's package, to scratch
code and to framework_tests, Ledare's tests on real blocks, which take a block
as a specimen and rely on none of its results (a block's alternative layout, a
variant that leaves its statistics unsimulated, among them); and
`name_<pdk>_gds`, the only way to use the layout outside its package, fails on a
PDK in `unfinished`, naming the exceptions file, and builds on the others: a GDS
is one PDK's, and there it passes every check and carries no listing to hide.
The block's source files are private to its package, so they can't be used
without the library either. `name` fails on every PDK, even those where the
block lists nothing: a parent can only use it once the shortfall is fixed, or
once the block drops the parameters of the PDK where it falls short. Changing a
block that has parents so that it lists one means fixing or removing the parents
first; `bazel test //...` fails until then. A listed shortfall of another check
(`matching`, `symmetry`, `drops`, `electromigration`, `voltages`, `well_bias`)
is a trade-off that a finished block accepts, with why. The unfinished block of
`ledare/tests/known_failure_test`, which lists four of them on gf180mcuD, all
but `device_sizes` (the tap distance by an n-well that it draws between its
transistor and its tap), and nothing on sky130A, checks that a parent can't be
built, and that its GDS fails on gf180mcuD and builds on sky130A;
`//ledare/exceptions:exceptions_test` holds that a listed `device_sizes` entry
marks a block unfinished. A target that leaves its spec's Monte Carlo or
gradients unsimulated is unfinished too, on every PDK, as nothing has judged its
statistics (specs.md, "A target may leave its spec's tests of Monte Carlo
samples ..."). *Rejected:* relying on the parent's own post-layout spec (it can
list a shortfall too, silencing the child's); private visibility (the error
wouldn't say why, and invites widening the visibility); the library visible to
scratch code alone, as it was (framework_tests, which test Ledare on real blocks
and take no block's results, couldn't take an unfinished target as a specimen);
a visibility of their own for the targets that leave their statistics
unsimulated alone (two rules for one state, where every unfinished target serves
those tests alike); blocking only the PDKs where the block falls short (a
provider passing the entries to parents, and parents accepting them in their
BUILD files, which hides them again); every listing marking a block unfinished
(a block that accepts a matching trade-off, with why, is finished, and blocking
its parents would push an author to lower the intent instead, which blocks.md's
"Blocks declare their groups at the levels their targets ask for" refuses); no
listing marking it (a listed DRC violation or post-layout shortfall would reach
a parent and a chip).

**Per-PDK check policy lives solely in `ledare.PdkList` (`ledare_check` and
`ledare_pdk`), not in Starlark or Rust lookup tables.** Every per-PDK check
attribute (`shortfall_uses_figure`, `purposes`, `unfinished`, `opt_out`,
`opt_out_follows`, `basis`, `reads_layout`, `reads_spec` on `ledare_check`, plus
`guideline_matching_rules` and `spec_held` on `ledare_pdk`) is authored once in
each PDK package and compiled into `ledare.PdkList` (`ledare/pdk/list.proto`).
Consumers read the compiled `PdkList` directly: `ledare/listing.bzl`'s retired
`CHECKS` table, `ledare/signoff/table/accepts.rs`'s hardcoded `FIGURE_CHECKS`,
and `ledare/signoff/table/lines.rs`'s hardcoded guideline `PURPOSES` array are
gone. Pool-check Starlark metadata (`POOL_CHECK_SPECS` in
`ledare/pdk_checks.bzl`) serves both `ledare.bzl` and fixture pools without
duplicating parallel dicts. In the sign-off table, each `Line` records its
resolved `Bound` (`signoff_table.proto`, populated by `accepts::link_for` from
`PdkList` and `signoff_checks::counted`) and `consistency_main` validates every
table line's bound against each PDK's decoded `PdkList`
(`gate::consistent_with_lists`). *Rejected:* keeping parallel Starlark
(`listing.bzl::CHECKS`) or Rust (`FIGURE_CHECKS`, `PURPOSES`) tables beside
`ledare_check` (every new check or custom PDK had to update multiple distant
lists and silently drifted when any was missed); leaving guideline `purposes`
hardcoded in `signoff_table` (hides per-PDK guideline intent from the PDK
package that declares the check).

**Intrinsic built-in check traits and shared item-string codecs live in the pure
leaf crate `//ledare/signoff/checks:checks_rust` (`signoff_checks`).** What is
intrinsic to Ledare's own invariants and built-in checks — rather than per-PDK
policy — lives in one pure leaf crate (`ledare/signoff/checks/`):

- `registry`: `INVARIANT_CHECKS`, `INVARIANT_CHECK_KEYS`,
  `INVARIANT_UNFINISHING`, `CountedKind`/`CountedNoun` (`counted`,
  `finding_counted`), and `check_reads_fill` (whether a check reads fill during
  inheritance, defaulting to `true` — fail-closed — for unknown/custom PDK
  checks).
- `symmetry_items`: formatting, parsing, canonicalization, and `drops` vs
  `symmetry` classification of parasitic and group item strings, shared by
  `signoff_symmetry`, `ledare_exceptions`, `layout_reading`, and
  `signoff_table`.
- `item_keys`: shared item vocabularies, formatters, and parsers for paired
  `<net>: <layer>` / `<device>: <cut>` / `<group>: <rule>` / `<test>: <label>`
  items, `voltages`, `hot_carriers`, `guard_rings`, `tap_contacts`, and
  `mos_capacitor_area`, shared by report producers, `ledare_exceptions`, check
  judges, and `signoff_table`.

`checks_rust` depends only on pure circuit-name leaf crates
(`//ledare/circuit:names_rust`, `//ledare/circuit:references_rust`) and carries
no measuring code, judging code, heavy dependencies, or PDK data (PDK and proto
deps are confined to its `rust_test` targets), so producers,
`exceptions_extract`, judges, and `signoff_table` all link it without violating
`no_dependency_test` or `no_judging_test`. Contract tests hold `BUILTIN_CHECKS`
complete against all shipped PDK lists, `ITEM_CHECKS` in `ledare_exceptions`
equal to `BUILTIN_CHECKS`, emitted voltage quantities equal to
`VOLTAGE_QUANTITIES` (which surfaced the missing `"V_AC"` diode quantity), and
formatted item keys accepted by `builtin_item_validator` (which surfaced
`tap_contacts` `"n-well of <dev> (<i> of <n>)"` disambiguation suffixes).
*Rejected:* placing codecs in `ledare_exceptions` (producers cannot depend on
exceptions extraction); keeping independent item-string parsers and vocabulary
arrays in each producer, judge, validator, and table module (caused silent
grammar drift between what a check emits and what exceptions or the table
accept).

## DRC and LVS

**SKY130 block DRC uses the package's KLayout and own decks, while Magic
performs extraction and LVS.** The package's own deck now covers the rules that
led Ledare to run Magic's `drc(full)`; the latter duplicated checks and gave
Ledare a second DRC authority. See proposals/done/drc_package.md's decision 8
for the retirement. *Rejected:* keeping Magic DRC in block sign-off beside the
package decks, where duplicate findings and different readings would obscure
which rule a block met.

**The DRC package configures each PDK's decks and its own rules; Ledare checks
every layout with all of them.** GF180MCU's signoff deck is KLayout's. SKY130
uses the PDK's KLayout deck and the package's own deck; the own deck checks
Table Ig's antenna ratios and EGAR condition. SkyWater's own signoff deck is
Calibre's, under NDA. The KLayout deck checks manufacturing rules
(`sky130A_mr.drc`, front end, back end and grid), which checks their width and
space (npc.1, npc.2, nsdm.1, nsdm.2, psdm.1, psdm.2), NSDM and PSDM over the
same diffusion, and diffusion contacts' space to NPC (licon.13). It takes half a
second for a block. A layout passes if it passes every deck; a test checks that
narrow implants fail on both PDKs. The package's own deck now codes NPC's 0.1 µm
enclosure of poly contacts (licon.15); the descriptor's drawing rule keeps the
NPC that Ledare draws at that figure. Magic still extracts and does LVS on both.
Each PDK's `drc_config` target (`//third_party/drc/<pdk>:drc_config`) bundles
its compiled decks, output kinds, own decks, PDK root marker and only the PDK
files those decks read; `drc_tool` (`ledare/toolbox/drc/defs.bzl`) passes it in
`decks` to the PDK-independent runner (`//third_party/drc:check` via
`//ledare/toolbox/drc:drc_program`). What the decks' rules mean to Ledare's
judging is the tool's judge configuration, of its own since step 2's 2.18 of
proposals/done/pdk_packages.md: `drc_tool(judge = "<pdk>_drc_judge.txtpb")`, a
`DrcJudgeConfig` (ledare/signoff/drc/judge_config.proto) that `<name>_judge`
(`drc_judge_config`) compiles itself, so that a PDK package outside Ledare needs
none of Ledare's internal schema targets, and that the tool carries as its
`config`: each hazard beside `drc` that the PDK's list answers by the tool, by
its key, with the deck and the rules of it that report it, its source and
whether it is a guideline (sky130A's and gf180mcuD's `antenna`), and the
package's guideline IDs that Ledare's checks judge (`package_guidelines`). The
DRC run reads `decks` alone, so an edit of the judge configuration reruns no
DRC; the DRC test (the judge's `--decks` and `--config`) and the sign-off table
read both. Until 2.18 both bundled PDKs passed the same compiled decks as
`config` and `decks`, and the judge read the antenna's rules and the package's
guidelines from the PDK's sign-off catalogue, through its manifest. *Rejected:*
checking implant rules only in Python over layout tests' specimens (blocks'
layouts would go unchecked); bundling runner decks inside `drc_tool.config`
(editing judge-only config would rerun DRC); the judge configuration in the DRC
package's ledger (the package names no Ledare hazard, and its runner none of its
users); the antenna's answer in the sign-off tool's configuration (the sign-off
program doesn't check it, and its edit would rerun every sign-off report). The
package's decks now check every block layout, including their own PDK-specific
readings of rules missing from the supplied decks.

**DRC of a layout is two actions: the DRC package's run of its decks
(`//third_party/drc:check`, aliased at `//ledare/toolbox/drc:drc_program`), and
Ledare's adapting of its report with the cells
(`//ledare/toolbox/drc:drc_adapt`, toolbox/drc/adapter.rs).** The run is the
package's own program, its top the GDS's one
(third_party/drc/docs/decisions.md), taking the PDK's `drc_config`
(`drc_tool.decks`) via `--config`, `--output-kinds`, `--pdk-root` and
`--package-root`, so its native databases keep the package's names,
`klayout_drc.lyrdb`; the adapter writes Ledare's DrcReport (whose proto stays in
the framework at `ledare/signoff/drc`, with `drc_actions` in
`ledare/layout/layout.bzl`), as `toolbox/drc/drc_check.py`'s `adapt` did
(proposals/done/layout_in_rust.md, step 15i), and publishes the databases in
Ledare's names, `drc.lyrdb`, which the DRC test and the table read. An edit of
the adapter reruns it alone, never the decks. The tests run the decks in process
and the adapter as a process (`toolbox/drc/drc_check.py`'s `drc_report`), as the
in-process sweep did. *Rejected:* one action, which reran every block's decks on
any edit of Ledare's reading of their report; a run program of Ledare's calling
the package's runner, which kept Ledare's Python in the build's path; the
layout's top written to a file for the package's rule to read, glue for nothing.

**KLayout DRC leaves out the density rules, and counts the report's items.**
GF180MCU's density rules (COMP, Poly2 and metal coverage: `DCF.1b`, `DCF.1d`,
`PL.8`, `M1.4` to `MT.3`, `MT30.7`) are for whole dies, which fill shapes bring
up to the required coverage; a block alone can't meet them, so the descriptor
runs the deck with `decks=all,-density`. The deck exits successfully whether or
not it finds violations (its own `exit` on failure is commented out), so
violations are the items of the report it writes, and a failing run (nonzero
exit, no report, or a report without rules, as when the options select none) is
an error. A violation in a child's cell is one item for each variant of the cell
that the hierarchical run reports it in, however often the cell is placed ("A
report says what ran and what it left out, ..."). The DRC package's program
checks the GDS's one top cell, which Ledare doesn't name, as its rule's
attributes can't hold the name that the layout action makes, and refuses a GDS
of none or several (third_party/drc/docs/decisions.md).

**SKY130's antenna hazard is checked by the package's own KLayout Table Ig
deck.** It measures each connected gate at the process stage that makes a
conductor, using the original cut masks, Table Ig's perimeter and area figures,
diode credit, and pAntennaShort's exemption. The PDK's configured KLayout deck
has no antenna rules. Magic's extraction-style check was retired in D10. Its
partial walk starts above the gate's active plane and evaluates contacts only on
their home plane; poly and licon are on active, so it skips both. It flagged a
gate connected to a substrate tap despite Table Ig's exemption. The own deck has
a breaking and meeting fixture for each Table Ig ratio. The former Magic patch
for per-gate traversal has no remaining user; Magic stays for extraction and
LVS. The package's retirement record maps each pinned Magic antenna declaration
to its new output and records the different Magic figures: model-stack heights
and a Via1 parameter error, neither an additional Table Ig rule. The antenna
deck separates MiM top plates from their grounded bottom plates. *Rejected:*
retaining Magic with its substrate-short false positive; filtering its findings
after another deck's output.

**The DRC test reads `drc` and each hazard that a deck answers under its own
key, which it tells by the PDK's answer, from the DRC tool's judge configuration
(proposals/done/signoff.md, "Exceptions and opt-outs"; the descriptor's until
2026-10-30, the sign-off catalogue's until step 2's 2.18 of
proposals/done/pdk_packages.md).** DRC's action runs every deck that the package
configures, and a hazard that a deck answers (`antenna`) is a check of its own,
which the sign-off table gives a line of its own. So a rule that fails is the
hazard's whose answer claims it (`claims` of the crate `signoff_configs`: a rule
that the answer names, by its name in the deck's report, of the deck that it
names, or any of a deck of the hazard alone, `"magic_antenna"` /
`DrcDeck.MAGIC_ANTENNA`), and `drc`'s otherwise: on gf180mcuD, the `ANT` rules
that its answer names are `antenna`'s; on sky130A, the named Table Ig outputs of
the own deck. Each has its key in `CHECKS` (`deck`), which a test holds to the
judge configurations: every key marked so is a hazard that every PDK answers by
a deck, and every hazard that a deck answers has one (ledare/signoff's
`judge_configs_test`, which gets the keys by its environment, as Starlark can't
read a configuration); a deck answer names a deck that the package runs, with
the rules that report its hazard; and no two answers claim one rule. An item is
a rule as the test prints it: its name in its deck's report, a KLayout deck's
category ("M1.1", "ANT.16_i_ANT.2"), or Magic's description, as Magic names its
rules by description alone ("Antenna violation detected at plane metal1"). The
test (the answers program's DRC test, signoff/answers_tests/drc.rs, by the crate
`answers_reading`'s `drc_problems`, whose failures are by the key that they
fail, which the sign-off table's lines read too) reads the PDK's answers of the
DRC tool's judge configuration, which the run's entries give it (`--config`)
beside the decks that the run read (`--decks`) and which no action's program
reads (pdks_and_tools.md, "A sign-off answer is in a file that only its readers
load, ..."), and gets what the block lists for `drc` and for each hazard that
`CHECKS` marks `deck`, as every test does ("A check's accepted shortfalls and
opt-outs live in the target's exceptions file; ..."). It is strict both ways: it
fails on a rule that fails and isn't listed under its key, and, where the block
lists it under another, says under which; and on a listed one that doesn't fail,
which no longer fails where its deck lists it among the rules that it checked (a
KLayout deck's categories, in `drc.lyrdb`), names no rule of the decks where
none does and every deck that ran names its rules, or either, where Magic's ran,
which reports only the rules that fail; and on an entry of a hazard that the PDK
answers by no deck. A listed shortfall of `drc` or of a hazard that a deck
answers marks the block unfinished ("A block that lists what a foundry or its
use rejects is unfinished, ..."). The test prints, beside each rule, its key
where it is a hazard's and why the block accepts it; the report that it writes
to its outputs isn't marked, as no field of `DrcRule` holds it: one in
signoff/drc/drc_report.proto would rerun every layout's DRC adapting step
(`LedareDrcAdapt`, "DRC of a layout is two actions: ...") for a mark that only
the test's outputs carry. The unfinished block of
ledare/tests/known_failure_test lists gf180mcuD's `M1.1` and `ANT.16_i_ANT.2`
(its reports_test), and check_test holds sky130A's antenna to the same.
*Rejected:*

- the split in the action, its report giving each rule's key (the action would
  judge: which key accepts a rule is the listing's matter, "A check's action
  measures, and its test judges by what the block lists"; and an edit of how
  rules are split, `claims`, or of an answer would rerun every layout's DRC,
  where the run reads its decks alone and an edit of the DRC tool's judge
  configuration reruns none, since step 2's 2.18 of
  proposals/done/pdk_packages.md);
- one key, `drc`, for every rule of DRC's decks (the sign-off table's antenna
  line couldn't say what the block accepts of it, and an antenna, which is often
  the block's wiring's, would read as a gap in Ledare's rules);
- the hazards' rules in listing.bzl, where a BUILD file loads (Starlark can't
  read the descriptor, so they would be a second list of each PDK's rules, to
  keep in step with its answers);
- the descriptor's file named in the test's arguments (a flag of its own for
  what `pdk.load` finds in the runfiles, as Ledare's other tests and tools load
  a descriptor, which check_test's call of the test would have to pass too).

**LVS is Magic extraction and netgen.** netgen exits successfully when the
netlists differ, so the report's final result decides, and a property error
(e.g. a different width) fails LVS too. Tests check that DRC and LVS catch a
narrow wire, a different device size, a different connection and a different
pin. netgen's setups take the MIM capacitors for black boxes, so LVS compares
their sizes itself, and a difference fails its properties too
(layout_library.md, "A cell records each MIM capacitor and resistor that it
turns a quarter, ..."). Magic's rc file and netgen's setup file come from the
LVS tool's own configuration (`<pdk>_lvs.txtpb`, compiled as
`ledare.toolbox.lvs.LvsConfig` in `ledare/toolbox/lvs/config.proto`, paths
relative to `--pdk-root`, refusing absolute paths and `..`), rather than from
`Pdk.verification`, whose fields for them step 4.3b of
proposals/done/pdk_packages.md removed (pdks_and_tools.md, "A PDK names its
layout tools: ..."); `layout_lvs` passes `--descriptor`, `--simulation` (the
simulator's configuration, whose unit of length the capacitors' sizes are read
in), `--pdk-root` (requiring `ledare_pdk`'s `root` marker), and `--config`, and
a test harness that invokes `lvs_check.py` without an explicit `config` takes
its PDK's `PdkInfo.lvs.config`. The reference netlist that LVS compares the
layout with is written in `layout_lvs`'s own run (`LedareReferenceNetlist`,
`//ledare/toolbox/lvs:reference_netlist`) as the first of LVS's two actions,
reading the drawn circuit exposed on `LedareLayoutInfo`, rather than in
`block_layout`. *Rejected:* keeping `LedareReferenceNetlist` in `block_layout`
(ties a layout rule that doesn't run LVS to the LVS tool's reference-netlist
format); removing `Verification.magicrc` and `netgen_setup` from `pdk.proto` in
the same change (would alter the compiled descriptor bytes and rerun ~12,900
downstream actions).

**A feedback entry of Magic's extraction fails LVS, and stops the extraction
with parasitics; no block lists one.** Magic keeps much of what it warns of as
it extracts, a device that misses a terminal or a node without a name, as
feedback entries, a text and a box each, and prints only their number. netgen
can't see what they say: a dummy switch whose two sides one diffusion joins
round its gate's end is extracted with all of its diffusion on its drain and
none on its source (`as=0`), and matches uniquely. One crate runs each of
Magic's extractions, for LVS and, twice, with parasitics
(toolbox/extraction/magic_extraction.rs): it has Magic save its feedback after
the caller's script (`feedback save`), reads each entry with its place in the
top cell's frame, and refuses a run whose feedback is missing or isn't as many
entries as Magic counts, so that none read is none warned of. LVS's report holds
them (`LvsReport.warnings`), and each makes `netlists_match` false, as a
capacitor of another size makes `properties_match`, so that every reader of the
verdict, the post-layout checks and a parent's among them, takes the layout as
one that fails LVS; the test prints each with its place, and a refusal of the
layout as unverified names the first. (The sign-off table can print them too,
but it reads the extraction with parasitics, which a flat layout that warns has
stopped.) The extraction with parasitics fails instead, naming the GDS, the PDK
and each warning, as it does for a pin on nothing: its result is what
simulations read, and nothing may simulate a netlist that may not be of the
layout as drawn. What Magic only prints, and keeps no entry of, is not checked:
"Device has multiple lengths", "No matching extraction type for device", ports
that are electrically shorted, and extresist's "Missing terminal connection of
device"; a scan of Magic's log for those would be a check of its own.

No warning is a block's to accept, as nothing else of LVS's is: on 2026-12-23 no
block's layout left one on either PDK, nor did any other of the 707 that the
repository's targets draw but four fixtures' with an N+ diode on SKY130. Theirs
is the one that says nothing of the netlist, "Could not determine device
boundary", which the crate leaves out by its words (`HARMLESS`): SKY130's tech
file extracts the diode as a subcircuit, whose width and length Magic looks for
along an edge that it shares with its other terminal; the diode's is under it,
and it is written with its area and perimeter, measured of its diffusion, alone.
A device that is written with a width and a length gets nought for both there,
which LVS's comparison of sizes fails. The rows' end dummies, which Magic warned
of until it was patched ("A transistor with its source and drain on one net has
each side's diffusion"), warn no more. Nor does a label on two pieces of metal:
LVS extracts with Magic's unique names, by which the second piece's `vss`
becomes `vss_uq0`, a net that netgen compares, joined to the first by a placed
block's metal or not.
`//ledare/layout/stick/cases:dummy_switches_check_test_<pdk>` holds both checks
on the joined dummy switch and the extraction on a bent gate. *Rejected:* the
warnings as a check of the exceptions file (each is a layout that Ledare drew
otherwise than Magic reads, to be fixed in the drawing or, where Magic is wrong
of every layout alike, left out once here); a verdict of their own beside
`netlists_match` (each reader of LVS's verdict would have to know it, and one
that didn't would pass the layout); the warnings in the extraction's message for
its readers to refuse (the planning, the symmetry check and scratch code each,
where a result that isn't written can't be read); turning off Magic's unique
names, so that it warns of a label on two pieces (pieces of one name are one net
in its netlist, which would hide an open); a patch of Magic's that drops the
diode's warning (a rule of its own in Magic for one that Ledare can tell by its
words).

**The devices that Ledare draws are held to each PDK's rules of device
recognition by fixtures of Ledare's own, which the PDK's own KLayout LVS deck
and Ledare's LVS each run; a class that the GDS doesn't carry is the circuit's,
which Ledare's LVS compares.** The rules are GF180MCU's truth table (4.4), its
Resistor layer (10.3) and RES_MK (PRES.9a, HRES.12a), SH.9's separate heads, and
SKY130's via2.X.1 and antenna.rst's convention, which the PDKs' DRC decks leave
to LVS (proposals/done/pdk_rules.md, G27).
`//ledare/signoff/lvs:foundry_lvs_test_<pdk>` draws each fixture of
`<pdk>_foundry_lvs.txtpb` (signoff/lvs/foundry_lvs.proto), an inverter,
resistors or a capacitor, with Ledare's generators: both LVS match it, and the
deck extracts each of the circuit's devices with its cell, its terminals' nets
and its sizes. Each of its variants drops a layer, adds one that Ledare doesn't
draw, or runs the deck with another option, and the fixture states what each LVS
makes of it, and which cells the deck extracts: under Dualgate the 3.3 V devices
are the 6 V ones, and an HRS and the diodes the 5 V/6 V area's; a resistor
without RES_MK, or an HRS without the Resistor layer, is none; the deck run at
POLY_RES 2k extracts Ledare's 1K HRS as a 2K, and the netlists differ, where
Ledare's LVS, whose Magic has no 2K, matches. So the 2K and 3K HRS, whose layers
are the 1K's, and a Poly2 body without RES_MK are held from the circuit: the
class names the cell that Ledare's LVS compares, and the deck's run names the
HRS's sheet resistance, 1k for the descriptor's `poly_high`. The deck reads the
circuit as CDL that the test writes from its devices, as it reads no subcircuit
call of Ledare's netlist, and runs with bash alone on its PATH. Ledare's LVS
stays the one that blocks pass. The two bugs of the decks' comparison that the
fixtures found are the DRC package's findings, which the repository's patches of
the decks fix (its decisions.md, "The package adds no patch ..."). The GF deck
took no M of a resistor (`gf180-lvs-resistor-m`): the CDL writes a resistor's
strips with M, as the PDK's xschem symbols do, and a fixture of two strips
matches with the deck's `combine` and without. The SKY130 deck compared no top
cell's pins (`sky130-lvs-top-pins`): a fixture's variant, a resistor cut off
from its pins, now fails in both LVS. *Rejected:* the PDK's deck on every block
beside Ledare's LVS (a second authority, and so a second set of gaps for each
block to meet: before the patches, the GF deck failed a resistor of two strips,
and the SKY130 deck passed an open to a pin); a check of the truth table's
layers in Python (the decks read the layers, and a check of Ledare's would hold
its own reading); the fixtures by PDK in the test's code (a PDK's facts are in
its files, decisions.md, "Ledare's Python names no PDK"); a class read from the
GDS where its layers are another's (the GDS can't say it, the circuit does). The
inverter takes a device class (`Inverter.device_class`, `core` where none):
gf180mcuD's fixture of `thick_oxide` devices, which the rows draw under their
Dualgate band, matches in both LVS, the deck and Magic each extracting
`nfet_06v0` and `pfet_06v0` with the circuit's nets and sizes, which the test
reads of Magic's netlist for LVS cell by cell (Magic's own tech file reads
Dualgate, so no patch of it is needed); without its band both refuse it, as they
refuse a core inverter, an HRS and either diode under a band drawn as the rows
draw one (`Variant.band`), Magic extracting the 6 V cells there as the deck
does. Its 300 nm fingers, ordinary and butted (`inverter_butted.stk`, the rows'
taps between them), flared at the 6 V neck, match alike.

**A block's layout, DRC, LVS and extraction are rules that read its
LedareBlockInfo, and the sign-off and LVS tests' arguments rules that read their
reports'.** `_layout_targets` in ledare.bzl makes a block's layout targets on a
process. `name_<pdk>_layout` (`block_layout` in ledare/layout/layout.bzl) draws
the layout from the block's `name`: its stick diagram or its procedural layout,
with what draws it (`diagram`, `layout_script`), and its parameter file on the
process, all from the provider. It returns the GDS, the cells, the golden test's
Drawing of the layout, the drawn circuit (`drawn_circuit`, from which
`layout_lvs` writes the reference netlist) and the circuit as
`LedareLayoutInfo`, from which DRC's run of `name_<pdk>_signoff_reports`
(`signoff_reports`, of `drc_actions`), `name_<pdk>_lvs_report` (`layout_lvs`,
which writes the reference netlist `<name>.spice` and runs LVS),
`name_<pdk>_extraction` (`layout_extraction`) and `name_<pdk>_gds`
(`layout_gds`) read the files and the process, and the golden, matching and spec
checks and the spec checks' pools what they measure, rather than drawing the
layout again (specs.md, "Area, power and delay"). `name_<pdk>_signoff_arguments`
(`signoff_arguments` in ledare/signoff_test.bzl) and `name_<pdk>_lvs_arguments`
write the sign-off and LVS tests' arguments, one a line, from the block's
sign-off reports (`LedareSignoffReportsInfo`: DRC's report, KLayout's
`drc.lyrdb`, its deck config, and every other listed tool's report) and LVS's
provider (`LedareLvsInfo`), and the sign-off test's from what the block lists
for the checks that it reads (`--listed`, `--listed-guidelines`, `--estimates`
and `--transient-figures`, from its LedareBlockInfo), with the files that they
name in their runfiles; the tests, which run the sign-off judge
(`//ledare/signoff/judge`) and the LVS reading program
(`signoff/reading_tests`), get `@<its path in the runfiles>`. The tools that the
actions run come from the PDK: DRC's runner and adapter from the PDK's `drc`
check tool (`PdkCheckToolInfo`), and fill, LVS and extraction from the PDK's
configured layout tools (`PdkInfo.fill`, `PdkInfo.lvs`, and
`PdkInfo.extraction`, each a `ledare_layout_tool` returning `PdkLayoutToolInfo`
with its program, external EDA tools in exec configuration, and PDK files).
`block_layout`, `layout_lvs` and `layout_extraction` hold no private tool
attributes for fill, LVS or extraction, fail at analysis naming the PDK and
missing kind if the PDK omits that tool, and keep PDK files out of the block and
everything that depends on it. What is chosen when BUILD files load stays there:
whether the block has a layout, which decides whether these targets exist; the
targets' names and their outputs', which other targets name as files (the spec
check after layout and the render; the symmetry check names the layout and the
extraction, below); the tests' sizes and dependencies; and the processes that
the target states in `unfinished`, which `name_<pdk>_gds` fails with, naming its
exceptions file, and which tags it manual. So a block's layout targets can be
made in any package from the block's target alone, as a variant's are
(blocks.md, "A variant is made from its block's target, ..."), at the cost of a
target of arguments per test. *Rejected:* genrules whose commands the macro
formats, as they were (a variant's would name its block's layout generator, a
target private to the block's package, and its entry point, which only the
block's sources say); the layout's files in LedareBlockInfo (the block's `name`
would draw its layouts with its own provider's generator, and a variant's `name`
would have to draw its own); checks that take the block and the process and find
the layout's files by their names (each would repeat what the layout states, and
could name another process's files); outputs that the rules declare from their
own names (the targets that name the files as labels, the spec check after
layout and the render, would have to read them from the providers instead); the
DRC and LVS tests' arguments in their `args`, from the files' labels (they would
name the layout's files by the macro's names for them rather than by the layout
that they check, and a block's checks would get their arguments two ways).

**The symmetry, matching and electromigration checks' simulations, reports and
arguments are rules that read the block's LedareBlockInfo and its layout's.**
`_layout_checks` in ledare.bzl makes the three checks of a block's layout on a
process. The symmetry check's pool, `name_<pdk>_symmetry_simulations`
(`symmetry_simulations` in ledare/spec/simulation.bzl), plans the calibration
from the block's `name`, its parameter files, its spec of data's hooks' file and
its requirement files on the process and the symmetry test's schedule
(`symmetry_simulations`), and from the layout's targets: `name_<pdk>_layout`,
whose LedareLayoutInfo gives the circuit and the process, and
`name_<pdk>_extraction`, whose LedareExtractionInfo gives the extracted netlist
and the layout that it is of. It fails to build if the layout is another
block's, or the extraction another layout's. Its planner, signoff/symmetry:plan,
and the program of its readings, `name_<pdk>_symmetry_readings`
(`_symmetry_readings`), signoff/symmetry:read, are Rust programs, each one for
every block and PDK, which carry none of the block's code
(proposals/done/measurement_api.md, step 7): the rules give them the PDK's
descriptor, Ledare's estimates of a mismatch on the process, the coefficients of
its estimates of each finger's stress, against which they hold what each session
read back, and the spec's hooks' file, whose hooks they build with the runner's
crate `spec_fixtures` (specs.md, "The checks read a spec of data's DC states and
activities ..."). The readings' program reads the extracted netlist, the spec
and the pool, refuses a netlist that doesn't name its nets as the schematic
does, and writes what the report reads (SymmetryReadings in
signoff/symmetry/symmetry_readings.proto; proposals/done/layout_in_rust.md, step
16c): the netlist parsed with the PDK's vocabulary, what the spec says of its
typical DC state, and the calibration reduced (symmetry_readings.rs's `reduce`
in ledare/signoff/measure); the report, `name_<pdk>_symmetry_report`, takes the
check's Rust program, signoff/symmetry:symmetry_report, one for every block and
PDK, which the action gives the PDK's descriptor, which reads the readings and
the circuit, the netlist as the readings' cards, and carries none of the block's
code, the calibration's benches nor a Python SPICE parser
(`report_program_imports_test`), so that Bazel keys it on its readings' bytes
(proposals/done/layout_in_rust.md, step 16h); and, since step 6.2 of
proposals/done/pdk_packages.md, the extraction's typed result (`--extraction`),
of which it reads the passives' sizes in nanometres and their points, which the
readings' cards, the netlist's words, don't hold ("The symmetry test's drops
attribute each extracted card ..."), so that a layout's edit that leaves the
readings as they were reruns the report too, where the readings recording the
sizes would have changed every readings file of a block with passives
(netlists_and_simulation.md, "Code that reads an extracted netlist reads its
typed result, ..."); and, as the planner and the readings' program do, the
layout's cells that it was extracted from (`--cells`), whose units hold the
points ("The symmetry check reads the cells that its extraction was extracted
from, ..."). The planner links the crate `signoff_symmetry`, the report's, whose
comparison of the matched groups finds which simulations its comparisons will
ask for ("The symmetry calibration is planned by the group comparison itself,
..."), so that an edit of the crate reruns every block's symmetry planning, as
of no other check's. The electromigration check's pool
(`electromigration_simulations`) is planned from the same provider and the
layout's circuit, by its planner, a Rust program, one for every block and PDK,
which the PDK's pool entry names
(`//ledare/toolbox/signoff:electromigration_planner`;
toolbox/signoff/pools/em_plan.rs) and which the rules give the PDK's descriptor,
the block's spec's hooks' file (`--spec-file`) and the coefficients of the PDK's
estimates of each finger's stress, as they carry no PDK's files and build no
block, apart from their reports' programs (`pool_programs_crates_test`), as are
the programs of the pool's other checks; and the matching check's program,
signoff/matching:matching_report (matching_report.rs), one for every block and
PDK, which the action gives the PDK's descriptor and sign-off file and which
carries no block's code, apart from its origins',
`name_<pdk>_matching_origins_tool`, signoff/matching/matching_origins.py with
the block, all its code, as it builds the block's schematic of its schematic
generator, given as `--generator`, with nothing of its layout among its inputs,
and its PDK's descriptor. The report rules (`_symmetry_readings` and
`_symmetry_report`, `_matching_report`, `_pool_readings` and the sign-off
reports' runs of the pool's checks, `signoff_reports`) give their actions the
files by their paths, from the same providers and the pools, and nothing that
the block lists ("A check's action measures, and its test judges by what the
block lists"). The matching report's arguments include, as `--cells`, the cells
that the layout action drew, from the layout's LedareLayoutInfo, which the
action reads; as `--self-index` and `--tested-index`, the tested indices of the
block and of the targets below it, at any depth, which name the cells that their
layout actions drew at their targets' parameters by their fingerprints, which
the action reads rather than drawing those blocks again or reading their cells
(see "A matching report knows which cells blocks' own tests check from a tested
index of each target, ..."); and, as `--origins`, whose code each placed module
is, which `_matching_origins` writes of the declared generator and sources'
modules of each block that the block depends on but its own (its `--other`),
which the `_depended_on` aspect gathers from their LedareBlockInfo, as the
children test's do (see "A cell placed that another block's code made ...", and
"The matching check reads whose code each placed module is from a file of its
own, ..."). `name_<pdk>_symmetry_arguments`, `name_<pdk>_matching_arguments` and
`name_<pdk>_signoff_arguments` write the tests' arguments, one a line: the
report, and the target's extracted exception binaries for the checks that each
test reads (see "A check's accepted shortfalls and opt-outs live in the target's
exceptions file; ..."), from the block's provider, with the files that they name
in their runfiles; the tests get `@<its path in the runfiles>`, as the LVS test
does. What is chosen when BUILD files load stays there: the targets' names and
the programs' dependencies (the PDK that each imports). So every check of a
block's layout can be made in any package from the block's target alone
(proposals/done/block_instances.md, step 5d). *Rejected:* the pool as a
`simulation_pool` whose arguments, files and schedule the macro states, as it
was (a variant's would name its block's generator and spec, which only the
block's BUILD file states); the planner in the provider (blocks.md, "A block's
name is a rule that forwards its code and returns LedareBlockInfo"); the circuit
and the extracted netlist by their files' labels (the test would name the
layout's files by the macro's names for them, rather than by the targets that
make them); the blocks that the matching test knows as drawn by their own tests
in a file of their own beside the test's arguments, `_matching_tested`, as they
were (a test would get its arguments from two files, and the rest from its
`args`).

**`finish` checks the finished, merged shapes against each MOSFET marker, the
decks' rules of it and Ledare's own spaces, in the layout's words (step 3 of
proposals/done/mosfet_classes.md).** `mos_markers::problems` (the step
`mos_markers` of `finish`, wherever the PDK declares a marker) finds:

1. diffusion, taps or poly inside a band nearer its edge than the marker's
   enclosure (DV.6, DV.8), naming the shape and the shortfall;
2. diffusion, taps or poly that crosses a band's edge (DV.7, PL.9);
3. an n-well that crosses a band's edge, which no rule of the deck names but
   which is the band's to some of its rules and not to others (below);
4. a non-marker shape outside a band nearer it than `Tech::marker_space` for its
   layer, checked independently against each disjoint band component of the
   marker that neither the shape nor (for diffusion, poly and n-well components
   tracked by the earlier checks) its connected component overlaps;
5. two marker layers that no `mos_classes` entry names together nearer than
   their space, whatever they cover;
6. a gate, poly over diffusion, under a set of markers that is no entry's;
7. a connected n-well that holds a PMOS gate under a marker with `own_wells` and
   one outside it (DV.9).

A substrate tap, p-diffusion outside every n-well, is excepted from the first
two, as the rules except it. Shapes are classed by their GDS layer. This is not
membership: `finish` sees flat shapes and no class or run, so a contributor
moved wholly beyond a band's outside space reads as core geometry. That each
contributor stays inside its band is the placement's check and the lowering's
bounds (rows.md, "A marker's band reaches past each of its run's contributors
..."). Nor does `finish` check spacing between two bands of one marker layer or
tell two bands of one run from two of two runs where an entry names both layers;
placement, the seam table and the foundry deck (DV.2) hold those. gf180mcuD's
thick-oxide and mixed frames, each broken by moving or cutting its band, are
refused by this check and by the foundry's deck under the same rule
(ledare/tests/thick_oxide_test's and mixed_frame_test's `agreement_test`).
*Rejected:* leaving the markers to the decks alone (a broken band found only in
DRC, in the deck's words and not the layout's).

**`finish`'s check of an n-well across a MOSFET marker's band decides it band by
band: a marker with `own_wells` refuses every such well, and one without refuses
only a well that holds nothing that the band covers, where it gives a space to
n-wells (proposals/done/mosfet_classes.md, "Step 6 design").**
`mos_markers::problems`' third check handles the two kinds of markers
differently: under a marker with `own_wells`, it checks whether the union of the
marker's bands covers each connected n-well that overlaps them (equivalent to
checking per band, since bands of one marker are disjoint) and refuses any well
that crosses an edge; under a marker without `own_wells` that gives a space to
n-wells, it checks each connected band component independently: a well that
covers diffusion or taps under that component, whole, crosses it legitimately,
shared with rows outside the band's run, and passes there; one that covers none
of them, though it may clip one, is refused, "nwell ... crosses MOSFET marker m
at ... and holds none of the diffusion under it", though it may pass at another
band of the marker; and where the marker gives no space to n-wells no well
across its bands concerns it. Every well across a band is still recorded against
the bands that it overlaps, so that the check of outside spaces excuses it from
those alone. The descriptor requires a marker's space to n-wells only with
`own_wells` (pdks_and_tools.md, "A MOSFET marker gives a space outside it to
n-wells only where ..."). *Rejected:* checking coverage by the union of a
non-`own_wells` marker's bands (a well that holds one run's diffusion under one
band and clips another band, holding nothing there, would pass).

## Post-layout specs

**Post-layout specs run the same spec on the extracted netlist, with explicit
subsets where `after_layout(...)` states one.** `name_<pdk>_postlayout` runs the
block's spec with the netlist extracted from its layout as the block under test,
so pre- and post-layout results judge the same expectations and limits and their
reports differ only in `netlist` — unless a test in `.spec` explicitly declares
`after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")` to
run a validated strict subset of its pre-layout conditions or fewer Monte Carlo
samples after layout (specs.md, "A test may narrow its post-layout conditions or
Monte Carlo sample count..."). Where a post-layout report records
`postlayout_subsets`, the sign-off table's `Spec` line stays rated `OK` and the
block stays **finished** (unlike `unsimulated`, which drops whole populations
across both checks and marks the block unfinished), because pre-layout still
verified the full grid and post-layout verified its stated subset; the line
records a `Resting` clause of kind `POSTLAYOUT_SUBSET` right after the rating
(e.g., `after layout, 25 of 225 conditions`, naming individual tests where they
differ, verified by `gate.rs` after any `MISMATCH` and `NETLIST` clauses),
qualifies the `Spec` lead sentence ("on the conditions checked" / "on the
samples checked"), and adds a result sentence naming every subsetted test, its
counts, and `why`; spec-held guideline rows (`RESISTOR_SIZE` and
`SUPPLY_WIRING`) carry the `POSTLAYOUT_SUBSET` clause and notes of the tests
that hold them; the sign-off HTML view shows the subset clause beside the
collapsed row's rating so reduced coverage is visible without expanding the row;
and qualification tables show `25/225 conditions` with a cell footnote. Benches
don't change: the extracted block has the schematic's ports, and its nets have
the schematic's names, so a probe of an internal net finds it in both (see "Net
names" below). Devices inside the block don't survive extraction by name.
*Rejected:* rating a post-layout subset `UNCHECKED` or marking the block
unfinished (blocks GDS and parent blocks even when pre-layout checked the full
grid and post-layout checked nominal and extreme corners); hiding subsets from
the `Resting` clause (would make a 25-condition post-layout pass
indistinguishable from a 225-condition pass in the sign-off rating column).

**Post-layout results need a layout that passes LVS.** The extracted netlist of
a layout that doesn't match its schematic simulates without complaint, and is
wrong: an n-well not connected to the supply made a StrongARM look 10 % faster
than it was. So `extracted.of_extraction` takes the layout's LVS report along
with the extraction's typed result, and `extracted.block` along with its text,
and each refuses one that doesn't pass, is of another cell, or is of another
GDS: the report and the extraction each record the SHA-256 of the GDS they were
made from (the message in its `gds_sha256`, the text in a comment on its first
line), which catches a stale passing report from before a layout change, when
the cell name, made from the schematic, stays the same.
`verified.extract_verified` runs LVS and then extraction, on one CPU, and makes
the block, for scratch code. A post-layout `SpecReport` holds the LVS report,
and datasheets mark one without a passing report **UNVERIFIED**. In Bazel, LVS
is a build action, `name_<pdk>_lvs_report`, which writes its report whether or
not the netlists match; the LVS test and the post-layout spec check read it, so
LVS runs once and alongside extraction. The check's planning reads it too, as it
builds the block from the extraction's typed result (`extracted.of_extraction`;
netlists_and_simulation.md, "Code that reads an extracted netlist reads its
typed result, ..."), which needs a passing LVS report of the same GDS; when the
layout doesn't pass, planning and the check's report actions fail without
simulating, naming the LVS test (next entry). The cost is that simulation also
waits for LVS, which is quick next to it. *Rejected:* LVS and extraction in one
action, one after the other (slower builds for large circuits); planning that
doesn't wait for LVS (it can't build the block without a verified extraction);
an LVS report as an argument without the GDS hash (nothing ties it to the
netlist); wrapping the extracted netlist in a proto with the hash (it would no
longer be a SPICE file to read in `bazel-bin`); checking only in sweeps (Bazel's
post-layout tests and scratch code would still skip LVS).

**A generated layout that fails LVS fails the build.** Ledare draws a block's
layout from its schematic, so a layout that doesn't match it is an error of
Ledare's, a gap in its model of the layout that `finish` or a check before LVS
should catch, and is closed there, not a failure of the block's design. So it
fails the post-layout spec check's planning and report actions, and so the check
and the block's qualification table fail to build, beside the LVS test, which
fails; that it is obnoxious is the point. The datasheet still marks a
post-layout report without a passing LVS report UNVERIFIED, for scratch code's,
which makes its reports in process, as the in-process sweep did. *Rejected:*
recording the LVS failure in the post-layout report, its column marked
UNVERIFIED, so that the check's test fails rather than its build (it would file
a framework error among the block's spec failures, in its test and its table).

**A post-layout shortfall is listed by expectation, and the test passes when
exactly the listed ones fall short: it is never tagged manual.** When a block
meets its spec in the schematic but not post-layout, the design needs work that
may take a while, but `bazel test //...` must stay green. The block lists each
expectation that falls short in its exceptions file (`known_violation`), by PDK,
under `postlayout`, as a test of the spec and an expectation, "delay: energy",
as the qualification table names its rows, the test by its method's name without
`test_`, over all its conditions; a variant's entries are its own. The
post-layout test, `name_<pdk>_postlayout`, gets its extracted `postlayout`
exceptions binary with its reports in its file of arguments, which
`_spec_arguments` writes from the LedareBlockInfo, and ledare/spec/reading.py's
`problems` fails it on an expectation that falls short unlisted, naming it as an
item; on a listed one that meets its limit at every condition, or that names no
expectation of the spec's; and on any error, which no entry accepts. With
`--test`, the entries of the tests that it doesn't select aren't judged. The
test before layout takes no entries. So the block's other requirements stay
checked, and its qualification table, rendered, shows the shortfall as it fails.
A listed shortfall marks the block unfinished ("A block that lists what a
foundry or its use rejects is unfinished, ...").
ledare/tests/known_failure_test's unfinished block, whose use on gf180mcuD asks
for what only the schematic meets, no coupling into its gate's wiring, lists it
there, and ledare/tests/variant_test/elsewhere's `sized_unfinished`, a variant
whose use asks for it, lists it as its own. *Rejected:*
`known_postlayout_failures`, a reason by PDK that tagged the post-layout test
manual, and the table's check with it (every other requirement on the PDK went
unchecked until the failure was fixed, and the entry couldn't go stale, as it
named no expectation; proposals/done/signoff.md, decision 1); an entry by
condition (a spec's conditions are its to change, and the table names an
expectation's row over all of them).

**Retained extracted-circuit experiments share provenance and measurements.**
The DAC and StrongARM characterization tools use `extracted.from_files` to bind
passing LVS and the extraction fingerprint to the actual GDS bytes, of a
`ledare_sweep`'s variant's own GDS and extraction beside its record's LVS
report, or of a saved in-process sweep's directory; the variant's parameters,
which the LVS report doesn't bind, they hold to the record's digest of them, or
to the parameters that an in-process sweep's record embeds (specs.md, "A sweep
of Bazel targets' record names each variant's own target and the digest of its
parameters, ..."). Their circuit interventions use `extracted.diagnostic`: a
distinct module and subcircuit, an explicit unverified label, and no `* ledare:`
metadata (including device positions). The block owns which elements change; the
framework owns discarding the physical identity. A diagnostic never becomes a
verified extract by presenting the original LVS report. StrongARM retains its
decision-threshold scan and all three capacitor equalizations in a
textproto-driven tool, outside its pure block sources.

`parasitics.capacitances` aggregates extracted wiring capacitors by known flat
schematic nets in farads. Mirror checks and both characterization tools use it;
intrinsic MOS capacitance remains in the device models. Absolute control-to-bias
coupling in the DAC and signed output-to-clock differences in StrongARM query
the same data, without pretending the DAC has mirrored victims. This measurement
primitive implements neither sensitive/aggressor declarations nor routing policy
from proposals/coupling.md. Static supply loading and swinging-aggressor
coupling also remain distinct quantities. The 25 uV input scan step is
resolution, not numerical convergence evidence or an application offset
allocation. *Rejected:* copying the DAC's provenance/parsing machinery into
StrongARM (would permit their checks to drift); retaining an extraction
fingerprint on an edited circuit (false provenance); treating a diagnostic's
electrical result as acceptance of a layout; deriving a universal capacitance or
offset budget from the measured cancellation.

## Extraction

**A block's fill is extracted as floating metal, each square a net of its own,
and taken out of the netlist exactly as the couplings that it adds; nothing is
grounded.** Both PDKs' Magic tech files read the fill layers as types of their
own that get no capacitance, which would miss the coupling that fill adds
between wires, so the extraction moves each fill square onto its layer's drawn
datatype before Magic reads the GDS, and drops the fill's marks
(`FillLayer.extracted_as`; the dummy diffusion is the substrate, and the dummy
poly over it is left out), refusing first a square that touches a drawn shape of
its conductor (the next entry). Each square is then a node that only capacitors
touch, which ledare/toolbox/extraction/floating.rs takes out of the netlist: a
charge-neutral conductor f leaves C_if·C_jf/ΣC_f between each two of its
neighbours i and j, the Schur complement of the capacitance matrix, exact in any
order of elimination, which it takes the node with fewest neighbours first, so
that what the nodes add stays few. As Ledare's patch of Magic's writer writes a
capacitance under 1e-21 F as 0, "too small to tell from it"
(third_party/magic/ext2spice_small_values.patch), the reduction writes nothing
under 1e-21 F as a nonzero number either, so that it writes nothing that Magic
wouldn't. A new pair under 1e-21 F is omitted when both of its nodes appear on
other cards (a device, an existing capacitor, a nonzero `Cf` card, or another
retained zero `Cf` card; provisionally retained zero cards are pruned once both
endpoints have another card), and written as 0 only where dropping it would
leave one of its nodes on no card. A connected lattice of fill squares couples
nearly every pair of nets bordering it, almost all under 1e-21 F; in a
1,480-MOSFET SAR logic block on GF180MCU, 162,529 of 179,161 capacitors were `0`
F `Cf` cards, which still created matrix entries in ngspice and slowed transient
simulation by 6 to 7x while contributing nothing. Writing the `0` card only when
a node would otherwise have none eliminates those empty entries while keeping
what the extraction's check of the pins reads: two 1e-6 fF capacitors in series
through a floating node still keep their two pins on a card. A chain of floating
nodes divides a coupling at each, and the reduction wrote `2.36293353e-100f` in
the five-bit current DAC's specimen on sky130A, and 8.5e-252 fF of a chain of
125 nodes, past the exponent of two digits that the SPICE grammar reads ("Ledare
writes the SPICE that ngspice reads of an extracted block from the block's typed
cards, ..." in netlists_and_simulation.md). The substrate's node, which Magic's
`.ext` names, is kept. On a fixture of two m1 wires with a row of squares
between them (`fill_extraction_test`, both PDKs), the coupling with the squares
floating lies between the squares grounded and the most that a floating
conductor can add. The netlist's header says how many squares were taken out and
how many areas the block states (`* ledare: own fill ...`), and the Spec line
says after layout that the results include the block's own fill, the PDK's
generator's, extracted floating and taken out exactly, and, where the descriptor
gives it, its reading of the exclusion (sky130A's waffle drops). Neither names a
layer left open, as no block leaves one (layout_library.md, "A block carries its
own fill, ..."): until proposals/done/fill_under_parents.md's step 3 the
extraction read the layers whose marks were missing over the top cell and both
named them, and a block with none wrote the same header and Spec line as now, so
no other block's netlist changed with them. *Rejected:* grounding the fill (it
turns its couplings into capacitance to ground and hides what it adds); keeping
the nodes with a large shunt to ground for a DC path, ngspice's `rshunt` (a node
a square, and a corner frequency for every test to stay above); keeping every
zero-valued `Cf` card (grows quadratically with nets bordering fill and costs 6
to 7x in ngspice with zero electrical effect); a capacitance threshold above
1e-21 F below which nonzero couplings are dropped (no threshold stands in for
simulation; on the SAR logic block a 1 aF threshold gave only another 1.3x while
shifting edges by up to 0.63 ps); the SPICE grammar widened to the exponents
that the reduction can write (ngspice reads a C card's value past a double's
normal range as a NaN, and no exponent bounds what a chain of nodes divides a
coupling to).

**The extraction refuses a fill square that touches or overlaps a drawn shape of
the conductor that it reads the square as.** It checks the flattened geometry,
each point as it is written, before the fill moves onto the drawn datatypes,
after which a square and a wire are one conductor that nothing can tell apart
(ledare/toolbox/extraction/flat.rs's `touching`, `FillLayers::apart`): a closed
square that shares a point with a closed shape, along an edge, at a corner,
across one or inside it, in integers, the shapes found in buckets of their
boxes. Its words name the GDS, the square's layer and box, the conductor by its
name and the shape's box, and that a block's fill keeps off its own shapes and a
parent's fill action takes the squares near the parent's shapes out of its
blocks' fill ("A placed block's fill gives way to the metal that its placers
draw over it, ..." in layout_library.md), so that a square that the pruning
should have removed fails the extraction rather than joining a wire's net, as it
did without complaint in the probe of proposals/done/fill_under_parents.md. It
holds on any PDK, from `FillLayer.extracted_as` alone, with no figure of the
descriptor's. It is the check that SKY130's decks don't give, which read no
metal fill, and it covers the square that a wire contains, which GF180MCU's deck
doesn't report (the DRC package's `test_dm3_containment_gap`); GF180MCU's deck
checks the separation on a square's own metal where the gap is more than none
(DM1.3 to DM5.3), and the fill's tests the generator's distance on both PDKs
(layout/fill/fill_pattern_test.rs's `pruned`). Python's parity cases of the
flattening, which didn't check, keep `apart` off. No existing layout has such a
square. *Rejected:* checking after the move (a square and a wire are one shape);
a distance of the descriptor's (it would repeat the generator's distances, which
the fill's tests hold); leaving it to DRC (SkyWater's decks read no metal fill,
and GF180MCU's misses a contained square); joining the square to the wire's net
(a block's results would hold metal that its layout doesn't draw as its).

**Extraction: Magic, with coupling capacitances and wire resistance.** Every net
becomes a network of resistors (`extract do resistance`), with its capacitance
to the substrate spread over the network's nodes (see below). Magic's defaults
leave out nets whose resistance it estimates at under 10 ohms or whose RC delay
at under 1 ps; both are off, as resistance matters at DC too (e.g. in a current
mirror's sources) and the estimate leaves out contacts and vias: a GF180MCU
transistor's drain wiring estimated under 10 ohms had 15. Resistance is not
small: glayout's lowest routing layer on SKY130 is local interconnect, 12.8 ohms
per square, and its mirrored pairs reach their gates through poly, so the
StrongARM has 100 to 800 ohms between an output and the latch's gates. With it,
the inverter's post-layout delay at the slow corner grew by 18 % (SKY130) and 1
% (GF180MCU), and the StrongARM's decision time on GF180MCU by 2 %; simulating
the StrongARM takes 5 times as long (a transient: 1.1 s against 0.2 s).
Extraction is a build action, so its result is cached and can be looked at
(`bazel-bin/.../name_<pdk>_extraction.binpb`, a `ledare.Extraction`).

**The extraction writes a typed result, `<name>_extraction.binpb`, of which the
card writer writes the SPICE text where a reader needs it (proposals/done/
pdk_packages.md, steps 3 and 6).** The result is a `ledare.Extraction`
(ledare/circuit/extraction.proto), a format of the framework's, as the
framework's code reads it: the block under test, the deck compiler and the
symmetry check. It holds the subcircuit's name; its ports, in the schematic
module's order where the extraction was given the schematic and its top module
has the subcircuit's pins, else in Magic's; its cards in Magic's order, each a
device (its cell, the nets on its terminals and its parameters by the names that
the PDK's cell takes them by), a parasitic resistor or capacitor (its two nets
and its value), or a comment line; the marks as fields (the GDS's SHA-256, each
transistor's point, the names check's words, the estimated squares and the own
fill); and the frame of Magic's text (its comment lines before `.subckt`, the
`.subckt` card's pins in its order and on its lines, the `.ends` card and the
lines after it, and each card's end comment, ` ; **FLOATING`). A node keeps
Magic's name of it, whole (the proposal's decision 26), and a value is the
grammar's number as written, so that a deck writes the same digits. The
toolbox's extraction program builds the message from the netlist that it parsed
and named (ledare/circuit/extraction_cards.rs's `message`), refusing a card that
the message can't hold as it is, and writes the text from the message alone
(`text`), so the two agree by construction; `layout_extraction` gives the
message as the target's file, in the output group `extraction` and as
`LedareExtractionInfo.extraction`. Until step 6 it kept the text as the target's
file, of the same bytes as before, for the readers that read it still, scripts,
tests and fixtures; step 6.3 moved those to the message and stopped writing the
text, and a block of the extraction is a module of its cards
(netlists_and_simulation.md). The block under test, its places, units, coupling
and what its netlist rests on included, the deck compiler, the runner's probe
walk and the symmetry check read the message (netlists_and_simulation.md, "Code
that reads an extracted netlist reads its typed result, ...").
framework_tests/private's `extraction_message_test` holds every block's message
to the cards that the grammar parses of the text that the card writer writes of
it, lines and all. The program's steps are one pipeline, the toolbox crate's
(ledare/toolbox/extraction, `extract.rs`). The crate was
ledare/layout/extraction and kept an unrun copy of the steps and of the marks'
writers until the symmetry check read the message and no longer linked it: LLD
keeps the exception tables of the functions that `--gc-sections` drops, so an
edit of any function of a crate that a program links, one that it never calls
included, changes the program's bytes (editing extract.rs alone moved `plan`'s
`.gcc_except_table` by 92 bytes), which reran every block's symmetry planning
and readings. Then the crate moved to the toolbox, the copy and the writers
went, and only the extraction's program, its tests and probes link it.
*Rejected:* a message of the typed fields alone, the text's frame left to the
text (the symmetry check's readings record the parsed netlist whole, its head,
lines and end comments, so a reader of the message couldn't keep their bytes);
the message parsed back from the text (the text would be its source, not its
copy); reading Magic's `.ext` files into the message, past its SPICE (a port of
Magic's reader and ext2spice, where Ledare writes its own message over the
grammar that it reads Magic's netlist by); the format in `ledare/toolbox`
(framework code reads it, as DrcReport stays the framework's); a node's name
read as the schematic's path (the proposal's decision 26); values as floats (a
deck would write other digits); editing the crate while the symmetry check
linked it (above).

**An extracted netlist's marks are fields of the extraction's message, and their
text's readers live apart from the EDA tool runners.** The extraction's program
writes the marks of its message's fields, by the card writer
(ledare/circuit/extraction_cards.rs's `marks`), as the text's first lines. The
block under test (`extracted.of_extraction`) and the symmetry check read the
fields. `layout/extracted_marks.py` owns the comment prefixes' readers of the
text, `extracted_from`, `naming_error`, `device_points`, `estimated_squares` and
`own_fill`, for a block made of text, a script's, a test's or a fixture's, and
the symmetry check's fixtures read the names check's lines by
`calibration_files::naming_error`. `extracted.py` and the Rust block-under-test
program (`//ledare/spec/dut:block_under_test`) read the extraction message
without importing eda.py, so an edit of how DRC, LVS or extraction runs doesn't
rerun the spec checks' planning and reports when the extracted netlist and LVS
report stay the same. `//ledare/spec:extracted_marks_imports_test` holds that
boundary in the runner's and the readers' runfiles. The SPICE comment format and
its checks are unchanged ("Post-layout results need a layout that passes LVS",
"An extracted netlist says where each transistor is" and "Nets are extracted
with only the pins labelled, then renamed"). *Rejected:* keeping the readers in
eda.py, as before (an edit of a deck's runner reran every spec check's planning
and reports, 336 planning actions and 12 reports on three blocks at commit
4042632f8, with no changed output); re-exporting the readers through eda.py
(callers would still load the tool runners).

**LVS's program runs Magic and netgen alone, and the extraction's what extracts
with parasitics: LVS's program runs the tools, the extraction's extracts and
names the nets, and verified.py runs LVS and the extraction together, for tests
and scratch code.** LVS's program (`ledare/toolbox/lvs/lvs_main.rs`, of the
crate `ledare/toolbox/lvs/lvs.rs`) runs batch Magic, Magic's extraction for LVS
and netgen (`eda.rs`), reading Magic's rc file and netgen's setup file from the
LVS tool's `--config` (`ledare.toolbox.lvs.LvsConfig`), and compares the MIM
capacitors' sizes; LVS's first action
(`ledare/toolbox/lvs/reference_netlist.rs`) writes the reference netlist that
LVS compares the layout with from the drawn circuit exposed on
`LedareLayoutInfo`; the extraction's program
(`toolbox/extraction/extract_main.rs`, of the crate `toolbox/extraction`'s
steps) flattens the GDS, extracts it with parasitics, running Magic by `eda.rs`,
and names its nets; `toolbox/lvs/lvs_check.py` runs LVS's program as a process
(`lvs_report`), and `layout/extraction_check.py` the extraction's
(`extract_parasitics`); and `verified.py` runs both (`extract_verified`) with
the schematic, the SPICE writer and the dummies, which neither action uses. The
extraction's program reads the dummies that the cells report from the cells'
library, as reported_dummies.py read them (`of_library`). So neither program
carries Python: an edit of the netlister, the mismatch, the cells' code or the
schematic's reruns no LVS or extraction action, and each starts faster (the
merge requests that made the changes measured them).
`//ledare/layout:lvs_imports_test` and `:extract_imports_test` hold it at
analysis, and `:drc_imports_test` that DRC's program carries neither gdstk nor
numpy, which it no longer needs to find the top cell (`runner.top_cells`, drc),
nor the DRC package's ledger, whose classifications the package's runner reads
from a table compiled from it. *Rejected:* the imports deferred into the
functions that use them (the runfiles, every action's inputs, would keep the
modules, so an edit of them would still rerun every LVS and extraction);
`extract_verified` beside `lvs_report` in `lvs_check.py`, as it was (LVS's
program carried the schematic and the extraction).

**Post-layout netlists of hierarchical layouts are extracted flat.** The cells
are flattened (extraction/flat.rs) before extraction with resistance, so that
the capacitance and resistance of a wire don't depend on which cell it is in.
The subcells' pins are labelled with their own nets' names, which would join
nets of the same name in different blocks (Magic then makes pins `a_uq0`, ...),
so they are left out; the nets inside the subcells keep their names with the
path of their instances (see below). A test checks a hierarchical layout
extracted flat against Magic's flat extraction without resistance of the same
flattened GDS, each two nets' capacitance within 0.1 % (`check_test`'s
`test_hierarchical_layout_is_extracted_flat`, on Ledare's chain fixture). A MIM
capacitor that stands turned a quarter in the top cell's frame, as its cell's
turn and the placements above it compose, has its width and length swapped back
to the schematic's (layout_library.md, "A cell records each MIM capacitor and
resistor that it turns a quarter, ..."). *Rejected:* extracting with resistance
hierarchically, cell by cell (not needed at these sizes, and not tested; see
Deferred, below); the hierarchical extraction without resistance as the
reference, as the test took it until the chain fixture had a net inside a block:
it counts such a net's capacitance to the substrate twice where the children
meet, as both the child's and the parent's (4 to 13 % more: the chain's stages'
x, and the DAC comparator's XXC.M1.d), where a port's is corrected through its
`merge` lines, and it misses some of the parent's (the DAC comparator's vdd to
vss, 17 % less on sky130A and 48 % less on gf180mcuD).

**Extraction prunes weak parallel fill-in paths at 0.1 %
(`extresist prune 1e-3`), collapses SKY130 well taps at 0 mΩ/sq, and keeps small
resistors.** Magic 8.3.703 defaults `extresist prune` to 1 %, removing an
extracted resistor `R` when a live one- or two-edge parallel bypass has
resistance below `prune * R`. Because Magic checks that criterion before each
deletion, removals can accumulate and do not by themselves bound cumulative DC
error, mirror differences, or transient response. Ledare originally set
`extresist prune` to 0 to keep the Magic 8.3.703 upgrade separate from a new
accuracy policy (`third_party/magic/upgrade-8.3.703.md`), leaving only
upstream's exact star-mesh reduction (`ResEliminateNodes`, `newcount <= d`,
`d <= 8`). On `sky130A`, however, `SR.diff.1`'s `1 mΩ/sq` sheet resistance gives
170 nm well tap bars at 340 nm contact pitch `2 mΩ` per segment — above
`extresist minres 1` — which keeps tap grids uncollapsed, deadlocks
`ResEliminateNodes` when `extresist prune` is `0`, and lets exact star-mesh
arithmetic synthesize `R_1 * R_2 / 0.002` parallel fill-in outliers up to
`550 GΩ–2.32 TΩ` (`14–15` resistance decades), bloating extracted netlists
(`fd_ota` to `18,301` resistors and `5,087` internal `.n` nodes) and forcing KLU
pivot-growth escalation. Ledare therefore sets `extresist prune 1e-3` (0.1 %
local bypass threshold) in `ledare/toolbox/extraction/extract.rs` and sets
`sky130A`'s well-tap sheet resistance (`nsd`, `*psd`, `mvnsd`, `*mvpsd`) to
`0 mΩ/sq` in `third_party/pdk/sky130_magic_extraction.patch` (collapsing tap
bars inside Magic's `ResDoneWithNode` before star-mesh runs) while keeping
transistor diffusion (`*ndiff`, `*pdiff`, `*mvndiff`, `*mvpdiff`) at `1 mΩ/sq`
and `extresist minres 1` (`1 mΩ`). Keeping transistor diffusion at `1 mΩ/sq`
avoids perturbing Magic's arbitrary bare-node tie-break on unported symmetric
nets (where Magic lumps all inter-net coupling capacitance onto one root node —
zeroing `*ndiff` flipped `strongarm`'s `tail` root across its `4.38 Ω` bus and
shifted systematic offset by `+0.54 mV`, whereas zeroing taps alone keeps `tail`
and all `strongarm` offsets bit-identical while retaining 100 % of `fd_ota`'s
and the other 15 `sky130A` blocks' shrinkage). Qualified across all `173` block
`symmetry` and `postlayout` tests on both PDKs (`fd_ota` had no layout on `main`
then; its layouts landed with steps 4a and 4b of proposals/done/frame_fill.md),
`extresist prune 1e-3` plus taps at `0` shrinks active `sky130A` blocks by
`37–77 %` in resistors (`fd_ota` `18,301 -> 6,228` R, `5,933 -> 2,027` nodes,
max `551 GΩ -> 788 kΩ`, `0` `≥ 1 MΩ`), moves exact matched terminal-pair DC
effective resistances by at most `0.231 %` (`vdd`) / `0.248 Ω` (`vss`) on
`fd_ota`, `0.652 %` / `0.239 Ω` (`vdd`) on `buck_stage`, and `≤ 0.299 %` /
`≤ 0.164 Ω` on the other 15 `sky130A` blocks (`16/18` `gf180mcuD` blocks
bit-identical, `≤ 2.7e-7 Ω` on the other two), leaves `28/29` `gf180mcuD` spec
reports bit-identical, produces `0` pass/fail flips, `0 -> 0` symmetry
mismatches, `0 fF` mirror capacitance shift, IR-drop shifts `≤ 63.0 nV`
(`0.029 %` of limit), post-layout shifts `≤ 0.059 %` of limit on every block
except `buck_stage` (up to `3.0 %` of limit on `inductor_drift` / `0.25 %` on
`undershoot` from removing artificial tap resistance), sub-microvolt transient
waveform differences with the shipped taps-only extracts (`≤ 0.89 µV` max /
`≤ 0.37 µV` on `v(diff)` across 4 `fd_ota` corners on both SPARSE and KLU
`pivrel=0.5`; `≤ 0.39 µV` across 4 `miller_ota` slewing corners on KLU), and
cuts summed elapsed action time by `5,107 s` (`85.1 min`, `38.9 %`, `1.64×`) on
`sky130A` (`5,082 s`, `30.7 %`, `1.44×` combined across both PDKs). When Magic
merges resistors under `minres` (default 1 ohm), it can merge a port's node into
a neighbour, which keeps the neighbour's name and leaves the port connected to
nothing. `minres 1` milliohm keeps that approximation small, and extraction
fails if a pin of the netlist is unused. A test checks that a long wire adds its
sheet resistance times its squares, within 5 %, between a pin and a transistor.
*Rejected:* keeping `extresist prune 0` and `1 mΩ/sq` taps (leaves 14–15-decade
`GΩ–TΩ` fill-in blowups on `sky130A`); accepting Magic's 1 % pruning default
(`1e-2` moves DC resistance up to `3.7 %` and inflates `fd_ota` `xa`/`xb`
symmetry mismatch `5×`); `extresist prune 1e-4` (leaves `13` `≥ 1 MΩ` outliers
up to `42.4 MΩ` on `fd_ota`, expanding KLU fill-in `236k -> 300k` and nearly
doubling `pivrel=0.5` transient runtime `42.9 s -> 78.3 s` in the prototype
`tap0` comparison for `< 0.5 µV` difference); zeroing transistor diffusion
(`*ndiff`/`*pdiff`) alongside taps (flips `strongarm`'s bare `tail` tie-break
with no size gain elsewhere); adding a custom Ledare-side sparse star-mesh pass
(unnecessary once Magic's own knobs plus KLU's tuned escalation ladder suffice);
omitting `vss`/`vdd` resistance (conflicts with `symmetry` and `drops`, where
supply rails carry tens of ohms and tens of millivolts of real IR drop); raising
`minres` to `1 Ω` (drops ports and weakens DC fidelity); unguarded absolute
high-R dropping (corrupts high-impedance well/substrate paths); degree-2 series
merging alone (zero effect on high-degree meshes); assuming exact DC reduction
also preserves a distributed RC network's transients without transient
qualification.

**Extraction omits lateral resistance through the global p-substrate, attaching
each body to its nearest reachable tap.** Magic's resistance extraction fills
the cell's bounding box (`cd_bbox`) with the technology's global substrate
default type (`pwell` on the well plane) and extracts it as 1D corner-stitched
tiles at the p-well's sheet resistance, with no 2D/3D bulk below it (neither
PDK's files give bulk resistivity or doping profile). Because that fill ends at
the cell's bounding box and joins taps at discrete points, NMOS body resistances
shift whenever unrelated metal expands `cd_bbox` or when a child cell is placed
inside a larger parent — breaking child-vs-parent consistency (for example,
`strongarm`'s max NMOS bulk resistance dropped 7.6× on `gf180mcuD` and 3.0× on
`sky130A` inside `dac_comparator`, and a downstream charge pump's lead-stack
bodies dropped 2.2× with 10 % artificial mirror asymmetry inside its comparator
parent, or shifted 596 Ω under a floating M5 square 40 µm away) — while guard
rings fail to isolate what lies inside them. Ledare therefore patches Magic
(`third_party/magic/extresist_idealsub.patch`) with `extresist idealsub on` and
enables it in `ledare/toolbox/extraction/extract.rs`. For nets carrying the
global substrate default type whose substrate tiles do not overlap isolated-well
shield types (`dnwell`/`isosub`) in the per-net copy or the source layout, Magic
records which devices sit over the global substrate, erases the global substrate
plane before resistance meshing, verifies via pre-commit reachability BFS (from
the start tile and all ports/drivepoints/sinkpoints) that at least one substrate
tap is reachable and that no non-substrate device terminal or non-device
conductor/tap tile is stranded (falling back cleanly to standard extraction
otherwise, strictly from layout geometry and independently of requested
`extresist point` shapes), and attaches each global-substrate device terminal
(MOSFET bulk, poly resistor body over `pwell`, and substrate-plane `ndiode`
terminal) once to its nearest reachable tap using exact 64-bit box-to-box
distance and deterministic coordinate tie-breaking: contacted tap bars attach on
`psd`/`mvpsd` at `cp_center` (preserving `psc`/`mcon` contact resistance without
fake lateral diffusion or `li` resistance to merged-contact midpoints), and
uncontacted tap components (such as directly pinned tap islands or pure butted
taps) attach at the nearest clipped point independently of contacted taps
elsewhere in the net. Local n-wells, isolated p-wells, drawn metal/contact
networks, and `.ext` capacitance extraction are unchanged; disconnected exported
ground islands extract cleanly in both simplified and `extresist reference on`
modes without shorting separate ground rails through the substrate. Verified by
`//ledare/layout:magic_idealsub_test_*` (15 dual-PDK regressions including
isolated p-well in `dnwell`, multi-tile shared source/bulk, rejected-candidate
fallback, mixed contacted and uncontacted taps, positive-`mindelay` multi-island
simplification, and `extresist point` byte-identity across islands), all 63
block `_symmetry`, 63 `_signoff`, 14 `_layout_test` (including
`resistor_preamp_layout_test` `extresist point`/`reference` checks), and all 61
block `_postlayout` suites across `gf180mcuD` and `sky130A`, plus a 15-block
electrical comparison across both PDKs (zero extraction warnings, zero `nwell`
resistance delta, zero net-pair capacitance delta, and 0.000 Ω shift under
floating M5 bounding-box expansion). *Rejected:* leaving Magic's 1D bounding-box
p-well network enabled and adding Ledare-side body-resistance sign-off warnings
or substrate-margin DSL knobs (adds framework concepts to work around a
non-physical extractor artifact); extending ideal-well attachment to `nwell`
(n-wells have a physically drawn lateral boundary and sheet resistance);
attaching bodies directly to `m1`/`locali` above taps (bypasses `psc` contact
resistance, e.g. 600 Ω/cut on `sky130A`, or injects fake lateral `locali`
resistance).

**Extraction joins the two nodes of a resistor that Magic leaves under 1 mΩ.**
Ledare's netlists hold no resistor under 1 mΩ (netlists_and_simulation.md,
"Ledare writes the SPICE that ngspice reads of an extracted block from the
block's typed cards, ..."): rounding can make the matrix of a wire that `gmin`
holds one that KLU can't factor, where `gmin` is under a rounding step of the
wire's conductance, which proposals/done/klu_floating_net_refinement.md ("A
rounded matrix that KLU cannot factor") finds it above for wires of 1 mΩ or
more. Magic's `minres` (`ResScrunchNet`) folds a resistor under it by adding its
value to its smallest neighbour's, where it can: its source calls it pruning
"when possible". It leaves a net's last resistor, which has no neighbour, a
resistor between two ports, whose names one node can't keep, and the parallel
resistors that its exact node elimination combines after folding, which it runs
last on purpose. A series node of one contact between two transistors is one
resistor between their terminals, of about 0.5 mΩ·µm over the fingers' width on
both PDKs: a downstream NOR's at 1.2 µm and a latch's at 2.0 µm failed
extraction on the grammar's least. The extraction
(ledare/toolbox/extraction/small_resistors.rs) joins the two nodes of each
resistor under 1 mΩ into one, after the readers that match Magic's own names in
its other files (the transistors' points, the plates') and before the floating
fill and the nets' names. The node that keeps its name is a pin, else the one
that the netlist names first; a resistor whose two nodes are then one is left
out, as is a capacitor's, and capacitors that then stand between the same two
nodes are one card of their sum, as Magic writes one a pair. Joining the nodes
of a resistor R changes the resistance between any two nodes left by at most R
(Thomson's principle: a unit current carries at most 1 A through R), wherever it
stands, hubs too, where Magic's folding is poor. Resistors that join two pins
are refused, as joining them would lose one. A netlist without such a resistor
is unchanged, byte for byte. `//ledare/layout/stick/cases:untaken_check_test_*`
extracts the untaken contacts' series pair at fingers 2 µm wide (0.26 mΩ on
gf180mcuD, 0.195 mΩ on sky130A, Magic's figures; 0.76 and 0.70 mΩ with its
reader's half milliohm, below), its inner node one node. *Rejected:* lowering
the grammar's least (Magic writes any value above 0, and by the refinement's
figure `gmin` falls under the rounding step of a wire's conductance near 0.2
mΩ); patching Magic to fold a net's last resistor (its method has none to fold
it into, the other two cases stay, and upstream is unlikely to take a fold that
its design leaves out); reading `minres` as a guarantee, which the grammar did
until a downstream block failed on it.

**Extracted resistors are written at Magic's figures, without its reader's half
milliohm.** `extresist` writes a network's resistors in its `.res.ext` file, in
ohms, and `ext2spice` reads them through `EFread.c`, which built each of
`0.5 + 1000 × ohms` milliohms: the 0.5 rounded the value while it was an
integer, and since it became a float (2019) it only adds 0.5 mΩ to each
resistor, which shows where the six significant digits that `ext2spice` writes
reach a milliohm: 26.2306 Ω written as 26.2311, a series node's 0.433 mΩ as
0.933, while 7873.31 Ω is written alike either way. It moves a contact or a long
wire by a few parts per million, but a wide strap's or a mesh's milliohm
segments by tens of percent. Ledare's Magic is patched
(`third_party/magic/efread_resistance_offset.patch`): the resistor is the value
read, scaled. Resistors that the bias held over 1 mΩ may now fall under it, and
the extraction joins their nodes (above): the untaken contacts' series pair's
inner node on sky130A at its narrowest fingers, the 0.42 µm that hold a contact,
1.43 mΩ with the bias, is 0.93 mΩ. A test feeds `ext2spice` a `.ext` file of its
own and reads each resistor at its record's value. *Rejected:* subtracting 0.5
mΩ in Ledare after `ext2spice` (it would undo Magic's bug from outside where a
patch removes it, and depend on the reader's rounding staying as it is).

**Each net keeps the capacitance Magic extracts for it, spread over its resistor
network.** Older `extresist` spread coupling as substrate capacitance, omitted
substrate capacitance and lost killed nodes' coupling; on labelled nodes it
counted coupling twice. Magic 8.3.703 implements the conservation fix upstream:
network nodes share the substrate capacitance, a retained node's original
substrate capacitance is compensated by a negative `rnode`, and a killed node's
coupling moves to its network's largest node. The compensation is combined with
the original node before ext2spice writes physical capacitors. The remaining
local `third_party/magic/extresist_capacitance.patch` removes a second division
by `cscale` when writing `rnode`: values are already in `.ext` units, whose
header supplies the scale. A test changes `cscale` from 1, which both pinned
PDKs use, to 7 and compares physical capacitances. Another checks every net pair
with and without networks, retained pins, a killed internal net and split straps
among them, in the same extraction: resistance extraction fills the substrate
with p-well, which on SKY130 gives li over each diffusion contact 1.3 aF to
substrate that extraction without resistance leaves out. The original fix
shortened the inverter's post-layout delay by 7 % on both PDKs and the
StrongARM's decision time on GF180MCU by 22 %; the former Python correction
spread coupling over network nodes, moving that decision time by another 0.2 %
and doubling simulation time. The points of placed blocks' pins add no node and
move no capacitance: where the coupling goes is chosen of the network as Magic
and the extraction reduce it, with the points or without ("A placed block's pin
is read at points of its net's network, ...").

On a port-less multi-node resistive net (such as a differential pair's `tail`),
Magic's `extresist` still lumps all inter-net coupling and floating-fill
coupling onto one arbitrary `capsnode` (the subnode of largest float32
`rn_area`, breaking ties in tile order), which can bias a symmetric net onto one
branch and flip sign under unrelated extraction tweaks
(proposals/done/frame_fill.md, step 21).
`ledare/toolbox/extraction/coupling_center.rs` runs after
`small_resistors::fold` (so every remaining resistor is `>= 1 mΩ`) and before
`floating::eliminate` (so floating-fill couplings are centred before Schur
elimination turns them into substrate and inter-net terms): for any port-less
multi-node resistive component whose non-substrate coupling capacitors all
attach to a single subnode, it relocates those capacitors to the component's
electrical 1-median minimizing `Σ_j w_j R_eff(i, j)` weighted by device-terminal
multiplicity (falling back to pre-fill substrate capacitance, then uniform node
weights), splitting near-ties within 1 % of the minimum cost equally while
conserving capacitance per net pair to the printed precision (nine significant
digits). The single-attachment guard leaves the pass a clean no-op if Magic ever
distributes coupling across multiple subnodes. To keep extraction bounded in
time, memory, and split-card count while treating mirrored nets alike, dense
Cholesky centering is capped at `MAX_CENTER_NODES = 1024` (~8 MiB; corpus max
across all 59 blocks is 375 subnodes on `ota_low_offset_sky130A`'s `x`; larger
nets stay as Magic lumped them, counted in `Centered::skipped_large` and noted
on stderr) and near-tied medians are capped at `MAX_TIE_SET = 16` (corpus max is
9 on `folded_cascode_gf180mcuD`'s `tail`, max split product 18; nets above 16
primary ties narrow by the symmetric secondary unweighted `Σ R_eff` over all
subnodes — within 1 %, then `1e-9` — and fall back symmetrically to Magic's
lumping in `Centered::skipped_ties` if more than 16 subnodes remain
indistinguishable, bounding any pair to at most 256 split cards). Unlike the
2026 spreading correction — which spread coupling across every subnode
(`2×–7.6×` more coupling cards, doubling simulation time and causing KLU fill-in
blowup on `fd_ota`) — placing coupling at one electrical centre (with occasional
1 % near-tie splits) adds only a small number of capacitors (`+11 %` across
symmetric blocks), adds no extraction overhead (`32.0 -> 31.9 s` across 59
blocks), and speeds up full-corpus post-layout simulations by 6.7 %
(`11,448.5 -> 10,677.0 s` across 4,621 actions) while keeping `strongarm` on
`sky130A` in the same 5 µV threshold bracket across shipped taps-only
(`diff = 1, tap = 0`), step 16's all-active-layer prototype
(`diff = 0, tap = 0`, which flipped Magic's `tail` `capsnode` and, before step
21, moved the worst-corner upper threshold by 544 µV and the `fs -40 °C`
threshold by 635 µV), and pre-step-16 all-at-1 (`diff = 1, tap = 1`).
Device-terminal multiplicity beat pre-fill `C_sub` weighting on raw
pre-`floating::eliminate` netlists across all 20 symmetric layouts: strictly
better or equal self-mirror symmetry on every net (`0.0010` vs `0.0106 Ω` on
`preamp_gf180mcuD` `tail`, `0.0042` vs `0.0254 Ω` on `resistor_preamp_sky130A`
`tail`, where asymmetric internal-tile substrate capacitance pulled `C_sub`
off-axis) and `0/11` vs `2/11` tie-set cardinality mismatches on mirrored net
pairs (`strongarm` `M1.d`/`M10.d`). Ported nets stay lumped at their pins for
now; bounded spatial hubs (`k ≤ 2–4` per ported net) are left for later once
shown not to regress KLU fill-in. *Rejected:* correcting Magic's undocumented
`.ext` and `.res.ext` formats in Python; grounding coupling; labelling every net
(which did not prevent double counting); treating a negative compensation record
as a negative physical capacitor; spreading coupling across every subnode of
every net (KLU fill-in blowup); deterministic tie-breaking on `max rn_area`
(permanently biases off-axis mirror twins and fails under 1-ULP area
differences); pre-fill `C_sub` weighting for the 1-median (worse symmetry on
`preamp` and `resistor_preamp` `tail`, and asymmetric tie-set cardinalities on
`strongarm` `M1.d`/`M10.d`); giving the 9-digit rounding remainder of an `n`-way
split to the last card (would break exact symmetry across equal branches).

**Each pin rectangle attaches to its net's resistor network at one point: its
centre, within the tile holding or nearest that centre.** Upstream Magic's
`ResMakeDriverSinkPorts` and `ResMakeLabelPorts` searched every tile overlapping
a port rectangle and attached a port node in each at the pin's lower left corner
(`r_ll`), while `ResProcessNode` (`ResRex.c`) seeded `DRIVEONLY` extraction at
`rc_rect.r_ll`. That had three defects: (1) a node at `r_ll` fell outside every
other tile covering the pin and took a negative share of that tile's area and
substrate capacitance (`ResCalcNorthSouth`, `ResCalcEastWest`), causing
`ext2spice` to drop the port's capacitor where the pin's nodes summed below
threshold (the voltage divider's `vin` on gf180mcuD had 2.02 fF to `vss` with
its network against 0.92 fF without; the earlier `extresist_port_in_tile.patch`
clipped each tile's node inside its tile to fix that); (2) a single-tile pin
such as a wide supply rail or full-height column fed at its lower-left corner,
breaking mirror-x and mirror-y symmetry on axis-crossing pins (a symmetric
downstream `charge_pump` with full-height pinned `vss` columns measured +75 to
+211 µV of one-sided skew across all 30 corners purely from off-axis port
attachment) and on mirror-image edge-pin pairs; and (3) a multi-tile pin such as
a strap split by via pads or branches received a port node in every tile, which
`ResMergeSameNameNodes` then shorted at 0 Ω so standalone resistance depended on
incidental tile fracturing (e.g., 23 shorted nodes on `cdac`'s `vss` and 9 on
`folded_cascode`'s `inn`/`inp`). Ledare's Magic is patched
(`third_party/magic/extresist_port_center.patch`): `ResRectCenter`,
`ResPortPlaneAndMask`, and `ResFindPortTile` pick the single tile overlapping
each port rectangle that holds or lies nearest its integer centre (truncating
toward zero on Magic's internal grid, exact for even-width pins and reflections
about 0 and within one unit on odd-grid rectangles about a translated axis;
clipping against tile rectangular bounds as Magic's simplified split-tile model
does, exact for Ledare's Manhattan pins), and attach one port node there in
`ResMakeDriverSinkPorts` and `ResMakeLabelPorts`; `ResProcessNode` (`rg_devloc`,
`rg_devrect`) and `FindStartTile` resolve `DRIVEONLY` port start tiles through
the same helper so `ResStartTile` and port breakpoints merge into one node
rather than leaving an uneliminable unnamed `RES_NODE_ORIGIN` at `r_ll`; and
`extresist_idealsub.patch`'s `ResIdealSubCheck` seeds port reachability from the
same tile. Multiple separate pin rectangles of the same port each get their own
centred attachment and remain merged by `ResMergeSameNameNodes`. The centre is a
symmetric modelling convention for standalone extraction, consistent with
electromigration's point-feed model ("Electromigration checks each pin at a
point, ..."); in a parent layout the child's pins are replaced by the parent's
drawn connections, so the parent's own flat extraction captures where it
actually lands along a strap. `//ledare/layout:check_test_*` checks centred raw
placement, absence of leftover `r_ll` origin nodes, nonnegative compensated
substrate capacitance, capacitance conservation, mirror-x and mirror-y strap
symmetry, mirror-image edge-pin symmetry, invariance to tile splitting (verified
non-vacuously under `extresist reference on`), and multiple pin rectangles per
port. *Rejected:* keeping per-tile clipping (`extresist_port_in_tile.patch`, or
per-tile centring: leaves `r_ll` asymmetry on single-tile straps and still
shorts multi-tile pins whenever an incidental via pad or branch fractures them);
attaching ports at both ends or shorting along the whole pin (hides real strap
IR drop and diverges from electromigration's point-feed decision); shrinking
pins to small squares in `extraction/flat.rs` (couples `flat.rs` to PDK Magic
grids, breaks `flat.rs` `gdstk` parity, and mishandles zero-area or contact-cut
pins); changing `ext2spice cthresh` below 0 (writes negative capacitors and 0 F
substrate capacitors); correcting the netlist afterwards (doesn't fix internal
mesh topology or resistance distribution).

**A placed block's pin is read at points of its net's network, each a weighted
mean of the netlist's nodes, which the extraction records and the netlist
doesn't change for.** No extraction kept a node at a placed block's pin: Magic
makes a node of a net's network where a device's terminal, a contact, a port or
a junction needs one, a block's pin is no port of the flat copy, and a port
would be a pin of the extracted subcircuit, merged with the parent's ports of
its name (proposals/done/names_and_terminals.md, "An instance's port"). So each
shape of each placed block's pin, at every level, where it stands in the top
cell's frame, mirrored placements too (toolbox/extraction/flat.rs's
`placed_pins`), is given to Magic as a point (`extresist point`,
third_party/magic/extresist_points.patch), its conductor the type that Magic
reads a label on the shape's GDS layer as. In each tile of that conductor that
the shape covers, at the point of the tile nearest the shape's lower left corner
(kept per-tile as Magic's original `ResAddPortFunc` did, separate from
`extresist_port_center.patch`'s single centred port attachment), Magic makes a
point that is no breakpoint, so that each tile is cut as without it: at a
breakpoint, or before a tile's first or after its last, which that breakpoint's
node takes the area of, it reads that node; between two, it reads their nodes at
one minus its share of the way and its share, as the voltage along the resistor
between them is. From the first tile cut, each change of the network carries the
weights by what it does to nodes, whichever of Magic's functions makes it: a
node taken out (a dead end, a node whose resistors go to one neighbour, two
resistors made one in series, `ResSimplifyNet`'s fold of small ones in series
among them, a star-mesh transform) passes its weight to its distinct neighbours
in proportion to their conductances to it, all of it to one where it has one; a
node merged into another (`ResMergeNodes`: a resistor of no resistance,
`ResScrunchNet`'s fold, ports of one name) passes it to the one kept; and
resistors made one in parallel, a delta-to-wye transform and pruning move none,
as the nodes that remain keep their voltages. Magic writes each point's nodes
and weights to the cell's `.res.points` file, made only where points are given,
so its `.ext` and `.res.ext` files and its netlist are as without them. The
extraction finds the nodes in Magic's netlist, carries the weights through its
own joins of resistors under 1 mΩ ("Extraction joins the two nodes of a resistor
that Magic leaves under 1 mΩ"), a node joined passing its weight to the one
kept, and through the nets' names, and records each point in its typed result
(`Extraction.pins`, by the pin's instance path and name), held to weights at
least 0 and summing to 1 within 1e-9 on nodes of the netlist and, where its nets
are named as the schematic's, of the pin's net (toolbox/extraction/pins.rs). A
shape that no tile of a net's network holds is its net's node where the net is
one node, and else unbound, on no conductor of its net, with why; a point that
Magic leaves unbound otherwise is refused. The reading is a reconstruction from
the reduced network: what a node put back there with no current of its own, from
a device or a capacitance, would read. At DC it is the point's voltage in the
network as cut wherever the changes are exact and move no device's terminal;
pruning, delta-to-wye, which adds half a milliohm to each arm, and merges, among
them `ResSimplifyNet`'s small series fold, which can carry a device's terminal,
are approximate to their own extent. Every extraction's typed result but this
record, its netlist among it, is the same, byte for byte, with the points and
without them, so no simulation reruns for them, and a layout that places no
block gives Magic no point: on 2026-12-12 the 476 typed results that the
repository's extraction targets write were the same as main's, 348 byte for byte
and 128 parents' but for this record, whose 1,236 points read at most seven
nodes each, none unbound. framework_tests/private's extraction_message_test
holds each block's points to their cards and prints the most nodes that one
reads, and dac_comparator_pins_test holds the mirrored array's points to the
drawn one's (matching heights and weights) and each to its net (with centred
parent ports, passed-through column pins read weighted combinations of their
net's network). The resistor preamplifier's layout test holds its two parents'
bindings, the supply parent's `vdd`, a pin of two shapes whose lowest tile is a
stub that Magic cuts no resistor of, and its passed-through `ibias`, whose
centred lower tile reads the port alone while its upper tile reads a weighted
combination of the port and its network, and the diagram parent's `ibias`, on a
junction that the reduction takes out; and, by
ledare/layout/pin_points_check.py, Magic's files the same without the points,
and each point's reading of the reduced network against its own node's voltage
in Magic's network of reference (`extresist reference on`: the tiles as cut,
with none of `ResDoneWithNode`'s and `ResDoSimplify`'s reductions, each point a
node of its own; the cut itself still makes the breakpoints of one coordinate in
a tile one node, and a modelled resistor's head one node). Both networks are
solved alike at DC: a port's nodes one node, a resistor of no resistance a join,
the same currents at each device's terminal and port, and the datum a port's
node or, of a net of no port, a device's terminal. A reading is held within a
regression threshold, not a bound derived from the reduction: a thousandth of
the net's spread of voltages, the pruning's setting, plus, as an additive bias,
half a milliohm on each of three arms of each delta-to-wye transform that Magic
counts for the net, each carrying at most all the current drawn. Pruning's
criterion is a resistor's own and bounds nothing applied again and again, and
the threshold has no term for the joins under 1 mΩ or a terminal that a small
series fold moves; the worst found was 7.5e-5 of the spread, the DAC
comparator's on sky130A, by hand, and putting each of the diagram parent's
points' weight on its first node failed 8 of its 50 readings (the first review
of the step's pull request). The points' file ends in a record of the shapes
given and the point records written, which Magic writes last; Magic reports a
points' file that it can't open and leaves that path as it is, and reports and
removes one whose writing or closing fails, and its other files are as they are.
The extraction takes a points' file of an earlier run out of its working
directory before Magic runs, and refuses a layout of placed blocks whose points'
file is missing or doesn't end in that record of the shapes that it gave and the
points that the file holds, so that a short write, a stale file or a cut-off one
can't drop or supply a point. *Rejected:* a node added on a resistor at the
point's share and left unbound where Magic's reduction loses its place (the
proposal's first form: on the shipped DAC comparator the comparator's `inn`,
`inp`, `vdd` and `vss` were unbound on both PDKs, by star-mesh transforms and a
parallel merge, and on the resistor preamplifier's supply parent all six of
`vdd`'s points, 2026-12-12); a point made a port or a breakpoint (it would
change the cuts and the reduction, and a port merges with the parent's of its
name); snapping a lost place to the nearer surviving node (inexact by up to the
resistor that it lay on).

**Extracted capacitances are written to six significant digits at least.**
ext2spice writes a value in a unit with an SI prefix, with 5 decimals, so Magic
8.3.685 kept 3 significant digits of a capacitance of 1 to 10 aF, written in
femto, and wrote one under 1 aF as 0. A resistor network shares out its net's
capacitance to the substrate over many nodes alike, so the rounding added up
rather than cancelling: the Miller OTA's `ibias` on sky130A had 0.096 fF to
`vss` with its network against 0.152 fF without. Ledare's Magic is patched
(`third_party/magic/ext2spice_small_values.patch`): a value keeps 5 decimals but
takes more where it needs them for 6 significant digits, a value from 1e-21 up
to 1e-18 is written in femto too, and a value under 1e-21 is written as 0. With
both patches, a net's capacitances with its network are those without, to the
fifth digit. Every netlist changes, as each has capacitances under 1 fF. A test
has ext2spice write a `.ext` file of Ledare's own with capacitances under 1 aF
and of 5.05516 aF. *Rejected:* `%.6g` (a value under 1e-4 of its unit would be
written with an exponent, `4.5e-05f`, for each reader of the netlists to parse);
writing only the values under 1 aF with their digits (the rounding of 1 to 10 aF
would stay: 1.78 aF more to `vss` on the Miller OTA's `vdd` on sky130A); leaving
it (the loss grows with a network's nodes, not with its capacitance).

**Extraction gives the same netlist in every run.** Magic 8.3.685 wrote
different files from the same layout from one run to the next (upstream issue
#538). Some of its hash tables are keyed by where things are in memory, which
address space layout randomization changes from run to run. Their order decided
the order of coupling capacitances in the `.ext` files and netlists, and which
triangles of resistors `extresist` turned into Ys, which changed the networks:
the StrongARM's netlist on SKY130 had one node more or fewer from one run to the
next. A build action that isn't deterministic gives different post-layout
results on another machine or after a cache eviction, with nothing changed.
Magic 8.3.703 supplies the fixes upstream: extraction sorts coupling records by
node geometry, ext2spice by stable node sequence, triangle searches follow
adjacency lists, and device sorting uses names rather than pointers. The local
`deterministic_extraction.patch` is removed. The flattened GDS copy has a fixed
time, and Magic runs with `TZ=UTC`. Tests compare raw results from fresh
processes; electrical comparison across versions is separate, since changing the
ordering may also renumber nodes. The old patch's name-only coupling sort left
ties for hierarchical duplicate endpoint names (commit 1d42727dc); the upgrade's
qualification records explicit coverage of that case rather than presuming
upstream's different keys fix every tie. *Rejected:* disabling address
randomization (addresses still vary with the environment, and Docker can refuse
it); sorting output files afterwards (it cannot repair differing resistor
networks and depends on undocumented formats).

**Every net between devices gets a resistor network.** `extresist` starts a
net's network from its driver, a transistor's source or drain or a port, so a
net with neither, such as one between two resistors, got no network, while the
same kind of net on a port did: in the voltage divider, the ends of resistors on
ports had the resistance of their heads and wiring (57 ohms each on SKY130, 7 on
GF180MCU) and the ends between resistors had none, which moved the division
ratio by 0.7 % on SKY130 and 0.15 % on GF180MCU. Ledare's Magic is patched
(`third_party/magic/extresist_device_nets.patch`): a net with devices' sources
or drains (a resistor's ends are those) but no driver starts its network from
its own location. The ratio is then about 0.05 % off on both PDKs. (Extraction
counted the heads twice then, as the models have them; see "Extraction leaves
resistors' heads to their models".) Nets that have a driver are unchanged: the
extracted netlists of the inverter and the StrongARM are the same, byte for
byte. A test checks a net between resistors. *Rejected:* leaving out the
networks of ports' nets that only have passive devices (their wires would have
no resistance either); balancing the ports' resistance in the divider's layout
(it would depend on the PDK's contacts, and every block of resistors would meet
the same error).

**A net's driver is its strongest transistor.** `extresist` starts a net's
network from its driver, the transistor, or transistors in parallel, with the
largest W/L. Magic 8.3.685 adds their W/L up in an integer, and reads L from the
gate's perimeter, twice the length, so a transistor less than twice as wide as
long counted as 0 and drove nothing, and transistors whose W/L truncated to the
same integer counted the same, the first in sort order taken. An OTA's mirror
net `x`, between fingers 2 µm wide and long, had no network, and so no wiring
resistance, until the patch for nets between devices started it from the net's
own location. Ledare's Magic is patched
(`third_party/magic/extresist_driver_wl.patch`): the sum is a float. `x`'s
network now starts from a transistor; it has the same resistors between the same
terminals, and only its inner nodes are numbered differently. The other blocks'
extracted netlists are the same, byte for byte. A test checks a net between
narrow transistors, which fails with neither patch; that test does not
independently check driver selection while the fallback patch is present. Magic
still counts a transistor whose gate is on the net as well, such as a mirror's
diode, twice, and a transistor with its source and drain on one net at its full
W/L rather than half; neither is a truncation, and both only move where a
network starts. *Rejected:* leaving it to the patch for nets between devices
(narrow transistors' nets would still start from wherever Magic puts the node's
location, and close drivers would still tie); reading the true L, from the
device's `l=` parameter or the perimeter over its number of terminals (the same
half scales every ordinary transistor, so the largest is the same).

**A transistor with its source and drain on one net keeps a node on each side,
the left or bottom one its source's.** `extresist` gives a device's terminal a
node of the net's network where the net's tiles reach it. Magic 8.3.685 took the
source's node for the first terminal reached, and again for one reached later
whose side's diffusion any device on the net had marked as its source region; a
neighbour that shares the diffusion marks it, and the side reached first need
not be the marked one. So a MOSFET with its source and drain on one net, a dummy
switch (schematics.md, "A dummy switch is a device of the schematic that
`DummySwitch` names ...") or a row's dummy at its end, had its sides on one node
or on two, depending on the order of the net's devices and of the search, and
one node joined its two diffusions, a path that the layout doesn't have; the
StrongARM's dummy switches were one node on one output and two on the other, and
its symmetry test failed on both PDKs (commit c52e2bd44's description has the
figures). Ledare's Magic is patched
(`third_party/magic/extresist_tied_terminals.patch`): a terminal of a MOSFET
whose source and drain are one type is the source's on the device's left or
bottom side and the drain's on its right or top side, as extraction writes such
a device's terminals, low side first (below), so that each side's node has its
own side's diffusion. A device with one terminal on the net is reached on one
side only and keeps its place, as before. A test extracts the dummy switch cases
(`dummy_switch_cases.py`), as drawn, as their mirror image, turned a quarter and
both: the stepped case's sides were one node on both PDKs. *Rejected:* listing
the differences under `symmetry` (the extracted network has a path that the
layout doesn't, and the listing would hide a real difference on the outputs);
arranging the row so that Magic extracts both sides alike (which side is merged
depends on the order of the net's devices, which no layout states); the side
reached first as the source (it was the patch's first rule: each side's
diffusion then went on the other side's node wherever the right or top side was
reached first, in 8 of the 16 extractions of the cases, as drawn, mirrored,
turned and both, on both PDKs); clearing the marks of other devices' source
regions (the side reached first would still take the source's node).

**A transistor with its source and drain on one net has each side's diffusion.**
A MOSFET's source and drain are one terminal type, so Magic finds its diffusion
terminals by node, and a transistor with both on one node has a single terminal,
beside the gate on two sides. Magic 8.3.685 took that terminal's area and
perimeter from the diffusion around its lowest tile, one side, and gave the
missing second terminal none: the device was written with one side's share of
its diffusion as its drain's and `as=0 ps=0`. Which side depended on the tiles,
so mirror images differed: the StrongARM's dummy switches gave one output 0.22
µm² more junction than the other on GF180MCU, and its extracted netlist an
offset of 7.1 mV that the layout doesn't have (commit c52e2bd44's description
has the figures). Ledare's Magic is patched
(`third_party/magic/extract_tied_terminal_areas.patch`): each terminal's edges
are recorded by the side of the gate that they are on, and a MOSFET's single
terminal beside the gate on two opposite sides is split into one for each side,
whose diffusion is found and shared with the devices beside it as any terminal's
is, the left or bottom side's written first and kept first. A terminal on more
sides, a bent or annular gate's, is left as it is, as its W and L are found from
its own edges, and so is one whose two sides one diffusion joins round the
gate's end, which each side's terminal would count whole. The test of the cases
finds, as drawn, mirrored, turned and both, the share of the diffusion that the
dummy shares with its switch on the node beside the switch, as much as the
switch's finger there has, and the diffusion between its gate and the row's end
on the other node; a dummy whose sides a U of diffusion joins, and a transistor
whose gate bends, each keep one terminal. Re-extracting the blocks changes only
their tied end dummies' lines (commit c52e2bd44's description). *Rejected:*
listing the StrongARM's offset as a shortfall after layout (it is the
extraction's, not the layout's); giving the single terminal both sides' area
(its drain and source are separate junctions, each beside its own nodes of the
resistor network); correcting the areas in Ledare after extraction (it would
need the shapes that Magic already reads, and every block's netlist would pass
through it).

**Extraction leaves resistors' heads to their models.** The models of Ledare's
resistors have the resistance of their heads, the poly at each end of the body
with its contacts: SKY130's `res_high_po_0p35` has both in `rend` (`rcon`, 590
ohms), GF180MCU's `ppolyf_u_1k` in `rt1` and `rt2`. Magic's `extresist` started
a resistor's end of its net at the edge of the body, so extraction counted the
heads twice: on SKY130, 50.7 ohms per end of an upright resistor, where Magic
counts a head's licon slot as three contacts (both ends, 2 % of a 5 µm resistor
and 9 % of the shortest), and 90.2 per end of a turned one, whose head poly
Magic gives another 39.5; on GF180MCU, 7.1 either way, 4.0 of contacts and 3.1
of the poly between them and the body (0.3 % at 5 µm). The error depended on a
resistor's length and orientation, so ratios of resistors of different lengths,
or turned differently, were off too. Ledare's Magic is patched
(`third_party/magic/extresist_resistor_heads.patch`): `extresist modelheads`
names the resistor devices whose models have their heads, and before a net's
network is made, the tiles of a terminal type beside the body of such a device,
as Magic extracted it, are marked as heads; contacts on them have no resistance
and each is one node, with the head's area, so the resistor's ends join the
network where the contacts meet the layer above. A head drawn as a rectangle is
one tile, contacts included once Magic has dissolved them. A resistor class says
whether its model has its heads (`heads_in_model` in the descriptor), and
`extract_parasitics` names the cells of those that do. The extracted netlists of
the blocks without resistors are the same, byte for byte. The voltage divider's
post-layout total resistance is 0.3 % (SKY130) and 0.15 % (GF180MCU) over the
schematic's, where it was 2 % and 0.4 %, and the RC low-pass's cutoff on SKY130
0.5 % higher. Tests check, with the resistor upright and turned, that each end
of a resistor pinned on its pads has under a share of a head's model resistance
between the pin and the resistor, 5 % on SKY130 and 3 % on GF180MCU (9.7 ohms on
SKY130, 2.9 of them li over the head outside its cut, which the extraction's
copy draws with `xpc` over the cut alone, and 0.16 on GF180MCU: the wiring above
the contacts), and over it when the class's model has no heads or another device
is named; each share is under the contacts alone, and under the head poly alone
on GF180MCU and on SKY130 turned, so each half of the patch is tested. Another
checks that a resistor's end has its head's capacitance. *Rejected:* every
resistor of the tech file (many have wiring as their terminals, such as SKY130's
`res_generic_m1` with metal1 or GF180MCU's `rm1`, and their models have no
heads: a metal resistor's net would lose its metal's resistance); the devices of
the body's tile type (SKY130 defines six `res_high_po` devices on `xhrpoly`, and
naming one would take the others' heads too); a nonzero `end_resistance` as the
descriptor's switch (it is an estimate, which a class whose model has no heads
may well have, and its terminal wiring would then lose its resistance); marking
the conductor connected to a head as well (unbounded, it took wires on the
head's plane with it, and every head Ledare draws is one tile); no resistance
for `xpc` in SKY130's tech file, the contact only its high-resistance poly
resistors' heads have (it shares a line with `pc` in each of three groups of
extraction variants, and GF180MCU's heads use `pc`, as gates do); a shorter `l`
in extracted netlists, or a smaller head resistance in the models for
post-layout simulation (`l` also sets the models' mismatch, capacitance and
variation, and SKY130's heads have their own mismatch and GF180MCU's their own
temperature coefficients); correcting the netlist afterwards in Python (as for
capacitance, it would rely on Magic's undocumented node names); keeping the
double count (resistors would be off by an amount that depends on their size and
on the PDK's contacts).

**Extracted netlists are in physical units.** For GF180MCU, Magic writes sizes
in its internal units with `.option scale=5n`, which ngspice applies to the
whole netlist and so rescales every other device in a testbench;
`ext2spice scale off` avoids that. A test simulates an extracted transistor next
to its schematic in one testbench and checks that they conduct the same current,
which fails with Magic's default.

**A diode that Magic extracts is taken at the area and perimeter that the
schematic's netlists write, by the PDK's factors and a patch of ext2spice's flat
perimeter without its scale, so that LVS compares them and post-layout
simulation simulates the junction.** signoff/lvs/lvs.rs's `in_netlist_units` and
extract.rs's `in_netlist_units` divide out what Magic multiplies a diode's area
and perimeter by beyond the netlists' units (`DiodeSpice`, SKY130's 1e12 and
1e6), in LVS's netlist and the extraction's. ext2spice's flat writer, which the
extraction with parasitics uses with `ext2spice scale off`, wrote a perimeter
that the tech file gives no factor, GF180MCU's diodes' `p=pj`, at 1e-12 of its
length in microns rather than 1e-6 (ext2spice.c, spcWriteParams, its case 'p':
"pj=4p" for 4 µm). LVS's netlist, also without the scale, is hierarchical, which
ext2hier.c's spcHierWriteParams writes, at 1e-6, so it was right;
third_party/magic/ext2spice_diode_perimeter.patch gives the flat writer 1e-6
too. The DRC package records the defect as an upstream finding,
gf180-magic-ext2spice-diode-perimeter, unreported while its upstream reports
wait, with the patch as its workaround. Names' check reads D devices beside X
and M. passives_check_test holds each class's diodes to the schematic's sizes,
flat and hierarchical, with the scale and without it, and two in blocks of their
own, flat, in the extraction's. *Rejected:* correcting the perimeter in Python,
by 1e6 where it is below half that of a square of the diode's area (a reader
that guesses from plausibility, where the tool can be fixed); the extraction
with the scale (it rescales every other device, above); the schematic at Magic's
units (ngspice would simulate them, "A PDK's junction diodes are device classes
...", pdks_and_tools.md).

**The extracted subcircuit is renamed `<module>_extracted`.** Magic names it
after the top cell, which is the schematic module's name, so a netlist with both
(e.g. a testbench comparing them, or a block using another block's schematic and
layout) would define it twice. The netlister also rejects two modules with the
same subcircuit name.

**An extracted netlist says where each transistor is.** Magic's extraction keeps
every finger as a device of its own, one per drawn channel, but its netlist says
nothing of where they are. Its `.res.ext` file does: a `device` line per
transistor, with a point of its channel (the lower left corner, in Magic's
units, which `cif scale out` gives in micrometres), its substrate, gate and
other terminals as the nodes that the netlist's devices are on, before the nets
are named, and its size. Every MOSFET of both PDKs is a `msubckt` to Magic,
whose line there has no `w=` or `l=`, as its line in the `.ext` file has, but
twice the channel's length after the gate's name and its width after the
source's and the drain's, whichever way the gate runs. So the extraction finds
each of the netlist's transistors among them, by its model, its nodes, its width
and its length (readers.rs's `points`): two unlike devices in parallel, on the
same four nodes, each get their own point, and those alike in all of these, the
fingers of one device or of two alike, whose cards say the same, are paired in
order. It writes its point in nm as a comment line after the GDS's hash:
`* ledare: device X4 at -9820 17420` (`extracted_marks.device_points`).
`places.extracted` finds each device's channel in the drawn cell, the finger
whose channel holds its point, and takes that finger's place, after checking
that the finger is of the schematic device on the device's nets. A device in no
channel, two devices in one, a device of other nets than its channel's device, a
device without a point and a channel without a device are errors that name them.
The post-layout spec check of every block with a layout finds them, whether or
not the spec simulates a gradient, as its block under test is made, which fails
if it can't, so every extraction that a post-layout check makes is checked: on
both PDKs for the blocks that have parameters for both, and on gf180mcuD only
for the folded cascode and the preamplifier. It takes under a second: the folded
cascode's whole post-layout spec check, which reads the cells that its layout
action drew and finds its 178 fingers on gf180mcuD, took 1.1 s, and most blocks'
less. A break after layout reads the places too: a place names a finger's card
and its schematic device, so the runner's planning and the compile program find
a device's fingers by them, and split its net at the cut
([netlists and simulation](netlists_and_simulation.md#the-simulator), "A break
moves a device's terminal onto a node of its own, ..."). *Rejected:* the places
in a file of their own beside the netlist (one more output of the extraction,
input of every post-layout test and sweep, which would have to be tied to the
netlist as the LVS report is); matching the devices to the drawn cell in the
extraction's action, which reads the layout action's cells and circuit already
(the places would be that file, and the spec check reads the cells anyway, for
the layout's size, and finds the places in under a second); a transistor's size
from its line in the `.ext` file, which states `w` and `l` (that file has a
device's nodes by its own names, before the resistance extraction splits them,
so its lines would have to be joined to these first), or from the drawn finger
that holds its point (the extraction's action doesn't recognise fingers, and the
point's own line gives the size); Magic's points as the places (a corner of the
channel, half a finger's width from its centre, whichever way the gate runs);
the order of the netlist's devices (it is neither the `.ext` file's nor the
`.res.ext` file's); LVS's netlists (netgen merges parallel fingers into one
device, and the netlist extracted for it has no places either).

**The extraction keeps a point of each passive, the corner that Magic gives its
device, and joins a resistor's device to its card by its size as ext2spice
prints it, of its class's terms, which the PDK's descriptor states.** Devices of
one cell, size and nets are cards that differ in nothing but their names, so a
post-layout reader gives a card its device by the strip or the plate of the
drawn cell that holds its point (proposals/done/names_and_terminals.md, "Whose
card a passive's is"): the block under test's annotation, by
model/placed_passives.rs's `Drawn::holding`, and the symmetry test's drops,
which tell passives in parallel apart by the same lookup ("The symmetry test's
drops of a group of resistors or capacitors read each member's own cards, ...").
Magic writes the lower left corner of every device that it extracts in its
`.ext` file, a resistor's body's and a capacitor's top plate's as a transistor's
channel's, with the size that it measured, in its own units and names, `l` and
`w`; its resistance extraction writes the line again in its `.res.ext` file,
with the nodes of the device's terminals and no size, for the devices that it
gave a terminal another node, not for all (Magic 8.3.703, `resis/ResPrint.c`,
`ResPrintExtDev`). A MIM capacitor's records are joined to its card already
(readers.rs's `plate_points`, "A cell records each MIM capacitor and resistor
that it turns a quarter; ..."). A resistor's are joined by a join of their own
(readers.rs's `resistor_points`), as its card states its size in other terms:

- the two files' records by cell and corner;
- the record's size as ext2spice prints it in the card's terms, as a diode's
  junction is printed (netlists_and_simulation.md, "Code that reads an extracted
  netlist reads its typed result, ...", its diodes' junctions): the port of
  Magic's code (third_party/magic/ext2spice.rs, `si_length`) reads the record's
  `l`, and its `w` where the card writes a width, through a float, and writes
  each as `spcWriteParams` writes it, `esSIvalue` of `1E-6·(l + offset)·esScale`
  at the `.ext` file's `scale`, of the offset that its `parameters` record
  declares. The declaration must be the class's terms, or the record is refused,
  naming both: the card's names (`SpiceGeometry`, GF180MCU's `r_length` and
  `r_width`), the length plus what the extraction tool adds to it to write the
  card's (`ResistorClass.extracted_length_added_nm`: SKY130's tech file writes
  `l=l+0.16` of `poly_high`, which its `.ext` file declares as `l=l+32` of its
  units, 160 nm; GF180MCU's `l=r_length` as measured, 0), and the width as
  measured. A class of a fixed width (SKY130's `poly_high`, of which neither
  file gives a width) is compared by its length alone;
- the record's terminals in the card's order: the `.res.ext` file gives the
  substrate, the body, the source and the drain, of which ext2spice writes the
  source, the drain and then the substrate, the body being the device's
  identifier alone (`ext2spice/ext2spice.c`, `DEV_RSUBCKT`);
- the netlist's cards of the class's cell by their nodes and the numbers that
  they print of the class's parameters, and the cards and records that share
  cell, nodes and printed size each sorted, by name and by corner, and paired in
  that order, as the transistors' and the plates' are.

A record that joins no card, of the `.res.ext` file without the `.ext` file's at
its corner, or of no card of its cell, nodes and printed size, or one more than
their cards, is refused, naming it, so that a join that fails isn't taken for a
device without a point; a card that no record is left for has no point. The size
is compared as printed, not in nm: ext2spice prints six significant digits, so
that a resistor past a millimetre prints rounded, GF180MCU's of 1000.495 µm
`r_length=1.00049m`, as pinned Magic writes it (extract_tests.rs). Records of
one cell and nodes whose sizes print alike are cards that differ in nothing but
their names, which are paired as the cards of resistors in parallel are. The
points are written in the typed result (`Extraction.passives`), sorted by the
card's name, which the netlist's text doesn't hold, so the netlist and the
simulations of it are as they were.

Two known limits. SKY130's card writes a length in micrometres, so that one from
999.9 µm takes ext2spice's `k`, `l=0.9999k` of 999.9 µm (999.895 µm still prints
`l=999.89502`) and `l=1.00016k` of 1000.165 µm, which the grammar of Magic's
netlist refuses (netlists_and_simulation.md, "Ledare writes the SPICE that
ngspice reads of an extracted block ...", its values): the extraction of such a
resistor fails at the netlist's parse, before the join, and the join prints it
as Magic does (ext2spice_test.rs). And a MIM capacitor's records are joined to
their cards by `plate_points`, as before the resistors' join, which refuses
none: a record that joins no card is dropped without a word, and where the
records of a card's cell, nodes and size outnumber their cards, the cards take
the first corners in their order and the rest are dropped, so that a card may
take a corner that isn't its own. No layout has met either: of the split DAC
bit's fixture (ledare/tests/tiled_array_test's `split_dac`), 27 MIM units of
three capacitors, two of them in parallel, and of the tiled array's 256 units,
every card has one point and no corner is given twice. A card that no record is
left for has no point, which leaves the symmetry test's drops of its pool's
members unchecked, as evidence that is missing, and which a post-layout reader
refuses a terminal of a pooled capacitor by, naming the card
(proposals/done/names_and_terminals.md, "The places give each card its device").

*Rejected:* comparing the size in whole nm, the card's number against the
record's measure and its class's addition (ext2spice rounds a length past a
millimetre, 1000.165 µm to 1000.16, so a resistor that long joined no card); the
`.ext` file's `parameters` records or the tech file as the source of a class's
terms (the descriptor states each class's card's names and fixed width, which
the drawing and the netlists read, and the card's length is the class's fact
beside them; ext2spice prints by the declaration, which is held to them);
joining a resistor's records to its cards by their nodes alone (two resistors in
parallel of two sizes would take each other's corners); refusing a card that no
record is left for (Magic writes no record of a device whose terminals kept
their nodes, which no layout gets wrong); the points in the netlist's marks, as
a transistor's are (the text, and every deck written of it, would change).

**An extracted block keeps the schematic's port order in both its module and its
SPICE subcircuit interface.** LVS matches the ports by name; Magic's order is
incidental. Reordering only the module would connect a positional SPICE instance
to the wrong nodes, so extraction rewrites the interface tokens together,
preserving continuation lines, parameter assignments and the circuit body.
*Rejected:* making every bench account for Magic's order, or requiring
schematics to declare ports alphabetically.

**Ledare's extraction is tested against a PDK's extraction rules: a fixture of
Ledare's own for each thing that a rule asks, held to the rule's figure from the
PDK's sources within a tolerance of Ledare's, or recorded as not held; the rules
index answers each rule by them.** The rules for parasitic extraction that a
PDK's rules index names, SKY130's rcx rules (proposals/done/pdk_rules.md, G27),
and the figures that a PDK publishes beside its rules, which no row answers
(`published`: GF180MCU's electrical specification), are each a list of measures
in `ledare/layout/extraction_rules/<pdk>.txtpb`: a small layout drawn from the
PDK's layout rules (a wire, a chain of cuts, a transistor, plates or a
resistor), which `extraction_rules_test` extracts as the blocks are
(`extract_parasitics`), and the rule's figure. Its source file, line, hash and
number position are checked against the pinned source. What the extraction
leaves to the models is held through them: GF180MCU's n+ diffusion by the
model's rsh times the squares that the extraction gives a transistor, against
the specification's sheet. Each measure says whether the extraction holds it,
and the test fails if that changes either way, so that a change to the
extraction, or to the pinned tools and PDK, is answered again in the index:
`has_check: "extraction"` where every measure of a rule holds, and where one
doesn't, `not_yet`, naming the step whose follow-up fixes what the extraction
lacks, as G27's extraction follow-up does for SKY130's; a reader that Ledare
lacks would be a proposal of its own, as decision 10 of
proposals/done/estimates.md decides. The tolerance is 2 %, the accuracy that
SkyWater's SR.X asks of its own extraction's resistances a square, read here for
every figure; where a rule predicts none of something, a measure holds under 2 %
of what the fixture would extract by the tech file's figure for it. A figure is
SkyWater's rcx page's, but where the page contradicts both the models and
Magic's tech file, as its LICON and MCON contacts do (the two agree exactly on
an mcon and differ on a licon), the models' is the figure, and the page's is
listed beside it and recorded as an upstream finding (`upstream_bugs.txtpb` in
drc). The extraction reads a patched copy of the tech file ("The parasitic
extraction reads a copy of a PDK's Magic tech file, ...", below); a figure that
the patch doesn't reach leaves its rule not held. Of SKY130's 24 rows, 21 hold
and 3 don't apply, each measure's figures in the fixtures' data and the test's
output. A measure that no rule asks is a characterization (`characterization`),
which no row answers: it records what its fixture extracts (`recorded`), which
the test holds within the tolerance, beside a reference of Ledare's, so that a
change to the extraction shows. A drain's contact column is one: SR.diff.1 asks
only that diffusion have no extracted resistance, which its diffusion's measure
holds, and says nothing of how the li over and between a column's contacts
carries the current; with centred port attachment
(`extresist_port_center.patch`) on the middle contact's li pin, Magic extracts
32.04 ohms against a ladder of its 49 contacts and the li between them, 32.03
ohms (holding within 2 %, where lower-left `r_ll` port attachment previously
gave 32.81 ohms, 2.4 % over), which the characterization pins. *Rejected:*
holding the extraction to the tech file's own figures (the test would show that
Magic reads its file, not that the extraction follows SkyWater's rules); a
tolerance per rule (no source gives one, where SR.X gives 2 %); answering a held
rule by the `postlayout` check (a block's check, which reads the extraction but
tests none of its rules) or by a key of `CHECKS` of its own (no block lists the
extraction); fixtures that copy a block (a test of Ledare has fixtures of
Ledare's own); answering SR.diff.1 by the contact column (a reference of
Ledare's for what the rule says nothing of, which would keep the rule waiting),
a tolerance widened for it (a figure chosen to pass) or a patch to Magic's
network to reproduce the ladder (an idealization too, no righter than the tile
network's 2-D approximation of the current).

**The parasitic extraction reads a copy of a PDK's Magic tech file, which no
other tool reads, patched toward what the PDK itself publishes: its rules for
extraction and its models' or its electrical specification's figures; DRC and
LVS read the pinned file.** `ciel_pdk` (third_party/pdk/ciel.bzl) copies each
variant's tech files, including their sibling sections, and magicrc to
`<variant>/libs.tech/magic_extraction/`, and applies the PDK's
`extraction_patches` to the copy, whose rc file the PDK's extraction tool's
configuration names (`<pdk>_extraction.txtpb`, an `ExtractionConfig` of
ledare/toolbox/extraction/config.proto, its `magicrc` relative to the PDK's
root, which the program is given as `--pdk-root`) and the extraction's program
loads, both of its Magic runs; the configuration names the pinned PDK's file by
its path, never a copy of it in the PDK's package. The program refuses a
configuration that names its rc file by an absolute path or through `..`: a file
outside the PDK's root is no file of the tool's `files`, so Bazel wouldn't track
it, a local build could reuse an extraction after it changed and a remote worker
could lack it. A test that loads a changed copy of the rc file, as check_test's
scaled technology does, gives the program the copy by its own path, `--magicrc`,
in place of a configuration, which no extraction's action passes
(`unfinished_extraction_test` holds it absent). The descriptor named it too
(`Verification.extraction_magicrc`) until step 4.3b of
proposals/done/pdk_packages.md removed it with the descriptor's other tools'
fields, in the one rerun of every reader of the descriptor that moving
`Simulation` out took (pdks_and_tools.md, "`Simulation` is a file of its own,
..."); the tests' harnesses that run Magic themselves, or the program without a
configuration, read the PDK's extraction configuration (magic_testing.py's
`extraction_config`, which extraction_check.py passes the program). A patch may
change a figure or a reading of the pinned file only where: an upstream finding
of the DRC package's names the PDK's own figure or rule that the pinned file
contradicts, and the patch as its `workaround`; a fixture of
`extraction_rules_test` shows the patched extraction holding it; and the patch
goes when upstream fixes the file. So SKY130's copy gives transistor diffusion 1
mohm a square and well taps 0 mohm a square, diffusion resistance being the
models' through each transistor's nrs and nrd (SR.diff.1, SR.diff.2), its
contacts the models' figures (CT.licon.1, CT.licon.3), li and the metals the
models' width biases (SR.X; "A wire's resistance a square is of its width as
made, ...", below), li no fringe to a gate within 0.055 um of it (mos.2), and a
precision resistor's head poly of a type of its own, without capacitance, with
`xpc` over its cut alone (res.6 to res.8); GF180MCU's gives diffusion the same,
a contact on poly GF's 5.9 ohms where it had 8.0, and the n-channel gates and
varactors, whose poly is n+, GF's n+ poly, 6.8 ohms a square, where all poly had
p+ poly's 7.3 (Wide N+ Poly, gf180-magic-npoly-sheet): a gate's resistance from
its contact to its channel's middle holds it, 273.9 ohms on its fixture where it
had 294.1, and each n-channel gate of the blocks lost 0.02 to 5.4 % of its
resistance, at most 3.6 ohms. Poly outside the channels keeps 7.3, n+ poly's
too, 7.4 % high. The patches change the nominal extraction style alone, the one
that Ledare's extraction runs, and the descriptors' resistances of the contacts,
which the electromigration check reads, follow the copies. Two copies of a tech
file can disagree on the devices that they find, so `extraction_devices_test`
extracts a device of every class that Ledare draws, on each PDK, both ways and
holds the parasitic netlist's devices to LVS's: the same cells, terminals and
sizes, a transistor's bulk aside, which no patch touches; the names check
(ledare/circuit/net_names.rs) compares only cells and nets with the schematic's.
Where the tech file has no syntax for a figure, a patch to Magic's source adds
it, and the copy gives the figure: a width bias (`widthbias`,
third_party/magic/extract_width_bias.patch) and a fringe rule's least distance
(`defaultsideoverlap ... <distance>`, extract_sideoverlap_distance.patch), each
a proposal for upstream Magic, which a tech file without them doesn't change;
and Ledare's patch for model heads (extresist_resistor_heads.patch) takes a
contact beside a head as part of the head, which the copy's head of its own type
needs. *Rejected:* poly under n+ implant outside a resistor's body as a type of
its own at 6.8 (the implant's edge runs along a gate bar beside the diffusion
and cuts it lengthwise into two strips, which `extresist` joins only in part:
the gf180mcuD current mirror's bar rose 8 to 9.5 %, where the two strips
together fall 4 %, and some n-channel gates rose up to 35 %, more than the 7.4 %
that the type would fix); patching the pinned file through `patches`, as the LVS
decks' comparison bugs are (Magic's DRC, the DRC package's, reads its input
style, and LVS its device recognition, which the patches here needn't change,
and the findings' hashes are of the pinned file); correcting the extracted
netlist in Python (as for the networks above, it would rely on Magic's
undocumented files, and an edit of a figure would rerun no extraction); a Magic
source patch for what the tech file says (its figures are data, which a reviewer
reads in the patch).

**A wire's resistance a square is of its width as made, its drawn width plus the
bias of its width that the PDK's models give, where they give one; the
extraction rules' sheet figures are measured on a wide wire, where the bias is
negligible.** SkyWater's SR.X has its own extraction take a wire's sheet
resistance by its width ("deltaW"), within 2 %, and SKY130's r+c models give li
+17 nm, metal1 and metal2 -39, metal3 and metal4 -25 and metal5 -90
(sky130_fd_pr\_\_model\_\_r+c.model.spice, li_dw to m5_dw): a least-width metal1
wire, 140 nm drawn, is 101 nm wide as made, so its drawn width gave it 28 % too
little resistance. The parasitic extraction's copy gives each type its bias
(`widthbias`), and `extresist` divides a tile's resistance by its width across
the current plus the bias. That is exact for a straight wire, one tile across;
where a wire's tiles are cut along it, at pads and branches, each tile gets the
bias as if its sides were the wire's edges, which approximates them, and a tile
is never made narrower than a hundredth of its width. A rule's sheet figure
(SR.met1 to SR.met3, SR.li1) is the layer's resistance a square, and at the
least width it and SR.X's bias can't both hold on one wire, so the sheets'
fixtures take a 20 um wire, where even metal5's bias moves the resistance a
square by under 0.5 %, a quarter of the tolerance, and SR.X's take the least
width, where the bias moves it most. Poly keeps its drawn width, at which a
gate's resistance holds SR.poly.1. GF180MCU's models give no wire a bias (their
`r_dw` are their resistors' own), so its copy has none. *Rejected:* buckets of
sheet resistance by width, as Calibre's (a tech file gives a type one resistance
a square, and the models give one bias a layer, which reaches every width); the
bias in the sheets' prediction at the least width (the sheet rows would then
hold SR.X twice and their own figure nowhere); correcting the networks in Python
(as above, Magic's undocumented files).

**A transistor's nrs and nrd are Ledare's estimate in BSIM4's geometry forms: on
each side of its channel, of the piece of diffusion beside it and its contact
cuts, within the channel's width or past its ends, each strip of the width that
a cut covers conducting to the nearest cut that covers it, a wide contact's, and
each stretch that none covers spreading its current along the width to the
covered width beside it, within the width or past its end, a point contact's;
half the distance to the next gate beside the piece, over the width, where it
comes first, as in a series stack; 0 where neither does.** Magic writes none,
and SR.diff.2's equations (USC-206) aren't in the pinned sources. BSIM4's
geometry model (ngspice's b4geo.c) gives an end region contacted across its
width Rsh·DMCG/W and one contacted at a point Rsh·W/(3·(DMCG + DMCI)); neither
PDK's cards set `rgeomod`, and a given nrs overrides it. So Ledare estimates the
squares in those forms, which BSIM4's rsh, which both PDKs' models give
(SKY130's 1.0, GF180MCU's 7 ohms a square), turns into each terminal's series
resistance, and with the diffusion's own resistance out of the extraction ("The
parasitic extraction reads a copy ...", above), the diffusion's resistance is
the models' alone. Without them, BSIM4 adds none: the pinned ngspice gives a
terminal the diffusion's resistance only where its squares are given and above 0
(b4set.c, b4temp.c), and both PDKs' subcircuits pass 0. The squares are the gate
edge's mean potential, with the channel's current spread evenly along its width
W, over W (diffusions.rs's `strips`): the width is cut at every cut's ends, each
strip that a cut covers adds w·d, d the distance from the gate's edge to the
nearest edge of the nearest cut that covers it; each stretch that none covers
carries its current along the width through the piece's depth D, to its far end
within the width or half way to the next gate on it, whose current shares a
contacted piece, to the covered width beside it, its mean potential exactly: one
at an end, u, u·f + u³/(3·D), one between covered width on both sides, g,
g·(f_left + f_right)/2 + g³/(12·D); and a side's potential f is its covered
width's d, each strip weighted by exp(−x/D) over its distance x from the
stretch. Covered width past the width's end, on the same piece, a distance x
away through diffusion that no cut covers, feeds the stretch at that end, which
carries its current there through that diffusion (`_stretch`): along the stretch
the potential is a + b·u − u²/(2·D), and each end stands above its side's
potential by the current through it times x/D, which gives u·f + x·u²/D +
u³/(3·D) fed from one side alone, the limit as the other side's x grows, and the
forms above where x is 0. A cut there carries none of the channel's current, so
it feeds the stretch at its distance's potential or at the stretch's other
side's, where that is lower, and drives none through the stretch into the cuts
across it. The sum is over W². A column across the width gives d/W, BSIM4's wide
contact with its distance to the cut's edge; a cut at the corner of a deep piece
about W/(3·D) more, its point contact; and a column of cuts at one distance d/W
and each gap's spreading, as every side of today's layouts has. The sum moves
continuously as any cut moves, within the width, across its ends and past them:
a strip's distance is the least of continuous ones, a strip's weight shrinks
with its width, a stretch shrinks to nothing as it closes, and a side's
potential and its distance move continuously, its covered width never vanishing
as it did when a cut past the end was dropped. A test holds a cut moved by a
nanometre, among random cuts within the width, across its ends and past them,
along the channel's length to 1/W, and along the width to 4·(d_max + g·(g +
x)/D)/W² of the stretches beside it, each its length g and the distance x to its
feed, twice each of the cut's ends and twice again for the feeds nearby, the
most that random cuts reach being 2.6 of the unit: a jump doesn't shrink with
the step, as this does; and a test slides a cut off each end a nanometre at a
time. Today the StrongARM's, the DAC comparator's and the double tail's narrower
devices share diffusion with wider ones, whose cuts past their width feed 2 to 4
sides a block: on gf180mcuD they lowered 2 to 4 transistors' squares a block by
0.3 to 0.7 %, on sky130A none. So a cut at a corner near the gate and one a
little further, whose spans along the channel's length overlap, no longer jump
apart as they cease to: grouped into columns, the least column taken, an 800 nm
deep drain's 0.06606 squares became 0.26046 for a cut moved 5 nm, where now
0.15344 become 0.15608. The fixture of a 1 µm channel (`extraction_test`, "a
contact at a corner against a column") gives a column of three cuts 0.0595
squares and one cut at the corner, as far from the gate, 0.69; on gf180mcuD's
rsh a 2 µm region's corner cut is about 7.2 ohms against 0.58 for a column. The
extraction counts the transistors whose nrd or nrs, as written, differs from the
wide-contact reading alone, the distance to the nearest cut over the width, and
marks the count on the netlist (`extracted_marks.ESTIMATED_SQUARES`), with the
most that the estimate adds to a terminal beyond that reading at the models'
rsh, which the PDK's descriptor gives (`Simulation.diffusion_sheet_resistance`)
and its conformance test holds against the models; the spec's sign-off line
names them after layout ("The spec's line names what its results rest on ...").
On today's layouts `contact_coverage` keeps each stretch under 0.305 µm, so the
spreading is small, but every contacted side has some: each side's squares are
2.5 to 45 % above the wide-contact reading on sky130A and 3.4 to 34 % on
gf180mcuD, the sky130A current mirror's fingers' 0.0315 against the 0.0275 that
the squares to the nearest contact gave before; at the models' rsh the most that
it adds to a terminal of a block is 2.9 to 45 mΩ on sky130A, the current
mirror's 4.0 mΩ, and 23 mΩ to 0.51 Ω on gf180mcuD. `extract_parasitics` reads
each transistor's channel at its point from the flat GDS's diffusion, poly and
contact cuts (extraction/diffusions.rs) and writes them on its line. A channel
is a piece of poly over diffusion, and a source or a drain a piece of diffusion
that no poly covers, from the shapes merged, however they are cut into polygons:
a gate merged with its head, whose box reaches past the channel, still has the
channel's length along the sides that diffusion is beside, and a contact on
diffusion apart from the transistor's is none of its. The low side, left or
bottom, is the source's, as Magic writes a transistor's terminals, which a test
holds on fixtures as drawn, mirrored and turned. A shared region between two
gates, contacted, is each one's to the contacts; uncontacted, half each. A gate
that bends or rings, whose channel is no rectangle or has diffusion beside sides
of both directions, has no one length and width, and gets none, which BSIM4
reads as no diffusion's resistance. *Rejected:* the cuts past the width's ends
left out, as the strips first did (a cut that slid off the end took its side's
feed from the stretch beside it at once, 0.040 squares of a 505 nm stretch, and
a side contacted only past its width counted none, as though uncontacted); such
a cut at its own distance's potential alone (one farther from the gate than the
cuts across a stretch drove current through it, and raised a fixture's squares,
0.0595 to 0.0619); a side's feed weakened as its covered width within the width
narrows (it keeps the cut past the end out, so a side's last cut leaving the
width still jumps, to an uncontacted side's 0); the least of the columns of cuts
whose spans along the channel's length overlap, as first built (it jumped as two
cuts ceased to overlap, above); each strip's potential holding the stretch
beside it whatever its width (a sliver of a further cut at a stretch's end set
its feed, which jumped as the sliver closed); a lateral sheet that each covered
strip drains through its own width alone (it lets no current reach a cut from
beside it, and doubled a column's squares, 0.0595 to 0.117); the squares to the
nearest contact alone, as before (a cut at a region's corner counted as a column
as far from the gate, DMF.4's worst as its best); `rgeomod` in the netlists
(neither PDK's cards set it, and its forms take a region's contacts as one
figure, its point contact's without their distance from the gate); each
terminal's area over the width squared (`ad/W^2`, from the netlist alone: it
counts the diffusion beyond the contacts, which no current crosses); the shapes'
boxes (a gate merged with its head reads, turned, as running the other way, and
a contact on another island of diffusion as the drain's); a contact column's
centre rather than its near edge (the current enters a cut at its edge); none
(the diffusion's resistance would then be nowhere once the extraction leaves it
out).

**Recorded diffusion squares allow at most two ULPs of rounding on macOS; every
other recorded diffusion field stays bit-exact.** The weighted feeds use the
platform's exponential function, whose rounding on macOS moves one fixture's nrs
by two ULPs. The allowance is only for positive finite nrd and nrs; other hosts
retain the exact comparison. Skipping the fixture or changing the extraction to
fit recorded rounding would hide more than this platform difference. The strips'
own recorded cases remain exact.

**Each finger's sa and sb are how far its active area, its diffusion and any tap
butted to it, runs from its gate's edge on its low side and on its high side, as
wide as its channel, through the gates and diffusion beside it, written on its
line in the netlists' unit of length, which BSIM4's stress model reads.**
SKY130's cards have BSIM4's stress from the diffusion's length: nfet_01v8's
`kvth0` 9.8e-9, `ku0` −2.7e-8 and `kvsat` 0.2 against `saref` and `sbref` of
1.04 to 3.0 µm by bin, pfet_01v8's in `lod.spice`, and their subcircuits pass
`sa`, `sb` and `sd`, 0 by default, which turns the model off. GF180MCU's 198
BSIM4 cards set `ku0`, `kvth0` and `kvsat` to 0, or, two of them, leave them at
BSIM4's default of 0, so the same lengths move none of its figures through its
models; Ledare's estimate of its stress reads them (pdks_and_tools.md,
"gf180mcuD's diffusion's stress is Ledare's rough estimate, ..."). Magic
extracts each finger as a device of its own, with no `nf` ("An extracted netlist
says where each transistor is"), so each gets its own sa and sb, BSIM4's form
for one finger (b4temp.c takes the stress where sa and sb are above 0), and no
`sd`. The diffusions measure them from the flat GDS, as they measure the nrs and
nrd: the run of diffusion and taps that covers the channel's width, on from the
channel along its length both ways, to where it ends or narrows. They are the SA
and SB that fingers.py measures of a drawn finger (`Finger.sa`, `sb`), which the
matching test's same diffusion lengths compares, and `extraction_fingers_test`
holds them so on rows_check_test's cases on both PDKs, written to GDS and read
as the extraction reads it, but for a tap butted to a run's end: the
extraction's run goes on through it, as no isolation stands between them, where
the finger's run of diffusion stops at it. ngspice runs a card of BSIM4 4.5, as
SKY130's are and 194 of GF180MCU's, by its bsim4v5, which scales `sa` and `sb`
by the models' `.option scale` as it does `w` and `l` (b4v5par.c), and its 4.6
and later don't, which GF180MCU's four cards of 4.6, at a scale of 1, read
alike; so the extraction writes them as it writes `w` and `l`, in µm on sky130A
(`sa=0.265`) and in metres on gf180mcuD. In metres on sky130A they read as a
millionth of their length, every finger as if its diffusion ended at its gate: a
short diffusion and a long one then moved an NMOS's current alike by −17.6 %,
where in µm a 0.27 µm diffusion moves it by −10.5 % and a 30 µm one by +3.0 %.
Each PDK's conformance test holds the unit, a short diffusion moving a core
finger's current one way and a long one less the other way where the models have
the stress, and neither moving it where they don't, but by Ledare's estimate,
which moves it the same ways, by nothing at its reference
(`test_ledares_estimate_of_a_fingers_stress`). ngspice applies SKY130's stress
whole, its mobility's term too, since a patch of its BSIM4 code, which had set
the mobility back to the unstressed one, so that KU0 moved nothing
(third_party/ngspice/README.md, "Patches"; `stress_bsim4_test` holds the cards
to BSIM4's form). The current mirror's mean ratio after layout on sky130A moved
by −5.8 %, from 2.025 to 1.908, as matching.md's probe measured; what it moved
of every block is in
[diffusion_stress.md](../../proposals/done/diffusion_stress.md). *Rejected:*
fingers.py's measure in the extraction's program (it would carry the cells'
code, "LVS's program runs Magic and netgen alone, ..."); BSIM4's form for
several fingers, `nf` with `sd` (Magic's devices are fingers); the run stopping
at a butted tap, as a finger's run of diffusion does (the isolation's edge,
whose stress the model reads, is past the tap); BSIM4's width-weighted SA of a
diffusion that isn't a rectangle (no row draws one, and a run narrower than the
channel ends it, as a finger's does); metres on every PDK (above).

**The diffusions' figures read the flat layout's booleans exactly, by slabs of
intervals of Ledare's own, which refuse a shape that isn't rectilinear and read
a hole as the shapes have it.** The figures (`_diffusions`, now
ledare/toolbox/extraction/diffusions.rs) read gdstk's booleans of the diffusion,
poly, tap and contact shapes: a union, an intersection, a difference, and their
polygons. Every such shape of the 217 flattened layouts is rectilinear on whole
nm, 316 of gf180mcuD's gates with their pads not rectangles (proposals/done/
layout_in_rust.md, step 11c-2), so a region is horizontal slabs of x-intervals
(extraction/regions.rs): each boolean is exact, slab by slab, and gdstk's
polygons are the region's connected pieces, slabs joined where their intervals
share an edge of some length, as Clipper's tree joins them; the figures of all
3,675 transistors are the Python's to the last bit. A transistor's regions,
channels and cuts are found by a grid of their boxes, where the Python scanned
every one for each.

A piece with a hole is read whole, exactly, where Python's was not always: gdstk
links a hole into its piece's outline by a cut of no width, and a later boolean
may split that polygon's pieces along the cut. A 5 by 2 µm diffusion with a hole
right of its gate, drawn as four rectangles, was linked along the hole's top
edge, across the gate, so that Python read its one channel as two of 1 µm and
wrote nrd 1.41991 where the slabs give 0.79687. Where a cut lies is Clipper's
choice, not gdstk's alone (`link_holes` would have linked that hole at its
bottom edge, and the same diffusion drawn as one polygon splits nothing), so it
can't be known from the geometry. The Rust departs from Python there alone,
where Python was wrong: elsewhere a hole's figures are Python's, as the parity's
fixtures of holes in a diffusion, an active area and a region hold, and as
Ledare's stick case of a dummy switch whose diffusions join round its poly's end
gives on both PDKs to the last bit. This is a decided exception to the port's
rule that the Rust gives Python's answer or refuses, never another (the user's
decision, at step 11d-1): Ledare's own fixtures draw such holes, which the
extraction read under Python, and a refusal would have stopped them for a fault
of Python's. No block has a hole that a cut crossed: the 217 netlists are the
Python's. *Rejected:* refusing a transistor whose figures read a boolean of a
piece with a hole, as commit 45f58c1cc did (it refused the stick case, whose
figures are Python's, and every hole however drawn, as no geometry tells where a
cut falls); Clipper's joins emulated to place each cut (Clipper's internals, to
reproduce Python's error); the crate `geometry`'s rectangles alone (the gates of
316 polygons); a polygon clipping crate (each would have to give Clipper's
polygons, its tree and gdstk's precision of 1e-3 nm, for figures that no shape
of a layout's needs off the whole nm).

## Net names

**Layouts name their nets with their schematic names: a pin's net by its pin's
label, and a net without a pin by one label only where it has metal or
diffusion, on its metal or else on its diffusion.** Magic names a net without a
label after a corner of it (`a_n2645_2430`), which changes when the layout does,
so benches couldn't probe internal nets after layout, and reports and netlists
were hard to read. Every shape of a cell has its net, so the GDS writer labels
each of a cell's nets without a pin once, on one of its shapes on the lowest
metal it is on, or, of a net without metal, on its diffusion (below, "A net
without metal is labelled on its diffusion, ..."); a net only of poly or of a
well has no label, and no cell of a layout target that builds has such a net
without a pin (2026-12-07). It names each reference after its instance (GDS
property 61, which Magic reads as the instance's name). The nets of pins have
only their pins' labels: Magic joins the pieces of a net that have one name, so
a second label, at a device, would hide a break between it and the pin from LVS.
Metal net labels are on the metal's own layer (SKY130 `met1` 68/20, GF180MCU
`Metal1` 34/0), which Magic reads as a net's name; only labels on pin shapes
become pins. Each carries GDS property 1, `net`, which Magic ignores, so that
extraction tells them from pins. A flat copy for naming leaves out the pin
shapes of the blocks it places, on the PDK's pin layers, so that a parent's
label on a block's pin doesn't make a pin of it. DRC and LVS pass as before on
both PDKs. *Rejected:* recovering the names from netgen's matching after LVS (a
translation after the fact, which depends on how netgen reports what it
matched); a side file of labels next to the GDS (the GDS and LVS's netlists
would still have Magic's names); telling pins from net labels by their geometry,
as labels centred on a square (a via can be such a square, and a GDS not made by
`Layout` would lose its pins).

**Extraction checks the labels against the schematic.** A label is a claim that
a wire is on a net, and LVS doesn't check it: it compares connections, not
names. The names check (ledare/circuit/net_names.rs's `check`) compares each
extracted device with the schematic's by its cell and the names of the nets on
its terminals (a MOSFET's source and drain, and a resistor's or capacitor's
ends, either way round), so a label on the wrong wire, a net without a label, or
a schematic device missing from the netlist is a naming problem: the extraction
writes its netlist with a mark of why (`extracted_marks.naming_error`), and the
post-layout and symmetry checks fail on it (below). Devices in parallel on the
same nets aren't told apart by the names check, and are one (`names.matched`
keeps the same key; post-layout mismatch dealing narrows passive candidates by
size in whole nm and, for a capacitor, plate order, and checks each pool's count
against the schematic). The layout step writes the block's circuit
(`name_<pdk>_circuit.binpb`) for it. *Rejected:* trusting the labels (a label on
the wrong wire would give a net the wrong name, and a bench would probe the
wrong node, with nothing to say so).

**Nets are extracted with only the pins labelled, then renamed.** Magic builds a
net's resistor network around its labels: a labelled net keeps its node, and its
coupling capacitances are on it. With every net labelled, the StrongARM's
capacitances stayed the same, but its decision time on GF180MCU changed by 2.6 %
and its mean offset from 1.76 to 0.81 mV (SKY130: 0.54 to 0.34 mV), and the
tail's resistances to the two input transistors differed by 8 %, as the labels
are at the same end of both sides' wires. So results would depend on where
labels happen to be. `extract_parasitics` extracts with resistance from a copy
of the layout with only its pins labelled, as before, and a second extraction,
without resistance, from a copy with every label gives the nets' names: Magic
puts a net at the same location (a point and a layer, in the node records of its
.ext file, documented in ext(5)) whatever its labels. A net without a match, two
nets at one location, or two nets with one name (a net in pieces that aren't
connected) is a naming problem, and so is a net that the names check finds on
the wrong devices. None fails the extraction: it writes the netlist with a mark
of why (`extracted_marks.naming_error`), its nets Magic's where the renaming by
location failed, and the renamed ones where the names check alone did, and the
post-layout and symmetry tests fail with it. A layout that doesn't pass LVS
rarely has the schematic's nets, and its post-layout check fails saying that it
doesn't pass LVS, as before, rather than with the names. Post-layout results
stayed the same, to the last digit, for the inverter, the buffer and the
StrongARM on both PDKs, and a test checks that a layout's net labels change none
of its resistors and capacitors. The placed blocks' pins are no labels of the
copy extracted with resistance either: their points, which Magic carries through
the networks without changing them, are recorded beside the netlist ("A placed
block's pin is read at points of its net's network, ..."). *Rejected:*
extracting with the labels (above); one label per net, at a chosen place (it
would still move the networks).

**A net without metal is labelled on its diffusion, on the diffusion's drawing
layer, and the extraction names its node by where it is, as it names every
net.** A region of diffusion that the rows draw without a contact, between two
transistors in series that nothing else joins (rows.md, "A row draws the shared
regions that its plan names without a contact, ..."), has no metal, so a label
on metal gave it none, and Magic named it after a corner (`a_n21_156`): the
names check found its two transistors on a net that the schematic hasn't, and
post-layout verification refused the extraction (ledare/layout/extracted.py).
The GDS writer labels a net without a pin and without metal at a grid point
strictly inside a grid-shrunk rectangle of its diffusion and off the cell's
poly, on the PDK's drawing layer of the rows' diffusion layer, `diff`
(gf180mcuD's COMP 22/0, sky130A's diff 65/20), with property 1, as every net's
label (cell_gds.rs's `on_diffusion`). Of the net's shapes on `diff`, lowest-left
first, it takes the first whose rectangle, its lower edges snapped up to the
grid and its upper edges down, holds its own centre snapped down strictly inside
it, that point neither inside nor on any of the cell's `poly` rectangles; it
refuses a net that no shape passes, naming the cell and the net. The
precondition is the rows': they draw such a region as one rectangle on the grid
between two gates, its net its own, the channels under the gates carrying none.
The shrinking and the poly guard what the writer is given otherwise: Magic
rounds an edge off the grid to it, and diffusion under a gate is a channel,
which Magic doesn't read as the node. The metal's labels keep their rule, a
lowest-left shape's centre snapped down. Step 1 of
proposals/done/uncontacted_stacks.md found that Magic names the node by such a
label under both of each PDK's setups, LVS's and the extraction's, with DRC and
LVS unchanged; Magic reads a PMOS's diffusion, in an n-well, by rules of its
own, and step 3's test holds a PMOS pair's node named on both PDKs, at the least
contactable width and 2 µm. A net with metal is labelled on its metal as before,
a net's diffusion read only where it has none, and no other layer is read, so a
well's net, on no diffusion, has no label as before. So the rule changes no net
that a block draws: every net on diffusion but such a region's has metal in its
cell, its contacts' up to metal 1 (a source's or drain's straps, a diode's), as
the cells of every layout target that builds showed, and every block's GDS is
the same, byte for byte (2026-12-07). The extraction then names the node as it
names every net, by where Magic puts it, from the copy with every label (above),
not by what it connects: two identical stacks side by side, of the same outer
nets and gates, have inner nodes that no connectivity tells apart, and each gets
its own name, which the netlist that simulation reads has, so that a bench's
probe of it resolves (`DUT/x`). The middle transistor of a chain of three has no
port on its source or drain, so only their labels name them, though the gates
beside each, a and b, and b and c, would tell them apart. A block placed in a
parent has the node named with its instance in the parent's flat extraction
(`XX1.x`, below), as the flat copy carries the child's labels whatever their
layer (flat.rs's `inside`). A region that a layout cuts in two has the label on
one piece, and the other keeps Magic's name, on which the names check finds a
transistor's source or drain ("... a net without a label, or one that is two
pieces in the layout"), a naming problem that post-layout verification refuses;
LVS finds the break too. The renaming doesn't refuse it: the unlabelled piece
keeps its name in both copies, so no two nets take one name.
`//ledare/layout/stick/cases:uncontacted_names_test_<pdk>` holds each of these
on step 2's cases, a PMOS pair and two stacks side by side, and the series
pair's region tiled three ways: with a square of one grid step at its corner,
the union unchanged; that square grown a nanometre off the grid; and with a
strip across the left gate's channel first, the union unchanged. *Rejected:* the
label datatypes (gf180mcuD's COMP_Label 22/10, which Magic's cifin doesn't read,
and sky130A's 65/6, with which Magic left the NMOS pair's terminals on a node
named after a corner); naming the node by its two terminals (no connectivity
tells two identical stacks' inner nodes apart); a label on each piece of a net's
diffusion (Magic joins pieces of one name, which would hide a break from LVS,
above); labelling a net's diffusion where it has metal too (a label more in
every block's GDS, which names nothing that the metal's doesn't); the
lowest-left rectangle's centre whatever its room, as on metal, and the first
rectangle that holds its centre strictly inside it as drawn (Magic left x
unnamed by a label at the region's corner and at a tile's corner off the grid on
sky130A, and under a gate on both PDKs); a point found inside the union of a
net's diffusion where no one rectangle has room (a search of its own for a
tiling that no row draws).

**Nets inside blocks are named as ngspice names them in the schematic.** In a
flat extraction, net `mid` of instance X1 is `XX1.mid`: the netlister writes X1
as subcircuit instance XX1, and ngspice names X1's net `xx1.mid` when it
flattens the schematic. So a probe `DUT/X1/mid` finds it before and after
layout, and `result.v("mid", inside=["DUT", "X1"])` reads it, without benches
knowing which they have. The references to blocks carry their instance names as
GDS property 61, which Magic also reads as the instance's name. Flattening for
the names removes the squares of the blocks' pins: Magic makes a label on a pin
shape a pin, so the parent's label at a block's pin would make it a pin of the
flat cell. *Rejected:* `X1.mid`, which reads better but would need `Result.v` to
know whether the block is extracted.

**A parent's net that the parent's cell doesn't label is named at its blocks'
pins on it.** A script leaves a block's port open with `no_connect()`, on a net
of its own that only that port is on (`XA.outn`; schematics.md, "A
manufacturable module's net that is no port joins two connections at least,
..."). The parent draws nothing of the net, so its GDS has no label of it, and
the flat copy for naming leaves out the block's pin labels (above). Magic then
named the net after a corner, and the names check failed the symmetry and
post-layout checks of a layout that passed LVS: a downstream ADC's flip-flops
left `qn` open, and its parent joined both at the cost of two tracks of m4 to
pass. Given the schematic, as the extraction is when it checks the names, the
flat copy walks each cell with its module, the top's the package's top and a
block's its instance's. For each pin of a block whose net in the placing cell's
module the placing cell has no label of, it adds a net label (property 1) of the
net's flat name at the pin's label, on the drawing layer of the pin's metal: the
PDK's layer whose label layer the pin's label is on (flat.rs's `inside`). The
same names a net that only blocks' pins join, as abutting pins do; a net whose
pins aren't joined gets a label of one name on each piece, which the renaming
reports as a net in pieces. A net that a cell labels gets no label more, so a
layout whose nets were all named extracts as before. A pin of a block that the
schematic hasn't, or whose label is on a layer that names no drawing layer, gets
none, as before. `flat_tests.rs` holds the labels, nested and turned, and
`//ledare/tests/script_layout_test:open_pin_names_test` holds the extraction of
`open_pin`, a parent whose placed block's `outn` is left open, on both PDKs: no
naming problem, and the block's transistor on `XA.outn`. *Rejected:* a label in
the parent's GDS (LVS's GDS would gain labels that it doesn't need, over a
block's metal alone, and the GDS writer reads no schematic); the block's pin
label kept under its own name (it would join pins of one name in different
blocks, above); every pin's label renamed to the parent's net (a label more on
every net of every parent's copy, naming nothing new); the docs saying that a
parent must join every pin of its blocks (a script may leave a pin open, and the
ADC's parent paid two tracks for it).

**A net that wire resistance splits has a node with its name.** Magic names only
the nodes of a net's network (`mid.n3`, `mid.t2`), so there was nothing to
probe. The node that gets the net's name is the network's node with the most
capacitance, where patched Magic or `coupling_center` puts the net's coupling
capacitances, so it is found from the netlist alone; ties within `1e-12`
relative tolerance break deterministically by lexicographic node name
(`named.rs`) so tied electrical 1-medians with equal split coupling do not
depend on floating-point summation order. Elsewhere on the net, the voltage
differs by the drop across the network's resistors. A placed block's pin is read
at its own points, weighted means of the network's nodes, which add no node and
take no part in choosing the named one ("A placed block's pin is read at points
of its net's network, ..."), and so is a device's terminal, at its units' own
nodes, named for itself, `DUT/M1.d`, apart from its net
(netlists_and_simulation.md, "A voltage at a device's terminal or an instance's
port is a reading of weighted nodes, ..."). *Rejected:* the node nearest the
net's location (it needs the undocumented .res.ext file); a device's terminal,
such as the first schematic device's drain (the copies of a device with
multipliers make the choice arbitrary), which stays rejected for a net now that
a terminal is read under its own name.

## The symmetry test

**The mirror images of nets must have the same parasitics.**
`name_<pdk>_symmetry`'s check compares the extracted netlist through the
schematic's mirror map (see `signoff/symmetry/mirror.py`), where the module's
own `ParasiticSymmetry` intents ask for it (capacitances, resistances or both,
on the nets that they name if they name any, less the capacitances that they
exclude; schematics.md, "Schematic intents compose through the schematic's one
list of them, `intents`"): each capacitance between two nets (or a net and the
substrate) with that between their mirror images, and each resistance between
two terminals of a net's network (a device's, as `M1.d`, or the pin's) with that
between the terminals' mirror images. Its quantities' words name each net by its
name in the circuit, a placed block's by its path, `X1/X3/n`, as the report's
places do, and a terminal by each device that its extracted card may be, by its
path in the schematic, with that device's own pin, " or " between them:
`R1.a or R2.a` of passives in parallel that `net_names::matched` can't tell
apart, `R1.a or R2.b` where members in parallel meet one extracted terminal by
different pins (`Terminal.members`), and of MOSFETs in parallel the card's own
device alone, `M1.d` (below, "The symmetry test tells the cards of MOSFETs in
parallel apart by ..."); and of a mirror image with no paths, which has no
extracted terminal, each device of the comparison's key with each pin that the
key stands for, a part's ends either way round, `M1.d or M1.s`
(proposals/done/names_and_terminals.md, "A device that one card may be").
*Rejected:* the flat netlist's names, `XX1.XX3.n`, which the words gave until
2026-12-12, a text that looks like a reference and isn't one, which the sign-off
table bridged to the places' names (`flat_forms`); a card's members joined by
"+", `M1+M2.d`, which reads as a group's terminal now that "+" joins a group's
members; the key's pins joined by "/", `M1.d/s`, which no reference's form
holds. The copies of a device with multipliers are compared as sorted lists. A
part's two ends are one terminal there, as either may be on a net's mirror
image. The bulk terminals, a MOSFET's bulk and a resistor's body, are left out
of the resistances, as no current flows through them but what charges their
capacitances: a poly resistor's body touches only its capacitances to the
substrate, so it carries their charging current alone, as the matched groups'
wiring already takes both, carrying no current by the device's kind ("A matched
group from moderate up asks for the same wiring, ..."). What still compares them
is the capacitances' comparison, which compares extracted totals: each net's
capacitance to the substrate's net with its mirror image's, where that image is
another net. A resistor's capacitance to the substrate counts in the totals of
the nets that it stands on and isn't compared resistor by resistor: fd_ota's
sense strips' share on `cm`, which is its own image, falls in one total that
nothing compares. Resistor bodies were compared until the user's decision of
2026-12-12: Magic extracts the substrate as a sheet of the p-well's resistance
and a resistor's body as a node of its own in it, so the resistance from a
transistor's source on `vss` to a body depended on where Magic's tiles put the
body's node and on which neighbouring frame's taps the sheet reached, not on any
wiring the layout draws. fd_ota's gf180mcuD sense resistors, three strips a side
in one row, read 174.6 against 165.2 ohms from the CMFB's tail on one side of
them, twice the tolerance, in every arrangement of the strips that saved area; a
strip's own tap beside it moved them by less than 0.1 ohm. `compare_tests.rs`
holds a pair of resistors whose bodies stand 100 and 120 ohms of substrate from
a source on `vss`, compared without them and with their capacitances. Pins of
nets on the axis are left out too, which are on one side where the parent
connects them: the block's own pins, as a subcell of its stick diagram leaves
none in the flat cell, whose wires to where its pins stood are compared as any
(`cut_paired`). Terminals that the network doesn't connect are an error. With
mirrored pairs, the map is partial (see above), and a net without a mirror image
is left out, its capacitances and its resistances, unless the module has
symmetric pairs too, whose symmetry compares it. Only a block whose own module
has symmetric or mirrored pairs is compared through a mirror map: a parent
without pairs needn't use a symmetric block symmetrically, and the block's own
test checks it. (The members of the block's own matched groups are compared too,
also without pairs; see "The symmetry test compares the members of matched
groups".) Magic's extraction of a symmetric layout is not exactly symmetric: the
first StrongARM layout's capacitances differed by up to 0.035 fF, 0.6 %
(GF180MCU) and 0.012 fF, 1.1 % (SKY130), and its resistances by up to 2 % (0.65
ohms on the tail, GF180MCU) and 1.3 % (19 of 1500 ohms between latch sources on
vdd, SKY130). So capacitances may differ by 0.01 fF plus 1 %, which still finds
the 0.3 fF (2.5 %) by which a shared tie ring made the StrongARM's outputs
differ, and resistances by 1 ohm plus 2 %. A test extracts a mirrored pair and
finds no difference, and one with a 5 µm wire on one drain and finds it. The
test runs for every block with a layout, also an unfinished one, and passes
trivially without `ParasiticSymmetry` intents, or matched groups with electrical
properties, which it compares too. Sweeps report it too, in column `sym`. Its
report keeps every comparison with its limit, passing or not (`comparisons`),
rather than only the one nearest its limit, which a group's rule keeps: an
author tuning a layout follows particular pairs (the StrongARM's clock's
coupling to each output). Each comparison and mismatch names what the parasitic
and its mirror image are of, their nets and a resistance's terminals' devices,
and each group its members, as the sign-off table's places name them, a placed
block's by its path, "X1/mid" (`SymmetryMismatch.nets`,
`GroupParasitics.members`), so that the sign-off view shows each on the layout
(the owner's decision of 2026-11-28): both the parasitic and its image, as the
check's mirror images are its own map's, which the layout view's mirror mates
needn't be. The StrongARM drawn with rows failed it at first: its latch's
outputs crossed once, on two tracks at different distances from the vdd rail,
which gave them up to 16 % different capacitances to vdd and to vss (all else
matched within 0.011 fF and 0.17 %). With the outputs crossing on four tracks
(see "Nets that cross the axis"), it passes, as do the preamplifier, whose
inputs and outputs both cross, and the pictures with crossings in
`rows_check_test`. The OTA failed it at first, for another reason: `out` has no
mirror image, so its pin column went where its terminals are, a column pitch
outside `inn`'s, with nothing beside `inp`'s, and took some of `inn`'s field:
`inn` had 7 % less capacitance to vss than `inp` (0.24 fF on GF180MCU, 0.27 fF
on SKY130) and 31 % and 24 % less to vdd, while the other 68 parasitics
compared, the tail's and the inputs' resistances among them, matched. With `x`'s
column and tracks placed as `out`'s mirror images, it passes, within 0.004 of
the tolerance. A target accepts a parasitic that differs from its mirror image's
by listing it under `symmetry` in its exceptions file's `known_violation`
entries, named as the report names it, `capacitance between M1.d and vss`, which
keeps the test running for its other parasitics (see "The symmetry test reads
`symmetry` and `drops`, ..."). Each mirrored capacitance comparison is named by
the lexicographically first of the two net pairs regardless of whether a 0 fF
side has a capacitor card, so omitting zero-valued fill cards cannot flip a
comparison's name or invalidate an exception. A downstream target that
previously listed a one-sided capacitance mismatch under the second pair's name
(because the lexicographically first pair already lacked a card) migrates by
renaming that `known_violation` entry to the canonical name reported by the
symmetry test's failure message ("the mirror image of `<canonical>`, by which
the check names their comparison"); no in-repo block is affected. *Rejected:*
comparing each net's total resistance (the pair test did; it says nothing about
where the resistance is); comparing the geometry (only parasitics say what the
circuit sees, and the routing of nets that cross the axis isn't symmetric); the
resistance from the pin only (on a net on the axis, its pin is on one side);
accepting mirror-image names in `known_violations` (reverses the strict
canonical naming rule in "The symmetry test reads `symmetry` and `drops`, ..."
and allows ambiguous exception names).

**The symmetry report and sign-off table diagnose coupling-placement asymmetry
across mirrored terminals (diagnostic only, no pass/fail yet).** Whole-net
capacitance comparison sums every capacitor between two nets, so it cannot see
when coupling capacitance is lumped asymmetrically onto one side of a resistive
net (whether on a port-less net or an off-axis port). For each mirrored terminal
pair `(t, t')` on resistive nets whose coupling pair `(A, B)` is covered by
`MirrorParasitics`, `ledare/signoff/symmetry/compare.rs` computes the
resistance-weighted effective resistance
`Σ_{a ∈ A} (C(a, B) / C_tot(A, B)) · R_eff(a, t)` via
`networks::weighted_resistances` (summing attachment capacitances, solver
distributions, and parallel-finger values in sorted order, so serialized
`SymmetryReport` bytes repeat exactly across runs on identical inputs and the
coupling-placement entries don't depend on the order of capacitor cards; the
order of resistor cards can still move them by rounding) and records it
alongside its mirror image in `SymmetryReport.coupling_placements`, tagged as
internal (`!ported`) or port (`ported`), without affecting `compared`,
`mismatches`, or pass/fail. `layout_reading::summary` prints the worst internal
and worst port differences, and the sign-off table and view expose the
diagnostic on its own `Coupling placement` line (`Family::COUPLING_PLACEMENT`,
rated `Rating::NOTE`, excluded from pass/fail counts, unlisted when empty) with
interactive layout places so asymmetric lumping stays visible on both port-less
nets and off-axis ports (proposals/done/frame_fill.md, step 21). *Rejected:*
gating on coupling placement immediately (ports stay lumped for now and carry
`0.03–2.5 Ω` off-axis pin differences, and port-less residuals on Magic's
asymmetrically simplified buses such as `folded_cascode` `bpc` and `double_tail`
`tail1` need calibration before setting a hard limit).

**Resistances between terminals come from a sparse factorization of the net's
network.** The symmetry test compares the effective resistance between two
terminals of a net's resistor network with that between their mirror images. It
took the pseudo-inverse of the network's whole Laplacian (`numpy.linalg.pinv`, a
singular value decomposition), whose time grows with the cube of the network's
nodes. Magic's extraction gives a resistor per contact, and the mirror bank's
(`blocks/mirror_bank`) on SKY130, with gates 8 µm long contacted along their
length and four rows of taps, has 10,172 resistors, 4,279 of them on its gate
net and 5,823 on vss: its symmetry test, a small one (60 s), took 689 s on a
loaded machine. The original implementation and benchmark used SciPy before
moving to faer. Now one node of the part of the network that the terminals are
in is grounded, which makes its Laplacian invertible, and a sparse LU
factorization (scipy's `splu`) gives the columns of its inverse G at the
terminals; the effective resistance between a and b is G[a, a] + G[b, b] - 2
G[a, b] (the grounded node's row and column of G are zero). It takes 1.0 s for
the same netlist, with the same verdict on its 410 parasitics. Every other
block's symmetry test, and `check_test` and `rows_check_test`, pass as before. A
test checks it against the pseudo-inverse on random networks, and against the
known resistances of a ladder of 20,000 rungs. *Rejected:* a larger size for the
test (it would still grow with the cube of the contacts: twice as many, eight
times as long); a dense solve of the grounded Laplacian (still cubic, and 128 MB
for a net of 4,000 nodes); merging resistors in parallel, as a contact array's,
before comparing (fewer nodes, but a pass over the netlist that the comparison
doesn't need, and long wires would still be many nodes).

The same factorization solves the electromigration check's mesh of a net's drawn
metal and matching's wiring. All three checks have moved to Rust
(proposals/done/layout_in_rust.md, Decided 8 and step 16), and factor with faer,
a crate from crates.io, through `//ledare/signoff/sparse`, the only crate that
names it. That crate factors each matrix as `P A Q = L U` with faer's simplicial
LU, on one thread, and without faer's default features (no rayon): its rows
pivoted by the largest magnitude of each column, its columns in the order that
SciPy's SuperLU gives them by default, COLAMD's, its dense rows and columns
those past SuperLU's cutoff, max(16, 10 √n), postordered by the column
elimination tree. A trial chose faer (step 16a), and its sparse Cholesky first,
since a grounded Laplacian is symmetric positive definite; the LU replaced it,
below. It recorded once, from the Python, every system that the
electromigration, symmetry and matching reports of every block give `splu`:
2,838 matrices that differ, 2,835 of them solved, with their right-hand sides
and SciPy's solutions (`record_systems.py`; 10 GB, so not kept in the tree).

- Electromigration: 2,430 systems, the largest 445,914 nodes and 2,536,392
  nonzeros.
- Matching: 105 systems, the largest 161,720 and 943,992.
- Symmetry: 303 systems, the largest 2,850 and 21,948.

Alone on one CPU, SciPy took 64.9 s for the 2,835, 0.73 s for the largest, and
650 MB at its peak; faer's simplicial Cholesky took 18.1 s, 0.30 s and 534 MB.
faer's figures are within 4.3e-9 of SciPy's, relative to each solution's largest
figure (four systems over 1e-9, all electromigration meshes), and each solve's
backward error is at most 3e-15, so the two differ by the meshes' conditioning
and not by a mistake of either. faer gives the same bits in repeated runs, on 1,
2, 4 and 7 of rayon's threads, and with the entries given in another order, on
every system. Its supernodal form gives other bits on all but 18 systems: it
multiplies dense blocks with kernels that faer chooses by the processor's
instruction sets as it runs, so it could change a figure from one machine to
another. The simplicial form has no such kernel, and on these matrices faer's
own heuristic chooses it anyway (the same bits on all 2,835). `sparse_test` pins
one mesh's solution to its bits, so a change of the crate that moves them fails
there first.

The LU replaced the Cholesky factor, as the ports' reviews found that its square
roots cost digits that SuperLU's divisions keep, on networks that the
extraction's grammar writes and Magic gives. With 1e6 ohms to the ground and
0.001001 on, SciPy's figures are 1.5e-9 from the exact ones, by fractions, and
the Cholesky factor's 2.3e-7; with 3.56671e12 and 0.00146892 ohms, 15.4 decades,
rounding leaves the Cholesky factor no positive pivot, where SciPy solved, and
so of a chain alternating 1e12 and 1e-12 siemens and of a negative conductance.
The LU solves each. Its arithmetic is scalar, so its bits are the same in every
run and on every machine, and `sparse_test` pins them.

**A network of positive conductances is solved where SciPy solved it.** A
structurally grounded network of positive, finite conductances is nonsingular,
so a pivot of exactly zero, or one whose reciprocal overflows (faer multiplies
by it, where SuperLU's triangular solve divides), is rounding's or the scale's,
not the network's. Where the LU meets one on such a matrix, a grounded Laplacian
of positive conductances, each off-diagonal entry negative and each diagonal one
at least its row's off-diagonal magnitudes but for an epsilon a term of
rounding, which the crate checks, the matrix is factored again equilibrated,
`D^-1/2 A D^-1/2` of D its diagonal, and its solutions scaled back:
`[1e-310] x = [1e-310]` and a grounded Laplacian at that scale are solved, as
SciPy solved them. Only where that attempt fails too is the matrix refused: as
singular where a pivot is exactly zero (`Error::Singular`, which the checks
raise as SciPy's `RuntimeError: Factor is exactly singular`), as not finite
where a pivot isn't, and as out of memory where an array of the factor doesn't
fit (`Error::OutOfMemory`, which the checks raise as a MemoryError), each apart.
The order of pivoting decides, on networks some 14 decades apart, which pivots
round to zero, and faer's, the first of equals, isn't SuperLU's, which prefers
the diagonal on a tie: so a port solves some networks where SciPy refused one
(46 of 4,000 two-resistor chains of 14.5 to 16.8 decades), a report where base
raised, from rounding alone, which is accepted as a departure.

On the corpus that the reviews measured, 4,318 ill-conditioned networks held
against their exact figures (by GMP) under the tolerance below:

| Family | Beyond the tolerance | Refused where SciPy solved | Solved where SciPy refused |
| -- | -- | -- | -- |
| 1e6/0.001001, the breakdown, the alternating chain, an indefinite network, a canceled self-loop, 11 ratios of 1e5 to 1e6, a weak ground | 0 | 0 | 0 |
| 4,000 two-resistor chains, 14.5 to 16.8 decades | 124 | 0 | 46 |
| 100 random networks, 1e12 beside 1e-12 ohms | 22 | 0 | 0 |
| 200 random networks, 1e-3 to 1e6 ohms | 0 | 0 | 0 |

Of the 146 beyond, SciPy's own figures are at least 1e-3 from the exact ones in
133, relative to the largest exact figure of the network's inverse, between 1e-7
and 1e-3 in 12, and within 1e-7 in one. Its cost, against the Cholesky factor's
and SciPy's:

| System, factor and solve, one thread | faer LU | faer Cholesky | SciPy |
| -- | -- | -- | -- |
| current_dac's vss, symmetry, 2,850 unknowns, 63 columns | 0.015 s, 11 MB | 0.005 s, 10 MB | 0.012-0.019 s, 56 MB |
| buck_stage's largest electromigration system, 445,914 unknowns, 8 columns | 0.73 s, 410 MB | 0.47-0.76 s, 334 MB | 0.55 s, 433 MB |
| A chain of 10^5 | 0.05 s, 58 MB | 0.03 s, 38 MB | 0.04 s, 102 MB |
| A grid of 316 by 316 | 1.35-1.45 s, 224 MB | 0.24 s, 99 MB | 0.35 s, 215 MB |

(The electromigration system's LU and SciPy the best of three each, at a load of
about 5 on 32 cores, where a loaded host gave the LU 1.4 s; the memory is each
process's peak, its reading of the matrix with it; the grid is synthetic.) Its
figures are within 4.8e-11 of SciPy's on the electromigration system, and
4.2e-12 on current_dac's, as the Cholesky factor's are, though not the same
bits: SuperLU's supernodes order the arithmetic otherwise. COLAMD with SuperLU's
cutoff orders a hub of 65,536 nodes, a star with a ring through its spokes, in 9
ms, where faer's default cutoff took 1.27 s. *Rejected:*

- The Cholesky factor with the LU only where it breaks down: it stays 2.3e-7
  from the exact figure where it doesn't.
- The Cholesky factor refined by a step of iterative refinement, with the LU
  where it breaks down: faster than SciPy, 0.38 s on the electromigration
  system, but beyond the tolerance on 1,463 of the networks.
- Equilibrating first, then the matrix as it is: beyond on 1,715.
- An LU of the crate's own, which divides where a reciprocal overflows and
  prefers the diagonal on a tie, as SuperLU does: beyond on 19, at the same
  cost, but a solver of Ledare's own, which Decided 08 of
  proposals/done/layout_in_rust.md rules out (the repo owner's choice).
- LDLᵀ, which no square root costs: a factor without pivoting, which isn't
  SuperLU's arithmetic either.
- faer's supernodal LU: its dense kernels are chosen by the processor as it
  runs, and could change a figure's bits from one machine to another.

What `//ledare/signoff/sparse` factors is the matrix's alone, not its form: the
lower triangle of its nonzeros, whether a caller gives it whole or as either
triangle, with stored zeros or without, since the ordering reads the pattern
that it is given and stored zeros above the diagonal had moved every bit of a
solution. Where both triangles give an entry nonzero, `lower` and `upper`, they
must satisfy `|lower - upper| <= 8 * f64::EPSILON * max(|lower|, |upper|)`, and
the lower one is kept; outside that bound the matrix is refused as not
symmetric; a mirror missing or stored as zero is absent, and the other entry is
kept. So whenever an input is accepted, its solution's bits are those of the
lower triangle that it keeps, given alone. 1,413 of the recorded matrices differ
across the diagonal, by at most 1.7 epsilons, from SciPy's sums of parallel
conductances in another order. Grounding is structural: `Factored::new` takes
the unknowns that the caller's assembly joined to a node held at 0 V, and
refuses a connected component of the matrix's off-diagonal pattern that holds
none of them, naming its lowest node, as such a piece is singular and rounding
could leave it a pivot and a meaningless solution, where SciPy's LU meets an
exact zero pivot and raises. No margin on the values can tell a ground from
rounding: parallel conductances summed in another order can make an ungrounded
row's diagonal exceed its off-diagonal sum, and a real ground of 2^-50 siemens
beside a unit edge falls under any margin wide enough to absorb that. So a
check's port passes its ground connections from its own assembly, which knows
which nodes it joined to ground, never from the matrix. The recorded systems
carry no such list, so the trial's harness named as ground the rows whose values
show a conductance to ground clearly above rounding: none was refused, and the
crate gave each the bits that faer's simplicial Cholesky gave it in the trial,
all 2,835. Its checks of the form and of ground take time: it solved them in
0.54 of SciPy's time under the same load (44 s against 81 s, 0.57 s against 0.69
s for the largest), against 0.28 for faer alone. SciPy itself gives other bits
for 662 of the systems when their right-hand sides are solved one at a time
rather than together, as the checks solve them. `Factored::workspace`,
`Factored::solve_one_with`, and `Factored::solve_column_with` expose a reusable
single-column scratch buffer (with checked padded dimensions before entering
faer and logical column indexing for `NotFinite` diagnostics) so callers with
many terminals can solve one right-hand side at a time without allocating a
dense `rows × columns` buffer or reallocating scratch per column, bit-for-bit
identical to `Factored::solve`. `em_network::solve::factor` assembles the
lower-triangle CSC matrix in a single edge pass using a flat fallibly-allocated
open-addressing table keyed by unique `(low, high)` pairs (aggregating parallel
edges in exact input order with temporary memory proportional to unique pairs
rather than edge multiplicity), scatters directly into the CSC arrays, and sorts
each column's unique rows in place with zero scratch memory instead of a
`Vec<BTreeMap<usize, f64>>`, keeping the exact bits and error precedence while
avoiding per-node heap allocations and infallible sort scratch.

**The tolerance that a port starts from:** a figure from a sparse solve is held
within 1e-7 of its group's reference, or no farther from the exact figure than
base's is, where:

- A group is the figures of one kind from one solve's system: the currents of
  one net's mesh at one condition, the resistances of one matched group, the
  potentials of one network.

- The reference is the largest absolute value among base's figures in the group,
  the Python's that the port replaces.

- A base figure that is exactly zero is held to exactly zero, unless a port
  shows it to be base's rounding, and then it is held to the tolerance like any
  other:

  - **Rounding** is shown by one renumbering of base's own system under which
    base gives a figure that isn't zero, its seed stated: each matrix that
    SciPy's `splu` factors in base's run, its rows and columns and the
    right-hand sides permuted alike and the solution permuted back, by the next
    permutation of `numpy.random.default_rng(seed).permutation(n)`, one
    generator for the run. On double_tail's sky130A layout, the same wiring's
    M7/M8 spread was exactly 0 at base; base's matching report so renumbered by
    seed 0 gives 1.3119605230468188e-13 %, the port 1.3e-13 %, and of seeds 0 to
    5 only seed 2 gives 0.
  - **By construction** is shown by the structure: a network that carries
    nothing, a member at the node, identical paths; such a zero is held to
    exactly zero.
  - A zero shown neither way is held to exactly zero.

  *Rejected:* snapping a small figure to zero (it would move base's tiny figures
  that aren't zero out of the tolerance); repeating SuperLU's elimination order
  (no solver short of SuperLU's own bits does); a zero that survives every
  renumbering (no port can try them all).

- The exact figure is the network's, by Python's fractions, which a port's probe
  computes on small networks where base's own error passes 1e-7: an
  ill-conditioned network, where no solver short of SuperLU's own bits agrees
  with base more closely than base agrees with the exact figure.

The 1e-7 is about 23 times the largest difference that the trial measured, but
that was on the solution vectors, each node's potential. A figure that a check
derives from them may lose more to cancellation: a current from the difference
of two potentials, or a resistance from G[a, a] + G[b, b] - 2 G[a, b]. So each
check's port measures its own derived figures against base, on every block, and
states the largest difference that it found and the bound that it holds them to:
this one, or a tighter or looser one where its figures call for it, as Open
question 2 of the proposal leaves the tolerance to the port. Every finding, pass
or fail, must be the same, and no difference lets one change
(proposals/done/layout_in_rust.md, Decided 8). The comparison is of the figures
as numbers, not of the reports' text, which prints more digits than the
tolerance.

*Rejected by the original trial* (their numbers from the same systems, six
trials at once, against SciPy's under the same load), which chose the Cholesky
factor that the LU later replaced, above:

- faer's LU: 0.91 of SciPy's time alone, 729 MB, as deterministic; the trial
  judged that the matrices need no pivoting, and its LU took three times the
  Cholesky's time. The ports' reviews then took it, for its accuracy.
- faer's supernodal Cholesky: its dispatched kernels.
- rsparse (a CSparse port): its Cholesky took 0.92 of SciPy's time and its LU
  1.14, and both give other bits when the entries come in another order, which
  every caller would have to fix.
- sprs-ldl: 1.14 of SciPy's time with reverse Cuthill-McKee, its only pure-Rust
  ordering, and it panics on a 1-by-1 system (15 of the symmetry check's).
- nalgebra-sparse: its Cholesky orders nothing, 29 times SciPy's time on the
  systems up to 20,000 nodes, and too slow to finish the 446 above them.
- sparse21: 250 times SciPy's time on the 239 systems that it finished before it
  was stopped, as it factors again for each right-hand side.
- Crates that wrap UMFPACK, MUMPS or SuiteSparse: they aren't pure Rust.
- A solver of Ledare's own: the repo owner's choice (Decided 8).

**The symmetry test compares the members of matched groups, by their wiring at
the block's operating point.** For each matched group of MOSFETs in the block's
own module, the symmetry test compares its members by the electrical properties
that the group declares (proposals/done/matching.md, "From the extracted
parasitics"; `moderate_match` asks for the same drops by default, and
`precise_match` for the same coupling too;
[intents.md](../../intents.md#matching-helpers-and-overrides)), also in a block
without pairs, where it used to compare nothing (the current mirror). It
compares two members on each net that they share, every member's gate or one of
every member's source and drain. The same drops (`WIRING_DROP_MATCH`): each
member's mean, over its fingers in the extracted netlist, of the potential of
its terminal on the net, with every device's current at the block's operating
point (above) flowing into the net at its terminals and out at the net's pin,
which stands in for where a parent connects it (a net without a pin has currents
that add up to zero, so any node will do). Two members of n_a and n_b unit
fingers may differ by sigma * sqrt((1 / n_a + 1 / n_b) / 2) / 10, a tenth of the
random spread of their gate voltages' difference, where sigma is that of two
unit fingers, each diode-connected and fed the members' current per finger, over
100 Monte Carlo samples of mismatch at the nominal condition, its lower 95 %
bound (0.90 times the estimate), so that a high draw doesn't loosen the limit
(specs.md, "A statistic of Monte Carlo samples is checked by its one-sided 95 %
confidence bound"): an offset a tenth of the random one widens the offset's
spread by half a percent. The drops compare members that are each other's mirror
image too. The net that they share is then its own image, whose pin the pairs
leave out, as it is on one side where a parent connects it; so the pairs compare
at most the resistances between the members' terminals and other devices' on it,
never the members' drops to the pin, where the current that a mirror load's
sources draw from the supply comes in. With 300 ohms to one of an OTA load's
sources and 3 to the other, the pairs find nothing, and the drops find the
sources 3 mV apart at 10 µA. The same coupling (`EQUAL_COUPLING_PER_UNIT`): each
member's drain's capacitance to the net per unit finger, within the
capacitances' 0.01 fF plus 1 %, the members whose drains are on one net as one
element, per finger of them all (below, "The symmetry test tells the cards of
MOSFETs in parallel apart by ..."); a member whose drain is on a net that the
members share is left out, as a diode's is, on the gates' net, whose capacitance
is every member's gate's; and two members that are each other's mirror image are
left to the pairs where a `ParasiticSymmetry` intent has them compare the
capacitances between their drains' nets and the net, within the same tolerance,
unless the mirrored pairs give one of those nets no image (`x` and `out` of an
OTA). Groups of resistors and capacitors are compared by rules of their own
(below, "The symmetry test compares a group of resistors or capacitors ...");
groups of instances are reported as not compared, and the test fails on each
unless the block lists it (below, "A matched group that the symmetry test
doesn't compare fails it unless the block lists the group, ..."). The drops
aren't computed without an operating point, or with the members off at it, below
1 nA a finger, where no current sets them: the test then fails unless the
target's exceptions file names `drops` in `unchecked`, where its spec declares
no DC state, or lists the group under `drops` in `known_violation`, where its
members are off (see "The symmetry test reads `symmetry` and `drops`, ..."
below, and "A spec's typical DC state is where the symmetry test takes the
drops" in specs.md). The report lists every group, with each rule's number of
comparisons, the worst of them and those over their limits, and sweeps count, in
their `sym` column, the rules that groups fall short of (`1 short`) and those
that a block leaves unchecked (`1 unchecked`), and show `-` where nothing was
compared. With the groups that the blocks' authors would declare (step 4 of the
proposal is theirs), it gives the proposal's measurements on both PDKs: the
current mirror's members' sources 4.3 and 58 µV apart at 5 µA a finger
(GF180MCU, SKY130), within 317 and 293 µV, two units being 5.18 and 4.78 mV
apart at one sigma; the mirror bank's reference's sources 10.4 and 21.4 µV above
`outc`'s, within 74.6 and 76.3 µV, and `outd`'s gates 6.0 and 2.3 µV above the
reference's; and its outputs' drains 0.282, 0.281, 0.317 and 0.391 fF per finger
to `ibias` on GF180MCU, 0.596, 0.595, 0.619 and 0.598 fF on SKY130, which fall
short of the same coupling, as their capacitances to `vss` per finger do (0.76
to 0.28 fF on GF180MCU, as `outd`'s 16 fingers have little more wiring than
`outa`'s 4). The groups of mirror images that the proposal assumes are far
within the drops' limits: the OTA's load's sources 0.06 and 1.6 µV apart on
`vdd` (24.1 and 30.9 µV since its pin is a strap on M3's side), within 170 and
215 µV, and its input pair's 0.13 and 0.53 µV on the tail; the preamplifier's,
the folded cascode's and the mirror bank's unit outputs' at most 0.14 µV, and
the low-offset OTA's but its load's sources on SKY130, 8.5 µV apart within 37.8
µV, as its picture's `vdd` pin was on one side. The same coupling finds one of
them short where the mirrored pairs give a drain's net no image: the folded
cascode's load M9, M10, its drains 0.482 and 0.154 fF per finger to its gates'
net `x`. With groups, the test took seconds on GF180MCU and up to about 80 s on
SKY130 (2 to 13 s, and 29 to 78 s, for the two mirrors on a shared machine),
most of it the Monte Carlo, one for each unit and current per finger, which its
pool simulates now; its report action reads the pool, and its test the report.
*Rejected:* a limit in ohms, as the pairs' 1 ohm plus 2 % (a pair's mirror
images can be wired alike, so that a difference beyond the extraction's
asymmetry is a layout to fix, but a ratioed group's members can't be: the
current mirror's 11.1 ohms on SKY130 would fail at 55 µV, a fiftieth of its
members' random offset, and a group at 1 mA a finger would pass at 1 mV);
leaving the drops of members that are each other's mirror image to the pairs
(they never compare those members' drops to the pin, so an OTA load's sources
could be any distance from the supply's pin; what they do compare, the
resistances to the other terminals, is part of the drops, so a difference there
may be reported by both, each under its own limit); another reference than the
pin for such members, such as a point on the axis (the extracted netlist has no
coordinates, the pin is what a parent connects, and today's pins put the members
within 1.6 µV of each other); comparing a placed block's groups again in its
parent's test, with the parent's wiring (the block's own test compares them,
with its pins standing in for the parent's connections, and no block places one
with groups of MOSFETs yet); comparing a member's terminals on a net whichever
they are (a cross-coupled latch's drain against its partner's gate says nothing
about how they match); leaving a diode out of its gates' net only (on the
sources' net, its drain's capacitance is that of every member's gate: 18.5 fF
per finger in the mirror bank on GF180MCU, against its outputs' 0.28 to 0.76
fF); a mismatch coefficient per device cell in the PDK's descriptor instead of
the Monte Carlo (the spread of a gate voltage depends on the bias as well as on
the device); the extracted netlist's operating point (no easier to read, and the
random spread that the drops are held against is the schematic's); a test of
their own for the groups' parasitics (the symmetry test has the extracted
netlist, the networks and their factorization).

**The symmetry test compares a group of resistors or capacitors by the share of
each member's voltage that its wiring takes, and a capacitor's coupling per
unit, each to a tenth of two units' spread, which a Monte Carlo of two units
gives, dealing Ledare's estimates of a mismatch.** It answers GF180MCU's MP.6,
"Metal connection width and lengths to each identical node of the matched pair
shall be similar", and MP.12, "Identical DC bias at all identical device nodes",
for passives (G29 of proposals/done/pdk_rules.md), by the group's intents, as a
transistor group's (`WIRING_DROP_MATCH`, `EQUAL_COUPLING_PER_UNIT`). The same
drops: of each member, (p_a - p_b) / (V_a - V_b) at the typical DC state, V its
ends' nets' voltages and p its ends' mean potentials over its units in the
extracted netlist, with every device's current flowing as for a transistor
group; on a net with a pin, from the pin; on one without, from the mean of what
else connects to it, as a pin stands in for what a parent connects, so that a
gate that a divider's junction biases is where its bias is measured; and only on
a net of nothing but the group's ends, from the mean of those, so that the wire
between two units in series is half each's. Two consumers on a net without a
pin, on opposite sides of the wire between the units, can still hide each one's
bias error in their mean, as two connections to a pin can. Members of n_a and
n_b units may differ by sigma * sqrt((1 / n_a + 1 / n_b) / 2) / 10, sigma the
lower 95 % bound of two units' relative difference over 100 samples: a divider's
legs are then off by a tenth of their random error, which widens it by half a
percent, as a transistor group's offset. A member whose ends are less than 1 mV
apart is off, as a transistor group below 1 nA a finger. The same coupling: per
unit, each electrical element's end that the members don't share, to the net
that they share, an element the members on the same two nets, a member alone
where no other is on its two nets (below, "The symmetry test's coupling of a
group of resistors or capacitors compares its electrical elements, ...");
capacitors within a tenth of two units' spread in farads, as that capacitance is
in parallel with them and adds to a bit's weight; resistors within the
capacitances' 0.01 fF plus 1 %, as a transistor's drain's, since their mismatch
is of resistance. The units: of the members' cell and size, of multiplier 1, a
resistor's value by its current at 1 V, a capacitor's by a 1 V AC source's
current at 1 MHz (`passive_bench` in signoff/measure/transform.rs), planned by
the comparison as a transistor unit is (below) and simulated in the
calibration's pool, without a DC state where a capacitor's coupling alone asks;
their samples deal Ledare's estimates as the spec checks' do, by what the block
takes of them (its extraction's file of a mismatch, `--taken-estimates`), and
the report names what the spread rests on, "with Ledare's estimated resistor
mismatch" (GF180MCU's poly_high) or "with the `mim` mismatch that Ledare reads
from the PDK's documented matching"; units whose samples don't spread, as where
a block declines the estimate, leave the rule unchecked, saying so. Two elements
whose members are each other's mirror images, one each, as two members are, are
left to the pairs only where the pairs' tolerance, of their whole capacitances,
holds them as close per unit as the coupling's limit, which is stricter for
capacitors of many units: else a `ParasiticSymmetry` intent could make a group
pass that falls short. A group with no net that every member is on, as
capacitors in series, or that is one element, has no coupling to compare, and
asks for no units. The blocks' READMEs give what it measures of them: the
voltage dividers and the resistor-load preamplifier meet it, and the CDAC falls
short of the coupling on both PDKs, which its exceptions file lists, its drops
unchecked, as its spec declares no DC state. *Rejected:* a transistor group's
comparison as it is, the members' potentials on the nets that they share (a
divider's three units share no net, so it would compare nothing); comparing the
nodes' potentials (a chain's are apart by design; MP.12's identical nodes are a
pair's, and what a passive's value sees is its voltage); a net without a pin
taken from its first node, as a transistor group's (one unit of two in series
would take the whole wire between them); a net without a pin taken from the mean
of the group's ends wherever it has no pin (a divider whose junction biases a
gate, with 100 ohms from one unit to the gate and 1 from there to the other,
would pass with the gate's bias 2.5 mV off, as each unit took half the wire); a
coefficient read from the descriptor (SKY130's models alone hold theirs, and
res_high_po's draws its heads' too); a limit in ohms or volts (a member's error
is its wiring's share, whatever its voltage); a capacitor's coupling within the
capacitances' tolerance (a ratioed array's bits can't be wired alike unit for
unit, and the tolerance says nothing of what the coupling does to a weight); the
units without Ledare's estimates (GF180MCU's poly_high would have no spread, and
no limit); a check of their own for passives (the symmetry test has the
networks, the calibration and the listing).

**The symmetry test's coupling of a group of resistors or capacitors compares
its electrical elements, the members on the same two nets, per unit of all their
units, and leaves the coupling unchecked where another device of their kind is
on an element's nets outside the group (decided by the user on 2026-12-16, for
the plan of parallel passives in sign-off, PR 3).** What the coupling measures
is the extracted wiring capacitance between two nets, one figure, which no
extraction divides among the devices between them: it is in parallel with a
DAC's bit and shifts its weight once. So on each net that every member is on,
the members whose other ends are on one net, not itself one that every member is
on, are one element, whatever each one's way round, a MIM's plate order among
it, or a resistor's body, in the order that the group's members first meet them;
its units are their multipliers summed (groups.rs's `Element`, `elements`,
`passive_coupling`). Each two elements of a net are compared as two members
were, by the capacitance between their nets over their units, within the same
limits, a capacitor's of the summed units; never the members of one element with
each other. A member alone is its own element, so a group without members in
parallel compares as before, and a bit split into members compares as the bit
unsplit, its figures the same bit for bit. Each side of a comparison is its
members, in the order of their names (groups.rs's `Side`), from which the report
derives what it records: the side's label, a member's name or an element's of
several members in braces, `{C7_0+C7_2}`, joined as a group's name joins them,
which no reference can be (`signoff_items::element`, which the sign-off table
reads too); and, where either side is an element of several, both sides' members
(`MemberComparison.member_devices` and `other_devices`), so that a comparison of
two members keeps its bytes. The sign-off table refuses a report whose sides
aren't two of the group's members, or, of a group's coupling, two of its
elements, at least one of several, each its members in the group's order
(`GroupParasitics.members`) and named by them, each member once; it places a
comparison of two elements by a place for each one's members, of roles `element`
and `other element`, with the one net that they share, and its gate holds the
places to exactly the two sides and the net that the comparison's detail names,
matched whole against the template that writes the detail
(`layout_reading::names_sides`, `describe`'s), each side in the group's order,
and the elements' shape to the coupling alone; nobody reads devices out of a
label. No listing names an element: a shortfall, or the coupling unchecked, is
the whole group's rule, `C6+C7_0+C7_2: equal_coupling_per_unit`, and the
exceptions extraction refuses a label in braces, as no reference holds one. The
group must hold the whole element on each net that it compares: a device of the
flat schematic of the members' kind, a resistor or a capacitor, outside the
group, on an element's two nets either way round, whatever its cell, size or
body, of the top module or of a placed block by its path
(`net_names::schematic_devices_with_paths`, the walk that the drops' attribution
reads too), leaves the coupling unchecked (`ParasiticRule.not_checked`), naming
the nets, those devices and the element's members, before the units' spread is
asked for, so that the planner asks for none; the group's drops stand. Another
kind of device on the nets, a device on one of them, or a tied-end dummy adds no
units of the kind, and its wiring is in the total as any load's. A group that is
one element has nothing to compare: its rule compares nothing, with no reason,
asks for no units and needs no listing, and the test's summary and the table say
so ("nothing to compare, no net that the members share has two elements"), as of
members that share no net; every other rule that compares nothing keeps its
words, a MOSFET group's "0 compared, 0 left to the mirrored pairs" in the table.
Two elements are left to the pairs as two members are, where the pairs'
tolerance holds them as close per unit as the limit and the mirror images of
one's members are the other's members, one each, and where the pairs compare the
two capacitances, by their own selection (`compare::compared_capacitances`),
which also asks for a card of either pair in the extracted netlist and honours
the intents' exclusions; two members keep the condition that they had, an intent
that asks for the comparison (`Context::covered`). The nets' images are their
devices' (`symmetry::partial`). A group of MOSFETs compares its elements so too
(below, "The symmetry test tells the cards of MOSFETs in parallel apart by
..."). A group is compared whatever its members' parallels: its coupling reads
the capacitances between nets, which cards in parallel leave whole, and its
drops each member's own cards (below, "The symmetry test's drops of a group of
resistors or capacitors read each member's own cards, ..."). *Rejected:* each
member's coupling per unit of its own (one figure over each member's units, each
member's reading the whole capacitance, so a bit split 1 and 3 reads 4 and 4/3
times the bit's); dividing the capacitance among the members equally or by area
(it assumes the equality to be checked, and no point of a device divides a
wire's capacitance); plate order telling elements apart for the coupling (two
elements would read one capacitance, which has no direction; plate order still
tells cards apart where the drops and extraction need it); comparing a partial
element's members alone (the outside device's units are in the capacitance, so
its denominator would be wrong) or counting the outside device's units into the
element (it would compare what the group doesn't declare; a separate group that
holds the whole element compares it); a listing of an element of its own, or its
label as a key (it names what no schematic declares, and the group's rule
already accepts its shortfall); a label and device lists kept apart in the
comparison (they could disagree, and the table's place with the words); one
place of both elements' members (the gate couldn't tell the sides apart to hold
them to the detail); an element left to the pairs by an intent alone, as two
members are (two elements without a card of either pair would count as covered
where the pairs compared nothing); finding an element's devices in its label (a
label is for people).

**The symmetry test's drops attribute each extracted card of parallel PDK
resistors or capacitors to its own schematic device's simulated operating-point
current rather than splitting a combined parallel current equally across unlike
cards.** At the typical DC operating point, the calibration simulates each
schematic device's terminal currents separately (`held_devices`). Parallel
resistors or capacitors on the same flat nets (`A+B` in `net_names::matched`)
may differ in size or, for capacitors, in plate order (`top` vs `bottom`);
giving every extracted card an equal share of the combined current shifts the
wiring drops seen by any other matched group sharing that net whenever the
members carry unequal DC currents: parallel resistors of different sizes, or
parallel `gf180mcuD` MIM capacitors of different plate areas, whose model has a
DC leakage conductance proportional to plate area (`sky130A`'s MIM has no DC
path). `ledare/signoff/symmetry/allocation.rs` (`allocate_cards`, read by
`groups::compare_groups`, of each extracted passive's whole-nanometre size on
the extraction's typed result, `Device.size`, which the extraction measured in
its own unit of length, a `sky130A` fixed-width resistor's width its class's,
and which the symmetry report's action gives its program as `--extraction`, and
the calibration's planner and readings take of the block's extraction, since
step 6.2 of proposals/done/pdk_packages.md: netlists_and_simulation.md, "Code
that reads an extracted netlist reads its typed result, ...") scopes this
attribution to PDK resistors and PDK capacitors: a MOSFET in parallel takes its
own current by its fingers (below, "The symmetry test tells the cards of MOSFETs
in parallel apart by ..."), and diodes, whose parallels nothing records, keep an
equal share of their pool's. For parallel passives (`A+B`), `allocate_cards`
seeds validation from the schematic's parallel passive groups on the flat nets
(using the same pool keys as `net_names::matched`), partitions each group's
schematic members into sub-pools by whole-nanometer `(width, length)` and, for
capacitors, ordered flat `(top, bottom)` plate nets, verifies that each
sub-pool's extracted card count equals the sum of its members' schematic
multipliers (as `ledare/spec/dut/places/places.rs` does), and injects each
sub-pool's own simulated operating-point current across its own extracted cards
with direct `amperes / copies` division, preserving bit-identical reports for
uniform-unit layouts. Dimensions are required for parallel passive sets (`A+B`),
whatever the schematic's sizes (unsized cards are accepted only for a singleton
passive card or for all-unsized cards of a single schematic passive; until step
6.2 they were accepted, too, for parallel passives of uniform or unset sizes
where the report was given no unit of length, which #178 closed by requiring
`--simulation`, and a report given no typed result now refuses them as unsized).
Unattributable or missing passives (cards without a size, of a netlist without a
typed result, or whose parameters gave the extraction none of at least 1 nm, on
parallel passives; mixed sized and unsized cards on any multi-card passive;
cards whose size or plate order matches no schematic sub-pool; a parallel
sub-pool whose extracted card count disagrees with the sum of its members'
schematic multipliers; a schematic parallel passive group with zero extracted
cards; or multiple cards of a single schematic passive whose extracted sizes
differ) are refused via `MirrorError` when drops solve a net they sit on, rather
than guessed with a simplified model or silently dropped. *Rejected:* equal
shares across all extracted cards of an `A+B` passive group, as before (wrong
drops whenever parallel resistors or leaking MIM capacitors carry unequal DC
currents); model-based splitting (such as `W/L` conductance or `W*L` area
weights) across unequal cards of one device or across parallel members (ignores
resistor end and contact resistance, diode perimeter and tunnelling terms, and
MOSFET short-channel behavior, bakes PDK-specific model assumptions into the
check, and discards each member's simulated operating-point current); omitting
the sub-pool card-count check against schematic multipliers or seeding
validation only from matched extracted cards (silently mis-scales shares if
extraction drops or merges a parallel unit, or drops the group's entire current
if all of its cards are missing); modifying `ledare/circuit/net_names.rs` to
carry card geometry (its crate is linked by extraction, which would rerun every
block's extraction); silent fallback to equal shares on missing or mismatched
card sizes (hides attribution bugs as plausible drops); and pooling passives in
parallel through the remaining sign-off checks at the same time (left for later
by the user's decision of 2026-12-05 in `proposals/done/parallel_passives.md`).

**The symmetry test's drops of a group of resistors or capacitors read each
member's own cards, which the drawing's units tell apart where they are in
parallel, while each card still takes an equal share of its pool's current
(decided by the user on 2026-12-16, for the plan of parallel passives in
sign-off, PR 5).** A card joined to several devices, `A+B`, says which devices
are in parallel on its nets, not whose it is, and a member's drops are of its
own terminals: read as the pool's, two members' means would agree by
construction, and read by the joined name, a member would have none. So each
extracted card has an owner (allocation.rs's `Owner`), found once and shared by
every group: the one member of its sub-pool, where the electrical split above,
by size and a capacitor's plate order, leaves one, a different size's neighbour
and a back-to-back capacitor among them, with no point needed; else, in a
sub-pool of several, the member of the one unit of the whole drawing that holds
the card's point, Magic's corner of it (`Extraction.passives`), a unit that must
be of one of the sub-pool's members, by their paths in the schematic: a point
that two units hold, whatever their devices, or that a unit of another device
holds, contradicts (`placed_passives::Drawn::holding`, "The extraction keeps a
point of each passive, ..."; `owners`). Every card of such a sub-pool, an
outsider's among them, is told before any is: each unit is one card's, and each
member has as many cards and as many drawn units as its multiplier. A card's
terminal takes its owner's own label on that pin, so that a member wired the
other way round reads its own ends. The current is the pool's, as before: each
card takes an equal share of its sub-pool's summed terminal currents, and the
electromigration check, matching's shared inlets and Monte Carlo dealing are
unchanged. The drops (`passive_drops`) take each member's mean over the
terminals of the cards that it owns and compare every pair of members by the
shares of their voltages, as before; on a net without a pin they refer the
potentials to the mean of every terminal but the group's own ends, outsiders'
ends and bodies among it. Whose each card is depends on the extraction, the
cells and the DC state alone, so the comparison finds it before it asks for the
units' spread, and the planner asks for what the report reads
(`Context::unowned`): every card on the group's ends' nets whose sub-pool holds
a member has its owner, and each member whose cards all have their owners has as
many as its multiplier, C6's beside a split bit's too, whatever another pool's
evidence lacks. A sub-pool that holds no member needs no owners, as it adds only
currents and outside terminals.

Evidence that is missing leaves the drops alone unchecked
(`ParasiticRule.not_checked`), saying what is missing: a card without a point,
cells not given, or a member's cell drawn before the record, which records no
unit, or drawn elsewhere, whose units are then unknown, so that a point in no
unit may be one of them. The test fails unless the block lists the group under
`drops` ("The symmetry test reads `symmetry` and `drops`, ..."), the drops'
opt-out being refused where the spec declares a DC state, and the sign-off table
rates the accepted line Unsupported (`passed_rating`). The coupling is compared
whatever the drops' evidence. Evidence that contradicts itself is a MirrorError,
of the group, naming the sub-pool's members, the card, its point, the units and
the counts that disagree: a card's name borne twice or given several points, a
point in several units or in another device's, two points in one unit, where
every member's cell records its units a point in no unit, a member of a cell
that records its units drawing other than its multiplier of them, a member whose
cards all have their owners with other than its multiplier of them, or a card's
terminal without its owner's pin. Every contradiction that the evidence at hand
shows, anywhere on the group's nets, is refused before missing evidence is
accepted: a record that lacks a unit is refused though the card that the unit
would hold has no point either, or a member is drawn in a cell that records
none. A report's comparisons read one flat schematic, which the pairs find first
where the circuit has them and the groups read after them
(`compare::Schematic`): the mirror images, one walk with its paths
(`net_names::schematic_devices_with_paths`), the flat nets that
`net_names::flat_nets_of` gathers of it and of the top module, as
`net_names::flat_nets` does, the cards' candidates by their keys, which the
attribution's zero-card pools read too, the extracted cards matched once, the
attribution's devices, their paths and the coupling's index of passives. The
drops are DC: a capacitor group's are the wiring's share of its bias at the
typical DC state, its plates' leakage and other devices' currents on the same
wires, never settling or switching, and a DAC that declares no DC state keeps
the drops' opt-out, `precise_match` asking for them as before. The split DAC
bit's fixture, C7_0 and C7_2 in parallel beside C6, nine units each over three
tiles, compares three members' drops and the two bits' coupling, with no listing
(ledare/tests/tiled_array_test's `split_dac`). *Rejected:* the drops' guard kept
for passives in parallel (a split bit could only be listed); zipping cards and
devices sorted by name, the nearest unit to a point, a card dealt to two owners
in fractions, or the last owner inferred from the others (guesses that measure
the wrong member without saying so); each card's current redistributed by its
owner or by nominal dimensions (the pool's current is what the extraction can
attribute; matching and electromigration share it so); a point required of a
card whose sub-pool is one member's, or of a pool that adds only currents, or
for the coupling (refusals without a question to answer); a group left not
compared, or the coupling unchecked, where the drops' evidence is missing (the
rest of the group is measured); a contradiction listed as missing evidence (a
listing would hide a broken extraction or drawing); a second lookup of points or
a second walk of the schematic beside the attribution's; the accepted line rated
Not OK (nothing measured falls short).

**The symmetry test tells the cards of MOSFETs in parallel apart by the fingers
recognised in the cells, for the current that each takes, a group's drops and
the pairs' resistances, and compares their coupling as one element's.** Until
then it pooled the cards of MOSFETs of one cell on the same nets: each took an
equal share of their summed current, which was wrong of devices that differ, for
any group on the net; a matched group that held one wasn't compared; and the
pairs joined their names, so that the paths from each of two halves in parallel
to a device on the axis fell into one comparison, its own mirror image, and an
imbalance between the halves went unseen, even where `parasitic_symmetry` asks
for it.

A card is owned by the device of the recognised finger whose channel holds the
card's point (`Extraction.points`), a dummy's finger by none (allocation.rs's
`transistors` and `Owner`). The fingers are the recognition's (`tree_fingers`),
not the cells' raw records: they have been held to the drawing, name their
dummies, and cover cells that record nothing. They are looked up as the
passives' units are (`placed_passives::Drawn::of_fingers`), and the same
function tells both kinds of card apart and finds what contradicts (`owners`). A
pool is the MOSFETs of one cell on the same four nets, a placed block's among
them, and the dummies that the cells report on them, so that a device whose nets
a dummy shares, though the schematic has it alone there, takes its whole current
with its own cards. The fingers are recognised only where the flat schematic has
such a pool: every other MOSFET owns its cards by its nets, with no point asked
for, and its report is what it was.

- **Current.** A card takes its owner's current over the owner's fingers times
  its multiplier, to which the pool's cards are held, a card a finger; a dummy's
  takes none, and is no terminal of the comparisons, as a dummy on nets of its
  own never was.
- **Drops.** Each member's mean is of its own cards. A net's potentials need the
  current of every card on it, so a group's drops, of MOSFETs or of passives,
  need the owner of every card of MOSFETs in parallel on the group's nets, a
  member or not. Where a point or the cells are missing, they are unchecked,
  saying why, as the passives' are, before the spread is asked for
  (`Context::unowned`). Evidence that contradicts itself is a MirrorError, the
  recognition's own refusal among it, other than a card a finger, and a MOSFET
  in parallel with another, of its cell or not, without any card.
- **Coupling.** On a net that the members share, those whose drains are on one
  net are one element, whose capacitance is per finger of them all, as a
  passive's is per unit ("The symmetry test's coupling of a group of resistors
  or capacitors compares its electrical elements, ..."), and needs no owners. A
  MOSFET outside the group on the gate, source and drain of a member of a
  compared element, whatever its cell, leaves the coupling unchecked; one on the
  element's two nets alone, as a precharge beside a latch, is a load, as it was.
  A group of one element has nothing to compare and needs no listing. The
  fingers are summed in 128 bits, as a member's times its multiplier may pass 32
  and a group's sum 64.
- **The pairs' resistances.** A terminal is its card's owner's, so two halves in
  parallel are two devices, each other's images, and a device's own fingers one
  group as before. They have no unchecked outcome and run without any matched
  group: where an intent asks for the resistances on a net and a card of MOSFETs
  in parallel on it has no owner, whatever the reason, the check fails, naming
  it. The coupling-placement diagnostic leaves such a card out.

*Rejected:* the joined names where evidence is missing (the comparison would be
skipped, and pass); points and cells asked of every net (fixtures of text, and a
MOSFET alone on its nets, need none); a MOSFET's equal share kept (the drops of
any group on the net were wrong); passives' terminals named by their owners in
the pairs too (their reports would change, and nobody asked for it yet); each
member's coupling per finger of its own (one capacitance would count as each
one's); every MOSFET on an element's two nets counted as in parallel with it
(its gate is another, so it is a load on the drain, and a latch's precharge
devices would go unchecked).

**The symmetry check reads the cells that its extraction was extracted from, and
binds its pool to them; its drops tell passives in parallel apart by them.** A
joined card `A+B` says which devices are parallel, not whose card is whose; the
cells' record of each strip and top plate does (layout_library.md, "A cell
records each strip and each top plate that it draws, ..."). A block's symmetry
pool's rounds, its readings and its report take the cells that its layout action
drew (`LedareLayoutInfo.cells`, `--cells`), of the layout whose extraction
`extraction_result` holds them to; a fixture's extraction, of no cells, takes
none, and none is found beside a file by its name. Each program reads them once
with the extraction into the comparisons' input (allocation.rs's `Evidence`):
the passives' sizes, as before; every point that the extraction gives of a
card's name, in its order, a name given twice keeping both
(`Extraction.passives`, and `Extraction.points` of the transistors); the cells
themselves, whose fingers are recognised only where MOSFETs in parallel ask
(above, "The symmetry test tells the cards of MOSFETs in parallel apart by
..."); and the cells' units, walked once through their composed placements
(model/placed_passives.rs's `Drawn`), each with its placement and its place in
its cell's record, and each placement with whether its cell records any unit,
which tells a cell drawn before the record, or of no passive row, from a record
that lacks a unit. Cells of another top cell or PDK, cells that don't read, a
unit placed past 64 bits and cells without an extraction are refused, a
ValueError naming the layout's cells, as the matching check refuses its library.
The comparisons take the input in place of the sizes alone: they read the sizes,
and, where a group's drops need the cards of passives in parallel told apart,
their points and the units that hold them (above, "The symmetry test's drops of
a group of resistors or capacitors read each member's own cards, ..."). The
units are those in which the block under test's annotation looks a card's point
up (`Drawn::holding`; layout_library.md, the same entry); the symmetry check
links neither the annotation nor Python.

The cells' SHA-256 binds a block's symmetry pool (`PoolIdentity.cells_sha256`)
and its calibration's plan, as the last of `identity_digest`'s components, so
that an edit of the cells is another pool, whose readings refuse a plan or a
batch of the cells before it; a pool of no cells, a fixture's, is bound as
before, and its plans and recordings are the same bytes. The digest is of the
whole file: a unit that no comparison reads changes it too, as no second
selector of the units that the comparison reads stands beside the comparison
("The symmetry calibration is planned by the group comparison itself, ..."). The
cells can change what the comparison asks and finds of the same circuit and
extraction: where a group's drops read passives or MOSFETs in parallel, the
cells' units and fingers tell their cards apart, so that, without the cells or
with others, the drops can be left unchecked and their unit not asked for, or be
measured, or be refused (above, "The symmetry test's drops of a group of
resistors or capacitors read each member's own cards, ..."); the eligibility of
the drops, the requests, the decks, the samples, the readings and the report can
so differ. An edit of a block's cells reruns its symmetry planning, readings and
report, where the plan's identity changed. The points are Magic's, with their
limits ("The extraction keeps a point of each passive, ..."): a MIM capacitor's
card may have no point or another unit's corner, which no lookup can tell.

*Rejected:* the cells' bytes whole in the pool's identity (its digest encodes
the message again, the library with it); a selector of the units that the
comparison reads, to keep an unrelated edit of the cells from rerunning the pool
(a second selector beside the comparison); a walk of the cells of the symmetry
check's own beside the annotation's (two readers of one record that could
drift); the annotation's `Pool.placed` as the symmetry check's input (it
collapses a missing point, one of no unit, of several and of another pool's to
`""`, where a reader of sign-off must say which).

**The symmetry calibration is planned by the group comparison itself, the
check's own, which its planner links and asks in one pass, and reduced only from
complete populations.** Which units and currents per finger need a sigma
(above), and which units of resistors and capacitors a spread, is found by the
crate `signoff_symmetry`'s comparison of the matched groups, which the pool's
planner, signoff/symmetry:plan, links (`report::plan_calibrations`), at the
operating point's currents: one call collects every request that the comparison
makes of the calibration, each once, in the order that it asks them, each
answered with a placeholder (the crate's calibration.rs, `Collecting`;
ledare/signoff/measure's symmetry_plan.rs, proposals/done/measurement_api.md,
step 7). Which requests the comparison makes never depends on a placeholder's
spread: its own rules choose them, as each rule's entry states them, of a group
of MOSFETs the members off at the operating point (above, "The symmetry test
compares the members of matched groups, ...") and the owners of the cards of
MOSFETs in parallel on its nets ("The symmetry test tells the cards of MOSFETs
in parallel apart by ..."), of a group of resistors or capacitors the members
whose ends are under 1 mV apart at the DC state ("The symmetry test compares a
group of resistors or capacitors ..."), the owners of their cards, which the
extraction's points and the layout's cells give or leave missing ("The symmetry
test's drops of a group of resistors or capacitors read each member's own cards,
..."), and the coupling's elements and the devices outside them ("The symmetry
test's coupling of a group of resistors or capacitors compares its electrical
elements, ..."); so the planner asks what the report's comparison, the same
crate's, will ask, there being one comparison. The planner refuses what the
groups' comparison refuses, and no more: the symmetry intents' refusal and the
pairs' comparison's, which the report makes before the groups', are the
report's, so that of a drain cut from its pin the pool simulates the spread that
the groups ask for and the report says why the pairs can't be compared
(symmetry_plan_tests.rs's `what_the_pairs_refuse_is_the_reports`). An edit of
the crate reruns every block's symmetry planning, which writes the same requests
where the edit leaves them. The readings' program, signoff/symmetry:read, checks
that the plan is bound to this PDK, circuit and extracted netlist, and of a
block its cells, and that every sample of every request is there, once, before
computing each sigma from all of them in sample order (symmetry_readings.rs's
`reduce`). *Rejected:* a second group selector (it can drift from the
comparison); combining partial deviations or omitting samples (changes the
limits); the comparison in Python (signoff/symmetry/mirror.py's
`compare_groups`, the planner's until 16j's symmetry groups' second MR: two
implementations of one thing, which only a gate run by hand held alike); the
check's program run by a Python planner, its comparison alone (`--plan`), its
calibration asked request by request of Python's callbacks, as the planner was
until step 7 (a process for each request, seven on the folded cascode on
gf180mcuD, 75 ms of its stage's 1.3 s, and a planner that imported the block's
code); a test that holds a Python copy to the crate (a copy kept to be held);
the whole report at planning (the pairs' refusals fail the planning, where the
report said why).

**A symmetry calibration's populations are reduced by original sample index,
whatever order their sessions simulated in; the calibration schedules no
sessions of its own.** The readings' program reduces each unit's population in
sample order, 1 to the number of samples, from the complete sessions that hold
them (symmetry_readings.rs's `reduce`, in ledare/signoff/measure), each sample's
difference recorded by its own index, so that each sigma, a floating-point
reduction, has the same bits whoever simulated the sessions and in whatever
order: the pool's solver actions, or, in a test of the planners and readers, the
loop of a pool's stages in process, which simulates a calibration's stage as it
does any stage, each session once (netlists_and_simulation.md, "A pool's stages
run in process through one loop, ..."). The Python's in-process calibration,
which started a population's sessions before its siblings only when parallel and
the population fit the simulator's cache, went at step 8 of
proposals/done/measurement_api.md, as nothing ran it once the pool's planner and
the in-process sweep's calibration were the Rust programs. *Rejected:* reducing
in submission order (changes floating-point reductions); a scheduling of the
calibration's own in process beside the loop of a pool's stages (two schedulers
of one pool's sessions, one of which a sweep would leave, which a cache's
eviction made sample by sample: on one worker, 520 samples simulated 520 times
instead of 65 in the 64-entry cache unless it kept the process's order).

**Symmetry calibration uses fixed chunks of at least 32 seeds where the PDK
batches Monte Carlo, preserving unbatched simulation and larger PDK chunks.**
The diode-connected MOSFET pairs and passive unit benches spend most of their
time loading models, so their short analyses amortize that loading over more
seeds than ordinary benches do. The calibration's planner resolves each sample's
session, its seeds, and gives them to the deck compilation in the sample's
condition (`Condition.session_seeds`; `session_size` and `session_seeds` in
ledare/signoff/measure/symmetry_plan.rs): `max(32, monte_carlo_session)` seeds
where the PDK's session is more than one seed, else one, the complete chunk that
holds the sample, which the readings' reduction reads it from. Each requested
sample retains its seed, device mismatch, dimensions and position in the
complete reduction; unused final seeds are simulated but never included. Fixed
chunks let shorter later populations reuse cached prefixes
(symmetry_plan_tests.rs's
`fewer_samples_reuse_the_larger_populations_sessions`). The PDK's ordinary
session size still governs other benches, whose analyses may be much longer, and
a spec's calls, which leave `session_seeds` unset (specs.md, "A condition
crosses as every field of `Condition` ..."). *Rejected:* increasing it for every
simulation (wastes long analyses on unused final seeds); chunks chosen by
population length (changes request keys and prevents prefix reuse); independent
policies for planning and simulation (can split a session across actions or
reject valid samples); a subclass of the condition whose session size the
simulator read, as the Python calibration had (`_session_size`; the deck
compilation reads a condition's fields, which cross as data); reducing fewer
samples (weakens calibration).

**The symmetry test reads `symmetry` and `drops`, the drops a check of their
own, which a target whose spec declares no DC state names in `unchecked`.** In
the form of every check's listing ("A check's accepted shortfalls and opt-outs
live in the target's exceptions file; ..."), a target lists under `symmetry` in
its exceptions file a parasitic that differs from its mirror image's, as the
report names it, `capacitance between M1.d and vss` or
`resistance on vss between M1.s and the pin`, and a group's parasitic rules but
the drops, `M1+M2: equal_coupling_per_unit`, by the whole group where its
shortfall is of an electrical element, never by the element's label,
`{C7_0+C7_2}` (above, "The symmetry test's coupling of a group of resistors or
capacitors compares its electrical elements, ..."), and a group that it doesn't
compare, alone, `M1+M2` (below, "A matched group that the symmetry test doesn't
compare fails it unless the block lists the group, ..."); and under `drops` a
group whose drops fall short, or aren't measured as its members are off at the
typical DC state or as evidence that tells its members' cards apart is missing,
`M1+M2`; a group by its members in any order (`M6+M5` is `M5+M6`, M9 before
M10). The drops are a check of their own, as they alone read a DC state, which a
spec may refuse: where a group asks for them and the spec declares no DC state,
or the block has no spec, the target names `drops` in `unchecked`, once, for
every group and PDK. The test requires it there, and refuses it where the spec
declares a DC state, or no group asks for the drops, so that it can't go stale,
and reports `wiring_drop_match: unchecked: <why>`; no group's drops are listed
then. Its limit: the opt-out is the target's, the same on every PDK, while
whether a group asks for the drops is decided by each PDK's schematic, so a
block whose groups asked for them on one PDK only could never pass, the test
requiring the opt-out on one PDK and refusing it on the other. No block's groups
differ so; one that did would need the refusal where no group asks given up, or
an opt-out by PDK, which `unchecked` isn't, by the user's decision
(proposals/done/signoff.md, "Exceptions and opt-outs"). It holds the opt-out to
what the report records of the spec, its typical state (`typical_state`) or why
it declares none (`no_operating_point`), which the readings record from the
spec's class and the report's program writes, as it derives from it why the
drops go unchecked, so the test needs none of the block's code. The test fails,
naming each item as its exceptions file takes it, so that an author copies it:
on a parasitic that differs and isn't listed; on a listed one within its limit,
or named by its mirror image, by which the report doesn't name their comparison,
or that names nothing compared; on a group's rule that falls short, or isn't
checked, unlisted; and on a listed one that the group meets, that its intents
don't ask for, of a group that isn't compared (of instances), that the block
doesn't have, or of a placed block's group (`X1/M1+M2`), which its own block's
test compares, or a geometric rule, the matching test's, whose failure says to
list it there. Where it refuses the opt-out because the spec declares a DC
state, it judges the drops measured there too. A listing tags no test manual, so
the block's other parasitics, groups and rules stay checked. The extraction
action (`name_exceptions_extract`) fails on an item in neither of its check's
forms; on a placed block's group under `symmetry` or `drops`, which compare the
block's own groups; and on the same drops under `symmetry` or `matching`, or the
same coupling under `matching`, naming the check that takes it
(`ledare/exceptions/`). `ledare/tests/known_failure_test`'s `mismatched` block,
a precise pair whose halves, side by side, couple their drains unalike to the
source that they share, lists the same coupling under `symmetry` and its four
geometric shortfalls under `matching`, and names the drops in `unchecked`, as
its spec declares no DC state: its symmetry test passes by them, and
`reports_test` checks that it fails without the opt-out, with the group's drops
listed in its place, or with a misspelt parasitic. `check_test` runs the action
and the test on a spec that declares a DC state, which refuses the opt-out, and
on one that refuses DC states, which requires it. *Rejected:*
`known_asymmetries`' form, by PDK only, with the test tagged manual (a block
that accepts a shortfall would leave its other parasitics unchecked for as long
as it keeps it); the drops listed by group and PDK, as `known_mismatches` listed
`same drops` (one fact of the spec repeated for each group and PDK, which the
test couldn't tell from members that are off; decided by the user,
proposals/done/signoff.md, "Exceptions and opt-outs"); a test of the drops' own,
`name_<pdk>_drops` (the symmetry check's report holds them, with the networks
that compute them, and one test reads several checks); the opt-out judged by the
rules' `not_checked` reasons (the test would parse the action's words to tell a
refusal from members that are off); the opt-out required wherever the spec
declares no DC state (the inverter, the buffer and the RC filter, whose groups
ask for no drops, would name a check that reads nothing); the opt-out accepted
where no group asks for the drops (it would go stale when a block's groups are
lowered to minimal); a group's rules under one key for both tests, as
`known_mismatches` had them (a key names a check, as a line of the sign-off
table does, and each test can then tell a misspelt rule from the other's).

**A matched group that the symmetry test doesn't compare fails it unless the
block lists the group, alone, under `symmetry`, with why (decided by the user on
2026-12-16, for the plan of parallel passives in sign-off, PR 1).** A group
whose report leaves it not compared, for any reason that
`GroupParasitics.not_checked` gives (a group of instances, or of parts that the
test compares none of, as diodes), fails the test unless the target's exceptions
file lists it as a `known_violation` under `symmetry`, by its members alone,
`M1+M2`. The test reads the field itself, not its words, and judges each such
group once, in the report's order, saying why the group isn't compared and how
to list it (`layout_reading::group_problems`). A listing names the members in
any order, each once, two or more, of the block's own module: the exceptions
extraction refuses a repeated member and a placed block's group
(`ledare/exceptions/items.rs`), and the test, as of a rule's listing, names a
placed group's listing as its own block's to list. The test keys a group, of the
report and of the listing alike, and of a rule, the drops and a group alone
alike, by its name, its members in the order of their names' letters and numbers
and, of names that number alike, as `M7` and `M007`, of their bytes, so that
every order of the same members has one name; it refuses a group listed twice.
One function orders a group's members in each language,
`circuit_names::in_order` in Rust, which the report's producer, the matching
test's and the symmetry test's names and the circuit's placed groups call, and
`matching_rules.group_name` in Python. It is scoped by PDK and target as every
entry, and has a reason and no bound, as every `symmetry` entry. A listing is
stale, and fails the test, where the report compares the group, where the group
has no electrical intents (which the check never compares, with no reason, and
needs no listing), or where the block has no such group. It accepts the omission
alone: a rule's shortfall is still listed by the rule,
`M1+M2: equal_coupling_per_unit`, and a rule's listing of a group not compared
still fails, "which isn't checked: <why>". The test marks the group's `known` in
the report that it writes, empty in the action's, as it marks a rule's
(`Mark::Group`), and its summary gives the block's reason beside why the group
isn't compared. The sign-off table runs the same judge and accepts the group's
own item on the Symmetry line as it accepts a rule's, by the entry of its name
(`accepted_as` where the block lists the members in another order), and says the
acceptance beside the group left out. It rates a Symmetry line that passes by
what its items say that the block accepts (`passed_rating`): Not OK where the
block accepts a shortfall that the check measured, a parasitic or a group's rule
that it compared; else Unsupported where it accepts what the check didn't
measure, a group alone or a rule that it left unchecked, as two units that don't
spread leave a capacitor group's coupling; else OK, as nothing falls short and
nothing is left out. An accepted omission is so one rating whether a group or
one of its rules is left out, and a measured shortfall another. The Drops line
keeps its own words of the group, and is rated by the same `passed_rating` where
it passes with groups that ask for the drops, so that drops left unchecked and
listed are Unsupported, as drops whose members' cards no point tells apart ("The
symmetry test's drops of a group of resistors or capacitors read each member's
own cards, ..."), and listed drops that fall short Not OK. The gate allows a
group's own item an acceptance only there, of a group not compared, with no
bound, holds each group not compared to an acceptance that names it, as a rule
not measured, also on a line that compared nothing, and recomputes the rating of
a line that passes by the same `passed_rating`, of a Drops line too where it
accepts an item, refusing any other. A sweep's `sym` column counts rules alone,
so a block whose only group isn't compared still shows `-`. Before this, a block
passed with a matched group that the check couldn't compare, as a DAC bit split
into two devices in parallel, which only its summary named; a listing records
that the block's author accepts it. A group of passives that asks for the
coupling alone is compared since PR 3 of the plan, by its electrical elements
(above), and one that asks for the drops since PR 5, by its members' own cards,
as is a group of MOSFETs with members in parallel (above, "The symmetry test
tells the cards of MOSFETs in parallel apart by ..."), and a listing of any of
them alone is then stale. No block's own group was left out: their symmetry
tests pass unchanged. The matching test's unchecked groups, the absence of
mirrored pairs, a rule left unchecked, the nets that the pairs give no image and
the drops' opt-out keep their own policies. *Rejected:* a key of the group's
members beside its name (two identities of one group in one listing, which a
rule's and a group's entries would read apart); `group_name` keeping members
that number alike in the order that it finds them (`M7+M007` and `M007+M7` would
be two groups); an omission judged by counting the group's comparisons (a pair's
coupling left to the mirrored pairs compares nothing, on purpose) or by matching
its reason's words (a new reason would pass silently); the reason's words as the
listing's key (rewording the report would stale every listing); a listing by
rule of a group not compared (it reached no rule), or a second listing under
`drops` for drops that it never measured; a check or an `unchecked` opt-out of
its own (the omission is a group's, by PDK, and an opt-out names a check for
every group); a display label of the group's electrical elements as a key; the
accepted omission rated OK (a reader would take it for a check that passed) or
Not OK (nothing measured falls short, and "unchecked should not result in a 'Not
OK' rating"); the same requirement of the matching test's unchecked groups now
(its groups can be a placed block's, and it needs a census of its own).

## The matching test

**A cell's transistor fingers are recognised from its shapes, and the cell's
record of them, which says whose each is, is held to those shapes.** The checks
of matched groups (proposals/done/matching.md) measure fingers: where each
member's are, which way their current flows, how much diffusion is beyond them,
which wells are near. `fingers.py` finds every MOSFET finger of a finished cell
and of the cells placed in it from what `cell.proto` says: a `diff` shape
without a net is a channel, the `poly` that crosses it, past it on two opposite
sides, is its gate and says which way it runs, and the `diff` shapes that touch
its other two sides are its source and drain. Its device is the MOSFET of the
cell's module that the cell's record gives the channel (layout_library.md, "A
cell records each finger that its rows draw, ..."), as the nets of MOSFETs in
parallel, and of dummies of two classes on `vss`, are all of theirs. With each
finger come the side its source is on (left or right of a gate along y, below or
above one along x; none for a device whose source and drain are one net), the
run of diffusion it is in (diffusion as wide as the channel, joined along its
length, which gives its SA and SB), whether it is in an n-well, and the pieces
of the n-wells' outline within 20 µm, nearest first. A placed block's fingers
are found among its own cell's shapes, with its module's nets, and named by
their path (`X1/M1`); their diffusion and wells are anyone's, as a parent's
shapes beside a block's rows change them. The rows' own dummies
(proposals/done/matching.md's step 6) are reported by the layout, and taken as
such.

The record says what the drawing code meant and the shapes what it drew, and a
check needs the two to agree. So in a cell that records any finger, each channel
takes the entry at exactly its rectangle, once, and is held to it: its gate's
net and its two diffusion nets, either way round, are the device's, it is of the
device's finger width and length, the implant over it is of the device's
polarity, and the markers over it are those of the device's class and of no
other, of the PDK's `mos_classes`. An entry of no name is a dummy's, the one of
the cell's dummies of all of those. An entry that no channel takes and a channel
without one are errors, as is each difference, naming the channel, the entry and
what differs, and no finger falls back to its nets, as no passive's unit does. A
channel off its device's size is Ledare's own fault, as a row draws each channel
exactly as its device is, and its error says so. A device or a dummy with other
than its fingers times its multiplier is an error too: the matching rules would
otherwise measure members with fingers missing.

The markers are read, and not a class in the record, so every caller of the
recognition gives it the PDK's MOSFET classes, in Rust (`fingers::Classes`) and
in Python (`fingers.fingers`'s `rules`): a caller without them doesn't build or
type check, where a default would read every class as one. Both readers of a
cell's shapes keep the classes' marker layers. The rule is one, `fingers.rs`'s
`CellLookup::recognise`, which the rows' record of a placed block's matched
gates reads too (rows/matched.rs).

A cell that records no finger, which Python builds by hand in a test or which
was drawn before the record, is read by its nets. A channel whose gate and nets
are no device's, or two devices' of its polarity (parallel devices on the same
nets, whatever their cell; LVS merges those of one cell and length), is then an
error. Candidates of two polarities on the same nets are told apart by the
implant over the channel, which the channel's own drawing draws
(layout_library.md, "A layout flattens each subcell ..."). No layout of a block
reaches this, as its transistors all come from rows.

Two devices alike whose fingers the record swapped couldn't be seen by any of
this, as the circuit is the same, though a named terminal's reading, a break, a
Monte Carlo unit and a matching measurement would each be of the wrong half. So
`ledare/tests/parallel_mosfets_test` holds the record, the extraction's cards
and the Monte Carlo units of layouts with parallel MOSFETs at coordinates
written in it. Its tests check, on `testing`'s pictures and its 400 random
pictures on each PDK (`testing.random_pictures`), placed as native placement
places them (`testing.placed`), and on `rows_check_test`'s layouts, that each
device has the fingers that the rows drew, with their sources where the rows'
flips put them and their runs of diffusion where the rows share it or leave a
gap, each run ending as far beyond its outer gates as the rows draw it; or, of a
cell without a record where two devices are on the same nets, that the error
names them. They also check transistors drawn with shapes, gates both ways, and
blocks placed mirrored and turned by quarters, and beside a parent's diffusion
and wells. *Rejected:* the rows engine's own account of what it drew
(`DrawnRows`, `Layout.drawn`), or the cell's record, unchecked, which would
trust the code that the checks check, and miss transistors drawn with shapes and
what a parent draws over or beside its blocks; parallel devices refused before
the layout is drawn, or in the schematic (devices of two sizes or classes would
have no way to be written, and a block without a layout simulates them well);
finding each finger's gate and nets among the shapes of every cell at once, with
nets named as in the top cell, as `finish` checks connections (a finger's device
is its own module's, which its own cell's nets name); telling parallel devices
apart by order (a guess that would put a ratio's fingers in the wrong member
without saying so), or by size or cell alone (two alike would stay refused); the
n-wells' rectangles for their outline (a well drawn as several rectangles has
edges inside it that are none).

**Every pinned layout golden test recognises its layouts' fingers.**
`block_golden` runs `fingers` on each layout that it reads or draws, the blocks
it places included: block_golden.rs, by `tree_fingers`, on the cells that the
block's layout actions drew, with their circuit and the PDK's descriptor, in its
own golden test (when opted in via `layout_golden`), and block_golden.py on the
size variants that `framework_tests`' tests of them draw, which hands what it
found to block_golden.rs to report. Independent of `layout_golden`, `signoff`
(`ledare/toolbox/signoff/program/program.rs`) recognises fingers across the cell
hierarchy and both supported PDKs surface recognition failures through their
tap-distance checks (`matching` and `electromigration` also run `tree_fingers`
when those checks inspect devices, though matching can skip recognition when a
block declares no checked groups and electromigration returns early when a
target has no DC state or activity). Opting out of `layout_golden` omits the
golden hash comparison and `block_golden.rs`'s consistency check comparing the
layout action's `Drawing` cells and bounding box against its `Library`. It
fails, naming the entries, if they aren't the schematic's; the entries are
pinned as before. `--update` writes the golden file all the same, and names
those entries without failing, so that `golden_update` goes on to the other
files; the test fails until they are fixed. So the recognition that the matching
test relies on is tried on every pinned layout, and on the stick-diagram and
procedural layouts at sizes that change the fingers' parity and widths, where
the matching test (below) measures only the layouts of the block's parameters.
Every block and variant passes. *Rejected:* a test per block for the fingers
alone (a target in every block's package, which the matching test would
replace); the rows engine's test pictures only (blocks place blocks, put
passives beside rows and draw rows that no test picture has); `--update` failing
for fingers that aren't the schematic's too (`golden_update` would stop at the
first such block, and leave the later blocks' files as they were).

**A layout's matched groups are measured by a check per block and PDK, from the
drawn cell.** Its action, `:<block>_<pdk>_matching_report`
(`ledare/signoff/matching/matching_report.rs`), reads the cells that the block's
layout action drew (`--cells`), as the golden test reads its Drawing, and the
circuit beside them, checking that the cells are its module's, so it needs no
extraction and takes about a second, however long the layout takes to draw
(specs.md, "Area, power and delay"); a block's other layout is a variant's,
whose layout action draws it (blocks.md, "A block is its schematic, bench and
spec, ..."). Its test, `:<block>_<pdk>_matching`, reads the report. It
recognises the cell's fingers (`fingers.py`); and measures each group of
transistors of the block's module by the geometric properties that it declares,
with the tolerances of proposals/done/matching.md, each rule by its intent's
word ("The matching and symmetry checks name a group's rule by its intent word,
...", below): `unit_devices`, `gate_direction` and `proximity` (the minimal
preset's); `current_direction`, `interdigitation`, `end_dummies`,
`equal_diffusion_lengths`, `equal_metal_coverage`, `no_mim_above`,
`non_minimum_size`, where the PDK states its figure, and `equal_wiring`
(moderate's too); `common_centroid`, `equal_second_moments`,
`compact_placement`, `equal_well_edges` and `no_unrelated_conductors` (precise's
too). Its `MatchingReport` (`signoff/matching/matching_report.proto`) has each
rule's value, limit and verdict, what was measured in words, and, as a label
only, the highest preset that each group meets (`custom` for another set that it
meets); the test prints the rules that fall short. Groups of resistors and
capacitors are measured by their strips and plates ("A group of resistors or of
capacitors is measured by the same rules, ..."); groups of instances are listed
as not checked until they have rules of their own. On today's blocks, with the
groups that proposals/done/matching.md assumed added to their modules by a
scratch probe, the test gives the verdicts of the proposal's probe on all 94
groups and PDKs that it measures, and its numbers, in 1 to 85 ms per layout: the
current mirror's diffusion lengths 66.5 and 68.1 % apart (GF180MCU, SKY130), the
low-offset OTA's quads' centroids 0 µm apart and its plain pair's 20.2 and 84.5
µm, the mirror bank's bank 29.7 % apart on diffusion lengths, the folded
cascode's input pair, in the rows engine's layout that it then had, 14.7 % of
its gate area under other nets' columns. Where the proposal left a choice open:
no unrelated conductors counts other nets' conductors on every layer at once, as
one over a gate couples to it whatever its layer (the probe took the worst
layer, which on today's blocks gives the same numbers, all of it being on `m3`),
and names each member that has any with the nets over or under it, as a pair's
halves under different nets couple to them unalike; the conductors are every one
that can lie over or under a unit: SKY130's local interconnect, `li`, its wiring
layer below `m1`, then `m1` to `m5`, MIM capacitors' top plates, a sheet of
metal that a capacitor array can put over transistors, and poly, diffusion and
taps of a net (G4 of proposals/done/pdk_rules.md; "A precise group asks for no
unrelated conductors, ..." below); a dummy, which compactness lets into a
group's array, is a MOSFET whose source and drain are one net and whose gate is
on its bulk, as the mirror bank's `MD` was, or one that the layout reports, as
the rows' own dummies are since proposals/done/matching.md's step 6; the
well-edge sum is averaged over each channel at 5 × 5 points; and centroids
within 10 nm of each other are interdigitated whatever the group's extent, so
that a group in one row passes along y. A value is in its rule's own terms:
micrometres for distances, percent of a mean or of the gate area, a fraction of
the group's extent for interdigitation, a number of fingers for dummies and gate
direction. A sweep's `match` column counts the rules that the groups fall short
of, but a placed block's own shortfalls (`inner`), which its own test reports
(sweeps.md; reading_tests/counts.rs). The report names each group's members as
the sign-off table's places name devices, a placed block's by its path, "X1/M1"
(`MatchingGroup.members`), so that the sign-off view shows a group's findings on
the layout (the owner's decision of 2026-11-28): a finding lights the group, not
the fingers that break its rule, which the report doesn't say. *Rejected:*
measuring the size variants too (their golden tests recognise their fingers
already, and a block lists its shortfalls for its parameters); the rows' account
of what they drew, or failing the layout for rows that fall short
(proposals/done/matching.md's "Rejected"); a test target per rule (thirteen per
block and PDK for what one report says); the worst layer for no unrelated
conductors (other nets' `m3` over half a gate and `m4` over the other half would
pass); the routing metals alone (`li` over a gate is as near it as `m1`, and a
MIM plate covers more of it than a wire does).

**For groups of three or more members whose centroids stand more than 10 nm
apart, `common_centroid` and `interdigitation` append each member's signed
offset from the group's area-weighted centroid along the rule's reported axis to
`detail`.** Without member names in `detail`, a multi-member group (such as a
10-bit tiled CDAC) shows only the worst spread along x or y and leaves the
author to reconstruct every member's centroid from drawn places by hand. Both
rules gate the breakdown on the same 10 nm threshold (`CENTROID_NM`, i.e.
`common_centroid` failing and `interdigitation` non-zero) and share
`matching_measures.rs`'s `centroid_offsets`, which computes each member's offset
in exact integer arithmetic (`BigInt`) so origin translation cancels and
centered members format as `0` without rounding noise, e.g.
`centroids 24 um apart along x: C6 0, C7_0 -18 and C7_2 +6 um from the group's centroid`.
Two-member groups and groups within 10 nm keep their short text: unlike
`equal_second_moments`, whose per-member squared distances are informative even
for a pair, a pair's centroid spread already names the only two members, so
centroids follow `proximity`'s two-vs-three-or-more split and keep pair reports
concise. Offsets are signed along the measuring cell's axes; when a parent
inherits such a detail from a verified child placed mirrored or turned 180° (as
well as turned a quarter), `reuse::axes_of` appends `(axes of <frame>)` so the
signs are never misread in the parent's orientation. Because `detail` is opaque
text in `MatchingEvidence`, no proto or evidence format change is needed, and
both the matching test summary and the sign-off table surface the breakdown
automatically. *Rejected:* naming only the two furthest-apart members (breaks
down on ties and hides which member is the outlier in a ratioed array, where the
area-weighted group centroid sits on the symmetric bulk); adding rule-specific
centroid fields to `MatchingRule` (`MatchingRule` stays rule-agnostic apart from
`crossings`, which waiver checking reads programmatically); reporting absolute
cell coordinates (`common_centroid` and `interdigitation` are inherited from
verified child blocks whose cell origin and orientation differ from their
parent's); and reporting both `(dx, dy)` per member (doubles line width for
every group, including 1D rows whose cross-axis offsets are all 0).

**The matching check's measures find a cell's shapes, fingers and units near a
rectangle by a tree of each list's boxes, built at the query that pays for it,
and find what a scan of the list finds, in the list's order.** `Measured`
(`matching_measures.rs`) keeps a `static_bvh::LazyRectBvh` of each of its lists:
each layer's metal and conductors under it, the sources' and drains' diffusion,
the contacts, the fingers' channels, and each kind's resistor strips or
capacitor plates. A list is scanned until its queries pay for a tree, by the
threshold that the electromigration check's drawn layers use
(`min_queries_for_tree`: 32 rectangles at least, and `max(4 ceil(log2 n), 20)`
queries). A tree holds each rectangle's box, its edges put in order, and a query
gives, in the list's order and each once, the rectangles whose boxes meet the
query's, sharing area, an edge or a corner. Each relation that a rule asks of
such a query holds only of such rectangles: overlapping, or abutting a channel
(`on_side`). The rule then makes its own test of each, as it did of every
rectangle of the list. A rule therefore measures the same values, details,
parts, crossings and errors to the bit, whichever way the list is read.

- The same metal, no MIM above and no unrelated conductors read, for each unit's
  rectangle, the shapes that overlap it, rather than every shape over the
  group's bounding box. A shape that overlaps no unit clips to nothing, so
  `_covered`'s union of each rectangle is the same. No unrelated conductors
  splits each rectangle's other nets' shapes by their drawing once, for its
  crossings, rather than scanning the group's shapes again for each drawing.
- The same contact positions finds the diffusion that meets each channel and the
  contacts that overlap each of its source's or drain's rectangles. It counts a
  contact once however many of the rectangles it overlaps, as the scan, which
  asked of each contact whether any rectangle held it, did.
- A group of transistors' end dummies finds the channels that overlap the
  group's diffusion. A group of resistors' or capacitors' end dummies finds the
  nearest unit facing each unit beyond each side by its kind's tree. A subtree
  is passed over only where its least gap is past the nearest found, so that of
  units as near, the first in the cell's order is found, as the scan found it.
  The group's widest own gap, where no member faces another, still scans the
  group's own units.

`Scan` picks the trees that pay (the check's), a scan of every list (`Linear`)
or a tree of every list from its first query (`Indexed`).
`matching_measures_tests.rs` holds the three alike on seeded cells. Those cells
have rectangles on each other's edges, repeated, touching at corners and with
their edges out of order. Two more tests hold the scan's answers for a contact
on both halves of a split source, and for the first of two units as near beside
one. Every block's and framework test's matching report (483 reports) was the
same to the byte before and after. `mim_array_scaling_test`'s benchmark measures
a flat cell of the 1,024-unit MIM array, matched transistor pairs of 8 fingers a
member, and unmatched transistors. With `MATCHING_BENCHMARK_BASE` it holds
another build's report to the byte. On 2026-12-17, with 32 pairs and 8,000
transistors (its default), the program took 0.13 s against the scans' 0.14 s.
With 128 pairs and 32,000 transistors it took 0.63 s against 1.06 s, and with
256 pairs and 64,000 transistors 2.29 s against 3.66 s. Its peak RSS was 180,
353 and 540 MiB, at most 14 MiB more than the scans'. Measured with 256 pairs,
what is left is mostly reading the cell, the report's lookups of each group's
module devices, and the compactness's scan of every finger and unit for each
group.

*Rejected:* building every tree when the cell is read (most lists of a small
cell are asked a few times, and a scan answers them sooner); a channel box grown
by 1 nm to find the diffusion beside it (boxes that share an edge already meet);
sorted bands per axis for a unit's facing neighbour (a second structure for one
rule, where the kind's tree serves); and a tree for the compactness. Its test is
whether a unit's centre lies in the group's box, in floats. That test is linear
in the cell for each group, and a box bound on it holds past `2^53` nm only with
care.

**A placed block's groups are measured in the parent, and a shortfall is the
block's only where the block's own test checks the cell placed.** A parent's
wires run over the blocks it places, and its diffusion, transistors and wells
can come beside them; and a cell can be placed that no matching test of a
block's, drawing only its targets' parameters, sees: of the parent's own code
(an array's unit cell), or in a sweep's variant, at sizes that no target
declares (the buffer with its second stage wider). So the matching test also
measures the groups of every block placed in the cell, by their geometric
properties, named by the instance's path as `Cell.flat` gives it (`X1/M1+M2`,
`X1/X3/M1+M2`), with their nets as the parent names them. A rule that such a
group falls short of is the placed block's (`inner`), and not counted, only if
the cell of the parent's instance that holds the group, one level down (X1's for
`X1/X3/M1+M2`), is one that its block's own matching test checks, and the group
falls short of the rule there, by itself, by as much: no quantity that the
verdict depends on is larger in the parent beyond rounding (the value; each
layer's spread for the same metal, each member's share for no unrelated
conductors, the other devices' fingers in the array for compactness, the
members' contacts' count apart beside the spread for the same contact positions,
each shared net's spread for the same wiring). That test reports it then, and
the parent's exceptions file can't list it. A shortfall that the parent's shapes
add to, or of a cell that no test of its own draws, counts against the parent,
which lists it if it is on purpose. So a level of a hierarchy reports what its
own shapes and sizes add, and what no other test sees. A rule that the parent
can't change, of a group in a cell one level down that its block's own test
checks, isn't measured in the parent: it is the child's own measurement as it
stands, its value, verdict, parts and detail, a shortfall the child's
(proposals/done/hierarchical_matching.md, steps 3 and 4). Those are the same
wiring, the members' wiring to their own block's ports ("A matched group from
moderate up asks for the same wiring, ...", below), and the eight rules of the
child's drawing alone: the unit devices, the gate and current directions, the
proximity, the interdigitation, the non-minimum size, the common centroid and
the second moments. The rest, which a parent's metal, wells and devices near the
block change, are measured again where something of the parent's reaches them,
and compared with the child's measurement, and are otherwise the child's
measurement as they are of the rules that the parent can't change ("A parent
measures a rule of a placed block's group again only where its surroundings
reach it, ...", below): the same metal, no MIM above, no unrelated conductors,
the well edges, the same well and the compactness, and a passive group's end
dummies, along the axes of the group's frame, the cell whose axes the child's
own measurement measured them along; a transistor group's diffusion lengths,
contact positions and end dummies, which a parent's diffusion joined to the
block's anywhere changes, where the parent places the cell ("A placed block's
group is measured along the axes of the cell whose own test measured it, ...",
below). Which rules are inherited, and what reaches the rest, is
matching_check's reuse.rs's (`Reuse`, `Reach`), an answer for each geometric
property and kind of device by an exhaustive match on `MatchGroup.Geometry`, so
that a new rule can't be inherited by default. To know which cells blocks' own
tests check, each matching action gets the tested indices of the block's target
and of the targets below it, at any depth, each of which names the cell that its
target's layout action drew at its target's parameters by its fingerprint, the
cells that its own layout action placed (layout_library.md, "A placed block's
cell is the one that its own layout drew, ..."; "A matching report knows which
cells blocks' own tests check from a tested index of each target, ...", below):
a direct placement is the cell that a block's own test checks where its cell, by
name and fingerprint, is the drawn cell of one of the target's effective direct
children, drawing no block. What that cell falls short of by itself is the
child's own measurement of it, its matching evidence, given to the action, or
made again in the parent's process where a direct caller gives none, once per
cell and coverage however often it is placed ("A parent compares a placed
block's groups with the block's own matching evidence, ...", below). It decides
whose a shortfall is one level down only: it finds the cells that blocks' own
tests check at any depth only for the next entry's check, that a cell of another
block's code is one of them. So a child's tested cell placed inside a cell of
the parent's own code, as inside a unit cell that places a block, has its
shortfalls charged to the parent, as the cell one level down is no test's;
comparing with the nearest cell further down that is a test's stays rejected,
below. A test places a block of two transistors drawn side by side twice, as the
cell its own test checks, with an `m4` wire over one member of the first: that
group falls short of the same metal and of no unrelated conductors in the
parent, and both fall short of four rules by themselves, which are their
block's; a wire over a member that a column of the block's own already crosses
makes both metal rules the parent's; and placed as another cell, of the parent's
own code, every shortfall is the parent's. `ledare/tests/known_failure_test`'s
`mismatched_parent` places the `mismatched` block under a wire of `b` across its
gates, and lists only what the wire adds (the purity lint lets the framework's
test blocks import each other, as it lets `blocks`). *Rejected:* only the rules
that a parent's shapes can change, the rest being the block's own test's, of
every cell placed, as proposals/done/matching.md proposed (a block at sizes that
no test of its own checks can fall short of any rule: current direction depends
on the fingers a place; so only a cell that its block's own test checks leaves
them to that test); measuring every rule of a verified placement again, as
before step 4 (the parent would repeat its child's measurement of the rules that
it can't change, and measure a turned child's axes-bound rules along its own
axes, where the child's measurement had measured them along the child's);
leaving to the block's test whatever the cell one level down falls short of by
itself, whatever cell it is (the same: at other sizes, no test would report it);
comparing verdicts rather than quantities (a parent's wire over a gate that a
column of the block's own already crosses would never count); every shortfall
counting in every parent (a block placed as its own test draws it would have its
shortfalls listed again in every BUILD file up the hierarchy); comparing with
the group's own block's cell rather than the instance one level down (what a
block between adds would be reported again by every block above it); when the
cell one level down isn't one that a block's test draws, comparing with the
nearest cell further down that is (the report would have to say which; so this
cell's test reports such shortfalls again, and its block lists them); the
parameter files in the runfiles of the blocks' libraries (every spec test that
uses a block would rerun when one changed); the matching action drawing, in its
process, the layout of every block that the block depends on at its target's
parameters, as it did (every ancestor's action drew each child again, its
lowering's solves included, once per ancestor, where its cells are a build
output already).

**A matching report knows which cells blocks' own tests check from a tested
index of each target, which names its drawn cell by its fingerprint and its
effective direct children by their labels, not from the children's cells
(proposals/done/hierarchical_matching.md, step 2).** Every block and variant
writes, on each process, its index, `<name>_<pdk>_matching_index`
(signoff/matching/matching_index.proto, of the program
signoff/matching:matching_index): the format, its repository-qualified label,
the process, the top of the cells that its layout action drew, by its name and
fingerprint, none without a layout, and its effective children's labels, each
once, sorted, a variant's its block's with its own in their places. Its
`<name>_<pdk>_matching_evidence` (`LedareMatchingEvidenceInfo`, testonly,
manual, with the block's visibility, an unfinished block's forwarded by
`<name>_library_<pdk>_matching_evidence`, a layoutless target's too) gives its
parents its index and the indices of every target below it. A block's matching
action reads its own index, `--self-index`, and those below it, `--tested-index`
(matching_scope.rs's `Scope`): it refuses an index of another format, as of a
file that is no index, of another process, or whose children aren't labels each
once; two indices of one target that disagree; a target that its index reaches
without an index given, or that is below itself; and an index of its own that
names a cell other than the cells' top, by name or fingerprint. Of the cells
that the targets below the root drew, it takes the fingerprints of those placed
in the cell, the set that the children's cells gave as `--tested`, by which a
placed cell of another block's code isn't untested at any depth; which direct
placements are the cells that a block's own test checks, whose shortfalls are
compared with that block's own measurement, it takes of the root's direct
children alone. So its reports are the same byte for byte where every tested
cell placed directly is a direct child's: on 2026-12-17, the 128 reports of the
blocks and fixtures that are given tested indices, against the same binary given
their children's cells. A target's index names its own children alone, so a
layoutless target forwards the drawn targets below it to its parents' untested
check without making them their children (P -> L -> G: G's cell placed in P is
tested, and its shortfalls are P's, where `--tested`, of one flat set, made them
G's), and two targets that draw alike stay two. Each target has a coverage
(`Scope::coverage`), a SHA-256 digest of its label, process, drawn cell and its
children's labels and coverages, which a change of any target below it changes,
as does another path to one: what matching evidence is bound to (below).
`--tested`, of the cells themselves, stays for direct callers
(matching_program.py's `report`) and the program's tests; the program refuses it
beside the indices. The matching path depends on no target's sign-off,
simulations, extraction, DRC, LVS or judgment, which known_failure_test's
`matching_graph_test` holds of the configured targets, and its actions read
neither the children's cells nor any exceptions, which its
`mismatched_parent_matching_report_test` holds. *Rejected:* `--tested` of every
descendant's cells, as before (each ancestor's action decoded and fingerprinted
every descendant's cells again, and a flat set of cells can't say which
descendants a child's own test covered, which evidence must be checked against);
the children's `<name>_<pdk>_child_baselines` (`LedareChildBaselinesInfo`),
which carry the sign-off's reports and arguments, so that analysing matching
would analyse every child's sign-off; an index of a target that lists every
target below it (each index would change with any descendant, rerunning every
ancestor's index action, where a report resolves the graph from the indices
given together); the fingerprints in `LedareBlockInfo` or in `name_cells` (the
block's `name` doesn't depend on its layout, and an unfinished block's
`name_cells` fails to build); and the index as a command of the report's program
(every index action would rerun with any edit of the matching check's code).

**A matching report's action writes the target's matching evidence beside its
report, two projections of one measurement, so that a parent compares what it
measures of a placed cell with what the child's own check measured, not with the
child's report (proposals/done/hierarchical_matching.md, step 2).** The check
measures once (`matching_check::measurement`) into a `Measurement`: each group
by the path of the cell that holds it, its module, level, members by the
module's names, why it isn't checked and the cell whose axes its values are
along (`frame`); each rule as measured (`MeasuredRule`: value, limit, unit, raw
verdict, detail with the cell whose names it uses, `namespace`, why it doesn't
apply, crossings, the estimate of its limit, and its parts, the quantities that
its verdict depends on); and, apart from them, the report's judgments, whose
each shortfall is (`inner`), the waivers, the level met, the untested cells and
the estimates' counts. `Measurement::report` is the report, the same byte for
byte on 2026-12-17 (the 483 reports of the blocks and fixtures);
`Measurement::evidence` is the target's evidence (`MatchingEvidence`,
signoff/matching/matching_evidence.proto, evidence.rs), which the program writes
as `--evidence`, an option that goes only with the tested indices. The evidence
has its format, the target by its label and the cell by its name and
fingerprint, as the target's own index names them, the process, an outcome,
`MEASURED` or `FAILED` (a reader refuses neither being set), the error and the
groups up to the one that the measurement stopped at where it failed, and the
groups of the whole hierarchy as the target places it, as the report has them.
The version covers measurement semantics as well as encoding. Version 2 rejects
version 1 because an older parent could have measured a grandchild's wiring in
its own network. Checking only the input digests and protobuf fields would allow
a direct caller to reuse that result for an unchanged design. It leaves out
every judgment, which each report makes of its own: a parent regenerates waivers
from its cells' headers, ownership from its own comparison, and the estimates'
judgments from what it declines or overrides. Each rule carries its parts whole,
as `adds` compares them: `value` of a rule of one quantity or of one that
doesn't apply; the same metal's each layer's spread, no MIM above's and no
unrelated conductors' each member's share and the compactness's gap and count,
as before; the same contact positions' spread and now, as `count`, how far apart
the members' numbers of contacts are, which fails the rule whatever the spread,
so that a parent that adds a contact beside a placed member adds to the
shortfall rather than inheriting it unseen (no block's report changed); and the
same wiring's each shared net's spread, by the module's name of the net.
`detail` is text that no reader parses; `frame` and `namespace` are "" of every
group and rule that a report measures itself, in its own names and along its own
axes. A rule that a parent inherits from a placed block's measurement (reuse.rs)
keeps the block's text, and its `namespace` is the path of the cell whose names
the text uses, the instance's before the block's own (`X1`, and `X1/X3` a level
further up), so that the next level's evidence carries it, prefixed again. A
group of a verified placement's has the frame of the block's measurement of it,
prefixed alike (`X1/XG`; `X1` where the block measured it along its own axes),
whether its rules are inherited or measured again along it, and an unchecked
group's stays "". The report, not the evidence, labels the text, once, where the
report is written, before any judgment's words: `(names of X1)` after the text
of a rule whose text names nets or drawings beside the members (no unrelated
conductors, compactness, the same wiring; reuse.rs's `shown`), as "on s" in a
placed block's text is the block's net `s`, which the parent may call `vss`; and
`(axes of X1/XG)` after that, where the frame's placement turns a quarter and
the text names the axes (`reuse::axes_of`: a gate's direction, a source's side,
the centroids' and second moments' axes, and of plates, their sizes and the
compactness's rows), as "every gate along y" in a turned block's text runs along
the parent's x, or where the frame is mirrored or turned 180° and the text names
a side or signed offset (`current_direction`, and three-or-more member
`common_centroid` / `interdigitation` spreads above 10 nm), whose signs reverse
in the parent. Inapplicable rules name no axis and receive no axis label;
undirected axis text stays unlabelled when mirrored or turned 180°, where x
stays x. *Rejected:* the labels in the evidence (each level would label it
again, "(names of X3) (names of X1)"); the text rewritten in the parent's names
or along its axes (it would be parsed, and a child's local net, `clk_in`, can be
the parent's `sys_clk`); a label of the axes wherever a frame isn't the report's
cell (most placements aren't turned, and their words read as they stand). Beside
the cell, the evidence says what the measurement was made of
(`MatchingProvenance`), each a SHA-256 digest that a reader holding the same
inputs derives again: the circuit, bottom up by module (`evidence::circuit`:
each module's message, then each module that it places, in the order first
placed, by its name and digest; a module that the package lacks by its name), so
that a parent derives a placed child's digest from its own circuit, which holds
the child's modules alike (on 2026-12-17, each of the 148 pairs of a report and
the evidence of a target below it agreed); the PDK's descriptor and matching
configuration as the action read them, the figures, fills and poly's resistance;
and the target's coverage (`Scope::coverage`). The drawing is bound by its
fingerprint. Scoped matching checks each drawn placement against the
corresponding schematic instance. Otherwise a drawing could select a module
outside the schematic digest, allowing changed terminals to go unnoticed. The
origins, the exceptions and a parent's declines and overrides of estimates are
no input of a measurement. The report's action (`_matching_report`) declares the
evidence, `<name>_<pdk>_matching_evidence.binpb`, beside the report, which stays
its default output, and gives it by a provider of its package
(`_MatchingReportInfo`) to the target's `<name>_<pdk>_matching_evidence`, whose
optional `report`, given where the target has a layout, fills
`LedareMatchingEvidenceInfo.evidence`, None without one; its default files are
its index and its evidence. No target depends on itself: the report depends on
the target's index and its children's evidence, the evidence target on the
report and the index. The evidence is written for every laid-out block and
variant, a sweep's, an unfinished block's behind its library's alias and an
external repository's too; its direct parents' reports read it ("A parent
compares a placed block's groups with the block's own matching evidence, ...",
below), and the matching path still reaches none of a child's sign-off
(`matching_graph_test`). The evidence added at most 2 ms to the DAC comparator's
action, of 70 ms, and is a fifth to two fifths larger than the report.
known_failure_test's `matching_evidence_test` holds both outputs of a block and
its parent alike, and matching_test.py's program test holds that another
configuration, another graph of targets and another circuit under the same
drawing each change their own digest alone. *Rejected:* the report as the
parent's input (its display fields and judgments would become what parents
depend on, and a parent would read the child's waivers and ownership as its
own); a second action measuring the evidence (twice the work, and two results
that could drift); serializing the judgments (each level makes its own); one
digest of every input (a reader couldn't say which input differs, and nothing
would be saved); a digest of the circuit file (a parent's circuit holds the
child's modules among its own, so it couldn't derive the child's); evidence of a
target without a layout (it measures nothing, and its parents reach the drawn
targets below it through its index); the evidence as a default output of the
report's target (its test's arguments read one file).

**A parent compares a placed block's groups with the block's own matching
evidence, which its direct children alone give, checked against the parent's own
inputs before anything is read of it, and made again by the same measurement
where it isn't given (proposals/done/hierarchical_matching.md, step 2).** The
report's action gives the program, as `--child-evidence`, the evidence of each
of the target's effective direct children with a layout, each once
(`LedareMatchingEvidenceInfo.evidence`), and of no target further down: a
child's own report compared its placements with its children's. The program
reads each (matching_check's baselines.rs) and refuses, in this order: a file
that is no evidence by itself (of another format, a report among them; of no
target, cell or fingerprint; of another process; of no outcome, `MEASURED` with
an error or `FAILED` without one; without its four digests); two of one target
that disagree; evidence of a target that isn't a direct child of the report's (P
-> L -> G, L without a layout: G's), of a child without a layout, or of another
cell than the one that its target's index names (stale). Of a child whose cell
is placed directly, it then derives what the evidence is to have been measured
of from its own inputs, the circuit of the cell's module of its own circuit
(bottom up by module), the descriptor and the configuration that it read and the
child's coverage in its scope, and refuses evidence of another, naming the
input, before its outcome: a child that failed with a stale input is stale. A
child whose cell isn't placed directly, an unused child's or one placed only
inside a cell of the parent's own code, is left alone. A verified placement's
evidence that failed stops the report, its error
`X1 (<cell>), whose cell its block's own test checks, can't be measured by itself: <error>`,
in the order of the instances' names, before the cell is read or a group
measured, so that a broken child never passes in its parent whatever its partial
groups. Last, the evidence is to hold the groups that the report finds below the
placement, in their order: each group's path in the cell, module, level, members
in their order, why it isn't checked, the expected frame and each rule's
namespace that holds its path, its rules in their order (the non-minimum size
where the PDK states it), the non-minimum size's limit and estimate, which rules
don't apply to its kind of device, and each rule's parts, each named once with
its expected amount type and required components; anything else is refused. A
rule that the group falls short of where the parent places it is then the
child's (`inner`) where the child's rule fell short too and no part is larger in
the parent beyond rounding (`adds`), as before. Which direct placements are
verified is the scope's: a placement whose cell, by name and fingerprint, is the
drawn cell of a direct child; where two children draw it alike, the first by its
label, if their equivalences agree (matching_scope.rs's `Scope::equivalence`,
the coverage's digest without labels and of the drawn children alone, which says
that their own reports take the same placed cells for their children's), else
the placement is refused. Where no evidence is given, a direct caller's, the
child's measurement by itself is made again by the same routine (report.rs's
`reconstructed`): of the cell's own hierarchy, the circuit of its module and
those below it, the parent's PDK, figures and estimates, and the child's own
coverage, its target's children of the scope, whose evidence is made again in
turn, or, given `--tested`, the same flat set at every level, which can't say
which descendants each child's test covered, so that it agrees only where the
coverage is the same. It is made once per cell's fingerprint and coverage (its
target's label), however often and at whatever depth the cell is placed, and
only of a verified child that holds a checked group, as a child without one
measures nothing that can fail. On 2026-12-17 all 483 reports and their evidence
were the same byte for byte before and after; the 128 reports that read their
children's evidence, run again without it, gave the same report and evidence;
and the DAC comparator's program took 0.72 s given its children's evidence,
reading no child's cell, and 1.03 s measuring them again (fastbuild). The parent
inherits the same wiring and the rules of the child's drawing of a verified
child's group from that measurement, and measures the rest again, where its
surroundings reach them, along the frame that the measurement names or where it
places the child (steps 3 and 4; "A placed block's groups are measured in the
parent, ...", above). matching_test.py's program test holds the given and the
made again alike, and alike to `--tested`, and each refusal above with a failed
and a stale child; report_tests.rs holds the 200 seeded parents' reports alike
given their siblings' evidence, made again of a scope and of `--tested`, and
three levels each turned a quarter, with the middle block's and the top's wires
worsening a shortfall and a directly placed leaf's drains tied, alike in the
three, with the evidence's words in the child's names and the report's in the
parent's; baselines_tests.rs each refusal;
`grandparent_drawn_matching_report_test` that a report reads its direct child's
evidence and not its grandchild's, and `chain_replaced_matching_report_test` a
variant's replacement's and not the replaced child's. *Rejected:* the children's
reports as what a parent compares with (their judgments and display would become
its input); the evidence of every target below (a grandchild's placements are
its parent's comparison, and a child's evidence already measures them as its
child places them); making a child's measurement again only where a rule falls
short, as the parent's `alone` reading did (given evidence's failure is known
before anything is measured, so the two would part on a broken child; and that
reading, in the parent's process, took the parent's passive recognition, wiring
and groups, not the child's own); ignoring stale evidence and measuring again (a
stale input would pass unseen); ambiguity judged by the coverage itself (two
targets' coverages always differ, by their labels); and a target below a child
without a layout taken for the parent's child, as `--tested` takes it (the
parent declares no such child, and its index can't name what that target's test
covered).

**What the shapes around a placed block could change of its groups is found from
each cell's bounds of its shapes by layer, without flattening the cell, and the
shapes that a measurement around a placement reads are given as `Tree::flat`
gives them (proposals/done/hierarchical_matching.md, step 4).** The crate
`matching_surroundings` (signoff/matching/surroundings.rs) holds it. A report
reads its facts to decide which rules of a placement's groups its surroundings
reach, and its queries for what a rule measured again along a frame reads ("A
parent measures a rule of a placed block's group again only where its
surroundings reach it, ...", below); the reference evaluator reads its bounds
alone, for the box of each frame.

- Its `bounds` module reads nothing of matching's. It summarizes each cell once,
  after the cells that it places: the box of its subtree's shapes, and of each
  layer's, in its own frame. Each instance's layer boxes are moved by its
  transform with `Transform::checked_rect`, so a shape past 64 bits at some
  level is refused where `Tree::flat` refuses it. The top's own shapes and its
  instances' boxes each have a `static_bvh::LazyRectBvh`, built at the query
  that pays for it.
- A query names a rectangle in the top, whether a shape must share area with it
  (`Rect::overlaps`) or only meet it, edges and corners included
  (`Rect::meets`), its layers, and a placement left out with everything below
  it, by its instances' places. It enters only the placements whose box of those
  layers it reads. It gives the shapes that `flat` gives there, with `flat`'s
  paths, cells, shape places, rectangles and serials, in `flat`'s order. A
  measurement that reads them names nets and drawings and orders its crossings
  as it would of the flat cell.
- For each instance `H` of the top, the crate states the facts of the proposal's
  trigger table about the shapes outside `H`, the top's own and those of its
  other instances at every depth (`Interference`). These are: each metal layer
  that overlaps `H`'s box `B_H`; any shape of `METALS` or `UNDER_METALS` that
  overlaps it; an n-well that meets it grown by `WELL_REACH_NM`; a device shape
  (diffusion, poly, the PDK's resistor bodies or capacitor top plates) that
  meets it; and a shape on diffusion, poly or a cut to diffusion that meets it.
  It also states whether the top's netlist joins two of `H`'s ports to one net,
  as `cell_tree::Nets` names them. Indexing the top's instances once by name
  avoids a netlist scan for every placement in a repeated array. A dummy's
  shapes are on the device layers, so a sibling that holds only dummies meets
  `B_H` like any device. The two facts that the proposal gates on `H`'s own
  measurement combine with it there (`under_or_alias`, `active_fallback`).
- Around a placement left out, it gives what a measurement in that placement's
  frame reads: the conductors that overlap a region, every n-well, and the
  placements whose own device shapes meet a region.
- A fact depends on a shape's layer alone. A parent's netless diffusion over a
  block reopens the no unrelated conductors, which reads only the conductors
  under metal that have a net. The diffusion reopens the active rules in any
  case.

Tests hold the summaries, every query and every fact to a walk of every shape of
seeded trees, placed by all eight turns and mirrors and holding instances of no
name. Drawn cases hold the edges. A wire along `B_H`'s edge overlaps nothing. A
sibling's dummy at `B_H`'s edge or corner meets it. An n-well at exactly the
reach meets the grown box. *Rejected:* pins in the boxes, as `Cell.bbox` has
them (`flat` gives no pins, and matching reads none); a device box stored per
cell (each layer's box gives it, for any layers a rule names); a tree of every
cell's own shapes (a placed cell's own shapes are scanned once its box of the
query's layers is read, and parents seldom draw into their blocks); `touches`
for the proposal's "touches" (it leaves out a corner, which `meets`, the test
that the boxes are pruned by, keeps); filtering conductors by net (the layer
alone is simpler, and over-triggering costs only a measurement); a query's
shapes in any other order (the measurement's ids, unions and crossings would
differ from the flat cell's).

**A placed block's group is measured along the axes of the cell whose own test
measured it, its frame, with every shape of its parent's, and a passive group's
end dummies of the units that the frame holds or that meet its box
(proposals/done/hierarchical_matching.md, step 4).** A group of the report's own
module, or below a direct placement whose cell no block's own test checks, is
measured along the report's cell's axes, its frame "". A group below a verified
direct placement has the frame that the block's own measurement gives it, the
instance's path before it: `X1` where the block measured it along its own axes,
`X1/XG` along those of a tested child of its own. So where `P` places `H` and
`H` places `G`, each tested, `G`'s groups are measured along `G`'s axes at every
level; where `H` places `G` inside a helper `U` that no test checks, `H`'s own
test measures them along `H`'s axes, and so does `P`, whatever `P` declares
besides, as the frame comes from `H`'s evidence.

With scoped coverage, the parent independently derives the expected frame
(`Frames` in report.rs). Starting at `H`'s target, follow the group's path while
each placement matches a direct child under the same selection rules as above.
Stop at the first untested helper. Reject a different frame, even a valid path
prefix. Omitting a tested boundary or continuing through an untested helper can
change compactness by changing the measurement axes. Cache instance lookups per
cell and child selections per target and cell. Legacy `--tested` rebuilds the
evidence locally and checks only that the frame contains the group.

A rule's value can depend on the axes: the compactness of plates, which run no
way, groups them in rows along x, so three 5 um plates at (0, 0), (6, 6) and (0,
12\) um make rows 1 um apart, and turned a quarter, two plates in a row 7 um
apart; a plate's sizes are its extents along x and y, against a class whose
least width and length differ; and the well edges sum floats over points of the
channel. Measured along a parent's axes, a turned block would show a shortfall
that no shape of the parent's adds, or hide one, and `adds` would charge it to
the parent. A rule measured along a frame reads what `frame::framed`
(matching_cell's frame.rs) keeps of the cell read whole, in the report's
coordinates, moved into the frame's coordinates, exactly, in 128 bits: the
frame's own devices and those whose channel or body meets the frame's box, the
box of its cell's shapes (`matching_surroundings`' bounds), each ordered as a
reading in those coordinates orders them, a finger's n-wells' edges nearest
first; and each conductor that meets the box, clipped to it. The reference
evaluator reads the cell whole and frames that reading; the report frames the
same reading made of the frame's cell read by itself and of what the rule reads
around it ("A parent measures a rule of a placed block's group again only where
its surroundings reach it, ...", below). That is exact for every rule measured
along a frame: the members' units lie inside the box, and the conductors are
read only over them, the other devices only where their centres lie inside the
members' array. The diffusion with a net and the contacts aren't moved: a
transistor group's diffusion lengths, contact positions and end dummies, whose
runs and same-net diffusion a parent's diffusion joins anywhere, are measured
where the parent places the cell, along its axes, which change none of their
quantities (a mirror swaps SA and SB, whose sum is the same; the contacts'
offset is exact before it is a float, "Every matched group asks for the same
contact positions, ...", above). Each frame is read once per report (report.rs's
`Framings`, scoped.rs's `Readings`, `ReportStats::frames`). A passive group's
end dummies read the frame's units and those that meet its box: a unit beyond
the box can't come between two of the frame's, so it can only heal a shortfall
of the block's, never add one. A frame whose place, or a device or conductor
that it keeps, passes 64 bits in its coordinates stops the report, naming the
group, its rules and the frame (`Framings::read`, `Readings::reading`); no
layout comes near. On 2026-12-17, of the 483 reports, 4 changed:
`turned_checks`' turned pair's gate direction, on both PDKs, now the pair's own
words labelled by its axes, "every gate along y (axes of XM)", and the DAC
comparator's two placements of the CDAC, whose end dummies the other array
beyond each box had healed by a plate, 16 of the plates short where the CDAC's
own test finds 17, now 17, still the CDAC's shortfall. No verdict, owner, level
met, error or exceptions file changed; 53 of the evidence files changed, by
their frames, the inherited rules' namespaces and those counts.
report_frames_tests.rs holds a block placed alone under all eight turns and
mirrors to every rule's value, verdict, parts and crossings of its own
measurement, to the bit, its turned gate direction labelled, and the same cell
that no test checks read across; `P -> H -> G` and `P -> H -> U -> G` of the
staggered plates; turned plates' non-minimum size against a rectangular least;
strips' end dummies, unhealed by dummy strips beyond the block's box and healed
where no test checks the block; and a parent's contact over a member's, which
adds to the count apart and is the parent's, and elsewhere isn't. frame_tests.rs
holds the frame's arithmetic and the reading's order and what it keeps.
*Rejected:* measuring along the report's axes (a turned block's axes-bound
values change, as above); along the axes of the cell that holds the group (in
`P -> H -> U -> G`, `H`'s test measured `G`'s group along `H`'s axes, and `P`
would set `G`'s against them); the nearest tested cell's axes as each report
finds them (an ancestor that declares `G` itself would change `H`'s frame);
reading the cell again in each frame's coordinates (a cell's message holds more
geometry than its shapes, which a reading would have to move whole, and each
frame would read the whole cell again); measuring the transistors' runs and
contacts along the frame (a run that a parent's diffusion joins beyond the box
would have to be moved whole, and along the parent's axes they are the same);
falling back to the report's axes where the frame's coordinates pass 64 bits
(another axes' value would be compared with the child's); a passive's end
dummies of every unit of the parent's (a sibling array beyond the box healed the
CDAC's edge plates, hiding the CDAC's own shortfall from the parent's table,
and, the count being the group's, could hide a worsening elsewhere in it).

**A parent measures a rule of a placed block's group again only where its
surroundings reach it, reading the block's cell by itself, and recognises the
devices of the cells that it reads (proposals/done/hierarchical_matching.md,
step 4).** Matching_check's scoped.rs decides, for each verified direct
placement `H`, which rules of its groups the shapes and nets outside it can
change, and measures only those again; the rest are the block's own measurement
as it stands, as the rules that a parent can't change are, `inner` where they
fall short.

- What reaches a rule is reuse.rs's `Reach`, an exhaustive match on the property
  and kind of device: the metal over the group's array (the same metal), MIM's
  top plate (no MIM above), any conductor or joined ports (no unrelated
  conductors), an n-well within reach (the well edges, the same well), a device
  at the box (the compactness, a passive group's end dummies), active shapes or
  joined ports (a transistor group's diffusion lengths, contact positions and
  end dummies), nothing (the eight rules of the drawing, the same wiring, a
  passive's rules of a channel), or everything (a rule that the block's
  measurement lacks). `Reuse` follows from it.
- The facts of `matching_surroundings::Interference` reopen them for `H`:
  `nwell_halo` the well rules, `device_overlap` the device rules and
  `active_fallback` the active ones, its joined ports counting where a
  transistor group of `H` asks for the same contact positions. Joined ports
  reopen the no unrelated conductors of a group whose own measurement found
  another net over or under it (a shortfall, a value or crossings), as joining
  nets can only make the members own more.
- The metal rules are decided again for each group, by the shapes outside `H`
  that overlap the group's own array, the box of its members' channels or
  bodies, which the frame's cell read by itself gives (`Surroundings::over`):
  the same metal by the layers that it reads, a plate's layers over its top
  plate or every metal over fingers and strips; no MIM above by MIM's top plate;
  no unrelated conductors by any conductor. A wire across one group of a block,
  or one copy of an array placed many times, reopens that group or that copy
  alone.
- A rule reopened along the group's frame `D` is measured on a reading of `D`'s
  cell by itself (`matching_cell::local::devices` of its subtree, once per cell
  in a report), moved where the parent places it (frame.rs's `placed`, exact),
  and of the parent what the reopened rules read: the conductors that meet `D`'s
  box, `D`'s own among them, named by the parent's nets and drawings
  (`Surroundings::conductors_at`); the devices of the placements whose own
  device shapes meet the box, each cell's own devices read by itself without the
  cells that it places (`Surroundings::devices`); and, for the well rules, every
  device's n-well facts of every n-well in `Tree::flat`'s order
  (`local::rewell`, of the recognition's own `fingers::Wells`, whose outline and
  connected parts the report builds once and lends to every frame).
  `frame::framed` keeps of it what it keeps of the cell read whole: the
  reference's reading of the frame, to the bit.
- A reopened active rule is measured where the parent places the cell, on the
  cell read whole, which reads no passive and builds no network unless a group
  measured in full asks for it. The cell is read whole only for a group of the
  report's own module or of a cell that no block's test checks, or for an active
  rule; a parent whose blocks nothing reaches reads no cell at all.
- Where the frame's cell, a cell around it or the bounds can't be read by
  themselves (a recognition refused, a box past 64 bits), the report reads the
  cell whole as the reference does, and reports the reference's error.
- The report recognises the devices of the cells that it reads. A block that
  nothing reaches isn't read: its own matching test recognises its devices where
  it has a group, and its own sign-off and its parent's, which read every cell
  of their hierarchy, hold what every layout must, whatever its groups: its
  fingers, through the tap distance ("Every pinned layout golden test recognises
  its layouts' fingers, ...", above), and each cell's record of its strips and
  plates, through the matched cuts ("Every cell that records its strips and
  plates is held to that record once, ...", below). A cell that records no
  strips or plates has its passives read by their nets only where a check
  measures them, and LVS holds its devices. Before, a parent's matching test
  also refused an unread block's or helper's malformed devices wherever any of
  its groups was checked.
- An inherited rule's words are labelled `(names of X1)` only where they name
  the cell's nets or devices: no unrelated conductors' where it has a value, the
  compactness's where it counted other devices, and the same wiring's
  (reuse.rs's `names_others`).

On 2026-12-17, of the 490 reports, 2 changed: the DAC comparator's on both PDKs,
whose comparator's own `clk` over its input pair, which nothing of the DAC's
reaches, is now the comparator's words, labelled `(names of XC)`. No value,
verdict, owner, level met, error or exceptions file changed; 56 of the evidence
files changed, by the namespaces of 339 rules now inherited.

The reference evaluator (report.rs's `reference_measurement`,
`Evaluation::Whole`) reads the cell whole wherever a group is checked and
measures every rule that surroundings can change again, of each child's
measurement made again at every level where none is given; the report falls back
to it. Tests (scoped_tests.rs) hold the report, given its children's evidence
and making it again, to the reference's semantics, every field but each rule's
namespace and the words of the three rules that name the cell's nets or devices,
whose presentation is tested apart: on 150 seeded parents of a transistor pair,
MIM plates and resistor strips placed by every turn and mirror, near one another
or apart, their ports joined or not, under the parent's wires, beside its
n-wells, its transistor and MIM plate and a broken or whole pair of its own
code; and drawn cases of a wire over one group of two, joined ports, an n-well
at the reach and 1 nm beyond, a plate in an array's empty corner and beyond its
box, diffusion abutting a source, for which a far array's passives go
unrecognised, an array below an untested helper, or that its block doesn't
declare, measured again along the block's axes, and a malformed block far,
inside the box and beside a group of the parent's own. report_tests.rs's 200
seeded parents are held to the independent reference too, but where it refuses a
malformed cell that no group reads. local_tests.rs holds a cell read by itself
and placed by every turn and mirror, with the parent's wells, to the parent's
reading of it. `ReportStats` counts whole readings, frames, the cells read by
themselves, verified placements, those untouched and active fallbacks.
*Rejected:* measuring every such rule again (the reference: a parent read itself
whole and recognised every device below it, a digital block's thousands of
transistors among them, wherever any group was checked); deciding the metal
rules for a placement whole (a wire over one group reopens every group of the
block, and a passive array's same metal reads only the layers over its plates);
deciding the well, device and joined-net rules for each group (a well beside one
group can join or edge another's, and a joined net can reach any of them);
reading the parent whole for every reopened rule (it recognises what nothing
measures, and costs as before); recognising every cell to keep matching's
refusals (matching would remain the parent's whole reading; the sign-off reads
every cell already).

**A cell placed that another block's code made is one that a block's own test
checks, or the matching test fails.** Every use of another block is a child's
target, whose own tests check its cell at its parameters (blocks.md, "Every use
of a block depends on a declared target, ..."), so a cell placed that no test of
its own checks can only be of the parent's own code: a module that its generator
made, or a helper's that no block declares or defines (an array's unit cell),
whose shortfalls are the parent's, as above. The matching test fails, naming the
instance by its path and whose code made its module, for a cell placed, in the
cell or in a cell of the parent's own code, that another block's code made and
that the own test of none of the children that the parent's target declares, at
any depth, checks (`untested` in the MatchingReport), whatever its exceptions
file lists; inside a cell that a block's own test checks, that test looks. It
accepts the cell that any of those children's tests checks, and the children
test holds the module to a child's parameters (schematics.md, "A parent names
its children's targets, ..."). It tells another block's code as the children
test does, by the generator that made each module (`Block.origin`) and the
declared generators and sources' modules of the blocks that the block depends
on, which the `_depended_on` aspect gathers and the children test and the
matching check's origins (below) get as `--other`; `whose` in ledare/child.py
classifies for both, cells are matched to modules by name, and both count a
module's instances by every path to it. The children test checks the schematic
and the benches, and this the layout, which can place a child's module at the
child's parameters as a cell that no target draws. A sweep of Bazel targets
(`ledare_sweep`) places no such cell: a variant that changes a child's fields
places a variant of the child that the sweep makes, a target with its own
layout, matching report and evidence, as the variant's child (specs.md, "A sweep
has two sign-off columns, ..."), so the variant's matching report is the
ordinary action's, given the tested indices and its children's evidence: the
child variant's cell is a direct child's, compared with its own evidence, its
same wiring its own, and the `match` column leaves its shortfalls out, as the
block's test does (`inner`). It records no undeclared cell (`undeclared`, of the
in-process sweep's records alone, which went with that sweep). A direct caller
of `matching_program.report` that gives no tested cells has every placed cell
measured as the parent's, every shortfall the parent's. A block's other layout
is a variant's, whose own matching test applies the rule. *Rejected:* charging
such a cell's shortfalls to the parent, as before (a block at sizes that no
target declares would pass the parent's test, its shortfalls listed in the
parent's BUILD file, where every use is to be checked by the block's own suite);
the children test alone (it passes a child's module that the layout draws
otherwise); checking the layout in the children test or in a test of its own
(the matching test already reads the cells that blocks' own tests check, to
compare them, and every block with a layout has one; the children test draws no
layout); refusing every cell that no test draws (an array's unit cell would need
a target of its own); refusing only cells whose groups the test measures (a use
is a use whether or not its block declares groups, and a cell placed inside it
may have some); telling another block's cells among the blocks' tested cells by
their modules' names (a block at other sizes is another module, named by its
content); sweeps given the blocks' code to refuse such variants (a sweep reports
its variants, and a winner that needs another size of a child becomes a variant
of it).

**The matching check reads whose code each placed module is from a file of its
own, which a small action of the block writes, so that the check's own action
imports no block's code.** `<block>_<pdk>_matching_origins`
(signoff/matching/matching_origins.py) imports the block's code, builds its
schematic of its schematic generator alone, reading nothing of its layout, and
writes the modules that another block's code made, with whose code each is
(`foreign_modules`), a binary MatchingOrigins sorted by module; the report's
action reads it, the cells and the circuit that the layout action wrote, the
cells of the children that their own tests check, and the PDK's descriptor and
sign-off file. Its program, signoff/matching:matching_report, is one Rust binary
for every block and PDK, whose dependencies are Ledare's crates alone, as no
target in `ledare` may depend on a block (visibility holds it), so that no
block's code reaches the action, which the matching action tests hold of its
inputs (layout_action_test: no `--layout`, `--parameters-file` or `--other`, and
none of the drawing's files). An edit of a block's code reruns the origins, and
the report only where their bytes change. *Rejected:* the origins as a second
output of the layout's action (every layout would rerun once, and then on every
edit of the block's code where today only its drawing does); of the schematic
circuit's action (a block whose schematic is a file, a script or a drawing
builds its circuit with Rust programs that run no Python, and the origins read
the other blocks' generators, which that action doesn't get); the report's
action importing the block's code, as before (it reran on every edit of the
code, and it keeps the check's program from moving to Rust,
proposals/done/layout_in_rust.md, step 16g).

**Shortfalls are listed by PDK, `matching` and item, a group and a rule,
`M1+M2: end_dummies`, and the matching test is strict both ways.** In the form
of every check's listing ("A check's accepted shortfalls and opt-outs live in
the target's exceptions file; ..."), a target's exceptions file lists the rules
that a layout falls short of on purpose, with why (`known_violation` for
rule-based matching rules and `guideline_decline` for guideline matching rules),
each item a group, by its members in any order, after a placed block's path
(`X1/M1+M2: equal_metal_coverage`), and a rule, as the test's failures name
them, by its intent's word. The test passes if the rules that fall short are
exactly those listed, and fails, naming each by its item, if another one does,
if a listed one doesn't, or if an entry names no group, a group that isn't
checked, a rule that isn't measured for its group, the symmetry test's rule
(`equal_coupling_per_unit`, `symmetry`'s, or `wiring_drop_match`, `drops`'), or
no rule, or has no reason. The test isn't tagged manual, so a listed group's
other rules stay checked: the low-offset OTA can list its quads' dummies, and
drawn as a plain pair it still fails, on common centroid. The entries reach the
test, never the check's action, as its extracted `matching` binary
(`--listed=matching|<file>`), from the target's LedareBlockInfo, as for every
check; a block's other layout is a variant's, which lists its own.
`ledare/tests/known_failure_test`'s `mismatched` block, a precise pair drawn
side by side, lists its four shortfalls, one with `$`, `|` and `'` in its
reason, and passes. *Rejected:* `known_asymmetries`' form, or a list by group
only (proposals/done/matching.md's "Rejected"); `known_mismatches`' form, a dict
from a group to its rules, by PDK (a form of the check's own; the user decided
one form for every check, proposals/done/signoff.md, decision 1); a file of
shortfalls beside the BUILD file (the BUILD file is where a block records what
it is known to fail, and a file would need a format and a target of its own);
the entries in the test's `args`, quoted, beside the file that an aspect's
blocks come in (a test would get its arguments two ways, and a variant's would
come from its BUILD file rather than from its target, as its other arguments
do).

**The matching and symmetry checks name a group's rule by its intent word,
`end_dummies`, wherever the name is an identifier that someone copies or
matches, and by its label, "end dummies", where it stands in a sentence (decided
by the user, 2026-12-05).** The word is the one that a schematic states the
property by and that a preset's `without` and `electrical` take, the name of its
`MatchGroup.Geometry` or `MatchGroup.Electrical` value in lower case. It names
the rule in the matching report's `rule` and the symmetry report's groups'
rules; in a target's `known_violations` items, `M1+M2: end_dummies` under
`matching` and `M1+M2: equal_coupling_per_unit` under `symmetry`; in a PDK's
`guideline_matching_rules` and its sign-off file's `matching.guideline_rules`;
in the tests' output, each group's line and the problems that name an item; in
the sign-off table's and view's items; and in `Block.intents` and
`describe_intents()`. The label is the word with spaces for its underscores, but
`no_mim_above` reads "no MIM above" and `non_minimum_size` "non-minimum size",
each spelling its word when lowercased with spaces and hyphens as underscores,
which the names' crate's test holds. It names the rules in a level's label,
"minimal without same well", "precise without equal well edges"; in the view's
label of an item's quantity; and in the table's sentences that name a rule, "the
equal coupling per unit of `M1+M2`", "`X1/M1+M2` (end dummies) falls short as in
X1's cell by itself", and the matching line's estimate, "non-minimum size
against ...". Sentences that describe what a rule holds rather than name it keep
their words: "The same drops of `M1+M2` across their wiring", the drops check's
"falls short of the same drops", and the PDK's reasons, which name the rules by
their labels.

One table states the names, the crate `match_properties`
(ledare/circuit/match_properties.rs), on the circuit's messages alone: each
property's word, label, and the name that the reports gave it before, with the
presets and a group's level label (`grade`). The schematic's words
(`GROUP_WORDS`), the matching check, its reading and its table, the symmetry
check and its reading, the table's lines, the sign-off view and the exceptions
file's validation read it; its test holds each word to its value's name. The
circuit's library keeps its own list of the properties' numbers, which names
nothing, so that the layouts, extractions and LVS that link it don't rerun.
circuit/intents.py, signoff/matching/matching_rules.py and
signoff/symmetry/mirror_rules.py keep their copies until they go, held to the
crate by matching_rules_test and the schematic's tests. The exceptions file's
validation refuses a matching or symmetry item whose rule is no word, naming the
word where the rule is one of the twenty names that the reports gave before
(`dummies` is the matching report's former name for `end_dummies`) or spells one
otherwise (`end dummies`), and where the drops, the coupling or a geometric rule
are listed; and a preset's `without` and `electrical` name the word alike.
Renaming every listed item renamed no module, as the intents are unchanged, and
reran no simulation.

The reason is one vocabulary between a report, `known_violations` and `without`:
a user who read "C1/C2: distance falls short" and wrote `without = ["distance"]`
was refused, as eight of the eighteen geometric rules' names and both electrical
ones were the reports' own. *Rejected:* keeping the reports' own names (two
vocabularies, and this mistake); the words everywhere, in prose too (a level's
label, "minimal without same_well and same_contact_positions", reads as code);
spaced names everywhere (a name copied from a report wouldn't be the word that
`without` takes); the former names as synonyms (each rule spelt two ways again,
in files and in reviews); renaming the intent words to the reports' names (every
schematic's authored intents would change, and "dispersion" or "compactness"
doesn't say what a group asks for, as `equal_second_moments` and
`compact_placement` do).

**A matched group from moderate up asks for no MIM above its gates, a geometric
intent of its own, `NO_MIM_ABOVE` (`NoMimAbove`): GF180MCU's G.MIM and G.MIMTM,
checked by matching intent on every PDK (decided by the user, 2026-10-30).**
GF180MCU's MIM tables, option A's G.MIM and option B's G.MIMTM, gf180mcuD's, say
"There cannot be any sensitive matching analog circuitry underneath MIM", a
guideline that its deck doesn't code (drm_16), with no figure; matching checks
it for groups from moderate up. The moderate and precise presets include the
intent (circuit/intents.py's `MODERATE` and `PRECISE`), and the matching test
holds it as `no_mim_above`, at moderate in `RULES`, last, as the intent's number
orders a group's rules: none of any member's gate area, or of a resistor's
strips, under a MIM capacitor's top plate (`capm`), of any net, which the same
metal passes where the plate covers every member alike; to a group of
capacitors, whose members are the MIMs, it doesn't apply ("A group of resistors
or of capacitors is measured by the same rules, ..."). It is listed as every
matching rule is, `M1+M2: no_mim_above`. The probe of step 8b found no channel
and no resistor under a MIM in any block on either PDK. As intents are part of a
module's content, every module with a moderate or a precise group was renamed,
and every simulation of those blocks reran, the cost that the user accepted for
an intent that says what it asks (proposals/done/ signoff.md, decision 18).
*Rejected:* the rule brought by the same metal's intent, as commit 56136bbf9
first built it (it renamed and reran nothing, but one intent carried two rules,
which a group couldn't ask for apart); a hazard of the sign-off catalogue (it
holds matched groups, which the matching test reads, and the catalogue's answers
are a PDK's, where this rule is Ledare's on every PDK, as the proposal has it);
the same metal's own verdict (a MIM over every member alike passes it, and its
failure would name another rule than G.MIM's).

**A matched group from moderate up asks for non-minimum sizes, a geometric
intent of its own, `NON_MINIMUM_SIZE` (`NonMinimumSize`): GF180MCU's MP.9, every
finger of every member at least twice its class's least L and W, where the PDK's
sign-off file states the multiple, or Ledare estimates one, as on sky130A
(decided by the user, 2026-10-30 and 2026-10-31).** GF180MCU's 10.6.2 MP.9 reads
"Do not use smallest design rule lines and widths. Minimum device dimensions (L
and W) used for matched pair shall be 2 or 3X to the minimum design rules in
that technology for those devices", a guideline that its deck doesn't code;
gf180mcuD's answer gives the least of its "2 or 3X", 2, and the descriptor the
least L and W of each class and polarity (pdks_and_tools.md, "A PDK's matched
sizes are a multiple of each device class's least L and W, ..."). The moderate
and precise presets include the intent, as they include `NoMimAbove`, and the
matching test holds it as `non_minimum_size`, at moderate in `RULES`, last: each
finger of each member, as drawn (fingers.py), its width and its length each at
least the multiple of its class's least; its value the smallest ratio of a
finger's to its least, against the multiple. A resistor's strips and a
capacitor's plates are held so too, to their class's least (`ResistorClass` and
`CapacitorClass`'s `min_width_nm` and `min_length_nm`), as MP.9 asks it of every
matched device, the width of a class of one width too: sky130A's poly_high is
SKY130's res_high_po of 0.35 um, one of the five widths that SKY130 publishes,
which another class could widen, so a strip at it falls short where the
descriptor offers no other (decided in G5's review; the user can revisit it).
sky130A answers it unchecked, as SkyWater publishes no matched-pair size
guideline, and Ledare estimates it by MP.9's 2 (proposals/done/estimates.md,
decision 9), which the test holds there, the rule naming the estimate. The
sign-off table gives the figure its own Guidelines line, naming Ledare's rough
estimate on sky130A and gf180mcuD's MP.9 where a group is checked ("Each process
has separate Rules and Guidelines parts"). A group short of it is listed as
every matching rule is, `M1+M2: non_minimum_size`; the blocks that lengthen
their groups and those that list them, with their trade-offs, are blocks.md's
and proposals/done/signoff.md's step 8b-4. As intents are part of a module's
content, the intent renames every module with a moderate or a precise group,
whose simulations rerun, a cost that the user accepted
(proposals/done/signoff.md, decision 20). *Rejected:* every group, minimal too
(24 groups, the bias mirrors' and the current DAC's switches' among them, whose
mismatch is a small part of their block's error); a rule within `unit_devices`
(one intent carrying two rules, as decision 18 rejects for G.MIM); every PDK,
twice sky130A's least too (a figure that SkyWater doesn't publish); listing
every short group, or deciding each block apart (the user decided which to
lengthen, from the probe's costs).

**Every matched group asks for the same well, GF180MCU's MP.13, in every
preset.** `SAME_WELL` (`SameWell`), a geometric intent of its own: every
finger's channel and every strip's body of every member in one connected n-well,
or every one in none, none across a well's edge, held by intent on every PDK
(decided by the user, 2026-11-05, the reading of "same" too). GF180MCU's 10.6.2
MP.13 reads "Matched pair devices shall have same well (either both Nwell or
both Pwell) underneath", a guideline that its deck doesn't code. It is no
technique but a condition of any matched pair, so minimal asks for it
(circuit/intents.py's `MINIMAL`), and with it every preset; the matching test
holds it as `same_well`, at minimal in `RULES`, last, as the intent's number
orders a group's rules. "Same" is one well: the parenthesis says whichever kind
of well it is. A connected n-well is the n-well shapes that overlap or touch,
transitively (geometry.py's `regions`, which the tap distance and the
high-voltage wells' check join wells by too), and each finger's channel and each
strip's body lies wholly in one, wholly out of every one, or across an edge
(`Region::lying`). The rule passes where every unit of the group lies in one
connected n-well, or every one in none; its value is the number of units that
don't lie where most of the group's do, in another well than the commonest, out
of every well or across an edge, and its detail counts the wells that hold units
and gives, for each, how many units it holds and of which members. So a PMOS
group whose members stand in two wells apart falls short, on one net or on two,
which neither DRC nor LVS nor the validation, which compares no bulks (`_unit`),
refuses. Of resistors, which no polarity places, it is the one check; Ledare's
resistors draw no well under their strips. A plate is metal, with no well of its
own, so the rule doesn't apply to it ("A group of resistors or of capacitors is
measured by the same rules, ..."). Ledare draws no isolated p-well, so every
NMOS stands in the one substrate; a p-well that a deep n-well isolates would lie
out of the n-wells as the substrate does, and the rule wouldn't tell the two
apart. sky130A has no MP.13, and the rule holds there by intent, as no MIM above
does, with no figure to state; gf180mcuD's sign-off file names it among its
matching guideline rules, so that a shortfall there is a `guideline_decline`
entry in the exceptions file (`GUIDELINE_MATCHING_RULES` in `listing.bzl`) and
the sign-off table puts it on its Matching guidance line. It is listed as every
matching rule is, `R1+R2: same_well`. As intents are part of a module's content,
the intent renames every module with a matched group, whose simulations rerun, a
cost that the user accepted. *Rejected:* the same kind of well, "either both
Nwell or both Pwell" read as the rule (for transistors it adds nothing to the
validation's one polarity, which DRC and LVS hold to its well, and the name
`SameWell` promises one well); the well inside `unit_devices`, as G5 built it (a
block that listed a strip's heads' cuts as unit devices would let a later change
of the well under one strip pass unseen, and no group could ask for the one
without the other, as decisions 18 and 20 of proposals/done/signoff.md refuse
for G.MIM and MP.9); moderate and up alone (it would rename only those groups'
modules, and leave minimal groups' wells unheld, where MP.13 asks it of every
matched pair); a hazard of the sign-off catalogue (the catalogue's answers are a
PDK's, where this rule is Ledare's on every PDK, as no MIM above is).

**A matched group from moderate up asks for the same wiring, a geometric intent
of its own, `EQUAL_WIRING` (`EqualWiring`): GF180MCU's MP.6, each member's
wiring to each net that the members share, its drawn metal's, cuts' and poly's
resistance per unit to the net's node, within 10 % of the largest member's, a
tolerance of Ledare's own, on every PDK (G10 of proposals/done/pdk_rules.md).**
GF180MCU's 10.6.2 MP.6 reads "Metal connection width and lengths to each
identical node of the matched pair shall be similar", a guideline that its deck
doesn't code, with no figure of similar. The moderate and precise presets
include the intent, as they include `NoMimAbove` and `NonMinimumSize`, and the
matching test holds it as `equal_wiring`, at moderate in `RULES`, last (the
crate `matching_measures`' signoff/matching/wiring.rs, which the check's program
runs; a unit's nodes joined by the dense elimination of their potentials' block
for a current of 1 A into each, whose sum is the sum of the block's inverse that
NumPy's `inv` gave, its resistances within 2.2e-10 of the Python's on every
block's worst nets; a verdict within that tolerance of its limit may differ from
the Python's, as a spread of 10.0000000001 % does, where the shipped blocks'
least margin is 0.144 points; and of tied nets, the first is named, "Of tied
places, the first is named, ..."):

- The nets compared are those that every member is on, as the drops compare
  them: every member's gate, or one of every member's source and drain, a
  resistor's or a capacitor's a and b. A net that is every member's gate is
  compared as their gates', a diode's drain on it being another terminal.

- A unit's wiring is its resistance to the net's node, through the
  electromigration check's network of the net's drawn metal and cuts, at the
  descriptor's typical resistances, and of its poly, meshed as the poly checks
  mesh it, at the sign-off file's typical resistance per square
  (`Signoff.poly_resistance`: 7.3 ohms on gf180mcuD, 48.2 on sky130A), which the
  matching test's action already loads. A finger's gate enters the poly over its
  whole channel, however its poly is cut into shapes, and the poly outside the
  channels, as a bar that gates several fingers, is wiring: no model holds it,
  and the extraction extracts it.

- A finger's source or drain enters at the contacts of its region of diffusion,
  as a MOSFET's model holds its diffusion's resistance, by nrs and nrd: meshing
  it would count it twice. A resistor's end enters over the whole of its head,
  one node, where its own class's model holds its heads (`heads_in_model`, every
  resistor class of both PDKs), whichever group the rule compares, a resistor's
  on a transistor group's net too, and the poly beyond a head, as a run of it to
  another device, is wiring. Where a unit's terminal alone enters such a region,
  its contacts are joined, as the region is one conductor. Where several do, as
  on a strip of diffusion between two members' fingers, each is at the contacts
  nearest where it enters, a contact as near two being both's, and none are
  joined, so that one member's unit isn't another's node. Other regions, as a
  tap row's diffusion, stay joined by their metal alone, as the network has
  them. A capacitor's current enters its plates where they face each other.

- A member's wiring is its units' in parallel to the node, times their number,
  as the current shares them: their harmonic mean, n / sum(1 / R), so that a
  ratioed group is compared unit for unit, and a poorly wired unit weighs little
  beside a well-wired one (a member of one unit at 10 ohms and one of two at 1
  and 19 have the same mean, and 10 and 1.9 ohms per unit). Its units are those
  whose inlets carry its current: a passive in parallel with others of its cell
  and size on the same local nets, a capacitor's top and bottom plates the same
  way round, has its pool's, each a share of its current, so that its wiring is
  the pool's ("A group of resistors or of capacitors is measured by the same
  rules, ...", below, its checks that share a current).

- The node is the net's pins, where a parent joins it, as the drops take it; on
  a net without a pin, its other devices' terminals, and the members' own other
  terminals on it, but for a MOSFET's bulk and a resistor's body, which carry no
  current, by the device's kind; a capacitor's b and a resistor's b are live
  ends. On a net with neither, nothing is compared. A unit on the node's own
  region is at it. A net where no metal joins any member to the node, as in a
  cell not yet routed, isn't compared; one where the metal and the units'
  regions join some units and not others is one that the network can't follow,
  which the rule reports as not measured, naming the units, and which fails it.
  The rule names what it didn't compare.

- A placed block's group that the parent measures (below: of a cell that no
  block's own test checks, or for a caller that gives no tested cells), on a net
  that is a port of its block's module and that has no pin in the measured cell,
  as a parent's internal net, is measured to the terminals outside the block,
  where the parent joins the port, as its own test measures it to the port's
  pin. The block's other devices on the net, as a filler capacitor beside the
  members or a second group's members, and the members' own other terminals, are
  no node. They are the devices whose flat names begin with the block's path's
  (`cell_tree::flat_name(path, "")`, `XX1.XX3.`, its dot keeping `XX1.XX30.`'s
  out). They still enter their regions: a region that a member shares with them
  is shared as before, its share theirs, which joins no node, and a head that
  its model holds stays one node. A port that nothing outside the block joins
  has nothing but the members on it, as an unconnected port, and isn't compared.
  The block's internal nets, as a differential pair's tail, and the top's own
  groups keep every other terminal for the node (`wiring.rs`'s `Placed`).
  *Rejected:* every other terminal for the node on such a net, as before (a
  parent that hid a block's port, as an ADC hides its capacitor array's `top`,
  made the array's filler and its other groups' plates the node: the array's
  least plates were measured to 1,023 plates above them, and a test's two
  resistors 48 % apart to a filler beside one, a failure that no wire of the
  parent's made); the block's devices left out of their regions (a member's
  share of a region that it shares with them would grow, and the region's
  contacts change hands, where only the node is wrong); the block's pins for the
  node (a parent's wire to the port is the members' wiring too, which the
  block's own test doesn't see).

- Resistance stands in for the widths and lengths that MP.6 names, and doesn't
  establish them: a wire twice as wide and twice as long has the same resistance
  and twice the area, and so another capacitance, and a contact's or a via's
  resistance, which every member's wiring has, dilutes a difference in the metal
  (on sky130A, where contacts are most of a source's wiring, the OTA's load is
  2.79 % apart where it is 46.9 % on gf180mcuD). The wiring's capacitance is the
  extraction's, which the symmetry test compares where a group asks for the same
  coupling or the module for parasitic symmetry.

- 10 % is a tolerance of Ledare's own, and what supports it is what today's
  blocks measure, which leaves it a narrow margin, and none for some wiring that
  is unalike. Wiring that a layout mirrors or repeats unit for unit measures 0 %
  for the mirrored pairs and up to 8.46 % for a ratioed current mirror's
  sources. Wiring that a pin or a feed on one side, or an array, puts unalike
  falls short from 11.2 % up: the current mirror's gates, fed from M1 along one
  bus, 11.2 to 21.7 %, the low-offset OTA's load's gates on gf180mcuD, 13.9 %,
  the gf180mcuD OTA's load, whose vdd pin is on M3's side, 15.9 and 46.9 %
  (`ota_fast` and `ota`), and the arrays' and the folded cascode's bias groups'
  14.1 to 48.9 %. But some unalike wiring passes: the mirror bank's gates on
  sky130A, fed from one side, 8.58 %, and the low-offset OTA's load's gates on
  sky130A, 9.84 %. The figure itself is the lower end of GF180MCU's 5.3 item 2,
  "increase the minimum line and space values by 10% to 20%", a rule about
  widening least widths, where the number comes from, not its evidence. The rule
  names the figure as Ledare's.

- A group of a block placed directly, as the cell that the block's own test
  checks, has its same wiring from that test's measurement as it stands
  (proposals/done/hierarchical_matching.md, step 3; "A placed block's groups are
  measured in the parent, ..."): its value, verdict, each shared net's spread
  and its words, in the block's names, which the report labels by the instance's
  path, `(names of X1)`, its shortfall the block's, which the block lists,
  whatever the parent joins to its ports: the CDAC's in the DAC comparator is
  the CDAC's. The parent measures the same wiring of its own groups alone and of
  cells that no block's own test checks (its own unit cells), as the symmetry
  test compares no placed block's group, so it builds no network, of any net,
  where no such group asks for the rule. Given its children's evidence, the DAC
  comparator's report builds none and took 0.011 s and 16 MB, where it took
  0.057 s and 28 MB meshing the CDAC's and the comparator's nets again
  (2026-12-17, optimized builds). A cell drawn elsewhere, which no network
  reads, is refused only where one is built. On 2026-12-17, 31 of the 483
  reports changed, each in a placed block's same wiring alone: the block's own
  value where the parent's differed (the DAC comparator's CDAC halves 55.1 % by
  themselves, 54.6 % measured to the parent's `topp` and `topn`, on gf180mcuD),
  the words the block's, labelled; no verdict, owner, level met or error
  changed, and no exceptions file. A parent's wiring to a block's ports goes
  unchecked: a parent that feeds one end of a block's long or distributed pin,
  which the block's own test meets whole, is held only by what its own
  simulation, electromigration and drops model, none of which asks for symmetric
  feeding; what a parent owes a block's pins is interface work for later.
  *Rejected:* the block's groups measured in the parent, as before (to the
  parent's pins, or on a pinless net to every other terminal, the block's filler
  and other groups' plates among them; the whole chip's supply meshed for a
  leaf's pair, as an ADC's `vss` and `avdd` for its comparator's; and a long
  wire of the parent's to a port, common to every member, shrinking a pair's
  spread, a 66.8 % shortfall of the block's measuring 3.68 % past 312 ohms, or
  making a ratioed group fail, one of 0 % measuring 12.3 % past 10 ohms, where
  the block's own test measures the block); the block's network meshed in each
  ancestor and grounded where the parent's metal touches its pins (the CDAC's
  1,024 plates meshed in every ancestor, and a parent's unalike wires to two
  pins still unseen).

- The check builds the networks of the shared nets of the groups whose same
  wiring it measures, and a cell whose nets the electromigration check can't
  read, as a MIM's top plate over no bottom plate, has the report say why rather
  than measure. It builds them with the electromigration check's crate
  `em_network` (`em_network::networks_without_sections`, skipping
  electromigration cross-sections while keeping all graph, contact and pin
  fields bit-for-bit identical), apart from what that check simulates, so that
  the matching check holds no simulator. Its inlets read the fingers that the
  check recognised when it read the cell
  (`signoff_electromigration::inlets_holding_with_fingers`), whose diffusions
  are indices of the same tree's flat shapes, rather than recognising them
  again: a second recognition of the same tree finds the same fingers, at the
  cost of another flat pass over the whole cell. *Rejected:* an optional fingers
  argument on `inlets_holding_with_modules` (its other callers would each pass
  none). To bound memory and runtime on large multi-group nets (such as a
  capacitor array's shared top-plate bus), `matching_measures::wiring` applies
  three measures:

  - It collapses dead-end single-entry regions unconditionally when the net and
    region are numerically safe (every non-self-loop edge in the net has
    strictly positive finite conductance, every node has a finite incident
    conductance sum, whole-net `max_u abs_diag[u] ≤ 1e7 × g_min_net`, and each
    contracted region `S` has at least two nodes, is disjoint from the grounded
    nodes and from every other contact region, is entered by at most one inlet,
    attaches to the rest of the net through a single boundary vertex, is
    internally connected, and satisfies
    `|S| × max_{u ∈ S} abs_diag[u] ≤ 1e7 × min(g_boundary, g_min_incident, g_min_net)`).
    In exact arithmetic KCL forces zero current into an unexcited dead-end
    region so the effective resistance matrix is unchanged; the whole-net and
    per-region positivity, finiteness, and `1e7` conditioning checks bound the
    floating-point perturbation from eliminating `S` to `O(1e-9)` (well inside
    `NOISE = 1e-7` and `TIES = 1e-6`), retaining the original uncontracted
    system whenever an ill-conditioned conductance ratio anywhere in the net,
    non-positive edge, ungrounded island, or overflowing diagonal could shift a
    finite answer or change a refusal.
  - It caches sparse factorizations in a bounded cross-net LRU cache keyed by
    `(grounded, extra_whole)` (at most 4 nets and 250,000 combined unknown rows
    across multiple nets; a single net larger than the multi-net node budget
    still caches itself alone for repeated groups on that net), releasing any
    stale factor on a key change and evicting LRU entries before preparing or
    factoring a replacement.
  - It solves one terminal column at a time with a single reusable `rhs` and
    workspace rather than allocating a `rows × terminals` potential matrix,
    deduplicating identical active unit contact sets, batching distinct dense
    `m × m` unit blocks under a 16 MiB soft memory budget (with any larger
    single unit solved in its own batch of one), reserving dense block and solve
    buffers fallibly, tagging each solve with its sorted terminal column index
    via `solve_column_with`, and deferring dense `Singular` errors until every
    sparse terminal column has been verified in sorted order.

  The electromigration check's planner links no network crate
  (`plan_crates_test`), so that an edit of the network reruns no plan.

As intents are part of a module's content, the intent renames every module with
a moderate or a precise group, whose simulations rerun, the cost that the user
accepted for `NoMimAbove`, `NonMinimumSize` and `SameWell`. On today's blocks
the CDAC's top plates (48.9 and 46.3 %), the current DAC's gates on ibias (23.8
and 22.9 %, and on gf180mcuD its sources on vss, 22.4 %), the folded cascode's
three bias groups (18.8, 34.1 and 17.1 %), the mirror bank's gates on gf180mcuD
(59.3 %), the current mirror's gates (11.2 to 21.7 %, in every variant), the
gf180mcuD OTA's load (46.9 and 15.9 %) and the low-offset OTA's load's gates on
gf180mcuD (13.9 %) fall short, which they list, each with why.

Gates are compared, the user's decision, as the wiring's resistance matters
while a gate charges, though no DC current crosses it, and a block that can't
meet the rule on a gate's net lists it, with why. No other check of a group
holds a net that its gates share: `ParasiticSymmetry` compares mirror images
only, and a module opts into it; `EqualCouplingPerUnit`, precise only, measures
the drains' capacitance to the shared net; `WiringDropMatch` is DC, at which the
gates come out alike. *Rejected:* the gates left out, or compared only where a
group states a dynamic need (MP.6 would then hold for no gate); the mean of a
member's units (it passes a member whose units are wired one near and one far,
though their current takes the near one); every region's contacts joined (a tap
row's diffusion would carry a rail's current ideally); a region's contacts
joined where several units enter it (a bar of poly that gates two members would
make them one node, whatever their metal); on a bar of poly, each finger at the
bar's contacts nearest its channel, as on diffusion (it takes the bar's poly for
no conductor, so that a finger's wiring follows how many of the bar's contacts
are nearest it, which on sky130A, where a contact on poly is most of a gate's
wiring, put the current mirror's fingers 41 and 55 ohms a finger apart at 4
contacts and 3, and it hides a finger far along a bar from every contact); the
diffusion meshed too (the models hold its resistance); the poly meshed or not by
group, not for a group of resistors whose models hold their heads (a resistor on
a transistor group's net then entered at its body's edge, its head's poly wiring
common to the members, and a resistor group's poly beyond its heads joined its
heads, no wiring); a net that the network can't follow left out (a member could
drop out of the comparison and pass); the same metal's intent (metal over the
gates is MP.5's surroundings, not a connection; one intent carrying two rules,
as decisions 18 and 20 of proposals/done/signoff.md refuse); the drops' intent,
`WIRING_DROP_MATCH` (an electrical intent, which the symmetry test holds from
the extraction at a DC state's currents, weighs no gate and needs a DC state,
where MP.6 asks for the geometry; and one intent would carry two rules of two
tests); minimal groups too (the bias and tail mirrors whose mismatch is a small
part of their block's error, as for MP.9); the wires' widths and lengths
compared layer by layer (attributing a net's shapes to a member's connection has
no answer where the members share a strip or a mesh, and a resistance weighs
each layer's widths and lengths as the circuit sees them); the junction of the
members' paths for the node (it moves with the rest of the net's wiring, and a
pin, which a parent joins, is where the drops take the node too); the other
devices' terminals for the node on a net with a pin (a supply's other devices,
beside a member, would be its node); a figure from the drops' mismatch (the rule
has no current to weigh a resistance by, which the drops do); comparing a
member's units' wiring with each other (MP.6 asks it of identical nodes of the
pair); no figure, the wiring alike (a ratioed group's units can't be).

**A precise group asks for no unrelated conductors, GF180MCU's MP.10: no other
net's metal, poly or diffusion over or under its gates, strips and plates, but 1
% of their area, `NO_UNRELATED_CONDUCTORS` (`NoUnrelatedConductors`), which
`NO_UNRELATED_METAL` became (G4 of proposals/done/pdk_rules.md).** GF180MCU's
MP.10 reads "There shall not be any unrelated (not as a direct part of the
device or its direct connection) conductors (metal, poly or salicided
diffusion), over or under the matched pair devices", and its 5.4 item 3 the same
of "the precision matching components (resistors, capacitors and transistors)".
The rule, `no_unrelated_conductors`, reads every conductor of another net than
the member's terminals' over or under each unit: the metals, a MIM's top plate,
poly, and diffusion and taps of a net, as a channel's diffusion and a resistor's
body have none; a plate's on every one, those under its bottom plate too, where
the same metal reads those above it alone. Its value and tolerance are as
before. Over a channel, another net's poly or diffusion is no finger that
fingers.py recognises, so the report fails there, as for any channel that isn't
a device's. The enum keeps its number, so the rename renames no module; the
listings and words name the rule anew. On today's blocks it finds nothing that
the metal over the gates didn't: no poly or diffusion over or under a group's
unit, and nothing under a capacitor's bottom plates, on either PDK. *Rejected:*
an intent of its own for poly, diffusion and what lies under (MP.10 is one
condition, which no group would ask for in part, and a metal over a gate would
fall short of two rules); the old name for the wider rule (a rule named for
metal that a poly or a diffusion fails); every preset (MP.10's "precision
matching components" are precise groups, as 5.4 item 3's are).

**A drawing's waiver of a matched group's keep-off covers that drawing's
conductors alone: the matching report gives each drawing's conductors over or
under the group its share, and each waiver its drawing.** A waiver
(`allow_unrelated_conductors`; routing.md, "The lowering keeps other nets'
routing off the gates of a matched group ...") lets one drawing's routing cross
the group: the lowering of the drawing that states it. So no unrelated
conductors records, for each drawing whose conductors of other nets lie over or
under a member's units, the largest share of a member's area that its own
conductors cover (`MatchingRule.crossings`), each conductor's drawing by its
path in the report's cell (`Shape.scope`, composed with its instance's path, as
`Cell.flat` names it), and the group records each drawing's waiver at that
drawing (`MatchingGroup.waivers`): of every cell that encloses the group, the
holder and each cell that places it, at any depth, the report's cell among them,
its own and each of its flattened subcells', nested ones too. The holder names
the members by their names, and an enclosing cell by their paths from it, as a
parent waives a placed block's group ("X3/M1" in X1's cell, "X1/X3/M1" in the
report's), which its lowering holds by default (routing.md, "The lowering keeps
other nets' routing off a placed block's matched gates, ..."). So a parent's
waiver covers its own routing over the block, never the block's own drawing, as
a block's waiver covers its own and never its parent's (the user's decision of
2026-11-22). The sign-off table names each waiver with its own drawing's share,
on the line of no unrelated conductors alone, whether the line passes or fails,
and, beside a group that a drawing waives, each other drawing's share as what no
waiver covers, in words of the conductors over or under the group's units, a
transistor's gates, a resistor's strips or a capacitor's plates. A block that
restates a waiver for its straps over a subcell's group, as the folded cascode
cut into subcells does for M1/M2, M3/M4 and M9/M10, covers its own m4 straps,
and each subcell's waiver its own m3 columns. The verdict is the rule's, as
before: a waiver changes the keep-off, never the measure, and a shortfall is
listed by the block. A group that several diagrams draw is the block's own
layout's to waive (routing.md, "Waivers of a matched group across a cut"), so a
subcell's conductors over it are named as what no waiver covers; and so is a
group of which a subcell draws a member in part, some units of a capacitor that
other drawings draw the rest of (routing.md, "A subcell's part is a cut of its
block's circuit, ...", its bullet "A capacitor drawn in part"): the block's own
layout waives it, and a tile's own conductors over its units are named as what
no waiver covers, as the block's waiver covers its own drawing alone.
*Rejected:* the first waiver that names the group for every crossing (the
block's restated waiver took the subcell's columns, and the report credited
every crossing to the block's whole drawing, the subcell's waiver never read); a
block's waiver for its whole cell (it would explain a subcell's routing that the
block's lowering never drew, as D4 holds a reason to what its own drawing draws,
and as a subcell's waiver never covers its placer's metal); a share for each
waiver read from the conductors' places (the drawing that drew a conductor is
recorded, not inferred); a child's waiver read as covering its parent's routing
over it too (the child's reason doesn't explain the parent's wire, and the
parent's lowering, which holds the group by default, would have added metal that
the report then charges to the parent); the holder's waivers alone (a parent can
only waive a placed block's group in its own cell, whose drawing crosses it).

**Every matched group asks for the same contact positions, GF180MCU's DFM.10, in
every preset: each member's contacts stand in its sources, and in its drains, as
every other member's do, their number equal and their places within 10 nm,
compared as whole distributions per unit.** `SAME_CONTACT_POSITIONS`
(`SameContactPositions`), a geometric intent of its own, held by intent on every
PDK. GF180MCU's 5.2 DFM.10 says of identical devices that "T2 to T3 matching is
better than that to T1, T1 will have higher drain resistance due to contact at
the active corner", a guideline that no deck codes. G20's contact coverage holds
DMF.4's widest stretch without a contact on every source and drain, but no
figure that a region of every width can meet holds a corner contact on a narrow
one: at MP.9's least width, 0.44 um, a corner contact leaves 0.15 um, within
0.305 um (pdks_and_tools.md, "gf180mcuD's contact coverage is Ledare's rough
estimate ..."). DFM.10 asks for the members alike, not for a figure, so the rule
compares them. On each side of each finger's channel that diffusion with a net
touches (`contact_places`), a source or a drain by the finger's source side
(`Finger.source`), or either where they are one net: the number of its contacts;
along the gate over the channel's width, the offset of their span from the
width's middle, the same for mirror images, whose resistance is the same, and
the widest stretch that no contact reaches; and across it, the nearest contact's
distance from the gate and the farthest one's, so that a column more or less
beyond the nearest tells. The offset is taken of twice the contacts' middle and
twice the width's, apart, in integers, before it becomes a float, so that it is
the same wherever a finger is placed and however it is turned, as a parent
compares a placed block's group, measured where it places it, with the block's
own measurement (proposals/done/hierarchical_matching.md, step 4); within 2^51
nm it is the same to the bit as the floats' difference that it replaced. Where
channel-adjacent non-empty-net diffusion rectangles overlap zero contacts
directly (`on.is_empty()` in `matching_measures::contact_places`),
`contact_places` expands those rectangles to their connected same-net diffusion
components before collecting overlapping contacts (excluding netless channels
and `"tap"` shapes), so a matched narrow Case A stepped finger whose channel
touches only `narrow` while the shared cut sits above it on `wide` (such as
`220 ~ 700 nm` ordinary or `220 ~ 830 nm` butted on gf180mcuD) still measures
the shared contact (`count = 1`, exact `offset`, `widest`, and gate-to-cut
distances), while every straight stepped row where `narrow` already overlaps a
cut (such as `420 ~ 1500 nm`) stays bit for bit unchanged and bare uncontacted
regions remain at zero contacts. A side without a contact counts as none, at its
region's far end. Each member's sources are compared with every other member's
sources, and its drains with their drains, each quantity as a distribution: each
member's values sorted, a value standing for its share, compared on every
interval between the breakpoints of any member's (`_distributions_apart`), so
that a ratioed group compares per unit. The numbers of contacts must be equal;
the value is the largest difference of their places, of any quantity, and the
rule passes at 10 nm or less (`CONTACTS_NM`), two steps of both PDKs' 5 nm grid,
the common centroid's tolerance, as the rows draw every member's contacts alike.
A corner contact at MP.9's least width, CO.4's 0.07 um from the region's end,
stands 40 nm from a centred one's place on gf180mcuD, and about 85 nm on
sky130A's least diffusion, 0.42 um, with its 0.17 um licon. Measured on main
before it was held, every side taken together: all 124 matched transistor groups
of both PDKs' layouts, 67 on gf180mcuD and 57 on sky130A, differed by 0 nm on
each quantity; moving one member's own contacts 40 nm along their gate, in a
copy of the StrongARM's cell, showed 40 nm on M7/M8 and on M1/M2. Held as it is,
every block's matching test passes. No other rule holds a matched transistor
group's contacts' number: G17's is a tap row's, and the matched cuts hold each
cut's metal. Minimal asks for it, and with it every preset, as MP.13's same
well, since every layout meets it and DFM.10 asks it of any identical devices;
the matching test holds it as `same_contact_positions`, last, as the intent's
number orders a group's rules. A strip and a plate have no source or drain
beside a gate, so the rule doesn't apply to them, saying why ("A group of
resistors or of capacitors is measured by the same rules, ..."). It reads the
cut layers whose `below` names the sources' and drains' diffusion, the
descriptor's, which the report loads where a group asks for the rule.
gf180mcuD's sign-off file names it among its matching guideline rules, by
DFM.10's prose key in the DRC package's ledger. As intents are part of a
module's content, the intent renames every module with a matched group, whose
simulations rerun. *Rejected:* every side of a member taken together (M1's
source centred and drain 40 nm off, M2's the other way round, read alike, though
their drains differ, DFM.10's case); the members' sides sampled at the most
sides' quantiles (MA's two drains 0 and 40 nm off centre and MB's three 0, 40
and 40 nm read alike, though a share of MB's that MA lacks is off centre);
places alone (two columns of contacts against three, the nearest in place, read
alike, though their number and resistance differ); the members' means (one
corner contact among a member's four sides moved its mean by a quarter of its
offset: a 40 nm shift of the StrongARM's M7's own contacts, most of its sides
shared, moved its mean by 10 nm, the tolerance); each member's worst side alone
(the same shift showed nothing, as M7's and M8's worst sides stand as far off
centre where they share diffusion with wider devices); a figure of Ledare's for
a contact's distance from the region's middle (DFM.10 compares devices, and a
figure that every region meets would pass a corner contact, as G20's does); a
relative tolerance, as the diffusion lengths' 2 % (2 % of an 8 um finger is 160
nm, where a corner contact differs by 40 nm); moderate and up alone (it would
leave minimal groups unheld, where DFM.10 asks it of any identical devices);
unconditionally expanding channel-adjacent diffusion rectangles to connected
same-net components in `contact_places` even when direct contacts exist (would
change measured contact sets on existing straight stepped rows such as
`420 ~ 1500 nm`).

**A group of resistors or of capacitors is measured by the same rules, from its
units, a resistor's strips and a capacitor's top plates, which the check
recognises in the drawn cell by the PDK's layouts of them; a rule that guards
against what its kind doesn't have passes, saying why, and the block can't list
it (G5 of proposals/done/pdk_rules.md).** GF180MCU's 10.6.1 names capacitors and
resistors among matched pairs, and its 10.6.2, MP.1 to MP.13, and G.MIMTM hold
them as transistors. The blocks' groups of passives ask for the intents'
properties already, which name what a layout does, not how a transistor does it,
so no block-facing API changes. passive_shapes.py recognises a strip, a body of
a resistor layout without a net with heads of one net each on two opposite ends,
and a top plate over bottom plates of one net, for the matching test and the
electromigration check alike; signoff/passive_units.py gives each its device, by
its cell's record of it or, in a cell that records none, by its nets (below).
The rules read units where they read fingers, the same metal over a plate on the
conductors above it alone and its no unrelated conductors on every one over or
under it, the same well, MP.13's, a strip's body where it reads a channel
("Every matched group asks for the same well, ..."), and the same wiring,
MP.6's, from a strip's heads and a plate ("A matched group from moderate up asks
for the same wiring, ..."). Of what a unit is: unit devices, one size and a
strip's heads of the same cuts, MP.1; gate direction, every strip's current one
way; current direction, each member's fraction of strips with its terminal a
first alike, a schematic naming, as a transistor's source is (GF180MCU's own
sample alternates a resistor's strips, which this allows); dummies, an identical
unit, aligned, beside each long side of a strip and each side of a plate, as
near as the group's widest gap between its own facing units, across its current,
or, where none faces another, on any side, a reach of Ledare's own; compactness,
another device's strip, plate or finger in the array, for a group of transistors
too, as MP.11 asks of every device. The same diffusion lengths and well edges
don't apply to a strip of the gate's conductor, by its layout's head layer, nor
to a plate, nor the gate and current directions, the same well or no MIM above
to a plate; a group of strips of another conductor that asks for them isn't
checked, as no rule measures them on a strip. Every tolerance is the
transistors' own. MP.6's and MP.12's drops and coupling are the symmetry test's
(G29), and MP.6's wiring the same wiring's. A placed cell that records each
strip and top plate that it draws, with its device (layout_library.md, "A cell
records each strip and each top plate that it draws, ..."), gives each unit that
device, decided by the user (2026-12-16): the entry of the unit's kind at its
exact rectangle, which the unit takes once (model/unit_record.rs's `Record`, of
signoff/passive_units.rs's kinds). An entry is unique by its kind and its
rectangle: a strip and a plate may share a rectangle, and two strips or two
plates may not. The record names the device alone. The unit must still be on its
device's nets, a resistor's ends either way round and a capacitor's plates top
first, and drawn on its class's layers, its terminal a's side read from its own
device's a; where the devices on its nets are of several sizes, of its device's
size in its device's frame, a plate read across where its cell records its turn;
and where they are of several classes drawn on its layers, under the markers of
its own class of those that tell them apart, as the electromigration inlets read
them (passive_shapes.rs's `distinguishing_markers`). Where the devices on its
nets are of one size, a unit of another is its device's, for `unit_devices` to
measure. Every entry must name a PDK resistor or capacitor of the cell's own
module and be taken; a plate whose turn the cell records must be drawn and be
its turn's device's; and every device, a tied-end dummy as any other, has its
own multiplier of units by its own name. A record that falls short in any of
these is an error that names each problem, and the cell is to be drawn again: no
unit falls back to its nets, as a cell that records some units is one that the
rows drew, which record them all. Two devices of one cell and size on the same
nets that a record swaps can't be seen, nor can a strip's body net, which its
heads don't show. A placed cell that records none, drawn before the record or
built by hand of Python's `Drawing`s, gives each unit its device by its nets:
passives in parallel in its module are refused by the recognition, whole, two
capacitors on the same plates' nets the same way round or two resistors on the
same two nets, whatever their sizes or cells, and tied-end dummies are told
apart by size and pooled where they are of one size. Its refusal of two
capacitors of one cell and size on the same plates' nets the same way round says
what to write: one capacitor with their multipliers' sum, which a layout may
draw in several subcells and fill exclusions, unless an intent needs the two
apart (routing.md, "A subcell's part is a cut of its block's circuit, ...", its
bullet "A capacitor drawn in part"); of two sizes or cells it gives no advice,
as one device can't stand for them, and two back to back are two devices,
recognised. With each unit its own device's, compactness finds another device's
strips and plates by its own name, a group whose members are in parallel is
measured, a finding of the routing over resistors is the device's whose strip it
is, and the matched cuts take a matched resistor's strips from the same record
("The matched cuts hold each matched device's contacts, ..."). The checks that
share a current over units keep their pools, decided by the user (2026-12-16):
the same wiring rule's inlets and the electromigration and poly current checks'
shares spread a passive's current over the strips or plates of the passives of
one cell and size on the same local nets, a capacitor's top and bottom plates
the same way round, equally a unit, and the symmetry test's drops a sub-pool's,
of one cell and size on the flat netlist's same nets, a capacitor's plates in
order, over its cards ("The symmetry test's drops attribute each extracted card
...", above), as units in parallel of one size carry equal shares of the current
between their nets; the record tells their places apart, not their currents. The
post-layout spec's dealing of a pool's cards to its devices (simulations.md,
"Populations") is as it was. *Rejected:* intents of their own for passives
(block-facing API, for properties that the existing ones name); the drawing
code's account of what it drew (the check would trust the code that it checks);
recognisers of their own in matching and in the electromigration check (two
readings of one drawing, which disagreed on a strip's heads); the layers in the
check's code (a bottom plate is `m4` on gf180mcuD and `m3` on sky130A, which the
descriptor states); recognising passives in a circuit that has none (nothing to
count, and a stray shape would fail it); leaving a rule that doesn't apply out
of the report, or reporting it unmeasured (a reader couldn't tell it from one
that the group doesn't ask for, or from a missing figure, and a listing of it
would get the wrong error); applicability by the device's kind alone (a
diffusion resistor would pass the diffusion's rules); MP.13 as one body net in
the circuit's validation (a guideline as a refusal that reads the schematic, not
the drawn cell, which a strip across a well's edge would pass); each strip's
current one way in every member (it refuses GF180MCU's own sample); a reach of
the dummies from a figure (no source gives one); pooling passives in parallel in
the recognition and listing a group with such a member as not checked (every
other reader of a passive would take the pool's units for its first device's);
refusing a matched group of passives in parallel where the circuit is validated
(it reaches blocks without a layout, in two validators, and two capacitors in
parallel beside a symmetric pair of the two state something); a unit's device by
its nets where the record misses it, or a cell's record taken where complete and
its nets elsewhere (a record that misses a unit, names one twice or contradicts
the drawing is a drawing's fault, which a fallback would hide, and its other
units' devices would rest on it); the record's device trusted for the unit's
nets, layers and size (it is the drawing code's account, which the check holds
to what it can read of the cell); `Geometry.units` or `Cell.turned` for a unit's
device (the one counts a subcell's units by pool and the other records only
turns); each member's own share of a pool's current by the record (units in
parallel of one size share their current alike, and the drops' attribution of
cards to members is the symmetry test's own).

## The electromigration test

**A layout's wires and cuts are held to the PDK's electromigration limits by a
check per block and PDK, at the DC states and over the periods of the activities
that its spec declares, at every MOSFET corner with every passive corner and
each supply that its use states.** Its action,
`<block>_<pdk>_electromigration_report.binpb` of
`:<block>_<pdk>_signoff_reports` (ledare/signoff/electromigration), which
`_layout_checks` in ledare.bzl makes beside the symmetry and matching checks for
every block with a layout, with its test, `:<block>_<pdk>_electromigration`,
reads the cells and the circuit that the layout action drew (LedareLayoutInfo),
and each DC state's and each activity's device currents (specs.md, "Hooks, DC
states and activities") from a pool of its own,
`name_<pdk>_electromigration_simulations` (`electromigration_simulations` in
ledare/spec/simulation.bzl), which its program plans from the circuit, its
extraction ("Sign-off simulates the netlist that a target's spec check simulates
after layout ...", below) and the use: a DC state in two stages, the operating
point with the block under test, then each device held at its terminals'
voltages (ledare/signoff/measure/transform.rs), and an activity in one, its
transient (below), as cached actions keyed by their requests. Rules write the
action's arguments and the test's from LedareBlockInfo and LedareLayoutInfo, as
the symmetry check's. It isn't a case of the spec: it changes nothing that a
spec measures, and its shortfall isn't one of `postlayout`. It simulates each
state at the use's junction temperature and each supply that the use states, at
every combination of a MOSFET corner and a passive corner (specs.md, "A use
states where its chip runs for its lifetime, ..."; pdks_and_tools.md, "Corners
vary MOSFETs only; ..."): `corners() * passive_corners()`, the typical ones
first, a bench of the pool each for the DC states and one for the activities
(`conditions_of`, `catalog`). The use's supplies are simulated as it states
them, never capped as a test's are (`use_supplies`; specs.md, "A supply that a
test states is capped at the highest that the PDK's voltage figures allow,
..."). It takes, wire by wire, the worst of every state and activity at every
condition, as wear follows the largest current that a block sustains, which the
corners and the supply move, and not alike for every net: the MOSFET corners a
transistor's, the passive corners a resistor's, the voltage divider's 1.24 times
as much at low resistances (proposals/done/electromigration.md, steps 3 and 8).
A circuit without the PDK's resistors and capacitors is simulated once for its
five passive corners, and one with only one passive kind simulates once per
equivalence group where the PDK tags passive sections by kind (5 to 3 on
GF180MCU; ledare/toolbox/ngspice/docs/decisions.md, "A circuit without the PDK's
resistors or capacitors ..."), at a DC state or over an activity, which its pool
plans and reads as one stored entry per group, each condition's reading sharing
it ("A sign-off pool of a check of a layout plans, simulates and reads one
stored entry ..."), and a state at a condition whose currents into a net's metal
repeat an earlier one's, as at every passive corner of such a block, is solved
once, and the earlier one named. Its ElectromigrationReport
(signoff/electromigration/electromigration_report.proto) has, for each net that
carries current, 1 pA or more (less is leakage), its largest current; for each
layer of its metal, its worst cross-section against the limit, with its length
(the wire's width), place and the drawn shapes that it crosses, and for each cut
layer its worst cut, each with the state, the condition, the set of resistances,
the exit and the figure (below) that put the most of its limit through it; and
every wire and cut over its limit (below). The layer's worst location and each
over-limit wire's worst cross-section are judged the first in network order
within `_ROUNDING` of the largest figure; a tie across the limit keeps an
over-limit location, so rounding never hides a failure. Where several put as
much through it within rounding, it is judged by the earliest in the order that
the check takes them, and named by the first of the tied, apart (below, "Of tied
places, the first is named"): the sets of resistances, typical first, then the
exits, then the conditions, the typical MOSFET corner first, each with the
typical passive corner first, and the use's supplies in its order, then the
states, in the spec's order, and the activities and their figures; so a current
that the MOSFET corners don't vary, as a resistor's, names the typical MOSFET
corner, and one that the passive corners don't, as a transistor's, the typical
passive corner, which the condition's description leaves unsaid. The report also
says, for each DC state that holds an input of a differential pair above its
mirror image (specs.md, "A block with a differential pair at its inputs declares
its steered states, ..."), how the pair splits its current: of the current
through the drains of the pair's MOSFETs, in a block on its axis too, the share
through those on the input held high, at the condition where it is the most
even, for people, held to no threshold, which would be a framework constant, so
that a reviewer sees that the state steers. *Rejected:* a case of the spec (as
above); drawing the layout again, as the matching test once did (the folded
cascode's takes 363 s); the symmetry test's nominal operating point at 27 °C
(the limits are the use's temperature's, and the currents change with it); the
typical corner and the nominal supply alone, as step 2 simulated them (they miss
shortfalls that other conditions find; proposals/done/electromigration.md, step
3); the corners that move a block's currents most, as tt, ff and ss (which
corners count is the PDK's models', not the check's: a use can't choose its
die's corner); typical resistors and capacitors at every MOSFET corner, as steps
3 and 4 simulated them (the voltage divider's worst wire at 1.60 of its limit
where low resistances put it at 1.99, and its resistors' heads' contacts within
their limit where they fall short); the passive corners whose resistances differ
on a PDK, as GF180MCU's "hh" and "hl" don't (the check would choose corners for
the PDK, and SKY130's "hh" and "hl" differ in its metals' resistances, though
not in its poly resistors'); one bench whose measurements take the corner and
the supply as arguments (a bench is at one condition, whose PDK's models
simulate it).

**Sign-off simulates the netlist that a target's spec check simulates after
layout, its extraction with the wiring that its `pex` states, and reports what
it finds by the schematic's devices.** The checks that read the electromigration
check's pool, the wires, the voltages, the hot carriers, the diode bias, the
resistors' currents, the poly and the high-voltage wells, judged the schematic's
currents and voltages until 2026-12. The wiring's capacitance is most of the
load of a small transistor that switches: the StrongARM's latch carries 57 %
more RMS current with it on gf180mcuD, and a charge pump's 67 %, one transistor
of it 11 µA in place of 0.5; and the voltage of a device moves with the drops
and the coupling around it, by up to 0.25 V in the pump. So a check of the
schematic passed wires and devices that it should have measured further.

- **The netlist.** The pool's planner is given the block under test that the
  spec's pool after layout planned, `RunnerPoolInfo.block_under_test`, already
  reduced (specs.md, "`pex` states how much ..."), so one extraction and one
  reduction serve both, and a layout that fails LVS is simulated by neither. A
  target without a layout or without a spec has none, and keeps its schematic
  ("A layout-less target's circuit-only electromigration pool ..."). An edit of
  the layout runs the pool again, which it didn't: the price of measuring what
  was drawn. The pools' simulations take as long as the schematic's for the
  logic blocks, up to twice as long for the comparators (21 s of CPU against 10
  for the StrongARM on gf180mcuD), and 17 times for the buck stage on sky130A,
  whose devices have some 650 fingers: 445 s against 26.
- **Units.** A card of a PDK's cell that the extraction gives a device of the
  schematic, a finger or a unit of a passive, by its place or its pool
  (`Annotated.places`, `Annotated.pools`), is a unit of the device
  (signoff/measure/extracted.rs). The metered testbench places each apart, in a
  module of its own card, with its terminals through 0 V sources, and the rest,
  the wiring and the dummies, as one instance whose every node that a unit, a
  port or the schematic names is a port. A dummy is simulated and not checked.
- **Voltages are each unit's**, `M5#X12` in the pool's readings, and a check
  holds a device by its worst unit, under its name in the schematic, so an
  exceptions file names what it named; the current at which the hot carrier
  check counts a device as conducting is then one finger's. **Currents are the
  units' sum**, which the check of the wires spreads over a device's fingers as
  it did.
- **The current that charges a net's wiring** enters or leaves along the wire,
  at no device's terminal, and the check of the wires holds that a net's
  currents sum to nought. What enters the block at the net's port, metered, less
  what enters the units on the net is that current, and it is shared among the
  units' pins by the wiring's capacitance nearest each, by resistance
  (`Extraction.wires`, `wired_current`). It is added for the wires alone: the
  poly is held at the DC states, where nothing charges, and a resistor's current
  is its own.
- **The passive corners** are grouped by the kinds of the devices that the cards
  are units of (`transform::passive_kinds`), as a module of cards alone would be
  taken for one with both kinds, and a block without a passive would be
  simulated five times.
- **The table says it once**, above its lines (`WIRING_INTRO`), where the spec's
  line says that a `pex` reduced the wiring: the netlist is one for every line
  that reads a simulation.
- **What still reads the full extraction or the cells** does so at every `pex`:
  the symmetry check, whose extraction is its own, DRC and LVS.

*Rejected:* the full extraction whatever `pex` says (a target's owner chose what
its simulations rest on, and the table says it); each finger's current against
its own wire (the check's mesh knows a device's terminal by its contacts, not a
card's; it can follow); the units' voltages named in findings, `M5#X12: V_GS`
(an exceptions file would name an extraction's cards, which a redraw renames);
KLU for the metered transient (measured on extractions too: the same results,
and no reliable gain).

**Of tied places, the first is named, apart from what is judged: figures within
1e-6 of each other are tied, so that no solver's last bits name a place, a
condition, a set of resistances, an exit or a comparison, and no tie moves a
verdict.** The electromigration check, the poly currents and narrow poly name,
for each layer, wire, cut and run, the place, state, condition, set of
resistances, exit and figure that put the most through it, and list the wires
and runs over their limits from the worst down; the symmetry check names, for
each rule of a matched group, the comparison furthest over its limit or nearest
it; and the matching check's same wiring names the net whose members' wiring is
furthest apart.

- **Judged as before.** Every verdict, flag (a wire's or run's `over`, a run's
  `critical`), finding, the 1 pA floor, and every figure that a judge reads (a
  wire's value, limit and ratio, a run's current per um, ratio and drop) are
  computed from the measurements as they always were, within `_ROUNDING`, 1e-9
  of the figure itself, where the check rounded (worst.rs's `record`,
  measuring.rs's `first_worst`, poly.rs's run and drop, poly_currents.py's net).
- **Named apart.** Which place, and which state, condition, set of resistances,
  exit and figure, names each is chosen once every figure is in, against the
  final figures: the first of those tied with the most, by the network's order
  of cross-sections and cuts, the order in which the check takes the states and
  the rest (above), and a net's order of its runs, within the judged verdict, an
  over-limit place among over-limit ones (worst.rs's `Names`, measuring.rs's
  `first_named`); a state of another verdict than the place's names none, and
  the judged one names it. Two figures are tied (measuring.rs's `tied`, of
  worst.rs's `TIES` and `NOISE`) where they are within `TIES`, 1e-6, of the
  larger, or both within `NOISE`, 1e-7, of their net's largest of nought, by
  their kind and its unit: a cross-section's current per um, a cut's current, a
  run's drop. So a layer that carries only its net's rounding names its first
  state, and a figure above that floor never ties with one within it but by
  `TIES`. The wires and runs over their limits are listed by their judged
  figures, each next the first by position of those tied with the worst left,
  the over before the rest; a judge that re-holds them by a block's own figure
  lists them so too, by the report's order.
- **The symmetry check's nearest comparison** (signoff/symmetry/groups.rs's
  `worst`) is the first, in the comparisons' order, of those whose excess, the
  difference over the limit, is tied with the most by `TIES`, of the most's
  verdict; of a NaN, which ties with none, the first of the most, as Python's
  `max` named it. Its figures, the shortfalls and every verdict are the
  comparisons' own. The crate holds its own `TIES`, 1e-6, as it reads none of
  the electromigration crate's. mirror_bank on gf180mcuD names M0 against M4 on
  ibias by it, where mirror.py's last bits named M2 against M4, both 32.584 % of
  the limit and 9e-20 V apart (proposals/done/layout_in_rust.md, step 16h).
- **The same wiring's net** (signoff/matching/wiring.rs's `same_wiring`) is the
  first, in the order of the nets that the members share, of those whose spread
  is tied with the largest by `TIES`, or both within `NOISE` of nought, a net
  not measured, of an infinite spread, only with another; its value and verdict
  are the largest's, as the Python judged them. The crate holds its own `TIES`
  and `NOISE`. Two fingers 6.7 µm apart whose drains' routes are their sources'
  reflected name d, both nets 17.0002 % apart, where SciPy's last bits named d
  and faer's s.
- **A named place's figures are its own,** so the report says what that place
  carries. Where they aren't the judged ones, the report gives those apart
  (`judged_*` of electromigration_report.proto's `WireCurrent` and of
  poly_currents_report.proto's `PolyRun`), which every judge reads, the tests'
  (electromigration_reading.rs, poly_currents_reading.rs) and the sign-off
  table's alike.

A solve moves a figure by up to about 5e-8 of its net's largest: faer's Cholesky
against SciPy's LU on every block's reports, the largest a drop along a gate's
poly (proposals/done/layout_in_rust.md, step 16g). The tie is 20 times that, so
another solver, or another order of its arithmetic, names the same; and far
below anything physical. The floor of a net's rounding is the tolerance that a
port starts from (above, 1e-7 of the net's largest), within which a port may
move any figure; twice the 5e-8. A figure that isn't finite ties only with
itself, and names itself as judged; where a NaN is among those listed, which
orders against none, they are listed as base's sort listed them.

*Rejected:*

- The 1e-9 of the figure itself for the names too, as before. A solver's
  rounding exceeds it: faer named another place than SciPy for 82 of every
  block's 2,076 worst wires and 241 of its 380 poly runs, each tied with the one
  before, which is a name chosen by the solver's last bits.
- Naming by the tie and judging the named place's figures. A tie then moved
  verdicts: an earlier tied place under the limit hid one over it, a tied
  state's drop cleared a critical run, and a judge's known bound passed what it
  had refused.
- One tie of the net's largest for every comparison, which a figure of another
  unit or a huge ratio stretched over the net's real currents.
- The floor of nought at `TIES` of the net's largest: on a net whose largest is
  10^6, it tied 0.01 with 0.9, real currents 90 times apart, and named the
  smaller.
- Choosing as the figures came, which kept a figure that a later most left
  outside the tie.
- The worst's figure printed beside the first tied place's name, which would say
  of that place what another carries.

**The limits and the resistances are the PDK descriptor's, as its sources give
them.** They are the figures of its answer to the electromigration hazard,
`Pdk.signoff.electromigration` (pdk.proto; pdks_and_tools.md, "Every PDK answers
every hazard of `Signoff`: ..."), not in `layout`, as no layout generator reads
them, `ElectromigrationRules`: a column of limits per temperature that a source
tabulates, each wire's average current per µm of drawn width and each cut's per
cut, unidirectional and bidirectional, in mA/µm and mA (pdks_and_tools.md, "A
current limit's figures are of the dimension of its layer's kind, ..."); the
wires and cuts that no source limits (`unlimited`, reported with their worst
values); and every conductor's resistance per square and every cut's per cut,
typical and at the extraction's high and low corners, a contact's by the
conductor below it and, on diffusion or a tap, by its implant. An entry that
names a conductor or an implant applies to it, one that leaves it empty to every
other. A use's temperature takes the column of the coolest tabulated temperature
at or above it, and one hotter than every column fails, never extrapolated
(`Tech.limit_column`). gf180mcuD's are its design manual's tables 14.3 and 14.4
at 85, 110 and 125 °C, its `capm` unlimited and its MIM vias Via4's; the
resistances, both PDKs', are their Magic tech files' (style ngspice), but for
sky130A's MIM top plate, which the tech file gives none, and for which the
descriptor takes RSCAPM, "MiM top plate sheet resistance", 5.8 Ω a square, 4.8
to 6.8, of SkyWater's device details (google/skywater-pdk,
docs/rules/device-details/cap_mim/cap_mim-table0.rst), as its comment says;
GF180MCU's low variants give every cut 0 Ω, no bound, so its cuts' low value is
their typical; sky130A's limits are the next entry's. Where a source leaves out
a column above its hottest, or a layer that it names `unlimited`, Ledare's
estimates fill them (pdks_and_tools.md, "A check's figure that the PDK leaves
out is filled from Ledare's estimate ..."), and the report names each limit that
is an estimate's (`estimated`, each layer's `estimate`). Every descriptor gives
limits, which tech_test.py requires, and the test fails, naming the PDK, on one
that gives none, rather than reporting every block on it unchecked, a quiet
default that the strict opt-out (below) exists to avoid. tech_test.py checks
every descriptor for a limit of every wire and cut that isn't unlimited, in
every column, each column's figures given alike by kind of layer, and a
resistance of each, and pins the sources' figures. *Rejected:* the limits in
`LayoutRules` (no layout code draws by them); one figure per limit derated by
the manual's formula (it gives only thin metal's columns, and holds below 110
°C); reading Magic's tech file when the check runs (the test would need the
PDK's files); borrowing a neighbouring layer's resistance for sky130A's plate
(the foundry gives its own); a PDK without limits leaving its blocks unchecked
(nothing at a target would say that the check is off).

**SKY130's limits are its standard cells' tech LEF's, read per cut, at 90 °C;
above it, and of its licon, they are Ledare's rough estimates (decided by the
user: proposals/done/estimates.md, decision 9).** SkyWater publishes none, so
sky130A's descriptor takes `sky130_fd_sc_hd__nom.tlef`'s (at the commit that the
pinned PDK's nodeinfo.json names), of undocumented origin, as its comment says:
each metal's average current per µm and its RMS, and each cut's average per cut,
as the file's comments read it ("mA per via") and GF180MCU's standard cells' LEF
writes its manual's figure per via, though the LEF format reads a cut's per µm²
of its area, which would let a `via1` carry a sixtieth of what a least-width
`met1` may. Its one column, 90 °C, covers no hotter use; it gives no
bidirectional figure (none set); `li`, its contacts and `capm` are unlimited;
and the MIM vias have via3's figure, as they are drawn on its layer. sky130A's
estimates (sky130A_estimates.txtpb) add a column at 125 °C, each figure of the
90 °C one times 0.374, the ratio between the two temperatures of GF180MCU's
derating of its own limits (drm_14_2: "I = I0 [e^{Ea/k(1/T-1/T0)}]^{1/n}", Ea
"an assumed value of 0.7eV", n = 2, "below 110 deg C"), used beyond the range
that its manual gives it (`estimated_electromigration_at_125c`), which the
pool's planning reads; and licon's figure, GF180MCU's COMP contact per contact
at its coolest column at or above each of sky130A's, 0.28 mA at 90 °C and 0.18
mA at 125 °C (`estimated_licon_electromigration`), for every licon, on
diffusion, a tap or poly, as decision 9 takes it; GF180MCU holds its contact on
poly lower, 0.21 mA at 110 °C and 0.14 mA at 125 °C, against which the
resistor-load preamplifier's heads' contacts, 0.135 mA at its use's 90 °C, would
be at 0.64 (the coordinator's call on commit 9e5cdc518 records it, and takes
decision 9 as written). Neither gives a bidirectional figure, which would loosen
the check's reading of each direction against the steady limit. `li` and `capm`
stay unlimited: no source found gives either a figure. The uses on sky130A state
90 °C, but for the inverter's, which states 125 °C, so that one block exercises
the column (specs.md, "A use states where its chip runs for its lifetime, ...").
*Rejected* (proposals/done/electromigration.md, decision 3, and
proposals/done/estimates.md, decision 9): IHP's limits at 105 °C (another
process's figures, at a cooler temperature than the column's); Shine and
d'Heurle's 0.6 eV for Al and Al-Cu in GF180MCU's formula (a derating of 0.43,
looser than GF180MCU's own assumption); Tim Edwards' estimates (`met1` to `met5`
alone, which the LEF limits, with no cuts and no temperature); the cuts per µm²
(as above); no limits until SkyWater publishes some (every block unchecked).

**Each net's current is split over a mesh of its drawn metal, and a wire is held
to its limit at its cross-sections.** The limits are an average current per µm
of drawn width, linear in the width, so what the check holds to a metal's limit
is the current through a whole cross-section of a net's metal on a layer over
the section's width: for a straight wire, its current over its width. Each piece
of a net's metal on each layer, its shapes there that overlap or share a stretch
of edge, is first resolved into its exact rectilinear union (`H_strips`,
`V_strips`, exterior boundary `∂U`, and 270° concave corners) and meshed by a
sparse, 2:1-balanced, width-adaptive, orientation-symmetric piece-local quadtree
(below), anchored symmetrically on the union bounding-box midpoint in
unconditional exact scaled `i128` dyadic coordinates for `MeshSize::Dyadic`
(refusing with `Raised::Overflow` if exact integer headroom is exceeded, and
bypassing quadtree sizing for `MeshSize::Unbounded`). Leaves crossing `∂U`, cut
footprints `∂B_k`, or `Face` boundaries `∂F_k` are clipped locally to those
canonical boundaries alone (never interior drawn-rectangle seams), so no cell
straddles an edge, each piece of metal counts once however the shapes were
drawn, each cut covers whole cells, and metal placed level with it adds no line.
The fine cell target is the layer's least width times `MESH_SIZE` (where the
descriptor gives none, as for gf180mcuD's `capm` alone, each piece's own
canonical minimum strip width
`least_piece = min(min(w_x(H_strips)), min(w_y(V_strips)))`, invariant to shape
splitting, buried shapes, and sibling pieces); wide regions coarsen up to
`h_coarse = 8 * h_fine` (`W_FACTOR = 4`, `K = 3`) away from fixed physical halos
around pin exits, concave corners, cut-footprint exteriors, and `Face` edges;
and each clipped sub-cell more than `MESH_ASPECT` (3) times as long as wide is
split along its length with a local `short.max(h_fine)` sliver floor on
`MeshSize::Dyadic` (and no sliver floor on `MeshSize::Unbounded`). It is a
finite-volume network in piece-local coordinates: each cell a node, neighbours
joined by the layer's resistance per square times the distance between their
centres over the length of their shared edge. A cross-section is a maximal
root-clean span of the union along a cell-face or critical coordinate line, x or
y constant, crossing it from edge to edge (extracted on the final electrical
root graph after cuts, faces, and pins, completing critical chords via
reflection-equivariant coboundary pairs and skipping interior chords straddled
by a cut or pin root in favour of flanking `∂B` chords), or a diagonal segment
between two opposing concave corners of the union (below); its figure is the
current through the span over its length; each line's spans are taken in both
directions, and a wire's own cross-sections are the spans across it, which carry
its current. The worst of each net and layer is reported with the drawn shapes
that it crosses and where, as a wire with its width; a wire over its limit is a
straight run of metal over it, the cross-sections on one axis whose spans
overlap with unbroken metal between them, or a connected group of intersecting
diagonal cross-sections across one stepped corner, at its worst, so that a rail
is one wire however its shapes were drawn and wherever stubs join it, and an L's
arms are two. The current density at a point isn't checked. Halved on the
quadtree mesh (`size = 0.5` vs `1.0` across all 59 blocks), the bounds move each
block's worst electromigration figure by at most 0.00864 of its limit, and those
at 0.1 of it or more by up to 2.07 % (6 of 475 by more than 1 %, down from
0.015, 2.7 %, and 14 of 473 on the former piece-global Cartesian grid; below 0.1
of limit by at most 0.00231). A figure far below its limit can be a small
difference of large currents, as a pad's sideways current between stacked cuts,
and needn't settle, though it moves little against the limit (check_tests.rs'
inverter's `vss` `m2`, 0.02 of its limit, moves by up to 5.3 % at a halving
where its via1s' currents move by 0.05 %). Where the merged union of a net's
metal on a layer has two opposing concave corners staggered along both axes
(`NW-out` and `SE-out`, or `SW-out` and `NE-out`), visible to each other across
the interior of `H_strips`, and no source-free orthogonal cutset bounds the
diagonal's current density by Kirchhoff's current law on the final electrical
root graph (certified conservatively by sign-symmetric exact `±∂_G(R)` boundary
identities over actually emitted `Span::Axis` witness families under
orientation- and reflection-invariant cardinality and incidence caps —
`MAX_PRUNED_DIAGONALS`, `MAX_PRUNE_FACES`, `MAX_PRUNE_INDEX_FACES`,
`MAX_PRUNE_ROOTS`, `MAX_PRUNE_BALL_EDGES`, `MAX_PRUNE_HOPS`, `MAX_PRUNE_SCAN`,
`MAX_PRUNE_WITNESSES`, `MAX_PRUNE_K` — together with a single-pass `SourcedTree`
orthogonal-split pruner over full-chord root-clean emitted sections, both
strictly isolated from `DiagonalBudget` and always comparing reported
`Span::Axis` widths against the same `portable_hypot` diagonal length reported
by `Span::Diagonal::length` and inflating multi-section or sign-reversing
cutsets by `1 + steady / reversing` rounded upward whenever a layer has a
non-subadditive peak-selected bidirectional limit during switching checks; poly
checks restrict cross-section generation to `poly` — leaving metal layers as
resistor graphs only — and disable current-density diagonal pruning on `poly` so
every visible poly diagonal contributes its boundary potential samples to the
voltage-drop check), no horizontal or vertical cross-section crosses that
constriction (two 1.5 µm wires that overlap 0.3 µm by 0.3 µm narrow to 0.424 µm
across the diagonal while reading as 1.5 µm wide orthogonally, which DRC bounds
only at the least width): the network adds a diagonal cross-section retaining
its exact integer endpoints for width and intersection arithmetic, extracted
from the line-straddling cells queried through the piece's cell BVH and deformed
by exact coboundary around any shorted electrical node (from cuts, compact
arrays, or pin points) touching the diagonal line so no shorted node is split
across the cut (refusing unmeasurable crossings such as opposite-side pin exits
merged onto one node or cuts leaving no unshorted faces between the sides), with
every discovery, BVH, and finalization visit charged to explicit work and
storage budgets (`MOST_DIAGONALS`, `MOST_DIAGONAL_FACES`,
`MOST_DIAGONAL_STEPS`). A poly diagonal cross-section also records
length-weighted linear-interpolated potential averages along its overlap box's
fixed exterior low and high boundaries so a diagonal-only poly run's DC voltage
drop samples a fixed physical extent rather than adjacent staircase cells, and
`wires` groups overlapping diagonal sections with exact endpoint hashing,
independent `(x, y)`-slab partitioning, and an exact budgeted Bentley-Ottmann
sweep-line (`MOST_GROUPING_STEPS`) rather than pairwise or bounding-box scans. A
cut or a contact joins the cells under it, as one node, its edges grid lines, as
on the metal's edges alone a cell that stuck out past a cut joined the metal
beyond it, and one that straddled two cuts' corners joined the cuts past the
metal between them: at the preamplifier's `vss` landing on gf180mcuD, where two
via1s and two via2s alternate corner to corner on an `m2` pad, the pad read
under 1e-12 mA per µm where it carries 0.16 of its limit. Each compact array of
cuts, no longer than the widest conductor that it joins is wide, is one resistor
whose cuts share its current (and may be meshed as its bounding-box footprint on
a wire layer when all four soundness guards below pass), and each other cut, as
a finger's row of contacts, its own; cuts are held to their limit per cut.
Diffusion, taps and poly join nothing, as no DC current flows through a gate: a
contact on one is a node of its own, where its share of what enters the shape's
region (touching shapes of its net, diffusion and taps together) enters, by its
cuts; the poly checks alone mesh poly, in networks of their own ("The current in
a layout's poly is held to the PDK's figure per µm of a run's width, ...").
Current enters at each MOSFET finger's source and drain, the device's shared
equally by its fingers (fingers.py), and at each resistor strip's heads; a
resistor that draws current where the cell has none of its strips fails, as a
strip that no resistor has does. What enters a region that no contact joins to
metal, as series devices share, adds up to nothing at each state, within 0.1 %
of the sum of the sizes of the devices' currents into it at that state, and so
does what enters a piece of a net's metal that no pin leads out of, or the test
fails: a numerical check that the simulated currents balance (`KCL_TOLERANCE`),
not a design limit, which tolerates what the floor leaves out ("A capacitor's
current enters its plates where they face each other, ..."). What enters a net
is taken by region, each region's share at the nodes of its contacts or plates
(`Feeds`), not as a vector over every node for each state. A sparse LU
factorization of each piece of a net's network, with an exit at 0 V, one for its
DC states and its activities alike, by `//ledare/signoff/sparse` ("Resistances
between terminals come from a sparse factorization of the net's network."),
gives its nodes' potentials, from which a sparse readout gives each cut's and
cross-section's current, not every face's, at the descriptor's typical, high and
low resistances, the worst kept, as loops split a current by the ratios that the
process varies (the folded cascode's supplies;
proposals/done/electromigration.md, "What it would find today"); with the
current leaving at each pin alone, at its middle and at either end of its shape,
as far in as half its width, and at every pin joined at its middle, as a parent
may join a strap anywhere and needn't join every pin. Each is a point, the cells
that hold it joined, not every cell under the pin, which would short a strap
that a pin covers, and a pin whose middle or ends aren't over its net's metal
fails. A net without a pin draws what it is fed. A later state, set or exit
names the worst only where its current is larger beyond rounding, so that in a
tree the typical set is named. A cell that places others is measured flat
(below). *Rejected:* one grid for a net's metal on a layer, as before (every
shape's edges crossed every piece, so that a child's figures moved with where
its siblings stood: check_tests.rs' oriented child's `vss` `m2`, 0.0148 mA per
µm alone, read 0.0144 to 0.0152 level with its sibling); a cut over every cell
that it overlaps, on the metal's edges alone, as before (the currents that it
hid, above; the authored double tail's `outn` `m1` on sky130A moved by 12.6 % at
a halving); a cut's conductance shared by the cells under it by their areas,
through a node of its own or between the cells below and above that overlap
under it, as a contact's resistance spreads over its area (a pin's end over a
cut is then a point in the metal, which the cut's cells no longer join: the
voltage divider's `vin` `m1` on gf180mcuD, whose pin covers a resistor's head's
contacts, moved by 49.9 % at a halving); half the least width as the bound (on
one grid for a layer, halved again, the folded cascode's `vss` `m1` still moved
by 1.7 %); each rectangle whole, as a chain of resistors along its longer side,
as the proposal's probe built them (overlapping shapes become parallel wires and
halve the current: the Miller OTA's `vdd` track, a strip drawn over two pads,
read 0.99 of its limit where it carries 1.98); a shape cut where one as wide or
wider covers it across (it misses offset overlaps, which neither covers across);
the union split into slabs along a fixed axis (orientation-dependent: horizontal
and vertical slabs differed by 17.5 % on the power switch's `vdd` `m1`, whose
1.5 µm rail vertical slabs chop between the straps that cross it, and 11.4 % on
the Miller OTA's `x` `m1`, where they leave a 0.23 µm slab beside two 15 nm
slivers of an offset shape); the axis chosen per connected region (a region with
wide wires both ways is chopped one way); cutting under wider shapes and then
splitting what still overlaps (two special rules for two failure modes); the
current density at a point (at a wire's inside corner it peaks higher the finer
the mesh, which the limits don't mean); refusing two raw shapes that overlap
narrowly at a corner, as the check did before (pairwise checks ignore a third
shape of the same net that covers one of them or fills the corner — in
hierarchical cells a parent's via landing pad on a child's wider pin column
collided with a child's via enclosure rectangle wholly buried inside the pin
column — and refusing on the merged union still rejects DRC-clean corner
overlaps and staggered opposite-side pads on a narrower rail even where their
current is well within limits); a wire as the shapes that a cross-section
crosses (a rail that stubs join read as many, the Miller OTA's `vdd` `m1` as
21); Kirchhoff's law over a tree alone (the folded cascode's supplies have
loops); Magic's `extresist` (its resistors have no widths, and it merges them);
a poly shape as one node joining its contacts, as the probe made it (it could
short two pieces of metal through a gate at 0 Ω); every face's current for every
state, and what enters at each state as a vector over every node (the current
DAC's check took 59 s and 1107 MB on sky130A, against 22 s and 431 MB);
superposition over exits, one factorization for a piece at a set of resistances
(exact where an exit is one node, not as plain where every pin is joined;
factoring is 7 % of the folded cascode's time).

**Streaming electromigration and poly checks measure nets one at a time with
per-net storage budgets and cell-wide work guards, while collecting APIs retain
cumulative storage caps.** `measure_states` and `measure_poly_entering` process
each net inside the streaming callback and drop its `Network` before meshing the
next net (recording `contacted` regions and `no_pin` problems in net order so
`contactless` runs once afterward and keeps exact problem order). Because only
one net's mesh and diagonal sections are resident at a time, streaming separates
per-net storage caps (`MOST_NET_CELLS = 1 << 24`, `MOST_DIAGONALS`,
`MOST_DIAGONAL_FACES`, all reset between nets) from cumulative cell-wide work
guards (`MOST_TOTAL_CELLS = 1 << 27`, `MOST_TOTAL_RAW_DIAGONALS = 1 << 20` with
per-net `MOST_RAW_DIAGONALS = 1 << 18`, and
`MOST_TOTAL_DIAGONAL_STEPS = 1 << 29` with per-net
`MOST_DIAGONAL_STEPS = 1 << 26`), passing `net_cells_left.min(total_cells_left)`
into each piece before any cell allocation and charging canonicalization near
`2^53 nm` to the active streaming step budget even when a layer disables
cross-sections (`LayerSections::None`). Collecting APIs (`networks`,
`networks_without_sections`) hold every net simultaneously and therefore retain
the cumulative `MOST_CELLS = 1 << 24` and `DiagonalBudget::default()` caps.
Mesh, diagonal, and spatial-index `Raised::Memory` refusals report the available
scope and counts at the point of refusal: net and layer (or implant layer for
cell-wide implant indexing), piece bounding box in µm for per-piece refusals (or
explicit layer/rectangle context for layer-wide and index refusals), shape and
available cut counts, available grid-line/block/cell/entry/diagonal counts, and
(for cumulative cell caps) the top three `(net, layer)` contributors by cell
count. *Rejected:* holding all built nets in `Vec<Network>` during measurement
(peaks resident memory at the sum of every net in the cell); resetting all
counters per net without cell-wide work guards (allows unbounded multi-net CPU
time on pathological layouts); or lifting the cumulative cap on collecting APIs
(still allocates every net at once).

**Electromigration and poly solves store feed shares sparsely, chunk right-hand
sides and switching response rows under explicit byte budgets, and stream
derived waveforms flat without changing any report bit.** `Feeds` stores sorted
sparse `(region_idx, share)` rows (`node_shares`) and transposed
`(node_idx, share)` columns (`region_shares`), accumulating duplicate
`(node, region)` contacts in exact `network.contacts` order, preserving
`0.0 * non_finite -> NaN` via a dense fallback when any share or region value is
non-finite, and computing per-component region share sums with
`signoff_numpy::sum_sparse` matching `signoff_numpy::sum` bit-for-bit across
`BUFFER = 8192`, `n < 8`, `8..=128`, `> 128`, and NaN payload selection in
`O(nnz * log(len))` time. `Solved` filters component-local unknown feeds once
(short-circuiting `size == 0` or zero-unknown components in `O(columns)` with
zero feed scans), deduplicates columns by 64-bit fingerprints plus exact bitwise
comparison against the caller's original columns (omitting only `+0.0`, keeping
`-0.0` distinct, and retaining only column indices plus the filtered unknown
feed rows so no `rows × columns` key or RHS copies are allocated), preserves
`size == 0` all-grounded metadata before short-circuiting workspace allocation,
validates all kept RHS columns in logical order before solving any chunk (so an
earlier chunk's solution overflow cannot mask a later column's non-finite RHS),
and fills and solves chunks of width
`B = ((SOLVE_BUDGET_BYTES - held_bytes) / per_col).clamp(1, kept)` via
`sparse::Factored::solve_columns_with` with `SOLVE_BUDGET_BYTES = 64 MiB`,
deducting `held_bytes` (`held.capacity() * 16`) for the retained unknown-feed
mapping and charging `per_col` for the chunk RHS, faer's solve workspace
(`2 * size.next_multiple_of(64) * 8`), and the single reused per-column DC
readout buffer plus temporary `BatchRecorder`/`DropsBatch` and `Names::add`
scratch (`(3 * max(n_sec, n_cut) + 1) * 8` for EM when nonempty;
`(max(n_sec, n_cut, active_runs) + max(2 * max(n_sec, n_cut), active_runs) + 1) * 8`
for poly when nonempty). `worst::BatchRecorder` and `poly::DropsBatch` keep
full-batch rounding-band, `NaN`, and fallback semantics exact across chunks
while streaming into `Names::add` (`add_range` for contiguous ranges). Switching
passes read currents into one flat `regions × points` buffer via
`Derive::amperes_flat` (`StoredEntering::amperes_flat` reads Arrow series for
all matching inlets including quiet ones so read errors match `regions()`, skips
quiet accumulation immediately, and falls back on mismatched lengths before
calling `times()`), `figures::over_periods_seen` skips deduplication key
allocation when `periods.len() == 1`, `no_pin` streams full `&feeds.regions`
validation in 16-region chunks into three 1D `times`-length accumulators, and
switching `response` evaluation tiles concatenated `sections ++ cuts` rows in
4-row-aligned tiles (`LANES = 4`) sized by `RESPONSE_BUDGET_BYTES = 256 MiB` and
`bytes_per_row = (regions + FIGURES * max(2 * n_act, n_act + 2)) * 8` so both
the integration (`response + found + by_key`) and recording
(`response + found + current + limit`) peaks stay bounded, recording into
`Store::record_range`. *Rejected:* dense `nodes × regions` feed tables and dense
all-column RHS/potential allocations (quadratic on large supply meshes and
multi-condition runs); naively applying `worst::record` or `Drops::add` per
chunk (changes tie-band selection on gradual ramps and lets a finite chunk
overwrite `most` before a later `NaN`); skipping unattached regions in `no_pin`
(drops broadcast-length errors on unattached regions); and tiling `response` by
`regions * 8` alone without counting `figures_over`'s `2 * FIGURES * n_act`
per-row output buffers (under-bounds memory on high-activity low-region nets).

**Compact cut arrays are planned before meshing and replaced by their
bounding-box footprint on each wire layer where four exact soundness guards
hold, keeping `Cut.shapes` and `Builder::cuts()` order unchanged.** Before
meshing any wire layer, `Builder::plan_cuts_with_budget` runs the exact
`by_layer` grouping, `checked_grown` validation plus bottom-up dual-tree BVH
clustering (`footprint::cluster_rects_within_gap`, which prunes subtrees sharing
a cluster root or separated beyond `gap` under exact monotone `Rect::distance`,
making completed cut grouping symmetric and independent of 2,000 nm bucket
boundaries or shape order even at synthetic gaps `>= 2^53 nm` whenever its
spatial-visit budget completes, while remaining identical to the legacy bucket
scan for all physical gaps `< 2^53 nm`), and compaction once in
`Builder::new_with_budget` under a `MOST_ENTRIES` spatial-visit cap, recording
`Vec<PlannedCutArray>` in exact `Builder::cuts()` order (`cut_layer`,
`below_layer`, `above_layer`, `below_region`, `shapes`, `bound`, `gap`) while
keeping raw projected cut obstacles (`joining_indices(L)`, including unattached
raw cuts and cuts attached to a different `below_layer`) distinct from attached
arrays. If pre-mesh planning exhausts its spatial-visit budget, meshing proceeds
directly on individual cuts (so fast mesh refusals such as `MOST_LINES` still
fire ahead of cut planning) and `Builder::cuts()` reports the deferred
spatial-budget refusal only if meshing succeeds. For each candidate compact
array `A` (`A.shapes.len() >= 2`, bounding box `B = A.bound`) attached to a wire
layer `L` (checked independently on `A.below_layer` when it is a wire layer and
on `A.above_layer`), `Builder::mesh_layer` replaces `A.shapes` with `[B]` in the
mesh grid and joins `under(L, &B)` in `Builder::side_planned` only when all four
exact soundness guards pass (`footprint.rs`) within a `MOST_ENTRIES`
candidate-evaluation visit budget, while preserving `Cut.shapes = A.shapes` so
cut counts, resistance division, EM cut limits, midpoints, and `Drawn::holder`
attribution remain unchanged:

- *Exact `u128` piece-union containment:* clips every piece shape on `L`
  overlapping `B` to `B`, rejects if `B` touches more than one connected piece,
  and verifies `exact_union_area_u128 == B.wide_area()` via an `O(p log p)`
  segment-tree sweep-line in `u128` (no `i64` overflow).
- *Symmetric obstacle disjointness:* indexes every non-candidate raw projected
  cut in `joining_indices(L)` (singletons, unattached raw cuts, and cuts
  attached to a different `below_layer`) together with every candidate compact
  array's bounding box `B'` on `L` in a static `D_4`-symmetric rank-partition 2D
  `RectBvh` queried via level-by-level BFS (with synchronous wavefront dual-tree
  clustering so sibling-join pruning, visit-budget refusals, and `Visits` vs.
  `Pairs` precedence in stamped piece-cut overlap collection remain invariant
  under rotations and reflections), and rejects `(A, L)` if `B` strictly
  overlaps any obstacle not owned by `A` (rejecting overlapping candidates
  symmetrically regardless of array order and keeping staggered corner-to-corner
  landings such as `preamp_gf180mcuD`'s `vss` `m2` unshorted).
- *Exact doubled-integer closed pin-exit exclusion:* indexes every pin exit on
  `(net, L)` in exact doubled integer coordinates `(x2, y2)` inside a
  `D_4`-symmetric rank-partition `ExactPointBvh` queried via level-by-level BFS
  and rejects `(A, L)` if any pin exit lies in closed `B`
  (`2 * B.x0 <= x2 <= 2 * B.x1` and `2 * B.y0 <= y2 <= 2 * B.y1`), with no
  `< 2^52 nm` coordinate cliff and reflection-invariant visit counts. Under the
  quadtree mesh, exact `∂B_k` leaf clipping, exact piece-local
  `Mesh::at_exact(x2, y2)` pin lookup, multi-pin bisection, and
  synchronous-snapshot pin-`Face` isolation guarantee identical final terminal
  partitions by construction without replaying a raw Cartesian grid. Piece-cut
  overlap collection runs one piece at a time against a cut `RectBvh` with
  subtree stamp propagation (`collect_overlapping_items_stamped_budgeted`),
  deduplicating stacked shapes within a piece and enforcing shared layer-wide
  `MOST_ENTRIES` visit and pair caps.
- *Exact `i128`/`u128` `L_∞` distance cover:* grows every cut in `A.shapes` by
  `±ceil(A.gap / 2)` in `i128`, clips to `B`, and verifies
  `exact_union_area_u128 == B.wide_area()` so hollow rings and sparse L-shapes
  are not turned into solid metal bridges.

Measured across all 59 `//blocks/...` layouts (236 reports) against
`origin/main` (`6de9cc424`):

- *Fresh `size = 0.5` poly mesh-halving baseline* (59 `poly_currents` and 59
  `narrow_poly` reports, 62 common poly-carrying nets plus `ota_fast_sky130A`
  `ibias` at `2.35e-9 mA` dropping below the 1 pA floor; 0 verdict flips, 0
  critical-run count changes): `poly_currents` max `|Δratio|` = `0.0259017`
  (`resistor_preamp_sky130A` `vdd`/`outn`/`outp`: `0.0374404 -> 0.0633422`,
  `+69.181%` relative; max relative `mA/µm` on `>= 1e-4 mA/µm` = `69.1813%`,
  overall `113.2310%` on `ota_gf180mcuD` `ibias`); `narrow_poly` max `|Δratio|`
  = `0`, max `|Δdrop_mv|` = `0.102577 mV` (`resistor_preamp_sky130A`:
  `0.414592 -> 0.517168 mV`, `+24.742%` relative, non-critical `< 1 mV`; on
  critical `>= 1 mV` runs, `voltage_divider*_gf180mcuD`:
  `1.22279 -> 1.31063 mV`, `+0.0878437 mV`, `+7.184%` relative).
- *Compact cut-array footprinting vs `main` (`6de9cc424`):*
  - Electromigration (59 reports, 2,066 net-layers, 1,913 limited, 475 at
    `>= 0.1` of limit, 140 changed, 0 verdict flips, 0 structural diffs): max
    `|Δratio|` overall = `0.000560101` (`miller_ota_gf180mcuD` `vdd` `via2` and
    `via1`: `0.572955 -> 0.573515`, `+0.0978%` relative), max `|Δratio|` below
    `0.1` = `3.34026e-6` (`current_dac_sky130A` `vss` `mcon`), max unlimited
    relative delta = `0.0308%` (`current_dac_sky130A` `vss` `li`), and
    `preamp_gf180mcuD` `vss` `m2` is bit-for-bit identical (`0.000495168 mA/µm`,
    ratio `0.000739056`) — well within the `<= 0.015` overall and `<= 2.7%`
    relative (`>= 0.1`) mesh-halving bounds.
  - Electromigration mesh-halving (`size = 0.5` vs `size = 1.0` with compact
    cut-array footprinting enabled, 59 reports, 2,066 net-layers, 1,913 limited,
    475 at `>= 0.1` of limit, 0 structural diffs, 0 layer-over verdict diffs, 0
    test verdict flips; 58/59 pass under the default
    `MOST_DIAGONAL_STEPS = 1 << 26` cap while `buck_stage_sky130A` `vdd` `m1`'s
    `2,642 × 210` grid with 3,165 individual contacts exceeds the per-net
    diagonal step limit at `size = 0.5` and passes with 0 verdict flips when
    raising the cap to `1 << 29`): max `|Δratio|` overall = `0.0125200`
    (`resistor_preamp_sky130A` `vss` `via1`: `0.619007 -> 0.631527`, `+2.0226%`
    relative), max relative delta at `>= 0.1` of limit = `2.3453%`
    (`folded_cascode_gf180mcuD` `vss` `m1`: `0.375750 -> 0.384562`,
    `+0.0088124`), and max `|Δratio|` below `0.1` = `0.00237322`
    (`mirror_bank_gf180mcuD` `vss` `via2`: `0.0261410 -> 0.0285142`) — well
    within the `<= 0.015` overall and `<= 2.7%` relative (`>= 0.1`) bounds.
  - `poly_currents` and `narrow_poly` (59 reports each, 63 poly-carrying nets, 0
    verdict flips, 0 critical-count diffs, 0 structural diffs): `poly_currents`
    max `|Δratio|` = `2.29539e-13` (`resistor_preamp_sky130A` `outp`, `0.0000%`
    relative); `narrow_poly` max `|Δratio|` = `0`, max `|Δdrop_mv|` =
    `6.93889e-15 mV` (`resistor_preamp_sky130A` `outn`, `0.0000%` relative).
  - Matching `same_wiring` (59 reports, 92 groups, 12 changed, 0 verdict flips,
    0 other-rule diffs): max `|Δspread|` = `0.0872674` percentage points
    (`dac_comparator_sky130A` `XN`/`XP:C0/C1/C2/C3/C4/CD`:
    `47.3101% -> 47.3974%`; `cdac_sky130A`: `+0.0483 pp`; `cdac_gf180mcuD` and
    `dac_comparator_gf180mcuD`: `+0.0232 pp`; `folded_cascode_gf180mcuD`
    `MB1/MB2`: `-0.0146 pp`), well within the `<= 0.5` percentage point bound.

*Rejected:* greedily accepting overlapping footprints in cluster order (depends
on shape/array order); verifying only one direction of terminal-partition change
or checking each footprint in isolation; building a full 2D raw `inside` grid;
and replacing `Cut.shapes` with `[B]` (breaks cut-count resistance division,
per-cut EM limits, and `Drawn::holder` attribution).

**Each connected metal piece is meshed by a sparse, 2:1-balanced,
width-adaptive, orientation-symmetric piece-local quadtree with exact
scaled-integer anchoring, local feature halos, and final-root orthogonal
coboundary sections.** A piece-global Cartesian tensor-product grid projects
every shape and cut edge across the entire piece and allocates an
`O(lines_x * lines_y)` occupancy grid, blowing up on large arrays and L-shaped
buses. Instead, `mesh/quadtree.rs`, `mesh/clip.rs`, `mesh/ortho.rs`,
`mesh/ortho_split.rs`, `mesh/finalize.rs`, and `mesh/pruning.rs` build each
piece directly from its exact rectilinear union (`H_strips`, `V_strips`, `∂U`,
and 270° concave corners) under explicit pre-allocation budgets
(`MOST_QUADTREE_NODES`, `MOST_NET_CELLS` / `total_cells_left`,
`MOST_ORTHO_STEPS`, `MOST_SECTION_FACES`):

- *Coordinate frame, exact `MeshSize`, and exact pin lookup:* Mesh sizing uses
  the exact `MeshSize` enum (`Unbounded` |
  `Dyadic { num: NonZeroU64, shift: u8 }`, with `MESH_SIZE = MeshSize::UNIT`).
  For `MeshSize::Dyadic`, a root square of side
  `S = 2^D * h_fine >= max(W, H_box)` is anchored symmetrically on the union
  bounding-box midpoint `(cx, cy)` in piece-local coordinates relative to
  `origin = (bx0, by0)` in unconditional exact scaled `i128`
  (`scale = 2^scale_shift`, initialized from `shift + 2` and reusing trailing
  zeros of the scaled root side during bisection before increasing
  `scale_shift`, refusing with `Raised::Overflow` if `shift` or required
  `scale_shift` exceeds `i128` headroom). There is no centered-`f64` coordinate
  fallback: all quadtree edges, leaf midpoints, `∂U`/`∂B_k`/`∂F_k`,
  doubled-integer pin exits `(dx2, dy2)`, and canonical `LineKey` (`ExactCoord`)
  face/section keys remain exact in `i128`. FVM conductances, adjacency,
  `Mesh::local_overlap_area`, `Mesh::over`, `Mesh::over_budgeted`, and
  `Mesh::at_exact(x2, y2)` run in piece-local exact coordinates, `Span::Axis`
  stores exact `i64` chord endpoints `(low, high)` (matching `Span::Diagonal`)
  alongside its single-rounded world `f64` line coordinate `at` (so electrical
  networks, `Mesh::at_exact`, orthogonal chord widths, EM current-density
  verdicts, and exact `i64` transverse wire-grouping overlaps remain
  translation-invariant past `2^53 nm`), and standalone `Mesh::at(x, y)` uses
  exact centered conversion with ULP-widened query padding so it matches every
  cell whose reported closed world `f64` rectangle `self.cells[k]` contains
  `(x, y)`, while refusing with `Raised::Overflow` if any emitted world `f64`
  cell edge falls or collapses. `MeshSize::Unbounded` bypasses quadtree sizing,
  starts from `[bx0, bx1] × [by0, by1]`, enforces
  `most.min(MOST_QUADTREE_NODES)` incrementally as occupied grid slices
  accumulate and charges clipping work symmetrically before materializing
  initial subrectangles, and applies leaf-local `∂U`/`∂B_k`/`∂F_k` clipping,
  orientation-symmetric multi-pin and pin-`Face` splitting (splitting both axes
  into 4 equal child squares on square ties), and
  `divisions(long, short, aspect)` without the `h_fine` sliver floor.
  Axis-aligned over-limit wire grouping (`measuring.rs::wires`) computes the
  exact symmetric connected components of the unbroken-metal transverse-overlap
  graph in worst-case `O((N + R) log M log^2 N)` time via an exact equal-`at`
  interval-overlap pass plus a longitudinal sweep combining a lazy min-cover
  `WireGapTree` (tracking each transverse interval's latest `0 -> 1` metal-cover
  start in `O(log M)` per rectangle event) and a 4-class canonical segment tree
  (`contained` using small-to-large merged `ContainedStack`s, `covering`
  retaining the latest matched cover per canonical node, and `overhang_left` /
  `overhang_right` using small-to-large merged Pareto `(at, span)` stacks)
  carrying exact world rational longitudinal coordinates (`ExactWorldCoord` from
  orthogonal extraction through `Run` and `Section` into wire grouping, section
  ordering, and `crosses` predicates so translations past `2^53 nm` never
  collapse distinct chords or alter rectangle filtering) and charged against
  `MOST_WIRE_GROUP_OPS` via a closed-form `D_4`-invariant analytical upper bound
  across both axes before allocating union-find structures, events, or segment
  trees, eliminating directional fork retirement and orientation-dependent
  budget drift while keeping wide combs, disjoint islands, C-shapes, alternating
  checkerboards, and staggered stubbed spines sub-quadratic. Connected piece
  discovery (`geometry::regions`) uses two symmetric `O(N log N)` sweep-line
  passes over a lazy-pruned touch segment tree instead of pairwise active-window
  scanning.
- *Refinement rules, fixed halos, unified `StaticBvh`, and 2:1 balancing
  (`W_FACTOR = 4`, `K = 3`):* All static 2D spatial BVHs (`StripBvh`,
  `Point2dBvh`, `LocalRectBvh`, `WorldRectBvh`, `LocalCellBvh`, `SpecialTree`,
  `SourcedTree`, `RectBvh`, `ExactPointBvh`, cell-implant `Index`, and per-layer
  `Drawn` shape indices) share one generic `StaticBvh<S, I>` implementation in
  the crate `static_bvh` (`signoff/static_bvh.rs`, apart from `em_network` so
  that the matching check's measures index their shapes with the same tree
  rather than a copy or a tree of their own) using `D_4`-symmetric
  rank-partition splitting (2-way or 3-way rank buckets along the wider
  centroid-spread axis, simultaneous up to 9-way splits on equal spreads,
  extent-based fallback when centroids coincide, and multi-item leaves for
  identical boxes) together with piece-centered `f64` coordinates (including
  midpoint-anchored `LocalDiagLine` predicates) and order-independent sort work
  accounting, keeping tree structure, passing meshes, currents, and verdicts
  symmetric across rotations and reflections. Refusal budgets bound memory and
  work cleanly against blowup without carrying error-only `D_4` tie-breaking
  post-scans between distinct refusal kinds. `build_piece_union` runs both
  horizontal and transposed vertical union sweeps, single-sort boundary-edge
  extraction, and smaller-axis concave-corner extraction against the caller's
  single `DiagonalBudget` (never exceeding `1x` caller work, charging event
  endpoint lookups before reserving event storage, debiting the transposed copy
  pass before allocating the transposed copy and charging post-sweep strip
  scans, normalizing step exhaustion across orientations, and returning an empty
  union for degenerate zero-area inputs so standalone `meshed` returns an empty
  zero-cell mesh after size and aspect validation while deduplicating and
  metering standalone cut-to-cell attachment against `MOST_ENTRIES` visit and
  contact caps), merging each `y`-level's `+1` and `-1` intervals into disjoint
  query spans, querying exact uncovered-run counts in `O(log N)` from
  segment-tree run summaries and charging their emission cost before traversing
  subtrees or growing flip buffers, so buried shapes and bridged comb teeth
  perform zero unpaid traversal. Diagonal candidate discovery
  (`find_diagonals_from_union`) exits in `O(1)` when `PieceUnion::concave`
  contains no opposing corner pair and otherwise selects a canonical `D_4`
  orientation via stack-only zero-allocation lockstep `O(log E)`-metered
  boundary-edge comparison before running a single discovery pass against the
  caller's `DiagonalBudget`. Feature preparation (`build_piece_features`)
  charges `D_4`-invariant full rank-partitioned BVH construction
  (`symmetric_bvh_build_steps` for strip, concave, and pin BVHs), edge,
  `O(N log N)` bottom-up-merged range-index construction, and
  critical-coordinate sort work against `MOST_FEATURE_WORK` (`1 << 29`,
  reporting `MeshMemoryError::FeatureWork` on exhaustion) before allocating,
  deduplicates piece-overlapping cuts, faces, and pin exits before querying
  level-by-level BFS strip-BVH overlaps (picking the smaller of
  `H_strips`/`V_strips` or querying both on ties), and pre-budgets all compact
  `u32`-indexed range-segment trees (`BoundaryBvh`: `v_clip_edges`,
  `h_clip_edges`, `cut_left_edges`, `cut_right_edges`, `cut_bottom_edges`,
  `cut_top_edges`, `v_face_edges`, `h_face_edges`) against both
  `MOST_BOUNDARY_INDEX_ENTRIES` and `MOST_FEATURE_WORK` across each
  `D_4`-symmetric family before allocating (reporting
  `MeshMemoryError::BoundaryIndexSlots` on slot overflow and
  `MeshMemoryError::FeatureWork` on work exhaustion). Pre-allocation cell lower
  bounds and local sliver aspect subdivision evaluate strip areas, exact
  IEEE-754 aspect ratios, and subdivision ceilings in exact `U384` integer
  arithmetic without floating-point overflow probes for finite positive aspects,
  retaining exact `Option<u64>` counts inside `MeshMemoryError::Cells` (exact
  `Some(n)` up to `u64::MAX`, exact past `2^53`, and `None` formatted as
  `at least 2^64 cells` once any division, product, or sum reaches or exceeds
  `2^64`). Top-down quadtree refinement, capacity-gated wave-synchronous
  pin-exit refinement (charging both leaf scans before inspecting leaves or
  allocating, reserving only existing leaves before checking work and node
  headroom, and growing child capacity via `reserve_exact`), wave-synchronous
  multi-pin bisection (evaluating each wave's child overlaps before charging
  combined nodes, and charging full box/slot rescaling passes before advancing
  `scale_shift` on odd-width unbounded splits), pin-`Face` isolation
  (precharging `Face`-range and strip endpoint binary searches in
  `leaf_has_unshorted_cell_for_face` and accounting for marked-leaf splits as a
  wave-synchronous group), wave-synchronous 2:1 balancing (metering leaf-index
  setup, neighbor scans, final sorting, and remaining work/node capacity before
  reserving split-child buffers), and odd-pin flank collection (charging flank
  pushes and flank sorting/deduplication before mutating or sorting flank
  vectors) meter every `StripBvh`, `Point2dBvh`, and `BoundaryBvh` query against
  `MOST_QUADTREE_NODES` (reporting `MeshMemoryError::RefinementWork` on work
  exhaustion and reserving `MeshMemoryError::QuadtreeNodes` strictly for
  node-count overflow) using level-by-level BFS and exact `O(log^2 N)`
  range-tree query bounds (including canonical-node discovery, per-node
  prefix-maximum checks, pruned-sibling and prefix-boundary pops in
  `SegLevelTree::collect_in_int_range_budgeted`, and level-grouping, event-scan,
  and `count`/`collect`/`update` passes across union-sweep levels). Sequential
  leaf clipping precharges leaf iteration, single-pin critical-coordinate binary
  searches, strip-to-grid endpoint lookups and sorts before allocating strip
  buffers (picking the strictly smaller global cover `H_strips`/`V_strips`, or
  querying both covers and picking the lighter leaf cover on global strip ties
  so pass-vs-refuse `ClipWork` thresholds remain `D_4`-invariant), and streamed
  aspect-division counting and plan materialization (`2 * subs.count()`) before
  inspecting subrectangles or allocating plans; it counts each leaf's cells
  directly over compressed `OccupiedSlices` against the remaining cell cap
  (`most - confirmed_cells`), stops immediately on cap overflow (and, when the
  leaf's cells fit the caller's cap, refuses axis subdivision counts exceeding
  `u32::MAX` with `ClipWork` before plan construction) before materializing that
  leaf's `SubRectPlan` vector, then precharges cell emission, full
  rank-partitioned `LocalCellBvh` construction (`symmetric_bvh_build_steps`,
  also used by `SpecialTree::build` and active-face `LocalRectBvh::build`), face
  sweeps, two-axis boundary-run sorting, and combined per-line face sorting
  against `MOST_CLIP_WORK` (`1 << 30`, reporting `MeshMemoryError::ClipWork`
  with the active limit for both initial `Unbounded` clipping under
  `MOST_QUADTREE_NODES`—also reporting the enforced
  `most.min(MOST_QUADTREE_NODES)` effective cell cap on overflow in both
  standalone and network refusals—and final mesh clipping under
  `MOST_CLIP_WORK`) before allocating emitted cells or sorting; empty nodes
  disjoint from `U` are discarded immediately via the smaller of
  `H_strips`/`V_strips`. Also, per-layer piece-index `WorldRectBvh` (backing cut
  attachment) and feature-assignment `WorldRectBvh` construction precharge
  `symmetric_bvh_build_steps` against `MOST_ENTRIES` before collecting BVH input
  or allocating nodes, `WorldRectBvh` distinct-tag queries deduplicate each BFS
  level in linear time via tag stamps without sorting, cut attachment meters
  piece-index BVH traversal directly against its visit budget, and callers
  charge `sort_step_cost` before sorting multi-piece feature hits and piece-cut
  hit lists; cut planning (`plan_cuts_with_budget`) and dual-tree cut clustering
  (`cluster_indexed_rects_within_gap_with_work_budget`) validate `checked_grown`
  allocation-free, precharge `RectBvh` construction work via
  `symmetric_bvh_build_steps` against a proportional `16 * max_visits` BVH
  build-work budget before allocating `Sets`, copying rectangles, or building
  nodes (reporting the actual enforced build-work limit separately from spatial
  visits), and charge ancestor-walk, ancestor-sort, and child-check work during
  union-wave propagation to `visit_budget`, piece-cut overlap collection
  (`PieceCutCollector::new`, taking a count and lazy iterator over
  `joining_indices` without copying a separate `joining_cuts` rectangle vector)
  and compact-cut candidate evaluation (`candidate_eval_bvh_cost`, using the
  exact obstacle count and falling back to raw cuts on overflow, while also
  capping containment clip buffers dynamically against the live remaining visit
  budget without breaking the single-containing-shape fast path and precharging
  both multi-rectangle containment and `distance_cover` exact union sweeps via
  `union_area_sweep_steps` before copying inputs or allocating sweep buffers)
  enforce their budgets before materializing inputs, network cut attachment
  (`Builder::cuts`) filters piece candidates to geometrically overlapping piece
  bounds (independent of fixed-grid bucket alignment), deduplicates coincident
  unfootprinted cut rectangles under precharged sort work, and streams cell
  unions through `Mesh::over_unordered_budgeted` (while sorted
  `Mesh::over_budgeted` charges `sort_step_cost(found.len())`) under shared
  `MOST_ENTRIES` visit and cut-cell contact caps, and world-`f64` cell-edge
  collapse checks run only for standalone `meshed` callers while electrical
  `networks` stays in exact piece-local coordinates so reflected networks build
  identically past `2^53`; layer-level diagonal section ordering (charging
  partition + sort work for every `>= 1` diagonal before partitioning diagonal
  buffers), piece-atomic section-end node remapping (charging all orthogonal
  ends together and all diagonal ends together across the piece before remapping
  any end), and visibility `ShadowEnvelope` line sorting precharge
  order-independent `sort_step_cost(n)` bounds; diagonal finalization relies
  solely on exact `i64` endpoints without casting endpoints to `f64` for
  collapse checks. Intersecting nodes with `H > h_fine` subdivide when
  `H > h_coarse = 2^K * h_fine`, when `w_local(Q) < W_FACTOR * H` (queried
  symmetrically from `H_strips` and `V_strips` BVHs annotated with subtree
  minimum strip width), or within fixed physical halos: `h_fine` around pin
  exits and concave union corners, size-adaptive `h_cut(B)` around cut-footprint
  exteriors queried via four directed level-indexed orthogonal range-segment
  trees (`cut_{left,right,bottom,top}_edges`, proving
  `R ∩ (Q ± h_cut) != ∅ ∧ ¬(R ⊇ Q)` in worst-case `O(log^2 N)` even across
  alternating cuts spanning an empty gap while excluding cut interiors in
  `O(log^2 N)`), and size-adaptive `h_face(F)` along `∂F` queried via
  level-indexed 2D orthogonal range-segment trees (`v_face_edges`,
  `h_face_edges`, guaranteeing worst-case `O(log^2 N)` interior queries even
  under `N` nested faces with staggered tops). Multi-leaf pieces
  (`root_depth >= 1`) symmetrically refine `h_fine` leaves whose closed box
  contains a pin exit one level to `h_fine / 2` (halving pin-corner vs.
  pin-interior shorted footprint variation without widening `q_tree` or rippling
  outside the pin halo), followed by multi-pin bisection (every closed leaf
  holds `<= 1` distinct pin exit), BVH-indexed synchronous-snapshot pin-`Face`
  isolation probing each overlapping strip's four corner grid cells without
  materializing the leaf's full Cartesian clipping grid while metering face-BVH,
  level-by-level BFS strip-BVH overlap checks, and symmetric up-front strip
  probe counts (querying both `H_strips` and `V_strips` on equal global strip
  counts) against `MOST_QUADTREE_NODES` (invariant to `Face`/pin order, 90°
  rotation, and reflection), and 2:1 face-neighbor balancing across shared
  positive-length segments inside `U`. Final leaf clipping and pin-`Face`
  isolation query collinearly merged `∂U ∪ ∂B_k ∪ ∂F_k` boundary segments via
  the `O((log N + k) log N)` range-segment index
  (`BoundaryBvh::build_merged_pair_budgeted`) with `Θ(log^2(count))`
  canonical-search and per-hit work accounting, snap overlapping strips from the
  smaller of `H_strips`/`V_strips` onto the leaf's grid, deduplicate them, and
  insert them into `OccupiedSlices` with immediate `most` enforcement, emit
  inter-subrectangle faces in a single linear two-pointer sweep (omitting
  `FaceGeom` and line-face maps completely when `LayerSections::None` is
  requested while emitting identical electrical FVM faces), charge all clipping,
  cell-emission, BVH, and face-indexing work against `MOST_CLIP_WORK`, and carry
  exact owning piece indices straight from per-layer drawn-shape `WorldRectBvh`
  feature assignment into both `Builder::faces` and `Builder::pins` (including
  level-by-level `any_overlapping_budgeted` checks for pin-rectangle coverage
  and metered `Mesh::at_exact_budgeted` lookups for pin exits, avoiding
  bucket-index scans across broad faces and bounding-box rescans across nested
  disconnected rings), pre-checking irreducible per-layer assignment and
  net-wide face/pin attachment visit minima before allocating per-feature index
  lists, meshes, or owner maps and charging padded cell-BVH candidate inspection
  to the spatial visit budget while charging the face-cell contact budget only
  for exact piece-local overlaps against `MOST_ENTRIES`.
- *Final-root orthogonal cross-sections and conservative diagonal pruning:*
  Natural collinear edge-to-edge chains and critical-coordinate chords (`∂U`,
  `∂B_k`, `∂F_k`, and pin coordinates) are extracted piece-wide on the final
  electrical root graph after `cuts`, `faces`, and `pin` under two-pass
  `D_4`-invariant `OrthoBudget` accounting (precharging `RootGraph::build`
  against `OrthoBudget` and `collect_specials` cell grouping, special-cell bound
  scans, and root sorting against `DiagonalBudget` before allocating either
  adjacency structure, charging per-line chain scans, natural interior-chord
  binary searches, critical chord iterations, and collinear line-face
  lookups/scans while evaluating all X and Y natural runs and critical chords
  under normalized step exhaustion, dropping retained sections, witnesses, and
  both axes' clean-chord maps immediately if combined faces exceed `faces_left`,
  charging combined section faces once across both axes before evaluating `poly`
  `SectionEnds` piece-wide and moving end weights into single-variant sections
  without extra clones). Chords straddled geometrically by any merged cut or pin
  cell are skipped regardless of which side of the chord that cell's center lies
  on, avoiding KCL-violating partial chords or perimeter wrapping around a cut
  and relying on clean flanking `∂B` chords instead. Symmetric center ties form
  reflection-equivariant whole-cut pairs `{C_L, C_H}` (collapsed to `C_L` on
  non-`poly` layers only when every reassigned root is source-free and
  `faces(C_H) - faces(C_L) == ±∂_G(R)`, while charging `max(|C_L|, |C_H|)` faces
  so section-face budget refusal stays reflection-invariant). Fixed-offset
  `poly` `SectionEnds` sampling computes exact integer-span chord clearances via
  `StripBvh`, keeps transverse chord endpoints, breakpoints, cell intervals, and
  neighbor face spans as exact `ExactCoord` (`LineKey`) coordinates (preserving
  `1 nm` chords even when centered `f64` endpoints collapse on `2^54 + 8`
  pieces), and evaluates normal-axis cell bounds relative to the chord line `at`
  against `±d` (so small offsets such as `±0.5 nm` stay distinct and preserve
  full interpolation precision even on `2^54 nm` pieces), charges every
  strip-BVH clearance, range-filtered port chord, and merge operation to
  `OrthoBudget` / `DiagonalBudget`, deduplicates breakpoints by exact `LineKey`
  equality and activates/expires cells against exact interval bounds `[ya, yb]`
  with Neumaier compensated length summation (preserving representable `1 nm`
  intervals on `2^54 nm` bars identically under reflection), classifies active
  cells by exact interval gap in strict `O(K log K)` via minimum-gap per-role
  heaps with lazy expiration, caches each strict cell's sorted target-side
  neighbor faces with a monotonic sweep cursor alongside topological axis-face
  adjacency checks (so boundary-incident cells always win over non-incident
  cells across empty space or under reflection without rescanning hanging
  neighbors), and charges every stored copy of `SectionEnds` (including both
  variants of a tied `poly` diagonal, charging the combined open-port root count
  once across all four ports with normalized step exhaustion so face-budget
  refusal counts stay `D_4`-invariant) to the face budget. Diagonal candidates
  discovered via `find_diagonals_from_union` (returning in `O(1)` when
  `PieceUnion::concave` has no opposing corner pair, selecting a canonical `D_4`
  orientation via a stack-only zero-allocation lockstep `O(log E)`-metered
  boundary-edge comparison, and running a single discovery pass against the
  caller's `DiagonalBudget`, while compact-cut fallback reuses the piece's
  already-built `PieceUnion` without re-charging diagonal work) are finalized
  piece-wide on the final root graph using line-straddling BVH queries,
  whole-section `{D_L, D_H}` tie handling (charging `max(|D_L|, |D_H|)` on
  collapsed pairs), two-pass piece-wide diagonal and face accounting (evaluating
  all candidates under order-independent `sort_step_cost` cut compaction with
  exact-capacity shrinking and normalized step exhaustion, deferring candidate
  geometry errors until all candidates' steps fit so step vs. geometry
  precedence stays piece-wide invariant under reflection, dropping retained
  faces if either limit is exceeded, checking combined diagonal count before
  combined face count, and on `poly` charging combined open-port root counts
  once across all retained candidates so refusal kind, deficit, and remaining
  counters stay `D_4`-invariant across disjoint candidates), and conservative
  KCL pruning (`OrthoSplitPruner` over `SourcedTree`—querying only the closed
  `[win_lo, win_hi]` window of each candidate split directly from `StripBvh` and
  checking diagonal corner neighbors against `OutsideSide::Ambiguous` under
  per-probe caps of `MAX_SPLIT_PROBE_VISITS = 4,096` with no full-line chord
  cache, summing each chord's exact `Span::Axis::length()`, expanding boundary
  queries across single-cell source-free straddlers at the split line's
  endpoints, applying `multi_factor` conservatively across orthogonal-split
  cutsets, capping per-diagonal `SourcedTree` node and merged-root member
  inspections at `MAX_SPLIT_MEMBER_VISITS = 4,096`, and gating on
  orientation-invariant piece-level cardinality pre-checks—and `WitnessIndex`
  exact `±∂_G(R)` certificates, both strictly isolated from `DiagonalBudget`).
  Per-layer `Face` and pin-exit assignment maps each feature directly onto its
  owning pieces via a `D_4`-symmetric tagged `WorldRectBvh` using level-by-level
  BFS distinct-tag deduplication under `MOST_ENTRIES` visit and pair caps,
  avoiding quadratic bounding-box scans across nested disconnected rings while
  keeping refusal thresholds invariant across rotations and reflections. Cell
  implant lookup (`Index` in `network.rs`) uses a lazy `D_4`-symmetric
  `StaticBvh<Rect, usize>` bounded upfront by `symmetric_bvh_build_steps`
  against `MOST_ENTRIES * BVH_BUILD_WORK_PER_VISIT` (removing the fixed
  `2000 nm` bucket grid that blew up on millimetre-scale boxes and the throwaway
  per-net bucket map in `index_members`), and meters diffusion-contact
  `Builder::implant` lookups via level-atomic BFS against `cut_visit_limit`.
  Reported cross-section geometry queries (`Drawn::crossed` and `Drawn::holder`
  in `measuring.rs`) choose between a linear scan and a lazy per-layer
  `StaticBvh<Rect, usize>` using both the layer's shape count and the number of
  queries to report (`Drawn::prepare_layer` in `layers()` and `poly.rs`, plus an
  automatic per-layer query counter, building only when a layer has `>= 32`
  shapes and at least `max(4 * ceil(log2(n)), 20)` queries; the counter and the
  threshold are `static_bvh`'s `LazyRectBvh` and `min_queries_for_tree`, which
  the matching check's measures share), keeping passing and few-row layers free
  of `O(n log n)` build cost and `O(n)` index storage while sorting matched
  indices in `crossed` to preserve original shape order and short-circuiting
  `holder` on the second distinct owner without allocating a set.

*Coarse ceiling and baseline qualification rationale:* `K = 3` (`W_FACTOR = 4`)
is chosen over `K = 4` for tighter coarsening bounds and smaller root-anchor
shift periods on wide buses. Three coarse-grid shifts against the legacy
`size = 1.0` Cartesian baseline (with zero pass/fail verdict flips)—higher EM on
`folded_cascode_gf180mcuD`, a higher conservative `narrow_poly` head drop on
`voltage_divider*_gf180mcuD` while keeping `h_cut = h_fine`, and higher
`same_wiring` spread on `dac_comparator_sky130A`—are accepted because four-size
convergence sweeps confirm the quadtree eliminates legacy Cartesian sliver and
unclipped-face discretization artifacts. Full all-block qualification, `K = 3`
vs. `K = 4` sweep, mesh-halving, four-size convergence, symmetry, anchor-offset,
and 1,024-unit GF180MCU MIM array scaling measurements
(`//ledare/signoff:mim_array_scaling_test`) are recorded in
[scalable_signoff_mesh.md](../../proposals/done/scalable_signoff_mesh.md#acceptance-criteria-and-benchmarks).

*Rejected:* retaining the piece-global Cartesian grid and raising `MOST_CELLS`
alone (keeps quadratic line-projection memory and slow solves on large arrays);
retaining the fixed `2000 nm` bucket `Index` (exhausts `MOST_ENTRIES` on 67
millimetre-scale rectangles and forces throwaway per-net bucket allocation);
eagerly building per-layer `Drawn` BVHs on layers whose sections are never
reported; accepting arbitrary `f64` mesh targets with a centered-`f64`
coordinate fallback (can silently discard thin metal arms past `2^53 nm` when
centered floats collapse and duplicates the entire quadtree/clipping geometry
path); pairwise active-run scanning in over-limit wire grouping (`O(N^2)` on
wide combs and staggered stubbed spines); globally raising `MESH_SIZE` (coarsens
minimum-width wires equally with wide plates); fixed-axis slabs or global 1-span
splitting (orientation-asymmetric); subdividing every contact below `h_fine`
solely to shrink the conservative `voltage_divider` `narrow_poly` head drop
(quadruples cells on multi-thousand-contact power stages while the default mesh
already converges cleanly under halving with zero verdict flips); wrapping
orthogonal chords around straddling cut/via roots (overcounts perpendicular
branch inflow divided by bus width); emitting non-root-clean partial chords
through straddled contacts (breaks KCL and creates large mesh-halving jumps on
bar-contacted poly resistor heads); and raising `K` to `4` when `K = 3` already
matches every existing block byte-for-byte.

**A switching block's wires are held over the period that each activity's
transient ends with, through a 0 V source at each terminal of its devices,
placed in the testbench.** An activity (specs.md, "Hooks, DC states and
activities") is a testbench that places the block once, driven as its use drives
it without pause, the transient that simulates it and its period: the check
simulates a copy of the testbench with the block's devices, at every level of
its hierarchy, placed in it instead, each terminal joined to its net through a 0
V source (`operating_point.metered`), whose current ngspice saves, as it saves
every source of a testbench, and takes each terminal's current over the
transient's last period, interpolated at its start (`Waveforms.over`). A
device's every terminal is placed, as over a period its gate and bulk carry what
charges its capacitances, on the comparators a quarter to two fifths of what the
drains carry: a MOSFET's gate current enters the poly over its fingers'
channels, and its bulk's the tap of its bulk's net nearest each finger
(`_nearest_tap`), as the well carries it least far there and the check has no
network of the well's resistance; a resistor's body's, the tap nearest each
strip; a bulk whose net has no tap in the cell leaves through the substrate,
past the cell's wires; a capacitor's, its plates where they face each other
(below). The network is linear, so one solution per region where current enters,
for each set of resistances and exit, gives every cross-section's and cut's
current at every time as the regions' currents weighted, and each of the figures
that the next entry holds is exact for currents linear between the transient's
times (`over_period`): the time averages over every condition's period by one
product, and the rest a period at a time, a block of rows at a time, whose
currents stay in the processor's caches (`over_periods`); what a net carries is
reported as the average over the period of the larger of what its regions let in
and what they draw, which counts current that flows between its regions, as a
bulk's back to its tap, beside what its pins carry. An activity's currents
balance, within `KCL_TOLERANCE`, at each time of the period, where no pin leads
out, as a DC state's do; the transient solves on SPARSE, as on KLU, the decks'
solver, ngspice left a net of a downstream block's logic 59 nA out of balance
(ledare/toolbox/ngspice/docs/decisions.md, "An activity's metered transient
solves on SPARSE ..."). *Rejected:* ngspice's `savecurrents` (a BSIM4 device's
channel current alone, without its charge currents) and `.probe` (devices at the
top level only), each device's terminal voltages replayed as piecewise linear
sources, the operating point's way extended (the charge currents would follow
the interpolation between time points) (proposals/done/electromigration.md,
"Over a period of activity"); the average over every period but the first, or a
start that the activity states (the last is the furthest from the initial
operating point, and the spec states how many come before it by the transient's
stop time); a device's gate and bulk currents left out, as at DC (an internal
net that joins drains to gates, a latch's, wouldn't balance, and the
comparators' supplies would lose the junctions' charge); each bulk's current
shared by every tap of its net (a far tap would carry what the near one does);
every condition's currents over its period in one product, a block of rows at a
time (its build was stopped after about 900 s on the folded cascode, at a load
near 45, where main's took 158 s; likely, as each block read every condition's
currents from memory again); the figures a period at a time over every row at
once (2.1 s against 0.49 s on the folded cascode's largest call, likely as each
of its temporaries was a fresh allocation the size of every row's currents).

**Transient-current integration integrates a period once where another repeats
its sampled currents and its times exactly, and compares peaks in exact
arithmetic on every response column it receives.** figures.rs's `over_periods`
finds the periods whose currents and times are equal bit for bit, integrates
each of them once, and gives each period its figures in the original order, so
equal figures still name the earliest condition. Each cross-section's or cut's
current is sampled at each time from the response columns passed to
`over_periods` and their corresponding currents, a coefficient of 0 of finite
currents adding nothing, and integrated step by step as linear between times;
`over_periods` itself performs no region grouping. Which way a current peaks
higher is exact arithmetic's answer (figures.rs's `higher`), so that rounding
can't choose the direction (macOS's Accelerate and OpenBLAS rounded the Python's
product differently, and swapped a test's nearly equal peaks): peaks apart by
more than the sum's rounding bound compare as computed, the bound of each time
its terms' own, which is 0 where none is, and nearer ones are summed exactly
where either could peak. A bound of every term at the period's largest current
alone, which a cross-section carrying little or nothing beside a large current
never clears, had the buck stage's planning sum exactly at nearly every row and
time, for an hour. What a net carries counts every original region's
contribution, and `no_pin` checks KCL balance on the original regions.
*Rejected:* periods alike within a tolerance (nearby currents may put a wire on
opposite sides of its limit); regions of a common waveform added in an RMS
quadratic form inside `figures.rs`, as the Python did (summing already-solved
response rows in floating point can swap nearly equal peaks, choosing a
direction whose average is much smaller and hiding an over-limit wire); merging
opposing-sign feeds before counting what a net carries (that count needs every
region's unsigned contribution).

**Switching solves collapse regions with identical ordered inlet signatures into
one combined right-hand side basis column per group before solving, with
exact-order fallback at the 1 pA cutoff and conservative margin fallback near
bidirectional peak ties.** Multi-unit devices such as large MIM capacitor arrays
and multi-finger MOSFETs otherwise perform `O(units)` redundant linear
back-substitutions, Arrow reads, response-tile allocations, and transient
integrations (collapsing them cuts the 1,024-unit MIM array report from 45.9 s
and 382 MiB to 7.2 s and 230 MiB, and `buck_stage_sky130A` from 90.2 s to 19.7
s). In `check.rs::measure`, `region_groups_of(&Inlets)` groups regions that
share the exact same non-empty ordered sequence of
`(device, terminal, part, parts)` inlets (requiring finite `part`, finite
nonzero `parts`, finite `part / parts`, and bitwise equality of `part` and
`parts`), such as equal-area plates of one MIM capacitor, fingers of one MOSFET,
or strips of one resistor. Because both `entering_of` (`State::Held`) and
`StoredEntering` (`State::Derived`) evaluate each inlet solely from
`(device, terminal, part, parts)` and device-level quiet status in `inlets`
order, regions with the same signature carry bit-for-bit identical `amperes`,
`gross`, and `left_out` waveforms in every state. Passing one `RegionGroups`
built from `Inlets` into `measuring::measure_states_with_groups` gives both
`State::Held` and `State::Derived` identical grouping, preserving exact
bit-for-bit held-vs-derived report equality. Representative-only reads for
`State::Derived` require an explicit opt-in via
`Derive::representative_reads_preserve_errors` (enabled on `StoredEntering`,
whose `of` constructor pre-scans and validates every terminal against the
immutable plot; custom readers default to `false` and receive full uncollapsed
region slices so batch validation and error precedence stay unchanged). For each
switching component, `build_switching_basis` combines each multi-region group's
component-local feed shares into one sorted sparse right-hand side column
`b_group = Σ b_c`; any component containing a non-finite share stays completely
ungrouped so `Solved::validate_rhs_sparse` reports the exact original column and
row error, and any finite group whose sum overflows stays ungrouped in its
original `comp.here` order without reordering interleaved regions. In
`collect_switching_waves`, `figures::period_carried_weighted` multiplies each
representative's same-sign current by its group multiplicity, falling back to
exact-order `figures::period_carried_indexed` over the already-loaded compact
waveforms whenever `most` is non-finite or lies within
`[0.5 * FLOOR, 2 * FLOOR]`; because same-sign summation cannot err by a factor
of two, this fallback keeps the 1 pA net cutoff and `no_pin` activation exact.
In `measure_exit_switching`, `figures::over_periods_checked` applies a
conservative floating-point margin check for rows with a bidirectional limit —
testing peak separation against `1e-5 * peak + 1e-10 * scale` where
`scale = (unit * here_count * largest).max(part_l1)` covers typical solver and
readout rounding and large-scale cancellation (with `1e-14` symmetric-direction
and `1e-12` dead-stub shortcuts gated on `1e-10 * scale <= 1e-3 * bi_limit`) —
and falls back to the original ungrouped solve for any uncertified
`(row, period)` pair (leaving certified periods at their grouped figures),
dropping the outer grouped response buffer and deducting live figure bytes from
`RESPONSE_BUDGET_BYTES` before tiling fallback recomputation and recording or
patching those entries into `Worst`. Components without any group of size at
least two stay on the exact ungrouped fast path, and `no_pin` remains on the
original regions. *Rejected:* grouping `State::Derived` alone (breaks
bit-for-bit `State::Held == State::Derived` parity); grouping without a peak-tie
margin fallback (combined-response rounding can break a peak tie and flip a
bidirectional verdict); weighted multiplication alone at the 1 pA cutoff (can
drop a net and skip `no_pin`); representative reads for arbitrary `Derive`
readers without opt-in (can reorder storage-order errors); grouping by
approximate waveform similarity; and grouping `no_pin` balance checks (already
O(times) memory via 16-region streaming chunks).

**Switching figure integration reuses a sparse deduplicated response across
periods, vectorizes unipolar and bipolar step sums, and prunes dominated rows
against provably bit-exact per-layer and over-limit upper bounds.** Integrating
every mesh cross-section and cut densely over every transient period otherwise
repeats identical row work across periods and integrates thousands of interior
cells whose currents cannot affect any reported layer worst, wire over limit, or
noise floor (on downstream GF180MCU blocks, this cuts `bit_11` from 74.7 s to
5.7 s and `sar_logic/control` from 247.5 s after direct Arrow column slicing to
19.3 s with byte-for-byte identical reports). `figures::PreparedResponse` scans
a response tile once across all periods, deduplicating bit-identical finite rows
into compact CSR storage, skipping all-zero rows and period-inactive regions,
and packing surviving rows into 4-lane sparsity-sorted tiles
(`PACKED_WIDTH = 16`, non-FMA rounding preserved on every architecture, with
dense fallback for non-finite responses or periods). `figures::sums` keeps its
fixed 4-way `RUNNING = 4` accumulation order while adding a bit-identical
unipolar fast path (`bottom >= 0.0 || top <= 0.0` with finite endpoints, where
no step crosses zero and `|a| * w` matches `±(a * w)`) and hoisting the
zero-crossing check outside the 4-wide vector loop on the bipolar path so LLVM
auto-vectorizes the hot loop cleanly. During `measuring::measure_net`,
`PreparedResponse::over_period_pruned` computes each active region's `Sums` once
per period, bounds every unique row's four figures in `O(nnz)` via exact mean
linearity, convex directional-integral subadditivity, and Minkowski's `L^2`
inequality for RMS (with conservative floating-point and, when region grouping
is active, `1e-8 * scale` margins), seeds each layer's top upper-bound candidate
first so bounds are tight even on period 0, and skips exact integration and
`worst::record_row` only for rows strictly below `(1 - 1e-4)` of the current
layer worst key, store maximum value, and limit `1.0`, at or after each layer's
earliest proven-active row (preserving `by_layer` ordering) and above the
noise-floor pre-filter (`10 * NOISE`). Grouped runs intentionally certify peak
direction per `(row, period)` pair (rather than recomputing certified periods
row-wide when an unrelated dominated period is uncertified): certified periods
keep their grouped figures under the same solver-and-readout grouping rounding
contract as all other certified rows under `RegionGroups` (where only peak
direction is certified against `1e-5 * peak + 1e-10 * scale`, without claiming a
tighter ULP bound under cancellation), uncertified `(row, period)` pairs fall
back to exact ungrouped evaluation, and both pruned-vs-unpruned and
`State::Held`-vs-`State::Derived` stay bit-for-bit identical. Grouped runs also
tighten lower bounds conservatively (`min(up, down) - 1e-8 * scale` on
uncertified rows, and zero lower-bound tightening on ill-formed grouped
periods), share repeated periods via `Rc` with last-use eviction, index cached
periods directly into output arrays during unpruned `figures_over` without
holding a second copy, pack tiles in bounded ~1 MiB chunks, pre-reserve exact
`total_nnz` for `PreparedResponse` CSR arrays, read certified figures directly
from `buffered` during fallback without a secondary per-row copy, include
`PreparedResponse` CSR and grouped metadata in `RESPONSE_BUDGET_BYTES` tile
sizing, and release outer buffers before ungrouped refinement. Components stream
one at a time in exact original order (`O(nodes)` component memory and unchanged
component error precedence); at the end of a net, `pruned_layers_verified`
checks every pruned layer's final `judged`, `named`, and over-limit rows against
the true `zero = names.zero()`, truncating net problems and re-measuring the net
without pruning if any pruned layer ends within the noise floor. *Rejected:*
scaling `nnz == 1` rows directly from `sums(w_k)` without exact refinement
(introduces 1–2 ULP drift on winning rows and breaks exact golden parity);
preserving row-wide grouped fallback across unrelated dominated periods (defeats
pruning on grouped nets or perturbs a certified period's grouped rounding
depending on whether an unrelated dominated activity is present); skipping
`by_layer` earliest-row tracking or end-of-net noise-floor verification (can
reorder layers when leading rows carry tiny currents or alter `Names::first`
tie-breaking on noise-floor layers); and updating `PruneBounds` from raw
uncertified grouped `bi` figures (a flipped grouped peak direction could
overstate a layer's lower bound and prune the true winner before ungrouped
fallback).

**Contiguous runs of single-node exits share one grounded Laplacian
factorization, one waveform pass, and convexity-pruned superposition with direct
per-exit fallback near peak ties, limit crossings, and cancellation.** Power
nets with many passed-through pin columns (for example, `dac_driver`'s 37-pin
`vref` and `vss` nets, each with 111 single-node exits across three resistance
corners and 150 transient sessions) otherwise repeat factorization, region
solves, Arrow reads, `O(nnz)` upper-bound scans, and waveform integration once
per exit; combining single-node exits cuts `dac_driver` parent electromigration
from 6 h 03 min (21,755 s) to 46 s (471× faster), `sar_logic/control` from 19.3
s to 11.6 s (32× cumulative), and `dac_driver/bit:bit_11` from 4.9 s to 2.4 s
(31× cumulative) with zero verdict, wire, cut, or exit-name changes and maximum
relative float difference `<= 3e-8` (well inside `Decided 8 = 1e-5`). On any
connected component whose edge conductances are strictly positive, well-scaled
(`1e-100..=1e100`), and well-conditioned (`max_diag / g_min <= 1e8` and
`(max_diag / g_min) * (component_len - 1) <= 1e12`, ensuring by Kron reduction
that no single-node grounding can round an LU pivot to zero or
overflow/underflow) and whose DC entries and switching shares (and totals) are
finite and bounded in potential
(`((component_len - 1) / g_min) * ||b||_1 <= 1e150`, preventing hidden solver
overflow on any exit's solve), a maximal contiguous run of `E >= 2` single-node
exits `g_0, ..., g_{E-1}` (chunked to at most `MAX_SUPERPOSITION_EXITS = 512`)
factors `L_0` grounded at `g_0` once, solves `D <= E - 1` deduplicated unit
columns `L_0 v^(d) = e_{g_d}` in bounded `SOLVE_BUDGET_BYTES` chunks to obtain
canonicalized unit-scaled readout shifts `u^(d)_r = -unit_r * readout_r(v^(d))`
(canonicalizing `-0.0` to `+0.0`) and maximum exit effective resistance
`r_eff_max = max_d |v^(d)[g_d]|`, and evaluates every exit via exact algebraic
superposition `I^(e)_r(t) = I^(0)_r(t) + u^(e)_r * w_tot(t)` where
`w_tot(t) = sum_c S_c * w_c(t)` is the total current entering the component (and
analogously `I^(e)_{r,j} = |I^(0)_{r,j} + u^(e)_r * I_tot_dc[j]|` for DC).
Because `|mean|`, `up`, `down`, `uni`, `rms`, and DC `|I|` are convex in scalar
`u` (and `bi <= uni`), `PreparedResponse::eval_superposed_period` computes base
`O(nnz)` bounds once per period across all `E` exits, combines them in `O(1)`
per row with `[u_min, u_max] * sums(w_tot)` (using per-row `row_best_key` in
`PruneBounds` so already over-limit rows also prune strictly dominated periods
and exits), integrates `I^(0)_r(t)` once per surviving unique row, prunes
interior exits by convexity across `[u_min, u_max]` and prunes dominated
`<= 1e-11` solver-noise `u` clusters conservatively, while always evaluating
every distinct `u` sub-group on surviving clusters (collapsing only exact
bit-identical `u` groups to their earliest certified exit, so `Names`
tie-breaking against prior history never drops a higher distinct exit) and
bounding `bi` by `uni` whenever peak direction is uncertified before pruning.
Survivals are buffered in bounded memory (`SUPER_RECORDS_BUDGET_BYTES = 32 MiB`,
reserved in `super_tile_height` for both switching and DC runs and also reserved
in full when sizing Phase-1b switching refinement sub-tiles, with power-of-two
`SUPER_MAX_RECORDS = 262_144`, collection-time `SUPER_MAX_DC_UNCERTAIN` cap, and
in-place `compact_super_records` that skips any row with pending deferred
refinements, preserves sequential `Worst` `ROUNDING` staircases by dropping
records only strictly below a clean `> 2 * ROUNDING` key gap while retaining
per-row `{first, max_val}`, and falls back to direct per-exit tile streaming if
headroom stays below 25%) and replayed into `Worst` in exact chronological exit
order (`exit 0` DC then switching, `exit 1` DC then switching, ...) so
`Worst.by` and tie-breaking match per-exit execution; exit-0 DC solving is
pre-validated before switching waveform reads to preserve DC-before-switching
error precedence. Any surviving superposed `(exit, row, period)` that fails
peak-direction certification (`is_grouped_peak_uncertain`), lies within `1e-5`
of limit `1.0`, suffers catastrophic cancellation
(`1e-10 * cancel_scale + pot_err > 1e-6 * max_fig`, where
`pot_err = 16 * f64::EPSILON * g_sum[r] * V_bound` with
`V_bound = 2 * ||V^(0)||_inf + r_eff_max * ||b||_1` directly bounds absolute
endpoint potentials and potential-subtraction rounding across every node and
single-node grounding in pruning, limit-crossing, peak-tie, and cancellation
guards), or encounters non-finite/ill-formed data falls back to direct ungrouped
`Solved::of(g_e)` strictly within `RESPONSE_BUDGET_BYTES` (with Phase-1b
refinement streaming already period-ordered entries without a `BTreeMap`, replay
scratch buffers scoped to the non-fallback path so earlier tiles never retain
buffers across fallback, and direct DC fallback sizing `dc_vals` via
`direct_dc_fallback_sub_height` after reserving recording scratch). Just as with
`RegionGroups` and sparse LU factorization under `Decided 8 = 1e-5`, sub-`1e-8`
floating-point rounding between `L_0 + u * w_tot` and direct `L_e` is accepted
on certified figures away from limit `1.0`, including at `TIES = 1e-6` naming
boundaries where two exits sit within ~1 ULP of `TIES`. *Rejected:* applying
superposition to multi-node exits (requires low-rank Sherman–Morrison–Woodbury
updates whose rank grows with pin count, whereas multi-node exits occur at most
once per component); skipping limit-boundary or cancellation fallback (solver
rounding between `L_0` and `L_e` could flip a borderline `over()` verdict or
lose precision under extreme bus cancellation); adding direct per-exit
refinement around `TIES`, `NOISE`, or `ROUNDING` naming boundaries (chasing
1-ULP equivalence across every threshold between two distinct linear solves is
outside `Decided 8`'s floating-point contract); collapsing surviving
`u_span > 0` noise clusters to their earliest exit (can drop a `1e-11`-higher
exit that would evict an earlier exit from `Names`'s `TIES` band); compacting
without a `> 2 * ROUNDING` gap check or compacting rows with pending deferred
refinements (can change the parity of a sequential `ROUNDING` staircase and flip
`over()`); buffering surviving records or DC uncertainty indices without
collection-time caps (can breach `RESPONSE_BUDGET_BYTES`); and skipping
DC-before-switching pre-validation (reorders DC solver errors against switching
waveform errors).

**A current that reverses is held as the PDK's source holds it, by the figures
that the descriptor gives; on SKY130, which gives no bidirectional figure, each
direction's average to the steady limit and the RMS to the RMS limit (decided by
the user).** Every wire and cut of an activity is held to the unidirectional
limit, of a steady current, by its time average's size, as a DC state's current
is (`FIGURES`, "average"); where the descriptor gives a bidirectional limit, as
GF180MCU's design manual does (14.2: a current "averaged over one direction with
the higher peak current", the other neglected), to it by its average in the
direction with the higher peak ("bidirectional"); else by each direction's
average to the unidirectional limit ("each direction"), the conservative bound
where there is no reversing figure, as SKY130's tech LEF gives none; and where
the descriptor gives an RMS limit, as SKY130's LEF does for its metals
(`ACCURRENTDENSITY RMS`), its RMS current to it ("rms"). The report names the
figure nearest its limit. On GF180MCU a current pulsed always one way is held by
its time average to the unidirectional limit, as the manual defines it; one that
reverses is held to the bidirectional limit by the higher peak's direction, and
to the unidirectional limit by its time average too, so that a current that
reverses little isn't loosened to the bidirectional limit by a glitch the other
way: for a current that never reverses the bidirectional check is the looser,
and for one that reverses evenly the average is near nothing. Between them it is
stricter than the manual's rule read literally, by up to the two limits' ratio,
1.5: a strap at +1 mA half the period and −0.1 mA the other half is held at 1.68
of the unidirectional limit by its time average, where the bidirectional one
would hold it at 1.25 (signoff/electromigration/measuring_tests.rs's
`a_current_mostly_one_way_is_held_by_its_average`). GF180MCU gives no RMS
figure, and neither source a peak one. A figure is read through
`Tech::reversing_limit`, which refuses where the descriptor gives none (0), and
asked of through `Tech::gives`, so that a missing figure can't pass for a limit,
and the rule is the descriptor's figures, not a case for a PDK. *Rejected:* a
bidirectional figure for SKY130 derived from GF180MCU's ratio of its
bidirectional to its steady figures (another process's ratio, which no source of
SKY130's gives); only the RMS on SKY130 (its average limit holds a current that
reverses rarely, whose RMS is small); a threshold that classifies a current as
reversing, as the bidirectional check alone would need (a constant that no
source gives, and every transient's current reverses by a little).

**A capacitor's current enters its plates where they face each other, shared by
their areas.** A MIM capacitor's displacement current crosses its dielectric, so
the check lets each terminal's current into the cells of its plate's mesh over
the top plate's area, each by its area there: the top plate's (terminal a), a
shape of a net on the top plate's layer of the PDK's capacitor rules, and the
bottom plate's (terminal b), the shapes of a net on its layer that the top plate
overlaps, under it, a face of its own under each top plate, so that two
capacitors that share a bottom plate let each its current in under its own top
plates (`plates`, a `Face` each). When multiple capacitor layouts share a
top-plate layer and have distinguishing markers, every top plate must match one
layout's distinguishing marker signature, which identifies the matching
capacitor class(es) and selects the required bottom layer even when only a
different candidate bottom layer overlaps (reporting a missing bottom plate if
the matched layout's layer is absent, or missing or conflicting markers if the
markers match no layout; inlet matching then restricts the plate to those
matched classes even when only one schematic subgroup shares its drawn layers).
A device of several multipliers shares its current by its top plates' areas, and
several of the same cell, size and local nets in one cell share theirs alike, as
resistors of the same cell, size and local nets share their strips: strips and
plates are matched within each placed cell by its own local nets (so ports a
parent ties together do not collide), with drawing-rule presence and drawn
layers validated for every strip and plate (evaluating each resistor body/head
layer pair separately so unrelated shapes on another head layer do not mask a
valid strip, and resolving multi-layer strip candidates by device class, size
and distinguishing markers). Whenever multiple drawable subgroups share the same
local nets and drawn layers, exact ordered `(width, length)` dimensions (from
strip direction for resistors, and from placement rotation and turn records for
capacitors) and distinguishing markers (such as GF180MCU's `hres` and `pplus`
between `ppolyf_u_1k` and `ppolyf_u`) are enforced to tell them apart (with
distinguishing resistor body/strip markers also validated across all drawable
classes sharing the same local nets and body layer, even when only one head
layer is drawn, while leaving single-subgroup dimension shortfalls to
`matching`'s `unit_devices` and `end_dummies` rules). The plates' metal then
carries it to their cuts and pins, the bottom plate's held to its metal's limit
and the top plate's reported, as no source limits it. A capacitor that draws
current where the cell has none of its plates fails, as a resistor without
strips does. A resistor, a capacitor or a diode (below) that draws less than 1
pA at every time draws none, where it has its strips, its plates or its
diffusions too, as the check reads "draws current" for that refusal (`FLOOR`):
at a DC state a capacitor carries only the simulator's rounding, and a resistor
in series with one, as the Miller OTA's nulling resistor, femtoamperes. Placed,
the Miller OTA's compensation capacitor's rounding, about 0.1 pA on sky130A,
differs at each of its corners, and moved `out`'s `m3` by 2.7e-9 of itself, past
the rounding within which the report names the earliest condition, so that it
named a passive corner rather than the typical one; with the floor, its figures
are step 8's within 2e-13 of themselves. What such a passive would let in is
kept apart, by region, the sum of its currents' sizes (`Entering.left_out`), and
every balance tolerates it (measuring.rs's `unbalanced`), of a region that no
contact joins to metal and of a piece of metal, or of metal and poly, that no
pin leads out of, at a DC state and at each time of a period: one fails only
where what is left, less 1.001 times what was left out, is 1 pA or more and more
than `KCL_TOLERANCE` of the rest's sizes. With every current, what is left
differs by at most what was left out, and the sizes by exactly it, so a balance
fails only where it fails with every current too, in exact arithmetic (rounding
can tip one at the boundary), and the floor never fails one that held: on a
piece without a pin, a device's 1.2 pA beside a quiet passive's −0.4 pA balance,
0.8 pA together, where 1.2 pA alone wouldn't in that experiment. The price is
what it lets pass: where Q is what was left out, projected onto the piece, what
is left may exceed the cutoff without it by up to 1.001 Q, and the cutoff with
every current by up to 2.001 Q, unseen, as a kept device's +10 pA beside twenty
quiet passives' +0.9 pA each, 28 pA with every current; a numerical check, it
gives that up rather than fail a balance that holds. A current that the check
reads and that isn't finite fails it, as one that compared as none would widen
every balance that it reaches: every terminal's of a passive and of a kind that
it doesn't place, and a MOSFET's where it lets current in, not a bulk's whose
net has no tap in the cell. A pinned net whose current reaches 1 pA only with
such passives', as 0.8 pA beside 0.4 pA, isn't reported, which this leaves.
*Rejected:* its current at its plates' cuts, as a resistor's at its heads'
contacts (the CDAC's units, `passives.capacitor_unit`, reach their bottom plates
with a wire on the plate's own metal, no cut, and the bottom plate's metal would
carry nothing); refusing a capacitor that draws current, as step 5 did (the DAC
comparator and its CDAC would be refused once it has a spec); every passive's
current placed however small (the rounding above); the floor for capacitors
alone (a resistor's femtoamperes are as much rounding, and the refusal reads
both alike); the floor for every device (a MOSFET's leakage is placed today, and
every block's figures would move by it); the balance blind to what the floor
leaves out, as before (the false error above); the balance judged on every
current, beside the floored currents that are placed (a second set of currents
through the check's measuring and the poly checks', where one sum per region
bounds what they could change).

**A diode's current enters its own diffusion, as its drawing says whose it is,
and its other terminal's the tap that ties the substrate or the well under it.**
The cathode of an N+ diode in the substrate, the anode of a P+ diode in an
n-well, enters at a diffusion that its cell draws, of its size and on its net,
under its class's marker and in its class's implant, outside every n-well or in
one as its junction is; the substrate's or the well's terminal at the tap
nearest it of that substrate, outside every n-well, or of that well, whose net
must be the diode's other terminal's: by local net when drawn in the same cell,
and across hierarchy by a labeled child n-well or a unique child-local well or
substrate binding on that tap's net in their nearest shared cell, falling back
to the top-level net (refusing ambiguity across distinct child wells). Diodes of
one class, size and pair of local nets in one cell share their diffusions by
area, as they are in parallel there, and no others: complementary protection
diodes on one signal, an N+ and a P+ diode of one size, which share GF180MCU's
DIODE_MK, are told apart by their implants, and two P+ diodes to two wells by
their wells' taps (signoff/electromigration/entering_cases_tests.rs). One that
draws current where the cell has none of its diffusions fails, as a capacitor
without plates does. *Rejected:* matching by net, size and marker alone (it gave
one diode's current to another's diffusion, so that the contacts and wiring of
the one that carries the most saw too little); refusing a diode that draws
current (its junction's displacement current in an activity is real, and every
activity of a block with one would fail); a diode's whole current at its tap
alone (the diffusion's contacts and metal carry it).

**A block of blocks is measured flat, its children's wires carrying its
currents, and a shortfall in a child's cell is its own unless it inherits it.**
The check takes the cell with the cells placed in it, at every level, as one
(`Flat`): every shape where it is in the cell (`Cell.flat`), on its net as the
cell names it, a child's port by the net that its instance joins it to and its
other nets by their path, "X1/mid", as the matching test names them
(`cell.Nets`); the cell's own pins, where a parent joins it, not its children's;
and each device of the circuit at every level, named as its flat netlist names
it, "XX1.M1", where the activity's and the DC states' currents come from
(ledare/signoff/measure/transform.rs meters every level). So the parent's states
and activities drive the whole, and its children's wires carry the currents that
it puts through them, which their own tests, at their own uses, don't: the
buffer's first stage drives the second's input rather than the inverter's 10 fF.
A cell drawn elsewhere, whose shapes the check doesn't know, fails it. A wire or
cut over its limit counts against the parent, which lists it in its exceptions
file, wherever it lies, as decision 6 holds a listed shortfall to a bound that
the block states (proposals/done/electromigration.md), unless a directly placed
tested child's own report measures the same one carrying no less ("Pool checks
and electromigration inherit measured shortfalls of verified direct tested
children ...", below). Comparing with the child's measurement keeps a shortfall
from growing past what the child's own test finds, unseen. The report says whose
a wire is, for a reader: the instance one level down whose cell holds the judged
finding (every shape crossed by every cross-section of an over-limit straight
run, the judged cross-section of a non-over worst, or every cut of the judged
cut array — `WireCurrent.instance`, with its net as that cell names it,
`instance_net`), `judged_figure` when the judged figure name differs from the
named place's `figure`, and on `LayerCurrent.over` only: the rectangles of the
judged shapes or cuts (`local_shapes`) and the judged wire cross-section's exact
span (`local_span`) in the holder's top-cell frame, plus, where that instance is
a child placed at its parameters, the declared field's own target (`child`) and
field name (`field`). It doesn't check that the cell placed is the one that the
child's own test measures; inheritance does, by the sign-off report's
`tested_children`. *Rejected:* a block of blocks reported as unchecked, as steps
2 to 5 did (its wires, which carry its children's currents, would go unchecked,
and a block of blocks with a DC state could never pass: its opt-out is refused,
and an exceptions file can't list what isn't measured); a shortfall in a child's
cell the child's where its own target lists it within its `at_most` (a parent
could drive a child's listed wire past the child's own figure, up to its bound,
unseen, the growth that decision 6 rejects); each child measured alone with the
currents that the parent puts through its ports (the parent's wires over and
between its children would go unchecked, and a child's cell isn't a cell with
pins where the parent joins it).

**Pool readings map each level-1 instance to its declared field's own target and
field name, and the participating pool reports record per-finding holders,
holder-frame atoms and comparison components.** `children_of`
(toolbox/signoff/pools/pool_readings.rs and signoff/pool_readings.py) maps each
direct level-1 instance strictly by its declared child field at that field's
parameters to that field's exact target (`PoolReadings.children`) and declared
field name (`PoolReadings.child_fields`), leaving undeclared placements unmapped
and never falling back to the first child that shares `(generator, parameters)`.
Readings populate both maps for all eight pool checks that participate in
inherited shortfalls (`electromigration`, `voltages`, `hot_carriers`,
`resistor_currents`, `preferred_resistor_currents`, `poly_currents`,
`narrow_poly`, `high_voltage_wells`), and leave `children` off for `diode_bias`
because no listing accepts a diode over its figure so every level judges every
diode. Circuit-reading pool checks resolve level-1 holders structurally from
`Placed.instances`; cell-reading pool checks (`electromigration`,
`high_voltage_wells`) use the existing `Flat.path` / `Nets::at` path
representation and conservatively clear child attribution if any placement name
in the cell tree is empty or contains `'/'`. Cell-reading pool checks convert
holder-owned top-frame atoms into the direct level-1 instance's top-cell frame
via `Transform::checked_inverse()`, canonically sorted by `(x0, y0, x1, y1)` and
deduplicated, and clear the child holder (`instance`,
`instance_net`/`local_net`, `field`, `child`) while keeping top-frame atoms if
the placement transform is missing or cannot be inverted (or if exact rational
coordinate conversion overflows): `electromigration` records `child`, `field`,
`local_shapes`, and `local_span` (for wire cross-sections, preserving
`Section::exact_at` in exact integer inverse arithmetic as
`at_floor_nm + at_rem / at_den` alongside `at_nm`) on `LayerCurrent.over` only
(keeping `LayerCurrent.worst` compact; when a tighter estimate override promotes
a previously passing `LayerCurrent.worst` into `over` in
`electromigration_reading.rs`, it carries no provenance atoms and therefore
stays parent-owned conservatively), records `judged_figure` when the judged
figure name differs from the named place's `figure`, uses the judged section/cut
(and whole over-limit straight run) for provenance while keeping display fields
on the named place, and records `shapes` on cut arrays too; `poly_currents` and
`narrow_poly` record `field`, `child`, and `local_shapes` on `PolyRun` and
require every cross-section of the entire straight run to share that single
holder; `high_voltage_wells` records `beyond_v` and per-connected-well
`WellPart`s (`instance`, `field`, `child`, `local_net` in the child's own
`Nets`, `marked`, and holder-frame `rects`) on `WellFinding`, attributing a well
to a level-1 instance only when every n-well polygon in the connected region and
every overlapping HV marker shape belongs to that single instance.
Circuit-reading pool checks record `instance`, `field`, `child`, and
holder-frame names alongside exact comparison components: `voltages` records
them on `terminals` and `transients` (never on class-level `supplies`, which
belong to the parent's use), preserves `beyond_v` on every over-limit, estimate,
or `past` finding (where `past` is only held when no `estimate_override`
applies, per `voltages_reading.rs`'s `own_figures`), and records `local_causes`
(`node`, `on_port`, `beyond_v`, `volts`, preserving all child-local net
identities when the parent shorts multiple child ports onto one parent net) on
`VoltageCause`; `hot_carriers` records `local_device` and
`aging_critical_from_child` on `HotCarrierDevice`; `resistor_currents` and
`preferred_resistor_currents` record `local_item` and `beyond_ma_per_um` on
`ResistorCurrentFinding`. *Why:* step 4's inheritance judge matches a parent's
part against the exact child field's report in the child's frame with zero
tolerance from the reports alone, without re-reading layouts or circuits.
*Rejected:* collapsing or falling back `children_of` by
`(generator, parameters)` (a block and its variant of other requirements can be
driven differently); recording `child`, `field`, `local_shapes`, and
`local_span` on `LayerCurrent.worst` as well as `over` (bloats passing reports
and golden diffs when only over-limit findings are judged for inheritance);
duplicating a scalar `local_node` / `on_port` beside `VoltageCause.local_causes`
(redundant once `local_causes` carries every contributing child-local net);
adding slash-segment collision machinery to `cell_tree` for synthetic placement
names containing `'/'` or `""` instead of conservatively clearing child
attribution when such a name appears; attributing an over-limit wire or
`PolyRun` by its named or worst cross-section alone (misattributes tied places
or straight runs crossing a child boundary); leaving a child holder with
top-frame coordinates when an inverse transform fails; populating `children` for
`diode_bias` or holders on voltage `supplies` (neither is inheritable).

**Pool checks and electromigration inherit measured shortfalls of verified
direct tested children through one shared comparison crate (`pool_inheritance`),
never reading a child's listing in sign-off tests.** Step 4 of
`docs/proposals/done/inherited_shortfalls.md` applies Rules 1–6 identically
across `signoff_judge` (`ledare/signoff/reading_tests/checks.rs`),
`signoff_table`, and `signoff_view` for the eight participating pool checks
(`electromigration`, `voltages`, `hot_carriers`, `resistor_currents`,
`preferred_resistor_currents`, `poly_currents`, `narrow_poly`, and
`high_voltage_wells`), retiring legacy `--listed-child` exception-file reading
from `signoff_test.bzl`, `judge/pool.rs`, and `reading_tests/checks.rs` (while
keeping `--listed-child` on `ledare/ledare.bzl`'s `_children_arguments_impl` and
`ledare/children.py`, which read reason-free `electromigration_opt_out.binpb`
solely for the cooler lifetime check):

- **Shared crate boundary:** `//ledare/signoff:pool_inheritance_rust`
  (`ledare/signoff/pool_inheritance.rs`, tagged `judges` and registered in
  `//ledare:judges`) depends only on pool report protos,
  `exceptions_rust_proto`, `report_rust_proto`, and the pool `*_reading`
  crates—never on `:configs_rust` or measuring crates—preserving
  `reading_signoff_crates_test`'s isolation of `reading_program_rust`. Every
  `pool_check` entry in `signoff_test.bzl` passes `--signoff-report` (when not
  `circuit_only`) so pool checks verify level-1 holders against
  `SignoffReport.tested_children` (Rule 2) and enforce PDK agreement on both
  `signoff_report` and every child pool report. Pool checks read no fill, so
  `SignoffReport.removed_fill` retains the baseline.
- **Per-family atoms and zero-tolerance rules:**
  - `electromigration`: splits per over-limit `WireCurrent`, matching
    `(local_net, layer, estimate, judged_figure, cuts, width/limit, local_shapes, local_span)`
    with exact `<=` on value and ratio; parent-owned residual wires on a mixed
    layer keep their own worst and pin, while inherited wires carry
    `Item.accepted_by = "inherited"` and emit `Says::Inherited` (including on
    mixed failing lines).
  - `voltages`: matches per failing `VoltageFinding` in `terminals` and
    `transients` (never class-level `supplies`, never unstated forward-biased
    junctions where `needs_statement` holds under `latchup_marked`, and never
    `stale_forward_bias`), requiring exact `EffectiveInputs` agreement on both
    the finding's `estimate` and `transient_figure` (for overshoot transients),
    confirming the child's raw finding still fails under the child's own
    `EffectiveInputs`, and requiring zero-tolerance `<=` on peak voltage, ratio,
    `beyond_v`, and `past.fraction` simultaneously. Both `past` fields must be
    finite. The check maximizes duty across activities and conditions. The
    seconds it reports sum excursions in that selected period. They measure
    neither the longest pulse nor an independent maximum, and repeating a
    waveform in a longer period increases the sum at unchanged duty. Only the
    fraction enters the comparison, as it does for the transient figure.
    Transient findings judged against an overridden `own_figure` fail closed
    (never inherit) because `past` duration is measured against the raw limit
    rather than the overridden figure, and
    `(parent.past == None, child.past == Some)` likewise fails closed.
  - `hot_carriers`: matches per failing `HotCarrierFinding` (`V_DS`,
    `bidirectional`, `aging_critical`), requiring `aging_critical_from_child`
    for `aging_critical`, matching `EffectiveInputs` on all `report.estimated`
    figures, and exact `<=` on value, ratio, and `beyond_v`.
  - `resistor_currents` and `preferred_resistor_currents`: matches per failing
    DC `ResistorCurrentFinding` by `(local_item, device_class, limit, width)`
    with exact `<=` on current, ratio, and `beyond_ma_per_um`.
  - `poly_currents` and `narrow_poly`: splits per failing `PolyRun` by
    `(instance_net, limit, local_shapes)`, matching `EffectiveInputs` on all
    `report.estimated` figures, with exact `<=` on current/ratio (or `>=` on
    `narrowest_um` and `<=` on `ratio` for `narrow_poly`, requiring child
    `critical`).
  - `high_voltage_wells`: splits per unmarked `WellPart` on a failing
    `WellFinding` by `(local_net, above_v, rects)` under matching rule well and
    marker, with exact `<=` on `volts` and `beyond_v`. Both inherited items and
    mixed-residual origins lift child-frame `WellPart.rects` back through
    `WellPart.transform` into parent top-cell coordinates.
  - `diode_bias`: excluded from inheritance; no listing accepts a forward-biased
    diode over its figure, so every level judges every diode.
- **3-level geometric chaining via `PlacementTransform`:** Geometric pool report
  protos (`WireCurrent`, `PolyRun`, and `WellPart`) carry an optional
  `PlacementTransform` (`ledare/signoff/placement_transform.proto`, same fields
  and rigid transform convention as `CellTransform` in `report.proto`, avoiding
  changes to `cell.proto` or `report.proto`) whenever `instance` is non-empty
  (unset on `LayerCurrent.worst` and when `instance` is empty). When indexing a
  direct child baseline, `pool_inheritance` lifts child-held atoms
  (`!instance.is_empty()`) through their recorded `PlacementTransform`—including
  exact rational/float/diagonal `CrossSectionSpan` lifting—into the direct
  child's top-cell frame, enabling 3-level (`Top -> Mid -> Leaf`) chaining for
  all eight participating pool checks while failing closed whenever `transform`
  is unset, invalid, or overflows.
- **Symmetric `PdkList.item_basis` on pool lines:** `table/lines.rs` applies
  per-item `PdkList.item_basis` overrides symmetrically across `Family::SIGNOFF`
  and all pool-check families (including `voltages` rows and `accepted_as`
  aliases): rule-basis over items on a guideline check keep `Rating::NOT_OK`,
  while a rule check whose over items are all guideline-basis (with no `Failure`
  or `STALE_FORWARD_BIAS` sentence) rates `Rating::NOT_FOLLOWED`.
- **Measured `blocks/buffer` outcome:** Comparing `blocks/buffer` against
  `blocks/inverter` (`X1`) and `blocks/buffer:inverter_x3` (`X2`) on both PDKs:
  on `gf180mcuD` all four `hot_carriers` items (`X1/MN`, `X1/MP`, `X2/MN`,
  `X2/MP`) stay below the inverters' own figures and inherit (removing the
  entire `gf180mcuD` `hot_carriers` entry from `buffer_exceptions.txtpb`); on
  `sky130A` `X2/MP` inherits, while the other three conduct at slightly more
  than alone, `X1/MN: V_DS` at 2.032 V versus `inverter`'s 2.030 V, and so stay
  parent-owned in `buffer_exceptions.txtpb`, as does `voltages`'s `V_GB` of
  `X1/MP`, past its figure for longer than alone. *Rejected:* putting pool
  inheritance inside `answers_reading::inheritance` (would pull `:configs_rust`
  into `reading_program_rust`, breaking `reading_signoff_crates_test`); matching
  `voltages` transients on peak alone (misses a larger fraction of a period past
  the DC figure); inheriting unstated forward-biased junctions or `diode_bias`
  shortfalls (neither can be accepted by a listing); removing `--listed-child`
  from `children.py` (still needed for the cooler lifetime exemption on
  `electromigration_opt_out.binpb`).

**Pool checks show the difference that prevented inheritance or exceeded an
exception's bound.** The failure names the component and compares parent and
child at the same precision, increasing it until the values differ. An `at_most`
refusal preserves the bound the author gave. Fixed summary precision could put
equal numbers on either side of a strict comparison. The extra digits explain
the decision without adding a tolerance that could accumulate through the
hierarchy or changing suggested bounds.

**Shortfalls are listed by PDK, net and layer, `vdd: m3`, with the worst ratio
accepted; a target whose block has nothing to read names the check in
`unchecked`.** In the form of every check's listing ("A check's accepted
shortfalls and opt-outs live in the target's exceptions file; ..."), a target's
exceptions file lists `electromigration` items (`<net>: <layer>` with `at_most`
above 1 and `why`), which reach the test, never the check's action, as its
extracted binary (`--listed=electromigration|<file>`): the test fails on a wire
over its limit on a net and layer that no entry lists, on a listed one whose
worst exceeds `at_most`, on one that no longer falls short, and on one that
names no net that carries current or no layer of it, or a layer without a limit;
it isn't tagged manual, so a block's other nets stay checked, and a second wire
of a listed layer passes within the bound, named in the report. An item is
`<net>: <layer>`, `at_most` a number above 1 and `why` isn't blank, or
`name_exceptions_extract` fails. An `unchecked` entry for `electromigration`
says that the check has nothing to read: the test requires it where nothing
declares a DC state or an activity, a spec that refuses both or a block without
a spec (as the symmetry test requires `drops` there where a group asks for
them), and refuses it where the spec declares either, so that it can't go stale;
with it the test reports "unchecked: <why>". A block without a spec lists it
too, as the rule is that an opt-out names the check, with a reason, wherever the
check has nothing to read. It is the opt-out of every check that reads the
check's pool too, which each follows ("The checks that read the electromigration
check's pool, ..."). It is the target's, the same on every PDK, and a variant's
own, as each is a use; a check both listed and unchecked fails
`name_exceptions_extract`. Where the target doesn't opt out, the test checks
too, before what the action measured, that a spec whose block has a differential
pair at its inputs marks the hooks that hold each input above the other, or says
why its use holds neither (`steering_problem`, which the action runs and records
as the report's `steering`; specs.md, "A block with a differential pair at its
inputs declares its steered states, ..."), and fails, saying what to add,
otherwise. The test holds the opt-out to what the report records of the spec
(`declared`, `no_operating_point`, `no_activity`), and needs none of the block's
code. The targets that opt out today and the blocks that list shortfalls are in
the proposal's steps 2 to 4 and 8 and the blocks' READMEs. *Rejected:* a report
that fails nothing (a wire that wears out is a design error, and a report alone
rewards no width); entries without a bound (a listed shortfall could grow
unseen); the spec's refusals alone as the opt-out (nothing there says that the
check is off); an opt-out keyed by PDK (one string repeated, or inconsistent);
the opt-out in the spec (it can't tell one use from another); no test for a
block without a spec (its BUILD file would say nothing of the check that it
misses); attributes of the check's own, `known_overcurrents` by net, then layer,
and `no_electromigration_check`, as they were (a form per check; above).

**The check is a package of modules, each one part of it, each importing only
modules before it in the order that its `signoff/electromigration/__init__.py`
lists.** A part goes in the module whose idea it is, and no module imports one
that comes after it, so that each is tested on its own, in `<module>_test.py`,
on fixtures of Ledare's own (signoff/electromigration/testing.py). A name that
another module uses is public, and one that only its own uses is private. The
report action's program,
toolbox/signoff/electromigration/electromigration_report.rs, a Rust program
(proposals/done/layout_in_rust.md, step 16g), and the pool's planner,
toolbox/signoff/pools/em_plan.rs, a Rust program too (step 16b;
proposals/done/measurement_api.md, step 7), are apart, so that no action runs a
module that `signoff/electromigration/__init__.py` imports; so is the test's
verdict, the crate `electromigration_reading`
(signoff/electromigration/electromigration_reading.rs), which the tests' program
(signoff/reading_tests) links and no action's does ("No action's program
contains a test's judging code"). `signoff/electromigration/__init__.py`
re-exports nothing: code outside the package, the package's own modules and its
tests import each name from its module. *Rejected:* one module (3236 lines, its
tests 2120, the end-to-end tests the only tests of most parts); a library per
module (Ledare's packages, as rows' and pictures', are a library each, and no
caller takes one module without the others); every public name re-exported, as
pictures' `__init__.py` does for blocks (a list to keep in step, for callers
that are Ledare's own).

## The voltage check

**A block's devices are held to the PDK's voltage figures at its use's supplies:
the highest supply that the use states against every class of its devices, and
each device's terminals at each DC state that its spec declares and at every
time of each of its activities' periods, at every condition of the
electromigration check's pool, a transient by the figures that hold DC unless
the block gives its own for the class ("A block may hold its devices' transients
to a figure of its own, ...").** Its action,
`<block>_<pdk>_voltages_report.binpb` of `:<block>_<pdk>_signoff_reports` (the
crate ledare/toolbox/signoff/voltages/voltages.rs; its program
toolbox/signoff/voltages/voltages_report.rs), which `_layout_checks` in
ledare.bzl makes for every block with a layout, with its test,
`:<block>_<pdk>_voltages`, reads the circuit that the layout action drew and the
PDK's answer to the hazard (pdks_and_tools.md, "A PDK's voltage figures are each
class's and polarity's, ..."), in three parts (proposals/done/signoff.md, "Safe
operating voltages", decisions 3, 7 and 11):

- the use's highest supply, which bounds every DC terminal voltage of a block
  that its bench drives from its supplies, as no DC node of a circuit of
  MOSFETs, resistors and capacitors leaves the span of its sources: held to the
  least of each class's figures that it bounds, all but the bodies' forward
  bias, of the classes that the circuit's devices name, an item a class,
  `core: supply`, with no simulation;
- every device of the circuit, at every level, a placed block's by the path of
  its instances (`X1/M3`, as every item names a device: "A check's accepted
  shortfalls and opt-outs live in the target's exceptions file; ..."), at each
  DC state and condition: its gate to its source, drain and body, its drain to
  its source, each body junction's forward and reverse bias, and a resistor's or
  a capacitor's across it, and a diode's from its anode to its cathode, `V_AC`,
  by its class's figure (SKY130's 5.0 V where its models are valid; GF180MCU's
  manual gives a junction none), each a magnitude, each's worst, the earliest
  where several are as bad, an item a device and a quantity, `M3: V_GS`,
  `R1: V_AB`, `D1: V_AC`;
- every device alike at every time of the period that each activity's transient
  ends with, which the electromigration check holds its wires over, at each
  condition: each quantity's worst over every time, where and how far into the
  period, held to the figure that holds it at DC (decision 7: GF180MCU's manual
  allows an excursion beyond its DC maximum only at a duty cycle that it doesn't
  quantify, and outside SKY130's ranges a result means nothing at a time as at
  DC), and, of one over it, the longest time in a period that it stays past it,
  in the report's `transients`, an item named as at DC; a block may hold a
  class's transients to its own figure, a peak and a time past the DC figure,
  with why (below).

The parts read the use's supplies as it states them: the pool simulates them
uncapped (`use_supplies`), where a test's above a figure are capped (specs.md,
"A supply that a test states is capped at the highest that the PDK's voltage
figures allow, ..."), so that a use beyond a figure fails, or lists its
shortfall.

A value meets its figure within the tolerance of the analysis that gave it
(signoff/holding.rs's `tolerance`): the held devices' `Op` converges each node
to ngspice's reltol, 1e-6 for an `Op`, of its voltage, and its vntol, 1 µV, and
each quantity is the difference of two terminals' voltages, V1 and V2, each with
that error, so a value at most reltol × (|V1| + |V2|) + 2 vntol over the figure,
at each state, meets it: 5.6 µV for a gate at 3.63 V over a source at 0. reltol
is read strictly from the option that the `Op`'s command says (tolerances.py's
`STATIC_RELTOL`), so that a change of the `Op`'s tolerance moves it, and vntol
is ngspice's default (`VNTOL`), which decks_test.py checks that no deck without
a gradient and no PDK's `spiceinit` sets, as no check simulates under a
gradient, whose static analyses converge further; part 1's supply, which bounds
the states' differences, is held as a node at it against ground. A transient's
time points are held by the same rule within the transient's own reltol, 1e-3,
read strictly from the option that `Tran`'s command says (`TRANSIENT_RELTOL`),
each within its own: a quantity is over its figure where it is beyond it by more
than its tolerance at any time, which needn't be the time where it is worst, and
a DC state is a series of one time, so that one function holds both
(signoff/voltages/voltages.rs's findings): 3.6 mV for a gate at 3.63 V over a
source at 0. A node exactly at a supply that meets a figure, gf180mcuD's 3.63 V
across a gate, meets it. *Rejected:* a fixed tolerance chosen by hand (a
framework constant that no analysis gives, which a change of the analyses'
tolerance would leave behind); the tolerance at the worst time alone (a lower
value at a node nearer 0, whose tolerance is less, could exceed its figure
unseen). A figure of 0 V, sky130A's 5 V devices' forward bias, makes a value
over it infinitely over, which no `at_most` accepts. A figure that the
descriptor answers unchecked has its worst reported with the reason, and no item
that a block can list, unless Ledare estimates it, as sky130A's |V_GB|, by each
class's V_GS figure, and gf180mcuD's forward bias, 0.3 V from GF's own junction
model, and poly resistors' voltage, by res_high_po's range (pdks_and_tools.md,
"gf180mcuD's forward bias is 0.3 V for every class and polarity, ..."), which
then holds each device, named as Ledare's rough estimate; the use's highest
supply is held to the PDK's figures alone, as the cap of a test's supplies is
(pdks_and_tools.md, "A check's figure that the PDK leaves out is filled from
Ledare's estimate ..."). A shortfall fails the test unless the target's
exceptions file lists for `voltages` the node that puts it over its figure and
the cause, or, where no node does, its item, with the worst ratio that it
accepts ("A finding keeps every node that may put it where it is worst, ...";
`CHECKS` marks it a check of a layout, as only `_layout_checks` makes it; a
`schematic_only` sweep runs its check, its program's `measure`, without a
layout, and reads no listing: specs.md, "A sweep has two sign-off columns,
..."); a parent's devices are measured flat, a child's among them, and the
parent lists what falls short of them, as its states are its own, unless it
inherits it ("Pool checks and electromigration inherit measured shortfalls of
verified direct tested children ...", above). A target whose spec declares no DC
state and no activity, or that has no spec, states no lifetime, and its opt-out
is the electromigration check's, which the check follows and the test requires
there and refuses elsewhere, as the electromigration test does ("The checks that
read the electromigration check's pool, ..."). The test judges an activity's
items as it does a DC state's, an item held by its worst at either (`judged`),
and where it fails, prints what the target would list to accept every item as a
`known_violation` entry (and any existing items needing higher bounds
separately), ready to paste into its exceptions file (`to_list`; "A switching
block lists each node that its activities kick past a rail, ..."). The voltages
of a target with a layout are its extraction's, a device's the worst of its
units' ("Sign-off simulates the netlist that a target's spec check simulates
after layout ..."); they were the schematic's until 2026-12
(proposals/done/signoff.md, "The schematic's voltages, not the layout's").
*Rejected:* simulations of its own (each DC state simulated twice, its requests
the pool's but for what it saves); the check in the electromigration check's
action (one program for two checks, an edit of either rerunning both, and a
report with another check's items); the signed ranges that SKY130 states (a
switch whose gate is below its source, or a MOSFET whose drain and source swap,
is outside "0 to 1.95 V", where its models still hold:
proposals/done/signoff.md); part 1 alone (it can't bound the forward bias, nor a
bench that drives an input beyond the supplies); ngspice's own check and CVC
(proposals/done/signoff.md, "Safe operating voltages"); an activity's first
periods, from the initial operating point, held too (they start from a state
that the use never holds, which the electromigration check leaves out for the
same reason; "A switching block's wires are held over the period that each
activity's transient ends with, ...").

**A block's statements of its forward-biased junctions are held to the voltage
check's simulations, on a PDK that marks such a diffusion: a stated junction
past its forward-bias figure is the block's, a stated one that no condition puts
past it is a shortfall unless the exceptions file says what evidence the bench
lacks, and an unstated one past it fails, which no entry can accept, a listed
one refused (G7 of proposals/done/pdk_rules.md).** GF180MCU's 14.3 asks that a
diffusion that a circuit forward-biases "must be marked" and ringed, which a
block states (`ForwardBiased`; rows.md, "A stated forward-biased junction's
diffusion is marked ..."). The measurement
(ledare/toolbox/signoff/voltages/voltages.rs) records the statements of the
block's modules, a placed block's by its instance's path, where the descriptor
names the marker (`VoltagesReport.forward_biased`, `latchup_marked`). The reader
holds them after the target's own figures and its overrides of estimates
(signoff/voltages/voltages_reading.rs, `held_statements`, the last step of
`hold`), so that one figure decides both whether a junction needs its statement
and whether a statement is stale:

- a finding of a stated junction over its figure is the block's, `over` unset
  and its statement's reason on it (`stated`), as the layout marks and rings it,
  which is what the rule asks;
- a stated junction that no finding, at a DC state or over an activity, puts
  over its figure is stale (`stale_forward_bias`): the bench gives no evidence
  of the forward bias that the block states, so the test fails it unless the
  exceptions file lists its item with the evidence that the bench lacks (a pad's
  drive that no bench applies), and the sign-off table rates the line not OK,
  the summary lists it with what the entry says, and a sweep's entries() name
  it;
- a junction past its figure that the block doesn't state fails whatever the
  exceptions file lists: 14.3's "must" leaves the block nothing to accept, and
  the target can't decline the forward-bias estimate. Its message (in
  `known_issues`) says so as a rule of the PDK, that no `known_violations` entry
  can accept it, not as a fact of the file (a reader took "no entry of the
  exceptions file waives it" for "none does yet" and listed it), and names the
  ways out: the statement, and, where the figure is the PDK package's estimate
  (`finding.estimate`, whose firmness the message gives and whose name,
  `estimated_forward_bias`, it names, so that the reader sees that the figure is
  Ledare's and not the foundry's), the block's own figure in an
  `estimate_override` of it, with why; where the block's own figure holds it
  already (`own_figure`, which `hold` marks beside the figure it gives), the way
  out is a different figure of its own, and where the PDK's figure holds it, the
  statement alone. Where a node's entry covers junctions of both kinds (a core
  and a thick-oxide device of one polarity, with one class overridden), the
  refusal gives the override steps as one way out, joined with "and", grouped by
  estimate and each with the class and polarity it is for (`core: pmos`): the
  override way needs them all, and given as alternatives the block's author
  would take one and fail again. A block has one `estimate_override` entry for
  an estimate, with one reason, so two steps of one estimate are told as a
  figure to give and a figure to change in that entry, rather than as two
  entries, the second of which the exceptions file's validation would refuse.
  For the same reason, where the report shows the block's own figure already
  holding a junction of that estimate, the step names the class and asks for the
  figure in "its" `estimate_override`, not in "an" `estimate_override`: the
  entry is there, and the figure goes in it, whether the entry has none for the
  class yet or one that the reader refused as the estimate's own, so the words
  tell neither a second entry nor a second figure of one class. Only an applied
  figure marks a finding, so an entry all of whose figures the reader refused,
  or that holds only junction diodes, still gets the plain wording. A step that
  names several classes asks for the block's own "figures", one for each; a lone
  estimate whose junctions are all on the block's own figures, or all on the
  estimate's with no entry shown, names no class, whatever their number, as
  before. Junctions on several estimates get a step for each estimate, of one
  kind or of both, since every estimate needs its override. A junction on the
  PDK's own figure that a node's entry covers beside others is told apart: no
  override changes its figure, so only its statement accepts it, and the others
  have the choice of statement or override. The estimates that the block
  overrides are found once for a report's words, not for each junction's. A
  listed entry that would accept such a junction is refused in words of its own,
  in addition to the junction's failure, and accepts and marks nothing: a node's
  (`fn: PMOS forward bias`) that covers one, where it covers no item that needs
  no statement (a node that also puts an item that needs none there still
  accepts that one), naming the items that it would have covered, and an item's
  whatever its `at_most`, which no larger number would help. Each says to remove
  the entry as well as to take a way out, as the entry is stale once the
  junction is stated or within the block's own figure, and would fail the next
  run; an item's entry that stays beside its junction's statement is refused so
  too, unmarked, by any of the item's findings that carries the statement, a DC
  state's or a period's (the item's worst may be another's within its tolerance,
  which the statement doesn't mark), as the statement makes the forward bias the
  block's and leaves an entry nothing to accept (the entry of a stale
  statement's item, the evidence that the bench lacks, is read before it and
  stays accepted). A node that covers nothing keeps "puts no item over its
  figure". An override that gives the estimate's own figure is refused and holds
  nothing, so that the finding stays the estimate's for every reader of the held
  report (`applied_figure`, the figure that `taken` gives where `own_figure`
  marks it applied, which a decline clears): its failure names the estimate, not
  "the block's own figure", the sign-off table's row is checked by the estimate,
  and the class's figure for its transients still holds it and is suggested for
  it, where each read the override as given and so disagreed with the failure.
  What the failure suggests to list (`to_list`) is its statement as the
  schematic's sources write it,
  `forward_biased(device, terminal, why = "<why>")` (schematics.md, "A block
  states the junctions that its circuit may forward-bias as intents, ..."),
  under a header of its own, a placed block's device in its own module, never a
  node's entry or an item's, which the test would refuse (`needs_statement`),
  and, where a figure is an estimate, a line pointing at the
  `estimate_override`. The figure is Ledare's estimate on gf180mcuD
  (estimates.md, step 4), or the block's own in its place (an
  `estimate_override` of its exceptions file), with why: the figure says where a
  junction conducts, so the block's own figure, from its own evidence of where
  its junctions conduct, sets which are forward-biased, past which the statement
  is needed and short of which it is stale; it waives nothing. On sky130A, which
  has no such marker, the figure is the models' valid range, which a statement
  doesn't lift, and the check holds no statement. The buck stage states MN's
  drain, which its activity forward-biases at 2.28 of its figure on gf180mcuD,
  and lists the forward bias on sky130A; no other block's simulations
  forward-bias a junction past the figure on gf180mcuD, where the inverter's and
  inverter_x3's PMOS overshoots on sky130A stay its known violations.
  `buck_stage_forward_bias_test` (framework_tests) holds the buck stage's report
  with its statement, without it and with a stale one added. voltages_test reads
  a placed block's statements; voltages_reading_rust_test holds them through an
  override, fails a stale one unless listed, and an unstated one whatever is
  listed, refuses a node's entry and an item's for it, by what its figure is,
  and refuses the estimate's decline. *Rejected:* a hazard of its own in the
  sign-off action (it reads no simulation, and the voltage check already finds
  each junction past its figure); holding the statements in the measurement (an
  override of the estimate, which the reader applies, would move the figure
  after the statement was judged); a `known_violation` entry that accepts an
  unstated junction past its figure (the rule asks for the marker and the ring,
  which only the statement draws); marking an item's entry for it known and
  leaving it unrefused where its `at_most` covers the ratio (the entry would
  read as accepted in the summary and the sign-off table, which it is not), or
  refusing it as "more than the X that known_violations accepts" (which implies
  a larger number would work); "puts no item over its figure" for a node that
  covers such a junction (false as written); an `estimate_override` offered
  where the block's own figure already holds the junction; a stale statement as
  a guideline (a statement that the bench doesn't bear out draws a marker and a
  ring that the circuit may not need, which its author resolves, removing it or
  saying what the bench lacks).

**A block may hold its devices' transients to a figure of its own, a peak and a
duty cycle by device class, with why, in place of the figures that hold them at
DC, which the check measures and the test holds them to, and whose default stays
the DC figure (decided by the user, amending proposals/done/signoff.md's
decision 7).**
`transient_figure { pdk: "<pdk>" device_class: "<class>" peak: 1.05 duty: 0.05 why: "..." }`,
an entry of the target's exceptions file (`ledare/exceptions.proto`), scoped by
`target` (when shared through `ledare_exceptions`) and `pdk` as the file's other
entries are (moved from a `transient_figures` attribute of `ledare_block` and
`ledare_variant` in step 6 of `proposals/done/symbolic_block_macros.md`), each
the target's own, a parent's holding its children's devices flat, as their
checks do: `peak`, above 1, the most that a value may be as a ratio to the
figure that holds it at DC, and `duty`, above 0 and below 1, the most of a
period that it may stay past that figure, by PDK, as a figure is one PDK's. The
user agreed that a block may give its own figure, with why; that the default
stays the DC figure, as no published number gives a framework-wide one; that it
holds on both PDKs, a sky130A block's reason saying what it rests on, the models
used a little past their validated range, briefly; that it is a peak and a duty
cycle, each measured, so that the check verifies the block's claim rather than
taking it, as TDDB depends on the time at the voltage; and that a junction's
forward bias, another hazard with its own figure, stays held as before. So a
figure holds every quantity whose figure is a most, a gate's to each other
terminal, the drain to the source, a junction's reverse bias and a resistor's or
a capacitor's across it, those that Ledare's estimates hold too, as sky130A's
|V_GB|, and never the forward bias, by its class, a ratio covering each
quantity's figure, so that the reason is one per class and PDK. The action
measures what the test holds a figure to, from the waveforms that it reads
already, every time of the period that each activity's transient ends with
(`entering.period`, ngspice's own times, as `Tran` asks for no interpolation):
of each finding over its figure over a period, its value beyond its tolerance
(`beyond_v`) and the longest time in a period, over the activities and
conditions, at which its value is beyond its figure by more than its tolerance,
linear between the times, its excursions summed (signoff/voltages/voltages.rs's
`time_past`; the report's `past`), which is the time when the exact value is
past the figure, by the rule that makes a time over it, so that a rail that is
the figure, as gf180mcuD's 3.63 V at 1.1 of the supply, counts none (commit
ca077a802 measured what the opposite bound would count); a finding within its
figure keeps neither, so that a block without one writes the report that it
wrote, and no request of the pool changes. Extraction
(`name_exceptions_extract`) writes one binary `TransientFigures` file per
process (`<name>_exceptions_extract/<pdk>/transient_figures.binpb`), which
reaches the voltage test (`--transient-figures=<rlocation>`), the sign-off table
and the sign-off view's manual data action (`name_<pdk>_signoff_data`,
`--transient-figures=<path>` per `--process`) and the block's sweep
(`--transient-figures=<pdk>|<rlocation>`), never the voltage check's action or
any simulation, so that an edit of a figure or its reason reruns only that
target's extraction and those readers on that process. The test holds each
finding of the class over its figure over a period to it
(signoff/voltages/voltages_reading.rs's `hold`): it meets it where its value
beyond its tolerance is at most `peak` times its DC figure and its time past
that figure at most `duty` of a period, and then needs no `known_violation`
entry, so that a node's entry that covered it alone is stale; one that doesn't
meet it stays over, and is listed as one at DC is ("A switching block lists each
node that its activities kick past a rail, ..."). The figure doesn't hold an
item whose figure the block gives its own in place of Ledare's estimate of
(`estimate_override`), which is held to that, as the action measured its time
past the estimate's figure; the class's other items it holds. A figure is
refused by the voltage test where no item of its class is over its DC figure
over the periods, or where none that it holds meets it, as nothing in the block
rests on it; `name_exceptions_extract` fails to build on a figure in a target
without a layout on whose processes the voltage check runs of a layout alone (a
target without a layout's circuit-only sign-off runs it where it has a circuit's
mode), on a process that the target lacks, beside an `unchecked` entry for
`electromigration` (whose opt-out `voltages` follows), on an invalid device
class name, on a peak not above 1 or a duty not strictly between 0 and 1, on a
blank or multi-line `why`, or on a duplicate `(target, pdk, device_class)`.
Because `exceptions_extract` reads no PDK descriptors, an unknown device class
name continues to be refused by the voltage test against the report. Where the
test fails, it suggests listings from the parent's remaining findings alone. For
a class with remaining overshoots it also reports a figure covering all eligible
items over DC, including inherited findings and those the stated figure meets.
An override of an estimate still excludes the items it holds. Changing the
figure breaks agreement with children using the original one, so a figure
calculated from the remaining findings alone can leave a newly parent-owned peak
or duty uncovered. The message separates the count over DC from those beyond the
stated figure and identifies the inherited share. The peak stands two tolerances
above the worst ratio as an `at_most` does and the duty a point of a period
above the longest time past, rounded up to a whole percent, a point above how
far holding the logic blocks' items to three tolerances in place of one moved
their times past (commit ca077a802), or, where that duty reaches a whole period,
that no figure holds them. *Rejected:*

- a figure in `known_violation` for `voltages`, "core: transients" (an entry is
  an accepted shortfall, which rates the line Not OK);
- the default presented as Ledare's estimate of a transient's figure (every line
  of a block with an activity would read "against Ledare's rough estimate", the
  heading counting each, for figures that are the PDK's own);
- `estimate_override` reused (an estimate in a file of Ledare's of what the PDK
  does publish, its DC figure, and "an estimate loosens no figure that Ledare
  holds");
- the figure in the use's requirements (it is the author's call on the devices'
  life, not the use's, and an edit of a requirement reruns the pool's planning);
- volts by class (gf180mcuD's thick oxide has a 6 V gate and a 6.6 V V_DS, so
  that one figure would be below one of its DC figures) or by class and quantity
  (up to six numbers a class for one reason);
- a time past the figure within the tolerance, the opposite bound (it measures
  the rail, above), or the duty held within a tolerance of its own (the time
  already counts only what is certainly past);
- an item past the block's figure refused, rather than listed (a class's one
  figure would then rise to its worst item, where a comparator may hold most of
  its nodes to a figure and list one that stays past its rail);
- a figure refused when the BUILD file loads for a class whose voltage figures
  the block also overrides an estimate of (it refused the whole class for one
  estimate's items, even an estimate that the figure never holds, as the forward
  bias's, commit ca077a802);
- the forward bias by the same figure (the user's: it is another hazard).

**The voltage check reads the electromigration check's simulations, whose
benches keep the terminals' voltages, with no request changed by what they
keep.** The pool's last stage at a DC state holds each device at its terminals'
voltages, by a source on a net of its own, `n<k>_<terminal>` (`held_devices`,
signoff/measure/transform.rs), which its operating point saves, so the DC
state's measurement (`Electromigration` in toolbox/signoff/pools/em_plan.rs, the
Python's `_DcTerminals` until the planner was Rust's) keeps each terminal's
voltage beside its current (`DcTerminalsState.voltages`, `read_voltages` in
signoff/measure/extract.rs), and the voltage check reads them from the pool's
results through its readings (`voltages`), planning nothing. Its requests are
what they were, so the pool's solver actions stay cached: on gf180mcuD, whose
uses' supplies are unchanged, every one was a cache hit when the bench began to
keep the voltages (commit 62b8bf346). An activity's measurement keeps each
terminal's voltage over the period beside its current (`ActivityTerminals`,
`VoltageWaveforms`), read from the circuit net that the terminal connects to
(`flat_net`, or `0.0 V` for a testbench ground port, `metered_voltages` and
`metered_voltage_columns`, while omitting the 0 V sources' duplicate device-side
nets `metered<k>_<terminal>` from `.save` via `Simulation.unsaved_nets`), at the
times of its currents (`period`, extract.rs). The readings' action holds the
pool's measuring alone (signoff/measure), none of that check's network or report
(the electromigration package's `pool_programs_crates_test`; "A report is in a
file that only its readers load"). *Rejected:* the voltages read from the
stage's results by the voltage check's code, by the nets that the bench names
(two readers of one bench's simulations, which the pool's own code would no
longer describe); a pool of the voltage check's own (each DC state simulated
twice); the whole electromigration package in the voltage check's program (an
edit of its networks would rerun every voltage report, and the action would load
ElectromigrationReport).

**A switching block lists each node that its activities kick past a rail, with
an `at_most` for each cause of its items, each the largest over them of its
ratio and two of its tolerances, in its exceptions file, with its cause's
reason.** The user decided that the comparators list their excursions on their
ideal clock edges (proposals/done/signoff.md, decision 7 and step 7b), and, on
2026-10-30, that the excursions are listed per node that puts items over their
figures, with a bound for each cause ("A finding keeps every node that may put
it where it is worst, ..."), rather than per item, a device and a quantity, as
7b listed them: 189 entries were too much data for saying that a block falls
short, where 17 nodes on each PDK put them there. The margin is a choice of
steps 7b and 7c; since exceptions moved out of `BUILD.bazel`
(proposals/done/exceptions_file.md), each switching block writes its own reasons
directly in its exceptions file, one `known_violation` entry per PDK and cause
covering all of that cause's nodes, rather than generating entries through a
shared `.bzl` helper (the former `blocks/voltages.bzl`, now deleted). An item
that the block's own figure for its class's transients holds and that meets it
is no longer over, and needs no entry; a node's entry that then covers nothing
is stale, as the test fails it ("A block may hold its devices' transients to a
figure of its own, ..."), and one past that figure is listed here. Each node and
cause — "PMOS forward bias" or "NMOS forward bias" (a junction's forward bias,
by its device's polarity: "A finding keeps every node that may put it where it
is worst, ...") or "overshoot" (any other quantity) — is an item `fn: overshoot`
with an `at_most`: the largest over those items of each one's ratio and two of
its tolerances as fractions of its figure, rounded up to a hundredth
(signoff/voltages/voltages_words.rs's `margin`, `at_most` and `entry_at_most`).
Two tolerances, as two solutions of the transient, the one that an entry lists
and a later one, may each sit a tolerance from the exact value, on either side,
so that convergence fails no test, and a change of the block or of its bench
that moves an item further fails it. Each item's own tolerance, as quantities
differ: a forward bias is the difference of two nodes near the supply, whose
tolerance is 0.04 of SKY130's 0.1 V figure, and 0.025 of Ledare's estimate on
gf180mcuD, 0.3 V, at its 3.63 V (0.074 of the 0.1 V that the estimate was until
2026-12-05), where a node kicked past a rail from one at the other is held
within about 0.001 of its figure. The tolerance is bounded from the value,
reltol × (value + 2 × supply) + 2 vntol at the use's highest supply: exact where
the node nearer ground stands at the supply, as a PMOS's well at vdd does under
its drain or source kicked above it, and above it where the nodes straddle
ground, or the one nearer ground is within a supply of it, which holds for every
item listed. An item measured at a DC state and over a period stands each one's
margin above its ratio there (`entry_at_most`), so that the transient's margin
holds where a DC state is the worst. The voltage test's failure prints what to
list in that form, a small cover of the items by their nodes for each cause
(`cover`). `voltages_words::entries` selects those entries and the individual
items that no node covers, including infinite ratios that no listing accepts,
for the sweep's shortfall count; the pasteable listing (`to_list`) applies the
same greedy cover (`cover_findings`) to unaccepted findings not already covered
by an existing entry so it neither duplicates nor re-covers accepted or
updatable items. Each cause's reason states the PDK and cause, each worst at the
use's highest supply (a PMOS's forward bias, the node a PMOS's drain or source
kicked above its well; an overshoot, the node kicked past a rail through the
overlap capacitance of the gates that switch it), and the stimulus that it
depends on: the logic blocks' inputs from gates (specs.md, "A logic block's
activity drives its input from gates, ..."), the comparators' ideal clock edges,
until a use states what drives their clocks, which add items when a gate drives
them, so that the comparators' entries are no bound. A stimulus whose nodes
something else puts past a rail has reasons of its own for its causes: the buck
stage's gates, driven apart with dead times, whose `lx` an NMOS's body diode
clamps below vss as an inductor's current commutates through it, which puts the
PMOS on it past its figures by the diode's drop. An item that no node puts over
its figure is listed by its item, a device and a quantity, with a why of the
author's, in the same exceptions file. *Rejected:* an entry per item, as 7b
listed them (189 entries for 17 nodes on each PDK, which the user found too much
data); an entry per event, a node at a time (a node's events at the mirror-image
activities' times would be entries apart); a shared Starlark helper generating
entries in `BUILD.bazel`, as `blocks/voltages.bzl`'s `excursions` was (removed
when exceptions moved to data files, where nothing is computed); `at_most` the
ratio rounded up alone (it left from 0 to 0.01 above a ratio, 33 of 7b's 189
entries less than 0.001, at least 47 less than their own tolerances and 93 less
than this bound, which solver noise would fail); one margin for every quantity,
0.005 (a forward bias's tolerance is eight times that); the tolerance from the
two terminals' voltages (only where the bound's assumption fails would the
margin change, which no listed item does); both PDKs' reasons for an NMOS's
forward bias written before a block lists one, mirroring the PMOS's (a reason
that no listed item measured: the first block that lists a cause on a PDK
measures what its reason says, where the node stands and against which figure);
listing the comparators' excursions only once their clocks are driven from a
gate (no use states that driver, and the check would stay unjudged for them
until one does).

**A finding keeps every node that may put it where it is worst, and the test
lets a listed node cover it within their tolerances, by a bound for the cause
that puts it there, so that what a block lists depends on nothing that the
solver's noise chooses.** Each device's finding, at a DC state and over a period
alike, keeps its causes (`causes`, `VoltageCause`;
signoff/voltages/voltages.rs's causes): at every time of every DC state or
activity and condition where the quantity is as bad as its worst, within both
values' tolerances at the analysis's reltol, the net of each of its two
terminals that stands beyond the supplies, above the condition's vdd or below 0
V, by more than its tolerance, as a node kicked past a rail does, and, where
both do, is as far beyond as the other within both's tolerances
(`causing_terminals`); each with the most that it stood beyond its rail at those
times and its voltage there, by name; none where neither terminal is beyond the
supplies, as they then span the quantity, nor for a class's supply. So at most
two causes a finding, its terminals' nets: the data is bounded. The node is
named in the block's terms, by the outermost module that has the net (`placed`),
in `items.device`'s form: a net of the block's own module, a port's among them,
by its name, `fn`, and one inside a placed block that no port carries out by the
path of its instances, `X1/mid`, so that a node has one name whichever devices
it joins, as a device has in every check's items. The test
(signoff/voltages/voltages_words.rs, "No action's program contains a test's
judging code") holds an item over its figure by its worst (`judged`): a node
covers it where the node is among the causes of the item's findings that are as
bad as its worst within both's tolerances, at a DC state or over a period, and
as far beyond its rail as the furthest of them, within both's tolerances
(`coverage`), so that a finding at a DC state that no node puts there and one
over a period nearly as bad that a node does don't trade the item between its
node and its own entry on the solver's noise. A node's entry bounds one cause
(decided by the user on 2026-10-30): `fn: PMOS forward bias`,
`fn: NMOS forward bias`, `fn: overshoot`, by the item's quantity and, of a
junction's forward bias, its device's polarity, which the report keeps (`cause`,
by the finding's `kind`), as a forward bias and an overshoot at one node are
different hazards with different margins, a junction forward-biased to 3.3 times
SKY130's 0.1 V where a node kicked past a rail puts a quantity at 1.15 of its
1.95 V, so that one bound would hide the smaller under the larger; and a PMOS's
forward bias and an NMOS's are held to different figures, 0.1 V and 0.3 V on
SKY130, as in Ledare's estimates of gf180mcuD's until 2026-12-05 (one figure,
0.3 V, since), so that one entry for both, at a node that is a PMOS's drain and
an NMOS's, as a logic gate's output is, accepted an NMOS's junction to three
times the voltage of a PMOS's, under a reason that names a PMOS's (commit
180a69aa2; the polarity named at the user's request, commit 9414319d5). The item
is accepted by the entry of a node that covers it for its cause, whose `at_most`
its ratio is within, or, where no node puts it there, by its item's entry; it
fails where no such entry is listed or it is beyond each that is, a node's entry
fails where its node puts no item over its figure by its cause, and an item's
entry fails where a node puts the item there. Mirror images are why a node
covers within the tolerances: the double tail's M7: V_GD, between its two
outputs, is as far, to a few picovolts, in the mirror-image activities that kick
`outp` and `outn`, so either node covers it, where the worst alone would name
whichever the solver puts the further. The test's summary groups the items over
their figures by the nodes that cover them, `outn or outp` where several do,
then by where and when each is worst, and the printer offers a deterministic
small cover for each cause: the node that covers the most of its items not yet
covered, the first by name of those that cover as many, until each is.
*Rejected:*

- one bound per node, the largest over its items whatever their causes (the
  user's rejection: it hid an overshoot at 1.15 under a forward bias at 3.28 at
  the double tail's `tail2`, which could grow to three times its figure unseen);
- one "forward bias" for both polarities, as commit 180a69aa2 left it (above);
- "a PMOS's forward bias", framework_feedback.md's proposal (it reads as prose
  in the test's failure, "by a PMOS's forward bias", but as a key,
  `mid: a PMOS's forward bias`, in a block's constant and the sign-off table, an
  article and a possessive beside `overshoot`, which has neither);
- "forward bias" kept, with the polarity in a field of the entry (a node has one
  key for a cause, so that it couldn't list both polarities, and
  `known_violations`' entries would hold a field of one check's beside `why` and
  `at_most`);
- the cause named by the device's class too, as Ledare's estimates name their
  figures, `core: pmos` (": " parts a node from its cause, and a class adds
  nothing that a block could list: a thick-oxide junction's 0 V figure on
  sky130A, and on gf180mcuD until 2026-12-05, makes any forward bias infinitely
  over, which no `at_most` accepts);
- "pmos forward bias", in lower case, as the report's `kind` and the estimates'
  figures spell a polarity (people read the key, in a block's constant, the
  test's failure and the sign-off table, beside its reason, and the docs, the
  reasons and the tables write "PMOS");
- breaking a tie between mirror images by an order, the earliest activity where
  values within the tolerance are as bad (the user rejected a tie-break: the
  report keeps the data, and the test applies the tolerance);
- the report choosing one node, the worst's (a node that the solver's noise
  chooses, which a change that moves no ratio past its entry would move);
- the item's worst finding alone covering it (a finding at a DC state and one
  over a period as bad would choose by the noise whether a node or the item is
  listed);
- every reading's node kept, near the worst or not (a node far from the worst
  covers nothing, and the data would grow with the readings);
- the node by the net's name in the device's own module (a node with a name in
  each module that it passes through, a port's in each);
- the causes found by the test (it would need the circuit and every terminal's
  voltage, which the action has);
- the terminal that swings most over the period (a node that switches from rail
  to rail swings the supply, and needn't be the one past it).

## The resistor current check

**A block's resistors are held to the PDK's current figure per µm of their width
at the DC states of the electromigration check's pool, at every condition of it;
their peaks over the activities are reported unchecked.** Its action,
`<block>_<pdk>_resistor_currents_report.binpb` of
`:<block>_<pdk>_signoff_reports`
(ledare/toolbox/signoff/resistor_currents/resistor_currents.rs; its program
toolbox/signoff/resistor_currents/resistor_currents_report.rs), which
`ledare/signoff_reports.bzl` makes for every block with a layout beside the
voltage check's, with its test, `:<block>_<pdk>_resistor_currents`, reads the
circuit that the layout action drew, the tool's `ledare.ResistorCurrents`
configuration via `--config` (pdks_and_tools.md, "A PDK's resistor current
figures are each resistor class's, ...") and the pool's results, simulating
nothing (proposals/done/signoff.md, "Resistor current density"):

- a resistor's current is the larger magnitude of its two ends' currents, which
  differ by what leaves through its body, as the pool's DC bench keeps the
  current into each terminal of each device, a placed block's among them, flat;
- its width is each strip's times their number (`multiplier`), as they carry its
  current side by side;
- each resistor's worst over the DC states and conditions, every MOSFET corner
  with every passive corner, which matters here, as a resistor at its low corner
  draws more, held to its class's figure within the operating point's reltol of
  itself (signoff/holding.rs's `tolerance`), an item a resistor, `R1`, `X1/R1`
  (signoff/items.py, as every check names a device), with `at_most`;
- over the activities, each resistor's peak, the highest of an average, an RMS
  and a peak, reported with why no figure holds it: neither PDK's source says
  which its figure is.

A block without a resistor reports none and passes, and needs no opt-out ("The
checks that read the electromigration check's pool, ..."); one with a resistor
follows the electromigration check's, where nothing declares a DC state or an
activity, and refuses it elsewhere. *Rejected:* the electromigration check's
network (a resistor's current is its own, which no network splits, and the
network's limits are metals' and cuts'); holding a transient to the DC figure,
as the voltages are (decision 7 holds a model's range at every time point, but a
current density's figure is an average, an RMS or a peak, and its source doesn't
say which); simulations of its own, or the check in the voltage check's action
(one program for two checks, an edit of either rerunning both, and a report with
another check's items: "A check that reads the electromigration check's
simulations writes a report of its own, ...").

**The current that a PDK prefers in a resistor is a hazard of its own,
`preferred_resistor_currents`, a guideline beside `resistor_currents`' figure,
which the resistor current check's code holds in an action and a test of their
own (proposed with commit fb4d76562, and the user approved it with commit
fb4d76562 on 2026-10-31; step 8b-3 of proposals/done/signoff.md, SKY130's
"preferred use ≤ 100 µA/µm" of res_high_po, which the proposal's catalogue held
in `resistor_currents`, marked a guideline; its decision 5).** The reasons: the
catalogue marks a guideline by its answer (`guideline`), so the preferred figure
as a second figure of `resistor_currents` would need a guideline mark of its own
beside each figure; the table's one line of the check would be rated on two
figures of two kinds, a resistor over the model's range reading as one over the
guideline; and the listing would need a second `at_most` in an entry, or a
second item form, `R1: preferred`, which `CHECKS` and the test would tell from
`R1`. As a hazard of its own, gf180mcuD's absent guideline is its unchecked
answer, which the sign-off table doesn't list, the table rates the guideline on
a line of its own on sky130A, and a resistor is listed as `R1`. Its answer is a
`ResistorCurrents` of its own, marked `guideline`, of a kind of its own
(pdks_and_tools.md, "A PDK's resistor current figures are each resistor class's,
..."). Its action, `<block>_<pdk>_preferred_resistor_currents_report.binpb` of
`:<block>_<pdk>_signoff_reports`, runs
toolbox/signoff/resistor_currents/resistor_currents_report.rs built of its
hazard (`preferred_resistor_currents_report`), reading its per-tool `--config`
file, so it measures as the figure's does, at the same DC states and conditions,
with the peaks over the activities unchecked, and writes a
`ResistorCurrentsReport` marked a guideline (`guideline`); its test,
`:<block>_<pdk>_preferred_resistor_currents`, judges it by
signoff/resistor_currents/resistor_currents_reading.rs's verdict under its own
key. A resistor over it fails as over a rule unless the block lists it, `R1`
with `at_most` of the guideline's figure, a trade-off, as no foundry rejects a
guideline; the sign-off table's line, "Preferred resistor currents", after the
figure's, says that it is one. Its opt-out is the electromigration check's, as
every check's of the pool is. gf180mcuD answers it unchecked. It costs each
layout an action and a test more, each reading the pool in seconds. *Rejected*
(with commit fb4d76562): a second figure of each class in
`ResistorCurrentFigure`, held by the same check (above); the guideline's
findings in the resistor current check's report and test, two keys of one
action, as the symmetry test's drops (that report would hold two answers'
sources, kinds and findings, where every other check of the pool reports one
hazard's, to save an action of seconds per layout); a message of its own (the
same quantity in the same form).

## The poly checks

**The current in a layout's poly is held to the PDK's figure per µm of a run's
width by a check of its own beside the resistor current check, with poly meshed
as metal is in each net's network of the electromigration check's code, at the
DC states of that check's pool, at every condition of it; the activities are
reported unchecked.** Its action, `<block>_<pdk>_poly_currents_report.binpb` of
`:<block>_<pdk>_signoff_reports`
(ledare/toolbox/signoff/poly_currents/poly_currents.rs; its program
toolbox/signoff/poly_currents/poly_currents_report.rs, reading its per-tool
`--config` file `PolyCurrentsConfig`, which a sweep and the tests run as a
process through toolbox/signoff/poly_currents/poly_currents_program.py), with
its test, `:<block>_<pdk>_poly_currents`, reads the cells and the circuit that
the layout action drew, the PDK's answer to the hazard and its poly's resistance
(pdks_and_tools.md, "A PDK's poly figures are a most current per µm of a run's
width and a least width of a run whose DC drop is critical, ...") and the pool's
results, simulating nothing (ledare/toolbox/signoff/poly_currents/poly.rs, a
crate apart from the electromigration package's, linking framework
`electromigration:network_rust`, which the electromigration check's program
doesn't contain, so that an edit of it reruns the poly checks alone):

- poly is a wire of the network, meshed at the layer's least width, at the
  catalogue's resistance per square of poly, typical, high and low
  (`Signoff.poly_resistance`), its contacts cuts between it and the metal above,
  so that a run of poly carries what flows through it however it is drawn: a
  resistor's head its strip's current, a run that is the one link between two
  pieces of a net's metal what one leads out through the other, and one beside
  metal its share of the metal's current by their resistances, the most at the
  low ones;
- a gate's current enters the poly over its finger's channel, and a resistor's
  each head of poly at the edge where its body meets it, a face of its own each,
  as a capacitor's enters its plates;
- each cross-section of poly's worst current over the DC states, the conditions,
  the sets of resistances and the exits, as the electromigration check takes a
  wire's; a run is a straight run of its cross-sections (measuring.rs's
  `wires`), which carries a DC current where 1 pA or more crosses it, as that
  check reads "carries current"; a head's cross-sections along it carry the
  current that runs sideways to its contacts, a run of their own, as wide as the
  head is long;
- each net's worst run against the figure, within the operating point's reltol
  of itself (signoff/holding.rs's `tolerance`), an item a net, `vdd`, `X1/mid`,
  with `at_most`, as the resistor current check holds a resistor.

GF180MCU's PL.10 states its figure in HRES.11's form, without a temperature, and
doesn't say whether it is an average, an RMS or a peak, so the check reads the
DC states alone, as the resistor current check holds those, and a gate's current
over an activity is its charge, which reverses. SkyWater publishes no figure of
poly, so sky130A is held to PL.10's by Ledare's rough estimate
(`estimated_poly_currents`). Its opt-out is the electromigration check's,
required, of a cell with poly, where nothing declares a DC state or an activity;
a cell without poly reads nothing, and needs none. The electromigration check's
own network still joins nothing through poly: none of its limits holds poly, and
meshing every gate would add to every block's networks and move its figures
where poly joins metal at two places, for no figure of its own. *Rejected:* poly
a wire of the electromigration check's network, held by its limits (PL.10 is no
figure of GF180MCU's electromigration tables, 14.2, and states no temperature,
so that a figure in each column of the descriptor's limits would claim one; and
the descriptor's answer is the pool's planner's, which may not load the sign-off
file, "A sign-off answer is in a file that only its readers load, ..."); a check
of the circuit alone, as the resistor current check is (a run of poly's current
isn't a device's: a jumper's is the metal's that it joins); poly's resistance in
the descriptor's electromigration resistances (no program that draws or
simulates reads it, and an edit of the descriptor reruns every layout); holding
an activity's time average to the figure (the source doesn't say that its figure
is one); the poly checks' network in the electromigration check's library, as
poly.py once was (an edit of the poly checks' network reran every block's
electromigration check).

**A run of poly narrower than a width whose DC drop is at a figure or above is a
guideline of its own, `narrow_poly`, beside `poly_currents`' figure, which the
same code holds in an action and a test of their own; where the PDK names
neither figure, Ledare's rough estimates give them: twice the poly layer's least
width, after MP.9's "2 or 3X", and 1 mV, a tenth of a small matched pair's
random offset.** GF180MCU's 5.3 item 4: "Narrow polysilicon and diffusion lines
are particularly susceptible to localized increases in sheet resistance in a
salicide process. In applications where DC voltage drops are critical, avoid
using narrow poly2 or diffusion lines." It names no width and no drop, so
gf180mcuD answers the hazard by its figures with both unchecked, and Ledare's
rough estimates fill them (`estimated_narrow_poly` and
`estimated_narrow_poly_drop`, pdks_and_tools.md, "A PDK's poly figures are
..."). A run's DC drop is the spread along it of the mean potentials on either
side of its cross-sections, from the network's solved potentials, its worst over
the DC states, the conditions, the sets of resistances and the exits
(toolbox/signoff/poly_currents/poly.rs's `Run`). Every `poly` `Span::Axis`
cross-section (whether extracted from a natural collinear face chain or
completed via final-root coboundary) records length-weighted `SectionEnds` along
consistent fixed physical sampling lines `x_c ± d`
(`d = min(poly_min_width / 2, dist_lo, dist_hi)` across the chord's open span
inside `U`), linearly interpolating across face neighbors (including hanging
nodes) and applying an exact first-order zero-flux Neumann boundary stencil
(`∂V/∂n = 0`) on `∂U` (matching diagonal `SectionEnds`), so per-chord sampling
stays continuous across extraction paths and under mesh halving while root-clean
orthogonal extraction eliminates non-KCL partial chords cutting through
contacts. A run whose drop is at the figure or above is critical, and each net's
narrowest critical run is held against the width, a least, whose ratio the
sign-off table gives as the width's to the figure, below 1 where it falls short.
So a resistor's head that carries a fraction of a mA to contacts some tenths of
a µm away, or a jumper that carries a supply's current, is held, and a gate
strap beside metal of its net, whose share of the metal's current drops what the
metal drops, microvolts, is not. 1 mV is a tenth of a small matched pair's
random offset, about 10 mV, the share of a pair's random spread by which the
symmetry test lets its members' drops differ (DROPS_FRACTION, "The symmetry test
compares the members of matched groups, by their wiring ..."); a rule of thumb,
as no block states which of its drops are critical: a larger pair's offset, down
to about 1 mV, would give 0.1 mV, and 1 mV, the upper end, flags the fewest
runs. A transistor's diffusion carries its finger's current alone in the rows,
so the check holds poly. Its reasons are the preferred resistor current's ("The
current that a PDK prefers in a resistor is a hazard of its own, ..."): the
catalogue marks a guideline by its answer, and the table rates each on a line of
its own. Its action, `<block>_<pdk>_narrow_poly_report.binpb` of
`:<block>_<pdk>_signoff_reports`, runs
toolbox/signoff/poly_currents/poly_currents_report.rs built of its hazard,
reading its per-tool `--config` file (`PolyCurrentsConfig`), which a sweep and
the tests run through toolbox/signoff/poly_currents/narrow_poly_program.py,
given Ledare's estimates of its figures, and writes a `PolyCurrentsReport`
marked a guideline, with the estimates (`estimated`); its test,
`:<block>_<pdk>_narrow_poly`, judges it by
signoff/poly_currents/poly_currents_reading.rs's verdict under its own key, with
what the block declines or overrides of either estimate, the width a multiple of
the least width and the drop in mV, as the estimates'. A run narrower whose drop
is critical fails as over a rule unless the block lists its net, a trade-off.
sky130A answers it unchecked, as SkyWater's published rules state no such
guideline, and Ledare's rough estimates fill it from GF180MCU's, as they fill
LU.7's, LU.9's and LU.10's. *Rejected:* every run that carries a DC current, 1
pA or more, as the check first held (a gate's leakage carries that, so a gate
strap at the least width beside metal fell short for no drop, and on a PDK whose
gates leak more every finger narrower than the width would); a run's share of
the current between its ends (a share is no drop: a long strap with a small
share of a large current drops more than a short one with all of a small one,
and the guideline is of drops); the width as a second figure of `poly_currents`
(a guideline mark of its own, and a second item form); the drops that matter to
the circuit, as the symmetry test compares matched devices' (no block states
which of its drops are critical, and the guideline's hazard, a narrow line's
local increase in resistance, is nothing that Ledare simulates models: the check
holds a run's own drop, at the catalogue's resistance, as its exposure to that
increase); MP.9's 3 (its upper end, where the matching test reads its lower).

## The high-voltage wells' check

**A well on a net above the PDK's voltage, at the DC states and over the
activities' periods at the supply that the PDK's rule states, is covered by the
PDK's marker.** Its action, `<block>_<pdk>_high_voltage_wells_report.binpb` of
`:<block>_<pdk>_signoff_reports` (the crate
ledare/toolbox/signoff/high_voltage_wells/high_voltage_wells.rs; its program
toolbox/signoff/high_voltage_wells/high_voltage_wells_report.rs), with its test,
`:<block>_<pdk>_high_voltage_wells`, reads the cells and the circuit that the
layout action drew, the PDK's rule (pdks_and_tools.md, "A PDK's high-voltage
wells' rule is a well layer, a voltage, a marker, ...") and the pool's results:

- a well is the touching shapes of the rule's layer in the cell, flat, on the
  net that they carry, which each cell's `finish` gives its n-wells, the net of
  the taps in them, as the crate `connectivity` ties a well to its taps
  (layout_library.md, "Every shape has a net, ..."), named as the cell names it
  (`Nets`: `vdd`, a placed block's other nets `X1/mid`), which is the item,
  without `at_most`; a well that no tap ties, or two nets tie, is the report's
  error. The check reads no tap, and asks the PDK for no layer: it counts
  Ledare's n-wells by Ledare's own n-well layer, the same on every PDK (its
  `NWELL`), whatever the PDK answers;
- a net's voltage is its devices' terminals' at a DC state, as the pool holds
  each device at its terminals' voltages, or over an activity's period, as its
  activity benches keep them. An extraction's differ along the net, and the rule
  asks which supply's domain the well is in, which a voltage of one point that a
  current or a fast edge lifts doesn't change: so it is the lowest of them, and
  over a period a port's net is read at the block's port. On sky130A the ringing
  of a 1.8 V supply's far end was above 1.8 V. A net's highest over the
  conditions at the rule's supply, every MOSFET corner with every passive
  corner, is held to the rule's within the tolerance of the analysis that gave
  it;
- a net above it falls short where a well on it isn't covered by the marker's
  shapes.

The supply is the rule's, as its source names its voltage (decided by the user,
2026-10-30): SKY130's note, "All nwell connected to voltages greater than 1.8V
must be enclosed by hvi", names a supply's domain, its nominal: its 1.8 V wells
sit at 1.95 V at the use's 1.083 of the supply, which no reading of the note
means (Magic approximates it by the 5 V diffusion in a well, and the note tags
1.8 V nets under hvi `lv_net`). A use that states no condition at the rule's
supply is an error. A block that declares activities and no DC state, as
switching blocks do, has its wells read over their periods. Its opt-out is the
electromigration check's, of a cell with an n-well; a cell without one reads
nothing, and needs none. *Rejected:* the use's highest supply (every SKY130
n-well on a 1.8 V supply would fall short at 1.95 V); the supply in the check's
code (the rule's source names it, so a PDK states it); a net's voltage scaled by
its condition's supply (a bench's input that the supply doesn't scale would read
wrong); the DC states alone (a block that declares none would have its wells
unmeasured, and the pool keeps the periods' voltages); a well's net from the
PMOS bodies in it (the marker covers the drawn well, and its taps tie it); a
well's net found again by the check from the taps in it, by the layer names of
the taps and wells, as it did (the rule's reading of a tap in two places,
connectivity.py's and the check's, which agreed only as both PDKs name the
layers alike); a deck's answer, by Magic's approximation (it sees devices, not a
net's voltage, and its rules have no names to answer by: pdks_and_tools.md).

## The hot carrier check

**A MOSFET at its class's least channel length that conducts at a high |V_DS|,
an NMOS at it that does so each way, and one at it that the block states
aging-critical fall short of a guideline, `hot_carriers`, at Ledare's rough
estimates.** GF180MCU's 14.1.4.1 a reads "Use minimum-channel FETs only when
necessary", e "Longer than minimum channel length should be used in circuits
where NMOSFETs are used in bi-directional mode", and b asks it "For applications
where stability of linear region drive current or Tran conductance of an NMOSFET
is critical and the very same NMOSFET is subjected to high drain-to-source
voltage", with no figure of any; SkyWater states no such guideline
(proposals/done/pdk_rules.md, G21 and its decision 8). A block lists a
shortfall, declines an estimate or overrides it, with why. The check is a
screen, not a prediction of aging: it reads the static drain current, not the
substrate current that measures hot carriers. Its action,
`<block>_<pdk>_hot_carriers_report.binpb` of `:<block>_<pdk>_signoff_reports`
(the crate ledare/toolbox/signoff/hot_carriers/hot_carriers.rs; its program
toolbox/signoff/hot_carriers/hot_carriers_report.rs, which reads the tool's
`ledare.HotCarriersConfig` via `--config`), with its test,
`:<block>_<pdk>_hot_carriers` (signoff/hot_carriers/hot_carriers_reading.rs):

- It reads each MOSFET of every level, flat, as the voltage check holds them, at
  every condition of the electromigration check's pool: at each DC state, its
  drain's and its source's currents and voltages from that pool ("The voltage
  check reads the electromigration check's simulations, ..."); over each
  activity's period, the current through its channel and its terminals' voltages
  from the same `:<block>_<pdk>_electromigration_simulations` pool
  (`toolbox/signoff/pools/em_plan.rs`'s `metered_transient`), which requests
  each metered MOSFET's static drain current via `Simulation.kept`
  (`kept_channels`) so the deck compiler adds `.options savecurrents_bsim4` when
  the block places MOSFETs (transients already never share sessions, so adding
  `kept` costs zero session sharing and leaves non-MOSFET blocks without
  `savecurrents_bsim4`). `pool_readings.rs` extracts the hot-carrier channel
  readings in the same single pass over the electromigration pool, and
  `hot_carriers_report` reads the electromigration pool's `--simulation-results`
  directories (`reads_periods = True`). Sharing the electromigration pool avoids
  simulating every metered activity transient twice and keeps the measured
  hot-carrier values identical.
- A device is at the least length where its length is the descriptor's least of
  its class and polarity (`min_length_nm`); the report counts the longer, which
  it doesn't hold.
- A block without a MOSFET has nothing at risk: it reads nothing and passes,
  with a spec or without one, and needs no opt-out ("The checks that read the
  electromigration check's pool, ...").
- Over a period, the current through the channel is the device's static drain
  current, `@m...[id]`: of both PDKs' BSIM4 models (level 54, version 4.5,
  ngspice's BSIM4v5), the instance's `cd`, which the load sets once, to
  `cdrain`, the drain current of the model's static equations, by its fingers
  and its multiple, apart from the junctions', GIDL's, the substrate's and the
  charges' currents that it stamps beside it (b4v5.c, b4v5ask.c, b4v5ld.c). It
  is a magnitude, which the model takes with the drain and the source swapped
  where V_DS is negative, so it is signed by V_DS. A probe of the cycling
  inverter on both PDKs found it under 1 nA where the drain's terminal carried
  up to 240 µA, its capacitances' current alone, as a test holds. At a DC state,
  where no charge flows and ngspice writes no device's current, it is the
  terminals' current through the channel, what enters at the drain or the source
  and leaves at the other, the lesser of the two (`through`). It counts where it
  runs from the higher terminal to the lower, its V_DS beyond the analysis's
  tolerance.
- It conducts at 100 nA a square of its channel, its width over its length, or
  more (`estimated_hot_carriers_current`): the current at which the
  constant-current method reads a threshold (Ortiz-Conde et al., 2002), so that
  a device below its threshold, whose hot carriers fall off with its current,
  doesn't.
- 14.1.4.1 a, `M3: V_DS`: the most |V_DS|, beyond its tolerance, at which the
  device conducts, either way, against half of its class's most, the
  descriptor's `drain_source` figure (`estimated_hot_carriers`), a rule of
  thumb: the damage falls off exponentially with the channel's field at the
  drain (the lucky-electron model), and GF180MCU qualifies a device at its most.
- 14.1.4.1 e, `M3: bidirectional`, of an NMOS alone: the lesser of the most
  |V_DS| at which it conducts each way, against the same figure, so that it
  falls short where it conducts at a high V_DS from its drain to its source and
  back, as a pass gate does, which 14.1.4 names the worse: "When source and
  drain are exchanged, as in a pass gate, the degradation is more severe".
- 14.1.4.1 b, `M3: aging-critical`, of a device that a module states
  aging-critical (schematics.md, "A block states as `AgingCritical(device)`
  ..."), named by its path: a's measure against a's figures, a finding of its
  own, so that a block that lists a's shortfall where the least length is
  necessary still answers for the device with a reason about its stability. A
  stated PMOS is held too, no harder than a holds every MOSFET at its least
  length. A block that states none has no b finding, and its line says "No
  device stated aging-critical", as the speed-critical fanout's says of its
  nets.
- The report keeps each way's frontier of each device, the most |V_DS| at each
  current through it, so that the test holds the device to a block's own floor,
  as to its own fraction, from the report alone (`as_taken`); a block's figure,
  as its listing, reaches the test and the sign-off table, never the action.
  When all activity channel periods are stored (`Values::Stored`, as in every
  sign-off report action), `device_findings` scans sessions in
  `readings.channels` order, streaming all least-length devices in batch-major
  order (`Period::stream_channels_prefix`, preserving device-order error
  precedence) so each 8 MiB record batch is read sequentially once, forward and
  reverse frontiers are updated together in one pass via a tie-preserving
  incremental Pareto accumulator (`Frontier`, with adaptive compaction so
  amortized cost stays `O(N log N)` even on large non-dominated frontiers), and
  each session's mapped Arrow file is released from `Plots` (`Plots::release`)
  whenever the immediately following period does not reference the same file,
  keeping strictly at most one session file mapped at a time rather than holding
  multiple sessions' maps resident across a device-outer loop. Mixed held/stored
  channel dicts fall back to per-device evaluation. *Rejected:* reordering
  periods by session file (would alter chronological tie-breaking when
  non-adjacent conditions share a stored file); retaining mappings until a
  file's last occurrence (keeps every interleaved file mapped simultaneously
  under non-contiguous reuse); keeping every session mapped until report exit
  (drives RSS to multiple gigabytes on wide blocks such as `sar_logic` while
  striding across all session files per device).
- A guideline on both PDKs (`GUIDELINE_CHECKS` in ledare/listing.bzl), so a
  block lists a shortfall in its exceptions file (`guideline_decline`),
  `M3: V_DS` with `at_most`, its ratio and two of its tolerances rounded up to a
  hundredth, as the test's failure prints it, a trade-off that a finished block
  accepts, rated Not followed; or declines an estimate, which leaves every
  finding unjudged, as each rests on both, or gives its own figure, each with
  why, where the least length is necessary, the guideline's own condition.

At these figures the logic gates' least-length devices conduct at 1.01 to 1.06
of their most |V_DS|, the comparators' at 0.68 to 1.02 and the amplifiers'
biased ones at 0.45 to 0.68, and no NMOS conducts back at more than 0.03 of it,
each at a node kicked past a rail. Where a block's own sources give a reason for
a least length, its entry quotes it; elsewhere its exceptions file states that
the least length is as drawn, not yet weighed. The buck stage states its MN and
the power switch its MP, each in its linear region at a spec's limit on its
drop; both pass b (their READMEs). *Rejected:*

- for e, the current floor alone (it made 19 NMOS of the blocks on the two PDKs
  bidirectional, their variants aside, the logic gates' and the comparators'
  latches', each reversing at a few tens of mV past a rail, none a pass gate);
- over a period, the terminals' currents, the lesser of the drain's and the
  source's where one enters and the other leaves, as the check first read them
  (an off device whose drain and source carry its capacitances' currents read as
  conducting, and a conducting one whose source charges a capacitance read as
  off, as two tests show);
- `id` saved by the simulator's probes (every planner and report program carries
  the deck compiler, which an edit reruns, and a probe would name each PDK's
  device inside its cell, `m0` or `msky130_fd_pr__nfet_01v8`, which the option
  finds by the metered instance alone);
- a separate `channel_pool` (`:<block>_<pdk>_hot_carriers_simulations`,
  `channels_plan.rs`) simulating every metered activity transient a second time
  with `savecurrents_bsim4` (originally used in Nov 2026 to avoid a one-time
  cache rebuild, but duplicating every activity transient doubled runtime and
  added tens of GB of Arrow plot storage on large switching blocks);
- ngspice's plain `savecurrents` (it saves `is`, `ig` and `ib` too, which a
  BSIM4 device hasn't, so that the deck's write fails where nothing fills them,
  as of the transient figures' tests' transistor);
- the nominal supply's share of the most, 1/1.1 on gf180mcuD, as the fraction
  (it would flag a switching device above the nominal supply alone and pass
  every biased one, where a search takes the least length for its area);
- 1 pA, as the electromigration check reads "carries current" (an off device's
  leakage at a high V_DS would conduct);
- a time past the figure, as 14.1.4's "the fraction of time a FET conducts"
  suggests (no figure ties a fraction of time to a lifetime, and the worst time
  is the strictest reading, as the voltage check's);
- a hazard for each guideline (two actions and two tests a layout, for one
  device's findings from one pool's readings), or b a line of its own (a second
  line of the same devices, conditions and figures, where the one line names the
  stated devices);
- for b, its most |V_DS| whatever its current (14.1.4.1 b is among the
  hot-carrier guidelines, and their damage needs a current through the channel
  at a high field: the measure flagged a device that stands off across the
  supply, as the buck stage's MN does while MP conducts);
- for b, its finding in place of a's for a stated device (a's decline, where the
  least length is necessary, would answer for b too);
- the check in the voltage check's action ("A check that reads the
  electromigration check's simulations writes a report of its own, ...").

## The diode bias check

**Each diode of a block, at every level, is reverse-biased at the DC states and
over the activities' periods: its anode at most the forward bias that the
voltage check allows its junction above its cathode, a rule on both PDKs,
`diode_bias`, whose shortfall no block lists and whose estimated figure a block
may override but not decline.** GF180MCU's ANT.16 asks that an antenna diode be
"connected in a reverse bias mode", and 5.4 item 2, a guideline, repeats it, "so
that diode does not get forward biased in normal operation"; SkyWater's EGAR
condition credits an AntennaDiode, "a reverse biased diode whose leakage current
will discharge the interconnect area" (proposals/done/pdk_rules.md, G15). The
bias is the condition of the credit that the antenna decks give a diode's area,
so a forward-biased diode credited against a ratio is a shortfall of the antenna
rule, not a trade-off (the independent review of G15's check, 2026-11-06). Its
action, `<block>_<pdk>_diode_bias_report.binpb` of
`:<block>_<pdk>_signoff_reports` (the crate
ledare/toolbox/signoff/diode_bias/diode_bias.rs; its program
toolbox/signoff/diode_bias/diode_bias_report.rs), with its test,
`:<block>_<pdk>_diode_bias` (signoff/diode_bias/diode_bias_reading.rs):

- It reads each diode's anode and cathode, flat, as the voltage check holds a
  device ("The voltage check reads the electromigration check's simulations,
  ..."), at each DC state and at every time of each activity's period, at every
  condition of that pool, whose benches keep every device's terminals' voltages:
  it adds no simulation and changes no request (a test simulates the protected
  inverter in process).
- Its forward bias is its anode's voltage less its cathode's, 0 where
  reverse-biased, held within the tolerance of the analysis that gave it, as the
  voltage check holds a body's junction; its worst, with the state or the
  activity, the condition and the time into the period, names it, `D1`, `X1/D1`,
  and a failure the rule, `ANT.16` or `AntennaDiode`.
- Its figure is the voltage check's, filled from Ledare's estimates as that
  check fills it: a diode is the junction of a MOSFET's source or drain with its
  body, N+ in the substrate an NMOS's, P+ in an n-well a PMOS's, of the class
  that the descriptor names (pdks_and_tools.md, "A diode class names the MOSFET
  class whose junction its own is, ..."): SkyWater's own on sky130A, its models'
  V_BS ranges, 0.3 V and 0.1 V; Ledare's rough estimate on gf180mcuD,
  `estimated_forward_bias`, 0.3 V of both since 2026-12-05 (the same figures as
  sky130A's before), so that a diode's anode may stand up to 0.3 V above its
  cathode there, of either polarity (pdks_and_tools.md, "gf180mcuD's forward
  bias is 0.3 V for every class and polarity, ...").
- A rule: a diode over its figure fails the test, and an entry for the check is
  refused, at the BUILD file and by the test. The margin is an estimate, the
  requirement isn't: a block gives its own figure in place of the estimate's,
  with why, in an `estimate_override` of its exceptions file, which holds its
  diodes as its MOSFETs of that junction; a decline of the estimate, where it
  holds a diode, fails the diode bias test, which tells the block to override
  instead. Whether an override or a decline holds nothing in the block is the
  voltage test's to say, which counts the block's diodes of each junction beside
  its MOSFETs (`VoltagesReport.junction_diodes`), so that a block whose diodes
  alone rest on a figure may give its own.
- Its opt-out is the electromigration check's, which it follows where its spec
  declares nothing, as it reads the same pool at the same DC states and
  activities. A block without a diode has nothing at risk: it reads nothing and
  passes, and needs no opt-out, as of every check of the pool ("The checks that
  read the electromigration check's pool, ...").

*Rejected:* a guideline, which a block declines in `guideline_decline` (a diode
credited against an antenna ratio could stay forward-biased by 0.5 V, accepted,
while the deck credits its area: ANT.16's bias is part of its rule, and the EGAR
credit is an AntennaDiode's, reverse-biased by the rules' definition); a rule on
gf180mcuD alone, a guideline on sky130A (SkyWater's rules state the diode's bias
in the definition of the diode that they credit, so its credit rests on it as
ANT.16's does); a `known_violation` entry that marks the block unfinished (an
accepted shortfall would still credit the diode); a figure of the check's own,
as a diode's turn-on voltage (the voltage check holds the same junction at its
figures, and the user asked for those on 2026-11-06); the diodes in the voltage
check's action, beside their |V_AC| ("A check that reads the electromigration
check's simulations writes a report of its own, ..."); the stale decline or
override left to the MOSFETs' count (a block whose diodes alone rest on a figure
couldn't give its own); an opt-out of every block without a diode (it would say
nothing that its circuit doesn't).

## Floating conductors

**No conductor floats: `finish` rejects a piece of a net that reaches no
device's terminal and no pin.** A piece is a net's shapes that touch on a layer
or that its cuts join, within the net (the crate `connectivity`'s `floating`). A
terminal is a gate (poly over a channel), a source or drain (diffusion with a
net), a tap, a resistor's head (its layer touching the resistor's body) or a
capacitor's plate: a top plate over metal of its bottom plate's layer, or that
metal under it, so that a stray `capm` floats as x.22 says. A pin is one of the
cell's, or of a cell drawn elsewhere that it places, which stands for what that
cell holds. Such a piece connects nothing, and collects charge in processing
that nothing drains, on any process: SKY130's x.22 forbids it of IP
("interconnects with no path to poly, difftap or metal pins", flagged RC), and
the only shapes meant to float are fill, which Ledare doesn't draw. So it needs
no figure from a PDK and takes no entry in a block's lists: it is an invariant
on every PDK, as a short or an open is, and fails where the mistake is made,
naming the net, the piece's layers and where it is in µm, in milliseconds.

- **Each cell is checked with what it places, flat**, as its shorts and opens
  are. A child's own pin ends no piece in its parent: a child's piece that only
  its pin ends, as a stub of a port that reaches none of its devices, passes in
  the child and is the parent's to connect, and the parent's problem names the
  pin that a floating piece holds.
- **A short joins no piece to another net's terminal**: pieces are within a net,
  so a wire that touches another net's is reported both as the short and as
  floating, where it reaches nothing of its own.
- **It is reported with the shorts and opens**, not after them: a stray piece of
  a net that reaches the rest of it nowhere is an open and floats, and the
  second names the piece.

*Rejected:* SKY130's KLayout deck's `floating_met` (it covers met1 to met5 only,
and judges by vias rather than nets, so a metal joined by a via to another
floating piece passes; and GF180MCU's deck has none); a check after layout, in
the sign-off test (DRC and LVS would run on the layout first, and a piece that
connects nothing is a mistake of drawing that `finish` names where it is made);
labels that exempt a piece, as SKY130's `*_float` and `*_tie` (no block draws a
shape meant to float, and a child's piece that its parent connects reaches the
child's pin); the child's own pins as terminals in its parent (a parent's wire
to a pin that reaches nothing in the child would pass); any shape on a top
plate's layer as a terminal (a stray one would pass).

## The sign-off report

**A sign-off report's findings are flat, each with its hazard, source and
guideline; a check that holds a figure reports its worst item even within the
figure, and a check of a rule reports a value, a limit and a ratio of 0.**
`SignoffReport` (ledare/signoff/report.proto) is what the checks of the hazards
of a descriptor's catalogue that read the cell and the circuit alone write as
proposals/done/signoff.md's steps build them (5a, 8a, 8b's guidelines of the
drawn cell), and what its sign-off table reads (2e) beside the reports of the
checks that read simulations (below): every `SignoffFinding`, and each hazard
that the descriptor answers as unchecked, with its reason (`UncheckedHazard`,
from the descriptor alone: `ledare/signoff/report.rs`). A finding is what "The
generic checks" lists: the hazard, the item as a block would list it
(`M3: V_GS`, `vdd: m3`), its place in the cell where the check reads one, the
worst value, the figure that holds it and their ratio, the state and the
condition where simulated, the figure's source and whether it is a guideline,
and what chose the figure among the source's where it depends on the item
(`context`, in words: the tap distance's space to an n-well, which
`well_space_um` gives as a number), and, since 8b, whether the figure is the
least that the value may be rather than the most (`at_least`, the tap
contacts'), where the ratio is the figure's to the value, so that above 1 falls
short for every figure, as the test and every `at_most` read it, and at 1 too
unless the value may equal its least (`may_equal`, since 8c: the matched cuts'
"minimum" enclosure may, the tap contacts' "more than 3%" may not). A check that
can't measure the cell says why in the report's `errors`, by hazard, which fail
the test (fingers that can't be recognised, which the tap distance names its
items by). A check that holds a figure reports each item that falls short and,
where none does, its worst, so that the table can say how near the block came
("worst 0.88 of its limit"); a check of a rule that states no figure, as the
well bias, has value, limit and ratio 0, and its every finding falls short. Each
check that ran without error is in the report's `checked` (since 8a), so that a
check of a rule that finds nothing reads as passed, not as not run, and the
sign-off test says so, with the descriptor's source ("well_bias: none falls
short"); and each of Ledare's estimates that a check held is in its `estimated`,
in words, with how many items it held, each finding naming the estimate whose
figure or rule held it (`estimate`), the tap contacts reporting every region
where their figure is an estimate (pdks_and_tools.md, "A check's figure that the
PDK leaves out is filled from Ledare's estimate ..."). The table needed nothing
more of the reports when it was built (2e): what the block lists, and why, is
its LedareBlockInfo's, which the table reads beside the reports, as the tests
do; what a check left out, and why, its report says already (a layer that no
source limits, a figure that the PDK leaves unchecked, a hook that the spec
refuses, the transients' resistor currents); and the voltages' kind is
`VoltagesReport.kind` ("The sign-off table ...", below). A finding names the
devices and the nets that it is of, where its check knows them (`devices`,
`nets`: the well bias's device and its body's net, a speed-critical net and the
devices that it drives, ...), each as an item names a device, "M3", "X1/mid", so
that the sign-off view shows it on the layout (the owner's decision of
2026-11-28, that the findings with no place get one): the check names them, so
that nothing reads them out of its `item` or `context`. A field is added with
the step whose line first needs it. *Rejected:* findings grouped by hazard, a
worst and those over, as `ElectromigrationReport`'s layers have them (the same
with a message more, and each check would fill two places); findings that fall
short only (the table couldn't say how near a block came); a figure of 1 for a
rule's check (a ratio that no figure gives).

**Each sign-off report records verified direct tested children and per-part
holder provenance in the holder's own coordinate frame.** For the checks in
`signoff_program` that can find shortfalls in placed children (`redundant_cuts`,
`well_bias`, `matched_cuts`, `tap_contacts`, `contact_coverage`,
`routing_over_resistors`, `mos_capacitor_area`, and `speed_critical_fanout`),
`SignoffReport` carries the provenance a downstream judge needs for exact,
zero-tolerance, child-frame matching without re-reading the layout
(`docs/proposals/done/inherited_shortfalls.md`, step 1b):

- `SignoffReport.tested_children` lists each unique direct (level-1) placed
  instance whose cell name and fingerprint (`cell_fingerprint`, shared with
  `matching_check`) match the expected top cell of that instance's exact
  declared child field (`--declarations` and per-field
  `--tested=<field>|<target>|<cells_binpb>`, gated on declarations and tested
  children so no unused generator or parameter inputs are passed), AND whose
  direct circuit instance of the same name in the top module instantiates that
  same tested top cell's module, sorted by instance name. Instances inside
  parent-owned subcells (`UNIT/X1`) have no direct declared child field and are
  not listed. Circuit-only reports leave `tested_children`, `field`, and `child`
  empty.
- `SignoffFinding.parts` (`FindingPart`) records each part's direct `instance`
  (`""` when held by the parent or mixed across holders), verified `field` and
  `child` target, holder-frame `local_item`, placement `transform`, and typed,
  canonically sorted holder-frame atoms and exact components (`WellBiasPart`,
  `MatchedCutPart`, `TapContactsPart`, `ContactCoveragePart`,
  `ResistorRoutingPart`, `MosCapacitorPart`, `SpeedCriticalFanoutPart`). Where
  an item has multiple failing runs or cuts (`contact_coverage`,
  `matched_cuts`), every failing part is emitted so a worse child failure never
  hides a parent failure on the same item. `ContactCoveragePart` carries each
  disconnected run's axis-clipped `segments`, delimiting `cuts`, beside
  `channels`, and exact doubled-nanometre diffusion span (`span_half_nm`,
  `limit_half_nm`, left `0` with child attribution cleared on `int64` overflow),
  checking holder ownership across that run's own participating shapes,
  delimiting cuts, and beside channels so a parent contact fixing one run never
  clears child attribution on an untouched sibling run. `MatchedCutPart`
  requires every participating matched device served by the cut to belong to
  that single direct holder. `TapContactsPart` reconstructs a child's standalone
  n-well region numbering (`"(2 of 2)"`) even when a sibling well of the same
  child is merged with parent or other-child geometry.
- `StatedSingleCuts.parts` (`StatedCutPart`) records each stated cut group's
  holder, verified `field`/`child`, holder-frame `local_item`, sorted
  holder-frame `cuts`, and drawing provenance (`block`, `subcell`, `cell`,
  `via`, `sized_device`, `sized_terminal`). A child retains ownership of a
  single-cut connection only when that direct child draws the cut, the accepting
  statement originates from the exact same placement serial (guarding against
  flattened-path collisions), and the child holds an overlapping conductor shape
  in the exact low and high pieces selected by `cut_connections` (so parent
  wires, via pads, or `pass_through` pin shapes merged onto the same piece
  preserve child ownership, while parent-drawn cuts, unlanded child cuts, or
  separate overlapping parent/sibling pieces belong to the parent).
  `StatedMatchedCuts` records `instance`, `field`, `child`, `local_path`, and
  `local_devices`.
- Layout checks resolve level-1 holders and relative path segments via the tree
  walk's `Flat.serial` subtree ranges (`signoff/cells/holders.rs`), dropping
  trailing unnamed segments to match `cell_tree`'s standalone flat-path naming
  and never splitting flat paths on `'/'`.
- The four own-shapes-only checks (`butted_taps`, `source_tap_distance`,
  `u_shaped_diffusion`, `guard_rings`), the two unfinished-rule checks
  (`tap_distance`, `device_sizes`), and unstated `redundant_cuts` findings are
  unchanged. *Rejected:* matching findings by item name alone (an item groups
  several cuts or runs and cannot distinguish a parent addition from a child
  shortfall); matching `--tested` by generator identity and parameters rather
  than the exact declared field (substitutes a block for a variant of different
  requirements with identical sizes); splitting flat paths on `'/'` (collides
  with instance names containing `'/'`); keeping only the worst failure per item
  in `contact_coverage` or `matched_cuts` (drops a parent failure beside a worse
  child failure); requiring every overlapping conductor on a single cut to come
  from the child alone (breaks `pass_through` pins and parent via pads landing
  on a child's pin metal over an already-complete child single cut).

**A check that reads the electromigration check's simulations writes a report of
its own, with every item that it measured: the voltage check's, the resistor
currents', their guideline's, the high-voltage wells', the poly checks' and the
hot carrier check's.** `VoltagesReport`
(ledare/signoff/voltages/voltages_report.proto) holds its findings,
`VoltageFinding`, of `SignoffFinding`'s shape for its quantities (the item as a
block lists it, the worst value, the figure and their ratio, where: the state or
the activity, the condition and, in an activity, how far into its period; and
the nodes that may put it there, with how far beyond their rails), each class's
against the supply and each device's every quantity at the DC states and over
the activities' periods, within its figure too, so that its test tells a listed
item that no longer falls short from one that names nothing measured, as the
electromigration report's every net's layers do; and what ran and what it left
out: the figures' kind and source, the conditions, the use's highest supply, the
DC states and the activities read, a figure that the descriptor leaves unchecked
with its reason, or, where Ledare estimates it, the estimate (`estimated`, and
each finding's `estimate`, with its value beyond its tolerance, `beyond_v`, by
which a test holds it to a block's own figure), and what the spec declares and
refuses, and how many of the PDK's devices the block has (`device_count`), by
which the test holds the target's opt-out; each report of its form counts what
its check holds. `ResistorCurrentsReport` and `HighVoltageWellsReport`
(signoff/resistor_currents/resistor_currents_report.proto,
signoff/high_voltage_wells/high_voltage_wells_report.proto) are of its form,
each with every resistor or every net that a well is on, within its figure or
rule too, the first the guideline's report too, which says that it is one
(`guideline`). `PolyCurrentsReport`
(signoff/poly_currents/poly_currents_report.proto) is of the same form too, both
poly checks' report, with every net whose poly carries a DC current, each by its
worst run, and the poly resistances at which the check meshed it.
`HotCarriersReport` (signoff/hot_carriers/hot_carriers_report.proto) is of the
form too, with every MOSFET at its class's least length, and how many are
longer. The library that its test reads it with, `<check>_reading`, is tagged
`judges` and joins `//ledare:judges` ("No action's program contains a test's
judging code"). *Rejected:* its findings in `SignoffReport` (an edit of that
report by a step that builds another check, 5a's or 8's, would rerun every
voltage action, and what the voltage test reads beside its findings is this
check's alone: "A report is in a file that only its readers load"); the items
that fall short and the worst alone (a listed item within its figure would read
as one that names nothing).

## The sign-off table

**G13's check reads the finished cell apart from the width pass, and a DMF.5
finding on a generated landing needs the blocker that the end-pad pass measured
there; "Route end pads" is rated from the deck's findings alone, and an end that
the pass left without a pad where the deck finds none fails the DRC test.**
G13's check (`relaxed_widths::room_findings`) finds each metal line of a cell
narrower than the relaxed figure that the finished cell leaves below the relaxed
figure although it has room for the whole of it, measured as the pass measures
room but without its pairing or matching (reporting the line's actual drawn
width). A line without room is no finding: GF180MCU 5.3 item 2 asks for the
relaxation where density is not limited. Every finding is Not followed in
Guidelines: covered by the block's `no_widening` statement,
`Accepts no_widening (count): <why>`; or by a decline of `G13` pinned to the
findings' count by layer (`guideline_decline` in the exceptions file),
`Accepts guideline_decline (count): <why>`; or explained by the outcome that the
pass recorded for the line (its mirror image or its matched group had no room
for the same addition, a facing line wanted the same room, ...), with that
reason. One that none covers or explains fails the block's DRC test: the pass
left the line without saying why. The line names the figure as Ledare's reading
of the low end of GF180MCU 5.3 item 2's 10 % to 20 %. The check finds each cut
whose metal stays short of the relaxed enclosure, and each gate end cap left at
the least, with room for the figure, in the same way (`enclosure_findings`,
`end_cap_findings`; layout_library.md, "G13 lengthens a gate's end cap ..."),
each kind on a Guidelines line of its own, covered by `least_enclosures` or
`least_end_caps`, or explained by the pass's outcome, and a decline pinned by
kind and layer (`G13_enclosure_m1`, `G13_end_cap_poly`). It finds each pair of
two nets' metal nearer than Ledare's relaxed space in the same way
(`space_findings`, kind `space`; layout_library.md, "The layout draws two nets'
metal at Ledare's relaxed space ..."), each covered by `allow_min_space`, which
the block states where a via's second cut fits only at the least space too,
under "Relaxed metal space". The DFM.2 deck still checks parallel minimum-pitch
runs; where the full figure doesn't fit, one grid step can clear that reading. A
DMF.5 finding on a landing that Ledare generated is Not followed with the
blocker that G13's end-pad pass recorded at its cut, and doesn't fail the block:
room that doesn't allow a pad, the guideline's own condition, a notch beside
more of its net that the same-net fill can't close, with why (layout_library.md,
"G13 fills with a net's metal the notch ..."), or the pad left out to keep a
mirrored pair or a matched group alike, or two neighbouring pads that wanted the
same room, each named; one at a cut where the pass recorded no blocker, or drew
the pad, or found the end already covered, fails, as a difference between
Ledare's reading of DMF.5 and the deck's. The other way fails the block's DRC
test too (`:<block>_<pdk>_drc`, `guidelines.unflagged_ends`): an end of the cell
that the pass left without a pad, but for one already covered, at a cut that
Ledare generated, the only cuts that it judges, where the deck finds no marker
of the cut's layer on the end's metal, whatever kept the pad out. So an outcome
is of an end of the finished cell: the pass reads each padless end again in its
finished drawing, as a pad drawn after the end was judged may cover it (the
crate `relaxed_pads`' `still_ends`), and the sign-off records a placed block's
or a subcell's padless outcome under the cell above only where that cell's metal
still reads its end, drawn by no drawing outside the one that judged it, as the
parent's metal may cover it, or reach its far station, as a widening strip
beside its line does (`record_end_pads`); a parent's own outcome at its via on a
block's rail is its own judgment of the rail's end, and stands, as does a
subcell's where the block is one that the subcell placed, which its flatten
places in the cell under its own name (`SubcellScope.instances`). An outcome
recorded without a direction is of the end along the direction that its own
cell's pass judged, there, never of another end that the cell above makes at its
cut. "Route end pads" is rated from the deck's findings alone, each with its
reason as above: on the finished cell Ledare's reading and the deck's are one,
the crate `end_pads` reading DMF.5 as dmf5.drc does, and on gf180mcuD's 30
layouts they agreed at every cut (598 findings at 2888db4ad, none on one side
alone); the 53 padless outcomes there that the deck didn't flag were outcomes
kept from an earlier reading, or a block's carried up, of ends that the finished
cells pad or don't have. A `no_end_pads` statement's cuts show as
`Accepts no_end_pads (count): <why>`, of one that names the routing's vias
(`at`) the cuts that they drew alone, which the cell records (`Cell.named_cuts`,
as single cuts' are), a pad that a `no_notch_fill` statement keeps out as
`Accepts no_notch_fill (count): <why>`, and a block's own landing needs its
decline. Each reason is held to an end at the marker's cut, of its layer and
metal, read in the frame of the cell that records it, every block that the cell
places included, by the drawing whose metal draws the end
(signoff/records/records.rs, `record_end_pads`): a statement explains only the
ends that its own drawing draws, and a blocker only its own end, so a block's
statement at its via explains no end that its parent's metal makes there. A
`no_widening` statement covers a DFM.2 marker only where each drawing whose
least-width line meets the marker states one there, a placed block's line in its
parent's frame among them. A `pass_through`'s copy of a placed cell's pin is the
metal of the drawing that drew the pin, which the block re-exports: Ledare draws
it for the statement, generated, with that drawing's path (the drawing program's
passed pin, `Shape.scope`). The block's pin on it keeps the path (`Pin.scope`),
which the rows' contact on that pin carries to a cell that passes it on
(`NativeContact.scope`), so the copy there is the same drawing's, the path
composed through each placement, and a flatten keeps a path whose drawing is a
block that the subcell places, as the block stands at its own path there. No
statement of the passing cell's covers the copy: G13's widening pass and its
check read the cell's `no_widening` for its own lines alone, a copy on the
cell's own line is stated only where each drawing that drew the metal states it,
and each line keeps its own outcome, matched by its drawing as well as its
shape, and its own finding, which the cell records and the report keeps with its
drawing (`G13LineFinding.scope`). G13's widening of the copy is the passing
cell's, which draws it in its own finishing: generated, with that cell's path.
So a landing under the copy, or under its widening, is a generated landing that
its own outcome explains, never the block's intervention; the readers judge an
end by the drawing whose metal stands at its far station, the copy's by the
drawing that drew the pin and the widening's by the passing cell. *Rejected:*
treating the PDK's recommendation as a hard DRC rule (it allows density
trade-offs), a silent opt-out (hides the circuit cost), calling a blocked line a
width failure (the condition is "where room allows"), comparing the pass with
itself run without the block's statements (finds no line that the pass skips by
its own pairing), passing every generated DMF.5 finding (hides a difference
between Ledare's reading and the deck's), crediting a reason by the marker's box
alone (a block's statement explained its parent's end, a via1's blocker a via2's
marker, and a parent's stated line a wire that an unstated block continued), a
`pass_through`'s copy drawn as the block's own hand-drawn metal (its landing
under a subcell's generated via needed a decline, at depth 1 as at depth 2), the
DRC reader skipping a block's shape that coincides with a placed cell's pin, or
a passed pin's drawing found again by its rectangle (ownership read from
geometry, which a hand-drawn shape, or a second pin on the same metal, could
match), rating "Route end pads" by the pass's padless outcomes that the deck
doesn't flag too (it would have rated the current DAC and the current mirrors
Not OK before commit f6c15779c, for ends that their finished cells pad), and
widening the deck's DMF.5 to the end of a crossing arm or of a bar (it rests on
an analogy with Vn.3's note 1, and would add 64 findings on 10 layouts; the
folded cascode's 310 nm bar of two cuts, padless, is no end by either reading).

**Each process has separate Rules and Guidelines parts; guideline findings are
on by default and a block declines one by ID, with a reason and a pin of each
output's finding count.** The DRC line counts mandatory rule violations alone.
The Guidelines part names each guideline's purposes and rates a declined finding
Not followed with its reason. A moved or new finding appears in the rendered
table; a new finding count invalidates the decline. A framework reason applies
only where recorded provenance shows Ledare generated the landing; a landing
recorded as block-drawn belongs to the block. The table reports untraceable
landing provenance separately.

For package-deck guidelines (every non-`package.judged`,
non-`package.relaxed_widths`, non-`package.end_pads` guideline ID) and
unexplained `G13` findings, Step 5 of
`docs/proposals/done/inherited_shortfalls.md` shares a single inheritance engine
(`ledare/signoff/guidelines/inheritance.rs`) across the sign-off judge, the
sign-off table, and the sign-off view:

- A parent's flat marker inherits from a verified direct child placement
  (`SignoffReport.tested_children` paired with `DrcReport.placements` and the
  child's standalone `DrcReport` on the same PDK, when the child did not opt out
  of `drc`) only when exact integer femtometre `T⁻¹(parent_marker_value)`
  canonically matches an eligible marker in the child's standalone `DrcReport`
  for one unambiguous placement (1-to-1 multiset consumption; deep-mode
  `variant != ""` markers, deep non-variant markers whose cell appears in
  `subtree_cells` of more than one direct placement, unparseable/empty
  `Place.value`, ambiguous placements, and replaced markers at equal count fail
  closed). Because `drc_actions` runs KLayout guideline decks on the filled GDS,
  any placement with `SignoffReport.removed_fill` gets no package-deck guideline
  baseline (Rule 2).
- `DFM.2` (`package.relaxed_widths`) and unexplained `BLOCK`-drawn `DMF.5`
  (`package.end_pads`) stay conservatively parent-owned per Open Question 1:
  `metal_margin.drc` emits single wires without naming their qualifying neighbor
  pair (so a parent can replace a wire's partner and re-trigger the same child
  wire polygon from a new parent-involving pair), and `dmf5.drc` emits only the
  cut polygon while measuring the attached wire 500 nm away (and `records.rs`
  does not emit `end_pad_landings` on unexplained `BLOCK` cuts, so parent metal
  can widen the attached wire without changing the cut polygon or its `BLOCK`
  source). Stated `no_widening`, `no_end_pads`, `no_notch_fill`, and `GENERATED`
  `pad_blocker` findings continue to be explained via `SignoffReport`
  (`records.rs`), and full-evidence invariants (`scope` disagreements,
  `unflagged_ends`, `DMF.5` `UNKNOWN` landings — which also stay strictly
  unaccepted in the sign-off table even when the block has a `DMF.5` decline —
  and unexplained `DMF.5` `GENERATED` landings) never inherit.
- Unexplained `G13LineFinding`s (`SignoffReport.g13_lines`) read drawn
  `cells.binpb` only (no fill, so `removed_fill` retains the baseline) and
  inherit only when `g13.cell != parent.cell`, NO unverified, malformed, or
  invalid-baseline direct placement contains `g13.cell` anywhere in its
  `DirectPlacement.subtree_cells`, EVERY direct placement whose `subtree_cells`
  contains `g13.cell` is a verified tested child holding the exact matching
  unexplained finding in its standalone `SignoffReport`, and all such placements
  map to a unique verified child target (lifting `box_nm` only when
  `dp.cell == g13.cell` so nested middle-child occurrences never emit a bogus
  transform).
- The parent's `guideline_decline` pins count only the parent's own residual
  findings; restating a wholly-inherited guideline or `G13` decline fails naming
  the owning child target(s); and the sign-off table rates inherited guideline
  lines `Not followed` with `Says::Inherited` sentences, relative links to each
  child's table, and `accepted_by = "inherited"` top-frame places.

This follows the user's 2026-11-03 choice:

> I like the option 2 (on by default) approach. What would make this even better
> than how Ledare works today is to place the guideline-level checks separately
> from the hard rules in the sign-off list. That way, a bypassed "Not OK" for a
> rule vs a guideline is more easy to tell apart

The matched-cut guidelines retain decision 15's scope: Ledare judges CO.6iii and
Vn.3iii/Vn.4iii on matched devices' cuts, counts the deck's findings outside it,
and checks that the two judges agree on shared cuts. The user said on
2026-11-03:

> I think Ledare's intents is a nice way to scope guidelines, especially in the
> matching case, we should keep it, and perhaps use it more if there are
> instances where it makes sense.

The matching check keeps the symmetry, drops and Ledare's own matching figures
required by intent in Rules. Its MP.1–MP.13 figures, MP.9 size and GF180MCU's
G.MIM/G.MIMTM no-MIM item have guideline bases and go in Guidelines, still
scoped by matching intent. A disagreement between the deck and the matched cuts'
check (`signoff/matched_cuts`) fails and cannot be declined. SKY130's rough
estimates of GF180MCU's LU.7, LU.9 and LU.10 guidelines, and gf180mcuD's, of
GF180MCU's own DMF.4, are also in Guidelines, labelled as Ledare's estimates.
Preferred resistor current, contact coverage and redundant cuts keep their
guideline basis. In the target's exceptions file, `guideline_decline` entries
hold accepted guideline findings apart from rules' `known_violation` entries.
The output and count pin lets a reviewer read changed places in the rendered
table. *Rejected:* a hash of places, which breaks on unrelated moves and
schematic edits and prints no readable difference; an ID alone, which would
accept unseen new findings. SH.9, DFM.10, G.MIM/G.MIMTM and SKY130's
precision-resistor keep-out were considered for new intent scopes. Their words
do not limit them to a matched pair, or the existing check already uses intent;
a new scope changes no current finding.

*Rejected:* report-only guidelines, which leave option 2 unenforced; declining
every guideline in every block, which hides real choices in boilerplate; one
mixed list, which hides whether a bypassed Not OK is a rule or guideline.

**Relaxed-geometry findings and end-pad outcomes carry PDK-neutral wire enums
(`cell.proto`), and their sign-off taxonomy and precedence live once in
`ledare/signoff/guidelines/`.** Scattering relaxed-geometry kinds, magic
explanation strings, end-pad status triples, and check metadata across drawing,
records, the judge, the sign-off table, and the gate lets judge and table
silently drift and lets unrecognized wire values fail open. Following the
exhaustive-match rule in [decisions.md](../decisions.md) ("Code that branches on
a device's kind matches every kind"), every layer shares one typed contract:

- `RelaxedKind`, `RelaxedExplanation`, and `EndPadStatus` in
  `ledare/layout/cell.proto` (reused by `ledare/signoff/report.proto`) make
  kind/statement mismatches and magic-string sentinels unrepresentable on the
  wire. Unspecified or unrecognized wire `RelaxedKind` values always fail closed
  in `guidelines::problems_with_inheritance` (whether or not `G13` is declined)
  and never inherit. Unspecified or unrecognized wire `EndPadStatus` values (and
  statement or blocker statuses with an empty `why`) count as padless and fail
  closed as unexplained; when an unscoped partner in a shared notch-fill cluster
  or mirror pair is held padless by another pad's `no_notch_fill` statement,
  `finishing_relaxed/passes.rs` records `END_PAD_BLOCKED` with
  `relaxed_pads::PARTNER_FILL_STATED` so it carries an explicit blocker.
- `guidelines::classify_end_pad` holds the sole `package.end_pads` verdict
  precedence shared by the judge and `signoff_table::deck_guidelines`, matching
  `Shape.Source` through `buffa::EnumValue` and failing closed on unrecognized
  wire sources as `EndPadVerdict::UnknownProvenance`.
- `ledare/signoff/guidelines/relaxed.rs` holds the single `RELAXED_SPECS` and
  `ROWS_SPECS` sign-off metadata tables consumed by the judge, `signoff_table`,
  and `signoff_table::gate` (with exhaustive `match` on `RelaxedKind` and
  `RowsKind` in `table/lines.rs` instead of positional zips). Contract tests
  hold every table key reserved in `ledare/pdk_checks.bzl`'s
  `RESERVED_CHECK_KEYS`, every statement present in `accepts::ACCEPTED_BY`,
  every non-unspecified `RelaxedKind` registered, and judge/table/gate parity
  across all specified `(RelaxedKind, RelaxedExplanation)` and all
  `(EndPadStatus, Shape.Source)` combinations.

*Rejected:* placing relaxed-geometry proto metadata in `signoff_checks`
(`//ledare/signoff/checks` stays a proto-free leaf crate for intrinsic check
registry and item-string codecs); naming new proto enums or Rust modules after
GF180MCU's historical `G13` ledger ID (`LayoutRules.relaxed_*_percent` is
PDK-agnostic, while existing user-facing `"G13"` / `"g13_*"` keys stay
unchanged); keeping parallel string tables and duplicate end-pad precedence
logic in the judge and table.

**The sign-off table names guideline checks in words in Check and puts their
published IDs with the deck in What checked it.** The words are the DRC
package's title of the guideline's outputs, such as "Diffusion resistor width"
for `DF.1b`, which its ledger gives each output of its guideline deck and its
report carries; they describe the package's actual reading. An output without a
title uses its report description. *Rejected:* an ID as the check's name, which
asks the reader to look up what was checked before they can understand its
rating; the titles in the table's code, keyed by PDK (a PDK's data in Ledare's
Python, apart from the package that documents the readings, which
pdks_and_tools.md's "Ledare's Python names no PDK, ..." refuses).

**Ledare renders every block's and variant's sign-off table, of every check's
report on each of its processes, by what it lists, through a binary that depends
on the reports; no table is in the source tree, nor a test that holds one there
(proposals/done/signoff.md, step 2e and decision 9, which the user changed on
2026-11-05).** `ledare_block` and `ledare_variant` make `name_signoff_table`
(`_signoff_table`, ledare/ledare.bzl) for every target, Ledare's fixtures too,
which prints the table, or writes it where its `--output` says, and its
launcher, `name_signoff_table_launcher`, by which `//ledare/tables:render`
writes it as `name_signoff.md` at the target's package in a directory ("The
renderer discovers the tables' launchers by tag ..."); a sweep's variant's
binary is `manual` and has no launcher, as its sweep's table is its record
(blocks.md, "A sweep's targets are `testonly`, ..."). The binary is a script
that runs the binary of the crate `signoff_table` (ledare/signoff/table, one for
every table) on a file of arguments that a rule writes from the target's
LedareBlockInfo (its label, whether it has a layout and a spec, and, on each
process, its extracted exception and guideline-decline binaries), from each
process's compiled `PdkList` (`--list=<pdk>|<path>` from `PdkInfo.list`,
supplying the valid check keys alongside Ledare's invariants, the unfinishing
checks, line order, titles, basis, `guideline_matching_rules`, DRC and matching
omissions, unimplemented checks with their reasons, and spec-held guidelines,
dropping any catalogue hazard the list leaves out while keeping full deck
ownership during DRC classification so omitted decked hazards do not fall back
onto the DRC row; per decision 27 of `proposals/done/pdk_packages.md`
(2026-12-04), no unimplemented entry ever renders as a row among a block's
findings, whatever legacy reports or exceptions exist — whether or not its key
has a counterpart in the legacy catalogue — and neither does another family's
row keyed by its key, such as a DRC guideline deck's output whose guideline ID
is that key; its title and reason are plain text in the Markdown disclosure.
Instead, each applicable unimplemented entry on `PdkList` (skipping
`reads_layout` entries on a block without a layout) is carried apart from
`Part.lines` in `ProcessTable.unimplemented` (`UnimplementedEntry`) and shown
only in a closed `<details>` block ("Unchecked by the PDK") at the bottom of the
rendered Markdown table and inside the closed bottom `details.left-out`
disclosure of the sign-off view), from `ESTIMATES` and `ESTIMATE_READERS` (each
estimate of a check's figures and its readers) and from every report that its
checks' actions wrote: DRC's, with the KLayout report among its files, LVS's,
the sign-off checks', the matching, symmetry and electromigration checks', the
voltage, resistor current, high-voltage wells', poly and hot carrier checks',
and the spec's before and after layout, compiled to binary; and the circuit that
the layout drew, by which the guidelines that only a spec's limit holds find the
blocks that they are of ("A guideline of the PDK's that only a limit of the
block's spec can hold ..."). It reads each process's whole catalogue as the
table's set of answers fills it (pdks_and_tools.md, "A check's figure that the
PDK leaves out is filled from Ledare's estimate ..."), for the source of the
figures that a check holds where its report doesn't carry it (the
electromigration limits'), and which hazards nothing checks, with why, and the
PDK's compiled descriptor. It judges each report with its test's own verdict,
the judging crates that the tests' bindings wrap, linked as libraries:
`answers_reading`'s, DRC's by key (`drc_problems`), as DRC and each hazard that
a deck answers have a line each, and the sign-off checks'; `layout_reading`'s,
the symmetry check's; `matching_reading`'s; `electromigration_reading`'s; the
pool checks' readers'; and the spec's `reading`. So a line says what the test
decides, and a check that fails says what fails it, in its test's words; a
hazard that the PDK answers as unchecked shows its test's failure too, a listing
of it among them, rather than no line; and the block's own opt-out reads as the
block's ("Unchecked, as its exceptions file lists: ..."), apart from what the
PDK leaves unchecked, which isn't listed (below). So what the block lists
reaches tests, tables and the sign-off view's manual data action
(`name_<pdk>_signoff_data`) alone, as "A check's action measures, and its test
judges by what the block lists" has it, and an edit of a listing reruns the
block's tests; and a report is read as its action wrote it, never from
`bazel-testlogs`. From decision 9, of 2026-10-30, each table was a file in its
package, which a test held to the reports, until the user decided on 2026-11-05
that they leave the source tree: "it causes conflicts between MRs which triggers
rebases upon rebases, recalculating the signoffs quadratically to the number of
open MRs". The checks cost little (in a full test run then, the 52 sign-off
tables' checks took 77 s of 10,096 s of tests; there are 152 since, Ledare's
fixtures' among them), but a table moved with most changes to its block or to
Ledare, so open merge requests that moved one conflicted, and each rebase built
its reports again. An agent renders the tables when it judges it useful, as
before and after a change, to say in its merge request's description what the
change moved of a block's sign-off, figures or area; it is no rule of a change,
as the specs' and the checks' tests are there to catch what must not pass. A
case of the table that no block has, as a block without a layout, is held by a
fixture's test of the lines of its tables that the case is about
(`rendered_table_test`, ledare/tables/tables.bzl), 17 of them, never of its
whole table; no test pins a block's rendered table, whose consistency test holds
its data's structure to its words and its markdown to its data, not its words to
any text ("The sign-off table is data: ..."). *Rejected:* - the tables in the
source tree, each held by a test, as decision 9 had them (the conflicts above);
\- the tables posted to the merge request as a comment (the user rejected it); -
a `--base <commit>` option that renders the tables at another commit too (agents
know their git setups, which vary between users, and render before and after
themselves); - each fixture's whole table pinned by its test (every change of
the table's words or a fixture's figures would move it, as the files did); - an
action that renders the table (the action would read the listing and hold the
tests' verdicts, both the tests' alone: "No action's program contains a test's
judging code"); - a table for the blocks that publish a qualification table
alone (decision 9 is every block's and variant's, and since the tables left the
source tree every block and variant with a spec has a qualification table too:
specs.md, "A block's qualification table is rendered from its reports, ..."); -
tables for `blocks` alone (the macro would tell a fixture from a block by its
package or an attribute, where the fixtures' tests render what no block has, as
above); - the tests' own summaries (they name the cell by its content hash, and
places and values that every change moves);

- a path of its own for each table, `signoff/<name>.md` in a package with more
  than one, as the source tree had them (`signoff_table`; in a directory of
  tables alone, `<name>_signoff.md` at the package reads as plainly).

**The sign-off table is data: each process's lines a `ProcessTable`
(ledare/signoff/table/signoff_table.proto) that the crate `signoff_table`
composes, each line's words beside the structure that they were composed from,
which its binary renders as markdown and a view reads; the crate links the
judging crates as libraries, as no check's action runs it (the manual
`name_<pdk>_signoff_data` action runs it under an exemption of "No action's
program contains a test's judging code"); and each table's consistency test
holds the structure to the words.** The repo owner decided on 2026-11-26 to port
ledare/signoff/table.py to Rust ahead of a sign-off view, whose "table and data
that this view program reads is protobuf, with no major complex logic in the
view program" (proposals/done/signoff_table_in_rust.md). A line keeps the words
that the markdown has, so that the port can't move a table, and its part,
rating, what follows the rating, its sentences each with what it says (the worst
ratio with its figure and items, what the block accepts with its bound and
reason, what the check left out and why), what checked it (sources, decks,
estimates, purposes, states, activities, conditions), and every item of the
check, not only the worst, with what a layout view can show it by, from the
reports' fields alone. Its figures are doubles with the unit that their report
states beside them, as the reports' records are (proposals/done/units.md), not
`ledare.Quantity`: no spec compares them and no block is given them. The crate
replaced ledare/signoff/table.py (the port's MR 14) when its markdown was
table.py's byte for byte on every table, as a parity test of each table held it
while the port grew. Each table has a consistency test
(`name_signoff_table_consistency_test`, ledare/signoff/table/table.bzl), which
runs its binary on the table's real inputs and holds its markdown and its data
to the table that the crate composes, the data compared by its encoded bytes, as
a NaN figure is no NaN's equal, and the data's words to its structure
(`gate::consistent`): each kind of sentence whose words follow from its
structure re-rendered, and each family's items, acceptances, omissions and what
checked it held to its words. The view reads the structure and never the words,
and the markdown can't show a field that contradicts them, so no other test
would see a wrong one: the port's reviews found more than a dozen such defects
that only this check saw. A family's change extends its block of `consistent`
with what its structure holds. *Rejected:* the table kept in Python, running the
judges' programs as processes (proposals/done/layout_in_rust.md, Decided 18
until 2026-11-26: the programs don't exist yet, and each judge would need a mode
for the table); the words rendered from the structure alone (the families' own
sentences, as matching's waivers or the voltages' transients, would each need a
structure that only the table reads, and a slip would move the markdown); the
view parsing the markdown, as the approved mock did (its regular expressions
read a reason's words as structure); the structure's check deleted with
table.py, as the port's plan had it (what the view reads would be held by
nothing); a golden of each fixture's whole data (every change of a figure would
move it, as the tables' goldens did).

**A block's or variant's sign-off view is a page per process that lays out the
sign-off table's data and judges nothing: `name_<pdk>_signoff_view`, a manual
target, reads `name_<pdk>_signoff_data.binpb`, exposes its composable fragment
in its `fragment` output group with `--probe-group=<block>@<pdk>` (for
`name_<pdk>_info_view` and `//ledare/view/tabs:tab_view`), and for its layout
tab embeds the block's layout view as it is; what the page needs that the data
doesn't say, the data is made to say.** Its program (ledare/view/signoff)
decodes the `SignoffTable` and lays it out; it derives no verdict, reads no
structure out of words and holds no rule of one check family, and links no
judging crate (`//ledare/tests/turned_passives_test:views_judging_imports_test`
holds its action with no exemption). Of the layout it reads nothing: where the
block has one, the page carries `name_<pdk>_gds_view`'s fragment whole, and asks
it to highlight and for the form that it offers a page that embeds it
(layout_library.md, "A host page drives the layout view's focus through
`root._layoutView.focus(spec)` ...").

The user's decisions of 2026-11-26:

- a page per process, with no switch between processes, from a manual target;
- two tabs, "Lines" and "On the layout", switched as the layout view switches
  its modes;
- "On the layout" is the layout view, in Mask, on the left and the page's own
  list on the right, side by side at 728 px; picking an entry highlights it "by
  coordinate, net, device or group";
- "Table order | Attention first", as the verification view's "Spec order |
  Tightest first";
- a list of what the checks that pass left out, so that a passing line's
  omissions aren't hidden;
- no link to the verification view;
- the page waits for every report, the spec's too, and is built for a block that
  fails its checks ("The checks should be able to run even with bad blocks");
- its data is protobuf, with "no major complex logic in the view program; the
  protobuf signoff data should (be made to) have what this needs";
- in Rust, "following the same pattern as the other views (and sharing some code
  like the other views do)".

The user's decisions of 2026-11-27, on its first builds:

- no widget of another view's is drawn again: the share column is the shared
  strip's (specs.md, "In-cell strips of every view are drawn by the shared
  widget ..."), and what opens and closes does so as in the verification view,
  from settings that the two share ("I also miss animations ... share the
  animation settings CSS (timing and whatnot) between the spec page so they are
  consistent");
- the table's introduction isn't on the page ("too much of a wall of text"): the
  page has a short legend of its own, opened by a button in the bar beside the
  order toggle ("to save screen real estate. It is precious given this will live
  in a chat GUI"), and what isn't listed is said with what the passing checks
  left out — and, from 2026-12-04 (decision 27 of
  `proposals/done/pdk_packages.md`), the PDK's unimplemented entries
  (`ProcessTable.unimplemented`) under "Unchecked by the PDK" — in one closed
  panel below the table ("more topically coherent");
- its rows are the verification view's: the margin around the chevron, the group
  rows' text centred, an opened row's detail on the page's background, and the
  bar at a row's left edge on an open row always and on a closed one only while
  it has the focus; the bar runs unbroken from an open row into its detail, the
  rule between them starting right of it; the verification view's table took
  this table's column headings, group bands and rules in turn;
- the Worst column shows the worst item's share on every line, also where the
  figure is a least ("The view is technically correct, I don't find it confusing
  myself");
- "On the layout" lists the items that have a place and nothing else, with no
  switch to the findings alone ("The "Findings" view is not very useful because
  there are so many lines that just show nothing");
- in that list, what falls short comes before what passes ("I imagine that
  people reading this will generally not care about the conditions that pass").
  Of the two forms that the user offered, the list filtered twice with its empty
  groups left out, or the groups sorted by whether one fails with the passing
  hidden, the page has the first, which the user approved on the built page
  ("Looks good, please proceed").

The user's decisions of 2026-11-28, each proposed to them from the reviews of
the tab and agreed ("basically all of these sound worth doing"):

- the layout tab's list says where its shortfalls are accepted, as the Lines tab
  does ("2 fall short (all accepted)"): on its top line, and on a group's header
  only where the page's shortfalls aren't all alike in that (asked the same day,
  as every header repeated the top line where a page accepts them all);
- its closed section is named for what it holds, which is also the placed items
  held to no figure: "The rest" (the name is the page's, not the user's);
- a line's rating above that section's items is in the quiet ink, as a red "Not
  OK" stood above items that pass;
- where no placed item falls short, that and the findings with no place are one
  sentence;
- the embedded layout view gives the canvas the room of what the page already
  shows or that is mostly empty: its title badge, and its inspector's height
  beyond two lines or its content's;
- in "The rest", entries that read alike are one row with their number, as a
  check that compares each finger of a device gave thousands that read the same
  (3,971 of one line on one block, 77 rows folded);
- an item's places fold only where that hides two or more, with the control on a
  row of its own; a capped item says how many places its record has in all;
- the page's data holds what the page reads, and no more.

The page's own rules:

- **The folds:** a fold's code is ledare/view/common/js/fold.mjs and its timing
  and rules ledare/view/common/fold, which the verification view uses too.
- **The layout tab embeds and asks:** the layout view's fragment is in the page
  as its own target built it, hidden, and moves into the tab when the tab first
  shows. The page reaches it through its focus method, its `configure` method
  and its `ledare:focus` event alone (and `destroy`, when the page goes), draws
  nothing over it and changes nothing in it but the height that it fills and
  what `configure` offers a host: the title badge hidden, as the page's own bar
  names the block and the process, and the slim inspector, so that the canvas
  has the height that the inspector's two lines, or its content, don't need. No
  rule of the page's stylesheet reaches into it. A block with no layout has the
  Lines tab alone, and no switch.
- **An item's focus is its `Place`s, by their shape alone:** the devices, nets,
  points and boxes that its places give, each as given; a layer only where every
  place with nets names the same one; a place's cell, as an instance, only where
  the place gives nothing else; and of a place in a cell's own frame
  (`Place.frame`) its box alone, at every placement of that cell, since its nets
  are that cell's names and the layout view addresses the top cell's, where the
  name may be another net. The view's program builds it; it parses no name and
  knows no check. What the layout view answers that it couldn't show (`missing`)
  is said under the picked entry.
- **The layout tab's list:** every item whose places give the layout view
  something to show (a drawing's or a child's name alone doesn't), in two
  sections, each grouped by line in attention order, Rules before Guidelines, a
  line's first eight or all. First, open, the items that fall short, those that
  nothing accepts before those that the block accepts, with only the lines that
  have one; under them the lines whose findings have no place, named once, each
  with their number and a link to the line; then, closed, "The rest", the other
  placed items, those within their figures and those held to none, with their
  number, in the form of the Lines tab's closed panel; a line's rating above
  them is in the quiet ink, as none of them falls short. The list's top line
  counts the placed shortfalls and says how many of them the block accepts, in
  the Lines tab's words and by its function, of the placed items alone; a
  group's header of the first section counts its own, and says how many of those
  are accepted only where the page's placed shortfalls are mixed, some accepted
  and some not: then every header says it, so that none says less than is true,
  and where they are all accepted, or none, the top line has said it and the
  headers' ink (amber, red) still does. In "The rest", the entries of a group
  that read alike (the same name, quantity, context line and layer, both held to
  a figure or neither, and the same words of capped places and of variants'
  places: everything that an entry shows but its share and the tag that tells
  such entries apart by place; not the item's detail, which the list doesn't
  show) are one row with their number and the largest share among them; picking
  it lights them all, as one focus. It opens in place to its places, and not at
  all where it has one: the user asked on 2026-11-28 that a fold not open to
  rows that read the same, and the tab is of places, where entries at one place
  light the same thing whatever their shares, as the 576 readings of one
  resistance against its mirror image's, which differ in their numbers alone and
  opened were hundreds of rows that each picked the same; the Lines tab lists
  them, and the row opens its line at the entry whose share it shows. Where a
  fold has several places it opens to a row for each, with the tag that tells it
  apart, and where several entries are at one, their number and the largest
  share among them; such a row opens no further. Two entries are at one place
  where they focus the layout view on the same things, in any order. Its control
  counts what it opens to ("show 14 entries" where each entry has a place of its
  own, "show 5 places" where entries share them). Where a row's entries are at
  one place, the count's tip says so, and that the share is the largest where
  theirs differ; a fold of several places says only that its entries read alike.
  An item on the Lines tab shows itself at its fold's row, or at its place's,
  opening the fold. *Rejected:* a row for each distinct share of a fold at one
  place (74 rows for those 576, all of one pick: a wall of numbers on a tab of
  places). A group's first eight are rows, and its header says both where they
  differ ("3,971 items in 77 rows"). The first section doesn't fold: its entries
  are few, and each one matters. The fold is of what the page shows, by the
  entries' own words; it knows no check. Where items are placed and none falls
  short, the list says so in one sentence with the findings that have no place.
  A line with both kinds is in both sections. Which section an item is in is its
  own (`over`), not its line's rating: an accepted shortfall of a line that is
  OK is in the first, and what passes of a line that is Not OK in the second. No
  entry is one whose places give the layout view nothing to show; one whose
  places name what the layout doesn't have (a net on a layer that it doesn't
  filter, a cell that isn't placed) highlights nothing and says so; a deck's
  marker in a variant of a cell whose report lists no placement of it has no
  box, so it is no entry. An entry opens its line on the other tab, and an item
  there with a place shows itself on the layout, opening the closed section
  where it is in it. A pick is cleared as the layout view clears a host's focus,
  by Escape or by selecting in it, by closing the section or the folded row that
  holds it, and by showing its group's first eight again, where that hides it.
- **An item's places, three and how many more:** an item's box on the Lines tab
  shows its first three places, as the data orders them, and behind the page's
  "and N more" control the rest, closed again when another item is picked; an
  item with four or fewer reads whole, as a control that hid one place would be
  as wide as the place. The control is on a row of its own under the places, so
  that it stays where it is when the rest opens. Where the data says that an
  item's record has more places than it carries (`Item.places_in_all`), the box
  says so beside them ("the data carries only the first 100 of 1,234 places"),
  in words that can't be read as places hidden on the page, and the layout
  list's entry says how many it lights. Where a place is a deck's marker at the
  one listed placement of a variant of a cell (`Place.variant_cell`,
  `Place.variant`; "A report says what ran and what it left out, ..."), its
  words say so ("at one placement of CHILD's variant m90"), and one sentence
  under the item's places says how many of the boxes that it carries are such,
  and that a marker is at every placement of its variant, which may be placed
  elsewhere too (the data knows that a marker holds at every placement of its
  variant, and not whether the variant has another, so the doubt is the
  placements', not the marker's), with a short form of it in the layout list's
  entry ("1 of 3 boxes is at one placement of a cell's variant"): without them
  such a box read as the whole of a violation that a hierarchical run reports
  once for a variant placed several times. They count the places that the item
  carries, so they hold with the capped record's words above them. A statement
  of single cuts has a box for each cut and a failing deck rule up to a hundred
  (`RULE_PLACES`), which printed whole were the wall of text that the user asked
  the page not to be (above). The view's program words the places, the count and
  the control; the highlight on the layout takes every place, shown or not.
- **The page's data is what the page reads:** a field of the view's model that
  no template or script reads isn't written into the page, nor a value that is
  empty or its default; the program keeps them for itself. A page of thousands
  of items was a third lighter for it.
- **Attention first:** within a part, by rating (Not OK, Not followed,
  Unchecked, Unsupported, OK), then by the largest share among the line's items
  held to a figure, an infinite one first, the lines with no such item after,
  ties in table order. The view's program computes both orders; the page only
  switches.
- **One ratio, the share:** `Item.ratio`, how much of its figure an item uses,
  past 1 falling short, everywhere on the page. On a line whose figure is a
  least it is the inverse of the markdown table's ratio there. A line's worst
  item is the table's: where an item falls short, the largest share among those
  that do, and otherwise the largest share. The "+N" beside it counts the other
  items that the line's worst sentence names (`Worst.items`), which are at the
  table's ratio to two figures, not all at the share shown; its tip says so. A
  share is rounded as the table rounds its ratios (`ratio_parity_test` holds it
  to `words::ratio`), but that one past 1 that falls short keeps the digits that
  show it, and a very small one is written with an exponent.
- **The strip:** one scale for the whole page, 0 to 1.5, the limit at 1 in every
  row and in each item's row under it, so that shares line up down the page. A
  dot is an item held to a figure; it is in the failing ink where it falls short
  and nothing accepts it; dots past 1 that don't fall short are captioned, by
  what holds them where the data says it (what accepts the item, or the worst's
  tolerance naming it), and by their number alone otherwise. A line with no item
  held to a figure shows its first sentence.
- **An accepted bound** is marked on the strip where the data says that it is a
  share (`Item.bound` RATIO): at `at_most` as it is, with no conversion, once on
  the row's strip for each distinct bound, and on the item's own. A count, and a
  bound of a check that reads none, are never on the strip; a bound past the
  scale isn't drawn. The bound's words are the item's own in the data
  (`Item.bound_words`), in the item's box, the marks' tips and the tip of the
  chip that says what accepts the item, on both tabs; the page composes none,
  and looks none up in the acceptance's entries. It never compares an item's
  share with its bound, colours by it, or says that an item is within or beyond
  it: what accepts an item is what its test judged, and an accepted item's share
  may lie beyond its bound (the proto's `Bound`). The user asked for the data to
  say what a bound is a bound of, so that the page could mark it ("if you can
  fix this by making this data available I think that sounds like nice and worth
  doing", 2026-11-27).
- **The guideline deck's quiet outputs,** OK with nothing found, fold into one
  row, as in the mock that the user approved.
- **728 px:** the page is shown inline in a chat, and nothing of it scrolls
  sideways there.
- **Without JavaScript** the page is the table: each line's check, result, what
  checked it and rating, with the legend and the left-out list as closed
  disclosures; items and strips are the live page's.
- **The legend's words** are the page's short form of the table's introduction;
  `legend_intro_guard_test` fails when the introduction changes, so that the
  legend is read again.

What the data doesn't say yet, which the page leaves out rather than derives: a
line's lead sentence; what a line with no worst sentence is held to, whose "Held
to" is empty; whether an item past its figure is within tolerance, of any but
those at the worst ratio; and whether an item's name already says its quantity
(the item's box leaves the quantity out only where it is the name, or what
accepts it, whole). Nor the place of every finding: those of the sign-off report
of nothing that the check can name or place (the tap contacts' substrate, a
guard ring's metal, the MOS capacitors' where they are dummies that a cell draws
and no device of the circuit) give none (matching's and symmetry's findings, the
redundant cuts' statements, the decks' rules and the sign-off report's other
findings give theirs), so the layout tab counts them at its foot, and a child
cell's device shows as its instance and its net not at all, the layout view
addressing the top cell's alone, not the devices and the nets inside the blocks
that it places. *Rejected:* a view in Python (the other views are Rust, and
share their code); a view that parses the markdown table, as the mock did (its
regular expressions read a reason's words as structure); a switch between
processes on one page; verdicts or a family's rules in the view (a second place
for each family's rules, and its program would link the judges); the table's
introduction on the page, folded or not; a legend panel's own row above the
table; the markdown table's ratio on a line held to a least (two directions on
one page, where the strip needs one); a strip, a fold or a tip of the view's
own; a bound turned over for a line held to a least, or worded by the page (the
data gives it on the share's axis, and its words, so that no view knows a
family's direction); a mark for each item rather than for each distinct bound (a
line's items mostly share a few entries' bounds); an item's share compared with
its bound, in ink or in words (the test may judge another record of the item's
name); a layout drawn by the page (a second renderer of the layout, to keep like
the first); places read out of an item's name or a finding's words; an entry on
the layout tab for each finding with no place, or a switch between the findings
and the placed items (the user's, above: most entries showed nothing); one list
in which a line's passing items stand between its shortfalls and the next line's
(the user's, above), which sorting the lines by whether one fails would keep
within each failing line.

**The renderer discovers the tables' launchers by tag within the caller's target
patterns, builds their current reports before writing any table, and writes the
tables into a directory that it is given, new or empty, at each target's
package.** `//ledare/tables:render` builds the launchers (`ledare_table` in
ledare/tables/tables.bzl, tagged `ledare_table` and not `manual`, so that
`bazel build //...` builds each), each with its writer's default arguments and
report runfiles, then runs every one directly: one that fails stops none of the
others, and the renderer writes and lists the tables that rendered, names each
launcher that failed and exits non-zero. It defaults to `//...`; a project
target can set `--default-pattern`, which explicit patterns replace. The
`//blocks:tables` target configures this for this repository's example blocks,
whose areas (`//blocks:area_table`) a launcher of the same kind renders with
them. The successful build's events identify the launchers, including on cache
hits; no output directory is scanned for old reports. It builds them with
`--build_runfile_links` and runs them from bazel-bin (pdks_and_tools.md, "Bazel
builds no runfiles trees ..."). *Rejected:* a framework tool in `blocks` or
restricted to its package, a second list of blocks and variants to maintain, a
Bazel invocation per table, or writing some tables before discovering that
another report failed to build; stopping at the first launcher that fails (it
hid the others' failures); writing into the source tree (above); a directory
that holds files already (a table from another run would read as this one's).

**A line of the sign-off table is rated OK, Not OK, Not followed, Unchecked or
Unsupported, what Ledare can't check yet in the block, and says in a few words
what came of its check and what checked the block, its worst ratio to two
significant figures naming every item at it, and nothing that a run or a small
change moves; a line that the PDK can't support in the block isn't listed or
counted, nor has what is the chip's a line.** Its columns are "Check | Result |
What checked it", the check rated after its name, "DRC: OK", as the user decided
on 2026-10-30 (proposals/done/signoff.md, decision 9) and updated on 2026-11-22
for guidelines (proposals/done/exceptions_file.md, decisions 4 and 5): OK where
the check identified no issue; Not OK where a rule's check identified one, also
one that the block accepts in its exceptions file or that leaves the block
unfinished; Not followed where a guideline's check identified one (both declined
and undeclined, so that Not OK counts broken rules alone), including cuts its
parameters state remain single ("The redundant cuts hold every connection to two
cuts ..."), whose result says what it accepts and why (or fails where
undeclined); Unchecked where the block leaves the line unchecked, as it could
change: what its exceptions file's `unchecked` lists, the spec's tests that its
spec checks leave out (`unsimulated`; specs.md, "A target may leave its spec's
tests of Monte Carlo samples ..."), a block without a spec or without a layout,
and a guideline that only a limit of its spec can hold where the spec states
none ("A guideline of the PDK's that only a limit of the block's spec can hold
..."); and Unsupported where Ledare can't check the line yet in what the block
has, what it has no rules for yet: of the matching test, a matched group of
instances; of the symmetry check and the drops, a group of instances or parts,
which the block lists, of the symmetry check, alone ("A matched group that the
symmetry test doesn't compare fails it unless the block lists the group, ...").
A line that the PDK doesn't support checking in what the block has, a hazard
that the PDK answers unchecked, a line checked in part where no source gives a
figure for anything that it measured, and the report's own reason that a check
had nothing to read, which a passing test leaves only to the PDK's, is Unlisted,
which the table neither lists nor counts. Neither is Not OK. A hazard answered
unchecked until the step of proposals/done/signoff.md that builds its check, as
the PDKs' sign-off files allow, would be Ledare's gap, but its line would be
Unlisted with the PDK's, as an answer doesn't say whose reason it is: the first
hazard so answered needs a mark of whose reason it is (framework_feedback.md, "A
report's `unchecked` doesn't say whose reason it is"). The sign-off files'
convention doesn't say so, as an edit of either file, a comment too, reruns
every layout's sign-off, matching, resistor current, high-voltage wells', poly
and hot carrier report actions on its PDK. What is the chip's
(proposals/done/signoff.md, "What is the chip's") has no line: the table's
introduction says that it isn't listed, naming some of it, "the chip's checks,
as pads, ESD and the seal ring", and docs/writing_a_block.md, "Sign-off tables",
names it whole, "pads, ESD, I/O latch-up, the seal ring, fill and density, and
die corners, which no block's check settles". The introduction says what the
table is, the five ratings in a few words each, a ratio's direction and what
isn't listed, and points to that section: the table says what a reader needs to
read a row, and the guide holds the whole account, as the repository's owner
decided on 2026-11-28, when its one paragraph of some 300 words, grown a clause
at a time with the ratings and the kinds of line, read as the wall of text that
they had found the sign-off view's too ("too much of a wall of text",
2026-11-27). A device that the block chose, as the voltage divider's poly
resistor, for which GF180MCU gives no voltage, or the cdac's capacitors, isn't
an opt-out: the block has it for what it does, and the PDK or Ledare doesn't
support checking it, so its line is Unlisted or Unsupported. The user decided on
2026-10-31 (commit 78b1e0862), as more sign-off checks, some of them
PDK-specific, were added, not to list what the PDK doesn't support: "When I read
the signoff checks document for a GF180MCU block, there is very little value in
seeing that a check was not done because it can't be done because the PDK
doesn't support it"; and then to list Ledare's gaps: "maybe it would be useful
to list Ledare functionality gaps in the signoff docs too. That could be
something that a block author wants to know about. Showing them as unsupported
could be helpful". Ledare's gaps are kept in layout_coverage.md and
framework_feedback.md too, where the user tracks them ("Gaps in Ledare I think
are better kept in the docs I use to keep track of functionality gaps, such as
layout_coverage.md or framework_feedback.md"), and the table's introduction
names layout_coverage.md and says that the PDK's and the chip's checks aren't
listed, so that a reader doesn't take its lines for every check that sign-off
asks. Each part's heading counts the block's ratings first, in the user's order
— OK, Unchecked, Not OK in Rules, and OK, Unchecked, Not followed in Guidelines
— then the Unsupported lines after a semicolon, each only where a line is of it,
as the user asked on commit d9997a1c4 ("I would prefer if the ones with a count
of zero would not be listed"): "gf180mcuD rules: 11 OK, 1 Unchecked, 2 Not OK",
"gf180mcuD guidelines: 12 OK, 3 Not followed" and "sky130A guidelines: 12 OK; 3
Unsupported". No line of the chip's, as it is neither the block's gap nor
Ledare's, and the count after a semicolon, as commit d9997a1c4 had it, were
proposed with Commit 78b1e0862, for the user to confirm. `Slot::line`
(ledare/signoff/table/lines.rs) takes every line of `slots` and holds the
Unlisted ones apart, which the table neither lists nor counts, in one place, so
that the rule is one line of code and each check's rating stays what its tests
pin. A line checked in part, as the voltages with a quantity that no figure
holds, is rated on what was checked, and Unlisted where that is nothing, but
Unchecked where the block's BUILD.bazel leaves the rest out, as the Spec line of
a target that leaves its Monte Carlo or gradients unsimulated, which the
introduction's Unchecked says in brief and docs/writing_a_block.md, "Sign-off
tables", whole. The Symmetry line is the exception: where the block accepts what
the check didn't measure, a group or a rule, and no shortfall that it measured,
it is Unsupported ("A matched group that the symmetry test doesn't compare fails
it unless the block lists the group, ..."). A line unchecked through the block
and through the PDK or Ledare too is rated by whether the block could change it:
Unchecked, as the resistor currents of a spec that refuses DC states, which a DC
state would hold, though no figure holds its activities' currents; Unlisted, as
a hazard that the PDK answers unchecked, which the block's `unchecked` names
too. A line that the PDK and Ledare both leave unchecked is rated by which of
them would have to change for it to be checked: Unsupported where Ledare would,
whether or not the PDK would too; Unlisted where the PDK alone would. A failing
test's line, and a listing of a hazard that the PDK answers unchecked, are Not
OK (or Not followed in Guidelines) whatever else the line is, so listed. A check
with nothing at risk in the block, no matched group, no resistor, no well,
identifies no issue: OK. So does a check of the electromigration check's pool
where the block has none of what it holds, with a spec or without one ("No
MOSFET", "No poly"), as the MOS capacitors' gate area's "No MOSFET wired as a
capacitor": the check runs on every layout, and its line says that nothing is at
risk, what checked it the count that found so ("Circuit inventory: no MOSFET",
"Flattened layout: no poly"), not the hazard's source, whose figure held
nothing. A guideline that only a limit of the spec can hold has no line in a
block without what it is of ("A guideline of the PDK's that only a limit of the
block's spec can hold ..."), as no check of Ledare's runs there: its line would
rate a limit of what the block doesn't have. A placed block's shortfall that its
own block's test checks and lists is an issue of the parent's cell too: Not OK
(or Not followed in Guidelines). For every check that inherits shortfalls from
directly placed tested children (the guide's
[What a parent inherits from its children](../../writing_a_block.md#what-a-parent-inherits-from-its-children)
names them), the table names what the parent inherits per child with a
`Sentence.inherited` (`message Inherited`) sentence
(`Inherits from [<child>](<rel_link>) (<instances>), as its own sign-off judges it/them: <n> finding(s)`)—without
copying the child's reasons, rates the line by each inherited item's own basis
just as if the parent had listed it (`Not followed` for guidelines, `Not OK` for
rules), emits the inherited-shortfalls introduction note (`INHERITED_INTRO`)
whenever any line inherits, and surfaces an `Inherited` legend entry and
`inherited` item label in the sign-off view. Each process has a line for DRC,
LVS, matching, symmetry and the drops, for each hazard of its catalogue in the
catalogue's order, and for the spec, but those rated Unlisted, as a hazard that
the PDK answers unchecked is, unless the block lists it or its test fails, where
it is Not OK (or Not followed in Guidelines); a check's named by its key, the
drops' of their own as they are a check of their own ("The symmetry test reads
`symmetry` and `drops`, ..."). So no process is left without a line: DRC's, or,
of a block without a layout, the line that says so, and the spec's are never
Unlisted. What checked it: the decks with their options, a hazard's deck on its
own line, the figures' source and their kind where it isn't a rule's (model
validity, a guideline), and the DC states, the activities and the conditions
read. What came of it: a check that passed says so ("No violations", "Every rule
met", "None falls short"); a check that holds a figure gives its worst ratio and
the items at it, those that its test holds over their figures first (within the
analysis's tolerance, so that an item at its figure exactly comes after them),
each in natural order, M9 before M10, the first three and how many more where
there are more than four; where an item is over, the worst is the most of those
that are, and an item above its figure that meets it within that tolerance isn't
named beside them, so that a Not OK line names what falls short; where none is,
such an item at the worst says that it meets its figure within the tolerance of
the analysis that gave it (commit 180a69aa2); what the block lists, by why, each
item with the `at_most` that it accepts, a node and its cause where the block
lists that (step 7c), and, of every check, that listing it marks the block
unfinished where it does; what the check left out, and why (a layer that no
source limits, a quantity that the PDK gives no figure for, a hook that the spec
refuses, the supplies that the spec's tests state above the cap, and, since 8b,
what the PDK's answers say that DRC's decks as they run and the matching test's
rules leave out of its sources, `Signoff.left_out`, a sentence each, "Density
isn't checked: its rules are a die's, ..." on the DRC line, "MP.6 is held in
part: ..." on gf180mcuD's matching line, where a group was checked:
pdks_and_tools.md, "What a check leaves out of a PDK's sources is the PDK's
answer, ...", and, since 8b-4, the non-minimum size from each PDK's `matching`
answer, on a separate Matched pair size guideline line, with its source on
gf180mcuD and Ledare's rough estimate on sky130A: "A PDK's matched sizes are a
multiple of each device class's least L and W, ..."); a figure that is a least,
the tap contacts', as the worst value's ratio to it, below 1 where it falls
short and at 1 too ("Worst 1.1 of at least 3 %"), and a bound that the block
accepts of it in the same terms ("at least 0.89 of the figure"); and, for a
block without a layout, one line that its layout's checks don't apply. A passing
line gives no place, no worst item's value, state or condition, no count of what
was compared, and not the cell's name, whose content hash every change of the
circuit moves; a failing line gives its test's words, which do. So a change that
moves a ratio by less than its second figure leaves the table as it was, unless
the ratio sits at a rounding boundary, which a small change crosses, moving the
ratio and the items at it; two mirror images that round alike are both named,
whichever the solver puts ahead, and two that straddle a boundary are not, as
proposals/done/signoff.md's step 7c found of its mirror nodes. *Rejected:*

- the worst item alone, as the tests print it (which of two mirror images that
  round alike is worst is the solver's noise, so the file would change with a
  change of the bench or the simulator that moves neither);
- the worst over every item, over its figure or not (gf180mcuD's inverter's
  Voltages line, Not OK for its listed overshoot, named a forward bias at 1.07
  of Ledare's 0.1 V, which meets it within the transient's 7.4 mV, in place of
  the eight items that fall short: commit 180a69aa2);
- the worst item's value, place, state and condition (each moves with a change
  of the layout or the bench that leaves the ratio as it was);
- every item with its ratio (a table of each check's findings, which the test's
  outputs already hold, where decision 9 asks for a line per check);
- the drops on the symmetry line, as the proposal's abridged example has them
  (the drops are a check of their own, with an opt-out of their own, which the
  line would mix with the parasitics');
- an accepted issue rated OK (a reader would read the block's trade-off, or its
  unfinished state, as a pass), and an unchecked or unsupported line rated Not
  OK (the user: "unchecked should not result in a 'Not OK' rating");
- the PDK's lines listed, Unsupported, each process's heading counting them
  after a semicolon, "gf180mcuD: 13 OK, 1 Not OK; 8 Unsupported", as commit
  d9997a1c4 had it (the user saw "very little value" in them, and they grow with
  each check that one PDK answers and the other answers unchecked, a line in
  every table of that process);
- the PDK's lines listed, but not counted (the user asked "not list or count the
  unsupported checks at all");
- the PDK's lines in a section of their own at the end of each process (the same
  lines, moved: they are alike in every table of the process, and the PDK's
  sign-off file, `<pdk>_signoff.txtpb`, gives each hazard that it answers
  unchecked once, with why);
- Ledare's gaps unlisted too, as commit 78b1e0862 first had it (the user: "maybe
  it would be useful to list Ledare functionality gaps in the signoff docs too.
  That could be something that a block author wants to know about"), or kept in
  layout_coverage.md and framework_feedback.md alone, as the user said first;
- a line of the chip's, listed Unsupported, or rated and dropped, as commit
  78b1e0862 first had it (it is neither the block's gap nor Ledare's, and alike
  in every table, and the introduction names it, where a dropped line said it
  nowhere);
- one Unchecked for what the block leaves unchecked and what no block can check,
  as the table first had it (a reader judging the block couldn't tell an opt-out
  that the block could undo from what every block on the process shares, and the
  heading mixed their counts);
- a check of the pool's whose subject the block lacks rated Unlisted (a check
  that ran and found nothing at risk would read as one that the PDK or Ledare
  can't run), or Unchecked, as its opt-out read before (an opt-out that the
  block could undo, where nothing in it is at risk);
- a device that the block chose rated Unchecked, as the block could choose
  another (it isn't an opt-out: the block has the device for what it does, and
  the check that the PDK or Ledare lacks would lack it in any block that has
  one);
- "Unimplemented" for what isn't the block's (it would say that Ledare will
  build what the PDK doesn't publish, where what it doesn't publish is no check
  of Ledare's to build: Ledare estimates it apart, and never presents a figure
  that it chose as the PDK's, decisions.md);
- every rating with its count, a 0 too, so that every heading reads alike, as
  the heading first had it, which the user changed;
- what checked it before the result, as the proposal first had it (the result
  matters more to the table's reader);
- the introduction as the table's whole account, each rating with every case of
  it, the headings' counts and what a partial check is rated (above every table,
  a wall of text that the owner had shortened on 2026-11-28; the guide holds the
  account, which a reader looks up once).

**The spec's line names what its results rest on that the PDK doesn't publish,
after its rating, in the words of how far to trust it, "Spec: OK, with Ledare's
estimated resistor mismatch", and what the block declines or gives its own
figure for, "without Ledare's estimated resistor mismatch", "with the block's
own resistor mismatch, in place of Ledare's estimate"; and in its result what
each varies, by how much, from what, why and in which tests, and the block's
reason (proposals/done/estimates.md, "The sign-off table").** It reads the
spec's reports' `chosen` before and after layout (specs.md, "A spec check's
report names the mismatches of Ledare's choosing ..."): each of Ledare's
estimates, and each mismatch that Ledare reads from the PDK's documented
matching, "with the `mim` mismatch that Ledare reads from the PDK's documented
matching", as the CDAC's on gf180mcuD; and the reasons from the block's
exceptions file, which the reports don't carry (its extraction's file of every
estimate on the process, `--estimates`), as an opt-out's reason reaches its
line. Each figure that the block gives is a clause of its own after the rating,
after a semicolon, so that "in place of" names that one alone. Its rating is the
spec's, as against the PDK's own figures (proposals/done/estimates.md, decision
4), so that a reader of one line sees that it isn't the foundry's sign-off, and
the heading's counts stay the ratings'; a line that a decline or an override
fails, as nothing rests on it, says after its rating what it would have rested
on all the same. Then, said of the run that it is of, what each run's netlist
rests on or leaves out, as the spec check records it (`SpecReport.resting`,
ledare/spec/dut/block.py, `record_resting`): after layout, where the extraction
counts transistors whose nrd or nrs differs from the wide-contact reading alone,
as its netlist marks, "with Ledare's rough estimate of the diffusion's
resistance where a source's or a drain's contacts don't span its width, in 6 of
its 6 transistors, adding at most 4.0 mΩ a terminal", or "in its transistor" of
one: the extraction's nrs and nrd, which combine BSIM4's two geometry forms by a
model of Ledare's measured against no figure, with the PDK's rsh ("A
transistor's nrs and nrd are Ledare's estimate in BSIM4's geometry forms, ..."),
and the most that the estimate adds to a terminal beyond that reading, as the
mark gives it, to two significant figures in mΩ or Ω; nothing where each
transistor's squares are the reading's; and before layout, of one with
transistors on a PDK whose models have the stress of the diffusion's length, as
its descriptor says (`Simulation.diffusion_stress`), "without the PDK's stress
from the diffusion's length", which a schematic's netlist leaves out
(ledare/toolbox/ngspice/docs/decisions.md, "A schematic's netlist gives its
MOSFETs no sa or sb, ..."), so that a reader who compares the results before and
after layout on sky130A isn't surprised by the few percent that it moves: "Spec:
OK, before layout, without the PDK's stress from the diffusion's length; after
layout, with Ledare's rough estimate of the diffusion's resistance where a
source's or a drain's contacts don't span its width, in 6 of its 6 transistors,
adding at most 4.0 mΩ a terminal". Where Ledare estimates the stress, on
gf180mcuD (pdks_and_tools.md, "gf180mcuD's diffusion's stress is Ledare's rough
estimate, ..."), it is an estimate's, so after layout, of one with transistors,
"with Ledare's rough estimate of the diffusion's stress, from SKY130's
coefficients", or what the block declines or gives in its place, "without
Ledare's roughly estimated diffusion's stress", "with the block's own
diffusion's stress, 0.5 times the coefficients, in place of Ledare's estimate",
and before layout "without Ledare's rough estimate of the diffusion's stress",
which a schematic's netlist leaves out too, but where the block declines it. A
run's words follow its heading once, joined by "and": "after layout, with
Ledare's rough estimate of the diffusion's resistance ..., adding at most 55 mΩ
a terminal and with Ledare's rough estimate of the diffusion's stress, from
SKY130's coefficients". On sky130A the stress after layout is the PDK's own
model, and each finger's sa and sb, as the nrs and nrd counted to the nearest
contact before, a reading of the drawn layout, as the extraction's others are,
so neither has words; the spreading along a stretch that no contact reaches,
through the diffusion's depth, is no reading but a model, so it has, where it
moves a transistor's squares. Neither is against a figure, so the heading counts
neither. *Rejected:* the words without the estimate's size, on every block with
transistors, as first built, or only where some transistor's squares differ from
the reading (every contacted side of today's layouts differs, so neither tells a
block whose terminals the estimate adds 3 mΩ from one that it adds 0.5 Ω); the
words only above a bound in ohms (a bound of Ledare's choosing would decide for
the reader what resistance matters, and at 1 Ω today's layouts would name it on
none, so no reader would see it); the words only where a figure moves against a
second run after layout on the wide-contact reading (it would double the
simulations after layout, for what the size lets a reader judge); the words in
the result alone (a reader who scans the ratings wouldn't see them); a rating of
its own (a result that rests on an estimate is held as any other); the nrs and
nrd as an estimate of <pdk>\_estimates.txtpb, which a block could decline (the
extraction's program would read the blocks' listings, and declined, the nrs and
nrd would fall back on a reading that counts a corner contact as a column); the
stress before layout unsaid (a reader comparing the two would see a shift that
nothing names).

**A line whose check holds one of Ledare's estimates of a check's figure is
listed and rated by its check against the estimate, "Well bias: OK, against
Ledare's rough estimate", or, of a part of the line, "Voltages: gate and
channel: Not OK, V_GB against Ledare's rough estimate", what checked it the
estimate, its basis's kind and source and why the PDK has none; declined, it is
Unchecked, with the block's reason; overridden, it is rated against the block's
own figure, "against the block's own figure, in place of Ledare's estimate",
with both figures and the reason; and each process's heading counts the lines
against Ledare's estimates within OK, Not OK and Not followed
(proposals/done/estimates.md, "The sign-off table").** A hazard that the PDK
answers unchecked and Ledare estimates is no longer Unlisted, as the table fills
the catalogue from the estimates as the checks' programs do (pdks_and_tools.md,
"A check's figure that the PDK leaves out is filled from Ledare's estimate
..."), and its line reads the report's `estimated` and each item's `estimate`,
and judges what the block takes of each estimate as its test does, the reasons
and figures from the block's BUILD.bazel. The electromigration line names the
part of its limits that each estimate gives, a column, "Electromigration: OK,
the 125 °C limits against Ledare's rough estimate", or a layer's figure,
"`contact` against Ledare's rough estimate"; a decline of a layer's figure
leaves that layer unchecked, the line Unchecked, and one of a column that the
pool's planning reads leaves the use uncovered, whose error fails the line, as
the test's does. A line that an estimate held nothing of, as the well bias of a
block of capacitors alone, is rated as one with nothing at risk, OK, and isn't
counted against the estimate. A Not OK or Not followed line is rated and counted
against an estimate only where an item that it held falls short: one that is Not
OK (or Not followed) for the PDK's figures or Ledare's own rules alone, its
estimate's items meeting it, is rated plainly Not OK (or Not followed), and its
result says what the estimate held, "...; every group that it holds meets it"
(the coordinator's call on commit e63b4af53). The heading counts "sky130A rules:
15 OK (2 against Ledare's estimates), 2 Not OK (1 against Ledare's estimate)"
and "gf180mcuD guidelines: 12 OK, 3 Not followed (1 against Ledare's estimate)",
the ratings' counts unchanged, and the introduction says, where a line is
against an estimate, that such a line is held to a figure that the PDK doesn't
publish, which Ledare chose, and isn't the foundry's sign-off. *Rejected:* a
rating of its own, "OK (estimated)" (a shortfall against an estimate is a
shortfall, decision 4, and the words after the rating say what it rests on, as
the spec line's do); a Not OK or Not followed line against every estimate that
its check held (a group's missing dummies would read as the estimate's
shortfall); the lines against estimates counted apart, after a semicolon, as the
Unsupported ones are (they are the block's OK, Not OK and Not followed, whose
counts a reader adds); the spec lines that rest on a mismatch estimate counted
too (their words are of a model's data, which every Monte Carlo result of the
PDK rests on, and the count is of check figures held to a figure that the PDK
doesn't publish).

**The voltage check has independent supply, gate and channel, junction, passive
and block-owned transient rows, under the single `voltages` key.**
`Voltages: supply` holds the use's highest supply against each class;
`Voltages: gate and channel` holds V_GS, V_GD, V_GB and V_DS at the DC states
and over the activities; `Voltages: junctions` holds forward and reverse V_SB
and V_DB, and a diode's V_AC, with the block's marked and ringed statements and
its accepted kicked nodes. `Voltages: passives` holds resistors' and capacitors'
V_AB, including GF180MCU's MIM voltage from 6.2(c): a passive has no gate or
channel. Only activity findings held by a block's own transient figure move to
`Voltages: transients`; a quantity row can therefore be empty where every
finding belongs there. Each row names its own figures' source, kind, estimates,
findings and accepted entries, with their reasons. The measurement records each
finding's PDK sources from its figures, using a figure's own source where it
differs from the hazard's default; estimates keep their own sources separately.
A row reads only its findings' sources, never the report's combined summary. An
estimate error retains its estimate, class/polarity and quantity and fails only
the rows that use them; metadata for unheld estimates is kept even when
measurement cannot run. Only whole-check failures, such as an unusable
simulation pool, are shared across applicable rows. A stale accepted entry
beside an opt-out also fails only its quantity's row. Overrides name only the
class figures that they replace on a row; another class using the original
estimate still rests on it and is counted against it. DC states, activities and
refusal notes name only the evidence that a row can hold: Transients carries no
DC-state label or refusal. A stated forward-biased junction is said marked and
ringed, never described as meeting its figure within simulation tolerance.
Listing validation and node coverage remain whole, so a node accepted on two
rows is not stale on either. A whole-check opt-out makes every applicable row
Unchecked with its reason; the circuit inventory determines the rows where no
measurement ran. Empty rows are Unlisted, dropped by `lines` with the other
absent lines. Headings count rows, including each row against an estimate.
*Rejected:* a mixed voltage line (one rating hides which quantity falls short);
new check keys (would change blocks' listings); passive voltage on the gate row
(misnames what was checked); rating a node's entry separately on each row (loses
the whole check's coverage and staleness rules); parsing joined source or error
text (its punctuation cannot identify which quantities and classes a source or
error belongs to).

**The Voltages: transients row rates the items held by the block's own figure
for a class, says what it holds with the figure and reason, and counts once in
its process's heading where its rating rests on it.** The row reads "Voltages:
transients: OK, transients against the block's own figure", or Not OK where an
item falls short of that figure. Its result names the items, their peak ratio to
the DC figure, their longest time past it, the class's allowed peak and duty
cycle, and why the block gives them, from its exceptions file. What checked it
names the DC figures' source and kind and the block's own figure in their place.
A forward-bias shortfall belongs to Junctions and does not change this row's
rating. An estimate held by both rows counts on each where its rating rests on
it, as any estimate's figure does. The introduction says that the block's peak
and time are its judgment, not the foundry's or the PDK's figure. *Rejected:*
leaving the row uncounted (a reader cannot see that the block's claim permits
the pass); counting overrides of estimates as block-owned transient figures
(they are a different choice); a rating of its own (the figure holds the items
as any figure does).

**A guideline of the PDK's that only a limit of the block's spec can hold, as
what it is for is what the block's use requires, has a line in the Guidelines
part of every block with a layout that has what the guideline is of: OK where
its spec states a limit that holds it, as `expect`'s `holds` says, never by its
label, naming it, and the limit is met wherever it holds, evaluated without an
error of its test; Not followed where that limit falls short, its test errs or
the spec states `holds` at only some of its evaluations; and Unchecked where the
spec states none, its result saying what it could state, where a stage doesn't
evaluate it, or where the block has no spec, leaves the tests that would state
one unsimulated, or declines the estimate of Ledare's that the limit rests on
(proposals/done/pdk_rules.md, G28).** Unchecked, not Not OK, as the block could
state one, as "A line of the sign-off table is rated ..." rates what the block
leaves unchecked, and as the user decided that "unchecked should not result in a
'Not OK' rating". The line rates what the spec states, as its reports before and
after layout record it, and checks nothing of the layout's geometry. The PDK's
sign-off file names each guideline, `spec_held_guidelines`, with its title, its
source, its ledger entry and the ledger's purposes, which the line names, and
what holds it, `SpecHeldGuideline.holds`, of Ledare's kinds, `Holds`
(holds.proto), which a spec states and Ledare's code reads, so that the code
names no PDK; a PDK whose sources give none, as sky130A's don't, has no line of
them. The table tells which blocks a guideline is of from the circuit that the
layout drew, `name_<pdk>_circuit.binpb`, which its arguments give it as
`circuit`: a block without a layout has no line of them, as its Layout line says
that the checks of a layout don't apply. The spec says which of its limits holds
a guideline with the limit, from Ledare's kinds, as the voltage divider's spec
does, `holds = "RESISTOR_SIZE"`:

```python
at_most(
    3 * sigma(dividers.voltages["out"] / condition().vdd) / target,
    r().max_ratio_3sigma,
    label = "ratio_3sigma",
    holds = "RESISTOR_SIZE",
)
```

as only the spec knows what its quantities depend on. Its measurements record it
(`Measurement.holds`), by which the table finds the limit, never by its label,
which keeps naming what the limit measures, as `ratio_3sigma` does, or its cost,
as the power switch's `drop_budget` does (specs.md, "A block's costs are found
by their labels"), which states `holds = "SUPPLY_WIRING"` too, so that both
guidelines read alike. The core refuses a kind on a value that can't hold it,
where the spec knows what the value is, so that the table trusts what a report
records, and the checker refuses it before the run, each by one rule of the
value's kind in one wording (`bounds::arithmetic::holds`; specs.md, "A
statistic's arithmetic is defined once, ..."); the core alone refuses what only
a value shows, on a drop stated from the load's side, which would pass any upper
bound however large (the writer states a drop positive, from the supply's side,
its port above the load's); and on a limit without an upper bound (`at_least`).
A spread is never negative, as `sigma` isn't and its arithmetic refuses whatever
would negate it, a negation or a negative number or quantity that scales,
multiplies or divides it, as by a negative target (the writer takes `abs`;
specs.md, "An expression of a Monte Carlo statistic is the estimate's
arithmetic, ..."), so no spread that holds a guideline is checked for a sign. A
drop's sign is its value's, and one below zero by no more than the simulator's
noise, twice ngspice's vntol in a difference of two nodes, 2 uV (tolerances.py's
`VNTOL`, the default, as no deck without a gradient sets it), is a drop of zero,
as a solver may give one at -1e-7 V: only one further below is refused. The
guideline is held by the limit's upper bound, of `at_most`, `between` or the
`within` helpers, as a budget's; a lower bound is the spec's own. A limit holds
a guideline only where its spec states `holds` at every one of its evaluations,
before and after layout and at every condition: one that states it at only some
fails the line, saying when, as one stage's or condition's statement would
otherwise cover another's pass. The table holds a limit's tests complete at
every stage at which it holds, as the spec's test holds them: an error of one, a
test that raised or made no expectation at a condition, fails the line, where a
pass at another stage or condition would hide it, and a stage that doesn't
evaluate the limit, with no error, leaves the line Unchecked. Each kind:

- `RESISTOR_SIZE`, of GF180MCU's 5.4 item 4, "For better resistor accuracy, it
  is better to use wider and longer resistors": in a block with a resistor, at
  any level, a limit that says it holds `RESISTOR_SIZE`, by which the spec says
  that the spread that it bounds is the one that its resistors' mismatch gives
  what its use requires, as the voltage divider's ratio, whose bound is a
  standard deviation's and whose test's samples vary a class of its resistors:
  those that the reports' `chosen` names where Ledare deals the class's
  mismatch, and every Monte Carlo test where the PDK's models draw it (the
  descriptor's `mismatch_cells`). A resistor's spread falls as its area grows,
  so such a limit prices a resistor's size, where a search would otherwise take
  the least. The core refuses it on what isn't a spread's bound
  (`Estimate.spread`, which `sigma` sets and its scalings keep), a mean, a
  shifted statistic or a plain value, so that a mean never reaches a report so,
  and the table carries no quantiles of the statistics. Samples that vary a
  resistor don't show that a statistic of them bounds its accuracy, as the
  Miller OTA's offset, whose zero-nulling resistor carries no DC current, so a
  statistic that doesn't state it holds nothing, and the line says what the spec
  could state. The line names what the limit rests on that the PDK doesn't
  publish, after its rating, as the spec line does ("with Ledare's estimated
  resistor mismatch"). A class that no Monte Carlo test's samples vary is
  unheld, as in a spec without such tests, the RC low-pass's, whose reports'
  `chosen` names no estimate that no test deals. Every resistor class of both
  PDKs has a mismatch, the models' or Ledare's estimate, so a spec can state a
  limit of each.
- `SUPPLY_WIRING`, of GF180MCU's 5.3 item 7, "Use top-metal as power supply,
  ground, and bus signal and global interconnect since it has the lowest
  resistivity": in a block with a port of supply or ground, a limit after layout
  that says it holds `SUPPLY_WIRING`, on the drop that the use's current makes
  from port to port, which the extraction's resistance of every net adds to, as
  the power switch's `drop_budget`. A target at `pex = "capacitance_only"`
  simulates no such resistance, so the line is Unchecked there (specs.md, "`pex`
  states how much of the extracted wiring ..."). The core refuses it on a value
  in another unit than V, a sanity check of the unit alone: that the value is a
  drop of a supply or ground at the use's current, its wiring included, is the
  writer's assertion. That a limit holds after layout is the table's to read, as
  one test states it before and after. The electromigration check holds the same
  wires' currents on its own line, and a bus's and global wiring are the chip's.
  A spec states such a drop only from port to port today, as of a supply that a
  block passes on; no bench measures a drop within a net's wiring, from a port
  to the devices, and a form of spec for it is no part of this step, so most
  blocks' lines are Unchecked, saying so.

*Rejected:* - Not OK where the spec states no limit (the user, above); - the
role carried by a label, `resistor_spread` and `drop_budget`, as commit
e96b4a7c0 built it, the core refusing the first on what isn't a spread (no block
writer would know or remember to name a mismatch statistic so, a role's name in
place of the quantity's, which displaced the name that described the
measurement, `ratio_3sigma`; the user, rejecting it); a field of the spec's
report that names the limits (the spec would state the role apart from the
limit, where the core records it with each measurement); - of 5.3 item 7, any
limit after layout, as the extraction gives every net its resistance (every
block's line would be OK, holding a supply's wiring no more than any wire's),
the symmetry test's drops (a matched group's equal drops, a check of the layout,
not of a supply's), and a check of the layers that the supplies run on (a check
of geometry, and the top metal's use is mostly the chip's); - of 5.4 item 4,
every Monte Carlo limit of a block with a resistor, whatever its samples vary (a
test whose samples leave the resistors at nominal holds nothing of them, and one
that varies them may bound what they don't move, as the Miller OTA's offset,
which this step first rated OK, until its review), a mean that states it (it
bounds no spread), the table telling a spread's bound from a mean's by its ratio
to its estimate, the chi-square's of its samples (a heuristic, which would put
scipy's quantiles in the table, where the spec knows the kind when the block
states it), and a least width and length of Ledare's (a check of geometry, on a
figure that the use's accuracy sets, not a source); - the guidelines in the
table's code (a PDK's data in Ledare's Python, pdks_and_tools.md, "Ledare's
Python names no PDK"), in the rules index (read by its test alone,
proposals/done/pdk_rules.md, "Where the answers live") or as a hazard of
`Signoff` (a hazard is a check's, answered by its figures, a deck or as
unchecked on every PDK, where these are no check's, and a PDK without them would
answer unchecked a hazard that its sources don't have); - the kinds as a PDK's
own, in its sign-off file (a spec, block code, states them, and names no PDK); -
the block's resistors and ports from a check's report (none lists every device
and port whatever the spec declares, the resistor currents' only at DC states,
and a field of the sign-off report would rerun every layout's sign-off action to
carry what the circuit has).

**A layout's gaps held equal have a line of the sign-off table, "Gaps held
equal", in Rules beside Symmetry: OK where each stated set's gaps are drawn
equal, Not OK where a set's widths differ, and Unlisted where no cell states
one.** The statement is the layout's (`alike`; routing.md, "Gaps held equal are
a statement by the rows' names, ..."), which Stick's expansion states for each
set of gaps that a diagram's symmetry statements keep each other's images.
`finish` records each with its gaps' widths (cell.proto's `gaps_alike`), and the
sign-off report reads them from every cell of the block with its instance path
(`stated_gaps_alike`). A gap's width is measured: between its two rows'
envelopes as the rows finally stand in the cell, placed again where the lowering
put them, not the statement's or the solve's value, so that the line checks what
the placement drew. The line lists each set's gaps, their width and its reason,
the cell's path before them, the sets of one cell and reason together, and what
checked it says that the drawing step states it for the gaps that a stick
diagram's symmetry statements keep each other's images. *Rejected:* no line
(what the lowering held would be read nowhere that its result is); the solve's
widths (the line would check nothing that the solve didn't say); a part of the
Symmetry line (the symmetry check reads the extracted netlist's parasitics, not
the rows' places); a Guidelines line (no PDK asks for it).

**A parent's sign-off lists each placement of a block whose fill gave way to its
metal, in a line of Rules after "Gaps held equal", "Fill under the parent's
metal": OK where any did, and Unlisted where none did.** The fill action counts
what it left out of each placement by fill layer (layout_library.md, "A layout's
fill action writes what it removed of each placement's fill, ..."), and the
sign-off's report action copies each placement that gave something up into the
report (`SignoffReport.removed_fill`): its path from the top, its block's cell
and its count on each layer. The line says how many placements gave way and
lists each as "X1 (rc), 6 squares on m5", an item of each layer with the
placement's path as its place, the count its value and, in its detail, the count
and the block's cell, which the sign-off view shows of an item that nothing
holds in place of its value, so that a reader of a parent sees which of its
placements hold less than their block's fill, whose results the block's own
sign-off gives with its whole fill. It is OK because the fill gives way by its
rule (proposals/done/fill_under_parents.md), and DRC and the extraction check
what the layout holds after it. *Rejected:* no line (two placements of one block
would differ in fill with nothing saying so); a line rated Not OK or Not
followed (a parent's metal over a block is the rule's case, not a fault); the
counts in the Spec line (the fill isn't the spec's); the counts by layout alone
(a reader can't tell which placement holds less); a line in every table (a
layout that places no block, or whose blocks' fill gave nothing up, would carry
a line that says nothing).

**A layout whose top cell's fill is mirrored across its drawn box's middle row,
or in strips about their frames' axis heights, has an ungraded `Note` line of
Rules after "Fill under the parent's metal", "Fill mirrored across the middle":
`Note` where the top cell's fill is mirrored top to bottom (left out of the
Rules heading's counts), and Unlisted where it isn't.** A separate counting
action (`LedareFillMirrored`, `<layout>_fill_mirrored.binpb`; layout_library.md,
"`Cell.top_to_bottom` asks for fill mirrored across the drawn box's middle row
...") compares the top cell's own fill polygons (excluding placed children's
fill) against mirroring across the axis alone, leaving `LedareFill` and the
filled GDS untouched. When the comparison's generator starts and exits with a
non-zero exit code (not killed by a signal), genuinely writes no output GDS
(`try_exists` returning `Ok(false)`), or writes an invalid fill GDS, or the
axis-only mirrored fill refuses the layout, `LedareFillMirrored` still exits 0
and records the top cell's actual counts beside a fixed, deterministic
`comparison_error` sentence (printing tool logs and any workdir cleanup error to
stderr, with no paths, timestamps, PIDs or log text in the record), so neither
`LedareSignoff` nor `<block>_<pdk>_drc` (which reads `SignoffReport` in its
runfiles) is blocked by a comparison failure; setup, missing-tool,
signalled-tool, unreadable-output, input, tech-file and I/O faults stay fatal
and can still block a flagged layout's DRC test through its report (while
leaving the filled GDS untouched). The sign-off report action copies the counts
(and any `comparison_error`) into `SignoffReport.mirrored_fill` only when
`across_middle` is true (so unflagged layouts' sign-off reports keep identical
bytes), and `fill_mirrored_line` (ledare/signoff/table/fill.rs,
`Family::FILL_MIRRORED`, key `"fill_mirrored"`) formats the top cell's own
totals and every fill layer where either run placed squares — for example
`"72 squares of the top cell's own fill mirrored across the middle, against 78 across the axis alone: 44 on m4 (against 46) and 28 on m5 (against 32)"`,
`"0 squares of the top cell's own fill mirrored across the middle, against 0 across the axis alone"`
when both runs place none, or
`"the top cell's own fill mirrored across the middle: 72 squares; the count with the fill mirrored across its axis alone couldn't be made: <why>"`
when the comparison run failed — so a reviewer sees immediately if the flag
wiped out the top cell's fill (as on the OTA on `sky130A`, 0 against 18) or if
the comparison count failed. Of a layout of several frames whose strips are
mirrored top to bottom (`Cell.strips`; layout_library.md, "A cell of a layout of
several frames lists its frames' strips, ..."), the action compares the top
cell's own squares as drawn against a complete fill with every one of its
strips' mirrors top to bottom dropped, their mirrors left to right kept and its
placed children's plans unchanged, and records the frames whose strips are so
mirrored, left to right (`FillMirrored.frames`, copied to
`MirroredFill.frames`); the line keeps its key, its title and its place, and
names them, as
`"42 squares of the top cell's own fill with the strips of the frames input and output mirrored top to bottom, against 48 with no strip mirrored top to bottom: 40 on m4 (against 46) and 2 on m5 (against 2)"`,
or, where the count failed,
`"the top cell's own fill with the strip of the frame input mirrored top to bottom: 40 squares; the count with no strip mirrored top to bottom couldn't be made: <why>"`,
with its own "checked by" naming `Cell.strips`. A layout of one frame names no
frame, so its record, its report and its line stay the same, to the byte.
Because the line judges no rule or threshold, rating it `OK` ("no issue found")
and counting it in the Rules pass tally would make a wiped-out fill look like a
passed rule; therefore `Rating::NOTE` (`signoff_table.proto`, rendered as
`"Note"` in the markdown table and in muted `.rate.quiet` ink in the sign-off
view, with a conditional `NOTE_INTRO` paragraph in Markdown and a Rust-rendered
Legend entry in `html.rs` emitted only when `model.has_notes` is true so
unflagged HTML pages stay byte-identical) models ungraded observations that
`heading::summary` leaves out of `Part.summary` and `Part.counts`. The
neighbouring line "Fill under the parent's metal" (`fill_removed_line`) predates
`Rating::NOTE` and remains `OK` per its own decision above; moving it to `Note`
is a separate choice. *Rejected:* rating "Fill mirrored across the middle" `OK`
(turns a 0-against-18 measurement into a passed rule and inflates the Rules `OK`
tally); adding a separate `Notes` part / `Basis` (splits a layout fill note away
from the Rules fill context and requires every table consumer to learn a third
`Basis`); omitting flagged layouts where both runs place 0 squares (the reviewer
couldn't tell that the top cell had `across_middle` set); omitting the
top-cell-only qualifier (a flagged parent with 0 own squares can still hold many
squares in its placed children, and an unflagged parent with a flagged child has
no line); listing only layers where the two counts differ (hides unchanged fill
layers that confirm fill survived); making comparison-run failures fatal in
`LedareFillMirrored` (blocks `LedareSignoff` and `<block>_<pdk>_drc`, violating
the rule that a measurement must never block a check); embedding a live
`x-if="hasNotes"` template and JS flag in every sign-off HTML page (changes
unflagged pages' bytes); a line of its own for a layout of several frames (two
lines of one count, one of them always Unlisted); renaming
`FillMirrored.across_middle` and its counts' fields for strips (they now read as
mirrored top to bottom and as drawn, and every record and reader would move for
a word).

## The tap distance

**The tap distance is the furthest point's: each point of a transistor's
diffusion to the nearest contact of a tap of its region, Euclidean, around
n-wells, held to the least that the PDK's rules allow at its space to an
n-well.** ledare/layout/rows/taps/taps.rs measures it, the module that the rows
call as they place taps (rows.md, "A row's taps hold it within its devices' tap
distance ...") and the sign-off check holds a finished cell to, so that both
hold one rule (proposals/done/signoff.md, "Latch-up: the tap distance by its
context"):

- From each point, the furthest, as GF180MCU's LU.3 and LU.4 bound "every point
  of the boundary", which its deck's DF.13 and DF.14 don't (they keep a
  diffusion that touches its taps grown by the distance, so a long run with one
  end near its tap passes). Every point of the diffusion, its inside too, which
  taps around it leave further than its boundary.
- To the nearest contact of a tap of its region: an n-well's own taps for
  diffusion in it, the union of the n-well shapes that touch, or the
  substrate's, outside every well, for diffusion there, whatever their nets, as
  a region is one conductor; a tap, `tap` under `pplus` outside wells or under
  `nplus` in one. Euclidean, where Magic grows a tap by squares, from its
  contacts, where DF.13 and LU name the tap's space.
- Around n-wells: the shortest path that enters no well, or leaves none of its
  own, as Magic grows its taps (`and-not nwell`) and the rows take only taps
  that no well separates, where DF.14 grows a tap through a well; wells that
  touch are one, the edge that they share inside them. A shortest path bends
  only at the corners of the wells' outline that jut into its region, the
  union's convex corners for a path around it, its concave ones for a path in
  it, so a point's distance is the least of a straight one to a contact that it
  sees and of one to such a corner that it sees plus that corner's own, which
  Dijkstra's algorithm gives each corner once.
- The furthest point by branch and bound: a square of the diffusion is no
  further than its middle's distance and half its diagonal, nor than the least,
  over the targets that the whole diffusion sees, of a target's distance from
  the square's furthest corner (a distance to a rectangle, or to a point and on,
  is convex); squares that can't hold a point further than the furthest found,
  by more than 5 nm, a grid step, are dropped, the others halved. The figure is
  the most that a dropped square could hold: no point is further, and the
  furthest is within 5 nm of it.

So the reading is Ledare's conservative one, the same on every PDK. A row takes
a few milliseconds, so the rows call it each time they are placed. The corners'
bound is what makes it so: along a row's far edge, between a tap row's contacts,
lie a hundred points about as far, and the half diagonal keeps each square
around them until it is a few nanometres wide, where a corner's distance, nearly
flat along the edge, drops it at a few hundred; with the half diagonal alone and
a 1 nm tolerance, a layout of the current DAC's took the rows seconds, and
framework tests that draw many timed out. *Rejected:* the probe's geodesic on a
0.1 um raster of the cell (it over-reads by up to 2.75 % and a pixel, and its
millions of pixels would take the rows seconds each time they are placed); the
nearest point, as the deck codes DF.13 and DF.14 (a long run with one end near
its tap passes); the rows' own measure, from the middle of a tap row to a row's
far edge (it reads more than the furthest point's distance where taps stand on
both sides, and measures no tap that isn't a row); a grid of points with the
distance's change bounded between them (a fine one for a grid step's precision
is millions of points a layout, where the search evaluates a few thousand); the
boundary alone, LU's words (taps around a diffusion leave its inside further,
which no reading of latch-up allows); a figure of a point found, below the
furthest by up to the tolerance (the rows and the check would hold a layout to
less than the rule).

**y is the least space from an n-well to n-type diffusion outside n-wells within
the stepped rule's reach of the diffusion, each piece whole, in a square around
it.** LU.3 and LU.4 define y "within 50um from" the diffusion as "Minimum NWELL
to (NCOMP outside Nwell) space": of any pair there, not the diffusion's own. The
reach is the rule's, in the descriptor (`TapRule.well_space_within_nm`, 50 um on
gf180mcuD), which `DescriptorTest` requires of a rule of several steps, and
`Tech.tap_distance` asks the module's y within it of each such rule; a rule of
one step asks none, so sky130A's findings state no y. n-type diffusion is `diff`
and `tap` under `nplus`; a piece counts where any of it is within the reach
either way, as a deck grows a shape by squares, and its space to every well is
its whole piece's. So the reading finds a pair as near as the deck's would, or
nearer, never further: a diffusion beside the pair is held to the step of its
least. None there is math.inf, which each rule's last step holds. *Rejected:*
the diffusion's own space to a well, the probe's (an NMOS run 3 um from a well,
40 um from another run 0.7 um from one, would be held to 20 um where LU.3 holds
it to 15); the pieces clipped to the window, as a deck might (a piece's nearest
point to a well can be outside it, so the clipped space is further, which isn't
conservative); the reach as a constant of Ledare's (it is GF180MCU's figure,
which another PDK's rule may state otherwise, and Ledare chooses no figure that
a PDK doesn't publish).

**The sign-off checks that read the cell or the circuit are one action a layout,
`name_<pdk>_signoff_report.binpb`, a run of `name_<pdk>_signoff_reports`, and
the sign-off test, `name_<pdk>_signoff`, judges its report by the device that
falls short, with the worst ratio that the block accepts where the check holds a
figure.** The action (the sign-off program's run, `signoff_reports`,
ledare/toolbox/signoff/program) reads the cells and the circuit that the layout
action drew, flat, so that every tap counts, a resistor row's and a substrate
tie's among them, and writes the SignoffReport ("A sign-off report's findings
are flat, ..."): of the tap distance, each device whose diffusion is further
than the rules allow, worst first, or the one that comes nearest, each the worst
of the runs of its fingers (`fingers.Finger.diffusion`), which the fingers that
share one share, at its furthest point and of its device (`devices`), but a
dummy that a cell reports and the circuit doesn't have, so that the sign-off
view shows it; of the well bias, which reads the circuit alone, each device
whose body breaks its rule ("The well bias is held on the circuit, ..."); and,
since 8b, of the tap contacts and of the contact coverage, each region and each
net's layer that falls short, or the nearest ("The tap contacts are held per
region, ...", "The contact coverage reads each net's runs without a cut, ..."),
and of the redundant cuts, each net's cut layer with a connection by one cut,
but those that the block states keep single cuts, which it lists apart ("The
redundant cuts hold every connection to two cuts ..."), and, since 8c, of the
matched cuts, each matched device's cut layer that the metal over it encloses by
less than the PDK's figure ("The matched cuts hold each matched device's
contacts ..."), and, since G27 of proposals/done/pdk_rules.md, of the device
sizes, which read the circuit alone, each device whose sizes its class doesn't
allow ("A device's sizes are held to what its class allows, ..."). Its program
is Ledare's, the same for every block, given its PDK's descriptor and the
sign-off tool's configuration, as DRC's package runner is given its PDK's decks;
it holds no judging code: its fourteen hazards are its configuration's fields,
in their order (`HAZARDS`), which the tool's agreement test holds to
`SignoffToolConfig` and the crate `signoff_configs`, which the tests' answers
program links, reads alike (the crate `catalogue`, signoff/catalogue.rs, found
them by reflection on the catalogue until step 2's 2.18 of
proposals/done/pdk_packages.md). The test, the sign-off judge's entry of each
hazard (signoff/judge/signoff.rs, through signoff/answers_tests/signoff.rs's
`judge_report` and the crate `answers_reading`'s `signoff_problems`), reads each
hazard's extracted exceptions binary under its key:

- an item of the tap distance or the well bias is a device as the failure prints
  it, in the form of every item that names a device ("A check's accepted
  shortfalls and opt-outs live in the target's exceptions file; ..."): "M3", or
  a dummy that a cell reports, "dummy1"; "X1/M3" of a placed block.
  `ledare/exceptions/` checks it by the rule that the voltage check's items
  share. One of the tap contacts is a region, "substrate" or an n-well by the
  first of its devices, "n-well of M7", and one of the contact coverage a net
  and a layer, "vdd: diff", "vss: li", as the electromigration check's, and one
  of the redundant cuts a net and a cut's layer, "vdd: mcon", alike, and one of
  the matched cuts a device and a cut's layer, "M1: contact". Its item states
  `at_most` where the check holds a PDK's figure (tap distance, tap contacts,
  contact coverage, matched cuts) or pins an exact count (redundant cuts), and
  none for the well bias;
- none takes an opt-out: a cell without a transistor, or for the well bias a
  resistor, or for the contact coverage diffusion or the conductor that it
  holds, or for the redundant cuts the cuts that it holds, or for the matched
  cuts a matched device, has nothing that they hold, and its report no finding
  of it;
- a listed shortfall of the tap distance marks the block unfinished, as DRC's
  does ("A block that lists what a foundry or its use rejects is unfinished,
  ..."): LU.3 and LU.4 are GF180MCU's rules, which its deck doesn't code and a
  foundry rejects all the same (decided by the user, commit 30a628178); one of
  the well bias, the tap contacts, the contact coverage, the redundant cuts or
  the matched cuts, guidelines that no foundry rejects, is a trade-off that a
  finished block may accept, with why ("The well bias is held on the circuit,
  ...");
- what kept a check from measuring the cell is in the report's `errors`, by
  hazard, which fail the test: of the tap distance, the tap contacts and the
  matched cuts, fingers that can't be recognised, as the matching report's do;
  of the well bias, a module of SPICE text.

For `redundant_cuts`, `well_bias`, `matched_cuts`, `tap_contacts`,
`contact_coverage`, `routing_over_resistors`, `mos_capacitor_area`, and
`speed_critical_fanout` (steps 2 and 3 of
proposals/done/inherited_shortfalls.md), a finding in a directly placed tested
child's cell (`SignoffReport.tested_children`) is inherited from that child
rather than listed by the parent when the child's own sign-off measures the same
finding under matching `EffectiveInputs` at a value no better, computed once in
`answers_reading::inheritance` for the judge, sign-off table, and sign-off view.
`matched_cuts` and `contact_coverage` split multi-part items per measured part
when a parent shares an item with a child (for example a port net on `diff` or a
conductor), reconstructing the parent's residual and inherited parts cleanly;
every other Step 2–3 check inherits whole findings only. Where a parent's
finding matches a verified child's measured atoms/key under matching
`EffectiveInputs` at a strictly worse value, it stays parent-owned and records
`WorseThanChild` quoting the child's own figure. A placement whose fill the
parent pruned (`SignoffReport.removed_fill`) keeps its baseline for checks that
read no fill (all Step 2 and Step 3 checks; rule 2). Among the remaining checks,
`guard_rings` already inspects only the block's own cells (`tree.geometry(0)`),
`narrow_poly` inherits via Step 4's shared `pool_inheritance` engine alongside
the other seven pool checks, and `tap_distance` (a foundry-rejecting rule whose
violations mark a block unfinished) stays parent-owned. A child's cell placed
inside an intermediate cell of the parent's own code is not a verified direct
`TestedChild`, so every shortfall inside it counts against the parent.
*Rejected:* the check in the layout action, or in `finish` (a figure falls short
where a block may accept it, which only a test judges; and the layout would fail
where its other checks could run); a program per block, as the matching check's
(it imports no block's code); a child's own listing read by its parent
(`--listed-child`), as the legacy electromigration test used to read it (the
shared rule compares measured reports under matching effective inputs rather
than trusting a child's listing); the device by its run's place in the cell (an
author lists what the failure names and knows: the device).

## The well bias

**The well bias is held on the circuit, flat, by the roles of the block's ports:
every PMOS's body, an n-well, on a net of a `SUPPLY` port of the block's own
module, and every NMOS's and resistor's body, the substrate, on a net of a
`GROUND` port's, and a diode's by its class's junction; a device whose body
isn't breaks the rule, named by its path.** GF180MCU's LU.9 and LU.10 put n-well
taps on the highest potential and the substrate on the lowest, guidelines that
its deck doesn't code (drm_16), which the PDK's answer names (pdks_and_tools.md,
"A PDK's well bias is its rules by their names, ...");
proposals/done/signoff.md's decision 6 checks them in this static form rather
than leaving them as words. ledare/signoff/well_bias/well_bias.rs, in the
sign-off checks' action ("The sign-off checks that read the cell or the circuit
are one action a layout, ..."):

- Reads the circuit alone. Ledare draws no isolated p-well, and a resistor's
  body is the substrate under it (`ResistorLayout`), so a body's device says
  which region it is: a diode's by its class's junction, the n-well of P+
  diffusion in one, its cathode, and the substrate of N+ diffusion in it, its
  anode, as its tap ties them, so that a P+ diode reverse-biased from the ground
  to an internal bias net keeps its n-well below the supply, and falls short;
  LVS holds the drawn wells and taps to the circuit's bodies; and a
  `schematic_only` sweep, which draws nothing, can run it
  (proposals/done/signoff.md, decision 8). Resistors' bodies count, beyond the
  proposal's words, which name the NMOS's, and diodes': LU.10 is the
  substrate's, whatever stands on it, and a block of resistors alone, as a
  voltage divider is, has no NMOS whose body would say where its substrate is.
  The dummies that a cell reports, which the circuit lacks, stand in rows whose
  devices' well or substrate they share. As the check reads the circuit alone, a
  target without a layout has a test of it, its circuit-only sign-off's ("A
  target without a layout has a circuit-only sign-off, ..."), and its bodies are
  held again, flat, where a parent places it.
- Flat: the block's module and the modules that it places, each body on its net
  as the block's own module connects it. A child's body on its own `vdd` is held
  where its parent joins that port, so a parent that feeds a child's supply port
  from a net of its own finds it, though the child's own test passes; a body on
  a net of the child's own breaks the rule wherever the child is placed, as in
  the child's own test.
- A body or second ring in a verified direct tested child's cell is inherited
  when the child's own `well_bias` report measures the same finding under the
  same `estimated_well_bias` effective inputs (same local item in the child's
  frame, same body-vs-ring and n-well-vs-substrate rule, and internal-net cause
  rather than a port net driven off-supply by the parent); restating an
  inherited finding in the parent's exceptions file fails as stale naming the
  child. A child's body or second ring on a port that the parent connects to a
  non-supply or non-ground net (or where parent and child disagree on
  `estimated_well_bias`) remains the parent's to fix or list, and the parent's
  sign-off table still names every inherited child and rates the line by each
  inherited item's basis.
- By role, with no simulation: `SUPPLY` is the highest potential and `GROUND`
  the lowest, whatever their voltages. An n-well on either of two supplies
  passes, as LU.9 asks for "respective most highest Potential" and LU.10 for
  "their respective lowest potential", each domain's own (the design manual,
  14.3.1). So a port's role is a claim that a check reads: a port that carries a
  supply is declared `supply(...)`. Kept so, each n-well-to-substrate junction
  is reverse-biased at DC, which pdks_and_tools.md's "A row of
  proposals/done/signoff.md's ..." gives the well bias for.
- **A second ring is held so too, its net to a `SUPPLY` port's for an n-well's
  taps and a `GROUND` port's for the substrate's, through the parents that place
  its cell (decided in G7's review, 2026-11-06, pending the user's audit).** A
  second ring around a stated forward-biased junction's (rows.md, "A ring may
  surround one ring of the other region's taps, ...") ties an n-well, around an
  NMOS's ring, or the substrate, around a PMOS's, that no device's body names,
  so the bodies never see it: IO.1 (a2) asks its n-well ring "connected to the
  most positive supply", and IO.3 (a2) its substrate ring "to the lowest
  potential", what LU.9 and LU.10 ask of every well, held as they are, by the
  ports' roles. The rings are the cell's (cell.proto's `GuardRing.around`), so
  `ring_findings` reads them from the cells, each on its net as the block's
  module connects it, a child's ring on its own port where its parent joins it
  (`second_rings`). Its item is the ring by the path of its cell ("X1/second"),
  and its finding a rule's, as the I/O rules are, whatever LU.9's answer says,
  so a listed one marks the block unfinished. well_bias_fixtures_test.rs holds a
  second ring on a signal, on the other role's port and on no port, and a
  child's on its supply that its parent joins to a signal. *Rejected:* the net's
  simulated voltage, from the voltage check's pool, against the highest supply's
  (the ports' roles state the potentials that the rules name, as below for the
  bodies, and that check reads no cell, so it would need an action of its own
  reading both, for a rule that a port's role answers); a net that is some
  transistor's bulk, as the rows' checks read a tap (`checking` allows a second
  ring's net to be none's, as an NMOS block's vdd may be).
- Its findings are a rule's ("A sign-off report's findings are flat, ..."), its
  `context` saying where the body is and which rule asks for what: "its body, an
  n-well, on tail, no port; LU.9 asks for a SUPPLY port's net", and its
  `devices` and `nets` the device and its body's net, a second ring's its net,
  so that the sign-off view shows it.
- A module of SPICE text is its error, which fails the test: the check can't see
  the bodies behind it, and no manufacturable module places one.
- Its item is a device by its path, in the form of every item that names a
  device, "M1", "X1/M1", without `at_most`: it measures one thing of a device,
  its body's net, so the device names it whole. It takes no opt-out: a circuit
  without a transistor or a resistor has no body, and its report no finding.
- A listed shortfall is a trade-off that a finished block accepts, with why:
  only what a foundry or the block's use rejects marks a block unfinished ("A
  block that lists what a foundry or its use rejects is unfinished, ..."), and
  no foundry rejects a guideline, as LU.9 and LU.10 are (drm_16), whose letter a
  block may break on purpose, as a source-tied pair's well breaks LU.9's
  (layout_coverage.md, "Separate wells"). The tap distance's LU.3 and LU.4,
  which GF180MCU's deck doesn't code either, are rules, so a listed shortfall of
  it marks the block unfinished (proposals/done/signoff.md, decision 12).

*Rejected:* the drawn wells and their taps' nets read from the cell (what LVS
holds to the circuit already, and a schematic-only sweep would have nothing to
read); the block's own module alone, its children's bodies left to their own
tests (a child's supply fed from a parent's net that is no supply would pass
both); a child's own listing read by its parent (`--listed-child`), rather than
comparing measured reports (a parent's listing does not trust a child's
exception file directly; comparing measured reports under matching effective
inputs separates internal-net child findings from parent-wired port findings
while keeping the parent's table aware of every inherited child); the highest
and lowest potentials by the voltages simulated at the DC states (a check that
reads simulations, in the voltage check's report; the ports' roles state the
potentials that the rules name before any simulation, and a well tied below its
supply is what LU.9 names, whatever its voltage); NMOS bodies alone, as the
proposal's words list them (a resistor's body is the substrate too, and a block
of resistors alone would hold its substrate to nothing); an item of a device and
its terminal, "M1: body" (a quantity where there is only one); a module of SPICE
text passed, as the floating gates' check passes what it can't see behind one
(ledare/circuit/floating.py: a body on a wrong net behind it would pass unseen);
a listed shortfall marking the block unfinished (no foundry rejects an uncoded
guideline, and a block breaks its letter on purpose, with why).

## The device sizes

**A device's sizes are held to what its class allows, from the circuit, flat:
each transistor's finger width and length within a bin of its cell's models,
which a build step extracts from the PDK's model files as its simulations load
them, and each resistor's and capacitor's width, length and area within the
sizes that the PDK publishes for its class, or, for a size of which it publishes
no figure, its generator's limit; a device that its class doesn't allow breaks
the rule, named by its path, and a listed one marks the block unfinished.** The
first part of G27 of proposals/done/pdk_rules.md, which
proposals/done/drc_package.md's decision 3 makes Ledare's.
ledare/toolbox/signoff/device_sizes/device_sizes.rs, in the sign-off checks'
action ("The sign-off checks that read the cell or the circuit are one action a
layout, ..."):

- Reads the circuit alone, as the well bias does: the layout draws each device
  at the circuit's sizes, which LVS holds the extracted ones to; a
  `schematic_only` sweep runs it too, before any layout. By the class that the
  circuit names, so every class that a block uses, where the package's deck
  holds seven classes' rectangular gates by their layers (poly.X.1).
- A transistor by each finger, as ngspice bins it: sky130A's netlists write each
  finger as a device, and gf180mcuD's have ngspice divide `w` by `nf` (HSPICE
  compatibility). The PDKs' conformance suite simulates two fingers at the
  widest bin and one finger past it, where ngspice finds no model.
- The bins are those that the simulations load, never a copy in the repository:
  `pdk_model_bins` (ledare/toolbox/ngspice/models/model_bins_extraction.py)
  follows the descriptor's includes and each corner's sections through Ledare's
  copy of the models, `<pdk>_models`, which the simulations include, reading its
  cards as sections.py does, and takes each cell's bins as ngspice keeps them:
  within 1 nm of either end, but, in HSPICE or Spectre compatibility, below the
  most for the cell's subcircuit's own models, which ngspice prunes first (its
  subckt.c), as SKY130's are. What it can't take so fails the build: bins that
  differ between corners, a setup or an instance that bins a transistor by all
  its fingers (`wnflag`), PSpice compatibility, a file included by `.inchs` or
  `.incpslt` (pdks_and_tools.md, "A PDK's device sizes are each class's, ...").
- Its findings are a rule's ("A sign-off report's findings are flat, ..."), as a
  bin is a rectangle of two sizes and their union need not be one: no ratio, the
  `context` saying which sizes its class doesn't allow and what it does: "its
  width, 40 um, is above the most that mim allows, 30 um"; of a transistor, the
  sizes that the bins hold, where their union is a rectangle, and else the
  nearest bin's. Its item is a device by its path, without `at_most`, which its
  `devices` names too, so that the sign-off view shows it. It takes no opt-out:
  a circuit without devices has no finding.
- A module of SPICE text, a device of a class that the answer doesn't name and a
  transistor whose cell has no bins are its errors, which fail the test, as what
  it can't see would pass unseen.
- A listed shortfall marks the block unfinished: a transistor outside its bins
  is one for which ngspice selects no model, and a passive outside its class's
  sizes one that the PDK's published rules refuse, or, for a size of which they
  give no figure, its generator, whose limit is then the PDK's statement and
  holds as theirs do, with no waiver (pdks_and_tools.md, "A PDK's device sizes
  are each class's, ...", which the user decided on commit f94f932eb). A rule is
  held in the form that it is published, an area as an area, as the deck that
  codes it holds it: a gf180mcuD MIM of 50 by 200 µm meets MIMTM.8b's 10000 µm²,
  which its generator's 100 µm a side would refuse.

*Rejected:* the drawn devices read from the cell (what LVS holds to the circuit
already, and a schematic-only sweep would have nothing to read; a deck that
reads layers misses a gate that isn't a rectangle); the descriptor's
constructors (pdk.py) refusing them, as they refuse sizes below the least (a
source's sizes are what checks read, in the sign-off file, which no program that
draws loads, and a circuit built otherwise would pass); the bins written into
the repository, or into the sign-off file (a copy that a PDK update leaves
stale); each corner's bins held apart (both PDKs' agree, and the build fails
where they don't); the whole width held to the bins (ngspice bins a finger); a
ratio to the nearest end of a bin (no single figure bounds two sizes jointly); a
listed shortfall as a trade-off (a transistor for which ngspice selects no model
simulates nothing, and a passive that its source refuses is no device of its
class); a generator's limits held where a published rule bounds the size too, or
never (pdks_and_tools.md, "A PDK's device sizes are each class's, ...").

## The tap contacts, the contact coverage, the redundant cuts and the matched cuts

**The tap contacts are held per region: each n-well's taps' contacts, the
n-wells that touch as one, against the area of the channels in it, and the
substrate's taps' contacts against the channels outside n-wells, a channel every
poly over diffusion, a dummy's too (decided by the user, 2026-10-30).**
GF180MCU's LU.7 asks that the "total equivalent contact area to the channel area
generating substrate current (Poly2 intersecting COMP)" be more than 3 %, a
guideline that its deck doesn't code (drm_16), which the PDK's answer gives
(pdks_and_tools.md, "A PDK's tap contacts figure is a least fraction of the
channels' area, ..."). The crate ledare/signoff/tap_contacts/tap_contacts.rs, in
the sign-off checks' action ("The sign-off checks that read the cell or the
circuit are one action a layout, ..."), reads the cell flat, as the tap distance
does, so that every tap counts, its children's too:

- a region and the contacts on its taps are layout/rows/taps/taps.rs's
  (`Drawing`, `Distances::region`), so that the two checks of the taps read them
  one way; a channel is a finger's (`fingers.Finger.channel`);
- the current that a region's channels generate is collected by its own taps: a
  PMOS's in its n-well by the well's taps, an NMOS's in the substrate by the
  substrate's, so a region is held to its own;
- a region's value is its contacts' area as a percentage of its channels',
  against the figure, which it must exceed, LU.7's "more than 3%": its finding's
  ratio is the figure's to the value (`SignoffFinding.at_least`), above 1 where
  it falls short, as every figure's is, and at 1 too (the crate
  `answers_reading`'s `falls_short`), infinite for a region with channels and no
  tap, and an entry's `at_most` bounds that ratio; the test prints the value's
  ratio to the figure too, and the sign-off table that one alone ("Worst 1.1 of
  at least 3 %"), as its ratios are the worst value's to its figure, and an
  accepted bound as the least of it ("at least 0.89 of the figure");
- an item is a region, "substrate" or an n-well by the first of the devices in
  it in the order of their names' letters and numbers, as the tap distance names
  a device ("n-well of M7", "n-well of XC/M3"), and, where several n-wells'
  first device is one, as a device's fingers in two wells can be, by its place
  among them from the bottom left too ("n-well of M7 (2 of 2)"), so that the
  test, which keys findings by their items, can't lose one; a listed shortfall
  is a trade-off, as the guideline is no rule.

The probe of proposals/done/signoff.md's step 8b found every gf180mcuD layout
above 3 % in each region but the Miller OTA's second stage, M7's well, 80
contacts against 144 µm² of channel, 2.69 %, which a third well tap row draws
(decided by the user, 2026-10-30; blocks.md, the Miller OTA's entry).
*Rejected:* the whole cell, every tap's contacts against every channel, as
LU.7's "Total" may read (a well's taps don't collect the substrate's current, so
a block of many substrate taps would pass with an n-well that has one; every
block passes it); a channel by the devices' schematic sizes (what is drawn is
what generates the current, and the guideline counts poly over diffusion, a
dummy's too); the channels within the tap distance of each tap (a reach that
LU.7 doesn't state, which the tap distance holds already); a figure that is a
most, the channels' area over the contacts', 33 times (a figure that GF180MCU
doesn't publish).

**The contact coverage reads each net's runs without a cut: a stretch of a shape
along its axis that no cut reaches, on into each shape of the net that it
touches where no cut reaches the touch, a source or drain's run by its length
along its gate, a conductor's that the PDK names by its squares, each piece over
its shape's width.** SKY130's licon.12, "Max SD width without licon", 5.7 µm,
and li.2, "Max ratio of length to width of LI without licon or mcon", 10, are
flagged NC, "not checked by DRC", which the PDK's answer gives
(pdks_and_tools.md, "A PDK's contact coverage is the widest diffusion without a
contact and the most squares of each conductor that it names without a cut,
..."). ledare/signoff/contact_coverage/contact_coverage.rs, in the sign-off
checks' action, reads the cell flat:

- a source or drain is a `diff` shape with a net, as cell.proto has a channel
  without one, its axis along the side that a channel touches, or its longer
  side where none does, its cuts those that reach diffusion (a cut whose `below`
  names `diff`);
- a conductor's shape's axis is its longer side, its cuts those to it from below
  or above (licon and mcon of li), each piece's squares its length over the
  shape's shorter side;
- a run is a graph of the stretches between cuts, or from an end to the nearest,
  joined where two shapes of the net touch away from any cut (`runs`), and its
  figure the longest of its shortest paths: so an L of li whose arms are 8 and 9
  squares, one mcon at its start, is 15 squares from it, where each arm alone is
  within 10, as commit 56136bbf9 found the check, per shape, missed; a shape
  that no cut reaches is wholly a run;
- an item is a net and its layer, "vdd: diff", "vss: li", the net as the cell
  names it, a placed block's port by its parent's net (`cell.Nets`), as the
  electromigration check names its items, each the worst of its runs; each
  figure's items that fall short are findings, or its worst.

The probe found every sky130A layout within both by far: the rows contact every
source and drain along its whole width, the worst stretch 0.225 µm, 0.04 of 5.7
µm, and draw li only over cuts, the worst 1.5 squares, 0.15 of 10, by shape and
by run alike. On gf180mcuD the check holds the sources and drains alone, to
Ledare's estimate of DMF.4, 0.305 µm (pdks_and_tools.md, "gf180mcuD's contact
coverage is Ledare's rough estimate in DMF.4's form, ..."), and reports every
net's diffusion, as a check does where an estimate holds its figure, so that a
block's own figure in its place holds each. Measured before it, the rows' column
of contacts left 755 of the 843 sources and drains of the 29 gf180mcuD layouts
at CO.2a's 0.25 µm, between two contacts, and 88 at their column's ends, 0.275
to 0.295 µm, none of them long enough for another contact: every layout meets
it, the double tail's input tail and its source's `vss` at worst, 0.97 of it,
and the folded cascode's next, 0.95. `contact_coverage` and `stepped(...)`
remain unchanged for flared narrow fingers
([proposals/done/narrow_finger_contacts.md](../../proposals/done/narrow_finger_contacts.md)):
equal-width flared regions (through the `355 nm` ordinary and `415 nm` butted
boundaries on gf180mcuD), Case B flared steps (`w_max < pad_h`), and 2-cut Case
A steps (e.g., `385 ~ 890 nm` butted) stay within `0.305 µm` (`ratio <= 1.0`),
while Case A steps into a single-cut wide finger inherit straight-step behavior
(`220 ~ 830 nm` butted -> `305 nm`, `ratio = 1.0`; `385 ~ 830 nm` butted ->
`385 nm`, `ratio > 1.0`, matching straight `420 ~ 830 nm` butted, where a block
either widens the wide partner to two cuts or declines the guideline).
*Rejected:* each shape alone, as 8b-1 first measured (a chain of shapes without
cuts passes however long it runs, the review's L); a run's length over the
merged piece's least width (a narrow neck would multiply every piece's squares);
a source or drain without any contact alone, as "without licon" may read (a
contact at one end of a wide source leaves the rest of it as far from one); the
old KLayout deck's licon.12, every diffusion wider than 5.7 µm beside a gate
whatever its contacts (sky130A.lydrc, which reads no contact, and isn't the deck
that Ledare runs).

**Where the sources' and drains' figure is Ledare's estimate, the contact
coverage leaves out the regions that the cell's rows record as drawn without a
contact; a PDK's published figure reads them as any other (step 2 of
proposals/done/uncontacted_stacks.md).** gf180mcuD publishes no figure, and
Ledare's estimate, 0.305 µm in DMF.4's form (pdks_and_tools.md, "gf180mcuD's
contact coverage is Ledare's rough estimate in DMF.4's form, ..."), is of how a
contacted region is fed along its width from its column of contacts, as DMF.4
ranks a column across a region best and a corner contact worst, and DFM.10 is a
corner contact's drain resistance. A region that no contact feeds has no such
spread: a series node's current crosses it from one channel to the next, along
its length, alike across its width. So where an estimate fills the figure, the
whole answer or its `diffusion_without_contact_nm` (the program's
`filled_field`), the check takes out, before it reads the shapes by net, each
region that the cell, a block that it places or a subcell that its drawing
flattened records as drawn without a contact (cell.proto's
`TransistorRow.uncontacted`): its row drawn again from its record as the
source's distance to its taps draws it, held to the cell's diffusion and
contacts exactly, and its diffusion with a net that no contact reaches, where it
stands in the top (signoff/cells/sources.rs, `uncontacted_regions`), each shape
of the region's net within that area, however the cell tiles it, as the hold
reads the diffusion's area and not its rectangles, but only of the cell, a
placed block's or the top's, of the one placement of it, told by the count of
the placements that the cells' walk enters, depth first, the top 0, which the
flat shapes carry and the drawing again counts alike
(`cell_tree::Flat::serial`), not by its path, and of the subcell's scope, whose
row records it: another cell's shape over it, as the top's over a placed block's
region, or another placement's of the same cell, as one placement's over
another's, of a net of the same name, which is another net, is read as any
other. A row so drawn again that isn't the cell's is the check's error, naming
the row, and a region drawn without a contact that no record lists is read as
any other, a finding where it exceeds the figure; a cell that records none reads
nothing more than before. sky130A's licon.12 is the PDK's own, which states no
exception for a series stack, and the rows' rule keeps a wider region's contact,
so its check reads such a region as today, within 5.7 µm. *Rejected:* leaving
the regions out on every PDK (a published figure is the PDK's, and licon.12
states no purpose that exempts them); leaving out every region that no cut
reaches (one that no record lists, drawn otherwise than by the rows, would
escape the check); placing a recorded join's region by arithmetic on the record,
without drawing the row again (the region's geometry is the rows', which the
source's distance to its taps already draws again and holds to the cell);
matching the cell's shapes to the region's rectangles exactly (the hold passes a
region that the cell tiles otherwise, two abutting rectangles of its net, which
the skip then left in, a finding of 0.360 of 0.305 µm in the review's probe);
matching a flattened rectangle and a net's name alone (a placed block's recorded
region `X1/x` left out the top's own shape of `x` over it, in the second
review's probe); matching the cell, its scope, the net and the area alone (two
placements of one cell share them, and X1's recorded region left out X2's
unrecorded shape of `x` over it, in the third review's probe); telling a
placement by its path, the names of its instances joined by "/" (an instance's
name may hold a "/" or be "" below the top, so that an instance named `A/B` and
`B` placed by `A` have one path, `A/B`, and one's recorded region would leave
out the other's shapes); leaving the region in wherever a path may be another's,
as the redundant cuts' walk marks one (`Visit.shared`; it would count recorded
regions under such names for an ambiguity that the walk's count of its entries
doesn't have).

**The redundant cuts hold every connection to two cuts: a connection by one cut
breaks the rule whether or not a second would fit, and on a net that the block
states keeps single cuts (`single_cuts`), drawn by a via of the routing that its
statement names (`at`), or drawn by the rows where the size of what it contacts
holds one, it is a shortfall that the block accepts only with a
`guideline_decline` entry in its exceptions file for each net and layer, pinned
to its exact count, which no listing without one of those stands in for. The
report lists it apart; the sign-off table rates Not followed, naming it with its
reason, the statement's, or for a block on a stick diagram its entry's, or the
size's, and its vias (two cuts by default, with a stated opt-out, decided by the
user, 2026-10-31, proposals/done/signoff.md's decision 19; Not followed since
2026-11-22, proposals/done/exceptions_file.md, decisions 4 and 5, replacing
decision 9's Not OK for guidelines; the statement's name and form, the author's
calls, pending the user's review; the vias by name agreed with the user,
2026-11-01, and their cuts recorded in the cell, the author's call, pending the
user's review; the size's cuts accepted without a statement, a listing that no
statement covers refused and the failures' words, decided by the user,
2026-12-06).** x.18, flagged RR, "Recommended rule at any IP level", reads: "Use
redundant mcon, via, via2, via3 and via4"; "Locations where additional
vias/contacts can be added to existing single vias/contacts will be identified
by this rule"; "Single via under areaid.core and areaid.standarc are excluded
from the single via check", markers that Ledare draws neither of. GF180MCU's
contact and via pages advise the same without a rule, 7.12's note 2, "For better
yield and reliability try to avoid single contacts on any layer", and 7.14's
note 3, of vias. Neither states a figure; each PDK's answer names the cuts that
it holds (pdks_and_tools.md, "A PDK's redundant cuts are the cuts that it names,
..."). The user held every connection to two by default, on both PDKs: "'trying
to avoid single contacts' is likely to not actually happen if the framework
happily lets you do a single via with no complaint anywhere. The framework can
still allow single vias for space constrained blocks, if you use an opt-out and
a suitable technique/routing annotation." So the lowering and the rows' gate
heads draw two cuts by default (routing.md, "The lowering makes room for a
second cut at every via ..."; rows.md, "A gate's head holds two cuts at least,
..."), and the statement is the opt-out, made in the open where space or a spec
forbids the second cut (lowering.md, "Single cuts").
ledare/signoff/redundant_cuts/redundant_cuts.rs, in the sign-off checks' action,
reads the cell flat:

- a connection is a piece of the cut's conductor below and one of its conductor
  above, each the layer's shapes of one net that touch, with the cuts between
  them (`cut_connections.connections`, by which the lowering finds the vias that
  make one alone); one by a single cut is held;
- a single cut on a net that the cell that holds it states keeps single cuts, as
  the cell records its statements (`Cell.single_cuts`), is a shortfall that the
  exceptions file's `guideline_decline` accepts by item and exact count: the
  report lists it apart, by item, with how many and the reason
  (`SignoffReport.stated`), and the sign-off table rates the line Not followed
  and names it among what the block accepts, "Accepts `vdd: via1` (2): ...", as
  the matching's and the voltages' lines name theirs ("A line of the sign-off
  table is rated OK, Not OK, Not followed, ..."), so that the trade-off is read
  where the block's sign-off is. The statement stays in the parameters because
  it tells the lowering and the rows not to make room; its acceptance is in the
  exceptions file (`guideline_decline`). A block on a stick diagram states it in
  the diagram, with no reason of its own, as the expansion gives it a fixed text
  that says where the reason is, and the table of the block, or of a block that
  places it at any depth, gives each item's from its entry in the exceptions
  file (`--diagram`, from the LedareBlockInfo's `diagram` of the block and its
  children), so that the reason is written once, in the exceptions file, and an
  edit of it reruns no check's action (routing.md, "A stick diagram states cuts
  in the forms of today's statements, ...");
- of a statement that names the vias that keep one cut (`at`), only a single cut
  that one of them drew is: the lowering, which knows the owner of each shape
  that it draws, records each named via's cuts in the cell with the via's name
  (`Cell.named_cuts`), and the check, which reads the cell and not the routing,
  accepts those alone, the report listing the vias (`StatedSingleCuts.at`) and
  the table naming each, "Accepts `f1: via2` (1, at `via.E.sink1+3`), ...: ...",
  where any other single cut on the statement's nets breaks the rule; a
  statement that names a row's gate head by its pin, `pmos.clkb.gate.3`, which a
  diagram's `head_cuts` or a script's parameters state, is read alike: the rows
  record each cut of the head in the cell under the pin's name, marked a head's
  (`NamedCut.head`), and the check accepts its single cuts by the statement, its
  item a cut's, `clkb: contact`, and no via's cut recorded under a name that
  names a head, which a script's host refuses, so that a via never takes a
  head's waiver by its name (rows.md, "A head keeps one cut where a statement
  names it by its pin, ...");
- a single cut that the rows drew alone on its layer of a stack whose count the
  size of what it contacts sets is accepted by that size, without a statement:
  the rows record each such cut, with what holds it, in the cell that they draw
  it in (`Geometry.sized_cuts`, and a subcell's in its scope,
  `SubcellScope.sized_cuts`, which the flatten carries, as `named_cuts`), and
  the check gives it a reason that names what holds it and how to make room,
  "MD3's source holds one mcon at its width: widen it for a second", which the
  report lists apart as a statement's and the exceptions file pins likewise; a
  statement whose nets cover it gives its own reason instead, so that the
  StrongARM's `vdd` on gf180mcuD reads as before;
- every other single cut breaks the rule, whether or not the exceptions file
  lists it: the judge fails a listed one (`ProblemKind::UnstatedCuts`), and says
  of it and of an unlisted one how to state it, naming the routing's vias that
  drew its cuts (`SignoffFinding.vias`), as the lowering records each cut that a
  via drew alone on its layer in the cell (its `Drawn.single_vias`, apart from
  the named vias' cuts that G13 reads, written to `Cell.named_cuts`), by the
  name that the block's choices give it with its join's place and its text with
  `cuts = "one"` (`:<block>_<pdk>_choices`), a subcell's under its def's name,
  or, where a procedural layout drew the cell (`Geometry.procedural`), by the
  entry that its parameters' `single_cuts` `at` takes, its subcell's path, `/`
  and its name (procedural/plan.rs, `owner_of`);
- a statement's report gives each of its single cuts' rects, in nm in the top
  cell's frame (`StatedSingleCuts.singles`), and the table's item a box of each,
  so that the sign-off view shows where they are (the user's decision of
  2026-11-28); the table's gate refuses a statement whose boxes aren't as many
  as its cuts;
- an item is a net and the cut's layer, "vdd: mcon", as the contact coverage
  names its items, at its first such connection from the bottom left, with how
  many it has; a finding has no value, as the rule states no figure, and a
  listing accepts none of it: the judge fails a listed one, and the sign-off
  table's item of it names no acceptance (`Item.accepted_by` empty, no
  `at_most`), so that the sign-off view counts it among the failures, the
  entry's exact pin being its item's stated cuts' alone. Each finding names the
  routing's vias that drew its cuts, each with its drawing, its net as that
  drawing names it and the cell that the drawing is of (`FindingVia`), and how
  many cuts no via drew, by drawing and net likewise (`SignoffFinding.unnamed`).
- what the findings ask of the layouts' statements is one decision, made by the
  check for every finding of a report at once (redundant_cuts/advice.rs,
  `advise`), and written into each finding as structured edits
  (`SignoffFinding.edits`), which the judge says in words. It decides what the
  flat report can see: each source layout, the cell that every placement of a
  block's layout places; its nets with their mirror images under the schematic's
  symmetry, as `Layout.state` computes them (`symmetry::partial`); and every
  statement of single cuts that its drawings record, a procedural layout's
  parameters' entries given back from its drawings' records by their nets and
  reason. A statement of a net whole reaches a stick diagram's drawing, and
  every drawing of a procedural layout, whose parameters state a net whole in
  each (procedural/plan.rs, `own_statements`). Where a cut that no via drew
  stands on a net there, on any cut layer and at any placement, the net is
  stated whole with its schematic mirror image, and so is a net whose image is
  stated whole already, as `Layout.state` refuses a net whole whose image keeps
  two cuts or is stated by its vias. The statement covers those nets' vias,
  which state nothing of their own, and every recorded statement that names one
  is edited, as `single_cuts` refuses a net stated both whole and at its vias: a
  stick diagram's statement of the via goes, and of a head that it names by its
  pin, its gate joins' `head_cuts` (`WholeNets.dropped_heads`, as the cell marks
  a head's cuts), which Stick refuses on a net of `single_cuts`; and out of each
  parameters' entry go the nets that the reach states whole and their vias and
  heads, reckoned against all of them at once, so that two nets' statements give
  one entry the same edit, and the entry goes where it names no via then.
  Entries of the same nets and reason, which the records can't tell apart, are
  edited alike. Every other via is stated alone, each via of a source layout in
  one edit, however many findings, placements and cut layers it drew single cuts
  at, which a finding gives only where one of its own vias is in it, so that a
  procedural layout's parameters name it once: at its join, a subcell's found in
  the choices under its def's name, or in one entry of the parameters' `at`,
  path and name, with its net. A statement's via whose net the cell records no
  cut of is a conflict in words with its rule, which prescribes nothing.
- what the flat report can't see the advice states as rules, worded where they
  apply, and the layout's own validation, whose words name what it refuses, is
  the final check of them: of every statement of nets whole, that a statement of
  two cuts on those nets goes too, a stick diagram's on a join or on the wire,
  rail or strap that the join inherits its `cuts` from, a procedural layout's on
  the words of its script that make the vias, each said in its own layout's
  terms, as a net whole leaves the lowering no cut to choose (the cell records
  no statement of two cuts, so the advice can't name each); of a stick
  diagram's, that the nets' partners under its symmetry statements (`mirror_x`,
  `mirror_y`, `half_turn`) go into `single_cuts` too, as Stick refuses a net
  there whose partner keeps two cuts (stick/frontend/checks/statements.rs), a
  rule of the diagram's frames apart from the schematic's pairs that
  `Layout.state` holds and the advice closes over; of a dropped `cuts`, that it
  may be a wire's, rail's or strap's that the join inherits (a rail's bare
  landing takes its strap's, stick/frontend/resolve.rs), which the cell doesn't
  tell; and of every via stated alone, that its mirror images are stated with
  it, at their joins or in `at`, as Stick requires a via and its image to say
  the same and the lowering refuses a via named without the mirror images that
  it takes alike (rules/via_choices.rs), which a parent's extra cut can keep out
  of the flat findings.
- the test (signoff/cells' advice_validation_tests.rs) applies the edits of each
  scenario that review raised, a renamed child net, across cut layers, existing
  statements of vias, a head stated beside a via, a procedural layout across
  subcells, its `at` paths, mirrored nets, an entry of several nets, two entries
  alike, two nets of one entry stated whole, a via of several findings, and two
  placements of one layout, to the statements that its cells record, states them
  through `Layout.state`'s own checks (`stating`, `images_problem`) and checks
  the cells again, which then hold no single cut; the judge's tests hold that
  each rule above is said where it applies. It doesn't reach Stick's own checks
  of a diagram's statements, the procedural host's split of `at` among drawings,
  which it makes alike, the lowering's via choices, or what a drawing would draw
  of the edited statements. *Rejected:* the net as the top cell names it (a
  parent's statement doesn't cover a placed block's cuts, which the block's own
  layout states); the count alone, "state that its net keeps single cuts" (it
  named neither the drawing nor the net, as review found); words decided one
  finding at a time, or one placement at a time (findings are by net, cut layer
  and placement, so one could ask for a via's `cuts` and another for its net
  whole, which refuse each other, as review found in three rounds); one group's
  statement reckoning an entry's edit alone (two nets of one entry gave it two
  edits, the second finding it changed, as review found); a via's alone
  statement made per finding (a via of two findings was named twice, as review
  found); both forms of statement offered at once (the cell says which kind of
  layout drew it, `Geometry.procedural`, and a procedural layout's subcell's via
  needs its path in `at`); a net stated whole without its mirror image
  (`Layout.state` refuses it); removing a via from a procedural entry's `at`
  alone (the entry still names its net, which `single_cuts` refuses beside the
  net whole); modelling the diagram's symmetry statements, mirror vias and
  inherited `cuts` in the report (none of them is in the cell, and each is the
  layout's to refuse in its own words); recording each statement of two cuts in
  the cell now (a record as large as the routing vias', which waits for a later
  change).

A statement takes no maximum count: its single cuts are counted where the
exceptions file's `guideline_decline` accepts them, whose `at_most` the sign-off
checks' test holds exactly (`signoff_problems_with_inheritance`,
signoff/answers_reading.rs), failing on a stated item that it doesn't list or
whose count differs, so that a new single cut on a stated net is a change of the
exceptions file that review reads, and the rendered table shows where the cuts
are; a count in the statement would be one more figure per PDK and variant, as
the statement is the layout's, which draws both. For a parent that places a
verified direct tested child, each stated cut (`StatedCutPart`) whose
`(local_item, cut rect in the child's frame)` matches a stated cut in the
child's own report is inherited (a parent may hold a subset if it adds a second
cut to one of the child's connections); the parent's `guideline_decline` pins
only its own residual cut count—including on mixed items where child and parent
cuts share a port net—and restating a 100%-inherited item fails as stale naming
the child. Unstated single cuts (`SignoffFinding` for `redundant_cuts`) are
never inherited and always fail at every level, listed or not. What the stricter
reading cost each layout, with the nets that each block states, is in commit
725557e22.

The user decided on 2026-12-06 that the rows' cuts whose count a size sets are
accepted by that size, unstated, and that a listing that no statement covers
fails. Those are a source's and a drain's contacts, as many as the width holds,
and their strap stack's cuts up to "m1", as many as its pads hold (sky130A's
mcon over a terminal 0.5 um wide, as the double tail's MD3 and MD4 hold); a tap
row's contacts and its stack's, as many as its length holds; a butted tap's, as
many as its finger's width holds; and a resistor's head's contacts and its
stack's, as many as its width holds, which can be one: gf180mcuD's square
contacts, one across a strip narrower than about 0.83 um, where sky130A's one
licon slot, which x.18 doesn't hold, has several mcons over it. A finger too
narrow for two contacts is a size that the block chose (rows.md, "A gate's head
holds two cuts at least, ..."), so a statement of its single cut says nothing
that the size doesn't, and asking for one only made blocks state whole nets and
so drop the routing's second cuts with them. A gate's head isn't one: the rows
make room for its two cuts, and a statement at the head drops the second
(rows.md, "A head keeps one cut where a statement names it by its pin, ...").
Nothing that the routing or the lowering draws is one either. The rows record
only the cuts that stand alone on their layer of their stack, so that a cell
whose rows hold none records none, and the lowering records each cut that a via
drew alone, which most cells hold: their records change, and nothing else, the
GDS and the extraction of every block staying as they were. Before, the judge's
comparison accepted a listed single cut that no statement covered, its ratio
within any bound, so that a listing alone bypassed the statement that the user's
rule asks for. *Rejected:* a statement that names a row's contact,
`single_cuts(at = [contact refs])` in a diagram (a choice about one thing is
written on that thing, stick_format.md's "Stating a choice", and it would put in
the diagram a statement of records alone, which tells the drawing nothing);
`cuts` on a `contacts` join covering the row's contact too (a source's or a
drain's count of contacts isn't a layout choice); restating the double tail's
`fn` and `fp` whole on sky130A (it drops their second cuts at 16 vias and reruns
its post-layout simulations); recording every cut of the rows (every cell's
records would change).

*Rejected:* "a second cut fits", each connection by one cut held where its
shapes have room for two, as the check read from commit ff33bfa9e to commit
5e67809eb (a block's single vias drew no complaint wherever the routing left no
room, which was 2,523 of the layouts' cuts, almost every routing via: the user's
argument above); "fits" redefined, the pads grown into free space with nothing
moved (it would still pass every via whose neighbours leave no free space, the
same complaint unmade, where making room moves what the lowering may move);
direct drawing doubled by default (its author draws it to control every shape,
so the API makes two cuts one argument and the check holds the result, as the
user decided); a maximum count in the statement (above); listing the single cuts
in the exceptions file alone (the lowering and the rows would still make room on
the listed nets, which the statement tells them not to). For the record of the
named vias' cuts: an owner on every shape of the cell (a field of every shape
for one check); a via's point and layers, the check finding its cuts there
(another via's cut may stand within its pads); a marker layer or a label in the
GDS (what DRC, LVS and the golden hashes read, for what the check can read from
the cell's data); the check reading the routing (no check's action reads it, and
the cell is what the sign-off judges).

**The matched cuts hold each matched device's contacts, the cuts of the straps
over them up to "m1", and its first vias, every cut on the "m1" of its net that
joins those, to the metal that the PDK asks for on every side: a transistor's on
its sources, drains and gates, a resistor's on its heads; not a group's
capacitors or instances, nor the vias above the first (decided by the user,
2026-10-30, proposals/done/signoff.md's decision 15 and its step 8c; the first
vias asked for on 2026-10-31, "do the first via rule because I think it's
valuable to have all of GF180's guidelines encoded", every via1 on the joined
"m1" decided by the user on 2026-10-31, built in commit 5e67809eb; SKY130's
mcons since proposals/done/pdk_rules.md's G22); a block declines them with a
statement and why (`no_matched_enclosures`), which its sign-off accepts, Not
followed.** GF180MCU's CO.6iii, "Minimum Metal1 overlap of contact on all sides
for minimum contact resistance variation (guideline)", and the third items of
7.14's Vn.3 and Vn.4, "Minimum Metaln overlap of Vian on all sides for minimum
Vian resistance variation (guideline)" and the same of Metal[n+1], 0.12 um each,
are now geometric outputs of the package's guideline deck. On gf180mcuD a
matched device's cuts are its under Metal1 straps, and every Via1 on the Metal1
that joins them, so the PDK's answer gives CO.6iii's figure and Vn.3iii's and
Vn.4iii's for Via1, by Metal1 and by Metal2 (pdks_and_tools.md, "A PDK's matched
cuts are each cut of a matched device's, ..."). The user held them on matched
devices, where a cut's resistance varying is mismatch, and had the rows and the
lowering draw them there (rows.md, "A matched device's contacts are enclosed by
the PDK's figure on every side, ..."; routing.md, "A matched device's first
vias, ..."), so that the blocks comply. The matched cuts' check (the crate
ledare/signoff/matched_cuts), in the sign-off checks' action, reads the cell
flat:

- a matched device is a member of a matched group of its module, of any level
  (`intents.matched_members`, which the rows read too): a MOSFET by its fingers
  (`fingers.fingers`), and a PDK resistor by its strips within its cell, each a
  body of a class that the PDK's layout draws with heads touching from outside
  along positive-length stretches of exactly two opposite ends (one net per end)
  (`matched_cuts::strips` and `drawn_strips`, which find them alike); a placed
  block's by its own module's groups, as the matching test reads them. The check
  reads the resistors only of a placed cell whose module has a held drawable
  resistor, one matched or resistance-critical (`intents.enclosed_as_matched`)
  of a class that the PDK's layout draws; another placement isn't read. In such
  a placement, a record of the strips and plates that its cell draws with their
  devices (layout_library.md, "A cell records each strip and each top plate that
  it draws, ...") with any entry, a capacitor plate's alone too, is its strips'
  sole source, decided by the user (2026-12-16): each strip on the layers of the
  module's drawable resistors takes the resistor that the entry at its exact
  body names, as the passives' units take it (signoff/passive_units.rs's
  `record`, "A group of resistors or of capacitors is measured by the same
  rules, ..."), and the module's whole drawable resistor inventory, held or not
  and dummies too, is held to the record; only the held resistors' strips give
  the heads whose cuts the check holds. The record names the resistor alone: the
  strip must still be on its resistor's local nets either way round, of its
  `(width_nm, length_nm)` exactly, on its class's body and head layers, under
  the distinguishing `BODY`/`STRIP` markers of its class whenever several
  resistor classes in the module share `(body, head)`, and overlapping no other
  unlabelled body on its layer; every entry must name a PDK resistor or
  capacitor of the module, unique by its kind and rectangle, every strip of the
  module's resistors' layers must be named, every resistor entry taken, and
  every resistor of a class that the PDK's layout draws, unmatched and dummies
  too, must have its own multiplier of strips. A capacitor's entry is read for
  its name and kind, its plate not looked for, so a record of plates alone
  leaves such a placement's strips unnamed. A record that falls short in any of
  these is an error of the check's (`StripError`), each problem by the cell's
  place, the strip's body and what contradicts the record, and the cell is to be
  drawn again: no strip falls back to its nets. Such a placement whose record is
  empty finds each held resistor's strips by its local nets,
  `(width_nm, length_nm)` and those distinguishing markers, with the matched
  strip count equal to the device's multiplier. A device that isn't found, whose
  matching strips have overlapping body rectangles on the same layer, whose
  strip count differs from its multiplier, or that shares its cell's layers,
  local nets, size and body/strip markers with an indistinguishable parallel
  resistor (matched or unmatched) in the same module is an error of the check's
  (`StripError`), as the fingers' are: a matched resistor of such a class with
  no such strip, as strips in series or a head on another net would leave it;
- its cuts are the contacts that land on its sources' and drains' diffusion (the
  `diff` shapes with a net that touch its channels; when a channel-adjacent
  non-empty-net `"diff"` rectangle directly overlaps zero same-net cuts on any
  cut layer whose `below` names `"diff"`, `matched_cuts::finger_lands` /
  `cuts_with_holders` falls back to that rectangle's connected same-net `"diff"`
  piece—mirroring `"poly"`, never crossing netless channels or `"tap"` shapes,
  and recording `external_fallback` across holder boundaries—so matched narrow
  Case A stepped fingers like `220 ~ 700 nm` ordinary and `220 ~ 830 nm` butted
  reach `wide`'s shared cut while straight stepped rows like `420 ~ 1500 nm`
  retain bit-for-bit identical cut sets, owners, and per-cut judgements), on its
  gates' poly (the shapes of the gate's net joined to the poly over its
  channels, its head) and on a resistor's heads, a region or a head that it
  shares with another device too; the cuts between the straps over those below
  "m1", where the rows' straps end (none on gf180mcuD, whose straps are Metal1);
  and its first vias, the cuts on every "m1" shape of its net that the "m1" over
  those joins, touching or overlapping, transitively (`_Joined`): its strap or
  head, the routing's "m1" that leaves it, and a tap row's rail that the routing
  joins it to, which other devices' metal may join too, as a via there carries
  the device's current as one on its strap does; a cut that several devices'
  metal joins is held once, for the first matched device by name, transistors
  first, that the block doesn't decline (below), each of them its owner, and one
  on "m1" that joins it only through a higher metal isn't;
- a cut's enclosure by a conductor that the answer names for its layer is the
  least, over its four sides, of how far that conductor's shapes of its net
  reach past the side along its whole length, as DRC measures an enclosure by
  its edges, and a cut that they don't cover is enclosed by none;
- an item is a device and the cut's layer, "M1: contact", "M1: via1", "X1/R2:
  contact", its value its cuts' least enclosure by any conductor named for the
  layer, which must be at least the figure and may equal it (`at_least`,
  `may_equal`), each item that falls short a finding, or the nearest, at its
  worst cut and of its device (`devices`), so that the sign-off view shows it; a
  listed one is a trade-off, as the guideline is no rule.

The gates' contacts carry no current at DC, but CO.6iii holds every contact, and
the user decided for compliance over the area (step 8c): sources and drains
alone, measured before, drew every layout but the preamplifier at less area, at
most 1.6 % where the gates cost up to 5.8 %, and the StrongARM's spec after
layout then fell short of its ceiling on the clock's coupling, 528 aF against
520\. The first vias, measured before (commit 5e67809eb): on the layouts of
commit 8995a488c, all 616 that stand within the figure of a matched device's cut
below, in 13 gf180mcuD layouts, fell short, at worst none of Metal1 past a side,
a cut flush with a strap's or a head's edge, and 10 nm of Metal2, a track's or a
pad's. Held as this entry reads them, every gf180mcuD layout draws, at most 6.6
% larger (the current DAC, and the mirror bank 6.5 %), none of its first via1s
short (proposals/done/signoff.md, step 8c, gives each layout's cost and how many
it holds). SKY130's criteria page asks the same of li over an mcon, TCONOVLP,
0.12 um "for reproducible contact resistance", a criterion that no deck codes,
which proposals/done/pdk_rules.md's decision 10 had G22 answer with the answer's
reason. A matched device's straps are li and m1 on sky130A, so its held cuts are
its licons, the mcons between its straps and its first via1s, and sky130A's
answer gives the mcons' li alone a figure, as no criterion or rule of SkyWater's
asks more of the licons or the vias; a guideline, as the user decided on
2026-11-06, though the DRC package's ledger reads its kind as a rule's
(pdks_and_tools.md, "A PDK's matched cuts are ..."). Measured first, on main's
layouts: all 7,891 mcons of the matched devices of 22 sky130A layouts and
variants stood flush with their li on a side, ct.4's 0, but the voltage
divider's resistors', 10 nm inside their heads' li. Held so, every sky130A
layout draws, none of its mcons short; the double tail's cell 12.6 % larger and
the resistor preamplifier's 13.1 % after a picture edit, every other at most 2.6
% larger, and some smaller, as a strap's mcons stand inside its ends and its m1
with them (proposals/done/pdk_rules.md, G22). The check's findings are compared
with no deck's there, as the sign-off file names no guideline of the package's
deck for a figure that none codes (`PackageGuidelines.matched_cuts`), where
gf180mcuD's name the deck's IDs.

A device that carries a net that its block states resistance-critical, its
source or drain or a resistor's end on it, is held as a matched device is, its
contacts and first vias, by the same figures, its items named as a matched
device's (`intents.enclosed_as_matched`; schematics.md, "A block states its
resistance-critical nets, ..."), and the rows and the resistors draw it so. A
statement that declines the guideline names matched groups' devices alone.

A block declines the guideline where its spec or its picture stands in the way,
with a statement and its reason, `no_matched_enclosures(devices, why=...)`, of
named matched groups whole or of every matched device of its module, which its
parameters state for a variant on a PDK (`ledare.NoMatchedEnclosures`, found by
its type, as `ledare.SingleCuts` is). The user decided on 2026-11-06 that the
guideline holds by default, that a block may decline it, a shortfall that its
sign-off accepts, Not followed (originally Not OK before 2026-11-22), "Accepts
...", and which blocks do, below; the statement's form follows single cuts'
(blocks.md, "A block's parameters state the nets whose connections keep single
cuts, ..."). The rows and the resistors draw those devices' cuts as any other
device's, at the layers' own enclosures, before anything is drawn, which the
statements' check holds, and the cell records it, so that a parent's check reads
its child's statement as the child's. The check takes those devices' cuts as the
block's stated answer, not as findings: a cut that the metal of several matched
devices serves, as a rail that two groups' sources join, is waived only where
the block declines every one of them, and else stays the first of them that
keeps the guideline, so that a decline hides no other group's shortfall. Each
statement is a record of its own (`SignoffReport.stated_matched_cuts`), with the
path of the instances that place its cell, its devices and how many cuts that
fall short it waives, each cut once, and a cut that two statements waive
together in both, as removing either would leave it short. For a parent that
places a verified direct tested child, a matched-cut finding (`MatchedCutPart`)
matching `(local_item)` in the child's own report at enclosure `>= child_nm`
(exact whole nanometres, no worse than the child's) is inherited, whereas a
parent whose wiring drops the enclosure strictly below `child_nm` owns the
finding (with the failure quoting the child's enclosure); likewise, a child's
`no_matched_enclosures` statement is inherited when `cuts > 0` and
`cuts <= child.cuts`, while a stale statement (`cuts == 0`) always fails at
every level. Shared-cut deck reconciliation
(`SignoffReport.matched_cut_guidelines`) always runs on the full unfiltered
`SignoffReport` in both `judge` and `table`, so deck/Ledare disagreement fails
DRC even when the underlying matched-cut finding is inherited. The sign-off
table's line is Not followed, "Accepts no_matched_enclosures (193 cuts of 14
devices): ...", a sentence a statement, as G13's statements read. The sign-off
test refuses each statement on its own that waives no cut, its devices' cuts
within the figure without it, or also a device's that keeps the guideline, or
none named, so that two with one reason, or two placed blocks', can't hide a
stale one; and a group named in part, a device that isn't matched, a block with
no matched transistor or resistor, or a statement on a PDK that holds no figure
fails as the layout draws. The double tail and its procedural layout's block
decline it on sky130A, as their decision time and energy fall short after layout
with the figure, and the StrongARM's four tracks, whose threshold scan finds no
threshold (their READMEs, "Matched cuts"). *Rejected:* the decline as
`guideline_decline` entries alone (they reach the tests, the table and
`name_<pdk>_signoff_data`, never the layout action, which draws by the figure,
and an item's `at_most` is a ratio to it, unbounded of a cut flush with its
metal); with a pin of each item's count there, as `single_cuts`' are pinned (a
count that every drawing change moves, for what the statement already says with
its reason); a statement in the layout code (a variant on a PDK differs from its
block by its parameters, as the four tracks' crossing does); a statement of a
device of a group alone (the group's members' cuts are drawn alike); a shared
cut waived where the first of its devices declines (another group's shortfall at
a cut that it shares, a rail's via, disappeared, as commit 7ae90cf95 found); the
records summed by their reason (a stale statement beside a live one with the
same reason, or a child's beside another's, passed).

*Rejected:* a recorded resistor's strips taken from the passives' units
(signoff/passive_units.rs's `Unit`, which gives neither a strip's head shapes,
which the cuts land on, nor their rectangles, and lets a unit of a size that its
nets' devices share stand, for the matching test to measure the miss, where the
cuts hold a resistor to its exact size; joining them would hold the cuts to the
units' wells and plates too); a recorded strip searched for by its resistor's
nets, as a cell that records none is (a large bucket of parallel strips read
once for each resistor, and a record's error made up for by the nets); refusing
a recorded resistor's indistinguishable parallel peers as before (the record
tells them apart).

*Rejected:* every cut of every device, drawn so by the descriptor's enclosures
(the user's decision 15: 8 of 25 layouts needed a picture edit, for what is
resistance variation); every gf180mcuD target listing it (one reason for every
block, which is Ledare's); sources and drains alone (above: not compliant,
CO.6iii holds every contact); transistors alone (a matched resistor's head
contacts are in series with it, the guideline's case); a group's capacitors (a
capacitance doesn't depend on its plates' cuts' resistance) and instances (a
child draws its devices whatever its parent's groups say, "A child's layout
never depends on its parent"), as the matching test holds none of their rules
yet; the narrow reading, the via1s within the PDK's figure of a cut below, where
the rows draw the strap or head, as commit 5e67809eb first held them (634 first
via1s, which left 410 that this reading holds short and passed: a via that the
routing moves off a strap passed at less area, and the current mirror's, which
stand past its straps, held none); the landings of the accesses from a matched
strap or head alone, the routing's "m1" and the rails left out (60 vias on tap
rails that the routing joins to matched devices' sources were short, and the
check would need a carve-out for them that the PDK doesn't make); the vias above
the first, Via2 to Via4 (below, "A matched device's vias above its first via1s
keep ..."); on sky130A, its licons' li and its vias' metal at TCONOVLP's figure
(SkyWater asks it of an mcon alone); a figure that no deck codes left without a
word in the sign-off file (a missing entry would pass unseen); unconditionally
expanding every channel-adjacent `"diff"` rectangle to its connected same-net
piece in `matched_cuts` (changes cut sets and ownership on straight stepped rows
such as `420 ~ 1500 nm` where `narrow` already overlaps a cut).

**A matched device's vias above its first via1s keep their layers' own
enclosures: GF180MCU's Vn.3iii and Vn.4iii are held at Via1 alone, Via2 to Via4
declined for their cost, measured.** proposals/done/pdk_rules.md's decision 4
named the reading, Via2 to Via4 on a matched device's nets, which carry its
current as its first via1s do, and had G9 measure it before choosing: the
descriptor's 0.12 um at Via2 to Via4 by both their metals, and the lowering
drawing every via2 to via4 on a matched device's net by it, as it draws a first
via, on every gf180mcuD layout (SKY130 asks nothing more of a via than x.18's
second cut). Of main's layouts, 15 had 937 such cuts, none within the figure. 7
of 30 no longer drew: the StrongARM, its four tracks and the DAC comparator,
whose `inp` and `inn` pins, which the parameters state 0.56 um either side of
the axis, no longer kept the m3 between them; the preamplifier, a picture's
order on m3; the folded cascode, whose column of m2 vias no longer fit within
the 15 um latch-up distance; the mirror bank, whose `vss` shield around `ibias`
stood far enough apart for another wire; and the Miller OTA, whose
`width("out", 900)` found a piece of `out`'s m2 0.24 um wide beside its via2s at
the figure: five needing a picture or parameter edit, two a fix of the lowering.
Of the 23 that drew, the double tail grew 15.6 %, the current DAC 9.0 %, the
authored double tail 6.9 % and the low-offset OTA 5.6 %; the low-offset OTA's
input pair then had 1.69 % of its gate area under unrelated m3, past the
matching test's 1 %, and the current DAC's `vss` lost the second cut of 8 via1
connections. The cuts that it would hold stand above the first via1s, where a
matched device's current has spread over the routing's many cuts in parallel, so
that one cut's variation moves its path's resistance little, where a strap's
contacts and first vias carry it through few. So the descriptor gives Via2 to
Via4 no figure, the check holds the first vias alone, and the rules index
answers Vn.3iii's and Vn.4iii's Via2 to Via4 on matched nets "No, by decision",
naming this entry. Two known limitations of the lowering arise only with such a
figure, and are left as they are, their causes not traced: the Miller OTA's
piece of m2 narrower than its net's stated width beside via2s at the figure, and
the current DAC's via1s that lost their second cut where the via2s above them
took it. A change that gives a via above the first a figure fixes both first.
*Rejected:* the reading, at the cost measured above; a statement by which a
block asks for the figure on a net's upper vias (the resistance-critical nets'
devices are drawn as a matched device's, to their first vias, schematics.md, "A
block states its resistance-critical nets, ...", and no block's spec names a
path whose upper vias' variation matters); every cut at the figure, as
proposals/done/signoff.md's step 8b's probe drew it (its decision 15).

**Every cell that records its strips and plates is held to that record once, by
the sign-off, whatever its groups and the PDK's answers; a record that falls
short is the matched cuts' error.** A record names each unit's device for its
readers: the block under test's annotation of extracted cards, the symmetry
check's drops, the matching test and the routing over resistors
(layout_library.md, "A cell records each strip and each top plate that it draws,
..."). Each of those checks reads a record only where it measures something. The
matching test reads only the cells that its rules need ("A parent measures a
rule of a placed block's group again only where its surroundings reach it, ...",
proposals/done/hierarchical_matching.md's whole-tree recognition boundary). The
routing over resistors reads none on gf180mcuD, which answers it unchecked, and
on sky130A only where a `poly_high` resistor is in the circuit. The matched cuts
read only the cells whose module holds a matched or resistance-critical
resistor. So a groupless block whose plates were drawn right but recorded as
each other's could pass every check on both PDKs. The sign-off checks' action
now holds every cell of the tree that records any strip or plate
(`Cells::recorded_units`, matched.rs's `recorded_units_of`). It reads each such
cell once, by itself and in its own frame, from its own shapes, module, record
and turned plates, using the same passives' units that hold a placed cell's
record wherever it stands (passive_units.rs; "A group of resistors or of
capacitors is measured by the same rules, ..."). A record holds to its drawing
the same way under any placement, so a cell placed many times or turned costs
one reading. The error names each cell by its name, with rectangles in its own
frame. It is reported as the matched cuts' error, after the fingers' error and
the check's own `StripError`, because the matched cuts read the record, and both
PDKs check them by their figures. Where a PDK doesn't check the matched cuts,
the action fails with the passives' `UnitError` instead, so no PDK's answers
leave a record unchecked. A cell that records nothing isn't held: the record is
optional, a cell drawn before it or built by hand has its passives read by their
nets where a check measures them, and LVS holds its devices. Tests:
matched_tests.rs holds records on both PDKs: plates recorded as each other's
beside a matched sibling and without one, refused once however often and however
turned the cell is placed; a turn recorded of another device than the plate's
record; a record-less cell of parallel plates accepted, which the whole tree's
units refuse; and records that are their drawings' accepted. program_test.py
runs each PDK's own configuration through the action. *Rejected:* the matching
test (it reads what its rules need, which is step 4's point, and reads nothing
where a block has no group); the units of every placement, as the routing over
resistors reads them (a cell placed many times read at each, and a record-less
cell's parallel plates refused where no check measures them); a hazard of its
own (a catalogue entry and a row of every PDK's list for an error that holds no
figure); failing the action on every PDK (a fault of the block's own layout
belongs in its report, "A report action fails where its check can't run; ...");
the tap distance, which carries the fingers' error (it reads no passive).

## The butted taps

**A device at a row's outer end whose source is on its body is held to a tap
butted there, wherever the rows can butt one: the butted taps' check reads the
block's own fingers and taps from the drawn cell, and the block declines a
device that it leaves unbutted, with its own reason.** GF180MCU's LU.8, "Butted
substrate contact to source is always the best for latch-up immunity wherever
possible", and its 14.3.4 item 3, "Use butted source and substrate contacts as
much as possible", are guidelines that its deck doesn't code (drm_16), without a
figure. The crate ledare/signoff/butted_taps/butted_taps.rs, in the sign-off
checks' action, reads "wherever possible" as wherever the rows can butt a tap
(rows.md, "A row states its butted taps, ..."): at each row's outer ends. The
block's own fingers (including those of its flattened subcells) are partitioned
within each finger's drawing scope by that drawing's recorded transistor rows
(`Geometry.transistor_rows` for the top cell's own drawing and each flattened
subcell's `SubcellScope.transistor_rows`, transformed into the top cell, per
layout_library.md's scope rule), filtering planned fingers by device and
direction before spatial candidate matching so densely overlapping planned rows
stay sub-quadratic, using each row's plan (`groups`, `images`, `dummies` and
placed gate direction) to disambiguate overlapping `active` boxes within a
scope, and recording unresolved ambiguity (with record boxes sorted by
coordinates) as a `butted_taps` sign-off error where the check runs (while
skipping row measurement where the PDK leaves `butted_taps` unchecked) rather
than picking by record order or aborting unrelated checks. Fingers outside any
recorded row in their scope (hand-drawn cells or cells without row records) are
clustered by connected diffusion built from that scope's drawn active (`"diff"`)
shapes together with its fingers' diffusion runs — using a removal-based
traversal matching `Rect::touches` so overlapping runs of varying width never
degenerate quadratically — and accepted as a row only when the component's
fingers form one clean row (strictly ordered along the row, sharing a common
band across it, with no diffusion rectangle crossing any channel outside its
across-band); continuous hand-drawn diffusion across width steps or narrower
necks stays one row, rows in separate frames or scopes stay apart, and branched
unrecorded diffusion components (such as parallel rows joined by a vertical or
stepped drain bridge) report `butted_taps` ambiguity naming their devices rather
than guessing. Each frame's row stands as its own row, so its outer ends facing
a frame gap are held alongside those at the cell's outer edges, and a row in one
frame never chains with rows in another frame through a bridging band across it.
It holds the device nearest each outer end, past any dummies, whose source, by
the circuit, is on its body's net, whichever of its terminals stands there now,
as the rows turn a butted row to put its sources at its outer ends: a mirrored
row's devices of one finger, whose sources the rows share at the axis unbutted,
are held at its outer ends, where butting turns them. A source between gates, or
at a mirrored row's axis, the rows can't butt, and the check holds none there. A
device falls short where no tap on its body's net abuts the outer end's
connected diffusion run — following connected diffusion within the row through
any leading outer dummies (including a narrower hand-drawn outer dummy whose
width step clips the live device's own `diffusion` run, while ignoring any
disconnected dummy) and keeping the live device as the finding's owner — at its
end; its finding names the device and its ends, with value, limit and ratio 0,
as the well bias's does, and the block declines it in its exceptions file
(`guideline_decline`) with its own reason, as any guideline's. *Known limitation
for hand-drawn cells (inherited from `main`):* end checking reads each end
finger's clipped `Finger.diffusion` run (extended through any connected outer
dummies), so a narrower stepped terminal extension beyond the outermost finger's
full-width run with no outer dummy is tested at the clipped run's edge rather
than at the extension's outer edge, and an L-shaped drain elbow joining
orthogonal `"x"` and `"y"` fingers treats each direction as its own row and
flags the interior elbow edges; Ledare's generated layouts always record their
rows and do not draw either shape. It holds the block's own fingers, not its
placed blocks', whose rows their own layouts draw and their own sign-off holds,
as a child's layout never depends on its parent. Each finding's point (`x_um`,
`y_um`) is the middle of the outer edge of its device's first unbutted end,
where a butted tap would stand, and its `devices` the device, so that the
sign-off view can show where it is (the user's decision of 2026-11-28). `finish`
holds the rows' taps to their statements (`techniques::unbutted`), each outside
its end region's outer edge, so a device in a row stated butted never falls
short here. gf180mcuD answers the hazard by its rule (`ButtedTaps.limits`),
sky130A unchecked, as SkyWater's latch-up rules are under NDA; a rough estimate
of GF180MCU's rule, as its LU.7's is on sky130A, would be no figure to hold, and
the rows draw butted taps there all the same. G3 measured each block on
gf180mcuD: the Miller OTA's load and driver, which butting cost nothing at the
block's sizes, it butts; the others its blocks decline in their exceptions
files, each device with what butting cost where it drew, the cell's area or a
matched group's rule (the double tail's latch, the preamplifier's load), or what
stands in its way, a neighbouring row of its implant, a picture's shared
columns, or the OTA's layout at one more finger of its load. *Rejected:*
clustering every own finger by transitive 1D overlap across the row, as it first
did (in frames side by side, a row in one frame bridged two rows of another
frame at different heights into one cluster, swallowed interior frames' row
ends, and let an outer dummy of a bridged row supply the wrong diffusion box to
`ends`); matching channels against recorded rows across all scopes by first
containing `active` box (a parent's split row whose bounding box encloses a
subcell's row in its gap swallowed the subcell's ends depending on record
order); propagating row ambiguity out of the sign-off program or measuring
`butted_held` where the PDK leaves `butted_taps` unchecked (an ambiguous
overlapping row pair aborted unrelated sign-off checks even on sky130A);
clustering unrecorded fingers from their clipped `Finger.diffusion` boxes alone
(a narrower diffusion neck between two wider hand-drawn fingers split one
continuous row into false interior ends); splitting branched unrecorded
diffusion components by 1D across-row channel overlap (still hid an exposed
source when a stepped drain bridge allowed parallel channels' across-projections
to overlap while the upper narrow drain crossed over the lower gate; reporting
ambiguity whenever an unrecorded diffusion component does not form one clean row
avoids ever more geometry heuristics for hand-drawn cells); reading
`end.diffusion` alone without following connected diffusion through outer
dummies (a narrower connected outer dummy clipped the live finger's run at the
width step and hid the tap abutting the dummy's outer edge); clustering by
connected diffusion alone without the recorded transistor rows (a mirrored row
whose drains face its axis, or a row with a `/` break, splits its diffusion
inside the row and would falsely hold inner ends at the axis or break that the
rows can't butt); holding every source on its body at an end of a run of
diffusion, as it first did (a mirrored row's sources shared at the axis, which
butting would turn outwards, went unheld, and a source at the axis, which the
rows can't butt, was held); holding every source on its body, at an end or not
(a source between gates can't be butted); the placed blocks' sources too (a
parent can't butt its child's rows, and the child's sign-off holds them); the
finding where a row states nothing, rated Unchecked, as G28's are (the guideline
asks for butting where the block could, and a block states why it doesn't); one
reason for every block's declines (each block's constraint and cost are its own,
and unchanged results of a spec say nothing of latch-up, which no simulation
models); sky130A held to GF180MCU's rule as an estimate (no figure to estimate,
and SkyWater's practice is unknown).

## The source's distance to its taps

**A source off its body stands no further from the nearest tap of its region
than the rows stack a tap row beside its row: the check reads the block's own
fingers whose source and drain are off their body, and holds each finger's
source to the least gap that the rows' stacking gives its row's devices and that
tap as the rows build them, reading no metal of the cell, a guideline of
gf180mcuD's (14.3.4 item 3) that a block declines with its reason, unchecked on
sky130A.** GF180MCU's 14.3.4 item 3 asks to "Use butted source and substrate
contacts as much as possible. If because of required body bias reason they
cannot be butted then keep minimum distance between source active region and the
substrate-tap active regions", a guideline without a figure, which its deck
doesn't code (drm_16). Its first half is LU.8's, which the butted taps hold ("A
device at a row's outer end ...", above). The source taps' check (the crate
ledare/signoff/source_taps), in the sign-off checks' action, reads the second
as:

- a source that can't be butted: of a MOSFET of the block's own cell whose
  source and drain are two nets, neither its body's, as a tap butted to either
  would join it to the body; a source or a drain on the body is the butted
  taps';
- its active region: each finger's source's region of diffusion, across the
  channel's width, from its gate to the next gate of its row in its run, or to
  the run's end;
- the substrate-tap active regions: the taps of its region, as the tap distance
  reads a region (`tap` under p+ outside every n-well for a finger outside them,
  under n+ in the n-wells that touch for one in them), flat, a placed block's
  taps too, the nearest by the distance between the rectangles;
- the minimum distance: what the rows' stacking puts between the row's diffusion
  and a tap row beside it with no gap asked for (`stacking::least_gap`, the
  function that `native_offsets` stacks rows by), of the rows as the rows draw
  them (`_Rows`), at the poly and diffusion figures that the block states keep
  the PDK's least, which the cell records (`least_rows`, `scoped`): the finger's
  row, the one of the rows' transistor rows that the cell records as they
  finally stand (cell.proto's `TransistorRow`) whose diffusion holds its
  channel, each recorded row's fingers its own, as the rows draw it from its
  plan (`building::redrawn`), at its class's view (`Tech::of_class`, by its
  first device's class, as its frame was drawn; a tap row or a ring's column at
  the view under the MOSFET markers whose bands in its drawing cover it, and the
  stacking's least distance at the row's; where the row's markers and the tap's
  differ, as in a frame of two classes, the pair's own alone, each rule between
  their shapes at the larger of the two views', the n-well's figures by the well
  that the two alone would stand in, and each band that one stands under and the
  other not by its marker's enclosures and spaces, two rows of one well keeping
  no outside well's space between them, `rows::runs::pair_gap`, so that nothing
  of a third row, of another cell or of where the bands stand ever widens the
  allowance), its groups, flips, marks, dummies and butted taps, its regions
  drawn without a contact as the record lists them, their heads placed by the
  rows' rule (rows.md, "A row draws the shared regions that its plan names
  without a contact, ..."), every region contacted where it lists none, turned
  as it stands, its heads on the nets that keep single cuts one cut; and the
  tap, as the rows draw it where it stands in its cell: a tap row that the cell
  records of the rows' tap rows (`TapRow`), of its length (`mos::tap_row`), of
  its rows of contacts and its rail's height, as a block may state a rail taller
  or a matched group's net ask one; a guard ring's column, as the rows draw a
  ring's columns between its net's tap rows that the cell records
  (`rings::recorded`); or a butted tap, as its transistor row draws it from the
  plan that the cell records; a placed block's tap drawn again in the block's
  own cell, held to its drawing there, and placed in the top's by the block's
  placement. A butted tap of the source's own row stands where the rows butt it,
  against the row's diffusion, its least none; one of another row, a placed
  block's or across a passive row, stands as the rows stack its row, and on from
  that row's diffusion edge as far as the row draws it. Turned so that the tap
  stands above the row: across it where the tap stands beside the source's
  region, beyond its end along it where it stands beside its end, across it
  where it stands at a corner. Each row and tap so drawn again is held to what
  the cell drew there: the row's diffusion, with every rectangle of diffusion
  that the cell draws joined to it, along an edge alone too, so that no
  diffusion drawn against the row escapes, its contacts within their bound, and
  the tap's diffusion, exactly; and every other shape of either, on every layer
  that the stacking reads, its poly, heads' pads, straps, rails and the tap's
  contacts among them, within what the cell drew on its layer, as a shape larger
  than the cell's could only raise the limit, and a smaller one errs towards a
  finding, the safe side. Routing adds metal to the rows' and takes none away,
  so the rows' metal lies within the cell's, as it does on every block. The
  containment is of the cell's drawing on a layer as a whole, whoever drew it,
  and so can't tell a rebuilt shape's metal from routing's: a rail recorded
  taller than the rows drew it would pass where routing on its net covers the
  extra, which only a corrupted record or a recording bug could make, as the
  rows record what they draw and no builder records otherwise. Where a row or a
  tap isn't so held, the check reports that it can't measure the cell, naming
  the row or the tap (`RebuildError`), never a limit of another geometry's; so
  too a held finger whose channel no recorded row holds, and a nearest tap that
  no recorded row drew, which the check can't draw again: an error that no
  decline lifts, so a block whose held source stands nearest such a tap can't
  pass this guideline. On from the row's diffusion edge to the source as far as
  the source stands within the row as drawn again, so that a narrower finger's
  limit is as much further as its source is. The distance alone is measured of
  the cell, diffusion to diffusion, which routing doesn't draw. Every block's
  held sources on both PDKs stand at their least or beyond it, those that the
  rows stack beside a tap row at exactly it, and every row and tap that the
  check draws again is held to the cell's. A source further than that falls
  short: a stated gap between the row and its taps, a routing channel, another
  row or a passive row between them, or its nearest tap beyond its row's end,
  whatever routing joins the row to the tap or widens the metal of either. The
  finding is the device's, by its worst finger, with the distance as its value,
  that source's least as its limit and their ratio, at the middle of that
  source's diffusion where it has a tap, and of the device (`devices`) also
  where it has none, so that the sign-off view shows it, declined in its
  exceptions file (`guideline_decline`) with the block's reason. So the check
  holds what the rows can draw and the block chose, as the tap distance shares
  the rows' module of taps (layout/rows/taps/taps.rs): the tests' NMOS and PMOS,
  their sources off their bodies, beside their tap rows at the stacking's gap,
  turned up and down, a row of fingers of two widths, a mirrored row of two gate
  nets, `MA MB | MB MA`, whose devices' rows alone stand the tap 0.455 um nearer
  on gf180mcuD, and two frames' rows turned opposite ways whose diffusion shares
  a band, a butted row, `MS / MH`, whose butted tap is MH's source's nearest,
  and a placed block's tap row or butted tap that is, pass on both PDKs, each
  source at exactly the least that the rows stack it; and fall short with 2 um
  asked for between each row and its taps, with a wire on the tap's net from a
  gate's head to the tap, as narrow as the head or as wide as the tap is long,
  an unmatched device's gates' head 20 nm further from its tap than the rows
  stack it with a wire on its gate's net leaving the head towards the tap, a tap
  of four rows of contacts taller than its row is long 20 nm further, a frame's
  row 20 nm further than its own row stacks beside the other frame's, and,
  through the sign-off action, a finger 2 um wide 5 nm further than the rows
  stack it with poly to diffusion at the PDK's least as its block states, and
  the placed block's tap row or butted tap 20 nm further; and a row whose
  contact the cell lost, whose recorded plan is turned over, or whose head's pad
  or strap the cell drew 10 nm short, a tap row whose rail the cell records 2 um
  taller than it drew it, a drain whose diffusion the block draws on 300 nm
  towards the tap, joined along an edge, a butted tap drawn 20 nm off its row,
  and rows without their records, are the check's error, naming the row or the
  tap. sky130A answers it unchecked: SkyWater's latch-up rules beyond the tap
  distance are under NDA. *Rejected:* each device's row alone where the cell
  records the row's plan (a mirrored row's heads, or neighbours' on other gate
  nets, reach further: the folded cascode's cascodes were held to 1.03 um where
  the rows stack 1.385 um); the rows' figures, the descriptor's, whatever the
  block states (a block that keeps poly to diffusion at the PDK's least stacks a
  heads' side 10 nm nearer on gf180mcuD, which a source 5 nm further then hid
  in); a tap's way along by its longer side (a tap row of four rows of contacts
  over one finger is taller than long, and drawn the other way its array of
  contacts asked 0.235 um more); the rows by the bands that their fingers'
  channels share, before the rows that the cell records (two frames' rows that
  share a band were held to each other's plans, and neither to its own, the
  miller OTA's pair to 1.315 um where its row stacks 0.635 um); a row that the
  cell records no plan of held to its devices' rows (an estimate, short of the
  row's own where its heads reach further, and past it where separate rows share
  a band, so another row's limit); a source's place within its row by the
  diffusion that the cell draws joined to it (a drain that a block's
  `Layout.add` drew on towards the tap gave the source as much more allowance);
  the row's diffusion held exactly within its bound alone (diffusion drawn
  against the row, joined along an edge, escaped it); a butted tap as a tap that
  the rows didn't draw (a butted row's source nearest its own butted tap was an
  error that no decline lifts, though the rows drew it); a row or a tap drawn
  again unchecked, or checked on its diffusion and contacts alone (an unchecked
  reconstruction can silently supply another geometry's limit: a rail recorded
  taller than drawn, or a pad larger, raised it past a gap unseen); the PDK's
  least space between diffusion and a tap of the other implant (every row's gate
  poly, heads and straps stand between a source and a tap row beside it, so
  every source would fall short); the least over both sides of the row (a tap on
  its heads' side would fall short where only turning the row, a choice of its
  routing, puts one nearer); the furthest point of the source, as the tap
  distance measures (LU.3's and LU.4's bound, which `tap_distance` holds; item 3
  asks for the least distance between two active regions); every source, on its
  body or off it (LU.8's butted taps hold the former); a figure of Ledare's for
  the distance (the guideline states none, and Ledare chooses no figure that a
  PDK doesn't publish); the rows' own record of the gap that they stacked (a tap
  row beyond another row, or a row that `Layout.add` or a child's taps stand
  beside, would go unheld); the drawn shapes of the row and the tap, each
  conductor over their contacts whole (routing that runs on from a strap or a
  pad, or joins the row to its tap, would grow the least by as far as it runs
  and pass any gap, and did: the current DAC's bit-b switches read 1.905 um
  where they read 0.975 um), or with the routing clipped out by windows of what
  the rows draw (each window left a shape in: a feed as wide as the tap is long
  entered its rail whole, 3.645 um where the rows stack 1.255 um on gf180mcuD,
  and a wire leaving an unmatched head filled the matched pad's enclosure that
  the window allowed every device, 1.255 um for 1.14 um); the row's diffusion
  edge as every finger's (a narrower finger's source stands further from it by
  the widths' difference, which no tap row beside the row could close).

## The guard rings

**A guard ring's tap and its metal are each closed around the rows that it
surrounds, its tap of their region's type: `finish` reads the ring's taps and
`m1` on its net from the drawn cell, and holds each of its rows of transistors'
diffusion within the taps, no gap even at a corner's point, and within the
metal, each of its taps under its region's implant, outside n-wells or in one as
its rows are.** GF180MCU's DFM.9 ranks a ring of taps best around a device, a
guideline that its deck doesn't code (drm_16), and its IO.1(a2) asks for a "Non
broken" guard ring, which a block states (rows.md, "A block states a guard ring
around rows, ..."). `techniques::rings::unringed` holds the drawn cell to the
statement, as `unbutted` holds the rows' butted taps: of the taps on the ring's
net within its bound, whoever drew them, those of its region's type, under p+
and outside every n-well for the substrate's and under n+ in an n-well for a
well's, none touching the other implant; then that no path from beyond them all
reaches a row's diffusion without crossing them, a path between two that meet
only at a corner's point being one; and the same of its `m1` on its net, on its
own, as a ring whose metal is broken where its tap isn't stays connected around
the rest of it, which connectivity alone would pass. A tap of another type is
counted, and leaves the ring open of the right one. The checks that find the
rows by their bands of diffusion and taps read the cell without the ring's
columns, which span its rows (`techniques::rings::without_columns`, held by
`layout/finish/rings_tests.rs`). `check_placed_rows_test`'s rings
(`layout/draw`), NMOS and PMOS, on both PDKs, pass, and fall short with a column
taken out, stopped short of a tap row, or drawn over with the other implant or
an n-well, and with a column's metal beside the row taken out or cut below the
ring's top tap, the cuts under it too, its tap closed. That a block rings its
rows is its choice: DFM.9 orders layouts and avoids only a single tap, which the
rows' tap rows, spanning the rows, never draw, so no check holds a row without a
ring. *Rejected:* reading the ring from its declaration alone (a ring that
routing or a shape drawn by hand broke would pass); paths between cells side by
side only (they pass a ring whose pieces meet at a corner's point, which is no
ring of diffusion); holding every device to a ring (DFM.9 asks for none, and a
ring costs area that no spec rewards, as the blocks' measurements in
proposals/done/pdk_rules.md, G6, show).

**A stated guard ring holds as many contacts as fit in each of its sides, its
metal closed and as wide as the finished cell leaves room for, and leaves no
room beside it in the finished cell for another row of contacts: the guard
rings' check reads the rings that the cell records, a guideline of gf180mcuD's
(14.3.4 items 4 and 5), unchecked on sky130A, and holds no row without a ring.**
GF180MCU's 14.3.4 item 4, "Maximize the number of contacts and metal width in
all guard rings", and item 5, "Widen the widths of guard rings if found emptier
space after the complete block layout", are guidelines without a figure, which
its deck doesn't code (drm_16). The guard rings' check (the crate
ledare/signoff/guard_rings), in the sign-off checks' action, reads them from the
rings that `finish` records in the cell (cell.proto's `GuardRing`), as the
action reads the cell, not the rows, as the redundant cuts' check reads the
single cuts that a block states:

- item 4: each side holds as many contacts as the descriptor's largest array
  fits in it (`primitives.cuts`), a tap row's within its tap's enclosure, a
  column's within it across and along it from a contact's space beyond one of
  the ring's net's tap rows' contacts to a contact's space short of the next's,
  which the rows' columns fill (`rings::drawn`); where the PDK keeps a larger
  space in an array (GF180MCU's CO.2b) and the column's rows are as many as an
  array counts, at the array's space both ways and from the tap rows' contacts,
  with which its own may form one array as the deck reads one
  (`primitives::ring_space`); and the ring's `m1` on its net is closed around
  its rows, which `finish` holds too ("A guard ring's tap and its metal are each
  closed ...", above); and each side's metal, item 4's other half, as wide as
  the finished cell leaves room for: no strip of m1's least width beside it,
  outwards or inwards, as long as each stretch of it, stands within the cell's
  extent and keeps m1's space from every other net's m1, a side's metal being
  its stretches (`metal`): the ring's net's m1, clipped to its tap's span, so
  that a feed of the ring's net that runs on past the ring is no rail of it,
  sliced at its edges along the side into the most stretches over each of which
  one band across, the widest that overlaps the tap, covers it, each held with a
  strip as long as it, a rail of sections at different heights or wider along
  part of it so held stretch by stretch, every stretch, a widening, a jog and a
  feed across the rail among them, a feed's band the feed's, held as any other,
  which errs towards a finding; but where the ring's own other sides cross the
  side, its columns over a tap row's span and its net's tap rows' rails, as the
  cell records them, over a column's (`footprints`), whose metal runs on across
  it; and a side with no m1 over its tap along part of its span is a finding of
  its width that says so, never skipped. A side's metal is its tap row's rail or
  its column's, whose heights the routing sets and a block states
  (`rail_width`), so a ring drawn as the rows draw it falls short wherever the
  stacking leaves the rails room, as item 5's room is found only where the cell
  leaves it; the block widens the rails or declines the side;
- item 5: no side has room beside it, outwards or inwards, for another row of
  contacts: a strip a contact and its space wide along it, within the cell's
  extent, whose tap would keep the PDK's spaces from the cell's other shapes,
  its implant's reach from any diffusion, an n-well's space, or, of a well's
  ring, its n-well's enclosure, and whose `m1` its space from other nets'. A
  ring that a lowering spread from its rows, or that a cell's edge doesn't
  bound, falls short; the block widens it (`contact_rows`) or declines it. An
  item is the ring and what falls short, "pair_ring: left contacts", "pair_ring:
  metal", "pair_ring: top width", "pair_ring: top room", declined in the
  exceptions file (`guideline_decline`) with the block's reason. A side's
  contacts' finding has its contacts as its value and those that fit as its
  least (`at_least`); the metal's, a width's and a room's, whose rules state no
  figure, value, limit and ratio 0, their context saying what. A side's finding
  is at the middle of the side's taps, in the top cell's frame, so that the
  sign-off view shows it; the metal's, of the whole ring, has no point. That a
  block rings its rows is its choice, so the check holds only the rings that it
  states: DFM.9 ranks a ring best of a device's taps and avoids only a single
  tap, which the rows' tap rows, spanning the rows, never draw, and a row
  without a ring is no finding, G6's reading of it, which the user kept
  (2026-11-06). sky130A answers it unchecked: SkyWater's rules name guard rings
  only for its BJTs, which the descriptor doesn't have, and its latch-up rules
  are under NDA. The tests' rings, as the rows draw them on both PDKs, fall
  short of their metal's width alone, and of nothing where another net's metal
  takes that room, even with a feed of the ring's net over a rail past the ring,
  other nets' metal beside its ends; and fall short with a column's contact
  taken out, a piece of its metal taken out, a gap within a ring 2 um wide, a
  closed rail of two sections at different heights joined by a jog, with room
  beside them, a closed rail of a low section, a high one and between them one
  along half the tap across both heights, the room beside it alone, a rail of
  m1's least width either side of a square widening three times as wide, the
  room beside the widening alone, and a rail off its tap along half its span,
  closed above it. *Rejected:* holding every device to a ring (every block would
  decline it, as G3's butted taps, for a ring that no spec rewards); widening a
  ring where the check finds room, by the lowering (a ring's rows of contacts
  are the block's statement, which a search explores, and the room is known only
  once the routing is drawn); the metal at the tap's width (the rails' heights
  are the routing's, as a block states them, and a wider rail moves the
  picture's landings); the metal's width unchecked, as a check of the room
  beside the rails would find every ring (item 5's check of the room beside a
  side finds only the sides that have it, and so does the width's); room of any
  width beside the metal (a strip narrower than m1's least width is no metal
  that a rail could add, and it would find every ring whose neighbours stand a
  grid step past their space); the longest m1 over a side's tap as its rail (a
  feed of the ring's net longer than the ring took its place, and other nets
  beside the feed's ends hid the rail's room); skipping a side that no one band
  spans (a closed rail jogged between two heights went unheld, whatever room it
  left); the band that spans the whole side alone, where one does (a stretch of
  the rail wider than it went unheld beside its wider edge); skipping a stretch
  whose band holds its neighbours' as a jog, whatever its length, or where it
  runs no further along than across (a closed rail's long section across both
  heights, and a square widening, went unheld, and the room beside each with
  it); reading the rings from the rows in the sign-off action (it reads the cell
  and the circuit alone).

**A stated junction's second ring and the tap distance near it are held on the
finished cell where the PDK gives their figures: `finish` refuses a stated
junction in a row whose ring stands in no second ring, for each row that holds
its fingers, a second ring narrower than its width on a side or whose contacts
are no more than its ratio of its tap's area, a row's marked diffusion further
from its own second ring than the space; and, on the assembled cell, flat,
whoever states the junction, diffusion of the other polarity near a marked run
whose furthest point is further than the near figure from its region's taps'
contacts (G7 of proposals/done/pdk_rules.md).** GF180MCU's 14.3 asks a
forward-biased diffusion to "follow the I/O latchup rules", which its deck
doesn't code (the DRC package's coverage, "gf180-no-io-latchup-checks"), so
Ledare holds them, from the descriptor's figures (`LayoutRules.second_ring`) and
the drawn cell (`layout/finish/latchup.rs`), as the rings' rows draw them
(rows.md, "A ring may surround one ring of the other region's taps, ...").
sky130A gives no figures, its latch-up rules being under NDA, so `finish` asks
no second ring there. They are rules (the tables' "Rule"), which a block meets
by its statements, so `finish` refuses what falls short, as it refuses a stated
device outside a ring, and no exceptions entry waives it; the second ring's net
is the well bias's ("A second ring is held so too, ..."). `second_rings` reads
the module's own rows: each row that holds a stated device's fingers, as a
device split across rows stands in each row's ring, its marked runs in the row
held to that row's second ring, each ring's width and contacts measured once.
Each side's width is the widest strip along that edge of the ring's bound that
its drawn taps cover whole (`sides`); its contacts are those within its taps,
against their union's area; its space is from the bound of the row's marked runs
to the ring's hole on each side. `near_taps` reads the cell whole, its
children's shapes where they stand and on its nets (the placed cells' tree
walked by draw/finishing_cells.rs's `flattened`, as the intervening rows' check
reads it), and the drawn marker for the marked runs, so that a child's marked
run beside a parent's row, or a parent's beside a child's, which neither finds
alone, is held where they meet, in every `finish` on a PDK that gives the
figures; a marked run in an n-well is a PMOS's, outside one an NMOS's.

- **IO.2 and IO.4 hold the second ring alone (decided in G7's review,
  2026-11-06, pending the user's audit).** The tables call the second rings
  guard rings, IO.1 (a2)'s "an Nwell guard ring (Non broken NCOMP ring inside
  Nwelll)" and IO.3 (a2)'s "PCOMP guard ring outside Nwell", and the rules below
  them give "Minimum recommended Nwell guard ring width" and "Minimum
  recommended PCOMP guard ring width", where the first rings are a "Psub tap"
  (IO.1 a1) and an "Nwell tap inside the Nwell" (IO.3 a1). The text isn't wholly
  plain: 14.3.3 calls both "N+/Nwell guard rings and optionally by P+ guard
  rings". The other reading, both rings 2 um wide, would cost about 1.6 um a
  side more, a first ring of one row of contacts being 0.36 um wide on
  gf180mcuD.
- **IO.1 (b) and IO.3 (b) are measured as LU.4's tap distance is, to the
  furthest point (decided in G7's review, 2026-11-06, pending the user's
  audit).** They are latch-up tap distances of the same family as LU.3 and LU.4,
  "Max Nwell tap distance to PCOMP inside Nwell" and "Max P substrate tap
  distance to NCOMP outside Nwell", which one reading serves: the furthest point
  of each run of diffusion within the near figure's reach of a marked run, a
  rectangle's distance, from the contacts of its region's taps, around n-wells
  (layout/rows/taps/taps.rs, "The latch-up tap distance"). So a PMOS row within
  15 um of a marked NMOS holds every point within 2 um of an n-well tap's
  contacts, and a row of wide fingers needs a tap on both sides, which
  `finish`'s message says: latchup_test's PMOS of a finger 2 um wide beside its
  second ring, whose top tap was its only one, stood 3.36 um from it, and passed
  with a tap row above it too (finish/latchup_tests.rs's recordings of it,
  `near_one_side` and `near_both_sides`). The buck stage is the first block to
  meet it: its MP stands above the marked MN beyond the 15 um, MN's drains'
  track between them (blocks.md, "Buck stage"). latchup_test holds the rows'
  second ring at gf180mcuD's width, and, through `finish`, a marked child beside
  an inverter child and a parent's marked row beside one, each child passing
  alone; the crate's recordings of its placements (finish/latchup_tests.rs) hold
  the ring at gf180mcuD's figures (`second_drawn`), each figure that it falls
  short of (`second_short`), a ring in no second ring (`second_none`), a device
  split across two rings of which one stands in a second ring (`second_split`)
  and the PMOS beside it; ring_cases' double rings pass `finish`, DRC and LVS.
  *Rejected:* the nearest point, as the deck codes DF.13 (it grows a tap by the
  distance and passes a diffusion that touches the grown tap anywhere, which a
  "Max ... distance" doesn't bound for a wide diffusion, as for LU.3 and LU.4,
  above); a sign-off check of its own (its findings could be listed and
  accepted, where the rules ask the rings and a block meets them by its
  statements); the width from the rows' statement (a ring drawn over or broken
  by hand would pass).
- **A run of diffusion on both sides of an n-well's edge is held as both
  polarities, each side's rectangles to its own region's taps (decided in 19a's
  review, 2026-11-28, pending the user's audit).** `near_taps` took a run's
  polarity from its first rectangle's midpoint, so its verdict on a run whose
  rectangles' midpoints fall on both sides of the edge depended on their order.
  Held as both, the run reports whenever either side lacks its tap, whatever the
  order. No block has such a run: GF180MCU's DF.4c flags diffusion that
  straddles an n-well's edge, and the buck stage's runs each stand on one side.
  latchup_tests.rs holds both orders of such a run under either mark and both.
  *Rejected:* the first rectangle's polarity in a fixed order (a shorter, wider
  rectangle on the other side sorts first as easily); the side of the run's most
  rectangles (a side outvoted would go unheld).

## The U-shaped diffusion

**Every U of a block's own diffusion and taps is a finding of GF180MCU's SH.6,
the shallow ones too, which the package's guideline deck leaves out: the check
reads the outline of the block's own COMP, and a block declines each U by the
devices on its floor, with its reason; sky130A answers it unchecked.** SH.6 asks
for "No U-shaped COMP, especially when X \<1.0um and/or Y\<0.5um", a guideline.
The DRC package's guideline deck reports a U whose two walls are at least as
deep as its mouth is wide, so as not to read a short jog of an outline as a U,
which leaves out a U whose widths differ by less than its mouth: about 0.48 um
at the rows' narrowest mouth, a 0.28 um gate and poly's space to diffusion
either side, which "Y\<0.5um" names as especially bad. The rows draw a U
wherever a group of fingers narrower than both its neighbours has a "~" on each
side (rows.md, "A mark between two neighbours in a row's string states their
diffusion: ..."), shallow where the widths differ little, as the StrongARM's
dummy switches on gf180mcuD do, and on every narrow flared ("dog-bone") finger
between two taller flared pads (`w < pad_h`, mouth `L + 2 * neck`, walls
`pad_h - w`; SH.6 warns especially when `X < 1.0 um` and/or `Y < 0.5 um`, and
Ledare's `u_shaped_diffusion` check reports the U regardless of either
dimension, including long-channel devices where `L + 2 * neck >= 1.0 um`;
rows.md, "A row draws flared ("dog-bone") diffusion pads..."), including
generated row dummies (`dummies > 0`, reported under their generated names
`"dummy1"`, etc. with `devices = []` and `value` equal to that dummy's exact U
count); a shape that no row records may draw one too. Flared narrow fingers
receive no dog-bone exemption: blocks that intentionally use them on gf180mcuD
decline `u_shaped_diffusion` by exact U count (`at_most`) with their design
reason (naming `"dummy1"`, etc. for generated dummies).
ledare/signoff/u_shaped_diffusion/u_shaped_diffusion.rs, in the sign-off checks'
action, merges the block's own `diff` and `tap` into pieces, as a deck merges
COMP, and finds each edge of a piece's outline between two concave corners, the
U's floor, its walls of any depth; a hole's outline is no U's, as a ring is
SH.7's, which the deck checks, and the outline of a piece around a hole is held
as any other's. An item is the devices whose gates stand on the floor, joined by
"+" in order of their names, as a reference joins a group's members, "MD1",
"M7+MD7", or, where none does, the nets of the diffusion there, joined alike;
the rule states no figure, so a finding has limit and ratio 0, its value how
many Us its item names, which a decline pins as their exact count (`at_most`),
as the redundant cuts' decline pins its single cuts', so that a U more under a
declined item fails it, and its context the Us' mouths and walls. A finding also
gives the devices or the nets that its item names (`devices`, `nets`), but for a
dummy that a cell draws, which is no device of the circuit and which no view of
the layout's devices knows, and the middle of its first U's floor, so that the
sign-off view shows it. It holds the block's own shapes, as a placed block's are
its own layout's. A deep U is the deck's finding too, which a block declines by
its output's count; the check names its devices, which the count doesn't.
u_shaped_diffusion_fixtures_test.rs's dummy switch between two switches, "M1 ~
MD1 ~ M2", draws a U 0.5 um deep on both PDKs, turned up and down, a step
between two widths, a ring and an L draw none, a ring with a notch in its
outline one; and a second U under a declined item fails the decline
(u_shaped_diffusion_verdicts_test.rs). sky130A answers it unchecked: no rule or
guideline of SkyWater's names it. *Rejected:* the shallow Us alone (a deep U
would be declined by the deck's count alone, without the devices on it); a depth
or a mouth of Ledare's below which a U passes (SH.6's X and Y say where a U is
worst, and bound none); reading the Us from the rows' marks (a U of `Layout.add`
would go unheld, and the sign-off action reads the cell and the circuit alone);
refusing the marks that draw a U (a dummy switch between two switches on its
node needs them, rows.md); skipping a piece with a hole (the Us of a ring's
outline would go unheld); an item's finding without its count (a decline of one
U would accept any more under its item); carving out a dog-bone exemption for
narrow flared fingers (each gate between two flared pads is a real U-shaped COMP
outline under SH.6, which warns when `X < 1.0 um` and/or `Y < 0.5 um`, and
exempting it would hide genuine SH.6 geometry from review).

## The MOS capacitors' gate area

**A block's MOSFETs wired as capacitors, each with its drain and source on one
net and its gate on another, are held together, their gate areas summed over the
block and the blocks that it places, to one figure, Ledare's estimate on both
PDKs; a guideline, whose shortfall a block lists, or whose estimate it declines
or replaces, with why.** GF180MCU's 5.3 item 5 reads: "Since thin-gate-oxide
integrity is driven by random process defects, avoid using large gate oxide
areas as decoupling capacitors", with no figure of large, and SkyWater gives no
such guideline (proposals/done/pdk_rules.md, G19).
ledare/toolbox/signoff/mos_capacitors/mos_capacitors.rs, in the sign-off checks'
action:

- The total, not each device: a random defect fails the oxide wherever it lands,
  so the yield that the capacitors cost grows with their area together, and a
  figure per device would pass the same area split into devices in parallel.
  GF180MCU's bounds of one device don't answer it for that reason: MIMTM.8b's
  single MIM, at most 100 x 100 µm², allows MIMs in parallel, and a MOSFET's W
  and L against its class's model bins (G27) bound a finger.
- Drain and source on one net, the gate on another, whatever the body's net:
  under the well bias's rules a body is on a rail, so a capacitor between two
  other nets leaves its body there, and its oxide costs the same. A device whose
  gate is on that net too holds nothing across its oxide. A dummy switch, as the
  double tail's, counts: its oxide is a capacitor's.
- Every device class counts, thick oxide too: the guideline names thin gate
  oxide, but no source read gives a thick gate a lower defect density, so the
  check holds both alike, the stricter reading.
- It reads the circuit, flat, as the well bias does ("The well bias is held on
  the circuit, flat, ..."): a child's capacitors count in every parent that
  places it; when every counted MOS capacitor and dummy lies wholly in a single
  verified direct tested child under matching effective inputs with total gate
  area no larger than the child's own, the parent inherits that finding from the
  child, and otherwise lists the combined total as its own. With them, the
  dummies that each module's cell draws (`Geometry.dummies`), each on its
  module's nets with its gate on its bulk, which the action reads from the
  library that it is given: a dummy whose source and drain are on another net
  than its bulk is a capacitor in the silicon, though no netlist has it. A
  `schematic_only` sweep, which draws no cell, runs it on the netlists' devices
  alone. The blocks' sign-off tables put each block's total at 3.6 µm² at most,
  of 10,000: resistor_preamp's on sky130A, two dummies; the rest are dummy
  switches (2026-11-05).
- Its figure is 10,000 µm² on both PDKs, Ledare's rough estimate
  (`estimated_mos_capacitor_area`): a gate oxide's defect density of 0.1 a cm²,
  which a thesis gives as present-day devices' requirement (Bearda, KU Leuven
  and IMEC, 2001), at a yield loss of 1e-5, Ledare's choice, so that a chip of a
  hundred blocks loses 0.1 % to their MOS capacitors, by the Poisson yield,
  exp(-D0 A). A block whose use the figure doesn't fit declines it or gives its
  own, with why (pdks_and_tools.md, "Estimates").
- Its one item is "MOS capacitors", with `at_most`, the worst ratio to the
  figure that the block accepts, its finding of each of them that the circuit
  has (`devices`), so that the sign-off view shows them, not a cell's dummy. A
  circuit without one has no finding, and nothing for a decline to rest on; it
  takes no opt-out.
- A listed shortfall is a trade-off that a finished block accepts, as no foundry
  rejects a guideline.

*Rejected:* a figure per device (devices in parallel pass, at the same cost);
"not possible", for want of the PDK's figure (a search would take a MOS
capacitor of any area at no cost in yield, and a rule of thumb gives a basis:
proposals/done/pdk_rules.md, "Where a PDK gives no figure"); MIMTM.8b's 100 x
100 µm² as the figure (another dielectric, and a bound of one device); drain,
source and body on one net (under the well bias's rules, a rail's decoupling
capacitor alone: a capacitor between two other nets would pass); the schematic's
devices alone (a row's dummies on a signal net are capacitors that no netlist
has); thin oxide alone (no source gives a thick gate a lower defect density).

## The speed-critical fanout

**Each net that a block states speed-critical (`SpeedCritical`) is held to the
PDK's figure of the devices whose gates it may drive, each device once, its
placed blocks' through their ports: GF180MCU's 14.1.4.1 c's 10 on gf180mcuD, and
Ledare's estimate of it on sky130A; a guideline, whose shortfall a block
declines, or whose estimate it declines or replaces, with why, and where it
states no net, a line rated OK.** GF180MCU's 14.1.4.1 c reads: "In the event of
high fanout (>10), speed-critical circuits should preferably be partitioned so
that each driver has smaller number of fanouts", among its guidelines on hot
carriers (proposals/done/pdk_rules.md, G12). ledare/toolbox/signoff/
speed_critical_fanout/speed_critical_fanout.rs, in the sign-off checks' action:

- The nets are the block's statement (schematics.md, "A block states its
  speed-critical nets, ..."): which edges its use needs fast is the block's to
  say, as which of its devices match is, and no rule of Ledare's could tell it
  from the circuit.
- A net's fanout is the devices whose gates are on it, a MOSFET of several
  fingers, or a multiplier, counting once, as a logic gate's input counts once
  however its transistors are drawn: the guideline's "fanouts" are the inputs
  that a driver drives. A device whose source or drain alone is on the net, a
  resistor or a capacitor, is none.
- It counts through the hierarchy: a placed block whose port is on the net adds
  the devices whose gates are on the port's net within it, at every level, so
  that a net that drives its children's inputs counts them, as the driver sees
  them. A placed block's own statement is held within it, named by its path,
  `X1/clk`, as its own check holds it (and inherited from a verified direct
  tested child when its driven devices and fanout are no worse under matching
  effective inputs): a child's intents stay its own (schematics.md, "Coupling
  classifications use the typed intents API ..."), so a parent that drives the
  same net harder states its own net. It reads the circuit, as the well bias and
  the MOS capacitors do, and takes a module of SPICE text for its error.
- Its figure is the PDK's, read from its sign-off file
  (`SpeedCriticalFanout.limits.at_most`), 10, GF180MCU's "(>10)": 10 meets it
  and 11 falls short. SkyWater gives no guideline on fanout nor on hot carriers,
  so sky130A answers it unchecked and Ledare's rough estimate holds it there,
  GF180MCU's figure, another PDK's rule (`estimated_speed_critical_fanout`), as
  sky130A's tap contacts are held by LU.7 and its narrow poly by GF180MCU's 5.3
  item 4.
- An item is a stated net, with `at_most`, the worst ratio to the figure that
  the block accepts, in `guideline_decline` of its exceptions file, as the
  check's basis is a guideline, which no foundry rejects: a trade-off of a
  finished block. Every stated net is a finding, within the figure or not, so
  that the table's line gives the worst ratio, of the net, by the outermost
  module that has it, and of the devices whose gates it drives (`nets`,
  `devices`), so that the sign-off view shows them.
- A block that states no net has no stated net to check: no finding, its line
  OK, "No net stated speed-critical", as a block without a matched group has the
  matching test's, and nothing for a decline of the estimate to rest on; it
  takes no opt-out. An undeclared clock that drives twelve gates reads OK so:
  the check holds what the block states, as the matching test holds the groups
  that it states, and the line's words say that nothing was stated, so a reader
  sees the difference from a net within the figure.
- It counts the gates on the stated net itself, not through a resistor or a
  conducting channel: a net that a resistor or a pass device carries on to other
  gates is another net, which needs a statement of its own.

*Rejected:* every clock port speed-critical by its role, as clock ports are
aggressors (a block's clock may be slow, and a rule would decide for a block
what only its use knows); each finger, or each copy, a fanout (the guideline
counts a driver's fanouts, and a logic gate's input is one however wide); a
parent's net counting its child's statement (a child's intents stay its own, and
the child's own check holds it); "not possible", as the guideline asks for a
judgement (the block's statement is that judgement: proposals/done/pdk_rules.md,
"Where a PDK gives no figure"); sky130A unchecked, Unlisted, with no estimate (a
block that states a net would go unheld on one PDK, where GF180MCU's figure
gives a basis, as estimates.md's "Every gap with any basis gets an estimate" has
it); a block without a statement Unchecked (it would rate every block that
states no net as missing coverage, which changes the contract that the matching
test and the other checks of a block's statements follow, each holding what is
stated and rating a block that states nothing OK); Not OK (the user ruled it out
for what isn't checked: "unchecked should not result in a 'Not OK' rating");
counting through resistors and channels (where a net ends would be a judgement
of the check's, where the statement names the net whose driver is loaded).

## The routing over resistors

**Another net's conductor over or under a resistor's body is held of every
resistor of the classes that the PDK's answer names, matched or not, from the
drawn cell, a rule with no figure (SKY130's rcx.rst, of every res_high_po, a
guideline; GF180MCU, which asks it of matched resistors alone, answers it
unchecked; G4 of proposals/done/pdk_rules.md), and the coupling beside a body,
which neither extraction models, is left unmodelled.** SKY130's rcx.rst reads
"Routing and placement of devices over or under Precision resistors
(xhrpoly_X_X) should be avoided", as their coupling "is not included in layout
RCX", and neither Magic's extraction nor Ledare's models it. A hazard of the
catalogue, `routing_over_resistors`, which the PDK answers by the resistor
classes that its source holds (`ResistorClasses`, signoff.proto), sky130A's
`poly_high`, its res_high_po_0p35, as no class of Ledare's is another of
res_high_po's widths; the check, signoff/resistor_routing/resistor_routing.rs,
runs in the sign-off checks' action and reads the cell flat, each strip's body
as signoff/passive_units.py recognises it, as the matching test does, the
resistor that its cell records it of, or, in a cell that records none, the one
on its heads' nets ("A group of resistors or of capacitors is measured by the
same rules, ..."), and every shape of a net on a layer that cuts join, a MIM's
top plate, poly, and diffusion and taps, the conductors that GF180MCU's MP.10
names. A conductor on none of the resistor's terminals, a, b and its body, as
the cell names them, of resistors in parallel each its own, over or under any of
a body's area is a finding of its resistor, its ends on two nets or on one, as a
dummy strip's, whose body couples to what crosses it all the same, an item as
every check names a device ("R1", "X1/R1"), with how much of its worst strip and
on which layers and nets, at that strip's middle and of its resistor
(`devices`), so that the sign-off view shows it. It accepts none: rcx.rst gives
no figure, and any of a body under another net's wire is the routing that it
asks to avoid, where the matching test's no unrelated conductors accepts 1 % of
a matched device's area, a tolerance of its own. The finding is a guideline's,
which a block declines with why (`guideline_decline` in its exceptions file), as
a trade-off, or inherits from a verified direct tested child when the resistor
body, its crossings, and its covered fraction are no worse in the parent.
GF180MCU's MP.10 and 5.4 item 3 ask it of matched resistors alone, which the
matching test holds by the schematic's groups, so gf180mcuD answers it unchecked
with that reason. On today's blocks no strip of either PDK has another net's
conductor over or under it. What the check leaves, a body's coupling to what
stands beside it, stays unmodelled, as no sky130A block's spec shows a need: the
voltage divider's specs are DC; the low-pass filter's resistor and the Miller
OTA's RZ each meet a capacitor of 0.8 or 0.77 pF; and the resistor-load
preamplifier's two loads face each other along one strip's 5.38 µm, 0.48 µm
apart, at most about 0.2 fF by Magic's poly sidewall figure, where 1.9 fF more
between its outputs cost 2 % of a bandwidth that has 6.5 % to spare. A basis
exists if a block needs it: Magic's poly figures, and the res_high_po model's
split of a body's capacitance half to each terminal. The DRC package's guideline
deck reads the page's "xhrpoly_X_X" as the resistors under urpm, which Ledare
doesn't draw, and leaves li and m1 out, as a shape's net is no deck's to know
(PRECISION_ROUTING); the device details call res_high_po a precision resistor,
which Ledare's check holds. *Rejected:* the matching test, by an intent (rcx.rst
asks it of every res_high_po, which no group need name); the package's deck
alone (it holds no res_high_po, and no metal that a resistor's own net's could
be); 1 %, as the matching test's (a via's pad of another net over a strip, which
the guideline asks to avoid, would pass); every resistor class on every PDK
(GF180MCU asks it of none unmatched); holding it at the planning (the lowering
keeps no via off a strip, proposals/framework_feedback.md, "The lowering keeps
no via's pads off a matched strip", and a check is what holds a block's own
shapes too); a reader of a body's coupling to what stands beside it now (no
block's spec shows a need, and its extraction would be a proposal of its own, as
estimates.md's decision 10 decides of a reader that Ledare lacks).

## Deferred

- **The guidelines with a figure that the sign-off checks don't hold yet**:
  SKY130's preferred 100 µA per µm of a resistor's width.
  [proposals/done/signoff.md](../../proposals/done/signoff.md)'s step 8b-3
  builds it, as decided.
- **Extracting large hierarchies cell by cell**, for blocks of blocks too large
  to extract flat (see "Post-layout netlists of hierarchical layouts are
  extracted flat").
