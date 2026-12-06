<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a series node drawn without a contact

Status: proposed on 2026-12-06, and to be built, as the user decided
([The user's decisions](#the-users-decisions)). Step 1, the experiments, is done
([Step 1's results](#step-1s-results)): they drew the regions with a prototype,
and changed the design. The region keeps the length that the rows give it today
and loses only its contact, its straps and its pad, so no gate moves; shortening
it is [left for later](#left-for-later), with what step 1 found of it. Steps 2
to 4 are not built. The figures before step 1 are of main `3b05805b4`, the
commit that merged #228 ([What was measured](#what-was-measured)).

Two transistors in series share the region of diffusion between their gates.
Where nothing else is on that node, a NAND's inner node or the node between a
current source and its switch, the current runs from one channel to the next
through the diffusion, and the node needs no metal. The rows draw a contact
there all the same, with its metal 1 pad. This proposal draws such a node
without a contact, by default, where the schematic says that nothing else is on
it, with a mark in the row's string that keeps the contact.

## Why

A downstream 12-bit SAR ADC met the contact's pad three times: in a NAND, in a
comparator's tail banks, and in a slow PMOS split in two. A pad of one contact
is under metal 1's least area (0.1444 um^2 on gf180mcuD, 0.083 um^2 on sky130A)
at the rows' usual enclosure on narrow fingers, which only sign-off DRC found,
and each block gave the node a stub wire on a track of its own. #228 answered
that: `finish` now refuses the small piece, and the rows grow the pad of a
contact that nothing takes (rows.md, "A row draws the pad of a source's or
drain's contact that nothing takes ..."). That removed the stub from the
diagram. It did not remove the contact, which still costs:

- **Room in metal 1.** The pad, grown or not, stands between its neighbours'
  pads, and a grown one can take the lane where a neighbour's via would stand.
  The downstream NAND is 0.395 um taller with the grown pad than without the
  contact, 6.465 against 6.070 um, as the lowering moved a via and spread the
  rows ([Step 1's results](#step-1s-results)). Step 1's series pairs of the
  narrowest fingers, drawn without the contact and shortened, were 0.84 to 0.88
  um less tall than contacted on both PDKs, though their height wasn't measured
  apart from the shortening.
- **Capacitance.** The node carries the contact's and the pad's capacitance.

The case that the user makes is another: a framework that draws a contact and a
pad where a layout needs none draws what an analog designer would not, and the
designers who review its GDS will read that before they read its area. On that
ground the user decided to build it (2026-12-06).

Shortening the region as well, which would save the row's length and half the
node's junction, moves gates, and step 1 found that it breaks the alignment of
gates that another row shares and asks a decision about every gate's head that
this proposal doesn't make. It is [left for later](#left-for-later).

## What

**A region of diffusion that two transistors of the schematic share, whose net
is no port and has exactly those two terminals, a source or drain each, is drawn
without a contact, its straps or its pad, at the length that the rows give it
today.** The gates stay where they are. Every other region is drawn as today.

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
is the same in a diagram and in a script, and a wire added elsewhere changes
nothing that the rows draw.

## Where the code stands

- **Sharing is already the default.** Two neighbours share diffusion where their
  facing ends meet on one net at one width, without a mark (`mos::shares`); `~`
  shares at two widths with a step, and `/` never.
- **A shared region's length is set twice.** `pitches` gives `shared_nm` or what
  the straps need, whichever is longer; `head_spacing` lengthens a region whose
  two gates are on different nets until their heads keep poly's space. This
  proposal keeps the length that they give.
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
- **The extraction takes diffusion's resistance out.** The parasitic extraction
  reads a copy of the PDK's Magic tech file that gives diffusion a negligible
  sheet resistance, the diffusion's resistance being the models', by the squares
  that Ledare estimates (signoff.md, "The parasitic extraction reads a copy of a
  PDK's Magic tech file, ..." and the entry on a terminal's squares). Its
  grammar refuses an R card under 1 mΩ (netlists_and_simulation.md).
- **The estimate before layout doesn't share between devices.** The junction
  estimator gives a MOSFET's own fingers `shared_nm` between them and its ends
  `end_nm`; two single-finger MOSFETs in series get `end_nm` at both inner
  terminals (`ledare/toolbox/ngspice/compile/spice_writer.rs`, `source_drain`).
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

The region is the diffusion that the rows draw today between the two gates, at
the length that they compute for it, with no contact, no strap and no terminal:
the row lists none for it, so `contacts(row, net)` has none of it to give, and
#228's growth has no pad to size. No gate moves, so no head moves, and a gate
that another row shares stays aligned with it. The rows carry the region's net
with the region itself, as `regions_diff` can no longer read it from a contact.

The descriptor gains, where the PDK publishes one, the widest source or drain
without a contact, which rule 7 reads when the rows place a row: 5,700 nm on
sky130A, licon.12's, and none on gf180mcuD. Today that figure is only in the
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
corner of it (`a_n26_160#`), and the names check fails. The GDS writer labels
such a net on its diffusion, on the diffusion's drawing layer, gf180mcuD's COMP
22/0 and sky130A's diff 65/20: step 1 found that Magic names the node by it
under both of each PDK's setups, LVS's and the extraction's, with DRC and LVS
unchanged and the names check passing. The label datatypes don't serve:
gf180mcuD's COMP_Label 22/10 isn't read by Magic's cifin, and sky130A's 65/6 put
one of step 1's two nodes on another device's node. Whatever names it must also,
as step 3's tests hold:

- name it by where it is, not by what it connects: two identical stacks side by
  side have the same named outer nets and gates, and the middle transistor of a
  chain of three has no named source or drain, so connectivity alone can't tell
  their inner nodes apart; the renaming by location from the labelled copy does;
- rename the extracted netlist that simulation reads, not only satisfy the
  check, so that a bench's probe of the node resolves after layout;
- still refuse a node that the layout breaks, a region cut in two: the renaming
  (`named_nets`) refuses two extracted nodes that take one name;
- name it inside a placed block as well as in the block that draws it, as a
  parent's extraction flattens its children.

Until the node has its name, the names check finds the two transistors'
terminals on a net that the schematic doesn't have, the extraction records a
naming error, and the block's post-layout verification refuses its extraction
before any bench runs (`ledare/layout/extracted.py`).

### LVS, parasitics and estimates

LVS needs nothing: step 1's pairs and both downstream blocks matched.

The extraction needs one fix. A node with no metal is a piece of diffusion
between two devices' terminals, and Magic's resistance extraction writes a
resistor between them at the copy's negligible sheet resistance, 0.7 to 1.2 mΩ
in step 1's drawings: at the narrowest fingers it is at the grammar's least,
wider it is under it and the extraction refuses the netlist ("line 37 has a
resistance below 0.001 ohm ..."), the downstream NAND and gain control among
them. As the copy gives diffusion no resistance of its own, such a resistor
stands for none: the extraction merges the two pieces of one net that an R card
under the grammar's least joins, and refuses one under it between two nets, as
the grammar does today. Step 1 found the same refusal on a contacted series pair
of 1 um fingers on sky130A, on the prototype's code, which draws a contacted
region as main does; step 3 reproduces it on main, and the same merge answers
it.

After layout, the extraction reads the drawing: the region's squares are, with
no cut, half its length over the width for each terminal, where a contacted
region's are read to its cuts; step 1 measured that as 15 to 17 % less at the
narrowest fingers on both PDKs (gf180mcuD 0.4235 to 0.3611 squares at the
shorter length, sky130A 0.2998 to 0.25), and at the length kept it is the same
reading over a longer region. The junction's area and perimeter are as drawn,
the same as a contacted region's of the same length.

Before layout, nothing changes. The estimator already gives two single-finger
MOSFETs in series an end region each at their inner terminals, not a shared one,
so the schematic's simulation already doesn't model the sharing that the rows
draw, contacted or not. The estimate's sharing between devices is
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
checks of where the cuts stand stay. The enclosure that a matched device's
contacts get (rows.md, "A matched device's contacts are enclosed by the PDK's
figure on every side") has no contact to enclose on that side.

### Sign-off

The source's distance to its tap reads the row drawn again from its record,
which carries the regions without a contact
([How it is drawn](#how-it-is-drawn)). No gate moves, so the space between gates
on one diffusion, which gf180mcuD's guideline deck checks as PL.3b, is as today.

The contact coverage reads every source or drain diffusion with a net, along its
gate, and counts a region with no cut as a run across its whole width
(signoff.md, "The contact coverage reads each net's runs without a cut, ...";
`ledare/signoff/cells/cells.rs`); step 1's regions were findings on gf180mcuD
(`x: diff: 0.360 um, 1.18 of 0.305 um`). Its figure is a PDK's in two different
senses:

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
  and of its placed subcells as the source-to-tap check does. A region drawn
  without a contact but not recorded is read as today, a finding where it
  exceeds the figure.

The butted taps' guideline and the latch-up checks read what they read today.
Blocks redrawn by step 4 may find some of their declines stale: step 1's
downstream blocks had `redundant_cuts` and `source_tap_distance` declines that
no longer applied, which step 4 lists with each block's change.

## Steps

1. **The experiments** (done, [Step 1's results](#step-1s-results)).
2. **The drawing, in fixtures.** The descriptor's published widest region
   without a contact, and `signoff_tool_agreement_test` holding it alike;
   `mos_row` drawing a region without a contact where its options name it, its
   net carried with it, at the length that it has today, with no terminal; the
   row's record carrying those regions, drawing again from a record reading
   them, so that the source-to-tap check holds such a row, and the contact
   coverage skipping them where its figure is Ledare's estimate. Only Ledare's
   test fixtures set the option, so no block's layout changes. Tests on both
   PDKs as #228's `untaken_check_test`: DRC, LVS and the sign-off checks, the
   source-to-tap check and the contact coverage among them, of a series pair, a
   chain of three, and a mirrored pair. Step 1's prototype
   (`step1/uncontacted-prototype`, not pushed) is a reading, not a base: it
   shortens the region and moves heads, which this design doesn't.
3. **The node's name and the extraction, in fixtures.** The GDS writer's label
   on the diffusion's drawing layer; the extraction's merge of a net's two
   pieces under the grammar's least, with step 1's contacted sky130A pair
   reproduced on main first; the names check's and the renaming's tests, a probe
   of the node after layout, a region cut in two refused, and the same node
   inside a placed block. Step 6 of proposals/pdk_packages.md changes the
   extraction's netlist (typed extraction, its SPICE text dropped), so this step
   is planned with that workstream, after or within its change.
4. **The rule, the mark and the refusals.** The rows decide by the rule above;
   `.` is read in a row's string; a join on such a node is refused where it is
   resolved, in a diagram and in a script, and at a parent's wire across a
   subcell's cut; the matching test's handling of a group contacted unalike is
   shown, or added. The rule, the mark and the refusals are recorded as
   decisions in rows.md and, for the naming and the extraction, signoff.md. This
   is the step that changes layouts: every block whose rows hold a region that
   qualifies is redrawn or marked, its golden with it, and each is listed with
   its change.

None of the steps changes the simulation pipeline (`ledare/toolbox/ngspice/`).
Step 2's figure changes sky130A's descriptor, which every block's layout action,
spec checks, LVS and extraction on that PDK read, so they rerun once though
nothing drawn changes (proposals/framework_feedback.md, "An edit to a PDK's
descriptor reruns every block's layout checks"); step 2 goes to the merge train
when no other rerun of the same actions is queued or held there.

## Acceptance

- The downstream NAND, and the gain control as redrawn with each branch's
  transistors side by side and no wire on any inner node (the third row of
  [What was measured](#what-was-measured)), pass DRC, LVS and the sign-off
  checks, the contact coverage among them, extract with a clean names check (no
  `naming_error`), and a bench's probe of one of their inner nodes resolves
  after layout; the NAND is 6.070 um tall, as step 1 drew it.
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
   - What a contact's absence does move is systematic: the contact's own stress
     beside the gate goes, and its pad's capacitance. A systematic shift cancels
     where every member is drawn alike, which is what the layout guides read
     here ask of every such effect; contacting alike is one part of that, the
     members' surroundings the rest.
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

- **Shortening the region by default**, this proposal's first design: the gates
  stand apart by a PDK's figure for gates on one diffusion without a contact,
  260 nm on gf180mcuD (PL.3b) and 210 nm on sky130A. Step 1 drew it. A gate that
  another row shares then stands off its partner: the downstream NAND's
  expansion refused its shared gate track ("they overlap by 140 nm"), and with
  each row's gates on a track of its own the NAND was 8.440 um tall, 2 um more;
  the gain control's decode refused alike. The figures fit only with a head
  moved off its gate's centre where two gate nets' heads would stand nearer than
  poly's space, and with heads centred sky130A gains nothing at the least
  length. Every CMOS gate shares its gates between two rows, so the default
  would break the cells that the proposal is first for.
- **Reading the routing**, as #228's growth does: no contact where no wire names
  the node. The rows would be placed twice, and a wire added to probe a node
  would change the drawing.
- **Deciding in the diagram's front end.** It would decide before the rows are
  planned, without their fingers, turnings, images and dummies, and a script
  would need the same rule again; the rows' one decision serves both.
- **Splitting a folded device's node in the layout alone.** The layout would be
  two stacks where the schematic has one node. netgen has no reduction for it,
  and the simulation before layout would be of another circuit than the one
  drawn.
- **Naming the node by its two terminals.** Two identical stacks side by side,
  or the middle of a chain of three, have no connectivity that tells their inner
  nodes apart; and step 1 found a label on the diffusion's drawing layer read on
  both PDKs.
- **A label on the diffusion's label datatype.** gf180mcuD's isn't read by
  Magic's cifin, and sky130A's misplaced a node in step 1.
- **Leaving it at #228.** The diagram is right already. But the contact and its
  pad are drawn on every series node, and the pad's room in metal 1 is taken
  wherever a neighbour's via wants it.

## Left for later

- **Shortening the region.** Step 1's prototype drew it, and these are what a
  proposal of its own would settle:
  - the figure: 260 nm on gf180mcuD, which the package's guideline deck enforces
    (at 240 nm it reported `PL.3b_LV` and the block's DRC test failed), and 210
    nm, poly's space, on sky130A;
  - the heads: at the least length a gate's head overhangs its gate (360 nm on
    280 on gf180mcuD, 330 on 150 on sky130A), so two gate nets' heads keep the
    region at 320 and 390 nm unless one moves off its centre, as the prototype
    moved it, or the heads stand on alternate sides; the middle head of a chain
    of three can't move, 280 and 300 nm; and matched groups, mirrored rows and
    rows whose heads a strap joins each need a rule;
  - the alignment: a gate that another row shares, every CMOS gate's, must stand
    where its partner does, so a row is shortened only where no other row shares
    its gates, or both are, which the rows don't know when they place a row;
  - what it buys, as step 1 measured it: per inner node, half the junction (on
    gf180mcuD at 0.36 um, 0.0936 to 0.0468 pm^2 a device, its perimeter 0.88 to
    0.62 um; on sky130A at 0.42 um, 0.0819 to 0.0441 um^2 and 0.81 to 0.63 um),
    the row 260 nm shorter on gf180mcuD and 180 nm on sky130A with heads moved,
    and the gain control 37.855 um wide where it was 39.935, 5 % of its area,
    with its decode's node kept contacted.
- **A step between two widths without a contact.** Today's step is built around
  the wider device's end region with its contacts. Two neighbours of two widths
  keep their contact.
- **A region at a mirrored row's axis.** Its two groups are a group and its own
  image, and the axis's mark is `|`; a node there that qualifies keeps its
  contact until a spelling for both is chosen.
- **The estimate's sharing before layout.** Two MOSFETs in series that the rows
  will draw sharing a region, contacted or not, are estimated with an end region
  each today. Estimating the sharing needs the rows' decision before layout, and
  changes the deck compiler, which another workstream is changing now.
- **A stack of one gate as one long device.** Several short transistors in
  series on one gate make a long channel; whether the schematic may show one
  device where the layout draws several is a question of LVS, not of contacts.

## Step 1's results

Done on 2026-12-06 with a prototype of the rows, not hand-edited GDS, on main
`3733461ca` with this proposal's first draft: the rows drew a qualifying region
as bare diffusion, by the rule above read from `PlaceRequest.circuit`, at a
shortened length (260 nm on gf180mcuD, 210 nm on sky130A, a head on another gate
net moved off its centre where centred heads would stand nearer than poly's
space), and at the contacted length; the GDS writer labelled a net without metal
on its diffusion; `.` kept a contact. A test block of an NMOS pair and a PMOS
pair, at each PDK's narrowest contactable fingers (0.36 um on gf180mcuD, 0.42 um
on sky130A) and at 1 um, at the least length, ran through its `_layout`, `_lvs`,
`_extraction`, `_signoff` and `_render` targets. Its contacted drawings, the
same code with the figure 0, are main's.

- **DRC.** No violation on either PDK, at either width, in the rule decks, the
  package's own deck or the guideline deck, but the shortened region at 240 nm
  on gf180mcuD, where `PL.3b_LV` fired once a stack.
- **LVS.** Matched everywhere: both pairs on both PDKs at both widths, and the
  downstream NAND and gain control. Magic extracts two transistors on one inner
  node, at the right W and L.
- **The name.** As [above](#the-nodes-name-after-extraction): the diffusion's
  drawing layer names the node under both setups; the label datatypes don't;
  without a label Magic names it after a corner.
- **The extraction.** As [above](#lvs-parasitics-and-estimates): the narrowest
  pairs extract, their resistor 1.2 mΩ on gf180mcuD and exactly 1 mΩ on sky130A;
  the 1 um pairs and both downstream blocks are refused by the grammar, and so
  is the contacted sky130A pair at 1 um.
- **The sign-off.** The contact coverage found every bare region on gf180mcuD
  and reported sky130A's as held; some declines of `redundant_cuts` and
  `source_tap_distance` went stale.

The pairs' cells, by their GDS boxes (um), contacted and shortened without a
contact:

| Pair | Contacted | Without a contact, shortened |
| -- | -- | -- |
| gf180mcuD, 0.36 um | 5.345 by 6.410 | 5.085 by 5.535 |
| gf180mcuD, 1 um | 5.345 by 6.420 | 5.085 by 6.420 |
| sky130A, 0.42 um | 3.455 by 4.980 | 3.275 by 4.140 |
| sky130A, 1 um | 3.455 by 5.300 | 3.275 by 5.300 |

The downstream blocks on gf180mcuD, by their GDS boxes:

| Block | Box |
| -- | -- |
| NAND, contacted, no stub | 5.345 by 6.465 um |
| NAND, no contact, shortened, its gate track shared | refused by the expansion |
| NAND, no contact, shortened, each row's gates on a track of their own | 5.215 by 8.440 um |
| NAND, no contact, at the contacted length | 5.345 by 6.070 um |
| Gain control, each branch side by side, contacted | 39.935 by 22.025 um |
| The same, its twelve bank nodes without a contact, shortened, its decode's node marked `.` | 37.855 by 22.025 um |
| The same, all thirteen without a contact, its decode's gate tracks split | 37.855 by 25.420 um |

## What was measured

Before step 1, all on gf180mcuD, the downstream project's blocks drawn against
Ledare at #228's head, whose tree main's `3b05805b4` has.

**The NAND** (`blocks/logic/nand2`, 0.6 um NMOS 280 nm long in series, 1.2 um
PMOS in parallel). The cell's box, as the render prints it; both are 5.345 um
wide:

| Node `x` drawn with | Cell height |
| -- | -- |
| a stub wire on a track of its own | 7.205 um |
| the pad grown (#228) | 6.465 um |

Step 1 drew it without the contact at 6.070 um, as the grown pad's height less
the 0.395 um that the NMOS row's gap to its tap grew by when #228 grew the pad,
which rows.md records.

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

The first was built and rendered, not checked. The second and third pass DRC
with no violation and LVS with a unique match; their sign-off test fails on two
listed exceptions that no longer apply (`butted_taps`, MPI0 and MS8) and on
nothing else. The block's `/` between its 0.36 um devices worked around Ledare's
refusal of Magic's femto-suffixed areas for a shared region under 0.1 um^2,
which #146 fixed; with them, seven of its inner nodes stood in two regions each,
joined by wires that connectivity needs, so only six of its thirteen stubs were
for the pad's area.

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
