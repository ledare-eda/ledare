# The DAC and the comparator of a SAR ADC

The fully differential capacitor DAC of a SAR ADC and the StrongARM comparator
that stands on it, composed as a designer composes blocks by hand: two capacitor
arrays ([cdac](../cdac)), XP and XN, whose top plates, `topp` and `topn`, are
the comparator's ([strongarm](../strongarm)) inputs, XC. A SAR's switches drive
the arrays' bottom plates (`b0p` ... `bdp`, `b0n` ... `bdn`) and the stage in
front of the converter samples onto the top plates, from below; the SAR logic
takes the comparator's outputs and drives its clock from above
(`blocks/cdac/requirements/sar_adc.bzl`).

- `dac_comparator.proto`: the parameters, the arrays' and the comparator's,
  which are its children's: BUILD names their targets (`children`), from whose
  built parameters the build fills them in on each PDK
  (`:dac_comparator_<pdk>_parameters`), so that the cells placed are the ones
  that the blocks' own tests check. `:dac_comparator_<pdk>_children` tests that
  the schematic places them so.
- `dac_comparator.schi.star`: the schematic, a script
  ([schematic_scripts.md](../../docs/schematic_scripts.md)), which places the
  array twice and reads its bottom plates, for its own ports, from the array's
  ports (`child("dac").ports`) but `top` and `vss`, in their order. It declares
  the arrays a symmetric pair, the comparator on their axis, and parasitic
  symmetry but for the outputs' capacitances to the supplies, which the
  comparator's own schematic lets differ.
- `dac_comparator.stk`: the layout, a stick diagram
  ([stick_format.md](../../docs/stick_format.md)), which places the blocks' own
  cells in two rows of cells and states how they join (see [Layout](#layout)):
  that the comparator's inputs meet the arrays' top plates by abutment, and that
  the arrays are mirror images about its axis, the diagram's `meet` and its
  mirrored row hold, where its Python's test checked them.
- `dac_comparator_layout_golden.txtpb`: the golden hashes of what the diagram
  draws from the parameters on each PDK, without variants of the comparator's
  sizes, which its own golden test draws.

It is a `ledare_block` without a spec yet, of what the DAC and the comparator do
together (the comparator's decisions on the codes that the bottom plates
switch), so it has no spec checks and no sweep, and no other block can use it
until it has one. It has a block's other checks: on each PDK, DRC
(`:dac_comparator_<pdk>_drc`), LVS (`_lvs`), the extraction, the symmetry test
(`_symmetry`), which checks the composed cell's `ParasiticSymmetry`, the
matching test (`_matching`), which leaves the placed blocks' own shortfalls to
their tests, the comparator's and the two capacitor arrays' groups' among them,
as each falls short as its own block's cell does, and the children test; and its
golden test, `:dac_comparator_layout_golden`, and `:dac_comparator_purity`.

## Layout

The layout is its stick diagram, `dac_comparator.stk`, which the framework draws
([proposals/done/stick_hierarchy.md](../../docs/proposals/done/stick_hierarchy.md),
"The DAC comparator"). Each block's pins are where its own layout puts them,
before this one places it (see "Cells that abut their neighbours" in
[layout.md](../../docs/layout.md#cells-that-abut-their-neighbours)):

- The comparator, `//blocks/strongarm`, a row of cells of its own on the frame's
  axis, is drawn to abut its neighbours on every side, its supplies' rails
  reaching its left and right edges, each one pin from edge to edge, and its
  inputs' pins at the bottom edge where its parameters state, as near its axis
  as its tail's column beside them allows: at ±0.59 µm on gf180mcuD, a pitch of
  m3 at G13's relaxed space, and ±0.65 µm on sky130A (its README, "Standing on
  the DAC"). On gf180mcuD the inputs' via2s, topp's and topn's here, keep one
  cut, declined: at the relaxed space a second cut finds no room, and the inputs
  carry no DC current; before the relaxed spaces they took two (its README,
  "G13's relaxed spaces"). A comparator whose inputs stood too near its axis for
  the arrays would make meets that the rows' placement refuses, at the diagram's
  line, as the Python refused a comparator that stated no places for them.
- The arrays, `//blocks/cdac`, are a mirrored row of cells, `XP | XN`, XP
  mirrored, under the comparator's row, the two rows abutting
  (`exact_gap(comparator, arrays, 0)`). Each array's top plate is a column at
  one side of its cell, its middle 0.22 µm (gf180mcuD) or 0.165 µm (sky130A) in
  from the cell's edge, which its own layout places; the mirrored array's faces
  the axis. Each `meet` moves the arrays, as mirror images, so that each top
  plate's column stands under an input and reaches up to it: the pins meet at
  the seam, with no wire between them, which the drawing step checks. The arrays
  are then 0.74 µm (gf180mcuD) and 0.97 µm (sky130A) apart; under the
  StrongARM's earlier layout, whose inputs fell from its pair's gates at ±3.06
  and ±2.32 µm, they would be 5.68 and 4.31 µm apart.
- The comparator's rails go on across the arrays' tops, `m1` as tall as its
  rails, to this cell's edges, where they are its supplies' pins, one each side
  of the comparator. Between them is the comparator's rail, which no pin of this
  cell covers, so a parent's rows read four pins and no rail to continue, and
  land on each by a via. One pin for each supply, the two runs and the rail
  between, is to be built for this block's first parent, the SAR ADC's top level
  (docs/stick_format.md, "Rows of cells"). Each array's ground, its `vss` column
  on `m2` at the cell's outer edge from the array's bottom edge to its top, goes
  on up on `m2` from the array's top edge to the ground rail, which a via1 of
  two cuts joins. On sky130A the rail's middle, where the via stands, is 0.40 µm
  above the arrays, its lower edge 0.24, so only `m1` and a via1's pads stand
  there: the array's ground column is on `m2` for it (its README, "Layout"),
  where a via2's `m3` pad would stand too near the arrays' `m3`.
- The comparator's `clk`, `outp` and `outn` pins and its two `clkb` pins, at its
  sides (its README, "Dummy switches"), are this cell's, and so are the arrays'
  top plates' and bottom plates' pins (`pass_through`), each a copy of the
  child's, metal and all, where a parent joins it: a pin must be on metal of
  this cell, and the flat extraction names each net where the pins stand. Of a
  port that the schematic places at an edge, the pins that reach it are passed:
  `topp` and `topn` at the arrays' top plates' columns, at the bottom edge, and
  not at the comparator's inputs, which the plates meet inside the cell. On
  gf180mcuD the `clkb` columns end in a via of two cuts across them, whose
  landings the comparator's routes draw and the copies cover. The comparator's
  G13 pads both cuts, and fills the notch between their pads, so DMF.5 finds no
  narrow end there.
- On gf180mcuD, NDMY over the arrays and the gap between them merges theirs,
  which must be 20 µm apart or merged (DE.4): the diagram states the two arrays
  together (`exclude_fill`), which merges their own areas over the 0.74 µm gap
  and the 1.7 µm strips between them and the arrays' edges, where the arrays'
  own fill doesn't stand; PMNDMY covers it too. On sky130A, whose waffle drops
  ask no space, it draws nothing. Each block carries its own fill, and this
  cell's own fill fills around them, beside the comparator.
- The arrays don't state that they abut their neighbours (`abut`): their top
  edges have `m3` and, on gf180mcuD, NDMY within the margins that the boundary
  rule would keep. The comparator keeps its margins, and the rows' placement
  stands the two rows by the rules between their shapes, the meet's pins' metal
  joined, so the seam is held by the placement and by DRC on the composed cell.

The cell is 76.12 × 62.25 µm on sky130A and 116.35 × 91.675 µm on gf180mcuD,
4738 and 10666 µm²: on sky130A 0.14 µm taller than its Python drew it, as the
arrays' ground columns on `m2` take a stack of vias at their top shields, whose
`m3` pad, at its least area, reaches 0.185 µm past the shield (the array's
README); on gf180mcuD as its Python drew it. The StrongARM is 0.44 and 0.54 µm
taller for the tap row between its latch and its pair (and on gf180mcuD 0.155 µm
more since step 8c's metal around the matched contacts), which holds every
transistor of the cell within sky130A's 6 µm of a tap (its README, "The tap row
between the latch and the pair"): the worst, its latch, 2.303 µm from its taps
on sky130A, where it was 7.851 µm. Its sign-off test holds the composed cell to
the 6 µm that sky130A's descriptor gives
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 4).

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| DRC | passes | passes |
| LVS | passes | passes |
| Parasitics that differ from their mirror images' | 0 of 1322 | 0 of 1154 |

The symmetry check compares each net's capacitances with its mirror image's,
which an array moved a little along the seam leaves alike: it shows that the
halves are drawn alike, and the diagram's mirrored row that they are mirror
images about the comparator's axis, and its meets, which the drawing step
checks, and DRC that the inputs meet the top plates.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/dac_comparator:dac_comparator_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
