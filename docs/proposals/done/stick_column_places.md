<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: where a column stands, stated

Status: done, with steps 8 and 9 deferred. Decided by the user on 2026-11-21
([Decided](#decided)). Step 1, `unordered`, is built, and step 2 is done: the
double tail, the Miller OTA and the resistor preamp, its three blocks, have
adopted it; step 3, the IR's distance, is built, and the conflict for two items
that no order can keep apart within the bound is deferred to [step 9](#steps);
step 4, `most_gap`, step 6, a pin piece a pad long, and step 7, a row of cells'
reserved layers held by the lowering, which lifted step 1's refusal, are built.
Step 5 is no longer needed: [lowering_objective.md](lowering_objective.md)'s
step 7 draws the resistor preamp's steps by the axis unstated. Steps 8 and 9 are
deferred by the user's decision of 2026-11-22, as no block needs either: step
8's kin are each built when a block needs one, and step 9's conflict, which
would name a distance that no order meets where the solve fails it as `Unproven`
today, waits for a design that needs it named; [Steps](#steps) gives what each
takes. Written from a study of the four gaps below at a9eb436f8, with probes
that drew the blocks that found them with each candidate statement, published on
a branch that [the appendix](#appendix-the-measurements) names. It changes no
code. It was revised twice before the decisions. The thread "Hierarchical
Stick", which owns Stick's front end and expansion and builds steps 1 and 4,
asked for what it says of rows of cells, symmetry over them, a column's lane,
and a column that nothing places. Commit 316b242b0 then found that a space of
the bound's own doesn't keep a column off a child's reserved layer, so step 1
refuses that pair and step 7 makes the lowering hold it, and that the preamp's
two pairs of steps have two least bounds.

Stick's ports kept a table of what a diagram can't say
([stick_blocks.md](stick_blocks.md#what-a-picture-says-that-a-stick-diagram-cant)).
Three of its open rows are about where a column may stand: against the axis,
against the rows that it passes, and against a band's ends. The thread that
builds Stick's hierarchy added a fourth, a pin column's piece that is too short
to land on. This proposal answers the four with a keyword and a statement of the
diagram's and one rule of the lowering's.

## The premises

The user's, as [lowering_objective.md](lowering_objective.md) records them:

1. **Determinism and overridability come first.** The lowering's objective is
   geometric and will never match every block's electrical needs, so a statement
   that overrides it is part of the design, not a repair.
2. **Within that, the rules are to be reasonable geometrically,** which
   lowering_objective.md's open questions carry. A better objective removes a
   statement that a block needed; it never removes the need for the statement to
   exist.

## Why

|  | Gap | Found by | What it cost |
| -- | -- | -- | -- |
| 1 | Nothing holds a column at a distance from the axis | the resistor preamp (commit 1d27eae06), the low-offset OTA (commit 2101f3eef) | four `left_of`s against unrelated contacts, and a single cut at two landings |
| 2 | A column's side of a band's end follows from the rows' widths, which a diagram doesn't know | the Miller OTA (commit c6408e108), the resistor preamp | 8 of 24 size variants, and 1 of 6 |
| 3 | A column that passes a row stands within its ends, or clear of them by half its width, and nowhere between | the double tail (commit 84e29338a) | an m2 jog beside each of two gate vias, and 4 gf180mcuD size variants |
| 4 | A pin column's pin piece is only as long as the gap to its nearest join | Hierarchical Stick's fixture child, `ledare/tests/stick_block_test/drawn.stk` | its `g` pin spans the whole cell on sky130A |

What the study found, which the sections below give in full:

- **Gaps 2 and 3 are one gap.** In each, the column's place is given by what it
  joins, and `columns` still makes the diagram state its side of every band that
  it passes. Those sides follow from the rows' widths, which the parameters
  change. Letting a column go unordered against the bands that it only passes
  draws 11 of the Miller OTA's 24 size variants where 3 draw today, as many as
  its pictures drew, and removes the double tail's jog.
- **Gap 1 is the objective's doing in both blocks, and no tie.** The port read
  the resistor preamp's steps as a tie of the wire length. Measured, standing
  them away from the axis saves 260 nm of the rows' span and costs 47.5 µm of
  the wire length's level: the strict order's unbounded spending again, as in
  the mirror bank.
- **A loose bound on a distance is enough to state gap 1.** With each pair of
  the preamp's steps held at most a distance apart, from its least, 340 nm for
  the outputs' and 280 nm for the inputs', to 6 µm for both, the lowering draws
  the cell that the port's four `left_of`s draw, every track and column in its
  place.
- **The low-offset OTA doesn't want its picture's place.** With its `x` and
  `out` columns held at the picture's ±0.515 µm, the pair's drains' coupling to
  `tail` is 499 % of its limit apart, where the port's single cuts give 32 %.
  The picture's place worked with the picture's track pitch.
- **No column's pin piece is too short today.** Of 279 metal 3 pins in 61 cells,
  the shortest is 410 nm, where a pad is 380 nm along. The fixture's was 335 nm.

## Scope

**In scope:** what a diagram says of a column's place across the frame, against
the axis, a contact and a band's ends; the length of a pin piece, a column's or
a wire's; and for each, its meaning in the lowering's terms, its checks, and the
merge requests that build it.

**Kin** ([Kin](#kin)): a column's side of a band's end that differs by variant,
and a column held near a contact that it doesn't join, both of which the
statements cover; and `left_of` between a landing and contacts with its pads
held, which they don't, listed for when a block needs it.

**Out of scope:**

- **The objective.** Its levels, a bounded trade and the ties are
  lowering_objective.md's. This proposal says which gap each of its open
  questions would close ([Lowering versus language](#lowering-versus-language)),
  and proposes no term.
- **A pin's width,** which
  [decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
  block whose pins a parent lands on draws its pin columns a via's pad wide,
  ...", decided.
- **A track held at a height over a child's gates.** Hierarchical Stick's
  `ledare/tests/known_failure_test/mismatched_parent` stays a Python layout
  because it runs `b`'s wire across the middle of its child's gates, a height
  that it reads from the child's shapes. A diagram's parent reads its children's
  pins alone, and neither the front end nor the expansion reads a child's cell,
  so no statement of a diagram's can name a child's gates. The statements here
  have one counterpart for a track: the distance bound across y, between a track
  and a row of cells' pin. It would hold a track near a pin, not over a gate, so
  it doesn't serve that fixture, whose wire over gates is there to provoke a
  matching shortfall. It belongs to a later pass on where a wire stands.
- **The table's other rows:** a pin on a strap (stick_hierarchy.md, step 12), a
  run on a rail's own line, a rail's pin shared by two rows' straps, sizing one
  strap apart from its net.

## Decided

The user's decisions of 2026-11-21, each as this proposal recommended it. The
numbers are the questions'; what each rejects is under
[Not chosen](#not-chosen).

1. **A column is unordered against a band by a keyword on the column,
   `unordered`, not by brackets in `columns`.** The keyword says it of each pair
   of a column and a band. A group of brackets frees all its columns against all
   its ends alike, which can't say what the Miller OTA's sky130A core needs:
   `out`'s column outside the input row, `vdd`'s unordered against it and the
   inputs' within it, all three unordered against the source row. Two of its
   eight regained size variants need that.
2. **`unordered` frees the column against both of the band's ends.** The rows
   stand centred on the axis, so a column left of it never meets a band's right
   end, and one statement for the band is simpler than one for an end. An end
   alone would need a within with an open edge in the IR, which no block needs.
3. **A distance is stated as a bound, `most_gap(a, b, length)`: at most a length
   apart.** A bound is rows of the model, with no level and no tie, and a loose
   one draws the cell that the designer means. The name joins `least_gap` and
   `exact_gap`.
4. **`most_gap` is built, after `unordered`, and takes contacts as its second
   item when a block needs them.** The first premise asks that the override
   exist. Today's, an order against unrelated contacts, holds the preamp's steps
   only by its quad's contact pitch. It is built though its one user may go: at
   K = 100 the preamp's steps would likely need no statement, and the low-offset
   OTA shouldn't use one.
5. **The low-offset OTA keeps its single cuts, and states no distance.** Held at
   its picture's place, its pair's drains' coupling to `tail` is 499 % of the
   limit apart, where the single cuts give 32 %.
6. **The lowering holds a pin piece a pad long, wherever the piece is a pad
   wide; a diagram states no length.** The length is the PDK's figure, as the
   pad is, and the lowering reads the pads. The child writes its pin's `width`,
   as it does today. The rule moves no column of the 61 cells, and three
   gf180mcuD cells' input stubs.
7. **"Outside" keeps its meaning: a column written beyond a band's end stands
   with its wire clear of it.** `unordered` closes the half width at the end for
   the column that needs it. A centre line at or beyond the end, for every
   column, could move each block's columns that stand beside a row, and wouldn't
   serve a size that swaps two ends.
8. **A column that nothing places once it is unordered isn't refused.**
   stick_format.md's rule of thumb says that such a column takes `over` or
   `most_gap`, and each adopting merge request names the columns that moved. The
   text can't tell where the objective is indifferent; a draw can.

## What the designer wanted to say

### Gap 1: by the axis

**The resistor preamp.** Its two crossings exchange each output's and each
input's sides between four tracks. A step, an m2 column of no more than two
tracks' height, takes a net from one track to the next, and the other net's wire
on that track ends free, facing the step across the axis.

- **In a designer's words:** the crossing is drawn tight on the centre line, so
  that each outer track's free end runs up to the step and the outer tracks
  cover the middle ones.
- **What nearly says it:**
  - `mirror_x` holds a step and its image at equal distances from the axis, and
    says nothing of the distance.
  - `over` stands a column on a contact, but only on one that its own wire
    joins, and a step joins no contact.
  - `left_of` against contacts holds a column clear of each contact's support,
    on every layer, 0.5 µm here (commit 1d27eae06). Against the quad's innermost
    drains, 0.58 µm from the axis, that leaves a step 0.08 µm, and it needs
    0.14. Against the tail contacts second from the axis it leaves a window of
    ±0.66 µm, which is what the port wrote. The window is the quad's contact
    pitch's, nothing that the crossing states.
  - `least_gap` and `exact_gap` name bands and frames.
- **What decides it unstated.** Not a tie, as commit 1d27eae06 read it. Without
  the `left_of`s the steps stand at ±3.26 µm (the inputs') and ±3.29 µm (the
  outputs'), the rows' span is 43,165 nm against 43,425, and the wire length's
  level is 577,695 nm against 530,215. The span is read first, so the lowering
  takes 260 nm of height for 47.5 µm of the wire level, most of it the free
  ends' pulls, each toward its counterpart across the axis.

**The low-offset OTA.** `x`'s and `out`'s columns, X and O, join the pair's and
the load's drain tracks.

- **In a designer's words:** the two drain columns run down the centre, side by
  side between the pair's two halves. What it is for: the pair's drains' wiring
  alike, their coupling to `tail` above all.
- **What nearly says it:** `left_of` against the pair's contacts can't. The
  pair's gates are 5 µm long, and no contact stands between the innermost drain
  contacts at ±5.28 µm and the tail contact on the axis. An order against a
  drain contact admits the place that the lowering takes, ±4.62 µm, and an order
  against the axis contact is on the wrong side.
- **What decides it unstated.** Both levels, as lowering_objective.md found: the
  picture's place costs 220 nm of span and 2.4 µm of wire.
- **What the place is worth,** measured here: nothing, in this cell. Held at the
  picture's ±0.515 µm, the pair's drains' coupling to `tail` is 0.407 fF against
  0.481 fF a finger, 499 % of the limit apart, and the symmetry test fails.
  Unheld it is 70.5 %, and with the port's one cut at the pair's upper landings
  32.0 %. The picture had 39 % at that place with its tracks 630 nm apart, where
  the diagram's stand at 350 to 410 nm. So the gap is real, a diagram can't say
  this place, and this block shouldn't say it.

**Aligned with a contact** is not a gap. A column stands on a contact by `over`,
or on a gate via by standing in brackets with it, where its wire joins them. The
double tail's risers are written so.

### Gaps 2 and 3: against a band's ends

`columns` is one list of columns and bands' ends, read left to right. It places
a column, against each band whose height it reaches, in one of three places:

| Written | Held as | By |
| -- | -- | -- |
| before the band's `left_end` | its wire left of the band's bound | an order |
| between its ends | its centre line within the bound | a within, by its points |
| after its `right_end` | its wire right of the bound | an order |

Between the first two lies half the column's width that neither admits: a column
whose centre stands less than half its width outside an end.

**The Miller OTA.** On gf180mcuD its `vdd` column stands on the input row's
dummy gate, and `columns` writes it within the input's ends and beyond the
tail's. Its inputs' columns stand on the pair's gates, written within the tail's
ends.

- **In a designer's words:** the column lands on that gate. Where that falls
  against the tail's end isn't mine to say.
- **What is deliberate** differs by band: `clear(input)` and `clear(load)` are
  stated, so another net's column must stand outside those rows, always.
- **What nearly says it:** one `left_end` that names both bands doesn't order
  their ends, but a column between two entries is ordered against both. An entry
  under `when` chooses a side by variant, but its switch would have to compute
  the rows' widths from the sizes, which is the rows' placement's arithmetic. So
  a wider pair or tail orders the rows' ends the other way, and the expansion
  refuses the diagram.

**The resistor preamp.** Its tail columns stand among the tail contacts of four
rows, written within the replica's ends and beside the reference's. Bias devices
twice as long widen the reference past the replica.

**The double tail.** On sky130A its clk risers stand on MD11's gate vias, 0.115
µm outside the input row's ends, which they pass.

- **In a designer's words:** the riser stands on its gate via. The wire's
  brackets say that already.
- **What the format then asks:** a side of the input row's end, and neither
  holds. Written within, the lowering's conflict is 0.115 µm. Written outside,
  the riser's wire must clear the end by its half width, 0.155 µm (commit
  84e29338a).
- **What the diagram does today:** it defines the riser twice, under `when` by
  PDK, within the row on gf180mcuD and outside it on sky130A beside its via, an
  m2 run between.

**So the three blocks found one gap.** A column's place is given by its joins,
or by an order that the design needs, and the format makes the diagram state
every other side too. Each such side is true at the block's own sizes and false
at others.

### Gap 4: a pin piece's length

A column's `pin = "bottom"` is the piece from that edge to the nearest join. The
cell's edge is pulled in by the objective, so the piece is as short as the
join's own metal allows.

- **In a designer's words:** a parent lands on this pin, so it holds the via.
- **What nearly says it:** the column's `width` holds the pad across the pin,
  which the pin's decision gave it. Nothing holds it along. The fixture's `g`
  piece was 335 nm on sky130A (stick_format.md, "Rows of cells"), a via3's pad
  is 380 nm along, and the parent's lowering refuses the landing. The fixture's
  way round is `pin = True` on a column that spans the cell.

## The statements

### `unordered`: a column that passes a band where its joins put it

```
column(
    net: Net,
    *,
    over: ContactSet? = None,
    layer: F<Layer>? = "m3",
    width: F<Int>? = None,
    unordered: [Ref<Band>] = [],
    to: F<VEdges>? = None,
    pin: ... = None,
) -> Column
```

`unordered` names bands of the column's frame whose height it reaches. Against
each, `columns` orders the column on neither side: it stands left of the band,
over its end, within it or right of it, as its joins, its other orders and the
lowering put it. The column keeps its place in the list against the other
columns and the other bands' ends.

| Written | Says |
| -- | -- |
| `c := column("clk", unordered = [input])` | `c` passes `input` where its gate via stands, on either side of the row's end or on it. |
| `vdd_left := column("vdd", unordered = [tail])`, before `left_end(load)` | Outside `load`, at any sizes. Against `tail`, wherever the input's dummy gate puts it. |

**A rule of thumb for a size that sweeps:** a column is written within the ends
of the rows whose contacts or gate straps it lands among, outside the rows that
it must stay off, and unordered against the rest. A column whose joins give it
one place, an `over` or brackets with one gate via or one contact, stands there
whatever is unordered. One whose joins give it a range stands, once unordered,
where the objective puts it, and where the objective is indifferent, where a tie
does: it takes an `over` or a `most_gap`, or keeps the order that held it
([Decided](#decided), 8).

**What it may name.** A band that the column passes, or whose contacts or gate
straps it stands among: a row of transistors, a passive row, a row of cells, or
a rail that it doesn't join. It names no rail that it lands on, or that is taken
on to it. The column's side of that rail's end is how the two join, by a landing
within the rail's ends or by the rail's metal taken on beyond one, and the text
must say which.

**Its lane.** An unordered column still takes its lane among the band's columns,
in the list's order: `columns` orders it against each column whose metal
overlaps its own in height, those that pass the band and those within it, as
before. So a column within one band and beside a narrower one keeps its
neighbours on both sides at every size, and the Miller OTA's case is neither
made worse nor silently changed. Only its side of the named band's ends is given
up.

**A row of cells is a band too,** and what unordered means against one follows
from the column's layer, as the row's bound stands for the layers that a cell of
the row doesn't leave open:

- **On a layer that every cell leaves open,** the bound is no obstacle. The
  column may stand over the cells, as a track does there, kept its space from
  the cells' own shapes on that layer.
- **On a layer that a cell fills,** the column's metal stays off the row's
  bound, as a track's does: a side, left of the cells or right of them, and
  never a place over them. Until the lowering held that ([step 7](#steps)), the
  expansion refused the pair, and the diagram wrote the column's side.
- **On a pin of the row, on the pin's own layer,** the column is held within the
  pin, as today, whatever is unordered.

Nothing holds the second case today, and a space of the bound's own wouldn't
either. By the code at 79d507e2d, read and not run:

- **A stated order is what keeps a wire off a child's reserved metal.** The
  lowering keeps a wire off an object by itself only where the object keeps a
  space of its own on the wire's layer: the orders' completion takes the two as
  a candidate there alone (open_orders.rs, `order_candidates`), and a row of
  cells' bound keeps such a space only where a seam asks more than the layer's
  least (placed.proto, `Object.spaces`). So a row of cells' own track takes an
  order against its row: without it the track was drawn over the child and
  refused by `finish`
  ([decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams),
  "A wire or a strap lands on a row of cells' pins ...", among its rejected). An
  unordered column has no such order.
- **A space of the bound's own on every layer that it stands for wouldn't hold
  it** (commit 316b242b0). Take a column that `over` fixes, whose run crosses a
  child's reserved layer where no drawn shape of the child's contests it. The
  completion can find each of the four relations between the column and the
  bound contradicted and leave the pair without one. The proof of the objects'
  own spaces then passes over a shape that overlaps a bound of no net, whose
  inside its cells' own shapes answer (proofs.rs, `declared`). The lowering
  returns the column across the reserved interior, and `finish` refuses it. A
  column that can move would hide this: the solve stands it beside the cells.

So the two halves are two steps:

- **Step 1, the expansion refuses the pair:** an unordered column and a row of
  cells on a layer that the row's bound stands for, at the column's place,
  saying to write its side. It reads the placed bound's layers, as its check of
  a column on a pin does, and it holds whether the column can move or not.
  Unordered against a row of cells then serves on the layers that the cells
  leave open.
- **Step 7, the lowering holds a reserved layer's exclusion,** for any wire and
  whatever orders it: no routed metal over a row of cells' bound on a layer that
  the bound stands for, but where it stands on a pin of the row on that layer,
  or within the pad of a via that lands on one. It is the lowering's thread's.
  The expansion's refusal is lifted then, and unordered on a filled layer is a
  side that the solve chooses.

**In the lowering's terms.** The front end leaves the pair out of what the text
binds (`Variant.bound`'s `Bound::End`). The expansion reads a column's side of a
band's end in three places, checked in its code at 79d507e2d:

- the order or the within that it states (orders.rs, `orders`), from
  `Variant.bound`;
- its refusal of a column between two bands' ends that the rows place the other
  way (orders.rs, `ends_as_placed`), from `Variant.bound` too;
- how a column joins a rail, within its ends or beyond one (stations.rs,
  `beyond`), from `columns` itself.

So with the pair out of the list the first two need no change, and the third is
why `unordered` names no rail that the column joins. Against a row of
transistors, a passive row or a rail, the expansion's code then doesn't change,
nor the IR or the lowering: the lowering keeps the column's shapes apart from
the row's by the rules, as it keeps every two things apart. A row of cells'
filled layer is the exception, above: the expansion gains a refusal there.

**Determinism.** Fewer rows in the model, the same levels and ties. Where
nothing else places the column, the objective does, and where the objective is
indifferent, a tie does ([Risks](#risks)).

**`stick_check`:**

- reading refuses anything but a list of bands' labels, and a band named twice;
- each variant refuses a band of another frame, one whose height the column
  doesn't reach, which would say nothing, and a rail that the column joins: one
  that lists it, or that a strap joins to it;
- `clear` refuses a column of a net that isn't the cleared rows' own, unordered
  against one of those rows. The lowering holds no `clear`: the written orders
  are what keep other nets out, and `finish` checks the drawn cell. Measured:
  the Miller OTA's `out` and `vdd` columns, freed against the rows that it
  clears, moved over them on sky130A for 6.4 µm of wire, and `finish` refused
  the cell;
- `shield`'s and a track merge's judgements read the columns' order against each
  other, which stays.

**What refuses a column at a row of cells today,** checked so that an unordered
column can't slip past it. No check of the text refuses a column within a row of
cells' ends on a layer that a cell fills: the front end doesn't read which
layers a child fills. Two things refuse it, and neither reads the list's order:

- **The expansion,** a column that stands on a pin of its own layer and goes on
  from it where the pin doesn't reach the row's edge (run.rs, `check_flush`). It
  reads the column's stations and the placed bound's layers, so it holds an
  unordered column as any other.
- **`finish`,** a parent's metal over a cell on a layer that the cell fills
  (fill_exclusion.py's `over_reserved`), whoever drew it and however it was
  written. By the same reading of the code, a column written within such a row's
  ends that stands on no pin fails here today, late: its within holds it over
  the cells, and nothing in the lowering keeps it off them. Step 1's fixtures
  are to confirm it.

So an unordered column passes no check that an ordered one meets. What is new is
the second case above, a column that the lowering could return over the cells
where the text no longer says a side, which step 1's refusal closes.

**Symmetry.** Two columns that a `mirror_x` or a `half_turn` pairs are unordered
against each other's bands' images, which `resolve` refuses otherwise: the
correspondence would carry the bound one's order to its image, and the text
would say less than the lowering holds. A band's image is the statement's:

- under `mirror_x` every band is its own, a row of cells that spans the axis
  too, whose mirrored halves are each other's;
- under `half_turn` the bands pair off in reverse order, a row of cells with its
  image row of cells, or with itself where it is the middle one.

So two columns that land on mirrored cells' pins, which the correspondences over
a row of cells pair (stick_hierarchy.md, step 4), are unordered against the same
row under `mirror_x`, and against an image pair of rows under `half_turn`. The
points that the statements compare don't change.

### `most_gap`: two columns at most a distance apart

```
most_gap(a: Ref<Column>, b: Ref<Column>, length: F<Int?>) -> Statement
```

The two columns' centre lines stand at most `length` nm apart. It joins
`least_gap` and `exact_gap`, which name bands and frames, and like theirs a
length of `None` removes it in that variant.

| Written | Says |
| -- | -- |
| `most_gap(outp_step, outn_step, 1000)` | The two steps stand within a µm of each other. A `mirror_x` pairs them, so each stands within 0.5 µm of the axis. |
| `most_gap(c, t, 2000)`, `t` paired with itself | `c` stands within 2 µm of the axis. |

A distance from the axis needs no word for the axis: a column on the axis is one
that a symmetry statement pairs with itself, and a column and its image are
twice their distance from it apart.

**The bound may be loose.** It needn't be the PDK's figure for the place that
the designer means, only less than the distance at the next place. Each pair of
the preamp's steps has a least bound, the distance at which it stands: 340 nm
for the outputs' steps, whose m2 is 200 nm wide, and 280 nm for the inputs'.
Held at those, or both pairs at a common 600, 1,320, 2,000, 4,000 or 6,000 nm,
the steps are drawn at the same place. The OTA's columns are drawn at theirs
with a bound of 1,030, 2,000 or 8,000 nm.

**In the lowering's terms.** A relation of the IR's that it lacks: two items of
the graph, a via, a junction, a pin or a vertical segment each, held at most a
distance apart across x, by their points. In the solve it is two differences,
each point's x at most the distance past the other's, the distance rounded down
to the grid. It depends on no room for a via's cuts, so every pass states it
alike, the discovery problem too, as a within by its points is stated. It keeps
nothing apart, so the separation proof takes from it only what its differences
prove. The expansion states one for each statement, of what stands for each
column, its run's piece or its join, labelled by the statement's text.

**Determinism.** Rows of the model, no level and no tie. A bound that a drawn
layout already meets, stated, draws the same cell: the best of a set is the best
of any part of the set that holds it. A bound that can't hold fails in one of
two ways, as step 3 built them:

- **One that contradicts the differences,** as a window that keeps one column
  further from the other, is the solve's conflict, which names the statement and
  the two columns.
- **One that leaves the two items no order that holds,** as two columns held
  nearer than their metal's space, is `Unproven`, naming the pair, the distance
  named in each relation's path, as a within's is. The probe's low-offset OTA at
  600 nm fails so.

Making the second a conflict too needs an exact separation of the two items'
shapes in the model, which is [step 9](#steps)'s.

**`stick_check`:**

- reading refuses anything but two columns' labels and a length;
- each variant refuses a column named twice, two columns of two frames, and a
  length under 0.

**Symmetry.** It needs no image: a correspondence that pairs both columns
carries the bound to their images, as it carries a `left_of` against contacts.

### A pin piece that is a pad wide is a pad long

No statement. The lowering holds each exported pin piece, a column's or a
wire's, at least as long as the pad, along it, of a via from the next metal
above, wherever the piece is wide enough to hold that pad across.

- **The child writes what it writes today:** its pin columns' `width`, where a
  parent lands on them, which the pin's decision asks.
- **The length is the PDK's figure,** as the pad is. The lowering reads the
  pads, and already holds a parent's pad within a child's pin. The expansion
  reads none.
- **In the lowering's terms:** for each `Export`, a difference between its
  piece's two ends along the piece, in every pass: rows of the model, no level
  and no tie. `stick_check` reads nothing of it, and two pins that a symmetry
  statement pairs are held alike, as the rule reads each piece's own width.
- **What it moves,** by the census of 61 cells:
  - no column's pin piece, on either PDK;
  - on gf180mcuD, where a metal's least width is its pad's width, the input
    pins' m2 stubs of the OTA, the fast OTA and the double tail, 285 nm long,
    grow 95 nm;
  - on sky130A nothing, as no pin at its layer's least width holds a pad across.
- **What it costs where a piece is short:** a nm of the cell's edge for each nm
  that the piece lacks. The fixture's `g` would cost 45 nm of height in place of
  a column that spans the cell.

The three ways to hold the length, weighed:

|  | The diagram states it | The lowering holds every pin's | The lowering holds it where the piece is a pad wide |
| -- | -- | -- | -- |
| What the child writes | `width` and a length, each a table of the PDK's figure | `width` | `width`, as today |
| Who knows the figure | the author, from the PDK's via rules | the lowering | the lowering |
| Where a lack shows | in the parent's lowering, as a conflict | nowhere | nowhere |
| Cells that move, of 61 | none | six: the input stubs of three blocks on both PDKs, and a fixture's m4 pins | three: those stubs on gf180mcuD |
| What it asks in vain | nothing | 1.18 µm of every sky130A m4 pin, for a via4 that a 300 nm pin can't hold across | nothing |
| A new PDK | each child's tables gain its figure | nothing | nothing |

### Kin

- **A column's side of a band's end by variant:** `unordered`. The double tail's
  two definitions of each riser under `when` become one.
- **A column near a contact that it doesn't join:**
  `most_gap(column, inner(contact_set(left(row), net)), length)`, the column's
  centre line within the length of each contact that the part names. It is the
  same relation of the IR's with a pin's point as its second item. The mirror
  bank's crossing columns, which its port holds beside their own contacts by an
  order against the next `vss` contact, would say what they mean with it. It is
  also a likely tool for stick_hierarchy.md's Phase 2, to hold a column near the
  pin that it meets across a cut between subcells. Built when a block needs it
  ([Decided](#decided), 4).
- **`left_of` between a landing and contacts, its pads held too:**
  `left_of(inner(contact_set(left(pair1), "out")), x1_via)`, with
  `x1_via := via(X)`. Today's `left_of` against contacts takes a column and
  holds its run without its joins' pads. Each of the low-offset OTA's upper
  landings has a two-cut pad 770 nm wide, which overlaps the next drain
  contact's via pad across x (commit 2101f3eef). That stands the channel's
  tracks 410 nm apart where the other channel's stand 350, and unbalances the
  coupling. Held clear, the pad might let the tracks pack alike with two cuts.
  Not measured here, and not proposed until a block needs it: the OTA's single
  cuts hold.
- **`least_gap` and `exact_gap` between two columns** are the same relation with
  the other bound, added when a block needs one.
- **`most_gap` between two rows,** as the low-offset OTA's pair rows within the
  5 µm that its matching allows, is the rows' placement's, not this relation.

## Lowering versus language

| Case | What decides it today | The objective's open questions | The language |
| -- | -- | -- | -- |
| The preamp's steps | the span, read before the wire: 260 nm for 47.5 µm | at K = 100 the held point is 21.5 µm of wire better than the free one, so it would stand by the axis unstated | `most_gap` is the override; today's is an order against unrelated contacts |
| The mirror bank's crossing columns | the same: 5 nm for 32.8 µm | K from 1 to 1,000 draws the stated layout | its `left_of`s stay the override |
| The low-offset OTA's X and O | both levels: 220 nm and 2.4 µm | no K changes it | `most_gap` can state it, and the block shouldn't |
| A column between two bands' ends | nothing: the diagram binds what it doesn't mean | none | `unordered` |
| A riser on a via by a row's end | nothing: the format has no such place | none | `unordered` |
| A column that nothing places, once unordered | a tie of the wire length | step 4 makes the tie the decide pass's, in the graph's order: one answer, not a chosen one | `over`, or `most_gap` against a contact |
| A pin piece's length | the bounded edges, which pull the cell's edge in | none | none: the lowering holds it |

**What the language must say:** which relations a designer means (`unordered`
says the others aren't meant), and a place that the objective doesn't prefer
(`most_gap`).

**What the lowering should decide better:** the preamp's steps and the mirror
bank's columns. Both are lowering_objective.md's question 4, and both ports'
statements would go at its step 7. For the preamp that is an inference from two
drawn points, 100 × 260 nm against 47,480 nm, which step 6's table is to
confirm.

**Step 4's ties change none of the four gaps.** None is a tie as found. Ties
matter after `unordered`: a column that only its order against a band placed
stands, once freed, where a tie puts it.

## Steps

Each is a merge request. The thread "Hierarchical Stick" owns Stick's front end
and expansion, and builds steps 1 and 4. The lowering's thread owns the IR and
the lowering, and has [lowering_objective.md](lowering_objective.md#steps)'s
step 4 in flight; steps 3, 6, 7 and 9 are its, change what every pass assembles
or proves, and wait for it to land.

|  | Step | Touches | Owner | Needs |
| -- | -- | -- | -- | -- |
| 1 | `unordered` | the front end; the expansion's fixtures, and its refusal of an unordered column at a row of cells' filled layer | the Hierarchical Stick thread | nothing |
| 2 | The blocks adopt it | three blocks | each block's port | 1 |
| 3 | The IR's distance | the IR, the lowering | the lowering's thread | the lowering's step 4 |
| 4 | `most_gap` | the front end, the expansion | the Hierarchical Stick thread | 3 |
| 5 | The resistor preamp states its steps by it | a block | the block's port | 4 |
| 6 | A pin piece a pad long | the lowering | the lowering's thread | the lowering's step 4 |
| 7 | A row of cells' reserved layers held by the lowering | the lowering | the lowering's thread | the lowering's step 4, and 1 |
| 8 | The kin, deferred | as each needs | as each needs | a block that needs one |
| 9 | A distance that no separation meets, a conflict, deferred | the lowering | the lowering's thread | 3 |

1. **`unordered`.** stick_format.md's "Columns", "Row ends", "What the order
   binds" and "Each variant checks", with the rule of thumb, the column's lane
   and both cases of a row of cells; the front end's reading, printing and
   checks, and `Variant.bound` without the pairs. The expansion's orders,
   withins and refusal of ends placed the other way read `Variant.bound` and
   don't change. Its refusal of an unordered column at a row of cells' filled
   layer is the one change beyond the front end
   ([above](#unordered-a-column-that-passes-a-band-where-its-joins-put-it)).
   *Acceptance:*

   - a check fixture for each refusal: a band of another frame, one that the
     column doesn't reach, a rail that it joins, a cleared row, and two paired
     columns that name different bands;
   - a variant fixture whose bound pairs lack the unordered one, and an
     expansion fixture whose graph holds no order and no within for it;
   - a fixture of Ledare's own, lowered and drawn, with a column on a gate via
     less than half its width outside a row's end;
   - of rows of cells, modelled on `cells_outside_ends.stk`: a column unordered
     against a row on a layer that its cells leave open, lowered and drawn over
     them; two on a layer that a cell fills, each refused by the expansion at
     the column's place, one that could stand beside the cells and one that
     `over` fixes across their reserved interior; and one on a pin short of the
     row's edge, refused by the expansion as an ordered one is;
   - of symmetry over cells: two paired columns unordered against an image pair
     of rows of cells under a `half_turn`, lowered at mirror places, and the
     same pair refused where the two name different bands;
   - every block's layout golden and expansion golden byte for byte.

2. **The blocks adopt it,** one merge request each, requalified against its
   unchanged spec. *Done:* the three blocks below have adopted it. *Acceptance:*
   the block's own cell byte for byte, or the MR names each column that moved
   and what places it now.

   - **The double tail:** one definition of each riser, on its via on both PDKs.
     *Expected:* sky130A's cell the same size, two m2 shapes fewer, DRC and LVS
     passing, the symmetry test's nearest point 78.9 % where it is 78.8 %;
     gf180mcuD's cell the same; 22 of 42 size variants where 19 draw. *Built:* C
     and D each one column, `unordered = [latch_n, input]`, in brackets with
     MD11's gate via on both PDKs: sky130A's cell the same size, two m2 shapes
     fewer, DRC and LVS passing, the symmetry test's nearest point 78.8 % where
     it was 78.7 %; gf180mcuD's cell the same, byte for byte; 22 of 42 size
     variants where 19 drew, sky130A's first tail at twice its length lost and
     gf180mcuD's four returned, as measured above.
   - **The Miller OTA:** *Expected:* 11 of 24 size variants where 3 draw;
     gf180mcuD's cell the same; sky130A's the same but `y_lane`, 45 nm away at
     equal levels. *Built:* `miller_free7.txt`'s pairs, each column's
     `unordered` in each core that has it: gf180mcuD's cell the same, byte for
     byte; sky130A's the same but `y_lane`, 45 nm to the right, every symmetry
     comparison's ratio to its limit the same to three figures and the sign-off
     unchanged; 11 of 24 size variants where 3 drew, the probe's eleven.
   - **The resistor preamp:** its tail columns placed by a statement of their
     own, an `over` or the order that the design means, then unordered against
     the reference ([Risks](#risks)). *Expected:* 2 of 6 size variants where 1
     draws. Its `require` keeps the finger counts that the diagram is written
     for. *Built:* each tail column `over` the outer tail contact of its half of
     the upper tail row, where it stood, and unordered against the replica and
     the reference, whose ends the tail rows outrun at longer bias devices: 2 of
     6 size variants where 1 drew, the bias devices twice as long regained; its
     cell 175 nm shorter for the outputs' straps' own width, in the same merge
     request, the tail columns where they stood.

3. **The IR's distance:** graph.proto's message, graph.py's, both conversions,
   the reading's refusals, and the rows in every pass. *Acceptance:* a lowered
   fixture whose two columns the bound draws nearer; a bound that the layout
   meets drawing the same cell, among the fixtures' invariant tests; a bound
   that contradicts the differences refused as the solve's conflict that names
   it, and one that leaves the two items no order that holds refused as
   `Unproven`, the distance named in each relation's path; every golden byte for
   byte.

4. **`most_gap`:** the word, its checks, and the expansion's statement of it.
   *Acceptance:* check and expansion fixtures; every golden byte for byte.

5. **The resistor preamp:** two `most_gap`s for its four `left_of`s.
   *Acceptance:* its layout golden byte for byte, as the probe drew every track
   and column in its place. No longer needed: the diagram dropped the four
   `left_of`s at step 7 of [lowering_objective.md](lowering_objective.md), whose
   lengths draw the steps by the axis unstated, at K = 100; a change of K past
   about 180 would need this step again.

6. **A pin piece a pad long.** *Acceptance:* a fixture whose pin piece the rule
   lengthens, and a parent that lands on it; the goldens that move are the three
   gf180mcuD cells' input stubs, or the MR explains each other; Hierarchical
   Stick's fixture child then writes `g` as `pin = "bottom"`.

7. **A row of cells' reserved layers held by the lowering.** No routed metal
   over a row of cells' bound on a layer that it stands for, but on a pin of the
   row on that layer or within the pad of a via that lands on one, proved for
   every wire, ordered or not. Then step 1's refusal goes, and stick_format.md's
   second case reads as a side that the solve chooses. *Acceptance:*

   - a column that `over` fixes, whose run crosses a row of cells' reserved
     interior where no drawn shape contests it, every relation between the two
     contradicted: refused by the lowering, naming the column and the row, where
     today it is returned and fails at `finish`;
   - a column that can move, unordered against the row, lowered and drawn beside
     the cells;
   - every landing that is legal today still lowers: a column on a pin on the
     pin's own layer, a via at a pin from a layer that the cells leave open, a
     cell's rail continued, with every golden byte for byte.

   *Built:* the rule as `finish` reads a cell's fill (decisions/routing.md, "A
   row of cells' cells hold the routing's metal off the layers that they fill,
   ..."): on each layer that the PDK fills and a cell doesn't leave open, what
   of that cell's box its fill may reach, the box within the fill's ring at its
   edge, and none of a cell under twice the ring across, the rows' placement
   giving each cell with the bound, its instance, its box and the layers that it
   fills (`Object.cells`), but a subcell, whose box is no block's; the blocks
   inside a subcell give entries of their own, each where it stands, which
   Hierarchical Stick added after this. Over it a shape stands within one of the
   row's pins on its layer, but on each side where the pin reaches the region's
   edge, or the proof refuses it, `By::Reserved`; the drawing checks it again as
   drawn, and the completion offers the shape's relations to the bound where the
   differences prove neither, a choice via's at every way of its cuts. Two
   readings differ from the step's words: the region is each cell's, not the
   bound's, as a rail continued from one cell to the next crosses the seam
   between them, which no cell's fill reaches (the expansion's `cells_lowered`),
   and on gf180mcuD the fixtures' small cells have no fill on a metal, where
   `finish` takes their landings through layers that they fill; and "within the
   pad of a via that lands on one" is the via's pad on the pin's layer, within
   which its cut stands, on a layer that no fill reaches, not a stack's pad on a
   filled layer between, which stands over the cell, as `finish` refuses on
   sky130A. The expansion's refusal is removed, and `cells_unordered_filled.stk`
   and `cells_unordered_over.stk` now expand; the acceptance's two columns are
   `cells_unordered_beside.stk`, drawn left of X5 on both PDKs by an order on m3
   that the completion took, and `cells_unordered_across.stk`, refused on both,
   naming the column's run, `row.wide` and X5, every relation ruled out; both
   expand on sky130A too (`fixtures_sky130A_golden.txt`), and
   `cells_mixed_layers.stk` lowers a column over a cell that leaves its layer
   open beside one that fills it. The lowering's own tests (passes_tests.rs,
   `reserved_cells`) lower a column in the seam between two cells, a via at a
   pin from a layer that the cells leave open, a rail continued across the seam,
   a column over a cell of a mixed row, and a choice via at two cuts beside a
   cell, and refuse a stack's pad on a filled layer. Of the 61 drawings of
   layouts that place rows of cells, 60 draw byte for byte, the 61st
   `chain_fixture`'s `vias` on sky130A, whose m5 column's via at its cell's rail
   height, which no written order keeps beside the cell, now keeps m5's 1.6 um
   from the row's bound, 20 nm more than the solve stood it, its DRC and LVS
   passing (decisions/routing.md, the entry above). One lowering test's via, on
   an upright rail pin whose wire runs over its cell on m2, which the cell
   fills, draws on a bound of no cells, as it tests the rail's window.

8. **The kin,** each when a block needs it.

9. **A distance that no separation meets, a conflict.** A bound that leaves its
   two items no order that holds is the solve's conflict, which names the
   distance, where step 3 fails it as `Unproven`. It needs an exact separation
   of the two items' shapes in the model, the space that their metal asks
   between them, not an object-level order: an order holds all of an object's
   shapes on its layers apart together, which can be stricter than what the
   shapes' legality asks, so that requiring one could make a legal layout a
   false conflict (the review of step 3's merge request). *Acceptance:*

   - the low-offset OTA's probe at its too-tight bound, X and O at most 600 nm
     apart (`lo_free.stk`, [the appendix](#appendix-the-measurements)), and the
     lowering's fixture of two columns held at most 0 apart, which step 3 fails
     as `Unproven` (passes_tests.rs, `distances`), each the solve's conflict
     naming the distance;
   - no layout that draws today becomes a conflict;
   - every golden byte for byte.

## Risks

- **An unordered column stands where a tie puts it,** where nothing else places
  it. The preamp's tail columns, freed against the reference, moved from ∓1.74
  µm to ∓0.895 µm, over the reference's devices, at the same span and wire
  length. The format's rule of thumb says what such a column takes, and step 2's
  acceptance names each column that moves ([Decided](#decided), 8).
- **A column over a child on a layer that the child fills.** Nothing in the
  lowering kept an unordered column off a row of cells' bound, and a space of
  the bound's own wouldn't for a column that can't move. Step 1 refused the pair
  in the expansion, and step 7 made the lowering hold it and lifted the refusal.
- **`clear` rests on the written orders.** A column unordered against a cleared
  row could be drawn over it, which `finish` refuses late. Step 1's check
  refuses it on the text.
- **A size that draws isn't a size that qualifies.** The regained variants pass
  `finish`. Their specs aren't run.
- **The double tail's riser on its via loses a sky130A variant** that the jog
  draws, the first tail twice as long, where the via falls over M1's gate. Four
  gf180mcuD variants return. The block chooses.
- **More open choices for the solve.** Unordered pairs leave the lowering more
  to complete. The Miller OTA took the same work with and without, 4.14 and 2.05
  units.
- **A loose `most_gap` is a number without a rule behind it.** Its `why` says
  what place it selects.
- **The pin rule moves three gf180mcuD goldens** whose pins no parent lands on.

## What it changes of the decisions

No entry is edited by this proposal; each step edits those that it changes.

- [stick_format.md](../../stick_format.md): "Columns" and "Row ends" (step 1),
  "Stating a choice" (step 4), "Each variant checks" (both), "What a stick
  diagram does not say", whose list of distances gains `most_gap` (step 4).
- [decisions/routing.md, Stick diagrams](../../internal/decisions/routing.md#stick-diagrams):
  - a new entry for `unordered`, which names both cases of a row of cells, the
    column's lane and the rail that it may not name, with the group brackets
    among its rejected alternatives (step 1);
  - "A column written within a band's ends is held there by the IR's own
    relation, ...": that an unordered column takes none (step 1);
  - a new entry for `most_gap` (step 4), and "A diagram names some of a set's
    contacts or gate straps by their distance from the frame's axis, ...", whose
    rejected `near` gave as its reason that the IR states no distance (step 3);
  - "A block whose pins a parent lands on draws its pin columns a via's pad
    wide, ...": that the lowering holds the piece a pad long (step 6);
  - "A wire or a strap lands on a row of cells' pins ...": that the lowering
    holds a reserved layer's exclusion for every wire, where a stated order held
    it for a row's own track alone (step 7, done, with a new entry in The
    lowering, "A row of cells' cells hold the routing's metal off the layers
    that they fill, ...").
- [decisions/routing.md, Routing on placed terminals](../../internal/decisions/routing.md#routing-on-placed-terminals):
  the IR's distance, beside the within (step 3), and its failure where no order
  holds its two items apart, a conflict (step 9).
- [stick.md](stick.md), "Open questions", "A column between two bands' ends,
  whose order the rows' placement decides": closed by step 1.
- [stick_blocks.md](stick_blocks.md#what-a-picture-says-that-a-stick-diagram-cant):
  the rows that the steps close.
- [decisions/blocks.md](../../internal/decisions/blocks.md): the Miller OTA's
  and the resistor preamp's entries on the sizes that don't draw (step 2).

## Open questions

None. The eight that this proposal asked are [decided](#decided). Whether the
resistor preamp keeps a statement of its steps once the objective trades the box
against the wire is lowering_objective.md's question 4, and its step 7's to act
on.

## Not chosen

- **A pull toward the axis or toward a partner,** a level of the objective for
  the pairs that a diagram names. It needs no number and holds at any size. It
  is an objective by block, which lowering_objective.md rejects as the lowering
  modelling specs, and placed above the span it would spend without bound on
  every level below it, which is the fault that this gap began with.
- **A word for the axis,** `near_axis(column, length)`: a column that a
  statement pairs with itself is on the axis already.
- **`exact_gap` between the two columns,** the picture's distance as written: a
  PDK's figure in the diagram, by a table, where a loose bound draws the same
  cell.
- **`over` without its join,** a column on a contact that its wire doesn't take:
  neither block's place is a contact's. The preamp's steps stand 0.14 µm from
  the axis and the OTA's columns 0.515 µm, between contacts.
- **`left_of` against contacts with a narrower clearance:** it would still hold
  a window that the row's contact pitch sets.
- **Group brackets in `columns`,** `[left_end(tail), vdd_left, inn_left]`, the
  entries standing among each other as a wire's do. They are positional and need
  no new word. But one group frees all its columns against all its ends alike,
  and no list of groups says what the Miller OTA's sky130A core needs
  ([Decided](#decided), 1).
- **`unordered` of one of a band's ends alone:** a within with an open edge in
  the IR, for a side that a column left of the axis never meets.
- **`near(a, b, length)` as the bound's name:** it reads well, and stands
  outside the gap statements' family, where `most_gap` says its sense beside
  `least_gap` and `exact_gap`.
- **`most_gap` left unbuilt until the objective's question 4 is measured,** as
  its one user may go then: the override would be missing meanwhile, and the
  preamp's steps would stay held by an order against unrelated contacts.
- **The low-offset OTA's columns held at its picture's place:** its coupling
  match fails there, at 499 % of the limit.
- **"Outside" meaning the column's centre line at or beyond the end,** as
  "within" holds its centre line. It would close the half width with no
  statement, but it could move every block's columns that stand beside a row,
  and it doesn't serve a size that swaps two ends.
- **A refusal of an unordered column that no join places.** The first review
  asked for one of a column that is unordered against every band that it reaches
  and has no `over`, no bracketed landing and no gate via. It wouldn't have
  caught the case measured: the preamp's tail columns stand in brackets with
  four rows' tail contacts and stay ordered against every other band that they
  reach, and still moved, within the contacts' range, on a tie. One wide enough
  to catch them, any unordered column whose joins give it a range, would refuse
  the Miller OTA's `vdd` and `out` columns on sky130A, which no join places and
  which didn't move.
- **A side chosen by a formula of the sizes,** under `when`: the diagram would
  repeat the rows' placement's arithmetic, per PDK.
- **The expansion choosing each side from the placed rows,** silently, where a
  column's joins place it: the text would no longer mean what it shows.
- **A column bound only against the bands that it joins,** by default: a supply
  column would be free to stand over the rows that it passes, and `clear` rests
  on those orders.
- **The pin's length stated in the diagram,** a `pin_length`: a second table of
  a PDK's figure beside `width`'s in every child that a parent lands on, whose
  lack would show as a conflict in the parent's lowering.
- **The pin's length held for every pin, whatever its width:** it would ask 1.18
  µm of each sky130A m4 pin, a via4's pad, and lengthen three sky130A cells'
  input stubs that are too narrow to land on.
- **One statement that a parent lands on a pin,** from which the lowering would
  size the piece both ways. It would replace the `width` that the pin's decision
  chose, and ask the lowering to size a segment's width, which the expansion
  gives today. The rule above asks nothing of the diagram that it doesn't write
  already.
- **A pin that is the whole column,** as the fixture writes it: the column spans
  the cell and takes its layer's lane from every row that it passes.

## Appendix: the measurements

At a9eb436f8, on the declared variants unless a size variant is named. Lengths
are nm unless a unit is given; the span and the wire are the objective's levels
as a drawing reports them.

**The probes** are published, never to be merged, on the branch
`t3/proposal-stick-column-places-probes` at
daa4e208a568f7586624987329272ee9ab565d68: main at a9eb436f8, the commit
measured, with `scratch/column_places/` added, each target tagged `manual`. Its
README gives every command below with its inputs, how each patch applies, and
what the study's runs wrote (`recorded/`), to hold a rerun to. A fresh checkout
of the branch reran, each as recorded: the pins' census, byte for byte; the
resistor preamp's merged, free and held drawings; the double tail's three
drawings on sky130A and its symmetry report with the risers on their vias; and
the resistor preamp's size variants. The preamp's held steps and the double
tail's freed risers were rerun at this commit, the others at the one before it,
which lacks the seventh list of the Miller OTA's and its results alone. The
probes change nothing of what the tree draws while their pairs are empty:

- **`lowering_probes.patch`** (graph_footprints.rs, where a pass states its
  withins): for each pair that `PROBE_MOST_GAPS` or its constant names, two
  nodes' x at most a distance apart, which is `most_gap`'s meaning; and with
  `PROBE_PIN_LENGTH`, each exported vertical segment's ends at least a distance
  apart.
- **`free_ends_expansion.patch`** (orders.rs): each pair of a column and a band
  that `STICK_PROBE_FREE` or its constant names takes no order and no within,
  and no part in the refusal of two ends placed the other way, which is
  `unordered`'s meaning.
- **The scripts:** `draw.sh` draws a block from any diagram file by
  `//framework_tests:stick_draw_report` and writes its draw report;
  `variants.sh` draws a block's size variants by updating its golden in place,
  keeps the result and restores the golden; `symmetry.sh` builds a layout's
  symmetry report as the build's actions draw it, its pairs written into the
  patches' constants, as an action reads no environment, and restored after;
  `pins.sh` is the census. `show.py`, `compare.py`, `tracks.py`, `count.py` and
  `census.py` read what they write.

```sh
git fetch origin t3/proposal-stick-column-places-probes
git checkout daa4e208a568f7586624987329272ee9ab565d68
W=scratch/column_places
$W/pins.sh    # the pins' census, last below, on the tree without the patches
git apply $W/lowering_probes.patch $W/free_ends_expansion.patch
```

**The resistor preamp, sky130A.** `stk/rp_free.stk` is the diagram without its
four `left_of`s.

```sh
RP=blocks/resistor_preamp/resistor_preamp.stk
$W/draw.sh resistor_preamp sky130A $RP rp_base
$W/draw.sh resistor_preamp sky130A $W/stk/rp_free.stk rp_free
PROBE_MOST_GAPS='outp_step@o0,outn_step@o3,340;inp_step@i0,inn_step@i3,280' \
  $W/draw.sh resistor_preamp sky130A $W/stk/rp_free.stk rp_most_340_280
for n in 600 1320 2000 4000 6000; do
  PROBE_MOST_GAPS="outp_step@o0,outn_step@o3,$n;inp_step@i0,inn_step@i3,$n" \
    $W/draw.sh resistor_preamp sky130A $W/stk/rp_free.stk rp_most_$n
done
python3 $W/show.py $W/out/rp_free.txtpb outp_step inp_step outn_step inn_step
python3 $W/compare.py $W/out/rp_base.txtpb $W/out/rp_most_600.txtpb
python3 $W/tracks.py $W/out/rp_base.txtpb $W/out/rp_free.txtpb
```

| Drawn | Outputs' and inputs' steps | Cell, µm | Area, µm² | Span | Wire | Work, units |
| -- | -- | -- | -- | -- | -- | -- |
| As merged (`rp_base`) | ∓170, ∓140 | 17.78 × 43.475 | 772.99 | 43,425 | 530,215 | 4.27 |
| No `left_of` (`rp_free`) | ∓3,290, ∓3,260 | 17.78 × 43.215 | 768.36 | 43,165 | 577,695 | 4.12 |
| No `left_of`; the outputs' steps at most 340 apart and the inputs' 280, or each pair at most 600, 1,320, 2,000, 4,000 or 6,000 (`rp_most_...`) | ∓170, ∓140 | as merged | as merged | 43,425 | 530,215 | 4.29 to 4.56 |

With a bound, every track and column stands where the merged cell has it
(`compare.py`). Of the 260 nm, 190 are between the crossing's lowest track and
the quad's tracks, and 70 above the crossing (`tracks.py`). Commit 1d27eae06
measured the symmetry test: 4 mismatches without the orders, up to 5.04 times
the tolerance, and none with them, the nearest point at 19.1 %.

**The low-offset OTA, sky130A.** `stk/lo_free.stk` is the diagram without the
one cut at the upper pair row's two landings, "no cuts" below. The coupling is
each pair drain's to `tail`, a finger, M1's and M2's, and their difference in %
of the symmetry test's limit: the line `group M1/M2 same coupling` of a symmetry
report.

```sh
LO=blocks/ota/ota_low_offset.stk
$W/draw.sh ota_low_offset sky130A $LO lo_base
$W/draw.sh ota_low_offset sky130A $W/stk/lo_free.stk lo_free
for n in 600 1030 2000 8000; do
  PROBE_MOST_GAPS="X@x1,O@out1,$n" \
    $W/draw.sh ota_low_offset sky130A $W/stk/lo_free.stk lo_free_most_$n
done
for n in 1030 2000; do
  PROBE_MOST_GAPS="X@x1,O@out1,$n" $W/draw.sh ota_low_offset sky130A $LO lo_base_most_$n
done
T="blocks/ota ota_low_offset_sky130A"
$W/symmetry.sh lo_base $T - -
$W/symmetry.sh lo_free $T - - $LO $W/stk/lo_free.stk
$W/symmetry.sh lo_free_most_2000 $T 'X@x1,O@out1,2000' - $LO $W/stk/lo_free.stk
$W/symmetry.sh lo_base_most_2000 $T 'X@x1,O@out1,2000' -
$W/symmetry.sh lo_base_most_1030 $T 'X@x1,O@out1,1030' -
```

| Drawn | X, O | Cell height, µm | Area, µm² | Span | Wire | Coupling, fF | Apart |
| -- | -- | -- | -- | -- | -- | -- | -- |
| As merged (`lo_base`) | ∓5,925 | 39.43 | 3,416.6 | 39,125 | 1,258,445 | 0.5222, 0.5271 | 32.0 % |
| No cuts (`lo_free`) | ∓4,620 | 39.49 | 3,421.8 | 39,185 | 1,259,705 | 0.5175, 0.5283 | 70.5 % |
| No cuts; X and O at most 1,030, 2,000 or 8,000 apart | ∓515 | 39.71 | 3,440.9 | 39,405 | 1,262,145 | 0.4075, 0.4814 at 2,000 | 498.9 %, fails |
| As merged; at most 2,000 apart | ∓645 | 39.65 | 3,435.7 | 39,345 | 1,261,125 | 0.4106, 0.5138 | 682.3 %, fails |
| As merged; at most 1,030 apart | ∓515 | 39.71 | 3,440.9 | 39,405 | 1,262,145 | 0.4069, 0.4803 | 495.8 %, fails |
| No cuts; at most 600 apart | refused: X's and O's metal 3 lack a proven separation |  |  |  |  |  |  |

The cell is 86.65 µm wide in each. The picture stood X and O at ±515 with 39 %
(commit 2101f3eef). The symmetry test's nearest mirror comparison, the inputs'
capacitances to `vdd`, is 16.9 % as merged, 17.0 % without the cuts and 20.8 %
with the columns by the axis.

**The Miller OTA.** `lists/miller_free7.txt` frees the incidental pairs: `vdd`'s
columns against the tail, the input and the source rows and the two `vss` rails
that they pass; the inputs' columns against the tail and the source; `out`'s
against the source and the five rails that its entry names, none of which it
joins. Every column stays outside the load and the driver, and `out`'s outside
the input. It is the last of seven lists, each of the first six led to by the
refusals of the one before. The sixth also freed `vdd`'s columns against the
three rails that they join, which `unordered` may not name, and drew the same
variants and cells.

```sh
MO=blocks/miller_ota/miller_ota.stk
for n in 1 2 3 4 5 6 7; do
  $W/variants.sh miller_ota_size_variants_golden free$n "$(cat $W/lists/miller_free$n.txt)"
done
for pdk in gf180mcuD sky130A; do
  $W/draw.sh miller_ota $pdk $MO miller_${pdk}_base
  for n in 3 4 6 7; do
    STICK_PROBE_FREE="$(cat $W/lists/miller_free$n.txt)" \
      $W/draw.sh miller_ota $pdk $MO miller_${pdk}_free$n
  done
  python3 $W/compare.py $W/out/miller_${pdk}_base.txtpb $W/out/miller_${pdk}_free7.txtpb
done
python3 $W/show.py $W/out/miller_sky130A_free3.txtpb out_left vdd_left
```

|  | gf180mcuD | sky130A |
| -- | -- | -- |
| Size variants drawn today | 3 of 12 | 0 of 12 |
| ... with the seventh list | 7 of 12 | 4 of 12 |
| Regained | the input and the bias, each at twice the fingers and at twice the length | the same four |
| Still refused: a finger more, which the rows can't place | 3 | 4 |
| Still refused: `vdd`'s or `out`'s column can't stand outside a wider row that it must | the load at twice its fingers and its length | the load and the driver, at twice each |
| Its own cell, with the seventh list | every track and column in its place | the same but `y_lane`, 45 nm away |
| Work, as merged and with the list | 4.135, 4.135 | 2.040, 2.053 |

Its pictures drew 11 of the 24. With the third list, which frees `out`'s and
`vdd`'s columns against the input and the load too, sky130A's own cell drew them
over those rows, the wire 462,850 where it is 469,270, and `finish` refused it
on `clear("input")` and `clear("load")`.

**The resistor preamp's size variants.** `lists/rp_free.txt` frees its tail
columns against the reference, the loads and their body.

```sh
$W/variants.sh resistor_preamp_size_variants_golden free1 "$(cat $W/lists/rp_free.txt)"
STICK_PROBE_FREE="$(cat $W/lists/rp_free.txt)" \
  $W/draw.sh resistor_preamp sky130A $RP rp_base_free
python3 $W/show.py $W/out/rp_base_free.txtpb tail_left tail_right
```

The bias devices at twice their length then draw, 17.78 × 43.28 µm: 2 of 6 where
1 draws, as its picture drew. At its own sizes the freed columns stand at ∓895
where they stand at ∓1,740, at the same span and wire.

**The double tail.** `stk/dt_onvia.stk` writes each riser once, in brackets with
its gate via on both PDKs, and `lists/dt_free.txt` frees the two risers against
the input row and the NMOS latch.

```sh
DT=blocks/double_tail/double_tail.stk
FREE="$(cat $W/lists/dt_free.txt)"
for pdk in sky130A gf180mcuD; do
  $W/draw.sh double_tail $pdk $DT dt_${pdk}_base --check
  $W/draw.sh double_tail $pdk $W/stk/dt_onvia.stk dt_${pdk}_onvia_nofree --check
  STICK_PROBE_FREE="$FREE" \
    $W/draw.sh double_tail $pdk $W/stk/dt_onvia.stk dt_${pdk}_onvia_free --check
  python3 $W/show.py $W/out/dt_${pdk}_onvia_free.txtpb c d
done
$W/variants.sh double_tail_size_variants_golden onvia_free "$FREE" $DT $W/stk/dt_onvia.stk
for pdk in sky130A gf180mcuD; do
  $W/symmetry.sh dt_base_$pdk blocks/double_tail double_tail_$pdk - -
  $W/symmetry.sh dt_onvia_$pdk blocks/double_tail double_tail_$pdk - "$FREE" \
    $DT $W/stk/dt_onvia.stk
done
$W/bazel.sh run //scratch/column_places:shapes -- \
  $PWD/$W/out/dt_base_sky130A_cells.binpb $PWD/$W/out/dt_onvia_sky130A_cells.binpb
```

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| As merged | risers at ∓3,100 beside their vias; 10.82 × 16.365 µm; wire 201,040; DRC and LVS pass | risers at ∓3,600 on their vias; 15.31 × 17.98 µm |
| On the via, within the input's ends | a conflict: 0.115 µm lacking | as merged |
| On the via, unordered against the input and the NMOS latch | risers at ∓3,060; the same box; wire 201,000; DRC and LVS pass | every track and column in its place |
| Metal 2, merged and unordered | 110 and 108 shapes, 22.745 and 22.695 µm²; each cut layer the same |  |
| Symmetry's nearest point, `clkb` to the outputs | 78.8 % and 78.9 % | 47.1 % and 47.1 % |
| Size variants, merged and unordered | 13 and 12 of 21: the first tail at twice its length is lost | 6 and 10 of 21: the switches, both latches and the second tail, each at twice its fingers, return |

**The pins' census** (`pins.sh`, above). The 74 layouts of `//blocks` and of
Ledare's fixtures in `ledare/tests/stick_block_test`, 61 cells, each pin against
the pad on its layer of the via from the next metal: 410 cases.

|  | gf180mcuD | sky130A |
| -- | -- | -- |
| A via3's pad on metal 3, across and along | 280 × 380 | 320 × 380 |
| Metal 3 pins, and the shortest | 149; 590 (the fixture's `g`), then 650 | 130; 410 (the current mirror's `iin`), then 815 |
| Pins too short for the pad | 8: the m2 stubs of `inp` and `inn`, 285 long, in the OTA, the fast OTA and the double tail | 11: the same stubs, 145 long and 140 wide; and the fixture's grandparent's three m4 pins against a via4's 1,180 |
| Pins too narrow for it | 2, the double tail's on metal 1 | 121: 83 on metal 3 at its least 300, 19 on metal 2, 13 on metal 4 against a via4's, 6 on metal 1 |

**A pin piece's length.** `PROBE_PIN_LENGTH` holds each pin piece's two nodes a
distance apart; the drawn piece is longer by its ends' own metal.

```sh
CM=blocks/current_mirror/current_mirror.stk
$W/draw.sh current_mirror sky130A $CM cm_sky_L0
for n in 380 600; do
  PROBE_PIN_LENGTH=$n $W/draw.sh current_mirror sky130A $CM cm_sky_L$n
done
for n in 0 380 600; do python3 $W/show.py $W/out/cm_sky_L$n.txtpb iin; done
```

The current mirror's cell is 3,585 tall, 3,855 with its `iin` piece's nodes held
380 apart and 4,075 with them 600 apart: 220 nm of the cell's top edge for 220
nm of the piece.
