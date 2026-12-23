<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Five-transistor OTA

A single-stage operational transconductance amplifier: an NMOS differential pair
(M1, M2) with a PMOS current-mirror load (M3, M4), which turns the pair's
differential current into a single-ended output, and an NMOS tail (M5) that
mirrors the bias current fed into `ibias` through the diode-connected M6,
`tail_ratio` times. `out` rises when `inp` rises above `inn`.

- `ota.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), which `ota` and
  `ota_low_offset` share. The load's diode is on one side, so the OTA isn't
  symmetric, but the input pair and the load are mirrored pairs, which the
  layout mirrors to match them. They are matched groups too, at levels that each
  block's parameters set (see [Matching](#matching)); `ota_test.py` checks that
  each of the two fields sets its own group's level.
- `ota.bench`: the bench, as data
  ([The bench and specs as data](#the-bench-and-specs-as-data)): the OTA as a
  unity-gain follower, closed at DC through a large inductor and open for AC
  through a large capacitor: its offset and supply current (`offset`, an
  AmplifierOffset, and `supply_current`, an OperatingPoint, which read one
  operating point) and its open-loop gain at DC (`dc_gain`, an OpenLoopResponse,
  an AC analysis), the three in one solver session at each corner and
  temperature; the follower's loop gain with `inn` joined to `out`, as in use
  (`loop`, a LoopGain, T / (1 - T) of the follower's response T), from which the
  specs read the unity-gain frequency and the phase margin; the output noise of
  the follower in use (`noise`, an OutputNoise, integrated from 1 Hz to 10 GHz
  with a 1 kHz spot density); and the open-loop DC transfer curve
  (`transfer_curve`, an AmplifierSwing, the OTA's own measurement type,
  `measurements/amplifier_swing.py`, whose test, `amplifier_swing_test.py`
  beside it, holds its arithmetic on a curve of its own), for the output range
  over which it still amplifies. Each figure is a quantity, the gain a magnitude
  in V/V, which the specs hold to the requirements' limits, in dB for the gain,
  as their reports record it. `nominal_offset` is the offset at the nominal
  condition, from which the low-offset spec's drift is the offset's departure,
  scaled with the supply.
- `ota.stk`: the layout, which `ota_fast` draws too: the rows and their routing
  as a [stick diagram](../../docs/stick_format.md), which the build draws in its
  actions (see [Layout](#layout)). `ota_layout_test.py` checks that the cells
  that they drew hold every finger and a pin of each port; the layout golden
  (`golden/`) pins what they draw from the parameters, and `framework_tests`
  what it draws at other sizes (`ota_size_variants_golden`), the points that its
  symmetry statement leaves without an image
  (`stick/ota_unpaired.commented.txt`) and, in `ota_stick_test.py`, its rows and
  pins, its symmetry, its techniques and its labels renamed.
- `ota.spec`: with the bias current of the parameters (10 µA), a 1 pF load and
  the inputs at half the supply, over corners and temperatures (-40, 27 and 125
  °C): DC gain, the unity-gain frequency and phase margin of the follower's own
  loop, supply current (within 20 % of the 30 µA that the bias current sets, and
  at most 33 µA, what the OTA may cost), the offset without mismatch, and the
  output range where the gain is at least half its peak, over 200 mV of input
  either way in steps of 0.1 mV; the 3-sigma offset from mismatch over 50 Monte
  Carlo samples at the nominal condition; the rms output noise of the follower
  in use from 1 Hz to 10 GHz over corners and temperatures (see
  [Noise](#noise)); and the cell's area, at most a quarter more than it was when
  the limit was set, as no use gives the OTA room (see "Area and power" in
  [the blocks' README](../README.md#area-and-power)).
- `requirements/`: what a use requires of the base OTA on each PDK, which its
  spec reads: the 1 pF load and the limits above (`OtaRequirements`), with where
  each comes from.
- `parameters/ota_fast/`, `requirements/ota_fast/`: the [`ota_fast`](#ota_fast)
  variant's parameters and requirements (`OtaRequirements`).
- `ota_low_offset.spec`, `ota_low_offset.stk`, `parameters/ota_low_offset/`,
  `requirements/ota_low_offset/`: the [`ota_low_offset`](#ota_low_offset)
  block's spec, layout (its stick diagram, which the build draws in its actions,
  as the OTA's), parameters and requirements (`OtaLowOffsetRequirements`).
  `ota_layout_test.py` checks its cells too; `framework_tests` holds what it
  draws at other sizes (`ota_low_offset_size_variants_golden`), the points that
  its symmetry statements leave without an image
  (`stick/ota_low_offset_unpaired.commented.txt`) and, in
  `ota_low_offset_stick_test.py`, its rows and pins, its techniques and its
  labels renamed.

Both PDKs use the same sizes; the parameter files say why. The offset without
mismatch is the follower's error from the OTA's finite gain and the difference
between the mirror's diode voltage and the output: up to 3.3 mV on sky130A and
1.7 mV on gf180mcuD.

The package has a variant and a block more: the same OTA sized for other
targets, which pull its sizes and its layout in different directions,
[`ota_fast`](#ota_fast) for bandwidth and [`ota_low_offset`](#ota_low_offset)
for a low offset from mismatch. [Layout findings](#layout-findings) has what the
low-offset OTA's quads showed of the checks, and what its inputs' crossing
costs.

## The bench and specs as data

`ota.bench` is the OTA's bench in the format of benches and specs
([docs/bench_format.md](../../docs/bench_format.md)): its testbenches, and the
measurements that its specs, `ota.spec` and `ota_low_offset.spec`, read, each
entry described by its `doc`. `BUILD.bazel` names them in each block's
verification (`ledare_verification`), and the runner checks the blocks against
them (`ledare/spec/runner`). Every fixture holds the OTA, the supply and the
bias current into `ibias` from it, each element in the order in which the Python
bench added it, and its values in the units in which it computed them, so that a
testbench's netlist is the one that it built.

They replaced the OTA's Python bench and specs in step 5 of
[proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
every report and table the same bytes. What a use requires, the load and the
limits, are the requirements (`requirements/<pdk>.txtpb`). The low-offset OTA is
a unity-gain buffer for the reference of a ratiometric 8-bit ADC, half the
supply, `condition().vdd / 2`, which every limit that is a fraction of the
reference multiplies, in parentheses, as the Python spec multiplied the
reference that it computed first (see [ota_low_offset](#ota_low_offset)).
`//framework_tests/private/spec_format:ota_format_test` reads and checks the
files and holds them to their canonical text.

## Layout

`ota.stk`, its stick diagram, declares the rows, top to bottom:

```text
rail vdd
M3 | M4
M1 | M2
M5 M6 | M6 M5
rail vss
```

and their routing, which it was written from, the routing picture that drew the
block until its port (stick_blocks.md, step 5; "The diagram against the picture"
below). The input pair and the load, the schematic's mirrored pairs, are in
mirror image about a vertical axis, the load above the pair in the well of the
supply's tap, and the tail and the bias transistor are centred on the axis below
them, the bias transistor's halves sharing their drain on it. The pair's and the
load's contacts escape up, the bias row's down. Collectors on m2 take the pair's
and the load's drains, `x` left of the axis and `out` right of it, and an m3
column on each side joins the load's to the pair's; `x`'s on the pair runs on to
below the load's gates, which an m1 stub joins to it: the diode. The pair's
sources and the tail's drains, `tail`, meet on an m3 column on the axis, and the
inputs leave their gates on m2 stubs with free ends. Each port's pin is where
the diagram exports it: `out`'s on its column between the load and the pair, the
inputs' on their stubs, `ibias`'s on the diode's m1 strap, and the supplies' on
their rails. No pin spans the cell: no block places the OTA yet, and a parent
that joins a port elsewhere needs the diagram to export it there.

Its frame's `mirror_x`, which pairs `x` with `out` and `inp` with `inn`, `x`'s
column with `out`'s and the tail's column with itself, leaves only the diode,
`x`'s run on to it and the output's pin without an image, which
`framework_tests/private/stick/ota_unpaired.commented.txt` pins.
`keep_clear(load)` and `keep_clear(pair)` keep the pair's and the load's rows
clear of other nets' metal, which the front end checks in the diagram and
`finish` in the drawn cell. `x`'s and `out`'s vias keep one cut (`single_cuts`),
which its exceptions file's `redundant_cuts` declines say why of: two made the
cell 520 nm taller on gf180mcuD, as the diagram drew it before the lowering kept
the room of DMF.5's end pads, and make the fast OTA's on sky130A 320 nm, for no
rule that the matching test holds.

No gap between the rows is stated: placed as near as the rules let them, the
lowering widens them to the room that the routing needs. The gaps that a sweep
through the spec had chosen before, 600, 1000, 1200 and 600 nm, the tightest of
eight that fitted the picture on both PDKs, made the picture's cell 2.20 and
2.07 µm taller; the parameter that the sweep varied, `routing_gaps_nm`, went
with it (see "The OTA and the fast OTA draw one layout" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)).

The cell is 31.46 × 11.455 µm (360.4 µm²) on gf180mcuD, 150 nm taller than at
the port since the lowering keeps the room of DMF.5's end pads, and 27.97 × 9.91
µm (277.2 µm²) on sky130A, 30 nm narrower since the lowering's lengths are one
level ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
step 7). It passes DRC and LVS, the matching test with the shortfalls that
[Matching](#matching) lists, and the symmetry test, whose parasitics all match
their mirror images'. Ledare's size variants of the OTA and of `ota_fast`
(`//framework_tests/private:ota_size_variants_golden` and
`:ota_fast_size_variants_golden`) show which other sizes the diagram draws: 12
of the 18 of each, those that the picture drew. An odd number of bias fingers
can't be split between the axis's two sides, and twice the pair's or the load's
length moves their drains' contacts apart, so that `x`'s and `out`'s columns
can't stand on both.

### The diagram against the picture

`stick_pictures_test` held the diagram to the picture before the port, with
three differences pinned, each what a diagram can't say or what the picture
stated that the diagram leaves to the lowering:

- `ibias`'s pin: the picture exported the diode's m1 strap. At the port a
  diagram's strap took no `pin`, so the diagram exported an m2 stub over the
  bias row's gate strap, its ends free, on the axis, whose via took the gate
  head two cuts and made the cell on gf180mcuD 225 nm taller. Since a strap
  takes a pin (commit 96d5af336), the diode's strap of two joins, `contacts` and
  `gate`, is the pin, `pin = True`, as the picture's was: the stub is gone, the
  cell on gf180mcuD 225 nm lower, 353.3 µm² from 360.4, and the others the same
  size.
- The supplies' pins: the picture exported the first of the load's and the bias
  row's straps to the rails, which a rail's `contacts` can't; the diagram's pins
  are the rails' metal. With `vdd`'s pin the whole rail, M3's and M4's wiring on
  `vdd` is alike, so the load meets the same wiring on gf180mcuD, which it fell
  short of with the pin on M3's side.
- The tail's single cuts in `ota_fast` on gf180mcuD: its parameters kept one cut
  on the tail's vias, where other nets' native metal stood beside the picture's
  pads; the diagram states none, and the lowering lands two cuts on every one.

The picture's figures, measured on it before the port: `x` had 8.64 fF of wiring
on gf180mcuD and 11.3 fF on sky130A, `out` 2.65 and 3.80 fF, and each input 5.72
and 6.70 fF, the cell 31.46 × 11.08 µm on gf180mcuD.

Before and after layout, the worst case over each test's conditions:

|  | sky130A | post-layout | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain | 43.35 dB | 43.39 dB | 51.16 dB | 51.3 dB | 40 dB, 45 dB |
| Unity-gain frequency of the loop (1 pF) | 15.73 MHz | 14.98 MHz | 12.52 MHz | 12.2 MHz | 10 MHz |
| Phase margin of the loop | 80.6° | 80.3° | 81.6° | 80.8° | 60° |
| Supply current (target 30 µA) | 27.05 µA | 25.89 µA | 29.59 µA | 28.59 µA | ±20 % |
| Supply current, highest | 28.68 µA | 27.53 µA | 30.08 µA | 29.27 µA | 33 µA |
| Offset without mismatch | 3.31 mV | 3.25 mV | -1.70 mV | -1.57 mV | ±5 mV |
| Output range | 0.553 to 1.390 V | 0.550 to 1.392 V | 1.140 to 2.687 V | 1.152 to 2.697 V | 0.4 to 0.7 of the supply |
| 3-sigma offset (50 samples; its 95 % bound) | 6.62 mV (7.95) | 6.69 mV (8.05) | 4.99 mV (6.00) | 4.90 mV (5.88) | 10 mV |
| Output noise (1 Hz to 10 GHz) | 186.7 µV | 185.6 µV | 118.5 µV | 119.8 µV | 195 µV, 126 µV |
| Area | 277.5 µm² |  | 360.4 µm² |  | 415 µm², 538 µm² |

The post-layout figures are the diagram's layout's (2026-11-20, and again since
the lowering keeps the room of DMF.5's end pads); the picture's, on the same
day, were the same to three figures, but its area, 277.6 and 348.6 µm².

The samples before and after layout are the same: each device's random values
depend on the sample and the device alone, a finger's on which of its device's
fingers it is (ledare/sim/mismatch.py), so the 3-sigma offsets differ by what
the layout does, under 2 %. When ngspice drew the values in the netlist's order,
which extraction lists the fingers in, they were 6.84 and 6.79 mV on sky130A and
5.40 and 5.55 mV on gf180mcuD, and at the gaps before, 5.95 and 4.55 mV after
layout.

Extraction gives `x` its wiring resistance too, though Magic's resistance
extraction (`extresist`) doesn't count the fingers on it as driving it: it reads
a transistor's W/L as its width over twice its length and adds them up in an
integer, so fingers 2 µm wide and long count as 0. Ledare's Magic starts the
network of a net without a driver from the net itself (see "Every net between
devices gets a resistor network" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md)).

## Variants

`BUILD.bazel` declares the same schematic and bench, sized and checked for other
targets, twice. `ota_fast` is a variant of `ota` (`ledare_variant`): the base's
spec and layout at its own parameters (`parameters/ota_fast/`) and requirements
(`requirements/ota_fast/`, an `OtaRequirements`), with a golden file of its own
of what its layout draws (`golden/ota_fast_layout_golden.txtpb`).
`ota_low_offset` is a block of its own, as its spec measures more, the offset's
drift over the supply and its offset per unit of a gradient, and it draws its
own layout: its own spec, stick diagram, parameters
(`parameters/ota_low_offset/`) and requirements (`requirements/ota_low_offset/`,
an `OtaLowOffsetRequirements`), from `:ota`'s library, with its golden file
(`golden/ota_low_offset_layout_golden.txtpb`); no file is in two blocks' `srcs`
(see "A block at other sizes, or for another use, is a variant of it" in
[decisions/schematics.md](../../docs/internal/decisions/schematics.md), and
"ota_fast is a variant of the OTA; ota_low_offset is a block of its own" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)). The schematic's
mirrored pairs come with it, so both targets' layouts mirror the input pair and
the load, whatever their targets need; its matched groups come with it too, but
the pair's and the load's levels are in each target's parameters (see
[Matching](#matching)). Their targets are named after them, in this package:
`//blocks/ota:ota_fast_qualification_table`,
`//blocks/ota:ota_low_offset_sky130A_render`, and so on.

|  | `ota` | `ota_fast` | `ota_low_offset` |
| -- | -- | -- | -- |
| Use | a follower of half the supply | a follower into a sampling capacitor | the buffer of a ratiometric ADC's reference, half the supply |
| Load | 1 pF | 100 fF | 10 pF |
| Supply current | 30 µA | 30 µA, 27 µA of it in the tail | 30 µA |
| What counts | gain, bandwidth, offset | the follower's unity-gain frequency | offset from mismatch: 1.76 mV (sky130A), 3.22 mV (gf180mcuD) at 3 sigma, and how far the offset without mismatch moves over the supply, corners and temperatures |
| Pair, sky130A / gf180mcuD | 12 × 2 µm | 12 × 0.3 / 12 × 0.4 µm | 96 × 5 / 48 × 2 µm |
| Load, sky130A / gf180mcuD | 8 × 2 µm | 3 × 0.3 / 3 × 0.4 µm | 100 × 5 / 6 × 6 µm |
| Layout | a stick diagram, `M3 \| M4` over `M1 \| M2` | the same | a stick diagram of its own, the pair and the load as cross-coupled quads |
| Pair's and load's matching level | moderate | moderate | precise |
| Area limit, sky130A / gf180mcuD | 415 / 538 µm² | 230 / 356 µm² | 4420 / 1291 µm² |

## ota_fast

### Spec

The OTA as a unity-gain follower driving an on-chip sampling capacitor, whose
settling is what counts: the unity-gain frequency of its loop, with at least 60°
of phase margin (9 % overshoot at most). It is the base OTA's spec, with its own
requirement files (`requirements/ota_fast/`), which say why each limit is what
it is:

- The load is 100 fF, a sampling capacitor with 0.2 mV rms of kT/C noise, rather
  than the base OTA's 1 pF. At 1 pF the output's wiring, 3 to 7 fF, is under 1 %
  of the load, so the layout couldn't show what it costs, and the unity-gain
  frequency would be the supply current's alone.
- The supply current is the base OTA's 30 µA (at most 33 µA at any condition),
  so that the bandwidth comes from sizing, not from current.
- The unity-gain frequency and the phase margin are the follower's own loop's,
  with `inn` joined to `out` as in use (the bench's `loop`). The bench's
  open-loop measurement holds `inn` at AC ground, so it leaves out what `inn`
  adds to the output's load: its wiring, and M2's gate, with its capacitance to
  the tail and the bulk (M2's overlap with its drain, `out`, which the open-loop
  bench counts as load, is shorted in the follower). Over the corners and
  temperatures, the loop's unity-gain frequency is 7.8 to 11.3 % below the
  bench's before layout, and its phase margin 0.4 to 4.6° higher. In the base
  OTA at 1 pF it is 2.4 to 6.4 % below before layout and 2.8 to 7.0 % after,
  with 1.1 to 3.8° more phase margin, and the base OTA's spec reads the loop
  too. In `ota_low_offset` at 10 pF it is 0.9 to 1.1 % (gf180mcuD) and 7.6 to
  8.5 % (sky130A, whose pair is twenty times the base's area) below, with 0.4 to
  6.3° more phase margin, and its spec reads the loop too.
- The unity-gain frequency is at least 219 MHz (sky130A) and 194 MHz
  (gf180mcuD): what the sizes below reached after layout at the worst condition
  when the limit was set, 231.5 and 204.7 MHz, less 5 %. How fast the follower
  must settle depends on a sampling period and an accuracy the spec doesn't
  model, so the limit only makes a change of the layout or the sizes that costs
  more bandwidth than that fail.
- Gain at least 30 dB, a 3 % gain error, and the offset limits of the base OTA
  three times as loose (30 mV at 3 sigma, 15 mV without mismatch): short, small
  devices gain less and match worse, and a sampled system calibrates static
  errors. The output range is the base OTA's, which the spec measures over ±200
  mV of input, enough for a gain this low.
- The cell's area is at most a quarter more than it was when the limit was set,
  184 µm² (sky130A) and 285 µm² (gf180mcuD), as no use gives the OTA room: a
  variant that buys bandwidth with wider devices pays for their area.

### Sizes

The unity-gain frequency of the loop is the pair's transconductance over the
load, the output's own capacitance and what `inn` adds to it. The pair runs
towards weak inversion, where a wider pair gains little transconductance but
adds capacitance on `out`: at the post-layout worst condition, in four fingers,
12 µm wide gave 205 MHz on gf180mcuD and 231 MHz on sky130A, 32 µm 182 MHz on
gf180mcuD and 24 µm 214 MHz on sky130A. On gf180mcuD, 16 µm gave 204 MHz, with
0.2 dB more gain and 10 % less offset from mismatch, but 1.4° less phase margin
in a cell 1 µm taller. On sky130A, 8 µm in two fingers gave 235 MHz, 1.4 % more
than the 12 µm in four, for 0.6 dB less gain and 10 % more offset; the number of
fingers wasn't swept further. The bias branch gains no bandwidth, so the tail
takes 27 µA of the 30 (3 µA of bias and a ratio of 9: 205 MHz on gf180mcuD,
against 198 MHz with 25 µA). Minimum lengths cost gain and offset: 26 dB at 0.28
µm on gf180mcuD, 19 dB at 0.15 µm on sky130A; the devices are 0.4 and 0.3 µm
long. The parameter files give the sweeps' numbers, measured with an earlier
layout; with the picture, the chosen sizes reach 209.7 MHz (gf180mcuD) and 239.0
MHz (sky130A).

### Layout

`ota_fast` draws the base OTA's layout, its stick diagram (see
[Layout](#layout)), at its own sizes. The diagram keeps short the nets whose
capacitance the spec sees: `out`, which adds to the 100 fF; `inn`, which the
follower joins to `out`; and `x`, the mirror's node, whose pole sets the phase
margin. `x`'s column runs only between the load's and the pair's drains, and
each port's pin is a short piece of the routing, not a column over the cell's
height. Its rows' gaps derive at its own sizes. The cell is 21.62 × 11.485 µm
(248.3 µm²) on gf180mcuD, 150 nm taller than at the port since the lowering
keeps the room of DMF.5's end pads, and 16.21 × 9.12 µm (147.8 µm²) on sky130A,
30 nm narrower since the lowering's lengths are one level (step 7 of
[lowering_objective.md](../../docs/proposals/done/lowering_objective.md)),
against the picture's 243.2 and 148.2 µm², and passes DRC, LVS, the matching
test, with the shortfalls that [Matching](#matching) lists, and the symmetry
test.

The critique, on both PDKs:

- Symmetry: the test passes (93 parasitics compared). It can't compare `x` and
  `out`, which have no mirror image, and it says nothing of the devices:
  `M1 | M2` puts each transistor on one side, so a gradient across the axis is
  an offset. The offset is relaxed, so that is right for this target.
- Critical nets: on the picture, `out` had 1.60 fF of wiring on gf180mcuD and
  1.90 fF on sky130A, and `inn` 1.57 and 1.45 fF, against 100 fF of load and the
  devices' own capacitance, about 20 and 12 fF on `out` and M2's gate on `inn`;
  `x` had 2.70 and 2.86 fF. Layout costs the worst unity-gain frequency of the
  follower's loop 7.5 % (gf180mcuD) and 9.2 % (sky130A), and its phase margin
  2.2° and 1.8°, the diagram's as the picture's to 0.5 MHz.
- Aggressors: there is no clock; `out` couples to `inn` 0.28 fF on gf180mcuD and
  0.34 fF on sky130A, which a follower joins to it anyway.
- Current: the tail carries nine times the bias current, up to 28 µA on
  gf180mcuD and 23 to 25 µA on sky130A (see Results); minimum widths are enough
  at these currents.
- Area: the tail's 18 fingers set the width, 2.7 times the pair's on gf180mcuD,
  and the load's two fingers stand in a well across the whole cell: about half
  the cell is empty.

### Results

Before and after layout, the worst case over each test's conditions:

|  | sky130A | post-layout | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain | 31.51 dB | 31.48 dB | 35.35 dB | 35.37 dB | 30 dB |
| Unity-gain frequency of the loop (100 fF) | 250.2 MHz | 227.2 MHz | 218.4 MHz | 202.1 MHz | 219 MHz, 194 MHz |
| Phase margin of the loop | 79.6° | 77.8° | 75.4° | 73.3° | 60° |
| Supply current, highest | 28.27 µA | 27.17 µA | 31.09 µA | 30.35 µA | 33 µA |
| Offset without mismatch | 7.16 mV | 6.47 mV | -12.99 mV | -11.94 mV | ±15 mV |
| Output range | 0.459 to 1.505 V | 0.460 to 1.505 V | 1.145 to 2.883 V | 1.166 to 2.877 V | 0.4 to 0.7 of the supply |
| 3-sigma offset (50 samples; its 95 % bound) | 23.2 mV (27.9) | 24.5 mV (29.4) | 15.1 mV (18.1) | 14.7 mV (17.7) | 30 mV |
| Output noise (1 Hz to 10 GHz) | 477.8 µV | 473.0 µV | 310.5 µV | 309.2 µV | 497 µV, 325 µV |
| Area | 148.1 µm² |  | 248.3 µm² |  | 230 µm², 356 µm² |

The post-layout figures are the diagram's layout's (2026-11-20, and since the
lowering keeps the room of DMF.5's end pads, but the unity-gain frequency on
gf180mcuD, 202.2 MHz); the picture's, on the same day, were the same to three
figures, but the unity-gain frequency, 227.3 and 202.6 MHz, and the area. The
unity-gain frequency has 3.7 % (sky130A) and 4.2 % (gf180mcuD) of margin after
layout, and the offset without mismatch on gf180mcuD 20 %. At the gaps that the
base OTA stated before, in a cell 2.2 µm taller, the unity-gain frequency was
239.0 and 209.7 MHz after layout, before step 8c's metal around the matched
contacts, the phase margin on gf180mcuD 74.3°, and the 3-sigma offset, when
ngspice drew the samples' values in the netlist's order, 21.1 and 15.6 mV. On
sky130A the tail carries 6 to 15 % less than nine times the bias current, as its
drain is low: the supply current, which includes the 3 µA of bias, is 25.8 to
28.3 µA.

## ota_low_offset

### Spec

The OTA as the unity-gain buffer of a ratiometric 8-bit ADC's reference: half
the supply, divided from it, which sets the ADC's full scale, so that the
buffer's offset is a gain error of the ADC. Its requirement files
(`requirements/ota_low_offset/`) say why each limit is what it is:

- The offset from mismatch, at 3 sigma over 100 Monte Carlo samples, is at most
  half an LSB at full scale, 1/512 of the reference: 1.76 mV on sky130A and 3.22
  mV on gf180mcuD, against the base OTA's 6.1 and 5.1 mV (over 100 samples). 100
  samples know it to about 7 %.
- Without mismatch, the follower's offset at the nominal condition is the same
  in every part, so the divider can be drawn to absorb it, as a fraction of the
  supply, which the reference follows. How far the offset moves from that over
  the supply (±10 %), the corners and the temperatures can't be absorbed, and
  gets the other half LSB, so that the two are within an LSB. The offset itself
  is bounded at the base OTA's 5 mV.
- The load is 10 pF, standing in for the reference node, and chosen for the
  phase margin: at 1 pF, every size that met the offset on sky130A had 41 to 58°
  of phase margin at the worst condition. It isn't a decoupling capacitor that
  the ADC could draw its conversions' charge from while the buffer only restores
  it between them: to hold the reference within half an LSB through a conversion
  by itself, it would have to be hundreds of times the ADC's capacitor array,
  and an 8-bit array of [cdac](../cdac)'s unit capacitors is 5.1 pF on sky130A
  and 14 pF on gf180mcuD. The spec doesn't model the conversions.
- The unity-gain frequency of the follower's loop is at least 1 MHz, the base
  OTA's limit of 10 MHz into 1 pF at ten times the load, measured alike on the
  loop, so that the sizes for a low offset keep the base OTA's transconductance.
  Gain at least the base OTA's 40 and 45 dB: the systematic offset, above,
  bounds the follower's error from it. The output range must include the
  reference ±10 %.
- The supply current is the base OTA's 30 µA (at most 33 µA at any condition),
  as `ota_fast`'s is, so that the offset comes from sizing, not from current.
- The cell's area is at most a quarter more than it was when the limit was set,
  3536 µm² (sky130A) and 1033 µm² (gf180mcuD): the ADC's reference is described,
  but not where the buffer goes, so no use gives it room. The offset falls with
  the pair's area, so a search for a lower offset pays for it.
- Gradients across the die: the offset per unit of a linear gradient, of
  threshold and of current factor, worst over its direction, NMOS and PMOS each
  with a gradient of its own (`gradients`; see
  [concepts.md](../../docs/concepts.md#specs)), which Monte Carlo mismatch
  doesn't model and the quads are drawn to cancel. Neither PDK publishes a
  gradient, so the spec assumes the gradients that every block's spec does
  ([process.txtpb](../process.txtpb)), 10 mV/mm of threshold and 1 %/mm of
  current factor, ten times the threshold gradient that the double tail's README
  calls large, so that a picture doesn't pass by a small gradient's grace; the
  offset that each causes may be a tenth of the budget for mismatch, on top of
  the random offset, so both together add at most a fifth to it, as in every
  spec (see "Gradients" in [the blocks' README](../README.md#gradients)). The
  limits are 32.2 µm (a µV of offset per mV/mm) and 322 µV per %/mm on
  gf180mcuD, and 17.6 µm and 176 µV per %/mm on sky130A. The plain pair at these
  sizes fails the threshold's on sky130A, and passes on gf180mcuD, where it
  would fail only with more than 14 mV/mm assumed (see Gradients below).

### Sizes

The offset is mostly the pair's, so its area sets it. On gf180mcuD, 48 × 2 µm
(four times the base OTA's area) gives 2.19 mV, and its 95 % bound over the
spec's 100 samples, 2.48 mV, is 23 % within the limit, before and after layout,
the same samples; eight fingers 6 µm wide give the same offset as sixteen 3 µm
wide, in a layout 28.0 µm wide rather than 41.5 µm (the rows engine's, which
drew the block then). On sky130A, 96 × 5 µm (twenty times) gives 1.44 mV (its
bound 1.63 mV, 7 % within the limit), with sixteen fingers 6 µm wide: 7 µm
fingers gave more offset for more area, as the models' mismatch changes with the
finger's width. The load is about a third of the offset's variance there:
scaling its area at the same W/L and finger width, with the same random draws,
splits each sample's offset into the pair's part and the load's, and the load's
is 0.08 of 0.24 mV² (a quarter of its area would make it 72 %, four times its
area 11 %). On sky130A the load is wide, W/L 20, for a low source-gate voltage:
SKY130's PMOS threshold is high at the slow PMOS corners, and with a 28 × 7 µm
load (W/L 4), `x` fell so low at fs, -40 °C and 0.9 of the supply that the
offset without mismatch moved 11.2 mV from its share at the nominal condition,
seven times what the spec allows there; 100 × 5 µm moves it 1.33 mV. Shorter
loads move it less but match worse. The parameter files give the sweeps'
numbers.

### Layout

The picture wanted, from layout principles (Hastings, "The Art of Analog
Layout"):

```text
tap vdd
M3 M4 | M3 M4          # the load as a cross-coupled quad too
M4 M3 | M4 M3
tap vdd
tap vss                # a guard ring around each quad, really
D M1 M2 | M1 M2 D      # dummies at the ends of the rows
D M2 M1 | M2 M1 D      # the two rows facing, drains in the channel between
M5 M6 | M6 M5
tap vss
```

The input pair and the load each as a cross-coupled quad, common centroid in
both directions and mirror symmetric, so that a gradient changes both of a pair
alike and the routing gives both sides the same parasitics. Dummy fingers at the
ends of the quads' rows, so that every finger has the same neighbours; the
pair's rows facing each other, so that the drains, `x` and `out`, share the
channel between them and the inputs' gates are outside it; and the quads away
from the well's edge, inside guard rings. `ota_low_offset.stk`, its stick
diagram, declares the rows, as the picture that drew the block until its port
placed them (stick_blocks.md, step 5; "The diagram against the picture" below):

```text
tap vdd
M3 M4 | M3 M4          # sources and drains up
tap vdd                # between the load's rows
M4 M3 | M4 M3          # down
tap vdd
tap vss
M1 M2 | M1 M2          # down
tap vss                # between the pair's rows
M2 M1 | M2 M1          # down
M5 M6 | M6 M5          # down
tap vss
```

and their routing, which it was written from the picture's two drawings,
`ROUTING` and `COLUMNS` over it. It differs from the wanted picture in three
ways. It has no dummies: the rows can place them (`row(..., dummies=1)`), but
the pair's rows end on the tail, and on gf180mcuD the load's on `x` and `out`,
so those dummies' gates, on `vss` and `vdd`, would need routing that the diagram
doesn't draw; on sky130A the load's rows end on `vdd`, their bulk, whose dummies
would cost only area (see [Matching](#matching)). It has six tap rows, which
hold every row within sky130A's 6 µm of a tap (see "The tap rows" below), and on
sky130A a guard ring around each quad (see "Guard rings" below). And the pair's
rows are both turned with their drains down: facing, each place's drains would
face the other member's, `x` above `out` in two places and `out` above `x` in
the other two, so that one track each can't take them, and a picture that
accessed each drain on its own would need one text per PDK, as a place holds one
drain on gf180mcuD and two on sky130A.

What the diagram draws:

- `x` and `out` have drains on both sides of the axis in every row of the quads,
  so each row's are collected on one track across the axis, `x`'s and `out`'s on
  two lines of the channel, and a column each, X and O, either side of the axis,
  lands on its net's four tracks. On gf180mcuD they stand next to it, at ±0.28
  µm, where the load's tracks of `x` and `out` reach past the axis by only 0.33
  µm; on sky130A the lowering stands them at ±4.62 µm, where the picture drew
  them at ±0.515 µm (see "The diagram against the picture"). The frame's half
  turns pair the two tracks of each channel, which take their nets' drains on
  both sides.
- The load's diode, M3, has its drains strapped to its row's gates (`x.sd+g`) in
  each of the load's rows, as a tap row stands between their gates.
- The inputs cross the axis on four `m2` tracks above the pair, as the rows
  engine crossed them above the load and the preamplifier crosses its own: on
  each side, a column for each input stands on the upper row's gate and falls to
  a feed below that row, which reaches the lower row's gate of its input on its
  side. An `m2` strip of `vss` just below the substrate tap's rail (`vss_strip`)
  stands between the crossing and the well (see the critique).
- The pair's rows' sources are collected below each row, and two columns beside
  the quads' ends join the two tracks; the bias transistor's tail drains rise on
  the axis to the lower row's middle source. `vdd`'s two columns join the well
  taps' rails at the load's ends, and `vss`'s the substrate taps' rails, beside
  the pair's ends.
- Every port's pin is a piece of the routing, as the base OTA's are ("The OTA
  keeps its signal pins on the same routes, for now, and exports its supplies on
  their rails" in
  [decisions/blocks.md](../../docs/internal/decisions/blocks.md)): `out`'s on
  its column between the load and the pair, the inputs' on their outer columns
  beside the pair's upper row, `inp`'s left of the axis and `inn`'s right of it,
  as in the base OTA, `ibias`'s on the diode's `m1` strap, and the supplies' on
  their rails, `vdd`'s the well tap's above the load and `vss`'s the substrate
  tap's below the bias, each its own mirror image about the axis. On the load's
  first strap, on M3's side, `vdd`'s pin gave M3's sources a lower resistance to
  each other on `vdd` than M4's, their mirror images', 76.6 against 79.3 ohms
  once the extraction took the metals' width bias (SR.X), past the symmetry
  test's 2.59; with the pin taken off, the two are equal. On the rail, M3's and
  M4's agree within 0.0003 ohms (limit 2.74). `vss`'s pin, on the bias's first
  strap, stood on one side too, which no check showed, as M5/M6's preset
  compares no drops. The symmetry holds for the interface that the cell
  declares, each supply's rail its pin, joined as one ideal connection, not for
  a supply joined at one point of the rail.
- Nothing but the quads' own nets' metal crosses them, which the diagram states
  (`keep_clear(load1, through = load2)`, `keep_clear(pair1, through = pair2)`,
  each with the tap row between its rows), the front end checks in the diagram
  and `finish` in the drawn cell.

**Guard rings.** On sky130A each quad stands in a guard ring of its region's
taps (`ring = ` on the bottom rail, `ota_low_offset.stk`), its outer tap rows
joined at their ends by columns of taps: the load's quad in the well's, `vdd` to
`vdd2`, and the pair's with the bias below it in the substrate's, `vss2` to
`vss`. On the picture, the cell was 1.8 % larger, 3762 rather than 3694 µm², and
every check and the spec after layout passed. On gf180mcuD the rings made the
picture's cell 6.9 % larger, 1098 rather than 1027 µm², within its limit, but
put the picture's `vdd` landings at the load's ends on the rings' corners, with
single cuts there, and left the load's diode's and the bias's vias a little
short of their matched enclosure (GF180MCU's V1.3iii and V1.4iii), which the
picture would need redrawing for, so the block draws its tap rows there as
before.

**The tap rows.** sky130A holds blocks to 6 µm, SkyWater's tap distance where
the chip doesn't mark them low tap density
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 4),
which its descriptor gives, and by which the rows draw the cell and the sign-off
test (`:ota_low_offset_sky130A_signoff`) holds it. With a tap row above and
below each quad alone, as the rows stood until then, the quads' rows, 6.25 µm
(the load) and 6 µm (the pair) tall on sky130A, were 7.59, 7.59, 8.32 and 10.62
µm from their taps at their furthest, top to bottom, 1.77 of 6 µm at worst. So a
tap row stands between each quad's rows: `vdd_load` between the load's, where
the lower row's gates are strapped to that row's own `x` drains, as the upper
row's are (a channel line joined them to the upper row's, `x.g↕`, with straps of
`m1`, the rail's layer); and `vss_pair` between the pair's, below the upper
row's tracks and above the feeds to the lower row's gates, which G's and P's
columns cross. The load's rows are then 4.13 µm from their taps at their
furthest, the pair's 5.06 and 5.92 µm: the worst, the pair's lower row's M1,
0.99 of 6 µm, between `vss_pair` and the tap row below the bias transistor. A
third tap row there would hold it at 4.52 µm, but it adds 1,687 resistors to
sky130A's extraction, a third of what the three would add. One diagram draws
both PDKs, so gf180mcuD has the two tap rows too, which its 20 µm didn't need:
its worst is 6.22 µm rather than 10.86, 0.31 of 20 µm, in a cell 1.11 µm taller
(6.35 µm, 0.32, since step 8c's metal around the matched contacts). These are
the picture's figures: as the diagram draws the cell, the worst is the pair's
lower row's M1, 0.94 of 6 µm on sky130A and 0.35 of 20 µm on gf180mcuD (the
sign-off's tap distance). What the two cost the picture, before step 8c
(Results):

- The cells: 924 rather than 893 µm² on gf180mcuD (3.5 %), and 3424 rather than
  3367 µm² on sky130A (1.7 %).
- `x`'s wiring: 26.8 rather than 19.7 fF on gf180mcuD and 117.7 rather than
  100.3 fF on sky130A, mostly to `vdd` (17.4 rather than 10.4 fF, and 77.4
  rather than 60.1 fF), as the rail of `vdd_load` stands between the load's
  rows' gates, on `x`, and beside the lower row's diode straps. After layout the
  loop's phase margin falls by 0.15° on gf180mcuD and 0.04° on sky130A, its
  unity-gain frequency by under 0.1 %, and the rest of the spec within its last
  digit, but for the gradients' figures, then at the solver's error (Gradients).
- The extractions: 224 rather than 210 resistors on gf180mcuD, and 16,962 rather
  than 13,266 on sky130A, `vdd`'s and `vss`'s networks 43 and 46 % larger, so
  that the spec's 74 solves after layout took about half as long again there.

The gaps between the rows are `auto`: the lowering derives them. On the picture
they were 1175, 230, 230, 1175, 280, 4000, 1845, 1040, 1845 and 100 nm on
gf180mcuD and 1640, 135, 135, 1640, 310, 2805, 1750, 690, 1760 and 140 nm on
sky130A, top to bottom, as G17's revision drew them, the widest the channels of
the inputs' crossing and of the pair's rows' drains, the lower row's with the
tail's track, in a cell 28.08 × 36.585 µm (1027 µm²) on gf180mcuD and 85.09 ×
43.415 µm (3694 µm²) on sky130A. The diagram's cell is 28.11 × 37.925 µm (1066
µm²) and 86.65 × 39.43 µm (3417 µm²), and passes DRC, LVS, the matching test,
where both quads fall short of precise by their dummies alone, and the symmetry
test, whose 106 and 444 parasitics all match their mirror images'. On sky130A
the tap rows beyond the quads, `vdd` and `vdd2` in the well and `vss2` and `vss`
in the substrate, hold two rows of contacts each (`tap(..., contact_rows=2)`),
and the quads' own tap rows one: with one row in every tap, the well's 747
contacts were 2.16 % of its channels' 1000 µm² and the substrate's 2.22 % of its
972 µm², short of Ledare's rough estimate of more than 3 % (GF180MCU's LU.7, as
SkyWater's latch-up rules are under NDA), shortfalls that the block listed; with
two, 1245 contacts each were 3.60 % and 3.70 % of the picture's channels, in a
cell 0.16 µm taller than its 43.255 µm, and the diagram's worst region holds 1.4
times the 3 % (the sign-off's tap contacts). Two rows in the quads' tap rows and
two of the others instead cost the picture 0.90 or 1.14 µm, and in all six 1.25
µm. gf180mcuD's regions are above 4 % with one row. On gf180mcuD, G13 adds no
other net's metal over the input pairs' gates, which precise matching keeps free
of unrelated metal: the `x` and `out` m3 columns that cross them stay 280 nm
wide, where widening them had put unrelated metal over 1.16 % of each input
gate, above the 1 % limit. The other eligible metal takes G13's default
relaxation.

The critique, on both PDKs:

- Symmetry: the test passes. The inputs' crossing is its own image turned half a
  turn, not a mirror image: its middle tracks and steps differ between the two
  inputs, as every four-track crossing's do. Drawn next to the substrate tap's
  rail, with the well beyond it, it coupled the inputs to `vdd` unalike, 0.43
  against 0.49 fF on sky130A (13 %, where the test allows 0.01 fF and 1 %) and
  0.086 against 0.094 fF on gf180mcuD, as the preamplifier's crossing does its
  outputs to its supply's rail. The strip of `vss` by the rail stands between:
  the inputs coupled 0.161 fF to `vdd` on sky130A and 0.024 fF on gf180mcuD,
  alike, on the picture, and couple 0.3655 and 0.3678 fF on sky130A as the
  diagram draws them ("The diagram against the picture").
- Matching: each quad's centroids are its middle in both directions, and both
  rows of the pair's quad are turned alike, so M1 and M2 have the same mix of
  neighbours and of the channels' tracks. Both quads meet every rule of precise
  but dummies: no other net's metal is over their gates, and the pair's drains
  couple to the tail alike, as `out`'s track is beside the tail's below the
  upper row and `x`'s below the lower one, 0.286 and 0.292 fF per finger on
  gf180mcuD and 0.522 and 0.527 fF on sky130A (the picture's 0.166 and 0.165,
  and 0.205 and 0.210 fF).
- Critical nets: at 10 pF, none: layout costs the loop's unity-gain frequency
  3.0 % (gf180mcuD) and 6.0 % (sky130A) and its phase margin 0.8° and 0.1° at
  their worst. On the picture, `x` had 28.4 fF of wiring (gf180mcuD) and 117.7
  fF (sky130A), `out` 10.8 and 46.8 fF, of which 3.6 and 18.2 fF between them,
  and each input 13.9 and 57.5 fF, against 5.7 and 6.7 fF in the base OTA. On
  sky130A, the load's sixteen gates and its quad as wide as the cell give `x`
  most of its capacitance.
- Aggressors: no clock. On the picture, `x` coupled to `inp` 2.5 fF (gf180mcuD)
  and 10.5 fF (sky130A), and `out` to `inn` 2.4 and 10.4 fF, mostly beside each
  wide transistor's own gate wiring. In the follower `out` and `inn` are one
  net, but `inn` and `inp` coupled 2.16 and 7.15 fF, side by side on the
  crossing's tracks and the feeds below the upper row: from the output to the
  reference input (finding 11). `ibias` couples to nothing but the bias
  transistor's own nets and 0.8 and 1.0 fF to the tail.
- Current: the tail's 20 µA; minimum widths are enough.
- Area: 1066 µm² on gf180mcuD (3.0 times the base OTA's) and 3417 µm² on sky130A
  (twelve times). On gf180mcuD the load's quad, 27.1 µm wide, sets the width;
  the pair's rows are 20.5 µm wide and the bias row 9.5 µm, which leaves the
  corners beside them empty, the substrate taps' `vss` columns standing there.
  On sky130A long gates lie along x, so the pair's rows and the load's are all
  84.7 µm wide, twice the cell's height, and only the bias row's corners are
  empty. As the picture drew it, the tap rows were about 2 µm of height each,
  the channel of the inputs' crossing 2.4 µm (gf180mcuD) and 1.79 µm (sky130A),
  that of the upper row's drains 1.7 and 1.6 µm, and that of the feeds below
  `vss_pair` 0.81 and 0.69 µm; the extracted netlist on sky130A had 16,962
  resistors, and drawing the layout took three lowerings on gf180mcuD and four
  on sky130A, as they derived the gaps, 0.4 and 1.0 s on a quiet machine.
- Pins: each a piece of the routing, so a parent that joins the OTA needs the
  diagram to export its pins where it joins them, as for the base OTA.

The rows engine drew these rows until the picture replaced it, with every port's
pin a column over the cell's height, the inputs crossing above the load, and the
pair's quad in a group whose columns were clear, the load's not, as the
parameters chose (`pair_columns` and `load_columns`, which went with that
layout). Against that layout, at the parameter files' sizes, the picture's cell
is 13 % (gf180mcuD) and 8 % (sky130A) smaller: its columns of `vdd` and `ibias`
no longer stand beside the pair on sky130A, and the channels hold what the
picture draws there, which `auto` derives. `x` has 28 and 23 % less wiring,
`out` 38 and 30 %, each input 20 and 15 %, `x` and `out` couple 50 and 40 %
less, and `ibias` no longer couples to `vdd` (3.0 and 5.3 fF). Its quads meet
precise's no unrelated metal, where the rows engine's pair had 1.31 % of each
member's gate area under the other side's drain on gf180mcuD and its load 9.33 %
and 1.49 %, and the same coupling, where its pair's drains coupled 0.137 and
0.215 fF per finger to the tail (gf180mcuD), 0.122 and 0.462 fF (sky130A). The
inputs couple to each other 14 % more on gf180mcuD (2.13 against 1.87 fF) and 11
% less on sky130A (8.48 against 9.54 fF). These are the picture's figures before
its tap rows between the quads' rows, which cost what "The tap rows" says.

### The diagram against the picture

`ota_low_offset.stk` was written from the picture's `ROUTING` and `COLUMNS`, and
`stick_pictures_test` held it to them before the port, with two differences
pinned, each what a diagram couldn't say: `ibias`'s pin, an `m2` stub over the
bias row's gate strap, where the picture exported the diode's `m1` strap (a
strap took no pin then, as in the base OTA; since a strap takes one, commit
96d5af336, the diode's strap is the pin, the stub is gone and the cell on
gf180mcuD is 170 nm lower, 1061 µm² from 1066); and `vss`'s `m2` strip, on a
track of its own just below the substrate tap's rail `vss2`, which `S` and `R`
join each by a via of their own, where the picture drew it on the rail's line (a
track stands between bands, never on one). The strip keeps the inputs' couplings
to `vdd` alike as the picture's did: 0.3655 and 0.3678 fF on sky130A, 17 % of
the symmetry test's 0.0137 fF apart, against the picture's 10 %.

It states what the picture's Python stated beside it: `keep_clear` over each
quad, the frame's `mirror_x` and its half turns, `allow_min_space` and the
per-via `no_end_pads` on gf180mcuD, the lower pair row's gate joins' two cuts
along x on gf180mcuD (`cuts = "two_x"`, the picture's `cut_statements`),
sky130A's rings and its outer tap rows' two rows of contacts, and the single
cuts, each re-measured on the diagram's cells: `x`'s and `out`'s and the tail's
on gf180mcuD, where two make the cell 2.37 µm (6.2 %) and 965 nm (2.5 %) taller,
and `vss`'s there, where two make it 60 nm taller and leave 12 more landings
without DMF.5's end pads and 8 more cuts at G13's least enclosure, for the 14
cuts that they double. sky130A's tail and `vdd` take two cuts in the same cell,
and their single cuts went.

It states one thing beyond the picture, on sky130A: one cut at `x`'s and `out`'s
landings on the upper pair row's tracks (`pair1_cuts`). The lowering stands X
and O at ±4.62 µm, where the picture drew them at ±0.515 µm, which no level of
its objective tells apart, beside the other net's innermost drain contacts of
that row; two cuts side by side made each landing's pad hold `x1` 410 nm from
`out1`, where the lower row's tracks stand 350 nm apart, and `out`, nearer the
tail's tracks, coupled 0.0109 fF a finger more to the tail than `x`, 72 % of the
symmetry test's limit. With one cut both channels stand 350 nm apart and the two
couple 0.0049 fF apart, 32 % (the picture's 39 %). A diagram can't stand a
column at a distance from the axis, and its `left_to_right` against contacts
holds a column's run, not its joins' pads. The lowering packs the channels'
tracks tighter than the picture, whose tracks stood 630 nm apart on sky130A, so
the pair's drains couple about 36 % more to the tail (0.52 against 0.38 fF a
finger); the spec after layout doesn't move.

Its symmetry statements leave 18 points without an image
(`framework_tests/private/stick/ota_low_offset_unpaired.commented.txt`), where
the picture's `Expansion.asymmetric` listed 5: the same asymmetry, read at each
join. The picture listed X's and O's landings at the ends of the load's upper
row's and the pair's lower row's tracks and `out`'s pin; the diagram lists each
channel's two tracks' contacts and landings, which `mirror_x` takes to the other
net's track and the half turns pair as tracks but not as the rows' contacts, and
the load's diode straps of `x`, whose image would be `out`'s.

**The half turns.** The picture's five half turns paired the two tracks of each
of its channels of `x` and `out`, which take the rows' drains on both sides. The
diagram states three, each of which pairs points, which its stick test holds
(`ota_low_offset_stick_test`, each half turn a correspondence of the expanded
graph): the inputs' crossing, and the channels below the lower load row,
`[out_low, x_low]`, and below the upper pair row, `[x1, out1]`, where `X` and
`O` land mid-run, their column metal leaving both ways. The picture's other two,
the channel above the upper load row, `out_top` and `x_top`, and the one below
the lower pair row, `out2` and `x2`, it doesn't state. On each, both tracks'
contacts reach the same row, and `O` and `X` end there, their metal leaving one
way only, so that no point has an image whose metal leaves the mirrored way.
Written over a window that reaches another channel, as `[out_top, x_low]`,
`[x_top, out2]` or `[out_top, x2]`, the turn still pairs nothing that the
expansion keeps: the rows' contacts don't stand at the images that the nets'
swap about the axis asks (the upper load row's `out` contacts reflect onto the
lower one's `out`, not its `x`), and where it pairs only columns the expansion
finds it no centre on sky130A. Running `X` and `O` past their tracks, to an
edge, crosses `T`'s run on the axis, which the lowering refuses on gf180mcuD.
They held nothing, as the frame's `mirror_x` and the half turns over
`[out_low, x_low]` and `[x1, out1]` hold the columns, and both cells drew the
same without them; the symmetry test passes. A half turn can't pair two rows'
contacts that escape the same way; a column landing mid-run on such a channel
still pairs, as `[x1, out1]` shows.

### G13's relaxed spaces

On gf180mcuD the layout draws two nets' metal at G13's relaxed space, 10 % above
the least, but the diagram states `allow_min_space` for x's and out's `m3`:
their columns either side of the axis, at the relaxed space, would each stand 15
nm further out over M1's and M2's gates, 1.09 % of each gate's area, past the 1
% that the pair's no unrelated conductors allows. For the same columns it states
`no_end_pads`: the lowering keeps the room of DMF.5's end pads at its vias' cuts
([decisions](../../docs/internal/decisions/routing.md#routing-statements), "The
lowering keeps the room of the end pad ..."), and the room at the landing where
x's column ends would stand out's column further off, which its native pin
window doesn't let it, while x's must stand between M2's gates; G13 found no
room for those pads before either; it names those four landings by their joins'
labels (`at = [out_top_end, x_top_end, out2_end, x2_end]`). It states
`no_end_pads` on `m2` too at the six ends of the tail's, out's and x's
collectors stacked over the upper pair row
(`at = [x1_ends, out1_ends, tail1_left, tail1_right]`, the picture's
`pair1.tail.sd.collect.via0` and `via4`, `pair1.out.sd.collect.via0` and `via1`,
`pair1.x.sd.collect.via0` and `via1`): once the rooms covered the metal that
G13's far station may hold, theirs stood the pair's two rows 5.17 µm apart, past
the 5 µm that the pair's matching allows for compactness, and the rows fit only
with all six released. Here matching wins over the pad guideline.

### Results

Before and after layout, the worst case over each test's conditions (the
operating point's include 0.9 and 1.1 of the supply, 1.083 on sky130A):

|  | sky130A | post-layout | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain | 47.28 dB | 47.20 dB | 54.20 dB | 54.16 dB | 40 dB, 45 dB |
| Unity-gain frequency of the loop (10 pF) | 1.99 MHz | 1.87 MHz | 2.06 MHz | 2.00 MHz | 1 MHz |
| Phase margin of the loop | 75.2° | 75.2° | 83.8° | 83.0° | 60° |
| Supply current (target 30 µA) | 27.00 µA | 25.83 µA | 29.53 µA | 28.54 µA | ±20 % |
| Supply current, highest | 29.37 µA | 28.15 µA | 30.22 µA | 29.39 µA | 33 µA |
| Offset without mismatch | 2.21 mV | 2.27 mV | 0.88 mV | 0.85 mV | ±5 mV |
| Its drift from the nominal offset, scaled with the supply | 1.33 mV | 1.36 mV | 0.83 mV | 0.82 mV | 1/512 of the reference: 1.58 mV, 2.90 mV at 0.9 of the supply |
| Output range | 0.576 to 1.538 V | 0.583 to 1.541 V | 1.137 to 2.367 V | 1.146 to 2.382 V | the reference ±10 % |
| 3-sigma offset (100 samples; its 95 % bound) | 1.442 mV (1.635) | 1.451 mV (1.644) | 2.188 mV (2.480) | 2.186 mV (2.478) | 1.76 mV, 3.22 mV |
| Area | 3417 µm² |  | 1066 µm² |  | 4420 µm², 1291 µm² |
| Offset per threshold gradient, worst (µV per mV/mm) | 0.053 µm | 0.056 µm | 0.027 µm | 0.029 µm | 17.6 µm, 32.2 µm |
| Offset per current-factor gradient, worst | 0.037 µV per %/mm | 0.038 µV per %/mm | 0.128 µV per %/mm | 0.127 µV per %/mm | 176, 322 µV per %/mm |

These are the diagram's layout's figures (2026-11-20), the gradients' as the
analyses under a gradient converge since 2026-11-23 (Gradients). Against the
picture's on the same day, its port moved none of the spec's figures but the
gradients', then the solver's error at the fingers' places (below), and the
unity-gain frequency's last digit, and the cell is 2.2 % smaller on gf180mcuD
and 4.0 % on sky130A.

The offset without mismatch moves most at 0.9 of the supply, at fs and -40 °C on
sky130A and at ss and 125 °C on gf180mcuD; at tt and 27 °C, 0.9 of the supply
moves it 0.54 mV (sky130A) and 0.34 mV (gf180mcuD) from the nominal offset
scaled with the supply. The 3-sigma offsets before and after layout are of the
same samples, each device's values dealt by its identity
(ledare/sim/mismatch.py), so they differ by what the layout's matching does,
under 1 %. When ngspice dealt each sample's values in the netlist's order, which
extraction lists in the order of the layout's geometry, another layout dealt
them to other fingers: the rows engine's layout gave 1.51 mV (sky130A) and 2.03
mV (gf180mcuD) after layout, and the picture 1.33 and 2.30 mV, 12 % less and 13
% more, about two standard errors of 100 samples' 3-sigma estimate apart, from
the same 1.46 and 2.26 mV before layout.

### Gradients

The spec's gradient test measures the follower's offset at tt, 27 °C and the
nominal supply under linear gradients across the die, each finger shifted by its
place in the cell, from the cell's centre (see "Gradients across the die" in
[writing_a_block.md](../../docs/writing_a_block.md#gradients-across-the-die)).
Of the quads before and after layout, and of a plain pair in their places before
layout, each side's fingers of the pair and the load given to one member as
`M1 | M2` under `M3 | M4` would have them, the worst over the directions and the
polarities (gf180mcuD / sky130A):

| Picture | Threshold (µV per mV/mm) | Current factor (µV per %/mm) |
| -- | -- | -- |
| plain, schematic | 11.8 / 69.6 µm | 14.3 / 41.3 |
| quads, schematic | 0.027 / 0.053 µm | 0.128 / 0.037 |
| quads, extracted | 0.029 / 0.056 µm | 0.127 / 0.038 |
| limit | 32.2 / 17.6 µm | 322 / 176 |

The quads' figures are at the fingers' places in the diagram's cells; in the
picture's, which placed the rows otherwise, they were 0.095 / 0.085 µm and 0.127
/ 0.044 before layout and 0.026 / 0.060 µm and 0.117 / 0.039 after, at the
decks' earlier tolerance (below).

- The quads' figures, a hundredth of the plain pair's and less, are what the
  quads leave, converged. Until 2026-11-23 the decks' operating points converged
  to about a microvolt, which was most of these figures: they moved with any
  change of the fingers' places (gf180mcuD's threshold figure before layout went
  from 0.029 to 0.095 µm as step 8c moved the rows, with the members' centroids
  at one place), and differed between machines from the same decks (sky130A's
  current factor before layout was 0.72 µV per %/mm on macOS and 0.037 on
  Linux). Under a gradient the static analyses now converge far below that
  ([ledare/toolbox/ngspice/docs/decisions.md](../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
  "Every deck selects the KLU solver, ..."), and the figures are the same on
  every machine.
- The plain pair's NMOS part along x is its centroids' distance, 10.08 µm
  (gf180mcuD) and 42.24 µm (sky130A), times the follower's gain. For the
  threshold, the load's part is its distance (13.7 and 42.2 µm) times its
  transconductance over the pair's, 0.12 for the long load on gf180mcuD and 0.65
  for the wide one on sky130A, and of the pair's opposite sign; for the current
  factor, it counts as much as the pair's, so a figure of threshold alone would
  value the load's quad on gf180mcuD at an eighth of what it buys.
- What the quads leave is mostly the load's along y: its centroid is above the
  cell's centre, so a gradient along y shifts both its halves alike, which moves
  the systematic offset. That is no mismatch, and it depends on where the
  gradient's origin is. After layout, the wiring adds a few nanometres.
- Against the limits, the quads pass by 99.7 % and more. The plain pair fails
  the threshold's on sky130A and passes it on gf180mcuD; it would fail there
  with more than about 27 mV/mm assumed. Both pass the current factor's.
- `ota_gradient_test` checks that the quads' members' centroids are at one
  place, the pair's and the load's, in the cells that its layout actions drew,
  and measures both at these places, running the spec's `test_gradient` as a
  sweep does: the quads' figures at most 0.5 µm and 0.5 µV per %/mm, a tenth of
  the plain pair's least, and the plain pair's at least 5 µm and 5 µV per %/mm,
  whatever gradient the spec assumes; and that the plain pair fails the
  threshold's limit on sky130A and passes the others, as above. It held the
  plain pair's figures to a hundred times the quads' until the solver's error,
  which any change of the fingers' places moved, took that ratio to 124 on
  gf180mcuD; and that error took sky130A's current factor over its ceiling on
  macOS alone. It is the regression of finding 10.
- At 1 mV/mm, which the double tail's README calls large, the plain pair's
  offset is a two-hundredth (gf180mcuD) and a twentieth (sky130A) of the quads'
  3-sigma random offsets after layout. The quads buy little against so small a
  gradient; they earn their wiring where gradients are larger or not known,
  which is why the spec assumes ten times as much.

## Matching

The three blocks share the schematic's matched groups (`intents` in `ota.schi`;
see "Matching helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)): the input pair
M1 and M2, the load M3 and M4, and the tail mirror, M6 and the `tail_ratio`
units of it that M5 is. The tail mirror is minimal in all three: it sets only
the tail current, and moves both sides' currents alike. The pair's and the
load's levels are each block's own, in its parameters (`input_matching` and
`load_matching`), as their targets differ:

- `ota`: moderate, as an amplifier's whose offset from mismatch is one of its
  targets: the spec limits it to 10 mV at 3 sigma, beside the gain and the
  bandwidth, and the pair's and the load's mismatch make it.
- `ota_fast`: moderate, as the base OTA's. The bandwidth is the target, but the
  spec limits the offset from mismatch too, three times as loosely as the base
  OTA's (a sampled system calibrates static errors), and the pair's and the
  load's mismatch make it: 23.8 mV of the 30 mV on sky130A, 16.3 mV on gf180mcuD
  (see its Results).
- `ota_low_offset`: precise. A low offset from mismatch is the target. On
  sky130A the load is about a third of its variance (see its Sizes); on
  gf180mcuD it is long so that its part is small, about 6 % if that part scales
  with its area (its parameter file: 8 × 8 µm rather than 6 × 6 µm took the
  offset from 2.26 to 2.23 mV), but a gradient across it moves it more the
  larger it is. The layout draws both as cross-coupled quads.

What each layout meets (`:<block>_<pdk>_matching`), alike on both PDKs but for
the numbers (gf180mcuD / sky130A); the rules each group falls short of are those
that `known_violation` in its exceptions file lists:

| Block | Group | Level | Meets | Falls short of |
| -- | -- | -- | -- | -- |
| `ota` | M1, M2 | moderate | minimal | interdigitation (centroids 15.1 / 13.7 µm apart, 0.55 of the group's extent), dummies |
| `ota` | M3, M4 | moderate | minimal | interdigitation (10.1 / 9.12 µm, 0.57), dummies |
| `ota_fast` | M1, M2 | moderate | minimal | interdigitation (3.68 / 2.32 µm, 0.57), dummies; on gf180mcuD non-minimum size (L 0.4 µm, 1.43 times its least) |
| `ota_fast` | M3, M4 | moderate | minimal | interdigitation (1.84 / 1.16 µm, 0.67), dummies; on gf180mcuD non-minimum size (L 0.4 µm) |
| `ota_low_offset` | M1, M2 | precise | minimal | dummies |
| `ota_low_offset` | M3, M4 | precise | minimal | dummies; on gf180mcuD same wiring (on `x`, M4's gates 2.89 ohms a finger against M3's 2.50, 13.5 %) |
| all three | M6, M5 | minimal | minimal |  |

The base OTA's pair and load are plain mirrored pairs (`M1 | M2`, `M3 | M4`),
each transistor on its own side of the axis, so a gradient across the axis is an
offset. Interdigitated in one mirrored row of two places a side
(`M1 M2 | M1 M2`), the pair's six fingers would be three a place, whose mirrored
halves face opposite ways: a third of M1's sources on the left and two thirds of
M2's, so it would meet interdigitation, its centroids 7.6 / 6.8 µm apart, and
fall short of the current direction instead (proposals/done/matching.md,
"Pictures compared"). In three places a side, `M1 M2 M1 | M2 M1 M2`, they are
two a place, which meets both, and the load's four fingers in `M3 M4 | M3 M4`
are two a place, which meets both too. But each puts `x`'s and `out`'s drains on
both sides of the axis, where the diagram collects `x`'s on the left and `out`'s
on the right, so the diagram would have to cross them. Neither has been drawn
through DRC, LVS and the spec. No row's ends have dummies. The rows can place
them (`row(..., dummies=1)`; step 6 of
[proposals/done/matching.md](../../docs/proposals/done/matching.md)), and with a
dummy at each end of every row the pair and the load would meet the dummies
rule; but the pair's rows end on `tail`, so their dummies' gates must be joined
to `vss`, which the diagram doesn't route (`finish` finds `vss` in pieces). The
low-offset OTA's pair's rows end on the tail, and on gf180mcuD its load's on `x`
and `out`, so their dummies' gates, on `vss` and `vdd`, would need routing that
its diagram doesn't draw either. On sky130A its load's rows end on `vdd`, their
bulk, so their dummies would be tied where they stand, and the picture drew them
as it was, but in a cell 12 % larger, 3848 rather than 3424 µm², as the load's
rows set its width: 43 % of the room that the area limit leaves. The layouts
don't choose them: what they buy against their area and wiring, a parameter and
a sweep after layout would have to show.

The fast OTA's diagram is the base OTA's, and falls short of moderate in the
same ways, but its plain pairs are what its target asks for: they keep `x`'s
drains left of the axis and `out`'s right of it, and their wiring is what layout
costs its bandwidth (see its Layout). Its pair's four fingers in `M1 M2 | M1 M2`
would be two a place, which meets interdigitation and the current direction, but
puts both nets' drains on both sides of the axis, which the diagram would have
to cross; its load's two fingers in `M3 M4 | M3 M4` would be one a place, which
falls short of the current direction instead. Neither has been through DRC, LVS
and the spec, so what it would cost the bandwidth isn't known.

The low-offset OTA's quads meet every rule of their level but dummies, and, on
gf180mcuD, the load's equal wiring: common centroid (0 nm apart), equal second
moments, compact placement, equal well edges and no unrelated conductors pass,
as nothing but each quad's own nets' metal crosses it, which its diagram states
(`keep_clear`). On gf180mcuD the pair's compactness holds by a statement of the
diagram's (`cuts = "two_x"` on the feeds' gate joins, the picture's
`cut_statements`): the lower pair row's four gate accesses take their two cuts
along x, across their lines, where the lowering's pads' line ends would stand
them along y and part the pair's rows, its widest gap between rows 5.3 µm
against the rule's 5 µm; with the statement it is 4.78 µm, the cell 36.08 µm
tall rather than 36.86, and 42 cuts go without the end pads that DMF.5 asks for,
against 38 without the statement and 44 before the lowering's one solve (step 3
of [proposals/done/lowering.md](../../docs/proposals/done/lowering.md)),
measured on the picture. `x` has no pin, so the same wiring takes its node to be
its other terminals, among them M3's own drains, the diode's, which `x.sd+g`
straps to each load row's gates, so M3's gates are nearer it than M4's: 13.5 %
apart on gf180mcuD, against the rule's 10 %, and 9.86 % on sky130A, within it.
The rows' end fingers have no dummies, and on gf180mcuD, where the load has one
finger a place, each half of the load's rows is a run of diffusion of its own,
which also ends at the axis, where `x`'s drains face `out`'s: there every one of
the load's fingers is at a diffusion's end, and dummies at the rows' ends would
leave half of them so. As a plain pair in the quads' places, each side's fingers
one member's, the pair would fall short of interdigitation and common centroid
too, its centroids 10.1 / 42.2 µm apart (finding 10).

After layout, the symmetry test (`:<block>_<pdk>_symmetry`) compares each
group's members by the parasitic rules of its level, at the typical DC state
that each spec declares (`follower`: the follower that `test_operating_point`
measures): the same drops from moderate up, and at precise the same coupling of
each member's drain to the nets that the members share. The pairs' and the
loads' drops are far within their limits, a tenth of two units' random offset
scaled to their fingers: at most 21.5 µV apart in the base OTA (the load's
sources on `vdd` on sky130A, limit 218 µV, its `vdd` pin the top rail), 6.9 µV
in the fast one (the same, limit 1.1 mV) and 4.4 µV in the low-offset one (its
load's on `x` on sky130A, limit 37.6 µV; its others at most 0.06 µV). The
low-offset OTA's pair meets the same coupling. Its drains are `x` and `out`,
which have no mirror image, so the symmetry test's pairs don't compare them, but
its diagram puts `out`'s track beside the tail's below the pair's upper row and
`x`'s below the lower one, so that M1's drain couples 0.2861 fF per finger to
the tail and M2's 0.2918 fF on gf180mcuD (0.0057 fF apart, 44 % of the 0.0129 fF
limit), and 0.5222 and 0.5271 fF on sky130A (0.0049 fF apart, 32 % of 0.0153
fF). That holds on sky130A by the single cut of `x`'s and `out`'s landings on
the upper pair row's tracks (`pair1_cuts`): the lowering stands their columns at
±4.62 µm, beside the other net's innermost drain contacts there, and a landing's
two cuts side by side made its pad hold `x1` 410 nm from `out1` where the lower
row's tracks stand 350 nm apart, so that `out`, nearer the tail's tracks,
coupled 0.0109 fF more, 72 % of the limit; the picture, its columns at ±0.515 µm
and every track of both channels 630 nm apart, gave 0.3845 and 0.3899 fF, 0.0055
fF apart (39 % of 0.0139 fF). The load's drains are `x` and `out` too, but M3's
is its gates' net, which leaves M4 alone to compare, so the coupling compares
nothing there.

## Layout findings

Findings 1 to 9 recorded what the rows engine's decisions cost the OTAs that it
drew, each with the decision, measured by patching it while the engine drew;
pictures replaced those layouts, and git keeps the findings. Finding 10 is about
what the checks see, and its figures are of the rows engine's layouts, which it
was measured on; finding 11 is the picture's.

10. **Until matched groups had levels and specs had gradients, no check saw
    whether a picture matches as the target needs.** The low-offset spec, its
    Monte Carlo samples and the symmetry test pass the plain `M1 | M2` with
    these sizes (53.38 × 17.25 µm on gf180mcuD, 921 µm² against the quads' 1033
    µm², with 44 % less wiring on the inputs, 27 % less on `x` and 58 % less on
    `out`) as well as the quads; the post-layout offsets of the pictures tried
    differ by the random draws of their extracted fingers (1.98 to 2.73 mV, the
    plain pair's 2.35 mV and the quads' 2.03 mV), not by their matching; and the
    symmetry test can't compare `x` and `out`, which have no mirror image. What
    the quads buy, immunity to gradients across the die, is in no model the
    tests run. Decision: none of the engine's; the engine and the checks weren't
    told how well the pairs must match, or against what. Intent. Since the
    schematic's matched groups have levels, the checks are told: the low-offset
    OTA's pair and load are precise (see Matching), and drawn as the plain pair
    its matching test failed on interdigitation and common centroid, the
    centroids 20.2 µm (gf180mcuD) and 84.5 µm (sky130A) apart, where the quads'
    are 0 nm apart. And since gradients across the die are conditions of the
    spec, the spec sees what the quads buy: its gradient test gave that plain
    pair 23.4 and 139.1 µm (µV of offset per mV/mm of threshold gradient), and
    the quads 0.025 and 0.056 µm. `ota_gradient_test` checks on both PDKs, with
    a plain pair in the quads' places, that its figures are at least 5 µm and 5
    µV per %/mm where the quads', their centroids at one place, are under a
    tenth of that, and that it fails the limit that the spec's assumed gradients
    set on sky130A only (see Gradients). The engine was never told; commit
    6e86266a7 deleted it.
11. **The quad's inputs couple to each other.** `inn` and `inp` couple 2.16 fF
    (gf180mcuD) and 7.15 fF (sky130A), against 0.03 fF on each in the base OTA,
    and in the plain pair at the same sizes. Each input crosses the axis on four
    `m2` tracks that it shares with the other, above the pair's upper row, and
    below that row the feeds of the two inputs to the lower row's gates lie side
    by side on each side. In the reference buffer, a follower, `inn` is the
    output, from which the ADC draws its charge, and `inp` the divider's tap, so
    this is a capacitance from the output to the reference input, to which
    `inp`'s 0.59 and 1.45 fF to `out` add. No test sees it: the bench drives
    `inp` from an ideal source. Cost: none the spec measures; on a divider of
    high impedance, a path for the output's disturbances into the reference. The
    rows engine's layout, which crossed the inputs above the load on four
    tracks, gave 1.87 and 9.54 fF. Decision: the picture's, how the inputs cross
    (on tracks shared with each other) and the order of the feeds' tracks (the
    inputs' side by side). Trade-off: the crossing keeps the inputs' wiring
    alike on both sides, which the symmetry test checks and the low-offset
    target needs.

## Noise

`ota.bench` measures the small-signal output noise of the follower in use
(`in_use`, driving the load), integrated from 1 Hz to 10 GHz at 20 points a
decade (`noise`, an OutputNoise), plus the 1 kHz spot density in the 1/f region.
`ota.spec` holds `output_noise` over all 15 corner-and-temperature conditions
(`pvt`) to `max_output_noise`, set to each target's worst post-layout figure
plus 5 % of room (rounded up to the µV): 126 µV (`gf180mcuD`) and 195 µV
(`sky130A`) for the base OTA, and 325 µV (`gf180mcuD`) and 497 µV (`sky130A`)
for `ota_fast` ([proposals/done/noise.md](../../docs/proposals/done/noise.md)).
`ota_low_offset` shares the bench instance and has no noise test yet.

### Across corners and temperatures

Output rms noise (µV, 1 Hz to 10 GHz) across all 15 PVT conditions (schematic /
post-layout). Thermal noise rises with temperature, so every worst case is at
125 °C; parasitic capacitance on `out` and `inn` lowers the closed-loop noise
bandwidth slightly after layout on sky130A and `ota_fast` gf180mcuD:

| Variant and PDK | Corner | -40 °C | 27 °C | 125 °C | 1 kHz spot at tt, 27 °C (nV/√Hz) |
| -- | -- | -- | -- | -- | -- |
| `ota`, gf180mcuD (1 pF) | tt | 91.60 / 93.32 | 103.23 / 104.74 | 117.47 / 118.74 | 175.1 / 173.1 |
|  | ff | 91.03 / 92.69 | 102.61 / 104.06 | 116.77 / 117.98 |  |
|  | ss | 92.30 / 94.07 | 103.98 / 105.55 | 118.31 / 119.64 |  |
|  | fs | 90.89 / 92.60 | 102.41 / 103.92 | 116.50 / 117.78 |  |
|  | sf | 92.38 / 94.10 | 104.12 / 105.63 | **118.53 / 119.78** |  |
| `ota`, sky130A (1 pF) | tt | 136.05 / 135.45 | 157.42 / 156.72 | 186.10 / 185.22 | 269.8 / 269.4 |
|  | ff | 136.48 / 135.71 | 157.95 / 157.08 | **186.71 / 185.63** |  |
|  | ss | 134.83 / 134.47 | 155.98 / 155.54 | 184.46 / 183.86 |  |
|  | fs | 134.41 / 133.71 | 155.77 / 154.98 | 184.63 / 183.65 |  |
|  | sf | 136.23 / 135.86 | 157.49 / 157.02 | 185.85 / 185.21 |  |
| `ota_fast`, gf180mcuD (100 fF) | tt | 247.43 / 247.87 | 273.72 / 273.36 | 308.69 / 307.50 | 412.7 / 408.2 |
|  | ff | 248.39 / 248.61 | 274.81 / 274.14 | 309.95 / 308.36 |  |
|  | ss | 247.23 / 247.83 | 273.42 / 273.25 | 308.09 / 307.19 |  |
|  | fs | 246.78 / 247.30 | 272.90 / 272.59 | 307.48 / 306.31 |  |
|  | sf | 248.69 / 249.00 | 275.22 / 274.73 | **310.52 / 309.22** |  |
| `ota_fast`, sky130A (100 fF) | tt | 346.53 / 345.14 | 401.93 / 399.23 | 473.12 / 468.77 | 602.7 / 609.6 |
|  | ff | 343.64 / 342.25 | 398.47 / 395.76 | 468.49 / 464.11 |  |
|  | ss | 347.05 / 345.71 | 402.98 / 400.34 | 475.66 / 471.45 |  |
|  | fs | 338.79 / 337.88 | 393.87 / 391.72 | 465.61 / 461.89 |  |
|  | sf | 350.74 / 348.96 | 406.53 / 403.42 | **477.79 / 473.03** |  |

### Upper band sensitivity (10 GHz vs 100 GHz)

Extending the integration band by a decade from 10 GHz to 100 GHz (well past the
12–15 MHz and 202–227 MHz unity-gain frequencies) moves the schematic rms by
under 0.5 % across all 15 PVT conditions (`+0.013 %` to `+0.031 %` on `ota`,
`+0.288 %` to `+0.363 %` at nominal and worst-noise and up to `+0.413 %` across
PVT on `ota_fast`). After layout, `ota` moves by `+0.238 %` (`gf180mcuD`) and
`+0.299 %` (`sky130A`) at the worst-noise condition, and `ota_fast` spans
`+0.855 %` to `+1.091 %` across PVT (`+0.916 %` on `sky130A` and `+1.076 %` on
`gf180mcuD` at worst-noise; `+1.088 %` on `gf180mcuD` at nominal, slightly over
1 % across all 15 conditions), rising a further `+0.64 %` to `+1.15 %` between
100 GHz and 1 THz. That ultra-high-frequency tail comes mostly (66–75 % of its
power) from thermal noise of Magic's extracted metal and via wiring resistance
shunted by the 100 fF load (whose RC pole sits well above 10 GHz), not the
amplifier's own passband noise, so the bench keeps 10 GHz.

### Sizing trade-offs

Sweeping the input pair and load widths through layout, DRC, LVS and post-layout
extraction with the `noise` requirement in place (the in-process `ota_sweep` and
`ota_fast_sweep`, running `frequency_response`, `operating_point`, `noise` and
`area`) shows the expected `gm_load / gm_pair` and area trade-offs (worst
condition across PVT, post-layout):

- **Wider input pair** raises `gm_pair` (reducing the load's relative noise
  contribution), increases gate area (lowering 1/f noise) and adds capacitance
  on `out`, lowering `output_noise` at the cost of area, phase margin and, on
  `ota_fast`, unity-gain frequency (and on `sky130A`, taller pair rows hit the 6
  µm tap-distance limit). On `ota` (`gf180mcuD`): 6 µm gives 131 µV (fails 126
  µV at 5 conditions, and fails UGF at 9.18 MHz, 230 µm²), 12 µm (base) gives
  120 µV (12.2 MHz, 353 µm², 80.8°), and 24 µm gives 113 µV (15.0 MHz, 506 µm²,
  78.5°). On `ota` (`sky130A`), 6 µm gives 198 µV (fails 195 µV at 5 conditions,
  174 µm²) against base's 186 µV (277 µm²). On `ota_fast` (`gf180mcuD`): 8 µm
  gives 319 µV (197 MHz, 228 µm²), 12 µm (base) 309 µV (202 MHz, 248 µm²), 16 µm
  303 µV (201 MHz, 269 µm²), and 24 µm 294 µV (fails the 194 MHz bandwidth limit
  at 190 MHz, 319 µm², 69.7°). On `ota_fast` (`sky130A`), 8 µm gives 500 µV
  (fails 497 µV at 2 conditions, 135 µm²) against base's 473 µV (148 µm²).
- **Narrower load** lowers `gm_load` at the same bias current and reduces
  `output_noise`, while moving the mirror's diode voltage (`x`) and thus
  systematic offset in opposite directions on the two PDKs: on `ota`
  (`gf180mcuD`), 4 µm keeps cell area at 353 µm², drops noise to 114 µV and
  improves systematic offset from -1.57 to -1.07 mV (with 24 µm pair and 4 µm
  load, 109 µV in 506 µm²); on `ota` (`sky130A`), 4 µm keeps cell area at 277
  µm² and drops noise from 186 to 180 µV, but raises schematic systematic offset
  to 5.21 mV (failing 5 mV at 2 conditions; post-layout 4.61 mV); on `ota_fast`,
  2 µm trims area (`238` and `141 µm²`) and noise (`303` and `465 µV`), lowering
  systematic offset on `gf180mcuD` (-10.5 vs -11.9 mV) while raising it on
  `sky130A` (7.08 vs 6.47 mV). Conversely, a wider load increases `gm_load` and
  noise: 16 µm raises `ota` (`gf180mcuD`) to 128 µV (fails 126 µV at 3
  conditions, 466 µm²), and 6 µm raises `ota_fast` (`gf180mcuD`) schematic noise
  to 327 µV (fails 325 µV at 2 conditions, post-layout 323 µV, 280 µm²).

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in the sign-off tables of the OTA, which
`bazel run //blocks/ota:ota_signoff_table` prints, and of its variants, which
`ota_fast_signoff_table` and `ota_low_offset_signoff_table` print
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
