# Preamplifier

A fully differential preamplifier for the inputs of the StrongARM
comparator ([strongarm](../strongarm)) in a SAR ADC: an NMOS differential
pair (M1, M2) with diode-connected PMOS loads (M3, M4), and an NMOS tail
(M0) that mirrors the bias current fed into `ibias` through the
diode-connected M5, `tail_ratio` times. `outn` is M1's drain and `outp`
M2's, so `outp` rises and `outn` falls when `inp` rises above `inn`. In
front of the comparator, it divides the comparator's offset and noise by
its gain, and is meant to keep the comparator's kickback off the capacitor
DAC, which the spec doesn't measure (see below).

* `preamp.py`: the schematic, with (M1, M2) and (M3, M4) as symmetric
  pairs, and its matched groups (see [Matching](#matching)).
* `preamp_bench.py`: in one simulation, with the inputs at a common mode
  and a capacitor on each output: the operating point (the outputs' common
  mode and the supply current), the differential AC response (the gain at
  low frequency and the -3 dB bandwidth), and a DC sweep of the input
  difference, whose point of equal outputs is the input-referred offset.
  Monte Carlo samples run only the sweep. In a transient simulation, the
  input difference changes once per clock period, as a SAR's DAC steps it,
  and the outputs are read half a period after each change.
* `preamp_layout.py`: the layout (see below).
* `preamp_spec.py`: with the bias current of the parameters, the inputs at
  half the supply (the common mode of a capacitor DAC's top plates) and the
  StrongARM's input capacitance on each output, over corners, temperatures
  (-40, 27 and 125 °C) and supplies (0.9, 1 and 1.1 of the nominal one):
  gain, bandwidth, the outputs' common mode, the supply current, the offset
  without mismatch, and how the outputs recover from a large input; the
  3-sigma offset from mismatch over 50 Monte Carlo samples at each corner
  and temperature; the offset per unit of a gradient across the die; and
  the cell's width and area.

The block has parameters for gf180mcuD only: on sky130A, its loads can't
meet the spec (see below). The separate [resistor-load preamplifier](../resistor_preamp)
implements the SKY130 alternative with the same ports and behavioral limits.
The parameter file says why the sizes are what
they are: a wide input pair towards weak inversion, for a high
transconductance per current, loads as short as the PDK allows, and a
tail current that weighs gain and recovery against the outputs' common
mode.

## Spec

The limits follow from the StrongARM, but for the supply current's and
the area's:

* The load, 40 fF on gf180mcuD, is the gate capacitance of the
  StrongARM's input transistor while it evaluates, W L Cox and the
  overlaps (12 × 0.5 µm: 29 fF, measured by AC analysis of the StrongARM
  with its clock high; 9 fF with it low), with room for the wiring between
  the two blocks. (The spec has sky130A's limits too: 50 fF, for the
  StrongARM's 16 × 0.3 µm input transistor there, 41 fF, and 732 MHz from
  its 2 ns clock.)
* The bandwidth lets the outputs settle to 1 % of a small step, 4.6 time
  constants, in half the StrongARM's clock period, while it resets:
  293 MHz with its 5 ns clock.
* A large step takes longer. While the large input lasts, the input
  transistor on one side is off, and its output rises towards the supply,
  its load carrying no current; when the input changes, that output falls
  only as fast as the input transistor's current discharges it. The spec
  steps the inputs as a SAR conversion does, once per clock period: with a
  fully differential DAC whose references are the supply, the inputs
  differ by up to the supply, and the largest input that a residue near
  zero of the other sign follows is half of that (an input just under half
  the full scale, which the MSB's step leaves just past zero; a longer run
  of large inputs ends in a smaller one, from which the outputs recover
  sooner). After the inputs have been equal, then half the supply apart
  for a period, a 5 mV input of the other sign, the input the StrongARM's
  spec resolves, must make the outputs differ by at least those 5 mV, in
  its direction, half a period later, when the StrongARM decides.
* The outputs' common mode must be in the StrongARM's input range, which
  its spec checks from 0.5 to 0.8 of the supply. A diode-connected load
  puts it a PMOS source-gate voltage below the supply, so that it follows
  the supply, which the spec varies by 10 % either way. (The StrongARM's
  spec holds the supply at its nominal value, but on gf180mcuD it decides
  within its limit at 0.9 and 1.1 of it too; see its README.)
* The 3-sigma offset is at most 15 mV, half the StrongARM's limit, so that
  with the StrongARM's offset divided by the gain of at least 10 dB, the
  two together are well within the StrongARM's alone. The StrongARM's
  spec limits its offset at half the supply, and it grows with the common
  mode (see its README): the preamplifier's outputs are at 0.53 to 0.72
  of the supply, and at 0.72, the StrongARM's offset is 36.3 mV (at tt
  and 27 °C, before layout), so that with the limits here the two
  together are at most 18.9 mV. With the gain and the preamplifier's
  offset at their worst corners (10.6 dB and 11.7 mV), they are 15.9 mV,
  against 36.3 mV for the StrongARM alone.
* The offset per unit of a linear gradient across the die, of threshold
  and of current factor, worst over its direction, each polarity's own
  (`Gradients`), at tt, 27 °C and the nominal supply, which the quad
  is drawn to cancel and Monte Carlo mismatch doesn't model: at the
  gradients that every spec assumes ([process.py](../process.py),
  10 mV/mm and 1 %/mm), the offset from each may be a tenth of the
  15 mV budget for the offset from mismatch, on top of the random
  offset, so both together add at most a fifth to it, as in every spec.
  The limits are 150 µm (µV of offset per mV/mm) and 1.5 mV per %/mm
  (see [Gradients](#gradients)).
* The supply current is the bias current times 1 + `tail_ratio`, within
  10 %: the tail is a current source only while it has enough voltage
  across it, which the inputs' common mode sets. That says that the bias
  works, but a larger bias passes it, so the supply current is also at
  most 184.8 µA at any condition: the 168 µA that the parameter file
  chose for gain and recovery, within 10 %, as the OTAs' 30 µA is held to
  33 µA. No README gives the converter a power budget to divide.
* The cell is no wider than the capacitor array's column, 57.58 µm on
  gf180mcuD (`ic/blocks/cdac/sar_adc.py`, which the array's spec holds
  the array to at least): the array's top plates join its inputs, and its
  outputs join the comparator, which stands on the array's top edge (see
  the StrongARM's "Pins"), so it stands between them, in the column. No
  floorplan gives it more room than that, so its area is at most a
  quarter more than it was when the limit was set, 638 µm².

The spec doesn't measure the kickback, which needs a bench with the
StrongARM (no other block could use it while it was known to fail
post-layout on sky130A). Nor does it limit the inputs'
capacitance. The input pair is wide, for gain and a low offset, so each
input is 59 fF at tt and 27 °C with the inputs driven in opposite
directions (38 fF with one driven), twice the StrongARM's 29 fF. That
capacitance is on the DAC's top plate: with the gf180mcuD capacitor array
([cdac](../cdac), 1.74 pF), the DAC's steps lose another 3.3 % of their
size, beyond the 3 % that the array's spec allows for its own parasitic
capacitance. The loss scales the sampled input and the DAC's steps alike,
so it shrinks the residues the comparator sees rather than shifting them.
A narrower pair would load the DAC less, but a 24 µm one gained less than
10 dB.

## sky130A

Sized for sky130A (loads as short as the PDK allows, 4 × 0.15 µm, a
32 µm pair and an 80 µA tail from 10 µA of bias), the preamplifier failed
this spec before layout, in three ways. This was with the StrongARM's
earlier sizes on sky130A, a 4 × 0.3 µm input transistor (11 fF) and a
15 fF load in the spec:

* SKY130's PMOS threshold is high and varies widely: 1.04 V at fs and
  -40 °C, 0.37 V at sf and 125 °C (of a 2 × 0.15 µm transistor, at 100 nA
  times W/L). So the outputs' common mode was 0.65 V (0.36 of the supply)
  at fs and -40 °C, below half the supply at five of the fifteen corners
  and temperatures, and 0.49 V (0.30 of the supply) at fs, -40 °C and 0.9
  of the supply. At -40 °C at tt, ss and fs, the loads' threshold alone is
  more than half the supply, so no size helps there: wider loads raise the
  common mode only towards the threshold, and gain less. Simulated at
  those levels and the nominal supply, the StrongARM's schematic didn't
  decide within its evaluation phase at ss and fs at -40 °C, and took
  longer than its 500 ps limit at tt and -40 °C (662 ps) and at ss and
  27 °C (683 ps).
* After half the supply for a period of the StrongARM's 2 ns clock, a
  5 mV input of the other sign left the outputs on the wrong side half a
  period later at 12 of the 15 corners and temperatures, by up to 58 mV
  (at sf and 125 °C). More tail current recovers sooner, but puts the
  common mode lower still.
* With the inputs at half the supply, the tail had 0.14 to 0.28 V across
  it and carried 63 to 74 µA rather than 80, and 45 µA at sf, -40 °C and
  0.9 of the supply.

Its gain was about 2 (6.1 dB at the worst corner), so it hardly divided
the StrongARM's offset: its own was 20.5 mV at 3 sigma, mostly the loads'
mismatch, and with the StrongARM's 24.1 mV (with its earlier sizes)
divided by the gain, the two together had 23.7 mV, against 24.1 mV for the
StrongARM alone (at a common mode of 0.6 of the supply, where the
StrongARM's spec measured its offset then). The common mode needs PMOS
loads with a lower threshold (SKY130 has them, but Ledare's descriptor of
it has only core and thick-oxide devices, and rows draw only core ones),
loads whose common mode doesn't follow a threshold, such as resistors, or
a comparator with a PMOS input pair; the recovery needs more current than
these loads leave room for, or switches that reset the outputs before each
decision.

## Layout

```text
tap vdd
M3 | M4
M1 M2 | M1 M2
M2 M1 | M2 M1
M5 M0 | M0 M5
tap vss
```

The input pair is a cross-coupled quad: M1 and M2 each have a quarter of
their fingers in each of four places, two in each row and one on each side
of the axis, whose centroid is the middle of the quad, so that a gradient
across the die, in either direction, changes both alike. (M1 and M2 need
a multiple of four fingers; they have eight, two in each place.) The
picture is mirror symmetric as well: names at mirrored places are mirror
images (M1 at the left end of the upper row is mirrored by M2 at its right
end), so the rows draw each half from its own transistors, mirror the
right one, and route each net as its image. The loads are above the quad,
in the supply tap's well, and the tail and the bias transistor below it;
the tail's halves share their source on the axis.

The inputs and outputs then have terminals on both sides of the axis, and
their mirror images are other nets (`inp`'s is `inn`, `outp`'s is `outn`),
so the rows route each on each side separately, to a column on that side,
and join the two columns in the channel above the rows, where each net
crosses its mirror image, as a latch's outputs do. Only one of each net's
columns is its pin, over the whole height of the cell: the left one of
`inn` and `outn`, and the right one of `inp` and `outp`, mirror images of
each other; the other column reaches only from the channels it joins up
to the crossing. Each pair crosses on four `m2` tracks of its own, the
outputs' above the inputs': from the top, the outputs' four, then the
inputs' four, next to the vdd tap row. Both nets of a pair run on its
outer two tracks, from their columns towards the axis, as mirror images,
and each crosses the axis on one of the inner two, a track of its own (see
"Nets that cross the axis" and "A net that crosses the axis has one pin"
in [decisions/rows.md](../../ledare/docs/decisions/rows.md)). The crossing is the
only place whose shapes aren't mirror images, and it still gives the
mirror images of nets the same parasitics: the symmetry test
(`:preamp_gf180mcuD_symmetry`) passes, and none of the 249 capacitances
and resistances it compares differs from its mirror image's by more than
0.58 of the tolerance (0.01 fF plus 1 %, 1 ohm plus 2 %). The largest
difference is between the inputs' capacitances to vdd, 0.317 against
0.310 fF: the inputs' crossing is the lower one, next to the vdd tap row's
rail. The resistances differ by at most 0.46 of the tolerance, 34.09
against 34.87 ohms between M1's drain and `outn`'s pin and their images:
the path from one side to the pin passes through the crossing, where one
net joins its columns on the lower two of the pair's tracks and the other
on the upper two. Every other capacitance is within 0.35 of the
tolerance. Without mismatch, the offset after layout is under 1 µV.

The layout is 22.5 × 28.4 µm and passes DRC and LVS. The rows first
crossed the four nets on four tracks, one each, at different heights (from
the top `inn`, `outn`, `inp` and `outp`, next to the vdd rail), which left
four capacitances 5 to 9 % from their mirror images' (`outp` had 0.11 fF
more to vdd than `outn`). With the sizes the block had then (0.35 µm
loads and a 120 µA tail), crossing on eight tracks made the layout 2.4 µm
taller and cost 1.5 % of the post-layout bandwidth (322 against 327 MHz).

The same sizes with other pictures, to tell which feature does what (all
pass DRC, LVS and the post-layout spec):

| Picture | Symmetry test | Post-layout bandwidth |
|---|---|---|
| `M1 \| M2` | passes | 413 MHz |
| `M1 M2 \| M1 M2` | passes | 410 MHz |
| `M1 M2 \| M1 M2` over `M2 M1 \| M2 M1` | passes | 404 MHz |
| `M1 M2 M2 M1` over `M2 M1 M1 M2` | 18 differ | 420 MHz |

A plain mirrored pair, `M1 | M2`, has no crossing and passes the symmetry
test, but a gradient across the axis changes M1 and M2 in opposite
directions; one row of the quad halves the distance between their
centroids, with the same crossing as two rows. A common-centroid quad
without an axis has its nets routed as they come: 18 parasitics differ
from their mirror images', resistances by up to 22 % (53 against 43 ohms
between the drains and the loads' gates) and capacitances by up to a
factor of 2.9, and the offset without mismatch is 31 µV after layout. The
crossings cost 2.2 % of the plain pair's bandwidth (3.6 % while each net
that crosses had a pin on each side, at 398 MHz). What the quad gains,
the spec's gradient test measures (see [Gradients](#gradients)): at the
gradients that the specs assume, the plain pair's offset from them is
2.7 % of its limit, and the quad's 0.27 %.

Before and after layout, the worst case over each test's conditions:

| | gf180mcuD | post-layout | Limit |
|---|---|---|---|
| Gain | 10.57 dB | 10.57 dB | 10 dB |
| Bandwidth | 462 MHz | 404 MHz | 293 MHz |
| Outputs' common mode, of the supply | 0.534 to 0.718 | 0.534 to 0.717 | 0.5 to 0.8 |
| Supply current | 164.5 to 168.9 µA | 164.5 to 168.9 µA | 168 µA ± 10 % |
| Supply current, highest | 168.9 µA | 168.9 µA | 184.8 µA |
| Width | 22.50 µm | | 57.58 µm |
| Area | 638 µm² | | 798 µm² |
| Outputs half a period after a large input | 16.0 mV | 12.7 mV | at least 5 mV |
| Offset without mismatch | 0 | 0.18 µV | ±1 mV |
| 3-sigma offset (50 samples) | 11.7 mV | 11.3 mV | 15 mV |
| Mean offset | 0.35 mV | 0.63 mV | 3 mV |
| Offset per threshold gradient | 0.396 µm | 0.398 µm | 150 µm |
| Offset per current-factor gradient | 1.18 µV per %/mm | 1.18 µV per %/mm | 1.5 mV per %/mm |

At tt, 27 °C and the nominal supply, the gain is 11.46 dB, the bandwidth
600 MHz (522 MHz after layout) and the outputs' common mode 2.08 V (0.63
of the supply). The bandwidth falls after layout by 13 %, from the
wiring's capacitance on the outputs. The 3-sigma offsets differ after
layout because extraction gives every finger a device of its own, which
draw other random values than the schematic's devices; layout doesn't
change the spread.

## Matching

The schematic's matched groups (`intents=` in `preamp.py`; see
"Symmetry and matching" in [concepts.md](../../ledare/docs/concepts.md)):

* the input pair M1 and M2, precise, as a comparator's input pair is: in
  front of the StrongARM, the preamplifier's offset is the comparator's
  input-referred offset, undivided, and the quad above is drawn for it;
* the loads M3 and M4, moderate, as loads are: their mismatch reaches
  the offset divided by the pair's transconductance over theirs, a fair
  part of it (on sky130A, at the sizes tried there, most of it; see
  above);
* the tail mirror, M5 and the `tail_ratio` units of it that M0 is,
  minimal: it sets only the tail current, and moves both sides alike.

What the layout meets, by `:preamp_gf180mcuD_matching` (the rules each
group falls short of are those that `known_mismatches` in `BUILD.bazel`
lists):

| Group | Level | Meets | Falls short of |
|---|---|---|---|
| M1, M2 | precise | minimal | dummies, no unrelated metal (9.06 % of each one's gate area) |
| M3, M4 | moderate | minimal | interdigitation (centroids 1.6 µm apart, 0.67 of the group's extent), dummies |
| M5, M0 | minimal | minimal | |

The quad meets common centroid (0 nm apart), dispersion, compactness
and the same well edges: what it is drawn for. Two of each member's
eight fingers are at its rows' ends, with no gate beyond them: the
layout doesn't put the rows' dummies there (`row(..., dummies=1)`, step
6 of [proposals/matching.md](../../ledare/docs/proposals/matching.md)).
With a dummy at each end of every row the quad and the loads meet the
dummies rule, but the quad's rows end on `tail` and the tail mirror's on
`ibias`, so their dummies' gates, on `vss`, are routed, the tail
mirror's row turns the other way, and the cell is 21 % larger. And
the other side's output's columns run over it, 9.06 % of each member's
gate area: over M1's, `outp`'s routing column left of the axis, from
between the quad's rows up to the loads, which covers 60 % of one of
M1's eight fingers, in the upper row (7.50 %), and `outp`'s pin, a
column over the whole cell right of the axis (1.56 %); over M2's,
`outn`'s, their mirror images. They are the quad's own drains, each
over the other member's gates, which a group whose columns are clear
(proposals/groups.md's step 10) lets cross its rows: a scratch layout
with the quad kept clear has the same 9.06 % under them, in a cell 2 %
larger. The loads are a plain mirrored pair, `M3 | M4`: with two fingers
each, interdigitated in their mirrored row they would have one a place,
whose mirrored halves face opposite ways, and fall short of the current
direction instead.

After layout, the symmetry test (`:preamp_gf180mcuD_symmetry`) compares
the pair's and the loads' members by the parasitic rules of their
levels, at the operating point that the spec names (`operating_point` in
`preamp_spec.py`: the inputs equal, at half the supply, as
`test_operating_point` simulates the preamplifier). Their drops are
alike to well within a microvolt, the pair's sources on the tail (limit
239 µV) and the loads' on `vdd` (938 µV). The pair's members are each
other's mirror images, as are their drains' nets, so the same coupling
is left to the symmetry test's pairs, which find every parasitic alike.

### Gradients

The spec's gradient test measures the offset, from the bench's sweep, at
tt, 27 °C and the nominal supply, with the inputs at half of it, under
linear gradients across the die, each finger shifted by its place in the
cell (see "Gradients across the die" in
[writing_a_block.md](../../ledare/docs/writing_a_block.md#gradients-across-the-die)).
Of the quad drawn, and of a plain mirrored pair, `M1 | M2` in the quad's
two rows (scratch code; 22.50 × 22.42 µm rather than 22.50 × 28.37 µm),
each polarity's part along x, before / after layout; along y every part
is under 0.0001 µm and µV per %/mm:

| Pair | Threshold: NMOS | PMOS | Worst (µm) | Current factor: NMOS | PMOS | Worst (µV per %/mm) |
|---|---|---|---|---|---|---|
| The quad (drawn) | 0.000 / +0.002 | +0.396 / +0.396 | 0.396 / 0.398 | 0.000 / +0.002 | +1.178 / +1.178 | 1.178 / 1.180 |
| Plain | -3.680 / -3.682 | +0.396 / +0.396 | 4.08 / 4.08 | -2.709 / -2.713 | +1.178 / +1.180 | 3.89 / 3.89 |

* The plain pair's NMOS part is its centroids' distance, 3.7 µm, as a
  shift of either half's threshold is an offset at the input. The quad
  cancels it; what both leave is the loads', a plain mirrored pair
  (`M3 | M4`, centroids 1.6 µm apart), a quarter of their distance for
  the threshold, their transconductance over the pair's, and for the
  current factor their distance times the pair's I_D/g_m.
* Against the limits, 150 µm and 1.5 mV per %/mm, the quad takes 0.27 %
  and 0.08 %, the plain pair 2.7 % and 0.26 %. At 10 mV/mm the plain
  pair's offset is 41 µV and the quad's 4 µV, against 11.3 mV of random
  offset at 3 sigma after layout. For the plain pair to fail, a spec
  would have to assume 370 mV/mm.
* So the spec doesn't need the quad at the gradients that it assumes, and
  the plain pair would cost it nothing that it measures (2.2 % of the
  bandwidth the other way, see Layout). The quad stays: the input pair is
  precise (see Matching), which asks for a common centroid, and the
  matching test checks it; the plain pair would fall short of it.
* The test takes about a second before layout, sixteen DC sweeps, and
  7 s on the extracted netlist.
