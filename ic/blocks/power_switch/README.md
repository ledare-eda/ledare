# Power switch

A PMOS header: the switch between a supply, `vdd`, and the supply of a
domain that it powers, `vvdd`, which a parent turns off between uses,
with `sleep` high, so that the domain draws nothing but what the switch
leaks. Its use is the SAR ADC's analog domain, the switched-capacitor
stage's amplifier and the preamplifier, about 1 mA, which a converter
that samples now and then turns off between conversions.

It is the block whose wires a designer sizes: the domain's current flows
in at `vdd`'s pin, through the rail between the switch's rows, the
fingers and a track to `vvdd`'s pin, so every ohm of that path adds to
the drop that the domain sees, and at least width the path's resistance
is more than the switch's own. Its picture states the width of `vdd`'s
and `vvdd`'s wires, and the rail's (see [Widths](#widths)).

* `power_switch.py`: the schematic, one PMOS (`MP`) from `vdd` to `vvdd`,
  its gate `sleep`, its bulk `vdd`; `vss` is the substrate around its
  n-well, which the layout ties with a tap, a port that no device uses.
* `power_switch_bench.py`: the drop from `vdd` to `vvdd` at a load
  current, the switch on (an operating point); the current that it leaks
  into the domain held at ground, the switch off; and the energy that a
  cycle of `sleep` takes from what drives the gate (a transient).
* `power_switch_spec.py`: the drop at the domain's current over corners,
  temperatures and supplies, the current while off over the same, the
  gate's energy over corners and temperatures, and the cell's area.
* `power_switch_layout.py`: the layout, the switch's fingers in two rows
  either side of the tap of their n-well, placed with `Layout.place_rows`
  and routed from its [routing
  picture](../../ledare/docs/pictures.md), `ROUTING` (see
  [Layout](#layout)).
* `requirements/`: what a use requires on each PDK, which the spec reads:
  the domain's current and the limits on the drop, the current while off,
  the gate's energy and the area (`PowerSwitchRequirements`), with where
  each comes from.
* `power_switch.proto`: the parameters, the switch's size and the widths
  of its supplies' wires and of the rail.

## Spec

The drop is from pin to pin: the bench holds `vdd` at the supply and draws
the domain's current from `vvdd`, so after layout the drop has the
wiring's resistance from the pins to the fingers, and the contacts', as
well as the switch's. It is at most 1 % of the supply at every condition,
worst at the slow corner, 125 °C and the lowest supply, where the switch
conducts least: 16.2 mV on sky130A and 29.7 mV on gf180mcuD. The 1 % is a
choice, as no use gives the switch a budget, and it is counted inside the
supply's range: the domain's blocks are checked from 0.9 of the supply at
their own pins, so with the switch in front of them, the supply ahead of
it keeps 1 % more, at least 0.909 of nominal; at 0.9 of it, where the
spec checks the switch too, the domain would stand at 0.891, where its
blocks weren't checked.

The domain's current is what its blocks may draw, the stage's amplifier
and the preamplifier, which the SAR ADC states by role (`SAR_ADC`'s
`stage_supply_current` and `preamplifier_supply_current`, which their
specs bound, and this block's BUILD file sums): 1.06 mA on sky130A
(560 + 500 µA) and 0.80 mA on gf180mcuD (616 + 184.8 µA). On sky130A it
is provisional, as the resistor-load preamplifier's 500 µA is an
exploration ceiling, no allocation from a power budget.

While off, the switch leaks into the domain, held at ground, at most a
hundredth of the domain's current, worst at the fast corner and 125 °C:
its cost while the domain sleeps, which is why its channel is longer than
the least on sky130A (0.18 µm): at 0.15 µm, 600 µm leak 104 µA there.

A cycle of `sleep` charges the switch's gate, which takes energy from what
drives it, with the domain's current flowing through the switch while it
is on; the spec bounds it by what the switch took when the limit was set,
with a quarter more, as no use gives it a budget, and so its area.

## Layout

The switch's fingers are in two rows of the same size, turned away from
the tap of their n-well between them. Each row's sources strap on `m1` to
the tap's rail, `vdd`, and its drains collect on an `m2` track between the
row and the rail, `vvdd`'s. `vdd`'s `m3` column lands on the rail and
rises to the top edge, its pin; `vvdd`'s joins the two tracks at their
last contacts and falls to the bottom edge, its pin; `sleep`'s joins the
rows' gates, on their outer sides, and rises to the top edge. A substrate
tap left of the rows is `vss`'s pin, drawn after the routing, which places
the rows again where it widens their gaps. The picture states
`width(("vdd", "vvdd"), ...)` and `place_rows` the rail's (`rail_widths`),
both from the parameters, 1.5 µm on both PDKs: where the wide wires meet,
the column on a track and the column on the rail, the lowering draws
arrays of cuts, 3 × 3 of `via2` on the tracks, and on the rail as many as
its height holds; the drains' vias stay one cut each, in their contacts'
lanes. The rows' gaps are `auto`: the lowering widens them to the room
that the wide tracks and the landing's pads beside them need.

The layout passes DRC and LVS on both PDKs.

## Widths

At least width, the switch fails its drop on both PDKs, and with the
parameters' widths it passes. The worst drop over the spec's 45
conditions (ss, 125 °C and 0.9 of the supply), after layout, against the
limit, from the block's sweep (`power_switch_sweep`) of `wire_width` and
`rail_width`, the rows' gaps `auto`, with the cell's area:

| Widths | sky130A (16.2 mV) | gf180mcuD (29.7 mV) |
|---|---|---|
| Before layout | 9.55 mV | 21.0 mV |
| Least (no `width`, the rail at its least) | 26.4 mV, fails at 45 conditions; 396 µm² | 33.1 mV, fails at 3; 312 µm² |
| 0.6 µm | 23.7 mV, fails at 36; 414 µm² | 31.7 mV, fails at 2; 323 µm² |
| 1.0 µm | 14.5 mV; 451 µm² | 24.4 mV; 346 µm² |
| 1.5 µm, the parameters' | 13.1 mV; 497 µm² | 22.9 mV; 384 µm² |
| The wires at 1.5 µm, the rail at its least | 14.7 mV; 474 µm² | 23.9 mV; 380 µm² |
| The rail at 1.5 µm, the wires at their least | 25.7 mV, fails at 45; 433 µm² | 32.9 mV, fails at 3; 339 µm² |

At least width the wiring adds 16.9 mV on sky130A (16 Ω at 1.06 mA),
more than the switch's own 9.55 mV, and 12.1 mV on gf180mcuD (15 Ω at
0.80 mA); with the parameters' widths, 3.6 and 1.9 mV. The widths cost
area: the tracks and the rail are taller, and the gaps, which the
lowering widens to fit them, with them: 25 % of the cell on sky130A and
23 % on gf180mcuD. 1.0 µm would pass in less, with less margin.

- **On sky130A no size of the switch passes at least width**, as the
  wiring alone takes more than the limit: 800 µm drops 24.8 mV (and the
  review found 1200 µm failing too, with stated gaps).
- **On gf180mcuD a larger switch passes at least width.** 300 µm drops
  29.65 of 29.7 mV and passes every limit, its gate's energy a cycle 20 %
  more than the wide design's (5.30 against 4.43 pJ) in a smaller cell
  (365 µm²); 350 µm drops 27.4 mV, and fails only its gate's energy (6.18
  of 5.54 pJ). So there the widths buy margin and gate energy rather than
  the drop alone.
- **Most of what the widths buy is the cuts**: `m2` and `m3` are 0.125
  and 0.047 Ω a square on sky130A, but a single `via1` is 4.5 Ω and a
  `via2` 3.4 Ω, and on gf180mcuD each 4.5 Ω. At 0.6 µm the wires are
  wider but each junction is still one cut, and it fails; from 1.0 µm the
  junctions are 2 × 2 arrays (3 × 3 at 1.5 µm), and it passes.
- **The rail's width** buys 1.6 mV with the wide wires on sky130A (1.0 mV
  on gf180mcuD), and 0.7 mV without them.

At least width the wires would also break the PDKs' electromigration
limits, which the block's electromigration test holds them to
(decisions/verification.md, "The electromigration test"; at its widths
it passes, at 0.80 of its limit at worst on gf180mcuD at 125 °C, and at
0.25 on sky130A at 90 °C, `vdd`'s 3 × 3 `via2` arrays where its column
lands, 0.118 mA a cut, against SKY130's standard cells' tech LEF's
0.48). On gf180mcuD each `vvdd`
track carries half the domain's current, 0.40 mA, 1.4 mA per µm of its
0.28 µm, and `vvdd`'s column all of it, 0.80 mA, 2.9 mA per µm, through
one cut where they meet, and `vdd`'s landing 0.80 mA through one cut,
against the design manual's 0.67 mA per µm of thin metal and 0.18 mA per
via at 125 °C (section 14.2). At 1.5 µm, 0.27 and 0.53 mA per µm, and
3 × 3 arrays, at most 0.09 mA a cut.

| | sky130A | gf180mcuD |
|---|---|---|
| Drop at the domain's current (at most 16.2 and 29.7 mV) | 9.55 / 13.1 mV | 21.0 / 22.9 mV |
| Off current (at most a hundredth of the load, 10.6 and 8.0 µA) | 5.74 / 5.74 µA | 27.8 / 28.0 nA |
| Gate energy a cycle (at most 3.79 and 5.54 pJ) | 2.85 / 3.03 pJ | 4.19 / 4.43 pJ |
| Area (at most 622 and 481 µm²) | 30.835 × 16.12 µm, 497 µm² | 24.02 × 15.99 µm, 384 µm² |

(The worst over each test's conditions, before / after layout.)

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK,
with what checked it and what came of it, is in its generated [sign-off
table](power_switch_signoff.md) ([Sign-off
tables](../../ledare/docs/writing_a_block.md#sign-off-tables)).
