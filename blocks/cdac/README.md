<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Capacitor array of a SAR ADC's DAC

The binary-weighted capacitor array of a charge-redistribution DAC, as in a SAR
ADC: bit k is 2^k unit MIM capacitors, and a dummy LSB of one unit terminates
the array, so that it is 2^bits units and bit k's weight is 2^k / 2^bits. The
top plates are all on `top`, the comparator's input; the bottom plates are the
ports `b0`, `b1`, ... and `bd`, which a SAR's switches drive. `vss` is the
substrate, which the top plate's parasitic capacitance is to.

- `cdac.schi.star`: the schematic, a script
  ([schematic_scripts.md](../../docs/schematic_scripts.md)), a capacitor of
  multiplier 2^k per bit. The number of bits sets the ports, so the schematic is
  code. The build writes its generator, `blocks.cdac.cdac`, which the DAC
  comparator imports; the bottom plates are declared in the ordered
  `bottom_plates` port group, LSB first, then the dummy's, each plate's
  capacitor the one whose `b` is on it, and the bench's fixture draws them in
  that order. The capacitors are a matched group at the precise level, as a
  DAC's are: their ratios set its linearity (see "Matching helpers and
  overrides" in `docs/intents.md` and "Blocks declare their groups at the levels
  their targets ask for" in `docs/internal/decisions/blocks.md`).
- `cdac.bench` and its type, CapacitorWeights
  (`measurements/capacitor_weights.py`): each bit's weight, the fraction of a
  step on its bottom plate that reaches the floating top plate, C_k / (C_total +
  C_parasitic), and from the weights the DAC's DNL and INL (from the line
  through the end points) and gain. One AC simulation gives every weight: with
  the top plate driven and the bottom plates at AC ground, a bit's weight is the
  ratio of its bottom plate's current to the top plate's, which by reciprocity
  is the divider's ratio. Measured bit by bit as a divider (one bottom plate
  driven, the top plate to ground through an inductor), the weights agree within
  2e-11, before and after layout. Gain is a quantity in V/V, capacitances in F,
  and DNL and INL are lists of quantities in LSB, by the code, with separate
  magnitudes for systematic limits.
- `cdac.spec`: without mismatch, |DNL| and |INL| at most 0.05 LSB and a gain of
  at least 0.97; with mismatch, the 3-sigma spread of DNL and INL, at the code
  where it is largest over 50 Monte Carlo samples, at most 0.25 LSB. Only at the
  nominal condition: the PDKs' corners vary only transistors, and the
  capacitors' temperature coefficients scale every unit alike. And what the
  array costs: it has no supply, so its cost is its capacitance, which the
  switched-capacitor stage in front of the converter charges every sample and
  the SAR's switches every conversion. The specs of the stage's amplifiers, the
  folded cascode ([folded_cascode](../folded_cascode)) and its alternative, the
  Miller OTA ([miller_ota](../miller_ota)), drive the array and the wiring
  between them as one load, 1 pF on sky130A and 2 pF on gf180mcuD, so the
  array's capacitance, with its top plate's to `vss`, may be at most that load
  less 100 fF for the wiring, 0.9 pF and 1.9 pF; larger units, which match
  better, pay for their capacitance. Its area may be at most a quarter more than
  the cell's when the limit was set (below), as no floorplan gives it room, and
  the cell is at least as wide as the column that it gives the comparator and
  the preamplifier.
- `requirements/<pdk>.txtpb`: what a use requires of the array on each PDK,
  which the spec reads (`CdacRequirements`): the wiring's share of the stage's
  load, and the limits on the nonlinearity, the gain, the spread from mismatch
  and the area, with where each comes from.
- `requirements/sar_adc.bzl`: what the SAR ADC states about the blocks around
  the array, `SAR_ADC`, which their BUILD files put into their requirements, so
  that the blocks that each statement concerns can't drift apart: the width of
  the array's column, which the comparators' and the preamplifiers' specs hold
  them to at most (`max_width`) and this spec the array to at least
  (`min_width`), and the stage's load, which the folded cascode's and the Miller
  OTA's specs settle into (`load`) and this spec holds the array below
  (`stage_load`); and what the converter states about each role that two or more
  blocks fill, on every process: the comparator (its clock, load, DAC, smallest
  input, time to decide it and offset), the preamplifier in front of it, and the
  stage's amplifier (its resolution, settling time, capacitors, full scale,
  offset and phase margin).
- `cdac.stk.star`: the layout, a script
  ([procedural_layouts.md](../../docs/procedural_layouts.md)): which unit goes
  where, its `_common_centroid`, and the rows of units and their routing (see
  below). `cdac_grid_test.py` checks its grid, as the build declares its rows.

A fully differential DAC is two arrays, mirror images, under the comparator that
stands on them, whose inputs meet their top plates' columns by abutment:
[dac_comparator](../dac_comparator) composes them with the StrongARM, from this
block's own parameter files, which `BUILD.bazel` exports for it.

Both PDKs have 5 bits. The units are 3 µm square on sky130A (20 fF, 640 fF in
all) and 5 µm square on gf180mcuD (54.5 fF, the smallest the PDK allows; 1.74 pF
in all); the parameter files say why.

The example draws its 32 units in one lowering. Each added bit doubles the unit
count. When sizing a substantially larger variant, plan separate lowerings for
its tiles and measure both tile and parent cost. See
[Partitioning a large array](../../docs/procedural_layouts.md#partitioning-a-large-array).

The bench and spec are data, `cdac.bench` and `cdac.spec`
([bench_format.md](../../docs/bench_format.md)), ported from the Python's, whose
checks they recorded the same, record by record, before layout and after it on
both PDKs, and on the same solver requests
([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
step 6). Its instance is of the array's own type, CapacitorWeights
(`measurements/capacitor_weights.py`): one AC point of a fixture that drives the
top plate and holds each bottom plate by a source of its own, LSB first, then
the dummy's. Its DNL is by the code, code 0's 0, as no step reaches it, so that
`worst(weights.dnl_magnitude[1:])` holds every step, each by the code that it
reaches, as the Python's `every(..., start=1)` named them, and
`worst(3 * sigma(weights.dnl[1:]))` each step's spread. Its fixture draws the
five bits that both PDKs' parameters have, `DUT([top] [b0] ... [bd] [vss])`,
where the Python bench bound the plates from the DUT's pins: a variant of other
`bits` is refused by its check, its DUT's ports not the drawing's, until its
drawing and its plates change.

## Layout

```text
--  C4  C2  C4  C3  C4  --
C3  C3  C4  C2  C4  C3  C1
C4  C4  C4  C0  C4  C4  C4
C1  C3  C4  C2  C4  C3  C3
--  C4  C3  C4  C2  C4  CD
```

A common-centroid grid: C0 in the centre, every other bit's units in pairs
mirrored through it, so that each bit's centroid is the centre; the dummy LSB
and the empty cells in the corners. Pairs are dealt ring by ring, so that half
of each bit's units from C2 up are at the edges, as half of the array's are. The
script draws the grid as rows of capacitor units, the top row first, each unit
on a bottom plate of its own with a leg on the plate's metal down into the
channel below its row
([procedural_layouts.md, Rows of capacitor units](../../docs/procedural_layouts.md#rows-of-capacitor-units)).
Each channel has a track for each bottom plate net in the row, on the metal
above the bottom plates (m4 on sky130A, m5 on gf180mcuD); each unit's foot is
left by a stub on its own metal, under the other tracks, down to a via onto its
track, which an order holds the plate's space below the row. The tracks run
right to the bottom plates' columns, and each row's top plates are joined by a
wire over them, on the same metal, that runs left to the top plate's column, so
the two never cross. Tracks on `vss` at the edges of every channel, and above
the top row, shield the bottom plates' tracks from the top plates' wires;
without them the post-layout DNL was 0.06 LSB on sky130A. Each channel's lower
shield is held the plate's space from the row below with its pads, as the Python
layout that the script replaced held them, and its upper shield, beside the
feet, by its own shapes alone: held by their own shapes both, they took the top
plate's capacitance to `vss` from 18.1 to about 23 fF on sky130A, and the gain
to 0.967, under its 0.97; held with their pads both, the channels were 0.8 µm
taller. The bits stand in the rows in unequal shares, so the channels are
pinned, which keeps the centroids where the grid puts them, at a height that
follows from `bits`: the parameters' `channel_base`, and their `track_pitch` for
each track of the row with the most nets, 5.425 µm on sky130A and 7.32 µm on
gf180mcuD at 5 bits from a row's feet to the row below, the least that the
lowering asked. A track's pitch is more than the metal's width and space, as the
lowering keeps the room of each track's landing via's pad, which `rules()`
doesn't give, so the pitch is a parameter: 0.615 µm on sky130A, against m4's 0.6
µm, and 1.06 µm on gf180mcuD, against m5's 0.95 µm. The base is the least height
that the lowering asks at 5 bits less 4 tracks' pitches, so a variant of other
bits keeps both for its channels. It states its own single cuts, which the proto
names; and from 7 bits on gf180mcuD the rows' one fill exclusion passes the
15,000 µm² that DE.3 allows, which the script would have to split. A tie of the
substrate, a rail of taps below the lowest channel, ties it to `vss`: without
one, the substrate is a node of its own in the extracted netlist. Its rail runs
on right on `m1`, under the columns, to `vss`'s, which it lands on by a via1.
Every port's pin is a column over the cell's height, a via's pad wide, on `m3`,
but the substrate's, `vss`, on `m2`, a via's pad wide or the parameters'
`vss_width`: a parent's ground column stands on it on `m2` and joins the
parent's ground rail on `m1` by a via1 alone, as the
[DAC comparator](../dac_comparator)'s does just above the array, where a via2's
`m3` pad, from a column on `m3`, would stand nearer the array's other columns,
at their least pitch, than the rows' placement holds a parent's metal from them.
The shields join it by stacks of vias from `m2`. The vias where a track or a
shield lands on its column keep one cut, by name (the parameters'
`single_cuts`), as the columns stand at their least pitch; the units' escapes,
the top plates' landings and the tie's hold two.

The layout is 37.6 × 47.0 µm on sky130A and 60.3 × 71.9 µm on gf180mcuD, mostly
channels: across each, a row's plates stand 6.03 µm from the next row's on
sky130A and 8.98 µm on gf180mcuD. On gf180mcuD, NDMY covers the array: DCF.1a
asks for dummy COMP in every gap of 20 µm or more between COMP unless an
exclusion covers it, and the pinned deck, which checks the cell's extent less a
10 µm border, finds such a gap in a cell without diffusion 40 µm or more across.
PMNDMY covers it too: the layout states the array's capacitors fill-sensitive
(`exclude_fill` of its rows), as fill in it would change the units' parasitics
and their matching, and the exclusions cover the units' bounding box, which the
array's own fill keeps out of: on gf180mcuD it has none, on sky130A it stands
around the array. There are no dummy units around the array: a top plate over a
bottom plate is a capacitor to LVS (and on gf180mcuD one without CAP_MK fails
MIMTM.7), which the schematic would need too. The cell, 1768 µm² on sky130A and
4334 µm² on gf180mcuD (the Python layout's 1801 and 4089 µm²), may grow to the
spec's limits, 2238 and 4994 µm². Its width, 37.585 µm on sky130A and 60.255 µm
on gf180mcuD, is at least the column of the comparator and the preamplifier,
which stand on its top edge, 37.575 µm and 57.58 µm
(`requirements/sar_adc.bzl`'s `column_width`, the cell's width when it was set):
the spec holds the cell to at least the column's width, so a change that makes
the array narrower than that fails it until the column, and with it their
limits, changes too. On sky130A `vss`'s column is 1.21 µm wide (`vss_width`) to
hold it there: a via's pad wide, it left the cell 0.555 µm narrower, as the
Python layout's margins, its columns half a pitch out from the units and its tap
past `vss`'s column, are gone.

Its figures today are its qualification table's, which
`bazel run //blocks/cdac:cdac_qualification_table` renders at any commit
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
Before and after layout, as that table gave them when the script replaced the
Python layout (2026-11-23), with the capacitances split by the gain (array =
gain × both):

|  | sky130A | post-layout | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| DNL without mismatch | 0.000 LSB | 0.011 LSB | 0.000 LSB | 0.006 LSB | 0.05 LSB |
| INL without mismatch | 0.000 LSB | 0.008 LSB | 0.000 LSB | 0.003 LSB | 0.05 LSB |
| Gain | 1.000 | 0.971 | 1.000 | 0.980 | 0.97 |
| 3-sigma DNL (50 samples; its 95 % bound) | 0.177 LSB (0.212) | 0.168 LSB (0.202) | 0.155 LSB (0.186) | 0.154 LSB (0.185) | 0.25 LSB |
| 3-sigma INL (50 samples; its 95 % bound) | 0.088 LSB (0.106) | 0.084 LSB (0.101) | 0.092 LSB (0.110) | 0.091 LSB (0.110) | 0.25 LSB |
| Array capacitance | 639 fF | 671 fF | 1745 fF | 1756 fF |  |
| Top plate to `vss` | 0 | 19.8 fF | 0 | 35.3 fF |  |
| Both, against the stage's load | 639 fF | 691 fF | 1745 fF | 1791 fF | 0.9 pF, 1.9 pF |
| Width | 37.585 µm |  | 60.255 µm |  | at least 37.575 µm, 57.58 µm (the column's) |
| Area | 1768 µm² |  | 4334 µm² |  | 2238 µm², 4994 µm² |

The worst 3-sigma DNL is where the MSB switches. The array is 5 % larger on
sky130A after layout (0.6 % on gf180mcuD), from what Magic extracts between the
top plate's metal and the bottom plate besides the MIM device (about 1 fF a
unit), in proportion to the units, so the weights don't change. The top plate's
parasitic capacitance is to `vss`: the substrate, the shields and the tap.
GF180MCU's models vary its MIM capacitors with the die alone, which moves the
gain and not the steps, so their mismatch on gf180mcuD is one that Ledare gives
them from the PDK's matching figure, read as 3 sigma of two capacitors'
difference: a 5 µm unit's 1.05 % (sigma)
([ledare/toolbox/ngspice/docs/decisions.md](../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator)).
Before and after layout the samples are the same: each unit's random value
depends on the sample and its identity (ledare/sim/mismatch.py), and a schematic
capacitor of multiplier 2^k takes its units' values summed over the root of
their number, which the models' mismatch, scaled with the multiplier, spreads
alike. So the 3-sigma values differ by what the layout does: 4.5 % less after
layout on sky130A and 0.6 % on gf180mcuD, as extraction adds the top plate's
capacitance to every step.

The simulations don't see gradients across the die or edge effects in etching,
which the common centroid is for; nor the plates' settling, only their
capacitance at 1 MHz.

## Matching

The capacitors are a matched group at the precise level (`cdac.schi.star`), as a
DAC's are. The matching test (`:cdac_<pdk>_matching`) measures the group by its
plates, as it measures a group of transistors by its fingers (see "Checks" in
[layout.md](../../docs/layout.md#checks)), and the symmetry test by its bottom
plates' wiring to the top plate, per unit, which adds to each bit's weight;
`cdac_grid_test.py` checks the grid of names above. Of precise's techniques, the
layout draws units of one size, and a common centroid for every bit, C0 to C4,
at the array's centre. The dummy LSB, CD, is a member of the group too, and its
one unit is in a corner, so the group as declared has no common centroid: a
gradient changes CD against the bits, which changes the array's total and so
every bit's weight alike, a gain error, which the DNL and INL from the line
through the end points don't see. The units of each bit from C2 up are dispersed
ring by ring, half of them at the array's edges; C0's one unit is at the centre
and C1's two at the edges, so the members of one and two units can't be spread
as the larger bits are. Nor are there dummy units around the array, which LVS
would take for capacitors (see Layout).

So the group falls short, on both PDKs, of the interdigitation and the common
centroid, by CD's place (its centroid 0.50 of the grid's extent from the bits');
of the dispersion, by C0 and CD; of the dummies, by its 17 units at the grid's
edges; of the compactness, by the channels between its rows, 8.98 µm on
gf180mcuD and 6.03 µm on sky130A, past Ledare's 5 µm tolerance; and of the
non-minimum size, a guideline, its 5 µm and 3 µm units against twice the least
MIM, 10 µm and, by Ledare's estimate, 4 µm, which would take the array's
capacitance past the stage load that the SAR ADC gives it; and of the same
wiring, as each row's top plates are joined by one wire that runs left to the
top plate's column, so that a unit's wiring to the pin grows with its place:
C0's, at the grid's centre, 5.69 ohms a plate and CD's, at a corner, 11.4 on
gf180mcuD, 49.9 % apart, and 2.77 and 5.35 on sky130A, 48.3 %. Of the symmetry
test's rules, the group falls short of the same coupling on both PDKs: the
wiring between each bit's bottom plates and the top plate adds 0.28 to 0.53 fF a
unit on gf180mcuD, C0's at the centre the most and CD's at a corner the least,
and 0.95 to 1.08 fF on sky130A, CD's the least, against a tenth of two units'
spread at one sigma, 0.081 fF and 0.024 fF between bits of one unit and less
between larger ones; the spec holds what it does to the steps, a DNL of 0.006
LSB on gf180mcuD and 0.011 LSB on sky130A after layout. Its drops have nothing
to read: no DC current flows in it, and its spec declares no DC state. Its
exceptions file lists each, with why. It meets the unit devices, the distance,
the same metal and no unrelated conductors; its gate and current directions,
diffusion lengths, well edges and a MIM above it don't apply to plates, and
pass, saying so.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/cdac:cdac_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
