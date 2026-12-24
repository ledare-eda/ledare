<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# StrongARM comparator

A clocked StrongARM latch comparator: an NMOS input pair over a clocked tail, a
cross-coupled latch, and PMOS switches that reset the outputs and internal nodes
while the clock is low. `outp` ends high when `inp` is above `inn`.

- `strongarm.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)). The latch's
  cross-coupled gates are drawn with net labels rather than crossing wires. Its
  matched groups say how well each pair must match (see [Matching](#matching)).
  Each reset switch has a dummy switch on `clkb`, the clock's complement (see
  [Dummy switches](#dummy-switches)).
- `strongarm.bench`: the bench as data
  ([bench_format.md](../../docs/bench_format.md)), the comparator clocked
  without pause, `clocked`, its clock a pulse rising half a period into each
  period, clkb its complement as late as its parameter says, its inputs' sources
  piecewise linear and its outputs loaded; and of it, the library's
  ComparatorCycles of the smallest input alternately positive and negative, with
  clkb on time and late, ComparatorOffset, which steps the input difference, and
  RegenerationOffset, which finds the offset from where the latch's regeneration
  starts, for what a gradient across the die changes it by, both at half the
  supply, and its own DecisionThreshold (`measurements/decision_threshold.py`),
  which brackets its threshold in three stages of scans. Timing, reset level,
  energy and offset figures are quantities in s, V and J; threshold brackets
  expose their endpoints, midpoint and half-width in V.
- `strongarm.stk`: the layout, the plain pair's rows and their routing as a
  stick diagram ([stick_format.md](../../docs/stick_format.md)), which the
  framework's build actions draw, to abut its neighbours, its inputs' pins where
  a SAR ADC's DAC meets them; see [The stick diagram](#the-stick-diagram) and
  [Standing on the DAC](#standing-on-the-dac). It draws both crossings of the
  outputs, on three levels, the block's, and on four tracks, as the rows engine
  crossed them, where the parameters choose (`output_crossing: FOUR_TRACKS`), as
  the variant `strongarm_four_tracks` does, whose whole suite checks it, but for
  its Monte Carlo and gradients. The symmetry tests
  (`:strongarm_<pdk>_symmetry`) check the electrical equalities declared by the
  schematic, allowing unequal output-to-supply capacitances under the contract
  below. `strongarm_layout_test.py` reads the cells that its actions drew, and
  `framework_tests/private/strongarm_stick_test.py` tests Ledare on the diagram.
- `strongarm.spec`: the spec as data: correct decisions for ±5 mV inputs,
  decision time, reset level and the energy of a decision over corners,
  temperatures and common-mode levels; the 3-sigma offset from mismatch over 30
  Monte Carlo samples, with the inputs at half the supply; the offset per unit
  of a gradient across the die; the deterministic decision-threshold bracket;
  and the cell's width and area. Its port held every check to the Python spec's
  that it replaced, but the figures that the types move by rounding, a cycle's
  energy (4.8e-16 relative at most) and the Monte Carlo offsets (6.9e-14
  relative at most). Against main before the port, the gradient's figures,
  `offset_per_threshold_gradient` and `offset_per_current_factor_gradient`,
  moved too, by 2.0e-9 relative at most (the threshold gradient's on gf180mcuD
  after layout, 6.377450677442067e-06 m to 6.377450664614665e-06 m), when the
  Python's regeneration came to read the inputs at the clock's edge, as
  RegenerationOffset does, before the comparison held the data to it.
- `bench_calls.py`: the bench's instances as the spec's tests call them, each at
  a condition that a test or a script picks, its parameters changed or not, run
  alone by its type: for `strongarm_offsets_test.py`,
  `strongarm_history_test.py` and `strongarm_bench_test.py`, and the
  characterization (`characterize.py`).

For the rows-engine layout, the alternative until it was removed (see
[Layout](#layout)), the parameter files chose a two-track output crossing on
gf180mcuD and four tracks on sky130A, by a field that went with it; the picture
crosses on three levels on both.
[Electrical contract and crossing choice](#electrical-contract-and-crossing-choice)
records the acceptance and evidence. Earlier sizing, pin, quad and clear-column
experiments below retain their four-track baselines unless they explicitly
compare crossing styles; the [post-layout summary](#post-layout) describes the
default layout, the picture's, at the adopted parameters. Unless explicitly
labeled with another period, SKY130 measurements in this README are historical
results at the former 2 ns period and their stated layout/model revision; they
do not qualify the revised requirements.

## Spec

The comparator of a SAR ADC, such as one whose DAC is the 5-bit capacitor array
of [cdac](../cdac): it compares the DAC's top plates once per bit, on a clock of
3 ns on sky130A and 5 ns on gf180mcuD, resetting while the clock is low and
deciding while it is high.

- Its decisions on inputs of 5 mV, alternately positive and negative, are right
  at every corner, at -40 and 125 °C, with the inputs' common mode at 0.5 and
  0.8 of the supply: half the supply is where a capacitor DAC's top plates hold
  the inputs, and up to 0.8 of it is where a preamplifier in front of the
  comparator ([preamp](../preamp)) may hold them. With a 5-bit DAC whose full
  scale is the supply, 5 mV is about a tenth of the LSB on sky130A (56 mV) and a
  twentieth on gf180mcuD (103 mV). The alternating signs catch a decision that
  depends on the one before, as one does after an incomplete reset.
- It decides, from the clock's edge until its outputs are half the supply apart,
  with 5 fF on each output for the SAR logic's input, within 750 ps on sky130A
  and 1.5 ns on gf180mcuD: half of the 1.5 ns evaluation phase on sky130A and 60
  % of the 2.5 ns one on gf180mcuD, so that the rest of the phase, 750 ps and 1
  ns, is left for the SAR logic to latch the decision before the clock falls and
  resets the comparator.
- Its outputs are back to 0.95 of the supply at the end of each reset.
- Its decisions stay right with `clkb` as late as the requirements allow, half a
  hundredth of a period: 15 ps on sky130A and 25 ps on gf180mcuD (see
  [Dummy switches](#dummy-switches)). Clock rise and fall times remain 2 % of
  the period, now 60 ps on sky130A; the longer period scales these edges too.
- A decision takes at most 0.50375 pJ on sky130A and 1.89 pJ on gf180mcuD from
  the supply and the clocks' drivers (the charge that the clocks' sources drive
  into `clk` and `clkb`), a quarter more than the most that a decision took when
  the limit was set, after layout at the decision test's worst condition: the
  converter's READMEs give its clock, but no budget for its power. A variant
  that decides sooner, or with less offset, from larger devices pays for their
  charge. Historically, at the nominal condition and a common mode of half the
  supply a decision took 0.326 pJ after layout on sky130A and 1.30 pJ on
  gf180mcuD, with the dummy switches and `clkb`'s driver (0.275 and 1.10 pJ
  before them), which the double tail's README splits into the supply's and the
  clocks' (see its "Compared with the StrongARM"). And a decision takes more
  than the C V² of the output's 5 fF load, which the reset recharges: a floor
  that checks the measurement.
- The cell is no wider than the capacitor array's column, 37.575 µm on sky130A
  and 57.58 µm on gf180mcuD (its requirements' `max_width`, from
  `blocks/cdac/requirements/sar_adc.bzl`, which the array's spec holds the array
  to at least), as it stands on the array's top edge (see "Pins"); and no
  floorplan gives it more room than that, so its area is at most a quarter more
  than it was when the limit was set, 155 µm² and 257 µm².
- The 3-sigma offset from mismatch is at most 30 mV, about half an LSB on
  sky130A, and the mean at most 5 mV, over 30 Monte Carlo samples at tt, 27 °C
  and a common mode of half the supply, where the comparator decides on a
  capacitor DAC's top plates. An offset shifts every code of the ADC alike.
- The offset per unit of a linear gradient across the die, of threshold and of
  current factor, worst over its direction, each polarity's own (`gradients`),
  at the same condition and common mode, which a cross-coupled quad of the input
  pair would cancel and Monte Carlo mismatch doesn't model: at the gradients
  that every spec assumes ([process.txtpb](../process.txtpb), 10 mV/mm and 1
  %/mm), the offset from each may be a tenth of the 30 mV budget for the offset
  from mismatch, on top of the random offset, so both together add at most a
  fifth to it, as in every spec. The limits are 300 µm (µV of offset per mV/mm)
  and 3 mV per %/mm on both PDKs (see [Gradients](#gradients)).

These conditions and limits are the block's requirements
(`StrongArmRequirements`), which the spec reads, with where each comes from:
what the SAR ADC states about its comparator, the column, the clock, the load,
the 5 mV input, the time to decide it and the offset from mismatch, is
`SAR_ADC`'s ([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)), which the double
tail takes too, and the energy, the area and the guard on the offset without
mismatch (see "Systematic offset and numerical refinement") are in
`requirements/<pdk>.txtpb`. The spec bounded the clock's coupling into the
outputs too, until the dummy switches' `clkb` left little for the picture to
keep from them (see "The clock and the outputs"). How the tests measure stays in
the spec: the conditions, the reset to 0.95 of the supply, the common mode of
half the supply at which the offset is measured, the 30 samples, the bracket's
half-width, and the gradients' tenth of the offset budget.

### SKY130 timing and reset qualification

On November 18, 2026, the user authorized relaxing performance requirements and
fixing incomplete internal reset even at a performance cost. The shared SKY130
period is now 3 ns, with 1.5 ns each for reset and evaluation; the 750 ps
decision allocation leaves 750 ps for SAR logic. Ten cycles take 30 ns inside
the 50 ns conversion phase, so this change does not inherently lower the nominal
10 MS/s target. Full ADC timing, including the DAC-comparator composition,
remains unqualified. The reset sizes and routing constructions remain; M0's
channel length changes from 150 to 160 nm, with width and fingers retained. The
0.50375 pJ energy ceiling, loads, matching and electrical intent, physical
limits, ±1.5 mV systematic-threshold guard and 150 µV half-width guard remain
unchanged.

The November 18 normal schematic and extracted specifications pass at 3 ns with
the 160 nm tail. The extracted results over their declared PVT grids are:

| Layout | Worst decision | Supply-plus-clock energy | Threshold half-width |
| -- | -: | -: | -: |
| Three levels | 530.650 ps | 0.494186 pJ | 65.625 µV |
| Four tracks | 601.691 ps | 0.495615 pJ | 103.125 µV |
| Limits | 750 ps | 0.50375 pJ | 150 µV |

The initial 3 ns normal run with the 150 nm tail passed its specifications, but
M0 exceeded its existing minimum-length hot-carrier listing (1.37873 against
1.36). The 160 nm candidate removes that screen's applicability, not a
quantified aging risk; only M0's obsolete listing is removed. The cells remain
170.100 and 175.260 µm². All 198 tests across both comparator packages and the
DAC-comparator parent pass, including physical checks and the default's mismatch
and gradients. Its extracted offset 3σ confidence bound is 17.367 mV against 30
mV. The four-track variant's obsolete 2 ns threshold listing is removed; its
omitted Monte Carlo and gradients still mark it unfinished.

Both 2.5 ns screens completed, but failed the unchanged half-width guard: 168.75
µV on three levels and 275 µV on four tracks. Increasing internal reset widths
to 1.5 or 2 µm at 2 ns was also discarded: the extracted half-widths were
440.625 and 509.375 µV, with timing and energy failures. These are exploratory
results, not adopted geometries.

The block-local `strongarm_history_test` in `BUILD.bazel` reads each layout's
production extraction, passing LVS and built parameters and requirements. It
guards the opposite-history window rather than the static offset, which
`test_systematic_offset` already holds to ±1.5 mV (`max_systematic_offset`) over
the full PVT grid. At SKY130 fs, 27 °C, nominal supply and common mode 0.8 of
the supply, each shard first locates the layout's static offset `V_off` with its
own integration settings — the midpoint of the coarsely bisected `[+10 mV, x]`
and `[−10 mV, x]` thresholds (`≤ 50 µV` bracket) — and asserts
`|V_off| ≤ max_systematic_offset`. It then applies
`[+10, V_off + x, V_off + x, −10, V_off + x, V_off + x]` mV for each of
`x = −0.25` and `+0.25` mV. Each small input must decide `sign(x)` after either
history, on both layouts, with trapezoidal integration at 800 and 1600 steps per
period and Gear at 1600: the decisions' call of the bench's ComparatorCycles at
that condition, its differences, its step and its integration changed, run alone
(`bench_calls.py`), and again saving the internal roots, its precharged nets,
which must decide alike.

A fixed zero-centred probe at `±0.25 mV` was rejected after the frame-fill step
14 spacing change: three-levels' built-in output-crossing asymmetry already
placed its static offset around `+243.5` to `+245.2 µV` (`V_th(−10 mV) = +245.7`
to `+247.4 µV`, only `2.6` to `4.3 µV` below `+250 µV`), and a `−0.38 aF` shift
in `C(outp, vss) − C(outn, vss)` moved that offset by `+6.8 µV` while leaving
the history window unchanged at `4.4 µV` (`5.0 µV` on four tracks). Against the
former `2 ns` clock, where the measured input-referred history window is
`1,238 µV` on three levels (`1,328 µV` on four tracks), the offset-centred test
still fails both `x = −0.25` and `+0.25` mV on both layouts (retaining
`[+, +, +, −, −, −]`), while passing all six shards at `3 ns` on both pre- and
post-step-14 layouts. At the reset sample, 2% of a period before evaluation, the
two histories' root-differential separation falls from about 575 to 9.71 µV on
three levels and from 663 to 7.20 µV on four tracks, using refined trapezoidal
integration. The largest remaining absolute differential in these probes is
about 22 µV. Clock edges also scale with the period, so this is a slower-clock
remedy, not an isolated reset-duration experiment. The internal roots' reset
level (`M1.d`, `M10.d`, the lower, which the test prints) diagnoses residual
reset charge; it introduces no threshold limit, zero-input polarity requirement
or sub-mV timing claim. This case supplements the full spec; it does not
establish universal history independence.

Extracted SKY130 results use native SKY130 diffusion stress and Ledare's
estimated uncovered diffusion resistance. Parasitic capacitance and resistance
are not independently physically calibrated by these simulations. A numerical or
focused PVT pass does not remove those model limits.

### Historical supply and offset probes

The spec holds the supply at its nominal value. The following supply probe was
at the former 2 ns period and earlier layout/model revision. At 0.9 of the
supply (1.62 V on sky130A), the drawn layout decided too slowly at 6 of the 20
conditions, in up to 854 ps (sf, -40 °C, a common mode of 0.5), and its
schematic at one (544 ps); at 1.1 of it, 1.98 V, above the 1.95 V up to which
SKY130's models are valid (proposals/done/signoff.md, decision 3), the worst
decision takes 327 ps. On gf180mcuD the worst is 765 ps at 0.9 of the supply and
677 ps at 1.1, within the limit, so the preamplifier, which has gf180mcuD's
sizes only and whose spec varies the supply by 10 %, can rely on the
comparator's speed there. On sky130A the block met its then-500 ps limit only
near its nominal supply: that probe required keeping the supply there or
clocking the comparator more slowly (854 ps is half the evaluation phase of a
3.4 ns clock). At that period, varying the supply in the spec, as the inverter's
and the preamplifier's do, would have made sky130A fail before layout, which a
known post-layout failure cannot record. The 3 ns screen above keeps the spec's
nominal-supply coverage; it does not qualify a wider supply range.

The offset grows with the common mode (3-sigma before layout, over the spec's 30
samples and 20 more):

| Common mode, of the supply | 0.5 | 0.6 | 0.7 | 0.8 |
| -- | -- | -- | -- | -- |
| sky130A | 10.1 mV | 12.3 mV | 18.6 mV | 31.1 mV |
| gf180mcuD | 17.7 mV | 24.9 mV | 34.3 mV | 45.2 mV |

After layout, it is 9.5 and 29.8 mV on sky130A and 18.3 and 47.6 mV on gf180mcuD
at 0.5 and 0.8 of the supply. At a high common mode the pair has more overdrive,
and so less gain ahead of the latch, whose own mismatch then counts for more: on
gf180mcuD, a 2 µm NMOS latch rather than 1 µm has 26.3 mV at 0.8 of the supply.
So the 30 mV limit holds where the comparator decides on a DAC's top plates, not
over its whole input range: on gf180mcuD only below about 0.65 of the supply,
and on sky130A below about 0.8. Only a preamplifier holds the inputs higher, and
it divides the comparator's offset by its gain: [preamp](../preamp) counts the
comparator's offset at its own outputs' common mode, up to 0.72 of the supply on
gf180mcuD (36.3 mV there). The spec measured the offset at 0.6 of the supply
before, though its docstring said mid-supply, and the parameter files' older
offsets are at 0.6.

## Sizes

Until a decision, the input pair's current discharges the internal nodes (`M1.d`
and `M10.d`) and then, through the NMOS latch, the outputs, until they have
fallen far enough for the PMOS latch to turn on; at ss, a common mode of half
the supply leaves the pair little overdrive, and at 0.8 of it, the decision
waits on the latch's regeneration. Either way, the outputs' capacitance sets the
time, and after layout the outputs' wiring is about as much as their load. On
sky130A, the sizes chosen before layout (a pair of two 2 µm multipliers, 0.3 µm
long) decided in 452 ps at worst before layout and in 888 ps after, with the
earlier picture (see below). Sweeps through layout found sizes that pass, with
the drawn picture and every pin over the cell's height (worst over the spec's 20
conditions, before / after layout):

| Input multipliers | NMOS latch | PMOS latch | Tail fingers | Decision time |
| -- | -- | -- | -- | -- |
| 2 | 1 µm | 1 µm | 2 of 4 µm | 452 / 888 ps (earlier picture) |
| 6 | 1 µm | 1 µm | 2 of 4 µm | 278 / 458 ps |
| 8 | 1 µm | 1 µm | 2 of 4 µm | 265 / 445 ps |
| 6 | 1.4 µm | 1 µm | 2 of 4 µm | 266 / 430 ps |
| 6 | 1.4 µm | 1.4 µm | 2 of 4 µm | 269 / 448 ps |
| 8 | 1.4 µm | 0.7 µm | 2 of 4 µm | 250 / 412 ps |
| 8 | 1.4 µm | 1 µm | 2 of 4 µm | 252 / 400 ps |
| 8 | 2 µm | 1 µm | 2 of 4 µm | 251 / 409 ps |
| 6 | 1.4 µm | 1 µm | 4 of 2 µm | 269 / 421 ps |
| 8 | 1.4 µm | 1 µm | 4 of 2 µm | 255 / 398 ps |

The last row is the block's: a pair four times as wide (eight multipliers of 2 ×
0.3 µm), a 1.4 µm NMOS latch, and the tail in four fingers of 2 µm, which make
its row, and so every pin's column, 2 µm shorter. A wider NMOS latch is no
faster before layout and loads the outputs more after; a PMOS latch narrower or
wider than 1 µm is slower after. The reset switches stay 1 µm wide: at 0.7 µm
they don't reset the nodes fully within the 1 ns reset phase after layout, and 4
of the 20 conditions decided wrongly (ss and fs, at -40 and 125 °C, with a
common mode of 0.8). On gf180mcuD the internal nodes' reset switches, M9 and
M10, are 0.7 µm wide, which reset them within its 2.5 ns reset phase (see "Dummy
switches"). The larger pair also halves the offset: its 3-sigma value at half
the supply is 10.6 mV before layout, against 20.2 mV with two multipliers. The
parameter files give the reasons for each size.

The larger pair has four times the input capacitance, which is on the DAC's top
plates. By AC analysis at tt, 27 °C and a common mode of half the supply, each
input is 41 fF with the clock high and 15 fF with it low before layout (44.0 and
18.5 fF after, with the input's 3.1 fF of wiring; 44.9 and 19.4 fF, with 4.0 fF,
when every pin spanned the cell's height), against 11 and 4 fF with two
multipliers. With the sky130A capacitor array of [cdac](../cdac) (669 fF after
layout, with 12.9 fF of its own on its top plate), 44 fF takes the DAC's gain
from 0.981 to 0.922 (0.920 with 45 fF): its steps lose another 6 % of their
size, beyond the 3 % that the array's spec allows for its own parasitic
capacitance (with two multipliers, about 2 %). The loss scales the sampled input
and the DAC's steps alike, so it shrinks the residues the comparator sees rather
than shifting them: 5 mV is still about a tenth of the 52 mV that an LSB
becomes. The spec doesn't limit the input capacitance, nor measure the kickback.

On gf180mcuD, the sizes chosen with an earlier layout pass with the drawn
picture: the worst decision takes 695 ps after layout (715 ps with every pin
over the cell's height), against the 1.5 ns limit, and the 3-sigma offset is
17.1 mV before layout and 17.4 mV after, of the same samples, each device's
values dealt by its identity (ledare/sim/mismatch.py). The spec holds the
one-sided 95 % bound of 30 samples' standard deviation, 1.28 times the estimate,
to the limit: 21.8 and 22.3 mV, within it. A wider NMOS latch would help at a
high common mode (see "Spec"): a 2 µm one rather than 1 µm has 26.3 rather than
45.2 mV at 0.8 of the supply and, before layout, decides in 480 rather than 526
ps at worst at ss and 125 °C, which a later change should try through layout.

## Dummy switches

The reset switches inject their channels' charge into the nodes that they reset
as the clock rises and turns them off, and the voltage check holds the
activities' transients to the junctions' figures: 0.1 V of forward bias for a
core PMOS on sky130A, SKY130's figure, and on gf180mcuD Ledare's rough estimate,
which was the same 0.1 V when the dummies were chosen and is 0.3 V since
2026-12-05. Without dummy switches the internal nodes' junctions were
forward-biased by 0.251 V on gf180mcuD and 0.363 V on sky130A before layout, and
the outputs' by 0.170 and 0.119 V. Each reset switch now has a dummy switch: a
PMOS with its drain and source on the switch's node, gated by `clkb`, the
clock's complement, a port of its own, each port naming the other
(`clock("clk", complement = port("clkb"))`,
`clock("clkb", complement = port("clk"))`), which takes the charge back as it
turns on. MD7 and MD8 are on the outputs, MD9 and MD10 on the internal nodes,
each a `dummy_switch` intent of the schematic, sized by `dummy_switch_size` from
its switch and the parameters' ratios (`output_dummy_switches`,
`internal_dummy_switches`):

- The outputs' dummies are half as wide as M7 and M8, the half of a switch's
  channel that its node takes; at a quarter, the outputs reached 0.111 V on
  gf180mcuD.
- The internal nodes' are wider than M9 and M10. As the tail falls, the input
  pair's channel forms and kicks its drains up too, and while the clock is low
  the internal nodes rise back to the supply, so that M3's or M4's gate, the
  winning output, gives up its channel's charge into that output. They are twice
  M9's and M10's width, two fingers as wide as theirs, 0.7 µm on gf180mcuD and 1
  µm on sky130A. On gf180mcuD they were 3/2, one finger 1.05 µm wide, while the
  internal nodes' columns stood beside the PMOS row, which two fingers made
  0.135 µm too long for them; since the columns step in to land within the row
  (see below), two fingers draw, and after layout put the winning output at
  0.0886 V and the internal nodes at 0.015 V, against 0.0905 and 0.017 V at 3/2,
  deciding as soon with 1.2 % more energy (1.72 against 1.70 pJ at worst; the
  four tracks 1.75 against 1.73 pJ). With them, MD9's and MD10's terminals, 0.7
  µm wide, hold one contact each, as M9's do, so `M1.d` and `M10.d` keep single
  cuts on both layouts, stated whole, as the double tail's `fn` and `fp` do; two
  cuts on their vias would make the cell 313.9 rather than 295.7 µm², and the
  four tracks' 322.8 µm², past the 321.25 µm² that the use allows.
- M9 and M10 have a size of their own (`internal_reset`): 0.7 µm on gf180mcuD,
  where at 1 µm the winning output reached 0.102 V and at 0.85 µm 0.100 V, and 1
  µm on sky130A, as M7 and M8. At 0.7 µm they still reset the internal nodes
  within the 2.5 ns reset phase: every decision of the spec is right after
  layout, and the alternating inputs catch a decision that depends on the one
  before.

Both ratios are required rather than unset for none, as decisions/schematics.md
allows where the block's own port is the complement ("A dummy switch is a device
of the schematic ..."): `clkb` is a port of the drawn schematic, the same in
every variant, which needs a gate to drive, and the pictures draw the dummies.

After layout, no junction of the three levels is forward-biased past its figure
when the voltage check simulates the extraction, as it does since 2026-12: the
worst is 0.149 V of 0.3 V on gf180mcuD, and 0.0984 V of 0.1 V on sky130A. On the
four tracks the worst is 0.160 V on gf180mcuD, and on sky130A 0.112 V, of the
outputs at fs, 90 °C and 1.949 V, which `strongarm_exceptions.txtpb` lists, with
the overshoots. In the spec's own simulations after layout, when the dummies
were sized, the worst was 0.0886 V on gf180mcuD (`outn`, at MD7 and M5, at ss,
125 °C and 1.1 of the supply) and 0.0901 V on sky130A (`outn`, at fs, 90 °C and
1.949 V), in both layouts (before layout, with gf180mcuD's reset switches in one
finger, 0.091 and 0.090 V).

`clkb` has to come with the clock. The requirements give how late it may be at
either edge, `clkb_delay_period_fraction`, half a hundredth of a period, a
quarter of a clock edge (25 ps on gf180mcuD, 10 ps on sky130A), which the clock
generator that makes both phases has to meet; the spec's `test_late_clkb`
decides ±5 mV with `clkb` that late at both edges, over the corners, both
temperatures and both common modes, and passes before and after layout. The
voltage check runs `clkb` on time: with `clkb` late at both edges, the internal
nodes' junctions are forward-biased before layout on sky130A by 0.075 V at 0.5 %
of a period and 0.158 V at 1 %, and on gf180mcuD by 0.046 and 0.103 V; the
decisions stay correct at 1 %.

In the layout each dummy shares its switch's node's diffusion, stepped where
their widths differ (`~`; layout.md, "Rows"). The PMOS row follows the output
reset switches' fingers (the PMOS row's pattern in `strongarm.stk`, by
`p().reset`'s fingers): on sky130A, in one finger each,

```text
MD9 ~ M9 ~ M7 ~ MD7 ~ M5 | M6 ~ MD8 ~ M8 ~ M10 ~ MD10
```

and on gf180mcuD, in two,

```text
MD9 ~ M9 ~ M7 ~ MD7 ~ M5 ~ M7 | M8 ~ M6 ~ MD8 ~ M8 ~ M10 ~ MD10
```

MD9 stands at M9's outer end, on the internal node, and MD7 between M7 (its
first finger, on gf180mcuD) and M5, whose drains share the output's diffusion
through it. With M7 in one finger of 1 µm, MD7 is 0.5 µm wide between it and M5,
narrower than both: a U of diffusion, which GF180MCU's SH.6 guideline advises
against and the DRC package's gf180mcuD guideline deck finds. So on gf180mcuD M7
and M8 are two fingers of 0.5 µm, whose dummies, half as wide, are one finger as
wide, and no group of the row is narrower than both its neighbours: the deck
finds no SH.3, SH.6 or SH.7 shape in either gf180mcuD layout (their sign-off
tables). A shallow U remains: M7's first finger and MD7, one width, make a run
of 0.5 µm diffusion 1.3 µm long, narrower than M9's 0.7 µm on one side and M5's
2 µm on the other, its walls 0.2 µm deep on M9's side and 1.5 µm on M5's, and
M8's and MD8's its mirror image, which the deck's SH.6 leaves out, as it reads a
U only where both walls are at least as long as its mouth. The U-shaped
diffusion's sign-off check reads every U (decisions/signoff.md, "Every U of a
block's own diffusion and taps ..."), finds these two, `M7+MD7` and `M8+MD8`,
and the block declines them: the two fingers removed the deep U, and taking out
the shallow one, as below, leaves the spec unable to run after layout. M9 and
M10 at 0.5 µm, one width with the run, leave no U: measured through each
layout's sweep on gf180mcuD, the cell keeps its size (303 µm², the four tracks'
312 µm²), DRC, LVS, the matching and the symmetry are as at 0.7 µm, the sign-off
checks find two shortfalls fewer, and before layout the decisions take 585
rather than 586 ps and 925 rather than 960 fJ, but after layout the threshold
scan is nonmonotonic, a negative decision at a larger input than a positive one,
which the bench refuses, so that the spec's preparation after layout fails, and
every test after layout with it, in both layouts; the sweep doesn't show why. So
M9 and M10 stay 0.7 µm; sky130A's are a size of their own, its parameters'
`internal_reset`. Both ends of two fingers are on one net, so M7 can't stand
between M9 on `vdd` and its dummy on the output, as one finger does: its second
finger shares M5's source at the axis, its drain facing the other output's, and
each output has three regions of diffusion rather than two. That row reaches
5.45 µm from the axis, past the pair's outermost drains at 5.10 µm, so the
internal nodes' columns A and B step in, in the gates' channel, to land on the
row's tracks of those nodes, between their contacts. The other arrangements, one
half from its outer end, and how far each reaches on gf180mcuD:

| Row | Reaches | Not chosen, as |
| -- | -- | -- |
| `MD9 ~ M9 ~ M7 ~ MD7 ~ M5` |  | `place_rows` refuses it: two fingers' ends are on one net |
| `MD9 ~ M9 ~ M7 ~ MD7 ~ M7 ~ M5` | 5.43 µm | M5's 2 µm drain stands at the axis, where the chosen row has M7's 0.5 µm |
| `MD9 ~ M9 ~ M5 ~ M7 ~ MD7` | 5.43 µm | each output three regions too, M5 moved beside M9 where the chosen row keeps the one-finger row's order; with the internal dummies at 3/2, M9 stood narrower than both its neighbours |
| `MD9 ~ M9 ~ M5 ~ MD7 ~ M7` | 5.43 µm | the same |
| `MD9 ~ M9 / MD7 ~ M7 ~ M5` | 5.75 µm | it shares `vdd` at the axis, but has a `vdd` region of its own, and is the longest |
| `MD9 ~ M9 / M7 ~ MD7 ~ M5 ~ M7` |  | it would end the 0.5 µm run at a gap rather than beside M9, which leaves no notch, but with the internal dummies twice M9's width the row reaches past where the internal node's column steps in, and doesn't draw |

sky130A's M7 and M8 stay in one finger, so its MD7 and MD8 draw two Us, which no
sky130A deck checks, nor the sign-off check, as sky130A answers the U-shaped
diffusion unchecked. In two fingers, after layout, a decision followed the one
before at fs, 125 °C and a common mode of 0.8 of the supply: after a positive
decision every input from -1.0 to +0.5 mV decided positive, and after a negative
one every input from -2.25 to -0.75 mV negative, though both outputs reset to
1.799 of 1.800 V, so the threshold scan found no transition and the spec after
layout couldn't plan. The schematic decided cleanly there, in one finger or two
(the threshold +0.025 mV), and so did the one-finger layout, under the picture
before and the picture now (-0.175 mV). Every two-finger layout tried had the
memory: the row above, M7's fingers side by side with MD7 at the axis, and a `/`
with `vdd` shared at the axis, under the picture before, and the row above with
the clock's spacing from the outputs put back (see The clock and the outputs).
Their extracted PMOS junctions are mirror images. What gives the layout the
memory isn't known; until it is, sky130A keeps one finger.

The matching check counts the PMOS latch's fingers as at their diffusion's end,
as the dummies beside them, and on gf180mcuD M7's second fingers, are narrower
(`strongarm_exceptions.txtpb`).

`clkb` rises on two columns at the PMOS row's ends (K and L), mirror images,
each over the `vdd` rail to the top edge as a pin of its own, which a parent
joins (the DAC comparator joins both), and joins the dummies' gates on a track
below the clock's in the gates' channel, where it stands between the clock's
track and the outputs' gate accesses. Neither clock is kept from the outputs
beyond the rules' spacing (see The clock and the outputs): `clkb`'s edges are
the clock's turned over, so that what it couples into each output takes back
some of the clock's, and its track's spacing made the gates' channel 0.65 µm
taller on gf180mcuD (0.3 µm on sky130A), the four tracks' cell 325.4 µm², past
the 321.25 µm² that the use allows. On gf180mcuD, MD7's and MD8's gate vias on
its track keep one cut: they stand between the outputs' gate accesses on m1 and
the outputs' tracks on m2, where two cuts about a gate don't fit either way (the
parameters name the two vias).

After layout:

|  | gf180mcuD | four tracks | sky130A | four tracks |
| -- | -- | -- | -- | -- |
| Cell | 15.38 × 19.225 µm, 295.7 µm² | 15.38 × 19.785 µm, 304.3 µm² | 11.34 × 15.645 µm, 177.4 µm² | 11.34 × 15.455 µm, 175.3 µm² |
| Without the dummies (main) | 295.1 µm² | 303.8 µm² | 170.4 µm² | 168.4 µm² |
| Worst decision | 776.3 ps (691.6) | 800.8 ps | 425.2 ps (374.8) | 446.8 ps (384.3) |
| Energy per decision, worst | 1.723 pJ (1.509) | 1.747 pJ | 0.457 pJ (0.405) | 0.459 pJ |
| Clock to each output | 560.9 aF (562.8) | 595.6 aF (596.5) | 600.8 aF (654.6) | 613.5 aF (664.3) |
| `clkb` to each output | 338.5 aF | 338.8 aF | 310.7 aF | 313.2 aF |
| Threshold without mismatch | 0.10 to 0.55 mV | -0.05 to 0.025 mV | -0.40 to 0.075 mV | -0.15 to 0.35 mV |
| Threshold's half-width, worst | 12.5 µV | 12.5 µV | 112.5 µV (75) | 137.5 µV (87.5) |
| 3-sigma offset, its 95 % bound | 23.7 mV (22.6) | not simulated | 16.5 mV | not simulated |

The dummies add their gates and diffusion to the nodes they reset, and during
the evaluation, when `clkb` is low, their channels too, so each decision takes
12 to 16 % longer and 13 to 14 % more energy; every requirement holds. The cells
are within 0.6 µm² of main's on gf180mcuD, as the gap stated for the clock's
coupling went (see The rows' gaps), and 7 µm² larger on sky130A. The clock
couples about as much into each output on gf180mcuD as without the dummies, and
8 % less on sky130A: `clkb`'s track takes part of the field, as the spacing from
the outputs and the stated gap went (see The clock and the outputs). Near
metastability the slower latch leaves more of the threshold scan's cycles
unresolved, which widens its bracket: on the four tracks to 137.5 µV at ss, -40
°C and half the supply, past the 125 µV that the spec's guard on the
measurement's quality allowed, which the user raised to 150 µV
(`strongarm.spec`); lighter internal dummies, 3/2 rather than twice M9's and
M10's width on sky130A, widened it to 150 µV and decided no sooner (428 and 450
ps).

At the former 2 ns period, once each extracted finger's mobility on sky130A took
its diffusion's stress (third_party/ngspice/README.md, "Patches"), the bracket
after layout was 137.5 µV half-wide at worst on three levels, from 87.5 µV, and
219 µV on the four tracks, from 134 µV, past the guard's 150 µV, which the
variant then listed after layout on sky130A; the decisions took 3.3 and 5.0 %
longer. That listing is now removed after normal qualification at the 3 ns
requirements (see above). With a dummy at each row's end, or two, measured
through the variant's sweep by lengthening the end fingers' diffusion as they
would, the four tracks' bracket was 103 and 84 µV half-wide, but drawn, the
pictures leave the dummies' gates of three rows unjoined, the PMOS row's on
`vdd` and the latch's and the input pair's on `vss`, and the rows, 1.01 µm
wider, would stand the cell at about 191 of its 193.8 µm² before anything joins
them.

The bench integrates its transients by the trapezoidal rule, as before. With the
dummies, `clk` and `clkb` switch at once, ideally, on both sides of a node, and
the rule rings there before layout, where nothing damps the edges: on sky130A
`clkb`'s source's current alternates by about ±95 µA from one time step to the
next through the evaluation. A decision's energy counts the charge that the
clocks' sources drive in over each time step, in which the ringing cancels
([decisions/specs.md](../../docs/internal/decisions/specs.md#measurement-types),
"The charge that a source drives into a circuit is counted by the time step,
..."). Until 23 December 2026 it counted the samples of their currents that were
more than 0, and half of the ringing's amplitude with them:

| Energy per decision, worst | gf180mcuD | sky130A |
| -- | -- | -- |
| Before layout, by the samples | 1.296 pJ | 0.491 pJ |
| Before layout, by the time step | 1.290 pJ | 0.381 pJ |
| Before layout, by the time step, gear | 1.288 pJ | 0.380 pJ |
| Before layout, by the time step, either method at 4000 steps a period | 1.290 pJ | 0.381 pJ |
| After layout, by the samples | 1.787 pJ | 0.497 pJ |
| After layout, by the time step | 1.778 pJ | 0.496 pJ |
| After layout, by the time step, gear | 1.777 pJ | 0.496 pJ |

After layout the wiring's resistance damps the ringing, and the samples read the
worst energy 0.1 % high on sky130A and 0.5 % on gf180mcuD. The other energies in
this README were read by them too.

Magic extracted a transistor whose drain and source are on one net differently
in the layout's two halves, one side's node and diffusion for another's, which
made the symmetry test fail and gave the extracted netlist a systematic offset
of up to 7.1 mV on gf180mcuD that the layout doesn't have; commit c52e2bd44
patches it (decisions/signoff.md, "A transistor with its source and drain on one
net keeps a node on each side, ..." and "... has each side's diffusion").

## Layout

The default layout is drawn from its stick diagram
([The stick diagram](#the-stick-diagram), below), which passes the unchanged
spec on both PDKs, as the routing picture that it was ported from did
([The picture's layout](#the-pictures-layout), the record of the picture's
measurements). Until the picture passed, the rows engine drew the layout, and
this section and those after it, up to The picture's layout, are about the
rows-engine layout, which stayed as the alternative until it was removed, as the
blocks are to exercise Ledare's API with one layout each and the rows engine's
routing was to give way to pictures: it drew the quad, the pair kept clear, and
the pins and the outputs' crossing that the parameters chose, by fields that
went with it, as the picture draws its own: the plain pair, pins at the edges a
parent joins, and the outputs crossing on three levels. Its measurements stay
below as the record of what those choices cost; the numerical refinement of its
extraction (see "Systematic offset and numerical refinement") went with it.

The picture that analog layout principles ask for (Hastings, *The Art of Analog
Layout*) would be:

```text
tap vdd
M9 M7 M5 | M6 M8 M10
M3       | M4
tap vss
M1 M2    | M1 M2
M2 M1    | M2 M1
M0       | M0
tap vss
```

- The input pair, whose mismatch is the offset, a cross-coupled quad: M1 and M2
  each a quarter in each of four places, so that their centroids are the same
  and a gradient across the die in either direction changes both alike; with
  dummy fingers at the ends of its rows, so that every finger has the same
  surroundings.
- The NMOS latch right above the pair, whose drains are its sources, and the
  PMOS latch and the reset switches in one row above it, sharing the outputs'
  drain diffusion: the outputs, which every decision has to charge, as short as
  can be, and apart from each other and from the inputs. The tail below the
  pair, next to the ground's tap.
- The second `tap vss` row because sky130A holds the NMOS latch within 6 µm of a
  tap (and Magic's LU.2 within 15 µm), which the two rows of the quad put 15.07
  µm from the bottom one (see "The tap row between the latch and the pair").
- The inputs' pins at the bottom edge, towards the DAC, the outputs' at the top,
  towards the SAR logic, and the clock away from the inputs.

The rows engine drew that picture, but at the final sizes, with every pin over
the cell's height, it decided in 880 ps at worst on sky130A and failed at 5 of
the 20 conditions (with the pins at the edges that the parameter files chose,
588 ps, too slow at 1: see "The quad, crossing next to it"). Crossing the quad's
nets is what costs: the inputs and the internal nodes have terminals on both
sides of the axis there, and each pair crosses on four tracks of its own in the
channel above the top row, twelve tracks above the PMOS, which their columns
reach from the quad over the whole cell; the cell is 14.6 × 26.7 µm, and each
output has 8.7 fF of wiring (2.7 fF of it to the other), each internal node 11.6
fF. The picture can't say the rest either: dummies, which nets to keep apart
(see the findings below); the pins at an edge, the schematic and the plan later
said (see "Pins"), and where the quad's pairs cross, the rows' items (see "The
quad, crossing next to it", which the parameters offered). The picture drawn
bends it to a plain mirrored pair:

```text
tap vdd
M9 M7 M5 | M6 M8 M10
M3       | M4
M1       | M2
M0       | M0
tap vss
```

Pictures tried at the final sizes on sky130A, with every pin over the cell's
height (worst decision time over the 20 conditions after layout; the outputs'
and an internal node's wiring capacitance, and the part of the outputs' between
them):

| Picture | Size | Decision time | Each output | Between outputs | `M1.d` |
| -- | -- | -- | -- | -- | -- |
| Drawn | 12.0 × 15.7 µm | 398 ps | 4.78 fF | 1.37 fF | 4.42 fF |
| Earlier: `M7 M5 \| M6 M8` over `M9 \| M10`, the rest as drawn | 10.8 × 18.8 µm | 449 ps | 6.11 fF | 2.05 fF | 4.62 fF |
| `M3 M1 \| M2 M4` over `M0 \| M0` | 11.8 × 13.5 µm | 413 ps | 6.63 fF | 0.81 fF | 4.16 fF |
| `M3 M1 M0 \| M0 M2 M4`: the NMOS in one row, the latch outermost | 14.6 × 9.9 µm | 413 ps | 6.19 fF | 0.70 fF | 5.06 fF |
| `M0 M1 M3 \| M4 M2 M0`: the NMOS in one row, the latch nearest the axis | 14.0 × 9.9 µm | 383 ps | 4.14 fF | 1.34 fF | 4.68 fF |
| `M1 M2 \| M1 M2`: the pair interdigitated in one row | 15.8 × 20.3 µm | 569 ps, too slow at 1 of the 20 conditions | 7.09 fF | 2.09 fF | 9.30 fF |
| The quad above | 14.6 × 26.7 µm | 880 ps, too slow at 5 of the 20 conditions | 8.71 fF | 2.65 fF | 11.56 fF |

All of them pass DRC, LVS and the symmetry test, and all but the last two pass
the spec after layout. The drawn picture differs from the earlier one only in
the internal nodes' reset switches, which had a row of their own between the
PMOS latch and the NMOS latch, so that the outputs' columns ran over three rows
rather than two. On gf180mcuD the change takes the outputs' wiring from 5.32 to
4.26 fF (2.03 to 1.37 fF between them) and the worst decision from 765 to 715
ps.

The NMOS in one row with the latch nearest the axis, `M0 M1 M3 | M4 M2 M0`, does
better than the drawn picture by everything the spec measures but its gradient
test. On sky130A it decides in 383 ps rather than 398 ps, its 3-sigma offset is
10.6 mV before layout and 9.3 mV after (8.2 mV for the drawn picture, within
what 30 samples tell apart), its offset without mismatch after layout is within
0.05 mV of zero at common modes of 0.5 and 0.8 (0.05 and 0.25 mV for the drawn
picture), and it is 139 µm² rather than 188 µm². On gf180mcuD it decides in 704
ps rather than 715 ps, in 18.6 × 13.1 µm (244 µm² rather than 257 µm²), and
passes DRC, LVS and the symmetry test there too. The outputs' drains are next to
the axis in both latch rows, so their wiring is short; M0 shares the tail's
diffusion with the pair, so the tail has 7.0 Ω rather than 32 Ω; and the inputs'
pins are far from the outputs' (0.04 fF between `inp` and `outn` rather than
0.30 fF). What it costs: the pair's halves are 7.1 µm apart, centroid to
centroid, rather than 4.6 µm, so that a gradient across the axis makes 1.5 times
the offset, which the spec's gradient test would see, though at about 1.5 times
the drawn pair's 4.71 µm it would still be a fortieth of the 300 µm limit (not
measured for this picture; see "Gradients"); and, which the spec doesn't see,
the clock's gates (M0) are beside the inputs' (0.34 fF from `clk` to each input
rather than 0.06 fF, alike on both). The block keeps the drawn picture, which
its sizes were chosen with and which the critique and the findings below
measure; drawing this one is left to a later change, which should sweep the
sizes again with it: with a 2 µm NMOS latch it decides in 378 ps, and with 2 µm
fingers throughout (finding 4) in 363 ps.

### Pins

In a SAR ADC, the capacitor DAC below the comparator joins its inputs at the
cell's bottom edge, and the SAR logic above it its outputs and its clock at the
top, which the layout's physical interface declares on the ports
(`reaches(port("inp"), to = "bottom")`, `reaches(port("outp"), to = "top")`, and
so on). The rows engine drew every pin over the cell's height, so that a parent
could join it anywhere; three parameters chose otherwise: how far the outputs'
pins reach (`outputs_reach`: `FULL`, or `TOP`, from the NMOS latch's drains, in
the channel between the pair and the NMOS latch, up to the top edge), how far
the inputs' (`inputs_reach`: `FULL`, or `BOTTOM`, from the pair's gates down to
the bottom edge), and whether each output, as it crosses the axis, has a pin on
one of its two columns or on both (`outputs_pins`: `ONE` or `BOTH`). A sweep
compared them: the worst decision over the spec's 20 conditions after layout,
and each net's capacitance summed from the extracted netlist, as the critique
and the findings below sum it (every capacitor on any node of the net's resistor
network, its terminals' included): an output's and an input's own, the mean of
the net's and its mirror image's, which are within 0.01 fF; between the outputs;
and between `inn` and `outp`. All pass DRC, LVS and the symmetry test.

On sky130A:

| Pins | Size | Decision time | Each output | Between outputs | Each input | `inn` to `outp` |
| -- | -- | -- | -- | -- | -- | -- |
| Over the cell's height, as before | 12.0 × 15.7 µm | 398 ps | 4.78 fF | 1.37 fF | 4.01 fF | 0.303 fF |
| Both of each output's columns, over the height | 12.0 × 15.7 µm | 504 ps, too slow at 1 of the 20 conditions | 6.32 fF | 2.53 fF | 4.12 fF | 0.046 fF |
| The outputs' to the top | 12.0 × 15.7 µm | 386 ps | 3.85 fF | 1.37 fF | 3.97 fF | 0.078 fF |
| The outputs' to the top, both columns | 12.0 × 15.7 µm | 388 ps | 3.92 fF | 1.42 fF | 3.98 fF | 0.068 fF |
| The inputs' to the bottom | 9.9 × 15.7 µm | 398 ps | 4.79 fF | 1.37 fF | 3.12 fF | 0.165 fF |
| The outputs' to the top and the inputs' to the bottom (adopted) | 9.9 × 15.7 µm | 386 ps | 3.86 fF | 1.37 fF | 3.11 fF | 0.010 fF |
| The same, both of each output's columns | 9.9 × 15.7 µm | 388 ps | 3.93 fF | 1.42 fF | 3.11 fF | 0.010 fF |

On gf180mcuD, where the cell is 13.5 × 19.1 µm in each:

| Pins | Decision time | Each output | Between outputs | Each input | `inn` to `outp` |
| -- | -- | -- | -- | -- | -- |
| Over the cell's height, as before | 715 ps | 4.26 fF | 1.37 fF | 3.60 fF | 0.049 fF |
| Both of each output's columns, over the height | 788 ps | 5.56 fF | 2.54 fF | 3.63 fF | 0.022 fF |
| The outputs' to the top | 694 ps | 3.51 fF | 1.36 fF | 3.60 fF | 0.016 fF |
| The outputs' to the top, both columns | 697 ps | 3.58 fF | 1.43 fF | 3.60 fF | 0.007 fF |
| The inputs' to the bottom | 716 ps | 4.33 fF | 1.37 fF | 2.49 fF | 0.024 fF |
| The outputs' to the top and the inputs' to the bottom (adopted) | 695 ps | 3.57 fF | 1.36 fF | 2.48 fF | 0.005 fF |
| The same, both of each output's columns | 699 ps | 3.64 fF | 1.43 fF | 2.48 fF | 0.005 fF |

The outputs' pins reaching the top take a fifth of each output's capacitance,
0.93 fF (19 %) on sky130A and 0.75 fF (18 %) on gf180mcuD, the stretches below
the rows that use them (finding 2), and 12 ps (3.0 %) and 21 ps (2.9 %) off the
worst decision. The clock's column, between the outputs' pins on the axis
(finding 6), then runs beside them only above the NMOS latch's drains: it
couples 0.79 rather than 1.20 fF to each output on sky130A, and 0.59 rather than
0.88 fF on gf180mcuD. The inputs' pins reaching the bottom take 0.89 fF (22 %)
and 1.11 fF (31 %) off each input, which is on the DAC's top plates, and with
the outputs' pins reaching the top, the stretches where an input's pin passed an
output's: `inn` and `outp` couple 0.010 rather than 0.303 fF on sky130A, and
0.005 rather than 0.049 fF on gf180mcuD, one path of the outputs' kickback to
the DAC, which the spec doesn't measure. The inputs' shorter pins free their x
above the pair's gates, which the columns of the internal nodes (`M1.d` and
`M10.d`), placed after them, can then take: the rows' description
(`layout.describe()`) put the internal nodes' columns at ±2.085 rather than
±3.345 µm on sky130A, above the inputs' pins at ±2.32 µm, and the tail's, vss's
and vdd's columns, placed after the internal nodes', each 1.26 µm nearer the
axis, so the cell is 9.9 rather than 12.0 µm wide (155 rather than 188 µm²). On
gf180mcuD the pair's row sets the width either way; the description put the
internal nodes' columns further out, at ±3.04 rather than ±2.48 µm, above the
inputs' pins at ±3.06 µm, and vdd's columns, placed after them, at ±2.24 rather
than ±3.92 µm, 0.24 µm nearer the axis than the internal nodes' were, beside the
outputs' above the pair (vss's take vdd's old x, ±3.92 rather than ±4.48 µm).
That gives each output 0.31 fF more to vdd (0.94 rather than 0.63 fF), so that
the outputs have 3.57 rather than 3.51 fF with the inputs' pins reaching the
bottom too, for 1 ps.

Both columns of each output as pins, as before one pin per crossing net (the
rows engine's decision "A net that crosses the axis has one pin", deleted with
it in commit 6e86266a7), cost the most over the cell's height: each output's
second pin runs beside the other output's first one over the whole cell, so the
outputs couple 2.53 rather than 1.37 fF on sky130A, and the worst decision takes
504 ps, too slow at one of the 20 conditions (ss, -40 °C, a common mode of 0.8
of the supply); 788 ps on gf180mcuD. Reaching the top, the second pins add 0.06
to 0.07 fF to each output, and 2 to 4 ps. What they buy is the resistance from
each side's terminals to a pin: with one pin, one side reaches it through the
crossing, where the two outputs join their columns on different tracks, so that
on gf180mcuD the outputs' resistances from the latch's gates to the pin differ
by 0.78 ohms, 0.39 of the symmetry test's tolerance, and with both pins by 0.01
of it; on sky130A by 0.03 and 0.00 of it. The symmetry test passes either way,
and the spec doesn't see the difference. Its worst parasitics stay the outputs'
capacitances to vdd and vss, which the crossing makes differ: 0.42 to 0.44 of
the tolerance on sky130A and 0.47 to 0.49 on gf180mcuD, in every variant.

The parameter files adopted the outputs' pins reaching the top and the inputs'
the bottom, with one pin per output, as the picture's pins reach now. The
clock's pin spanned the cell, as its column ran from the tail's gates to the
PMOS row's anyway.

Each supply's pin is its tap rail, `vdd`'s at the top and `vss`'s at the bottom,
one pin from the cell's left edge to its right, as the diagram exports each rail
to both edges (`to = ["left", "right"]`, `pin = True`): a parent's rows read it
as a rail and continue it at its width, as the DAC comparator takes the rails on
to its own edges (decisions/routing.md, "A tap rail's `pin = True` with both
edges in its `to` is one pin ..."). Before, each rail's pins were its two pieces
to the edges, which a parent read as terminals; the cell's metal is the same.

### Two-track crossing experiment

The rows-engine layout offered `outputs_crossing: FOUR_TRACKS` or `TWO_TRACKS`,
the plan's enum, with four tracks when the field was unset. Two tracks put each
output on one straight `m2` track above the channel's other tracks and need no
room for steps beside the axis. They save wiring but give the outputs different
surroundings. The original experiment below used unrestricted parasitic symmetry
and kept four tracks in both parameter files. The subsequent
[contract and adoption](#electrical-contract-and-crossing-choice) retained the
checker's tolerances and chose two tracks on GF180.

The sweep files `experiments/two_track_<pdk>.txtpb` compared just that choice,
keeping device sizes, crossing channel, pin sides, pin reach and the input
pair's columns unchanged. They ran with the rows-engine layout (`--layout=`
after the sweep file), and went with it, as did the `outputs_crossing` field.

Both choices pass DRC, LVS and every existing spec expectation on gf180mcuD,
before and after layout, with the same matching shortfalls and the same three
unchecked wiring-drop rules. The extracted results:

| gf180mcuD | Four tracks | Two tracks |
| -- | -- | -- |
| Cell | 13.46 × 19.10 µm, 257.09 µm² | 13.46 × 17.88 µm, 240.66 µm² |
| Worst decision | 695.3 ps | 653.2 ps |
| Greatest energy per decision | 1.508 pJ | 1.468 pJ |
| Wiring capacitance, `outn` / `outp` | 3.576 / 3.570 fF | 2.955 / 2.985 fF |
| Between the outputs | 1.364 fF | 0.923 fF |
| Parasitics beyond the symmetry tolerance | none of 120 | 2 of 120 |

Two tracks decide 6.1 % sooner in 6.4 % less area. The two failures are the
outputs' capacitances to `vdd` (0.70324 / 0.66741 fF) and to `vss` (0.45020 /
0.52759 fF). No resistance comparison fails. The 30-sample 3-sigma offsets are
16.30 and 16.00 mV, and the means 0.746 and 1.017 mV; these are small Monte
Carlo populations, not measurements of the systematic offset alone.

On sky130A both choices also pass DRC, LVS and every existing spec expectation,
with the same matching shortfalls and unchecked drops:

| sky130A | Four tracks | Two tracks |
| -- | -- | -- |
| Cell | 9.89 × 15.655 µm, 154.83 µm² | 9.89 × 15.195 µm, 150.28 µm² |
| Worst decision | 385.6 ps | 388.8 ps |
| Greatest energy per decision | 0.4034 pJ | 0.4108 pJ |
| Wiring capacitance, `outn` / `outp` | 3.867 / 3.861 fF | 3.199 / 3.201 fF |
| Between the outputs | 1.368 fF | 1.425 fF |
| Clock's wiring capacitance | 4.067 fF | 6.938 fF |
| Parasitics beyond the symmetry tolerance | none of 189 | 2 of 189 |

Here two tracks save 2.9 % of the area but decide 0.8 % later and take 1.8 %
more energy. The input sizes and the plan's other choices are the same, but the
library's legal column placement follows the style: the outputs' pins move from
±0.675 to ±0.315 µm, too close for the clock's column to stay on the axis. The
clock then stands as two columns at ±3.15 µm and takes a track of its own below
the input pair, so the cell loses only one track pitch of height, not two. Its
wiring grows while the outputs' falls, and the outputs' mutual coupling grows
even with fewer crossing tracks. On gf180mcuD the clock stays on the axis. Fewer
crossing tracks do not guarantee a faster block.

The sky130A failures are again to `vdd` (0.56565 / 0.50246 fF) and `vss`
(0.42925 / 0.48366 fF), with no resistance failure. Its 30-sample 3-sigma
offsets are 8.25 and 11.26 mV, and the means 67.8 and 203.4 µV; these samples do
not isolate a systematic effect.

The retained characterization tool measures the decision threshold without
mismatch at all five corners, -40, 27 and 125 °C, and common modes of 0.5 and
0.8 of the supply: 30 conditions per layout. It first locates the transition in
a -10 to +10 mV ramp (41 decisions), then measures a 1.5 mV ramp around it at 25
µV intervals, after a warm-up decision, with a ±12.5 µV bracket when adjacent
cycles resolve. This is input resolution, not a bound on numerical simulation
error. A cycle that has not resolved is skipped; a wider gap between the last
negative and first positive decision widens the reported bracket accordingly. On
gf180mcuD, the greatest absolute offset is 337.5 / 1037.5 µV at the two common
modes with four tracks (both at fs, 125 °C), and 62.5 / 337.5 µV with two (sf
and ss, 125 °C). Every condition has a resolved transition.

The smaller offset is a cancellation, not evidence that the two-track layout is
more symmetric. Its clock coupling differs by 10.89 aF (0.58509 / 0.57420 fF),
against 6.07 aF with four tracks (0.58594 / 0.57987 fF), both within the current
tolerance. A counterfactual simulation keeps each group's distribution over the
extracted resistor nodes but rescales its capacitors so the totals to the two
outputs agree. These are edits to a verified extract for diagnosis, not extra
physical layouts. At tt, 27 °C:

| gf180mcuD: systematic offset, at common mode 0.5 / 0.8 | Four tracks | Two tracks |
| -- | -- | -- |
| Extracted layout | +262.5 / +887.5 µV | +37.5 / +237.5 µV |
| Equal clock coupling only | +12.5 / -12.5 µV | -437.5 / -1362.5 µV |
| Equal coupling to each supply only | +262.5 / +862.5 µV | +462.5 / +1612.5 µV |
| Equal clock and supply coupling | -12.5 / -12.5 µV | -12.5 / -12.5 µV |

On sky130A, the greatest absolute threshold midpoint is 87.5 / 487.5 µV at
common modes of 0.5 / 0.8 with four tracks, and 162.5 / 862.5 µV with two. Near
metastability some decisions have not resolved in the normal clock period,
widening the half-bracket to as much as 87.5 µV with four tracks and 100 µV with
two. A conservative summary includes each measurement's own half-bracket, taking
the greatest of `abs(midpoint) + half_bracket` over the 15 conditions at each
common mode:

| sky130A: greatest bracket magnitude | Four tracks | Two tracks |
| -- | -- | -- |
| Common mode 0.5 | 125 µV | 175 µV |
| Common mode 0.8 | 500 µV | 875 µV |

Every condition brackets a transition. The same diagnostic edits at tt, 27 °C
give:

| sky130A: systematic offset, at common mode 0.5 / 0.8 | Four tracks | Two tracks |
| -- | -- | -- |
| Extracted layout | +62.5 / +312.5 µV | -112.5 / -812.5 µV |
| Equal clock coupling only | +12.5 / +37.5 µV | +12.5 / +137.5 µV |
| Equal coupling to each supply only | +37.5 / +287.5 µV | -137.5 / -962.5 µV |
| Equal clock and supply coupling | -12.5 / -12.5 µV | -12.5 / -12.5 µV |

The clock's signed coupling difference reverses, from +3.75 aF with four tracks
to -10.94 aF with two. It remains within the framework's capacitance tolerance
while its offset effect grows. These nominal diagnostic brackets have the
nominal ±12.5 µV resolution.

Thus the larger load imbalance partly cancels the clock's contribution. The
extracted difference and its circuit consequence must be reported separately; a
universal "strict" or "relaxed" percentage would not rank these layouts by their
offset. The experiment introduces no `NetSymmetry` intent and leaves the
symmetric and mirrored part relationships unchanged. The explicit intents
introduced in commit 19655312d now express the contract below, retaining the
other comparisons and keeping behavioral limits in the ordinary Spec.

### Electrical contract and crossing choice

The plain pair retained its characterized clock routing through explicit Plan
choices: its column-placement order, the input-channel track order, and the
PDK-specific output-channel track order. These choices preserved the nominal
layouts under the framework's sensitive/unclassified/aggressor default priority.
Reusing that default changed the clock/load cancellation and failed the retained
GF180 numerical-refinement checks. The override used ordinary `with_columns` and
`with_tracks` edits; the electrical contract, crossing-style choices and
numerical limits remained unchanged. Size variants underwent normal validation
and golden checks.

StrongARM keeps its seven structural `symmetric` pairs and every matching group
requirement. Its electrical contract applies to both PDKs and every layout
variant, independently of how the outputs cross:

```python
parasitic_symmetry(exclude_capacitances = [(net("outp"), net("vdd")), (net("outp"), net("vss"))])
```

This retains all resistance and capacitance comparisons except two: `outp`–`vdd`
against `outn`–`vdd`, and `outp`–`vss` against `outn`–`vss`. Each named pair
identifies its comparison with its mirror image; the output-to-output capacitor
is its own mirror image. New nets, including extraction-only substrate nodes,
remain covered without listing them. The small block regression checks the named
exceptions and several retained couplings, while framework tests cover
canonicalization, validation, additive composition, resistance and independent
group checks.

The input pair's independent `EqualCouplingPerUnit` and the input and latch
groups' `WiringDropMatch` requirements remain. Exclusions refine only this
declaration; another declaration requiring the same comparison would still
enforce it. The three wiring-drop rules remain reported unchecked because this
clocked circuit has no declared DC operating point.

Unequal output loads are accepted as a circuit trade-off: the extracted Spec
measures their effect on decisions, delay, energy, random and gradient offset,
and the deterministic threshold. No new capacitance tolerance is fitted to the
measured differences. The existing ±1.5 mV threshold endpoint and 150 µV
half-width guards remain provisional regression limits; the history and
application limitations below still apply. The extracted netlists and the
original capacitance measurements above retain the imbalances explicitly.

Rerunning both retained sweeps under this contract gives passing DRC, LVS, every
retained mirror comparison, and every schematic and extracted Spec condition for
all four PDK/style combinations. GF180 has 118 mirror comparisons instead of
120, SKY130 187 instead of 189; the ten/nine known geometric matching shortfalls
and three unchecked wiring drops are unchanged.

The gf180mcuD parameter file adopted `TWO_TRACKS`: area fell from 257.09 to
240.66 µm², worst decision time from 695.3 to 653.2 ps, greatest energy from
1.508 to 1.468 pJ, and the largest systematic-offset bracket magnitude from 1.05
mV to 350 µV. The sky130A file explicitly kept `FOUR_TRACKS`: two tracks saved
2.9 % area but increased worst delay by 0.8 %, energy by 1.8 %, and the largest
offset bracket magnitude from 500 to 875 µV. The two-track SKY130 history probe
also showed that a ramp's bracket does not bound every preceding-input sequence.

The rows engine's unset default remained four tracks. The numerical refinement
test selected both styles, so adoption didn't replace its four-track reference
cases.

### Systematic offset and numerical refinement

The threshold-refinement experiments below are historical. The production
pictures now have a separate opposite-history regression described in
[SKY130 timing and reset qualification](#sky130-timing-and-reset-qualification);
its selected case does not replace the threshold scan or qualify all histories.

The bench's `threshold`, DecisionThreshold, retains the experiment's measurement
as a resolved negative/positive bracket. `test_systematic_offset` checks it
without mismatch or gradient at all five corners, -40, 27 and 125 °C, and both
common modes: 30 conditions on both the schematic and the extracted circuit.
Both endpoints must lie within ±1.5 mV, and the half-width must not exceed 150
µV, 125 µV until the dummy switches, which slow the latch near metastability,
widened the four tracks' bracket to 137.5 µV (see "Dummy switches"). An
unresolved interval widens the bracket; a missing or nonmonotonic transition
fails. These provisional guards cover the measured layouts with headroom and
retain the separate Monte Carlo and gradient tests. An application budget still
needs an ADC allocation and the preamplifier's gain at high common mode.

On sky130A, the picture's layout as the lowering's one solve draws it (step 3 of
proposals/done/lowering.md) has every condition's bracket nearer zero than
before: its centres are −84 to −28 µV at a common mode of 0.5 and −72 to +203 µV
at 0.8, its worst end 206 µV, where they were −172 to −72 and −566 to −384 µV,
the worst end 594 µV. At tt, 27 °C and 0.8, a diagnostic circuit that equalizes
the outputs' couplings attributes it. The crossing's tracks stand 0.28 µm from
the `vdd` `m2` tracks on both sides, where one stood 0.48 µm off, which left the
outputs' couplings to `vdd` 29.4 aF apart and moved the threshold about −500 µV.
The 7.5 aF that remain, of the `m1` rail, which the outputs don't meet alike,
move it about +220 µV. And −216 µV remains with every coupling equal, in both
layouts, which the devices' geometry, symmetric, doesn't explain; it is left
open, as sky130A records no stress estimate.

The same two sweep files, run with `--jobs=1 --workers=8`, exercised the
expanded condition matrix for four and two tracks. On gf180mcuD both styles pass
every spec condition; their greatest offset bracket magnitudes are 1.05 mV and
350 µV, with half-widths at most 12.5 µV. On sky130A both styles also pass every
spec condition; the greatest bracket magnitudes are 500 and 875 µV, with
half-widths at most 87.5 and 100 µV, respectively. All four cases pass DRC and
LVS. Their matching results are unchanged from the experiment: ten shortfalls on
gf180mcuD, nine on sky130A, and the same three unchecked wiring drops.

These circuit checks were introduced before the electrical contract above, when
the two-track layout still failed the two output-to-supply capacitance
equalities on each PDK. Their conditions and limits are unchanged by adoption.

The extracted convergence regression covered four selected cases of the
rows-engine layout, until it was removed with that layout, including the
greatest GF180 offset and SKY130's widest brackets. Each freshly drawn case
passes LVS and extraction provenance checks, then runs at 400, 800 and 1600
steps per period with trapezoidal integration, and at 1600 with Gear. The
characterization tool retained native output samples, without decimation, until
the bench's port: it measures the spec's instance, whose type gives its figures,
not its waveforms, and keeps the step and the integration. The simulator choice
comes from commit 6aa08e4b0's public API; the spec's step and integration remain
unchanged.

| Selected extracted case | 400 steps: bracket (µV) | 800 / 1600 / Gear-1600: bracket (µV) |
| -- | -- | -- |
| GF180 four, fs, 125 °C, CM 0.8 | [1025, 1050] | [1000, 1025] |
| GF180 two, tt, 27 °C, CM 0.8 | [225, 250] | [225, 250] |
| SKY130 four, ss, −40 °C, CM 0.5 | [−50, 125] | [−50, 125] |
| SKY130 two, ss, −40 °C, CM 0.8 | [−850, −650] | [−825, −650] |

The refined settings agree on these brackets. Relative to 1600-step trapezoidal
integration, the largest difference between the two outputs' native waveforms is
7.47 mV on GF180 and 31.84 mV on SKY130 at 800 steps; Gear at 1600 differs by
5.56 and 7.50 mV, respectively. The test bounded refined waveform differences by
2 % of supply and endpoint movement by one 25 µV input bin. These were empirical
regression criteria for these cases, not a certificate of SPICE accuracy. Their
configurations for `strongarm_characterize` went with the rows-engine layout,
whose sweeps they named.

The native traces also expose **input-history dependence** at SKY130's widest
two-track bracket. At ss, −40 °C and CM 0.8, with 1600 steps per period, −950 µV
resolves negative after −10 mV but is undecided after +10 mV. Repeating −950 µV
resolves on the second cycle; similarly, a −550 µV input after this
near-threshold history may need a second cycle to resolve positive. A
configuration for the characterization tool retained these sequences, until it
went with the rows-engine layout. A short trace at −950 / −550 µV can therefore
remain undecided even though both lie outside the ramp scan's bracket. The
report records undecided decisions explicitly, and refinement checks require the
800/1600/Gear classifications to agree, without requiring every trace to
resolve. At 400 steps the short-history −550 µV probe is classified positive at
the exact sampling deadline, while all three refined settings leave it
undecided. This is another reason the input scan's step is not a numerical
accuracy bound. Native samples must retain the expected polarity once separated.
The scan bracket characterizes its stated input sequence. Before the provisional
offset guard becomes an application limit, the spec needs coverage of the
application's preceding inputs/decisions and reset timing, as well as the
source, clock, load and deadline allocation below.

The experiment is retained as a tool, with the same threshold measurement that
the spec uses, on the default layout, the picture. A sweep of the picture at the
block's parameters draws, checks and extracts it, a `ledare_sweep` of one
variant, `picture`, which the configuration's cases name, here in
`scratch/sweeps/strongarm/BUILD.bazel` (see [Sweeps](../../docs/sweeps.md)):

```python
load("//ledare/sweep:sweep.bzl", "ledare_sweep")

[ledare_sweep(
    name = "picture_" + pdk,
    block = "//blocks/strongarm",
    pdk = pdk,
    # The StrongARM's four stages, which a sweep states as each of its
    # variants does.
    simulation_stages = 4,
    variants = {"picture": json.encode({})},
) for pdk in ("gf180mcuD", "sky130A")]
```

The tool reads the sweep's record and the variant's parameters, GDS and
extraction, which the record doesn't hold, each the variant's own output:

```sh
s=//scratch/sweeps/strongarm:picture_gf180mcuD
v=${s}_picture_gf180mcuD
bazel build ${s}_all ${v}_parameters.binpb ${v}.gds ${v}_extraction.binpb
o=bazel-bin/scratch/sweeps/strongarm/picture_gf180mcuD
bazel run //blocks/strongarm:strongarm_characterize -- \
  blocks/strongarm/experiments/characterize_gf180mcuD.txtpb \
  --record=${o}_all.txtpb \
  --parameters=${o}_picture_gf180mcuD_parameters.binpb \
  --gds=${o}_picture_gf180mcuD.gds \
  --extraction=${o}_picture_gf180mcuD_extraction.binpb \
  --out=scratch/strongarm_characterization_gf180mcuD.txtpb
```

There is a SKY130 configuration too, of the `picture_sky130A` sweep. Without
`--record`, `--parameters`, `--gds` and `--extraction`, the tool reads the
directory that the configuration's `sweep_report` names, as an in-process sweep
of the sweep files `experiments/picture_<pdk>.txtpb` saved it: its report
`report.txtpb`, with each variant's parameters, and each variant's `layout.gds`
and `extraction.binpb` beside it. The sweep files and that sweep went at
proposals/done/bazel_sweeps.md's step 3 (git keeps them). A directory that a
revision before that step saved holds each variant's `extracted.spice`, which
the tool no longer reads: in its place, the variant's extraction's typed result.
The tool checks the actual GDS bytes against passing LVS and the extraction
fingerprint before simulating any baseline. Each capacitor intervention uses a
renamed, explicitly **unverified diagnostic** circuit, with all extraction
provenance and device positions removed. It preserves the selected groups' total
capacitance and their distribution over RC nodes, changes no other elements and
cannot establish physical acceptance. DAC and StrongARM share these provenance
helpers and the wiring-capacitance query; only the circuit-specific
interventions live in the blocks.

These results use ideal input and clock voltage sources, a clock edge of 2 % of
the period, 5 fF on each output, nominal supply, and common modes of 0.5 and 0.8
of that supply. An application still needs to allocate input source impedance,
clock drive/edge, output load, decision deadline and offset error, including any
preamplifier gain. The measured brackets and capacitance differences can
motivate regression guards; they do not supply that application allocation. The
DAC's 100 ohm receiver and driver boundary is specific to that DAC and is not a
comparator requirement.

### The quad, crossing next to it

The parameters offered the input pair as the cross-coupled quad of the picture
wanted (`input_pair: CROSS_COUPLED_QUAD`), below a substrate tap row under the
NMOS latch, and they chose where its two pairs of nets, the inputs and its
drains, the internal nodes `M1.d` and `M10.d`, cross the axis
(`quad_crossings`): above the rows, where the rows engine crossed every pair
(`ABOVE_ROWS`); between the quad's rows (`BETWEEN_QUAD_ROWS`); or below them,
above the tail (`BELOW_QUAD`), where `crossing("inp")` and `crossing("M1.d")`
items put them. The quad needs the pair's fingers to split between its four
places, so it could be drawn on sky130A, whose pair has eight multipliers, and
not on gf180mcuD, whose pair has six. The parameter files stated the plain pair
(`input_pair: PLAIN`) and left `quad_crossings` unset, which a plain pair didn't
use (see "Plain pair or quad").

A sweep compared them on sky130A with the pins that the parameter files chose,
through layout and the decision test (the worst decision over the 20 conditions
after layout; each net's capacitance summed from the extracted netlist, as in
"Pins"; and the rules of its level that the input pair falls short of, by the
matching test). All pass DRC, LVS and the symmetry test.

| Input pair | Cell | Decision | Each output | Between outputs | Each input | `inp` to `inn` | Each internal node | Between them | The pair falls short of |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Plain, as drawn | 9.9 × 15.7 µm | 386 ps | 3.86 fF | 1.37 fF | 3.11 fF | 0.03 fF | 4.24 fF | 0.02 fF | interdigitation, common centroid (4.64 µm apart), dummies, no unrelated conductors |
| Quad, crossing above the rows | 13.3 × 26.7 µm | 588 ps, too slow at 1 of the 20 conditions | 6.63 fF | 2.23 fF | 9.01 fF | 1.93 fF | 11.25 fF | 2.88 fF | dummies, no unrelated conductors |
| Quad, crossing between its rows | 12.0 × 26.7 µm | 405 ps | 4.16 fF | 1.42 fF | 7.54 fF | 1.45 fF | 10.02 fF | 2.20 fF | dummies, compactness (its rows 6.71 µm apart), no unrelated conductors |
| Quad, crossing below it | 12.0 × 26.7 µm | 405 ps | 4.17 fF | 1.42 fF | 7.77 fF | 1.73 fF | 9.93 fF | 2.13 fF | dummies, no unrelated conductors |

Next to the quad, its crossings make it pass: the worst decision takes 405
rather than 588 ps (31 % less), within the 500 ps limit at every condition.
Above the rows, the inputs' and the internal nodes' columns ran from the quad up
past the NMOS latch and the PMOS row to their crossings, beside the outputs:
each output had 6.63 fF of wiring, 2.23 fF of it to the other, and `inn` 0.49 fF
to `outp`; next to the quad, the outputs have 4.2 fF, 1.42 fF of it between
them, and the inputs 0.025 fF to them, about as with the plain pair. Between the
quad's rows or below them makes no difference to the decision; between them, the
crossings' eight tracks put the quad's rows 6.71 µm apart, past the 5 µm that
the matching test's compactness allows a precise pair.

Against the plain pair, the quad next to it decides 19 ps (4.9 %) later in twice
the area (320 rather than 155 µm²). Its internal nodes have 9.9 to 10.0 fF of
wiring rather than 4.24 fF, 2.1 to 2.2 fF of it between them, on their
crossing's four tracks, where the plain pair's have 0.02 fF; and its inputs, on
the DAC's top plates, have 7.5 to 7.8 fF rather than 3.11 fF, 1.4 to 1.7 fF of
it between them. Each input also couples 1.3 to 1.4 fF to the internal node on
its side and 0.6 to 0.7 fF to the other's, where the plain pair's couples 0.55
fF to its own side's only: the internal nodes swing from the supply to ground in
every decision, so this is a path of kickback into the DAC, which the spec
doesn't measure. What the quad buys, the matching test shows: the pair's
centroids coincide, where the plain pair's are 4.64 µm apart, so that a gradient
across the axis is no offset. What that is worth, the spec's gradient test
measures (see Gradients): at the gradients that the specs assume, the plain
pair's offset is 1.6 % of its limit, and the parameter files stated the plain
pair (see "Plain pair or quad").

### Keeping columns off the pair

The parameters offered the input pair's rows in a group whose columns are clear
(`input_pair_columns: CLEAR`; a stick diagram states it with `keep_clear`, see
[stick_format.md, Other statements](../../docs/stick_format.md#other-statements)):
only the pair's own nets' columns, its gates', drains', tail's and the
substrate's, cross its rows, and the library stands the others beside its
diffusion, the clock's and the supply's pins among them. The parameter files
didn't choose it (`ANY` was the default, the rows without a group).

A sweep compared it on each PDK with the parameter files' pair, through layout,
DRC, LVS, the matching test, the symmetry test and the spec after layout (worst
over each test's conditions, after layout; each net's capacitance summed from
the extracted netlist). All pass DRC, LVS and the symmetry test, whose three
unchecked drops are a clocked comparator's.

| PDK, pair | Cell | Area | Decision | Energy | 3-sigma offset | Offset per threshold gradient | Metal over the pair's gates | `clk` | `clk` to each input | `vdd` to each input |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| sky130A, as drawn | 9.89 × 15.66 µm | 155 µm² | 386 ps | 0.403 pJ | 8.25 mV | 4.71 µm | 12.5 % of each member's, of `clk` and `vdd` | 4.07 fF | 0.169 fF | 0.266 fF |
| sky130A, clear | 12.03 × 16.12 µm | 194 µm², over the limit | 388 ps | 0.412 pJ | 11.3 mV | 4.71 µm | none | 7.20 fF | 0.227 fF | 0.008 fF |
| gf180mcuD, as drawn | 13.46 × 19.10 µm | 257 µm² | 695 ps | 1.51 pJ | 16.3 mV | 6.34 µm | 2.67 % of each member's, of `vdd` | 3.55 fF | 0.029 fF | 0.191 fF |
| gf180mcuD, clear | 15.70 × 19.71 µm | 309 µm² | 689 ps | 1.52 pJ | 19.5 mV | 6.36 µm | none | 6.65 fF | 0.212 fF | 0.004 fF |
| Limit |  | 193.75 / 321 µm² | 500 ps / 1.5 ns | 0.504 / 1.89 pJ | 30 mV | 300 µm | 1 % (no unrelated conductors) |  |  |  |

Kept clear, the pair meets no unrelated conductors, which it falls short of as
drawn; it still falls short of interdigitation, common centroid and dummies.
What it costs is area: the clock's column, on the axis as drawn, over the pair's
tail where its halves meet (and on sky130A over 1.04 % of each member's gates
beside it), can't stand on the axis inside the pair's diffusion, so it stands as
two, one beside each end of the pair, a column pitch inside `vdd`'s, and the
cell is 22 % wider on sky130A and 17 % on gf180mcuD. It is also taller, by 0.46
µm on sky130A and 0.61 µm on gf180mcuD, as the clock's track below the pair,
which now runs across the cell, takes an index of its own there rather than
sharing the inputs': 25 % more area on sky130A and 20 % on gf180mcuD. On sky130A
it is then 194 µm², over the limit of 193.75 µm² by 0.15 µm². The clock's
columns and its two tracks, above the NMOS latch and below the pair, which now
run across the cell from one column to the other, are longer: its wiring is 77
to 87 % more, which its source drives at every edge (2.2 % more energy a
decision on sky130A, 0.7 % on gf180mcuD). Most of what it adds is beside `vdd`'s
columns, over the cell's height: the clock couples 2.26 rather than 0.44 fF to
`vdd` on sky130A, and 2.63 rather than 0.74 fF on gf180mcuD. It couples more to
the inputs, 0.21 to 0.23 fF to each rather than 0.17 and 0.03 fF, and to the
internal nodes, `M1.d` and `M10.d`, which integrate the inputs' difference as
the comparator decides: 0.237 rather than 0.072 fF to each on sky130A, and 0.211
rather than 0.049 fF on gf180mcuD. Each of those is alike on both sides, as
mirror images, so that the clock's edges move the nodes' common mode and not
their difference. `vdd` no longer couples to the inputs. The decision takes 2 ps
longer on sky130A and 6 ps less on gf180mcuD, where the internal nodes have 10 %
less wiring. The offsets from mismatch differed by less than the spec's 30
samples can tell apart (a standard deviation from 30 samples is within 0.80 to
1.34 times the estimate), as the extracted netlists' devices drew other random
values when ngspice dealt them in the netlist's order; the offsets per unit of
gradient are the same.

So clear wins on neither PDK: on sky130A the cell is over its area limit, and on
gf180mcuD it takes 20 % more area, four fifths of the quarter that the limit
leaves above the cell, for a rule that nothing simulates (what metal over a gate
does to its stress and its interface is in no model here, and `vdd` is quiet)
and a decision 0.9 % sooner. The parameter files left `input_pair_columns`
unset; the picture's layout, which the lowering keeps off the pair's gates,
meets the rule without it (Matching).

Most of the metal that clear keeps off the pair is `vdd`'s pin, which spans the
cell because the layout lets a parent join the supplies anywhere, though `vdd`
joins only the PMOS row and its tap row, at the top. A scratch layout of the
parameter files' rows with `vdd`'s pin reaching the top edge only
(`plan.port("vdd", reach="top")`, before physical interfaces replaced the old
schematic `edge=` attribute), which `finish` passes (DRC, LVS and the spec after
layout weren't run), leaves the pair none of other nets' metal on gf180mcuD, and
on sky130A the clock's 1.04 % of each member's gate area, in the same cells.
With clear as well, the cells are 10.77 × 16.12 µm, 174 µm², on sky130A, within
its limit, and 14.58 × 19.71 µm, 287 µm², on gf180mcuD, as `vdd`'s columns no
longer stand beside the pair. So a `vdd` pin at the top edge meets the rule on
gf180mcuD, and on sky130A comes within 0.04 % of it (1.04 % against 1 %), in the
cells as drawn, where clear takes 20 to 25 % more area. What it costs is a
promise to every parent: that it joins `vdd` at the top edge, where the SAR
logic joins the outputs and the clock, and not along the cell's sides or at its
bottom, beside the DAC. Where a parent's supply grid meets the comparator is the
parent's to say, as the inputs' and outputs' edges are the SAR ADC's, and the
layout declares no single edge for the supplies, as no block here does; so the
block doesn't take it, but it is the cheaper way to the rule, and the one to
sweep, through DRC, LVS and the spec after layout, once a parent says where it
joins `vdd`.

### Critique of the drawn layout

The critique and the findings below measure the layout with every pin over the
cell's height, as it was drawn until the pins reached their edges (see "Pins"
for what that changed).

- **Symmetry.** The symmetry test passes on both PDKs: of 189 parasitics on
  sky130A and 120 on gf180mcuD, the largest difference is 0.43 and 0.47 of its
  tolerance, in the outputs' capacitances to vdd (and to vss on gf180mcuD),
  which their crossing makes differ. It weighs every parasitic alike, so it
  ranks those static loads above the clock's couplings to the two outputs, which
  differ by 0.17 (sky130A) and 0.32 (gf180mcuD) of the tolerance; but the clock
  swings the whole supply at every decision, and that difference is what costs
  (finding 10). The test compares parasitics only. It doesn't see that the
  pair's halves are 4.6 µm (sky130A) and 6.1 µm (gf180mcuD) apart, centroid to
  centroid, so that a gradient across the axis is an offset; nor that the
  latch's and the switches' single fingers (M3 to M10) are mirrored, so that
  each of a pair has its source on the other side, which an angled implant would
  tell apart (the pair, eight and six fingers per side, has as many of each);
  nor that the outermost fingers of the pair face the cell's edge and the
  innermost each other, alike on both sides.
- **Matching.** No dummies, and no common centroid (see above; the matching test
  measures both, see [Matching](#matching)). Without mismatch, stepping the
  input up by 0.1 mV a cycle at tt and 27 °C, the offset is within 0.05 mV of
  zero before layout on both PDKs, and after layout 0.05 and 0.25 mV on sky130A,
  and 0.25 and 0.85 mV on gf180mcuD, at common modes of 0.5 and 0.8 of the
  supply, against the 5 mV limit on the mean offset. The outputs' crossing is
  the only place where the layout isn't a mirror image, and nearly all of that
  offset is the clock's unequal couplings to the outputs that it makes: with the
  two set to their mean in the extracted netlist, the offset is within 0.05 mV
  of zero on both PDKs (finding 10).
- **Critical nets.** The outputs: each has 4.78 fF of wiring on sky130A (4.26 fF
  on gf180mcuD), of which 1.37 fF to the other output, which counts twice while
  they regenerate, and 1.20 fF (0.88 fF) to the clock, whose column runs between
  them. Without the outputs' wiring in the extracted netlist, the worst decision
  on sky130A would take 303 ps rather than 398 ps (ss, 125 °C, a common mode of
  0.5), and without the part between them 350 ps; at ss, -40 °C and 0.8, 223 and
  264 ps rather than 369 ps. (These, and the costs below, are of the spec's
  sequence of four decisions at one condition, with parasitics taken out of the
  extracted netlist or the layout.) The internal nodes' wiring (4.42 fF each)
  costs 17 and 11 ps, and the tail's (10.6 fF) 6 and 12 ps. Wire resistance
  costs 43 ps at the first condition, 14 ps of it in the tail's network and 13
  ps in vss's, and 19 ps at the second, where the tail's and vss's resistance
  saves 48 ps (see "Current"). The decision time after layout is 1.56 times the
  schematic's at the worst condition (398 against 255 ps). The 3-sigma offsets
  before and after layout are of the same samples, each device's values dealt by
  its identity, so they differ by what the layout does.
- **Aggressors.** The clock's column, over the whole cell, runs on the axis
  between the outputs' pins, 0.675 µm from each on sky130A (0.89 µm on
  gf180mcuD). On sky130A it costs nothing that can be measured: with that
  capacitance to vss instead, the worst decision is 404 rather than 398 ps, and
  at ss, -40 °C and 0.8 it is slower (428 rather than 369 ps). On gf180mcuD it
  costs 7 ps: 707 rather than 715 ps with the capacitance to vss; and its
  couplings to the two outputs differ, which costs 19 ps there (finding 10). The
  inputs' pins are 1.65 µm from the outputs' on sky130A, with 0.30 fF between
  `inn` and `outp`, one path of the outputs' kickback to the DAC, nearly all of
  it between stretches of the two pins where neither has a terminal (finding 2);
  with the earlier sizes and picture it was 1.18 fF. Each input has 0.91 fF to
  the internal node on its side, which swings from the supply to ground in every
  decision, 0.37 fF of it to the input's pin above the gates; with the earlier
  sizes and picture, 0.30 fF. Both are small next to the pair's own capacitance
  (see "Sizes").
- **Current.** The largest currents are the tail's and vss's while the internal
  nodes discharge. The tail's net is in two channels, below the tail and above
  the pair, joined by columns at the cell's outer edges (±5.67 µm on sky130A).
  Its resistance from M0's drains to the pair's sources is 32 Ω, 19 Ω of it in
  the contacts of M0's two drain regions and 5 Ω in the tracks, vias and columns
  between the channels; vss's, from M0's sources to its pin, is 26 Ω, 19 Ω of it
  at M0's sources. Taking out both makes the worst decision 371 rather than 398
  ps at ss, 125 °C and 0.5, but 417 rather than 369 ps at ss, -40 °C and 0.8, so
  the spec's worst decision is faster with them than without: presumably a
  slower discharge of the internal nodes leaves the pair longer to build the
  difference that the latch starts from, which at a common mode of 0.8 is what
  the decision waits on. Every wire is about as narrow as its layer allows,
  whatever it carries (on sky130A, `li` 0.17 µm, `m1` 0.26 µm, `m2` 0.26 to 0.28
  µm and `m3` 0.33 µm), as rows draw them (finding 7).
- **Area.** 9.9 × 15.7 µm on sky130A (155 µm²; 188 µm² with every pin over the
  cell's height, 224 µm² with the earlier picture and sizes) and 13.5 × 17.9 µm
  on gf180mcuD (241 µm² with two tracks; 257 µm² with four, 307 µm² with the
  earlier picture). The pair's row sets the width on both. On sky130A the tail's
  and vss's columns stood outside it while every pin spanned the cell, and made
  the cell 2.5 µm wider (findings 5 and 12); with the inputs' pins reaching only
  the bottom, they are 1.26 µm nearer the axis, inside it (see "Pins"). The PMOS
  row uses a third of the pair's row on sky130A (half on gf180mcuD) and the NMOS
  latch's a fifth or less, and the rest of their rows is empty. Of the cell's
  nine pins, five span its height, the supplies' four and the clock's; the
  outputs' reach the top and the inputs' the bottom.
- **Pins.** Every pin was an `m3` column over the whole height, so a block above
  (the SAR logic) or below (the DAC) could reach any of them, at the cost of the
  pins' columns beyond the rows that use them (see the findings). The outputs'
  pins now reach only the top and the inputs' only the bottom (see "Pins").

### The stick diagram

Since its port (proposals/done/stick_blocks.md, step 5), `strongarm.stk` is the
block's layout, both crossings in one diagram, and its picture,
`strongarm_layout.py`, is gone. It states what the picture and the Python beside
it stated: the rows, the pair's tracks over its row, the clock kept three least
spacings from the tail on gf180mcuD (`spacing`), the rows' diffusion at the
least there (`allow_min_space(layers = ["diff"])`), the pair at the least from
vss2 on gf180mcuD (`exact_gap(vss2, pair, 0)`), the per-via releases of the end
pads' rooms (`no_end_pads(at = ...)`, the inputs' m3 lines and M1's and M10's
drain collectors' ends; see G13's relaxed spaces, below), its edges and pins,
and its single cuts.

It states one thing more, which the picture's drawing held without a statement:
the three levels' crossing is its own image under a half turn (`half_turn`
within `[t_outp, t_outn]`), outn's route outp's turned. Written without it, the
lowering stood the crossing's steps and tracks unlike, and the extracted
comparator's threshold stood at -6.65 mV on gf180mcuD, deciding the smaller
inputs wrongly, and at -1.9 mV on sky130A, both past the spec's 1.5 mV; with it,
0.13 to 0.73 mV and -0.16 to 0.11 mV, and the diagram's symmetry statements
leave no point without an image, where the picture's left its crossing's five.

clk's column lands between the PMOS row's middle gate straps of clk, as the
picture's did: a gate strap has no `centred_on`, so the diagram writes the
column in an `among` with the straps, and its `mirror_x`, which pairs the column
with itself, holds it on the axis.

Against the picture, measured on main before the port:

|  | gf180mcuD | sky130A |
| -- | -- | -- |
| Three levels' cell | 324.6 → 314.0 µm² (15.65 → 15.0 µm wide) | 170.1 → 159.9 µm² (11.34 → 11.16 µm) |
| Four tracks' cell | 339.4 → 324.2 µm² | 175.3 → 168.2 µm² |
| Decision time after layout | 954.1 → 975.6 ps | 530.7 → 531.2 ps |
| Energy after layout, of its budget | 93.2 → 94.6 % | 98.1 → 98.3 % |
| Threshold without mismatch after layout | 0.10 to 0.58 → 0.13 to 0.73 mV | -0.19 to 0.06 → -0.16 to 0.11 mV |

The lowering packs the rows nearer: sky130A's gates' channel derives 310 nm,
where the picture's took 905 nm for clkb's gate track. The sign-off's ratings
are unchanged; gf180mcuD's DMF.5 end pads leave 22 landings without a pad where
the picture left 32 (four tracks: 24), and the latch's sources stand 4.6 µm from
their tap row's, against 3.7 (an accepted shortfall). The single cuts were
re-measured on the diagram's cells: second cuts on the inputs' vias on sky130A
cost the four tracks nothing, which take them, and move the three levels'
threshold to 0.64 mV, which keep one; M1.d's, M10.d's and the clock's together
take sky130A's decision energy to 504.7 fJ, past its 503.75 fJ budget, and
gf180mcuD's cells to 333.6 and 343.8 µm²; the outputs' and clkb's make the cells
larger (`strongarm_exceptions.txtpb` gives each figure).

Since the lowering's lengths are one level
([lowering_objective.md](../../docs/proposals/done/lowering_objective.md), step
7), the four tracks' crossing on gf180mcuD stands 540 nm lower, and `outn`'s pin
column's two vias onto its middle tracks left their `m2` pads 280 nm apart,
where G13's relaxed enclosure would draw a corner step in the notch between
them: two cuts kept the least enclosure, and the sign-off rated the relaxed cut
enclosure Not OK. The diagram states the outputs' `m2` 310 nm wide on that
variant (`width`, decisions/blocks.md, "On GF180MCU the StrongARM with four
tracks draws its outputs' `m2` 310 nm wide, ..."), and every cut keeps its
relaxed enclosure, the relaxed line width OK too. The cell is 15.0 × 21.165 µm,
317.5 µm², where it was 324.2 µm² before step 7 (316.1 µm² with the lengths and
without the width). After layout its threshold without mismatch stands at -0.775
to -0.156 mV, where it stood at 0.019 to 0.181 mV, its half-width 12.5 µV, its
worst decision 989.3 ps where it was 1.03 ns, and its energy 1.809 pJ of its
1.887 pJ budget, where it was 1.827; every requirement holds. The other three
cells didn't move.

The four tracks' outer tracks, `high` and `low`, each carry one output's free
end, which faces the other output's step across the axis. The frame's `mirror_x`
pairs the steps and the half turn pairs the ends with each other, so nothing
placed them, and the lowering drew each where its objective put it. On gf180mcuD
`outn`'s end on `low` was a stub at its join, 3.39 to 3.87 µm from the axis. The
diagram now states a `mirror_x` of each outer track alone,
`within = [high, high]` and `[low, low]`, pairing the gates' columns and leaving
the steps unpaired, as Ledare's crossings cases do: each end then stands at the
mirror place of the other output's step. The middle tracks' ends, which the same
form would stand inside the other output's run on their track, stay unplaced and
listed. On gf180mcuD the crossing's tracks stand 210 nm further apart around
`outn`'s longer end, and the cell is 15.0 × 21.585 µm, 323.8 µm², from 317.5.
After layout its threshold without mismatch stands at -0.100 to -0.019 mV, where
it stood at -0.775 to -0.156 mV, its worst decision 1.023 ns, from 989.3 ps, and
its energy 1.825 pJ of its 1.887 pJ budget, from 1.809. Its outputs' wiring
resistances' nearest comparison is 0.382 of the symmetry test's limit, from
0.336. On sky130A the steps stand 140 nm nearer the axis, each end at m2's drawn
space from the other output's step, in a cell of the same size; its threshold
stands at -112.5 to 81.25 µV, where it stood at -106.3 to 93.75 µV. The three
levels' cells don't move.

### The picture's layout

This section and the ones after it, up to Post-layout, record the picture's
layout, which the stick diagram replaced (above): `strongarm_layout.py`,
`strongarm_picture_test` and the pictures' explain binaries that they name went
with it, and their figures are the picture's unless they say otherwise.

`strongarm_layout` places the plain pair's rows natively and routes them from
the picture in `strongarm_layout.py`. The NMOS latch's gates face up, so that
both latches' gates meet in the channel between them; each output's drains join
on a trunk on its own side and its gates on a column on the other. Above the
supply's tap the outputs cross from column to trunk on three levels between two
`vdd` tracks: the gates' columns end on the middle track, from which `outp`
steps up to the track above and `outn` down to the track below, each to cross
the axis to its trunk. Two columns of `vdd` join the `vdd` tracks and land on
the rail just beyond the PMOS row's outermost straps (2.84 µm from the axis on
gf180mcuD, 2.15 µm on sky130A). The tail rises on the axis from M0 to the pair,
over the clock's via to M0's gate, which is on the axis too, so an overlay draws
the tail's column (`TAIL`); the clock rises over the pair on two columns and
then on the axis to the PMOS row's gates and the top edge. Arrows end the
outputs', the clock's and the inputs' columns at the cell's edges, so that their
pins reach the edges the schematic declares; the inputs jog below the clock's
track to columns beside the tail's, and the cell abuts its neighbours, its rails
going on to its left and right edges (see Standing on the DAC, below). It is the
block's default layout: the block's DRC, LVS, symmetry, matching and golden
tests and its spec after layout check it, with `:strongarm_layout_test` (the
picture's kept form and its pins and rails); the tests of Ledare on it, its
symmetry check's report, the orders that `draw()` completes and what each
accepted edit does, are `//framework_tests/private:strongarm_picture_test` and
`//framework_tests/private:strongarm_picture_explain_test`. It stated the clock
kept from the outputs, `spacing("clk", ("outp", "outn"), times=2)`, until the
dummy switches left it little to keep (see The clock and the outputs, below). It
can't state the pair kept clear, `keep_clear("pair")`: `expand` refuses it,
naming the clock's columns C and D within the pair's brackets, which the test
pins. The figures from here to Standing on the DAC are the picture's before it
was drawn to stand on the DAC, whose inputs fell from the pair's gates. Against
the rows-engine layout, with the parameter files, after layout (worst over the
spec's conditions; metal is the area of each layer's shapes, merged):

|  | gf180mcuD picture | rows engine | sky130A picture | rows engine |
| -- | -- | -- | -- | -- |
| Cell | 13.46 × 17.15 µm, 230.8 µm² | 13.46 × 17.88 µm, 240.7 µm² | 9.89 × 15.075 µm, 149.1 µm² | 9.89 × 15.655 µm, 154.8 µm² |
| `m2` / `m3` | 22.3 / 21.8 µm² | 13.5 / 44.1 µm² | 11.9 / 20.2 µm² | 13.5 / 45.2 µm² |
| Worst decision | 667 ps | 653 ps | 376 ps | 386 ps |
| Energy per decision | 1.47 pJ | 1.47 pJ | 400 fJ | 403 fJ |
| Threshold without mismatch | 25 to 175 µV | -25 to 350 µV | -50 to 250 µV | -50 to 500 µV |
| Wiring, `outp` / `outn` | 3.37 / 3.38 fF | 2.99 / 2.95 fF | 3.63 / 3.64 fF | 3.86 / 3.87 fF |
| Pair's gates under other nets' `m3` | 9.33 % (clk) | 1.33 % (vdd) | 2.5 % (clk) | 12.5 % (clk, vdd) |

Both pass DRC, LVS, the symmetry test and every expectation of the spec. The
picture's orders separate their items only on the layers where they face; with
orders on every layer, as at first, its cell was 17.55 and 15.915 µm tall (236.2
and 157.4 µm²) and decided in 664 and 379 ps. Since two vias that one column
joins have no order, and rows stand for their own layers
(proposals/done/routing_pictures.md, gaps 4 and 5), its cell is 17.05 and 14.865
µm tall (229.5 and 147.0 µm²), and it decides in 665 and 374 ps with 1.46 pJ and
399 fJ, its threshold without mismatch 25 to 225 µV and -50 to 275 µV; the
table's other figures are from before.

The picture first crossed the outputs on two `m2` tracks, `outn`'s above
`outp`'s, in a cell 2 µm lower (209.4 and 137.9 µm²), which decided in 649 and
370 ps with 1.45 pJ and 398 fJ. The symmetry test failed it on one coupling: the
clock had 0.530 fF to `outp` and 0.513 fF to `outn` on gf180mcuD, and 0.633 and
0.613 fF on sky130A. The outputs' capacitances to the supplies, which the
electrical contract lets differ, differed too: `outn` had 0.14 to 0.15 fF more
to `vss` and `outp` 0.07 fF more to `vdd`. Cutting parts out of that layout and
extracting it again showed where the clock's difference came from (clk–`outp`
minus clk–`outn`; with metal cut out, each net's pieces joined by their labels):

| Cut out | gf180mcuD | sky130A |
| -- | -- | -- |
| Nothing | +17.0 aF | +20.4 aF |
| The axis column above the PMOS row's gates | +8.7 aF | +10.7 aF |
| The axis column from 0.3 µm below the crossing up | +16.3 aF | +19.2 aF |
| The outputs' metal above the rail: both tracks, their vias and the columns' ends | 0 | 0 |
| The clock's metal above the pair: the axis column and the PMOS row's gate track | +1.5 aF | +3.8 aF |

So the crossing made the whole difference, but not where the clock's column
passed its tracks or ended above `outn`'s, as this section said before: the
clock's metal below the crossing, the axis column's end wherever it was and the
PMOS row's gate track, faced `outp`'s track, the lower one, which hid `outn`'s,
and Magic counts coupling across up to 8 µm (both PDKs' `sidehalo`). The
difference cancelled the supplies' in the offset. With the couplings set to
their means in the extracted netlist (the `strongarm_characterize` tool's
interventions, which are diagnostics, not layouts), the threshold at a common
mode of 0.8 was:

| Two tracks | gf180mcuD, tt, 27 °C | fs, 125 °C | sky130A, tt, 27 °C | ss, -40 °C |
| -- | -- | -- | -- | -- |
| As extracted | -25 to 0 µV | -25 to 0 µV | -425 to -400 µV | -550 to -400 µV |
| The clock's couplings equal | 2.53 to 2.55 mV | 2.98 to 3.00 mV | 1.25 to 1.28 mV | 0.95 to 1.08 mV |
| The supplies' couplings equal | -2.60 to -2.58 mV | -3.05 to -3.03 mV | -1.50 to -1.48 mV | -1.35 to -1.23 mV |
| Both equal | -50 to -25 µV | -50 to -25 µV | 175 to 200 µV | 125 to 275 µV |

Equalizing the clock's couplings moved the threshold (its bracket's middle) by
2.55 to 3.00 mV on gf180mcuD and 1.49 to 1.68 mV on sky130A, 150 to 176 and 73
to 82 µV per aF of the clock's difference, and equalizing the supplies' moved it
the other way, by 2.58 to 3.03 mV and 0.81 to 1.08 mV, 34 to 39 and 12 to 16 µV
per aF of the outputs' difference in their total capacitance to the supplies (77
and 68 aF). The layout met the spec's 1.5 mV only as one asymmetry cancelled
another, and on gf180mcuD the clock's difference alone would have failed it.
(The rows-engine layout's two tracks on gf180mcuD cancelled too, with a clock
difference of 10.9 aF, within the symmetry test's tolerance; see "Two-track
crossing experiment".) These didn't:

- the tracks between the tap and the PMOS row, `outn`'s beside the tap and
  `outp`'s beside the row, as the port drew them first: `outn` had about 0.16 fF
  more to the supplies, the threshold reached 4.03 mV on gf180mcuD and 2.15 mV
  on sky130A, and the worst decision took 752 ps on gf180mcuD;
- the clock on two columns from the pair to the top edge, outside the crossing,
  joined at the PMOS row's gates' ends, and nothing of it on the axis above the
  pair: the clock then coupled 33 and 39 aF more to `outn`, as `outn`'s gates'
  column, beside the right column, reached `outn`'s track one track higher than
  `outp`'s reached `outp`'s, and the threshold reached 7.2 mV on gf180mcuD, with
  wrong decisions at 10 conditions, and 4.25 mV on sky130A, with a decision of
  506 ps, over its 500 ps limit;
- that, with `outn`'s track stepping down to `outp`'s line before its gates'
  column, so that both columns end alike: the symmetry test passed, but the
  supplies' difference, no longer cancelled, put the threshold at 0.6 to 2.8 mV
  on gf180mcuD, where the worst decision took 706 ps;
- four tracks, as the rows engine crossed (decisions/routing.md, "Nets that
  cross the axis"), with each output's top and bottom tracks joined by a column
  of its own, as a picture can't draw the rows engine's stubs, whose far ends
  join nothing:
  - with the joining columns between the trunks and the axis, five `m3` columns
    didn't fit between the PMOS row's internal-node landings on sky130A, and the
    layout didn't draw there;
  - with them outside the gates' columns, the symmetry test passed, but the
    clock coupled 10 to 11 aF more to `outn`, below the middle tracks, and
    `outp` had 53 to 76 aF more to `vss`, above them, which cancelled again: on
    gf180mcuD at tt, 27 °C and 0.8, 75 to 100 µV as extracted, -1.55 mV with the
    clock's couplings equal and 1.55 mV with the supplies'. It passed the whole
    spec on both PDKs, in 227 and 150 µm², but its outputs coupled 1.44 and 1.51
    fF to each other, and it decided in 682 and 392 ps with 1.48 pJ and 402 fJ;
  - with them between the gates' columns and the trunks, the symmetry test
    passed and the outputs coupled 1.13 and 1.18 fF to each other, in a cell as
    small, but `outp` had 102 to 116 aF more to `vss` and 17 to 35 aF less to
    `vdd`. It wasn't simulated: by the two tracks' sensitivities on gf180mcuD,
    its supplies' 81 aF would move the threshold by about 3 mV, against 1.7 to
    2.0 mV from the clock's 11 aF, a larger cancellation than the outer
    columns';
- the two tracks between two `vdd` tracks: the clock's couplings were equal, but
  the output on the upper track rose one track further from its gates' column,
  which made it 45 to 60 aF heavier, and the threshold reached -1.82 mV on
  gf180mcuD; with `outp` leaving its gates' column on `outn`'s track and
  stepping up to its own, so that both columns end alike, the excess moved from
  `vdd` to `vss`, and the threshold reached -2.25 mV.

On three levels, each output rises as far, and has the other output beside its
crossing track on one side and `vdd` on the other: `outn`'s route is `outp`'s
turned half a turn. The clock's couplings differ by 0.0 and 0.2 aF, the outputs'
to `vdd` by 5 and 2 aF and to `vss` by 0.1 and 0.8 aF, the outputs couple 1.12
and 1.22 fF to each other, and no difference cancels another in the threshold,
which equalizing them moves by at most 0.23 mV:

| Three levels | gf180mcuD, tt, 27 °C | fs, 125 °C | sky130A, tt, 27 °C | ss, -40 °C |
| -- | -- | -- | -- | -- |
| As extracted | 100 to 125 µV | 150 to 175 µV | 50 to 75 µV | 25 to 175 µV |
| The clock's couplings equal | 100 to 125 µV | 150 to 175 µV | 50 to 75 µV | 0 to 150 µV |
| The supplies' couplings equal | -75 to -50 µV | -75 to -50 µV | 50 to 75 µV | 0 to 150 µV |
| Both equal | -75 to -50 µV | -75 to -50 µV | 25 to 50 µV | 0 to 150 µV |

It costs 0.32 to 0.37 fF on each output on gf180mcuD and 0.41 to 0.46 fF on
sky130A, most of it to the `vdd` tracks, a cell 2 µm higher (13 and 14 %
larger), decisions 2.4 to 2.5 % slower and 0.7 to 0.9 % more energy; against the
four tracks with their columns outside the gates' columns, it decides 17.3 and
12.9 ps sooner in a cell 9 and 7 µm² larger.

The picture's limits, which the rows-engine layout didn't have:

- its supply pins were short m1 stubs, one under another net's column, where the
  rows engine gave each supply two full-height m3 columns; they are its rails'
  ends at its left and right edges since it stands on the DAC (Standing on the
  DAC);
- it draws its own pins and crossing, the plain pair and no columns kept clear:
  the rows-engine layout's choices of them, the outputs' and the inputs' pins'
  reach (`outputs_reach`, `inputs_reach`), each output's columns as pins
  (`outputs_pins`), the crossing (`outputs_crossing`), the quad (`input_pair`,
  `quad_crossings`) and the pair kept clear (`input_pair_columns`), were fields
  of the parameters, which went with it, so that a sweep that sets one fails to
  parse rather than drawing the same picture for each variant;
- it draws fewer sizes: of the 62 size variants that the block's golden test
  pinned before it pinned the parameters only, it drew 54, where the rows engine
  drew 60, and it draws 19 of the 36 that Ledare's tests pin
  (`//framework_tests/private:strongarm_size_variants_golden`, one more finger,
  twice the fingers, each half as wide, or twice the length; 22 of 30 before the
  dummy switches, whose M9 and M10 have a size of their own, `internal_reset`).
  Neither drew the tail with an odd number of fingers, as the native placement
  that both share splits a mirrored row's fingers evenly between its sides; nor
  does the picture draw the NMOS latch with more fingers or a multiplier, as it
  writes one label for `M1.d`'s contact, so a second contact fails
  (`M1.d.sd: 2 contacts, 1 labels`); collecting them might draw it. The reset
  switches with more fingers or a multiplier on gf180mcuD, and the tail with
  twice its fingers or a multiplier on sky130A, draw since rows stand for their
  own layers (proposals/done/routing_pictures.md, gap 5): a column beside a row
  kept `m3`'s spacing from its diffusion, so the internal node's column A
  couldn't stand outside the wider PMOS row while over the pair's outermost
  drain, nor the inputs' columns beyond the tail row's ends reach the pair's
  outermost gates. The reset switches with more fingers or a multiplier on
  sky130A, which failed as contradictory, were the solver's false infeasibility,
  and draw since the metric solve confirms an infeasible verdict without
  presolve (commit 587fed425). Since the dummy switches and gf180mcuD's
  two-finger reset switches (see Dummy switches), gf180mcuD's PMOS row draws
  neither the PMOS latch with more fingers nor any PMOS with twice its length
  (the latch's, the reset switches' and the internal reset switches'): the row
  then reaches past the pair's outermost drains so far that the internal node's
  column A, which steps in to land on the row's internal-node track, can't stand
  a spacing left of where it lands. Its reset switches with one more finger are
  too narrow for their contacts, and with twice the fingers stand two in each
  place, whose ends are on one net, which the row refuses; the internal reset
  switches with more fingers, on either PDK, can't stand between their dummies
  on the internal node and M7 on `vdd` either. No layout of the StrongARM draws
  the others now.

The four-track variants above approximated the rows engine's crossing, whose
stubs end at nothing. A picture now draws its own: `FOUR_TRACKS` (in
`strongarm_layout.py`, which `output_crossing: FOUR_TRACKS` chooses), an
alternative to the default, crosses the outputs on four tracks above the upper
`vdd` track, each output stepping just beside the axis and running on the
other's tracks to the image of its step, and its steps and stubs end with the
rows engine's gaps (`//framework_tests/private:strongarm_picture_test`). Against
three levels, with the parameter files, after layout (worst over the spec's
conditions; a sweep given the four tracks' layout generator, then a file of its
own; capacitances extracted, each output's wiring to everything):

|  | gf180mcuD three levels | four tracks | sky130A three levels | four tracks |
| -- | -- | -- | -- | -- |
| Cell | 13.46 × 17.15 µm, 230.8 µm² | 13.46 × 17.81 µm, 239.7 µm² | 9.89 × 15.075 µm, 149.1 µm² | 9.89 × 15.705 µm, 155.3 µm² |
| Worst decision | 667 ps | 687 ps | 376 ps | 389 ps |
| Energy per decision | 1.47 pJ | 1.49 pJ | 400 fJ | 403 fJ |
| Threshold without mismatch | 25 to 175 µV | -100 to 0 µV | -50 to 250 µV | -100 to 250 µV |
| clk to `outp` / `outn` | 550.2 / 550.2 aF | 586.6 / 586.6 aF | 668.7 / 668.8 aF | 712.5 / 712.5 aF |
| `outp` / `outn` to `vdd` | 795.5 / 801.3 aF | 856.5 / 855.4 aF | 757.4 / 760.6 aF | 826.2 / 825.5 aF |
| `outp` / `outn` to `vss` | 605.8 / 605.8 aF | 645.2 / 645.2 aF | 617.3 / 616.8 aF | 655.8 / 655.8 aF |
| `outp` to `outn` | 1.18 fF | 1.54 fF | 1.16 fF | 1.46 fF |
| Wiring, `outp` / `outn` | 3.37 / 3.38 fF | 3.87 / 3.87 fF | 3.63 / 3.64 fF | 4.08 / 4.08 fF |

Both pass DRC, LVS, the symmetry test and every expectation of the spec, with
orders on the layers where their items face (with orders on every layer, as at
first, the four tracks' cells were 18.21 and 16.545 µm tall). The four tracks
give the outputs the closer couplings to the supplies (1.1 and 0.8 aF apart to
`vdd`, against 5.8 and 3.3 aF), but cost each output 0.50 and 0.44 fF, 0.36 and
0.29 fF of it to the other output, decisions 3.0 and 3.3 % slower, 1.4 and 0.8 %
more energy and cells 3.8 and 4.2 % larger (two more lines of tracks). The
default still crosses on three levels. The four tracks' picture has the limits
above, and is chosen by the parameters (`output_crossing`), as the variant
`strongarm_four_tracks` chooses it. It draws the same sizes as the default, 19
of the 36 size variants that
`//framework_tests/private:strongarm_four_tracks_size_variants_golden` pins; the
variant's whole suite checks it at the parameter files' sizes, but for its Monte
Carlo and gradients, which it leaves unsimulated, as the block's own tests
measure the rows that both place, and which mark it unfinished. It kept the
clock from the outputs as the default did, and had a ceiling on that coupling of
its own, until both went with the dummy switches (see The clock and the
outputs): on gf180mcuD it coupled 565.0 aF of the clock into each output after
layout, over the block's ceiling of 540 aF, the three levels' regression limit,
so the variant stated its own by the same rule: halfway between the four tracks
after layout with the technique and without it, at the gaps that they draw with
it, rounded down to 10 aF. With it and without it they coupled 565.0 and 593.1
aF on gf180mcuD, so 570 aF, and 664.3 and 753.5 aF on sky130A, so 700 aF, where
the three levels couple 531.3 and 559.4 aF, and 630.7 and 717.7 aF, by which the
rule gives the block's 540 and 670 aF (a scratch probe of 2026-10-31, which drew
each with the layout's code and extracted it). Those are gf180mcuD's figures
before commit 5e67809eb: since its metal around the matched devices' first
via1s, the four tracks couple 596.5 aF with the technique and 621.9 aF without,
so 600 aF, 3.5 aF (0.6 %) within it, and the three levels 562.8 and 588.2 aF, so
570 aF, 7.2 aF (1.3 %) within it (see The metal around the matched first vias).
Before commit 5e67809eb, the four tracks kept 5.0 aF (0.9 %) within their
ceiling on gf180mcuD and 35.7 aF (5.1 %) on sky130A, against the 8.7 aF (1.6 %)
and 39.3 aF (5.9 %) that the three levels kept within the block's: a change that
adds 5 aF of the clock to either output on gf180mcuD fails them, and on sky130A
they keep 5.7 aF within the block's own 670 aF. Since two vias that one column
joins have no order, and rows stand for their own layers
(proposals/done/routing_pictures.md, gaps 4 and 5), the four tracks are each a
pitch of `m2` apart, the middle two too. The cells are now 14.86 × 19.34 and
11.16 × 14.895 µm (287.4 and 166.2 µm², the bounds in the variant's golden); the
table's figures are from before.

### Standing on the DAC

A fully differential SAR ADC's DAC is two capacitor arrays ([cdac](../cdac)),
mirror images, whose top plates are the comparator's inputs; the comparator
stands on them, its bottom edge on their top edges
([dac_comparator](../dac_comparator)). Each array's top plate is a column at one
side of its cell, which the array's own layout places, so that the arrays, the
left one mirrored, meet the inputs by abutment where the inputs are. So the
parameter files state where the inputs' pins stand along the bottom edge
(`input_offset`), as near the axis as the tail's column between them allows:
±0.59 µm on gf180mcuD (a pitch of `m3` at G13's relaxed space; at ±0.56 µm, a
pitch at the least, the three wires between the pins stand at the least space)
and ±0.65 µm on sky130A (the tail's column's via pads take more than sky130A's
0.6 µm pitch: at ±0.6 µm the lowering is infeasible). The arrays then stand 0.74
and 0.97 µm apart, where inputs falling from the pair's gates, at ±3.06 and
±2.32 µm, as the picture drew them before, would hold them 5.68 and 4.31 µm
apart.

The picture's inputs leave their gates' vias on `m2`, on a line below the
clock's track, for columns of their own (E and F) beside the tail's, which fall
over the tail row to the bottom edge where the parameters state; the channel
between the pair and the tail was 0.6 µm taller for the jogs, which the lowering
now derives (see The rows' gaps, below). The cell abuts its neighbours on every
side (`Layout.abut`): its shapes keep their margins from its edges, but for its
pins and its rails, which go on to its left and right edges (`←`, `→`), named as
ports, so that they are its supplies' pins there and continue into a neighbour's
rails. The four tracks' picture draws the same below its crossing
(`:strongarm_layout_test` keeps their lines alike).

Standing on the DAC costs area and little else. Against the picture before,
after layout, and before the clock was kept from the outputs (see below): the
cell is 14.86 × 17.99 µm (267 µm²) on gf180mcuD and 11.16 × 15.805 µm (176 µm²)
on sky130A, 16 and 20 % larger, for the margins and the jogs, within the spec's
limits; the worst decision moves by a picosecond (666 against 665 ps, 375
against 374 ps), and the energy is the same. The 3-sigma offset is 14.4 against
11.2 mV on gf180mcuD and 9.7 against 9.4 mV on sky130A. Each is estimated from
30 Monte Carlo samples of its own extraction, and the two layouts' samples
aren't paired: their extractions list the devices in different orders, so a
sample's seed gives different devices different values in each, and the
estimates are independent. gf180mcuD's ratio, 1.29, is within the 1.45 that two
independent estimates of one spread from 30 samples each allow at 95 %
confidence (the square root of F(29, 29)'s 97.5th percentile), and 14.4 mV is
within the spec's 30 mV.

### The clock and the outputs

Neither picture keeps the clock's metal from the outputs' beyond the rules'
spacing, and the spec bounds no coupling of the clock into them, as the user
chose on 2026-11-04 (decisions/blocks.md, "The StrongARM keeps its clock no
further from its outputs than the rules ask, ..."). With the dummy switches,
`clkb`'s track runs in the gates' channel between the clock's track and the
outputs' gate accesses, and takes most of the field that the spacing below kept
off them. The ceilings' re-derivation, by their rule, on the layouts with
one-finger reset switches, each drawn with the spacing and without it at the
gaps that it drew, and extracted (a scratch probe):

| Clock to each output | gf180mcuD | four tracks | sky130A | four tracks |
| -- | -- | -- | -- | -- |
| With the spacing | 488.4 aF | 522.3 aF | 582.9 aF | 595.6 aF |
| Without it | 492.6 aF | 526.5 aF | 587.3 aF | 600.1 aF |
| What it took | 4.2 aF | 4.2 aF | 4.4 aF | 4.5 aF |
| Before the dummies, what it took | 25.4 aF | 25.4 aF | 87.0 aF | 89.2 aF |
| The rule's ceiling (halfway, down to 10 aF) | 490 aF | 520 aF | 580 aF | 590 aF |
| The ceiling then | 570 aF | 600 aF | 670 aF | 700 aF |

The rule put three of the four ceilings below the coupling as drawn, for want of
4 aF. So the technique went, and with it the ceilings, the four tracks' own
requirements and the gap stated on gf180mcuD for the ceiling (see The rows'
gaps). The coupling as drawn now is in Dummy switches. What follows is how the
picture kept the clock from the outputs before the dummy switches, and what that
bought.

The picture stated `spacing("clk", ("outp", "outn"), times=2)`: on each metal
from `m2` up, the clock's metal stood at least twice the layer's least spacing
from the outputs', which the lowering kept and `finish` checked. They face in
two places: in the gates' channel, where the clock's gate track runs below the
outputs' gate accesses on `m2`, and on the axis, where the clock's column runs
between the outputs' trunks on `m3`. On gf180mcuD the trunks already stood 0.74
µm from the column, and the channel was 100 nm taller for the tracks, while the
rows' gaps were stated: the parameter files' sizes fit in 50 nm more, but twice
the reset switches' fingers, one of the size variants, needed 100, and the
picture drew every variant that it drew before; the lowering now derives the
channel (see The rows' gaps, below). On sky130A both fit as drawn, the trunks
moving from 0.315 to 0.6 µm from the column and the tracks from 0.15 to 0.29 µm
apart. Against the picture without it, at the gaps then stated (the table in The
rows' gaps has the layout as drawn now), after layout, the worst over the spec's
conditions:

| At the gaps stated before | gf180mcuD, without | with | sky130A, without | with |
| -- | -- | -- | -- | -- |
| Cell | 14.86 × 17.99 µm, 267.3 µm² | 14.86 × 18.09 µm, 268.8 µm² | 11.16 × 15.805 µm, 176.4 µm² | the same |
| Clock to `outp` / `outn` | 534.5 / 534.5 aF | 508.8 / 508.8 aF | 726.7 / 726.8 aF | 621.7 / 621.9 aF |
| `outp` to `outn` | 1151.7 aF | 1174.2 aF | 1127.0 aF | 1143.7 aF |
| `outp` / `outn` to `vss` | 592.8 / 592.9 aF | 610.9 / 610.9 aF | 570.5 / 570.0 aF | 611.7 / 611.2 aF |
| Worst decision | 666 ps | 668 ps | 373 ps | 375 ps |
| Energy per decision | 1.47 pJ | 1.47 pJ | 0.400 pJ | 0.399 pJ |
| Threshold without mismatch | 50 to 275 µV | 50 to 275 µV | -75 to 150 µV | -75 to 200 µV |

It takes 4.8 % (gf180mcuD) and 14.5 % (sky130A) of the clock's coupling to each
output, alike for both, which the offset doesn't follow: the clock is its own
image, and its two couplings differ by 0.2 aF at most either way. Some of it
moves to the outputs' other neighbours: each output has 18 and 41 aF more to
`vss`, and the two 22 and 17 aF more to each other. The rest of the clock's
coupling to each output, about 510 and 620 aF, is in the rows' own metal and
between layers, which a spacing doesn't reach. Each decision takes as much
energy on gf180mcuD and 0.25 % less on sky130A, and 2 ps longer on both, and the
threshold's bracket moves by two of its 25 µV steps on sky130A, all within the
spec's limits, in a cell 0.56 % larger on gf180mcuD. The 3-sigma offset is 15.0
against 14.4 mV on gf180mcuD (and 9.7 mV on sky130A either way), each from 30
Monte Carlo samples of its own extraction, which the spread of two such
estimates allows (see Standing on the DAC). The mirror bank, whose layout
shields `ibias`, keeps its shield as the block that exercises one, though a
spacing would buy it as little (its README, "The shield").

The spec rewarded it (`test_coupling`): a ceiling on the clock's coupling into
each output, 570 aF on gf180mcuD (540 aF before commit 5e67809eb) and 670 aF on
sky130A. The outputs are declared sensitive and are each other's images, and the
clock is its own, so their difference is nothing; the spec bounds each output's
alone (`Spec.coupling(net, difference=False)`), what the clock's swing of the
supply at each edge kicks both by, in reset and as they regenerate. It is a
regression ceiling that states the intent, as the double tail's are, not an
allocation of a decision's time or energy: halfway between the layout's coupling
and the picture's without the spacing, rounded down to 10 aF. On sky130A that is
670 aF, from 621.7 and 726.7 aF when it was set, and from the 630.7 and 717.7 aF
of 2026-10-31 too: the figures moved since, and the ceiling didn't. On gf180mcuD
it was 520 aF, from 508.8 and 534.5 aF, and was re-derived after step 8c, as the
user asked on 2026-10-31, as the matched rows' wider drain straps raised both:
at the gaps stated before, the jog's channel 1200 nm and the gates' 1100 nm, the
layout coupled 531.3 aF and the picture without the spacing 559.4 aF, each in
14.86 × 18.25 µm, so 540 aF (see The metal around the matched contacts). The
picture without the spacing failed the first ceilings by 14 and 57 aF, on that
test alone of the spec, and fails gf180mcuD's by 19.4 aF. The layout as drawn
before commit 5e67809eb, at its derived gaps, with the tap row between the latch
and the pair, and on gf180mcuD the gates' and the jog's channels bounded since
step 8c (see The rows' gaps, The metal around the matched contacts and The tap
row between the latch and the pair), couples 531.3 and 630.8 aF: it may drift by
8.7 aF (1.6 %) on gf180mcuD and 39.2 aF (5.9 %) on sky130A before it fails,
where before step 8c it could by 1.8 aF on gf180mcuD, and at the gaps stated
before by 11 and 48 aF. Since commit 5e67809eb it couples 562.8 aF on gf180mcuD,
7.2 aF (1.3 %) within its re-derived 570 aF (see The metal around the matched
first vias).

The four-track picture states the same spacing, on the same rows: at the gaps
stated before (see The rows' gaps), it took that picture's coupling from 568 to
542 aF on gf180mcuD and from 763 to 655 aF on sky130A, in a cell 0.1 µm higher
on gf180mcuD (277.1 µm²) and as large on sky130A (181.1 µm²). It passed the
whole spec on sky130A, deciding in 387 ps, and on gf180mcuD everything but the
ceiling, which it exceeded by 22 aF, deciding in 687 ps: its clock and outputs
stand as far apart on each layer as the default's, so what its crossing beside
the axis adds is between layers or further off than a spacing of twice the least
keeps.

### G13 clock metal

GF180MCU's default G13 drawing widens the clock's least-width metal and pads its
cuts' ends where room allows, as it does the rest of the cell's. The block
states no exception: the spec no longer bounds the clock's coupling into the
outputs, which the dummy switches' `clkb` left little to keep from them (see
"The clock and the outputs"). Before them, G13's wider clock metal had raised
that coupling past its ceiling, and the block kept the clock's `m2` at its least
width, and on the four tracks left out the clock's `m2` and `m3` end pads. Both
outputs remain mirror images.

### G13's relaxed spaces

On gf180mcuD the layout draws two nets' metal at G13's relaxed space, 10 % above
the least ([layout.md](../../docs/layout.md#g13-wider-lines-and-end-pads)). The
block states two exceptions. The PMOS row's steps keep the least wider-gate
region, `allow_min_space(layers="diff")`, in `place_strongarm`: DFM.11's longer
region at each of its ten steps would move its drains 90 nm out from the pair's,
and the picture keeps every row's x and joins those drains by columns over both
rows (A, I), which then can't keep their m3 apart. And the inputs' via2s, from
their m2 jogs to their m3 columns beside the tail's, keep one cut, declined in
`BUILD.bazel`: at the relaxed space a second cut finds no room, wherever the
pins stand (tried from 0.59 to 0.65 µm), and the inputs are gate nets that carry
no DC current. This is a regression from the layout before the relaxed spaces,
which drew them two cuts at the least space. The pins stand at ±0.59 µm (see
"Standing on the DAC").

The lowering keeps the room of DMF.5's end pads at its vias' cuts on `m2` and up
([decisions](../../docs/internal/decisions/routing.md#routing-statements), "The
lowering keeps the room of the end pad ..."). Both pictures state `no_end_pads`
for inp's, the tail's and inn's `m3` (`_END_PADS` in `strongarm_layout.py`):
those three lines end between the inputs' pins, 1.18 µm apart, the clock's
columns E and F over the pins and the tail's spine between them, and at the
relaxed space they leave no room for an end pad, so that the lowering found no
layout with the rooms kept; G13 found none there before either. The rooms make
the cells larger on gf180mcuD, the main one's from 292.2 to 324.6 µm² and the
four tracks' from 301.4 to 339.4 µm², for which the requirements raise the area
that the use allows from 321.25 to 345 µm² (`requirements/gf180mcuD.txtpb`): the
layout keeps the guideline by default. The gap between vss2 and the pair is
pinned at the least on gf180mcuD (`_GAPS`): `auto`, the solve derived it 30 nm
wider for the rooms, which stood M1's and M2's sources 0.42 µm from vss2, past
the 0.39 µm of a tap row stacked beside their row. At the least, the tail's
collector has room for its second cuts only with the rooms of M1's and M10's
drain collectors' ends above it released, so both pictures state `no_end_pads`
on `m2` at `pair.M1.d.sd.collect.via0` and `via2` and
`pair.M10.d.sd.collect.via0` and `via2`: every connection keeps two cuts and
M1's and M2's sources stand within 0.39 µm of vss2, for four padless ends.

### The rows' gaps

Every gap is `auto`, on both PDKs, since the ceiling on the clock's coupling
into the outputs went (see The clock and the outputs), and with it the one gap
that gf180mcuD stated for it, the jog's channel at least 1200 nm. Top to bottom,
the gaps are 100, 1330, 830, 160, 1285 and 160 nm on gf180mcuD and 65, 1390,
555, 65, 370 and 65 nm on sky130A; the jog's channel at 1200 nm would make
gf180mcuD's cell 301.4 rather than 295.7 µm². What follows is how they came to
be `auto`, and the stated gap.

Both pictures place the rows with their gaps `auto` (`place_strongarm`;
proposals/done/routing_pictures.md, gap 19): the lowering widens each to the
room that the routing needs, where they were stated before, found by trial. They
could be `auto` once Ledare held a picture's point that is its own image on its
axis (decisions/routing.md, "A point that is its own image is held on the
axis"): until then the clock's column on the axis stood where the solve's
tie-break put it, and at the gaps that `auto` derives on gf180mcuD that was
0.605 µm left of the axis, where the clock coupled 0.663 fF into `outn` and
0.502 fF into `outp`, so that the symmetry test failed and the threshold scan
found no transition. One gap was stated on gf180mcuD until the ceiling went, at
least 1.2 µm (since step 8c beside the gates' channel's 1.1 µm, under the
ceiling re-derived then: see The metal around the matched contacts), the channel
of the latch's drains and the clock's jog below the latch, above the pair and,
since the tap row between them (below), above the tap row, for the spec's
ceiling on the clock's coupling into each output: at the 790 nm that `auto`
derived there, and the 1000 nm that it derives with the tap row below the jog,
the clock's jog runs under the outputs' drain tracks at twice `m2`'s least
spacing, and the clock couples more than the ceiling allows, 535.8 and 535.1 aF,
before step 8c, against the ceiling of 520 aF then (decisions/blocks.md, "The
StrongARM's rows are as near as its routing lets them, ..."). On gf180mcuD,
before the tap row, each variant tried, `auto` but where stated, its cell, and
the clock's coupling into each output after layout, with what it leaves of the
ceiling of 520 aF:

| Gaps stated | Cell | Clock to each output | Left of the ceiling |
| -- | -- | -- | -- |
| None | 254.8 µm² | 535.8 aF | fails by 15.8 aF |
| The latch's and the pair's, at least 1000 nm | 257.9 µm² | 522.2 aF | fails by 2.2 aF |
| The latch's and the pair's, at least 1200 nm (drawn) | 260.9 µm² | 516.5 aF | 3.5 aF, 0.7 % |
| The latch's and the pair's, at least 1600 nm | 266.8 µm² | 508.6 aF | 11.4 aF, 2.2 % |
| The pair's and the tail's, at least 1200 nm | 262.0 µm² | 535.7 aF | fails by 15.7 aF |
| Both of those at least 1200 nm | 268.1 µm² | 507.8 aF | 12.2 aF, 2.3 % |
| None, with the spacing three times the least | 263.1 µm² | 516.4 aF | 3.6 aF, 0.7 %; the outputs 1208.1 aF to each other; doesn't draw on sky130A |
| All, as before | 268.8 µm² | 508.8 aF | 11.2 aF, 2.2 % |

The variant with the spacing at three times passes DRC, LVS, the symmetry test
and the spec on gf180mcuD, deciding in 670 ps, its clock's columns over 9.33 %
of each of the pair's gates, but on sky130A no gaps fit it: three times `m3`'s
spacing between the clock's column and each output's trunk doesn't fit between
the PMOS row's internal-node contacts. The rows as drawn, top to bottom, in nm,
before the tap row and after the gaps became `auto`:

|  | gf180mcuD, before | after | sky130A, before | after |
| -- | -- | -- | -- | -- |
| Gaps | 160, 1600, 1200, 1200, 160 | 160, 1550, 1200, 715, 160 | 65, 1300, 1300, 1200, 65 | 65, 1020, 640, 370, 65 |
| Cell | 14.86 × 18.09 µm, 268.8 µm² | 14.86 × 17.555 µm, 260.9 µm² | 11.16 × 15.805 µm, 176.4 µm² | 11.16 × 14.035 µm, 156.6 µm² |
| Four tracks' cell | 14.86 × 18.65 µm, 277.1 µm² | 14.86 × 18.115 µm, 269.2 µm² | 11.16 × 16.225 µm, 181.1 µm² | 11.16 × 14.455 µm, 161.3 µm² |
| The clock's columns C and D | ±0.56 µm | ±1.12 µm | ±0.63 µm | ±1.86 µm |
| Clock to `outp` / `outn` | 508.8 / 508.8 aF | 516.5 / 516.5 aF | 621.7 / 621.9 aF | 633.0 / 633.2 aF |
| Clock to each input | 116.9 aF | 150.9 aF | 224.9 aF | 402.8 aF |
| `outp` to `outn` | 1174.2 aF | 1169.6 aF | 1143.7 aF | 1113.1 aF |
| Drawing the layout, CPU (lowerings) | 4.1 s (2) | 7.1 s (9) | 5.0 s (2) | 8.6 s (18) |

The cell is 3.0 % smaller on gf180mcuD and 11.2 % on sky130A. The clock's
columns C and D move out from beside the tail's column: the channel between the
pair and the tail no longer holds their feet above the inputs' columns E and F,
so they stand left and right of them, on gf180mcuD between the pair's gates,
which no other net's metal crosses now, and on sky130A beyond the outputs'
trunks, kept off the pair's gates within MP.10's 1 % (see Matching). The clock
couples more to each input, alike on both sides, which moves their common mode
and not their difference. The drawing's time is the least of six in one session;
the derived gaps take a lowering for each step that widens them.

### The metal around the matched contacts

Since step 8c of
[proposals/done/signoff.md](../../docs/proposals/done/signoff.md), the rows
enclose every contact of a matched transistor by 0.12 µm of m1 on every side on
gf180mcuD, its sources', drains' and gates', as GF180MCU's CO.6iii asks "for
minimum contact resistance variation", and every transistor of the StrongARM is
in a matched group: the drain and source straps over one contact column are 0.46
µm wide, where they were 0.26 µm, and so are the heads' pads, 0.46 µm tall. Two
of its gaps on gf180mcuD are stated for them (`place_strongarm`;
decisions/blocks.md, "The StrongARM's rows are as near as its routing lets them,
..."):

- the gates' channel, between the PMOS row and the latch, at least 1100 nm (no
  longer bound since commit 5e67809eb, whose first via1s' pads widen that
  channel to 1410 nm): the latch's `outp` head, 0.46 µm wide at x -0.745,
  reaches 15 nm under the PMOS row's `outp` gate access, whose landing stands in
  its contact's lane at x -0.40, and with the gap `auto` it stood less than m1's
  spacing below that landing's pad, a notch of one net 15 nm across that no fill
  so narrow may close; at 1000 nm it remained, at 1100 nm the latch stands m1's
  spacing below it. The landing can't move across, and the one picture edit
  tried, a line inserted by the picture-edit tool, which keeps what the picture
  says, didn't move it up;
- the channel of the latch's drains and the clock's jog, between the latch and
  `vss2`, at least 1200 nm, as before: the outputs' wider drain straps couple
  more into the clock's jog, so the ceiling on that coupling was re-derived, 540
  aF (see The clock and the outputs), and 1200 nm leaves 8.7 aF within it, at
  least the 1.8 aF that the block had before step 8c, 100 nm clear of the step
  below; since commit 5e67809eb, 570 aF and 7.2 aF (see The metal around the
  matched first vias).

The clock's coupling into each output after layout, on gf180mcuD, with the
gates' channel at 1100 nm, against the ceiling of 540 aF, before commit
5e67809eb:

| Latch to `vss2` | Clock to each output | Left of the ceiling | Cell |
| -- | -- | -- | -- |
| 1000 nm, as `auto` derives | 549.7 aF | fails by 9.7 aF | 14.86 × 18.05 µm, 268.2 µm² |
| 1050 nm | 546.8 aF | fails by 6.8 aF | 14.86 × 18.10 µm, 269.0 µm² |
| 1075 nm | 545.5 aF | fails by 5.5 aF | 14.86 × 18.125 µm, 269.3 µm² |
| 1085 nm | 545.0 aF | fails by 5.0 aF | 14.86 × 18.135 µm, 269.5 µm² |
| 1095 nm | 544.5 aF | fails by 4.5 aF | 14.86 × 18.145 µm, 269.6 µm² |
| 1100 nm | 534.8 aF | 5.2 aF, 1.0 % | 14.86 × 18.15 µm, 269.7 µm² |
| 1150 nm | 533.0 aF | 7.0 aF, 1.3 % | 14.86 × 18.20 µm, 270.5 µm² |
| 1195 nm | 531.5 aF | 8.5 aF, 1.6 % | 14.86 × 18.245 µm, 271.1 µm² |
| 1200 nm (drawn) | 531.3 aF | 8.7 aF, 1.6 % | 14.86 × 18.25 µm, 271.2 µm² |
| 1200 nm, without the spacing | 559.4 aF | fails by 19.4 aF | 14.86 × 18.25 µm, 271.2 µm² |

The coupling drops by 9.7 aF from 1095 to 1100 nm, a step that a small change
near the jog may move, and falls smoothly above it. So the gap stayed 1200 nm,
100 nm clear of the step, rather than 1100 nm, on it, where 5 nm less fails by
4.5 aF, more fragile than the smooth 1.8 aF that the block had; 1150 nm is clear
of it too, but 1200 nm leaves the gap as it was, so that step 8c changed the
ceiling alone. A change near the jog measures this gap again. Before step 8c, at
1200 nm, the clock coupled 518.2 aF, 1.8 aF within the ceiling of then, 520 aF;
under the matched rows, before the ceiling was re-derived, 1900 nm kept that
margin, 518.2 aF in 281.6 µm² (1350 nm, 527.2 aF; 1800 nm, 519.4 aF; 2100 nm,
516.2 aF, so 0.027 aF a nm from 1200 to 1350 nm and 0.010 from 1900 to 2100,
where the 790 to 1200 nm before the matched contacts' metal fell by about 0.085
aF a nm). The cell is 0.9 % larger on gf180mcuD than before step 8c, 0.155 µm
taller, within the area limit of 321 µm², and the four tracks' cell 14.86 ×
18.81 µm, 279.5 µm², 0.8 % larger; the DAC comparator, which places the cell,
0.18 % larger. After layout its worst decision is 679.9 rather than 667.5 ps,
and its energy at most 1.49 rather than 1.473 pJ (its qualification table).
Sources and drains alone, sparing the heads, which CO.6iii doesn't, coupled
528.5 aF at 1200 nm. The spacing at three times the least, with the channel at
1200 nm, doesn't draw. On sky130A, which answers the hazard unchecked, nothing
changes.

### The metal around the matched first vias

Since commit 5e67809eb every first via1 on the metal of a matched device's net
is enclosed by 0.12 µm of `m1` and `m2` on every side, GF180MCU's Vn.3iii and
Vn.4iii, as the user decided on 2026-10-31: those on the matched straps and
heads, the gate accesses' and the outputs' collectors', those at the escapes'
ends and those on the rails that the routing joins to the matched sources, their
pads 0.5 µm square
([decisions/routing.md](../../docs/internal/decisions/routing.md)). The rows
keep room for them beside the matched straps, and a tap row's rail on a matched
net is 0.50 µm tall
([decisions/rows.md](../../docs/internal/decisions/rows.md)): the PMOS row's two
`outp` collectors on neighbouring straps, 0.69 µm apart, didn't draw without it.

The clock's columns C and D then stood 0.56 µm from the axis, over the input
pair's gates, 9.33 % of each member's gate area under the clock's `m3`, past the
matching test's 1 %: `draw` kept the jog's vias below the outputs' collectors'
vias by line, as their pads now face, and no longer added the order between C's
foot and the input's column E's top that had held C 1.12 µm from it. The clock's
metal is kept three times each layer's least spacing from the tail's on
gf180mcuD (`_CLOCK_COLUMNS` in strongarm_layout.py), which stands them at 1.12
µm again, over the drains, in both pictures.

The outputs' own first vias' pads couple more of the clock into them: with the
columns off the gates, 562.8 aF into each output at the jog's 1200 nm, and at
1350 nm 558.2 aF against 526.7 aF with the outputs' first vias at the layers'
own enclosures, their latch gates' vias 16.1 aF of the difference, the latch's
drains' 7.5 aF and the PMOS row's drains' 7.0 aF. So the ceiling was re-derived
by its rule at the gaps drawn, 100, 1410, 1200, 160, 875 and 160 nm, halfway
between 562.8 and 588.2 aF without the spacing, 570 aF, and the four tracks'
halfway between 596.5 and 621.9 aF, 600 aF (in the requirement files then); the
figures without the spacing are a scratch probe's, which drew the layout with
the technique left out and the gaps pinned. The jog's channel stayed at least
1200 nm, the gap that it had before, which kept the three levels 7.2 aF (1.3 %)
within their ceiling, at least the 1.8 aF that the block had before step 8c, and
the four tracks 3.5 aF (0.6 %), the rule's rounding; the gates' channel, which
the first vias' pads widen to 1410 nm, needs no bound:

| Latch to `vss2` | Three levels | Four tracks |
| -- | -- | -- |
| 1110 nm (`auto`) | 566.2 aF | 599.9 aF |
| 1200 nm (drawn) | 562.8 aF | 596.5 aF |
| 1350 nm | 558.2 aF | 591.9 aF |
| 1800 nm | 549.8 aF | 583.5 aF |
| 2400 nm | 543.9 aF | 577.6 aF |
| 3000 nm | 540.6 aF | 574.3 aF |

The cell is 14.86 × 18.78 µm, 279.1 µm², 2.9 % more than before commit
5e67809eb, within the 321 µm² limit; the four tracks' 14.86 × 19.34 µm, 287.4
µm²; the DAC comparator, which places the cell, 0.60 % larger. After layout its
worst decision takes 691.2 ps, against 679.9 ps before, and its energy at most
1.505 pJ, against 1.49 pJ (its qualification table). On sky130A nothing changes.

### Matched cuts

On sky130A the three levels draw TCONOVLP, SkyWater's 0.12 µm of li around a
matched device's mcons ([pdk_rules.md](../../docs/proposals/done/pdk_rules.md),
G22): the cell is 176.90 µm² rather than 177.41 µm², as a matched strap's mcons
stand 0.12 µm inside its ends and its `m1` with them, and after layout its
threshold's half-width is 112.5 µV against the spec's 150 µV. The four tracks
decline it: `BUILD.bazel` states `no_matched_enclosures` for the variant on
sky130A, so its matched devices' cuts keep li's own enclosure, as before G22,
and the sign-off table's matched cuts' line reads Not followed, accepting them.
Drawn by the figure, its cell was 174.86 µm² rather than 175.37 µm², but the
extracted comparator remembered its last decision: the threshold scan's fine
stage, after a cycle at +1 mV, decided +1 at every input from -0.5 to +1 mV,
below where the coarse stage had found the threshold, so that none could be
found and its post-layout simulations couldn't be planned. Keeping the li off
the gates, which cost the three levels' cell 18 %, didn't help. At li's own
enclosure its threshold's half-width is 137.5 µV, 12.5 µV from the spec's 150 µV
guard (see Systematic offset and numerical refinement).

### The tap row between the latch and the pair

sky130A holds its blocks to 6 µm from a diffusion's furthest point to its tap,
SkyWater's distance where the chip doesn't mark them low tap density
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 4).
With the ground's tap alone below the tail, the NMOS latch was 7.851 µm from it,
beyond that; a substrate tap row between the latch and the pair, `vss2`, holds
it and the pair within reach of a tap (its diagram's `vss2` rail). It stands
below the clock's jog, so the channel above it holds what the channel between
the latch and the pair held, the internal nodes' and the outputs' drain tracks
and the jog, with the gap that gf180mcuD states (see The rows' gaps); A, B, C
and D cross its rail on `m3`, and two `m2` columns of `vss` at the cell's sides,
beyond the pair's ends, join it to the ground's rail, landing on each beyond its
bracket. The block has one stick diagram for both PDKs, so gf180mcuD, whose 20
µm the ground's tap met, has the row too (decisions/blocks.md, "The StrongARM's
diagram has a tap row between the latch and the pair, ..."). sky130A's
descriptor gives its 6 µm, by which the rows and the lowering draw the diagram's
cells, the four tracks' too, and the sign-off test holds the block's.

Each row's furthest point from its taps, by the sign-off check's module
(`:strongarm_<pdk>_signoff` reports the worst):

| Row | sky130A, before | after | gf180mcuD, before | after |
| -- | -- | -- | -- | -- |
| PMOS | 1.275 µm | 1.275 µm | 2.465 µm | 2.465 µm |
| Latch (M3, M4) | **7.851 µm, 1.31 of 6** | **2.303 µm, 0.38 of 6** | **8.739 µm, 0.44 of 20** | **2.504 µm, 0.13 of 20** |
| Pair (M1, M2) | 5.561 µm | 2.285 µm | 6.100 µm | 2.466 µm |
| Tail (M0) | 2.274 µm | 2.274 µm | 2.465 µm | 2.465 µm |

What it costs, after layout, before step 8c's metal around the matched contacts
(above):

|  | gf180mcuD, before | after | sky130A, before | after |
| -- | -- | -- | -- | -- |
| Gaps, nm | 160, 1550, 1200, 715, 160 | 160, 1550, 1200, 160, 715, 160 | 65, 1020, 640, 370, 65 | 65, 1020, 695, 65, 370, 65 |
| Cell | 14.86 × 17.555 µm, 260.9 µm² | 14.86 × 18.095 µm, 268.9 µm² | 11.16 × 14.035 µm, 156.6 µm² | 11.16 × 14.475 µm, 161.5 µm² |
| Four tracks' cell | 14.86 × 18.115 µm, 269.2 µm² | 14.86 × 18.655 µm, 277.2 µm² | 11.16 × 14.455 µm, 161.3 µm² | 11.16 × 14.895 µm, 166.2 µm² |
| Clock to `outp` / `outn` | 516.5 / 516.5 aF | 518.2 / 518.2 aF | 633.0 / 633.2 aF | 630.7 / 630.8 aF |
| `outp` / `outn` to `vss` | 606.3 / 606.4 aF | 629.2 / 629.3 aF | 578.5 / 578.0 aF | 613.5 / 613.0 aF |
| Each internal node's coupling | 1.90 fF | 2.05 fF | 3.77 fF | 3.93 fF |
| Each input's coupling | 2.64 fF | 2.74 fF | 3.39 fF | 3.55 fF |
| Extracted resistors | 144 | 148 | 834 | 1017 |
| Worst decision | 667.1 ps | 667.5 ps | 374.5 ps | 374.6 ps |
| Energy per decision, at most | 1.468 pJ | 1.473 pJ | 402.2 fJ | 403.6 fJ |
| Offset per threshold gradient | 6.34 µm | 6.341 µm | 4.702 µm | 4.701 µm |
| Offset per current-factor gradient | 9.525 µV per %/mm | 9.634 µV per %/mm | 2.047 µV per %/mm | 2.087 µV per %/mm |

(A net's coupling is the sum of its capacitances to every other net in the
extracted netlist.) Each cell is 3.1 % larger, 0.54 µm taller on gf180mcuD and
0.44 µm on sky130A, and as wide: the columns of `vss` stand beyond the pair's
ends within the width that the cell had. The rail and the columns add to the
NMOS nets' coupling to `vss`, on gf180mcuD and sky130A the inputs' 124 and 204
aF each, the internal nodes' 163 and 225 aF, the outputs' 23 and 35 aF, and take
some of the clock's coupling to the inputs and the internal nodes, and of the
outputs' to the inputs; the clock's to each output moves by 1.7 aF on gf180mcuD
and -2.3 aF on sky130A, where the jog's channel is 55 nm taller. Every
expectation of the spec passes on both PDKs; the offsets, the thresholds without
mismatch and the decisions' correctness are the same to their last digit. The
orders that `draw` completes fall from 85 to 24 on gf180mcuD and from 83 to 32
on sky130A, as the rail stands between the jog and the pair's collectors, whose
vias and buses below the jog were most of them. The electromigration and voltage
tests find what they found before.

Where else one tap row could stand, which one picture draws on both PDKs alike:

- Between the outputs' drain tracks and the jog, so that the rail would stand
  between the clock and the outputs: it would change what the stated gap on
  gf180mcuD is for, which the spec's ceiling set where the jog runs under the
  outputs' tracks.
- Between the PMOS row and the latch, in the gates' channel: the outputs' trunks
  and gates' columns (N, P, G, H) would cross its rail, and the columns of `vss`
  would run from there past the latch and the pair.
- Below the inputs' tracks, above the tail: the clock reaches the tail's gate on
  `m1` from its track, which can't cross the rail's `m1`, and by the rows'
  heights the latch would stand about 5 µm from it on sky130A, where the rail
  between it and the pair holds it at 2.3 µm.

The columns of `vss` are `m2` rather than `m3`, the other columns' layer, only
to work around a gap in the picture tests
([framework_feedback.md](../../docs/proposals/framework_feedback.md), "The edits
check misses an order that a row's bracket implies"). On `m3` they draw cells of
the same size, but the edits check of
`//framework_tests/private:strongarm_picture_test` reports a line inserted
between `vss2` and the pair as changing the routing: it gains an order on `m3`
between a column of `vss` and A's (B's) column, which the pair's bracket between
them already implies, as the inserted line draws the same cell on both PDKs and
`draw` completes no order on the columns of `vss` on either layer. What `m2`
costs, by the extractions with the columns on each layer, before step 8c's metal
around the matched contacts:

|  | gf180mcuD, `m2` | `m3` | sky130A, `m2` | `m3` |
| -- | -- | -- | -- | -- |
| Each input to `vss` | 1717.8 aF | 1686.7 aF | 1714.4 aF | 1684.4 aF |
| The clock to `vss` | 1053.4 aF | 1011.1 aF | 1486.6 aF | 1426.2 aF |
| The clock into each output | 518.2 aF | 518.2 aF | 630.7 / 630.8 aF | 630.7 / 630.8 aF |

So each input couples 30 to 31 aF more to `vss`, 1.8 % more, and the clock 42
and 60 aF more, 4.2 % more, and the clock's coupling into each output, which
gf180mcuD's ceiling bounds (520 aF then), is the same. The columns go back to
`m3` once the check counts what the bracket implies.

## Post-layout

The layout, the picture's, passes DRC, LVS, the symmetry test and the matching
test on both PDKs. Its two halves are mirror images, except where the outputs
cross over to the other side's latch gates, above the rows, on three levels
between two `vdd` tracks, `outn`'s route `outp`'s turned half a turn. The
[electrical contract](#electrical-contract-and-crossing-choice) allows unequal
output-to-supply capacitances and retains the other mirror comparisons; here the
outputs' to `vdd` differ by at most 29.2 aF (sky130A's three levels) and to
`vss` by 3.8 aF. Each output has one pin, its trunk from its crossing track up
to the top edge, each input one from its jog beside the tail's column down to
the bottom edge, where the parameters state, the clock one on the axis from the
PMOS row's gates to the top edge, `clkb` two, its columns at the PMOS row's ends
from its track in the gates' channel to the top edge, and each supply two, its
rail's ends at the left and right edges.

The current worst cases over each test's conditions, before and after layout,
are in its qualification table, which this renders from the spec checks'
reports, building them first
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
The area and gradients are the picture's, after layout alone: the check before
layout leaves their tests to the check after layout.

```sh
bazel run //blocks/strongarm:strongarm_qualification_table
```

### Magic 8.3.703 qualification

With Magic 8.3.703 and the companion PDK capacitance coefficients, the former 4
µm GF180MCU tail exceeds the unchanged 1.8875 pJ energy budget in both
crossings. The tail is now 2 µm, still in two fingers. The input pair, reset
devices, dummy ratios, routing and requirements stay fixed. The smaller tail
reduces clock loading and evaluation current, trading some speed for energy.
Measured on November 18, 2026, through the normal block checks:

| GF180MCU, extracted | Three levels | Four tracks | Limit |
| -- | -: | -: | -: |
| Energy with the former 4 µm tail (pJ) | 1.90832 | 1.96977 | 1.8875 |
| Energy with the 2 µm tail (pJ) | 1.76642 | 1.82352 | 1.8875 |
| Decision time with the former tail (ps) | 908.5 | 980.6 | 1500 |
| Decision time with the 2 µm tail (ps) | 970.2 | 1045.0 | 1500 |
| Area with the 2 µm tail (µm²) | 292.23 | 301.36 | 321.25 |
| Threshold bracket half-width (µV) | 3.125 | 12.5 | 150 |
| Offset 3σ, one-sided 95% bound (mV) | 19.75 | Unsimulated | 30 |

These results include Ledare's rough diffusion-stress estimate using SKY130
coefficients and its estimate of uncovered diffusion resistance (up to 510 mΩ
per terminal here). GF180MCU's model cards disable their native layout-stress
coefficients; these estimates are not independently calibrated GF180MCU data.

All 34 GF180MCU checks pass, including both schematic and extracted specs, DRC,
LVS, symmetry, matching, electromigration and the existing voltage and guideline
listings. The default's mismatch and gradient checks pass; the four-track
variant retains its declared unsimulated mismatch and gradients. The integration
run also passes all **193 tests** covering the GF180MCU checks, shared StrongARM
tests, DAC-comparator parent and framework tests. All six affected drawing
goldens are refreshed; their existing failure lists are unchanged.

The 2.5 µm tail's four-track screen took 1.86869 pJ and 1017.1 ps, leaving less
energy margin. Initial three-level screens at 3.5 and 3 µm took 1.87686 and
1.85191 pJ. The selected 2 µm tail retains 35% and 30% timing margin in the two
layouts and 6.4% and 3.4% energy margin. No GF180MCU listing or requirement was
relaxed in that sizing change. The separate SKY130 timing relaxation above
changes no geometry. The
[upgrade report](../../third_party/magic/upgrade-8.3.703.md) keeps the
fixed-layout comparisons separate from these sizing changes.

The comparisons below record the earlier `auto` layout and the experiments that
led to it.

The worst decisions are at ss and 125 °C on both PDKs, with a common mode of 0.8
of the supply on gf180mcuD and 0.5 on sky130A. The offsets are at tt, 27 °C and
half the supply (see "Spec" for other common modes). At the gaps stated before
(see The rows' gaps), the cell decided in 668 and 375 ps with 1.47 and 0.399 pJ,
its clock coupled 508.8 and 621.7 aF into each output, and its 3-sigma offset
was 15.0 and 9.7 mV, its mean 0.14 and 0.27 mV, each from 30 Monte Carlo samples
of its own extraction, which deal the samples' random numbers to other devices
once the geometry changes (see Standing on the DAC); its thresholds without
mismatch were the same. Since a run meets its minimum area with the pads at its
ends (proposals/done/routing_pictures.md, gap 9), the outputs' columns stand
nearer the contacts that they land on on sky130A, in the same cell, which
decided in 375 ps before, its threshold without mismatch -75 to 200 µV; without
the clock kept from the outputs, the cell decided in 666 and 373 ps (see The
clock and the outputs). Before it stood on the DAC, the picture decided in 665
and 374 ps, in 229.5 and 147 µm² (see Standing on the DAC). The rows-engine
layout, at the same parameters, decided in 653 and 386 ps after layout, in 241
and 155 µm² (see The picture's layout); with every pin over the cell's height,
as the critique and the findings below measure it, it took 715 and 398 ps (see
"Pins").

## Electromigration

The electromigration test (`:strongarm_<pdk>_electromigration`) holds the
layout's wires and cuts to the PDK's limits over the activities that the spec
declares (`@activity`), at every corner and 0.9, 1.0 and 1.1 of the supply
(1.083 on sky130A), at the SAR ADC's chip's temperature (`SAR_ADC`'s `lifetime`:
125 °C on gf180mcuD, 90 °C on sky130A): the comparator clocked without pause at
its use's clock, deciding the smallest input every cycle, positive or negative,
at half the supply or at 0.8 of it, the ends of its input range. A run of one
decision is what a conversion near a full scale makes, and the most that a
side's nodes and output carry, as each decision discharges one side, which the
next reset charges again from the supply; both signs, as the layout isn't
symmetric, and both ends of the range, though the supply current is the larger
at 0.8 of the supply, at tt and the nominal supply 63 against 47 µA on gf180mcuD
and 73 against 48 µA on sky130A. Each activity's transient runs two periods: the
first from the initial operating point, which resets nothing, and the second,
which the test measures, periodic, a third period's supply current the same
within 0.004 % at every condition of gf180mcuD and three of sky130A's (a scratch
probe).

The smallest input's runs steer the latch, but hardly the input pair, whose
sides discharge nearly alike until the latch regenerates. The inputs are a
differential pair (`M1`/`M2`), so the spec says which of its hooks hold each
input above the other (decisions/specs.md, "A block with a differential pair at
its inputs declares its steered states, ..."): two more activities, a run of a
large input of each sign (`large_positive_at_0_8_of_supply`,
`@activity(steered="inp")`, and `large_negative_at_0_8_of_supply`,
`steered="inn"`), the inputs 0.4 of the supply apart at the top of the input
range, 0.6 and 1.0 of it, the most that the supply allows there, where a SAR's
residue is up to half the supply. A large input sends the tail through one side
from the clock's edge, faster, which raises the RMS of the tail's wires on
sky130A. That end bounds the other: at half the supply, the inputs half of it
apart, no wire carried more than at 0.8 or in the smallest input's runs (a
measurement with both ends declared).

Sign-off simulates the block's extraction since 2026-12
([decisions/signoff.md](../../docs/internal/decisions/signoff.md#the-electromigration-test),
"Sign-off simulates the netlist that a target's spec check simulates after
layout ..."): the wiring's capacitance is much of what the comparator charges,
so its wires carry more than on the schematic, most on gf180mcuD. After layout:

| Worst, of its limit | gf180mcuD, 125 °C | sky130A, 90 °C |
| -- | -- | -- |
| The block | 0.56: `vss`'s `m1`, 0.26 µm, 0.375 mA/µm on average, at ff and 1.1 of the supply, deciding positive at 0.8 of it | 0.24: the tail's `m2`, 0.14 µm, 1.44 mA/µm RMS, at ff and 1.083, a large input negative at 0.8 |
| Next | 0.52: the tail's `m3` column, 0.28 µm, 0.348 mA/µm, deciding positive at 0.8 | 0.20: `vss`'s `m1`, 0.14 µm, 1.22 mA/µm RMS, at fs, a large input positive at 0.8 |

On the schematic:

| Worst, of its limit, as the diagram draws it | gf180mcuD, 125 °C | sky130A, 90 °C |
| -- | -- | -- |
| The block | 0.44: `vss`'s `m1`, 0.26 µm, 0.297 mA/µm on average, its pins joined, at ff and 1.1 of the supply, deciding negative at 0.8 of it | 0.23: the tail's `m2`, 0.14 µm, 1.40 mA/µm RMS, at ff and 1.083, a large input negative at 0.8 |
| Next | 0.41: the tail's `m3` column, 0.28 µm, 0.276 mA/µm, deciding negative at 0.8 | 0.21: `vss`'s `m1`, 0.14 µm, 1.28 mA/µm RMS, at fs, a large input negative at 0.8 |
| Where the large input moves most | `M1.d`'s and `M10.d`'s `via2` 0.29 and `m3` 0.25; `vdd`'s `m1` 0.25; the tail's `m2` 0.21 | `inp`'s `m2`, its kickback, and `vdd`'s `m1`, 0.16 |

The picture's worst were the tail's `m1` source stub on gf180mcuD, 0.50, where
it met `vss`'s 0.38 µm rail, and its one `via2`, 0.43, and the tail's `m2` on
sky130A, 0.29, and its `m1` source stub, 0.26.

So the layout passes, and lists no electromigration shortfall in
`strongarm_exceptions.txtpb`. The test's pool simulates 90 transients a PDK,
12.5 s of CPU each on sky130A before commit 69ae9a662, most of it loading the
models, and 0.43 s on gf180mcuD. The test solves every time of the six
activities' periods: 39 s on gf180mcuD and 57 s on sky130A at a load of 7 to 14,
54 and 69 s at a suite's load near 40, so its size is medium (BUILD.bazel).

After layout, over the same activities, the voltage test finds 34 items beyond
their figures on gf180mcuD, the worst M4's gate to body, 3.775 V, 1.04 of 3.63
V, and 62 on sky130A, the same at 2.049 V, 1.05 of 1.95 V. Beside the five nodes
below, `vdd` puts 8 there on gf180mcuD, by at most 1.4 %: the reset switches'
and the dummies' n-well, behind the well's and its wiring's resistance; and on
sky130A `clkb` 4, at the dummies' gates, by at most 1.7 %, and `vss` 2, by 0.3
%. `strongarm_exceptions.txtpb` lists them, and for the four tracks on sky130A
`vdd`, by 0.1 %.

On the schematic, the voltage test found 26 items beyond their figures on
gf180mcuD and 50 on sky130A, every one beyond them at 1.1 of the supply alone,
where nodes overshoot the rails: the worst the outputs kicked to 3.719 V, 1.02
of 3.63 V, and to 2.040 V, 1.05 of 1.95 V. No PMOS junction is forward-biased
past its figure, SKY130's 0.1 V on sky130A and on gf180mcuD Ledare's rough
estimate of a junction's forward bias, 0.3 V, which GF180MCU gives no figure of:
the worst are 0.089 V on gf180mcuD, 0.299 of it, and 0.090 V on sky130A, where
without the dummy switches the reset switches' drains reached 0.25 and 0.36 V
(see "Dummy switches"). `strongarm_exceptions.txtpb` lists the five nodes that
put them there on each PDK, each with a bound on its overshoots, two pairs of
mirror images and the tail: the outputs `outp` and `outn`, 6 items each on
gf180mcuD and 11 each on sky130A, and 4 more, the latch's gates to their drains,
between the two, as far in the mirror-image activities that kick one or the
other, which either covers (decisions/signoff.md, "A finding keeps every node
that may put it where it is worst, ..."); the input pair's drains, `M1.d` and
`M10.d`, 2 each and 10 each, and 4 and 2 more that one of them shares with an
output, kicked to −0.015 and −0.029 V; and `tail`, 2 on each, to −0.026 and
−0.039 V (each layout's report, with gf180mcuD's internal dummies at twice M9's
width). They depend on the activities' ideal clock edges, 2 % of a period, as no
use states what drives the clock, and a gate's edge adds items: driven by the
buffer, the clock gave 31 and 50 before the dummy switches (a probe;
proposals/done/signoff.md, step 7), so the listing is no bound.

## Matching

The schematic's matched groups (`intents` in `strongarm.schi`; see "Matching
helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)):

- the input pair M1 and M2, precise, as a comparator's input pair is: its
  mismatch is most of the offset at half the supply (four times the pair's area
  halved the 3-sigma offset on sky130A, from 20.2 to 10.6 mV; see Sizes);
- the NMOS latch M3 and M4 and the PMOS latch M5 and M6, moderate, as a latch
  is: its mismatch is a fair part of the offset at a high common mode, where the
  decision waits on its regeneration (on gf180mcuD, a 2 µm NMOS latch rather
  than 1 µm took the offset at 0.8 of the supply from 45.2 to 26.3 mV; see
  Sizes);
- the reset switches M7 and M8, and M9 and M10, minimal: they are off while the
  comparator decides, and only bring the nodes back to the supply in between.

What the layout meets (`:strongarm_<pdk>_matching`, gf180mcuD / sky130A; the
rules each group falls short of are those that `strongarm_exceptions.txtpb`
lists):

| Group | Level | Meets | Falls short of |
| -- | -- | -- | -- |
| M1, M2 | precise | minimal | interdigitation and common centroid (centroids 6.12 / 4.64 µm apart, 0.55 / 0.53 of the group's extent), dummies; on gf180mcuD non-minimum size (L 0.5 µm, 1.79 times its least) |
| M3, M4 | moderate | minimal | current direction, interdigitation, dummies; non-minimum size, on gf180mcuD by MP.9 (L 0.28 µm, its least) and on sky130A by Ledare's rough estimate of it (L 0.15 µm, its least) |
| M5, M6 | moderate | minimal | current direction, interdigitation; dummies and non-minimum size (L 0.28 µm) on gf180mcuD; non-minimum size on sky130A by Ledare's rough estimate (L 0.15 µm, its least) |
| M7, M8; M9, M10 | minimal | minimal |  |

The pair is the plain mirrored pair of the drawn picture, which the parameter
files stated until the field went with the rows-engine layout. With the pins
that they chose, the quad wanted decided in 588 ps on sky130A crossing above the
rows, too slow at 1 of the 20 conditions (880 ps, too slow at 5, with every pin
over the cell's height: see Layout), and in 405 ps crossing next to it, which
the parameters offered, 4.9 % later than the plain pair in twice the area, over
the area limit, for an offset under the gradients that the specs assume that the
plain pair keeps to 1.6 % of its limit (see "The quad, crossing next to it",
Gradients and "Plain pair or quad"). On gf180mcuD the pair's six fingers each
can't be split between a quad's four places. Its outermost fingers end the row's
diffusion: the layout doesn't put the rows' dummies there
(`row(..., dummies=1)`, step 6 of
[proposals/done/matching.md](../../docs/proposals/done/matching.md)). With a
dummy at each end of every row the pair meets the dummies rule, but its row ends
on `tail` and the latches' rows on the internal nodes `M1.d` and `M10.d`, so the
dummies' gates are routed to the supplies, their diffusion loads those nodes,
every row turns the other way, and the cell is 22 % larger on sky130A (26 % on
gf180mcuD), for a decision that the spec times (measured on the rows-engine
layout); the NMOS latch's single fingers would still end their runs at the axis.
In the picture, the default, the clock's columns C and D rise over the pair from
the tail's gate to the PMOS row's, which the lowering keeps off its gates, as
the pair asks for no unrelated conductors (decisions/routing.md, "The lowering
keeps other nets' routing off the gates of a matched group that asks for no
unrelated conductors ..."): between them on both PDKs, within the rule's 1 %
(over 5.42 % of each one's gate area on sky130A before, and at the gaps stated
before `auto`, 9.33 % and 2.5 %); the picture keeps no columns clear and refuses
the pair kept clear, which it can't state on either PDK, as its text draws the
columns within the pair's brackets. In the rows-engine layout, which the rest of
this paragraph is about, other nets' columns run over its gates: on sky130A the
clock's and `vdd`'s, over 12.5 % of each one's gate area (the clock's, an
aggressor beside the inputs, over 1.04 %), and on gf180mcuD `vdd`'s, over 1.33
%. The outputs' pins reach only from the NMOS latch's drains to the top edge
(see "Pins"), so their columns no longer cross the pair, as they did when every
pin spanned the cell, over 16.7 % and 1.67 %; on gf180mcuD `vdd`'s columns took
the room beside them, nearer the axis. The clock's and `vdd`'s pins span the
cell. The parameters offered the pair kept clear of them
(`input_pair_columns: CLEAR`), which met the rule, but the cell was then over
its area limit on sky130A, and 20 % larger on gf180mcuD for a decision 0.9 %
sooner, so the parameter files didn't choose it. `vdd`'s pin reaching only the
top edge, where its rows are, would take its metal off the pair in the same
cells, but hold every parent to joining `vdd` there (see "Keeping columns off
the pair").

The latch has a single finger each side of the axis, which mirroring turns to
face the other way from its twin (finding 8): their sources are on opposite
sides, and a finger each can't be interdigitated. The NMOS latch's runs of
diffusion end at the row's ends and at the axis, where M3's nets and M4's
differ; the PMOS latch's fingers share their drains' diffusion with the outputs'
dummy switches, half the reset switches' width, stepped (see "Dummy switches"),
which the check counts as their diffusion's end, alike on both sides of the
axis.

The test tells the pictures above apart as the spec can't
(proposals/done/matching.md, "Pictures compared"): the pair interdigitated in
one row, `M1 M2 | M1 M2`, meets interdigitation, its centroids 3.1 / 2.3 µm
apart, but on gf180mcuD, with three fingers a place, falls short of the current
direction instead; `M0 M1 M3 | M4 M2 M0` has them 9.7 / 7.1 µm apart, with the
latch in the pair's array, which compactness counts; and the quad on sky130A has
them 0 µm apart, falling short of dummies and no unrelated conductors only.

After layout, the symmetry test (`:strongarm_<pdk>_symmetry`) would compare the
members of the pair and the latches by the same drops, at the typical DC state
that the spec declares; but a clocked comparator has none, its latch
regenerating from a reset, so its spec refuses DC states and the drops go
unchecked, which `strongarm_exceptions.txtpb` names (`drops`). The symmetry
test's pairs still compare the members' resistances as mirror images, as they
did before groups had levels, and find every parasitic alike; the pair's same
coupling is theirs too.

### Gradients

What the quad is drawn for, a gradient across the die that changes the pair's
halves alike, the spec's gradient test measures (see Spec): the offset per unit
of a linear gradient of threshold and of current factor, each polarity's own,
worst over the direction, at tt, 27 °C, the nominal supply and a common mode of
half of it, each finger shifted by its place in the cell (see "Gradients across
the die" in
[writing_a_block.md](../../docs/writing_a_block.md#gradients-across-the-die)).
Monte Carlo mismatch doesn't depend on where a finger is, and the step search of
the offset test is good to 2 mV, where a gradient moves the offset by
microvolts. So the bench finds the offset from where the regeneration starts
(`regeneration`, RegenerationOffset): three cycles, after one that starts from
the initial operating point; the outputs' difference in each at the time when
the first of them to do so reaches a twentieth of the supply; and where a line
through them crosses zero. The cycles are first 10 mV apart about zero, which
finds an offset within 10 mV of it, past the 5 mV that the offset test allows
the mean offset and the 3 mV that a gradient at the limit adds; then a millivolt
apart about what they found, and again until the offset is within 50 µV of their
middle, so that the cycles either side of it are read alike. Further than 10 mV
from zero, the gradient test is an error rather than a figure. Under ±10 mV/mm
of threshold gradient and ±1 %/mm of current factor, each polarity's along x, it
moves as the input at which the decisions change does, which a scratch probe
found by bisection to 0.03 µV: the threshold's NMOS figure within 0.07 % on
gf180mcuD and 0.17 % on sky130A, the PMOS's within 0.002 µm, and the current
factor's within 0.05 µV per %/mm; with a source of ±5 mV at an input's gate, it
is that source's within 0.08 µV. The cycles 10 mV apart alone were 0.05 µm and
0.46 µV per %/mm off on gf180mcuD. `strongarm_offsets_test` checks, of
RegenerationOffset, the library's type of it, on the schematic that without
mismatch it is within 0.1 µV of zero; that with that source it is the source's
within 0.2 µV; and that under those gradients, and with that source, the
decisions change within a microvolt of it, in one transient more a condition,
which bounds a threshold figure's error by 0.1 µm and a current factor's by 1 µV
per %/mm, so that the bisection's agreement, not the test, resolves the current
factor's figures on sky130A, of 0.2 to 2.1 µV per %/mm; and that the NMOS's
threshold gradient moves it by 20 µV or more either way, so that the test can't
pass with nothing shifted. It is no Monte Carlo sample's offset: the latch's own
mismatch acts later than it reads, and the decisions of four samples changed 6
to 108 µV from it. Reading later, at a fifth of the supply, the figures were 1.1
and 3.5 % short of the decisions', as the latch saturates.

Of the plain pair, as the rows-engine layout drew it, and of the quad that the
parameters offered (sky130A: on gf180mcuD the pair's six multipliers can't be
split between four places), each polarity's part along x, before / after layout;
along y every part is under 0.003 µm and 0.008 µV per %/mm. The default
layout's, the picture's, are in "Post-layout":

| Input pair | PDK | Threshold: NMOS | PMOS | Worst (µm) | Current factor: NMOS | PMOS | Worst (µV per %/mm) |
| -- | -- | -- | -- | -- | -- | -- | -- |
| Plain (rows engine) | gf180mcuD | -6.34 / -6.30 | +0.05 / +0.04 | 6.38 / 6.34 | -6.87 / -7.60 | +2.89 / +2.40 | 9.76 / 10.00 |
| Plain (rows engine) | sky130A | -4.72 / -4.70 | +0.01 / +0.01 | 4.73 / 4.71 | -1.42 / -1.88 | +0.32 / +0.22 | 1.74 / 2.10 |
| Quad, crossing below it | sky130A | -0.077 / -0.083 | +0.010 / +0.006 | 0.087 / 0.088 | -0.008 / -0.033 | +0.32 / +0.21 | 0.32 / 0.24 |
| Quad, crossing between its rows | sky130A | -0.077 / -0.083 | +0.010 / +0.006 | 0.087 / 0.089 | -0.008 / -0.034 | +0.32 / +0.21 | 0.32 / 0.24 |
| Quad, crossing above the rows | sky130A | -0.077 / -0.095 | +0.010 / +0.008 | 0.087 / 0.104 | -0.008 / -0.051 | +0.32 / +0.21 | 0.32 / 0.26 |

- The plain pair's NMOS part is its centroids' distance, 6.12 µm (gf180mcuD) and
  4.64 µm (sky130A), and a little more from the NMOS latch, whose single
  fingers, M3 and M4, are each on its own side of the axis. The quad cancels the
  pair's part; what is left is the latch's, 0.08 to 0.1 µm, and the PMOS's,
  which stay each on its own side. Before layout the three crossings give the
  same figures, as the fingers are where they are; after it, the crossing above
  the rows adds a sixth to the threshold's, from its columns' wiring.
- Against the limits, 300 µm and 3 mV per %/mm, the plain pair takes 2.1 %
  (gf180mcuD) and 1.6 % (sky130A) of the threshold's and 0.33 % and 0.07 % of
  the current factor's; the quad 0.03 % and 0.008 %. At 10 mV/mm the plain
  pair's offset is 63 µV on gf180mcuD and 47 µV on sky130A, against 3-sigma
  random offsets after layout of 16.3 and 8.2 mV; the quad's, 1 µV.
- Before and after layout, the plain pair's threshold figures agree within 1 %;
  the current factor's NMOS part grows by 11 % (gf180mcuD) and 32 % (sky130A)
  with the wiring.
- The test takes thirty-two transients of four cycles, two a condition: 1 to 4 s
  on gf180mcuD, and 84 to 92 s on sky130A before and after layout with three at
  once, 107 to 180 s with two.

### Plain pair or quad

The parameter files stated the plain pair (`input_pair: PLAIN`, a field that
went with the rows-engine layout), by a sweep of the input pair's pictures,
which the rows-engine layout drew, through layout and the spec after it, the
gradient test included (worst over each test's conditions, after layout). The
kickback, which the spec doesn't measure, is a scratch probe's: the inputs on
the DAC's top plates, 640 fF on sky130A and 1.74 pF on gf180mcuD, as the double
tail's bench drives them, and how far the inputs' difference moves from the
clock's edge until the outputs differ by a tenth of the supply, with the double
tail's sequence of inputs, over the decision test's 20 conditions. On sky130A:

| Input pair | Cell | Area | Decision | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient | 3-sigma offset |
| -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Plain (rows engine) | 9.9 × 15.7 µm | 155 µm² | 386 ps | 643 µV | 0.403 pJ | 4.71 µm | 2.10 µV per %/mm | 8.25 mV |
| Quad, crossing below it | 12.0 × 26.7 µm | 321 µm², over the limit | 405 ps | 459 µV | 0.434 pJ | 0.088 µm | 0.24 µV per %/mm | 10.5 mV |
| Quad, crossing between its rows | 12.0 × 26.7 µm | 321 µm², over the limit | 405 ps | 463 µV | 0.433 pJ | 0.089 µm | 0.24 µV per %/mm | 10.1 mV |
| Quad, crossing above the rows | 13.3 × 26.7 µm | 354 µm², over the limit | 588 ps, over the limit at 1 of the 20 conditions | 520 µV | 0.444 pJ | 0.104 µm | 0.26 µV per %/mm | 7.5 mV |
| Limit | 37.575 µm wide | 194 µm² | 500 ps | - | 0.504 pJ | 300 µm | 3 mV per %/mm | 30 mV |

On gf180mcuD, the pair's six multipliers can't be split between the quad's four
places, so the sweep drew the quad at eight, beside the plain pair at eight:

| Input pair | Cell | Area | Decision | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient | 3-sigma offset |
| -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Plain, six multipliers (rows engine) | 13.5 × 19.1 µm | 257 µm² | 695 ps | 160 µV | 1.51 pJ | 6.34 µm | 10.0 µV per %/mm | 16.3 mV |
| Plain, eight | 17.5 × 19.1 µm | 335 µm², over the limit | 697 ps | 162 µV | 1.72 pJ | 8.29 µm | 8.72 µV per %/mm | 12.0 mV |
| Quad, eight, crossing below it | 11.2 × 32.4 µm | 363 µm², over the limit | 717 ps | 153 µV | 1.81 pJ | 0.246 µm | 2.81 µV per %/mm | 14.0 mV |
| Quad, eight, crossing between its rows | 11.2 × 32.4 µm | 363 µm², over the limit | 722 ps | 157 µV | 1.81 pJ | 0.249 µm | 2.86 µV per %/mm | 10.8 mV |
| Quad, eight, crossing above the rows | 14.6 × 33.0 µm | 481 µm², over the limit | 760 ps | 271 µV | 1.84 pJ | 0.287 µm | 3.14 µV per %/mm | 16.3 mV |
| Limit | 57.58 µm wide | 321 µm² | 1.5 ns | - | 1.89 pJ | 300 µm | 3 mV per %/mm | 30 mV |

- On sky130A, next to the quad, its crossings decide within the limit, 19 ps
  (4.9 %) later than the plain pair, and take 7.5 % more energy a decision. They
  kick back less, 459 to 463 rather than 643 µV: each input's wiring couples to
  the other side's internal node too (0.6 to 0.7 fF, against 1.3 to 1.4 fF to
  its own side's; see "The quad, crossing next to it"), and what the internal
  nodes' difference moves the inputs apart by is an input's coupling to its own
  side's node less that to the other's, which the cross coupling makes smaller,
  as a neutralising capacitor does. But the quad's cell is 2.1 times the plain
  pair's, 321 against 155 µm², over the area limit, a quarter more than the
  plain pair's cell when it was set. Its random offsets after layout differ from
  the plain pair's by what 30 samples can't tell apart.
- On gf180mcuD the quad needs a pair that four places split. At eight
  multipliers, next to it, its cell is narrower than the plain pair's at eight
  and taller, 363 µm², 41 % more than the plain pair drawn at six, over the area
  limit; it decides 22 to 27 ps (3.2 to 3.9 %) later than the plain pair drawn,
  takes 20 % more energy, and kicks back about as much (153 to 157 against 160
  µV, on the larger DAC). Its current factor's figure, 2.8 µV per %/mm, is the
  latches' and the switches', which stay each on its own side. The plain pair at
  eight is no faster than at six and over the area limit too, so the block keeps
  six.
- What the quad buys is microvolts: at the gradients that the specs assume, the
  plain pair's offset is 1.6 % of its limit on sky130A and 2.1 % on gf180mcuD.
  The choice would turn only if a spec assumed about 640 mV/mm (sky130A) or 470
  mV/mm (gf180mcuD) of threshold gradient or more, or about 1400 and 300 %/mm of
  current factor, where the plain pair fails the limit and the quad passes it;
  and then only with 1.4 to 2.1 times the area allowed, and on gf180mcuD with a
  pair that four places can split.

## Layout findings

Each is something the rows engine decided when it drew this block (commit
6e86266a7 deleted it), what it costs this block, and whether a different
decision would be better for every block (engine-bug), depends on the block's
target (trade-off), needs something the engine wasn't told (intent), or can't be
said in a picture (picture-vocabulary). A cost is that of the part of the layout
the decision makes, measured by cutting that part out of the layout and
extracting it again, or by taking its capacitance or resistance out of the
extracted netlist: the spec's sequence of four decisions at the worst condition,
on sky130A ss, 125 °C and a common mode of 0.5 (and where it differs, at ss, -40
°C and 0.8), and on gf180mcuD ss, 125 °C and 0.8. Distances between columns and
pins are from centre to centre.

01. **The outputs' crossing above the top row puts each output's column beside
    the other's pin.** On each side of the axis, one output's pin (on the left,
    `outn`'s, at x = -0.675 µm on sky130A) spans the cell (finding 2), and the
    other output's column (`outp`'s, at -1.305 µm) joins the track of that
    output's gates on this side, between the NMOS latch and the PMOS row, to the
    crossing above the supply's tap row. The column's 3.7 µm above the gates'
    track (5.0 µm on gf180mcuD) has no terminal and runs one column pitch from
    the pin, 0.63 µm (0.56 µm). Cutting those stretches out of the layout takes
    0.40 of the 1.37 fF between the outputs (29 %) and 0.52 fF of each output's
    4.78 fF on sky130A, and 0.52 of 1.37 fF and 0.56 of 4.26 fF on gf180mcuD.
    Without that part of the outputs' coupling, the worst decision on sky130A
    takes 384 rather than 398 ps (4 %), and at ss, -40 °C and 0.8, 336 rather
    than 369 ps (9 %); on gf180mcuD, 685 rather than 715 ps (4 %). (Without all
    of the outputs' coupling, 350 and 264 ps on sky130A.) *Decision:* the
    crossing's channel, above the top row (as in 3): with the crossing in the
    channel of the gates' tracks, those stretches wouldn't be needed; and each
    column as near its terminals as a place a column pitch from the others
    allows (12). *Classification:* trade-off, as in 3: the engine knows that the
    outputs are mirror images that cross, and puts their crossing where it
    suited the preamplifier.
02. **Every port's pin spans the whole cell.** Each output's pin runs from the
    bottom of the cell, past the pair and the tail, to the crossing: below its
    lowest track, in the channel between the pair and the NMOS latch, 7.8 µm of
    it is only pin. Cutting those stretches out takes each output's wiring on
    sky130A from 4.78 to 3.86 fF (19 %), 0.41 fF of it to the clock's column and
    0.23 fF to the pin of the input on its side, and on gf180mcuD from 4.26 to
    3.51 fF (18 %); the worst decision then takes 386 rather than 398 ps on
    sky130A (3 %) and 694 rather than 715 ps on gf180mcuD (3 %). The inputs'
    pins also span the cell, though they join the pair's gates 3.6 to 3.9 µm
    from its bottom on sky130A: above the gates, each input's pin has 1.00 of
    its 4.01 fF of wiring (1.15 of 3.60 fF on gf180mcuD), on the DAC's top
    plates. Of that, 0.37 fF is to the internal node on its side (0.42 fF),
    whose column is 1.025 µm from the pin (0.58 µm, over 7.6 µm, on gf180mcuD).
    Nearly all the 0.30 fF between `inn` and `outp` on sky130A is between
    stretches of the two pins where neither has a terminal: without the outputs'
    pins below their tracks and the inputs' above their gates, it is 0.01 fF.
    Taking the inputs' capacitance to the outputs out of the extracted netlist
    makes the worst decision 391 rather than 398 ps, and at ss, -40 °C and 0.8,
    359 rather than 369 ps. The clock's and the supplies' pins span the cell
    too. *Decision:* which columns are pins: every port's, over every row, so
    that a parent's `connect` can join it at any height (the rows engine's
    decision "A net that crosses the axis has one pin", deleted with it in
    Commit 6e86266a7). *Classification:* trade-off: the SAR logic would join the
    outputs above the cell and the DAC the inputs below it, but another parent
    may want them elsewhere, and only the parent knows. Since then the schematic
    declares where a parent joins each port, and the parameters chose pins that
    reach only that edge, which the block adopted, as the picture's pins reach
    now (see "Pins"): each output had 3.86 rather than 4.78 fF on sky130A, the
    3.86 fF that cutting the stretches out gave here, and 3.57 rather than 4.26
    fF on gf180mcuD (3.51 fF with the outputs' pins alone reaching the top, as
    here); each input 3.11 rather than 4.01 fF on sky130A and 2.48 rather than
    3.60 fF on gf180mcuD; and the worst decision took 386 ps on sky130A, as
    here, and 695 ps on gf180mcuD.
03. **Nets that cross the axis cross above the top row.** In the picture wanted,
    the quad puts the inputs and the internal nodes on both sides of the axis,
    and each pair crosses on four tracks in the channel above the top row, the
    supply's tap, twelve tracks in all, reached by columns from the quad's rows,
    below the latch's rows and a tap row, over most of the cell. At the final
    sizes on sky130A, each internal node has 11.56 fF of wiring rather than 4.42
    fF and each output 8.71 fF rather than 4.78 fF (2.65 rather than 1.37 fF
    between them), the cell is 14.6 × 26.7 µm, and the worst decision takes 880
    ps, failing at 5 of the 20 conditions; with the pair interdigitated in one
    row (`M1 M2 | M1 M2`), 569 ps, failing at 1 (ss, -40 °C and 0.8). In the
    drawn picture the outputs' crossing costs the columns of finding 1, and its
    own tracks those of finding 11. *Decision:* the crossing's channel, above
    the top row. *Classification:* trade-off: in the preamplifier, whose
    crossing nets are in its upper rows, the channel above the rows did best;
    here the nets that cross are in the bottom rows, and a crossing next to them
    would keep their columns short. Since then a plan stated the channel and a
    `crossing(...)` item placed it, and the parameters offered the quad crossing
    next to it, until the rows-engine layout was removed: with the pins at their
    edges, 405 rather than 588 ps (see "The quad, crossing next to it").
04. **Diffusion is shared only between neighbours of one finger width.** The
    stack of each side, M3, M1 and M0 in series, can be one row, sharing the
    internal node's and the tail's diffusion, but only between neighbours with
    fingers of one width. In `M0 M1 M3 | M4 M2 M0` at the final sizes, M0 and M1
    (2 µm) share the tail's diffusion, and the 1.4 µm NMOS latch stands apart
    from the pair, with a gap and two junctions on the internal node (with eight
    fingers per side, both of the pair's ends are its sources, so the latch
    couldn't share with it at any width). With 2 µm fingers throughout and an
    odd number of them in the pair (seven multipliers of the pair, a 2 µm latch,
    a 12 µm tail in six fingers), every neighbour shares, and that picture
    decides in 363 ps in 12.7 × 9.9 µm, where the drawn picture takes 393 ps in
    10.8 × 16.3 µm. The drawn layout pays for the rule on gf180mcuD, on its most
    critical nets: there the PMOS row's M7 (1 µm) and M5 (2 µm) both have their
    drains on `outn`, side by side, but don't share them, so each output has two
    drain regions with a gap between them, 1.32 µm² of junction rather than
    about 0.78 µm² in one region; with the junctions of one region instead, the
    worst decision would take 686 rather than 715 ps (4 %). Since the dummy
    switches, a mark (`~`) shares them through the output's dummy switch between
    them, stepped (see "Dummy switches"). *Decision:* diffusion sharing, which
    `mos.mos_row` (`ledare/layout/devices/mos.py`, outside the rows package)
    does only between neighbours of the same width; `planning._flips`, which
    turns each group to share as often as it can, counts a share only between
    those, and `building.py` checks the same. *Classification:* engine-bug:
    sharing with a step in the diffusion would save the gap and the junction
    wherever a picture puts unequal neighbours on one net, as stacked
    transistors and a latch beside its reset switch are; a block that wants
    matched neighbours apart can keep them out of one row.
05. **The tail's net is split over two channels, joined at the cell's edges.**
    The rows are turned so that the pair's sources and drains face up, sharing a
    channel with the NMOS latch's sources (the internal nodes), and the tail's
    face down, to the ground's tap: so the tail's net, the pair's sources and
    the tail's drains, is in the channels above the pair and below the tail,
    joined by columns at ±5.67 µm on sky130A, the outermost of the cell. The
    earlier picture, turned the other way, has the tail in one channel: at the
    final sizes, the tail there has 7.8 fF of wiring and 26.7 Ω, here 10.6 fF
    and 32.0 Ω, and the cell there is 10.8 µm wide rather than 12.0 µm. With the
    tail's capacitance and resistance scaled to those of one channel, the worst
    decision takes 394 rather than 398 ps (ss, 125 °C, 0.5), and at ss, -40 °C
    and 0.8, 370 rather than 369 ps. So the split costs 4 ps and 1.26 µm of
    width, 10 % of the cell's. (The cell is 2.5 µm wider than the pair's row, 26
    % of the row's width; the rest of that is vss's columns, which are outside
    the row in either turning. vss's resistance is the same in either.) The
    width is the columns' placement's as much as the split's: with each column
    at the nearest free x to its terminals, the tail's columns fit inside the
    row (12). *Decision:* the turning of rows, which counts the places of all
    nets alike. *Classification:* intent: which net's path matters (here the
    tail's, which carries the pair's current) isn't something the engine is
    told, and a picture can't say which way a row faces.
06. **The clock's column runs on the axis, between the outputs' pins.** Of the
    ports that are their own mirror image, the first by name, `clk`, gets the
    axis, 0.675 µm from each output's pin on sky130A (0.89 µm on gf180mcuD):
    1.20 fF to each output (0.88 fF on gf180mcuD), its largest coupling. On
    sky130A it costs nothing measurable: with that capacitance to vss instead,
    the worst decision takes 404 rather than 398 ps, and at ss, -40 °C and 0.8
    it is slower (428 rather than 369 ps), and the column shields the outputs
    from each other. On gf180mcuD it costs 7 ps (1 %): with the capacitance to
    vss, the worst decision takes 707.5 rather than 714.6 ps. The column also
    runs next to the crossing's steps, which aren't mirror images, so its
    couplings to the two outputs differ, which costs more (10). *Decision:* the
    order in which columns take their places (mirror images first, then by how
    far they reach, then by name). *Classification:* intent: whether the clock,
    an aggressor, may run beside the outputs is the designer's call; by the
    order of names it came out harmless on sky130A, but not on gf180mcuD.
07. **Every wire is about as narrow as its layer allows.** Rows draw each track
    and column at its layer's width, or a via's if that is wider, and a picture
    can't widen the wires of a net that carries current. Here that costs little,
    as the resistance is in the transistors' contacts: of the tail's 32 Ω on
    sky130A, 5 Ω is in its tracks, vias and columns between the two channels,
    and without it the worst decision takes 396 rather than 398 ps; 19 Ω is in
    the contacts of M0's two 2 µm drain regions, which cost 7.5 ps, and vss's 26
    Ω is mostly at M0's sources. In `M0 M1 M3 | M4 M2 M0`, where M0 shares the
    tail's diffusion with the pair, the tail has 7.0 Ω. (Together, the tail's
    and vss's resistance make the spec's worst decision faster, not slower; see
    "Current".) *Decision:* the width of tracks and columns (`dimensions.py`).
    *Classification:* picture-vocabulary: a picture can't say which nets carry
    current, though here wider wires would save a few ps at most.
08. **A picture can't say dummies, or which way a finger faces.** The pair's
    outermost fingers face the cell's edge and its innermost the axis, alike on
    both sides; dummy fingers at the row's ends would make every finger's
    surroundings the same, but a dummy would have to be a device of the
    schematic. The halves are mirror images, so each of the latch's and the
    switches' single fingers (M3 to M10) has its source on the other side from
    its twin's, which an angled implant would tell apart; the pair, with eight
    fingers per side on sky130A and six on gf180mcuD, has as many of each way.
    The models see neither, so neither has a cost the spec can measure.
    *Decision:* a picture's rows hold only the schematic's devices and taps, and
    its axis mirrors one half onto the other (see "A row's axis mirrors the
    schematic's pairs" in decisions/rows.md). *Classification:*
    picture-vocabulary. Since step 6 of
    [proposals/done/matching.md](../../docs/proposals/done/matching.md) a row
    states dummies at its ends (`row(..., dummies=1)`), which the layout reports
    for LVS; what they would cost this layout is in Matching.
09. **Each row spans the cell; narrow rows leave it empty.** The pair's row, 16
    fingers on sky130A, sets the width with the columns outside it (5, 12); the
    PMOS row uses a third of it on sky130A (half on gf180mcuD) and the NMOS
    latch's a fifth or less, and the cell is 188 µm² for 28 µm² of transistors'
    diffusion. A picture is one stack of rows about one axis, so the latch's
    rows can't sit beside each other, or beside the pair. *Decision:* one
    picture per cell, centred on the axis. *Classification:* picture-vocabulary.
10. **The outputs' crossing couples the clock more to one output than to the
    other.** `clk` has 0.88407 fF to `outn` and 0.87800 fF to `outp` on
    gf180mcuD, 6.1 aF apart, 0.32 of the symmetry test's tolerance (0.01 fF plus
    1 %), and 1.20215 and 1.19840 fF on sky130A, 3.8 aF apart (0.17). The
    crossing makes the difference: with its four tracks and their vias cut out
    of the layout, the clock has 0.837 fF to each output on gf180mcuD and 1.135
    fF on sky130A (each output's pieces added up), while with the clock's column
    ending below the crossing, on gf180mcuD, the two still differ by 5.7 aF
    (0.766 and 0.760 fF). So it is the crossing's middle tracks and steps, which
    aren't mirror images, next to the clock's column on the axis (6), and not
    the clock's pin over the crossing. The clock swings the whole supply at the
    start of every decision, so the difference kicks the outputs apart, and it
    is nearly all of the offset without mismatch after layout: with the two
    couplings set to their mean in the extracted netlist, the offset at tt and
    27 °C with a common mode of 0.8 is -0.05 rather than 0.85 mV on gf180mcuD
    and 0.05 rather than 0.25 mV on sky130A (0.1 mV steps), and on gf180mcuD at
    ss, 125 °C and 0.8, 0.05 rather than 0.95 mV. Decisions on positive inputs
    are then slower than on negative ones: on gf180mcuD at ss, 125 °C and 0.8,
    the spec's four take 714.6, 666.9, 699.2 and 666.9 ps (before layout 525.9
    ps and then 515.3 ps each), and with the couplings equal 695.6 ps and then
    681.6 ps each, so the difference costs 19 ps (2.7 %) of the worst decision,
    about as much as findings 1, 2 or 4 there (21 to 30 ps). On sky130A it costs
    6.6 ps at ss, -40 °C and 0.8 (369.4 rather than 362.8 ps) and 0.8 ps at the
    worst condition. *Decision:* the crossing's four tracks, whose middle two
    and steps aren't mirror images, next to whatever column takes the axis (6);
    and the symmetry test's tolerance, the same for every capacitance, whatever
    swings across it, which ranks this difference below those of the outputs'
    static capacitances to vdd and vss. *Classification:* engine-bug:
    decisions/routing.md rejected crossing on eight tracks in a common-centroid
    order, which would cancel what is below and above the crossing to first
    order, because "what remains is already well within the tolerance"; what
    remains is what costs here, as the net beside it is the clock. A tolerance
    that weighs a coupling by how far the other net swings would have shown it
    in any block.
11. **Nets that cross the axis cross on four tracks.** The outputs' crossing is
    four `m2` tracks across the middle of the cell, above the supply's tap row
    (1). Cut out of the layout with their vias, they are 0.59 fF of each
    output's 4.78 fF of wiring on sky130A (12 %), 0.33 fF of it between the
    outputs (of 1.37 fF), and on gf180mcuD 0.50 of 4.26 fF, 0.29 fF of it
    between the outputs. Crossing on two tracks instead, each output on one
    track from its column across the axis to its pin, with a via to each, each
    output has 4.52 fF on sky130A (1.20 fF between them) and 4.04 fF on
    gf180mcuD (1.23 fF), and the worst decision takes 389.0 rather than 398.4 ps
    on sky130A (2.4 %) and 685.3 rather than 714.6 ps on gf180mcuD (4 %). But
    that crossing fails the symmetry test: on sky130A the outputs have 0.475 and
    0.509 fF to vdd and 0.618 and 0.556 fF to vss, on gf180mcuD 0.594 and 0.625
    fF and 0.565 and 0.504 fF. Its decision times depend on how its differences
    happen to cancel: with each layout's couplings from the clock to the outputs
    set to their mean (10), two tracks take 391.3 ps on sky130A, against 397.6
    ps for four, and 705.9 ps on gf180mcuD, against 695.6 ps, where its
    decisions on positive and negative inputs then differ by up to 50 ps. So on
    sky130A the four tracks' capacitance costs 6 to 9 ps (2 %); on gf180mcuD,
    which crossing is faster depends on the clock's couplings, 29 ps in favour
    of two tracks as extracted and 10 ps in favour of four with the couplings
    equal. *Decision:* nets that cross the axis cross on four `m2` tracks (see
    "Nets that cross the axis" in decisions/routing.md). *Classification:*
    trade-off: symmetry against capacitance; here, about 2 % of the worst
    decision on sky130A for crossings that the symmetry test passes.
12. **Columns go to the median of their terminals, in whole pitches.** On
    sky130A the columns are at x = 0 (`clk`), ±0.675 µm (the outputs' pins),
    ±1.305 µm (the outputs' other columns), ±2.32 µm (the inputs), ±3.345 µm
    (the internal nodes), ±4.41 µm (vdd), ±5.04 µm (vss) and ±5.67 µm (the
    tail). The gaps between the outputs' other columns and the inputs', the
    inputs' and the internal nodes', and the internal nodes' and vdd's are
    1.015, 1.025 and 1.065 µm, 1.6 to 1.7 column pitches of 0.63 µm, so no
    column can use them: each column searches outward in whole pitches from the
    median x of its terminals (the internal nodes' from 1.455 µm), and the
    supplies and the tail, which are their own mirror images, from one pitch, so
    that they land on multiples of the pitch beyond the internal nodes. vss and
    the tail are then outside the pair's row (±4.765 µm), and the cell is 2.5 µm
    wider than the row. Drawn with each column at the nearest free x to its
    terminals instead, searching in steps of the grid (with the engine changed
    in scratch code), the internal nodes' columns are at ±2.95 µm, vdd's at
    ±3.58 µm and vss's at ±4.21 µm, and the tail's at ±1.305 µm, where the
    outputs' other columns are, over other rows: the cell is 9.89 rather than
    12.03 µm wide (155 rather than 188 µm², 18 % less), and passes DRC, LVS and
    the symmetry test. It decides in 400.3 rather than 398.4 ps at ss, 125 °C
    and 0.5, and in 380.4 rather than 369.4 ps at ss, -40 °C and 0.8: the tail's
    column is then next to the outputs' (0.48 rather than 0.15 fF from the tail
    to each output), and the inputs and the internal nodes have 0.2 fF more
    wiring each. On gf180mcuD the pair's row sets the width either way.
    *Decision:* where each column goes (`routing.place_columns`: each at the
    median of its terminals or a whole number of pitches from it, in the order
    that `generating._columns` gives, mirror images first). *Classification:*
    trade-off: width against the columns' neighbours; the 1.26 µm of finding 5
    is part of it.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/strongarm:strongarm_signoff_table` prints, and the four
tracks' by `strongarm_four_tracks_signoff_table`
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).

Its clocks are speed-critical (`speed_critical` in `strongarm.schi`): the spec
times its decisions from the clock's edge, and holds them right with `clkb` late
(see [Spec](#spec)). The speed-critical fanout's line holds the devices whose
gates each drives to GF180MCU's 14.1.4.1 c, at most 10, and on sky130A to
Ledare's estimate of it, the same figure: `clk` drives 5, the tail M0 and the
reset switches M7 to M10, and `clkb` 4, the dummy switches MD7 to MD10, on both
PDKs and with either crossing. The [dac_comparator](../dac_comparator)'s line
holds them where it places the comparator, as `XC/clk` and `XC/clkb`.
