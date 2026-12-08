<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a parent answers for what it adds to its children's shortfalls

Status: done on 2026-12-08 (Steps 1–5 landed). Proposed on 2026-12-08 (#335,
`61f3d66d8`), from a bug report of the downstream SAR ADC project and a
discussion with the user, whose decisions are recorded in
[The user's decisions](#the-users-decisions). Step 1a (#341, `4b42c1446`)
extracted reason-free `EffectiveInputs` per target and PDK; Step 1b (#344,
`242461266`) recorded `SignoffReport` holder provenance and `tested_children`;
Step 1c (#345, `cd8829984`) recorded exact-field children and per-finding
provenance in pool readings and reports; Step 2a (#350, `03c214b5c`) added
`child_baselines`, wired sign-off baseline arguments, and added the manual
`<name>_<pdk>_signoff_tree` test; Step 2b (#358, `c32339188`) implemented shared
inheritance for `redundant_cuts`, `well_bias`, and `matched_cuts`; Step 3 (#365,
`26f3335d4`) extended it to the cell geometry checks (`tap_contacts`,
`contact_coverage`, `routing_over_resistors`, `mos_capacitor_area`, and
`speed_critical_fanout`); Step 4 (#369, `20309b0b1`) added the shared
`pool_inheritance` engine across the eight participating pool checks
(`electromigration`, `voltages`, `hot_carriers`, `resistor_currents`,
`preferred_resistor_currents`, `poly_currents`, `narrow_poly`, and
`high_voltage_wells`, with `diode_bias` excluded) and cleaned up `blocks/buffer`
on both PDKs (all four `gf180mcuD` `hot_carriers` items and three `sky130A`
`hot_carriers` items removed, while `sky130A` `X1:MN: V_DS` stays parent-owned
at 2.0593 V vs `inverter`'s 2.0510 V and `sky130A` `mid: PMOS forward bias`
stays at 0.1099 V vs `inverter`'s 0.1016 V); and Step 5 settled
[Open question 1](#open-questions) empirically, added `DrcReport.placements` via
`drc_adapt` (with zero DRC/signoff reruns), audited and aligned `G13` and
`DMF.5`, implemented the single shared `guidelines::inheritance` engine across
judge, sign-off table, and sign-off view, added unit and real KLayout end-to-end
fixtures (`gd_leaf` / `gd_parent`), recorded the durable decisions in
`docs/internal/decisions/`, and moved this proposal to `docs/proposals/done/`.
Sections below preserve the original proposal text as written before
implementation (historical framing and pre-implementation citations unless
noted).

## What

A finding of a sign-off check that lies in a placed child's cell is the child's,
and the parent neither counts nor lists it, where the child's own sign-off
checks that cell and finds the same finding there by itself, held to the same
figure, at a value no better. A parent lists only what its own shapes, nets and
use add or make worse, and what lies in no cell that a child's own test checks.

- **It is the matching test's rule, for every check.** The matching test already
  decides so for a placed block's groups
  ([signoff.md, The matching test](../../internal/decisions/signoff.md#the-matching-test):
  "A placed block's groups are measured in the parent, and a shortfall is the
  block's only where the block's own test checks the cell placed"). This
  proposal gives the same rule to the sign-off checks of the cell and the
  circuit, to the checks that read the electromigration check's pool, to
  electromigration itself and to the package decks' guidelines.
- **It is by default.** A parent states nothing to take its children's
  trade-offs. A parent that won't ship one places another child.
- **It compares what was measured, not what was listed.** The parent's finding
  is matched to the child's by the cuts, wires, devices, nodes or markers that
  each measured, and its value is held to the child's own measured value, never
  to the child's `at_most`. A parent can't push a child's accepted shortfall
  further, or swap it for another under the same item, unseen.
- **It goes one level down.** The parent compares with the cell of its instance
  one level down, whose own report holds everything below it. The chip's top
  never meets a gate in a block three levels down unless its own wiring makes
  that gate's finding worse.
- **The parent's table names what it ships.** Each line names, per child, how
  many of its findings the child's own sign-off accepts, and links the child's
  table. Nothing is copied, so nothing goes stale.

## Why

- **It cascades.** Every level of a hierarchy restates every level below it,
  each item by its flat path, each count exact. In the downstream project the
  SAR logic's file holds 804 items of its children's single cuts, which its
  children's files restate of the logic library's cells in turn (the control 223
  of its cells' single cuts and 309 hot carrier items, the bit slice 52 and 74).
  A child's edit that moves one count fails every ancestor's sign-off until each
  is edited.
- **It scales with placements, not with design choices.** An item names a flat
  path, so a cell placed sixty times is sixty items, for one decision made once
  in the cell.
- **The reasons go stale.** A parent can give one `why` over many items, and the
  SAR logic's does, pointing at its children's files. The reason is still a
  copy, written at one time about another block.
- **It hides what the parent adds.** The parent's own findings are a handful
  among hundreds of its children's. The bug report's run of the layout probe of
  the converter's top level failed on 103 items, all inside its three children,
  though its own layout adds only wires on `m3` and `m4`.
- **The decisions were made on small hierarchies.** The buffer and the DAC
  comparator place two or three children one level deep. In the user's words: a
  chip's top level "probably doesn't want to be concerned about a gate in the
  digital logic of an analog block that is used in a specific feature of one
  analog interface".

## Scope

In scope: every check that a sign-off test judges by a block's listing, its
reports, its tests' verdicts, the sign-off table and view, and the decisions
that have a parent list its children's findings.

Out of scope:

- **Rules that make a block unfinished.** A child that lists a shortfall of
  `drc`, `antenna`, `tap_distance`, `device_sizes` or `postlayout` can't be
  placed at all (signoff.md, "A block that lists what a foundry or its use
  rejects is unfinished, ..."). That stays. The rule here has nothing of such a
  child to take, so it needs no exception for them.
- **The matching test.** It keeps its own rule, its own measurement in its
  action, and its rating, which this proposal generalises.
- **The symmetry, drops and post-layout checks.** They read the parent's own
  pairs, nodes and spec, and nothing of a child's listing.
- **G13 and DMF.5's own judgment.** G13 judges a child's cut's end only where
  the parent's own metal draws it, and a DMF.5 finding by the landing's recorded
  provenance (signoff.md, "G13's check reads the finished cell apart from the
  width pass, ..."). Both already decide by what the parent drew; step 5 checks
  that they still agree with the rule.
- **Variants.** A variant takes no entry of its block's (blocks.md, "No entry is
  inherited from the block, ..."). A child and its parent are other blocks, and
  a variant is the same block at other sizes; that stays.
- **Circuit-only sign-offs.** A target without a layout on a PDK gives its
  parents no baseline and inherits nothing from its children; its tree test
  still runs its circuit-only judge ([Left for later](#left-for-later)).
- **How fast a flat check of a large parent runs.** The checks stay flat. A
  chip's top still measures every shape; only the verdict changes.

## Where the code stands

- **The judge** (`typed_signoff_problems`, ledare/signoff/answers_reading.rs)
  keys findings by hazard and item. It fails a finding that the block doesn't
  list (`Unlisted`), a listing that falls short of nothing (`StaleListing`), a
  figure past its `at_most` (`Beyond`), a count unlike its pin (`CountPin` of
  `u_shaped_diffusion`, `StatedPin` of `redundant_cuts`), and an unstated single
  cut, listed or not.
- **An item is a grouping key, not a finding.** A device is "X1/X3:M3"
  (`signoff_items::device`), a net inside a child "XSH/bot" (`At::net`), so
  "XSH/bot: contact"; electromigration's item is a net and a layer over every
  wire and cut of it. A child's net tied to one of its ports takes the parent's
  net's name, without a prefix: the buffer's `vdd: via1` sums one single cut of
  each of its two inverters.
- **A finding doesn't say which child holds it.** `SignoffFinding`
  (ledare/signoff/report.proto) has no instance; the child is implicit in an
  item's prefix, but for nets on ports. The unstated single cuts record each
  via's and each unnamed cut's instance path (`vias[].block`,
  `unnamed[].block`); the stated ones (`StatedSingleCuts`) record their
  rectangles and count, and no holder. Electromigration reports each wire's
  cross-sections and cuts, with the instance one level down that holds them.
- **Three checks hold the block's own shapes alone.** `butted_taps`,
  `source_tap_distance` and `u_shaped_diffusion` read the block's own fingers
  and diffusion, its flattened subcells' included, and no placed block's. A
  parent already answers for its own alone there, and none of them changes.
- **The sign-off checks' action takes nothing of the children** (`_signoff_run`,
  ledare/signoff_reports.bzl). Nor do its tests' arguments
  (`_signoff_arguments_impl`, ledare/signoff_test.bzl), but for the pool checks
  that declare `reads_children`, of which electromigration is the only one: it
  gets `--listed-child`.
- **A block's reports depend on its LedareBlockInfo.** `signoff_reports` reads
  the block's provider, so the provider can't carry them. They are `testonly`
  and private to the block's package; each run writes its report whether or not
  the block passes, and an output group per check key holds that check's.
- **Electromigration's children are found by generator and parameters.**
  `children_of` (ledare/toolbox/signoff/pools/pool_readings.rs) takes an
  instance's declared field, then the first child of the same generator and
  parameters, so a block and its variant of other requirements alone both name
  the first's target. `mark_children` sets `WireCurrent.child`, and the test
  marks `inner` where that child lists the net and layer, which changes no
  verdict: the test has "no figure of the child's own to compare with".
- **The voltage check's verdict reads more than its report.** Its test applies
  the target's own figure for a class's transients, a peak and a time past the
  DC figure, after the action measured (`--transient-figures`,
  ledare/signoff/voltages/voltages_reading.rs). A raw ratio in a child's report
  isn't what the child's check held.
- **Matching knows the tested cells and measures a child alone.** Its action
  gets `--tested`, the cells that the children's own layout actions drew at
  their targets' parameters at any depth (`_tested_cells`, ledare.bzl), compares
  cells by fingerprint, measures a failing group again in the child's cell alone
  and marks it `inner` where the parent adds nothing
  (ledare/signoff/matching/report.rs, `adds`). Its table gives one note per
  holder, with that holder's groups (`inner_notes`,
  ledare/signoff/table/matching.rs), and rates a line of inner shortfalls alone
  as a broken rule, Not OK.
- **The package decks' guidelines are pinned over the whole report.**
  `guidelines::problems` (ledare/signoff/guidelines/guidelines.rs) groups the
  DRC report's guideline findings by ID, children's cells included, judges some
  apart (G13's, DMF.5's), and pins the counts of the rest exactly. The run is
  hierarchical, and both PDKs' reports name the variant of a cell that a marker
  is in; a marker that the parent's shapes cause near a child can be reported in
  the child's variant (third_party/drc/docs/decisions.md).
- **The table and the view have their own arguments.** The sign-off table's and
  the sign-off view's rules (ledare.bzl) each build their inputs apart from the
  test's.
- **The table's `--diagram` reasons are the table's own target's.** A parent's
  table gives a stick diagram's single cuts the reason of the parent's own
  entry, which the parent therefore has to write.

## What the files show

Counted from the exceptions files, not from runs, but for the probe, whose
counts are the bug report's.

| Block | Children | Entries restating children's findings |
| -- | -- | -- |
| Downstream `sar_logic` | bit slices, control | `redundant_cuts`: 804 items of children's single cuts, beside 65 of its own |
| Downstream `control` | logic library cells | `redundant_cuts` 223 of its cells' (beside 28 of its own), `hot_carriers` 309, `voltages` 31 items |
| Downstream `bit` | logic library cells | `redundant_cuts` 52 of its cells' (beside 3 of its own), `hot_carriers` 74, `voltages` 9 items |
| Downstream `sar_adc/probe` | CDAC, DAC driver, sampler | none written: 103 failing items, 93 `redundant_cuts`, 5 `well_bias`, 5 `tap_contacts`, all inside its children; its file holds its own `DMF.1` decline and electromigration opt-out |
| `blocks/buffer` | two inverters | `redundant_cuts` (gf180mcuD's `vdd: via1` and `via2` sum one of each inverter; sky130A's `mid` is `inverter_x3`'s `a`, renamed), `hot_carriers` of `X1` and `X2` |
| `blocks/dac_comparator` | StrongARM, two CDACs | every `guideline_decline`: the StrongARM's and the CDACs' single cuts (`vss` 22 being twice the CDAC's 11) |

- **The pool checks are restated too.** The downstream control lists 309 hot
  carrier items, its cells' transistors at their least length. The SAR logic
  escapes them only because it simulates nothing flat (`unchecked` for
  `electromigration`, which the pool checks follow).
- **The buffer's hot carrier pins are a hundredth below its inverters'**
  (`X2:MN` 2.03 against 2.04 on gf180mcuD, `X1:MP` 2.07 against 2.08 on
  sky130A). Pins are bounds, not measurements; step 4 compares the reports on
  both PDKs before it removes them.
- **No parent restates a deck's guideline.** The only `guideline:` entry in
  Ledare's blocks is the folded cascode's, which places no block.

## The design

### The rule

**A part of a finding is the child's where all of the following hold. The parent
doesn't count it, and its exceptions file can't list it. Every other part is the
parent's, as today, and whenever one of them can't be established, the part is
the parent's.**

1. **The holder.** The instance one level down whose cell holds everything that
   the check measured of the part: the cuts of a connection, a device, the
   diffusion and taps of a region, a wire's cross-sections or a cut array, a
   marker's shapes. Where no one instance holds it all, the parent does. A
   region whose n-well the parent's well joins, or a run of contact coverage
   across a child's edge, is the parent's. A child's cell placed inside a cell
   of the parent's own code, as in an array's unit cell, is one level further
   down and is the parent's, as matching has it.
2. **The exact child.** The holder is the instance of a declared field, and the
   child is that field's own target: not the first child of the same generator
   and parameters, which `children_of` takes today and which this changes, as a
   block and its variant of other requirements can be driven differently. The
   instance is at that target's parameters, and its cell is the one that the
   target's own layout drew, as the matching test's fingerprints tell. A
   placement whose fill the parent pruned keeps the child's baseline only for a
   check that reads no fill.
3. **The same finding.** Each atom of the part is one of the atoms of a finding
   that the child's own report holds, in the child's frame, carried into that
   frame through the placement and its mirror: each check names its atom, a cut
   by its layer and rectangle, a wire's cross-section or a cut array as
   electromigration reports it, a device by its path, a node and its cause, a
   region by the devices and taps in it, a deck's marker by its rule and its
   shapes. A part may hold fewer of them than the child's finding, where the
   parent's shapes fixed some, as a second cut that the parent adds to one of a
   child's single-cut connections. An item's name alone never matches: a new
   overrun at another cut of the same net and layer is the parent's, as is a
   marker that replaced another of the same rule at an equal count.
4. **The same figure, as each target's check takes it.** The parent's check
   holds the part to the same figure as the child's check held it, each with its
   own effective inputs: the same limit, the same rule or cause, the same
   estimates taken or declined, the figures that each overrides, and of the
   voltages the same figure for a class's transients, or neither has one. A
   child's raw finding that its check doesn't hold, because it declines the
   estimate that set the figure, or meets its own transient figure, is no
   baseline: a child's acceptance under its own figures excuses nothing that the
   parent's figures fail. What the parent's use sets for the whole is the
   parent's: an item of the supply that every class of device is held against,
   which no node puts there, is held against the supply that the parent's use
   states. A port's role once the parent joins it is compared by its rule and
   its cause: a body that is on the child's own net in both is the child's; one
   on a child's port that the parent feeds from a net that is no supply is the
   parent's.
5. **The parent's value is no worse, on every component, without a tolerance.**
   Each component that the check holds apart is no worse in the parent than in
   the child's report, as both reports record them: counts and nanometres
   exactly, figures as written. A voltage finding's peak and its time past the
   DC figure are each compared, so a lower peak held for longer is the parent's.
   No rounding allowance is added at any level, so the comparison chains through
   the levels and small worsenings can't add up past what the lowest level
   accepted.
6. **A baseline that the child's check holds.** The child's report on that PDK
   exists, its check ran, and it reports no error that kept it from measuring. A
   child that opts out of the check (`unchecked`), a check that its PDK doesn't
   answer, or a report with errors gives no baseline.

A finding splits into parts by holder where the check counts atoms that each lie
in one cell. The redundant cuts of a net on a port, `vdd: via1`, are a part for
each child that holds some and one for the parent's own, and the parent's item
pins its own part alone: its listing is stale only where nothing of it remains
the parent's. A figure that a whole finding gives, as a region's coverage,
doesn't split. A part in a child that is worse than the child's own is wholly
the parent's, as matching has it; listing only the difference would name a
figure that no check measured.

The redundant cuts keep their rule beside this one. A stated single cut is
inherited where the child's report holds it as stated, by the child's statement
or the size of what it contacts; each stated cut records its holder and the
drawing that stated it, which `StatedSingleCuts` lacks today. An unstated single
cut fails as today, whoever holds it, listed or not.

Inheritance only decides which parts count against the parent's listing, and
only for findings that a listing can accept. Every judgment that a listing can't
answer reads the whole evidence at every level, children's parts included, as
today: an unstated single cut, the matched cuts' disagreement with the deck on
shared cuts, a diode over its figure (the diode bias test refuses entries), a
forward-biased junction that no statement names, and a report's errors. Such a
finding in a child's cell fails the parent's own test too, whatever the child's
report says.

So a parent that adds no device, cut or well over its children, as the
downstream probe adds wires alone, has none of their findings to list. A parent
that drives a child's wire harder, feeds a child's supply from a signal, joins
its well to a child's, or draws a single via of its own on a child's net lists
exactly that.

### What a parent's sign-off claims

- **The parent's test proves what its level adds, and no more.** Every finding
  is the parent's own and listed, or the same finding as a direct child's report
  finds by itself, under the same figures, no worse. Whether the child accepts
  what the parent inherits is the child's verdict, not the parent's: a finding's
  holder can be a block below the one whose test must accept it, as where a
  middle block worsens a leaf's finding in the leaf's cell, and a child's exact
  pins hold its owned residual, the parts that remain its own after its own
  inheritance, which only its children's reports decide. So the parent's test
  reads no child's listing, and its inheritance is provisional.
- **The hierarchy's test accepts it.** `<name>_<pdk>_signoff_tree` runs, for
  every distinct target in the block's effective hierarchy, the block's own
  included, each once, the sign-off judge that the target has: of its layout's
  sign-off, or of its circuit-only sign-off where it has no layout on the PDK,
  each with its own listing and its own children's baselines. It passes only
  where every level does, which by the rule's comparison, which chains, is where
  the whole signs off. It is a test of its own, as building a child's report
  doesn't run the child's test. It is `manual`: a project's `bazel test //...`
  runs its own blocks' sign-off tests, but not those of children from another
  repository, which the tree test covers when it is named; it is what a project
  runs to sign off one block with everything in it. Its guarantee is the
  PDK-listed sign-off judge's alone: matching, symmetry, LVS and the specs keep
  their own tests. The parent's table says that its inherited lines rest on its
  children's sign-offs, and the guide to writing a block says what the tree test
  is for.
- **Three levels, for instance.** A leaf lists a finding. A middle block worsens
  it in the leaf's cell and doesn't list it: the middle block's test fails, as
  the part is its own. A top that changes nothing of it matches the middle
  block's report, so the top's own test passes, and its tree test fails on the
  middle block's verdict. Where the middle block lists it, all three pass.

### What reads what

- **Each report records its findings' parts.** The actions record, per part, its
  holder's path, its atoms in the holder's frame, the item as the holder's cell
  names it, its value, and the field whose target's own test checks the holder's
  cell, or none. The sign-off checks' action gets `--tested` and the fields'
  targets, generators and parameters, as the matching and readings actions do;
  the pool checks read the readings' `children` map, by field. The verdict stays
  the test's (signoff.md, "A check's action measures, and its test judges by
  what the block lists").
- **The children's reports reach every reader through a target of their own, not
  the provider.** A block's reports depend on its LedareBlockInfo, so it can't
  carry them. Each block and variant declares `<name>_<pdk>_child_baselines`, a
  `testonly` rule whose provider maps each field of its effective children to
  that field's target, its `<target>_<pdk>_signoff_reports` by check key, its
  effective inputs, and, for the tree test, its own sign-off arguments and its
  own baselines' provider, transitively. The effective inputs are a reason-free
  file per target and PDK that its extraction gains: every estimate that it
  declines, every figure that it overrides, scalar and named by estimate and
  figure key, which today only the reason-bearing `EstimateReasons` holds, its
  figures for its classes' transients, what a variant takes of its block's
  through `inherit_estimates`, and which checks it opts out of (`unchecked`, and
  the pool checks that follow electromigration's opt-out), as the reason-free
  opt-out file that the extraction writes for the children test already gives
  electromigration's, so that each reader applies the child's figures and
  opt-outs as the child's own test does. A child without a layout on the PDK
  gives no baseline: inheriting from a circuit-only sign-off, by the circuit and
  its simulation forms rather than a tested cell, is left for later, and its
  findings in the parent are the parent's. A layoutless parent, whose sign-off
  is circuit-only, inherits nothing either. A block's macro knows its fields'
  targets. A variant's macro knows only the fields that it replaces, as its
  children are resolved against its block's at analysis (`_child_variants`), so
  its rule takes its block's `<block>_<pdk>_child_baselines` and its
  replacements', and merges them at analysis, by field, as `_child_variants`
  merges the children: an unchanged field keeps its block's baseline, a replaced
  one takes its replacement's, and its block's own verdict and the replaced
  child's are in neither. The test's, the table's and the view's argument rules
  all read it, each check's output group alone. A block's reports and baselines
  become visible to the packages that place it, in Ledare and downstream.
- **What reruns.** The parent's test reads its children's reports and
  reason-free inputs, and no child's listing, so a child's edit of a reason
  reruns no parent's test, but the tree test that reads that child's listing; a
  change of a child's layout, spec or figures does, as it does today through the
  parent's own report.
- **One comparison for the three readers.** The judge's crate decides which
  parts are inherited, and the test, the table and the view all call it on the
  same inputs, so they count and rate alike.
- **The failures say whose.** A parent's listing of an inherited part is stale,
  and says so: "is `//blocks/sampler`'s, as its own sign-off finds it; remove
  it". A part that is worse than the child's own says by how much: "n-well of
  XDRV/X11:MPO: 2.80 %, where the child's own sign-off finds 2.946 %".
- **The package decks' markers** are inherited by the same rule, each by its
  rule and its shapes in the child's frame against the markers of the child's
  own run; the rest are pinned by output as today. Whether both decks' reports
  hold enough of a marker to match it is step 5's first measurement.

### What the table and the view say

- **A line names what it inherits.** The table writes, after the parent's own
  acceptances, one sentence per child that has any: "Inherits from
  `//blocks/sampler` (XSH), as its own sign-off judges them: 42 findings",
  linking that child's table, in the form of matching's `inner_notes`. A child
  placed many times is one sentence with its count of placements. The table
  reads no child's listing either; the tree test is what says that each child
  accepts them.
- **A line is rated as if the parent had listed what it inherits,** by each
  item's basis in the PDK's list. A guideline's inherited shortfall is Not
  followed in the parent too, and a rule's is Not OK, as the table rates a
  broken rule, so the top's table doesn't read OK over a guideline or a rule
  that its layout breaks. A line with both its own failure and an inherited
  acceptance is rated by the worse. Matching's lines keep their own rating,
  which already rates its inner shortfalls so. The user decided this for
  guidelines; the rules' Not OK follows from it, as the review of this proposal
  pointed out, and awaits the user's agreement.
- **The sign-off view** marks an inherited finding with its child's target, as
  it shows electromigration's `child` today.

## Steps

Each step is a PR that leaves the tree working and records its decisions in
`docs/internal/decisions/` as it lands.

1. **Parts in the reports.** Every report records its findings' parts, their
   holders and atoms, each component that its check holds apart, and the field
   whose target's own test checks each holder's cell; the stated single cuts
   gain their holders and drawings. `children_of` names an instance's own
   field's target. The sign-off checks' action takes `--tested` and the fields.
   Each target's extraction gains its reason-free file of effective inputs: its
   declined estimates, its scalar and named overrides, its transient figures and
   what a variant inherits of its block's. No verdict changes; the reports'
   goldens change.
2. **The verdict, for the counted checks.** The `child_baselines` targets, with
   a variant's merge; the children's reports and effective inputs reach the
   test, the table and the view; the judge's comparison, the table's sentences
   and ratings, the view's marks and the `signoff_tree` tests, and the guide to
   writing a block's words on them. Turned on for `redundant_cuts`, `well_bias`
   and `matched_cuts`. The buffer and the DAC comparator drop their restated
   single cuts. The decisions below are rewritten for these checks. Fixtures:
   - a child placed twice, with a parent's stated single via on one placement's
     port net, listed as that part alone, and a copy with the via unstated,
     which fails listed or not;
   - an item that mixes inherited and own parts, pinned to its own part, and a
     child's single-cut connection that the parent gives a second cut, whose
     other cuts stay the child's;
   - a child in another package, and a child named through a hand-written alias
     in another repository, which forwards the new targets as it forwards a
     block's companion targets, and whose underlying target the tree test judges
     once, also where another field names it directly;
   - a variant in another package that replaces one of its block's two children:
     its baselines and its tree test hold the unchanged child's and the
     replacement's, and neither its block's own verdict nor the replaced
     child's;
   - three levels, a leaf's listed finding worsened by the middle block and
     unchanged by the top: the middle block's test fails, the top's test passes,
     and the top's tree test fails; with the middle block listing it, all pass;
   - a child whose report holds a finding that its listing doesn't accept: the
     parent's test passes and its tree test fails;
   - on gf180mcuD, a child's matched cuts on which the deck and Ledare agree,
     inherited, and a copy where they disagree, which still fails;
   - a layoutless variant that replaces a child with a layoutless target, as
     `depth_parent_spliced` does: it inherits nothing, and its tree test runs
     each target's judge, circuit-only where it has no layout.
3. **The figures of the cell.** `tap_contacts` and `contact_coverage`, and those
   of `guard_rings`, `narrow_poly`, `mos_capacitor_area`,
   `speed_critical_fanout` and `routing_over_resistors` whose findings step 1's
   parts find in children's cells. Fixtures: a parent's n-well joined to one
   placement's well, which makes that region the parent's and leaves the other's
   the child's; a mirrored placement, unchanged in the child's frame; a
   placement whose fill the parent pruned.
4. **The pool's checks and electromigration.** `hot_carriers`, `voltages`,
   `resistor_currents`, `preferred_resistor_currents`, `poly_currents` and
   `high_voltage_wells` compare with the child's own report at its own use,
   under the figures that its check held; electromigration's `inner` becomes the
   verdict. `diode_bias` takes no part: no listing accepts a diode over its
   figure, so every level judges every diode, as today. The buffer's hot carrier
   items go where both PDKs' reports show the inverters' own at least as high.
   Fixtures: a child's wire driven harder than its own spec drives it; an
   overrun moved to another cut of the same net and layer; one geometry placed
   as a block and as its variant of other requirements; a child with its own
   transient figure and a parent without one; a parent whose node stays under
   the child's peak but past the DC figure for longer, under the same figures; a
   child that declines the estimate behind a raw finding that the parent's check
   holds; a child whose named override makes a raw finding pass its own check,
   which gives no baseline, and a parent and child with the same named override
   whose findings both still fail, which match; a child's diode over its figure,
   and a child's forward-biased junction that no statement names, each failing
   the parent's own test too; a child that opts out of the pool.
5. **The package decks' guidelines.** It starts by measuring, on the DAC
   comparator and a fixture with a marker in a child's cell, whether both decks'
   reports hold enough of each marker to match it in the child's frame
   ([Open questions](#open-questions), 1), including a marker that the parent's
   shapes cause in the child's variant and a replaced marker at an equal count.
   It checks G13's and DMF.5's judgments against the rule. This proposal then
   moves to `docs/proposals/done`.

The downstream project then removes its restated entries; that is its change,
not a step of this proposal.

## Acceptance

- The buffer and the DAC comparator pass with no entry of their children's
  findings in their exceptions files, but where step 4's reports show a parent's
  figure above a child's own.
- Each fixture of steps 2 to 4 gives the verdict that its step names, and the
  test, the table and the view count and rate it alike.
- A child's cell placed inside a cell of the parent's own code has its findings
  counted against the parent.
- `<name>_<pdk>_signoff_tree` of the three-level fixture and of the variant
  fixture runs the judge of every level of its effective hierarchy once, and
  fails where any level fails.
- The downstream probe's sign-off test, run against that project, passes with
  only its own entries, its `DMF.1` decline and its electromigration opt-out, or
  lists what its wires on `m3` and `m4` add.

## What it changes of the decisions

| Entry | Change |
| -- | -- |
| [signoff.md, The tap distance](../../internal/decisions/signoff.md#the-tap-distance): "The sign-off checks that read the cell or the circuit are one action a layout, ..." | "A parent lists a shortfall in its children's cells as its own" is replaced by the rule above; the rejection of a child's listing read by its parent stays, as the rule reads the child's measurement |
| [signoff.md, The tap contacts, the contact coverage, the redundant cuts and the matched cuts](../../internal/decisions/signoff.md#the-tap-contacts-the-contact-coverage-the-redundant-cuts-and-the-matched-cuts): "The redundant cuts hold every connection to two cuts: ..." | A parent's item pins its own part; a stated cut is inherited by its holder and drawing; an unstated one fails as today; a stick diagram's reasons in a parent's table are the child's |
| The same section: the matched cuts' entry | A matched device's cuts in a child are the child's by the rule; the deck's and Ledare's judges still agree on shared cuts |
| [signoff.md, The well bias](../../internal/decisions/signoff.md#the-well-bias): "The well bias is held on the circuit, ..." | The bullet "A parent lists its children's devices that break the rule as its own" and its rejected alternative are replaced: a body on the child's own net is the child's; one on a child's port is held by its cause where the parent joins it |
| [signoff.md, The electromigration test](../../internal/decisions/signoff.md#the-electromigration-test): "A block of blocks is measured flat, ..., and every shortfall that it finds is its own, in a child's cell too" | A wire's cross-sections or a cut array wholly in a child's tested cell, carrying no more than the child's own test finds them carrying, are the child's; the rejected "only where the child's own test finds it by as much" becomes the rule; `children_of` names the field's own target |
| [signoff.md, The voltage check](../../internal/decisions/signoff.md#the-voltage-check): "A block's devices are held to the PDK's voltage figures at its use's supplies: ..." | "A parent's devices are measured flat, a child's among them, and the parent lists what falls short of them" holds of what the parent's states add or make worse, under the same figures |
| The same section: "A switching block lists each node that its activities kick past a rail, ..." and "A finding keeps every node that may put it where it is worst, ..." | A node and its cause in a child are matched in the child's frame, and a listing of an inherited one is stale |
| [signoff.md, Reports and their tests](../../internal/decisions/signoff.md#reports-and-their-tests): "A check's action measures, and its test judges by what the block lists" | The children's reports and reason-free effective inputs reach the tests, the table and the view through `child_baselines`; a parent's test reads no child's listing; the tree test judges every level |
| The same section: "A target without a layout has a circuit-only sign-off, ..." | A target without a layout gives its parents no baseline and inherits nothing; its tree test runs its circuit-only judge |
| [blocks.md, All blocks](../../internal/decisions/blocks.md#all-blocks): "Generated checks have a tag per check and aggregate suites over the real blocks and their variants" | Each block and variant also declares `<name>_<pdk>_signoff_tree`, `manual`, outside the aggregate suites, and `<name>_<pdk>_child_baselines` |
| [blocks.md, All blocks](../../internal/decisions/blocks.md#all-blocks): the entries on a variant's children and its block's (`_child_variants`) | A variant's baselines are merged from its block's and its replacements' by field, as its children are |
| [blocks.md, All blocks](../../internal/decisions/blocks.md#all-blocks): "A block declines one of Ledare's estimates in its exceptions file ..." | The extraction also writes a reason-free file of a target's effective inputs, declines, scalar and named overrides, transient figures and what a variant inherits, which its parents' readers read |
| [signoff.md, The sign-off report](../../internal/decisions/signoff.md#the-sign-off-report): "A sign-off report's findings are flat, ..." | Each finding records its parts, their holders and atoms |
| [signoff.md, The sign-off table](../../internal/decisions/signoff.md#the-sign-off-table): "Each process has separate Rules and Guidelines parts; ..." and the DRC entries on hierarchical counts | A deck's marker in a child's cell is the child's by its rule and shapes, and the pins count the rest |
| The same section: "A line of the sign-off table is rated OK, Not OK, Not followed, ..." | A line names what it inherits, and is rated as if the parent had listed it, by each item's basis |
| [signoff.md, The matching test](../../internal/decisions/signoff.md#the-matching-test): "A placed block's groups are measured in the parent, ..." | Unchanged; cited as the rule that the others now share |
| [decisions.md, Sign-off](../../internal/decisions.md#sign-off): "A check's accepted shortfalls and opt-outs live in the target's exceptions file; ...", "A layout's wires and cuts are held to the PDK's electromigration limits" and "Every connection is two cuts at least, ..." | "in a child's cell too" becomes "where the parent adds to it"; a parent's single cuts are its own parts |

## Risks

- **A trade-off recorded only in the child.** The unfinished decision objects to
  that for rules a foundry rejects; for guidelines and the trade-offs that a
  finished block may accept, the parent's table names each child that it
  inherits from and rates the line by it. A reviewer of the parent sees a count
  and a link, not the reasons.
- **A parent's test that passes over a failing child.** The parent's own test is
  provisional by design; only the tree test, or every level's own test, says
  that the whole signs off. A project that runs a parent's sign-off test alone
  and reads it as the whole's misreads it, so the test's summary says which
  children's verdicts it takes as given.
- **The tree test's cost.** It judges every level again, reading each level's
  reports, so a chip's tree test reads every block's reports. It is `manual`, so
  a project's `bazel test //...` judges each of its own levels once, in its own
  test.
- **A wrong match.** A part that the action can't match is the parent's, so a
  gap there is strict, never lax. A wrong match could be lax; the fixtures of
  steps 2 to 4 cover parts across a port, a joined well, a moved overrun, a
  mirrored placement and a variant of other requirements.
- **Values that move without a cause.** With no tolerance, a figure that a
  parent's solve gives a hair above the child's own makes the part the parent's.
  Geometry's figures are exact; the pool's are simulated in another circuit and
  will differ anyway. Step 4 counts how often this happens on the buffer and the
  DAC comparator.
- **The packages' decks.** Whether a marker can be matched in both decks'
  hierarchical output isn't known (step 5).
- **The reports' size.** Parts add a holder, atoms and a value to every finding,
  and the parent's readers read every direct child's reports. At a converter's
  size, with thousands of library cells' findings, neither is measured.

## Open questions

1. **The package decks' markers.** Whether both decks' reports hold a marker's
   shapes in enough detail to match it in the child's frame, and to tell a
   marker that the parent's context caused in the child's variant from the
   child's own. Step 5 measures before it changes anything; where they can't,
   every marker stays the parent's.

   *Settled empirically in Step 5:*

   - Both PDKs' package guideline decks run completely flat
     (`place.cell == report.cell`, `variant == ""`, `first_placement == None`)
     and preserve exact unrounded KLayout primitives in `Place.value` (`box`,
     `polygon`, `edge`, and `edge-pair` with `|` for symmetric width/space pairs
     and `/` for asymmetric pairs) at 1 nm DBU.
   - On `//blocks/dac_comparator` (`gf180mcuD`, `dac_comparator_ffcbd9f75c6f`
     placing `XC` = `strongarm_61abf781cf2f`, `XN` = `cdac_3df8c4808b9a`, and
     mirrored/180° `XP` = `cdac_3df8c4808b9a`; `removed_fill` empty): 2,378 /
     2,378 guideline markers run flat; exact integer femtometre `T⁻¹`
     canonicalization matches 2,366 / 2,366 child markers (`196` on `XC`,
     `1,085` on `XN`, `1,085` on mirrored `XP`) with 0 ambiguous and 0 missed,
     leaving exactly the 12 parent-drawn markers (`4 DMF.5`, `4 V1.3iii`,
     `4 V1.4iii`). On `sky130A`, `dac_comparator`, `cdac`, and `strongarm` all
     have 0 guideline findings.
   - On synthetic hierarchical child-marker fixtures placed across all 8 D4
     orientations: `gf180mcuD` (`DF.1b` `edge-pair:` with `|`, `DFM.2_Metal1`
     `polygon:`, `PL.3b_LV` `polygon:`, `SH.4` `edge:`) ran 64 / 64 markers flat
     and matched 64 / 64 under exact `T⁻¹`, while parent-caused `DFM.2_Metal1`
     interaction markers (2 flat, 0 in child) and replaced `DF.1b` markers at
     equal count (1 in parent, 1 in child) matched 0; `sky130A`
     (`PRECISION_ROUTING_m2`, `x.23f`, `x.18_via`, and `floating_m2.drc`'s
     `m2.3c` using `connect` + `evaluate_nets`) ran 40 / 40 markers flat
     (including `m2.3c`) and matched 40 / 40 under exact `T⁻¹`, while
     parent-caused `PRECISION_ROUTING_m2` matched 0. Any future deep-mode
     `variant != ""` marker fails closed, and deep non-variant markers require
     the marker's cell to appear in `DirectPlacement.subtree_cells` of a single
     direct placement across the entire layout.
   - *Conservative exclusion for `DFM.2` (`package.relaxed_widths`) and
     unexplained `BLOCK` `DMF.5` (`package.end_pads`):* per the rule above
     ("where they can't, every marker stays the parent's"), `metal_margin.drc`
     emits single wires without naming their qualifying neighbor pair (so a
     parent can replace a wire's partner and re-trigger the exact same child
     wire polygon via a new parent-involving pair), and `dmf5.drc` emits only
     the cut polygon while measuring the attached wire 500 nm away (while
     `records.rs` does not emit `end_pad_landings` on unexplained `BLOCK` cuts,
     so parent metal can widen the attached wire without changing the cut
     polygon or its `BLOCK` source). Unexplained `DFM.2` and unexplained `BLOCK`
     `DMF.5` markers therefore stay parent-owned, while stated `least_widths`,
     `no_end_pads`, `no_notch_fill`, `GENERATED` `pad_blocker` (all via
     `SignoffReport`), unexplained `G13` findings (across all
     `DirectPlacement.subtree_cells` occurrences), and all other package-deck
     guidelines (`DMF.1`, `DF.1b`, `PL.3b`, `SH.4`, `sky130A`'s guidelines,
     etc.) follow the inheritance rules.

## Not chosen

- **An entry that adopts a child's exceptions,** one per child in the parent's
  file. It keeps the parent's acceptance an act, but each level still names each
  child, and the user preferred the default.
- **A child's listing read by its parent** (`--listed-child`), accepting a
  finding within the child's `at_most`. A parent could push the finding up to
  the child's bound unseen, as the electromigration decision rejects.
- **Matching by item.** An item groups many cuts or wires; a different one of
  them can take the place of the one that the child accepted.
- **A tolerance at each level.** Small worsenings would add up through the
  levels past what the lowest level accepted.
- **A parent's test holding a child's own findings to the child's listing.** It
  is incomplete, as a finding's holder can be below the block that must accept
  it, and it fails falsely against a child's exact pins, which hold the child's
  owned residual after its own inheritance, which the parent can't compute
  without the child's children's reports; and it would rerun the parent's test
  on every edit of a child's reason.
- **A parent's test judging every level below,** reading every descendant's
  report and listing. It would make the parent's own test self-contained, but
  every level's own test would then judge every level below it again; the tree
  test does it once, on request.
- **A `test_suite` of each level's own sign-off test** as the hierarchy's gate.
  A variant's macro doesn't know its block's unchanged fields, which only
  analysis resolves, and a suite's tests are named when BUILD files load; its
  block's suite would add its block's own verdict and the replaced child's.
- **The reports in LedareBlockInfo.** A block's reports depend on its provider.
- **Measuring each child's cell again in the parent's action,** as matching
  does. The pool's checks would need the child's simulations at the child's use,
  which its report already holds; and every ancestor would measure every
  descendant again.
- **Comparing with the cell of the item's own block, or the nearest tested cell
  at any depth.** What a block between adds would be reported again by every
  block above it, as matching's decision rejects.
- **Tooling that writes the parent's entries.** The cascade and the stale
  reasons stay; only the typing goes.
- **Relaxing a parent's exact counts to bounds.** It hides what a parent adds,
  and leaves the cascade.

## Left for later

- **Inheriting from a circuit-only sign-off,** a child or parent without a
  layout on the PDK, by its circuit and its simulation forms rather than a
  tested cell.
- **The sweeps' columns.** `signoff`, `volts`, `em` and `match` count findings
  with those that the block lists; whether they leave out inherited ones is the
  sweeps' question once the reports carry parts.
- **A hierarchical sign-off,** measuring a child's cell once rather than flat in
  every ancestor, for speed at a chip's size.
- **The children's reasons in full in the parent's table,** expanded on request,
  beyond the sentence and link per child.

## The user's decisions

The downstream project's agent filed the report: "A parent's sign-off fails on
every guideline that its children already declined: 103 items for a parent of
three blocks, each to be written again". The user (2026-12-08): "When I made
these decisions I had not really seen large hierarchical designs. It seems like
having to copy over declines across the hierarchy can become a bit extreme as
hierarchy is used more. In the extreme case, the top level of a chip probably
doesn't want to be concerned about a gate in the digital logic of an analog
block that is used in a specific feature of one analog interface."

1. **By default:** a parent takes its children's accepted findings without an
   entry of its own ("I think by default is good").
2. **A proposal** rather than a decision changed in a PR, for the change's size.
3. **A line that only children's acceptances make Not followed is Not
   followed:** "Even though the parent doesn't state it, it's still a guideline
   not followed". OK with a note, which would keep the top's table about the
   top, was the alternative.
