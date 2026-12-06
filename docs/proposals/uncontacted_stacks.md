<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a series node drawn without a contact

Status: proposed on 2026-12-06, and to be built, as the user decided
([The user's decisions](#the-users-decisions)). Nothing of it is built yet. Its
figures are of main `3b05805b4`, the commit that merged #228, from a downstream
project's blocks drawn against it ([What was measured](#what-was-measured));
what an uncontacted node would save is arithmetic from the descriptors and the
rows' code, not a drawing, until step 1's experiments draw it.

Two transistors in series share the region of diffusion between their gates.
Where nothing else is on that node, a NAND's inner node or the node between a
current source and its switch, the current runs from one channel to the next
through the diffusion, and the node needs no metal. The rows draw a contact
there all the same, with its metal 1 pad, and keep the gates as far apart as a
contact asks. This proposal draws such a node without a contact, by default,
where the schematic says that nothing else is on it, with a mark in the row's
string that keeps the contact.

## Why

A downstream 12-bit SAR ADC met the contact's pad three times: in a NAND, in a
comparator's tail banks, and in a slow PMOS split in two. A pad of one contact
is under metal 1's least area (0.1444 um^2 on gf180mcuD, 0.083 um^2 on sky130A)
at the rows' usual enclosure on narrow fingers, which only sign-off DRC found,
and each block gave the node a stub wire on a track of its own. #228 answered
that: `finish` now refuses the small piece, and the rows grow the pad of a
contact that nothing takes (rows.md, "A row draws the pad of a source's or
drain's contact that nothing takes ..."). That removed the stub from the
diagram. It did not remove the contact, which still costs three things:

- **Length of the row.** A shared region between two gates is the longer of
  `source_drain.shared_nm`, 520 nm on gf180mcuD and 280 nm on sky130A, and what
  the two gates' heads need to stand apart where their gate nets differ
  (`mos.rs`'s `head_spacing`: poly's space and each head's overhang past its
  gate). Without the contact it would be the longer of the new figure
  ([How it is drawn](#how-it-is-drawn)) and the same heads' need. For groups
  that aren't matched, by the code's arithmetic, not yet drawn:

  | PDK | Gates | Contacted | Without a contact | Saved |
  | -- | -- | -- | -- | -- |
  | gf180mcuD | two gate nets, 280 nm long | 520 nm | 320 nm, the heads' | 200 nm |
  | gf180mcuD | one gate net, or 360 nm long or more | 520 nm | 260 nm | 260 nm |
  | sky130A | two gate nets, 150 nm long | 390 nm, the heads' | 390 nm | none |
  | sky130A | one gate net, or 330 nm long or more | 280 nm | 210 nm | 70 nm |

  A gf180mcuD head is a contact and 70 nm of poly each side, 360 nm; a sky130A
  head 170 nm and 80 nm each end, 330 nm. A matched group's region can be
  longer, both ways: its contacted length is a matched device's
  (`matched_dimensions`), and its heads' metal straps keep their drawn space too
  (`head_spacing`), so two matched gf180mcuD groups on different gate nets at
  360 nm still stand 370 nm apart without the contact.

- **Room in metal 1.** The pad, grown or not, stands between its neighbours'
  pads, and a grown one can take the lane where a neighbour's via would stand.
  The downstream NAND is 0.395 um taller with the grown pad than with the bare
  one that failed DRC, as the lowering moved a via and spread the rows.

- **Junction.** The node carries the junction of a contacted region's length
  where the shorter one would do, and a contact's and a pad's capacitance.

What it buys in area is modest on the two blocks measured, and most of what
those blocks had to gain they gain from #228 and from #146's fix of Ledare's
reading of Magic's areas, with nothing of this proposal
([below](#what-was-measured)):

- On the NAND the stub track cost 1.135 um of height over the bare pad and the
  grown pad costs 0.395 um, of 6.465 um. No contact should cost none. The cell
  gets no narrower: its PMOS row has no series node and sets the width.
- On the comparator's gain control, two rows of series branches, the block as
  written is 988.6 um^2. Redrawn on main as it is, each branch's transistors
  side by side and no wire on any inner node, it is 879.6 um^2, 11 % less. No
  contact on the longer row's eight inner nodes, its gates 0.74 um long or more,
  would shorten that row by 2.08 um more, 5 % of the cell's width, if that row
  still sets it.

So the case in figures is the junction and the room in metal 1 on every series
node, and, under the assumptions of [What was measured](#what-was-measured),
about 5 % of the gain control's area and 6 % of the NAND's height, against four
steps through the rows, the names check and the subcells' diagnostics. Neither
figure bounds what another block gains, nor says what a sky130A block would.

The case that the user makes is another: a framework that draws a contact and a
pad where a layout needs none draws what an analog designer would not, and the
designers who review its GDS will read that before they read its area. On that
ground the user decided to build it (2026-12-06).

## What

**A region of diffusion that two transistors of the schematic share, whose net
is no port and has exactly those two terminals, a source or drain each, is drawn
as the diffusion between their gates alone: no contact, no strap, no metal.**
The gates stand apart by the PDK's figure for gates on one diffusion without a
contact, or by what their heads need where that is more. Every other region is
drawn as today.

```python
nmos := row("MNA MNB", sd = "down"),      # x between them: no contact
nmos := row("MNA . MNB", sd = "down"),    # the mark keeps x's contact
```

The mark `.` between two neighbours states that the region they share has a
contact, as `~` states that they share and `/` that they don't (rows.md, "A mark
between two neighbours in a row's string states their diffusion ..."). It is
needed only where a region that qualifies is to keep its contact: to route the
node after all, or to hold a layout to what it was.

The rows decide, once, when they place a row, from the schematic, the row's
string and the regions as planned. They don't read the routing, so the decision
is the same in a diagram and in a script, and a wire added elsewhere moves no
gate.

## Where the code stands

- **Sharing is already the default.** Two neighbours share diffusion where their
  facing ends meet on one net at one width, without a mark (`mos::shares`); `~`
  shares at two widths with a step, and `/` never.
- **A shared region's length is set twice.** `pitches` gives `shared_nm` or what
  the straps need, whichever is longer; `head_spacing` lengthens a region whose
  two gates are on different nets until their heads keep poly's space. Neither
  changes when the contact goes, but the first.
- **The rows have the schematic.** The placement's request carries the layout's
  module (`PlaceRequest.circuit`), so the rows can count a net's terminals and
  see its ports.
- **Every shared region is contacted, and its net is its contacts'.** `mos_row`
  draws a column of contacts in each region and the straps over it up to metal 1
  (`strap_stack`), each a terminal of the row, which the routing's joins name
  (`contacts(row, net)`). `regions_diff` gives each region of diffusion the net
  of the contacts in it, and refuses one with none.
- **The routing's joins read the placed rows.** A diagram's expansion and a
  script's `contacts()` find a row's contacts among the rows as placed
  (`ledare/layout/stick/expansion/expand.rs`,
  `ledare/layout/procedural/routing.rs`).
- **Every internal net is labelled on metal.** The GDS writer labels each
  internal net once, on one of its shapes on the lowest metal that it is on; a
  port's net has its pins' labels (signoff.md, "Layouts label every net with its
  schematic name"). The extraction renames the nets of a pins-only extraction by
  location from a copy with every net labelled
  (`ledare/toolbox/extraction/named.rs`), and the names check fails a net that
  it can't name (signoff.md, "Extraction checks the labels against the
  schematic"). A node without metal has no shape to label.
- **The extraction's squares know an uncontacted region.** A terminal's squares
  of diffusion are, for a region with no cut between it and the next gate, half
  that distance over the width; for a region with cuts, a reading of the cuts'
  distance and the current's spreading (signoff.md, the entry on a terminal's
  squares; `ledare/toolbox/extraction/diffusions.rs`).
- **The estimate before layout doesn't share between devices.** The junction
  estimator gives a MOSFET's own fingers `shared_nm` between them and its ends
  `end_nm`; two single-finger MOSFETs in series get `end_nm` at both inner
  terminals (`ledare/toolbox/ngspice/compile/spice_writer.rs`, `source_drain`).
  The schematic's cards carry no `sa` or `sb`
  (proposals/done/diffusion_stress.md).
- **PL.3b is already checked.** gf180mcuD's rules index answers PL.3b with the
  package's guideline deck, which checks the space between gates on straight and
  compound diffusion (step G1 of proposals/done/pdk_rules.md, built; its
  fixtures fail at 255 nm and pass at 260 nm), and Ledare's sign-off fails on a
  guideline finding that a block doesn't decline.
- **netgen compares MOSFETs as drawn.** Its reference describes merging MOSFETs
  in parallel; it has no series reduction of MOSFETs and none of parallel stacks
  whose inner nodes are apart.

## The design

### Which regions

The rows decide when they place a row, after its groups are planned: their
fingers, their turnings, a mirrored row's images and the dummies. A region of
diffusion between two gates is drawn without a contact where all of these hold:

1. Its net is not a port of the block's module.
2. The module has exactly two terminals on the net, and each is the source or
   the drain of a MOSFET. A gate, a bulk, a passive's end, a diode or an
   instance's pin on the net is a third thing to join, and needs metal.
3. The two MOSFETs are of one gate each in the whole layout, their fingers times
   their multiplier 1, so the net stands in one region: planning deals a
   device's fingers and multipliers among its places, and a device of more gates
   has its net in more regions, however its groups face
   ([Folded devices](#folded-devices)). Those two terminals are the facing ends
   of the two groups that share this region.
4. The two groups share the region at one width, with no mark, as the rows share
   where facing ends meet at one width, or with `~`. A `/` shares nothing; a `~`
   step between two widths keeps its contact, a geometry of its own
   ([Left for later](#left-for-later)); a `.` keeps the contact (below).
5. No dummy shares the region, and it doesn't stand at a mirrored row's axis.
   Both keep their contacts; the axis is [left for later](#left-for-later).
6. In a mirrored row, the region's image qualifies too. Where only one of a
   region and its image qualifies, both keep their contacts, so the halves stay
   alike, and nothing is refused.
7. Where the PDK publishes a widest source or drain without a contact, the
   region is no wider than that along its gate: sky130A's licon.12, 5.7 um
   ([Sign-off](#sign-off)). gf180mcuD publishes none. The rows read the figure
   from the descriptor ([How it is drawn](#how-it-is-drawn)).

Three or more transistors in series are a chain of such regions, and each is
judged on its own.

The module whose terminals and ports the rule counts is the block's, which the
placement's request carries, for every row the block draws, a subcell's rows
too. A part's ports that a stick diagram's cut derives from the drawing
(`ledare/layout/stick/frontend/parts.rs`) don't count: a parent's wire on a
subcell's inner node changes nothing that the rows decide, and is refused as any
wire on such a node ([A wire that names the node](#a-wire-that-names-the-node)).

`.` is `~` with its contact kept. It states that the two neighbours share
diffusion, at any widths, which fixes the net between them and so their turnings
as `~` does, and that the shared region keeps its contact. It is refused where
`~` would be, as the neighbours' ends can't face on one net, and so never stands
on a join that shares nothing. A mirrored row's right half has the left's marks
at the mirrored places, written out, `.` among them, and a right half whose
marks aren't the left's images is refused, as today (rows.md, "A mark between
two neighbours in a row's string ..."). Where no mark is written, a region and
its image that differ in whether they qualify both keep their contacts by rule
6, and nothing is refused. A `.` on a region that keeps its contact anyway, at
two widths or by the rule, says what is drawn, and is accepted.

### How it is drawn

The descriptor gains a figure beside `source_drain.shared_nm`: the length of a
shared region without a contact. On gf180mcuD it is PL.3b's 260 nm for the 3.3 V
devices that the rows draw, not poly's least space of 240 nm: the guideline is
"for low active sheet resistivity", silicide forming poorly in a narrow gap
between two gates' spacers, and nothing read here gives how the resistance rises
below it. On sky130A it is poly's space, 210 nm. A descriptor without the figure
draws every region contacted, as today.

The descriptor also gains, where the PDK publishes one, the widest source or
drain without a contact, which rule 7 reads when the rows place a row: 5,700 nm
on sky130A, licon.12's, and none on gf180mcuD. Today that figure is only in the
sign-off tool's configuration (`contact_coverage`'s
`diffusion_without_contact_nm`), which placement never receives; the placement's
request carries the descriptor (`PlaceRequest.rules`). A descriptor holds the
answers that a program which draws reads, and a tool's configuration the rest
(pdks_and_tools.md, "A sign-off answer is in a file that only its readers load,
..."), so the rows' copy is the descriptor's. The sign-off configuration keeps
its own, which its check reads with li.2's figure beside it, and
`signoff_tool_agreement_test` (`ledare/toolbox/signoff/program/`), which already
holds the tap distance and the matched cuts alike in both, refuses a PDK whose
published figure in the descriptor and whose `diffusion_without_contact_nm` in
its sign-off configuration differ; it doesn't hold gf180mcuD's estimate, which
the descriptor doesn't state.

The region's length is what the rows compute for a contacted region today, with
the figure in the place of the contacted length: `head_spacing` of its two
groups over the figure, where today it is over `shared_nm`, a matched device's
length (`matched_dimensions`) or the straps' need, whichever the rows took. A
region that the rows step between two widths keeps its contact and its length.
The region has no terminal: the row lists none for it, so `contacts(row, net)`
has none of it to give, and #228's growth has no pad to size. The rows carry its
net with the region itself, as `regions_diff` can no longer read it from a
contact.

The decision is saved with the row. The cell records each transistor row's plan,
its groups and marks, and the source-to-tap check draws the row again from that
record and holds the drawing to the cell's, its diffusion and contacts exactly
(`ledare/signoff/cells/sources.rs`). That check has no module and no other half
to decide by again, so the record gains the regions drawn without a contact, and
drawing again reads them; a record without them, every cell drawn before this,
draws every region contacted, as it was drawn.

### A wire that names the node

A join that names the net of such a region finds no contact of it among the
placed rows, and is refused where it is resolved: a diagram's at its wire, in
the expansion; a script's at its `contacts()` call. The refusal names the
region, its two transistors and the two ways out: drop the wire, or write `.`
between the two to keep the contact. One decision of the rows serves both, and a
diagram's front end needn't repeat it.

A parent's wire that reaches a subcell's inner node makes the node a port of the
subcell's part (`Part::of`, from the metal outside the cut), and fails one of
two ways:

- **The subcell doesn't export the net.** The front end refuses it before any
  row is placed, as today and in today's words, by one of two checks: a parent's
  join `contacts(subcell_row, net)` fails the parent's check of a contact set,
  which finds no export of the net (`ledare/layout/stick/frontend/checks.rs`);
  and where the parent draws metal of the net without such a join, the cut's
  check refuses a port that the subcell doesn't export, which `resolve` runs
  once the earlier checks find nothing
  (`ledare/layout/stick/frontend/resolve.rs`, `ledare/layout/model/cuts.rs`).
  Both stay. They are true, they come before the rows know whether the region
  has a contact, and a designer who answers them by exporting the net meets the
  second case.
- **The subcell exports the net and joins it to its contacts.** The subcell's
  expansion finds no contact of it and refuses the join with the region's words.
  Step 4 carries the place of the parent's metal that made the port with the
  part's port, so that this refusal also names the parent's wire.

This breaks every diagram that gives such a node a stub today. The stubs are
what the proposal removes, and the refusal names each one.

### Folded devices

A device of more than one finger has its net in more than one region, so rule 3
fails and its regions keep their contacts, which a wire then joins as today.

The densest drawing of two fingers each, `vss A x B y B x A vss`, would leave
`x` as two islands. That is another circuit, two stacks side by side with two
inner nodes, and it is the schematic's to state: one transistor a finger, each
stack's inner node a net of its own. Every such net then has two terminals in
one region, and rule 3 holds for each.

```python
for k in range(2):
    nmos("MNA%d" % k, "core", d = "x%d" % k, g = "a", s = "vss", b = "vss", size = p().n)
    nmos("MNB%d" % k, "core", d = "y", g = "b", s = "x%d" % k, b = "vss", size = p().n)
```

The schematic, the simulation before layout, LVS and the layout then agree on
one circuit. The two circuits are alike only while the stacks are: with mismatch
between them the inner nodes differ, which a simulation of the split circuit
shows and one of the joined circuit doesn't.

### The node's name after extraction

A node without metal gets no label from the GDS writer, Magic names it after a
corner of it, and the names check fails. Whatever names it must:

- name it by where it is, not by what it connects: two identical stacks side by
  side have the same named outer nets and gates, and the middle transistor of a
  chain of three has no named source or drain, so connectivity alone can't tell
  their inner nodes apart;
- rename the extracted netlist that simulation reads, not only satisfy the
  check, so that a bench's probe of the node resolves after layout;
- still refuse a node that the layout breaks, a region cut in two: the renaming
  (`named_nets`) refuses two extracted nodes that take one name;
- name it inside a placed block as well as in the block that draws it, as a
  parent's extraction flattens its children.

Two ways, for step 1 to settle:

- **A label on the diffusion**, if both PDKs' Magic setups read a text on the
  diffusion's layer as a net's name and their decks pass it. The renaming by
  location then works as it does for metal, from the copy with every net
  labelled, which step 1 checks still lines up with the pins-only extraction.
- **The rows' record of the region**, where no label is read: the rows know each
  uncontacted region's rectangle and net, and the renaming maps the node that
  Magic names at that place to the net. It is a renaming by location of Ledare's
  own, beside the one by labels.

Until the node has its name, the names check finds the two transistors'
terminals on a net that the schematic doesn't have, the extraction records a
naming error, and the block's post-layout verification refuses its extraction
before any bench runs (`ledare/layout/extracted.py`).

### LVS, parasitics and estimates

LVS needs nothing: the extracted circuit has the same devices on the same nets.

After layout, the extraction reads the drawing: an uncontacted region's squares
are half its length over the width for each terminal, and its junction's area
and perimeter are as drawn. What removing the contact changes in the modelled
resistance, against today's reading of the cut's distance and spreading, is step
1's to measure; a uniform sheet's estimate is 3 to 6 ohms for the region at 0.6
um of width on gf180mcuD, either way, against a channel of kilohms. The
extracted `sa` and `sb` measure the contiguous run of active across gates, which
a shorter region shortens.

Before layout, nothing changes. The estimator already gives two single-finger
MOSFETs in series an end region each at their inner terminals, not a shared one,
so the schematic's simulation already doesn't model the sharing that the rows
draw, contacted or not; and a schematic-only run has no rows to say which
regions qualify. The estimate's sharing between devices is
[left for later](#left-for-later).

### Matched devices and mirrored rows

A mirrored row's right half has the left's marks at the mirrored places, `.`
among them, and rule 6 keeps the two halves alike where their nets differ in
what qualifies.

A matched group's members may stand in uncontacted stacks, contacted alike
([The user's decisions](#the-users-decisions), 3). The matching test already
reads a source or drain side with no cut as zero cuts and compares the cuts'
places by role among a group's members
(`ledare/signoff/matching/matching_measures.rs`, `contact_places` and
`same_contact_positions`), so a group of which some members' sources, or some
members' drains, have a contact and others' don't should fail it as it stands.
Step 4 shows that it does, and adds a rule only where it doesn't; the existing
checks of where the cuts stand stay.

Equal contacting removes one systematic difference between members. It doesn't
make their stress equal by itself: the gates stand nearer, each device's
diffusion is shorter, and the stress model reads that where the PDK has one
(sky130A's does), alike only where the members' surroundings of active are
alike, as the existing matching rules ask. The enclosure that a matched device's
contacts get (rows.md, "A matched device's contacts are enclosed by the PDK's
figure on every side") has no contact to enclose on that side.

### Sign-off

PL.3b needs nothing new: gf180mcuD's guideline deck checks its 260 nm already,
and the rows hold it by the descriptor's figure. The source's distance to its
tap reads the row drawn again from its record, which carries the regions without
a contact ([How it is drawn](#how-it-is-drawn)).

The contact coverage reads every source or drain diffusion with a net, along its
gate, and counts a region with no cut as a run across its whole width
(signoff.md, "The contact coverage reads each net's runs without a cut, ...";
`ledare/signoff/cells/cells.rs`). Its figure is a PDK's in two different senses:

- **sky130A publishes it.** licon.12, "Max SD width without licon", 5.7 um, a
  guideline of SkyWater's periphery rules, which the PDK's answer reads as
  keeping wide sources and drains connected through licon; it states no other
  purpose and no exception for a series stack. Ledare takes it as published:
  rule 7 keeps the contact on a region wider than 5.7 um, so a region that the
  rows draw without one is never wider, and the check reads it as today, where
  it passes.
- **gf180mcuD's is Ledare's estimate.** gf180mcuD publishes no figure; Ledare
  estimates 305 nm in the form of DMF.4 and DFM.10, which rank and warn without
  one (pdks_and_tools.md, "A PDK's contact coverage is ...", and the estimate's
  derivation in gf180mcuD_estimates.txtpb): the span that a centred column of
  contacts leaves uncovered, as DMF.4 ranks a column across a region best and a
  corner contact worst, and DFM.10 is a corner contact's drain resistance. Its
  subject is how a contacted region is fed along its width from its contacts. A
  region that no contact feeds has no such spread: the stack's current crosses
  it from one channel to the next along its length, alike across the width. So
  for a figure that is Ledare's estimate (`estimated_contact_coverage`), the
  check skips a region that the cell's row record lists as drawn without a
  contact, before it groups the shapes by net, reading the record of the cell
  and of its placed subcells as the source-to-tap check does. Without the skip,
  the NAND's 600 nm region would be a finding. A region drawn without a contact
  but not recorded is read as today, a finding where it exceeds the figure.

The butted taps' guideline and the latch-up checks read what they read today.

## Steps

1. **The experiments, by hand, before any code.** A series pair drawn with its
   inner region uncontacted at the new figure, on both PDKs, at the least length
   and at a longer one: the decks pass it, guidelines included (and at 240 nm on
   gf180mcuD, PL.3b fires); Magic extracts two transistors on one inner node,
   netgen matches it, and its extracted junction and squares against today's. A
   text on the diffusion's layer: whether Magic names the node by it on each
   PDK, whether the labelled and pins-only extractions line up by location, and
   whether a region cut in two is refused. The downstream NAND and gain control
   redrawn so, for the sizes that this proposal's arithmetic claims.
2. **The figures and the drawing, in fixtures.** The descriptor's two figures,
   and `mos_row` drawing a region without a contact where its options name it,
   its net carried with it, its length as [How it is drawn](#how-it-is-drawn)
   says, with no terminal; the row's record carrying those regions, drawing
   again from a record reading them, so that the source-to-tap check holds such
   a row, and the contact coverage skipping them where its figure is Ledare's
   estimate; and `signoff_tool_agreement_test` holding the published width
   alike. Only Ledare's test fixtures set the option, so no block's layout
   changes. Tests on both PDKs as #228's `untaken_check_test`: DRC, LVS and the
   sign-off checks, the source-to-tap check and the contact coverage among them,
   of a series pair, a chain of three, and a mirrored pair.
3. **The node's name, in fixtures**, by step 1's answer, with the names check's
   and the renaming's tests, a probe of the node after layout, a region cut in
   two refused, and the same node inside a placed block.
4. **The rule, the mark and the refusals.** The rows decide by the rule above;
   `.` is read in a row's string; a join on such a node is refused where it is
   resolved, in a diagram and in a script, and at a parent's wire across a
   subcell's cut; the matching test's handling of a group contacted unalike is
   shown, or added. The rule, the mark and the refusals are recorded as
   decisions in rows.md and, for the naming, signoff.md. This is the step that
   changes layouts: every block whose rows hold a region that qualifies is
   redrawn or marked, its golden with it, and each is listed with its change.

None of the steps changes the simulation pipeline (`ledare/toolbox/ngspice/`).
Step 2's two figures change both PDKs' descriptors, which every block's layout
action, spec checks, LVS and extraction read, so they rerun once though nothing
drawn changes (proposals/framework_feedback.md, "An edit to a PDK's descriptor
reruns every block's layout checks"); step 2 goes to the merge train when no
other rerun of the same actions is queued or held there.

## Acceptance

- The downstream NAND, and the gain control as redrawn with each branch's
  transistors side by side and no wire on any inner node (the third row of
  [What was measured](#what-was-measured)), pass DRC, LVS and the sign-off
  checks, the contact coverage among them, extract with a clean names check (no
  `naming_error`), and a bench's probe of one of their inner nodes resolves
  after layout; their sizes are measured against this proposal's arithmetic.
- Every block of this repository without a region that qualifies draws the same
  drawing, as its layout golden shows where it has one (a golden hashes the
  canonical drawing, its shapes sorted and its source's places left out), and
  the same GDS and cell, byte for byte, at the same build settings, against
  outputs built before the change.
- A block whose regions qualify and that is marked `.` on each draws the same
  shapes, pins and GDS as it does today. Its cell records the new marks with the
  row's plan (finishing_records.rs, `TransistorRow.marks`), and its golden
  hashes that record, so the golden's complete and metadata hashes change while
  its pin and shape hashes stay; the review of step 4's golden updates checks
  that the marks are all that differs.

## The user's decisions

On 2026-12-06:

1. **Build it.** The case is how the drawings read: a framework that draws a
   contact and a pad where a layout needs none draws what an analog designer
   reviewing its GDS would not ([Why](#why)). Step 1's experiments come first.

2. **By default, with `.` to keep the contact.** The rule needs only the
   schematic, the row's string and the rows' own planning, as two neighbours on
   one net already share diffusion unasked, and it is what the downstream
   designer expected three times. It changes layouts that say nothing; step 4
   lists each.

3. **Matched devices are allowed, contacted alike:** each member's source, and
   each member's drain, either all with a contact or all without. The user has
   no analog designer to ask, so this rests on the reading below, not on a
   designer's review or on measured matching:

   - With one cut across the width, a contact on a node of two terminals is a
     dead end for the stack's current: no steady current flows through it, only
     the pad's capacitance draws a transient one, so neither the cut's
     resistance nor its spread is in the stack's steady path. With several cuts
     joined by a strap, the strap can carry steady current along the width from
     cut to cut beside the diffusion, through the cuts, so their resistance is
     in a parallel path, nominally the same for every member contacted alike.
     Either way the main path is the diffusion between the gates, a few ohms by
     a uniform sheet's estimate against a channel of kilohms.
   - Random mismatch is of the channels, their thresholds and their gains, by
     their area (Pelgrom's law, which the work on series and parallel
     associations of unit transistors for mirrors builds on), and a contact
     beside a channel isn't in it.
   - What a contact's absence does move is systematic: where the heads allow,
     the gates stand nearer (not on sky130A at the least length with two gate
     nets), so the diffusion's length and its stress change, and the contact's
     own stress beside the gate goes. A systematic shift cancels where every
     member is drawn alike, which is what the layout guides read here ask of
     every such effect; contacting alike is one part of that, the members'
     surroundings the rest.
   - Series stacks with their junctions shared are how those guides say to draw
     cascodes and stacked current sources, and a cascode with one merged
     diffusion is reported with less capacitance on its inner node and less
     area.

   The mark keeps a contact for a designer who wants one.

4. **No schematic construct for stacks side by side yet.** A script's loop
   writes them ([Folded devices](#folded-devices)); a drawn schematic draws
   each. A stack of its own kind in the schematic is a proposal of its own.

## Open

- **The mark's spelling.** This proposal writes `.` throughout, as it reads as a
  contact and stands apart from the names as `~`, `/` and `|` do; another
  spelling would change nothing else.

## Rejected

- **Reading the routing**, as #228's growth does: no contact where no wire names
  the node. The rows would be placed twice, and the second time every gate after
  the node moves, where the growth keeps the row's extent; and a wire added to
  probe a node would move the row.
- **Deciding in the diagram's front end.** It would decide before the rows are
  planned, without their fingers, turnings, images and dummies, and a script
  would need the same rule again; the rows' one decision serves both.
- **Splitting a folded device's node in the layout alone.** The layout would be
  two stacks where the schematic has one node. netgen has no reduction for it,
  and the simulation before layout would be of another circuit than the one
  drawn.
- **Naming the node by its two terminals.** Two identical stacks side by side,
  or the middle of a chain of three, have no connectivity that tells their inner
  nodes apart.
- **Poly's least space on gf180mcuD.** 20 nm more of length a node, against a
  guideline whose cost below it nothing models, and which the package's deck
  already checks.
- **Leaving it at #228.** The diagram is right already, and the NAND's cost is
  0.395 um. But the contact is drawn on every series node, its pad's room in
  metal 1 is taken wherever a neighbour's via wants it, and its length is paid
  in every row of stacks on gf180mcuD.

## Left for later

- **A step between two widths without a contact.** Today's step is built around
  the wider device's end region with its contacts. Without them it is a new
  geometry with poly's space to a diffusion's corner to hold on both PDKs. Two
  neighbours of two widths keep their contact.
- **A region at a mirrored row's axis.** Its two groups are a group and its own
  image, and the axis's mark is `|`; a node there that qualifies keeps its
  contact until a spelling for both is chosen.
- **Gate heads on alternate sides.** Where two gates' heads stand on opposite
  sides of the row, they needn't keep poly's space from each other, and the
  region could shrink to the figure at the least length too. The rows draw every
  head of a row below its diffusion, in the row's own frame, today (`mos.rs`'s
  heads).
- **The estimate's sharing before layout.** Two MOSFETs in series that the rows
  will draw sharing a region, contacted or not, are estimated with an end region
  each today. Estimating the sharing needs the rows' decision before layout, and
  changes the deck compiler, which another workstream is changing now.
- **A stack of one gate as one long device.** Several short transistors in
  series on one gate make a long channel; whether the schematic may show one
  device where the layout draws several is a question of LVS, not of contacts.

## What was measured

All on gf180mcuD, the downstream project's blocks drawn against Ledare at #228's
head, whose tree main's `3b05805b4` has.

**The NAND** (`blocks/logic/nand2`, 0.6 um NMOS 280 nm long in series, 1.2 um
PMOS in parallel). The cell's box, as the render prints it; both are 5.345 um
wide:

| Node `x` drawn with | Cell height |
| -- | -- |
| a stub wire on a track of its own | 7.205 um |
| the pad grown (#228) | 6.465 um |
| the bare pad, which fails M1.3 (inferred) | 6.070 um |

The bare pad's height is inferred, the grown pad's less the 0.395 um that the
NMOS row's gap to its tap grew by when #228 grew the pad, which rows.md records;
it assumes that gap is all that differs.

**The gain control** (`blocks/comparator/gain_control`): eight branches of a
clocked PMOS and one or two switches in series, twelve inner nodes in two rows,
and a thirteenth in its decode's NAND; the branches' fingers 0.36 to 0.92 um
wide and 0.74 to 3.77 um long, the NAND's 0.6 um and 280 nm. The cell's box from
its GDS:

| The block | Box | Area |
| -- | -- | -- |
| As written: a stub or a join on every inner node, and a `/` between the 0.36 um devices | 42.495 by 23.265 um | 988.6 um^2 |
| The stubs removed from the six inner nodes that stand in one region; their pads grow where they are under the area | 42.820 by 22.025 um | 943.1 um^2 |
| Each branch's transistors side by side, no `/` inside a branch, no wire on any inner node; the thirteen pads grow where they are under the area | 39.935 by 22.025 um | 879.6 um^2 |
| The same without contacts on the inner nodes (arithmetic) | 37.855 by 22.025 um | 833.8 um^2 |

The first was built and rendered, not checked. The second and third pass DRC
with no violation and LVS with a unique match; their sign-off test fails on two
listed exceptions that no longer apply (`butted_taps`, MPI0 and MS8) and on
nothing else, and whether those went stale by the redrawing or by the newer
Ledare wasn't looked at. The block's `/` between its 0.36 um devices worked
around Ledare's refusal of Magic's femto-suffixed areas for a shared region
under 0.1 um^2, which #146 fixed; with them, seven of its inner nodes stood in
two regions each, joined by wires that connectivity needs, so only six of its
thirteen stubs were for the pad's area. The last row takes 260 nm, the figure at
these lengths, off the width for each of the longer row's eight inner nodes, and
assumes that row still sets the width and nothing else moves.

## Sources

- GF180MCU design manual, PL.3b, "Poly2 Space on COMP for low active sheet
  resistivity (guideline)", as gf180mcuD's rules index holds it.
- US patent 6,235,597, on silicide between closely spaced gates.
- "Small-signal modeling of MOSFET cascode with merged diffusion", Solid-State
  Electronics, 2009: its abstract alone was read.
- SkyWater's `sky130_fd_sc_hd__nand2_2` and `nand2_4` netlists, whose series
  stacks share one inner node.
- Netgen 1.5's reference page, on what it merges.
- Fiorelli, Arnaud and Galup-Montoro, "Series-parallel association of
  transistors for the reduction of random offset in non-unity gain current
  mirrors", ISCAS 2004: mismatch of series and parallel arrays of unit
  transistors by their channels; it says nothing of contacts on the inner nodes.
- The Analog Layout Guide of the NEU and UC Berkeley analog workspace, on
  sharing junctions in cascodes and stacked current sources, and on drawing
  matched devices' surroundings alike.
