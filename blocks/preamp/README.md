<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Preamplifier

A fully differential preamplifier for the inputs of the StrongARM comparator
([strongarm](../strongarm)) in a SAR ADC: an NMOS differential pair (M1, M2)
with diode-connected PMOS loads (M3, M4), and an NMOS tail (M0) that mirrors the
bias current fed into `ibias` through the diode-connected M5, `tail_ratio`
times. `outn` is M1's drain and `outp` M2's, so `outp` rises and `outn` falls
when `inp` rises above `inn`. In front of the comparator, it divides the
comparator's offset and noise by its gain, and is meant to keep the comparator's
kickback off the capacitor DAC, which the spec doesn't measure (see below).

- `preamp.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), with (M1, M2) and
  (M3, M4) as symmetric pairs, and its matched groups (see
  [Matching](#matching)).
- `preamp.bench` and `preamp.spec`: the bench and spec, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  preamplifier against. The bench's fixture, `inputs`, biases it by its bias
  current, holds its inputs `held` apart about half the supply (the common mode
  of a capacitor DAC's top plates), or equal, drives them by a differential AC
  input of 1 V, VINN's half at `ac_phase = q("180 deg")`, and loads each output
  with the StrongARM's input capacitance. Its instances are each a simulation of
  its own: an OperatingPoint of the outputs and the supply's current, a
  DifferentialLowPassResponse, the gain at low frequency and the -3 dB bandwidth
  of the outputs per volt of the inputs' difference, a SweptOffset of inp about
  inn, whose point of equal outputs is the input-referred offset and which Monte
  Carlo samples run alone, and an InputRecovery, which steps the inputs'
  difference once per clock period, as a SAR's DAC steps it, and reads the
  outputs half a period after each step. The spec holds, over corners,
  temperatures (-40, 27 and 125 °C) and supplies (0.9, 1 and 1.1 of the nominal
  one), the gain, the bandwidth, the outputs' common mode, the supply current,
  the offset without mismatch, and how the outputs recover from a large input;
  the 3-sigma offset from mismatch over 50 Monte Carlo samples at each corner
  and temperature; the offset per unit of a gradient across the die; and the
  cell's width and area. Its steered DC states hold the inputs apart by the
  large input, `held = large` and `-large`. Before the switch, its Python bench
  measured the operating point, the response and the offset in one simulation,
  and then in one each, as the types plan them, which moved the operating
  point's and the response's figures in their last digits; the runner's check on
  gf180mcuD, before layout and after it, was then the Python check's, record by
  record
  ([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
  step 6).
- `preamp.stk`: the layout, its stick diagram (see below).

The block has parameters for gf180mcuD only: on sky130A, its loads can't meet
the spec (see below). The separate
[resistor-load preamplifier](../resistor_preamp) implements the SKY130
alternative with the same ports and behavioral limits. The parameter file says
why the sizes are what they are: a wide input pair towards weak inversion, for a
high transconductance per current, loads as short as the PDK allows, and a tail
current that weighs gain and recovery against the outputs' common mode.

## Spec

The limits follow from the StrongARM, but for the supply current's and the
area's:

- The load, 40 fF on gf180mcuD, is the gate capacitance of the StrongARM's input
  transistor while it evaluates, W L Cox and the overlaps (12 × 0.5 µm: 29 fF,
  measured by AC analysis of the StrongARM with its clock high; 9 fF with it
  low), with room for the wiring between the two blocks. (Its spec had sky130A's
  limits too, which are now the requirements of the
  [resistor-load preamplifier](../resistor_preamp), sized for sky130A: 50 fF,
  for the StrongARM's 16 × 0.3 µm input transistor there, 41 fF, and 732 MHz
  from its 2 ns clock.)
- The bandwidth lets the outputs settle to 1 % of a small step, 4.6 time
  constants, in half the StrongARM's clock period, while it resets: 293 MHz with
  its 5 ns clock.
- A large step takes longer. While the large input lasts, the input transistor
  on one side is off, and its output rises towards the supply, its load carrying
  no current; when the input changes, that output falls only as fast as the
  input transistor's current discharges it. The spec steps the inputs as a SAR
  conversion does, once per clock period: with a fully differential DAC whose
  references are the supply, the inputs differ by up to the supply, and the
  largest input that a residue near zero of the other sign follows is half of
  that (an input just under half the full scale, which the MSB's step leaves
  just past zero; a longer run of large inputs ends in a smaller one, from which
  the outputs recover sooner). After the inputs have been equal, then half the
  supply apart for a period, a 5 mV input of the other sign, the input the
  StrongARM's spec resolves, must make the outputs differ by at least those 5
  mV, in its direction, half a period later, when the StrongARM decides.
- The outputs' common mode must be in the StrongARM's input range, which its
  spec checks from 0.5 to 0.8 of the supply. A diode-connected load puts it a
  PMOS source-gate voltage below the supply, so that it follows the supply,
  which the spec varies by 10 % either way. (The StrongARM's spec holds the
  supply at its nominal value, but on gf180mcuD it decides within its limit at
  0.9 and 1.1 of it too; see its README.)
- The 3-sigma offset is at most 15 mV, half the StrongARM's limit, so that with
  the StrongARM's offset divided by the gain of at least 10 dB, the two together
  are well within the StrongARM's alone. The StrongARM's spec limits its offset
  at half the supply, and it grows with the common mode (see its README): the
  preamplifier's outputs are at 0.53 to 0.72 of the supply, and at 0.72, the
  StrongARM's offset is 36.3 mV (at tt and 27 °C, before layout), so that with
  the limits here the two together are at most 18.9 mV. With the gain and the
  preamplifier's offset at their worst corners (10.6 dB and 11.7 mV), they are
  15.9 mV, against 36.3 mV for the StrongARM alone.
- The offset per unit of a linear gradient across the die, of threshold and of
  current factor, worst over its direction, each polarity's own (`gradients`),
  at tt, 27 °C and the nominal supply, which the quad is drawn to cancel and
  Monte Carlo mismatch doesn't model: at the gradients that every spec assumes
  ([process.txtpb](../process.txtpb), 10 mV/mm and 1 %/mm), the offset from each
  may be a tenth of the 15 mV budget for the offset from mismatch, on top of the
  random offset, so both together add at most a fifth to it, as in every spec.
  The limits are 150 µm (µV of offset per mV/mm) and 1.5 mV per %/mm (see
  [Gradients](#gradients)).
- The supply current is the bias current times 1 + `tail_ratio`, within 10 %:
  the tail is a current source only while it has enough voltage across it, which
  the inputs' common mode sets. That says that the bias works, but a larger bias
  passes it, so the supply current is also at most 184.8 µA at any condition:
  the 168 µA that the parameter file chose for gain and recovery, within 10 %,
  as the OTAs' 30 µA is held to 33 µA. No README gives the converter a power
  budget to divide.
- The cell is no wider than the capacitor array's column, 57.58 µm on gf180mcuD
  (its requirements' `max_width`, from `blocks/cdac/requirements/sar_adc.bzl`,
  which the array's spec holds the array to at least): the array's top plates
  join its inputs, and its outputs join the comparator, which stands on the
  array's top edge (see the StrongARM's "Pins"), so it stands between them, in
  the column. No floorplan gives it more room than that, so its area is at most
  a quarter more than it was when the limit was set, 638 µm².

These conditions and limits are the block's requirements (`PreampRequirements`),
which the spec reads, with where each comes from: what the SAR ADC states about
the preamplifier and the comparator, the column, the comparator's clock, 5 mV
input and offset, the load, the gain, the outputs' common mode, the large input,
the share of the comparator's offset and the other offsets, is `SAR_ADC`'s
([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)), which the resistor-load
preamplifier takes on sky130A, and the supply current and the area are in
`requirements/gf180mcuD.txtpb`. The bandwidth and the offset's limit are
derived. How the tests measure stays in the spec: the conditions, the inputs at
half the supply, the settling in half a clock period, the supply current within
10 % of the bias's, the 50 samples, and the gradients' tenth of the offset
budget.

The spec doesn't measure the kickback, which needs a bench with the StrongARM
(no other block could use it while it was known to fail post-layout on sky130A).
Nor does it limit the inputs' capacitance. The input pair is wide, for gain and
a low offset, so each input is 59 fF at tt and 27 °C with the inputs driven in
opposite directions (38 fF with one driven), twice the StrongARM's 29 fF. That
capacitance is on the DAC's top plate: with the gf180mcuD capacitor array
([cdac](../cdac), 1.74 pF), the DAC's steps lose another 3.3 % of their size,
beyond the 3 % that the array's spec allows for its own parasitic capacitance.
The loss scales the sampled input and the DAC's steps alike, so it shrinks the
residues the comparator sees rather than shifting them. A narrower pair would
load the DAC less, but a 24 µm one gained less than 10 dB.

## sky130A

Sized for sky130A (loads as short as the PDK allows, 4 × 0.15 µm, a 32 µm pair
and an 80 µA tail from 10 µA of bias), the preamplifier failed this spec before
layout, in three ways. This was with the StrongARM's earlier sizes on sky130A, a
4 × 0.3 µm input transistor (11 fF) and a 15 fF load in the spec:

- SKY130's PMOS threshold is high and varies widely: 1.04 V at fs and -40 °C,
  0.37 V at sf and 125 °C (of a 2 × 0.15 µm transistor, at 100 nA times W/L). So
  the outputs' common mode was 0.65 V (0.36 of the supply) at fs and -40 °C,
  below half the supply at five of the fifteen corners and temperatures, and
  0.49 V (0.30 of the supply) at fs, -40 °C and 0.9 of the supply. At -40 °C at
  tt, ss and fs, the loads' threshold alone is more than half the supply, so no
  size helps there: wider loads raise the common mode only towards the
  threshold, and gain less. Simulated at those levels and the nominal supply,
  the StrongARM's schematic didn't decide within its evaluation phase at ss and
  fs at -40 °C, and took longer than its 500 ps limit at tt and -40 °C (662 ps)
  and at ss and 27 °C (683 ps).
- After half the supply for a period of the StrongARM's 2 ns clock, a 5 mV input
  of the other sign left the outputs on the wrong side half a period later at 12
  of the 15 corners and temperatures, by up to 58 mV (at sf and 125 °C). More
  tail current recovers sooner, but puts the common mode lower still.
- With the inputs at half the supply, the tail had 0.14 to 0.28 V across it and
  carried 63 to 74 µA rather than 80, and 45 µA at sf, -40 °C and 0.9 of the
  supply.

Its gain was about 2 (6.1 dB at the worst corner), so it hardly divided the
StrongARM's offset: its own was 20.5 mV at 3 sigma, mostly the loads' mismatch,
and with the StrongARM's 24.1 mV (with its earlier sizes) divided by the gain,
the two together had 23.7 mV, against 24.1 mV for the StrongARM alone (at a
common mode of 0.6 of the supply, where the StrongARM's spec measured its offset
then). The common mode needs PMOS loads with a lower threshold (SKY130 has them,
but Ledare's descriptor of it has only core and thick-oxide devices, and rows
draw only core ones), loads whose common mode doesn't follow a threshold, such
as resistors, or a comparator with a PMOS input pair; the recovery needs more
current than these loads leave room for, or switches that reset the outputs
before each decision.

## Layout

```text
tap vdd
M3 | M4
M1 M2 | M1 M2
M2 M1 | M2 M1
M5 M0 | M0 M5
tap vss
```

`preamp.stk`, the block's stick diagram
([stick_format.md](../../docs/stick_format.md)), places these rows natively and
routes them, as the build's actions draw it
([layout.md](../../docs/layout.md#drawing-a-block-from-its-stick-diagram)). It
was written from the routing picture that drew the block until then, and states
what the picture stated (see "The diagram against the picture" below). The input
pair is a cross-coupled quad: M1 and M2 each have a quarter of their fingers in
each of four places, two in each row and one on each side of the axis, whose
centroid is the middle of the quad, so that a gradient across the die, in either
direction, changes both alike. (M1 and M2 need a multiple of four fingers; they
have eight, two in each place.) The rows are mirror symmetric as well: names at
mirrored places are mirror images (M1 at the left end of the upper row is
mirrored by M2 at its right end), and the diagram routes each net on the right
as its image on the left (its `mirror_x`). The loads are above the quad, in the
supply tap's well, and the tail and the bias diode below it; the tail's halves
share their source on the axis.

The inputs and outputs then have terminals on both sides of the axis, and their
mirror images are other nets (`inp`'s is `inn`, `outp`'s is `outn`), so each
side has a column for each of the four. The columns join the quad's drains and
gates in the channels between and beside its rows, and each output's column the
gate of its load, a diode whose drain is strapped to its gate. The inputs'
columns stand on the upper row's gates, over both rows' drains on the same x
(and `inn`'s left one and `inp`'s right one over the lower row's gate there):
each stands in brackets with its gate strap (`[gate(left(quad1)), inn]`), and
passes the drains' vias, which it doesn't list. The outputs' columns that end at
their crossing, `outp`'s on the left and `outn`'s on the right, stand beside the
quad's rows rather than over them, so that no other net's conductor covers the
quad's gates (see Matching). Above the supply's tap the two sides' columns join,
each pair crossing the axis on four `m2` tracks of its own, as the rows engine
crossed them (see "Nets that cross the axis cross on four m2 tracks" in
[decisions/routing.md](../../docs/internal/decisions/routing.md)): the outputs
on the four next to the tap's rail, the inputs on the four above them.

Each port's pin is a strap over the cell's height, one column per net: the left
one of `inn` and `outn`, the right one of `inp` and `outp`, mirror images;
`ibias`'s on the axis; and a column of each supply on each side, landing on its
rail: `vss`'s at ±5.72 µm, between the tail row's straps at ±3.04 and ±6.08 µm,
310 nm wide on `m3` (see below), and `vdd`'s at ±4.86 µm, beyond the loads'
outermost straps at ±1.60 µm. The tail's columns, ±6.34 µm from the axis, join
the quad's sources, collected above each of its rows, and land on the track
below its row that collects the tail's drains, where they stand, in brackets
with them (`[contacts(tail), tail_left, tail_right]`): between its first and
second drains and its fifth and sixth. The bias diode's drains collect on a
track below the tail's, which rises to `ibias`'s pin; the picture didn't strap
them to their gate as its diode connection would read (`ibias.sd+g`), as it
couldn't draw them beside the access to that gate (gap 18 of
[the proposal](../../docs/proposals/done/routing_pictures.md)), and the diagram
keeps its track.

The crossings are the only shapes that aren't mirror images: the middle two of
each pair's tracks, and the steps between them. Each crossing is its own image
turned half a turn (its `half_turn`), and three more `mirror_x` statements, over
the crossings' outer tracks alone (`i3`, `i0` and `o3`, and `o0`), leave the
steps unpaired, so that each free end there stands at the mirror place of the
other net's step, as the picture held them; without them the lowering ran
`outn`'s wire on `o3` past the axis, beside `inn`'s on `i0`, and the inputs'
capacitances to the outputs differed by 0.75 of the tolerance (3.011 against
2.981 fF). The symmetry test (`:preamp_gf180mcuD_symmetry`) passes, and none of
the 249 capacitances and resistances it compares differs from its mirror image's
by more than 0.56 of the tolerance (0.01 fF plus 1 %, 1 ohm plus 2 %): the
outputs' capacitances to `vdd`, 1.901 against 1.885 fF, next to the rail. The
largest differences of resistance are the outputs', 30.34 against 31.06 ohms
between M1's drain and `outn`'s pin and their images, 0.45 of it: the path from
one side to the pin passes through the crossing, where one net joins its columns
on the lower two of the pair's tracks and the other on the upper two. At the
port, before the lowering kept the room of DMF.5's end pads, the outputs'
resistances were the largest, 0.49 of the tolerance, and every capacitance was
within 0.38.

Both orders of the crossings passed the test on the picture, which took the one
that it rated better, and the diagram keeps it. The pair next to the rail
couples to it unalike by about 9 aF either way: with the inputs there instead,
as the rows engine stacked the two, their capacitances to `vdd` differ by 0.74
of the tolerance (0.274 against 0.265 fF), and with the outputs there, by 0.41
(0.39 since step 8c's metal around the matched contacts, above). The ratios
differ because the tolerance's 1 % weighs the outputs' capacitance, five times
the inputs'. The bandwidth after layout differed by 0.9 MHz (409.1 against 408.2
MHz), 0.2 %, against a margin of 40 %, before step 8c.

The cell is 22.50 × 26.815 µm, 603.3 µm², and passes DRC and LVS; at the port,
before the lowering kept the room of DMF.5's end pads, it was 22.50 × 25.745 µm,
579.3 µm², and the picture drew it 22.50 × 25.945 µm, 583.8 µm². The gaps
between the rows derive: at the port the lowering derived each, the least that
the diagram draws in, 100, 1185, 1325, 1105 and 1185 nm from the top (the first
what the rules ask between the supply's tap and the loads), where the picture's
were 100, 1235, 1375, 1105 and 1235 nm. There the loads' n-well stands 1 µm or
more from the quad's upper row's n-diffusion, so that the solve holds that row
to DF.14's 20 µm from the ground's tap, a step of its latch-up distance, rather
than LU.4's 15 µm, which the matched rows, each 0.165 µm taller since their
contacts are enclosed by 0.12 µm of m1, can't keep
([decisions/rows.md](../../docs/internal/decisions/rows.md), "As a lowering
spreads the rows, ...").

The diagram is written for the parameter file's number of the pair's fingers: it
accesses the drain of each place of the quad on its own, which two fingers a
place give, and refuses other counts by its `require`. The tail's track collects
any number of drains. Of the alternatives that the parameter file's comments
give, a `tail_ratio` of 5 or 7 draws, as the 0.5 µm pair and widths of 24 µm for
the pair and 3 or 5 µm for the loads do; a `tail_ratio` of 4 stops the tail's
track at its outermost drains, ±4.56 µm, short of the tail's columns, which then
can't land on it, and 0.35 µm loads and a 0.28 µm pair move contacts against the
diagram's orders: those fail to draw, the lowering naming the orders. Of the
framework's size changes, one more finger, twice the fingers and twice the
length of each transistor (`:preamp_size_variants_golden` in
[framework_tests](../../framework_tests)), it draws 3 of 9: the pair and the
tail twice as long, and twice the bias's fingers.

Before and after layout, the worst case over each test's conditions, after
layout as the diagram draws the cell. At the port, the picture's cell gave close
figures with the same results, but for the recovery, 10.13 mV on the picture
against the diagram's 10.20 mV then, and the systematic offset, 0.048 µV against
0.175 µV:

|  | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- |
| Gain | 10.57 dB | 11.24 dB | 10 dB |
| Bandwidth | 462 MHz | 370 MHz | 293 MHz |
| Outputs' common mode, of the supply | 0.534 to 0.718 | 0.501 to 0.690 | 0.5 to 0.8 |
| Supply current | 164.5 to 168.8 µA | 174.3 to 180.3 µA | 168 µA ± 10 % |
| Supply current, highest | 168.8 µA | 180.3 µA | 184.8 µA |
| Width | 22.50 µm |  | 57.58 µm |
| Area | 603 µm² |  | 798 µm² |
| Outputs half a period after a large input | 16.0 mV | 10.6 mV | at least 5 mV |
| Offset without mismatch | 0 | 0.17 µV | ±1 mV |
| 3-sigma offset (50 samples; its 95 % bound) | 10.85 mV (13.04) | 10.54 mV (12.67) | 15 mV |
| Mean offset (its 95 % bound) | 0.53 mV (1.39) | 0.48 mV (1.32) | 3 mV |
| Offset per threshold gradient | 0.396 µm | 0.372 µm | 150 µm |
| Offset per current-factor gradient | 1.18 µV per %/mm | 1.22 µV per %/mm | 1.5 mV per %/mm |

At tt, 27 °C and the nominal supply, the gain is 11.46 dB (12.15 dB after
layout), the bandwidth 600 MHz (475 MHz after layout) and the outputs' common
mode 2.08 V (0.63 of the supply; 1.98 V, 0.60, after layout). After layout the
bandwidth falls by 21 %, from the wiring's capacitance on the outputs, and every
extracted finger takes Ledare's rough estimate of the diffusion's stress (34 of
them), which moves the supply current up and the outputs' common mode down: its
worst, at 0.9 of the supply, is 1.488 V against the limit's 1.485 V.

The offsets from mismatch before and after layout are of the same samples: each
device's random values depend on the sample and the device alone, a finger's
after layout on which of its device's fingers it is (ledare/sim/mismatch.py), so
the 2.9 % between them is what the layout does, and a change of the geometry
that keeps the devices keeps the values. When ngspice drew them in the netlist's
order, the 3-sigma offset was 11.7 mV before layout and 11.1 mV after, and 14.07
mV after a 15 nm gap change, three draws whose pool is near 12.3 mV. Of 50
samples, the 3-sigma offset is known to about 10 %, and the spec holds its 95 %
upper bound to the limit: 12.67 mV after layout. The 15 conditions' means are
one draw: the standard error of a mean of 50 samples is 3.60/√50 = 0.51 mV.
Without mismatch, the offset after layout is under 1 µV.

### The diagram against the picture

The diagram was written from the picture, `ROUTING` with the inputs' columns
drawn over it (`COLUMNS`), and held to it by `stick_pictures_test`
(framework_tests), which compares what the two ask of the lowering: their
statements, pins and routing's connectivity
([proposals/done/stick_blocks.md](../../docs/proposals/done/stick_blocks.md),
step 5). It states what the picture stated, its single cuts as its parameters
stated them, and its refusal of other finger counts of the pair, and one
statement more:

- `min_width([net("vss")], 310, layers = ["m3"])`, for `vss`'s landings on the
  ground rail (see Electromigration).

And it pairs what the picture's mirror image paired that the format's one
`mirror_x` can't: the crossings' free ends with the other net's steps, by three
`mirror_x` statements over the crossings' outer tracks (see above). At the port
its cell was 0.77 % smaller, the rows' gaps 50 nm narrower in three places, and
3.3 % larger since the lowering keeps the room of DMF.5's end pads; its checks
and its spec pass with the same shortfalls, and at the port its figures were
close to the picture's, with the same results, but for the recovery (10.13
against 10.20 mV), the systematic offset (0.048 against 0.175 µV), the symmetry
test's nearest, 0.49 of the tolerance where the picture's was 0.36 (0.56 now),
the outputs' resistances to their pins through the crossing, and the quad's
gates, which no other net's conductor covers now.

## Matching

The schematic's matched groups (`intents` in `preamp.schi`; see "Matching
helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)):

- the input pair M1 and M2, precise, as a comparator's input pair is: in front
  of the StrongARM, the preamplifier's offset is the comparator's input-referred
  offset, undivided, and the quad above is drawn for it;
- the loads M3 and M4, moderate, as loads are: their mismatch reaches the offset
  divided by the pair's transconductance over theirs, a fair part of it (on
  sky130A, at the sizes tried there, most of it; see above);
- the tail mirror, M5 and the `tail_ratio` units of it that M0 is, minimal: it
  sets only the tail current, and moves both sides alike.

What the layout meets, by `:preamp_gf180mcuD_matching` (the rules each group
falls short of are those that `known_violation` in its exceptions file lists):

| Group | Level | Meets | Falls short of |
| -- | -- | -- | -- |
| M1, M2 | precise | minimal | dummies, non-minimum size (L 0.4 µm, 1.43 times its least) |
| M3, M4 | moderate | minimal | interdigitation (centroids 1.6 µm apart, 0.67 of the group's extent), dummies, non-minimum size (L 0.28 µm, its least) |
| M5, M0 | minimal | minimal |  |

The quad meets common centroid (0 nm apart), dispersion, compactness and the
same well edges: what it is drawn for. Two of each member's eight fingers are at
its rows' ends, with no gate beyond them: the layout doesn't put the rows'
dummies there (`row(..., dummies=1)`, step 6 of
[proposals/done/matching.md](../../docs/proposals/done/matching.md)). With a
dummy at each end of every row the quad and the loads would meet the dummies
rule, but the quad's rows end on `tail` and the tail mirror's on `ibias`, so
their dummies' gates, on `vss`, would need routing to `vss` that the diagram
doesn't draw. The quad meets `no_unrelated_conductors`: the outputs' columns
that end at their crossing stand beside its rows, and no other net's conductor
covers its gates (the picture's cell left the edges of the outputs' pins over
0.47 % of each member's gate area). Its same metal is the outputs' `m2` over
0.625 % of each member's gate area, alike. The loads are a plain mirrored pair,
`M3 | M4`: with two fingers each, interdigitated in their mirrored row they
would have one a place, whose mirrored halves face opposite ways, and fall short
of the current direction instead.

After layout, the symmetry test (`:preamp_gf180mcuD_symmetry`) compares the
pair's and the loads' members by the parasitic rules of their levels, at the
typical DC state that the spec declares (`inputs_equal` in `preamp.spec`: the
inputs equal, at half the supply, as `test_operating_point` simulates the
preamplifier). Their drops are alike to well within a microvolt, the pair's
sources on the tail (limit 235 µV) and the loads' on `vdd` (947 µV). The pair's
members are each other's mirror images, as are their drains' nets, so the same
coupling is left to the symmetry test's pairs, which find every parasitic alike.

### Gradients

The spec's gradient test measures the offset, from the bench's sweep, at tt, 27
°C and the nominal supply, with the inputs at half of it, under linear gradients
across the die, each finger shifted by its place in the cell (see "Gradients
across the die" in
[writing_a_block.md](../../docs/writing_a_block.md#gradients-across-the-die)).
Of the quad drawn, and of a plain mirrored pair, `M1 | M2` in the quad's two
rows (scratch code, on the rows engine, which drew the block then; 22.50 × 22.42
µm), each polarity's part along x before layout, and the worst before / after
layout; along y every part is under 0.0001 µm and µV per %/mm:

| Pair | Threshold: NMOS | PMOS | Worst (µm) | Current factor: NMOS | PMOS | Worst (µV per %/mm) |
| -- | -- | -- | -- | -- | -- | -- |
| The quad (drawn) | 0.000 | +0.396 | 0.396 / 0.372 | 0.000 | +1.178 | 1.178 / 1.219 |
| Plain | -3.680 | +0.396 | 4.08 / 4.08 | -2.709 | +1.178 | 3.89 / 3.89 |

- The plain pair's NMOS part is its centroids' distance, 3.7 µm, as a shift of
  either half's threshold is an offset at the input. The quad cancels it; what
  both leave is the loads', a plain mirrored pair (`M3 | M4`, centroids 1.6 µm
  apart), a quarter of their distance for the threshold, their transconductance
  over the pair's, and for the current factor their distance times the pair's
  I_D/g_m.
- Against the limits, 150 µm and 1.5 mV per %/mm, the quad takes 0.27 % and 0.08
  %, the plain pair 2.7 % and 0.26 %. At 10 mV/mm the plain pair's offset is 41
  µV and the quad's 4 µV, against 10.5 mV of random offset at 3 sigma after
  layout. For the plain pair to fail, a spec would have to assume 370 mV/mm.
- So the spec doesn't need the quad at the gradients that it assumes, and the
  plain pair would cost it nothing that it measures. The quad stays: the input
  pair is precise (see Matching), which asks for a common centroid, and the
  matching test checks it; the plain pair would fall short of it.
- The test takes sixteen DC sweeps: under a second before layout, and about 3 s
  on the extracted netlist at a load average of 20, a sixth of what they took in
  steps of 0.5 mV.

## Electromigration

The electromigration test (`:preamp_gf180mcuD_electromigration`) holds the
layout's wires and cuts to GF180MCU's limits at its use's 125 °C (`SAR_ADC`), at
every MOSFET corner and 0.9, 1.0 and 1.1 of the supply, at the three DC states
that the spec declares: the inputs equal (`inputs_equal`), and the large input,
half the supply, held either way (`steered_outn`, `steered_outp`), as a SAR
holds its comparator's inputs off balance while its residue is large, a decision
period at least and the same sign through a run near full scale. The inputs are
a differential pair (`M1`/`M2`), so the spec says which of its states hold each
input above the other (`@operating_point(steered="inp")` and `steered="inn"`;
decisions/specs.md, "A block with a differential pair at its inputs declares its
steered states, ..."): held apart, the whole tail runs through one load and its
output, 100.0 % of the pair's 0.146 mA through one side at its most even, which
doubles the outputs' figures. The steered states are the typical state's
testbench with its inputs' DC values moved
(`testbench(bench().inputs, held = ...)`), so they share its simulator sessions:
10 for the three states. The worst of each, of its limit, at ff and 1.1 of the
supply, with the inputs held apart; with them equal, each output carries half.
The figures are of the schematic; after layout, which the test simulates since
2026-12, `vss`'s strap and the outputs' `via1`s are at 0.87 and the outputs'
`m2` at 0.75:

|  | Steered |
| -- | -: |
| `vss`'s `m3` strap, where it leaves its landing on the rail | 0.82 |
| Each output's `via1` | 0.82 |
| `vdd`'s `m3` strap | 0.71 |
| Each output's `m2` | 0.71 |
| Each output's `via2` | 0.61 |
| `vss`'s `via1` and `via2` where its strap lands | 0.48 |
| Each output's `m1` | 0.48 |
| Each output's `m3` column | 0.35 |

So nothing is over its limit, and `known_violations` lists nothing, as on the
picture's cell, whose figures these are to two places. `vss`'s strap is its
column, which its diagram states 310 nm wide on `m3`
(`min_width([net("vss")], 310, layers = ["m3"])`): the lowering lands it on the
ground rail by two cuts side by side, the column over the inner one, so that the
column alone carries the landing's current where it leaves the cuts' pad, 0.91
of its limit at the least width, 0.28 µm, where the picture's column stood over
its pad, 0.31 µm across there.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/preamp:preamp_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
