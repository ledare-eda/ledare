<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a series node drawn without a contact

Status: done on 2026-12-07: steps 1 to 4a built, and step 4b has nothing to do
in this repository. Proposed on 2026-12-06 (#255), and built, as the user
decided ([The user's decisions](#the-users-decisions)), after step 3 of
[shared_via_any_offset.md](../shared_via_any_offset.md) (#266), on which its
step 4 depended ([Steps](#steps)); the extraction's fix of a net's last
resistor, which steps 3 and 4 needed, merged as #259. What remains is under
[Left for later](#left-for-later).

- **Step 1, the experiments** (#258, [Step 1's results](#step-1s-results)).
- **Step 2** (#265): the descriptor's two figures, a row drawing the regions
  that its plan names without a contact, its heads placed as one problem over
  the row, the cell's record of them and the contact coverage's skip, the
  regions named by Ledare's tests alone, so that no block's layout changed
  (decisions/rows.md, "A row draws the shared regions that its plan names
  without a contact, ...").
- **Step 3** (#278): the GDS writer labels a net without metal on its diffusion,
  by which the extraction's renaming by location, unchanged, names the node, in
  a placed block too, and no block's GDS changed (decisions/signoff.md, "A net
  without metal is labelled on its diffusion, ...").
- **Step 4a** (#287): the rows decide which regions they draw without a contact
  by rules 1 to 8 of [Which regions](#which-regions), rule 8 keeping a matched
  group contacted alike as the user decided on 2026-12-07
  ([The user's decisions](#the-users-decisions), 3); `.` keeps a region's
  contact; a join on such a region's net is refused where it is resolved, in a
  diagram, in a script and across a subcell's cut; metal of the net that no join
  asks for is named at `finish`; and the refusal of two rows' gate straps that
  no reach joins offers `.` (decisions/rows.md, "A row draws a shared region
  without a contact where its net is a series node that nothing else joins, ..."
  and "A join on the net of a region drawn without a contact is refused where it
  is resolved, ...").
- **Step 4b** has nothing to do in this repository. #287's census found no block
  whose rows hold a region that the rule takes, in the configurations that the
  `block_layout` targets build, each declared variant on each PDK; the six
  fixtures that do are marked `.` and draw as before. The blocks that hold such
  regions are downstream; #287 measured two of them ([Acceptance](#acceptance)).

The figures before step 1 are of main `3b05805b4`, the commit that merged #228
([What was measured](#what-was-measured)).

Two transistors in series share the region of diffusion between their gates.
Where nothing else is on that node, a NAND's inner node or the node between a
current source and its switch, the current runs from one channel to the next
through the diffusion, and the node needs no metal. The rows draw a contact
there all the same, with its metal 1 pad, and keep the gates as far apart as a
contact asks. This proposal draws such a node without a contact, the gates as
near as the PDK allows gates on one diffusion, by default, where the schematic
says that nothing else is on it, with a mark in the row's string that keeps the
contact.

## Why

A downstream 12-bit SAR ADC met the contact's pad three times: in a NAND, in a
comparator's tail banks, and in a slow PMOS split in two. A pad of one contact
is under metal 1's least area (0.1444 um^2 on gf180mcuD, 0.083 um^2 on sky130A)
at the rows' usual enclosure on narrow fingers, which only sign-off DRC found,
and each block gave the node a stub wire on a track of its own. #228 answered
that: `finish` now refuses the small piece, and the rows grow the pad of a
contact that nothing takes (rows.md, "A row draws the pad of a source's or
drain's contact that nothing takes ..."). That removed the stub from the
diagram. It did not remove the contact, which still costs, as step 1 measured
([Step 1's results](#step-1s-results)):

- **Length of the row.** A contacted region between two gates is 520 nm long on
  gf180mcuD (`source_drain.shared_nm`), whose gates' heads never need more. On
  sky130A it is 280 nm or what two gate nets' centred heads need, whichever is
  more: 390 nm at the least length, 150 nm, and 340 nm at 200 nm. Without the
  contact, and with heads moved off their gates' centres where they would stand
  too near ([Gate heads](#gate-heads)), step 1 drew it at 260 nm on gf180mcuD
  and 210 nm on sky130A at the least length: 260 and 180 nm shorter a node. By
  the same arithmetic, untried, for an isolated pair whose heads are free to
  move, gf180mcuD saves 260 nm at any length, and sky130A 130 nm at 200 nm and
  70 nm from 330 nm on, where the heads no longer set the contacted length; a
  chain, a matched group or a contacted neighbour can take less
  ([Gate heads](#gate-heads)).
- **Room in metal 1.** The pad, grown or not, stands between its neighbours'
  pads, and a grown one can take the lane where a neighbour's via would stand.
  The downstream NAND drew 6.070 um tall without the contact, its gates unmoved,
  against 6.465 um with the grown pad, as the lowering had moved a via and
  spread the rows.
- **Junction.** The node's junction is about half a contacted one's: on
  gf180mcuD at 0.36 um, 0.0936 um^2 to 0.0468 um^2 a device, its perimeter 0.88
  to 0.62 um; on sky130A at 0.42 um, 0.0819 to 0.0441 um^2 and 0.81 to 0.63 um.
  By the geometry, the contact's and the pad's capacitance go with them; step 1
  didn't extract them apart.

What it buys in a cell depends on which row sets its width, and step 1 measured
it only where today's expansion let it draw. The downstream NAND with its NMOS
row shortened and each row's gates on a track of their own was 5.215 um wide
against 5.345 um contacted, and 2 um taller for the tracks; with its gate track
shared, as the shared via will let it be, it was refused, so its width there is
to be measured. The comparator's gain control was 37.855 um wide where it was
39.935, 5 % of its area, with its twelve bank nodes shortened and its decode's
node kept contacted; that drawing was rendered, not checked by LVS. All thirteen
shortened, with the decode's gate tracks split, it was 962.3 um^2 against 879.6
um^2 contacted.

The case that the user makes is another: a framework that draws a contact and a
pad where a layout needs none draws what an analog designer would not, and the
designers who review its GDS will read that before they read its area. On that
ground the user decided to build it (2026-12-06).

## What

**A region of diffusion that two transistors of the schematic share, whose net
is no port and has exactly those two terminals, a source or drain each, is drawn
without a contact, its straps or its pad, and as short as the PDK allows gates
on one diffusion: 260 nm on gf180mcuD, 210 nm on sky130A, or what the gates'
heads need where that is more.** Every other region is drawn as today.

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
string and the regions as planned. The decision reads no routing, so it is the
same in a diagram and in a script, and a wire added elsewhere doesn't change it.
(#228's growth of a contacted pad still reads the routing.)

A gate that another row shares, as a CMOS gate's two transistors share it, then
stands off its partner across the rows. Today the expansion refuses a wire that
takes the two straps where they stand too far off for one via and too near for
two; step 3 of shared_via_any_offset.md has one of the two joins reach the
other's via along the track, at any offset, with the diagram unchanged. This
proposal changes layouts only after that is built.

## Where the code stands

- **Sharing is already the default.** Two neighbours share diffusion where their
  facing ends meet on one net at one width, without a mark (`mos::shares`); `~`
  shares at two widths with a step, and `/` never.
- **A shared region's length is set twice.** `pitches` gives `shared_nm` or what
  the straps need, whichever is longer; `head_spacing` lengthens a region whose
  two gates are on different nets until their heads keep poly's space, each head
  centred on its gate (`overhang`). A row draws all its heads below its
  diffusion, in its own frame.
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
- **Two rows' gate straps on one wire share a via only when they nearly align.**
  The expansion refuses them in between (routing.md, "Two rows' contacts, or two
  rows' gate straps, that face each other on one wire share one via, ...");
  shared_via_any_offset.md's steps 2 (#254) and 3 replace that refusal by a
  reaching via for the pairs that its rule takes.
- **Internal nets were labelled on metal only.** Before step 3, the GDS writer
  labelled a net without a pin only where it had metal, once, on one of its
  shapes on the lowest metal that it is on, and left a net without metal
  unlabelled, as step 2's regions were; a port's net has its pins' labels
  (signoff.md, "Layouts name their nets with their schematic names, ..."). The
  extraction renames the nets of a pins-only extraction by location from a copy
  with every net labelled (`ledare/toolbox/extraction/named.rs`), and the names
  check fails a net that it can't name (signoff.md, "Extraction checks the
  labels against the schematic"). A node without metal had no metal shape to
  label, until step 3 labelled it on its diffusion.
- **The extraction takes diffusion's resistance out.** It reads a copy of the
  PDK's Magic tech file that gives diffusion a negligible sheet resistance, the
  diffusion's resistance being the models', by the squares that Ledare estimates
  (signoff.md, "The parasitic extraction reads a copy of a PDK's Magic tech
  file, ..." and the entry on a terminal's squares). Magic merges resistors
  under `minres`, 1 mΩ (signoff.md, "Extraction disables approximate resistor
  pruning and keeps small resistors"), but keeps a net's last resistor, and the
  grammar of its netlist refuses an R card under 1 mΩ
  (netlists_and_simulation.md); since #259 the extraction joins the two nodes of
  a resistor that Magic leaves under it
  ([LVS, parasitics and estimates](#lvs-parasitics-and-estimates)).
- **PL.3b is already checked.** gf180mcuD's package guideline deck checks the
  space between gates on straight and compound diffusion, 260 nm for 3.3 V
  devices (step G1 of proposals/done/pdk_rules.md); step 1's block's DRC test
  failed on it at 240 nm.
- **The estimate before layout doesn't share between devices.** The junction
  estimator gives a MOSFET's own fingers `shared_nm` between them and its ends
  `end_nm`; two single-finger MOSFETs in series get `end_nm` at both inner
  terminals (`ledare/toolbox/ngspice/compile/writer/spice_writer.rs`,
  `source_drain`).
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
   instance's pin on the net is a third thing to join, and needs metal; so is a
   tap row of the net anywhere in the placement's request, in any frame of a
   layout of frames side by side, a ring's among them, which the module holds
   nowhere where the net is no device's bulk, as an outer ring's.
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
8. No matched group of the module stands contacted unalike. Where the regions
   that rules 1 to 7 take, over the rows placed together, would leave some
   members' sources with a contact and others' without, or some members' drains,
   every such region that touches a member keeps its contact, a mirrored row's
   region with its image. Keeping one can leave another group unalike, as a
   region touches members of two, so the rule repeats until nothing changes; it
   only keeps contacts, so it ends. Nothing is refused, and a `.` on one
   member's region keeps its partners' too. The rows placed together are one
   placement's, a frame's in a layout of frames side by side, so a group split
   across frames, or across a subcell and its parent, keeps the contacts that
   touch its members. Step 2's matched series pair, whose node joins one
   member's drain and the other's source, keeps that node's contact; a group
   that rules 1 to 7 leave alike keeps its regions, as stacks matched member by
   member do, a stacked mirror's two branches, each branch's inner node without
   a contact, and a matched pair that shares its two drains. The rule keeps
   every region that touches an unalike group, which can keep more contacts than
   an alike layout needs, and a `.` on regions that it would take lets a
   designer choose another
   ([Matched devices and mirrored rows](#matched-devices-and-mirrored-rows)).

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

The descriptor gains two figures. Beside `source_drain.shared_nm`, the length of
a shared region without a contact: on gf180mcuD PL.3b's 260 nm for the 3.3 V
devices that the rows draw, not poly's least space of 240 nm, as the guideline
is "for low active sheet resistivity", silicide forming poorly in a narrow gap
between two gates' spacers, nothing read here gives how the resistance rises
below it, and the package's deck enforces it (step 1 drew 240 nm and its DRC
test failed on `PL.3b_LV`); on sky130A poly's space, 210 nm. A descriptor
without it draws every region contacted, as today. And, where the PDK publishes
one, the widest source or drain without a contact, which rule 7 reads: 5,700 nm
on sky130A, licon.12's, and none on gf180mcuD.

That second figure is today only in the sign-off tool's configuration
(`contact_coverage`'s `diffusion_without_contact_nm`), which placement never
receives; the placement's request carries the descriptor (`PlaceRequest.rules`).
A descriptor holds the answers that a program which draws reads, and a tool's
configuration the rest (pdks_and_tools.md, "A sign-off answer is in a file that
only its readers load, ..."), so the rows' copy is the descriptor's. The
sign-off configuration keeps its own, which its check reads with li.2's figure
beside it, and `signoff_tool_agreement_test`
(`ledare/toolbox/signoff/program/`), which already holds the tap distance and
the matched cuts alike in both, refuses a PDK whose published figure in the
descriptor and whose `diffusion_without_contact_nm` in its sign-off
configuration differ; it doesn't hold gf180mcuD's estimate, which the descriptor
doesn't state.

The region's length is the new figure, or what the heads beside it need where
that is more, as [Gate heads](#gate-heads) places them and measures them as
drawn, the larger rounded up to the drawing's grid, without `head_spacing`,
whose figure is a contacted region's: its two groups' heads centred, over
`shared_nm`, a matched device's length (`matched_dimensions`) or the straps'
need. The region has no contact, no strap and no terminal: the row lists none
for it, so `contacts(row, net)` has none of it to give, and #228's growth has no
pad to size. The rows carry the region's net with the region itself, as
`regions_diff` can no longer read it from a contact.

The decision is saved with the row. The cell records each transistor row's plan,
its groups and marks, and the source-to-tap check draws the row again from that
record and holds the drawing to the cell's, its diffusion and contacts exactly
(`ledare/signoff/cells/sources.rs`). The check draws both halves again and has
the block's module, so it could decide again; it reads the decision instead, so
that what it checks is what the rows drew, not a second run of the rule. The
record gains the regions drawn without a contact, and drawing again reads them
and places the heads from them by the rule of [Gate heads](#gate-heads), from
what it reads to draw the row again: the plan, the devices that it names, of the
cell's circuit, the descriptor, and the cell's records of the rows' figures kept
at the PDK's least and of the nets that keep single cuts (`least_rows`,
`single_cuts`); a record without them, every cell drawn before this, draws every
region contacted, as it was drawn.

### Gate heads

A gate's head, the poly that holds its gate contact, is wider than a gate at the
least length: 360 nm on a 280 nm gate on gf180mcuD, a contact and 70 nm each
side; 330 nm on a 150 nm gate on sky130A, 170 nm and 80 nm each end. The rows
draw one head for each run of neighbouring groups on one gate net, across their
gates, and give it the matched enclosure where any of its groups has it
(`mos_row`'s merged heads, `Head.matched`); a row's heads stand below its
diffusion in its own frame, and a row turned over is placed so in that frame and
reflected. `head_spacing` keeps two neighbouring heads poly's space apart with
each centred on its run of gates, and for a matched head their straps' drawn
space too, so a region between two gate nets' heads at the least length is at
least 320 nm on gf180mcuD and 390 nm on sky130A, whatever its own figure. Step 1
moved a head off its gate's centre, away from the region, and drew the regions
at the figures with DRC clean on both PDKs.

So where a row, or a mirrored row's half, has a region drawn without a contact,
the rows place its heads as one small problem over the row, in its upright
frame, left to right:

- **What may move.** Each head that the row draws may stand off the centre of
  its run of gates, on the grid, by no more than its overhang past that run on
  either side, so that it still covers its gates. A head drawn with the matched
  enclosure doesn't move: its straps and its members' surroundings are to stay
  alike. A head across a mirrored row's axis, drawn whole and symmetric, doesn't
  move.
- **What must hold.** Between every two neighbouring heads, across the region
  between them, poly's space, and where either is matched, each strap's drawn
  space, by the heads as placed: the region's length is at least those, as
  `head_spacing` asks of centred heads today, with each overhang as the placed
  head has it. A region with a contact keeps the length that the rows give it
  today, computed with centred heads, so a head moves into it only as far as
  that length still holds; a region without a contact is at least its figure. At
  a mirrored row's axis, where the halves' last heads are two, those spaces hold
  between the left half's last head and the right half's, as each is placed and
  the right one reflected, not between a head and its own image; a head joined
  across a shared axis is drawn whole and centred, as today, and doesn't move;
  and where diffusion ends on both sides of the axis, the halves keep the rows'
  `axis_clearance` as today.
- **What it chooses.** The placement that makes the regions without a contact
  shortest in sum; of placements as short, the one whose heads stand nearest
  their centres in sum; of those, the one whose heads, read left to right, stand
  nearest their centres first, a head left of centre before one right of it by
  as much.
- **A mirrored row** is one problem over both halves. Each half is drawn from
  its own devices today, and its heads may run unlike its image's, one head
  across two groups in one half and two heads in the other, where gate nets have
  no image (`ledare/layout/rows/building.rs`; `building_tests.rs`'s `heads`). So
  each half's heads are its own to place, in its own frame, and a region without
  a contact and its image take one length, the longer that either half's heads
  need, so that the mirrored diffusion stays alike. The sums count a region and
  its image once; the order reads the left half's heads, then the right half's
  in its own frame.

A row with no region drawn without a contact places every head centred, as
today. The problem is a chain of a few heads, each with a few dozen places on
the grid, which the rows solve exactly over the problem as modelled: a head
whose run spans a region whose image stands between two heads of the other half,
which so sets the region's length and the head's span, is held to the most that
it reaches at any length that the region could take, an envelope that is
conservative and can rule out a shorter placement, and is refused where its span
is shorter than its contacts need. Its arithmetic for two gate nets' heads, both
free to move, gives the figures, 260 nm on gf180mcuD and 210 nm on sky130A; for
the middle of a chain of three on three gate nets, whose head can't move away
from both regions, 280 nm and 300 nm, the outer heads moved; for two matched
gf180mcuD groups on two gate nets at 360 nm, 355 nm at the drawn space of their
straps, each matched pad 50 nm past its gates as drawn, which a block's
`least_spaces` of metal doesn't change for the rows' own metal (`head_spacing`'s
allowance of a grid step for a centred head of unknown place gave 370 nm).

### Gates that another row shares

A gate's head is where a wire joins its gate (`gate(row, net)`). Where a region
of one row loses its contact and moves its gates, a gate that a wire also joins
in another row stands off its partner across the track by as much. Today the
expansion refuses the pair where the two straps stand too far off for one via
and too near for two: step 1's NAND did, "they overlap by 140 nm". Step 3 of
shared_via_any_offset.md replaces that refusal, for the pairs that its rule
takes, by one via at one of the joins and the other's escape reaching it along
the track. Step 1's NAND is such a pair: its two straps face across a metal 2
track, the pin's column is a third stop of the wire beside them, and the
farthest apart that their vias could stand was 90 nm against the 520 nm that two
need. A head moved off its gate's centre moves its strap's window with it, which
that rule reads as it reads any window. The rule doesn't take every pair: a pair
it doesn't take is refused as today, and so is one whose vias' farthest places
are at or past what two need and that the lowering then can't draw, as
shared_via_any_offset.md's step 5 answers. The refusal names the regions without
a contact in the gate's row, and offers `.` on each of them, which draws the row
as today, its gates where they were, beside today's remedy, a track for each
row's gate straps.

### A wire that names the node

A join that names the net of such a region finds no contact of it among the
placed rows, and is refused where it is resolved: a diagram's at its wire, in
the expansion; a script's at its `contacts()` call. The refusal names the
region, its two transistors and the two ways out: drop the join, or write `.`
between the two to keep the contact. It names what asks for the contact as the
expansion knows it, the wire, the strap, the rail, the column, or a statement
that orders against the contact. One decision of the rows serves both, and a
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
  expansion finds no contact of it and refuses the join with the region's words,
  and says that the net is a port of the subcell, made by metal outside its cut,
  whose join at the cut finds no contact either. It names none of that metal:
  the part is an input of every step of the subcell's, so a parent's thing named
  in it would draw the subcell again on an edit of the parent's alone, and
  nothing on the parent's side runs after the subcell's chain fails (routing.md,
  "A part names nothing of the drawings outside its cut, ...").

A third way reaches the node with no join that asks for its contact: metal of
the net that joins nothing in the drawing. The paths that reach `finish` so are
those that the earlier checks let through: a subcell's pin of the net that
stands alone, which the subcell exports as its part's port and its parent joins
across the cut, so that nothing in the subcell's own drawing joins it. A pin of
the block's own on such a net is no such path: an export needs a port of the
module, and the rule takes no port's net (rule 1); nor is metal that no join
lists and no export names, which the front end refuses as floating, or a wire
whose piece meets no terminal and no export, which the lowering refuses. The
subcell's `finish` finds the net in pieces. Rather than find each such path,
`finish` catches them all: where its open names a net that the drawing's rows
draw without a contact, by the net that connectivity carries with the open, it
names the region, its two transistors and its row, says that no metal of the net
can reach the region, as it has no contact, and gives the two ways out: `.`
between the two, which keeps the contact, with the metal joined to that contact,
as a join of `contacts` on the row and the net does, as the `.` alone leaves the
pin joined to nothing; or the metal removed. Every other open keeps its words.
The refusals at the joins stay the first.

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
    x = "x" + "ab"[k]
    nmos("MNA%d" % k, "core", d = x, g = "a", s = "vss", b = "vss", size = p().n)
    nmos("MNB%d" % k, "core", d = "y", g = "b", s = x, b = "vss", size = p().n)
```

Each stack's node is `xa` or `xb`, as a net named `x` and a number as Magic
numbers its extracted devices (`x0`, `x1`, without a leading zero) is refused
(schematics.md, "A manufacturable module's net doesn't begin with a name that
the extraction gives a device").

The schematic, the simulation before layout, LVS and the layout then agree on
one circuit. The two circuits are alike only while the stacks are: with mismatch
between them the inner nodes differ, which a simulation of the split circuit
shows and one of the joined circuit doesn't.

### The node's name after extraction

Before step 3, a node without metal got no label from the GDS writer, which
labelled a net only on metal: Magic named it after a corner of it
(`a_n26_160#`), and the names check failed. Step 3's GDS writer labels such a
net on its diffusion, on the diffusion's drawing layer, gf180mcuD's COMP 22/0
and sky130A's diff 65/20, at a grid point strictly inside a grid-shrunk
rectangle of it and off the cell's poly (decisions/signoff.md, "A net without
metal is labelled on its diffusion, ..."). Step 1 found that Magic names the
node by it under both of each PDK's setups, LVS's and the extraction's, with DRC
and LVS unchanged, and that the names check passes, on the narrowest pairs,
whose extraction the grammar took
([LVS, parasitics and estimates](#lvs-parasitics-and-estimates)). The label
datatypes don't serve: gf180mcuD's COMP_Label 22/10 isn't read by Magic's cifin,
and with sky130A's 65/6 Magic made an unused node of the NMOS pair's net on
`mvpdif` and left both NMOS terminals on a node named after a corner, though it
named the PMOS pair's node. Whatever names the node must also, as step 3's tests
hold:

- name it by where it is, not by what it connects: two identical stacks side by
  side have the same named outer nets and gates, so connectivity alone can't
  tell their inner nodes apart; the renaming by location from the labelled copy
  does. The middle transistor of a chain of three has no port on its source or
  drain, so only labels name them, though its neighbours' gates tell its two
  inner nodes apart;
- rename the extracted netlist that simulation reads, not only satisfy the
  check, so that a bench's probe of the node resolves after layout;
- still refuse a node that the layout breaks, a region cut in two: one piece
  takes the label and the other keeps Magic's name of a corner, on which the
  names check finds a transistor, a net that the schematic hasn't (step 3 found
  that the renaming, `named_nets`, doesn't refuse it, as no two nets then take
  one name);
- name it inside a placed block as well as in the block that draws it, as a
  parent's extraction flattens its children.

Before the node had its name, the names check found the two transistors'
terminals on a net that the schematic doesn't have, the extraction recorded a
naming error, and the block's post-layout verification refused its extraction
before any bench ran (`ledare/layout/extracted.py`).

### LVS, parasitics and estimates

LVS needs nothing: step 1's pairs on both PDKs and widths matched, and so did
the downstream NAND and gain control with their regions shortened and their gate
tracks split, and the NAND at the contacted length.

The extraction refused most such nodes in step 1. A node with no metal is a
piece of diffusion between two devices' terminals, and Magic's resistance
extraction writes a resistor between them at the copy's 1 mΩ a square of
diffusion: in step 1's drawings 1.22 mΩ on gf180mcuD's narrowest pair and
exactly 1 mΩ on sky130A's, and under 1 mΩ on every wider drawing that it
extracted, where the grammar refused the netlist ("line 37 has a resistance
below 0.001 ohm ..."). That is a bug of main's, apart from this proposal: an
investigation reproduced it on main with the region contacted, from about 0.78
um of finger width on sky130A and 1.04 um on gf180mcuD. Magic's `ResScrunchNet`,
which merges resistors under `minres`, stops when a net has one resistor left,
whatever `minres` is, and Magic's reader of the extracted resistance records
adds 0.5 mΩ to each, which `ext2spice` writes: that is why narrower regions
pass. #259 fixed it apart from this proposal: the extraction joins the two nodes
of each resistor that Magic leaves under 1 mΩ, a pin keeping its name, and the
decisions that said no card falls under it are corrected (signoff.md,
"Extraction joins the two nodes of a resistor that Magic leaves under 1 mΩ").
#261 then dropped the reader's half milliohm, so extracted resistors are Magic's
own figures. This proposal's regions rely on #259.

After layout, the extraction reads the drawing. The region's squares are, with
no cut, half its length over the width for each terminal, where a contacted
region's are read to its cuts: step 1 measured 0.4235 to 0.3611 squares on
gf180mcuD and 0.2998 to 0.25 on sky130A at the narrowest fingers, 15 to 17 %
less. Its junction is as drawn, about half a contacted one's ([Why](#why)), and
the extracted `sa` and `sb`, which measure the contiguous run of active across
gates, shorten with it (0.805 to 0.625 um on sky130A and 1.24 to 0.98 um on
gf180mcuD at the far side of step 1's pairs).

Before layout, nothing changes. The estimator already gives two single-finger
MOSFETs in series an end region each at their inner terminals, not a shared one,
so the schematic's simulation already doesn't model the sharing that the rows
draw, contacted or not. The estimate's sharing between devices is
[left for later](#left-for-later).

### Matched devices and mirrored rows

A mirrored row's right half has the left's marks at the mirrored places, `.`
among them; its heads are placed with the left's as one problem
([Gate heads](#gate-heads)), each region without a contact the same length as
its image; and rule 6 keeps the two halves alike where their nets differ in what
qualifies.

A matched group's members may stand in uncontacted stacks, contacted alike
([The user's decisions](#the-users-decisions), 3), their heads centred
([Gate heads](#gate-heads)). The matching test already reads a source or drain
side with no cut as zero cuts and compares the cuts' places by role among a
group's members (`ledare/signoff/matching/matching_measures.rs`,
`contact_places` and `same_contact_positions`), so a group of which some
members' sources, or some members' drains, have a contact and others' don't
would fail it. The rows keep a matched group contacted alike (rule 8 of
[Which regions](#which-regions)): step 2's matched series pair, whose node joins
one member's drain and the other's source, keeps that node's contact, draws as
before the rule and passes, and two stacks matched member by member draw both
inner nodes without a contact, alike, and pass, which step 4a's tests show. Rule
8 restores every region that touches an unalike group, not the fewest that
matching needs: of two stacks of three matched member by member, `.` on both
shared drains leaves both sources without a contact and passes, where rule 8
alone keeps the sources' contacts too. After rule 8 no `.` can leave a group
unalike either, as the rule runs after the marks. The existing checks of where
the cuts stand stay.

Equal contacting removes one systematic difference between members. It doesn't
make their stress equal by itself: the gates stand nearer, each device's
diffusion is shorter, and the stress model reads that where the PDK has one
(sky130A's does), alike only where the members' surroundings of active are
alike, as the existing matching rules ask. The enclosure that a matched device's
contacts get (rows.md, "A matched device's contacts are enclosed by the PDK's
figure on every side") has no contact to enclose on that side.

### Sign-off

The rows hold PL.3b by the descriptor's figure, and gf180mcuD's guideline deck
checks it as today. The source's distance to its tap reads the row drawn again
from its record, which carries the regions without a contact
([How it is drawn](#how-it-is-drawn)).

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

1. **The experiments** (done, #258, [Step 1's results](#step-1s-results)).

2. **The figures, the drawing and the heads, in fixtures** (done, #265). The
   descriptor's two figures, and `signoff_tool_agreement_test` holding the
   published width alike; `mos_row` drawing a region without a contact where its
   options name it, its net carried with it, at its length as
   [How it is drawn](#how-it-is-drawn) says, its heads as
   [Gate heads](#gate-heads) says, with no terminal; the row's record carrying
   those regions, drawing again from a record reading them, so that the
   source-to-tap check holds such a row; and the contact coverage skipping them
   where its figure is Ledare's estimate. Only Ledare's test fixtures set the
   option, so no block's layout changes. Tests on both PDKs as #228's
   `untaken_check_test`: DRC, LVS and the sign-off checks, the source-to-tap
   check and the contact coverage among them, of a series pair, a chain of
   three, a mirrored pair and a matched pair, each at the least length and a
   longer one; and the heads' rule's cases one by one. Step 1's prototype
   (`step1/uncontacted-prototype`, not pushed) is a reading, not a base.

3. **The node's name, in fixtures** (done, #278). The GDS writer's label on the
   diffusion's drawing layer; the names check's and the renaming's tests, a
   probe of the node after layout, a region cut in two refused, and the same
   node inside a placed block. Its fixtures at wider fingers extract since #259
   ([above](#lvs-parasitics-and-estimates)).
   `//ledare/layout/stick/cases:uncontacted_names_test_<pdk>` holds them.

4. **The rule, the mark and the refusals** (done), after
   shared_via_any_offset.md's step 3 had merged (#266), in two parts (the user's
   split, 2026-12-07):

   - **4a, the rule, the mark and the refusals, no block's drawing changed**
     (done, #287). The rows decide by the rule above, of the block's module that
     the placement's request carries, a subcell's rows too, and the request's
     tap rows, every frame's (rows/uncontacted.rs), which replaced step 2's
     naming of the regions by Ledare's tests, and keep every matched group
     contacted alike (rule 8); `.` is read in a row's string, in a diagram and
     in a script, and recorded with the row's plan (`TransistorRow.marks`); a
     join on such a node, or a statement that orders against its contact, is
     refused where it is resolved, in a diagram and in a script, naming what
     asks for the contact, and a subcell's join on a port of its part says that
     the join at the cut of the metal outside it finds no contact either, naming
     nothing of the parent's, so that a parent's edit that leaves which nets
     cross the cut leaves the subcell's inputs as they were; an open at `finish`
     of such a node, metal of it that no join asks for, names the region and the
     `.`; the expansion's refusal of two rows' gate straps that no reach joins
     names the regions without a contact in their rows and offers `.` on each;
     the matched series pair keeps its node's contact and passes the matching
     test, as two stacks matched member by member, contacted alike without
     contacts, do, which its tests show. Every fixture whose rows held a region
     that the rule takes writes `.` there: #228's untaken pads' four diagrams
     and its script, and the sign-off hazards' speed-critical fanout; no block
     of this repository holds one, in the configurations that the `block_layout`
     targets build, each declared variant on each PDK, as parameters outside
     them can change fingers, widths or rows. The rule, the mark and the
     refusals are recorded in rows.md, the part's cut in routing.md.
   - **4b, the blocks redrawn** (nothing to do in this repository). Every block
     whose rows hold a region that qualifies is redrawn without its `.` and its
     stubs, its golden with it, and its stale sign-off declines with it, each
     listed with its change. 4a's census found no such block here, so none is
     redrawn; the blocks that hold such regions are downstream, and their
     projects' to redraw.

None of the steps changes the simulation pipeline (`ledare/toolbox/ngspice/`).
Step 2's figures change both PDKs' descriptors, which every block's layout
action, spec checks, LVS and extraction read, so they rerun once though nothing
drawn changes (proposals/framework_feedback.md, "An edit to a PDK's descriptor
reruns every block's layout checks"); step 2 goes to the merge train when no
other rerun of the same actions is queued or held there.

## Acceptance

- The downstream NAND, with its stub removed and nothing else written, and the
  gain control as redrawn with each branch's transistors side by side and no
  wire on any inner node (the third row of
  [What was measured](#what-was-measured)), draw with their gate tracks shared,
  pass DRC, LVS and the sign-off checks, the contact coverage among them,
  extract with a clean names check (no `naming_problem`), and a bench's probe of
  one of their inner nodes resolves after layout. The gain control is 37.855 um
  wide or less, as step 1 drew it; the NAND's height is measured against step
  1's 6.070 um.

  Met, on gf180mcuD, measured with #287 against the downstream project, with no
  change to that repository:

  - **The NAND**, its stub removed: 5.215 by 6.725 um, against 5.345 by 6.465 um
    with `.`. It passes DRC, LVS, the sign-off checks and the names check, and
    `DUT.x` probes after layout. It is 0.655 um taller than step 1's 6.070 um,
    which was drawn at the contacted length with its gates unmoved: each of `a`
    and `b` has its NMOS row's and its PMOS row's gate straps share one via, the
    PMOS strap's escape reaching the NMOS strap's via along the track, and the
    two reaching joins, `a`'s and `b`'s, overlap across the track, so the
    lowering puts them in two lanes ([Left for later](#left-for-later)).
  - **The gain control**, redrawn with each branch's transistors side by side:
    37.855 by 22.025 um, within the bound of 37.855 um, against 39.935 um wide
    contacted. It passes the same checks.

- Every block of this repository without a region that qualifies draws the same
  drawing, as its layout golden shows where it has one (a golden hashes the
  canonical drawing, its shapes sorted and its source's places left out), and
  the same GDS and cell, byte for byte, at the same build settings, against
  outputs built before the change.

  Met as the goldens show: by #287's census no block holds a region that the
  rule takes, and no block's golden changed in #265, #278 or #287.

- A block whose regions qualify and that is marked `.` on each draws the same
  shapes, pins and GDS as it does today. Its cell records the new marks with the
  row's plan (finishing_records.rs, `TransistorRow.marks`), and its golden
  hashes that record, so the golden's complete and metadata hashes change while
  its pin and shape hashes stay; the review of step 4's golden updates checks
  that the marks are all that differs.

  No block of this repository is one. The six fixtures that are, #228's untaken
  pads' four diagrams and its script, and the sign-off hazards' speed-critical
  fanout, were marked `.` in #287 and draw as before.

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
   - What a contact's absence does move is systematic: the gates stand nearer,
     so the diffusion's length and its stress change, and the contact's own
     stress beside the gate goes. A systematic shift cancels where every member
     is drawn alike, which is what the layout guides read here ask of every such
     effect; contacting alike is one part of that, the members' surroundings the
     rest.
   - Series stacks with their junctions shared are how those guides say to draw
     cascodes and stacked current sources, and a cascode with one merged
     diffusion is reported with less capacitance on its inner node and less
     area.

   The mark keeps a contact for a designer who wants one. The rows enforce it
   (2026-12-07): a matched group that the rule would draw contacted unalike
   keeps the contacts that touch its members (rule 8 of
   [Which regions](#which-regions)).

4. **No schematic construct for stacks side by side yet.** A script's loop
   writes them ([Folded devices](#folded-devices)); a drawn schematic draws
   each. A stack of its own kind in the schematic is a proposal of its own.

5. **Shortened, after the shared via.** Step 1 found that shortening the region
   stands a shared gate off its partner, which the expansion refuses; keeping
   the contacted length would give up the row's length and half the junction,
   and leave little but the pad. The user chose to build it shortened, with the
   heads moved, after shared_via_any_offset.md's step 3 makes the shared gates
   draw, a near-term dependency on another workstream's work.

## Open

Nothing. The mark's spelling, the last open question, is `.`, as #287 built it:
it reads as a contact and stands apart from the names as `~`, `/` and `|` do.

## Rejected

- **The matching check failing a matched group drawn contacted unalike, and
  offering `.`.** A plain schematic would draw a layout that fails sign-off by
  Ledare's own choice; rule 8 keeps such a group's contacts instead.
- **Failing it with matching's usual words.** The same, with the remedy
  unstated.
- **Keeping the contacted length**, the first answer to step 1: no gate moves,
  so no head and no shared gate is in question. It keeps the pad's gain, the
  NAND 6.070 um tall, but gives up the row's length and half the junction, and
  with them most of what the proposal is for.
- **Each row's gate straps on a track of its own** where a shortened region
  stands a shared gate off its partner, the expansion's present remedy: the NAND
  was 8.440 um tall, 2 um more.
- **Shortening before the shared via.** The expansion refuses every CMOS gate
  whose row shortens, as step 1's NAND and the gain control's decode were.
- **Reading the routing**, as #228's growth does: no contact where no wire names
  the node. The rows would be placed twice, and a wire added to probe a node
  would move gates.
- **Deciding in the diagram's front end.** It would decide before the rows are
  planned, without their fingers, turnings, images and dummies, and a script
  would need the same rule again; the rows' one decision serves both.
- **Splitting a folded device's node in the layout alone.** The layout would be
  two stacks where the schematic has one node. netgen has no reduction for it,
  and the simulation before layout would be of another circuit than the one
  drawn.
- **Naming the node by its two terminals.** Two identical stacks side by side
  have no connectivity that tells their inner nodes apart; and step 1 found a
  label on the diffusion's drawing layer read on both PDKs.
- **A label on the diffusion's label datatype.** gf180mcuD's isn't read by
  Magic's cifin, and sky130A's left the NMOS pair's node unnamed in step 1.
- **Poly's least space on gf180mcuD.** 20 nm more of length a node, against a
  guideline whose cost below it nothing models, and which the package's deck
  enforces.
- **Leaving it at #228.** The diagram is right already. But the contact and its
  pad are drawn on every series node, the pad's room in metal 1 is taken
  wherever a neighbour's via wants it, and the contact's length is paid in every
  row of stacks.

## Left for later

- **Gate heads on alternate sides.** Where two gates' heads stand on opposite
  sides of the row, they needn't keep poly's space from each other, and a chain
  of three's middle region could shrink to the figure too. The rows draw every
  head of a row below its diffusion, in the row's own frame, today.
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
- **Two reaching joins that overlap across a track.** They take two lanes: in
  the downstream NAND, each of `a` and `b` has its two rows' gate straps share
  one via, by a reaching join along the track, and the two reaching joins
  overlap across the track, so the lowering puts them in a lane each, and the
  NAND stands 6.725 um tall, not step 1's 6.070 um ([Acceptance](#acceptance)).
  This was passed to the workstream of
  [shared_via_any_offset.md](../shared_via_any_offset.md) as a possible
  improvement; its measuring case is this proposal's NAND,
  `ledare/layout/stick/cases/uncontacted_nand.stk`.

## Step 1's results

Done on 2026-12-06 with a prototype of the rows, not hand-edited GDS, on main
`3733461ca` with this proposal's first draft. The prototype drew a region as
bare diffusion where its net was no port, had exactly two terminals, each a
MOSFET's source or drain, read from `PlaceRequest.circuit`, and stood in no
other region of the row, between two unmatched groups of one width with no
dummy: a subset of rule 3 to 6, without rule 7. It drew it shortened (260 nm on
gf180mcuD, 210 nm on sky130A, a head on another gate net moved off its centre,
away from the region, where centred heads would stand nearer than poly's space)
or at the contacted length; the GDS writer labelled a net without metal on its
diffusion; `.` kept a contact. A test block of an NMOS pair and a PMOS pair, at
each PDK's narrowest contactable fingers (0.36 um on gf180mcuD, 0.42 um on
sky130A) and at 1 um, at the least length, ran through its `_layout`, `_lvs`,
`_extraction`, `_signoff` and `_render` targets. Its contacted drawings, the
same code with the figure 0, are main's. It drew no chain of three, mirrored
pair or matched group.

- **DRC.** No rule violation on either PDK at either width. gf180mcuD's
  guideline deck found 80 and 82 guideline findings on the shortened pairs, of
  kinds that it finds on gf180mcuD blocks generally (the downstream NAND has
  105), and the DRC test passed; at 240 nm, `PL.3b_LV` was among them,
  undeclined, and failed the test. sky130A's found none.
- **LVS.** Matched: both pairs on both PDKs at both widths; the downstream NAND
  and gain control with their regions shortened and their gate tracks split; and
  the NAND at the contacted length. The gain control with its decode's node
  marked `.`, and the contacted baselines, were rendered, not checked by LVS.
  Magic extracts two transistors on one inner node, at the right W and L.
- **The name.** As [above](#the-nodes-name-after-extraction).
- **The extraction.** As [above](#lvs-parasitics-and-estimates).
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

The NAND at the contacted length was drawn and checked by LVS and its render;
its extraction wasn't run. The variants with split tracks were extracted, and
refused by the grammar.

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
