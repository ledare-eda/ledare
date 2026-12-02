<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a parent routes over a block's fill, which gives way under its wires

Status: done. Steps 1, 2 and 3 are built. A parent routes over a block on `m1`
to `m5`, the block's fill giving way under its metal in the parent's layout, and
no block leaves a layer open: every block has its fill and its marks on every
layer that the PDK fills. Step 3 was built on 2026-12-02, with its decisions in
layout_library.md ("A block carries its own fill, and a parent routes over a
block on `m1` to `m5`, ..." and "A block states where the foundry's fill is kept
out, ..."), routing.md, signoff.md ("A block's fill is extracted as floating
metal, ...") and blocks.md ("A block's layout is its stick diagram or its
procedural layout, ...", the inverter's and the buffer's entries); the inverter
and its variant `inverter_x3` gained their marks on `m3` and `m4`, and the
buffer and the inverter were requalified (their READMEs). With no block exempt
from the hold of a MIM capacitor's bottom plate's metal that step 2's review
added, the passives fixture's `two_rc`, `rc_and_r` and `crossed` then ran their
ports' tracks on `m5` on gf180mcuD. That is history: an exact check of MIMTM.11
on the merged bottom plates replaced the hold afterwards, and returned their
tracks to `m4` (layout_library.md, "A layout's merged bottom plates hold no more
top plate than its PDK's rule allows, ...").

Proposed on 2026-12-01, from a design discussion with the user, whose decisions
are recorded in [The user's decisions](#the-users-decisions).
[What was measured](#what-was-measured) reports a probe in scratch code at main
`2861ec034`, which isn't kept; the rest is from reading the code. Revised the
same day after an independent review, which changed the rule for nested blocks,
the layers that a parent crosses on, how the fill action builds the generator's
input, the checks, and what the lowering carries over. Step 1, the fill program
prunes, landed on 2026-12-02, with its decisions in layout_library.md ("A placed
block's fill gives way to the metal that its placers draw over it, ...", "What
the fill writes is one hierarchy of fill cells, ...", "A pruned fill cell is
named after the squares that it holds, ..." and "A layout's fill action writes
what it removed of each placement's fill, ...") and signoff.md ("The extraction
refuses a fill square that touches or overlaps a drawn shape of the conductor
that it reads the square as"). It settled [Open questions](#open-questions), 3.
No existing layout's flat polygons changed: no parent draws metal near a square
of its blocks today, so step 1 removed no square. Step 2, the rules relax, was
built on 2026-12-02, with its decisions in layout_library.md ("A block carries
its own fill, and a parent routes over a block on `m1` to `m5`, ..."),
routing.md ("A row of cells' cells' own shapes on `m1` to `m5` are objects of
their layer and their net, ..." and "A cell's shape keeps from the routing of
its own net what the decks ask whatever the nets, ...") and signoff.md ("A
parent's sign-off lists each placement of a block whose fill gave way to its
metal, ..."). It settled [Open questions](#open-questions), 1 and 2; its fixture
is `ledare/tests/passives_fixture/crossed.stk`.

## What

A block keeps its own fill, as today. A parent may draw metal over a block on
any of `m1` to `m5`. Where it does, the block's fill squares near the parent's
shapes are left out of the parent's layout, for that placement alone.

- **The block states nothing.** `leave_open` goes, with the rule that a block
  leaves open only what its own blocks leave open.
- **The parent states nothing either.** Its drawing is the statement. Its
  results say how many of its blocks' squares it removed.
- **The block's own layout keeps its whole fill.** Its GDS, its extraction and
  its qualification are with its fill and its marks on every layer. Only a block
  that left a layer open changes: the inverter gains its marks there.
- **The squares that stay are squares that the block was qualified with.** A
  parent's layout never holds a square in a block that the block's own layout
  doesn't hold.

## Why

- **A block must foresee its parents.** Today a parent routes through a block's
  interior only on the layers that the block leaves open; on a layer that the
  block fills, a parent's shape stands over it only within the ring at its edge
  that its fill keeps clear, on its own metal and pins, or as a strip that
  widens a line over a pin. And the block leaves a layer open for good: no
  squares and no mark there, in every use. The inverter leaves `m3` and `m4`
  open because the buffer runs its supplies over it. A block that no parent has
  asked yet leaves nothing open, and its first parent that wants to cross it has
  to change it and requalify it.
- **An open layer is open everywhere.** A block that leaves `m4` open for one
  wire of one parent has no fill on `m4` at all, under that wire or far from it,
  in that parent or any other.
- **It cascades.** A block leaves open only what every block that it places
  leaves open, so the statement spreads down a hierarchy.
- **The alternative that was first considered breaks more.** Filling only when a
  block is exported as a top-level IP block would give two kinds of GDS, one for
  use and one for hierarchy, and a block's own extraction and specs would run
  without the fill that ships ([Not chosen](#not-chosen)).

## Scope

In scope: how a parent's fill action fills the blocks that it places, what
`finish` and the lowering hold of a parent's shapes over a block, what the
results say, and the removal of `leave_open`.

Out of scope:

- **A block that forbids routing over it.** No block needs it today; see
  [Left for later](#left-for-later).
- **Density.** Neither PDK's density deck runs today, and this adds none.
- **Fill at chip level.** A chip's fill still keeps off a block by its marks.
- **The PDK's package naming its fill tool.** The proposal "a PDK is a package
  of its own" (commit e212d2fc9) takes its fill tool's interface from what this
  builds.

## Where the code stands

- **The fill action** (`ledare/layout/fill/fill.rs`) reads a layout's drawn GDS
  and fills every block in it bottom up, then the top cell around them. Each
  cell's squares and marks go in a structure `<cell>_fill`, placed inside that
  cell's own structure, so every placement of a cell shares one fill.
- **A parent recomputes its blocks' fill** from the drawn GDS; it doesn't read
  the blocks' filled GDS. The generator runs on one cell at a time, and already
  takes extra shapes to stand beside the cell (`Run::generated`'s `extra`),
  which a mirrored block's fill uses for its images.
- **The generator's input for a cell** is the cell and every cell that it places
  (`alone`), with the fill and the marks that the action installed in them
  bottom up. So a block's run sees its blocks' squares and marks, among them
  GF180MCU's `COMP_BLK` and `Poly2_BLK`, which are stripped from every cell but
  the top's once every run is done.
- **Two kinds of fill layer.** The extraction reads the metals' fill, and on
  sky130A `li`'s and poly's, as conductors (`FillLayer.extracted_as`). It leaves
  out the dummy diffusion on both PDKs and GF180MCU's dummy poly2, which stands
  on its dummy COMP (DPF.1); the generator keeps those two from the wells'
  boundaries by different distances.
- **`leave_open`** is named in 29 source files under `ledare` besides tests:
  both front ends, the expansion, `cell.proto`, the drawing program, the rows'
  placement, the fill, `finish`, the golden, the views and the sign-off.
- **Three layouts state it:** the inverter (`m3`, `m4`), and two fixtures in
  `framework_tests/private`, `current_dac_bits.stk.star` (`m4`) and
  `folded_cascode_cut.stk` (`m4`, `m5`).
- **Two blocks place blocks:** the buffer (two inverters of different sizes) and
  the DAC comparator (a StrongARM, and the CDAC twice, once mirrored).
- **`finish`** refuses a parent's shape over a block on a layer that the block
  fills (`fill_exclusion::over_reserved`): inside the block's box, beyond the
  ring at its edge that its fill keeps clear, and beyond the block's own shapes
  and pins on that layer, but for the strip, tens of nm, by which a parent's
  line is widened over a block's pin. It also refuses two blocks whose boxes
  overlap, a parent's `exclude_fill` area that reaches into a block beyond the
  areas that the block states and the strips at its edge (`reaching_fill`), and
  a block that leaves open a layer that one of its blocks fills
  (`open_over_blocks`).
- **The lowering** asks whether a cell fills a layer in four places:
  - *The reservation.* It holds its routing off each cell of a row of cells on
    the layers that the cell doesn't leave open, beyond the ring that the cell's
    fill keeps clear, but on the row's pins.
  - *A cell's shapes as objects.* On a layer that a cell leaves open, and on the
    layers that are never filled, it reads the cell's own shapes instead, each
    an object of its layer and net with its space
    ([layout.md, Rows of cells](../../layout.md#rows-of-cells)). Such an object
    stands also for the routing layers that the decks can't tell from its own or
    that ask more space of it, as a sky130A top plate asks via3 0.4 µm
    (`open_also`).
  - *A row's own tracks.* A track written `above` or `below` a row of cells is
    ordered against the row's bound on a layer that a cell of the row fills,
    which keeps it on its side of the row. On a layer that every cell leaves
    open it takes no such order and passes over the row, as the buffer's `m4`
    tracks pass over its stages.
  - *Matched gates.* The keep-off of other nets' routing from a placed block's
    matched gates leaves out a footprint on a layer that the block fills, as the
    reservation holds it off already (`Gate.filled`).
- **The extraction** moves the fill that it reads as a conductor onto its
  layer's drawn datatype, and takes every floating node out of the netlist. Its
  header and the Spec line say how many nodes, a count of nodes and not of
  polygons, and which layers the block leaves open. It refuses a GDS with more
  than one top cell.
- **GF180MCU's deck** checks dummy metal against circuit metal of its own layer
  alone (DM1.3 to DM5.3, 2 µm of separation). It doesn't report a square that
  circuit metal contains (the DRC package's `test_dm3_containment_gap`), and its
  rules to the metal above and below (DM.4 to DM.7) aren't coded.

## What was measured

Two probes, both on both PDKs.

**The buffer through its own tests, its inverters marked on every layer.** The
fill program was changed so that a placed block leaves no layer open, which
draws the inverters' marks on `m3` and `m4` under the buffer's wires. All 40 of
the buffer's layout tests passed on both PDKs: DRC, LVS, the post-layout spec,
sign-off and the rest. The inverters are too small to hold a metal square, so
this tests the marks and nothing of the pruning.

**A parent's wires over a block that has squares.** The specimens were the
current DAC on both PDKs and the low-offset OTA on sky130A, whose fill is
mirrored. None of them draws on `m4` or `m5`. A parent drawn in scratch code
placed the block and drew one `m4` wire across it and one `m5` wire down it. The
block's fill as built was compared with the generator's fill of the block with
the wires drawn into its cell, clipped to its box, and with the built fill less
the squares within the generator's own distance of a wire.

| Specimen | Metal squares as built | Kept by distance | Generator with the wires in view |
| -- | -- | -- | -- |
| Current DAC, gf180mcuD | 375 | 278 | the same 278 |
| Current DAC, sky130A | 247 | 152 | those 152 and 14 others |
| Low-offset OTA, sky130A | 404 | 240 | those 240 and 42 others |

The distance is 2 µm on gf180mcuD and 3 µm on sky130A, measured along each axis,
from the wire's metal and the metals directly above and below it. For the
mirrored block, a wire's image across the axis counts as a wire.

- **Removing by distance and intersecting with the generator's fill gave the
  same squares** on all three.
- **With the wires in view, SkyWater's style placed squares that the block's own
  fill doesn't have,** 14 and 42 of them. GF180MCU's scripts placed none.
- **A mirrored block loses a square's image with it.** The fill program does
  that itself when the wires are in the cell.
- **GF180MCU's deck reported the squares near a wire on the wire's own metal.**
  With the fill as built it reported 33 violations of DM4.3 and DM5.3, dummy
  metal to circuit metal; pruned, none, as for the block alone. Pruned on the
  wire's own metal only, it reported none either: it checks no other metal.
- **SKY130's decks don't.** They reported nothing, with a wire drawn straight
  through fill squares too. The foundry deck reads the poly fill and no metal
  fill; the package's own deck reads no fill.
- **The extraction ran on the pruned layouts.** The floating nodes that it took
  out were as many as the kept squares that it reads as conductors and the two
  wires, which joined nothing. That is a count of nodes, and identifies no
  square. With the fill as built, the squares that touch a wire joined its net
  without complaint.

Not measured: a parent's wire on a net of its own over squares, through LVS and
the post-layout spec, as the probe's wires joined nothing; two placements of one
block with different wires over them; a mirrored block on gf180mcuD; a wire on a
layer that the block draws on; density.

## The design

### The rule

**A placed block's fill is the fill that it has in its placer's own layout, less
the squares that the generator leaves out when it sees what every cell above it
draws over it.** A parent crosses a block on the metals that wires are drawn on,
`m1` to `m5`, and those are the shapes that the rule reads. For the placement of
a block `B` at the end of a path of placements from the layout's top cell, the
fill action:

1. takes the fill that `B` has in its placer's own layout: `B`'s own fill, as
   `B`'s own target computes it, where the top cell places `B` itself, and this
   rule's result for the path from the placer down where the placer is a block
   below the top;
2. collects the shapes on `m1` to `m5` that the cells along the path draw within
   `B`'s box, and brings them into `B`'s frame;
3. where there are none, keeps the fill of 1 whole;
4. else runs the generator on `B`'s cell with those shapes beside it, and keeps
   the squares that are in both fills.

Step 4 is what the probe ran, one level deep. It needs no new figure in the
descriptor: the generator applies its own distances, on the layers that it
reads. Shapes are clipped to the box, so the box, and with it the frame that the
generator fills to, stays the block's own. What stands outside the box is the
ring's business, as today.

- **Nested blocks:** a block three levels down holds the squares that are in its
  own fill and in the generator's fill at each level above it: with its placer's
  shapes in view, with its placer's and the next placer's, and so on to the top.
  So a square that one level removed can't return at the next, where the
  generator, with more in view, places a square that it left out before, as
  SkyWater's style did in the probe. A parent's fill action reads no block's
  filled GDS, as today, so it runs the generator once for each level of a path
  whose shapes differ from the level below.
- **The fill that the extraction leaves out is never pruned.** The squares that
  the rule removes are of the fill that the extraction reads as a conductor: the
  metals', and on sky130A `li`'s and poly's. On the other fill layers, the dummy
  diffusion and GF180MCU's dummy poly2, the fill action refuses a layout where
  the generator, with the placers' metal in view, gives other fill than the
  block's own, naming the layer. GF180MCU's dummy poly2 must stand on its dummy
  COMP, and the generator keeps the two from a boundary by different distances,
  so taking them square by square could leave one without the other. Held whole,
  the pairs stay as the block's own layout has them.
- **Mirrored blocks:** the block is filled as a mirrored block is, with the
  placers' shapes given as the block's own are, so that their images stand
  beside the part that the generator fills. Where the block's fill is paired, in
  the band that both halves share and across the middle row where the block
  mirrors across it, a square goes with its image, and a parent that crosses one
  half takes fill from both. An off-centre block's fill beyond that band isn't
  paired across the axis today, and its squares go singly there, each still with
  its image across the middle row where the block mirrors across it. The
  placers' shapes are metal, so they add nothing to the wells' boundaries, whose
  meeting at the axis the mirrored fill refuses.
- **Placements that share a fill:** two placements share one fill cell where
  both the fill of 1 and the shapes of 2, in the block's frame, are the same. A
  generator's run is needed once for each distinct pair.
- **The marks stay whole,** over the block's box on every layer, so a parent's
  fill and a chip's keep off it. Under a parent's wire, the room beside the wire
  that the removed squares leave stays empty.

### How the fill action builds it

Two placements of one cell can have different fill, so a cell's fill can't stay
inside the cell's structure in what the action writes. The generator still needs
it there, to see a cell's blocks' fill and marks. So the action works in two
stages.

- **While the generator runs,** the library is as today: each cell's own fill
  and all its marks are installed bottom up inside the cell's structure. A
  pruning run takes the same input as the block's own run, with the placers'
  shapes beside it, as a mirrored block's images are given, and only the block's
  own new squares are read from it. The squares of the blocks that it places are
  whole there, whatever the placers remove of them; they are under their marks,
  which keep the block's squares from them either way.
- **What it writes** is made after every run. No drawn structure references a
  fill cell. The top's fill cell holds the top's squares and marks, and one
  reference for each placement of a block below it, at any depth, at that
  placement's place and turn, to a fill cell that holds that block's squares and
  marks and no reference. A block's whole fill is `<cell>_fill` as today; a
  pruned one is a cell beside it, named so that the readers that tell fill by
  its name still do. The marks that are stripped come off every fill cell but
  the top's, as today. Only the fill cells that a placement uses are written, so
  the GDS keeps its one top cell, also where every placement of a cell is
  pruned.

A leaf block's GDS keeps today's form, its top's structure referencing its one
fill cell. What it holds changes only for a block that left a layer open, in
step 3.

### What `finish` and the lowering hold

- **`finish` no longer refuses a parent's shape on `m1` to `m5` over a block's
  fill.** A short with the block's own shapes is the connection check's, and a
  space to them is DRC's, as on an open layer today. On the other layers that
  the PDK fills, diffusion, poly and sky130A's `li`, the refusal stays as it is.
  Two blocks whose boxes overlap stay refused.

- **`exclude_fill` is as today.** A parent's stated area that reaches into a
  block beyond the block's own areas and the strips at its edge stays refused
  (`reaching_fill`). Its ring is the least of every filled layer's, once no
  layer is left open. A stated area is no shape of the rule, which reads metal,
  so the area that the DAC comparator merges over its arrays' gap changes no
  fill.

- **The lowering reads every cell as it reads a cell on a layer left open
  today.** Each of its four places takes the open layer's answer on `m1` to
  `m5`:

  - *The reservation* goes. The cell's own shapes on the layer are objects of
    their layer and net, with their spaces.
  - *A cell's shapes as objects* stand for the other routing layers as today
    (`open_also`), on the layers that were filled too.
  - *A row's own tracks* take no order against the row's bound and may complete
    over the row. A run that lands on one of the row's pins joins it as today.
  - *Matched gates* are held as a leaf's, as on an open layer today: the
    keep-off leaves out no footprint for a reservation that is gone.

  The third is what can move an existing parent's layout: a track that the bound
  held above a row on a filled layer may now complete over it ([Risks](#risks);
  [Open questions](#open-questions), 2).

### The checks

No single check holds the pruning, so three do:

- **The extraction refuses a fill square that touches or overlaps a drawn shape
  of the conductor that it is read as.** It checks the flattened geometry before
  it moves the fill onto the drawn datatypes, after which a square and a wire
  can't be told apart. This holds on any PDK without a figure. It is the check
  that SKY130's decks don't give, and it covers the contained square that
  GF180MCU's deck doesn't report.
- **GF180MCU's deck checks the separation on a square's own metal** (DM1.3 to
  DM5.3), where the gap is more than none and under 2 µm.
- **The fill crate's tests check the generator's distance on both PDKs,** on
  fixtures of its own: every kept square stands that distance from the shapes
  that were in view, on its own metal and on the metals beside it, which no deck
  checks on either PDK.

### What the results say

- **The block's** netlist header and Spec line no longer name layers left open.
- **The parent's** say how many squares it left out, for each placement of a
  block by its path from the top, with the block's cell. The fill action counts
  the polygons, by fill layer, and writes the counts as data beside the GDS,
  which the sign-off reads. The extraction's header can't carry them, as it
  counts nodes.

### What goes

- **The statement:** `leave_open` in both front ends, with its checks and its
  printing; `Expanded.open_layers` in the expansion's format;
  `Geometry.open_layers` and the message `OpenLayers` in `cell.proto`; and the
  golden's record of them.
- **What reads it:** `open_over_blocks`; `over_reserved`'s refusal on `m1` to
  `m5`; the lowering's four answers for a filled layer; the fill's plan of open
  layers; the extraction's reading of the top's marks for open layers, the
  header's "open ..." words, and their parser, `extracted_marks.py`; the Spec
  line's words; the views'.
- **What says it:** the comments of `FillLayer` in `pdk.proto`, the guides
  (layout.md, stick_format.md, procedural_layouts.md, writing_a_block.md), and
  the tests that assert it: the buffer's
  `test_the_joins_run_over_the_stages_on_the_layers_they_leave_open` and the
  framework's `test_the_cell_leaves_m3_and_m4_open`, each replaced by what the
  new rule gives.

## Steps

Each step is an MR that leaves the tree working, and records its decisions in
`docs/internal/decisions/` as it lands.

1. **The fill program prunes.** The rule, the two stages, the data of what was
   removed, and the extraction's refusal. The fill crate's tests draw a parent's
   shape through a block's interior directly, as they draw their other fixtures,
   since no layout's rules let a parent route there yet. Until step 3,
   `leave_open` is honoured as today, while the generator runs and in what is
   written: a block that states a layer open has no squares and no mark there,
   so this step changes no mark. Its fixtures include:

   - three levels on sky130A, where a square that the middle level removes
     doesn't return at the top;
   - a gf180mcuD block with dummy COMP and poly2 under a parent's metal, whose
     pairs stay whole;
   - an off-centre mirrored block, with a placer's shape on a metal that the
     block draws on;
   - a cell whose every placement is pruned, in a GDS of one top cell.

   Every existing layout's flat polygons are the same, less the squares that the
   rule removes near a parent's shape where today's rules already let one stand
   over a block: on a pin, over the block's own metal, within the ring, and on a
   layer left open, whose wire now takes the squares of the metals beside it. A
   test compares the flat polygons, and the MR lists what went.

2. **The rules relax.** `finish` and the lowering as above, and the results'
   words. It starts by measuring, on the DAC comparator and the buffer, what the
   lowering's reading costs and which drawn shapes move
   ([Open questions](#open-questions), 1 and 2). Every existing parent's drawn
   layout is the same, or the MR shows each shape that moved and why. A new
   fixture in `ledare/tests`: a block large enough to hold metal squares, placed
   twice, with a parent's wire that joins two of the parent's own pins through
   one placement's interior. It runs through DRC, LVS, extraction and a
   post-layout spec on both PDKs.

3. **`leave_open` goes.** The inverter and the two fixtures drop it, and the
   buffer and the inverter are requalified. The inverter's GDS gains its marks
   on `m3` and `m4`, and the buffer's flat GDS with it. A golden that recorded
   open layers changes for the layouts that stated them, with the same drawn
   shapes. [What goes](#what-goes) is removed, the decision entries below are
   rewritten, and this proposal moves to `docs/proposals/done`.

## Acceptance

- The fixture of step 2 passes on both PDKs, its two placements holding
  different fill. LVS passes with the parent's wire joining its two pins, and
  the extracted netlist holds the wire on its net.
- A copy of that fixture with one square put back beside the wire, on the wire's
  own metal, at a gap under 2 µm, fails DRC on gf180mcuD.
- A copy with one square put back so that it touches the wire fails the
  extraction on both PDKs.
- In step 1's fixture of three levels, the top's layout holds no square of the
  innermost block that the middle's doesn't.
- The buffer passes without `leave_open` in the inverter, and its drawn layout's
  golden is unchanged or the change is explained.
- No block's own GDS changes in step 3 but the inverter's and its variant's in
  the buffer's package, which gain their marks on `m3` and `m4`, and the
  buffer's, which holds them.
- `leave_open` is named nowhere in the tree outside `docs/proposals/done`.

## What it changes of the decisions

| Entry | Change |
| -- | -- |
| [decisions.md](../../internal/decisions.md), "A block carries its own fill, and a parent routes over a block only on the layers that the block leaves open" | A parent routes over a block on `m1` to `m5`, and the block's fill gives way under it |
| [layout_library.md](../../internal/decisions/layout_library.md), "A block carries its own fill, ..." | The sentences on `leave_open`, the cascade and `finish`'s refusal are replaced by the rule above; "every block blocked on every layer" leaves its rejected alternatives |
| [layout_library.md](../../internal/decisions/layout_library.md), "A block states where the foundry's fill is kept out, ..." | The ring of a parent's area that reaches into a block is every filled layer's least |
| [routing.md](../../internal/decisions/routing.md), "A row of cells' cells hold the routing's metal off the layers that they fill" | Replaced: the lowering reads a cell's own shapes on `m1` to `m5`, whether or not the cell has fill there |
| [routing.md](../../internal/decisions/routing.md), "A row of cells places the schematic's instances as the cells ..." | What it says of the layers that a cell states open is of `m1` to `m5`, in every cell |
| [routing.md](../../internal/decisions/routing.md), "A native row's bound stands for the row's own layers." | What it says of a row of cells' bound and of the objects of the layers left open follows the same change |
| [routing.md](../../internal/decisions/routing.md), "An order keeps a shape's wide-metal space from what it faces on its layer, ..." | A cell's shape stands for the layers beside its own (`open_also`) on `m1` to `m5` in every cell, not only on a layer left open |
| [routing.md](../../internal/decisions/routing.md), "A wire or a strap lands on a row of cells' pins ..." | A row's own track takes no order against the row's bound |
| [routing.md](../../internal/decisions/routing.md), "The lowering keeps other nets' routing off a placed block's matched gates, ...", "Layers that the child fills" | Removed; "Layers that the child leaves open" is said of `m1` to `m5` in every child |
| [routing.md](../../internal/decisions/routing.md), "A stick diagram states the layers that its block leaves open ..." | Removed |
| [routing.md](../../internal/decisions/routing.md), "A layout in code is a procedural layout: ..." | Its paragraph on `leave_open` is removed |
| [routing.md](../../internal/decisions/routing.md), "A block's stick diagram is drawn by a chain of build actions, ..." | The drawing no longer states open layers (`Expanded.open_layers`) |
| [signoff.md](../../internal/decisions/signoff.md), "A block's fill is extracted as floating metal, ..." | The header's and the Spec line's words; the refusal of a square that touches drawn metal |
| [blocks.md](../../internal/decisions/blocks.md), "A block's layout is its stick diagram or its procedural layout, ..." | Its sentence on the layers that a block leaves open for its parents is removed |
| [blocks.md](../../internal/decisions/blocks.md), the inverter's and the buffer's entries | No `leave_open` |

## Risks

- **The lowering's cost and its choices.** Reading every cell's shapes on every
  routing layer gives the lowering many more objects than a bound does: the
  CDAC's cell has thousands of shapes on `m1` and `m2`. And with the reservation
  and the tracks' order against the bound gone, a wire that the lowering held
  beside a row may complete over it, which would move an existing parent's
  layout. Neither is measured. Step 2 measures both on the DAC comparator and
  the buffer before it changes the lowering ([Open questions](#open-questions),
  1 and 2).
- **The generator may answer otherwise on the fill that is never pruned.** The
  rule rests on a parent's metal changing no dummy diffusion and no GF180MCU
  dummy poly2. Nothing in the probe looked at those layers. If a generator does
  change them, the fill action refuses, and the rule needs a way to take such
  fill in pairs.
- **A block as placed isn't the block as qualified.** It has fewer squares and a
  wire over it. The parent's extraction and post-layout spec read the assembled
  layout, as they do today for a block that leaves a layer open, but the block's
  own spec isn't run again in place.
- **Less fill than the generator would place.** On sky130A the rule kept 152 and
  240 squares where the generator, starting over, would place 166 and 282.
  Nothing checks density.
- **A mirrored block loses fill on both halves** for a wire over one.
- **Three specimens.** The equality of the two ways of pruning is measured, not
  proved; the design doesn't rest on it, since it uses the intersection alone.

## Open questions

1. **How much of a cell the lowering reads.** Every shape on every routing
   layer, or only on the layers that the parent's routing draws on and the
   layers that constrain those through an alias or a space across layers
   (`open_also`), the bound standing for the others as today. The second is
   known before the lowering runs and keeps the objects few, and is the fallback
   if the first costs too much. Settled in step 2: every shape, on `m1` to `m5`,
   in every cell. Measured on the DAC comparator, the largest parent that places
   rows of cells, the lowering took 0.66 s where it took 0.19 s, with 3,938
   objects, 3,911 of them the cells' metal, on gf180mcuD, and 0.24 s where it
   took 0.16 s on sky130A; the second reading gave 819 objects and 0.28 s on
   gf180mcuD. Neither is slow enough to want the second reading, which would
   keep two readings of a cell. Its drawn layout and the buffer's stayed the
   same, byte for byte.
2. **Whether a row's own `above` and `below` tracks keep their side of the
   row.** Read as on an open layer, they may complete over the row. That is how
   the buffer's tracks run over its stages today, and it routes over a block
   with no statement. It also lets every existing track that the bound held move
   over its row. The alternative keeps the order against the bound and has the
   diagram say which wire crosses, as a column's `over` does today. That is a
   statement by the parent, which the user decided against when the reason given
   was that nothing would move ([The user's decisions](#the-users-decisions)).
   Step 2's measurement says how much moves, and the user decides. Settled in
   step 2, by the user: a row's own `above` and `below` tracks take no order
   against the row's bound and may complete over the row, and the bound no
   longer stands for `m1` to `m5`. In the measurement, no block's drawn layout
   moved, and 13 of the 107 stick-diagram layouts of Ledare's own fixtures did.
   As built, no block's drawn layout moved either, and 21 drawings of the
   fixtures did, each passing DRC and LVS: the probe's 13; `placing` on
   gf180mcuD, which the probe refused for want of a space of one net's; the two
   fixtures that place the moved subcells, `cut_nested` and `cut_paired_nested`;
   `rc_and_r` on gf180mcuD; and the procedural `current_dac_bits`. Columns, via
   stacks and stacked rows close up on a row of cells, by 5 to 20 nm on sky130A
   and 60 to 570 nm on gf180mcuD, as the bound's spaces go, and `vias`' track on
   `m5` comes 1.6 um down on sky130A. The MR lists each shape. `placing`'s track
   between its two rows of cells no longer widens their gap on sky130A, where
   the cells' own `m2` leaves it room.
3. **What a pruned fill cell is called,** so that it is stable across builds and
   the extraction and the tests that tell fill by `_fill` still do. Settled in
   step 1: `<cell>_pruned_<12 hex digits>_fill`, the digits of the SHA-256 of
   the squares that it holds, so that every placement with the same fill shares
   it (layout_library.md, "A pruned fill cell is named after the squares that it
   holds, ...").
4. **SKY130's decks read no metal fill.** A block's own fill keeps its distance
   from the block's own wires by the generator's construction, and nothing
   checks it. Whether the DRC package's own deck should read the fill layers as
   metal is that package's question, apart from this proposal.

## Not chosen

- **Fill only when a block is exported as a top-level IP block,** over its whole
  hierarchy after routing. It fills better, as the generator sees everything.
  But a block's own extraction, specs and sign-off would run on a layout without
  the fill that ships, or each block would be filled twice, once to qualify and
  once to deliver, with different fill. It also needs two kinds of GDS. Fill in
  every block's own results was the point of [block_fill.md](block_fill.md).
- **The parent states that it routes over a block,** with a reason. Removing
  `finish`'s refusal moves no layout, and the results say what was removed, so
  for the fill the statement would only repeat the drawing. The lowering's
  change can move a layout, which is [Open questions](#open-questions), 2.
- **Removing squares by a distance from the descriptor.** It gave the same
  squares in the probe, but it needs the generator's distances and the layers
  that it reads as new figures, which could drift from the generator.
- **The generator's fill with the wires in view, alone.** On sky130A it holds
  squares that the block was never qualified with.
- **Holes in the marks where squares were removed.** A chip's fill could then
  land inside a block, out of its results.
- **Pruning inside the block's shared structure.** Every placement would lose
  the squares that any one placement's parent removes.
- **A cell's fill reference left in its structure unless a placement of it is
  pruned.** Fewer GDS files change at first, but a filled GDS then has two forms
  of hierarchy, and which one depends on what a parent draws.
- **`leave_open` kept beside the rule.** Nothing would need it, and the cascade
  rule and the lowering's two readings of a cell would stay.

## Left for later

- **A block that forbids routing over it,** on a layer or everywhere, with a
  reason, for a block that a wire overhead would disturb.
- **Density checks,** which would say whether the room beside a parent's wire
  wants fill of the parent's own.

## The user's decisions

The user raised the problem and the first alternative: "Fill is actually quite
broken today. Maybe that ought to be fixed before we do this, I'm not sure", and
"it might be better to make fill happen only whenever a block is instantiated to
be used as a top-level IP block". After the probe, the user agreed to the three
points below as they were put, with "Sgtm, please go ahead" (2026-12-01):

1. **Fill is fixed before the PDK's package.**
2. **Each block keeps its own fill, and a parent removes squares under its
   wires,** not fill at export alone.
3. **A parent states nothing:** removing a refusal moves no layout, and the
   results say what was removed.

The review of this proposal found the reason given for 3 too wide: it holds of
`finish`'s refusal, and not of the lowering, whose change can move an existing
parent's layout. The decision stands as agreed, and
[Open questions](#open-questions), 2, is the user's to settle with step 2's
measurement.

After that measurement (2026-12-02), the user settled both open questions of
step 2: the lowering reads every cell's shapes on `m1` to `m5`, falling back to
the narrower reading only if a real block's lowering became unacceptably slow,
and a row's own tracks take no order against its bound, the moves of Ledare's
own fixtures accepted where the MR lists them with their reasons.
