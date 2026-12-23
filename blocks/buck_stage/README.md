<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Buck stage

The power stage of a buck converter: a PMOS from `vdd` and an NMOS to `vss` that
drive its switch node, `lx`, into the converter's inductor. A controller drives
their gates, `pg` and `ng`, apart, with a dead time between one's turning off
and the other's turning on; no block places the controller yet. In each dead
time the inductor's current goes on flowing out of `lx`, and pulls it below
`vss` until MN's body diode carries it: the block's schematic states that
junction forward-biased (see [Forward bias](#forward-bias)), as GF180MCU's 14.3
asks of a diffusion that the circuit forward-biases, so that the layout marks it
and rings it.

- `buck_stage.schi`: the schematic, `MP` from `vdd` to `lx`, its gate `pg`, its
  bulk `vdd`, and `MN` from `lx` to `vss`, its gate `ng`, its bulk `vss`, with
  the statement of MN's drain (`forward_biased`).
- `buck_stage.bench`: the bench as data
  ([bench_format.md](../../docs/bench_format.md)): each switch's drop at the
  load's current, the switch on, the other off (an OperatingPoint of `lx`); and
  the converter around the stage, its inductor, output capacitor and load,
  switching (its own ConverterPeriod, below): how far `lx` falls below `vss`,
  and the energy that a period loses. Its formulas time the gates' edges from
  the requirements, and its fixtures, `conducting` and `converter`, are drawn.
- `buck_stage.spec`: the spec as data: the drops over corners, temperatures and
  supplies, the converter's last period over corners, the extreme temperatures
  and supplies, and the cell's area; and its activity, the converter switching.
  `//framework_tests/private/spec_format:buck_stage_format_test` holds both
  files to their canonical text and checks them against the block's messages,
  its types and its ports.
- `measurements/`: `converter_period.py`, its schemas in
  `converter_period.proto`: ConverterPeriod, the stage's own measurement type,
  the converter's last period of a transient from both switches off and the
  inductor without current: how far `lx` falls below `vss` and rises above the
  supply, the energy that the period loses, and the inductor's average and least
  currents and its drift from the period before.
  `measurements/converter_period_test.py` runs it on an ideal converter whose
  figures its circuit gives.
- `buck_stage.stk`: the layout's stick diagram, MP's fingers in two rows either
  side of the tap of their n-well, as the power switch's, and MN's in a row in a
  guard ring of the substrate's taps, on gf180mcuD in a second ring of n-well
  taps (see [Layout](#layout)), which the framework draws
  ([docs/stick_format.md](../../docs/stick_format.md)).
- `requirements/`: what a use requires on each PDK, the converter around the
  stage and the limits of its spec (`BuckStageRequirements`), with where each
  comes from.
- `buck_stage.proto`: the parameters, the switches' sizes, the wiring's widths
  and whether MN's ring stands in a second ring.

## Use

No use states a converter yet, so the requirements are choices: a converter from
the core supply to half of it, 3.3 to 1.65 V on gf180mcuD and 1.8 to 0.9 V on
sky130A, at 5 mA, switching at 4 MHz, with dead times of 5 ns, 2 % of a period
at each transition.

- **The load's current** is as much as the switches carry within their drops in
  a few thousand µm²: 900 and 304 µm of MP and MN on gf180mcuD, where the power
  switch's 250 µm of PMOS carries 0.8 mA. Its wires carry it too: at 125 °C
  GF180MCU allows 0.67 mA per µm of thin metal (14.2), so `lx`'s pin, which
  carries all of it, takes 8 µm of `m3` (see
  [Electromigration](#electromigration)).
- **The rate**: in a period of 250 ns the stage lost at most 130 pJ after layout
  on gf180mcuD when the rate was chosen (2026-11-06), 7 % of the 2.0 nJ that the
  converter delivers, and 88 pJ on sky130A, 9 % of 1.0 nJ: conduction, the
  gates' charge and the high side's hard switching, which a slower rate would
  spend on a larger inductor.
- **The inductor and the output capacitor** are damped by the load: the bench
  has no control loop, which in a converter damps the output filter, so the
  filter's Q is about 0.7 into the load, its corner a fifth of the switching
  rate, and the bench settles in a few periods. 100 µH and 470 pF on gf180mcuD,
  47 µH and 820 pF on sky130A, whose ripples, 41 and 48 % of the load's current,
  keep the inductor's current from reversing.

## Bench

The gates' edges are ideal, a hundredth of a period (2.5 ns), as no use states
what drives them, as the comparators' clocks are. The converter's transient
starts from both switches off and the inductor without current and runs 12
periods: the filter settles with a time constant of about 1.2 periods, and the
spec reads the last. The spec holds the bench's premises in it (its test
`switching`):

- the inductor's average current is within a tenth of the load's
  (`inductor_current`), as the stage's drops and the diode's in the dead times
  lower the output below the duty cycle's share of the supply;
- its least current is above 0 (`inductor_minimum`): the converter conducts
  continuously, as the spec's reading of MP's drain, stated nothing, assumes
  (see [Forward bias](#forward-bias));
- its average current moves from the period before by at most a thousandth of it
  (`inductor_drift`), the transient's reltol, within which ngspice gives each
  time point: the period that the electromigration and voltage checks read is
  periodic to the simulation's own accuracy.

When they were added (2026-11-06) the least current was 3.69 mA on gf180mcuD and
3.38 mA on sky130A, and the drift at most 2.9e-4 and 7.6e-5, before layout.

The energy that a period loses is what the supply and the gates' drivers give
the stage, less what `lx` passes on to the inductor. A driver takes from its
supply the charge that it drives into its gate while it pulls the gate up, at
the supply's voltage, as the power switch's bench counts its gate's.

## Spec

The drops are from pin to pin, at most 2 % of the supply each, so that the two
lose at most 4 % of the output's power. `lx`'s undershoot is between 0 and 1 V:
that it falls below `vss` is what the statement says, and 1 V a check that the
diode clamps it. The energy's and the area's limits are what the stage took when
they were set, with a quarter more, as no use gives them. The drops' limits hold
a PDK's guideline on a supply's wiring too (`holds = "SUPPLY_WIRING"`), as the
extracted wiring's drop from pin to pin is in them after layout.

The spec declares no DC state: the use never holds either switch on, as a
converter in dropout holds its high side, whose supply falls to its output. It
declares one activity, the converter switching at the load's current, which the
electromigration, voltage and hot carrier checks read.

The current figures, before and after layout on each PDK, are the block's
qualification table, which
`bazel run //blocks/buck_stage:buck_stage_qualification_table` prints
([Qualification tables](../../docs/writing_a_block.md#qualification-tables)).
When the final layout was drawn (2026-11-06, on commit 80d19e22f's extraction)
the drops after layout were 29.3 and 28.3 mV of 32.4 on sky130A and 44.7 and
45.9 mV of 59.4 on gf180mcuD, and the cells 2546 and 5009 µm², which set the
area's and the energy's limits. Without the workarounds of Ledare's limitations
(see [Layout](#layout)), gf180mcuD's drops and energy are as they were, and its
cell 80.16 × 61.80 µm, 4953 µm². Drawn from its stick diagram (2026-11-19), the
cells were 2529 µm² on sky130A and 80.16 × 59.43 µm, 4764 µm², on gf180mcuD,
80.16 × 59.475 µm, 4768 µm², since the lowering keeps the room of DMF.5's end
pads; the drops and the energy after layout moved by at most 0.3 % of their
limits, and `lx`'s undershoot by at most 2.4 %, on sky130A, 762 mV against 737
of its 1 V. Between the final layout and the port, the extraction's stress moved
the drops after layout, the cell unchanged: SKY130's stress model (commit
a2f888119, commit b9e1813c8) on sky130A and Ledare's rough estimate of the
stress (commit 987361fc9, commit af2db936c) on gf180mcuD. Today the high side's
drop after layout was 31.75 mV on sky130A, 2 % of its 32.4 mV limit left, and
the low side's 27.83 mV; on gf180mcuD 52.48 and 42.85 mV, of 59.4 mV, 88 and 72
% of it. So MP is 2200 µm on sky130A (2026-11-20; see [Sizes](#sizes)), whose
drops after layout are 28.64 and 27.82 mV, 88 and 86 % of the limit, its energy
88.7 pJ a period, 80.5 % of 110.2, and its cell 127.94 × 24.10 µm, 3083 µm²,
96.9 % of 3182 µm²: the limits stay where they were set.

## Forward bias

In each dead time `lx` falls to 0.68 V below `vss` at worst on gf180mcuD, and
0.67 V on sky130A, at the use's lifetime conditions, 125 °C and 90 °C, where the
voltage check simulates the activity (at -40 °C, where the spec's undershoot is
worst, the diode drops more: 0.78 and 0.71 V before layout), past the 0.3 V that
the voltage check holds an NMOS's forward bias to: Ledare's rough estimate on
gf180mcuD, 0.3 V for every junction there, and SkyWater's model range on
sky130A.

On gf180mcuD the statement makes the forward bias the block's: the voltage check
finds `MN: forward V_DB` at 2.28 of its figure, stated, and passes it, and the
layout draws Latchup_MK over MN's diffusion and rings its row twice, as the I/O
rules ask (see [Layout](#layout)). Without the statement the check fails
whatever the exceptions file lists: "MN: forward V_DB is forward-biased past its
figure, which is the PDK package's rough estimate (estimated_forward_bias);
GF180MCU's 14.3 asks a block to state such a junction (ForwardBiased), marking
its diffusion and ringing it, and on gf180mcuD no known_violations entry can
accept it", and a listed `MN: forward V_DB` is refused. `framework_tests`'s
`buck_stage_forward_bias_test` holds the block's report so, with the statement,
without it and with one of MP's drain added.

MP's drain is stated nothing. While the inductor's current flows out of `lx`, as
at the load's current, where its ripple keeps it from reversing, `lx` rises
above `vdd` only as MP turns on, by at most 31 mV on gf180mcuD, well within the
0.3 V that the check holds a PMOS's forward bias to there (the voltage check's
own activity finds MP's drain at 0 V of forward bias), and not at all on
sky130A. A converter that switched on at light load, forced, with the inductor's
current reversing in part of each period, would pull `lx` above `vdd` in the
dead time after MN turns off, through MP's drain junction; its activity would
need a statement of MP's drain, and a ring around MP's rows. The use here is the
load's current, so the spec has no such activity, and a statement of MP's drain
is stale, as the voltage check reports one that no condition bears out (the
framework test above). A converter that keeps its current from reversing at
light load, turning MN off as its current reaches zero, holds `lx` so too.

On sky130A, which has no marker, the figure is the models' valid range, which a
statement doesn't lift: the block lists `lx`'s forward bias, at 2.26, as the
inverter lists its overshoot there.

### Beyond the drain-source figure

`lx` below `vss` puts MP's drain-source and gate-drain voltages beyond the
figures that hold the core devices. On gf180mcuD, while MN's body diode conducts
with both switches off, about 5 % of each period, they reach 4.31 V, 1.19 of
GF180MCU's 3.63 V, at 1.1 of the supply, and 3.98 V, 1.10 of it, at 3.3 V; at
1.1 of the supply alone, where the supply is the figure itself, MN's drop, at
most 0.05 V, keeps them past it for the rest of MN's on-time too, 49 % of a
period in all. On sky130A they reach 2.62 V, 1.34 of the 1.95 V where its models
are valid. GF180MCU gives no figure for a transient. The block lists `lx`'s
overshoot on both PDKs (`buck_stage_exceptions.txtpb`), with its reasons for a
node that a body diode clamps. After layout, as the check simulates it since
2026-12, they reach 4.31 V and 2.61 V, and the drop of `vss`'s wiring puts MN's
source below ground while MN carries the current, so that its gate is 7 mV past
3.63 V for 40 % of a period and 10 mV past 1.95 V for 43 %, which the block
lists too (`vss: overshoot`). What would meet the figure instead, and why each
isn't taken now:

- **The 6 V devices**, whose 6.6 V the peak is within: the rows draw only core
  devices (layout.md, "Rows draw only core (thin-oxide) transistors"), so
  drawing them would be a step of its own.
- **A lower supply**: the peak is the supply and the diode's drop together, so
  the use's highest supply would need to be about 2.85 V, no longer the core
  supply that the converter is from.
- **A transient figure of the block's own** (`transient_figure` in its
  exceptions file): no source gives a figure for such an excursion to base one
  on.

## Sizes

MP's channel is longer than the least on both PDKs, MN's the least, by the hot
carrier check (G21's `hot_carriers`, a guideline at Ledare's rough estimates):
MP switches `lx` from below `vss` to `vdd` and back with the inductor's current
through it, and at the least length conducts at 4.26 V across it on gf180mcuD,
2.35 of the figure, and 2.53 V on sky130A, 2.60 of it, from a schematic sweep of
the least length. Longer, it isn't held: 0.30 µm on gf180mcuD and 0.18 µm on
sky130A. MN turns on and off across its own diode's drop, and conducts at most
at 0.68 V, 0.38 of the figure, and 0.67 V, 0.68 of it. MN is stated
aging-critical (`aging_critical`, in buck_stage.schi), as it conducts the load's
current in its linear region and its drop is the spec's limit, so the check
holds it to GF180MCU's 14.1.4.1 b too, by a's measure, which these figures are:
within it on both PDKs.

On gf180mcuD 0.35 µm isn't held either, and leaves MP's drop 6.3 mV higher after
layout, 51.0 mV, its energy 3.8 pJ higher, 134 pJ a period, and the cell 277 µm²
larger, 5264 µm², so MP is 0.30 µm long.

On sky130A the wiring adds to each drop whatever MP's size: about 14 mV at 1000
to 1800 µm of MP with the wires 1.5 µm wide, on the extraction before commit
80d19e22f's fixes, after which 1800 µm added 14.0 mV, and 16.5 to 16.1 mV at
1800 to 2600 µm since SKY130's stress model (commit a2f888119, commit
b9e1813c8), so the switch takes what is left. MP was 1800 µm and MN 400 µm,
which left 10 and 13 % of the limit after layout, and 2 and 14 % once the stress
model moved the drops. A sweep of MP from 1800 to 2600 µm, in fingers of 4 µm
(2026-11-20), measured the trade: each 200 µm more drops 1.7 to 0.9 mV less
after layout and costs about 277 µm² of cell, 8.7 % of the area's limit, and
about 1 pJ a period. 2000 µm left 7 %; 2200 µm, the least swept that leaves 10
%, leaves 11.6 %, its cell at 96.9 % of the area's limit and its energy at 80.5
% of its own; 2400 µm, which leaves 15 %, and 2600 µm fail the area's limit. So
MP is 2200 µm in 550 fingers, and MN 400 µm, which leave 12 and 14 % of the
limit after layout. The fingers are 4 µm wide: the rows' reach rule holds each
MP row within sky130A's 6 µm of the tap between them, which left 5 µm fingers no
room for the tracks beside them.

## Electromigration

The wires are as wide as the load's current asks at the use's temperature: on
gf180mcuD, at 125 °C, `vdd`'s and `vss`'s 4 µm on `m2` and `m3` and their rails
2.5 µm, each carrying a switch's share, 2.5 mA, and `lx`'s 8 µm, its pin
carrying all 5 mA; the worst is `vss`'s rail at 0.97 of its limit, `vdd`'s and
`lx`'s columns at 0.94 and 0.92. On sky130A, at 90 °C, 1.5 µm, where the wires
meet in 3 × 3 arrays of `via2`, `lx`'s at 0.55 of SKY130's 0.48 mA a cut; at 1
µm the 2 × 2 arrays were at 1.27, and at 2 µm the rows didn't fit within 6 µm of
their taps. A width is one net's on every metal that it names, so `lx`'s tracks,
which carry half a switch's current each side of `lx`'s column, are as wide as
its pin.

## Layout

MP's fingers are in two rows either side of the tap of their n-well, each row's
sources strapped to its rail and its drains collected on a track beside it,
which `lx`'s column, O, lands on between its ends, so that each track's current
splits towards it; a well tap stands beyond each row's gates, as the power
switch's, which W, a column of vdd on `m4`, joins to the middle rail. MN's row
stands below, in a guard ring of the substrate's taps, its sources strapped up
to the ring's top rail, `vss`'s column landing there, and its drains on a track
between the row and the rail, which O lands on and goes on through to the bottom
edge, `lx`'s pin. Each row butts a tap against its sources at its ends (LU.8),
and the ring's top tap holds four rows of contacts. One diagram draws both PDKs:
the second ring's rails, `outer_top` and `outer_bot`, are drawn where
`second_ring` is set (`when = second_ring`). A rail's `ring` names the ring by
its top rail, so the guard ring is `ringtop` and the second `outer_top`. There
the diagram states the guard ring's vss landing, S's, left of the outer ring's
vdd landing, W's, on `m2` and `m3`
(`left_to_right(ring_landing, outer_landing)`), which the written order doesn't
bind, as the two columns' heights don't overlap: with W's left of S's, vss's
`m1` rail carries 1.03 of its electromigration limit where vss's strap meets it.
The order holds the two landings' `via2` cuts too, each within its `m2` and `m3`
pads.

On gf180mcuD MN's ring stands in a second ring, of n-well taps on `vdd` 2 µm
wide in an annulus of n-well, as GF180MCU's IO.1 (a2) asks around a
forward-biased NCOMP, which `finish` requires (G7). sky130A's deck refuses an
n-well around the substrate's ring (nwell.6), and Ledare has no published second
ring's figures for sky130A, as SkyWater's latch-up rules are under NDA, so it
asks none there. IO.1 (b) holds every point of PMOS diffusion within 15 µm of
MN's marked diffusion to 2 µm of an n-well tap's contact, which MP's 5 µm
fingers, beside their tracks, can't meet: MN's drains' track, between its row
and MP's, keeps MP beyond the 15 µm. The rings stand beside MN's row, within 15
µm of its marked diffusion. What the I/O rules cost: the draft's single ring,
with 4 µm wires, drew 3000 µm², where the cell is 4953 µm² with the second ring
and `lx`'s wider tracks, 4768 µm² drawn from the diagram.

### What worked around Ledare's limitations

Three of the layout's choices worked around limitations of Ledare's, which
Ledare has since fixed: the block dropped two, and keeps MP's length, which is
its better one (see [Sizes](#sizes)).

- **DMF.5 at 0.35 µm.** With MP 0.35 µm long on gf180mcuD, the first contact of
  each MP row's gate head, at its left end, has its centre over its gate's edge,
  which DMF.5's deck reads as the gate's end and G13's end pads didn't, so the
  deck flagged DMF.5 where the pass had recorded nothing, and MP was made 0.30
  µm long. The pass now reads the line as the deck does and pads the contact, so
  0.35 µm passes DRC too.
- **V2.2b's arrays of `via2`.** W's landings on MP's last well tap and on the
  second ring's top tap, each an array of `via2` at 0.36 µm filling W's 4 µm,
  stood 0.30 µm apart, which the deck reads as one array short of its 0.36 µm,
  and `second_ring_gap` held the taps 3 µm apart. The lowering now keeps the two
  arrays 0.36 µm apart, one array at its space.
- **W on `m4`.** A landing of W on `m4` at its least kept its stack's pad on
  `m2` at the cuts' size, grown to `m2`'s least area, which the width check took
  for a narrow wire of vdd's sized `m2`; W was on `m3`. The check now takes that
  pad as a pad. W is on `m4` at vdd's width, which vdd's width names `m4` for,
  as a width sizes only the metals that it names: on `m4` at its least, the
  landings' stacks would hold two cuts where its arrays hold 36.

### Guard rings

On gf180mcuD the guard rings' check finds room within the first ring's sides
(`ringtop`'s) and beyond the second ring's top (`outer_top`'s) for another row
of contacts (14.3.4 item 5, a guideline without a figure), which the block
declines: within the ring it is the channels of `lx`'s 8 µm track and of `ng`'s,
and beyond it the space by the n-well annulus. Four rows of contacts on the
ring's top tap, where two left the room as it was, left it too, the cell's size
unchanged, on the picture's layout and again on the diagram's (2026-11-19), so
more rows would fill a channel rather than answer a lack of contacts. It finds
room beside every side's metal of both rings too, for a strip of m1's least
width (14.3.4 item 4), which the block declines for the same reason: the rails
and columns stand at their least height beside those channels and the annulus,
which wider rails (`rail_width`) would take from the routing.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/buck_stage:buck_stage_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
