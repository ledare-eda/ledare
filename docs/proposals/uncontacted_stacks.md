<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a series node drawn without a contact

Status: proposed on 2026-12-06, and to be built, as the user decided
([The user's decisions](#the-users-decisions)). Nothing of it is built yet. Its
figures are of main `3b05805b4`, the commit that merged #228, from a downstream
project's blocks drawn by hand against it
([What was measured](#what-was-measured)); what an uncontacted node would save
is arithmetic from the descriptors, not a drawing.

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
is under metal 1's least area at the rows' usual enclosure on narrow fingers,
which only sign-off DRC found, and each block gave the node a stub wire on a
track of its own. #228 answered that: `finish` now refuses the small piece, and
the rows grow the pad of a contact that nothing takes (rows.md, "A row draws the
pad of a source's or drain's contact that nothing takes ..."). That removed the
stub from the diagram. It did not remove the contact, which still costs three
things:

- **Length of the row.** A contacted region between two gates is 520 nm long on
  gf180mcuD and 280 nm on sky130A (`source_drain.shared_nm`). Poly's space is
  240 and 210 nm, and GF180MCU's guideline for gates on one diffusion, PL.3b, is
  260 nm. So a node without a contact is 260 nm shorter on gf180mcuD and 70 nm
  on sky130A.
- **Room in metal 1.** The pad, grown or not, stands between its neighbours'
  pads, and a grown one can take the lane where a neighbour's via would stand.
  The downstream NAND is 0.395 um taller with the grown pad than with the bare
  one that failed DRC, as the lowering moved a via and spread the rows.
- **Junction.** The node carries the junction of 520 nm of diffusion where 260
  would do, and a contact's and a pad's capacitance.

What it buys is modest on the two blocks measured, and most of what those blocks
had to gain they gain from #228 and from a fixed extraction, with nothing of
this proposal ([below](#what-was-measured)):

- On the NAND the stub track cost 1.12 um of height over the bare pad and the
  grown pad costs 0.395 um, of 6.35 um. No contact should cost none. The cell
  gets no narrower: its PMOS row has no series node and sets the width.
- On the comparator's gain control, two rows of series branches with twelve
  inner nodes, the block as written is 988.7 um^2. With its stubs and its breaks
  of diffusion removed, on main as it is, it is 879.6 um^2, 11 % less. No
  contact on the twelve nodes would shorten its longer row by 2.08 um more, 5 %
  of the cell's width, if that row still sets it.

So the case in figures is the junction and the room in metal 1 on every series
node, and 5 to 6 % of area on blocks of stacks, against six steps through the
rows, the names check, the estimates and sign-off.

The case that the user makes is another: a framework that draws a contact and a
pad where a layout needs none draws what an analog designer would not, and the
designers who review its GDS will read that before they read its area. On that
ground the user decided to build it (2026-12-06).

## What

**A node of the schematic that is no port and has exactly two terminals, a
source or drain each, of two transistors that stand side by side in one row with
their facing ends on it at one width, is drawn as the diffusion between their
gates alone: no contact, no strap, no metal.** The gates stand apart by the
PDK's figure for gates on one diffusion without a contact. Every other region is
drawn as today.

```python
nmos := row("MNA MNB", sd = "down"),      # x between them: no contact
nmos := row("MNA . MNB", sd = "down"),    # the mark keeps x's contact
```

The mark `.` between two neighbours states that their shared region has a
contact, as `~` states that they share and `/` that they don't (rows.md, "A mark
between two neighbours in a row's string states their diffusion ..."). It is
needed only where a region that qualifies is to keep its contact: to route the
node after all, or to hold a layout to what it was.

The rule reads the schematic and the row's string and nothing else. It does not
read the routing, so the rows know it when they are first placed, in a diagram
and in a script alike, and a wire added elsewhere moves no gate.

## Where the code stands

- **Sharing is already the default.** Two neighbours share diffusion where their
  facing ends meet on one net at one width, without a mark (`mos::shares`); `~`
  shares at two widths with a step, and `/` never.
- **The rows have the schematic.** The placement's request carries the layout's
  module (`PlaceRequest.circuit`), so the rows can count a net's terminals and
  see its ports.
- **Every shared region is contacted.** `mos_row` draws a column of contacts in
  each region and the straps over it up to metal 1 (`strap_stack`), and each is
  a terminal of the row, which the routing's joins name (`contacts(row, net)`).
- **Every net is labelled on metal.** The GDS writer labels each net once, on
  one of its shapes on the lowest metal that it is on, and the extraction's
  names check fails a net without a label (signoff.md, "Layouts label every net
  with its schematic name" and "Extraction checks the labels against the
  schematic"). A node without metal has no such shape.
- **The extraction already knows an uncontacted region.** Ledare's estimate of a
  terminal's squares of diffusion gives a shared region between two gates,
  uncontacted, half to each (signoff.md, "... half the distance to the next gate
  beside the piece, over the width, where it comes first, as in a series
  stack").
- **The guideline is recorded and unchecked.** PL.3b is in gf180mcuD's rules
  index with its check not yet built (step G1 of proposals/done/pdk_rules.md),
  because the rows' 520 nm holds it with room to spare.
- **netgen compares the circuit as drawn.** Its reference describes merging
  transistors in parallel only; it has no reduction of series transistors and
  none of parallel stacks whose inner nodes are apart.

## The design

### Which nodes

A region of diffusion between two gates is drawn without a contact where all of
these hold:

1. Its net is not a port of the layout's module.
2. The module has exactly two terminals on the net, and each is the source or
   the drain of a MOSFET. A gate, a bulk, a passive's end, a diode or an
   instance's pin on the net is a third thing to join, and needs metal.
3. The net stands in one region of the layout's rows: the two terminals are the
   facing ends of two neighbours in one half of one row, or of a row's two
   halves at its axis, which share diffusion at one width as the rows already
   decide it.
4. No `.` stands between the two neighbours.

Three or more transistors in series are a chain of such nodes, and each is
judged on its own. A `/` or a `~` between the neighbours keeps today's drawing:
a `/` shares nothing, and a step between two widths is a geometry of its own
([Left for later](#left-for-later)).

### How it is drawn

The descriptor gains one figure beside `source_drain.shared_nm`: the length of a
shared region without a contact. On gf180mcuD it is PL.3b's 260 nm for the 3.3 V
devices that the rows draw, not poly's least space of 240 nm: the guideline is
"for low active sheet resistivity", silicide forming poorly in a narrow gap
between two gates' spacers, and nothing read here gives how the resistance rises
below it. On sky130A it is poly's space, 210 nm. A descriptor without the figure
draws every region contacted, as today.

The region has no terminal: the row lists none for it, so `contacts(row, net)`
has nothing to give, and #228's growth has no pad to size.

### A wire that names the node

A join that names the net of such a region is refused where it is written, in a
diagram at the wire and in a script at the call, with the region, the two
transistors, and the two ways out: drop the wire, or write `.` between the two
to keep the contact. The front end can say this before the rows are placed, as
it has the module and the row's string.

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
corner, and the names check fails. Two ways to name it, to be settled by step
1's experiment:

- **A label on the diffusion**, if both PDKs' Magic setups read a text on the
  diffusion's layer as a net's name and their decks pass it. It keeps the name
  in the GDS and in LVS's netlists, as the metal's labels do.
- **A name from the node's two terminals**, where the names check finds an
  unlabelled net between the terminals of two extracted transistors that it has
  already matched to the schematic's by their other nets. It is a rule of the
  check's own, narrower than the renaming from netgen's matching that signoff.md
  rejected, and LVS's netlists keep Magic's name for the node.

Until the node has its name, a bench that probes it after layout is refused as
any probe of a net that isn't there.

### LVS, parasitics and estimates

LVS needs nothing: the extracted circuit has the same devices on the same nets.

The extraction's estimate of the diffusion's squares already splits an
uncontacted region between its two gates. The junction's area and perimeter
shrink with the region, which Magic extracts as drawn. What estimates the
junctions and the diffusion's stress before layout reads the rows' figures
(proposals/done/estimates.md and diffusion_stress.md), and has to read the new
length where a region has no contact, so that the schematic's simulation and the
extraction agree as they do today.

In a series stack the contact carries no current: it is a tap on the node. So
leaving it out lowers the resistance between the two channels, as the path
through the diffusion is half as long on gf180mcuD: 0.43 squares against 0.87 at
0.6 um of width, 3 ohms against 6 at the models' 7 ohms a square.

### Matched devices and mirrored rows

A mirrored row's right half has the left's marks at the mirrored places already,
and a `.` is a mark like the others, so a pair's two halves are drawn alike or
refused.

A matched group's members may stand in uncontacted stacks, contacted alike
([The user's decisions](#the-users-decisions), 3): the matching test refuses a
group of which some members' sources, or some members' drains, have a contact
and others' don't, naming the members and the mark that would make them alike.
What moves is known: the gates stand nearer each other, so each device's
diffusion is shorter, which the stress model reads where the PDK has one
(sky130A's does), and the enclosure that a matched device's contacts get
(rows.md, "A matched device's contacts are enclosed by the PDK's figure on every
side") has no contact to enclose on that side.

### Sign-off

G1, the check of PL.3b's space between gates on one diffusion, becomes a check
that can fail, and is built with this: the rows hold it by the descriptor's
figure, and the check reads the drawn cell.

The source's distance to its tap, the butted taps' guideline and the latch-up
checks read what they read today.

## Steps

1. **The experiments, by hand, before any code.** A series pair drawn with its
   gates at the new figure and no contact, on both PDKs: the decks pass it,
   Magic extracts two transistors on one inner node, netgen matches it. A text
   on the diffusion's layer: whether Magic names the node by it on each PDK. The
   downstream NAND and gain control redrawn by the same hand edit, for the sizes
   that this proposal's arithmetic claims.
2. **The figure and the drawing.** The descriptor's figure, and `mos_row`
   drawing a region without a contact where its options ask it, with no terminal
   for it. No layout asks yet, so nothing changes. Tests on both PDKs as #228's
   `untaken_check_test`: DRC and LVS of a series pair, a chain of three, and a
   mirrored pair.
3. **The node's name**, by step 1's answer, and the names check's tests.
4. **The rule and the mark.** The rows decide by the schematic and the string;
   the front end and the script host refuse a join on such a node. This is the
   step that changes layouts: every block whose rows hold a node that qualifies
   is redrawn or marked, its golden with it, and each is listed with its change.
   The matching test's rule that a matched group is contacted alike lands with
   it.
5. **The estimates before layout** read the new length.
6. **G1's check.**

## Acceptance

- The downstream NAND and gain control, their stubs removed and nothing else
  written, pass DRC, LVS and extraction, and their sizes are measured against
  this proposal's arithmetic.
- No layout of a block without a node that qualifies changes by a byte.
- A block whose node qualifies and that is marked `.` draws as it does today.

## The user's decisions

On 2026-12-06:

1. **Build it.** The case is how the drawings read: a framework that draws a
   contact and a pad where a layout needs none draws what an analog designer
   reviewing its GDS would not ([Why](#why)). Step 1's experiments come first.

2. **By default, with `.` to keep the contact.** The rule needs only the
   schematic and the row's string, as two neighbours on one net already share
   diffusion unasked, and it is what the downstream designer expected three
   times. It changes layouts that say nothing; step 4 lists each.

3. **Matched devices are allowed, contacted alike.** The matching test gains a
   rule that the members of a matched group are contacted alike: each member's
   source, and each member's drain, either all with a contact or all without.
   The user has no analog designer to ask, so this rests on the reading below,
   not on a designer's review or on measured matching:

   - A contact on a node of two terminals carries no current, so neither its
     resistance nor that resistance's spread is in the path. What is in the path
     is the diffusion between the gates, 3 to 5 ohms at these widths against a
     channel of kilohms.
   - Random mismatch is of the channels, their thresholds and their gains, by
     their area (Pelgrom's law, which the work on series and parallel
     associations of unit transistors for mirrors builds on), and a contact
     beside a channel isn't in it.
   - What a contact's absence does move is systematic: the gates stand nearer,
     so the diffusion's length and its stress change, and the contact's own
     stress beside the gate goes. A systematic shift cancels where every member
     is drawn alike, which is what the layout guides read here ask of every such
     effect, and what the rule holds.
   - Series stacks with their junctions shared are how those guides say to draw
     cascodes and stacked current sources, and a cascode with one merged
     diffusion is reported with less capacitance on its inner node and less
     area.

   The mark keeps a contact for a designer who wants one.

4. **No schematic construct for stacks side by side yet.** A script's loop
   writes them ([Folded devices](#folded-devices)); a drawn schematic draws
   each. A stack of its own kind in the schematic is a proposal of its own.

## Open

- **The mark's spelling.** `.` reads as a contact and stands apart from the
  names as `~`, `/` and `|` do.

## Rejected

- **Reading the routing**, as #228's growth does: no contact where no wire names
  the node. The rows would be placed twice, and the second time every gate after
  the node moves, where the growth keeps the row's extent; and a wire added to
  probe a node would move the row.
- **Splitting a folded device's node in the layout alone.** The layout would be
  two stacks where the schematic has one node. netgen has no reduction for it,
  and the simulation before layout would be of another circuit than the one
  drawn.
- **Poly's least space on gf180mcuD.** 20 nm more of length a node, against a
  guideline whose cost below it nothing models.
- **Leaving it at #228.** The diagram is right already, and the NAND's cost is
  0.395 um. But the contact's length is paid in every row of stacks, and the
  grown pad's room in metal 1 wherever a neighbour's via wants it.

## Left for later

- **A step between two widths without a contact.** Today's step is built around
  the wider device's end region with its contacts. Without them it is a new
  geometry with poly's space to a diffusion's corner to hold on both PDKs. Two
  neighbours of two widths keep their contact.
- **A stack of one gate as one long device.** Several short transistors in
  series on one gate make a long channel; whether the schematic may show one
  device where the layout draws several is a question of LVS, not of contacts.

## What was measured

All on gf180mcuD, the downstream project's blocks drawn against Ledare at #228's
head, whose tree main's `3b05805b4` has.

**The NAND** (`blocks/logic/nand2`, 0.6 um NMOS in series, 1.2 um PMOS in
parallel). Heights from the two renders' scale bars, to about 0.01 um; the bare
pad's from #228's own measurement of the row's gap:

| Node `x` drawn with | Cell height |
| -- | -- |
| a stub wire on a track of its own | 7.07 um |
| the pad grown (#228) | 6.35 um |
| the bare pad, which fails M1.3 | 5.95 um |

**The gain control** (`blocks/comparator/gain_control`): eight branches of a
clocked PMOS and one or two switches in series, twelve inner nodes in two rows,
and a thirteenth in its decode's NAND, their fingers 0.36 to 0.92 um wide. The
cell's box from its GDS; each drawing passes DRC and LVS but the last, which is
arithmetic:

| The block | Box | Area |
| -- | -- | -- |
| As written: a stub or a join on every inner node, and a `/` between the 0.36 um devices | 42.495 by 23.265 um | 988.7 um^2 |
| The stubs removed from the six inner nodes that stand in one region; their pads grow where they are under the area | 42.820 by 22.025 um | 943.1 um^2 |
| Each branch's transistors side by side, no `/` inside a branch, no wire on any inner node; the thirteen pads grow where they are under the area | 39.935 by 22.025 um | 879.6 um^2 |
| The same without contacts on the inner nodes, if the longer row, of eight, sets the width | 37.86 by 22.025 um | 834 um^2 |

The block's `/` between its 0.36 um devices worked around an extraction that
refused a shared region under 0.1 um^2, which #146 fixed; with them, seven of
its inner nodes stood in two regions each, joined by wires that connectivity
needs, so only six of its thirteen stubs were for the pad's area. The sign-off
test of the two redrawn blocks fails on two listed exceptions that no longer
apply (`butted_taps`, MPI0 and MS8) and on nothing else; whether those went
stale by the redrawing or by the newer Ledare wasn't looked at. The last row
takes 260 nm for each of the longer row's eight inner nodes off the width and
assumes nothing else moves.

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
