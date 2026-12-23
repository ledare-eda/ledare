<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Double-tail comparator

A double-tail latched comparator (Schinkel et al., ISSCC 2007), the alternative
to the StrongARM ([strongarm](../strongarm)) in the same SAR ADC. It has two
stages, each with a tail of its own. While `clk` is low (reset), the PMOS
switches M3 and M4 precharge the input stage's outputs `fn` and `fp` to the
supply, which turns on the NMOS switches M5 and M6 and holds the outputs at
ground; the latch stage's tail M11 is off, as `clkb` is high. When `clk` rises
and `clkb` falls, the input stage's tail M0 turns on and the input pair M1/M2
discharges `fn` and `fp` at rates set by the inputs, while M11 feeds the
cross-coupled latch M7 to M10. The switch whose gate falls first lets its output
rise, and the latch regenerates the difference. `outp` ends high when `inp` is
above `inn`. The switches are the latch stage's reset: no other device holds the
outputs. Dummy switches on the other clock, MD3 and MD4 on `fn` and `fp` and
MD11 on `tail2`, take back the charge that M3, M4 and M11 push into those nodes
as they turn off (see [Dummy switches](#dummy-switches)).

- `double_tail.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), with the two sides of
  both stages as symmetric pairs, its matched groups (see
  [Matching](#matching)), and the dummy switches that the parameters choose
  (`dummy_switches`), on a sheet of their own.
- `double_tail.bench`: the bench as data
  ([bench_format.md](../../docs/bench_format.md)), the comparator clocked
  without pause, `clocked`, each input on a capacitor DAC's top plate (a
  capacitor driven from its bottom plate by a piecewise linear source, and a
  switch across it that holds the input at that level at the operating point and
  opens in the first reset: see [The DAC's switches](#the-dacs-switches)), so
  that the charge that the comparator kicks back into its inputs moves them as
  it would move the DAC's; and of it, the library's ComparatorCycles, with clkb
  on time and late, its precharged nets `fn` and `fp`: the decision, the
  decision time, the kickback and what of it is left at the next decision, the
  input difference that the comparator sees, and the outputs' and `fn`'s and
  `fp`'s levels at the end of the reset; and the offset, by stepping the input
  difference (ComparatorOffset), or, for what a gradient across the die changes
  it by, from where the latch's regeneration starts (RegenerationOffset).
  Timing, voltage levels, kickback, residual and energy figures are quantities
  in s, V and J.
- `double_tail.stk`: the layout, its
  [stick diagram](../../docs/stick_format.md), which the framework's build
  actions draw: the two stages' rows, their gaps `auto`, and their routing, with
  the dummy switches and without, written from the routing pictures that drew
  the block until its port (see [Layout](#layout) and
  [The stick diagram](#the-stick-diagram)).
- `double_tail.stk.star`: the construction that the pictures were drawn from, of
  the same routing on the same rows, at the gaps that it needs, as a procedural
  layout, the example of routes that depend on the parameters: the layout of a
  block of its own, `double_tail_procedural`, beside the double tail (see
  [The procedural layout](#the-procedural-layout)).
- `double_tail.spec`: the spec as data, the requirements (see below), each
  input's coupling charge the `sum(...)` of its aggressors' couplings, each
  times its own swing, which a dict by key, `swings`, gives. Its port held every
  check to the Python spec's that it replaced, with nothing moved.
- `bench_calls.py`: the bench's instances as the spec's tests call them, each at
  a condition that a test picks, on the fixture of another where it says, its
  parameters changed or not, run alone by its type: for
  `double_tail_offsets_test.py` and `double_tail_coupling_test.py`.
- `double_tail_inspection.py`: reports of either layout's route pairs, the
  diagram's or the procedural layout's (`--layout=procedural`), each against its
  mirror image (see the [qualification](qualification/README.md)).

Each PDK has its own sizes, and the parameter files say why each is what it is,
with what the sweeps measured: on both, the switches' width sets the offset and
costs speed, and on sky130A, at 0.9 of its supply, the slow corners leave little
room for either stage. Unless explicitly labeled otherwise, numerical SKY130
observations here are historical 2 ns measurements at their stated layout/model
revisions. The current requirements and qualification are described below; those
older measurements do not qualify the 3 ns use.

`clkb` is a port, and the bench drives both phases with the same edges unless it
is told to make `clkb` late. A port keeps the block simple, and leaves the
phases' timing to the clock generator, which has to meet it. If `clkb` falls
late, `fn` and `fp` can both be below the switches' threshold before the latch's
tail turns on; the latch then starts from nearly equal outputs, which the faster
of `fn` and `fp` has pulled down more through its switch's gate-drain
capacitance, the wrong way, and decides slowly or wrongly. The spec requires
right decisions with `clkb` half a clock edge late (a hundredth of the clock
period: 30 ps on sky130A, 50 ps on gf180mcuD) at every condition of the decision
test. The margin is smallest at -40 °C and a common mode of 0.8 of the supply,
where `fn` and `fp` fall fastest against the latch, and there at fs, where the
latch's PMOS are slow, and 1.1 of the supply (see [Late clkb](#late-clkb)); a
late `clkb` also delays the decisions there. An inverter inside the block would
make `clkb` late by its own delay at every corner, more than half an edge;
outside it, the clock generator can make both phases from one edge, and has to
keep them within half an edge of each other.

## Spec

The limits that come from what the block took were set on its first layout, the
rows engine's, since replaced (see [Layout](#layout)).

The comparator is the StrongARM's alternative in the same SAR ADC, so the spec
takes the StrongARM's clock period, input and limits, and adds what the double
tail is for:

- With a 3 ns clock period on sky130A and 5 ns on gf180mcuD, inputs of +5 mV and
  -5 mV are decided correctly, each sign after each sign, within 750 ps on
  sky130A and 1.5 ns on gf180mcuD of the clock's rising edge (the outputs differ
  by half the supply), with 5 fF on each output, as for the StrongARM.
- The conditions are the StrongARM's, every corner at -40 and 125 °C and common
  modes of 0.5 and 0.8 of the supply, at 0.9, 1.0 and 1.1 of the nominal supply
  rather than at the nominal supply only: the double tail is meant to work at a
  lower supply than the StrongARM. That makes 60 conditions, against the
  StrongARM's 20.
- With `clkb` half a clock edge late, inputs of either sign in turn are still
  decided correctly, at the same conditions (see above).
- The inputs are the top plates of the capacitor array of [cdac](../cdac), 640
  fF on sky130A and 1.74 pF on gf180mcuD. The kickback, the most that the
  comparator moves the difference between its inputs from where it was at the
  clock's rising edge until its latch has committed (the outputs differ by a
  tenth of the supply), is at most 1 mV, a fifth of the smallest input, so that
  a 5 mV input still has 4 mV when it is decided. After that, as the outputs
  swing apart, the comparator still moves its inputs, but that can't change the
  decision, and the charge comes back as the comparator resets: the residual,
  how far the inputs have moved by the next rising edge where the DAC holds
  them, would be an error in the next decision's input, and has the same limit.
  (The kickback is charge, which the DAC's capacitance turns into a voltage; a
  smaller DAC sees more of it.)
- The kickback's dependence on the common mode: at each corner, temperature and
  supply, each run's greatest kickback at a common mode of half the supply less
  that at 0.8 of it, or the other way, is at most 75 µV on gf180mcuD and 175 µV
  on sky130A, 0.015 and 0.035 of the smallest input. The kickback is the largest
  magnitude by which the differential input moves before the latch commits, so
  the limit bounds how much that worst magnitude changes between the two tested
  common modes. The converter gives no budget for it, so the limits are
  regression limits, a quarter more than the most that it was when they were set
  (main at `c6112d340`, before and after layout, in both layouts' blocks),
  rounded outwards: 56.4 µV on gf180mcuD, before layout, and 136.6 µV on
  sky130A, after layout in the stick diagram's block, each at ss and -40 °C, at
  1.1 and 0.9 of the supply (see the
  [qualification](qualification/README.md#the-kickback-over-the-common-mode)).
  Every cycle's kickback was positive at every condition, so each run's greatest
  is its largest. On gf180mcuD the kickback is larger at the common mode of half
  the supply at every condition; on sky130A at 0.8 of it where the spread is
  greatest.
- The outputs reset to within 5 % of the supply of ground, and `fn` and `fp` to
  within 5 % of the supply, by the end of the reset phase, so that a decision
  doesn't depend on the one before.
- An offset is the difference between the inputs at the clock's rising edge, as
  the bench measures it there, at which the decisions change sign. A source's
  step reaches its input only in part, as the input's own capacitance (the
  pair's gates and the wiring) shares it with the DAC's: after layout, the steps
  reach the inputs 0.75 % smaller on gf180mcuD and 2.6 % smaller on sky130A
  (0.56 % and 2.1 % in the schematic). In the sources' differences, which start
  at -6 mV for the offset without mismatch and step towards +6 mV, a threshold
  of zero would read as up to a step (0.2 mV) high, and in the Monte Carlo's,
  which start at -60 mV, as up to 1.6 mV high.
- The 3-sigma offset from mismatch, over 176 Monte Carlo samples at the nominal
  condition and a common mode of 0.6 of the supply, is at most 30 mV, and their
  mean at most 5 mV, the StrongARM's limits, each held by its 95 % confidence
  bound. On sky130A the offset is 85 % of the limit (25.6 mV, three runs of 30
  samples pooled), where the bound of 30 samples, 1.28 times the estimate,
  failed the limit; of 176, 1.10 times, it passes with a 90 % chance at that
  spread. The spec's 176 give 22.6 mV before layout and 23.1 mV after, whose
  bound, 25.4 mV, is 15 % within the limit. The StrongARM's spec measured its
  offset at 0.6 of the supply too when these sizes were chosen, and now measures
  it at half the supply, where a DAC's top plates hold the inputs (see "Compared
  with the StrongARM" for both comparators there). The spec doesn't check it at
  other conditions, though the input stage's gain, which divides the switches'
  mismatch, changes with them. At 0.9 of the supply after layout (scratch code,
  30 samples each), it is 26.9 mV at tt and 26.2 mV at ss on sky130A, and 19.5
  and 17.8 mV on gf180mcuD: about what it is at the nominal condition.
- The offset per unit of a linear gradient across the die, of threshold and of
  current factor, worst over its direction, each polarity's own (`gradients`),
  at the nominal condition and a common mode of 0.6 of the supply, which a
  cross-coupled quad of the input pair would cancel and Monte Carlo mismatch
  doesn't model: at the gradients that every spec assumes
  ([process.txtpb](../process.txtpb), 10 mV/mm and 1 %/mm), the offset from each
  may be a tenth of the 30 mV budget for the offset from mismatch, on top of the
  random offset, so both together add at most a fifth to it, as in every spec.
  The limits are 300 µm (µV of offset per mV/mm) and 3 mV per %/mm on both PDKs
  (see [Gradients](#gradients)).
- Without mismatch, the offset is within 1 mV of zero at common modes of 0.5 and
  0.8 of the supply, measured to about 0.2 mV (the step of the sources'
  difference). The schematic is symmetric, and reads zero to within a step; an
  offset of more than a step after layout would be the layout's asymmetry.
- A decision takes at most 3.69 pJ on gf180mcuD and 1.60 pJ on sky130A from the
  supply and the clocks' drivers (the charge that the clocks' sources drive into
  `clk` and `clkb`). The limits were a quarter more than the most that a
  decision took when they were set, after layout at the decision test's worst
  condition (2.95 pJ at ff, 125 °C and 1.1 of the supply on gf180mcuD; 1.01 pJ
  at sf, 125 °C and 1.1 of the supply on sky130A, 1.98 V, above the 1.95 V up to
  which SKY130's models are valid), so 1.2625 pJ on sky130A, which the dummy
  switches exceeded: the user raised it first to 1.33 pJ (see
  [Dummy switches](#dummy-switches)), then to 1.60 pJ with the authorized 3 ns
  relaxation on November 18, 2026. As for the StrongARM, the converter has a
  clock but no power budget. A larger latch, which decides sooner (see the
  parameter files), pays for its charge. And a decision takes more than the C V²
  of the output's 5 fF load, which it pulls up from ground: a floor that checks
  the measurement. The type counts the clocks' charge by the time step, in which
  the trapezoidal rule's ringing cancels. Until 23 December 2026 it counted the
  samples of their currents that were more than 0, as in this README's energies,
  which read the worst about 0.8 % higher before layout and 0.2 to 0.5 % higher
  after it.
- The cell is no wider than the capacitor array's column, 37.575 µm on sky130A
  and 57.58 µm on gf180mcuD (its requirements' `max_width`, from
  `blocks/cdac/requirements/sar_adc.bzl`, which the array's spec holds the array
  to at least), as it stands where the StrongARM does, on the array's top edge;
  and its area is at most a quarter more than it was when the limit was set, 223
  µm² and 271 µm².

These conditions and limits are the block's requirements
(`DoubleTailRequirements`), which the spec reads, with where each comes from:
what the SAR ADC states about its comparator, the column, the clock, the load,
the DAC that the inputs are, the 5 mV input, the time to decide it and the
offset from mismatch, is `SAR_ADC`'s
([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)), which the StrongARM takes
too, and how late `clkb` may be, the kickback's fifth of the input and its
dependence on the common mode, the offset without mismatch, the energy, the area
and the inputs' coupling (see [Coupling regression](#coupling-regression)) are
in `requirements/<pdk>.txtpb`. How the tests measure stays in the spec: the
conditions, the outputs' and `fn` and `fp`'s reset within 5 % of the supply, the
common mode of 0.6 of the supply at which the offset is measured, the 176
samples, the coupling's weights, and the gradients' tenth of the offset budget.

## SKY130 qualification at 3 ns

The user authorized relaxing performance requirements on November 18, 2026,
including fixing internal reset at a performance cost. The shared 3 ns clock
provides 1.5 ns each for reset and evaluation; a 750 ps decision leaves 750 ps
for SAR logic. Ten cycles take 30 ns of the 50 ns conversion phase, so the 10
MS/s target is not inherently changed, but complete ADC timing remains
unqualified. Clock rise and fall times scale to 60 ps (2 % of the period), and
the late-`clkb` allowance to 30 ps (1 %).

The 1.60 pJ energy ceiling replaces 1.33 pJ. M11's channel length changes from
150 to 160 nm, and MD11 inherits it with its half-width ratio intact. Other
sizes, routing constructions, input and output loads, intent, offset and
kickback guards, and physical limits stay unchanged. The initial 3 ns normal run
passed its specifications but exceeded M11's minimum-length hot-carrier listing
(1.53538 against 1.52). The longer channel leaves that screen's applicability;
removing its obsolete listing does not establish a quantified aging margin.

The normal extracted specifications with 160 nm tails pass at 587.574 ps /
1.422831 pJ for the picture and 593.702 ps / 1.436990 pJ for the authored
construction. Their cells measure 11.32 × 16.295 µm (184.459 µm²) and 10.67 ×
16.37 µm (174.668 µm²). All 198 tests across both comparator packages and the
DAC-comparator parent pass, including both layouts' normal schematic/extracted
specifications and physical checks, with the existing accepted shortfalls. The
default's mismatch and gradients pass; its extracted offset 3σ confidence bound
is 25.066 mV against 30 mV. The obsolete 2 ns post-layout decision-time listings
are removed. The authored variant still omits Monte Carlo and gradients and
remains unfinished for that reason.

Extracted SKY130 results include native diffusion stress and Ledare's estimated
uncovered diffusion resistance; the parasitic model is not independently
physically calibrated by these simulations.

## The DAC's switches

Each of the bench's DAC capacitors has a switch of the fixture across it, `SDP`
and `SDN`, which `VTRACK` holds on at the operating point, so that each input
has its bottom plate's level at DC, and opens a quarter of a period into the
first reset, before the first decision. Until 2026-12-06 a 100 MΩ resistor stood
in each one's place, `RDP` and `RDN`, which gave the inputs that level and went
on leaking after it: with the DAC's capacitance a time constant of 174 µs on
gf180mcuD and 64 µs on sky130A, so that a scan of 60 cycles gave back 0.17 % and
0.28 % of a step. They are the first switches of a fixture, adopted as no limit
of the spec moves
([fixture_switches.md](../../docs/proposals/done/fixture_switches.md), step 4;
decisions/specs.md, "The first fixture to hold a switch is the double tail's,
..."):

- **`on`, 1 kΩ.** At the operating point any resistance far below the inputs'
  own gives them their bottom plates' levels. Nothing in the fixture moves
  before the switch opens, as the inputs' sources step a quarter of a period
  into later periods and the clock first rises half a period in, so its time
  constant with the capacitor, 1.7 ns on gf180mcuD and 0.64 ns on sky130A, never
  shows.
- **`off`, 1 TΩ,** ten thousand times the resistor: 1.7 s with the capacitor on
  gf180mcuD and 0.64 s on sky130A, more than 10⁸ clock periods.
- **The control and its band.** `VTRACK` swings from the supply to ground, as
  the clocks do, and the threshold is half the supply. Its band of 0.1 V is
  2,000 times the least that the deck compiler takes under a gradient, 50 µV at
  the highest supply's threshold of 1.815 V
  ([bench_format.md](../../docs/bench_format.md#elements-ground-and-parameters),
  beside `switch`), and leaves the control at either rail at least 0.76 V
  outside it, at 0.9 of sky130A's supply, where the switch is `on` or `off`
  exactly. The control crosses the band in under 4 ps of its edge.
- **When it opens.** A quarter of a period into the first period, over an edge:
  from 1.25 to 1.35 ns on gf180mcuD and from 0.75 to 0.81 ns on sky130A, in the
  first reset, where nothing else in the fixture moves. Every run starts at 0
  from its operating point, each of a type's transients, each stage of a search
  and each activity, which stores its second period, so the switch is open
  through every cycle that a type reads and every period that an activity
  stores. It carries no charge, so it kicks nothing into the inputs as it opens.

The adoption's gate, on 2026-12-06, was every check of the spec before and after
layout on both PDKs, with the Monte Carlo, the offset searches and the gradient
test, and the sign-off checks over the six activities, all of which the double
tail runs; `double_tail_procedural`, whose verification is the same, ran those
that it enables, all but the Monte Carlo and the gradients, which it leaves
unsimulated (BUILD.bazel, `unsimulated`). Every test of both passes, with the
switch as with the resistor, and no limit moves. Both are of main at
`9770bd5e0`, the resistor's without this change and the switch's with it, and
each check's reports were the same bytes on the simulation kernel before it. The
worst over each test's conditions, the resistor's → the switch's where the
qualification table renders them apart, and the largest change of any evaluation
of the four checks, as a fraction of its limit:

| Test: expectation | gf180mcuD | gf180mcuD after layout | sky130A | sky130A after layout | Largest change, of its limit |
| -- | -- | -- | -- | -- | -- |
| area: `area` | — | 268.5 µm² | — | 172.1 µm² | 0 |
| area: `width` | — | 15.31 µm | — | 10.39 µm | 0 |
| coupling: `inn_coupling` | 0 C | 22.67 aC | 0 C | 9.8 aC | 0 |
| coupling: `inp_coupling` | 0 C | 22.67 aC | 0 C | 9.8 aC | 0 |
| decisions: `correct_decisions` | 1 | 1 | 1 | 1 | 0 |
| decisions: `decision_time` | 522.7 ps | 702.2 ps | 371.8 ps | 597.7 ps | 5.4e-6 |
| decisions: `energy` | 1.303 pJ | 1.622 pJ | 422.6 fJ | 511.5 fJ | 4.1e-4 |
| decisions: `energy_budget` | 2.708 pJ | 3.271 pJ | 1.147 pJ | 1.447 pJ | 3.4e-6 |
| decisions: `kickback` | 191.1 µV | 182 µV | 414 µV | 420.8 µV | 4.3e-6 |
| decisions: `precharge_level` | 2.967 V | 2.967 V | 1.616 V | 1.618 V | 3.8e-9 |
| decisions: `reset_level` | 346 µV | 388.9 µV | 581.2 µV | 1.014 mV | 1.2e-8 |
| decisions: `residual` | 1.057 µV → 1.058 µV | 1.103 µV → 1.104 µV | 3.095 µV → 3.092 µV | 1.282 µV → 1.286 µV | 1.6e-5 |
| gradient: `offset_per_current_factor_gradient` | — | 10.34 µV per %/mm | — | 1.176 µV per %/mm | 2.8e-9 |
| gradient: `offset_per_threshold_gradient` | — | 6.891 µm | — | 4.008 µm | 1.5e-9 |
| late_clkb: `correct_decisions_late_clkb` | 1 | 1 | 1 | 1 | 0 |
| offset: `offset_3sigma` (its 95 % bound) | 17.53 mV (19.23 mV) | 19.19 mV (21.06 mV) | 22.59 mV (24.78 mV) | 22.83 mV (25.04 mV) | 1.8e-5 |
| offset: `offset_mean` (its 95 % bound) | 44.68 µV (772.9 µV) → 44.72 µV (773 µV) | 342.2 µV (1.14 mV) | 6.452 µV (945.1 µV) → 6.603 µV (945.2 µV) | 64.29 µV (1.013 mV) → 64.02 µV (1.012 mV) | 5.9e-5 |
| systematic_offset: `systematic_offset` | -29.65 µV | 783.8 µV | 86.94 µV | 92.69 µV → 92.68 µV | 5.8e-5 |

`energy`'s limit is a floor, the load's C V², 44 fJ and 13 fJ: its largest
change, 5.4 aJ, is 3.4e-6 of the energy's budget. The residual moves by 16 nV at
most, and the offsets' estimates and bounds by 0.53 µV at most: with the switch
open, the inputs keep what each cycle leaves on them, where 100 MΩ drew them
back towards their bottom plates. `double_tail_procedural`'s figures move alike,
at most 4.2e-4 of `energy`'s floor and 1.7e-5 of the residual's limit. The
sign-off tables render the same for both blocks; of the reports beneath them,
the voltages', the hot carriers' and electromigration's move, by at most 6.1e-7,
4.4e-7 and 2.8e-7 of an item's limit, and 13 to 19 of the voltage check's items,
and on gf180mcuD one hot carrier item, name the mirror-image activity as their
worst, where the two tie. Every other report is the same bytes.

Each activity's stored period is as periodic as with the resistor. Of the 15
conditions of each, the most that a node's voltage at the period's end differs
from its start, the resistor's → the switch's:

| Activity | gf180mcuD: inputs | gf180mcuD: any node | sky130A: inputs | sky130A: any node |
| -- | -- | -- | -- | -- |
| `positive_at_half_supply` | 0.6885 µV → 0.4343 µV | the inputs' | 11.40 µV → 11.81 µV | `fp`, 419.4 µV → 419.4 µV |
| `negative_at_half_supply` | 0.6885 µV → 0.4343 µV | the inputs' | 11.40 µV → 11.81 µV | `fn`, 419.4 µV → 419.4 µV |
| `positive_at_0_8_of_supply` | 1.877 µV → 1.422 µV | the inputs' | 1.216 µV → 0.374 µV | `fp`, 14.41 µV → 14.41 µV |
| `negative_at_0_8_of_supply` | 1.877 µV → 1.422 µV | the inputs' | 1.216 µV → 0.374 µV | `fn`, 14.41 µV → 14.41 µV |
| `large_positive_at_0_8_of_supply` | 2.548 µV → 1.897 µV | the inputs' | 2.059 µV → 0.8621 µV | `fp`, 25.10 µV → 25.10 µV |
| `large_negative_at_0_8_of_supply` | 2.548 µV → 1.897 µV | the inputs' | 2.059 µV → 0.8621 µV | `fn`, 25.10 µV → 25.10 µV |

On gf180mcuD the inputs move the most, by what a decision leaves on the DAC's
top plates, the residual; on sky130A `fn` and `fp` do, the most at half the
supply and 0.9 of it, the condition that [Electromigration](#electromigration)
found least periodic with the resistor, and as much with the switch (419.424 and
419.411 µV). The periods are read from the electromigration pool's plots, which
hold the stored period, from one period to two, and two samples before it: each
node's value at either end is the sample at that time, where one is there, as at
both ends of these plots, else interpolated between the samples either side. The
gate's first runs, on step 2's card, aborted 18 of the extracted netlists'
transients and stalled one, which the switch's cards since hold
(ledare/toolbox/ngspice/docs/decisions.md, "A switch is a behavioural current
source of its law, ...").

## Late clkb

The margin of the late-`clkb` test is the smallest input that its own stimulus,
±5 mV in turn with `clkb` 50 ps late, decides correctly, which a scratch probe
bisected to 1 % on the extracted netlists, at fs, -40 °C, 1.1 of the supply and
a common mode of 0.8 of it, where the margin is least. With the input stage's
tail at 4 µm the block needed 4.53 mV (the authored construction 4.41 mV) while
Ledare's estimate of the diffusion's stress shifted each extracted finger by a
source at its gate and its multiplier, and 5.31 mV (5.20 mV), more than the
test's 5 mV, once the estimate moved into GF's subcircuits. Of the 0.78 mV, the
multiplier's scaling of the fingers' charges with their currents, which the
subcircuits don't scale, went with about three quarters: the old form needed
0.59 mV more without it, and the subcircuits 0.62 mV less with it. The rest
went, by elimination, with the gate source in place of `delvto`, which the probe
didn't resolve further. BSIM4's own stress, written into GF's cards for the
probe, needed the subcircuits' 5.31 mV, so the flat band, which `delvto` moves
and BSIM4's stress doesn't, had no resolved effect on the late-`clkb` threshold
at the probed conditions, at the bisection's 1 %. The authored construction's
offset without mismatch moved with the charges too, 0.77 mV with the multiplier
and 0.98 mV without it. With the tail at 3.5 µm, where the input stage's current
is lower, the block needs 3.81 mV there (3.79 mV), so that the test's input is
1.31 times what it needs, against 1.10 with the multiplier, 3.20 mV (3.28 mV) at
the nominal supply, 2.72 mV (2.87 mV) at 0.9 of it and 0.41 mV (0.45 mV) at a
common mode of half the supply, and its offsets without mismatch are 0.58 mV
(0.78 mV), for 9 ps more of the worst decision after layout and 0.4 % more
energy.

## Coupling regression

`Sensitive` in the schematic's `intents=` names `inp`, `inn`, `fn`, `fp`, `outp`
and `outn`; the integrating nodes and outputs are also `Aggressor`. The clock
ports supply aggressor defaults. `test_coupling` queries the wiring capacitance
from each aggressor to an input less that to its mirror image.

For `inp`, as the pictures draw it, `fn` and `fp` contribute +0.34713 and
−0.34713 fF on GF180MCU (+0.27045 and −0.27045 fF on SKY130), and `outp` and
`outn` +0.02039 and −0.02039 fF (+0.01333 and −0.01333 fF). Both clocks
contribute zero: `clkb`'s columns to the dummy switches cross `inp` and `inn` as
mirror images. `inn` has the opposite signs. These are extracted wiring
capacitances.

The spec weights each output by half of a 0.1 VDD differential swing before the
latch commits, each integrating node by half of 45 mV, and clocks by VDD. The
sum of absolute contributions is 0.02235 fC on GF180MCU and 0.01457 fC on SKY130
at nominal supply. The fixed limits are 0.077 and 0.118 fC, a quarter above the
first layout's 0.0612474 and 0.0940644 fC, rounded outwards. These weights and
ceilings keep the coupling's regression comparison, not an application charge
budget or a claim that coupling alone predicts kickback. The behavioral kickback
and offset checks remain. Before layout the wiring query is zero; these
declarations change no routing. `double_tail_sky130A_coupling_test` runs this
check on the verified extraction under `bazel test //...`, beside the full
SKY130 post-layout spec.

## Compared with the StrongARM

The same bench (inputs on the DAC's capacitance, ±5 mV in turn, 5 fF on each
output) on both comparators' extracted netlists, at tt and 27 °C, as the supply
is lowered (scratch code, not a test; the spec's conditions are in
[Layout](#layout)). These were measured on each comparator's first layout, the
rows engine's, and on sky130A with the double tail's PMOS latch and its tail at
4 and 16 µm, before its parameter file's sizes. Decision times after layout at
common modes of 0.5 / 0.8 of the supply; "none" where some decision isn't made,
or made wrongly, within the evaluation phase. On sky130A, 1.1 of the supply is
1.98 V, above the 1.95 V up to which SKY130's models are valid
(proposals/done/signoff.md, decision 3):

| Supply | gf180mcuD StrongARM | gf180mcuD double tail | sky130A StrongARM | sky130A double tail |
| -- | -- | -- | -- | -- |
| 0.6 | 975 / 756 ps | 746 / 674 ps | none / none | none / none |
| 0.7 | 694 / 632 ps | 569 / 536 ps | none / 605 ps | none / none |
| 0.8 | 571 / 563 ps | 478 / 465 ps | none / 426 ps | 558 / 569 ps |
| 0.9 | 503 / 519 ps | 423 / 424 ps | 474 / 336 ps | 411 / 393 ps |
| 1.0 | 461 / 490 ps | 387 / 398 ps | 310 / 278 ps | 332 / 303 ps |
| 1.1 | 433 / 466 ps | 362 / 380 ps | 244 / 241 ps | 282 / 253 ps |

- On gf180mcuD the double tail decides faster at every supply, by 11 to 23 %:
  its latch has a tail of its own, sized for speed, and neither stage stacks
  more than three transistors between the supplies, where the StrongARM stacks
  four. On sky130A, where the StrongARM's sizes were chosen by post-layout
  sweeps (an input pair of eight 2 µm multipliers; see its parameter file), the
  StrongARM is faster wherever both decide, by 5 to 25 %, except at 0.9 of the
  supply and a common mode of half of it, where the double tail is 13 % faster.
  Only the double tail decides at 0.8 of the supply and a common mode of half of
  it, and only the StrongARM at 0.7 of the supply and a common mode of 0.8 of
  it. At ss, -40 °C and 0.9 of the supply on sky130A, after layout, both make
  every decision, the StrongARM in up to 0.91 / 0.52 ns and the double tail in
  up to 0.62 / 0.88 ns; at the nominal supply there, the StrongARM takes 0.42 /
  0.37 ns and the double tail 0.46 / 0.54 ns, which at the common mode of 0.8 is
  over the 500 ps limit.
- Until their latches commit, both comparators move their inputs by similar
  amounts on gf180mcuD (113 to 156 µV for the double tail, 80 to 142 µV for the
  StrongARM), and the StrongARM more on sky130A (305 to 593 µV against 242 to
  343 µV), where its input pair is as wide as the double tail's (16 µm) and
  twice as long. As each pair's drains fall at rates that differ with the input,
  their difference couples into the inputs through the pair's gate-drain
  capacitance. After that, by the time the outputs differ by half the supply,
  the StrongARM moves them much more on gf180mcuD (194 to 737 µV against 7 to 99
  µV for the double tail), and on sky130A at a common mode of half the supply
  (1.29 to 2.18 mV against 63 to 117 µV), but less at 0.8 of it (47 to 288 µV
  against 246 to 364 µV). The StrongARM's input pair's drains swing with its
  latch as it regenerates; the double tail's input pair sees the latch only
  through the switches' gates, and its drains, `fn` and `fp`, both fall to
  ground whatever the decision. That later part comes back as the comparators
  reset. Both move the inputs' common mode as their pairs' channels form and
  their drains fall: on gf180mcuD by about as much, as the pairs are as large (7
  to 32 mV for the StrongARM, 8 to 34 mV for the double tail), on sky130A the
  StrongARM more (27 to 63 mV against 13 to 40 mV), as its pair there has twice
  the double tail's area.
- It takes more energy per decision: at the nominal supply and a common mode of
  half of it, 1.67 pJ against 0.98 pJ from the supply on gf180mcuD (1.7 times),
  and 0.50 pJ against 0.22 pJ on sky130A (2.3 times); the double tail's measured
  on its first layout, the StrongARM's after layout of its picture with its
  dummy switches (commit c2361ebf9; 0.92 and 0.21 pJ before them). While `fn`
  and `fp` fall, the latch's tail already drives current through the PMOS latch
  into the switches, which still hold the outputs low; the latch's tail is twice
  as wide as the StrongARM's on both PDKs. Its clocks' loads take about as much
  as the StrongARM's, since the StrongARM's dummy switches put `clkb` on it too:
  charging them from a driver's supply takes 0.33 pJ per decision for `clk` and
  `clkb` together against 0.32 pJ for the StrongARM's on gf180mcuD (0.19 pJ its
  `clk`'s, 0.13 pJ its `clkb`'s; its `clk` alone took 0.18 pJ before its dummy
  switches), and 0.12 against 0.11 pJ on sky130A (0.07 and 0.04 pJ), which the
  figures above leave out.
- It needs two clock phases, whose timing it depends on (see above), as the
  StrongARM does since its dummy switches, and more transistors before the dummy
  switches (12 rather than 11), 15 each with them. As their pictures drew them
  before the dummy switches, its layout was smaller, 14.41 × 14.85 µm against
  14.86 × 18.93 µm on gf180mcuD (24 % less area) and 9.16 × 15.135 µm against
  11.16 × 15.805 µm on sky130A (21 % less); with the gaps that it stated before
  they were `auto`, before step 8c's metal around the matched contacts, 5 % more
  and 2 % less. Both comparators have four rows of transistors, the double
  tail's between three tap rows rather than two.
- Its offset is smaller than the StrongARM's on gf180mcuD, with an input pair of
  the same area (18.0 mV against 25.2 mV at 3 sigma, in the schematic), and
  about twice the StrongARM's on sky130A, whose pair there has twice the double
  tail's area (24.6 mV against 12.8 mV). Much of the double tail's is the
  switches', which the input stage's gain divides (see the parameter files).
  These are at 0.6 of the supply, where the double tail's spec measures the
  offset (see "Spec"). At half the supply, where the StrongARM's spec measures
  it, the double tail has 14.3 mV on gf180mcuD and 25.0 mV on sky130A in the
  schematic (14.3 and 25.1 mV after layout; scratch code, the spec's 30
  samples), and the StrongARM 17.4 and 12.5 mV with its dummy switches (its
  spec's 30 samples, in the schematic; 18.5 and 10.6 mV before them, at earlier
  sizes).

## Layout

### The picture wanted

Written down from layout principles before trying the rows:

```text
tap vdd
M11 | M11              # the latch's tail, clkb's only device
M9 | M10               # PMOS latch
M7 M5 | M6 M8          # NMOS latch and switches, sharing the outputs' drains
tap vss                # shields the input stage from the latch's swing
M0 | M0                # the input stage's tail, clk
D M1 M2 | M1 M2 D      # input pair: a cross-coupled quad, common centroid,
D M2 M1 | M2 M1 D      # with dummies (D) at the ends of its rows
M3 | M4                # precharge, clk
tap vdd
```

- The input pair sets the offset, so it gets the most care: a cross-coupled
  quad, each device in four places whose centroid is the middle of the quad, so
  that a gradient in either direction changes both alike, with dummy fingers at
  the ends of its rows so that its outer fingers see the same edges as its inner
  ones.
- The two halves are mirror images about a vertical axis, so that `fn` and `fp`,
  and `outp` and `outn`, get the same parasitics; the tails are on the axis.
- Each clock stays in its own stage: `clkb` drives only M11, at the top, and
  `clk` only M0 and the precharge switches, in the input stage. A tap row
  between the stages shields the input stage, whose `fn` and `fp` integrate the
  input for the switches, from the latch's full swing.
- The nets that cross the axis cross where they are: the outputs in the latch
  stage, and the quad's inputs and drains in the input stage, so that neither
  stage's crossing nets pass the other stage. `fn` and `fp` are short: the input
  pair's drains, the precharge switches' drains, and the switches' gates just
  across the tap row.
- The inputs come in at the bottom, from the DAC, and the outputs and clocks
  leave at the top, to the SAR's logic: inputs and outputs, whose coupling is
  kickback, are at opposite ends.

With the dummy switches (see [Dummy switches](#dummy-switches)), each stands
beside its switch, sharing its node's diffusion: MD3 and MD4 at the precharge
row's ends, MD11 at the PMOS row's. Their clocks then reach into the other
stage: `clkb` to MD3 and MD4, `clk` to MD11.

### The layout drawn

The diagram declares the picture wanted's rows, but for the quad, their gaps
`auto`: as near as the rules let them, the lowering widens them to the room that
the routing needs. The pictures needed, from the top 100, 1270, 100, 100, 190
and 100 nm on gf180mcuD (100, 1130, 100, 100, 230 and 100 nm without the dummy
switches, and 160, 880, 160, 160, 230 and 160 nm before the first via1s of the
matched devices were enclosed by 0.12 µm, commit 5e67809eb, and the taps' rails
on their nets 0.50 µm tall) and 105, 1435, 65, 65, 370 and 80 nm on sky130A
(105, 955, 65, 65, 370 and 65 nm without them; it stated 1450, 2060, 840, 1450,
840 and 840 nm, and 1060, 1520, 600, 1060, 600 and 600 nm, before), and the
authored construction derives its own, 100, 1110, 100, 100, 1625 and 100 nm on
gf180mcuD and 65, 590, 65, 535, 1145 and 65 nm on sky130A:

```text
tap vdd
MD11 M11 M9 | M10 M11 MD11  # the latch's tail sharing tail2's diffusion with the PMOS latch, and its dummy switch at the row's ends
M7 M5 | M6 M8               # NMOS latch and switches, sharing the outputs' drains
tap vss
M1 M0 | M0 M2               # the input pair, a plain mirrored pair, its tail between its halves
MD3 ~ M3 | M4 ~ MD4         # precharge, each switch's dummy at the row's end, stepped onto its drain
tap vdd
```

The input pair is a plain mirrored pair, each device's fingers on its side of
the axis (see [Plain pair or quad](#plain-pair-or-quad)), its tail M0 between
its halves. The rows engine's layout chose that order: with the pair in the
middle, each input's column ran up through the latch stage beside an output's,
and by the time the outputs differed by half the supply the inputs had moved 232
rather than 111 µV on gf180mcuD. Here the inputs leave the pair's gates on `m2`
tracks below the input row, which never reach the latch stage, and `clk`'s strap
stands on the axis between M0's halves, away from the inputs' gates. The latch's
tail M11 is at the ends of the PMOS latch's row, so that it shares `tail2`'s
diffusion with the latch's sources, and its dummy switch MD11 beyond it. The
input stage is upside down below the ground's tap row, so that `fn` and `fp`
reach the switches across one tap row.

Its stick diagram, `double_tail.stk`, routes the rows, as three pictures did
until its port: `LATCH` and `INPUT`, the two stages, stacked so that their
columns lined up, and `FEEDBACK`, the outputs' `m4` crossing, drawn over the
latch's lines `high` and `low`; with the dummy switches, `LATCH_DUMMY_SWITCHES`,
`INPUT_DUMMY_SWITCHES` and `FEEDBACK_DUMMY_SWITCHES`, the same with the dummies'
regions and their clocks' columns. The diagram writes both constructions, the
dummy switches' under `when = dummies`, and keeps the pictures' column names
(see [The stick diagram](#the-stick-diagram)):

- `vdd` reaches the rows through its tap rows' rails and two `m3` trunks, V and
  W, at the cell's sides, mirror images; `vss` through the rail of the tap row
  between the stages, which the diagram widens so that the two stages' straps
  that meet it at one x land on it apart (see
  [The stick diagram](#the-stick-diagram)).
- `fn` and `fp` each rise on an `m3` trunk, F and G, from the precharge
  switches' drains through the input pair's to the switches' gates, each row's
  contacts collected on `m2`.
- Each output's drains, in the NMOS and the PMOS latch's rows, are collected on
  `m2` and fed out to an `m3` trunk, O and Q, outside F and G. The latch's gates
  of each output rise on an `m3` spine, N and P, from the NMOS latch's gate to
  the PMOS latch's, and the outputs cross on `m4` (see
  [The picture's crossing](#the-pictures-crossing)).
- `clkb` rises from M11's gates on `m3` columns, K and L, to a bar over the PMOS
  row; `clk` joins M0's gate to the precharge switches' on `m1`, on the axis.
  With the dummy switches, K and L also jog on `m2` to E and H, down to MD3's
  and MD4's gates, and `clk` rises on the axis to `m4`, out to C and D, up to
  MD11's gates.
- Each input leaves its gate on an `m2` track below the input row, outwards.

The pins are `inp`'s and `inn`'s tracks, on `m2`; `clk`'s strap between its two
rows' gates, on `m1`, or with the dummy switches its `m4` run, and a `vss`
strap, on `m1`; and on `m3` the `clkb` bar, W for `vdd`, and O and Q for the
outputs. No port declares an edge. As the diagram draws it, the cell is 15.31 ×
17.98 µm (275.3 µm²) on gf180mcuD and 10.39 × 16.565 µm (172.1 µm²) on sky130A,
430 nm narrower and 200 nm taller there since the lowering's lengths are one
level ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
step 7). It passes DRC and LVS on both, the symmetry test, which compares 160
(gf180mcuD) and 186 (sky130A) parasitics with their mirror images', the nearest
its tolerance the outputs' capacitances to `clkb`, 0.47 of it on gf180mcuD and
0.79 on sky130A (see "The stick diagram"), and the matching test with the
shortfalls that [Matching](#matching) lists. The historical results below are of
an earlier cell, 14.53 × 17.15 µm (249.2 µm²) and 10.40 × 16.51 µm (171.7 µm²),
whose nearest were the outputs' capacitances to `tail2` on gf180mcuD, 0.49, and
to `vss` on sky130A, 0.60.

Historical results before and after layout, the worst over each test's
conditions, with SKY130 at 2 ns, a 500 ps decision limit and 1.33 pJ budget:

|  | gf180mcuD | post-layout | sky130A | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| Correct decisions (±5 mV) | all | all | all | all | all |
| Correct decisions, `clkb` half an edge late | all | all | all | all | all |
| Decision time | 523 ps | 666 ps | 365 ps | 542.8 ps, over its limit | 1.5 ns, 500 ps |
| Kickback until the latch commits | 191 µV | 180 µV | 418 µV | 412 µV | 1 mV |
| Residual at the next decision | 1.06 µV | 1.06 µV | 5.5 µV | 13 µV | 1 mV |
| Outputs at the end of the reset | 0.35 mV | 0.37 mV | 1.42 mV | 2.43 mV | 5 % of the supply |
| `fn`, `fp` at the end of the reset | 2.967 V | 2.966 V | 1.611 V | 1.610 V | 95 % of the supply |
| Offset without mismatch | -0.03 mV | 0.58 mV | 0.09 mV | 0.08 mV | ±1 mV |
| 3-sigma offset (176 samples; its 95 % bound) | 17.5 mV (19.2) | 19.0 mV (20.8) | 22.6 mV (24.8) | 22.8 mV (25.0) | 30 mV |
| Mean offset, its 95 % bound | 0.77 mV | 1.12 mV | 1.00 mV | 0.95 mV | 5 mV |
| Offset per threshold gradient | 6.93 µm | 6.89 µm | 3.99 µm | 4.00 µm | 300 µm |
| Offset per current-factor gradient | 8.41 µV per %/mm | 9.66 µV per %/mm | 0.956 µV per %/mm | 0.996 µV per %/mm | 3 mV per %/mm |
| Energy per decision | 2.71 pJ | 3.10 pJ | 1.118 pJ | 1.309 pJ | 3.69 pJ, 1.33 pJ |
| Weighted input coupling | 0 | 0.0221 fC | 0 | 0.0087 fC | 0.077 fC, 0.118 fC |
| Width | 14.53 µm |  | 10.40 µm |  | 57.58 µm, 37.575 µm |
| Area | 249.2 µm² |  | 171.7 µm² |  | 339 µm², 279 µm² |

(The reset levels are at 0.9 of the supply, the worst.) In that run, after
layout on sky130A a decision took 542.8 ps at ss, -40 °C and 0.9 of the supply,
42.8 ps (8.6 %) over its 500 ps limit, and 546.3 ps in the authored
construction: each extracted finger has its diffusion's stress, which SKY130's
models read (proposals/done/diffusion_stress.md), its mobility's term too since
ngspice's patch (third_party/ngspice/README.md, "Patches"; 522.7 and 526.0 ps
before it), and the block then listed its decision time as a shortfall after
layout on sky130A: neither the rows' dummies, drawn, nor a wider latch or latch
tail met both the former decision time and energy budget. That listing is
removed after normal qualification at 3 ns (see above). The tightest margins
within the former limits were sky130A's energy, 21 fJ (1.6 %) inside its 1.33
pJ, at sf, 125 °C and 1.95 V, 12 fJ (0.9 %) in the authored construction, and
its precharge, 4.6 % inside, at ss, -40 °C and 0.9 of the supply. Layout adds 49
% to sky130A's worst decision, the wiring and the stress, and 27 % to
gf180mcuD's, the wiring and Ledare's estimate of the stress: the extraction puts
4.8 fF on each output's nodes on gf180mcuD and 5.0 fF on sky130A, against its 5
fF load, and 3.7 and 4.3 fF on `fn`'s and `fp`'s. Without the dummy switches,
with the gaps that the layout stated before they were `auto`, before step 8c's
metal around the matched contacts, in a cell 5.40 and 3.82 µm taller, it decided
in 586.7 and 473.0 ps, and the 3-sigma offsets of 30 of ngspice's samples, drawn
in the netlist's order, were 19.0 and 26.3 mV. The offsets before and after
layout are of the same samples, each device's values dealt by its identity
(ledare/sim/mismatch.py), so layout adds what its wiring and the stress do, 8 %
on gf180mcuD and 2 % on sky130A. The [qualification](qualification/README.md)
gives the authored construction's results beside these.

Before the mobility-stress patch, a historical 2 ns sweep tried row-end dummies
to address the 522.7 ps decision. Drawn and connected, they took 533 ps and 0.8
% more than the then-1.33 pJ budget, in 200.4 rather than 171.7 µm²: the
dummies' junctions and gates loaded `fn` and `fp`. With dummies, PMOS latch
widths of 7, 7.5 and 8 µm and latch-tail widths of 28 and 30 µm met 500 ps only
at 8 µm, with 1.0 % and 1.6 % timing margin, but exceeded energy by 3.3 to 6.1
%. Without dummies, a wider latch or tail met timing but exceeded energy; the
7.5 µm latch had 1.8 % timing margin and a 0.5 % energy shortfall. These
alternatives were not adopted. A probe that only lengthened end fingers'
diffusion omitted the dummies' loading and could not qualify them.

### The picture's crossing

`FEEDBACK` crosses the outputs on two `m4` lines over the latch's `high` and
`low`, where the latch's gates' spines N and P lift to `m3`: `outp` runs from
its trunk O to P on `low`, and `outn` from Q to N on `high`. Each output also
runs on the other line, from its trunk to a turn, T or U, that joins its two
lines, and on past the turn to an end at nothing (`◦`). The crossing's half turn
about the middle of the two lines,
`half_turn(outp="outn", O="Q", N="P", within=("high", "low"))`, makes the two
ends each other's images, so that the lowering draws them towards the axis until
the other output's via on N or P stops them. So each output has `m4` on both
lines, out to a spacing from the other's via, and the turns are mirror images,
both tees:

```text
               O                       T     N                     P     U                       Q
high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅◦   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                       ┇                                 ┇                       ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
```

The ends balance the outputs' coupling to the clock. `clkb`'s risers K and L
stand between the trunks and the spines; on sky130A their vias are 0.2 µm above
`high`'s `m4` and 0.9 µm above `low`'s. The authored construction keeps its
turns between the risers and the spines (its `turn_clock_lane` orders), so that
each output's `m4` passes under its own side's riser on both lines. The picture
can't state that order, between a turn and a riser that share no line, and
without the ends the lowering drew the turns beside the trunks, where the runs
to them are shortest: `outn`'s `m4` still passed under L on `high`, from N to Q,
but `outp`'s passed under K only on `low`, and on sky130A `clkb` coupled 0.249
fF to `outn` and 0.236 fF to `outp`, 0.0007 fF past the symmetry test's
tolerance (0.01 fF and 1 %). With the ends, each output's `m4` passes under its
own riser on both lines again, and the two couple 0.2527 and 0.2521 fF (the
authored construction: 0.2511 and 0.2497 fF). These figures, and those of the
next paragraph but its last two sentences, are from sky130A's switches in one
finger, at the gaps that the layout stated before they were `auto`; with two,
`clkb` coupled 0.2621 and 0.2615 fF there, and the outputs 0.710 fF, and at the
gaps that the layout derives, 0.3461 and 0.3413 fF, and 0.689 fF, as the rows
stand nearer the crossing.

On sky130A the ends cost 0.5 ps of the worst decision (495.4 rather than 494.9
ps), as each output's `m4` runs nearer the other's: the outputs couple 0.725
rather than 0.677 fF, as in the authored construction (0.727 fF, 494.8 ps). On
gf180mcuD they take the offset without mismatch from 0.78 to 0.58 mV. The
crossing's other asymmetry is its vias on N and P, which stack `m4` on N's on
`high` and on P's on `low`; no capacitance that the symmetry test compares
differs from its image's by more than 0.65 of its tolerance on gf180mcuD (the
outputs' to `tail2`) and 0.67 on sky130A (to `vss`), where the gaps stated
before had them 0.71 (to `vdd`) and 0.76. The direct crossing, each output on
one line only, failed the symmetry test on sky130A and the offset without
mismatch on gf180mcuD (1.186 mV against 1 mV). On sky130A the switches' second
finger took a quarter of that margin: the outputs' capacitances to ground
differed by 19.0 aF, against 14.9 aF (0.58 of the tolerance) with one, for a
reason not established (see below), at the gaps stated before; at the gaps that
the layout derives, by 16.3 aF (0.67).

### The stick diagram

`double_tail.stk` was written from the six pictures and held to them by
framework_tests' `stick_pictures_test` before the block drew from it
(proposals/done/stick_blocks.md, step 5). It differs from them where a diagram
can't say what they drew:

- `vss`'s pin is the ground rail, where the pictures' was the input pair's strap
  to it: a rail strap takes no pin.
- The ground rail is 700 nm tall on gf180mcuD and 450 nm on sky130A, where the
  PDK's tap rail was: Stick's expansion straps each contact that a rail takes to
  a pin of its own, where a picture's rail straps share one at each place, and
  the NMOS latch's and the input pair's `vss` contacts at x 0 then land one
  above the other. The cells are no taller for it.
- The crossing's `m4` runs on `high` and `low` name their vias on N and P,
  `n_high` and `p_low`, which two `left_to_right`s of what the pictures drew
  use: a wire is named by its track, net and first join, and outn's `m4` and
  `m2` runs on `high` both start at N.

Its cells are 275.3 µm² on gf180mcuD (the pictures' 274.6, +0.25 %) and 177.1
µm² on sky130A (184.5, −4.0 %); without the dummy switches 265.7 and 146.7 µm²
(280.1 and 166.7). gf180mcuD keeps every single cut that the pictures stated;
dropped one at a time, second cuts made the cell 307.33 µm² for the outputs',
293.27 µm² for fn's and fp's and 286.96 µm² for tail2's. On sky130A every other
via takes two cuts in the same cell, but the outputs keep one: two widen the
crossing's `m4` via on P, past which outn's free end on `low` starts, so that
outn's `m4` covers less of `clkb`'s jog to MD4's gate than outp's covers of the
jog to MD3's, and the two outputs' couplings to `clkb` differed by 1.64 of the
symmetry test's tolerance (0.919 against 0.888 fF), against 0.79 with one cut
(0.771 against 0.757 fF), where the pictures' stood at 0.42. Moving the jogs
between the crossing's lines left no room on sky130A for four `m3` columns
between MD3's and MD4's gates; below the NMOS latch it balanced `clkb` but left
`clk`'s couplings to the outputs, and on gf180mcuD `vss`'s, past the tolerance.

After layout, against the pictures' cells: on gf180mcuD the slowest decision
702.6 ps (694.8), the energy budget's worst 3.275 pJ of 3.688 (3.214), the
offset without mismatch 0.786 mV of 1 mV (0.584); on sky130A 601.0 ps of 750 ps
(587.6), 1.453 pJ of 1.6 (1.423) and 0.095 mV (0.084). The diagram draws 22 of
the 42 size variants that framework_tests pins: every one of the 21 that the
pictures drew, and gf180mcuD's NMOS latch at one more finger, which they didn't.

MD11's `clk` risers C and D stand on their gates' vias on both PDKs, each in
brackets with its via and `unordered` against the NMOS latch and the input row
(stick_format.md, "Row ends"), as the pictures stood them. Until the diagram
adopted the word (proposals/done/stick_column_places.md, step 2) a column that
passed a row stood within its ends or clear of them by half its width: on
sky130A the vias stand 0.115 µm outside the input row's ends, and the risers
stood beside them, joined by `m2`, while gf180mcuD's switches, NMOS latch, PMOS
latch and tail2 at twice their fingers stood a riser past the input row's end or
within the NMOS latch's, which the diagram refused. Freed, sky130A's cell is the
same size with two `m2` shapes fewer, gf180mcuD's the same, byte for byte, and
those four size variants draw; sky130A's tail1 at twice its length, which drew
with the risers beside their vias, doesn't: its via there falls over M1's gate.
`clk`'s pin without the dummy switches is the `m1` strap that joins the two
rows' gates, `pin = True`, as the pictures' was, where the diagram wrote an `m2`
stub on the axis over their shared via until a strap could take a pin.

The crossing's free ends, `outp`'s on `high` and `outn`'s on `low`, and the
inputs' on their tracks, stay listed as ends that no statement places
(`framework_tests/private/stick/double_tail_unpaired.commented.txt`). The
crossings cases place theirs by a `mirror_x` of each end line's own that leaves
the steps unpaired, each end at the other net's step's mirror place; here each
step stands on the other output's side, N carrying outn left of the axis and P
outp right of it, so that place lies within the other output's own `m4` run on
the same line, and the lowering refuses it (decisions/blocks.md, "The double
tail's layout is its stick diagram, ..."). The inputs' ends face only each
other's, on tracks with no column to give them a place.

### The procedural layout

`double_tail.stk.star`, the layout of the block `double_tail_procedural`, routes
the same rows, at the gaps that its own routing needs (above), as a procedural
layout (docs/procedural_layouts.md): a Starlark script, which the framework's
actions draw with no Python of the block's, with collectors, accesses, images
and orders. It was the authored construction, `route_authored` in
`double_tail_authored_layout.py`, with the authored routing API
(`ledare.layout.routing`: `Design`), which the double tail's layout drew where
its parameters chose it (`routing: AUTHORED`), as the variant
`double_tail_authored` did, until its port made it a block of its own, its cells
the same, byte for byte, and `routing` went from the parameters
(proposals/done/procedural_layouts.md, step 6b; decisions/blocks.md, "The double
tail's procedural layout is a block of its own, ..."). Its Python was test code
after it, to which a parity test held the script's graph, rows' declarations and
statements, byte for byte but for the rows' sources, at its sizes and every size
variant whose rows place, until step 8 of that proposal deleted it with
`Design`. The pictures were drawn from it, and draw the same construction, but
for the crossing's turns and ends (above), `clkb`'s jogs to the dummy switches
(below) and where the lowering puts some tracks, tens of nanometres apart; its
cell is 0.40 µm wider and 1.36 µm taller on gf180mcuD, and 0.63 µm narrower and
0.075 µm taller on sky130A. The lowering completes the orders that it leaves
open, as it completes a picture's: on sky130A, two of them, the precharge row's
`vdd` metal and supply below `clk_hub` on `m1`, take 0.19 µm of its height. It
is kept as the example of routes that depend on the parameters, which it chooses
from the placed rows and the PDK's figures:

- a supply's landing beside the rail's outer strap where the rail leaves room
  for it, else beyond the rail, on an `m1` extension of the rail;
- the feedback's `m2` branches between the latch's gates where both of their
  minimum areas fit, else from the axis side of both gates;
- a ground joint wherever the two stages' straps meet the rail at one x: on the
  axis at the block's sizes, and off it too where the input tail's fingers or
  multiplier double on gf180mcuD;
- reflections about corresponding extreme contacts, so that a collected drain
  may have several contacts;
- the dummy switches' clocks, where the parameters choose them
  (`dummy_switches`): `clkb` from M11's columns down to MD3's and MD4's gates,
  jogging between the ground's tap row and the input row, where the pictures jog
  below the latch's `low`, as a picture can't draw a column over latch_n's outer
  drain contact at its x on gf180mcuD; and `clk` from a via on the axis between
  the two stages' `clk` gates, out on `m4` to MD11's risers.

Only the first was beyond the pictures, which stated one landing for every size,
beside the outer strap, the via drawn at the rail's end
(proposals/done/routing_pictures.md, gap 17), for which the rail left no room
where the PMOS latch's or its tail's fingers double; with the dummy switches the
pictures drew those too. Of the 42 size variants of each that Ledare's tests pin
(`//framework_tests/private`, each size field with one more finger, twice the
fingers, each half as wide, or twice the length, on both PDKs), the pictures
drew 21 and the procedural layout draws 22, ten and twelve fewer than before the
input pair's keep-off refused a clock column over its gates (MP.10); the stick
diagram draws the same 22 ("The stick diagram"). Neither the pictures nor the
procedural layout drew eight: an odd number of a tail's fingers can't be split
between its two places, and with the dummy switches neither drew the precharge
switches in two fingers, as M3 then has `fn` at both ends, so that its gates and
M4's no longer meet on the axis, where `clk` lands. The pictures didn't draw the
NMOS latch's one more finger on gf180mcuD, where M11's `clkb` gate, which K
rises from, and `outn`'s gate access then stand at one x, which the picture drew
side by side. The pictures drew the feedback at every size where the authored
construction takes its branches to the axis side, as their spine could stand
over a gate's access, the pads of the vias that one run joins overlapping, and
they drew the ground joints wherever the authored construction does, as straps
at one x join.

Its sizes are the double tail's: `double_tail_procedural` is a block over the
double tail's schematic, spec, parameters' message, parameter files and
requirements, with its own single cuts (`_PROCEDURAL_SINGLE_CUTS` in
BUILD.bazel), and its whole suite checks the construction on both PDKs, but for
its spec's Monte Carlo and gradients, which it leaves unsimulated, which marks
it unfinished: it routes the double tail's rows at the double tail's sizes,
whose offsets the double tail's own tests measure. Its tests,
`double_tail_procedural_layout_test`, read its rows from the cells that its
actions drew, against the pictures', and check its mirror images, of the graph
that its host's action wrote, drawn through `ScriptLayout`. It passes its spec's
nominal tests after layout, DRC, LVS, the sign-off checks, the symmetry,
matching and electromigration tests, with the shortfalls of the pictures' rows,
and its golden pins what it draws. On sky130A its worst decision takes 593.6 ps
of 750 ps and 1.439 pJ of 1.6 pJ, and the nearest pair to the symmetry test's
tolerance (0.01 fF and 1 % of the larger) is its outputs' capacitances to `vss`,
0.59 of it (0.73 on gf180mcuD, to `tail2`); in the 2 ns qualification, under its
limits then, 496.7 ps and 1.322 pJ, 0.7 % and 0.6 % inside them, and 0.70 and
0.74 of the tolerance. Before the dummy switches its sizes on sky130A were the
switches in one 3 µm finger, at which it was qualified as the block's layout: at
the block's two fingers its outputs' capacitances to ground then differed by
0.95 of the tolerance (the [qualification](qualification/README.md)). As the
construction's value is in the routes above, Ledare's tests run DRC and LVS on
the size variants that take their other sides, and check that each takes them
(`//framework_tests/private:double_tail_procedural_variants_check_test_<pdk>`),
each drawn through `ScriptLayout` and its branches read from the host's graph.
With the dummy switches, MD11's `tail2` contacts end the PMOS row, and the rail
always has room for `vdd_top`'s landing, so the variants that take the `m1`
extension clear them: on gf180mcuD the PMOS latch's doubled fingers without the
dummy switches (the extension and the axis-side branches) and with them (the
axis-side branches), the tail's doubled fingers without them (the extension,
with the branches between the gates) and the input tail's doubled multiplier
(ground joints off the axis), and on sky130A the tail's widths times 3/2 without
them (the extension). No variant of one change takes the axis-side branches on
sky130A, as the PMOS latch's doubled length did at the one-finger switches
before; gf180mcuD's take them. As the double tail's layout, it passed the
unchanged spec after layout on both PDKs, before the dummy switches (the
qualification); its block's suite reruns the nominal part of it.

On gf180mcuD the lowering keeps the room of DMF.5's end pads at its vias' cuts
([decisions](../../docs/internal/decisions/routing.md#routing-statements), "The
lowering keeps the room of the end pad ..."). The procedural layout's clkb drop,
whose via stands between the ground's tap row and the input row, keeps its room
on m2 there, which stands the two rows 0.15 µm further apart than their least:
the input pair's sources, on tail1, then stand 0.54 µm from the tap row, past
the 0.39 µm of a tap row stacked beside their row (GF180MCU 14.3.4 item 3, a
guideline). The gap pinned at the least can't hold the room, and at 150 nm, the
least that holds it, the sources stood 0.44 µm off when they stood 0.51 µm off
unpinned; releasing the drop's room (`no_end_pads` at its vias) would keep them
at 0.39 µm, but leave the drop without its pads. The block declines the two
sources (in its exceptions file); the latch-up tap distance still holds them.

### Plain pair or quad

The first layout, the rows engine's, offered the input pair as a cross-coupled
quad, its pairs crossing above the rows, between the quad's rows or below them.
A sweep through layout and the spec compared it with the plain pair
(decisions/blocks.md, "The comparators keep their plain input pairs"): next to
it, the quad decided 11 % later on gf180mcuD, kicked back 1.7 times as much,
took 14 % more energy and was 2.2 times the area, over the area limit; on
sky130A it failed its decisions at more conditions, didn't precharge `fn` and
`fp` at the slow corners at 0.9 of the supply, decided wrongly at one of them
and took more energy than the limit, in 2.5 times the area. What it buys is
microvolts of the threshold's offset under a gradient, and none of the current
factor's: at the gradients that the specs assume, the plain pair's offset is 2.3
% of its limit on gf180mcuD and 1.3 % on sky130A (see [Gradients](#gradients)).
The choice would turn only if a spec assumed about 430 mV/mm (gf180mcuD) or 750
mV/mm (sky130A) of threshold gradient or more, and then only with the quad's
area allowed. The quad went with the rows engine's layout, as neither of the
layouts draws one, and the parameters that chose it, `input_pair` and
`quad_crossings`, went with it.

## Dummy switches

As `clk` rises, M3 and M4 turn off, and the charge of their channels and of
their gates' overlap goes, about half of it, into `fn` and `fp`, which it kicks
above the supply; as `clkb` rises, M11 kicks `tail2`. A kick forward-biases the
PMOS junctions on the node past 0.1 V, SKY130's figure and, when the dummies
were chosen, Ledare's rough estimate of GF180MCU's, which is 0.3 V since
2026-12-05: without dummy switches the voltage test found them up to 0.29 V on
gf180mcuD and 0.33 V on sky130A, M9's and M10's sources and M11's drain the
worst, and listed `fn`, `fp`, `outn`, `outp` and `tail2` for it. A dummy switch
on each node, its drain and source both there and its gate on the other clock,
turns on at the same edge and takes about as much back (ledare's `DummySwitch`,
[intents.md](../../docs/intents.md#dummy-switches)): MD3 and MD4 on `fn` and
`fp`, gated by `clkb`, and MD11 on `tail2`, gated by `clk`, each half its
switch's width, as a switch's charge splits about evenly between its two nodes.
With them the worst forward bias is 0.072 V on gf180mcuD, MD3's source and M3's
drain, and their mirror images', at sf, 125 °C and 1.1 of the supply, and 0.075
V on sky130A, MD11's and M11's at fs, 90 °C and 0.9 of it, within the figure,
and `_EXCURSIONS` lists the nodes' overshoots alone (see
[Electromigration](#electromigration)).

The parameters choose them, `dummy_switches { precharge: 1/2, tail2: 1/2 }` on
both PDKs (`DummySwitches` in double_tail.proto), each ratio of its own, so that
a sweep can vary either; a variant that clears the field draws the block without
them, from the pictures `LATCH`, `INPUT` and `FEEDBACK`, which stay for that
comparison, and states its own single cuts in place of the parameter files', as
they say: `outn`'s and `outp`'s, and `tail2`'s on gf180mcuD and `tail1`'s on
sky130A, without the dummies' terminals' nets and, on sky130A, the vias that
only the dummies' pictures draw. It then draws the cells that the layout drew
before the dummy switches, 248.7 and 167.7 µm² at the PDKs' least spaces, and
253.8 µm² on gf180mcuD at G13's relaxed ones (`double_tail_layout_test`). The
procedural layout's block states its own single cuts (`_PROCEDURAL_SINGLE_CUTS`
in BUILD.bazel), and a variant of it that clears the field draws without them
too (`double_tail_procedural_layout_test`). A ratio that the rows can't draw is
refused: `tail2: 1/4` on gf180mcuD can't split MD11's one finger between its two
places.

The rows put each beside its switch, sharing its node's diffusion with it:
`MD3 ~ M3 | M4 ~ MD4`, MD3 one 0.5 µm finger at the precharge row's end, stepped
onto M3's 1 µm drain (the `~` mark), and `MD11 M11 M9 | M10 M11 MD11`, MD11 half
of M11's fingers, at M11's width, at the PMOS row's ends. Their clocks come from
the other stage. `clkb` reaches MD3 and MD4 from M11's columns K and L, each of
which jogs on `m2` on a line below the latch's `low`, to E and H, which drop
between the input pair and its tail, M1 and M0 (M2 and M0), to MD3's and MD4's
gates, crossing `inp` and `inn` as mirror images. `clk` reaches MD11 from its
`m1` wire on the axis, up to `m4` there and out on it to two `m3` risers, C and
D, beside K and L, up to MD11's gates; `clk`'s pin is that `m4` run. The
pictures with them are `LATCH_DUMMY_SWITCHES`, `INPUT_DUMMY_SWITCHES` and
`FEEDBACK_DUMMY_SWITCHES`, and the procedural layout branches on the field (see
[The procedural layout](#the-procedural-layout)).

The worst over each test's conditions, without them (main at 4913437b) and with
them, after layout, but for the voltage test's, which simulates the circuit, not
its extraction:

|  | gf180mcuD, without | with | sky130A, without | with | Limit |
| -- | -- | -- | -- | -- | -- |
| Worst PMOS forward bias (the voltage test) | 0.29 V | 0.074 V | 0.33 V | 0.075 V | 0.1 V (gf180mcuD's 0.3 V since 2026-12-05), 0.1 V |
| Decision time | 602.6 ps | 610.8 ps | 474.7 ps | 493.7 ps | 1.5 ns, 500 ps |
| Energy per decision | 2.829 pJ | 3.110 pJ | 1.166 pJ | 1.313 pJ | 3.69 pJ, 1.33 pJ |
| Offset without mismatch | 0.73 mV | 0.58 mV | 0.09 mV | 0.08 mV | ±1 mV |
| 3-sigma offset (its 95 % bound) | 19.9 mV (21.8) | 19.7 mV (21.6) | 23.6 mV (25.9) | 23.6 mV (25.9) | 30 mV |
| Weighted input coupling | 0.0251 fC | 0.0224 fC | 0.0162 fC | 0.0146 fC | 0.077 fC, 0.118 fC |
| Area | 249.2 µm² | 230.9 µm² | 167.7 µm² | 171.7 µm² | 339 µm², 279 µm² |

Their gates load both clocks, and so does the clocks' longer wiring: a decision
on sky130A takes 1.118 pJ before layout, against 1.042 pJ without them, and
1.313 pJ after, against 1.166 pJ, and sky130A's limit was 1.2625 pJ, a quarter
above what a decision took when it was set. A diagnostic copy of the extraction
put most of the excess after layout in the clocks' wiring, at 1.311 pJ: with
`clk`'s capacitance halved, 1.269 pJ; with both clocks' at main's, 1.233 pJ,
which no drawing reaches. The user raised sky130A's limit to 1.33 pJ, 1.5 %
above that 1.311 pJ (requirements/sky130A.txtpb). On gf180mcuD the energy keeps
16 % of its 3.69 pJ limit.

MD3's and MD4's outer terminals, 0.5 µm wide, hold one contact on gf180mcuD (two
need 0.83 µm) and one `mcon` on sky130A, which the redundant cuts accept by that
width since the user's decision of 2026-12-06 (decisions/signoff.md, "The
redundant cuts hold every connection to two cuts ..."), the exceptions pinning
them, so that `double_tail` on sky130A states neither net. Before it, a net
whose contacts kept one cut was stated whole (decisions/blocks.md, "A block's
parameters state the nets whose connections keep single cuts, ..."): the
parameters state `fn` and `fp` so, and the lowering then makes no room for a
second cut at their vias, 5 `via1`s and 3 `via2`s a side of which keep one. The
room that it made took the cell from 230.9 to 271.8 µm² on gf180mcuD and from
171.7 to 179.2 µm² on sky130A, as the same room took main's from 217.2 to 249.2
and from 155.1 to 167.7 µm². On sky130A, the two cuts that the lowering tried at
M11's and at MD3's and MD4's `clkb` gate accesses, which can't be proven apart
from the outputs' vias on the latch's `m2` and from `clk`'s via on the axis,
took it to 173.1 µm² and kept `clk`'s via at one cut; the parameters name those
four vias (`at`), which keep one cut. `tail2`'s vias at the PMOS row kept one
cut on both PDKs (7 and 11), with another net's `m1` in their lanes. In
`double_tail_procedural`, since 2026-11-20, sky130A's `tail1` and `tail2` take
two cuts in the same cell, and it no longer states them; on gf180mcuD two cuts
at `tail2`'s fit in the same cell too, but move the symmetry test's nearest
comparison, the outputs' capacitances to `tail2`, from 72.8 % to 82.5 % of its
0.0188 fF tolerance, so it keeps them at one.

`clkb` may fall up to 1 % of a period after `clk` rises
(`clkb_delay_period_fraction`), and a dummy switch then turns that much apart
from its switch and takes back less of its charge: in the schematic, at the
use's highest supply, with both of `clkb`'s edges 1 % late, the forward bias
reaches 0.114 V on sky130A, over its figure, and 0.133 V on gf180mcuD, over the
0.1 V that held it then and within today's 0.3 V, and 0.5 % late, 0.058 and
0.071 V, within both. The spec's late-`clkb` test checks the decisions there,
not the junctions.

Two other layouts were weighed:

- `latch_p` reordered, `M9 M11 MD11 | MD11 M11 M10`, `clk` on one column on the
  axis, which shortens the clocks' wiring: on sky130A, as extracted with commit
  c52e2bd44, 1.2647 pJ against the 1.2625 pJ limit and the worst decision 500.8
  ps, 0.8 ps over its limit, at ss, -40 °C, 1.62 V and a common mode of 0.8 of
  it, and a matching shortfall more, M9/M10's dummies, as the latch's pair then
  ends the row; on gf180mcuD it doesn't draw, `clkb`'s riser and MD3's gate
  column 0.38 µm apart where they need 0.56 µm.
- `tail2: 1/4` on sky130A, MD11 one finger each side: 1.2648 pJ and 490.8 ps,
  but `tail2`'s forward bias 0.123 V, over the figure; with the reorder it
  doesn't draw, M11's `clkb` head too near MD4's gate for two columns.

`clkb`'s columns were first drawn straight down from K and L, which on gf180mcuD
draw cannot stand over latch_n's outer `outp` contact, and then down E and H
over the input pair's gates, where the matching test found `clkb` covering 14 %
of M1's and M2's gate area on gf180mcuD and 8.3 % on sky130A, against the
precise pair's 1 %; outside C and D, with the pair's same metal stated to keep
them off its gates, the cells grew to 318 and 237 µm². Between the pair and its
tail they cover none of it.

## Electromigration

The electromigration test (`:double_tail_<pdk>_electromigration`) holds the
layout's wires and cuts to the PDK's limits over the activities that the spec
declares (`@activity`), at every corner and 0.9, 1.0 and 1.1 of the supply
(1.083 on sky130A), at the SAR ADC's chip's temperature (`SAR_ADC`'s `lifetime`:
125 °C on gf180mcuD, 90 °C on sky130A), as the StrongARM's: clocked without
pause at its use's clock, its inputs on the DAC's top plates, deciding the
smallest input every cycle, of either sign, at half the supply or at 0.8 of it.
Both ends of the input range are needed: at tt and the nominal supply the supply
current is the larger at 0.8 of the supply on gf180mcuD, 96 against 86 µA, and
at half of it on sky130A, 145 against 119 µA. Each transient runs two periods,
the second measured, periodic within 0.004 % but at ss and 0.9 of the supply on
sky130A, at half of it, within 0.14 % (a scratch probe).

The smallest input's runs steer the latch, but hardly the input stage, whose
sides discharge nearly alike until the latch regenerates. The inputs are a
differential pair (`M1`/`M2`), so the spec says which of its hooks hold each
input above the other (decisions/specs.md, "A block with a differential pair at
its inputs declares its steered states, ..."): two more activities, a run of a
large input of each sign (`large_positive_at_0_8_of_supply`,
`@activity(steered="inp")`, and `large_negative_at_0_8_of_supply`,
`steered="inn"`), the DAC's bottom plates 0.4 of the supply apart at the top of
the input range, 0.6 and 1.0 of it, the most that the supply allows there, where
a SAR's residue is up to half the supply. On the picture, on gf180mcuD it raised
the integrating nodes' wires, `fp`'s and `fn`'s vias from 0.17 to 0.22 and their
`m2` and `m3` from 0.16 to 0.21, the first tail's `m2` from 0.16 to 0.21 and
`vdd`'s `m1` stub from 0.39 to 0.41, and on sky130A no wire at 0.2 of its limit
or more moved. That end bounds the other: at half the supply, half of it apart,
no wire carried more than at 0.8 or in the smallest input's runs (a measurement
with both ends declared).

Sign-off simulates the block's extraction since 2026-12
([decisions/signoff.md](../../docs/internal/decisions/signoff.md#the-electromigration-test),
"Sign-off simulates the netlist that a target's spec check simulates after
layout ..."). After layout:

| Worst, of its limit | gf180mcuD, 125 °C | sky130A, 90 °C |
| -- | -- | -- |
| The block | 0.42: `vdd`'s `m2`, 0.31 µm, 0.284 mA/µm on average, at ff and 1.1 of the supply, deciding positive at 0.8 of it | 0.48: `vdd`'s `m2`, 0.14 µm, 2.91 mA/µm RMS, at sf and 1.083, positive at half the supply |
| Next | 0.41: `vdd`'s and `vss`'s `m1`, 0.26 µm, 0.277 mA/µm, at ff, a large input positive at 0.8 | 0.35: the outputs' `via1`, 0.102 mA a cut, at sf and 0.9 of the supply, at half of it |

On the schematic:

| Worst, of its limit, as the diagram draws it | gf180mcuD, 125 °C | sky130A, 90 °C |
| -- | -- | -- |
| The block | 0.37: `vss`'s and `vdd`'s `m1`, 0.26 µm, 0.248 mA/µm on average, at ff and 1.1 of the supply, a large input negative at 0.8 of it | 0.43: `vdd`'s `m2`, 0.14 µm, 2.62 mA/µm RMS, at sf and 1.083, negative at half the supply |
| Next | 0.35: `vdd`'s `m2`, 0.31 µm, 0.236 mA/µm, at ff, positive at 0.8 of the supply; 0.32 its `m3` | 0.27: the outputs' `m2`, 1.67 mA/µm RMS, and `outn`'s `via1`, at sf, at half the supply |

The picture's worst were `vdd`'s `m3` trunk W on gf180mcuD, 0.44, and `vss`'s
`m1` strap, 0.41, and on sky130A `vss`'s `m1` strap, 0.55, `vdd`'s `m2` track,
0.53, and the outputs' single `via1`s, 0.40.

So the layout passes, and lists no electromigration shortfall in
`known_violations`; its supplies' wires are the nearest their limits, on sky130A
at the least width, which a `width` on `vdd` and `vss` would widen. On sky130A
its contacts carry at most 0.10 of `licon`'s figure at 90 °C, 0.28 mA, Ledare's
rough estimate of it, GF180MCU's COMP contact's at 110 °C. The test's pool
simulates 90 transients a PDK, 12.8 s of CPU each on sky130A before commit
69ae9a662 and 0.44 s on gf180mcuD. The test solves every time of the six
activities' periods: 32 s on gf180mcuD and 45 s on sky130A at a load of 7 to 14,
37 and 50 s at a suite's load near 40, so its size is medium (BUILD.bazel).

After layout, over the same activities, the voltage test finds 28 items beyond
their figures on gf180mcuD, the worst M5's gate to drain, 3.690 V, 1.02 of 3.63
V, and 44 on sky130A, the same at 2.042 V, 1.05 of 1.95 V, from the five nodes
below and within the bounds that the exceptions file gives them. The worst
forward bias of a PMOS junction is 0.057 V on gf180mcuD and 0.083 V on sky130A.

On the schematic, the voltage test found 30 items beyond their figures on
gf180mcuD and 44 on sky130A, every one an overshoot past the devices' DC maximum
at 1.1 of the supply (1.083 on sky130A) alone: the worst on gf180mcuD M5's and
M6's gate to source and to bulk and MD3's and MD4's gate to drain and to source,
3.702 V, 1.02 of 3.63 V, and on sky130A M5's and M6's gate to drain, 2.033 V,
1.04 of 1.95 V. No PMOS junction is forward-biased past its figure, SKY130's 0.1
V and Ledare's rough estimate of GF180MCU's, 0.3 V: the worst is 0.072 V on
gf180mcuD, 0.24 of it, and 0.075 V on sky130A, where without the dummy switches
it was 0.29 V and 0.33 V (see [Dummy switches](#dummy-switches)). Its exceptions
file lists the five nodes that put the items there on each PDK, each with a
bound for its overshoot (`known_violation` under `voltages`), two pairs of
mirror images and the latch's tail: the latch's outputs `outp` and `outn`,
kicked to 3.652 V and to −0.057 V on gf180mcuD, 2.0 V and −0.033 V on sky130A,
which put 5 items each over their figures on gf180mcuD and 9 each on sky130A,
and on each 4 more, the latch's gates to their drains, between the two, as far
in the mirror-image activities that kick one or the other, which either covers
(decisions/signoff.md, "A finding keeps every node that may put it where it is
worst, ..."); its tail `tail2`, 4 on each, to 3.672 V and 2.02 V; and the input
stage's outputs `fn` and `fp`, 5 each and 9 each, to 3.702 V and −0.020 V, 2.017
V and −0.036 V, and on gf180mcuD one more each, M5's and M6's gate to drain,
between `fn` and `outp` and between `fp` and `outn`. They depend on the
activities' ideal clock edges, 2 % of a period, as no use states what drives
`clk` and `clkb`, and a gate's edge adds items: driven by the buffer, before the
dummy switches, the clocks gave 38 and 45 (a probe; proposals/done/signoff.md,
step 7), so the listing is no bound.

## Matching

The schematic's matched groups (`intents` in `double_tail.schi`; see "Matching
helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)):

- the input pair M1 and M2, precise, as a comparator's input pair is: its
  mismatch reaches the offset undivided;
- the switches M5 and M6, the NMOS latch M7 and M8 and the PMOS latch M9 and
  M10, moderate: their mismatch reaches it divided by the input stage's gain,
  and is still a fair part of it: the switches' sets much of it, and it grows
  with the latch (see the parameter files);
- the precharge switches M3 and M4, minimal: they are off while the comparator
  decides, and only bring `fn` and `fp` back to the supply in between.

What the layout meets (`:double_tail_<pdk>_matching`, gf180mcuD / sky130A; the
rules each group falls short of are those that `known_violation` in its
exceptions file lists, alike for the pictures and the authored construction,
which place the same rows, each at its own gaps):

| Group | Level | Meets | Falls short of |
| -- | -- | -- | -- |
| M1, M2 | precise | minimal | interdigitation and common centroid (centroids 6.96 / 3.92 µm apart, 0.69 / 0.75 of the group's extent), dummies, compactness; non-minimum size, on gf180mcuD by MP.9 (L 0.5 µm, 1.79 times its least) and on sky130A by Ledare's rough estimate of it (L 0.15 µm, its least) |
| M5, M6 | moderate | minimal | interdigitation; dummies on sky130A; non-minimum size on gf180mcuD (L 0.28 µm, its least) and on sky130A by Ledare's rough estimate (L 0.15 µm, its least) |
| M7, M8 | moderate | minimal | current direction, interdigitation, dummies; non-minimum size on gf180mcuD (L 0.28 µm) and on sky130A by Ledare's rough estimate (L 0.15 µm) |
| M9, M10 | moderate | minimal | interdigitation; non-minimum size on gf180mcuD (L 0.28 µm) and on sky130A by Ledare's rough estimate (L 0.15 µm) |
| M3, M4 | minimal | minimal |  |

The pair is a plain mirrored pair (see
[Plain pair or quad](#plain-pair-or-quad)). Its tail M0 is between its halves
(see [The layout drawn](#the-layout-drawn)), and compactness counts M0's fingers
in the pair's array (its gaps, 3.4 / 2.48 µm, are within the 5 µm allowed). Each
half's run of diffusion ends at the row's end and beside M0, whose narrower
fingers share none of it (unmarked, the rows share diffusion only between
fingers of one width), so dummies at the row's ends (`row(..., dummies=1)`, step
6 of [proposals/done/matching.md](../../docs/proposals/done/matching.md)) would
leave the inner ends. The layout doesn't choose them: on the rows engine's
layout, with a dummy at each end of every row, the NMOS latch met the dummies
rule on gf180mcuD, but its row ends on the outputs, which its dummies would
load, their gates routed to `vss`, and the cell was 32 % larger on gf180mcuD (19
% on sky130A). No other net's metal runs over the pair's gates.

The switches and the latches are each side's on its own side of the axis. A
single finger each side (the NMOS latch) faces the other way from its mirror
image, and can't be interdigitated: a process asymmetry between a transistor's
source and drain sides, such as an angled implant's shadow, would shift the two
sides' currents in opposite directions, which is offset, and nothing simulates
it. On sky130A the switches' 1.5 µm fingers share no diffusion with the NMOS
latch's 1 µm ones beside them, so both end their runs there. Two fingers each
(the PMOS latch and the switches), interdigitated in their mirrored row, would
have one a place, whose mirrored halves face opposite ways, and fall short of
the current direction instead.

After layout, the symmetry test (`:double_tail_<pdk>_symmetry`) would compare
the members of the input pair, the switches and the latches by the same drops,
at the typical DC state that the spec declares; but a clocked comparator has
none, so its spec refuses DC states and the drops go unchecked, which the
target's `unchecked` names (`drops`). The symmetry test's pairs still compare
the members' resistances as mirror images, and find every parasitic alike; the
input pair's same coupling is theirs too.

### Matched cuts

On sky130A the block and its authored construction decline TCONOVLP, SkyWater's
0.12 µm of li around a matched device's mcons, which the rows otherwise draw
([pdk_rules.md](../../docs/proposals/done/pdk_rules.md), G22):
`parameters/sky130A.txtpb` states `no_matched_enclosures` with its reason, so
its matched devices' cuts keep li's own enclosure, as before G22, and the
sign-off table's matched cuts' line reads Not followed, accepting them. Drawn by
the figure, the regions between its matched gates, 0.15 µm long, were 0.43 µm
long rather than 0.28 µm, the cell 11.95 × 16.175 µm (193.3 µm², 12.6 % more;
the authored construction's 182.5 µm², 2.5 % more), and after layout its worst
decision took 521 ps against the 500 ps that its use then allowed, at three of
its 60 conditions, and 1.366 pJ against 1.33 pJ, at one (the authored
construction's 522 ps and 1.372 pJ). These historical figures fit the revised
750 ps and 1.60 pJ budgets. The compliant layout has not been requalified with
the current extraction and sizes, so the exception remains pending reassessment;
the old performance failure is not evidence that it is still necessary. On
gf180mcuD it draws CO.6iii, as before.

### Gradients

What a quad is drawn for, a gradient across the die that changes the pair's
halves alike, the spec's gradient test measures (see Spec): the offset per unit
of a linear gradient of threshold and of current factor, each polarity's own,
worst over the direction, at tt, 27 °C, the nominal supply and a common mode of
0.6 of it, as the offset test's, each finger shifted by its place in the cell
(see "Gradients across the die" in
[writing_a_block.md](../../docs/writing_a_block.md#gradients-across-the-die)).
Monte Carlo mismatch doesn't depend on where a finger is, and the step search of
the offset tests is good to its step, where a gradient moves the offset by
microvolts. So the bench finds the offset from where the regeneration starts
(`regeneration`, RegenerationOffset), as the StrongARM's does: three cycles,
after one at their middle that starts from the initial operating point, where
the DAC's top plates are at the sources; the outputs' difference in each at the
time when the first of them to do so reaches a twentieth of the supply; and
where a line through them, against the inputs' difference at clk's rising edge,
crosses zero. The cycles' sources are first 10 mV apart about zero, which finds
an offset within about 10 mV of it, past the 1 mV that the systematic-offset
test allows and the 3 mV that a gradient at the limit adds; then a millivolt
apart about what they found, and again until the offset is within 50 µV of their
middle. Further than that from zero, the gradient test is an error rather than a
figure. Under ±10 mV/mm of threshold gradient and ±1 %/mm of current factor,
each polarity's along x, it moves as the inputs' difference at which the
decisions change does, which a scratch probe found by bisection to 0.03 µV: the
threshold's NMOS figure within 0.2 % on gf180mcuD and 0.3 % on sky130A, the
PMOS's within 0.005 µm, and the current factor's within 0.08 µV per %/mm; with a
source of ±5 mV at an input's gate, it is that source's within 0.01 µV. The
cycles 10 mV apart alone were 0.13 µm and 0.61 µV per %/mm off on gf180mcuD.
`double_tail_offsets_test` checks, of RegenerationOffset, the library's type of
it, on the schematic that without mismatch it is within 0.1 µV of zero; that
with that source it is the source's within 0.2 µV; and that under those
gradients, and with that source, the decisions change within a microvolt of it,
in one transient more a condition, which bounds a threshold figure's error by
0.1 µm and a current factor's by 1 µV per %/mm, so that the bisection's
agreement, not the test, resolves the current factor's figures on sky130A, of
0.8 to 1.1 µV per %/mm; and that the NMOS's threshold gradient moves it by 20 µV
or more either way, so that the test can't pass with nothing shifted. It is no
Monte Carlo sample's offset: the latches' own mismatch acts later than it reads,
and the decisions of four samples changed 5 to 124 µV from it.

The plain pair as the pictures draw it takes 6.94 / 6.93 µm (gf180mcuD) and 3.98
/ 4.02 µm (sky130A) of threshold, before / after layout, and 8.49 / 9.74 and
0.96 / 0.92 µV per %/mm of current factor. Of the plain pair and the quad as the
rows engine's layout drew them (since removed), and on sky130A at the sizes
then, each polarity's part along x, before / after layout; along y every part
was under 0.002 µm and 0.015 µV per %/mm:

| Input pair | PDK | Threshold: NMOS | PMOS | Worst (µm) | Current factor: NMOS | PMOS | Worst (µV per %/mm) |
| -- | -- | -- | -- | -- | -- | -- | -- |
| Plain | gf180mcuD | -6.40 / -6.29 | -0.54 / -0.63 | 6.94 / 6.92 | -3.75 / -4.11 | -4.74 / -5.53 | 8.49 / 9.64 |
| Quad, crossing below it | gf180mcuD | +0.56 / +0.68 | -0.54 / -0.66 | 1.09 / 1.34 | +5.81 / +5.70 | -4.74 / -5.99 | 10.55 / 11.69 |
| Quad, crossing between its rows | gf180mcuD | +0.56 / +0.67 | -0.54 / -0.65 | 1.09 / 1.33 | +5.81 / +5.63 | -4.74 / -5.89 | 10.55 / 11.52 |
| Quad, crossing above the rows | gf180mcuD | +0.56 / +0.75 | -0.54 / -0.70 | 1.09 / 1.45 | +5.81 / +6.06 | -4.74 / -6.31 | 10.55 / 12.37 |
| Plain | sky130A | -3.86 / -3.83 | -0.11 / -0.16 | 3.97 / 4.00 | -0.61 / -0.38 | -0.47 / -0.64 | 1.08 / 1.02 |
| Quad, crossing below it | sky130A | +0.063 / +0.084 | -0.110 / -0.154 | 0.173 / 0.238 | +0.35 / +0.34 | -0.47 / -0.61 | 0.82 / 0.94 |
| Quad, crossing between its rows | sky130A | +0.063 / +0.083 | -0.110 / -0.151 | 0.173 / 0.234 | +0.35 / +0.33 | -0.47 / -0.60 | 0.82 / 0.93 |
| Quad, crossing above the rows | sky130A | +0.063 / +0.093 | -0.110 / -0.166 | 0.173 / 0.259 | +0.35 / +0.36 | -0.47 / -0.65 | 0.82 / 1.00 |

- The pair's part of the threshold's figure is its centroids' distance, 6.96 µm
  (gf180mcuD) and 3.92 µm (sky130A); the quad cancels it, and leaves the NMOS
  latch's and the switches', each device on its own side of the axis, and the
  PMOS latch's and the precharge switches'. After layout the wiring adds a fifth
  to a half to what the quad leaves.
- For the current factor, the quad buys little or nothing: the switches' and the
  NMOS latch's parts, of the other sign from the pair's, are 0.6 (gf180mcuD) and
  0.4 (sky130A) of it, and under one NMOS gradient the plain pair's part cancels
  some of theirs, which the quad leaves whole. On gf180mcuD the quad's worst is
  11.5 to 12.4 against 9.64 µV per %/mm after layout; on sky130A 0.93 to 1.00
  against 1.02. That is as the netlist models a gradient of current factor, by
  each finger's multiplier, which scales the finger's charges with its current,
  as a gradient of width or of the oxide's capacitance would; a clocked
  comparator's offset depends on its nodes' charges too, which a gradient of
  mobility alone would leave as they are, so for one the latches' and the
  switches' parts could weigh otherwise, which these figures don't show.
- Against the limits, 300 µm and 3 mV per %/mm, the plain pair takes 2.3 %
  (gf180mcuD) and 1.3 % (sky130A) of the threshold's and 0.32 % and 0.03 % of
  the current factor's. At 10 mV/mm its offset is 69 µV on gf180mcuD and 40 µV
  on sky130A, against 3-sigma random offsets after layout of 19.6 and 23.1 mV.
- The test takes thirty-two transients of four cycles, two a condition: 1 to 5 s
  on gf180mcuD, and 80 to 95 s on sky130A before and after layout with three at
  once, 116 to 128 s with two.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/double_tail:double_tail_signoff_table` prints, and the
procedural layout's by `double_tail_procedural_signoff_table`
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).

Its clocks are speed-critical (`speed_critical` in `double_tail.schi`): the spec
times its decisions from `clk`'s rising edge, and it "needs two clock phases,
whose timing it depends on" (above). The speed-critical fanout's line holds the
devices whose gates each drives to GF180MCU's 14.1.4.1 c, at most 10, and on
sky130A to Ledare's estimate of it, the same figure: `clk` drives 4, M0, the
precharge switches M3 and M4 and the dummy switch MD11, and `clkb` 3, M11 and
the dummy switches MD3 and MD4, on both PDKs and in both constructions.
