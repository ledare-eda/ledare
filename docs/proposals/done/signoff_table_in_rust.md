<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the sign-off table in Rust

Status: done. Proposed on 2026-11-27, at `8c5643d32`, and accepted; MRs 1 to 14
are merged: the build runs the crate's binary, and table.py, table_test.py and
the parity tests are deleted ([MR 14](#mr-14-the-switch)). With them, C1, the
items' contract for a view ([The items' contract](#the-items-contract)), with
its gate follow-up and what an accepted item's bound bounds (decision 10). The
structure's gate, `gate::consistent`, stays, with C1's contract in it, held by
each table's consistency test. What it left to later is no step of it: the
families' copied helpers are shared (the crate's `places`, `worst`, `accepts`
and `estimates`); the sign-off view, the end state's fourth point, is built
(`ledare/view/signoff`, decisions/verification.md's entry on it); of the
reports' places that it parked for the view's work
([Risks and open questions](#9-risks-and-open-questions), 3), gaps 3 and 4 are
closed, gap 1 in part, and gap 2 is open; and three comments that name table.py
(ledare/pdk/signoff.proto, ledare/spec/holds.proto) wait for the next change of
their files, as [Docs and decisions](#8-docs-and-decisions-to-change) says.

The owner decided on 2026-11-26 to port the sign-off table to Rust now, ahead of
a sign-off view under `ledare/view`, a sibling of the spec view (the unmerged
branch `origin/t3/bench-view`, `ledare/view/spec`), with this requirement:

> the table and data that this view program reads is protobuf, with no major
> complex logic in the view program; the protobuf signoff data should (be made
> to) have what this needs.

So the end state is:

1. A Rust crate, `signoff_table` in `ledare/signoff/table`, composes for one
   process of a block the table's lines as one protobuf message (`ProcessTable`,
   [The data's proto](#3-the-datas-proto)): each line's words as the markdown
   has them today, beside the structure they were composed from, and every item
   of the check, with what a layout view can show it by.
2. A Rust binary renders the markdown from those messages, byte-identical to
   `table.py`'s for every block, variant and fixture.
3. `_signoff_table` in ledare/ledare.bzl runs the Rust binary; table.py and
   table_test.py are deleted.
4. Later, not part of this port: the view's Rust program reads the same messages
   and only draws.

Each claim below says how it is known: **(read)** from the code at `8c5643d32`,
**(ran)** from a command run in this worktree, or **(inferred)**.

## Decided

1. **Additions only until the last MR.** Each MR adds line families to the crate
   while table.py stays untouched and in use. A test of each table holds the
   Rust binary's markdown to table.py's ([The gate](#5-the-gate)). The last MR
   switches the macro and deletes the Python. The table is a binary that no
   action depends on, so nothing forces a state where Python calls Rust, and
   these MRs stay out of the Python that the layout_in_rust thread is changing.
   The layout_in_rust thread confirmed this shape on 2026-11-27.
2. **The table links the judging crates as libraries.** It isn't an action, so
   "No action's program contains a test's judging code" (verification.md)
   doesn't apply to it. Decided 18's "modes for the table" drop out, and the
   judges' programs need no structured mode for it (layout_in_rust thread,
   2026-11-27).
3. **Words and structure side by side.** Each line keeps its words as they were
   composed, beside the structure they were composed from. So the markdown can't
   change, and the view needs no parsing. Each composing function builds a
   sentence and its structure in one call, so the two can't drift; a test
   re-renders the kinds of sentence whose words follow from their structure and
   compares them with the stored words on every table
   ([Words from structure](#words-from-structure)).
4. **What the layout_in_rust thread ports, this port doesn't.** The rest of 16i,
   in that thread's order: (a) 16g MR 4, the poly checks' measuring and program;
   (b) the electromigration judge, signoff/electromigration/report.py; (c)
   signoff/poly_currents/poly_currents_reading.py; (d) report_files.py. The
   electromigration, poly current and narrow poly lines wait for (b) and (c) and
   come last. The table needs nothing of report_files.py (read: table.py doesn't
   import it; its `_binary`, table.py:4129, is its own).
5. **ledare/pdk stays Python.** check_estimates.py, estimates.py, pdk.py and
   signoff.py get no Rust form. The table reads what the build writes from them:
   an answers file of its own set, the estimates' listing as arguments, and the
   compiled descriptor ([Dependencies](#2-dependencies)).
6. **The table's text in layout_in_rust.md is ours.** This commit edits Decided
   18, 16i's entry and its 16i-15, "What stays Python", "Decisions to revise"
   and the "Not chosen" entries that name the table, each pointing here; the
   first MR carries them. 16i's entry also states what this port needs of that
   thread's coming judges, the electromigration judge's crate and the poly
   currents reading's: that each leaves its marks on a `&mut` report, or gives a
   plain function that does, beside what its binding needs, with a test in its
   package (agreed by that thread on 2026-11-27).
7. **The data's figures are doubles with their reports' units, not
   `ledare.Quantity`**, by the units decision's own scope, which MR 1 read
   whole. decisions.md says "Every figure that a spec compares or a block is
   given is a `ledare.Quantity` ... A new proto field of a figure, anywhere in
   Ledare, is one", and its full entries are in decisions/specs.md, "Quantities
   and units". The proposal that made the decision, proposals/done/units.md,
   keeps reports' records out of it: "A report's measurement keeps its value,
   its limit and its margins as doubles, of the one unit that the record states
   beside them" ("The registry", its first paragraph), and its reasons are the
   figures that specs compare and blocks are given, whose units nothing checked.
   This data's figures are a report's records copied for a reader to see, which
   no spec compares, no block is given and no loader reads, and their units are
   the reports' own words, some of which are no unit of the registry ("mA per
   µm", "times the least", "nA a square"). Every sign-off report proto since the
   decision of 2026-11-18 keeps doubles so too: diode_bias_report.proto
   (2026-11-18), readings.proto, symmetry_readings.proto and channels_part.proto
   (2026-11-26), and poly_currents_report.proto's `judged_ma_per_um`
   (2026-11-26). If the repo owner reads the decision as covering them, they
   become `ledare.Quantity` of dimension `"any"` before MR 2 fills any of them,
   which costs nothing now.
8. **The spec's shards reach Rust in binary, compiled by
   `//ledare/spec:report_compiler`, binary_proto's compiler of
   `ledare.SpecReport`, in actions that `_compiled_reports` in ledare.bzl
   writes**, the compiler and the action's code those of the spec view's branch,
   `origin/t3/bench-view`, so that the views and the table share them
   ([The spec's reports](#the-specs-reports)). Since then the one C++ compiler
   of tools/proto compiles them, by the descriptors of
   `//ledare/spec:spec_report_proto`, and `report_compiler` is gone
   (pdks_and_tools.md, "A textproto that the build compiles to binary is
   compiled by one C++ program ...").

## Where the code stands

Measured at `8c5643d32` (ran: `scratch/signoff_table_plan/sizes.py`, an `ast`
count; code lines exclude blank, comment and docstring lines):

| File | Lines | Code lines | Definitions or cases |
| -- | -: | -: | -: |
| ledare/signoff/table.py | 4,332 | 3,279 | 127 top-level definitions |
| ledare/signoff/table_test.py | 5,347 | 4,677 | 134 test cases in 13 classes |

**Tables.** Main has 146 sign-off tables, not the 52 and 223 that the brief
gives: 31 under `//blocks`, 113 under `//ledare` and 2 under `//framework_tests`
(ran: `bazel query 'attr(tags, "ledare_table", //...)'`, 146
`*_signoff_table_launcher` targets of 287 table launchers). verification.md's
"52 sign-off tables" (line 5279) is an older count.

**The table's own cost.** The Python table renders the inverter's, 92 rows on
two PDKs, in 0.13 s warm, over five runs, and 6.3 s on the first, cold run (ran:
`bazel run --script_path` of `//blocks/inverter:inverter_signoff_table`, every
report a disk-cache hit, then the script timed).

**Its fixtures' tests.** 17 `rendered_table_test`s, in ledare/tables and
ledare/tests' variant_test, estimates_test, scheduling_test,
transient_figures_test and known_failure_test, run the table's launcher and hold
some of its lines (read: `git grep rendered_table_test(`). They run whichever
binary the launcher names, so they hold the Rust one after the switch unchanged.

## 1. Inventory

Every top-level definition of table.py, grouped into families of lines and
shared helpers (read; sizes ran). "Reads" names the inputs; "BUILD" means the
block's LedareBlockInfo, as `_signoff_table_arguments` (ledare.bzl:6928) writes
it into the arguments file.

### Frame

| Definitions | Lines / code | Reads |
| -- | -: | -- |
| `parse` (254), `Process`, `Block`, `Options`, `main` (4314) | 122 / 107 | the arguments file (`arguments.expanded`): `--block`, `--layout`, `--spec`, `--diagram`, `--check`, `--unfinishing` (from `CHECKS`), `--unsimulated`, `--declined-estimate`, `--estimate-override`, `--estimate-figure`, `--transient-figure` (BUILD), `--process`, `--report`, `--listed`, `--listed-guidelines` |
| `Listed` (328) | 43 / 20 | the extracted `CheckExceptions` (`listing.listed`) and the BUILD's estimates and transient figures (`listing.taken`, `listing.transient_figures`, `spec_reading.unsimulated`) |
| `Reports`, `read` (4143), `_binary`, `_package`, `_located`, `_Report` | 116 / 98 | every binary report, the circuit (`Package`), the spec's shards (text format, `spec_reading.read`), KLayout's `drc.lyrdb` (`klayout_report.read_klayout_categories`) |
| `answers_of` (4223), `_ESTIMATED` | 15 / 12 | the PDK's descriptor and sign-off file, filled from every estimate of a check's figures (`check_estimates.filled`) |
| `render` (4231), `_rated`, `_cell`, `_INTRO`, `_ESTIMATES_INTRO`, `_OWN_TRANSIENTS_INTRO` | 137 / 128 | the lines; the intro's two optional sentences by `_rests` and `_OWN_TRANSIENTS` in any line's resting |
| `lines` (3447), `_MATCHING`, `_POSTLAYOUT` | 262 / 249 | assembles every family in order, maps guideline hazards' purposes (an inline dict, 3532), drops Unlisted lines, turns a guideline's Not OK into Not followed; reads the descriptor itself (`pdk_lib.load`, 3654) for G13's and the rows' figures |

### Shared words and rating

| Definitions | Lines / code | What |
| -- | -: | -- |
| `ratio` (475), `_worst` (579), `Worst`, `_at_worst`, `_named`, `_natural`, `_AT_FIGURE` | 85 / 56 | two significant figures; the worst ratio and every item at it, over first, in natural order; "which meets it within the tolerance ..." |
| `_and`, `_code`, `_join`, `_fails`, `_failing`, `_qualified`, `_unit`, `_title`, `_TITLES`, `_purposes` | 53 / 41 | words |
| `_accepts` (638), `_listing`, `_bound`, `_unfinished` | 65 / 51 | what the block accepts, by reason and bound; "Listing it marks the block unfinished" (reads `answers_reading.COUNTED`) |
| `_opted_out`, `_absent`, `_hooks`, `_refusals`, `_WELL` | 43 / 25 | opt-outs, nothing at risk, the DC states and activities read, the spec's refusals |
| `heading` (4043), `_rests`, `_AGAINST`, `_OWN_TRANSIENTS`, the rating constants, `Line` | 84 / 61 | each part's counts, "15 OK (2 against Ledare's estimates), 2 Not OK" |
| `_estimate`, `_taken` (1567), `_against`, `_rests_on`, `_meeting`, `_declined`, `_given` | 93 / 64 | what a line rests on of Ledare's estimates, and what the block takes of them: reads each report's `estimated` and the BUILD's declines, overrides and figures, scoped by each reader's listing (`*_estimates_listing.ESTIMATES`) |

### Families of lines

| Family | Definitions | Lines / code | Reads |
| -- | -- | -: | -- |
| DRC, deck hazards, LVS | `drc_verdict` (789), `_rules_result`, `drc_line`, `deck_line`, `lvs_line`, `left_out`, `_deck`, `_TOOLS` | 124 / 100 | DrcReport, KLayout's categories, the answers' `left_out.drc` and each deck hazard's `DeckRules`, source and guideline; listing for `drc` and each decked hazard; LvsReport |
| Matching | `matching_line` (991), `_matching_basis_lines`, `_waived`, `matching_left_out`, `_NO_UNRELATED` | 280 / 233 | MatchingReport; the answers' `left_out.matching`, `matching.sizes`, `matching.guideline_rules`; listing `matching`; the BUILD's estimates of the matching reader |
| Symmetry, drops, gaps | `symmetry_lines` (1223), `_symmetry_line`, `_drops_line`, `_drops`, `_units_rest`, `gaps_alike_line` (1247) | 186 / 157 | SymmetryReport; listing `symmetry`, `drops` and `drops` unchecked; SignoffReport's `stated_gaps_alike` |
| Electromigration | `electromigration_line` (1402) | 154 / 132 | ElectromigrationReport; the answers' `electromigration` source and guideline; listing and opt-out; the BUILD's estimates of the electromigration reader, with each estimate's unit |
| Sign-off report hazards | `signoff_line` (1680), `_stated`, `_stated_enclosures`, `_NONE_HELD` | 150 / 114 | SignoffReport's findings, errors, checked, estimated, stated and stated_matched_cuts by hazard; the hazard's answer's source and guideline; listing; `--diagram`; the BUILD's estimates of the signoff reader, scoped to the hazard |
| Voltages | `voltages_lines` (1923), `_voltages_line` (2129), `_own_transients`, `_voltage_part`, `_voltage_inventory`, `_VOLTAGE_PARTS` | 527 / 469 | VoltagesReport; the circuit (inventory); listing and opt-out; the BUILD's estimates of the voltages reader and transient figures |
| Resistor currents and their guideline | `resistor_currents_line` (2371) | 69 / 60 | ResistorCurrentsReport (two reports); listing and opt-out |
| Poly currents and narrow poly | `poly_currents_line` (2442) | 141 / 123 | PolyCurrentsReport (two); listing; the BUILD's estimates of the poly_currents and narrow_poly readers |
| Hot carriers | `hot_carriers_line` (2585), `_aging_critical` | 118 / 97 | HotCarriersReport; listing; the hot_carriers reader's estimates |
| Diode bias | `diode_bias_line` (2686) | 80 / 70 | DiodeBiasReport; listing; the voltages reader's estimates |
| High-voltage wells | `high_voltage_wells_line` (2789) | 52 / 49 | HighVoltageWellsReport; listing |
| Unanswered hazards | `_unanswered_line` (3065) | 27 / 21 | the answer's unchecked reason; listing; the hazard's own line, where it fails |
| Spec | `spec_line` (2843), `_resting`, `_chosen`, `_stressed` | 214 / 160 | the spec's shards before and after layout (merged, summarized); listing `postlayout`; `--unsimulated`; the BUILD's reasons for declined and overridden estimates |
| Spec-held guidelines | `spec_held_lines` (3393), `_resistor_size_line`, `_supply_wiring_line`, `_holding`, `_incomplete`, `_short`, `_held_by`, `_holds`, `_resistors`, `_supplies`, `_BEFORE`, `_AFTER` | 329 / 261 | the answers' `spec_held_guidelines`; the circuit; the descriptor's `simulation.mismatch_cells`; the spec's shards |
| G13 and the rows | `_g13_line` (3744), `_rows_line` (3810), `_G13`, `_ROWS` | 124 / 111 | SignoffReport's `g13_lines` and `stated_least_rows`; the descriptor's `layout.relaxed_*_percent` and sources; guideline declines (`G13`) |
| Package guidelines | `_package_guidelines` (3847) | 154 / 142 | DrcReport's `guidelines` (the DRC package's `Rule`s with places), the answers' `package_guidelines`, SignoffReport (statements, end-pad blockers), the extracted `GuidelineDeclines`; and in `lines`, the matched cuts' intent scope (`guidelines.scope`, 3617) |

Sum of code lines: 3,211 in definitions, the rest imports and the module
docstring.

## 2. Dependencies

Each module that table.py imports, what it uses of it (read: `grep` of
`<module>.<name>` in table.py), and what Rust on main gives (read: each crate's
`pub` items). "Binding" means the module is a Python wrapper over a crate;
"apply" means the crate returns marks or events that the Python replays on its
own message, which a Rust caller must apply itself (the layout_in_rust thread's
note): a small function in that crate, added in this port's MR with a test in
the crate's package. An edit of a judging crate reruns every test that links it:
its binding's tests and each block's test of its check.

| Module | Used | Rust on main | Missing for the table |
| -- | -- | -- | -- |
| `ledare.listing` | `listed`, `declined`, `overridden`, `taken`, `transient_figures`, `Entry`, `Taken.of`, `TransientFigure` | crate `listing` (ledare/listing.rs:290 `listed`, 435, 457, 498, 563 `taken`, `Taken::of`, 662 `transient_figures`, `Dict` keeps insertion order); binding | nothing |
| `ledare.arguments` | `expanded` | none | port: ~20 lines, with `python_format::splitlines` |
| `ledare.tables.table_file` | `write` | none | port: ~10 lines |
| `answers_reading` | `drc_problems`, `drc_findings`, `DrcFinding`, `DRC`, `COUNTED`, `as_taken`, `falls_short`, `signoff_problems` | crate `answers_reading` (answers_reading.rs:194, 213, 485, 553, 720); binding | apply: `as_taken` returns `AsTaken` (changes and kept findings, 707), which the table must apply to its copy of the report |
| `catalogue` | `hazards`, `decked`, `WHOLE` | crate `catalogue` (catalogue.rs:71 `read`, 101, 165, 62), on the catalogue's bytes as a `DynamicMessage` | nothing |
| `pool_reading` | `opt_out_verdict` | crate `pool_reading` (pool_reading.rs:233), `first_upper` (319) | nothing |
| `reading` | `symmetry_listing_of`, `parasitic_problems`, `rule_problems`, `drops_problems`, `SYMMETRY`, `DROPS` | crate `layout_reading` (layout_reading.rs:102, 163, 251, 447; 31, 32) | nothing (the table reads none of its marks) |
| `matching_reading` | `as_taken`, `mark_known`, `rules_of`, `problems`, `CHECK` | crate `matching_reading` (266, 132, 70, 581) | apply: `as_taken`'s `Taking`s and `mark_known`'s marks |
| `matching_rules.three_digits` | one call | crate `matching_rules::three_digits` (261) | nothing |
| `mirror_rules.DROPS` | a constant | `layout_reading::DROPS` (36) | nothing; mirror_rules.py stays, its API untouched (16j MR 7 is asked to leave it) |
| `voltages_reading` | `hold`, `judged`, `known_issues`, `coverage`, `figure_of`, `given_figure`, `cause`, `node_entry`, `percent`, `CHECK`, `READS`, `SUBJECT`, `KINDS` | crate `voltages_reading` (`hold` 547, `figure_of` 147, `given_figure` 188, `cause` 202; voltages_words.rs `percent` 169, `judged` 262, `node_entry` 296, `coverage` 329, `known_issues` 480) | `hold` mutates a copy and returns its events, dropping the copy: MR 10's `apply_held` makes them on the caller's copy; `known_issues` marks its `&mut` report in place already, as the Python replays its marks (MR 10 found, and holds by a test); `KINDS` is the crate's `kind`, private until MR 10 |
| `resistor_currents_reading` | `judge`, `KINDS`, `PREFERRED`, `CHECK` | crate (`judge` on `&Report`, `kind`) | apply: `judge` returns `Marks`; MR 12 added `apply_marks` |
| `high_voltage_wells_reading` | `judge`, `CHECK` | crate (`judge` on `&Report`) | apply: `Marks`; MR 12 added `apply_marks` |
| `hot_carriers_reading` | `judge`, `as_taken`, `findings`, `applied`, `CURRENT_FIELD`, `CHECK` | crate (`judge` on `&mut Report`, which it marks as it records events; `findings`, `finding`, `applied`) | nothing: MR 12's probe found the marked `&mut Report` the Python's replay on every report and mutation |
| `diode_bias_reading` | `judge`, `as_taken`, `CHECK` | crate (`judge` on `&mut Report`, which holds the diodes to the block's figures, returning `Marks`, whose `unchecked` it leaves to its caller) | MR 12 added `apply_marks`; `voltages_reading.KINDS` is `voltages_reading::kind`, which MR 10 made public |
| `guidelines` | `grouped`, `places`, `stated_width_why`, `stated_pad_why`, `stated_fill_why`, `measured_pad_blocker`, `listed_declines`, `scope` | crate `guidelines` (156, 183, 219, 489, 521, 504, `declines` 615, `scope` 667) | `listed_declines`' file reading (~20 lines) |
| `electromigration.report` | `as_taken`, `judge`, `judged_of`, `columns`, `item`, `wires_of`, `CHECK` | crate `electromigration_reading` (the layout_in_rust thread's (b), since this plan: `as_taken` and `judge` mark a `&mut` report as report.py replays them; `columns`, `judged_of`, `item`, `wires_of`, `describe`); binding | nothing (MR 13 verified the marks against the replay) |
| `poly_currents_reading` | `judge`, `as_taken`, `DROP_FIELD`, `NARROW`, `CHECK` | crate `poly_currents_reading` (the thread's (c): `judge` marks a `&mut` report; `judged_of`, `describe_run`); binding | nothing (verified alike) |
| `drc.klayout_report` | `read_klayout_categories` | none: 32 lines of `xml.etree` | ours: ~40 lines on `roxmltree`, which `@crates` pins already (MODULE.bazel:348) |
| `spec.reading` | `merge`, `problems`, `expectations_of`, `describe_unsimulated`, `describe_condition`, `item`, `resting`, `unsimulated`, `read`, `POSTLAYOUT` | crate `reading` (//ledare/spec:reading_rust: `merges::merge` 130, `words::problems` 673, `describe_unsimulated` 585, `describe_condition` 138, `item` 661, `resting` 220, `UNSIMULATED` 32) | `unsimulated` and `expectations_of` parse arguments in Python (~30 lines): port; `read` parses text format, which no Rust here does (below) |
| `spec.reports.summarize` | one call | crate `reports` (`summaries::summarize` 168, `decoded` 30) | nothing |
| `pdk.check_estimates`, `pdk.estimates`, `pdk.pdk`, `pdk.signoff`, the seven `*_estimates_listing` | `filled`, `load`, `Listed`, `pdk.load`, `signoff.load` | no Rust form, by decision | read the build's files instead (below) |
| `quantity.value_in` | the high-voltage well rule's `above` in V | crate `quantity` | nothing |
| the `*_pb2` modules | messages and enum names | each has a `*_rust_proto` crate | enum value names (`GuidelinePurpose`, `Holds`): by the descriptors' reflection or a match with no `_` |

### The answers: a set of the table's own

table.py fills the whole catalogue from every estimate of a check's figures
(`answers_of`, table.py:4223, over `_ESTIMATED`, the union of the seven readers'
listings). The build's answers files (ledare/pdk/answers.bzl, step 14b) are
scoped to their readers: `signoff` fills the catalogue from the signoff reader's
estimates alone, `matching` from matching's, and so on; `voltages` and
`electromigration` hold the descriptor's answers alone (read). None is the
table's catalogue, and a hazard's answer depends on its estimate's fill: an
estimate turns an `unchecked` answer into figures, which decides how the line is
built (table.py:3549).

So MR 1 adds a set to `ANSWERS`, `table`: the catalogue, filled from every
estimate of a check's figures of the PDK in their names' order, as no block
takes one, which is what `check_estimates.load` gives (it sorts the names,
check_estimates.py:168). It needs `answers_inputs` to take every reader
(`estimates_read_by` over every reader of `ESTIMATE_READERS`, or a sibling of
it), and `answers_test.py` (which holds each file to the in-process fill) holds
the new file to `answers_of` too. The table reads
`//ledare/pdk:<pdk>_table_answers` (a `SignoffAnswers`), typed for the fields
that it names and by `catalogue::read` for the hazards. Two new actions; nothing
reruns (inferred: an added dict entry changes no other action's command line).

### The rest of ledare/pdk's

- **The estimates' listing.** `_taken` (table.py:1567) scopes what the block
  takes by a reader's listing; `_given` reads an estimate's unit
  (electromigration, table.py:1475). `_signoff_table_arguments` writes, for the
  Rust binary alone, each estimate of a check's figures as
  `--estimate=<name>|<pdks>|<answers>|<unit>` and each reader as
  `--estimate-reader=<reader>|<answers,...>`, from `ESTIMATES` and
  `ESTIMATE_READERS` in listing.bzl. An edit of `ESTIMATES` reruns the table
  alone. No generated Rust listing.
- **The descriptor.** `lines` reads `relaxed_*_percent` and their sources, and
  `simulation.mismatch_cells` (table.py:3654, 3291), from
  `_main/ledare/pdk/<pdk>.binpb` (pdk.py:282). The Rust binary reads the same
  file, `//ledare/pdk:<pdk>_descriptor_binpb`, by `--descriptor=<pdk>|<path>`.
  The relaxed figures are proto3 `optional` (pdk.proto:646, 670, 677, 713), so
  `HasField` is an `Option`.

### KLayout's report

`read_klayout_categories` (klayout_report.py:27) reads `drc.lyrdb` in the DRC
action's directory and gives every category's dotted path, sorted; the table
passes them to `drc_problems` as the rules that a deck checked. A function of
~40 lines in the crate, on `roxmltree`, with a test against the Python on every
block's `drc.lyrdb` in MR 1's probe. It refuses a document type and a second
byte order mark, where `roxmltree` and ElementTree read otherwise (a default
`xmlns` attribute, an entity's `&#13;`; MR 1's review, 2026-11-27): none of the
216 reports of the blocks and fixtures has a document type. Putting the
categories in DrcReport instead would rerun every block's DRC adapter and change
the DRC test's reading too, for no gain to the table.

### The spec's reports

The spec check writes each shard as text format, `<name>_<shard>.txtpb`
(ledare/spec/report.bzl:46), and the table parses it with Python's
`text_format.Parse` (spec/reading.py:322). No Rust reader of text format exists:
ledare/spec/text_format.rs writes it only, ledare/exceptions/textproto.rs reads
`Exceptions` alone, and buffa's `text` feature is off (read: MODULE.bazel pins
`buffa` 0.9.2 with its default features), its generated types implementing text
format only where the codegen enables it too (read: buffa 0.9.2's
`src/text/mod.rs`). Turning both on would rebuild every Rust proto crate and so
rerun every Rust program's actions (inferred).

The spec view's branch solved this already: it compiles each report shard to
binary with tools/proto's `binary_proto` (`report_compiler` in
`origin/t3/bench-view`'s ledare/view/spec/BUILD.bazel, `_view_checks` in its
ledare.bzl), which already compiles every PDK file. MR 1 brings that to main,
the same code wherever the mechanism isn't the view's own:

- the compiler, the same `py_binary` of `//tools/proto:binary_proto.py` with
  `spec_report_py_pb2`, as `//ledare/spec:report_compiler`, in the package of
  `SpecReport`, rather than ledare/view/spec, which main doesn't have;
- the action, as `_compiled_reports(ctx, check, reports)` in ledare.bzl, the
  loop of the branch's `_view_checks` with its arguments, mnemonic
  (`BinaryProto`), progress message and outputs' names
  (`<label>_<check>_report_<shard>.binpb`) as they are, which a rule with a
  `_report_compiler` attribute calls: the Rust table's arguments' rule, with
  `<pdk>_spec` and `<pdk>_postlayout` as its checks, as it names every
  process's.

Each rule compiles the shards that it reads, as the branch's views do, so the
table's compile and a view's are two actions of the same block's shards; a
target of a block's compiled shards that both read would save one, and is the
view's to make if it wants it. New actions only; no spec check reruns. What the
branch drops or changes when it rebases is in MR 1's description: its own
`report_compiler`, its `_report_compiler`'s default, and optionally its loop,
for a call of `_compiled_reports`.

### The circuit

`--report=circuit|...` is the layout action's `Package` (ledare.bzl:6963). The
table walks it for the voltage rows' inventory, the resistors' classes and the
top's supply ports (table.py:1893, 3151, 3174). `circuit_rust_proto` decodes it;
the walks are ours.

### If the crates had to run as processes

Settled as linking. Had it been processes, the table would wait for 16i's Rust
programs of reading.py and answers_reading.py, which don't exist yet, each judge
would need a mode that writes its structured result, and the table would parse
those results: another proto per judge and a mode MR per judge in the
layout_in_rust thread.

## 3. The data's proto

`ledare/signoff/table/signoff_table.proto`, in the package of the crate that
fills it, `package ledare.signoff.table`. proto3, as the framework's protos are
(decisions.md, "Protobuf for Ledare's own data formats"). Each field's comment
names the table.py functions whose Rust fills it. Lines and items keep their
order, as repeated messages, not maps. A figure here is a plain `double` with
its `unit`, where a report gives one, as the reports carry them (Decided 7). The
text below is the proto as MR 1 planned it; the file is the proto as it stands,
and its comments of `Item` and `Place` the items' contract that C1 settled
([The items' contract](#the-items-contract)).

```proto
// One process of a block's sign-off table, as the crate `signoff_table`
// composes it from the checks' reports, the PDK's answers and what the block
// lists, and the table's renderer writes it as markdown
// (docs/proposals/done/signoff_table_in_rust.md). Each line keeps its words as
// composed beside the structure that they were composed from, so that the
// markdown is the words and a view reads the structure without parsing them.
// Each field's comment names the functions of table.py whose port fills it,
// family by family, as the port's MRs move them.
//
// Its figures are doubles, each with the unit that its report states beside
// it, as the reports' own are, not `ledare.Quantity`: they are a report's
// records, which proposals/done/units.md keeps so ("A report's measurement
// keeps its value, its limit and its margins as doubles, of the one unit
// that the record states beside them"), copied for a reader to see, which no
// spec compares and no block is given (proposals/done/signoff_table_in_rust.md,
// "Decided").
syntax = "proto3";

package ledare.signoff.table;

// What the renderer reads: a block's or a variant's processes.
message SignoffTable {
  // The table's binary, "//blocks/inverter:inverter_signoff_table", which the
  // first line names (`render`).
  string target = 1;
  // The block, "//blocks/inverter:inverter" (`render`, `--block`).
  string block = 2;
  // Each process, in the block's order (`render`).
  repeated ProcessTable processes = 3;
}

// One process's table (`lines`, `heading`).
message ProcessTable {
  // "sky130A" (`--process`).
  string pdk = 1;
  // Rules, then Guidelines where a line is of them (`render`).
  repeated Part parts = 2;
}

// Rules or guidelines: a heading and its lines.
message Part {
  Basis basis = 1;
  // The heading's counts in words, after "## <pdk> <part>: ", "15 OK (2
  // against Ledare's estimates), 2 Not OK"; "" where none (`heading`).
  string summary = 2;
  // The same counts, a rating each, in the heading's order (`heading`).
  repeated Count counts = 3;
  // Every listed line, in the table's order (`lines`); none Unlisted.
  repeated Line lines = 4;
}

message Count {
  Rating rating = 1;
  int32 lines = 2;
  // Of them, those against Ledare's estimates, and those with transients
  // against the block's own figure (`heading`'s `against` and `own`).
  int32 against_estimates = 3;
  int32 own_transients = 4;
}

enum Basis {
  BASIS_UNSPECIFIED = 0;
  // In the Rules part (`Line.basis` "rule").
  RULE = 1;
  // In the Guidelines part: a guideline's answer, a guideline deck's output,
  // G13's and the rows' figures, a spec-held guideline (`Line.basis`
  // "guideline").
  GUIDELINE = 2;
}

// A line's rating (table.py's OK, NOT_OK, NOT_FOLLOWED, UNCHECKED,
// UNSUPPORTED; Unlisted lines aren't kept).
enum Rating {
  RATING_UNSPECIFIED = 0;
  OK = 1;
  NOT_OK = 2;
  NOT_FOLLOWED = 3;
  UNCHECKED = 4;
  UNSUPPORTED = 5;
}

// Which kind of line it is, by the function that made it.
enum Family {
  FAMILY_UNSPECIFIED = 0;
  LAYOUT = 1;              // `lines`, a block without a layout
  DRC = 2;                 // `drc_line`
  DECK = 3;                // `deck_line`, a hazard that a deck answers
  LVS = 4;                 // `lvs_line`
  MATCHING = 5;            // `matching_line`, `_matching_basis_lines`
  SYMMETRY = 6;            // `_symmetry_line`
  DROPS = 7;               // `_drops_line`
  GAPS_ALIKE = 8;          // `gaps_alike_line`
  SIGNOFF = 9;             // `signoff_line`
  ELECTROMIGRATION = 10;   // `electromigration_line`
  VOLTAGES = 11;           // `voltages_lines`, `_voltages_line`
  RESISTOR_CURRENTS = 12;  // `resistor_currents_line`, both keys
  POLY_CURRENTS = 13;      // `poly_currents_line`, both keys
  HOT_CARRIERS = 14;       // `hot_carriers_line`
  DIODE_BIAS = 15;         // `diode_bias_line`
  HIGH_VOLTAGE_WELLS = 16; // `high_voltage_wells_line`
  UNANSWERED = 17;         // `_unanswered_line`, and a hazard that the
                           // descriptor doesn't answer (`lines`)
  SPEC = 18;               // `spec_line`, and a block without a spec
  PACKAGE_GUIDELINE = 19;  // `_package_guidelines`
  G13 = 20;                // `_g13_line`
  ROWS = 21;               // `_rows_line`
  SPEC_HELD = 22;          // `_resistor_size_line`, `_supply_wiring_line`
}

message Line {
  Family family = 1;
  // The check's key: "drc", "lvs", "matching", "symmetry", "drops",
  // "gaps_alike", a hazard's field ("tap_distance", "voltages",
  // "preferred_resistor_currents"), "spec", a guideline deck's published ID
  // ("DF.1b"), G13's kind ("g13", "g13_end_cap", "g13_enclosure",
  // "g13_space"), the rows' layer ("rows_poly", "rows_diff"), a spec-held
  // guideline's kind ("RESISTOR_SIZE"). Every line function.
  string key = 2;
  // A voltage row's part, "gate and channel" (`voltages_lines`); "".
  string part = 3;
  // The check in words, "Tap distance", "Voltages: junctions" (`_title`, each
  // line function, `_matching_basis_lines`' rename, the package's titles).
  string check = 4;
  Basis basis = 5;
  Rating rating = 6;
  // What follows the rating, as composed: "V_GB against Ledare's rough
  // estimate", "with Ledare's estimated resistor mismatch; before layout,
  // ..."; "" for none (`_rests_on`, `resting` of `_voltages_line`,
  // `_units_rest`, `_resting` and the netlists' words of `spec_line`).
  string resting = 7;
  // Its clauses, which "; " joins into `resting`.
  repeated Resting rests_on = 8;
  // Whether the heading counts it against Ledare's estimate: `_AGAINST` in
  // `resting` (`heading`).
  bool against_estimate = 9;
  // Whether the heading counts it with transients against the block's own
  // figure: `_OWN_TRANSIENTS` in `resting` (`heading`).
  bool own_transients = 10;
  // Whether it rests on an estimate or on the block's own figure in its
  // place, which adds the introduction's sentence (`_rests`, `render`).
  bool rests_on_figure = 11;
  // The Result cell's words, as composed, before `_cell` (every line
  // function; `lines` appends the matched cuts' intent scope).
  string result = 12;
  // Its parts in order, each a sentence's words and structure, which
  // `_join` joins into `result` where `joined`.
  repeated Sentence sentences = 13;
  // Whether `result` is `_join` of `sentences`' words; not of a result made
  // otherwise ("Unchecked, as its exceptions file lists: <why>", kept as it
  // is, a final full stop too: `_opted_out`).
  bool joined = 14;
  // The "What checked it" cell's words, as composed, before `_cell`.
  string by = 15;
  CheckedBy checked_by = 16;
  // Every item of the check that the line rates, in the report's order: not
  // only those at the worst ratio.
  repeated Item items = 17;
}

// A clause of what a line's rating rests on.
message Resting {
  string words = 1;
  enum Kind {
    KIND_UNSPECIFIED = 0;
    AGAINST_ESTIMATE = 1;     // "<holds> against Ledare's rough estimate" (`_against`)
    AGAINST_OWN_FIGURE = 2;   // "... against the block's own figure, in place of Ledare's estimate"
    OWN_TRANSIENTS = 3;       // `_OWN_TRANSIENTS` (`_voltages_line`'s `resting`)
    UNITS = 4;                // a passive group's units' spread (`_units_rest`)
    MISMATCH = 5;             // the spec's mismatches of Ledare's choosing (`_resting`)
    NETLIST = 6;              // a run's netlist, "before layout, without ..." (`spec_line`)
  }
  Kind kind = 2;
  // What of the line it holds: "V_GB", "the 125 °C limits", "`contact`",
  // "the width"; "" for the whole line (`_rests_on`'s `what`).
  string holds = 3;
  // The estimate's name, where one is (`EstimatedFigure.estimate`).
  string estimate = 4;
}

// A part of a line's result.
message Sentence {
  // Its words, as composed, before `_join` strips them.
  string words = 1;
  oneof of {
    // "Fails: <problem>; <problem>", the test's words (`_fails`, `_failing`).
    Failure failure = 2;
    // "Worst 0.88 of 6 µm, `M6`" (`_at_worst`; the least forms of
    // `signoff_line` and narrow poly).
    Worst worst = 3;
    // "Accepts ...: <why>" (`_accepts`, `_stated`, `_stated_enclosures`,
    // `_g13_line`, `_rows_line`, `_package_guidelines`, `_waived`'s waivers,
    // the voltages' accepted statements).
    Acceptance acceptance = 4;
    // "Listing them marks the block unfinished: ..." (`_unfinished`), and the
    // spec's "Leaving them out marks the block unfinished: ...".
    Unfinishing unfinishing = 5;
    // What the check left out, with why (`left_out`, `matching_left_out`,
    // "`capm` unchecked: no source limits it", "Unchecked: <why>",
    // `_refusals`, "Over the activity slewing, unchecked: ...", "`M1/M2` not
    // checked: ...", `spec_reading.describe_unsimulated`).
    LeftOut left_out = 6;
    // An estimate that the line holds: met by every item where the line is
    // Not OK for another reason (`_meeting`), declined (`_declined`), or
    // given in its place by the block (`_given`).
    EstimateNote estimate = 7;
    // Any other sentence, words alone: a lead ("No violations", "Every rule
    // met", "None falls short", "No diode"), and the families' own sentences
    // (matching's inner shortfalls, the voltages' transients, the spec's
    // chosen mismatches and stresses, the end pads' blockers, ...).
    Note note = 8;
  }
}

message Failure {
  // Each problem, in the test's order (the judging crates' verdicts).
  repeated string problems = 1;
}

message Worst {
  // The ratio to two significant figures, "0.88", "1.0", "∞" (`ratio`); of a
  // figure that is a least, the value's to it.
  string ratio_words = 1;
  // The ratio before rounding: the most, or of a least the least, of the
  // items that decided it (`_worst`, `signoff_line`, `poly_currents_line`).
  double ratio = 2;
  // Whether the figure is the least that the value may be ("Worst 1.1 of at
  // least 3 %"; `SignoffFinding.at_least`, narrow poly).
  bool least = 3;
  // The figure in words, without "at least ": "6 µm", "3.63 V", "its
  // limit", "their figures", "its figure, 0.5 of its class's most V_DS".
  string figure_words = 4;
  // Where one figure holds every item at it, its value and unit; 0 and ""
  // where the words say "their figures" or "its limit".
  double figure = 5;
  string unit = 6;
  // Every item at the worst ratio, those over their figures first, each in
  // natural order (`Worst.items`).
  repeated string items = 7;
  // Of them, those above their figure that meet it within the tolerance of
  // the analysis that gave them (`Worst.within`).
  repeated string within = 8;
}

message Acceptance {
  // What the block states it with: "known_violation" (its exceptions file),
  // "guideline_decline", "redundant_cuts" (single cuts that its cells or its
  // parameters state), "no_matched_enclosures", "least_widths",
  // "least_end_caps", "least_enclosures", "least_spaces", "no_end_pads",
  // "no_notch_fill", "waiver" (a matching keep-off's), "forward_bias" (a
  // stated junction's).
  string statement = 1;
  // Why, as the block gives it (its exceptions file, its BUILD or its
  // cells' statement).
  string why = 2;
  // Each item that it accepts; none where it accepts a count alone.
  repeated AcceptedItem items = 3;
  // The count that it covers where it names no item: G13's "Accepts
  // least_widths (36)", a guideline decline's unexplained findings.
  int64 count = 4;
}

message AcceptedItem {
  string item = 1;
  // The bound of a known_violation, as listed (`listing.Entry.at_most`); unset
  // where it states none.
  optional double at_most = 2;
  // Whether the bound is of a figure that is a least, so that it reads "at
  // least <1/at_most> of the figure" (`_bound`).
  bool least = 3;
  // The bound in words, "at most 1.25", "at least 0.89 of the figure", "2 Us"
  // (`_bound`); "".
  string bound_words = 4;
  // What the parenthesis adds otherwise: "2 violations" (`_rules_result`), a
  // node and its cause, "193 cuts of 14 devices".
  string detail = 5;
  // Single cuts: how many, and the routing's vias that drew them
  // (`StatedSingleCuts.cuts`, `.at`; `_stated`).
  int64 cuts = 6;
  repeated string at = 7;
  // A statement of a placed block's, by its path (`StatedMatchedCuts.path`,
  // `StatedLeastRows.path`), and its devices (`StatedMatchedCuts.devices`);
  // a matching waiver's drawing, "" of the cell's own (`MatchingWaiver`).
  string path = 8;
  repeated string devices = 9;
  // Why the block accepts this item, where the reason is the item's own
  // rather than the acceptance's (`Acceptance.why`): of a junction that the
  // block states forward-biased, its statement's (`ForwardBiased`, the
  // voltage finding's `stated`), which the row's words don't say
  // (`voltages_line`); "" else.
  string why = 10;
}

message Unfinishing {
  // The check whose listing marks the block unfinished, or "unsimulated".
  string check = 1;
}

message LeftOut {
  // What is left out: layers, quantities, items, groups, "Density",
  // "Non-minimum size", "No DC state", the activities.
  repeated string what = 1;
  // Why, as the report, the PDK's answer, the spec or the block says it.
  string why = 2;
  // Whose reason it is.
  enum Whose {
    WHOSE_UNSPECIFIED = 0;
    PDK = 1;     // the PDK's answers (`Signoff.left_out`, an unchecked answer)
    REPORT = 2;  // the check's report (no source limits it, no figure for it)
    SPEC = 3;    // the spec refuses it (`_refusals`)
    BLOCK = 4;   // the block declines it, or leaves it unsimulated
    LEDARE = 5;  // Ledare can't check it yet (a group not compared)
  }
  Whose whose = 3;
}

message EstimateNote {
  string estimate = 1;
  enum Kind {
    KIND_UNSPECIFIED = 0;
    MET = 1;       // `_meeting`
    DECLINED = 2;  // `_declined`
    GIVEN = 3;     // `_given`
  }
  Kind kind = 2;
}

message Note {}

// What checked the block, beside the words of `Line.by`.
message CheckedBy {
  // The decks that ran, with their options (`_deck`, `drc_line`,
  // `deck_line`).
  repeated Deck decks = 1;
  // The figures' sources, each with whether it states them as a guideline
  // (`_qualified`; the answers' and the reports' `source`, a voltage row's
  // findings' `sources`).
  repeated Source sources = 2;
  // What kind of figures they are, "limits for a device's life", "model
  // validity, not limits for a device's life" (`voltages_reading.KINDS`,
  // `resistor_currents_reading.KINDS`); "" of a rule's.
  string kind = 3;
  // Each of Ledare's estimates that the check held, with what the block
  // takes of it (`_estimate`, `_taken`, `_given`, `_declined`).
  repeated HeldEstimate estimates = 4;
  // What the check measured, "each resistor's current per µm of its width",
  // "the use's highest supply, 3.63 V, against each class", "`V_GS`, `V_GD`,
  // `V_GB` and `V_DS`" (each line function's `by`).
  string measured = 5;
  // The DC states, the activities and the conditions that it read
  // (`_hooks`; each report's `states`, `activities`, `conditions`).
  repeated string states = 6;
  repeated string activities = 7;
  string conditions = 8;
  // A guideline's purposes, in words (`_purposes`, `lines`' inline map, the
  // package's outputs' purposes).
  repeated Purpose purposes = 9;
  // The guideline deck's published ID, where the line is a deck output's
  // ("DF.1b"; `_package_guidelines`).
  string deck_guideline = 10;
  // The matched or mirrored groups named, with their levels ("M1/M2",
  // "precise"; `matching_line`, `_symmetry_line`, `_drops_line`).
  repeated Group groups = 11;
  // Where nothing is at risk, the count that found so, "Circuit inventory: no
  // diode" (`_absent`).
  string inventory = 12;
}

message Deck {
  string tool = 1;   // "KLayout's", "Magic's", "the DRC package's" (`_TOOLS`)
  string deck = 2;   // "sky130A_mr.drc"
  repeated string options = 3;
  // Of a deck that reports more than the hazard, how many of its rules
  // report it (`deck_line`); 0.
  int32 rules = 4;
}

message Source {
  string words = 1;
  bool guideline = 2;
}

message Purpose {
  string words = 1;           // "manufacturing yield"
  bool package_reading = 2;   // "(the DRC package's reading)" (`_purposes`)
}

message Group {
  string name = 1;
  string level = 2;
}

message HeldEstimate {
  string estimate = 1;
  // What it holds of the line (`Resting.holds`).
  string holds = 2;
  // Its words, as its report keeps them (`EstimatedFigure`): how far to
  // trust it, its basis, its source and what the PDK leaves out.
  string firmness = 3;
  string basis = 4;
  string source = 5;
  string missing = 6;
  enum Taken {
    TAKEN_UNSPECIFIED = 0;
    AS_LEDARES = 1;   // held as Ledare estimates it
    DECLINED = 2;     // the block declines it (`declined_estimates`)
    OVERRIDDEN = 3;   // the block gives its own figure (`estimate_overrides`)
  }
  Taken taken = 7;
  // The block's reason, from its BUILD.bazel.
  string why = 8;
  // Ledare's figures and the block's in their place, by figure name, ""
  // where it has one, in `unit` (`_given`).
  repeated Figure ledares = 9;
  repeated Figure blocks = 10;
  string unit = 11;
  // Whether an item that it holds falls short (`short` of each line
  // function).
  bool short = 12;
}

message Figure {
  string name = 1;
  double value = 2;
}

// One item of a check.
message Item {
  // As the block lists it, or the report names it: "vdd: m3", "M1: V_GB",
  // "RZ", "n-well of M1", "DF.1b".
  string item = 1;
  // What of it was measured: a layer, a quantity, a rule's name; of an
  // electromigration item, the figure of its current, as the report names
  // it, "average", "rms", "bidirectional" or "each direction"
  // (`WireCurrent.figure`).
  string quantity = 2;
  // Whether a figure holds it, so that value, limit and ratio mean something
  // (0 of a rule that states none, `SignoffFinding`'s convention).
  bool held = 3;
  double value = 4;
  double limit = 5;
  // Its ratio to its figure, as its report gives it: above 1 falls short; of
  // a figure that is a least, the figure's to the value (`at_least`), which
  // is infinite of a value of 0.
  double ratio = 6;
  string unit = 7;
  bool least = 8;
  // Whether its test holds it over its figure, after what the block takes
  // of the estimates (`over`, `falls_short`).
  bool over = 9;
  // Where and when it was worst.
  string state = 10;
  string condition = 11;
  optional double time_s = 12;
  // Why the block accepts it, as the source of what accepts it gives the
  // reason: of a voltage finding, its entry's (`known`), its junction's
  // statement's (`stated`) or the block's own figure's for its class's
  // transients (`OwnTransientFigure.why`, `voltages_line`); of the other
  // families' items, the entry's of its name (`drc`, `signoff`, `symmetry`,
  // `spec_held`), a statement's or an outcome's (`relaxed`,
  // `deck_guidelines`, `signoff`'s stated cuts), the block's decline's of
  // the guideline (`relaxed`, `deck_guidelines`) or its rule's (`matching`,
  // `known`). "" where nothing accepts it, or where the source's reason is
  // empty, which a report may carry though the exceptions' extraction, the
  // circuit's validation and `transient_figures` refuse a blank one.
  string accepted = 13;
  // The bound of the entry that accepts it (`at_most`); unset of none.
  optional double at_most = 14;
  // What accepts it, of a voltage finding, the first of these that does:
  // "forward_bias" where the block's statement of its junction does;
  // "transient_figure" where it meets the block's own figure for its
  // class's transients; another item's name where that name's entry does,
  // a node's by its cause, "fn: overshoot" (`known_by`), an entry
  // accepting it only on a row that lists the entry. "" where its own
  // name's entry accepts it, or nothing does, and of every other family's
  // item.
  string accepted_by = 19;
  // The estimate whose figure holds it.
  string estimate = 15;
  // Why no figure holds it (`unchecked`).
  string unchecked = 16;
  // Where it is, each place with its role in the finding where it has
  // more than one: an antenna violation's gate and its antenna, a package
  // guideline finding's several places.
  repeated Place places = 17;
  // What else the report gives of it, in words: "0.45 µm wide", "2 cuts",
  // "193 cuts of 14 devices".
  string detail = 18;
  // What the item is of its line's check, which nothing else of an item
  // tells apart, by family:
  // - the Symmetry and the Drops lines (`symmetry_lines`): "mirror
  //   comparison" (a parasitic compared with its mirror image's),
  //   "mismatch" (a parasitic that differs from its mirror image's, which no
  //   comparison holds), "group" (a matched group's own item), "rule" (one
  //   of its parasitic rules) and "comparison" (two of its members compared
  //   by that rule);
  // - the Electromigration line (`electromigration_line`): "worst" (a
  //   layer's worst wire or cut, `LayerCurrent.worst`) and "over" (a wire or
  //   a cut over its limit, `LayerCurrent.over`), each "over" after its
  //   layer's "worst", whose item and place's net and layer it shares, so
  //   that a view pairs them by order and by the place.
  // Every other family leaves it "", as each of its items is of one kind.
  // Field 19 is left to the voltages' port, whose branch takes it.
  string role = 20;
}

// What a layout view can show an item by, from the report's fields alone,
// never parsed from an item's name.
message Place {
  // Devices, by their names in the circuit: a voltage finding's `device`, a
  // hot carrier device, a resistor's or a diode's item, a symmetry
  // comparison's members.
  repeated string devices = 1;
  // Nets: a wire's, a poly net's, a well's, a voltage cause's nodes.
  repeated string nets = 2;
  string layer = 3;
  // The placed cell that holds it, its instance path ("" for the block's
  // own); `WireCurrent.instance`, `PolyRun.instance`, a finding's `cell`.
  string cell = 4;
  // A point in the top cell, in µm, where the report has one.
  optional double x_um = 5;
  optional double y_um = 6;
  // A box in the top cell, in nm, where the report has one.
  Box box_nm = 7;
  // What this place is of the finding, where the finding has several, in
  // the report's own word for it ("gate", "antenna"); "" where it has one.
  string role = 8;
  // The target of the child that `cell` places, whose own test measures
  // that cell (`WireCurrent.child`; MR 13).
  string child = 9;
}

message Box {
  int64 x0 = 1;
  int64 y0 = 2;
  int64 x1 = 3;
  int64 y1 = 4;
}
```

### What fills `items`, family by family

From the reports' fields (read: each `*_report.proto`):

| Family | Items | Place |
| -- | -- | -- |
| DRC | each failing rule (`DrcRule` name, description, violations) | the rule's violations' boxes, the first 100, each in its cell's frame (`DrcRule.places`, since 2026-11-28: gap 4, closed) |
| Deck hazards | each failing rule of the hazard (`role` "rule"); each `AntennaViolation` (ratio, limit, figure; "antenna"), accepted by its plane's rule's entry | antenna's `gate` and `antenna` rects, in the top cell's frame; the gate's instance (`Place.cell`), "" of the top cell |
| Package guidelines | each finding (`drc.Rule.violations[].places`) | `bounds_nm` in the frame of KLayout's cell (`Place.frame`, "" of the top cell); provenance in `detail` |
| G13, rows, gaps | each `G13LineFinding`; each `StatedLeastRows`, by its cell (`item` "X1", "the block"); each `StatedGapsAlike` gap with its width | G13's net, layer and line rect in its cell's frame (`Place.frame`), the drawing that drew it (`Place.drawing`); the rows' and gaps' path |
| Matching | each group's rules (`role` "rule": rule, value, limit, unit, passed, estimate, detail), each drawing's crossing ("crossing"), accepted by its drawing's waiver, and each group not checked ("group") | the group's members as devices (`MatchingGroup.members`, since 2026-11-28: gap 3, closed), and a crossing's drawing too (`Place.drawing`, "" of the cell's own) |
| Symmetry, drops | each mirror comparison, its difference against its limit, and each mismatch that no comparison holds; each group as the report has it, then each of its rules of the line's kind, its worst and its shortfalls (`MemberComparison`), the difference against its limit; every item that an entry names with the entry's reason and bound (MR 7, as built) | a member comparison's members as devices and its net; a mirror comparison's and a mismatch's nets and a resistance's terminals' devices, a place for its parasitic and one for its mirror image (`SymmetryMismatch.nets`, since 2026-11-28), and a group's own item and its rules' its members (`GroupParasitics.members`, since 2026-11-28) |
| Sign-off hazards | each `SignoffFinding` (`role` "finding"); each `StatedSingleCuts` and `StatedMatchedCuts` ("statement"), a matched cuts' by its cell ("X1", "the block") | `x_um`, `y_um` where set; the finding's devices and nets (`SignoffFinding.devices`, `nets`, since 2026-11-28: gap 1, in part), no layer field (gap 1); a single cuts' statement's cuts, a box of each (`StatedSingleCuts.singles`, since 2026-11-28) |
| Voltages | each `VoltageFinding` of `supplies`, `terminals`, `transients` (volts, limit, ratio, over, unchecked, estimate, time, causes) | `device` and the causes' nodes as nets; no coordinates (gap 2) |
| Resistor currents | each `ResistorCurrentFinding` of the DC states (`role` "state"; ma per µm, limit, ratio, width in `detail`), then each peak over the activities ("peak"), which no figure holds | the item, a resistor's name, as a device |
| Poly currents | each `PolyNet` with its worst run | the net; the run's `x_um`, `y_um`, `instance` (`Place.cell`) |
| Electromigration | each layer's `worst` and each other wire of its `over` (`WireCurrent`), the worst's own not again, told apart by `Item.role`, "worst" or "over", the current's figure in `Item.quantity` | the net and layer; `x_um`, `y_um`, `instance` (`Place.cell`), `child` (`Place.child`, added in MR 13) |
| Hot carriers | each device's findings, `role` "V_DS", "bidirectional", "aging-critical" | the device |
| Diode bias | each `DiodeFinding`, its junction in `detail` | the item, a diode's name, as a device |
| High-voltage wells | each `WellFinding`, held by no figure, `role` "above" where its net is above the rule's voltage and "within" else, over where it falls short, its voltage, the rule's and its counts in `detail` | the net; `x_um`, `y_um` where it falls short |
| Spec | none: the spec view shows its expectations, and the view links to it |  |
| Spec-held | each limit that holds the guideline, by test and label, with when |  |

### Checked against the mock

The approved mock (`signoff_mock_A.html`, from `template.html`; `extract.py`
shows the fields it read) shows, per line: the check, the rating and what
follows it, the kind (rule, model validity, guideline), purposes, notes, the
worst ratio with its figure, whether it is a least, its first item and how many
more, every acceptance's items, bounds or single-cut counts and reason, left-out
sentences, the DC states, activities and conditions, the guideline deck's ID,
and the heading's counts; per item: its ratio, value, limit, unit, state,
condition and a point (template.html:184-200, 228-310). Every one of these is a
field above. The mock parsed most of them out of the markdown
(extract.py:34-93); the proto carries them.

What the mock shows, or would, that the reports can't give today:

1. **A sign-off finding's device or net, and a single cut's place.**
   `SignoffFinding` has `item` and optional `x_um`, `y_um`, but no device, net
   or layer field (report.proto:242-294), and `StatedSingleCuts` has `item`,
   `why`, `at` and its count alone (report.proto:219-230): "vss: li" and "inn:
   via1" name a net only in words. Adding `device`, `net` and `layer` to both,
   and each single cut's rectangle to the second (the cell records them,
   `Cell.named_cuts`), reruns every block's and fixture's sign-off report action
   and test once, as each of step 15's MRs did. **Leave it out of this port**;
   an MR of its own when the view wants it (open question 3). **In part closed
   on 2026-11-28:** `StatedSingleCuts.singles` gives each single cut's
   rectangle, and a butted tap's finding has its point; and a finding names its
   devices and nets where its check knows them (`SignoffFinding.devices`,
   `nets`), and a U-shaped diffusion's and a guard ring side's finding have a
   point. A finding's layer is still not in the report.
2. **A voltage item's place.** `VoltageFinding` has `device` and its causes'
   nodes (voltages_report.proto:124-204), no coordinates. The view selects a
   device or a net by name. **Leave it out**: nothing to add.
3. **A matched group's members.** `MatchingGroup` has `name`, `module` and
   `level` (matching_report.proto:54-92); "M1/M2" is a composed name. Add
   `repeated string members` in the MR that swaps matching's program to Rust
   (16g, the layout_in_rust thread's), which reruns every matching report anyway
   (open question 3). **Closed on 2026-11-28**, apart from that MR: the report
   has `MatchingGroup.members`, and the table places every matching item by
   them.
4. **A DRC rule's places.** The DRC package's report has each violation's places
   (third_party/drc/report.proto:46-66); Ledare's adapter keeps the count alone
   (drc_report.proto:69-78). Adding them reruns the adapter's actions alone
   (verification.md, 15i: "an edit of the adapter reruns the adapter alone").
   The mock shows none; leave it until the view wants it. **Closed on
   2026-11-28:** `DrcRule.places`, and the table gives a failing rule's item its
   first 100.

### Words from structure

Rendering the words from the structure alone is practical for: the heading's
summary (from `counts`), the first cell (`check`, the rating's words,
`resting`), `Failure` ("Fails: " and the problems joined by "; "), `Worst`
(`_at_worst`), the acceptances of `_accepts`, `_stated`, `_stated_enclosures`,
G13's, the rows' and the package guidelines' counts, `Unfinishing`, the
`LeftOut`s of the form "<what> unchecked: <why>" and the PDK's omissions
("<what> <reason>"), `_refusals`, `_hooks`, and DRC's decks. It isn't for the
families' own sentences (the conductors that no waiver covers, the voltages'
transients and stated junctions, the spec's chosen mismatches and stresses),
which stay notes; matching's inner shortfalls, notes too, are made again of
`CheckedBy`'s groups since C1's third re-check (decision 9 of
[The items' contract](#the-items-contract)). Not a requirement: the words are
stored.

The consistency check (gate.rs, `consistent`) re-renders these kinds from their
structure on every table and compares them with the stored words. MR 2 checks
the kinds of MR 3's shared words: the heading's counts; `Failure`; `Worst`, in
one of `_at_worst`'s four forms ("at least " said of a least alone, a least
unsaid only of figures named in words, whose figure is 0 and unit ""), its
`ratio_words` its `ratio` rounded, a ratio that `ratio` refuses a problem, and
its items within a tolerance among its items; the acceptances of `_accepts`
(statement `known_violation`), each clause's items, details and bound, and each
item's bound in words its bound's; `Unfinishing`; and `_refusals`, the
`LeftOut`s whose reason is the spec's. Each family MR adds the kinds that it
writes: MR 4 G13's, the rows' and the package guidelines' counts and their
acceptances (`guideline_decline`, `least_*`, `no_end_pads`, `no_notch_fill`),
and DRC's decks; MR 5 `_stated`'s and `_stated_enclosures`' acceptances
(`redundant_cuts`, `no_matched_enclosures`), which `signoff_line` writes, and
the PDK's omissions on DRC's line (`left_out`, "<what> <reason>"), which MR 4
writes (MR 5's block of `consistent`, done); MR 6 the matching waivers'
acceptances (statement `waiver`, the group the item, the drawing its `path`),
the PDK's omissions on its lines (`matching_left_out`; the multiple that the
non-minimum size holds a note since C1, as it says what the rule holds) and the
Matching line's "What checked it", its groups'; MR 7 the symmetry and the drops'
items (each held item's ratio its difference's excess over its limit, and over
where it exceeds it), their acceptances' reasons and bounds on the items that
they name, the items' order by the groups that what checked it names, what they
leave out (`LeftOut` of Ledare's, the report's and the block's), their units'
clauses, and what checked them; MRs 10, 12 and 13 the `LeftOut`s of the form
"<what> unchecked: <why>", which the voltages', the resistor currents' and
electromigration's lines write (table.py:2335, 2420, and 1523 and 1532, both
electromigration's, done in MR 13, with the poly lines' "Over <activities>,
unchecked: <why>"), and `_hooks` of the voltages' and the electromigration
check's pool's lines; MRs 10 and 11 the stated junctions' (`forward_bias`);
change 12 of its four families' lines (pool_shared.rs, `problems`) the resistor
currents' "<what> unchecked: <why>" and "Over <activities>, unchecked: <why>"
(table.py:2420 and 2425) and the diode bias's "Unchecked: <why>", each
re-derived from the items' reasons in their order, and `_hooks` in each line's
"What checked it", re-rendered from `CheckedBy`; and every family every worst
item among its line's `items`. No listed line of MR 5's has a `LeftOut`: an
unanswered hazard's reason is a line that the table doesn't list.

C1 ([The items' contract](#the-items-contract)) added to `consistent` a block
that every line passes (`contract_problems`): what accepts each item among the
words that name it; each item naming the sentence that accepts it, and only one
that does (`Item.acceptance`, `accepts::accepts_item`), each counting acceptance
named by as many items as it counts; the names by which what accepts an item
names it the ones that its family gives (`alias_fits`); no empty place, and none
in a cell's own frame that names an instance. Each family's block holds its own
items to rules of the same kind: what accepts them, by `accepted_by` beside the
reason; what falls short, by `over`, against its words where they decide it (a
matching rule's shortfall, a gap that stands apart, an electromigration layer's,
what the block accepts); their kinds, by `role`.

### The items' contract

The data is the contract of the sign-off view (`ledare/view/signoff`), which by
the owner's decision holds no major logic: the data says what a view needs, the
same way in every family. The families' MRs were written in parallel, and a
planning pass that read each composer as a view's author would, and ran the
crate on `miller_ota` (728 items then), found them disagreeing on what some
fields mean. C1 settled the rules below for every family, changing structure
alone: no word of any table moved, which the parity tests held, 152 of them at
its last run, each comparing its table's every row, heading and whole text. The
gate holds what the words decide and what the structure decides of itself
(`consistent`); what only a report decides, as an item that it drops or repeats,
it can't, and the families' tests hold that from known reports. Since MR 14 the
parity tests are gone, and each table's consistency test runs the whole gate on
its table's real inputs ([MR 14](#mr-14-the-switch)). The proto's comments
(signoff_table.proto) are the contract; this says why each rule is so, and the
review of C1 (2026-11-27, rework) what it found. Its rules, decision 10 among
them, speak of table.py in the present, as they were written while it rendered
every table; since MR 14 the crate renders each table as table.py did.

1. **`Item.over` is "this item falls short of what its check asks", whether or
   not the block accepts it, in every family.** A view lists "every item that
   falls short" by one test. So a failing DRC rule, a deck antenna violation, a
   guideline deck's finding, a G13 finding (one that no figure holds too), a
   size that LVS finds unlike, gaps held equal that stand apart, and a shortfall
   that the block states (single cuts, matched cuts that it waives, rows kept at
   the least) are over. A passing rule, a covered net, and an item that
   describes another item's shortfall (a matched group, a parasitic rule beside
   its comparisons, a drawing's crossing beside its rule) are not, nor is a
   resistor's peak over the activities, which no figure holds, whatever its
   report's record says. *Rejected:* `over` as "over a figure", which left
   rules, findings and statements without one test.

2. **`Item.accepted_by` names what accepts an item, set exactly where something
   does, by the statement word of its acceptance (`Acceptance.statement`); the
   item names the sentence that accepts it, `Item.acceptance`, field 22, its
   index in `Line.sentences`; and the name by which what accepts it names it,
   where it isn't its own, is `Item.accepted_as`, field 21.** `accepted`, the
   reason, may be empty (table.py renders an empty reason), so it can't say
   whether something accepts the item. The words are the acceptances':
   `known_violation`, `redundant_cuts`, `no_matched_enclosures`, `least_widths`,
   `least_end_caps`, `least_enclosures`, `least_spaces`, `no_end_pads`,
   `no_notch_fill`, `forward_bias`, `waiver`, `guideline_decline`, `outcome`
   (G13's recorded outcome) and `pad_blocker` (the end-pad pass's measured
   blocker), the last two acceptances of their count since the review, their
   words as they were; and `transient_figure` (the block's own figure for a
   class's transients), which the voltages' notes say and no acceptance does. A
   view finds what accepts an item by `acceptance` alone. The dispatcher sets it
   of every line in one place (`accepts::link`, in `Slot::line`), by one rule
   (`accepts::accepts_item`): the acceptance's statement and reason are the
   item's, and it names the item, as `accepted_as` or else `item`, with its
   bound to the bit, at the item's place where it names one (a waiver's drawing,
   a matched cuts' or the rows' statement's cell), or counts what it accepts.
   `accepted_as` carries what the families give: another item's entry (a voltage
   node's by its cause, "fn: overshoot"; an antenna violation's plane rule), an
   entry's name as the block lists it ("M2/M1: dummies" of "M1/M2: dummies", a
   spec-held expectation), and a waiver's group of the crossing that it allows;
   the gate holds each to its family's mapping (`alias_fits`). `Item.at_most` is
   the entry's bound as the row lists it, to the bit, not the check's mark of it
   (a voltage finding's `at_most`, 0 of none). A spec-held shortfall that the
   exceptions file accepts is an acceptance of the entry, its name and bound,
   since the review. *Rejected:* the voltages' form of MR 10, another item's
   name in `accepted_by` and "" for the item's own entry, which made one field
   two things, and left "accepted" unsaid where the reason was empty; finding
   the acceptance by its names (C1 as first built), which two waivers of one
   group and reason, of two drawings, share, so that the view would compare the
   drawing itself; the other item's name in the acceptance's items alone, which
   a line that fails, whose words name no acceptance, can't give; an exception
   in the contract for the spec-held shortfalls, whose structure can say their
   acceptance without moving a word.

3. **`Place.cell` is always an instance path, "" of the block's own; a box in a
   named cell's own frame names the cell in `Place.frame`, field 10; the drawing
   that drew a place is `Place.drawing`, field 11.** G13's findings are recorded
   in each cell's own frame, once, and the DRC package gives its places in
   KLayout's cell: their cell names went to `cell`, where 105 of 130 of
   `miller_ota`'s named its top cell. The table fills `frame` from the reports'
   own top cell (`SignoffReport.cell`, `DrcReport.cell`) without rerunning any
   report: the top cell's name gives "", another's goes to `frame`. The report
   gives no instance path of a framed box, so a view shows it at every placement
   of its cell. A matching crossing's drawing is a path of drawings, a flattened
   subcell's among them ("first"), no instance path: so `drawing`, which a G13
   finding's `scope` fills too. *Rejected:* a cell's name in `cell`, which a
   view can't tell from an instance path; the crossing's drawing in `cell`, for
   the same reason.

4. **No empty `Place`, and one item per thing.** A gap statement of the block's
   own and a guideline deck's place of the top cell without a box have no place
   (a matching crossing of the cell's own drawing had none either, until its
   group's members placed it on 2026-11-28). Electromigration's layer's worst is
   its one item, over where its layer is over its limit, and its "over" items
   the other wires over it: before, the worst's own wire came twice. The worst's
   own record among those over the limit is the first that is the worst's field
   for field, by its bytes, but what the report gives of a wire over its limit
   alone, its child, which the worst's item takes; a wire at the worst's point
   of another width is a wire of its own (the review's reproduction, which
   table.py renders), and a second copy of the worst's own record is an item
   too, as the report repeats it (the re-check's). Each layer's shortfall is
   held by what the block accepts, as the test judges a line that doesn't fail:
   every worst over its limit is accepted by its entry, and every entry's name
   has a worst over its limit. A statement of a cell is named by the cell, its
   instance path or "the block" (the rows' and the matched cuts'), the
   acceptance's `AcceptedItem.item` too, the rows' words ("X1's rows") in
   `detail`. *Rejected:* the worst's own record found by its place, then the
   first (C1 as first built), which dropped a wire of its own that shares the
   point, and the child that only an "over" record carries; the worst's over
   held by the line's rating alone, which the first layer's shortfall hides of a
   second's; a layer's worst refused twice, which a report of the layer twice
   gives (the MR 13 probe's duplicated nets).

5. **Kinds go in `Item.role`, in a family whose lines hold items of several
   kinds:** a deck hazard's "rule" and "antenna", a sign-off hazard's "finding"
   and "statement", the gaps' "statement" and "gap" (each statement of gaps held
   equal an item, by its cell, its gaps the items after it, since C1's third
   re-check), matching's "group", "rule" and "crossing", beside the symmetry's,
   electromigration's, the resistor currents', hot carriers' and high-voltage
   wells' of before. A view tells kinds apart by `role` alone, never by
   `quantity` or an item's words, which held them before. *Rejected:* a role in
   every family, "" not allowed, which a family of one kind of item says nothing
   by; the kinds in `quantity`, which is what was measured.

6. **A sentence that says what a rule holds is a note, not a `LeftOut`.**
   Matching's "Non-minimum size holds 2 times each class's least L and W, ..."
   was a `LeftOut` of the PDK's or Ledare's; a view's "left out of checks that
   pass" would list a rule that is checked. *Rejected:* a structure of its own
   for what a rule holds, which only this sentence would use, and whose figure
   the size rule's item carries already.

7. **`Item.state` and `CheckedBy.states` name a DC state or an activity by its
   name ("idle"), never in words ("the DC state idle")**, as the pool's reports
   give them; the Drops line's, which its report gives in words
   (`SymmetryReport.typical_state`), is its name of them, the words less one
   "the DC state ", and the gate holds that name to the words as the exact
   inverse, so that a name that itself begins so ("the DC state the DC state
   idle", the review's) is a name like any. *Rejected:* the words in the
   structure, which a view would parse; a name refused for beginning as the
   words do, which a report may give.

8. **`Item.unit` and `Worst.unit` are the report's unit, not display text**:
   "um", "mA per um", "mA per cut", of every family, where poly, the resistor
   currents and electromigration wrote the words' "µm" and "mA a cut". A worst
   whose figure isn't of its items' unit takes its own as its estimate states
   it: the hot carriers' fraction of each class's most V_DS, "of the most V_DS",
   since the review. The estimates' units (`HeldEstimate.unit`) are
   ledare/listing.bzl's, which mixes "µm" and "um", and stay so. *Rejected:* the
   words' units, which differ in spelling between families of one unit; a unit
   field the table makes of its own, where the report states one.

9. **No rule of the gate reads a name, a cell or a reason out of a sentence's
   words: where words follow from structure, the gate makes them again of the
   line's structure with the composer's own function and compares them whole, by
   their bytes; where the structure can't say them, it gains a field.** The
   gaps' sentences are made again of their statements' and gaps' items
   (`relaxed::gaps_words`), each gap's width exact in `Item.whole`, field 23, as
   the report's int64 gives it, which a double's `value` isn't beyond 2^53;
   matching's notes of shortfalls as in a placed block's cell of `Group.inner`,
   field 3 (`matching::inner_notes`), the groups' rules that fall short so, in
   the group's order; an antenna violation's plane rule is the line's rule that
   its entry accepts, by reason and bound. A name may hold any of the words' own
   separators (" and ", ", ", "; ", ": ", " to ", "'s ", a backtick), another
   cell's path ("X11's a" beside X11), the composers' fixed words ("stand
   apart", "accepts"), or nothing, and each family's test of such names
   (`gate::HOSTILE`) holds its lines to the whole gate. *Rejected:* recovering
   names by splitting the words at their separators, or finding a cell's words
   by a prefix (C1's rules until its third re-check), which each re-check's
   names broke anew; a tolerance of two readings of the same words (the gaps'
   held and apart twins), which hides the structure's error it should find; the
   plane rule's description read off its item's `detail`, which another rule's
   description can end as; a gap's width read off its double, and a line of one
   beyond 2^53 held to its kinds and places alone (C1's third round), which
   refused the line of 2^53 and 2^53 + 1, one double, that table.py renders as
   standing apart.

   The spec-held lines' notes say their kind and what they name in `Note`
   (fields 1 to 6): a shortfall, a limit's holding, a stage that doesn't
   evaluate a limit, a limit that varies no resistor, no limit, a limit stated
   at only some evaluations, a test's error (its condition in words and its
   message), no spec; a decline of an estimate says its class, what it declines
   and why in `EstimateNote` (fields 3 to 5); the diode bias's rule is
   `CheckedBy.rule` (field 13). The gate makes each such sentence's words and
   those lines' "What checked it" again of their structure
   (`spec_held::note_words`, `decline_words`, `by_words`, and the diode bias's
   evidence) and compares them whole; it holds each note kind's fields to their
   counts, the others empty, its stages to the line's, its rating to those that
   table.py gives it, and the line's rating to its sentences, and allows the
   typed fields on those lines alone. The port's rules searched the words for
   "Held by ", "` falls short " and "` isn't evaluated ", split them at ", a
   spread of Monte Carlo samples that vary ", tied a decline to the one estimate
   that a clause named, and cut a rule's name out of what checked the diode bias
   at a delimiter, so that a label, a second decline or a rule's name of those
   words refused a line that table.py renders (the fourth re-check and the
   gate-words review). A decline's estimate, which its words don't name, a view
   reads from `EstimateNote` alone.

   The gate's other rules that read words compare text that their composer
   always writes so with words that no structure holds, and are kept. What each
   leaves unchecked: the guideline deck's decline of findings, read by "<count>
   finding" and "; declined by the block: <why>; at ", the places' words after
   it (`drc_family_problems`); the spec's and a spec-held line's clauses after
   the rating, told by "with ", "without ", "before layout, " and "after layout,
   ", the mismatches' words after their leads (`spec_problems`,
   `spec_held_problems`); the high-voltage wells' lead, its openings and its
   covered nets held, the well and the voltage between them; the "What checked
   it" of the lines of the electromigration check's pool, the sign-off hazards,
   the poly lines and the hot carriers, whose rebuilt base, hooks, tail and
   estimates' clauses are stripped exactly, the purposes after a sign-off
   hazard's base and the limits' column of electromigration's; a voltage row's,
   held to begin with its rebuilt evidence, the rest of it; and every hooked
   line's, held to contain its rebuilt hooks (`consistent`). The heading's flags
   of what a line rests on are read from its resting's words, as table.py reads
   them, by one function of the composer's and the gate's (`heading::marked`).
   Every strip, split and test of a space in the crate is Python's `str.isspace`
   set (`python_format::is_space`, `words::strip`), which a test holds to the
   repository's interpreter.

   What their tests cover (each family's `the_kept_rules_of_every_field`,
   `gate::holds_of_every_field`): each field below, alone, set to each of 138
   words (`gate::hostile_text`: the 30 of `gate::HOSTILE`, and each of the 29
   characters that Python's `str.isspace` counts and of NUL, BEL, ESC, DEL,
   U+180E, U+200B and U+FEFF, at a word's start, end and inside), each line that
   its composer makes of the report passed through the whole gate, and none
   refused by the composer. The guideline deck's decline: its reason, a
   finding's cell and value, the guideline's title, of one and two findings. The
   spec's and the spec-held lines' clauses: a mismatch's phrase, firmness,
   estimated, class and estimate, of a mismatch dealt, declined, given by the
   block and both, and what a run's netlist rests on. Electromigration's: the
   source, the conditions, a state. The poly lines', of the current's figure and
   the narrow runs': the source, the conditions, a state. The hot carriers': the
   source, the conditions, an activity. The resistor currents', of the figure
   and the preferred current: the source, the conditions, a state. The
   high-voltage wells' lead and what checked them, of nets above the rule
   covered, below it, and one that falls short: the well, the marker, the
   source, the conditions, a state, a net. The diode bias's: the rule, the
   source, the figures' source, the conditions, a state. A sign-off hazard's
   held by an estimate (the well bias, tap contacts, MOS capacitors,
   speed-critical fanout, contact coverage): a finding's source. A voltage
   row's: a finding's sources, the conditions, a state. And of each that an
   estimate holds (electromigration, the poly lines, the hot carriers, the diode
   bias, the sign-off hazards, the voltages, matching's sizes): each estimate's
   phrase, firmness, estimated, basis, source and missing. Matching's sizes'
   resting is also held of a firmness that holds each of those spaces
   (`what_the_sizes_rest_on_of_any_space`). Not covered by them: names that key
   the reports (an estimate's or a figure's name, a net's, a layer's), which
   `HOSTILE`'s tests of each family's items cover in pairs instead, and the
   PDK's answers' own words.

<!-- Decision 10 is a list of its own, so that the nine above keep their numbers' width. -->

10. **An item says what its bound bounds, of its check, and carries all that a
    view shows of it: `Item.bound` (field 24, a `Bound`) and
    `AcceptedItem.bound` (field 11) are RATIO, COUNT or UNREAD exactly where
    `at_most` is set; of a ratio, `at_most` is the share that the item may use,
    on `Item.ratio`'s axis and in its direction; of a count, `counts` (fields 26
    and 12) names what it counts; and `Item.bound_words` (field 25) and
    `Item.accepted_item` (field 27) are the bound in its acceptance's words and
    that acceptance's item.** ledare/listing.bzl's `CHECKS` gives each check's
    entries a ratio's bound where `figure` is True, the exceptions file's
    validation a count where ledare/exceptions's `COUNTED` pins one (the
    U-shaped diffusion's Us, the redundant cuts' stated single cuts), and
    refuses a bound of every other check, which no test reads in a listing that
    it passes. Each figure check's test compares the ratio of the record that it
    judges, the item's own but where below, with `at_most` directly, refusing
    where it is above it (the sign-off hazards, electromigration, the resistor
    and poly currents, the hot carriers, the voltages' items; the voltages' node
    entries accept where it is no more, which differs of a NaN ratio alone); a
    least's ratio is the figure's to the value, as `Item.ratio` is, and only its
    words turn the bound over, "at least 0.50 of the figure" of 2. So the share
    is `at_most` itself. The dispatcher sets the fields of every line in one
    place (`accepts::link`) by the line's check (`accepts::bound_of`,
    `check_of`), and the gate holds them so, each item's words and item to its
    acceptance's, whose words `acceptance_problems` makes again, and a bound's
    words only in an acceptance whose words state them. A test holds the crate's
    figure checks to listing.bzl and its counts to `COUNTED`. *Rejected:* a
    share of its own beside `at_most`, a copy that the gate would hold equal to
    it; a share turned over of a least, which no judge compares; the kind found
    from the family or the check's name in the view, which must know neither;
    the figure flags passed from ledare.bzl, a change of the build's arguments
    that a test of the crate's list against listing.bzl makes needless; the noun
    read from the words, which of the redundant cuts' entries say "at most 2",
    as table.py words them.

    Of the lines that don't fail, an accepted item whose ratio is above its
    share is one whose test judged another record than the item's own: of
    electromigration, a layer's worst alone, so that another wire over its limit
    may lie beyond the bound (a worst of 1.25 and another wire of 3, accepted at
    2, renders as table.py renders it); a record that a report repeats, of which
    the electromigration and poly tests hold the last; and a ratio of NaN, which
    every test accepts but the voltages' node entries, which accept a ratio that
    is at most the bound. The 152 tables have none; the probes' own reports have
    each, and the crate's tests hold the first and the last
    (`another_wire_beyond_the_bound`, `a_transient_of_a_nan_ratio`). So a view
    marks a RATIO item's share and says an item accepted or over as
    `accepted_by` and `over` say, never by comparing its ratio with its bound;
    it says a count by `counts`. A bound of UNREAD's kind bounds nothing in a
    listing that the validation passes; one that a listing gives against it, the
    sign-off hazards' test reads all the same (a `well_bias` finding of ratio 2
    fails at 1.5 and passes at 2).

    The gate's rules that compare a double with a threshold or another double
    call the composer's own function where one decides it (`figure_holds` of the
    voltages, electromigration, the resistor currents, poly and the sign-off
    hazards; symmetry's `exceeds` and `excess`; G13's `relaxed::short_of`;
    `worst`, `worst_part`, `worst_of_items`, `accepts::bound`), compare copies
    by their bits, and take `over` as the report's where the composer does: the
    voltages' rule held it to a ratio above 1, which refused a transient of a
    NaN ratio over its figure that table.py renders (the bound branch's review).
    Each family's `the_lines_of_every_double` sets each double that its gate
    reads, alone, to NaN, -0, 0 and both infinities, through the whole gate.

    Where the gate holds an item's `over` without inferring it from its ratio:
    of a voltage row and of the resistor currents', the hot carriers' and the
    diode bias's lines that their tests don't fail, no item over and accepted by
    nothing, which the test would fail, and a voltage row's rating Not OK
    exactly where an item that its figures hold is over or a statement of
    forward bias is stale (`voltages::row_over`, a stale statement a `Note` of
    its own, STALE_FORWARD_BIAS); of a line that fails, whose failure's words
    are its test's, of items that no structure names, nothing of any family's,
    but what its own rules hold of its items.

What a view still special-cases, by the rules above: an item accepted where no
sentence of the line accepts it, `acceptance` unset (`transient_figure`, and a
line that fails, that its block opts out of, or whose estimate it declines,
whose words name no acceptance), and a voltage finding of a stated junction
whose row's acceptance names the junction by another finding of its item; a
framed box, which it shows at every placement of its cell; the places that the
reports don't hold (a sign-off finding's layer, its devices and nets since
2026-11-28 held; [Checked against the mock](#checked-against-the-mock)).

## 4. The MR split

Sizes are lines of Rust, Starlark and proto that aren't tests, then tests
(inferred: about 1.5 times the Python's code lines of a family, and 1.2 times
its tests' lines, plus the items and the apply functions; a rough rule, not
measured on the earlier ports). Each MR's gate is the parity test of every table
on the families that it ports ([The gate](#5-the-gate)), plus its own.

| MR | Scope | Size | After | Effort |
| -- | -- | -- | -- | -- |
| 1 | The proto and the inputs | 650 + 380 proto + 150 Starlark; 350 tests |  | xhigh |
| 2 | The renderer, the lines' order and the gate | 830 + 80 Starlark; 350 tests | 1 | xhigh |
| 3 | The shared words | 650; 600 tests | 1 | high |
| 4 | DRC, deck hazards, LVS, package guidelines, G13, the rows, gaps | 650; 500 tests | 2, 3 | high |
| 5 | The sign-off report's hazards, the unanswered ones, the guidelines' purposes | 450; 700 tests | 2, 3 | high |
| 6 | Matching | 520; 600 tests | 2, 3 | high |
| 7 | Symmetry and drops | 230; 180 tests | 2, 3 | medium |
| 8 | The spec line | 320; 450 tests | 2, 3 | high |
| 9 | The spec-held guidelines | 400; 450 tests | 8 | high |
| 10 | Voltages: a row's words | 520; 500 tests | 2, 3 | xhigh |
| 11 | Voltages: the rows' split | 420; 500 tests | 10 | xhigh |
| 12 | Resistor currents, high-voltage wells, hot carriers, diode bias | 640; 450 tests | 2, 3, 5 | high |
| 13 | Electromigration, poly currents, narrow poly | 450; 300 tests | 3, 5, and the layout_in_rust thread's (b) and (c) | high |
| 14 | The switch | 180; deletes 9,679 lines of Python | all | high |

About 7,500 lines that aren't tests, 380 of them proto and 310 Starlark, and
5,900 of tests, against table.py's 4,332 and table_test.py's 5,347.

**In parallel**: 2 and 3 after 1; then 4, 5, 6, 7, 8 and 10 at once, 9 after 8,
11 after 10, 12 after 5, and 13 after 5 whenever its crates land; 14 last. 12
and 13 follow 5 because an unchecked hazard of the electromigration check's pool
keeps its own check's failure (`_unanswered_line`, MR 5's), which their lines
then feed (MRs 4 to 13, below). Each family is a module of its own (`drc.rs`,
`matching.rs`, `voltages.rs`, ...), and the dispatcher's switch from "unported"
to its function is a line, so parallel MRs conflict in the dispatcher's lines
alone.

### MR 1: the proto and the inputs

As built:

- `ledare/signoff/table/`: `signoff_table.proto` and its Rust crate,
  `signoff_table_rust_proto`, which nothing reads yet; and the crate
  `signoff_table` (tagged `judges`, joining `//ledare:judges`): `arguments`, the
  command line as table.py's `parse` and `main` read it, its files of arguments
  read in place (`arguments.expanded`, split by `python_format::splitlines`),
  and the Rust table's own arguments; `inputs`, what each process reads, in
  table.py's order, what the block lists (the crate `listing`), the descriptor,
  the answers of the table's set, every report, the spec's shards in binary, the
  circuit and KLayout's rules, then what the block takes of Ledare's estimates
  (`read_process`); `klayout`, KLayout's categories on `roxmltree`; and
  `spec_listing`, `spec_reading.unsimulated` and `expectations_of`.
- `//ledare/signoff/poly_currents:poly_currents_report_rust_proto`, the poly
  report in Rust, which no crate had: in its own package, beside its
  `py_proto_library`, where the layout_in_rust thread's 16g MR 4 will want it
  too.
- ledare/pdk/answers.bzl: every set's `readers` a list, the table's every reader
  of `ESTIMATE_READERS`, which leaves every other set's action as it was;
  `answers_test.py` holds the table's to `answers_of`'s union.
- `//ledare/spec:report_compiler` and `_compiled_reports` (Decided 8).
- `_signoff_table_arguments` with `rust`, written by `_signoff_table` as
  `name_signoff_table_rust_arguments`: table.py's file, the spec's shards
  compiled to binary in their places, with `--estimate`, `--estimate-reader`
  and, after each `--process`, `--answers` and `--descriptor`. One file the Rust
  table reads whole, so that MR 14 deletes table.py's and keeps it; and
  table.py's file and binary stay as they are (its `parse` refuses an argument
  that it doesn't know, table.py:308), as no line of the rule's Python path
  changes. Its `DefaultInfo` holds the file alone, its inputs in its runfiles,
  so that `$(rlocationpath)` names it, as MR 2's launcher will.
- A test of the crate on a fixture's real inputs, the mismatched block's
  (`//ledare/tests/known_failure_test:mismatched_signoff_table_inputs_test`),
  which holds the rule and the crate to each other until MR 2's parity tests do.
- layout_in_rust.md's edits (Decided 6).
- Gate, as run: the crate's Rust tests, ParseTest's 2 cases and MainTest's 3
  argument cases among them, its case of a block that names no check reaching
  the listing as `read_process`; `answers_test`; and the probe
  (scratch/signoff_table_plan/probe.py and dump.rs), which reads every table's
  Rust arguments through the crate and compares each field with table.py's own
  reading of its Python arguments, on all 146 tables: the two files alike but
  the spec's shards and the Rust table's own arguments, the block, every listed
  entry and opt-out, the estimates' reasons, what the block takes, its transient
  figures, every report decoded (compared by Python's `==` of the message),
  every spec shard (the compiled binary against `text_format.Parse` of the
  text), KLayout's rules and the answers against `answers_of`; and the two
  parsers on 13 mutations of each table's arguments, on two seeds, the words of
  each refusal compared. A deliberate difference in the dump fails it.
- Reruns: the two answers actions and the spec shards' compiles, new;
  answers_test; every block's `name_judging_imports_test` and
  `judging_imports_found_test`, analysis alone, as `//ledare:judges` changes.

### MR 2: the renderer, the lines' order and the gate

Built on MR 3, which merged first: its lines are made with MR 3's constructors,
and its headings are MR 3's. As built:

- `lines.rs`: the dispatcher, `slots`, every line of a process in table.py's
  order with table.py's refusals of a missing report at their places (`need`);
  `Slot::line`, which takes a family's line as table.py's `lines` does: a
  guideline's Not OK made Not followed, the flags that the heading and the
  introduction read set by `heading::marked`, there alone, and a line rated
  `words::UNLISTED` held as Unlisted; the hazard loop, whose arms give a
  family's line (`Made::Line`) or its placeholder (`Made::Unported`), and which
  makes a hazard's line a guideline's where its answer says so, as table.py's
  `lines` does to every hazard's line (`as_guideline`, with `PURPOSES` and
  `words::capitalize`, Python's `str.capitalize` of ASCII); `own`, table.py's
  `own[hazard]()`, an arm for each check of the electromigration check's pool,
  its report's `need` first, `Own::Unported` until its family lands; and the
  lines that MR 2 ports, Layout, LVS, Spec of a block without a spec, and a
  hazard that the descriptor doesn't answer, made with `words::single`,
  `failing`, `note` and `title`.
- `render.rs`: the markdown of the data alone, `render`, with `cell`, `rated`
  (the rating's words `heading::rating_words`, a line rated Unlisted refused),
  `row`, `part_heading` (`heading::heading`) and the introduction's constants,
  copied from table.py's values by `ast.literal_eval`.
- `table.rs`: `compose`, each process read and its slots composed before the
  next is read; `process_table`, a process's parts, Rules always and Guidelines
  where a line is of them, each with its heading's words and counts of its
  listed lines (`heading::summary`, `Part.summary` and `Part.counts`); and
  `write`, table_file.py's.
- `gate.rs`: `read`, both markdowns in the table's form; `compare` and
  `consistent` ([The gate](#5-the-gate)); and `WHOLE`.
- `main.rs`, the binary `//ledare/signoff/table:signoff_table`, one for every
  table (`--target`, `--output`, `--data`, `@<arguments>`); `parity_main.rs`,
  the parity program; `parity.bzl`, the test rule, which `_signoff_table` makes
  of every table; both binaries `testonly`, tagged `judges`, and held by
  `//ledare/signoff:reading_measuring_crates_test` to link no measuring crate.
- The reader's cases that MR 1's review asked for, in `arguments_tests.rs` and
  `inputs_tests.rs`: a repeated flag's empty last value, delimiters kept in
  every kind of value, no `@file` read within a file, and the first refusal
  across the listings, the reports, KLayout's report and the estimates'
  arguments.
- Departures from the plan: no `name_signoff_table_rust` target and no launcher,
  which a tagged launcher would make `//ledare/tables:render` write twice, both
  MR 14's; no `--gate` flag, as the parity program makes the crate's slots in
  its own process; a part's heading compared before MR 14, where every slot of
  the part is ported, and a table's whole text where every slot of it is.
- Its review (rework, on the gate) found the comparison blind to the crate's own
  markdown, to a part's duplication and order and to the framing bytes; a row
  taken by the first of two slots that could own it; the unanswered descriptor's
  line without its guideline basis and purposes; acceptances and a refused ratio
  unchecked by `consistent`; and one placeholder for the pool's checks. Each is
  fixed, its reproduction a Rust test that fails without the fix. Its re-review
  (approve after two must-fixes) found an acceptance of a 0 and a -0 refused, an
  empty Guidelines part of table.py's alone passed, a title's trailing
  whitespace refused, and the spec's unfinishing refused; each is fixed and
  tested the same way.
- Gate, as run on main at `a61fcd3ea`, MR 3 merged: the crate's tests,
  MainTest's rendering cases among them, of the frame on data made up for it
  (its families' words are theirs); the comparator's tests, a deliberate
  difference among them, the review's eleven reproductions and the framing's,
  ownership's, headings' and consistency's cases, each fix switched off in turn
  failing its own; and all 146 parity tests, 271 of 9,768 rows compared, 9,497
  skipped, none differing, and 0 of 477 headings compared, as no part has every
  slot ported yet. A deliberate change of the LVS line's words fails the
  inverter's, naming both rows on each PDK.
- Reruns: the 146 new parity tests, once; the crate's tests;
  `reading_measuring_crates_test`.

### MR 3: the shared words

`ratio` with a port of Python's `round` (no crate has it:
[Parity hazards](#7-parity-hazards)), `_worst`, `_at_worst`, `_named`, natural
order, `_accepts`, `_listing`, `_bound`, `_unfinished`, `_opted_out`, `_absent`,
`_hooks`, `_refusals`, `_qualified`, `_title`, `_unit`, `_purposes`, the
estimates' words, the heading's counts. Gate: RatioTest, PurposesTest, the
heading's, the worst's three, the listing's two and "a check that fails" as Rust
tests; a probe of `ratio` against Python's on every ratio of every report and on
values that expose rounding (halves, powers of ten, subnormals, ∞). Reruns: the
crate's tests and the parity tests. What MR 1 left it: `_taken`'s listing of a
reader is `Block::read_by(reader)`, its hazard's filter each `Estimate`'s
`answers`, and `render`'s `taken.of` is done already (`Listed::taken`); the
listings' strs are the crate `listing`'s bytes, a str's code points, so the
words that they give are `String::from_utf8_lossy` of what is always UTF-8 here,
every input being protobuf's or a file of arguments read as UTF-8.

As built, six modules of the crate, each function giving a sentence's words and
its proto structure in one value, a `Sentence` (its `words` and its `of`):

- `python_round`: `round(value, ndigits)`, Python's `float.__round__` written
  anew (third_party/licenses/README.md, "Not translations").
- `words`: `ratio`; `natural`, `natural_sorted` (a list) and `natural_set` (a
  set, ties by code points); `python_max`, `python_min`; `and`, `code`, `strip`,
  `join`, `named`; `fails`, `failing`; `qualified`, `hooks`, `refusals`, `unit`,
  `title`, `purposes`; `UNLISTED`, `WELL`; and the line constructors `line`,
  `single`, `sentence`, `note`, `words`.
- `worst`: `Worst`, `worst`, `Of`, `at_worst`, `AT_FIGURE`.
- `accepts`: `bound`, `accepts`, `counted`, `listing`, `unfinished`,
  `opted_out`, `absent`, `KNOWN_VIOLATION`.
- `estimates`: `estimate`, `held`, `taken`, `against`, `rests_on`, `meeting`,
  `declined`, `given`.
- `heading`: `summary`, `heading`, `rating_words`, `marked`, `AGAINST`,
  `OWN_TRANSIENTS`. They are `heading`'s words and counts, which MR 2's `render`
  calls; `_rated` and `_cell` stay MR 2's.

Gate, as run: the crate's tests, those named above among them (MR 3's
description lists each case ported); and the probe (`scratch/words`, G4), on
every table's real inputs and mutations of them, table.py's own functions
against the crate's, words and refusals' words compared byte for byte: 601,670
cases on the 146 tables at `2d3baab53` (ran), every one alike, among them
368,857 ratios (every double of every report and its inverse, and the values
that expose rounding), 101,376 listings, 63,700 readers' takings and 30,225
refusals.

What the family MRs need of them is in the guide below.

### MR 4: DRC, the deck hazards, the guideline deck, G13, the rows and the gaps

As built, on MR 2 (LVS, which the split names with this family, MR 2 ported):

- `drc.rs`: `drc_verdict`, `drc_line`, `deck_line` and `left_out`, on the crate
  `answers_reading`'s `drc_problems` and `drc_findings`, as the DRC test's
  binding calls them, each failing rule an item, and each antenna violation of a
  hazard's deck too, at its gate and its antenna; `deck_words`, the decks that
  ran in words, of `CheckedBy.decks`.
- `deck_guidelines.rs`: `package_guidelines`, the guideline deck's outputs, on
  the crate `guidelines`, each finding an item at its places with its landing's
  provenance; `intent_scope` and `scoped`, the matched cuts' line's intent
  scope, which `slots` adds to that line, MR 5's, where it is ported, as
  table.py's `lines` does.
- `relaxed.rs`: `g13_line`, `rows_line` and `gaps_alike_line`, and `counted`, an
  acceptance of a count, "Accepts least_widths (2): <why>".
- `inputs::declines`: `guidelines.listed_declines`' reading of the block's
  `--listed-guidelines` files, which `read_process` reads and holds as a
  `Result` in `ProcessInputs.declines`, and `slots` gives where table.py's
  `lines` reads them, so that its refusal comes in table.py's order and a block
  without a layout, which table.py doesn't read them for, isn't refused by them.
- `lines::slots`: the catalogue read first, as the DRC verdict reads its decked
  hazards; DRC's verdict before its line; a decked hazard's line in the hazard
  loop's arm (`Made::Line`), which the loop makes a guideline's where the answer
  says so (no PDK answers a deck's hazard as a guideline today: the antenna is
  each PDK's one, a rule); and a slot for each guideline deck output's line,
  G13's and the rows', each by its own check's words.
- `words::purpose_name`, made public for the deck's outputs' purposes, which are
  `GuidelinePurpose`s, not attributions.
- `gate::consistent`, a block of the family's own (`drc_family_problems`): the
  DRC line's "What checked it" its decks', a guideline deck output's its ID's
  and purposes', and an acceptance that counts what G13's or the deck's line
  accepts, but a decline's, its count's words.
- Gate, as run on MR 2's head `f9707d69c`: the crate's tests, table_test.py's
  cases of the family among them; all 146 parity tests, 3,890 of 9,768 rows
  compared, 5,878 skipped and 0 of 477 headings, as no part has every slot
  ported, none differing, each row owned by its one slot; and the probe
  (`scratch/mr4`, G4), table.py's functions of the family beside the crate's on
  every table's real inputs and mutations of them (decks, rules, counts,
  listings, answers' sources and omissions, guideline origins, titles, purposes,
  end-pad blockers, G13's findings, the rows' statements, gaps, decline files),
  and table.py's `lines` on mutated reports against `slots` by the parity test's
  own comparison: 32,633 cases on seed 1 and 32,555 on seed 2, every one alike,
  their refusals among them (decline files unread, corrupt and invalid, unknown
  decks and purposes, origins that don't count the findings).

### MR 5: the sign-off report's hazards

As built, on MR 4 at `1b559b971`, with its review's fix:

- `signoff.rs`: `signoff_line`, `stated`, `stated_enclosures` and `NONE_HELD`,
  the lines of every hazard that the sign-off checks' action answers by figures
  or rules, each with its findings, as the block takes the estimates, and its
  statements as items, each statement's with its count, its reason and its
  listed bound, its source and its estimates in `checked_by`; `unanswered_line`,
  `_unanswered_line` of a hazard that the PDK answers unchecked, its `own` the
  pool check's line where its family gives one; `unchecked_reason`, an unchecked
  answer's reason by reflection; and `problems`, what the gate holds of the
  family's structure: what its words or its other structure decide (each item's
  held and over, the worst derived again from the items by `signoff_line`'s own
  `worst_part`, each acceptance's items, reasons, bounds, counts and devices,
  what checked it, each estimate's unit, figure, shortfall and the block's
  figure, each clause and note), each check with a test that changes the
  structure and leaves the words; what only the report decides (a finding's
  value, state, condition, estimate, context and point) its tests hold from
  known reports.
- `answers_reading::apply_taken` (ledare/signoff/answers_reading.rs): `as_taken`
  with its marks applied to a `&mut SignoffReport`, as answers_reading.py
  replays them, with a test in that crate's package; nothing that the binding
  uses changes.
- `lines::slots`: the arms `(Some(_), None)`, the sign-off report's hazards, and
  `(Some("unchecked"), _)`, `Made::Line` of each, a guideline's through MR 2's
  `as_guideline`, the Matched cuts line given its intent scope by MR 4's
  `scoped`; but a pool check's unchecked hazard whose own line is
  `Own::Unported`.
- `gate::consistent`, a block of the family's own: `signoff::problems`, and the
  PDK's omissions on DRC's line, each "<what> <reason>".
- Gate: the crate's tests, table_test.py's cases of the family among them; all
  146 parity tests; and the probe (`scratch/hazards`, G4) on two seeds. Its
  description gives the counts.

### MRs 4 to 13: the families

How a family plugs in, on MR 2's dispatcher and gate and MR 3's words. A family
MR ports table.py's functions of its family and table_test.py's cases of them,
and touches nothing else of table.py's or of other families'.

**Where its code goes.** A module of its own in `ledare/signoff/table`
(`drc.rs`, `matching.rs`, `voltages.rs`, ...) and its `_tests.rs`, added to
`lib.rs`'s modules and the crate's `srcs`; a function for each of table.py's,
giving the family's `Line`s, or `Result<Line, String>` where table.py can raise.

**Its lines**, made with one set of constructors, `words`':

- `words::line(check, by, sentences, rating)` for table.py's
  `Line(check, by, _join(parts), status)`: its `result` is `words::join` of the
  sentences' words, and `joined` is set.
  `words::single(check, by, sentence, rating)` for
  `Line(check, by, words, status)`: its `result` is the sentence's words as they
  are, `joined` where joining them would leave them so.
  `words::failing(check, by, problems)` is `_failing`, a Not OK line of
  `words::fails(problems)`, "Fails: <problem>; <problem>".
- Each sets `basis` to `RULE`. The family sets the rest, by struct update as
  `lines.rs`' lines do
  (`Line { family: Family::LVS.into(), key: "lvs".into(), ..single(...) }`):
  `family`; `key`, the check's or hazard's key, as `slots` names its place;
  `basis` `GUIDELINE` of a line that table.py's function makes a guideline's (a
  hazard's the dispatcher makes, below); `checked_by`, the structure of what
  checked it; and `items`, every item of its check.
- Its sentences: one of the family's own words is `words::note(words)`; one of a
  helper is the helper's `Sentence`, whose `of` it keeps where the words are its
  alone; `words::sentence(words, of)` makes one with the family's own structure.
  Where table.py adds strings to `parts`, the Rust adds `Sentence`s, and
  `words::words(&sentences)` gives their words to `join`.
- A line that table.py makes `UNLISTED` is a line rated `words::UNLISTED`, the
  proto's `RATING_UNSPECIFIED`, given to `Slot::line` as any other: it holds it
  as Unlisted, which the table neither lists nor counts.
- What follows its rating: the family sets `resting` and `rests_on`, from
  `estimates::rests_on` or its own clauses, their words joined by "; ". It
  doesn't set `against_estimate`, `own_transients` or `rests_on_figure`, nor
  call `heading::marked`: `Slot::line` calls it, the one place that sets them,
  from `resting` as table.py's `heading` and `_rests` read it. A guideline's Not
  OK line is passed to `rests_on` as `Rating::NOT_OK`, as table.py's is until
  `lines` makes it Not followed, which `Slot::line` does.
- A worst: `worst::worst(&[(item, ratio, over)])` gives `Option<Worst>` (`None`
  of none, NaN ratios dropped), and `worst::at_worst(&worst, &of)` its sentence,
  the figure in one of table.py's four forms, its words apart from what the
  bound means: `Of::words("its limit")` or `Of::words("their figures")` of
  figures that a value may be at most; `Of::figure("1.95 V", 1.95, "V")` of one
  of them; `Of::least_figure("3 %", 3.0, "%")` of one that it may be at least,
  whose words get "at least "; and `Of::least_words("their figures")` of several
  that it may be at least, whose words table.py writes without "at least "
  (`signoff_line`'s and narrow poly's "their figures"), but whose structure
  keeps `least`. A family that finds a worst of its own (a least's, narrow
  poly's) builds `Worst { top, value, items, within: vec![] }`, `top` being
  `ratio(value)`, its items by `natural_set` where table.py sorts a set and
  `natural_sorted` where it sorts a list.
- What the block lists: `accepts::listing(check, &listed, &detail, least)`,
  `detail` a `HashMap` of item to note (empty for table.py's None);
  `accepts::accepts` alone, with `counted(check)`, where a family builds entries
  of its own, each bound a float of its own, as the listing's reading gives
  them. An accepted item's `least` holds where its words read "at least", never
  of a counted bound. `unfinished`, `opted_out` and `absent` are table.py's
  `_unfinished`, `_opted_out` and `_absent`.
- Estimates: `estimates::taken(&listed, &block, reader, pdk, hazard)` is
  `_taken`, the reader by the name of its `--estimate-reader` ("signoff",
  "voltages", ...); `estimate(found)` the words of what checked it, and
  `held(found, holds, &taken)` its `HeldEstimate` for `checked_by.estimates`,
  whose `ledares`, `unit` and `short` the family fills.
- Python's words: `words::title`, `and`, `code`, `named`, `unit`, `qualified`,
  `hooks`, `refusals`, `purposes`, `ratio`; `python_max` and `python_min` where
  table.py takes `max()` or `min()` of floats that may hold a NaN.

**Its refusals.** Every helper that table.py can raise in returns
`Result<_, String>`, the words of Python's exception, which the family
propagates with `?`, and in table.py's order: what a family's function computes
before the lines (DRC's verdict, MR 4) goes where table.py computes it, and what
a line reads lazily (`Listed::left_out`) where its line reads it.

**Its place in the dispatcher.** In `lines::slots`, at the same place and under
the same `need` calls, each of its lines, listed or `UNLISTED`, replaces its
placeholder; a family of several lines (the voltages' rows, the guideline deck's
outputs, G13's) gives a slot each, in table.py's order:

- A line outside the hazard loop (DRC, matching, symmetry, the drops, the gaps,
  the voltages' rows, the spec, the guideline deck's outputs, G13's, the rows',
  the spec-held guidelines) replaces its `Slot::unported(...)` (or
  `Slot::unported_by`) with `Slot::line(line)`.
- A hazard's line, in the hazard loop, replaces its arm's
  `Made::Unported(family)` with `Made::Line(line)`: MR 4 the deck's
  (`Family::DECK`), MR 5 the sign-off report's (`Family::SIGNOFF`). The loop
  then does what table.py's `lines` does to every hazard's line, which no family
  does: where the answer is a guideline's, `as_guideline`, its basis and its
  purposes after its "What checked it" (MR 2's), then `Slot::line`. The
  descriptor's unanswered hazards' line is MR 2's.
- A check of the electromigration check's pool replaces its own arm of
  `lines::own`, table.py's `own[hazard]()`, whose `need` stays first:
  `Own::Unported` becomes `Own::Line(its_line(...)?)`. MR 12 has both resistor
  currents', the high-voltage wells', hot carriers' and diode bias's arms, MR 13
  electromigration's, poly currents' and narrow poly's. MR 2 wrote the shared
  dispatch: `own` is called where table.py calls it, of an answered hazard of
  the pool, whose `Own::Line` the loop takes as any hazard's, and of an
  unchecked one where the block has a layout.
- The unchecked hazards are MR 5's (`signoff::unanswered_line`, table.py's
  `_unanswered_line`, its reason `signoff::unchecked_reason(answer)`), in the
  arm `(Some("unchecked"), _)`, which matches `mine`, `own`'s result: None where
  the hazard isn't the pool's or the block has no layout, which composes
  `unanswered_line(..., None, ...)`; `Some(Own::Line(mine))`, which it passes as
  table.py's `mine`, whose failure the line keeps; and `Some(Own::Unported)`,
  where the place stays `Made::Unported(UNANSWERED)` until that check's family
  lands. So MRs 12 and 13 start after MR 5, and their arms of `own` compose both
  their answered and their unchecked hazards' lines: they edit nothing of the
  unchecked arm.
- The matched cuts' line, MR 5's, is a hazard's like any other; after the
  hazards, where table.py's `lines` appends the guideline deck's findings
  outside the matched cuts' intent scope to it, MR 4's `scoped` does so to the
  listed line whose check is "Matched cuts".

Nothing else names the family: the gate compares a ported slot's rows wherever
the slot is, so there is no list of ported families to edit, and families built
in parallel meet in `slots` alone. A row of the family's must be owned by its
slot alone: where two slots of a part could own one row (one title twice, or a
check whose words read as another's rated), the gate fails, and the family's MR
says how the two are told apart.

**Its gate.**

- Its Rust tests port table_test.py's cases of the family ([Tests](#6-tests)).
- `gate::consistent` already holds every line's basis its part's, `result` its
  sentences joined where `joined`, the words of MR 3's kinds of sentence their
  structure's (a failure, a worst in one of the four forms, an acceptance of the
  exceptions file, an unfinishing, the spec's refusals), `resting` its clauses,
  the flags `marked`'s, each part's heading counts its lines', and the data
  rendered; the family adds the kinds that it writes, as
  [Words from structure](#words-from-structure) lists them by MR, and every
  worst item among its line's `items`.
- A Rust test of `gate::compare` gives the crate's markdown as `render` writes
  it, every heading with its listed lines' counts: the gate reads both markdowns
  in the table's form.
- The parity test of every table compares the family's rows from the MR on, and
  a part's heading once every slot of the part is ported, its counts then
  reading the family's ratings, and a table's whole text once every slot of the
  table is. The MR's description gives the counts summed over all 146 tables,
  none differing: rows compared growing by the family's, rows skipped and
  headings compared (`bazel test` of every `_parity_test`,
  `bazel query 'kind(signoff_table_parity_test, //...)'`, and their test.log's
  "parity of" lines).
- Where it applies a judging crate's marks, the apply function and its test go
  in that crate, gated by a probe of the Rust-applied report against the
  Python's replay on every block's report and on mutations of them (the
  layout_in_rust thread's G4). Those MRs rerun that crate's tests and each
  block's test of its check:

| MR | Judging crates edited | Reruns besides the crate's and the parity tests |
| -- | -- | -- |
| 4 | none |  |
| 5 | `answers_reading` (`apply_taken`, `as_taken`'s marks applied) | answers_reading's binding's tests; each block's DRC and sign-off tests |
| 6 | `matching_reading` (`Taking`, `mark_known`) | each block's matching test |
| 7, 8, 9 | none |  |
| 10 | `voltages_reading` (`apply_held`, `kind` made public) | each block's voltage test, and the diode bias's |
| 11 | none |  |
| 12 | `resistor_currents_reading`, `high_voltage_wells_reading`, `diode_bias_reading` (marks); `hot_carriers_reading` verified | those checks' tests |
| 13 | none: (b) and (c) mark a `&mut` report, which MR 13's probe held to their Python replays |  |

**If (b) and (c) haven't landed when MR 12 has**: the table can't render those
lines, as no Python may remain. Wait while MRs 1 to 12 land; if neither crate
has started by then, take them over, which the layout_in_rust thread offers, as
two 16i MRs in that thread's method (a crate behind a binding, gates G1 and G4),
each about 700 and 500 lines of Rust with tests, xhigh, then MR 13.

### MR 8: the spec line

As built, on MR 6 at `2869bbd7b`:

- `spec.rs`: `spec_line` (`spec_line`), `resting_clauses` (`_resting`),
  `chosen_sentence` (`_chosen`) and `stressed_sentence` (`_stressed`), the
  spec's own words the crate `reading`'s, which spec/reading.py's binding calls,
  so that the merge, the problems, a mismatch's resting words and what the
  checks leave out are the same code as the Python's. Its structure: `rests_on`,
  a `MISMATCH` clause for each of `_resting`'s groups, with the estimate's name
  where the clause says one alone, and a `NETLIST` clause for each run's
  netlist; a `Failure` of the spec's problems; the listing's `Acceptance` and
  `Unfinishing`; a `LeftOut` of the block's for each reason that its checks
  leave tests out, its `what` the kinds' keys ("monte_carlo"), and an
  `Unfinishing` of `"unsimulated"`; an `EstimateNote`, `DECLINED` or `GIVEN`, of
  each mismatch and each stress that the block declines or gives its own figure
  or scale for; notes for the lead, the capped supplies and the mismatches that
  Ledare deals; no item.
- `lines::slots`: the spec's `Slot::line`, at its place, its row's words "Spec"
  alone. lines_tests' `inputs()` gained a spec report before and after layout,
  met, as a block with a spec now needs them.
- `gate::consistent`: of the spec's line, each clause after its rating a
  mismatch's or a run's netlist, said of its run; each of its `LeftOut`s the
  block's and `describe_unsimulated`'s words of its kinds and why
  (`spec::unsimulated_words`); and no item.
- No judging crate edited.

**What MR 9 reuses of it.** The spec-held guidelines read the same shards:
`spec::merged` is `spec_held_lines`'
`for report in spec_reading.merge(reports): summarize(report)` (each check's
shards merged, then each summarized, the refusals in their `ValueError`s'
words), `spec::known` is
`spec_reading.expectations_of(listed.entries(_POSTLAYOUT))` as the spec's
`problems` takes it (`_short`), and `spec::faulted` gives the words of the
exception that spec/reading.py's binding raises of a `reading::words::Fault`
(`describe_condition` in `_incomplete`). `spec_line` itself merges and
summarizes inline, as table.py refuses a check's shards of other than one check
before it summarizes them.

### MR 9: the spec-held guidelines

As built, on MR 8:

- `spec_held.rs`: `spec_held_lines` (`spec_held_lines`), `resistor_size_line`
  and `supply_wiring_line` (`_resistor_size_line`, `_supply_wiring_line`),
  `holds`, `holding`, `resistors`, `supplies`, `incomplete`, `short` and
  `held_by` (table.py's of those names). Each line sets its own basis, a
  guideline's, and its purposes in its "What checked it", as table.py's
  functions do: not the hazard loop's `as_guideline`, as the spec-held
  guidelines are no hazard of the catalogue. It reuses MR 8's `merged`, `known`,
  `faulted`, `resting_clauses` and `unsimulated`. Its structure: the key, the
  kind of what holds it ("RESISTOR_SIZE", "SUPPLY_WIRING", as the slot had it);
  `checked_by`'s source, a guideline's, and its purposes; the resistor line's
  `rests_on`, MISMATCH clauses; a note of each sentence, but an `EstimateNote`
  `DECLINED` of a class whose estimate the block declines, and a `LeftOut` of
  the block's of its Monte Carlo tests left out; and an item of each holding
  limit summarized at each stage that holds it, its `state` the stage, `over`
  where it falls short and `accepted` the block's reason after layout.
- `resistors` walks the circuit's modules once each, as Python's walk of a
  module placed twice ends on the same last cell of a class, and refuses, in
  Python's words ("maximum recursion depth exceeded"), modules nested 300 deep,
  where Python's recursion would refuse near 1,000 (Parity hazards).
- `lines::slots`: the spec-held guidelines' lines by `Slot::line`, in place of
  their placeholders, after the circuit's `need`; a guideline whose block has
  nothing that it is of has no slot, as table.py lists no line of it.
  lines_tests' `the_spec_held_guidelines_last` gives its block a resistor and a
  supply, and MR 5's `the_family_s_slots` a circuit of an empty top.
- `gate::consistent`: of a spec-held line, its key what holds it, which its
  "What checked it" names, its one source a guideline's, and each item a holding
  limit's at a stage that holds it.
- Titles: on every table, neither spec-held title, "Top metal for supply and
  ground" or "Resistor size for accuracy", is the check of any other line, nor
  does either start with another line's check (the probe, below).
- No judging crate edited.

### MRs 10 and 11: the voltages

MR 10, as built, a row's words and structure, which no slot holds yet:

- `voltages.rs`: `voltages_line`, table.py's `_voltages_line`, of a report that
  holds the row's findings alone, held and judged already, as the split gives
  it, with the row's listing (`Listed` whose `voltages` entries are the row's),
  its problems and Ledare's figure of each finding that an estimate held
  (`estimated`, a `BTreeMap` by estimate and figure key, sorted as `sorted()`
  sorts the tuples); and `own_transients`, `_own_transients`, a note a class.
  What follows the rating is `rests_on`'s clauses of the estimates at Ledare's
  figures and at the block's own (`row`'s and `original`'s `Taken`, as
  table.py's two) and `OWN_TRANSIENTS`. `checked_by`: the findings' sources,
  `voltages_reading::kind`, what it measured, the hooks and the conditions, and
  a `HeldEstimate` of each estimate held, `AS_LEDARES`, `OVERRIDDEN` with
  Ledare's figures and the block's in volts, or `DECLINED`. The stated junctions
  are an `Acceptance` of statement `forward_bias`; the stale statements, the
  items beyond the block's own figure and the own transients are notes; a
  quantity left unchecked is a `LeftOut`, the report's, or the block's where it
  declines the estimate. `items`: every finding of the row's report, its device
  and its causes' nodes a `Place`. Refused, in Python's words, where table.py
  raises: `_given`'s KeyError, a name's natural order, a ratio, a bound of the
  listing.
- `voltages::inconsistent`, which `gate::consistent` calls of a voltage row:
  what checked it begins with its structure's words (sources, kind, measured,
  hooks, conditions), the stated junctions' words their acceptance's, and each
  estimate that its rating rests on among those that checked it; and the
  structure that the words don't say, the view's contract: each item's figure a
  most in volts, `held` of a figure and no reason against it, `over` only where
  held and above it; of a row composed of its findings, its worst as
  `worst_of_items` derives it of the items, the function of which the composer
  writes it, every field by bits, and its stated junctions those of each item's
  judged finding; why the block accepts each item (`Item.accepted`, the reason,
  as every family's is, and a stated junction's on its acceptance's item too,
  `AcceptedItem.why`), what does where that isn't the entry of its own name
  (`Item.accepted_by`: another name's entry, a node's by its cause, the
  junction's statement `forward_bias` or the block's own figure for the class's
  transients `transient_figure`; since C1, `known_violation` of any entry and
  the other name in `Item.accepted_as`,
  [The items' contract](#the-items-contract)) and an entry's bound, each its
  acceptance's, the bound to the bit as the check marks it (since C1, as the row
  lists it), an entry accepting an item only on a row that lists the entry, so
  that every bound is of an entry of the row, a reason only where something
  accepts it, the source's, an empty one too, as table.py renders it; each
  clause after the rating its kind's of its estimate's `HeldEstimate` ("<holds>
  against <firmness>" of `AS_LEDARES`, the block's own figure of `OVERRIDDEN`,
  `OWN_TRANSIENTS`); and each quantity left unchecked "<quantities> unchecked:
  <why>", the block's where an item of the reason carries an estimate that a
  `DECLINED` `HeldEstimate` names, which the row gives of every estimate that it
  declines. A Rust test mutates each with the words left as they are. The items
  are the report's findings, field for field, in its order, which a test and the
  probe hold, as no word decides an item's value, place or order. `consistent`
  holds the hooks in what checked it of the families whose words write them so
  (`gate::HOOKED`, the voltages' rows; the electromigration check's pool's lines
  hold theirs in their own checks).
- `voltages_reading`: `apply_held(&mut report, &events)`, voltages_reading.py's
  `_held`, which makes `hold`'s events on a copy, and `kind`, made public, which
  is `KINDS.get(kind, "figures")`; `hold`, `known_issues` and `python_sort` are
  unchanged. `known_issues` marks its `&mut Report` in place, mark for mark as
  `_marked` replays them, so a Rust caller reads it marked; a crate test holds
  both, and `hold`'s events on a copy equal to `hold`'s own copy.
- Not in `lines::slots`: a row's inputs are the split's, MR 11's, so the parity
  tests compare no voltage row before it. The probe (G4, scratch/voltages_row in
  MR 10's worktree) holds the row to table.py's, words and refusals' words, on
  every row that `voltages_lines` composes of every table's real voltage
  reports, of 12 mutations of each report and listing, and of mutations of the
  rows' own inputs, and `consistent` on each listed row; and `hold` and
  `known_issues`, the Rust-applied reports to the Python's replays: on two
  seeds, on main at `b6fa2a95b` and on MR 13 alike, 37,935 rows (1,230 of the
  real reports, 35 refused alike) and 5,642 holdings, 5,635 of them marked by
  `known_issues`, 6 refused alike by it and 1 by `hold`, none differing.

MR 11, as built, the rows' split and their slots:

- `voltages.rs`: `voltages_lines`, table.py's, of the report as the action wrote
  it, the block, its listing and the circuit. The report is held (`hold` of
  `estimates::taken(listed, block, "voltages", pdk, "")` and the block's
  transient figures, its events made on a copy by `apply_held`, refused where
  `held.refused` is a kind, as `repr` of it) and judged:
  `known_issues(&mut held, ...)`, the opt-out's verdicts
  (`pool_reading::opt_out_verdict`, the whole check's, then each entry's that
  the whole check's doesn't say, in sorted order), or the report's error. Each
  finding goes to its row (`voltage_part`, `_voltage_part`), a finding that the
  block's own figure holds to Transients, and each entry to the rows of the
  findings over their figures that it covers (`by_entry`), else to its item's
  rows, else to its quantity's row, or Junctions of a node's entry by a cause
  other than overshoot; each issue to its entry's rows, else to those of its
  item's findings over their figures, else to its item's, else to the use's
  supply; an estimate's issue to the rows of the findings it holds, or of its
  measured fields, refused "voltage report has no scope for <estimate>" where
  none. Each row of `PARTS` is `voltages_line`'s of the row's report, its
  listing the entries on its row (`replace(listed, ...)`), its problems the
  shared ones then its own, once each; or Unlisted where it has nothing, no
  statement, no entry, no problem and isn't among the rows that apply. Where the
  check couldn't measure, the rows that apply are the circuit's
  (`voltage_inventory`, `_voltage_inventory`), the use's supply where a shared
  problem has no other, and Transients wherever the block gives its own figures
  for transients. The inventory walks the circuit from its top, depth first,
  refusing a missing module as `repr` of its name, as its KeyError, and a module
  that places itself, or a walk past 300 levels (`LEVELS`), as Python's
  RecursionError, "maximum recursion depth exceeded"; each module's height is
  kept, so the walk is linear in the circuit, and a module met again lower down
  refuses where its walk would have gone past `LEVELS`. So the limit can change
  which refusal is said, not only add one: where such a module is followed by a
  missing one, table.py walks it again within its own limit and raises the
  missing one's KeyError, and the crate the RecursionError (MR 11's review, a
  test in both orders). A device's rows are an exhaustive match of its kind
  (`rows_of`), as decisions/schematics.md asks, gate and channel the MOSFETs'
  alone.
- `lines::slots`: the five `Slot::unported(Family::VOLTAGES, ...)` are
  `Slot::line` of each row, in `PARTS`' order. Of a hazard that the PDK answers
  unchecked, a row is listed only where it fails ("Fails: ") and is Unlisted
  otherwise, as table.py's `lines` leaves it out.
- No judging crate is edited.
- voltages_tests.rs: table_test.py's voltage cases on the crate's split,
  `row_of` gone, and its nine cases of the split: an estimate error that fails
  only its row, one shared by quantities once, a whole voltage error on every
  applicable row, an unheld estimate's scope, a stale entry beside an opt-out,
  the rows' isolation of findings and accepted nodes, the empty rows, the
  opt-out's inventory, and the report unmutated; the inventory's walk, deep,
  wide, cyclic and missing. The structure's tests are of the split's rows, and
  two of a row given `voltages_line` by hand (`by_hand`): a state that the split
  gives only of a report whose ratios the probe mutates, an entry's bound of 0
  or -0 that the row's items meet. Committed besides the probe: the split's
  refusal of a forward bias of neither polarity, an estimate's issue of no row,
  and a repeated estimated key keeping its last figure.
- With MR 12, no slot of `slots` is unported: the hazard loop's `Made` goes, and
  `Slot::unported`, `Composed::Unported` and the gate's handling of unported
  rows stay, for MR 14 to decide of.
- Gate: the parity tests compare the 611 voltage rows of the 146 tables, none
  differing, and, on MR 12, every table's 9,768 rows, 477 headings and whole
  text, each byte for byte table.py's; the probe (G4, scratch/voltages_rows in
  MR 11's worktree) holds the crate's split to table.py's on every table's real
  voltage reports and 12 mutations of each report and listing, every row's words
  and the split's refusals' words, with `inconsistent` and `consistent` on each
  row, beside MR 10's probe of the rows.

### MR 12: resistor currents, high-voltage wells, hot carriers, diode bias

As built, on main at `b6fa2a95b` (MRs 1 to 9), then rebased on MR 13 at
`1307f58a7`:

- `resistor_currents.rs` (`resistor_currents_line`, both keys),
  `high_voltage_wells.rs` (`high_voltage_wells_line`), `hot_carriers.rs`
  (`hot_carriers_line`, `_aging_critical`) and `diode_bias.rs`
  (`diode_bias_line`), each its line, its items and its `problems`; and
  `pool_shared.rs`, what the four share: the block's entries as the pool's
  judges take them (`known`), the kind of a line (`Shape`), acceptances' items,
  what follows "What checked it", estimates' clauses and notes, the report's
  left-out sentences, and `problems`, which `gate::consistent` calls. Each line
  is its test's verdict on a copy of the report as the test marks it: `judge`
  then `apply_marks` (resistor currents, wells, diode bias), or the hot
  carriers' `judge` on the `&mut` copy, which marks it as it goes.
- The judging crates' edits, additive:
  `apply_marks(&mut Report, &Marks) -> Result<(), Raised>` in
  `resistor_currents_reading`, `high_voltage_wells_reading` and
  `diode_bias_reading`, each with a `Raised` of its own (`Index`, `Type`,
  `UnicodeEncode`, `python()` its class and words), the marks made in the
  Python's order, those before a refusal left made, and tests in each crate's
  package; `hot_carriers_reading` unchanged.
- `lines::own`: the five arms `Own::Line`, which compose both the answered
  hazard's line and, through MR 5's `unanswered_line`, the unchecked one's; with
  MR 13's three, every arm of the pool's is a line, so `own` gives its line
  alone (`Option<Line>`), and MR 2's `Own`, whose `Unported` nothing makes now,
  is removed.
- Items: `Item.role` (MR 7's) marks an item's kind where a line has several, the
  resistor currents' "state" and "peak" and the hot carriers' findings' names;
  `quantity` stays "".
- What stays words only: the hot carriers' "Stated aging-critical" sentence and
  "No MOSFET at its class's least length", the wells' lead (re-derived only in
  its covered nets), the diode bias's rule in "What checked it".
- Its review (approve after five must-fixes, no markdown mismatch) found the
  wells' items held to a figure that a rule about marking has none of, now
  `role` "above" or "within" with nothing held; a clause of an estimate named
  twice matched to the first of its name, now to the next in order; a bound, and
  of diode bias a reason, that no acceptance names passing; the resistor
  currents' omission of the activities held in its words alone, now in its owner
  and its presence too (`CheckedBy.activities`); and an estimate's unit and
  taking unchecked. Each is fixed and tested by a mutation of a composed line,
  and the hot carriers' "What checked it" is matched clause by clause, as
  poly.rs matches it.
- Gate: the crate's tests; all 146 parity tests; and the probe (`scratch/pool`,
  G4) on two seeds. Its description gives the counts.

### MR 13: electromigration, the poly currents and narrow poly

As built, on MR 5 at `df5f46dbf`, in parallel with MR 12, then rebased on main
at `b6fa2a95b`, MRs 1 to 9 merged:

- `electromigration.rs`: `electromigration_line`, its verdict the crate
  `electromigration_reading`'s `as_taken` and `judge` on a copy of the report,
  which they mark as report.py's replay does; each item a layer's worst (`role`
  "worst", the figure of its current in `quantity`, over its limit where a wire
  of its layer is) then each of its wires over the limit ("over"), named as the
  block lists it, "vdd: m3", with the figures that its verdicts read
  (`judged_of`), a wire's or a cut's unit, its state and condition, what the
  block lists of it, its layer's estimate, why no figure holds a worst (no
  source, or the block's decline), the report's words of it (`describe`) and its
  place: its net and layer, its point, the instance that holds it and that
  instance's child (`Place.child`, new); the "<what> unchecked: <why>"
  `LeftOut`s that it writes, the layers that no source limits (`REPORT`) and
  those whose estimate the block declines (`BLOCK`); and `problems`, the gate's
  block of the family.
- `poly.rs`: `poly_currents_line` of both keys, its verdict the crate
  `poly_currents_reading`'s `judge` on a copy; each item a net by its worst run,
  of narrow poly a least's in µm, held where a run's drop is critical, else in
  mA per µm, at the run's point and instance; "Over <activities>, unchecked:
  <why>" a `REPORT` `LeftOut`; and `problems`.
- `lines::own`: the three arms are `Own::Line`, which the hazard loop takes as
  any hazard's, and `_unanswered_line` as its `mine`.
- `gate::consistent`: the two families' `problems`, each check with a test that
  changes the structure and leaves the words. What checked a line is compared
  before the purposes that `as_guideline` adds (narrow poly is a guideline on
  both PDKs); a clause of what a rating rests on is matched to the estimates in
  their order, as a report may name one twice; a re-derived worst is compared by
  its bytes, as a NaN figure is no figure's equal.
- No judging crate is edited.
- Its review (approve after three must-fixes) found the gate passing a bound on
  an item that no acceptance names, an item's over that contradicts its line's
  rating, and rejecting a right poly line of many overridden copies of an
  estimate, whose "What checked it" it matched by enumerating at most 64
  combinations; each is fixed, the last clause by clause, and tested by a
  mutation of a composed line. An electromigration item's kind moved from
  `quantity` to `Item.role` ("worst", "over"), `quantity` now the current's
  figure; `same_bound` and `figure_of` copy signoff.rs's, for MR 14 to share.
- Gate, as run: the crate's tests, table_test.py's cases of the families among
  them; all 146 parity tests; and the probe (`scratch/mr13`, G4) on two seeds.
  Its description gives the counts.

### MR 14: the switch

As built, with three changes to the plan below, the coordinator's: `gate.rs`
keeps `consistent` and every family's block of it, as the sign-off view reads
the structure and only `consistent` holds it to the words, and each table's
parity test becomes a consistency test; the whole-table cases of table_test.py
are ported as Rust tests of `slots`; and the families' copied helpers are left
for a follow-up to share.

- `_signoff_table` makes `name_signoff_table` a `signoff_table_binary`
  (ledare/signoff/table/table.bzl), a script that runs
  `//ledare/signoff/table:signoff_table` with `--target` and `@` the table's one
  file of arguments, the Rust table's, then what it is given; its launcher
  passes `--output` alone. `_signoff_table_arguments` lost `rust`.
- `name_signoff_table_consistency_test` (`signoff_table_consistency_test`,
  consistency_main.rs) runs the table's binary with `--data`, composes the table
  in its own process, and holds the printed markdown to `render`'s, the data's
  bytes to the composed table's encoding and its decoding back to the same
  bytes, and `consistent` to no problem.
  `//ledare/signoff:reading_measuring_crates_test` holds its program as it held
  the parity program.
- Deleted: table.py, table_test.py, `//ledare/signoff:table` and its entry in
  `//ledare:judges`, `//ledare/spec:holds_py_pb2`, which only table.py read,
  parity.bzl, parity_main.rs, `gate::compare` and what served it alone (`read`,
  the rows' ownership, `WHOLE`), and `Slot::unported`, `unported_by`, `ported`,
  `Composed::Unported`, `Slot.checks` and `Slot.by_prefix` (a slot keeps its
  line's `check`). gaps_alike_test.py holds the report's widths that the line
  rates; relaxed_tests.rs holds the line's words.
- `//ledare/signoff/table:signoff_table` is no longer `testonly`; each table's
  binary is, as the reports that it reads are, and the consistency program.
- whole_table_tests.rs: table_test.py's cases that read several families' lines
  at once, on a port of its toy block's reports and of its estimated ones,
  through `slots`, on the answers' set that fills the least of the catalogue
  (sky130A's poly current set, gf180mcuD's matching set), as table_test.py read
  the catalogue unfilled.
- Gate, as run: the parity tests at the base with `WHOLE` set, all 146 passing,
  9,768 of 9,768 rows, 477 of 477 headings and every table's whole text
  compared; G2, the 146 sign-off tables rendered at base and head, `diff -r`
  empty; the 17 `rendered_table_test`s and the 146 consistency tests passing.

The plan's text, before the build:

- The parity test compares whole files on every table: the headings and the
  introduction too ([The gate](#5-the-gate)), `gate::WHOLE` set; it passes
  before the switch.
- `_signoff_table` runs the Rust binary: `name_signoff_table`, a small rule of a
  script that runs `//ledare/signoff/table:signoff_table` with
  `--target=//<package>:name_signoff_table` and the arguments' file, as
  `bazel run` does, and its launcher, `ledare_table` of that binary; the Rust
  table's file of arguments becomes the only one.
- Deleted: table.py, table_test.py, `//ledare/signoff:table` and its place in
  `//ledare:judges`, the parity tests, parity.bzl, parity_main.rs and gate.rs,
  and the parity program's place in `reading_measuring_crates_test`.
- Docs ([Docs and decisions](#8-docs-and-decisions-to-change)).
- Gate: the whole-file parity on all 146 tables at the MR's base; every
  `rendered_table_test` passing on the Rust binary; G2
  (`bazel run //blocks:tables` and the fixtures' render at base and head,
  `diff -r` empty); the MR description's audit of each deleted case and where it
  is held now.
- Reruns: the 146 table binaries, the 17 rendered_table_tests, the judges'
  analysis tests.

## 5. The gate

**A parity test per table**, generated by `_signoff_table` beside the binary
(`name_signoff_table_parity_test`, a rule of ledare/signoff/table/parity.bzl),
so that every block, variant and fixture has one and a new one gets one. Its
program, `//ledare/signoff/table:parity` (parity_main.rs), runs table.py's
binary and the crate's on the target's two files of arguments, as `bazel run`
runs each, the crate's writing its data too; makes the crate's table again in
its own process, which the crate's binary must have printed and its data must
hold; checks the data's words against its structure; and compares table.py's
rows with the crate's. On a difference it fails, naming each row on both sides,
and writes both tables to the test's undeclared outputs. A test, not an action:
table.py is tagged `judges`, which no action's program may contain, and
verification.md rejected "an action that renders the table". No launcher is
needed: a Rust launcher tagged `ledare_table` would write a second
`<name>_signoff.md` for `//ledare/tables:render` until MR 14.

**While families are missing**: the crate's dispatcher (lines.rs, `slots`) gives
every line of each process in table.py's order as a `Slot`: its family, key and
part, the words that its rows may have (its check's words, or how its "What
checked it" begins, as the guideline deck's outputs' do), and either its
family's line, listed or Unlisted, or nothing yet. The comparator (gate.rs,
`compare`) holds both markdowns, table.py's and the one that the crate's binary
wrote, to each other and to the slots:

- Each is read in the table's form (`read`): the comment that names the binary,
  the title, the introduction, then each part's blank line, heading (as
  `heading::heading` writes it), blank line, header, the line below it and rows
  of three cells, and a final newline, so that every byte that no line says is
  alike on both sides, and a markdown of another form fails.
- Their first lines must be alike; table.py's introduction one of its four, and
  the crate's the one that its listed lines' flags give.
- Each's parts must be its processes' Rules, then Guidelines where it has any,
  in the block's order, each once: a part twice, parts swapped, a process's part
  missing, or a Guidelines part of no row, on either side, fails. A Guidelines
  part of table.py's alone whose rows are of families not ported yet stays
  allowed.
- Each part's rows: each of table.py's rows is owned by the one slot of the part
  whose check's words, `"<check>: "` and a rating after it, or whose "What
  checked it" prefix, it has, never by parsing table.py's words for structure. A
  row that no slot owns, or that more than one could own (two slots of one
  title, or a check whose words read as another's rated), fails rather than
  going to the first; so does a row of an earlier slot after a later one's. A
  slot of a family not ported yet owns any number of rows (the guideline deck's
  outputs), skipped; a ported one listed exactly one; a ported one Unlisted
  none. The crate's rows are its listed slots', one each, in their order, each
  of its slot, and table.py's row of each listed slot must be the crate's
  written row, byte for byte.
- The crate's headings are its listed lines' counts (`heading::summary`), and it
  has no Guidelines part of no line; table.py's heading, which counts every
  line, is compared where every slot of the part is ported, a table's whole text
  where every slot of it is, and every table's whole text once `gate::WHOLE` is
  set, which MR 14 does.

Each run prints how many rows it compared of how many, how many it skipped, and
how many headings it compared of how many. Three things aren't compared until
their families are ported:

- what a row of a family not ported yet says;
- table.py's heading of a part not every slot of which is ported;
- table.py's introduction's optional sentences, of the estimates and of the
  block's own transients: table.py's may say one that the crate's omits, with no
  proof that a row of a family not ported yet needs it, until the whole text is
  compared. The crate's may say none that table.py's doesn't, and must be its
  own lines'.

table.py stays untouched: the partial mode is the crate's alone.

**The consistency check** (gate.rs, `consistent`): the crate's data, decoded,
holds each line's basis its part's, `result` equal to `_join` of its sentences'
words where `joined`, the sentences whose structure says their words whole
([Words from structure](#words-from-structure)) their words, `resting` its
clauses' words joined by "; " where it has clauses, the flags that the heading
and the introduction read the words' own (`heading::marked`), each part's
heading counts its lines' (`heading::summary`), and it renders; the family MRs
add what their structure holds.

**What it costs**, as MR 2 ran it on main at `2d3baab53`: the 146 tests took 402
s together, 2.8 s each on average and 6.3 s at most, against 10,096 s of a full
test run (verification.md:5279); the Python table alone took 0.13 s warm on the
inverter, 6.3 s cold (ran, above). Their first run builds every table's reports,
which the blocks' own tests build anyway: on this machine 452 s, 3,865 actions
run, mostly of main's changes since the reports were cached, and 1,856 from the
disk cache. Each MR that edits the crate reruns all 146; their reports are
cached. Cheap enough to stay in the suite until MR 14.

**Beside it**, each MR runs what the layout_in_rust thread's MRs ran: G1, every
test that reaches a touched file compared at base and head, for the judging
crates' edits; G4, the probe, for each apply function and for `ratio`; and G2,
the tables rendered at base and head, at MR 14 alone, where the parity test
already holds every table before.

## 6. Tests

table_test.py's 134 cases build reports in Python and hold the lines' words
(read). They are tests of plain data, so each becomes a Rust test in the crate,
in the family's MR, its made-up reports built as buffa messages by a test module
of the crate's (`_reports`, `_estimated_reports`, `_electromigration_reports`,
`_hot_carriers_report`, `_diode_bias_report`, `_poly_report`, `_held_reports`:
about 500 lines of Python, ~600 of Rust), and the PDKs' answers read from the
table answers files as data. None needs a new fixture: none draws. The 17
`rendered_table_test`s hold the binary on real fixtures (a block without a
layout or a spec, an unfinished one, a variant elsewhere, estimates,
transients), and stay as they are. table_test.py runs until MR 14, so every case
is held twice until then; MR 14's description audits each deleted case against
its Rust test, as 15j's and 16j's did.

By family (ran: `scratch/signoff_table_plan/tests_by_family.py`, corrected by
hand where a case's words named another family's):

| Family | Cases | Classes | MR |
| -- | -: | -- | -- |
| Frame: arguments, printing, writing | 10 | ParseTest 2, MainTest 8 | 1, 2 |
| Shared words, rating, heading, whole table | 15 | RatioTest, PurposesTest, LinesTest 11, TwoPdksTest 2 | 3, 14 |
| DRC, deck, LVS | 1 | LinesTest | 4 |
| Package guidelines, G13, rows | 12 | PackageGuidelineTextTest | 4 |
| Symmetry, drops, gaps | 5 | LinesTest 3, PackageGuidelineTextTest 2 | 7, 4 |
| Matching | 9 | LinesTest | 6 |
| Sign-off report hazards | 16 | LinesTest 10, EstimatesTest 6 | 5 |
| Unanswered hazards | 2 | LinesTest | 5 |
| Voltages | 19 | LinesTest | 10, 11 |
| Resistor currents, high-voltage wells | 2 | LinesTest | 12 |
| Hot carriers | 9 | HotCarriersTest | 12 |
| Diode bias | 5 | DiodeBiasTest | 12 |
| Electromigration | 4 | LinesTest 1, ElectromigrationEstimatesTest 3 | 13 |
| Poly currents, narrow poly | 6 | PolyLinesTest | 13 |
| Spec | 8 | LinesTest | 8 |
| Spec-held guidelines | 11 | SpecHeldTest | 9 |
| **All** | **134** |  |  |

Of the whole-table cases, "a block that passes", "each line is rated", "what
nothing could check" and "guidelines rate Not followed" read every family; they
move in MR 14, or in the last family MR before it. "A check with nothing that it
holds" covers every pool check's absent line; it moves with MR 12, its
electromigration and poly parts with MR 13.

## 7. Parity hazards

Each place where Python's behaviour shapes the words, and what holds it in Rust
(read, unless marked):

| Hazard | Where in table.py | Rust |
| -- | -- | -- |
| `format(x, "g")`, `".3g"`, `".4g"`, `".Nf"` | everywhere a figure is written | `python_format::format_g`, `format_general`, `format_fixed` (//ledare:python_format_rust) |
| `round(x, n)`, `n` possibly negative, then `".Nf"` | `ratio` (482) | `python_round::round` (MR 3): the exact decimal of the double rounded half to even at `n` and read back correctly rounded, as CPython's dtoa mode 3, past 323 places the value, before -308 a zero of its sign, an overflow refused in its OverflowError's words |
| `math.floor(math.log10(x))` | `ratio` | `f64::log10` calls the platform's libm as CPython does (inferred); the probe covers powers of ten |
| `round(at_most)` to an int | `_bound` (631) | `f64::round_ties_even`, -0 written "0"; a NaN or ∞ refused, as Python raises (`accepts::bound`) |
| `max()`, `min()` of floats that may be NaN | `_own_transients` (1849, 1851), `signoff_line`'s least (1769), narrow poly (2538), the spec's cap (2935) | `words::python_max`, `python_min` (MR 3): the first, replaced only where strictly greater (or less); `_worst` drops NaN first |
| int / int | `gaps_alike_line` (1267, 1271) | `python_format::true_divide` |
| `sorted()` of str | throughout | `str`'s order is code points', as Python's; no surrogate can reach the table (below) |
| `sorted()` by a float key that may be NaN | `_accepts` (661) | `voltages_reading::python_sort` (CPython's list sort, a module of that crate, not a crate of its own) |
| natural order: `re.split(r"(\d+)")`, `isdigit`, `int` | `_natural` (567) | `words::natural` (MR 3): `signoff_items::natural`'s parts, with its table of Python's Unicode digits, and the empty text parts that `re.split` gives before a leading number and after a trailing one put back, as `_natural`'s order differs from that crate's (`"1"` comes before `"A"` in table.py, whose key starts `""`, and after it in `signoff_items`, which puts text first); a text part that `isdigit` counts but `\d` doesn't ("M1²"), or a number past `int`'s 4,300 digits, raises in Python: refused in `int`'s words |
| `sorted(set, key=_natural)`, whose ties keep the set's order | `signoff_line` (1771), `_own_transients` (1850, 1853), `_voltages_line` (2307) | Python's order of tied items ("M1" and "M01") is the set's, which `PYTHONHASHSEED` varies, so table.py isn't deterministic there today (inferred from CPython's str hash); `words::natural_set` (MR 3) breaks the tie by the strings' code points, a departure where Python had no answer. `_worst` sorts a dict, whose ties keep its order, as `worst` does. MR 3's probe (ran) found no two distinct items that tie among the items, names, devices and nodes of any report of the 146 tables at `2d3baab53`, so no table's parity is at stake today |
| dict order, `dict.fromkeys` | throughout | `listing::Dict`, and vectors in insertion order |
| a dict keyed by floats that may be NaN, whose keys are alike where equal or the same object | `_accepts`' bounds (647) | `accepts::accepts` keys bounds alike where equal (a 0 and a -0 too), and two NaNs apart, as two NaN floats of their own are: each entry's bound is its own float as the listing's binding gives it. A dict of entries that share one NaN object, which no reading gives, is one clause in Python and two here (MR 3's review; pinned by `two_nan_bounds_are_two_clauses`) |
| set iteration | `limits_at`, `limits` (single member alone), the voltages' `by_entry` and `affected` (each part's list independent of the order) | none of the table's words depend on it (read, every set) |
| whitespace: `str.split()`, `strip()` | `_cell` (4114), `_join` (564), `_given`'s `.strip()` | `python_format::is_space` (Python's `str.isspace`) |
| `str.splitlines()` of the arguments file | `arguments.expanded` | `python_format::splitlines`: a reason with U+2028 splits there |
| `str.upper()` of the first character | `_declined` (1636), poly and hot carriers' `by` (2500, 2637), symmetry's `by` (1309) | `pool_reading::first_upper` |
| `str.capitalize()` | `_title` (777) | of a hazard's field name, ASCII by protoc; a non-ASCII key refused |
| enum names | `GuidelinePurpose.Name`, `Holds.Name` | a match on the generated enum with no `_`, as decisions.md asks of kinds; an unknown value refused, as Python raises |
| protobuf: invalid UTF-8, unknown fields | every report | buffa refuses invalid UTF-8 as Python's upb does; unknown fields are skipped by both; reports decode with `reports::decoded`'s limits where large |
| text format | the spec's shards | compiled to binary by Python's protobuf (above), so the Rust reads binary |
| surrogates | argv, the arguments file | the file is read as strict UTF-8 by both, and every report string is valid UTF-8, so none reaches the table (inferred); the crates' `&[u8]` code points take a str's `as_bytes()` |
| recursion | `_voltage_inventory`, `_resistors` (walk the circuit) | a loop refusing 300 levels deep, as the sign-off walks do (16h-1), where Python refuses near 1,000: a refusal in a band that no circuit nests. They walk a shared module once per use, exponential in depth; Rust memoizes each module's result, not its visit, so that `_resistors`' last write wins as in Python's order |
| errors | `main` (4314) | exit 2 for arguments, 1 for the rest, as Python's; words kept where MainTest holds them; elsewhere a departure is a refusal, never another answer |

## 8. Docs and decisions to change

- **docs/proposals/done/layout_in_rust.md** (this commit): Decided 18, which
  keeps the table Python and gives it modes; "What stays Python"; the "Not
  chosen" entries "The sign-off table ported with the judges" and "The checks'
  and judges' Python bindings kept for the sweep and the table"; 16i's entry,
  whose modes and bindings name the table, and whose 16i-15 now waits on the
  sweep and the tests alone; "Decisions to revise", for "Ledare renders every
  block's and variant's sign-off table, ...". Each points here.
- **docs/decisions/verification.md** (MR 14):
  - "Ledare renders every block's and variant's sign-off table, ..."
    (5236-5308): table.py on a file of arguments, `signoff.load`, "the functions
    that the test calls: signoff/answers_reading.py's, ...". It becomes: a Rust
    binary of the crate `signoff_table`, which links the judging crates and
    composes each process's lines as `ProcessTable` (signoff_table.proto), from
    the table answers file, and renders them; the count of tables (52) to 146.
  - "A line of the sign-off table is rated ..." (5399): "`lines`
    (ledare/signoff/table.py) rates every line" names the crate's function.
  - "No action's program contains a test's judging code" (133-188): "the
    sign-off table's" library tagged `judges` becomes the crate.
  - A new entry in "The sign-off table", recorded in MR 1 with the proto, done:
    "The sign-off table is data: each process's lines a `ProcessTable` ...",
    with its figures' doubles (Decided 7) and the rejected alternatives; MR 14
    drops its sentence that table.py renders every table until then.
- **docs/decisions/pdks_and_tools.md**, "A check's figure that the PDK leaves
  out is filled from Ledare's estimate ..." (MR 1, done): the table reads a set
  of its own, every estimate of a check's figures.
- **docs/decisions/routing.md:8374** (MR 14): "(`--diagram`,
  ledare/signoff/table.py)" names the crate.
- **docs/writing_a_block.md:2430** (MR 14): "(ledare/signoff/table.py)" names
  the crate. "Sign-off tables" and "Rendering the tables" are otherwise
  unchanged: the commands and the words stay.
- **ledare/BUILD.bazel**, `//ledare:judges` (309-360): MR 1 adds
  `//ledare/signoff/table:signoff_table_rust`, MR 14 removes
  `//ledare/signoff:table`. Two lines, as the layout_in_rust thread's next
  crates add entries there too.
- **ledare/dependency_test.bzl**: names no table (read); no change. The crate's
  `judges` tag keeps it out of every action's program through the existing
  `name_judging_imports_test`. MR 2 adds the table's binary and the parity
  program to `//ledare/signoff:reading_measuring_crates_test`, the judges'
  `no_target_test`, so that neither links a measuring crate; a test of their own
  couldn't name several of those crates, visible to their own programs and
  //ledare/signoff alone.
- **ledare/ledare.bzl** (MR 14): `_signoff_table`'s docstring (7002-7026), the
  arguments rule's comment (6981-6989) and `ledare_block`'s docstring (2685).
- **Comments that name signoff/table.py**: ledare/pdk/signoff.proto:171 and 201,
  ledare/spec/holds.proto:8, ledare/spec/reports.py:7,
  signoff/resistor_currents/resistor_currents_reading.py:55 and
  signoff/voltages/voltages_reading.py:60. An edit of signoff.proto reruns every
  check that reads it, so each is renamed by the next MR that edits its file, as
  layout_in_rust.md's follow-ups do.

## 9. Risks and open questions

01. **The proto is the view's contract, and the view isn't designed beyond the
    mock.** If the view needs something else, the proto grows; fields are added
    with the MR whose family fills them. The repo owner, away when MR 1 was
    built, let the port proceed on it (2026-11-27).
02. **The view as an action.** Settled by the repo owner on 2026-11-26: "No
    action's program contains a test's judging code" gains an exception for a
    manual view target that nothing else builds, with a narrow exemption in the
    dependency test (ledare/dependency_test.bzl). It is a later MR of the
    view's, not this port's.
03. **The reports' places** (gaps 1 to 4 above): parked for the view's work (the
    repo owner's coordinator, 2026-11-27). Gap 3 is the layout_in_rust thread's
    16g; gaps 1 and 4 each an MR that reruns one check's actions. Since, with
    the view's work (2026-11-28): gaps 3 and 4 are closed and gap 1 in part
    ([What fills `items`, family by family](#what-fills-items-family-by-family));
    gap 2, the voltages' findings' coordinates, is open.
04. **The spec's shards in binary.** Settled in MR 1 (Decided 8): main has the
    branch's compiler and action, so that its rebase drops its own compiler and
    points at main's. Each rule compiles its own copy of a block's shards; a
    shared target would save the second compile, which is the view's to make if
    it wants it.
05. **(b) and (c)** of the layout_in_rust thread: MR 13 waits for them, or this
    port takes them over (above). Agreed with that thread on 2026-11-27, and
    stated in layout_in_rust.md's 16i: their judges leave their marks on a
    `&mut` report, or give a plain function that does, with a test in each
    crate's package, so that MR 13 needs nothing added to them.
06. **The judging crates' apply functions** (MRs 5, 6, 10 to 12) are edits of
    the layout_in_rust thread's crates, rerunning each block's tests of those
    checks. None of that thread's next MRs touches them (its answer of
    2026-11-27); each such MR names the crate edit in its title. The
    alternative, applying the marks in the table's crate, reruns nothing but
    writes each replay a second time beside the binding's.
07. **Natural order's ties**, where table.py isn't deterministic (above): the
    Rust orders tied items by their code points (`words::natural_set`). If a
    block's table has such a tie, its parity test can't hold byte identity
    there; none has one: MR 3's probe counted none among every item, name,
    device and node of every report of the 146 tables (ran, at `2d3baab53`).
08. **The python\_\* crates move** to ledare/layout/compat/ in step 9's MRs 5
    and 6, without aliases: the crate's BUILD labels follow.
09. **Quantities.** Decided in MR 1 by the decision's own scope (Decided 7), for
    the repo owner to confirm: if the rule covers this data, its figures become
    `ledare.Quantity` of dimension `"any"` before MR 2 fills them.
10. **Gate cost** if a table's reports aren't cached: the parity test depends on
    every report, as the binary does; it adds no simulation to a full test run,
    whose tests build the same reports (inferred).

## Not chosen

- **The table kept in Python, running the judges' programs as processes**
  (Decided 18 until this port). The owner wants its data as protobuf for a view,
  and the programs don't exist yet; linking needs no modes.
- **Each MR switching its families from Python to Rust**, Python calling the
  crate. It would edit table.py in every MR, beside the layout_in_rust thread's
  edits of the modules that it imports, for no gain: nothing depends on the
  table.
- **The words rendered from the structure alone.** Practical for half the
  sentences; the rest would each need a structure that only the table reads, and
  a slip would move the markdown.
- **The table's answers composed from the readers' files**, each hazard's answer
  from its reader's. It works only while each estimate has one reader, and puts
  a rule of the fill's into the table.
- **A generated Rust listing of the estimates.** The arguments carry it, and an
  edit of `ESTIMATES` reruns the table alone either way.
- **KLayout's categories added to DrcReport.** It reruns every adapter action
  and changes the DRC test's reading, for 40 lines of reading here.
- **buffa's text format turned on.** It rebuilds every Rust proto crate, so
  every Rust program's actions rerun.
- **A golden of each fixture's whole data message.** Every change of a figure
  would move it, as verification.md rejected for the tables; the consistency
  check holds the data to the words instead.
