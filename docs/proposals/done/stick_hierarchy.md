<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: hierarchy in Stick

Status: done. Phases 1, 2 and 3 are merged, Phase 3 as near-IR: a script gains a
diagram's reach in the IR's own words, not Stick's (the user's decisions 25 and
26, [Phase 3](#phase-3-scripts-with-a-diagrams-reach)). Of Phase 1, steps 1 to 9
are merged, with the rows' placement's follow-ups: the buffer and the DAC
comparator are drawn from their diagrams, Ledare's fixtures are diagrams or
place cells by `Cell.place`, and `instance`, `side_by_side` and `connect` are
deleted. Of Phase 2, steps 10 to 12 are merged: a subcell is a `def` of its
block's diagram (Q0, S0); its part, a cut of its block's circuit (S1), placed by
the rows (R), drawn, checked as a cut and flattened as `finish`'s last step (D1,
D2), its chain built level by level at any depth (Q4, N) and drawn alike in a
tool's process (Q5); each record judged by the drawing that made it (D3, D4);
symmetry across a cut (Q8); quarter turns (Q6), with a turned MIM capacitor's or
resistor's figures composed (Q7); and a pin on a strap (Q9). Step 13's trial was
decided by the user as decision 24: the folded cascode stays uncut, and its cut
into subcells is a specimen of `framework_tests` (`folded_cascode_cut`). Of
Phase 3, nine MRs, steps 14 to 22, gave a script children, subcells, frames and
every item of the graph that a diagram's expansion writes, each written as
Stick's chain writes it. Written on 2026-11-20 from a design discussion with the
user, whose decisions are in [The user's decisions](#the-users-decisions), and
from a read of the code that
[What the code does today](#what-the-code-does-today) records. The words that it
introduces are provisional until step 1 settles them with the thread that owns
Stick. Phase 2 was revised on 2026-11-21 by the user's later decisions: a
subcell is a `def` of the block's own diagram, with no target and no schematic
of its own. Phase 3 was revised on 2026-11-22, when the user chose near-IR over
Stick's words in scripts.

## Why

- **Blocks that place blocks are the last of the layouts that stay Python's.**
  [stick_blocks.md](stick_blocks.md) moves every picture's block onto a stick
  diagram, and [procedural_layouts.md](procedural_layouts.md) every layout in
  code onto a script. Both leave a block with children on `layout_py`, "until
  Stick can say it" (stick_blocks.md, Decided, 7). Two blocks compose today, the
  buffer and the DAC comparator, with `Layout.instance`, `side_by_side` and
  `connect`, about 500 lines of `Layout` that no diagram's block uses.
- **A parent's wires are drawn outside the lowering.** `connect` searches for a
  height and draws a trunk and its vias itself. So the buffer tries each net at
  two cuts by drawing itself up to six times, and what the lowering proves of a
  leaf's wires, their spacing, their cuts and their statements, nobody proves of
  a parent's.
- **What a parent's layout means is checked by its own test.** That the DAC
  comparator's arrays are mirror images and that their top plates meet the
  comparator's inputs is `dac_comparator_layout_test.py`'s to check, where a
  leaf states symmetry in its diagram and the framework checks it.
- **A block is the only unit that a layout can be cut into,** and a block costs
  a schematic module, parameters, requirements, a bench and a spec. An
  arrangement that needs one more level than a diagram has, or a solve that has
  grown slow, has no cheaper cut.
- **A script and a diagram share less than they could.** They share the rows'
  words and the statements' words; a script writes its routing in the IR's own
  things, so a block that needs a loop for a bus gives up tracks and columns to
  get it. Phase 3 found no block that needs that loop yet, and closed what a
  script couldn't reach instead.
- **No level of raw geometry is planned** (the user's decision of 2026-11-20, in
  the thread that builds procedural_layouts.md): the IR, and so Stick and
  scripts, is to cover composition and passives, and the last resort is a cell
  drawn elsewhere.

## The aim

A block that places other blocks writes a stick diagram, as a leaf does: its
children stand in rows, its wires are tracks and columns on their pins, and the
lowering draws them. A block whose layout is better cut into pieces writes
subcells, `def`s of its own diagram that are solved alone and cost nothing but a
pin for each net that crosses the cut. A script can write whatever a diagram
can, in the IR's own words where Stick's are conveniences, and keeps what only a
script can do.

## Scope

Three phases, in this order:

1. **Child blocks in Stick:** a row of cells, its words, its placement, its
   lowering, the build and the drawing step, and the ports of the buffer and the
   DAC comparator, after which `instance`, `side_by_side` and `connect` go.
2. **Subcells:** a `def` of the block's own diagram that draws a cut of the
   block, solved alone and placed as a cell; the build's chain for each, bounded
   by the block's `subcell_depth`; what a subcell is checked against.
3. **Scripts with a diagram's reach:** children, subcells, frames and every item
   of the graph that a diagram's expansion writes, in a script's own words, the
   IR's (near-IR). As first written, Stick's words in a script, beside the IR's.

Out of scope, each to be designed when a block needs it:

- **Digital logic.** It is to use a digital flow, never this solver (the user's
  decision 7); its result composes as a cell drawn elsewhere.
- **Arrangements that no splitting side by side and one above the other makes,**
  as a pinwheel, and anything about an inductor. A cell drawn elsewhere, with a
  small contract for its pins and edges, is the last resort.
- **Guard rings around cells,** which [Later](#later) describes as far as the
  discussion took them.
- **Passive leaves,** the RC low-pass and the CDAC, which still draw with
  `Layout`'s direct API: an assessment of them against today's Stick was
  proposed and has not been run.

## The model

- **A row of cells is a band of rigid things.** Each has a box, pins, and the
  layers that it blocks or leaves open. The row stacks among a frame's rows,
  takes tracks, and its pins are joined as a passive row's terminals are. It may
  stand beside rows of transistors.
- **Any number of rows stack.** Three cells one above the other are three rows
  of a frame, each of one cell. A diagram holds two levels, frames side by side
  and rows stacked in each, so a stack beside a tall cell is two frames, and a
  stack at one place in a row of a larger stack is a subcell.
- **A cell is a child block's or a subcell's.** A child's is the cell that its
  own target drew, given as data, as today
  ([decisions/layout_library.md, Hierarchy and pins](../../internal/decisions/layout_library.md#hierarchy-and-pins)).
  A subcell's is the cell that a `def` of the block's own diagram drew.
- **One solve for the block's own layout, and one per def placed in the
  variant.** The lowering moves a row of cells as it moves any row and never
  looks inside a cell. A block with no subcells is one solve, as today.
- **Where to cut is the designer's choice.** Rows and frames of one
  `layout(...)` are solved together. A subcell is a cut, written where a solve
  is slow or the pieces are naturally apart. Two cuts are forced: a child block
  is always rigid, as the cell placed must be the one that its own tests check,
  and an arrangement deeper than frames of rows needs a subcell, as the lowering
  holds two levels in a solve.

| What | Solved | Costs |
| -- | -- | -- |
| Rows and frames of one `layout(...)` | together | nothing |
| A subcell | alone | a `def` in the block's diagram, a pin for each net that crosses |
| A child block | alone, in its own target | a module, parameters, requirements, a spec |

This is the rule that a child's layout never depends on its parent
([decisions/layout_library.md, Composition](../../internal/decisions/layout_library.md#composition)),
kept, and applied one level further down.

## Phase 1: child blocks in a diagram

### The words

| Word | Means |
| -- | -- |
| `cells(pattern, mirrored = [], turned = {}, above = [], below = [])` | A row of cells: the schematic's instances by name, left to right, `\|` the axis, as a row's pattern. `mirrored` lists those mirrored left to right; `turned` gives a cell's turn counterclockwise, `{"X2": 90}`, of 90, 180 or 270; a list is the shorthand for half turns, `["X2"]` is `{"X2": 180}`, as on a row of resistors. |
| `contacts(row, net)` on a row of cells | Every pin of the row's cells on the parent's net `net`, read through the schematic's connections, as it names a passive row's terminals of a net. |
| `meet(a, b)` | Two sets of pins of rows that abut stand at one place across and are joined by touching. |
| `nets = schematic()` on a symmetry statement | The nets' images that the schematic's pairs give, where a diagram can't list them. |
| `pass_through(row, ...)` | Each port of this block that nothing in the diagram pins takes the rows' cells' pins of its net, where they stand. |
| `exclude_fill(row, ..., why = )` | Today's `Layout.exclude_fill`. |

Everything else is today's: `left(row)` and `right(row)` name a row of cells'
halves, `exact_gap(a, b, 0)` abuts two rows, `column(over = contact_set(...))`
stands a column on a pin, a symmetry statement pairs the cells of a mirrored
row.

### The buffer

It replaced `buffer_layout.py`, 55 lines with a loop that drew the buffer up to
six times, with `blocks/buffer/buffer.stk` (step 7):

```python
wider = p().second.wn + p().second.wp > p().first.wn + p().first.wp

layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_mid := track(
                            wire("mid", contacts(stages, "mid"), layer = "m4"),
                            when = not wider,
                        ),
                        t_y := track(
                            wire(
                                "y",
                                contacts(stages, "y"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                        t_vdd := track(
                            wire(
                                "vdd",
                                contacts(stages, "vdd"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                        t_mid := track(
                            wire("mid", contacts(stages, "mid"), layer = "m4"),
                            when = wider,
                        ),
                        t_a := track(
                            wire(
                                "a",
                                contacts(stages, "a"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                        t_vss := track(
                            wire(
                                "vss",
                                contacts(stages, "vss"),
                                layer = "m4",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
)
```

`contacts(stages, "mid")` is X1's `y` pin and X2's `a` pin, and the lowering
places each track where every pin that its wire lands on reaches, the pin's
metal holding the via: nothing is written for it. X1's `y` pin runs from its
PMOS's drain up to its top edge, so `mid`'s track stands within that height. The
`y` track lands on X2's `y` pin alone, which runs from X2's PMOS's drain up to
X2's top, so where X2 is the taller it can rise above X1's top. The supplies'
wires land on the inverter's vertical `m3` pins, which span its height; its
horizontal rails are no pins, so the buffer continues no rail. A track keeps its
written order, and no one order draws every second stage that the buffer holds:
`vdd` on top, as this proposal first sketched it, fails at the buffer's own
second stage on gf180mcuD. So `mid`'s track stands on top where the second
stage's widths are no more than the first's and third where they are more, a
selection rule within the range where both orders draw (decisions/blocks.md,
"The buffer's layout is its stick diagram, ..."). The lowering takes two cuts
wherever they fit, so the loop goes.

### The DAC comparator

It replaces `dac_comparator_layout.py`, 142 lines, and what its test checks of
the placement. As drawn (blocks/dac_comparator/dac_comparator.stk, its note left
out):

```python
layout(
    frames = [
        frame(
            columns = [
                left_end(arrays),
                vss_left := column("vss", over = contact_set(left(arrays), "vss"), layer = "m2"),
                left_end(comparator),
                right_end(comparator),
                vss_right := column("vss", over = contact_set(right(arrays), "vss"), layer = "m2"),
                right_end(arrays),
            ],
            rows = [
                comparator := cells(
                    "XC",
                    above = [
                        t_vdd := track(
                            wire(
                                "vdd",
                                contacts(comparator, "vdd"),
                                layer = "m1",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                    ],
                    below = [
                        t_vss := track(
                            wire(
                                "vss",
                                vss_left,
                                contacts(comparator, "vss"),
                                vss_right,
                                layer = "m1",
                                to = ["left", "right"],
                                pin = True,
                            ),
                        ),
                    ],
                ),
                arrays := cells("XP | XN", mirrored = ["XP"]),
            ],
            straps = [
                strap("vss", [contacts(left(arrays), "vss"), vss_left], layer = "m2"),
                strap("vss", [contacts(right(arrays), "vss"), vss_right], layer = "m2"),
            ],
            symmetry = [
                mirror_x(nets = schematic(), columns = {vss_left: vss_right}),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
        meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
        pass_through(comparator, arrays),
        exclude_fill(
            arrays,
            why = """
                the arrays keep the fill out, and their areas, nearer each other than the layer's
                space, merge over the gap between them
            """,
        ),
    ],
)
```

Writing it out, and then drawing it, settled these:

- **A join by touching is written.** The arrays' top plates join the
  comparator's inputs with no wire. Stick joins two things only where a join is
  written, so the statement is `meet`, which also places the arrays: today's
  `_place_under`.
- **A symmetry statement may take its nets from the schematic.** `mirror_x`
  lists its net pairs today. Here they are `topp` and `topn`, `outp` and `outn`,
  and a pair for each bottom plate, whose number follows the array's `bits`,
  which a diagram has no loop to write. `nets = schematic()` is the images that
  the schematic's pairs give (`symmetric("XP", "XN")`). It is written, and no
  default: a net not written stays its own partner, as today, and the mirror
  bank's `mirror_y()`, in a block that declares a pair, keeps its meaning.
- **A child's rail goes on at its own width.** The comparator's supplies are tap
  rails exported to both its edges, each one pin from edge to edge, a rail pin
  to its parent's rows (decisions/routing.md, "A tap rail's `pin = True` with
  both edges in its `to` is one pin from the ..."), and the wire on the rail's
  own layer continues it from its ends at its width (`Segment.continues`, which
  the expansion writes and the lowering continues: "A wire that continues a rail
  continues a tap row's rail or a row of cells' rail pin, ..."). Each run of the
  wire beside the comparator is a pin of this cell, so each supply has two, one
  each side, where the Python drew one from edge to edge over the comparator's
  rail.
- **The ground columns stand on the arrays' pins on the pins' own layer.** The
  arrays' `vss` pins run from each array's bottom edge to its top, and a column
  of the same layer stands on one, its station the pin itself, and goes on up
  from where the pin reaches the row's edge (decisions/routing.md, "A column on
  its run's own layer stands on a row of cells' pin, ..."). Sketched first as m5
  columns over m4 straps, then as m3 columns on the array's m3 pins, neither
  draws on sky130A: m4 is the array's own channel metal, m5 is 1.6 um wide, and
  the column's join with the continued rail, a via at the rail's middle, 0.40 um
  above the arrays where the meet pins them, would put an m3 pad within the
  arrays' bound's space and beside the array's next column. So the array draws
  its `vss` column on m2 (blocks/cdac), the parent's ground column on m2 stands
  on it, and a via1 alone joins it to the m1 rail; and a row of cells' bound
  keeps a wide metal's space from wide metal alone, as an abutting cell's margin
  does (two cells apart across a seam still keep the seam's table's), where it
  had kept m1's and m2's 0.28 um, and m3's 0.4, of every metal of the layer at
  its edge ("An order keeps a shape's wide-metal space from what it faces on its
  layer, ...").
- **`pass_through` says the rest:** `clk`, both pins of `clkb`, `outp`, `outn`,
  every bottom plate, whatever their number, and `topp` and `topn` at the
  arrays' top plates' columns, which reach the bottom edge, where the schematic
  places them. Of a port at an edge, the statement passes its cells' pins that
  reach that edge: passing the comparator's inputs too, which the plates meet
  inside the cell, gave each a second pin, to which the matching check measured
  the arrays' wiring unlike their own cell's (decisions/routing.md, "A row of
  cells has three statements of its own: ...").
- **What the Python's test checked is the diagram's:** the meets place the
  arrays' top plates under the comparator's inputs and the drawing step checks
  that they touch; the mirrored row places the arrays as mirror images about the
  comparator's axis. The Python's guard on a parameter, which refused a
  comparator without its `pins`, is replaced by a check of the geometry: a
  comparator whose inputs stand too near the axis for the arrays is a meet that
  the rows' placement refuses, whatever its parameters, and one without `pins`
  whose default inputs stand where the arrays' top plates can meet them draws.

### What the placement does

The rows' placement takes the children's cells beside the declarations and makes
of a row of cells what it makes of a passive row, an opaque drawing with
terminals:

- **Across:** the cells side by side at the clearance between their shapes
  (`spacing::clearance`, which `side_by_side` calls today), edge to edge where
  both state that they abut there; a mirrored row's halves about the frame's
  axis; a cell that a `meet` names moved so that its pins stand under the
  others'; a row with no `|` with its middle on the frame's axis, as a passive
  row's is, but a lone cell that has an axis of its own with that axis there
  ([Symmetry over cells](#symmetry-over-cells)).
- **Its pins** are contacts of the terminal's kind, named
  `<row>.<instance>.<port>`, each with its metal, so that a via lands anywhere
  within it and a track over the row is held within the pins that it joins.
- **Its bound** stands for the layers that the cells fill and for none that
  every cell of the row leaves open (`leave_open`), so that a parent's wire
  passes over on those alone. A cell's own shapes on a layer that it leaves
  open, as the part of the inverter's `m3` column that is no pin, are objects of
  their nets, as a passive row's metal is, so that a parent's wire and a via's
  pad keep their space from them.
- **Its placements,** each cell's instance and transform, which the drawing step
  writes into the parent's cell.

A frame of cells with a rail, a substrate tie, is placed: the refusal of a rail
where no row has transistors is relaxed for it.

### Symmetry over cells

The schematic's intents and their checks don't change. The symmetry test
compares the block's flat extracted netlist through the schematic's mirror map,
whatever drew the cell
([decisions/verification.md](../../internal/decisions/verification.md#the-symmetry-test)).
What a diagram states is how the symmetry is built, and a cell is rigid: a
statement can compare a cell's pins and can't move them.

- **A pair of instances is a mirrored row's two halves.** The rows' check of the
  schematic's pairs (`check_pairs`) reads a row of cells as it reads a row of
  resistors: an instance that the schematic pairs stands in a row with an axis,
  its image the other of its pair, one of the two in `mirrored`. In a row
  without an axis it is refused, as a paired resistor is today.
- **A cell with an axis of its own has it at its x = 0,** where the fill takes a
  block's axis to be already. It is a child whose module declares pairs; the
  mirror map reads such an instance, in no pair of the parent's, by its module's
  own symmetry. Alone in its row, it stands with that axis on the frame's, and
  not its box's middle, which differs from it in a cell with a column or a frame
  on one side.
- **A cell's pins are a symmetry statement's points, as a row's contacts are.**
  The expansion pairs two sets by where their contacts stand, a window with the
  partner net's window at its mirror place, and a pin's metal is such a window.
  A pin with none there pairs with nothing and is listed, as a contact is.
- **The statement's centre is a pin and its image** where the frame's rows hold
  no contact: of a mirrored row's two halves, or two pins of a lone cell.

In the DAC comparator the comparator has an axis and stands on the frame's, and
`meet` then says how far from it each array stands. Its `clk` has one pin, which
the parent passes through. Wherever that pin stands it is listed and not
refused: the symmetry test leaves out a block's own pin of a net on the axis,
which is on one side where a parent joins it.

### Mirrored and turned cells

A cell stands in any of the eight ways that a mirror and the quarter turns make,
which the cell format's placement holds already. `mirrored` and `turned` say
which: a cell is mirrored left to right first and then turned, so a cell flipped
top to bottom is `mirrored` and `turned` by 180. The cell format mirrors about
the x axis and then turns, so `mirrored` alone is its `mirror` with a turn of
180, as `dac_comparator_layout.py` writes it today. A subcell is mirrored and
turned as a child is (the user's decisions 16 and 17).

- **What a cell states turns with it:** its pins, its bound by layer, the edges
  where it abuts, the layers that it leaves open, and its axis. The parent reads
  them where they stand, so a child's `abut("left", "right")` joins the rows
  above and below it after a quarter turn.
- **Nothing in the parent's wiring names a direction.** A pin is a window that a
  via lands in, however it lies. A rail pin that a quarter turn stands upright
  goes on at its own width along a column, as one that lies across does along a
  track (decisions/routing.md, "A wire or a strap on a cell's rail pin's own
  layer continues the rail from its ends, ...").
- **A turned cell's axis is turned.** A lone cell's axis stands on its frame's
  where the cell is not turned, or turned a half. After a quarter turn the axis
  lies across: the cell stands by its box's middle, as any other, and a
  `mirror_x` lists its pins.
- **A check that reads a placed block's records reads them where its placement
  puts them,** as the source taps' check draws a placed block's rows and taps
  again today. A quarter turn is new to them: no block places a cell so, and
  each check that reads rows, taps or rings, or tells a gate's direction, is to
  pass a fixture that turns one (step 6).
- **A matched group's gates run one way** (`gate_direction`), so a group that
  stands in two cells, one of them turned a quarter, falls short, as it should.
- **A MIM capacitor in a subcell turned a quarter** has its width and length
  swapped in what Magic extracts, which reads its width along x. Ledare knows
  the turn, and states the two figures swapped in the reference that LVS
  compares (the user's decision 8), where today `Devices.orient` refuses such a
  turn. LVS compares a child's cell on its own, so a turned child shouldn't show
  it, which step 6's fixture tries.

### The pad on a pin

The lowering holds a via's pad on a terminal's layer inside the terminal. On
sky130A a via from m3 to m4 is 200 nm with 60 nm of m3 on each side, a pad 320
nm across, a via from m2 to m3 has a pad of 330 nm on m3, and the inverter's m3
pins were 300 nm; `connect` let its pad overhang them. On gf180mcuD the pad is
280 nm on a pin of 280 nm. Step 3 chose:

- **A child that a parent lands on draws its pins a pad wide,** by
  `column(..., width = ...)`: the inverter's m3 pin columns are 330 nm wide on
  sky130A. It changes that child's goldens and nothing of the lowering
  ([decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams),
  "A block whose pins a parent lands on draws its pin columns a via's pad wide,
  ...").
- *Rejected:* **a cell's pin takes a pad that overhangs it,** which the lowering
  would prove apart from what faces it, as `connect`'s checks do. The lowering
  rejects that proof for a row of resistors' terminals, and the fill exclusion
  refuses a parent's metal beyond a child's shapes on a layer that the child
  fills.

### What `finish` and the checks hold

A parent's drawing step states what a Python parent's states: no two boxes
overlap, and no shape of the parent stands over a cell on a layer that the cell
fills. `meet` is checked from the drawn cell, the pins' metal touching on one
net. A symmetry statement over a mirrored row is checked as a leaf's is, the two
cells one cell and its image at equal distances from the axis
([Symmetry over cells](#symmetry-over-cells)). The matching, the
electromigration and the other checks read the cells as they do today.

## Phase 2: subcells

### What a subcell is

A subcell is a top-level `def` of the block's own diagram, which draws some of
the block's devices or places some of its children, and ends in pins as a leaf's
diagram does. It takes no arguments, defaults or decorators. Its body is an
optional docstring, optional formulas, then `return layout(...)`. A row of cells
of the block's `layout(...)` places it by a call:

```python
def compensation():
    ...
    return layout(...)


layout(
    frames = [
        ...,
        frame(
            columns = [
                left_end(network),
                right_end(network),
            ],
            rows = [
                network := cells(compensation()),
            ],
        ),
    ],
)
```

- **It has** a solve of its own, its pins, and its `abut` and `leave_open`.
- **It has not** a module, a schematic, parameters, requirements, a bench, a
  spec, a sign-off table, a BUILD target or a GDS cell: its shapes are the
  block's cell's in the GDS, and DRC, LVS, the checks and the spec are the
  block's, as today.
- **It is placed exactly once,** by a call that stands alone in its row of
  cells, mirrored or turned as a cell is, and named in `mirrored` and `turned`
  by its def's name. A def that nothing calls is refused. Where a variant's
  `when` drops the row that calls it, it isn't drawn.
- **Its names are a function's.** Its formulas and labels are its own, as in
  Python's function scope, and the file's top-level formulas are visible inside
  it. It sees no label of the block's or of another def's. A name may shadow one
  of the file's, as Python allows; within one scope a formula and a label may
  not share a name, as today. Def names share the top-level namespace with the
  formulas.
- **Defs stand at the top level alone,** in any order, all before the final
  `layout(...)`. A def inside a def is refused: "define it at the top level and
  call it from `<parent>`".
- **Nesting is by calls.** A def's own row of cells may call another def, and
  the calls are the tree; a cycle is refused. **The depth is a block
  attribute,** `ledare_block(subcell_depth = ...)`, 1 by default, which means no
  nesting: a def that calls a def is then refused, naming the attribute. A block
  that nests sets it, and its build declares that many levels.
- **Notes are docstrings.** The file's module docstring is the diagram's note,
  and a def's docstring its subcell's. Both are optional. Comments stay refused,
  and `why` stays on entries.
- **Stick's tools keep the file whole.** The formatter keeps the docstrings and
  prints the module's docstring, the formulas, the defs, then `layout(...)`. The
  edit tool's track edits name the def that they edit, and rewrite references
  within it.
- **One subcell stands alone in its row of cells** in this phase, a rule that a
  later change lifts when a block needs it. A def in another file, named by
  `load("x.stk", "name")`, is a later extension ([Later](#later)).

### The build

No rule of its own draws a subcell. The block's layout target and each variant's
draw the subcells of the diagram that they read, at their own parameters and
PDK.

- **One front-end action reads the whole file** in the variant and checks the
  whole call tree. It writes, for each def, its level, its part, its
  declarations and a derived source: the def printed alone, without notes, with
  the top-level formulas that it uses. It writes each def's callees as paths
  too, a marker file per callee in the def's directory, as the build chooses a
  def's inputs by path.
- **A def's artifacts are its own.** Its declarations and placement request use
  the derived source's coordinates and stable local IDs, so a line inserted
  above an untouched def changes neither its serialized declarations nor its
  placement's digest. The whole-file diagnostics keep the file's own locations.
- **Bazel expands the chains at execution time,** with
  `ctx.actions.map_directory`, as ledare/spec/simulation.bzl expands a pool's
  sessions: one template per level, from `subcell_depth` down to 1, which
  expands to each def's chain of rows, expansion and drawing, chained within the
  expansion, on the def's own files and its callees' cells. The block's own
  actions follow and read level 1's cells. Bazel needn't know the subcells
  before the file is read; the number of levels, which it must know at analysis,
  is the block's attribute, and a level that no def reaches is empty. A spike
  built this shape on Bazel 9.3.3 and measured it, on 2026-11-21.
- **An edit reruns exactly the actions whose inputs changed.** After the front
  end, that is the edited def's chain, then each step of each placer that reads
  its cells, up to the block: a placer's rows and expansion read a callee's
  bounds and pins, so moving a callee's exported pin reruns them even where the
  placer's part is unchanged, while a callee's change that leaves its cell's
  bytes alone reruns no placer. Siblings and unrelated defs stay cached, as the
  spike measured. An edit of a note reruns the front end alone. No placer reads
  a subcell's drawing, so a description's change reruns no placer.
- **Diagnostics in the cached actions are def-local.** The expansion and the
  drawing read a derived source, so their diagnostics name the def and give a
  line within it, `compensation, line 4`, which an edit elsewhere in the file
  can't change; nothing remaps them. `stick_check` and the tools that read the
  whole file give the file's own lines.

### What a subcell is drawn and checked against

- **Its part is a cut of the block's circuit,** never a circuit of its own. It
  owns the devices in its rows, the instances in its rows of cells, and what its
  callees own. Its ports are the nets that something owned joins where something
  unowned, or a port of the block, joins them too. It is resolved against the
  block's whole circuit, with the part's ports as the ports of `pin`,
  `pass_through` and the pin checks. Moving a cut changes neither the
  schematic's netlist nor its device names, its simulations or the spec (the
  user's decision 21); the routing that it changes may change the extracted
  parasitics and the post-layout results.
- **One front end checks the whole tree,** in each variant: the block's diagram
  and its subcells draw each device and place each instance exactly once; each
  net that crosses a cut is pinned or passed through by the def, at every level;
  no pair is split between two diagrams
  ([Symmetry across a cut](#symmetry-across-a-cut)). It refuses `pins_at` in a
  def and a level beyond `subcell_depth`.
- **Its drawing step checks its shorts and opens against the part.** Its counts
  and its unplaced devices cover what it owns, and so do its forward-biased
  junctions and its dummy switches. It has no edges and no `pins_at`.
- **An open may stand where the parent joins it.** A port's net may lie in
  several components where each overlaps an exported pin of the net on a shape
  of that component's net and layer, as a component may span several layers.
  Shorts and floating pieces are still refused, and the block's own connectivity
  is strict, so a join that the parent misses fails there.
- **It is placed as a child is,** moved, mirrored and turned. The rows'
  placement and every flattening read it as transparent, in Rust and in Python
  alike: its nets are the block's, unprefixed, and a real child inside it keeps
  its real path. Its cell is named `<block>/<def>`, which no module can take,
  and it never reaches a GDS.
- **Its placer's `finish` keeps it as a finished child through the checks.** The
  checks that hold a cell's own rows, its latchup marks and second rings, its
  native rows' techniques and the relaxation of its metal, treat the subcell as
  they treat a placed block. The near taps, the rows between, the abutments and
  the connectivity read the assembled shapes.
- **`finish`'s last step flattens it** into its placer's cell, before the cell
  is frozen, so transforms and scopes compose level by level. The GDS, LVS,
  extraction, fill, symmetry and sign-off then read the block's cell, which
  holds the subcell's shapes and its real children's placements: one cell per
  schematic module, as before, and no cell for a cut.
- **The fill's checks see through it while it is kept.** The reservation, the
  overlap and the `leave_open` checks read direct placements, so a route of the
  block's over a real child inside a subcell would escape that child's
  reservation. They run over the composed real children's placements and the
  assembled shapes instead, and `exclude_fill(<def>)` is resolved against the
  placement before the flatten.
- **Of its records, the claims are its placer's, not the block's.** The flatten
  keeps each record in its own scope:

| Of the subcell | In its placer's cell |
| -- | -- |
| Shapes, its real children's placements, its scopes | moved by its transform |
| Pins, layers left open, top-to-bottom orders, abutting edges | dropped: claims to its placer |
| Dummies | joined to the placer's of the same nets and size, their fingers added, as one drawing's rows gather theirs; one of another kind renamed after the placer's own, against the whole module |
| Named cuts, the G13 lines and outcomes, the end pads' outcomes | moved: facts of geometry; each name, and each `at` that names it, qualified by its def, as two defs may reuse a local via label, by which the redundant cuts' reasons are keyed |
| `single_cuts` and `no_end_pads` without `at` | scoped to the subcell's own cuts on the net; the block's net-wide waivers don't cover them either |
| Transistor rows, tap rows, guard rings, least rows and widths, gaps alike, single-cut nets | kept in its frame, the subcell's path, transform and box; a ring reported as `<path>/<name>` |
| `allow_unrelated_conductors` | kept to the geometry that the subcell owns, never merged by device names: a subcell waives only a matched group that it draws whole, and its waiver covers its own drawing alone, not its placer's metal over its gates; a group that several diagrams draw is the block's own layout's to waive, as matching measures it on the block's cell (below) |
| `no_matched_enclosures` | none of its own: it comes from the block's parameters, so it is the block's, and covers the block's whole assembled drawing, the subcells' among it |

- **A matched group across a cut** is the block's to waive. The block's own
  layout has authority over a group that several diagrams draw, and its waiver
  covers its own drawing's conductors over it, which matching measures on the
  block's cell, each drawing's apart (decisions/verification.md, "A drawing's
  waiver of a matched group's keep-off covers that drawing's conductors alone
  ..."). A def's `allow_unrelated_conductors` applies only to a group that it
  draws whole, and only to its own drawing, and the flatten keeps each waiver to
  the geometry that its diagram owns, so that no waiver covers geometry drawn
  outside its scope. `no_matched_enclosures` comes from the block's parameters
  (rows/place_rows.rs), so it applies to the block's whole assembled drawing,
  the subcells' among it: the root's authority, not a waiver merged from a cut.
  The front end refuses a def's waiver of a group that it doesn't draw whole
  (S1; [decisions/routing.md](../../internal/decisions/routing.md), "A subcell's
  part is a cut of its block's circuit, ...").
- **Matched gates across hierarchy** were built after Phase 2, in five MRs: a
  block's `same_metal` names its subcells' devices, and G13 keeps off their
  gates (commit 0d4b27d13); the rows record placed blocks' matched groups
  (commit 917b2239a); the parent's lowering keeps other nets' routing off them
  (commit 15936ee68); a parent names a placed block's group by its members'
  paths, `"XC/M1"` (commit 2e7fc6f87); and the folded cascode's cut specimen
  states its same metal in the block's own layout (commit cc4693770). A group
  split across subcells followed, for completeness (the user's decision of
  2026-11-23; matched gates' MR E): each subcell states the same metal of its
  part at `"none"`, beside the block's own statement of the group whole, its
  lowering told that its request is a cut's; groups are a module's own, so only
  a subcell's cut can split one, never a child block.
- **The checks that read a scope** are the guard rings', the well bias's and the
  source taps', each in the scope's frame, and the sign-off table's, which
  reports a subcell's stated records by its path. A subcell has no sign-off of
  its own.
- **Its pins are often its devices' terminals.** That needs a pin on a strap,
  which Stick can't state today (the current mirror's `iin` and the OTA's
  `ibias` work around it). Step 12 adds it.

The Miller OTA's compensation network, CC and RZ, as a subcell:

```python
"""The Miller OTA, its compensation network solved apart."""


def compensation():
    """CC and RZ: out, y and vss cross the cut."""
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(cc, rz, ground),
                    right_end(cc, rz, ground),
                ],
                rows = [
                    cc := capacitors("CC", contacts = "left"),
                    rz := resistors(
                        "RZ",
                        ground := rail("vss", to = ["left", "right"], pin = True),
                        turned = ["RZ"],
                    ),
                ],
                straps = [
                    strap(
                        "n",
                        contacts(cc, "n"),
                        contacts(rz, "n"),
                        layer = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()],
                    ),
                    strap("out", contacts(cc, "out"), pin = True),
                    strap("y", contacts(rz, "y"), pin = True),
                ],
            ),
        ],
    )
```

Three nets cross the cut, `out`, `y` and `vss`, and each costs a line on each
side: a pin here, and in the parent a join that names `contacts(network, "y")`
where it named `contacts(rz, "y")`. A strap takes no label, and its `pin = True`
is step 12's, which on a lone terminal, as `out`'s and `y`'s, draws the pin on
the terminal's metal. For this block the cut buys nothing, as passives solve
fast; it shows what a cut costs.

### Symmetry across a cut

A block that declares pairs and `parasitic_symmetry()` is compared whole and
flat, so a cut changes nothing of what is asked. It changes what holds it: a
symmetry statement holds points within one solve, about one frame's axis, and
nothing holds a point of one solve against a point of another. Several sets of
rows in one block are not new. The Miller OTA has three frames, its mirrored
pairs in one, and its matched group of M8, M5 and M7 in two. What a cut adds is
that the sets are solved apart.

The double tail shows what must then be true. Each of its rows has the axis
through it (`M1 M0 | M0 M2`), its five pairs each stand in one row, and
`parasitic_symmetry()` asks for the whole circuit. Cut between its rows into an
input stage and a latch:

- **No cut splits a pair.** A subcell's rows are checked against the block's
  pairs as a leaf's are (`check_pairs`), which refuses a paired device mirrored
  to another than its pair's, or on the axis. That check is silent where a
  subcell has no row with an axis, so the front end refuses a pair whose two are
  drawn by two diagrams. A cut along the axis is refused so. A matched group may
  stand in two subcells, as it stands in two frames, and is measured on the
  block's cell.
- **A subcell that draws a pair has an axis,** a real one at its x = 0 that its
  rows align on, and stands with it on the frame's, as such a child does. One
  turned a quarter, whose axis would lie across, is refused. The block keeps one
  axis, its diagram's first frame's, about which its one fill is mirrored.
- **The pins at the cut are images.** `fp`'s pin on each stage is the image of
  `fn`'s, which the subcell's own statement holds as it holds a leaf's pins. A
  net on the axis, `clk` or a supply, has its pin on the axis, or two pins that
  are images, both joined. The symmetry test leaves out a pin of a net on the
  axis only where it is the block's; a subcell's pins are gone from the flat
  cell, and the parent's wires to them are compared as any.
- **The parent's statement holds the parent's own wires** between the pins, and
  lists a pin that has no image.
- **What stands beside a subcell** counts as what stands beside a frame does: a
  neighbour on one side couples to that side, and the symmetry test finds it.

So in a block with pairs a cut runs between rows, across the axis, and each net
that crosses it costs a pin that is mirrored or doubled. It is the cost of
planning pins across a cut (the user's decision 9), and stricter.

## Phase 3: scripts with a diagram's reach

### Near-IR

As first written, Phase 3 gave a script Stick's words, `row`, `cells`, `column`,
`track`, `wire`, the symmetry statements and `layout`, made by one table of
signatures for both formats, each thing labelled by the variable that held it,
and Stick's own steps to expand and lower what the script built, so that a
script would hold whatever a diagram holds by construction (the user's decisions
10, 12 and 15). On 2026-11-22 the user chose otherwise:

- **A survey found no block that needs Stick's words in a script.** It read main
  at 5b1205800 for what such scripts would make possible beyond diagrams and
  today's scripts. Every count of a block is fixed by its schematic, its
  parameter files or a decision, and no sweep varies one. The one count that
  follows a parameter, the voltage divider's chain, already had a script, and no
  target uses another length. The gaps that Stick's ports met ask for statements
  and for hierarchy's geometry, never for a loop. What the scripts lacked was
  reach: they could place no children and no subcells, and several of Stick's
  words had no script word (`most_gap`, `no_end_pads`, `meet`, `cells`, frames).
- **So Phase 3 is near-IR (the user's decision 25).** A script gains a diagram's
  reach, children, subcells, frames and every item of the graph that a diagram's
  expansion writes, so that the escape hatch is feature-complete. It doesn't
  gain Stick's conveniences: tracks, columns, joins and the symmetry statements
  stay a diagram's, and a script writes the graph that they expand to in the
  IR's own words. In the user's words: "In this escape hatch we can tolerate
  syntactic overhead." Near-IR existed already, and an escape hatch may trade
  ease for power.
- *Rejected:* **all-Stick scripts,** Phase 3 as first written. They needed the
  front end's middle refactored, an evaluated diagram made without a text, in
  files that Stick's ports still edited, for no block that needed them. What
  they would buy, a loop over Stick's things, is what the SAR ADC's top level,
  with a bus per bit, may need; it is to be built for that block when it exists.

**The host writes exactly what Stick's chain writes, at each step:** the rows'
declarations and statements, the placed rows, the `Expanded`, and each subcell's
part. Every step after the host is the diagram's, unchanged: the placement of
rows of cells, the drawing (Stick's own step in its script mode), the flatten,
the attribution of findings, the build's levels and the matched groups.
`//ledare/layout/stick:procedural_comparisons_test` holds a script beside a
diagram, or beside one of the expansion's own fixtures, on what each case writes
alike. Every case compares the rows' declarations and the rows placed. The
rows-of-cells cases (`cells_*`) compare the graph whole. The cases beside the
expansion's own fixtures (`fixtures/`: facing gate straps, a landing between a
wire's vias, a correspondence over a lone cell's pins, frames, and a matched
group's centroids across frames) compare the graph in order, item by item, but
for the nodes of cells' pins, compared as a set, and the statements' names. The
others compare the graph's fields that they share: statements, spacings, widths,
same metals, distances, withins, orders against supports and the drawing's
mirror. The subcell case (`subcells_tail`) compares the plan's parts, and the
leaf subcell's rows declared and placed, but not its graph or the block's: a
diagram's wires and a script's exports are other constructions of the same pins.

### The form

Every script's program is `def layout():`, and each subcell is another top-level
function, which a row of cells places (form (a), the user's decision 26):

```python
"""What it draws."""

def compensation():
    """CC and RZ: out, y and vss cross the cut."""
    place_rows([...])
    ...
    export("y", y_strap)

def layout():
    """The block's rows, and the compensation network placed as a cell."""
    place_rows([..., cells("network", compensation)])
    ...
```

The host evaluates the module, then calls `layout`, which takes no parameters
and returns nothing. The top level holds functions and plain values, and only
the reading words, `p()`, `value_in`, `pdk()`, `rules()` and `matched_nets`, run
there. A subcell needs a function that the host can call alone, and one form for
every script is easier to learn than two. *Rejected:* a flat top level for leaf
scripts beside functions for scripts with subcells (two forms), and a flat top
level evaluated in part for a subcell (the top-level values that a subcell reads
would be lost).

Two choices of the thread that built Phase 3, which the user didn't overrule:

- **A script's cut is read from its declarations, not its metal.** A subcell
  owns its rows' devices, its rows of cells' instances and its callees' parts.
  Its ports are the nets that those share with something outside the cut or with
  the block's ports, and its exports are exactly its ports. Stick reads a
  diagram's cut from the metal on either side of it, but a script runs, and its
  placer's metal exists only once the subcell's cell does.
- **`pass_through` is dropped for `export` of a cell's pin,** one pin at a time,
  which a script's `contacts` and a loop say.

### What was built

| MR | What |
| -- | -- |
| P0, commit 77e3c8593 | The form: the host calls `layout()` once the top level has run, and refuses a word that declares, states or routes at the top level, naming `layout()`. All 165 scripts moved into it, and no drawing changed. |
| P1, commit baab0d27f | `most_gap` and `no_end_pads`, by nets or by vias (`at`), as Stick's expansion writes them. No `unordered`: a script orders only what it states. |
| P3a, commit c9b1dd34d | The rules that hold a call tree of subcells together moved into a crate of their own, `//ledare/layout/model:cuts_rust`, over a neutral summary of each cut that Stick's front end and the host both fill. A refactor: every front-end golden unchanged. |
| P2, commit b3169cbec | Children: `cells` and its statements, `contact_set`, `left`, `right`, `meet` and `exclude_fill`; a cell's pin a terminal, which `land` lands on; `export` of one for `pass_through`; a cell's rail continued. The build gives a script's actions the children's cells. |
| P5, commit e93bd6b8b | `same_metal` and `allow_unrelated_conductors` name a placed block's matched group by its members' paths (`"X1/M1"`), as a diagram's do. |
| P7, commit f8979ecd2 | The holds that Stick's expansion writes of columns, straps and symmetry statements: `within`, `rail_bound`, `support`, an order's `own` and `label`, `top_to_bottom` and `alike`; each placed row's objects traced to its row's word. |
| P3b, commit af5578386 | Subcells in the host: a top-level function given to `cells`, its cut read from its declarations, the host's three modes (the plan, a subcell's run, the block's), the crate's rules split into a check of the plan and one after each cut's run, and the drawing in a tool's process at the block's `subcell_depth`. |
| P4, commit b90a6caf4 | Subcells in the build: the plan an action of its own, then the diagram's template for each level, running each subcell's host run and drawing; `subcell_depth` beside a script; the parameters' single cuts naming a subcell's via by its path. Ledare's fixtures cut a block mirrored, turned a half and a quarter, two levels deep, and across its axis. |
| A, commit a70bfe4bc | Subcells with arguments in scripts, the user's decision of 2026-11-23 "for completeness": `subcell(fn, *args, **kwargs)` binds a top-level function to plain values, checked at its call with Starlark's binding to its parameters, which a row of cells places, each call a cut of its own named after its function and its arguments, `slice(1)`, its part recording them, so that the subcell's own run calls the function again; a call placed once, and no function placing a call of itself. `cells("row", fn)` and every part and golden of it unchanged. Ledare's fixture `sliced` draws three calls of `slice(i)`, the middle mirrored, each placing a call of `unit(i)`, through DRC and LVS on both PDKs. |
| A2 | Several cells in a script's row of cells: a list pattern, `cells("bits", [subcell(bit, i) for i in range(n)])`, its subcells and the schematic's instances side by side. The rule that a subcell stands alone in its row, the rows' crate's and `Layout`'s, narrowed, with the Stick thread's agreement, to a subcell with an axis of its own or one that draws a member of a pair; the plan refuses either among other cells at its row (crate `cuts`, `Tree::among_refused`), and a subcell in a row with an axis at its `cells`, as a mirrored row's halves are each other's images and each call a cell of its own. A diagram's front end still places a subcell alone. Ledare's fixtures `sliced_row`, three calls of `slice(i)` in one row, the middle mirrored, beside an instance, and `paired_list`, `paired`'s mirrored row written as a list, through DRC and LVS on both PDKs. |
| P8, commit fe86cf826 | The topology that no script word wrote: `correspondence` of nodes that the script made, a node paired with itself among them; a landing between two vias (`via(on = ...)`); an access onto a via made before (`landing`, `envelope`), between facing terminals alone, an envelope's vias on the landing's track where the lowering's solve finds them; and frames side by side in `place_rows`, which hold no row of cells, as a diagram's don't. The guard on a matched group's centroids across a derived gap became one implementation (`rows/centroids.rs`), which Stick's front end and the host both run. |

Left out by choice: tracks, columns, bands and joins, as a script states the
graph; the symmetry statements as words, as `image` and `correspondence` write
the same correspondences; `pass_through` and `unordered`; and the routing view
and the edit tools, which read diagrams alone. The guide is
[procedural_layouts.md](../../procedural_layouts.md), and the decisions are
[decisions/routing.md, Procedural layouts](../../internal/decisions/routing.md#procedural-layouts).

## What the code does today

Read on 2026-11-20 at 0dbb85917, by four read-only passes over the code; the
entries marked (checked) were read again at their sources. An independent review
of this proposal read the entries that a rule leans on again at 724250725.

**The lowering.**

- A via at a pin of a terminal is a variable of the solve within the terminal's
  metal, shrunk by the via's pad on the terminal's layer (`window`,
  routing/lowering/passes/graph_footprints.rs). A pad wider than the terminal
  leaves the window empty: two bounds that contradict, whose conflict names both
  sizes, not a refusal of its own (corrected at R2a, checked).
- The solve moves one offset up for each row and one across for each frame, and
  nothing within a row.
- Routing keeps off what the rows drew by orders against their objects; a
  passive row's bound stands for the row's own layers, not every conductor layer
  (`Object.layers`, an empty list standing for every layer;
  routing/lowering/passes/graph_rows.rs), so a bound by layer is expressible
  already. A segment on a layer where a row has no shape and no object may pass
  over it (corrected at R2a, checked).
- It has no rule against tracks on a passive row's terminals: that is Stick's
  front end's check alone (stick/frontend/checks.rs, "A passive row has no
  tracks of its own") (checked).

**The rows' placement.**

- A passive row enters as a drawing of shapes, terminals and a clearance
  (`passives::Drawing`), and `passive_row` (rows/native.rs) writes its contacts,
  objects and owners from the drawing alone. It is centred on the frame's axis
  and counts as outside wells.
- The rows' check of the schematic's pairs (`check_pairs`, rows/inputs.rs)
  refuses a paired device that a row mirrors to another than its pair's, one on
  the axis, and one in a passive row without an axis. Where no row has an axis
  it checks no row of transistors (checked). It reads a row of cells as a
  passive row since R2b.
- The clearance between two sets of shapes across is Rust's already
  (`spacing::clearance`), which `side_by_side` calls; frames side by side stand
  apart by the rows' own, `facing::clearance` (rows/facing.rs), not by it
  (corrected at R2a, checked). The gap between two rows is cruder, each layer's
  extreme edges whatever their place across, so it is safe and may be wide under
  cells of irregular outline; so wide that the DAC comparator's
  `exact_gap(comparator, arrays, 0)` couldn't hold, as each array's top plate's
  column reaches its top edge, where its Python placed the arrays touching the
  comparator, unchecked (corrected at R2b: rows of cells stack by the clearance
  between their shapes where they face, a meet's pins' metal keeping none, step
  2).
- A rail in a frame where no row has transistors is refused (rows/checking.rs,
  "no row has transistors") (checked); since R2b, not beside a row of cells.
- A ring surrounds rows of transistors and taps alone; a passive row in one is
  refused, where it is declared and where it is placed, by a recorded decision
  (decisions/rows.md, under "What a ring surrounds") (checked). Its sides are
  computed from the rows' diffusion (`rings::of`).

**The build and the drawing step.**

- The children's cells reach a diagram parent's `name` already; two refusals of
  `children` beside a diagram or a script stop it (`_block_impl`, ledare.bzl)
  (checked).
- The drawing step finds a child's cell by its Python generator and parameters
  (`Layout.instance`, child_cells.py), which Stick's chain never has: it needs
  the cell by its module's name.
- `_stick_actions` (layout/layout.bzl) names its outputs from the rule's label
  and reads one diagram, so it is called once in a rule as written.
- Fill, the dummies and LVS take a cell for a module. `Cell.flat` moves a placed
  cell's shapes and not its records of rows, taps and rings; the guard rings'
  check reads the top cell's records alone.
- A placement holds a mirror and a turn of 0, 90, 180 or 270 (cell.proto), and
  `Cell.flat` moves shapes by it. No block places a cell a quarter turned; two
  tests do (checked).
- The source taps' check reads a placed block's rows through its placement's
  transform (`_Again.placed`), and the fingers' recognition tries gates both
  ways (layout/fingers.py) (checked). What the other checks that read rows, taps
  and rings make of a quarter turn was not read: the guard rings', the tap
  distance's, the well bias's, the MOS capacitors' and the matching's.
- The guard rings', the butted taps' and the source taps' checks hold a block's
  own rings and fingers and leave a placed block's to its own sign-off. The
  source taps' draws placed blocks' rows and taps again beside them, but no
  placed cell whose name is no module (signoff/guard_rings, signoff/butted_taps,
  signoff/source_taps) (checked).
- `Devices.orient` refuses a quarter turn of a capacitor that isn't square, by a
  recorded decision (decisions/layout_library.md, "MIM capacitors keep their
  width along x.") (checked).
- A block whose schematic declares pairs has its fill mirrored about x = 0, its
  first frame's axis (fill/fill.py) (checked).
- The symmetry test reads the flat extracted netlist and the schematic's mirror
  map, and nothing of the rows (signoff/symmetry/mirror.py) (checked).

**Stick's front end and expansion.**

- The expansion reads the diagram as evaluated for a variant
  (`stick_frontend::variant::Variant`), the placed rows and the schematic's
  facts, and never the text or the parser's tree.
- That structure is in memory alone: `stick_declarations` and `stick_expand`
  each read the text again.
- A thing's place in the text is its order and its identity in about ten places
  of the expansion, and about half of the checks are made while the text is
  walked (`resolve`, 1,549 lines). The names of symmetry statements and other
  statements are their printed text.
- A symmetry statement pairs two sets' contacts by where the rows place them, a
  passive row's terminals among them, and one without an image pairs with
  nothing (expansion/symmetry.rs, `pairs`) (checked). A statement holds its own
  frame, and none holds two.

**The script's host.**

- It links neither the front end nor the expansion, by a recorded decision.
- It discards the script's module after the run. The pinned `starlark` crate,
  0.14.2, gives a module's public names and their values (`Module::names`,
  `Module::get`) (checked against the crate's documentation).

## Steps

Each is a merge request or a few. The later phases' steps get their detail when
they are reached.

**Phase 1: child blocks.**

1. **The words.** stick_format.md's section, the front end's reading and checks
   of `cells`, `contacts` on it, `meet`, `pass_through`, `exclude_fill`, and a
   symmetry statement's nets from the schematic; the check that keeps tracks off
   a passive row doesn't hold a row of cells. Settled with the thread that owns
   Stick.
2. **The rows' placement of a row of cells:** the declaration, the children's
   cells as an input, the cells across, a mirrored row, `meet`'s place, the
   bound by layer, the pins as contacts, the placements in the placed message; a
   frame of cells with a rail; a lone cell's axis on the frame's, and the pairs'
   check of a row of cells; a cell in each of the eight ways it can stand; rows
   of cells stacked by the clearance between their shapes where they face, a
   meet's pins' metal keeping none, so that two rows of cells can abut.
3. **The pad on a pin** ([above](#the-pad-on-a-pin)).
4. **The expansion:** the joins on a row of cells' pins, tracks over the row, a
   cell's rail continued (the expansion's `continues` segments alone: the
   lowering continues a cell's rail pin already, met at R4), the pins passed
   through, `meet`; a cell's pins as a symmetry statement's points, and its
   centre from them.
5. **The build and the drawing step:** `children` beside a diagram; the cells to
   the rows' and the drawing's actions, not the front end's or the expansion's,
   as the placed rows carry the cells' pins; a child's cell found by its
   module's name; the placements in the parent's cell; a tool that draws in its
   process.
6. **Ledare's fixture:** `stick_block_test`'s parent, a diagram, with a child
   mirrored, one turned a half and one a quarter, through DRC, LVS and every
   check that reads a cell's records; a child with a MIM capacitor, turned a
   quarter, through LVS.
7. **The buffer.**
8. **The DAC comparator.**
9. **`instance`, `side_by_side` and `connect` deleted,** once the parents in
   Python that used them were diagrams or placed cells by `Cell.place`: of them,
   two were blocks, the buffer and the DAC comparator (steps 7 and 8); the
   others were Ledare's fixtures and test helpers, which became diagrams, built
   as cached fixture blocks (`stick_block_test`, `chain_fixture`,
   `passives_fixture`), or place their children by `Cell.place` with wires of
   their own; the tests of the three methods themselves went with them.

**Phase 2: subcells.**

10. **Stick reads `def`, and the parts.** The reader, the scopes, the
    docstrings, the printer and the edit tool, by every rule of
    [What a subcell is](#what-a-subcell-is) but the depth; one front end that
    checks the whole call tree, each def's part as a cut, and per def its
    declarations, derived source and callees as paths, at depth 1. A def's
    artifacts use its derived source's coordinates and stable local IDs.
11. **A subcell placed, drawn and built.**
    - The rows' placement of a subcell by the transparent rule, in Rust and in
      Python, with a test that their requests are equal.
    - The drawing: a subcell held as a finished child through `finish`'s checks,
      with the relaxation of its opens and the fill's checks seeing through it,
      then flattened as `finish`'s last step, each record in its scope, and each
      check that reads rows, taps and rings reading the scopes.
    - The build at depth 1, in the shape that the spike measured: the attribute,
      one `map_directory` template per level, and Ledare's fixture, cut into
      subcells on both PDKs, with the build's execution log showing that an edit
      of one def reruns its chain and the block's alone.
    - Then, each on its own: nesting, `subcell_depth` above 1; the tools that
      draw in their process; quarter turns of a subcell; a MIM capacitor's or a
      resistor's figures swapped in the reference where its subcell is turned a
      quarter, from a record per device in the cell; symmetry across a cut.
12. **A pin on a strap,** on a lone terminal too.
13. **A trial:** the folded cascode, once stick_blocks.md's port draws it from a
    diagram, the slowest solve, which declares five mirrored pairs and
    `parasitic_symmetry()`, cut between its rows, across its axis, where its
    nets cross least; its solves' times, its area and its symmetry and matching
    tests before and after decide whether a block adopts a cut for speed.

Step 10's syntax and step 11's placement and drawing go side by side, and step
11's build follows both. Step 12 waits on nothing.

**Phase 3: scripts with a diagram's reach,** as near-IR
([What was built](#what-was-built)).

14. **P0, the form** (commit 77e3c8593): `def layout():`, and every script moved
    into it.
15. **P1, two small words** (commit baab0d27f): `most_gap` and `no_end_pads`.
16. **P3a, the cut rules shared** (commit c9b1dd34d): the crate `cuts`, over a
    neutral summary of each cut, with no change of behaviour.
17. **P2, children** (commit b3169cbec): rows of cells and their statements, a
    cell's pin a terminal, `export` of it, and the build.
18. **P5, path statements** (commit e93bd6b8b): a placed block's matched group
    named by its members' paths.
19. **P7, the holds** (commit f8979ecd2): `within`, `rail_bound`, `support`,
    `own`, `label`, `top_to_bottom` and `alike`.
20. **P3b, subcells in the host** (commit af5578386): the form, the cut from the
    declarations, the three modes and the in-process drawing.
21. **P4, subcells in the build** (commit b90a6caf4): the plan's action and the
    diagram's levels, `subcell_depth` beside a script, and Ledare's fixtures.
22. **P8, the topology** (commit fe86cf826): correspondences of existing nodes,
    landings between vias, accesses onto a via made before, and frames.
23. **P6, the record:** procedural_layouts.md and the decisions made one with
    what was built, and this proposal moved to `done/`.

Phase 1's steps 2, 3 and 5 touch the rows' crate, the lowering and the build,
and steps 1 and 4 the front end and the expansion, so two threads may take them
side by side; from step 6 on, each step needs all of them. Phase 3 was to start
once Stick's ports had slowed, as it refactored the front end that they edit. As
near-IR it ran beside them: it edited the script's host, and only step 16
touched the front end, moving the cut rules into a crate of their own with every
front-end golden unchanged. It reversed procedural_layouts.md's "a script can't
place children".

## Later

- **Guard rings around cells.** A ring around a noisy child reads as a ring
  around rows does, two rails with `ring =` on the lower. Today a ring's sides
  come from transistor rows' diffusion and a passive row in one is refused, so
  it is new work in the rings' code and changes a recorded decision.
- **A half drawn once and placed with its image,** a subcell of one side's
  devices whose image under the schematic's pairs draws the other's. It is the
  one cut that gives symmetry by construction, and it halves the solve. It asks
  that a subcell be drawn twice under two sets of names, and it fits few blocks
  whole: the double tail's tails stand across the axis and its latch's outputs
  cross it.
- **A subcell named by `load`,** `load("x.stk", "name")`, for a block that
  outgrows its file: the def stays in a file of its own, which becomes an input
  of the block's front end, and each diagnostic names its file.
- **A subcell with arguments, placed many times, in a diagram:** the arrays
  case, an array's cells each a call of one function, which a script has
  ([What was built](#what-was-built), A). By the user's decision 06 arrays are a
  script's, so a diagram's subcell still takes none; it waits for a block that
  needs it, and may then bring a loop over Stick's things with it.
- **More than one subcell in a row of cells,** or a subcell beside cells, in a
  diagram, once a block needs it: a script's row places them where the subcell
  has no axis and draws no member of a pair ([What was built](#what-was-built),
  A2).
- **A script's subcell's own inputs.** Each step of a script's build reads the
  script whole, so an edit of one function, a comment's included, reruns the
  plan and every subcell's run and drawing, where a diagram's derived sources
  spare the untouched defs.
- **What the near-IR MRs left:** Stick's front-end check that a bound stands too
  near for two columns of different nets on one layer, which a script's segments
  can't have before the lowering, whose proofs still hold the bound; a script
  twin of a diagram fixture drawn to the same bytes, which would restate the
  expansion's graph thing by thing in a block of another module; and the
  comparison's rows-of-cells cases that hold a landing between a wire's vias and
  a correspondence over a lone cell's pins, held as topology alone, not drawn,
  as their children are the expansion's hand-written cells, which no block's
  schematic places.
- **A cell placed at a place that a script computes,** for an arrangement that
  rows and frames can't make: the IR is to hold a placed cell as its instance,
  its transform and its pins, a row being one way to give it a place.

## Acceptance

- **The buffer and the DAC comparator pass their suites from diagrams,** with no
  Python of theirs in their layout actions. Their goldens change, as their
  trunks are the lowering's; DRC, LVS, sign-off and the buffer's spec pass with
  no new shortfall, and each MR says what moved of the area and the figures.
- **The DAC comparator's placement is stated and checked:** `meet` and
  `mirror_x` hold what `dac_comparator_layout_test.py` holds today, and the test
  loses those cases.
- **A parent's wires are the lowering's:** the redundant cuts' check finds no
  single cut that the lowering could have made two.
- **A cell stands in each of the eight ways:** Ledare's fixture passes DRC, LVS
  and its checks with a child mirrored, turned a half and turned a quarter.
- **A subcell changes no check's subject:** a block cut into subcells has one
  cell per schematic module in its GDS and none for a cut, and its LVS,
  extraction and spec read it as before. A fixture with a shortfall inside a
  subcell fails each check of a block's own rows, taps and rings. An edit of one
  def draws that subcell and its placers again and nothing else, as the build's
  execution log shows. The trial's block passes its symmetry and matching tests
  with no new shortfall.
- **A script writes what a diagram's chain writes:** shared fixtures, written in
  both formats, give the same declarations and placed rows, the same graph or
  graph fields where both write the routing alike, and the same parts of
  subcells (`procedural_comparisons_test`, [Near-IR](#near-ir)), and a script's
  children and subcells pass DRC, LVS and the checks through the diagram's
  steps.

## Risks

- **Planning pins across a cut.** A cell's pins are fixed before what places it
  exists, so a bad exit shows only when the two are composed. It is inherent to
  solving apart (the user's decision 9). In Phase 1 the front end checks a row
  of cells against the schematic alone, and a join that a cell can't take is
  refused later, each at the diagram's place: a cell that no child gives, by the
  rows' placement; a join's net with no pin in the row, and a landing on a pin
  above the route's layer, by the expansion, before any solve; and a via whose
  pad doesn't fit within the pin, across it and along it both, by the lowering,
  as a conflict of its solve that names the pin's window and the pad, as
  sky130A's 380 nm via3 pad on a 335 nm piece of a pin column is, or, for a pad
  of two cuts that a statement requires, as geometry that it can't draw, without
  the diagram's line. A front end that knows each cell's pins, layers and edges,
  and refuses such joins where the diagram is checked, is deferred (step 5,
  [decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
  block's stick diagram is drawn by a chain of build actions, ...").
- **A cut in a block with pairs.** Nothing holds symmetry across a cut, so each
  pin there is planned as an image or doubled
  ([Symmetry across a cut](#symmetry-across-a-cut)), and what is missed shows
  only in the symmetry test, after extraction. The folded cascode, the slowest
  solve and the trial's block, declares pairs.
- **Quarter turns are untried.** No block places a cell so today, and the checks
  that read rows, taps and rings were written for rows that lie across. Step 6's
  fixture finds which of them a turn breaks; their number is the step's size.
- **A wire past a cell in a stack.** In three rows of cells, a wire from the top
  one to the bottom one passes the middle one. A block leaves no layer open
  unless it says so, so the wire goes round in a column beside the cell, unless
  the cell leaves a layer open or has a pin of the net at its top and bottom.
- **The subcells' chains rest on `map_directory`.** Its expansion at execution
  time is what lets one file hold a block's subcells, and actions chained within
  one expansion. The spike built and measured the shape on Bazel 9.3.3, so
  feasibility isn't the risk: the API is young and documents no chaining, which
  Bazel's own tests exercise, so a later Bazel could change it. Its constraints
  bind the build: an empty level's directory is absent, not empty; each declared
  output is unique per def and step; the front end writes a well-formed tree, as
  an error in the expansion fails it whole; a level's three steps share one
  mnemonic and environment, so an `--action_env` change reruns them all; and the
  block's draw depends on every def's cell, as an expanded action runs only
  where a requested output needs it.
- **The transparent rule in two languages.** The rows' placement, in Rust, and
  the flattening, in Python, must read a subcell alike. A test compares their
  requests, and a widened gap, which places the rows again, is tested.
- **A check that reads only the top's records** passes a subcell silently, as
  the guard rings' check reads the top cell's alone today. The fixture with a
  shortfall inside a subcell (Acceptance) is to catch it.
- **Every stick block draws again once,** when its chain gains the derived
  source and level 1's directories; the goldens don't move.
- **Solve time with cells in a solve** is not measured.
- **The evidence is thin.** Two real parents exist, one trivial and one without
  a spec. The words `meet` and `pass_through` come from the second alone.
- **Phase 3 was a refactor of the front end's middle,** in files that Stick's
  ports still edited, for no block that needed it. As near-IR it wasn't: only
  step 16 touched the front end, a refactor that left its goldens unchanged.
- **A child with a well near its edge.** A passive row counts as outside wells;
  a cell's well is held by the layers' rules alone.
- **Wide and stacked metal for large currents,** as an LDO's output, is not
  stated by a wire on one layer.

## What it changes of the decisions

No entry is edited by this proposal; each step edits those that it changes, in
the MR that changes what the entry governs.

- [decisions/blocks.md](../../internal/decisions/blocks.md#all-blocks), "A
  block's layout is its stick diagram, its procedural layout or Python, ...": a
  diagram draws a block with children (step 5) and a script one (step 17); a
  diagram places its subcells, and a block's `subcell_depth` bounds their
  nesting (step 11), and a script's too (step 21).
- [decisions/layout_library.md](../../internal/decisions/layout_library.md#hierarchy-and-pins),
  "Blocks side by side are as close as the rules between their shapes allow."
  and "A run of `connect` calls, ...": the first became the rows' placement's,
  and the second went with `connect` (step 9, done). "A layout is a cell per
  module: ..." gains what a subcell is: a finished child through its placer's
  checks, flattened as `finish`'s last step, its records kept in their scopes,
  so that a cut has no cell of its own (step 11).
- [decisions/layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "MIM capacitors keep their width along x.": it gains the figures swapped in
  the reference for a subcell turned a quarter (step 11).
- [decisions/routing.md, Stick diagrams](../../internal/decisions/routing.md#stick-diagrams):
  a section for the row of cells and its statements (steps 1 to 4), and one for
  subcells: the `def`, its scopes, its part as a cut and the build's chains
  (steps 10 and 11).
- [decisions/routing.md, Procedural layouts](../../internal/decisions/routing.md#procedural-layouts):
  the section's opening and "A layout in code is a procedural layout: ..." gain
  a script's children and subcells (steps 17 and 20); "A script's program is a
  function of no parameters, `def layout():`, ..." is new (step 14); "Where a
  script and a stick diagram say the same thing they share words ..." gains
  near-IR, `export` of a cell's pin for `pass_through` and the IR's fields that
  a diagram's expansion writes (steps 17 and 22); "A script's subcell is a
  top-level function ..." is new (step 20); "A thing of a script's is a handle,
  ..." gains a cell's pin's place in the graph's order and the `/` of a
  subcell's path (steps 17 and 21); and "A block's procedural layout is drawn by
  two build actions, ..." gains the children's cells and the subcells (steps 17
  and 21); "A script's `collect` makes a via of its own at each terminal, ..."
  gains facing contacts landed on one via by an access (step 22). In
  [Stick diagrams](../../internal/decisions/routing.md#stick-diagrams), "The
  rules that hold a call tree of subcells together are one crate's, ..." is new
  (step 16), and "A diagram's subcells are drawn by chains of their own, ..."
  covers a script's (step 21).
- [decisions/rows.md](../../internal/decisions/rows.md#rows): the row of cells,
  and a frame of cells with a rail (step 2).
- [decisions.md](../../internal/decisions.md), "A child's layout never depends
  on its parent." and "Routing is authored on placed terminals, ...": a line
  each for subcells and for a parent's diagram. That the block's front end
  checks the nets across a cut from the whole circuit, not from the subcells'
  pins, is worded there too (step 10).

## Not chosen

- **A language of its own for parents,** or a second top-level word beside
  `layout` with a placer of its own: a parent's wiring is tracks and columns,
  which Stick has, and what it lacks is placement, which a row adds. A second
  language would hold most of Stick again.
- **Blocks strictly leaves or parents.** A lone resistor or switch in a parent
  would cost a block with a spec; a subcell costs none, and a row of cells may
  stand beside rows of devices. The resistor preamplifier wants a child inside a
  leaf already.
- **Placement free of rows,** each cell with a place of its own and stated
  relations: wires would need coordinates or a router, which
  [decisions/layout_library.md](../../internal/decisions/layout_library.md#hierarchy-and-pins)
  rejected for blocks of blocks as hard to keep predictable.
- **A solve that reaches into a cell,** or over a tree of nested frames: a
  larger solve, where the solver is already slow on the largest leaf.
- **Separate files with `ledare_subcell` targets,** a subcell's file named by a
  rule of its own that the block lists: an editor of a block's layout would have
  to edit BUILD files, which are Starlark rather than data, and can't in every
  case. That Bazel must know the subcells before it reads the file is wrong:
  `map_directory` expands the chains at execution time.
- **Separate files named by `subcell("x.stk")`,** listed or globbed in the
  BUILD: a file to create and list for each cut, where one document holds the
  block's layout, and each file repeats the formulas that it uses.
- **Labelled sections with local labels,** `comp := subcell(...)`: Python's `:=`
  binds in the enclosing scope, so labels local to a section would read against
  Python.
- **Nested defs:** Python lets an inner function read its parent's locals, which
  a subcell, solved alone, can't.
- **A schematic of a subcell's own:** moving a cut would change the netlist, the
  device names, the simulations and the spec, and a schematic-level editor
  treats a cut as a grouping of the block's devices.
- **A subcell's placement kept to the GDS writer,** each check reading the
  placed cell: about fifteen readers of a cell's shapes, nets and records would
  each have to learn it, and each passes a subcell silently where it doesn't.
- **A subcell inlined at `finish`'s start:** the placer's checks would need
  filters of what they own, and the relaxation would reprocess the subcell's
  metal, cuts and gates.
- **The file's order as the subcells' order,** each calling those written before
  it: the calls say it, and defs come in any order, as Python's functions do.
- **"Part" and "subblock":** a drawn schematic's `parts` are its elements, and a
  block is what has a spec.
- **A tool that converts a diagram to a script,** and a label as a script's
  first argument, `column("outn", "outn")`, which sets a name and a net side by
  side with nothing to tell them apart.
- **Stick's words in a script, from one table of signatures,** Phase 3 as first
  written: a refactor of the front end's middle for no block that needed it,
  where near-IR gave a script a diagram's reach at the host alone
  ([Near-IR](#near-ir)).

## The user's decisions

Of 2026-11-20, in the discussion that this proposal records; 05 and 14 revised,
and 18 to 23 added, on 2026-11-21, when the user chose how a subcell is written;
24 added on 2026-11-22, from step 13's trial, and 25 and 26 the same day, when
the user chose near-IR for Phase 3, which retired 10, 12 and 15.

01. **Stick is extended for hierarchy,** and a language of its own would have
    been taken had Stick fallen short: a feature set that is useful and powerful
    enough matters more than a modest extension.
02. **The language needn't be general.** It is to say about 95 % of cases well,
    with an escape hatch for the rest, as procedural schematics and layouts are.
03. **The solver needn't reach through a cell.**
04. **Where the solve is cut is the designer's choice.** The solver has not been
    seen to fail at this scale, though it is slow on the folded cascode.
05. **A subcell is a top-level `def name():` in the block's own diagram file**
    (revised on 2026-11-21; it was a rule of its own, `ledare_subcell`, the
    hierarchy Bazel's dependency tree). It takes no arguments, defaults or
    decorators, and its body is an optional docstring, optional formulas, then
    `return layout(...)`. "Subcell" is its name.
06. **Arrays and buses are a script's,** and whatever a diagram can express a
    script can. Kept on 2026-11-22: since Phase 3 a script reaches whatever a
    diagram reaches (25). Built for scripts on 2026-11-23, "for completeness": a
    script's subcell with arguments, placed many times, `subcell(fn, ...)`
    ([What was built](#what-was-built), A); a diagram's subcell still takes none
    ([Later](#later)).
07. **Digital is out of Stick's scope.** Ledare may grow mixed-signal features,
    which are to use a digital flow.
08. **A quarter turn's extraction is the framework's to solve,** unseen by a
    block's author.
09. **Planning pins across a cut is accepted,** as nothing short of a solve over
    the whole avoids it, and that wouldn't either, as a leaf's wires are
    rearranged to suit what places it.
10. **A script may build a diagram,** which lowers the concepts that either
    format asks and eases a move from a diagram to a script. *Retired on
    2026-11-22 by 25:* a script writes what a diagram's chain writes in the IR's
    own words, and builds no diagram, as no block needed Stick's words in a
    script.
11. **A diagram keeps `:=`;** no tool converts one to a script, as an agent
    ports it.
12. **A script's variable is its thing's label,** if it can be made predictable.
    *Retired on 2026-11-22 by 25:* a script names each thing by a string given
    first, a row too, as it did before, since it writes no tracks or columns,
    the things whose labels the rule was for.
13. **One proposal,** as the work, 20 to 25 merge requests by a rough count,
    gains little from threads side by side; if it is split, the files share a
    prefix.
14. **The depth is a block attribute, `subcell_depth`,** the number of levels of
    defs, 1 by default: only the block's `layout(...)` calls defs, and no def
    calls another (revised on 2026-11-21; it was "`subcells` is a list", the
    block's list of `ledare_subcell` targets). A block that needs nesting sets
    it, and the build declares that many stages.
15. **A script's late statements are worded as written here,**
    `tracks(row, above = , below = )` and `pin(column, between = )`. *Retired on
    2026-11-22 by 25:* tracks and columns stay a diagram's, so a script has no
    late statements.
16. **A subcell is mirrored and turned,** not only moved: it is an important
    feature.
17. **Quarter turns are built in this work,** and not left for later.

Of 2026-11-21:

18. **A subcell is placed exactly once,** by a call in a row of cells,
    `cells(name())`, mirrored or turned as cells are.

19. **A subcell's labels live in Python's function scope.** The top-level
    formulas are visible inside it. A name may shadow one of an enclosing scope,
    as in Python, while a formula and a label may not collide within one scope.

20. **Defs stand only at the top level,** in any order before the final
    `layout(...)`, and a def inside a def is refused. Nesting is by calls, with
    no cycle, and a def called from nowhere is refused.

21. **A subcell has no schematic of its own.** It is a cut of the layout alone,
    and its part a cut of the block's own circuit, never a circuit of its own:
    moving a cut must not change the netlist, the device names, the simulations
    or the spec, and a schematic-level editor treats a cut as a grouping of the
    block's devices. The routing that a cut changes may still change the
    extracted parasitics and the post-layout results.

22. **Notes are docstrings at both levels.** A def's docstring is its subcell's
    note, and the file's module docstring the diagram's. Both are optional;
    comments stay refused, and `why` stays on entries.

23. **One file, and no `ledare_subcell` targets:** an editor would otherwise
    have to edit BUILD files, which are Starlark rather than data, and can't in
    every case. The build expands the chain of each subcell at execution time
    with `ctx.actions.map_directory`, as ledare/spec/simulation.bzl already
    does. Of 2026-11-22:

24. **A block doesn't adopt a cut for speed: the folded cascode stays one
    diagram, and its cut lives on as a specimen.** Step 13's trial cut it
    between `vdd_mid` and `vss_mid` into two subcells: its solve's critical path
    fell from 54.5 to 31.3 units of CP-SAT work, by 43 %, and its area by 2.1 %,
    but its pins moved to m4, two matched groups fell short of same metal, and
    `bp`'s coupling to the inputs lost its balance. Solves run on several cores
    are to address its wall time instead. The cut is
    `//framework_tests:folded_cascode_cut`, a snapshot drawn against the block's
    schematic, checked by layout, DRC, LVS, symmetry and matching, with no spec.

25. **Phase 3 is near-IR.** A `.stk.star` script gains a diagram's reach,
    children, subcells, frames and every item of the graph that a diagram's
    expansion writes, so that the escape hatch is feature-complete, but not
    Stick's conveniences: "In this escape hatch we can tolerate syntactic
    overhead." Near-IR is cheap, as it exists, and an escape hatch may trade
    ease for power ([Near-IR](#near-ir)).

26. **Every script has one form, form (a): its program is `def layout():`, a
    top-level function of no parameters that the host calls, and each subcell is
    another top-level function of no parameters, passed to `cells`.** The
    reason, and the forms rejected (a flat top level for leaf scripts beside
    functions for scripts with subcells; a flat top level evaluated in part for
    a subcell), are in [The form](#the-form) and in decisions/routing.md, "A
    script's program is a function of no parameters, `def layout():`, ...".
    Extended on 2026-11-23 by 06's arrays: a function of parameters is placed as
    a call of it with arguments, `subcell(fn, ...)`, each call a subcell.

Two rules that the thread building Phase 2 set, not the user's: one subcell
stands alone in its row of cells in Phase 2, and a def in another file, named by
`load("x.stk", "name")`, is a later extension. Two choices of the thread
building Phase 3, which the user didn't overrule: a script's cut is read from
its declarations, not its metal, and `pass_through` is dropped for `export` of a
cell's pin.

## Open questions

- **One of a cell's several pins on a port.** `contacts` takes them all, as
  `connect` does. `inner` and `outer` name a part of a half's, which may serve.
- **A join on a cell's pin that has no image,** in a frame with a symmetry
  statement: listed here, as a contact's is. Refusing it would tell an author
  sooner, but it must then spare a pin that only passes through.
- **A cell on the axis between a row's two halves,** which a pattern can't
  write: a cell has no halves to stand either side of `|`.

Phase 3 settled the two that were a script's. A script mixes no Stick things
with the IR's, so the graph's order is its calls', an image is `image`'s or
`correspondence`'s, and names are its own. It states no columns, so no rail
waits for one.
