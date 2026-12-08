<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a parent answers for what it adds to its children's shortfalls

Status: proposed on 2026-12-08, from a bug report of the downstream SAR ADC
project and a discussion with the user, whose decisions are recorded in
[The user's decisions](#the-users-decisions). Nothing is built.
[What the files show](#what-the-files-show) counts entries in that project's
exceptions files and in Ledare's own; nothing was run for it.

## What

A finding of a sign-off check that lies in a placed child's cell is the child's,
and the parent neither counts nor lists it, where the child's own sign-off
checks that cell and finds it there by itself, by as much. A parent lists only
what its own shapes, nets and use add or make worse, and what lies in no cell
that a child's own test checks.

- **It is the matching test's rule, for every check.** The matching test already
  decides so for a placed block's groups (signoff.md, "A placed block's groups
  are measured in the parent, and a shortfall is the block's only where the
  block's own test checks the cell placed"). This proposal gives the same rule
  to the sign-off checks of the cell and the circuit, to the checks that read
  the electromigration check's pool, to electromigration itself and to the
  package decks' guidelines.
- **It is by default.** A parent states nothing to take its children's
  trade-offs. A parent that won't ship one places another child.
- **It compares figures, not listings.** The parent's figure is held to the
  child's own measured figure, never to the child's `at_most`, so a parent can't
  push a child's accepted shortfall further unseen.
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
  children's files restate of the logic library's cells in turn (the control
  holds 591 items, the bit slice 138). A child's edit that moves one count fails
  every ancestor's sign-off until each is edited.
- **It scales with placements, not with design choices.** An item names a flat
  path, so a cell placed sixty times is sixty items, for one decision made once
  in the cell.
- **The reasons go stale.** A parent can give one `why` over many items, and the
  SAR logic's does, pointing at its children's files. The reason is still a
  copy, written at one time about another block.
- **It hides what the parent adds.** The parent's own findings are a handful
  among hundreds of its children's. The layout probe of the converter's top
  level has 103 failing items, all inside its three children, though its own
  layout adds only wires on `m3` and `m4`.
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
- **The matching test.** It keeps its own rule and its own measurement in its
  action, which this proposal generalises.
- **The symmetry, drops and post-layout checks.** They read the parent's own
  pairs, nodes and spec, and nothing of a child's listing.
- **Variants.** A variant takes no entry of its block's (blocks.md, "No entry is
  inherited from the block, ..."). A child and its parent are other blocks, and
  a variant is the same block at other sizes; that stays.
- **How fast a flat check of a large parent runs.** The checks stay flat. A
  chip's top still measures every shape; only the verdict changes.

## Where the code stands

- **The judge** (`typed_signoff_problems`, ledare/signoff/answers_reading.rs)
  keys findings by hazard and item. It fails a finding that the block doesn't
  list (`Unlisted`), a listing that falls short of nothing (`StaleListing`), a
  figure past its `at_most` (`Beyond`), a count unlike its pin (`CountPin` of
  `u_shaped_diffusion`, `StatedPin` of `redundant_cuts`), and an unstated single
  cut, listed or not.
- **Items name flat paths.** A device is "X1/X3:M3" (`signoff_items::device`), a
  net inside a child "XSH/bot" (`At::net`), so "XSH/bot: contact". A child's net
  tied to one of its ports takes the parent's net's name, without a prefix: the
  buffer's `vdd: via1` sums one single cut of each of its two inverters.
- **A finding doesn't say which child holds it.** `SignoffFinding`
  (ledare/signoff/report.proto) has no instance; the child is implicit in an
  item's prefix, but for nets on ports. Only the redundant cuts' findings record
  each via's and each unnamed cut's instance path (`vias[].block`,
  `unnamed[].block`).
- **Three checks hold the block's own shapes alone.** `butted_taps`,
  `source_tap_distance` and `u_shaped_diffusion` read the block's own fingers
  and diffusion, its flattened subcells' included, and no placed block's. A
  parent already answers for its own alone there, and none of them changes.
- **The sign-off checks' action takes nothing of the children** (`_signoff_run`,
  ledare/signoff_reports.bzl). Nor do its tests' arguments
  (`_signoff_arguments_impl`, ledare/signoff_test.bzl), but for the pool checks
  that declare `reads_children`, of which electromigration is the only one: it
  gets `--listed-child`.
- **LedareBlockInfo carries a child's exceptions extraction, not its reports.**
  `children` holds each child's whole LedareBlockInfo, whose `exceptions` and
  `guideline_files` are there; no field holds the child's
  `name_<pdk>_signoff_reports` (`LedareSignoffReportsInfo`).
- **Electromigration knows its children and changes no verdict by them.** Its
  readings action maps each instance to the child of its field by generator and
  parameters (`--child`, `children_of` in pool_readings.rs), `mark_children`
  sets `WireCurrent.child`, and the test marks `inner` where that child lists
  the net and layer. The decision says why it stops there: the test has "no
  figure of the child's own to compare with".
- **Matching knows the tested cells and measures a child alone.** Its action
  gets `--tested`, the cells that the children's own layout actions drew at
  their targets' parameters at any depth (`_tested_cells`, ledare.bzl), compares
  cells by fingerprint, measures a failing group again in the child's cell alone
  and marks it `inner` where the parent adds nothing
  (ledare/signoff/matching/report.rs, `adds`). Its table gives one note per
  inner group (`inner_notes`, ledare/signoff/table/matching.rs).
- **The package decks' guidelines are pinned over the whole report.**
  `guidelines::problems` (ledare/signoff/guidelines/guidelines.rs) groups every
  guideline finding of the DRC report by ID, children's cells included, and
  holds the counts exactly. The run is hierarchical: a violation in a child's
  cell counts once for each variant of the cell that the deck reports it in.
- **The table's `--diagram` reasons are the table's own target's.** A parent's
  table gives a stick diagram's single cuts the reason of the parent's own
  entry, which the parent therefore has to write.

## What the files show

Counted from the exceptions files, not from runs.

| Block | Children | Entries restating children's findings |
| -- | -- | -- |
| Downstream `sar_logic` | bit slices, control | `redundant_cuts`: 804 items of children's single cuts, beside 65 of its own |
| Downstream `control` | logic library cells | `redundant_cuts` 251, `hot_carriers` 309, `voltages` 31 items, mostly its cells' |
| Downstream `bit` | logic library cells | `redundant_cuts` 55, `hot_carriers` 74, `voltages` 9 items, mostly its cells' |
| Downstream `sar_adc/probe` | CDAC, DAC driver, sampler | none written: 103 failing items, 93 `redundant_cuts`, 5 `well_bias`, 5 `tap_contacts`, all inside its children |
| `blocks/buffer` | two inverters | `redundant_cuts` (`vdd: via1` and `via2` sum one of each inverter; sky130A's `mid` is `inverter_x3`'s `a`, renamed), `hot_carriers` of `X1` and `X2` at figures at or below the inverters' own |
| `blocks/dac_comparator` | StrongARM, two CDACs | every `guideline_decline`: the StrongARM's and the CDACs' single cuts (`vss` 22 being twice the CDAC's 11) |

- **The pool checks are restated too.** The downstream control lists 309 hot
  carrier items, its cells' transistors at their least length. The SAR logic
  escapes them only because it simulates nothing flat (`unchecked` for
  `electromigration`, which the pool checks follow).
- **A parent's figure is mostly at or below its child's.** The buffer's hot
  carrier figures are a hundredth below its inverters' own (`X2:MN` 2.03 against
  2.04 on gf180mcuD, `X1:MP` 2.07 against 2.08 on sky130A): a child's own test
  drives it harder than its parent does.
- **No parent restates a deck's guideline.** The only `guideline:` entry in
  Ledare's blocks is the folded cascode's, which places no block.

## The design

### The rule

**A finding is the child's where it lies wholly in the cell of a placed child,
one level down, that the child's own sign-off checks, and that sign-off finds it
there by itself, at a figure no better than the parent's beyond rounding. The
parent doesn't count it, and its exceptions file can't list it. Every other
finding, or the part of one that remains, is the parent's, as today.**

- **The holder.** A finding's holder is the instance one level down whose cell
  holds everything that the check measured of it: the cuts of a connection, a
  device, the diffusion and taps of a region, a wire's cross-sections. Where no
  one instance holds it all, the parent does. A region whose n-well the parent's
  well joins, or a run of contact coverage across a child's edge, is the
  parent's.
- **Parts of a finding.** Where a check counts things that each lie in one cell,
  a finding splits by holder. The redundant cuts of a net on a port,
  `vdd: via1`, are a part for each child that holds some and one for the
  parent's own; the parent's item then counts its own part alone. A figure that
  a whole finding gives, as a region's coverage, doesn't split.
- **The child's item.** A part is named as the holder's cell names it: "XSH/bot:
  contact" is the sampler's "bot: contact", and the buffer's `vdd: via1` part in
  `X2` is `inverter_x3`'s own `vdd: via1`. Electromigration already names a wire
  so (`instance_net`).
- **Whose test checks the cell.** The holder must be a child placed at its
  target's parameters whose own sign-off checks that cell. For the checks of the
  cell this is the matching test's question, by the tested cells' fingerprints
  (`--tested`). For the checks of the circuit and the pool it is
  electromigration's, by the instance's generator and parameters (`--child`). A
  child's cell placed inside a cell of the parent's own code, as in an array's
  unit cell, is one level further down and is the parent's, as matching has it.
- **No better.** The child's own report must find the same item with a figure
  that the check rates no better than the parent's: a count at least the part's,
  a ratio at least the part's for a figure held below a limit, a coverage at
  most the part's for one held above. Rounding is the reports'.
- **The child's own test does the rest.** The parent reads the child's report,
  not its listing: the child's own sign-off test, which every use of a block
  runs (decisions.md, "Every use of a block depends on a declared target, whose
  whole suite runs at that use's parameters and requirements"), judges the
  finding against the child's own listing and its own children. That is what
  makes the rule transitive without reading further down.

So a parent that adds no device, cut or well over its children, as the
downstream probe adds wires alone, has none of their findings to list. A parent
that drives a child's wire harder, feeds a child's supply from a signal, joins
its well to a child's, or draws a single via of its own on a child's net lists
exactly that.

### What reads what

- **Each report records its findings' holders.** The actions record, per finding
  or part, the holder's path, the item as the holder names it, the part's
  figure, and the child target whose own test checks the holder's cell, or none.
  The sign-off checks' action gets `--tested` and `--child` as the matching and
  readings actions do. The pool checks take the readings' `children` map, as
  electromigration does. The verdict stays the test's (signoff.md, "A check's
  action measures, and its test judges by what the block lists").
- **The children's reports reach the parent's tests.** LedareBlockInfo carries,
  per PDK, the target's sign-off reports, and the tests' arguments give each
  child's report of the check (`--child-report=<target>|<check>|<rlocation>`),
  as `--listed-child` is given today. An edit of a child's reason reruns no
  parent's test; a change of a child's layout or spec does, as it does today
  through the parent's own report.
- **The judge compares.** A part that the rule gives the child is `inherited`,
  carrying the child's target and the child's figure. It is not short in the
  parent's count, so a listing of it is stale, and its failure says so: "is
  `//blocks/sampler`'s, as its own sign-off finds it; remove it". A parent's
  part that is worse than the child's own says by how much: "n-well of
  XDRV/X11:MPO: 2.80 %, where the child's own sign-off finds 2.946 %".
- **The package decks' guidelines** compare counts by output in each child's
  cell variant that the deck reports, against the child's own run, and pin the
  rest: the top's markers and those of a variant that the parent's shapes made.

### What the table and the view say

- **A line names what its children accept.** The table writes, after the
  parent's own acceptances, one sentence per child that has any: "Accepts as
  `//blocks/sampler` (XSH) does: 42 findings", linking that child's table, in
  the form of matching's `inner_notes`, gathered per child. A child placed many
  times is one sentence with its count of placements.
- **The rating says what ships.** A line whose children accept a shortfall is
  Not followed, as the parent's own acceptance would make it, so the top's table
  doesn't read OK over a guideline that its layout breaks.
- **The sign-off view** marks an inherited finding with its child's target, as
  it shows electromigration's `child` today.

## Steps

Each step is a PR that leaves the tree working and records its decisions in
`docs/internal/decisions/` as it lands.

1. **Holders in the reports.** Every report records its findings' holders and
   parts, and the child whose own test checks each holder's cell. The sign-off
   checks' action takes `--tested` and `--child`. No verdict changes; the
   reports' goldens change.
2. **The verdict, for the counted checks.** The children's reports reach the
   tests, the judge marks inherited parts, the table and the view say so. Turned
   on for `redundant_cuts`, `well_bias` and `matched_cuts`, whose items hold a
   count or no figure. The buffer and the DAC comparator drop their restated
   single cuts. The decisions below are rewritten for these checks. A fixture
   places a child twice, with a parent's single via on one placement's port net,
   and lists that via's part alone.
3. **The figures of the cell.** `tap_contacts` and `contact_coverage`, and those
   of `guard_rings`, `narrow_poly`, `mos_capacitor_area`,
   `speed_critical_fanout` and `routing_over_resistors` whose findings step 1's
   holders find in children's cells. A fixture joins a parent's n-well to one
   placement's well, which makes that region the parent's, and leaves the other
   placement's the child's.
4. **The pool's checks and electromigration.** `hot_carriers`, `voltages`,
   `resistor_currents`, `preferred_resistor_currents`, `poly_currents`,
   `diode_bias` and `high_voltage_wells` compare with the child's own report at
   its own use; electromigration's `inner` becomes the verdict. The buffer drops
   its restated hot carrier items. A fixture drives a child's wire harder than
   the child's own spec does.
5. **The package decks' guidelines.** It starts by measuring, on the DAC
   comparator and a fixture with a marker in a child's cell, whether a marker's
   variant can be told apart in both decks' reports
   ([Open questions](#open-questions), 3). This proposal then moves to
   `docs/proposals/done`.

The downstream project then removes its restated entries; that is its change,
not a step of this proposal.

## Acceptance

- The buffer and the DAC comparator pass with no entry of their children's
  findings in their exceptions files.
- In step 2's fixture, the placement under the parent's via counts that via
  alone, and the other placement nothing; a copy whose exceptions file also
  lists a child's own single cut fails as stale.
- In step 3's fixture, the joined region is the parent's and the other is the
  child's.
- In step 4's fixture, the driven wire is the parent's, with the child's figure
  in the failure.
- A child's cell placed inside a cell of the parent's own code has its findings
  counted against the parent.
- The downstream probe's sign-off passes with only its own entries (its `DMF.1`
  decline and its electromigration opt-out), checked by hand against that
  project.

## What it changes of the decisions

| Entry | Change |
| -- | -- |
| [signoff.md](../internal/decisions/signoff.md), "The sign-off checks that read the cell or the circuit are one action a layout, ..." | "A parent lists a shortfall in its children's cells as its own" is replaced by the rule above; the rejection of a child's listing read by its parent stays, as the rule reads the child's figure, not its listing |
| [signoff.md](../internal/decisions/signoff.md), "The well bias is held on the circuit, ..." | The bullet "A parent lists its children's devices that break the rule as its own" and its rejected alternative are replaced: a body on a net of the child's own is the child's; one on a child's port that the parent joins is held where the parent joins it, as today |
| [signoff.md](../internal/decisions/signoff.md), "A block of blocks is measured flat, ..., and every shortfall that it finds is its own, in a child's cell too" | A wire wholly in a child's tested cell, at most as loaded as the child's own test finds it, is the child's; the rejected "only where the child's own test finds it by as much" becomes the rule |
| [signoff.md](../internal/decisions/signoff.md), "A check's action measures, and its test judges by what the block lists" | The children's reports reach the tests beside their listings |
| [signoff.md](../internal/decisions/signoff.md), "The redundant cuts hold every connection to two cuts: ..." | A parent's item counts its own part; a stick diagram's reasons in a parent's table are the child's |
| [signoff.md](../internal/decisions/signoff.md), "A line of the sign-off table is rated OK, Not OK, Not followed, ..." | A line names what its children accept, and is Not followed for it |
| [signoff.md](../internal/decisions/signoff.md), the DRC entries on hierarchical counts | A guideline's markers in a child's variant are the child's by the same rule |
| [signoff.md](../internal/decisions/signoff.md), "A placed block's groups are measured in the parent, ..." | Unchanged; cited as the rule that the others now share |
| [decisions.md](../internal/decisions.md), "A check's accepted shortfalls and opt-outs live in the target's exceptions file; ..." and "A layout's wires and cuts are held to the PDK's electromigration limits" | "in a child's cell too" becomes "where the parent adds to it" |

## Risks

- **A child's sign-off that isn't run.** The parent trusts the child's own test
  to judge what it inherits, as matching does. Someone who runs only the
  parent's tests doesn't see a child's failing sign-off. The children's suites
  run in `bazel test //...`, and a use declares the child's target, but the
  parent's test doesn't depend on the child's test passing.
- **A trade-off recorded only in the child.** The unfinished decision objects to
  that for rules a foundry rejects; for guidelines and the trade-offs that a
  finished block may accept, the parent's table names each child that accepts
  one. A reviewer of the parent sees a count and a link, not the reasons.
- **A holder that isn't found.** A finding that the action can't give a holder
  is the parent's, so a mistake there is strict, never lax. A wrong holder could
  be lax; the fixtures of steps 2 to 4 cover parts across a port, a joined well
  and a driven wire.
- **The packages' decks.** Whether a marker's variant can be attributed in both
  decks' hierarchical output isn't known (step 5).
- **The reports' size.** Holders and parts add a path, an item and a figure to
  every finding, and the parent's tests read every direct child's reports. At a
  converter's size, with thousands of library cells' findings, neither is
  measured.

## Open questions

1. **The rating of a line that only children's acceptances make Not followed.**
   Settled by the user: Not followed, as the shipped layout breaks the guideline
   whether or not the parent states it
   ([The user's decisions](#the-users-decisions), 3).
2. **A finding whose part in a child is worse than the child's own.** The whole
   part is the parent's, as matching has it. Listing only the difference would
   be smaller but would name a figure that no check measured.
3. **The package decks' variants.** Whether both decks' reports say which
   variant of a cell a marker is in, and whether a variant made by the parent's
   context is told from the child's own. Step 5 measures before it changes
   anything.

## Not chosen

- **An entry that adopts a child's exceptions,** one per child in the parent's
  file. It keeps the parent's acceptance an act, but each level still names each
  child, and the user preferred the default.
- **A child's listing read by its parent** (`--listed-child`), accepting a
  finding within the child's `at_most`. A parent could push the finding up to
  the child's bound unseen, as the electromigration decision rejects.
- **A child's listing accepted without comparing figures.** A parent's well or
  wire can make a child's finding worse, which no test would then see.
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

- **The sweeps' columns.** `signoff`, `volts`, `em` and `match` count findings
  with those that the block lists; whether they leave out inherited ones is the
  sweeps' question once the reports carry holders.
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
