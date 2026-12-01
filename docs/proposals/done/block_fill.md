<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: each block's own fill, in its extraction and its specs

Status: built. Each block carries the fill that its PDK's own generator draws
over it, which its extraction reads as floating metal and its specs simulate,
and marks over its box that keep a chip's fill, or a parent's, off it.
[What it moved](#what-it-moved) gives the specs that moved and
[What it costs](#what-it-costs) the extraction and simulation. It reverses
proposals/done/signoff.md's "What is the chip's" for fill, which is now the
block's; density stays the chip's to check. The decisions are in
[decisions/](../../internal/decisions): "A block carries its own fill, ..." and
"A block states where the foundry's fill is kept out, ..." in layout_library.md,
"A block's fill is extracted as floating metal, ..." in verification.md, and
"Ledare patches a PDK's fill generator and Magic's reading of its marks, ..." in
pdks_and_tools.md. It is [pdk_rules.md](pdk_rules.md)'s G30.

## As built

**The generator.** `ledare/layout/fill/fill.py` fills a block's cell in an
action of its own, after the layout's (`LedareFill`): the layout action writes
the GDS as drawn, `<block>_<pdk>_drawn.gds`, and the fill action the block's
GDS, which every check reads. The descriptor names the generator
(`Verification.fill`):

- gf180mcuD: the PDK's KLayout scripts, `fill_all.rb` and the `fill_comp`,
  `fill_poly2` and `fill_metal` that it runs, with `no_scribe_line`, without
  which they leave a 26 µm scribe line empty inside the block's edge. Ledare
  runs them through `strmrun` on a cell of its own that places the block.
- sky130A: the PDK's Magic fill style, `wafflefill()` in sky130A-GDS.tech, which
  Ledare runs itself on a flattened copy of the block, without the PDK's
  `generate_fill.py`: that script fails on a path with a dot in it, needs its
  file named after the top cell, clips each tile's far edge at the cell's width
  rather than its coordinates, and keeps its fill 1.5 µm inside each tile. Of
  the style's passes the descriptor keeps the coarser (`MagicFill.passes`:
  diffusion and poly all but the finest, li1 coarse and medium, each metal
  coarse and medium), and each metal's obstruction takes the metals beside it
  too (`MagicFill.keep_outs`), so that a square keeps the pass's space from the
  metal above and below it as from its own. That is Ledare's choice of the PDK's
  style, which the PDK's rules allow either way: every pass keeps them.

**The analog fill on sky130A.** With every pass, the style's finer squares fill
gaps between a block's wires, and moved what the blocks couple: the
resistor-load preamplifier's `outp` from 17.27 fF to 24.6 fF to its neighbours
(+42 %), the StrongARM's outputs by 28 % and its M1 by 17 %, and the StrongARM's
threshold scan then found no transition, as the fill doubled its decision memory
(its hysteresis at fs, common mode 0.8 V, from 0.45 mV to 0.85 mV). The coarse
and medium passes alone moved the preamplifier's `outp` by 19 %; the coarse
passes with the metals beside them in each obstruction by 6 %, and the
StrongARM's M1 by 2 %. The latter is built. Its densities on the preamplifier
are li1 17 %, m1 13 %, m2 6 %, m3 16 % and m5 39 %. No block-level density rule
applies: SkyWater's m1.x.1 to m4.x.1 (30 % to 70 % metal under waffle drops in a
700 µm window) are of class RC, for cells of 40,000 µm² and more, the chip's;
the density deck's most is 60 %.

**The ring at a block's edge.** While the generator runs, each fill layer's
`block`, a layer that it keeps its fill out of, is drawn as a ring inside the
box (`FillLayer.edge_nm`), so that whatever stands outside the box, a
neighbour's or a parent's shapes or the areas that they keep fill out of, is as
far from the block's fill as the generator keeps its fill from any of them: the
block knows nothing of its neighbours. On gf180mcuD the scripts keep no space
from a block layer, so each ring is the largest space that the scripts keep, and
the manual asks, from what a block may draw: 4 µm for dummy COMP (DCF.6b, from
DNWELL), 29.7 µm for dummy poly2 (DPF.11, from NDMY) and 6 µm for dummy metal
(DM.8, from FuseTop and PMNDMY). On sky130A the style grows each block layer by
its pass's space, so each ring is the grid's 5 nm.

**The marks.** Once filled, the block's box gets the PDK's marks (`Fill.marks`),
which the PDK's fill, run over a parent or a chip, keeps out of:

- sky130A: SkyWater's waffle drops on all seven layers, cfom 22:24, cp1m 33:24,
  cmm1 62:24, cmm2 105:52, cmm3 107:24, cmm4 112:4 and cmm5 117:4, which x.15a
  allows in the die and the style reads as obstructions, li1's with cmm1's.
- gf180mcuD: the place-and-route blockages `Metal1_BLK` to `MetalT_BLK` (34:5,
  36:5, 42:5, 46:5, 81:5, 53:5) and `PR_bndry` (0:0), the manual's EDA marks,
  and two layers that the manual doesn't define, `COMP_BLK` 22:5 and `Poly2_BLK`
  30:5, after its datatype-5 convention, for dummy COMP and dummy poly2. A
  parent's fill strips those two from the blocks that it places, and an
  integrator's from the top, so that no foundry sees them.

**Hierarchy.** A block that places blocks fills each first, as each fills
itself, bottom up, then its own area around them, keeping out of their marks;
what it adds to a cell is in a cell of its own, the cell's name with `_fill`, so
the rest of the GDS is as drawn. A parent routes over a block only on layers
that the block leaves open (`Layout.leave_open`, none by default): an open layer
gets no squares and no mark, the parent's fill covers it, and the block's
sign-off says that routing and fill there aren't in its results. A parent's
shape over a block on a layer that it fills, beyond the ring and its own shapes
and pins, is an error of the parent's `finish` naming both, and so are two
blocks whose boxes overlap. A block left open where a PDK's mark keeps two
layers together (sky130A's cmm1, li1 with m1) leaves both open. The buffer's
inverters leave m3 and m4 open, where the buffer runs its supplies and its
stages' joins.

**Mirrored fill.** The generators' lattices are no mirror images, and their
squares coupled the mirror images of nets unequally: the preamplifier's inputs
to vss on gf180mcuD, 2.078 and 2.123 fF. A block whose schematic declares mirror
images gets fill that is its own image across its axis (`Fill.mirrored`, both
PDKs): the generator fills the side left of the axis, with the image of the
right side standing there, and the fill is mirrored, each square half the
generator's space between squares from the axis (`FillLayer.space_nm`); beyond
the band that the box spans on both sides, the generator's own. A block whose
picture is its own image top to bottom as a whole (`mirror_y` without `within`),
as the mirror bank's is, gets fill that is also its own image across its box's
middle row (`Cell.top_to_bottom`), so half a turn about the centre too: its
crossing tracks, `outa`'s and `outb`'s, are each other's half turn, and with the
fill mirrored across the axis alone `ibias` coupled them 2.006 and 1.952 fF.

**Stated exclusions.** A block still states its fill-sensitive areas
(`Layout.exclude_fill`, G16), which its own fill keeps out of, so it meets
DCF.11a and DPF.18. On sky130A a statement draws the seven waffle drops over the
area: no SkyWater rule asks for an exclusion, so drawing one is Ledare's
reading, which the sign-off names. A block that places blocks states them
together where the PDK asks the areas of its diffusion fill's exclusion to stand
further apart than the blocks' do, or merge (GF180MCU's DE.4, 20 µm): the area
is the bounding box of theirs, over the gaps between them and the strips between
their areas and their edges, no wider than their rings, where their own fill
doesn't stand; `finish` refuses one that reaches further. The DAC comparator's
arrays merge so on gf180mcuD, over their 0.74 µm gap and their 1.7 µm strips; on
sky130A, whose waffle drops ask no space, they stay apart.

**Extraction and simulation.** Both PDKs' Magic tech files read the fill layers
as types of their own with no capacitance, so the extraction moves each fill
square onto its layer's drawn datatype before Magic reads the GDS, and drops the
marks: each square is then a floating net with its capacitances.
`ledare/layout/floating.py` takes each node that only capacitors touch out of
the netlist exactly, as the couplings that it adds between the nets around it,
the Schur complement of the capacitance matrix (C_ij += C_if·C_jf/ΣC_f), the
substrate's node kept; nothing is grounded and no coupling dropped for being
small. On a fixture of two m1 wires with a row of squares between them
(`fill_extraction_test`), the coupling with the squares floating lies between
the squares grounded and the most that a floating conductor can add, on both
PDKs. The netlist's header says how many squares were taken out and how many
stated exclusions the block has (`* ledare: own fill ...`), which the Spec line
reads.

**Checks.** DRC runs on the filled cell, with the dummy rules (GF's DCF, DPF and
DM; SkyWater's fill rules); density stays out, the chip's. LVS reads the fill as
nothing: GF's Magic reads it as types of its own that join no net, and
SkyWater's likewise. The symmetry, matching and electromigration checks read the
filled extraction, as every spec.

**The patches.** Each fixes a PDK file that Ledare runs, is a finding in
third_party/drc/upstream_bugs.txtpb with the patch as its workaround and a test
that fails without it, and goes when upstream takes it:

- `gf180mcu_klayout_fill_threads.patch`: `fill_all.rb` takes its thread count
  from the command line as a string, which KLayout's tiling processor refuses.
- `gf180mcu_klayout_fill_unused_cells.patch`: it leaves its unplaced fill cells
  as more top cells.
- `gf180mcu_klayout_fill_metal_blockage.patch`: `fill_metal.rb` keeps its fill
  out of `Metal1_BLK` to `Metal5_BLK`, which it otherwise fills over.
- `gf180mcu_klayout_fill_feol_blockage.patch`: `fill_comp.rb` and
  `fill_poly2.rb` keep theirs out of `COMP_BLK` and `Poly2_BLK`.
- `gf180mcu_magic_blockage_import.patch`: GF's Magic reads `Metal*_BLK` onto its
  fill-block plane; as obstruction types it overwrote contacts and vias under
  them, which broke LVS over `Metal1_BLK` and `Metal2_BLK`, and an `and-not`
  with the metal moved capacitances (38.8 fF to 24.1 fF on a fixture).
- `sky130_magic_waffle_drop_import.patch`: SkyWater's Magic reads the waffle
  drops onto its fill-block plane; as obstructions the diffusion and poly drops
  overwrote the devices under them, on the plane that diffusion and poly share,
  and the metal drops moved the OTA's capacitances from 36.2 fF to 23.9 fF.

**Sign-off.** The Spec line says what the results after layout rest on: the
block's own fill, its squares the PDK's generator's, extracted as floating metal
and taken out exactly; the layers that it leaves open; and on sky130A the
exclusion, Ledare's reading.

**For an integrator.** A stock flow fills over a block unless its fill honours
the marks: GF180MCU's scripts do with the patches above, and SkyWater's Magic
style does as published. After filling a chip, strip `COMP_BLK` and `Poly2_BLK`
from it. Two blocks' NDMYs nearer than 20 µm merge (DE.4), as a parent's
statement merges them. Magic's LVS and extraction of a delivered block need its
tech files patched as above (`sky130_magic_waffle_drop_import.patch`,
`gf180mcu_magic_blockage_import.patch`): a stock Magic reads the marks as
obstructions of the planes of devices and wires, so that SkyWater's diffusion
and poly waffle drops overwrite the devices under them and GF180MCU's metal
blockages the contacts and vias, LVS fails, and the extracted capacitances
shift. See layout.md, "For an integrator".

## What it moved

Every block passes its specs after layout with its own fill, on both PDKs, as
before; the listed shortfalls stay listed, the folded cascode's on gf180mcuD
moved 0.08 % at most. Of the 712 values that the qualification tables give after
layout, the blocks' with and without their fill on the same base, 120 moved: 84
by less than 1 %, 31 by 1 to 5 %, four by 5 to 20 % and one by 97 %. The most,
each within its limit:

| Block, PDK | Value | Without fill | With it | Limit |
| -- | -- | -- | -- | -- |
| buck stage, gf180mcuD | inductor drift | 0.000282 | 0.000554 | ≤ 0.001 |
| current DAC, sky130A | sampled error | 1.779 µLSB | 1.587 µLSB | ≤ 50 mLSB |
| buck stage, sky130A | inductor drift | 0.000112 | 0.000101 | ≤ 0.001 |
| mirror bank, sky130A | ibias coupling | 8.300 fF | 8.927 fF | ≤ 24.1 fF |
| current DAC, gf180mcuD | INL 2 per current-factor gradient | 20.82 nLSB/(%/mm) | 22.19 nLSB/(%/mm) | ≤ 25 mLSB/(%/mm) |
| double tail, sky130A | offset, mean | 2.627 µV | 2.503 µV | ≤ 5 mV |
| mirror bank, gf180mcuD | ibias coupling | 6.641 fF | 6.886 fF | ≤ 13.8 fF |
| cdac, sky130A | DNL | 4.917 mLSB | 5.097 mLSB | ≤ 50 mLSB |
| StrongARM, sky130A | lower threshold | −612.5 µV | −593.7 µV | ≥ −1.5 mV |

The buffer's values didn't move, nor any of the blocks without fill of their
own. Its inverters leave m3 and m4 open, where it runs its wires; the DAC
comparator, which has no spec, states its arrays together, and passes DRC, LVS
and its symmetry and matching tests. The Spec line of the sign-off table names
the fill after layout, as on the mirror bank on sky130A: "after layout, with
Ledare's rough estimate of the diffusion's resistance where a source's or a
drain's contacts don't span its width, in 48 of its 48 transistors, adding at
most 4.0 mΩ a terminal and with its own fill, 196 squares of SkyWater's Magic
fill style, its coarser passes kept from the metals beside, Ledare's choice,
extracted as floating metal and taken out exactly as the couplings that they
add"; on the inverter, "and without the fill or wiring over it on m3 and m4,
which it leaves open to what places it"; and on the cdac on sky130A, "and its
fill kept out of 1 stated area by SkyWater's waffle drops, Ledare's reading, as
no rule of SkyWater's asks for them".

## What it costs

Extracting the 59 layouts took 76 s with their fill against 56 s without it, at
most 9 s a layout, and filling them 48 s in all, each run of a generator a
second or less. The netlists grew 0.1 % in lines and 0.3 % in capacitors in all,
as each square's couplings mostly join pairs of nets that couple already; the
most, the DAC comparator's on sky130A, 18.5 % of its capacitors. The post-layout
simulations of the eight blocks with the most fill, run without it and with it
on one host, took 9226 s and 8982 s: −7 % to +7 % a block, but the current DAC's
on gf180mcuD, +44 %, 47 s, whose netlist gained 4.9 % of its capacitors. The
fill costs no simulation time beyond the runs' noise.

## What an exclusion buys

The cdac states its array fill-sensitive, the one block that states an area.
Without the statement, on sky130A its own fill grows from 225 squares to 706,
into the array, which the style keeps 3 µm from the plates' metals and those
beside them, and its values hardly move: DNL 4.61 mLSB where it is 5.10, INL
3.43 mLSB where 3.56, gain 0.9824 where 0.9809, and its capacitance 682.3 fF
where 682.1 fF, against limits of 50 mLSB, 0.97 and 900 fF. On gf180mcuD its own
fill gets no room in the array either way, kept 6 µm from its capacitors (DM.8),
so nothing moves but DRC: without the statement its units' NDMYs, nearer each
other than 20 µm, fail DE.4 262 times. So on gf180mcuD the exclusion keeps DE.4,
and on sky130A it buys nothing that the specs measure; the cdac keeps it on
both, as a statement is the layout's, the same on each PDK. This answers 7.7's
note 2, section 13's exclusion of fill and DE.1's coupling
([pdk_rules.md](pdk_rules.md)).

## Rejected

Each measured on the blocks' layouts:

- **Leaving the chip's generator no room** (G30 as defined): an exact check per
  fill layer that no chip square fits over the block, and a second pass of
  Ledare's squares where one did. On gf180mcuD one run left room wholly inside
  17 of 30 layouts; a second pass closed it in 184 squares, up to 19 rounds and
  1.3 s a block, off the scripts' lattice, which breaks DCF.1c, DCF.2a, DCF.3,
  DPF.1 and DM.10 locally. Room across the box's edge stayed in 29, up to 4.7 µm
  deep on COMP: a strip narrower than a square, which the block's own fill can't
  take. The check also mirrors one generator, which any other's lattice undoes.
- **Accepting squares across the edge**, the second pass closing the inside: a
  chip's square over the block's edge, which its results leave out.
- **Pocket marks** (PMNDMY on gf180mcuD, waffle drops on sky130A, only where a
  chip square could land): converged in 1 to 8 rounds, over 10 % of the blocks'
  area (30 % to 100 % of small ones), and their 6 µm and 8 µm halos left 22 % of
  the blocks' own metal and poly fill; 21 of 27 layouts lost all of it. They
  depend on one generator's lattice and spaces, and on every edit of the block;
  dummy COMP still found room (1318 µm² in 11 layouts), as NDMY in pieces can't
  close it (DPF.11 keeps dummy poly2 29.7 µm off, DE.4 merges them).
- **SkyWater's `.be` blockages and `prBndry`**: the style honours them, but
  metblk.1 and metblk.2 forbid metal and li1 over the blockages, and metblk.6
  `prBndry` in a layout.
- **NDMY and PMNDMY over the whole block** (gf180mcuD): the block's own dummies
  under them break DCF.11a and DPF.18, DE.3 caps NDMY at 15,000 µm², and DE.1
  asks for them only where needed.
- **Marks stripped before Ledare's tools, Magic unpatched**: Ledare's flow
  works, but an integrator's stock Magic LVS of a delivered block fails on
  gf180mcuD, and on sky130A over diffusion and poly.
- **Every pass of SkyWater's style**: see The analog fill, above.
- **A ring as wide as the generator's space from metal alone** (2 µm on GF's
  metals): a neighbour's MIM capacitor or stated exclusion at its edge stood 4
  µm from the comparator's own fill in the DAC comparator, against DM.8's 6 µm.
  The wider rings cost the gf180mcuD blocks 23 %, 29 % and 38 % of their m3, m4
  and m5 fill. Keeping each block's exclusions and MIM capacitors inside its box
  by the difference instead would cost a block with resistors 14.7 µm a side
  (DPF.8's 19.7 µm from RES_MK).
- **Fill mirrored across the middle row for every mirrored block**: it cost the
  DAC comparator all its own fill on gf180mcuD and sky130A's blocks 20 % to 100
  % of their metal fill by layer, for no symmetry test that the axis alone
  failed but the mirror bank's.
- **Whole-block blockage on every metal for every block, with no open layers**:
  a parent couldn't route over a child, as the buffer does over its inverters.
  Built as `leave_open`, none by default.
- **A parent's exclusion over its children's whole boxes**, as the DAC
  comparator stated before: it covers their own fill, against DCF.11a and
  DPF.18.

## Later

- Proposing upstream: the patches above, and to GF, `COMP_BLK` and `Poly2_BLK`
  as layers of its own, or another way to keep its fill scripts off a filled
  block's diffusion and poly.
- A block's densities checked where the PDK publishes a block-level rule, which
  neither does today. Under their waffle drops the sky130A blocks' metal is 0 %
  to 64 % of their area by layer (m1 0 to 47 %, m2 0 to 16 %, m3 0 to 64 %, m4 0
  to 56 %, m5 0 to 40 %), below the 30 % that m1.x.1 to m4.x.1 ask in a window
  at least 30 % covered by waffle drop on most: a chip whose blocks cover that
  much of a window must meet the rule from their fill, or not at all.
