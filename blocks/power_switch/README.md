<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Power switch

A PMOS header: the switch between a supply, `vdd`, and the supply of a domain
that it powers, `vvdd`, which a parent turns off between uses, with `sleep`
high, so that the domain draws nothing but what the switch leaks. Its use is the
SAR ADC's analog domain, the switched-capacitor stage's amplifier and the
preamplifier, about 1 mA, which a converter that samples now and then turns off
between conversions.

It is the block whose wires a designer sizes: the domain's current flows in at
`vdd`'s pin, through the rail between the switch's rows, the fingers and a track
to `vvdd`'s pin, so every ohm of that path adds to the drop that the domain
sees, and at least width the path's resistance is more than the switch's own.
Its stick diagram states the width of `vdd`'s and `vvdd`'s wires, and the rail's
(see [Widths](#widths)).

- `power_switch.schi.star`: the schematic, a script
  ([schematic_scripts.md](../../docs/schematic_scripts.md)), one PMOS (`MP`)
  from `vdd` to `vvdd`, its gate `sleep`, its bulk `vdd`; `vss` is the substrate
  around its n-well, which the layout ties with a tap, a port that no device
  uses. The build writes its generator, `blocks.power_switch.power_switch`,
  which the layout and the tests import.
- `power_switch.bench` and `power_switch.spec`: the bench and spec, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  switch against. The bench's fixtures are the switch on, off and through a
  cycle of `sleep`, whose gate source, `VSLEEP`, a pulse drives from ground to
  the supply at 1 ns, turning the switch off, and back at 11 ns, each edge 100
  ps
  ([bench_format.md, A source's waveform](../../docs/bench_format.md#a-sources-waveform)),
  the times its formulas, in s. Its instances are an OperatingPoint of the
  switch on, `vvdd`'s voltage, of which the spec takes the drop below the
  supply, `condition().vdd - on.voltages["vvdd"]`; one of the switch off, the
  current that the source holding the domain at ground drives into the circuit,
  whose negative is the off current; and an EnergyPerCycle of `VSLEEP`, its
  charge from sleep's rise to its fall, while it draws on its driver's supply,
  times the supply, over a transient of 5 ps steps to 21 ns, at most 20 ps. The
  spec holds the drop at the domain's current over corners, temperatures and
  supplies, the current while off over the same, the gate's energy over corners
  and temperatures, and the cell's area. Its budgets are fractions of the supply
  and of the load current, numbers in 1, which the spec multiplies into V and A,
  the drop's with `holds = "SUPPLY_WIRING"`. Before the switch, the runner's
  check of the switch on each PDK, before layout and after it, 201 records each,
  was its Python check's, record by record, none moved, and at it no report or
  table moved
  ([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
  step 6).
- `power_switch.stk`: the layout, a [stick diagram](../../docs/stick_format.md)
  that the BUILD names (`layout = "power_switch.stk"`) and the framework's build
  actions draw, with no Python of the block's: the switch's fingers in two rows
  either side of the tap of their n-well, with a well tap beyond each and the
  substrate's tie above them (see [Layout](#layout)).
- `power_switch_layout_test.py`: the cells that its layout actions drew, their
  substrate tie and pins, and its diagram's widths and refusals at parameters
  that no target declares.
- `requirements/`: what a use requires on each PDK, which the spec reads: the
  domain's current and the limits on the drop, the current while off, the gate's
  energy and the area (`PowerSwitchRequirements`), with where each comes from.
- `power_switch.proto`: the parameters, the switch's size and the widths of its
  supplies' wires and of the rail.

## Spec

The drop is from pin to pin: the bench holds `vdd` at the supply and draws the
domain's current from `vvdd`, so after layout the drop has the wiring's
resistance from the pins to the fingers, and the contacts', as well as the
switch's. It is at most 1 % of the supply at every condition, worst at the
lowest supply, where the switch conducts least, at ss and 125 °C on gf180mcuD
and at fs and -40 °C on sky130A: 16.2 mV on sky130A and 29.7 mV on gf180mcuD.
The 1 % is a choice, as no use gives the switch a budget, and it is counted
inside the supply's range: the domain's blocks are checked from 0.9 of the
supply at their own pins, so with the switch in front of them, the supply ahead
of it keeps 1 % more, at least 0.909 of nominal; at 0.9 of it, where the spec
checks the switch too, the domain would stand at 0.891, where its blocks weren't
checked.

The domain's current is what its blocks may draw, the stage's amplifier and the
preamplifier, which the SAR ADC states by role (`SAR_ADC`'s
`stage_supply_current` and `preamplifier_supply_current`, which their specs
bound, and this block's BUILD file sums): 1.067 mA on sky130A (560 + 507 µA) and
0.80 mA on gf180mcuD (616 + 184.8 µA). On sky130A it is provisional, as the
resistor-load preamplifier's 507 µA is an exploration ceiling, no allocation
from a power budget, raised from 500 µA when each extracted finger's mobility
took its diffusion's stress
([resistor_preamp](../resistor_preamp#supply-current-after-layout)).

While off, the switch leaks into the domain, held at ground, at most a hundredth
of the domain's current, worst at the fast corner and 125 °C: its cost while the
domain sleeps, which is why its channel is longer than the least on sky130A
(0.18 µm): at 0.15 µm, 600 µm leak 104 µA there.

A cycle of `sleep` charges the switch's gate, which takes energy from what
drives it, with the domain's current flowing through the switch while it is on;
the spec bounds it by what the switch took when the limit was set, with a
quarter more, as no use gives it a budget, and so its area.

## Layout

The switch's fingers are in two rows of the same size, turned away from the tap
of their n-well between them, `mid`, with a well tap beyond each row's gates,
`vdd_upper` and `vdd_lower` (see [The tap rows](#the-tap-rows)). Each row's
sources strap on `m1` to `mid`'s rail, `vdd`, and its drains collect on an `m2`
track between the row and the rail, `vvdd`'s. `vdd`'s `m3` column, V, lands on
the rail and rises to the top edge, its pin; `vvdd`'s, O, joins the two tracks
among each row's drain contacts and falls to the bottom edge, its pin;
`sleep`'s, G, joins the rows' gates, on their outer sides, and rises to the top
edge. A second column of `vdd`, W, on `m4` beside V, joins the outer tap rows'
rails to `mid`'s. Above them, a row of the substrate's taps, `vss_tie`, ties the
substrate to `vss`, its rail `vss`'s pin: `vss` is a ground port that no
transistor's bulk is, so the rows place its rail as the substrate's tie
(decisions/rows.md, "Taps are rows. ..."). The diagram states
`min_width([net("vdd"), net("vvdd")], p().wire_width, layers = ["m2", "m3"])`
and the rail's `width = p().rail_width`, both from the parameters, 1.5 µm on
both PDKs: where the wide wires meet, the column on a track and the column on
the rail, the lowering draws arrays of cuts, 3 × 3 of `via2` on the tracks, and
on the rail as many as its height holds, V's landing's pads on `m2` among what
the width sizes; the drains' vias take two cuts each, along y, in their
contacts' lanes, and W's landings two at each of their layers, as W, on `m4`,
which the width leaves out, keeps its least. The rows' gaps are `auto`: the
lowering widens them to the room that the wide tracks and the landing's pads
beside them need. O is written in an `among` with each row's `vvdd` contacts, so
it lands where the lowering puts it among them: in the middle of the rows' right
half, 4.36 µm right of the axis on gf180mcuD and 4.045 µm on sky130A, which
feeds each track from both sides.

The layout passes DRC and LVS on both PDKs.

### The diagram against the picture

The block drew from a routing picture until the port to its stick diagram
(docs/proposals/done/stick_blocks.md, step 5), which framework_tests'
`stick_pictures_test` held to the picture first. The diagram states what the
picture did, but for two things that a diagram can't say as the picture did:

- **O's landing.** The picture landed O on each row's last `vvdd` contact; a
  diagram names one contact of a set only as a part of a half's, and the rows,
  `MP`, have no `|`. So O lands among the contacts, in the middle of the right
  half.
- **The substrate's tie.** The picture's layout drew a substrate tap left of the
  rows after its routing (`layout.substrate_tap`), 1.5 µm long, 1 µm from them,
  its rail `vss`'s pin. A diagram draws nothing after the lowering, so its tie
  is a row of the rows, `vss_tie`, above `vdd_upper`, across the rows.

The layout module's single cuts at the drains' tracks' ends, at least wire width
on sky130A, which no declared variant has, aren't stated: drawn at least wire
width on sky130A, the diagram's lowering lands two cuts at every connection,
none by one cut, and passes DRC and LVS.

What moved, from the picture's layout (origin/main at dfea71041) to the
diagram's, gf180mcuD's as it draws since the lowering keeps the room of DMF.5's
end pads, 30 nm taller than at the port:

|  | gf180mcuD before | gf180mcuD after | sky130A before | sky130A after |
| -- | -: | -: | -: | -: |
| Cell | 24.02 × 18.80 µm, 451.6 µm² | 21.36 × 19.51 µm, **416.7 µm²** (−7.7 %) | 30.835 × 17.42 µm, 537.1 µm² | 28.21 × 17.835 µm, **503.1 µm²** (−6.3 %) |
| Area, of its limit (480.5 and 621.5 µm²) | 94.0 % | 86.7 % | 86.4 % | 80.9 % |
| Drop after layout, of its limit (29.7 and 16.2 mV) | 26.67 mV, 89.8 % | 26.58 mV, 89.5 % | 14.35 mV, 88.6 % | 14.09 mV, 87.0 % |
| Gate energy after layout, of its limit (5.54 and 3.785 pJ) | 4.405 pJ, 79.5 % | 4.406 pJ, 79.5 % | 2.941 pJ, 77.7 % | 2.944 pJ, 77.8 % |
| Off current after layout, of its limit (8.008 and 10.67 µA) | 3.753 nA, 0.05 % | the same | 3.527 µA, 33.1 % | the same |
| Electromigration, worst | 0.797, `vdd` and `vvdd` on `m3` | 0.797, the same | 0.247, `vdd`'s `via2` | 0.247, the same |
| Electromigration, `vvdd` on `m2`, its tracks | 0.382 | 0.287 | 0.123 | 0.080 |

The cell is narrower by the substrate tap's 2.66 µm (2.625 µm on sky130A) and
taller by the tie row's 0.68 µm (0.425 µm). O's run from the lower track to its
pin carries the domain's whole current wherever O lands, so `vvdd`'s `m3` stays
at 0.797 of its limit on gf180mcuD, as `vdd`'s V does; O's landing in the middle
feeds each track from both sides, so the tracks carry less, and the drop after
layout falls by 0.09 mV and 0.26 mV. The tap distance (0.22 of 20 µm and 0.69 of
6 µm), the tap contacts, the well bias and the voltages are unchanged; `vss`
carries no current, so the electromigration test holds no wire of it. On
gf180mcuD the sign-off rates two guidelines lower: DMF.5's route end pads, 14
landings without a pad where the picture's had 6, and G13's relaxed cut
enclosure, OK before, 8 cuts at the least enclosure, where two neighbouring
cuts' pads want the same room, which the lowering's room for DMF.5's end pads
(commit f52b666f5) leaves as they were. The fill: gf180mcuD's 3 squares, which
stood beside the substrate tap, are gone, and sky130A's are 31 rather than 37.

### The tap rows

sky130A holds blocks to 6 µm, SkyWater's tap distance where the chip doesn't
mark them low tap density
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 4),
which its descriptor gives, and by which the rows draw the cell and the sign-off
test (`:power_switch_sky130A_signoff`) holds it. With `mid` alone, each row's
gate side was 7.48 µm from its taps on sky130A, 1.25 of 6 µm (7.43 µm on
gf180mcuD): the fingers are 5 µm wide, and the channel of `vvdd`'s track between
each row and the rail, 1.68 µm, which the routing needs, keeps the row from
`mid`. So a well tap row stands beyond each row's gates, the fewest, one a row:
every point of the rows is then within 4.15 µm of a tap on sky130A, 0.69 of 6
µm, and 4.13 µm on gf180mcuD, 0.21 of 20 µm. W joins them to `mid`, away from G.
V landing on them stood beside G's via to each row's gate contact, which held
the tap row 15 nm further from the row than sky130A's 6 µm let the lowering move
it (0.32 µm, the tap row alone holding the row), so the cell didn't draw; at 15
µm it drew 0.40 µm taller than with W, and 0.85 µm on gf180mcuD. W carries no
current, so it stands on `m4`, which the width leaves out, at its least
(decisions/routing.md, "A width is a statement on nets, ..."). On `m3` at the
net's 1.5 µm, as first drawn, its ends were the cell's top and bottom edges and
cost 0.97 µm of sky130A's height and 0.82 µm of gf180mcuD's; on `m4` the cells
are 0.75 and 0.82 µm lower, as on sky130A the pads of its landings on `m3`, 0.75
µm tall across the tap rows' rails, still set 0.22 µm. One layout draws both
PDKs, as one picture did, so gf180mcuD, whose 20 µm `mid` met, has the two tap
rows as well, the user's decision (decisions/blocks.md, "Where one construction
draws a block on both PDKs, its tap rows go on both, ..."). What they cost:

- The cells: 1.52 µm taller on sky130A, 544 rather than 497 µm² (9.4 %), and
  1.62 µm on gf180mcuD, 423 rather than 384 µm² (10.1 %), within their limits,
  622 and 481 µm².
- On gf180mcuD, the switch at 300 µm with its wires at their least, which passed
  before the tap rows, no longer does (see [Widths](#widths)).
- The extraction: sky130A's has 3513 resistors rather than 2431, all of the more
  `vdd`'s, the tap rows' rails (2113 rather than 1031), and gf180mcuD's 311
  rather than 309.
- The spec after layout moves within its last digits: the drop 13.14 rather than
  13.12 mV on sky130A and 22.92 rather than 22.88 mV on gf180mcuD, the gate's
  energy 3.028 rather than 3.026 pJ and 4.452 rather than 4.430 pJ, the current
  while off as it was. Every expectation passes on both PDKs.

## Widths

At least width, the switch fails its drop on both PDKs, and with the parameters'
widths it passes. The worst drop over the spec's 45 conditions (at 0.9 of the
supply, at the parameters' widths at ss and 125 °C on gf180mcuD and at fs and
-40 °C on sky130A), after layout, against the limit, from the block's in-process
sweep (`power_switch_sweep`, which went at proposals/done/bazel_sweeps.md's step
3\) of `wire_width` and `rail_width`, the rows' gaps `auto`, with the cell's
area, its tap rows among it ([The tap rows](#the-tap-rows)):

| Widths | sky130A (16.2 mV) | gf180mcuD (29.7 mV) |
| -- | -- | -- |
| Before layout | 9.55 mV | 21.0 mV |
| Least (no `width`, the rail at its least) | 26.4 mV, fails at 45 conditions; 443 µm² | 33.3 mV, fails at 3; 351 µm² |
| 0.6 µm | 23.7 mV, fails at 38; 461 µm² | 31.8 mV, fails at 2; 362 µm² |
| 1.0 µm | 14.5 mV; 498 µm² | 24.4 mV; 385 µm² |
| 1.5 µm, the parameters' | 13.1 mV; 544 µm² | 22.9 mV; 423 µm² |
| The wires at 1.5 µm, the rail at its least | 14.7 mV; 521 µm² | 24.0 mV; 419 µm² |
| The rail at 1.5 µm, the wires at their least | 25.8 mV, fails at 45; 479 µm² | 33.1 mV, fails at 3; 378 µm² |

At least width the wiring adds 16.9 mV on sky130A (16 Ω at 1.06 mA), more than
the switch's own 9.55 mV, and 12.3 mV on gf180mcuD (15 Ω at 0.80 mA); with the
parameters' widths, 3.6 and 1.9 mV. The widths cost area: the tracks and the
rail are taller, and the gaps, which the lowering widens to fit them, with them:
23 % of the cell on sky130A and 21 % on gf180mcuD. 1.0 µm would pass in less,
with less margin.

- **On sky130A no size of the switch passes at least width**, as the wiring
  alone takes more than the limit: 800 µm drops 24.8 mV (and the review found
  1200 µm failing too, with stated gaps).
- **On gf180mcuD a larger switch at least width falls just short.** 300 µm,
  which passed every limit before the tap rows (29.65 of 29.7 mV), drops 29.9 mV
  with them, failing at one condition, its gate's energy a cycle 5.33 pJ against
  the wide design's 4.45, in a cell of 410 µm²; 350 µm drops 27.6 mV, and of the
  spec's limits fails only its gate's energy (6.21 of 5.54 pJ). Both have 7
  electromigration findings, as their wires at least width do (below). So there
  the widths buy the drop within the gate's energy.
- **Most of what the widths buy is the cuts**: `m2` and `m3` are 0.125 and 0.047
  Ω a square on sky130A, but a single `via1` is 4.5 Ω and a `via2` 3.4 Ω, and on
  gf180mcuD each 4.5 Ω. At 0.6 µm the wires are wider but each junction is still
  one cut, and it fails; from 1.0 µm the junctions are 2 × 2 arrays (3 × 3 at
  1.5 µm), and it passes.
- **The rail's width** buys 1.6 mV with the wide wires on sky130A (1.1 mV on
  gf180mcuD), and 0.6 mV without them (0.2 mV).

At least width the wires would also break the PDKs' electromigration limits,
which the block's electromigration test holds them to (decisions/signoff.md,
"The electromigration test"; at its widths it passes, at 0.80 of its limit at
worst on gf180mcuD at 125 °C, and at 0.25 on sky130A at 90 °C, `vdd`'s 3 × 3
`via2` arrays where its column lands, 0.118 mA a cut, against SKY130's standard
cells' tech LEF's 0.48). On gf180mcuD each `vvdd` track carries half the
domain's current, 0.40 mA, 1.4 mA per µm of its 0.28 µm, and `vvdd`'s column all
of it, 0.80 mA, 2.9 mA per µm, through one cut where they meet, and `vdd`'s
landing 0.80 mA through one cut, against the design manual's 0.67 mA per µm of
thin metal and 0.18 mA per via at 125 °C (section 14.2). At 1.5 µm, 0.27 and
0.53 mA per µm, and 3 × 3 arrays, at most 0.09 mA a cut.

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| Drop at the domain's current (at most 16.2 and 29.7 mV) | 9.62 / 14.09 mV | 21.0 / 26.58 mV |
| Off current (at most a hundredth of the load, 10.67 and 8.0 µA) | 5.62 / 3.53 µA | 27.8 / 3.75 nA |
| Gate energy a cycle (at most 3.79 and 5.54 pJ) | 2.85 / 2.94 pJ | 4.20 / 4.41 pJ |
| Area (at most 622 and 481 µm²) | 28.21 × 17.835 µm, 503 µm² | 21.36 × 19.51 µm, 417 µm² |

(The worst over each test's conditions, before / after layout; on sky130A at
1.067 mA, and drawn from the stick diagram, as "The diagram against the picture"
compares.)

The table of widths above was measured on the picture's layout. The diagram
draws the parameters' widths, and the wires at their least with the rail at its
width, but not the rail at its least: there its lowering is unproven on
gf180mcuD, `vdd`'s straps from the two rows to the thin rail unproven apart, and
contradicts itself on sky130A, the 1.5 µm `vvdd` tracks against the rows' 6 µm
from `mid`, which no declared variant meets (the port's MR). At least wire width
on sky130A, where the picture's layout stated two single cuts, the diagram's
lowering lands two cuts at every connection.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/power_switch:power_switch_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).

MP is stated aging-critical (`aging_critical`, in power_switch.schi.star), as it
conducts the domain's current in its linear region and its drop is the spec's
limit. The hot carrier check holds it at the least length on gf180mcuD, to
GF180MCU's 14.1.4.1 a and b: it conducts at most at 0.021 V, 0.012 of the
figure, as the switch is on across its drop alone and off without a current. On
sky130A it is longer than the least, which the check doesn't hold.
