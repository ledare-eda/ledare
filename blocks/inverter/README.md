<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Inverter

A CMOS inverter: the smallest useful block, and the reference block for checking
that Ledare works on every PDK.

- `inverter.schi`: the schematic, drawn
  ([schematic_format.md](../../docs/schematic_format.md)). The build writes
  `inverter.py` from it, whose `inverter` is the generator that the buffer and
  the tests import.
- `inverter.bench`: the bench as data
  ([bench_format.md](../../docs/bench_format.md)): its fixtures, the input at a
  source that the transfer curve sweeps, the input's ideal edges of one cycle,
  and the input cycling without pause, driven by copies of the inverter,
  `driver(dut())`; a LogicTransfer of the input swept from ground to the supply,
  and a PropagationDelay and an EnergyPerCycle of the cycle, which plan one
  request.
- `inverter.stk`: the layout, its [stick diagram](../../docs/stick_format.md),
  which its BUILD names (`layout = "inverter.stk"`) and the framework's build
  actions draw, with no Python of the block's: the PMOS above the NMOS, with a
  well tap between the rows where the parameters ask for one (see
  [Layout](#layout)).
- `inverter.spec`: the spec as data: output levels, switching threshold and gain
  over corners, temperatures and supply; delay, the mean of the two edges',
  driving 10 fF over corners, and the energy that a cycle of the input, a rising
  and a falling edge, takes from the supply; and the cell's area. Its activity,
  `cycling`, is what the electromigration test holds the layout to (see
  [Electromigration](#electromigration)).
  `//framework_tests/private/spec_format:inverter_format_test` holds both files
  to their canonical text and checks them.
- `requirements/`: what a use requires on each PDK, which the spec reads: the 10
  fF load, how often the input cycles (`rate`), where the chip runs for its
  lifetime (`lifetime`) and the limits on the delay, the energy and the area
  (`InverterRequirements`), with where each comes from (see
  [What it costs](#what-it-costs)).
- `inverter.proto`: the parameters, of which the widths, `wn` and `wp`, and the
  well tap between the rows, `well_tap_between_rows`, are exposed to variants in
  other packages (`(ledare.variant)`): a parent that drives another load
  declares the inverter at its own widths, with the requirements of that load
  (see "Variants" in
  [writing_a_block.md](../../docs/writing_a_block.md#variants)), and with the
  well tap where its PDK's tap distance needs it. They are the inverter's public
  API, which the buffer's second stage, `inverter_x3`, sets
  ([buffer](../buffer#its-stages)). The length, `l`, isn't exposed, as no
  variant in another package sets it: only this package may decide that the
  inverter supports another channel length.

## Layout

The layout is its stick diagram, `inverter.stk`, written from the two routing
pictures that drew it before
([The diagram against the picture](#the-diagram-against-the-picture)). Both
rows' gates share one via between the rows, their gate straps facing each other
on one wire (`gate(pmos), gate(nmos)`), from which the input steps left on m2 to
an m3 column from the bottom edge to the top, the whole column its pin
(`pin = True`). The drains join on an m3 column that runs from the NMOS's drain
up to the top edge, exporting the whole column as the output's pin
(`to = "top", pin = True`). Both reach the top and export their whole columns so
that a parent's straight m4 track joins one inverter's output to the next one's
input where their pins overlap, as the buffer's diagram does across the full
range of second stages that the inverter draws: from 0.6 up to 7.8 times as wide
as the first on gf180mcuD and, with the well tap below, from 0.35 up to 4.4
times on sky130A, where the rows' reach rule refuses it ([buffer](../buffer)).
Both signal pins span their columns so that they overlap whatever height either
stage's rows take: with the rows' gaps in the lowering's one solve, the least
span before the wires' length (decisions/routing.md, "The lowering's objective
is lexicographic: ..."), a second stage 4.3 times the first on sky130A stood its
input's pin, at the top edge alone, above the first's output's, and a narrow
step-down stage (0.35 to 0.45 times on sky130A) stood below the first's PMOS
drain once native access lanes and layerless orders took per-layer spacing.
`vdd`'s strap stands between the two pins, which keeps the input's column from
running beside the output's: they coupled 0.10 fF on sky130A and 0.05 fF on
gf180mcuD as the picture drew them (decisions/blocks.md, "Inverter").

The buffer runs its supplies and its stages' joins over it on m3 and m4, and the
inverter states nothing for it: a parent routes over a block on m1 to m5, where
the block's fill gives way under the parent's metal in the parent's layout alone
([layout.md](../../docs/layout.md#fill)). Its own GDS has its fill and its marks
on every layer, m3 and m4 among them; until 2026-12-02 its diagram left m3 and
m4 open, with no squares and no marks there, a statement that went with the rule
(decisions/layout_library.md, "A block carries its own fill, ...").

The supplies compose by rails and straps
([decisions/layout_library.md](../../docs/internal/decisions/layout_library.md),
"Supplies compose by rails and straps"). Each tap's rail goes on to the cell's
left and right edges, to meet the rail of a neighbour that abuts it there at the
same height, and the cell's other shapes keep their margins from those edges
(its diagram's `abut("left", "right")`), so that a parent may abut it there;
none does yet. The margins take 0.26 µm of the cell's width on sky130A and 1.26
µm on gf180mcuD, whose n-well keeps 0.7 µm from each edge, half its spacing.
Each supply has a strap, an m3 column from the bottom edge to the top, which
lands on its tap's rail: `vdd`'s on the left and `vss`'s on the right. The rails
span the rows, the taps' ends standing at one place, and `vss`'s strap stands
beyond their right end, on the rail's m1 taken on to it; `vdd`'s stands within
their left end on gf180mcuD, where the picture drew it 0.185 µm within its
rail's end, and beyond it on sky130A, its column written once for each PDK
(`when`). The straps are the supplies' pins, not the rails: a parent's track
joins every pin of a net at one height, and the rails of two inverters of
different sizes, as the buffer's are, stand at different heights.

Until pictures could land a strap there (proposals/done/routing_pictures.md, gap
2), each strap was fed on m2 from its transistor's source, and on sky130A the
NMOS stood 200 nm above its tap, to give its drain's via room below its
source's: the cell was 0.135 µm taller there. The rows' gaps are `auto`, which
the routing fits as near as the rules let the rows be. Until the gates' heads
held two contacts, the PMOS stood 20 nm further below its tap on gf180mcuD than
the rules ask, which kept the buffer's stages joining up to a second stage 4.95
times as wide as the first, rather than 4.9: in a wide NMOS, the drain's via,
which y's column pulls up, pushed the gates' via up. With two contacts the
stages join up to 5.5 times without it, until the input's pin spanned its column
([buffer](../buffer)).

Each point of each row's diffusion is within the PDK's latch-up distance of a
tap, which sky130A holds blocks to at 6 µm (proposals/done/signoff.md, decision
4): at its own widths the PMOS is 2.38 µm from its tap at its furthest on
sky130A and 2.99 µm on gf180mcuD. A PMOS too wide for its one tap row to hold
within it needs a tap on each side: at 6 µm the rows hold one up to 5.67 µm wide
on sky130A, 2.7 times the parameters' widths, and refuse one of 5.78 µm, 6.055
µm from its tap at its furthest. With `well_tap_between_rows` set, the diagram
draws a well tap between the rows (`well`, `when = well_tap`), its rail landing
on `vdd`'s strap. The rail stands between the two rows' gates, so they face each
other on no wire: each row's gates have their own via and m2 wire to the input's
column, which crosses the rail on m3, so that its pin reaches down to the NMOS's
gates, as without it. The buffer's second stage, `inverter_x3`, sets it on
sky130A, where its 6.3 µm PMOS was 6.575 µm from its tap, and is 3.715 µm with
it ([buffer](../buffer#its-stages)). It is a parameter, set by the parent that
needs it on the PDK that needs it, rather than a construction chosen by the
descriptor's tap distance, which the layout would have to ask the rows before
placing them (decisions/blocks.md, "The inverter draws a well tap between its
rows where its parameters ask, ..."). At the inverter's own widths it would cost
9.7 % of the cell on sky130A and 20 % on gf180mcuD, for a row that neither
needs. `inverter_layout_test` draws it from the diagram on both PDKs, at three
times the widths, as no target draws it on gf180mcuD, and checks that sky130A's
rows refuse the diagram without it there.
`//framework_tests/private:inverter_stick_test` holds the rows, the gates'
shared via, the marks of its filled GDS on m3 and m4 and the diagram's labels
renamed drawing the same cell.

The layout passes DRC and LVS on both PDKs. It was requalified on 2026-12-02,
when its diagram stopped leaving m3 and m4 open
(proposals/done/fill_under_parents.md, step 3): its GDS, and inverter_x3's,
gained the marks on m3 and m4 (GF180MCU's `Metal3_BLK` and `Metal4_BLK`,
SkyWater's `cmm3` and `cmm4` waffle drops) and nothing else; its extracted
netlist changed only in its header, the GDS's hash and the own fill's line,
which no longer names m3 and m4; and its spec, run again after layout on both
PDKs, met all eight expectations before and after layout with the same figures,
its qualification table unchanged, as inverter_x3's. Its sign-off table's Spec
line no longer says that its results leave out the fill and wiring over it on m3
and m4. Its current spec results, before and after layout, are in its
qualification table, which this renders from the spec checks' reports, building
them first
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)):

```sh
bazel run //blocks/inverter:inverter_qualification_table
```

The delay after layout is 11 % longer than in the schematic on both PDKs, which
has the transistors' junction capacitance but no wiring. No use gives the
inverter a delay, so its limit is what the cell took after layout at the worst
corner, ss, when the limit was set, with a quarter more, as its area's is:
72.125 ps on sky130A and 85.375 ps on gf180mcuD (`requirements/`), which left 20
% of each limit after layout (on gf180mcuD 1.25 times 68.3 ps, set on
2026-10-25). On gf180mcuD small layout drift took the delay after layout to
69.31 ps, and the extraction's new capacitance coefficients (Magic 8.3.703 with
open_pdks', commit 357825159) to 71.83 ps; it was 71.84 ps, and is 72.75 ps, 15
% of the limit left, since the lowering's lengths are one level
([lowering_objective.md](../../docs/proposals/done/lowering_objective.md), step
7), which draws the cell 335 nm narrower and 70 nm taller, its energy 193.5 fJ
of its 217.8 fJ budget, where it was 190.8. On sky130A, its NMOS 1.3 µm wide
since (see [Switching threshold](#switching-threshold)), it was 43.65 ps before
Commit 357825159, 45.36 ps after it, and is 45.84 ps, 36 % left, its pin columns
a via's pad wide since commit 65b6f54fb. As the buffer's first stage it drives
more than 10 fF, and the buffer judges its delay there by this limit scaled to
that load ([buffer](../buffer#its-stages)).

## The diagram against the picture

`inverter.stk` was written from `ROUTING` and `WELL_TAP`, the two routing
pictures of the layout module that drew the block before
(proposals/done/stick_blocks.md, step 5), and held to them by
`//framework_tests/private:stick_pictures_test` until it became the layout. It
stated what the module stated beside its pictures: `abut("left", "right")`, m3
and m4 left open for the buffer (a statement since gone), and the parameters'
single cuts, which its `single_cuts` states now, as a diagram's block's
parameters state none: `vdd`'s on gf180mcuD, where the lowering keeps one cut at
the supply's landing beside the PMOS's output access unstated too, and `a`'s and
`vdd`'s with the well tap on sky130A, inverter_x3's, whose second cuts would
have made its cell 32.05 and 31.94 µm² rather than 30.96 µm², with its pins m3's
least width.

It differs from the pictures where a diagram can't say what they drew:

- With the well tap, the picture took the PMOS's gates across the tap's rail to
  the NMOS's via by an m2 link. The diagram can't write the link, and the rail
  stands between the rows' gates, so each row's gates have their own wire to the
  input's column, and `a`'s via2 holds two single cuts on sky130A, where it held
  one.
- The picture's brackets stood the input's column and `vdd`'s strap within the
  transistor rows and `vss`'s tap but beyond `vdd`'s tap. The rows place both
  taps' ends at one place and the NMOS's within them, so the input's column and
  `vss`'s strap stand beyond every row's end, and `vdd`'s strap within them on
  gf180mcuD and beyond them on sky130A.

| Cell | Picture | Diagram |
| -- | -: | -: |
| inverter, gf180mcuD | 3.705 × 7.44 µm, 27.57 µm² | 3.51 × 7.51 µm, 26.36 µm² since the lowering's lengths are one level (step 7 of [lowering_objective.md](../../docs/proposals/done/lowering_objective.md)); 3.845 × 7.44 µm, 28.61 µm², before (3.76 µm wide, 27.97 µm², at the port) |
| inverter, sky130A | 3.42 × 6.545 µm, 22.38 µm² | 2.72 × 6.80 µm, 18.50 µm² |
| inverter_x3, gf180mcuD | 3.705 × 14.48 µm, 53.65 µm² | 3.51 × 14.48 µm, 50.82 µm² (3.76 µm wide, 54.44 µm², at the port) |
| inverter_x3, sky130A | 2.92 × 11.81 µm, 34.49 µm² | 2.615 × 11.93 µm, 31.20 µm² |

On sky130A the diagram draws the pin columns 330 nm wide, a via2 pad on m3,
where m3's least width is 300 nm, so that the buffer's vias land on them
([decisions/routing.md](../../docs/internal/decisions/routing.md#stick-diagrams),
"A block whose pins a parent lands on draws its pin columns a via's pad wide,
..."): the cells are 20 nm wider than at the least width.

gf180mcuD's cells are as the diagram draws them since the lowering keeps the
room of DMF.5's end pads (commit f52b666f5). At the port, the spec after layout
moved by at most about 1.1 %: the energy budget on sky130A, 52.02 against 51.44
fJ, which takes it from 79.4 % to 80.3 % of its 64.8 fJ limit; its delay there
moves 0.9 %. Every expectation passes as before.

## Switching threshold

The spec holds the switching threshold between 0.35 and 0.65 of the supply at
every corner, at −40 and 125 °C and at 0.9 and 1.1 of the supply, before and
after layout. Since each extracted finger's mobility takes its diffusion's
stress (third_party/ngspice/README.md, "Patches"), the threshold after layout on
sky130A rose by about 0.045 of the supply, to 0.653 at sf, 125 °C and 0.9 of the
supply, past the window, with the NMOS 0.84 µm and the PMOS 2.1 µm wide. The
NMOS is now 1.3 µm wide on sky130A, the narrowest of the sweep that, with the
PMOS kept, leaves the threshold more than 15 % of the window's half inside both
its ends, before layout and after: the window's lower end, at fs, −40 °C and 0.9
of the supply, where the inverter switches near its threshold voltages, hardly
moves with the widths, so the upper end is what they buy. Swept (the in-process
`inverter_sweep`), the threshold as a share of the supply, before / after
layout, and the delay after layout:

| NMOS | PMOS | Threshold, before layout | after layout | Margin to the window, after | Delay | Area |
| -- | -- | -- | -- | -- | -- | -- |
| 0.84 µm | 2.1 µm | 0.397 to 0.608 | 0.443 to 0.653 | −2.2 % | 51.9 ps | 21.0 µm² |
| 1.0 µm | 2.1 µm | 0.397 to 0.598 | 0.440 to 0.642 | 5.5 % | 46.9 ps | 21.3 µm² |
| 1.2 µm | 2.1 µm | 0.394 to 0.586 | 0.435 to 0.630 | 13.4 % | 44.6 ps | 21.9 µm² |
| **1.3 µm** | 2.1 µm | 0.393 to 0.581 | 0.432 to 0.624 | 17.1 % | 43.6 ps | 22.3 µm² |
| 1.4 µm | 2.1 µm | 0.391 to 0.576 | 0.429 to 0.618 | 21.1 % | 42.5 ps | 22.6 µm² |
| 1.2 µm | 1.9 µm | 0.393 to 0.582 | 0.431 to 0.625 | 16.9 % | 46.4 ps | 21.3 µm² |

The margin is to the nearer end, as a share of the window's half, 0.15 of the
supply; at 1.3 µm the threshold is 28.6 % of it inside the lower end before
layout. Narrowing the PMOS alone moved it less: 2.0 and 1.9 µm, with the NMOS
0.84 µm, gave 0.646 and 0.648 after layout. The wider NMOS shortens the delay
and costs 1.3 µm² of area; a cycle takes 47.7 fJ after layout at the worst
corner, 1.47 times the load's C V². gf180mcuD's threshold after layout is as it
was, its models' stress coefficients 0, so its widths stay. The buffer's first
stage is the inverter, and its threshold moves with it, 0.393 to 0.580 before
layout and 0.431 to 0.623 after; its second stage, `inverter_x3`, keeps its own
widths, three times the earlier ones, which hold it at 0.402 to 0.579 before
layout and 0.447 to 0.628 after, 14.9 % inside the window's upper end
([buffer](../buffer)).

## What it costs

The figures of this section are of SKY130's earlier widths, its NMOS 0.84 µm
wide, before each extracted finger's mobility took its diffusion's stress (see
[Switching threshold](#switching-threshold)).

A cycle of the input may take twice the load's C V² from the supply, 64.8 fJ on
SKY130 and 218 fJ on GF180MCU: the load's, and as much again for the inverter's
own, its drains' capacitance, the current through both transistors at each edge
and its wiring. At the worst corner a cycle takes 42.2 fJ before layout and 46.6
fJ after on SKY130 (1.30 and 1.44 times the load's C V²), 170 and 181 fJ on
GF180MCU (1.56 and 1.66 times). It takes at least the load's C V², with which
the supply charges the load when the input falls; the spec checks that too, so
that a measurement with the wrong sign or window fails.

The factor of 2 is a budget, not a rule of fanout. Were an inverter's drains to
have its input's capacitance, one that drives at least that much would have no
more of its own than its load; but the current through both transistors and the
wiring come on top, and the PDKs' devices differ. By the charge that the input's
source drives in over an edge, at tt and 27 °C before layout (in scratch code),
the input is 3.67 fF on SKY130 and 5.26 fF on GF180MCU, so the inverter drives
2.7 and 1.9 times its input's capacitance; with no load, a cycle takes 0.61 and
0.95 times the input's C V². Swept wider, both widths alike (the in-process
`inverter_sweep` with `test_delay` and `test_area`), a cycle at the worst corner
takes, before and after layout:

| Width, of the parameters' | SKY130 fanout | SKY130 energy | GF180MCU fanout | GF180MCU energy |
| -- | -- | -- | -- | -- |
| 1 | 2.72 | 42.2 / 46.6 fJ | 1.90 | 170 / 181 fJ |
| 1.25 |  |  | 1.52 | 185 / 196 fJ |
| 1.5 | 1.84 | 46.7 / 52.4 fJ | 1.27 | 198 / 211 fJ |
| 2 | 1.38 | 51.1 / 58.2 fJ | 0.95 | 226 / 241 fJ, fails |
| 2.5 | 1.11 | 55.4 / 63.6 fJ |  |  |
| 3 | 0.92 | 59.6 / 69.3 fJ, fails after layout |  |  |

So after layout the limit is reached at about 2.6 times the parameters' widths
on SKY130 and 1.6 times on GF180MCU, at a fanout of about 1.05 and 1.2; an
inverter of fanout 1 takes about 2.0 and 2.2 times its load's C V². The buffer's
second stage, three times as wide, drives 100 fF: it is `inverter_x3`, a variant
with the buffer's load and limits of its own there, at which a cycle takes 1.12
and 1.19 times the load's C V² after layout ([buffer](../buffer#its-stages)).
The cell stays within the area's limit over the table (28.4 µm² of 30.5 at three
times the widths on SKY130, 34.2 µm² of 38.3 at twice on GF180MCU). Doubling
only the NMOS on GF180MCU passes (187 / 198 fJ, 25.7 µm²): within the area's
limit, a variant pays nothing for its area. The limit is what the rows engine's
layout took with a quarter more, so that this layout leaves 55 % of it unused on
SKY130 and 42 % on GF180MCU.

No use gives the inverter room, so its area may be at most a quarter more than
the cell's when the limit was set: 3.64 × 6.71 µm (24.4 µm²) on SKY130 and 3.62
× 8.44 µm (30.6 µm²) on GF180MCU. See "Area and power" in
[the blocks' README](../README.md#area-and-power).

## Electromigration

The SKY130 activity rate follows the shared comparator period, relaxed from 2 ns
to 3 ns with the user's authorization on November 18, 2026. Sizes, layouts,
loads and physical limits are unchanged. The November 18, 2026, normal run with
the revised rate passed all eight spec expectations before and after layout. The
physical checks passed with retained listings, including LVS. Its extracted
delay was 45.360 ps against 72.125 ps and energy per cycle 51.437 fJ against
64.8 fJ. The schematic omits the PDK's diffusion-length stress; extraction
includes it and Ledare's rough estimate of uncovered diffusion resistance, at
most 19 mΩ per terminal in both transistors. It omitted fill and wiring on m3
and m4, which the cell then left open to its parent. The
[upgrade report](../../third_party/magic/upgrade-8.3.703.md) records the run.

The SKY130 current ratios, voltage excursions and duration fractions below are
historical measurements at 500 MHz (2 ns), not results at the revised rate.

Sign-off simulates the block's extraction since 2026-12
([decisions/signoff.md](../../docs/internal/decisions/signoff.md#the-electromigration-test),
"Sign-off simulates the netlist that a target's spec check simulates after
layout ..."). Its figures here are of that where they say "after layout", and of
the schematic elsewhere.

The electromigration test (`:inverter_<pdk>_electromigration`) holds the
layout's wires and cuts to the PDK's limits over the inverter's activity
(`cycling`), at every corner and 0.9, 1.0 and 1.1 of the supply (1.083 on
sky130A): its input cycling without pause at its use's rate, a rising and a
falling edge a period, into its 10 fF, from a gate, in place of the driver that
no use states: four copies of itself, the first taking the bench's 20 ps edges
(`driver(dut())` of its bench, decisions/specs.md, "A logic block's driver is an
element of its fixture, ..."). No use gives the inverter a rate, so its
requirements state the fastest clock of any block here, the SAR ADC's
comparator's, at which a buffer of that clock would cycle: 200 MHz on gf180mcuD
and 333333333.333 Hz (about 333.333 MHz) on sky130A; and no product states its
lifetime, so 125 °C on both PDKs, the hottest at which any block's spec checks
that it works (`requirements/`). SKY130's source gives its limits at 90 °C
alone, so on sky130A the inverter is held to Ledare's rough estimate of them at
125 °C, 0.374 of the 90 °C ones: as the user decided, it is the one sky130A
block whose use states 125 °C, so that one block exercises that estimate, and
the others, the buffer that places it among them, stay at 90 °C
([proposals/done/estimates.md](../../docs/proposals/done/estimates.md), decision
9). Its transient runs two periods, the first from the initial operating point,
the input low, as at each period's end, and measures the second.

It carries little: after layout at worst 0.08 of its limit on gf180mcuD, 0.051
mA/µm in the same wires as below, and 0.21 on sky130A, 0.48 mA/µm RMS. On the
schematic it was at worst 0.075 of its limit on gf180mcuD, the sources' `m1`
straps to the supplies' rails, 0.050 mA/µm on average at ff and 1.1 of the
supply; and 0.23 on sky130A at 125 °C, the same wires' RMS, 0.52 mA/µm at ff
(0.086 of the 90 °C limits), its contacts 0.04 of `licon`'s figure there, 0.18
mA, GF180MCU's COMP contact's at 125 °C. Driven by the 20 ps edges themselves,
as until commit 5e7a6a6ab, they carried as much at ss, where the slow corner's
edges pass current through both transistors the longest (0.075 on gf180mcuD, and
on sky130A 0.089 of the 90 °C limits, at which its use stood then), and its
input's `m2` 0.058 of its RMS limit at 90 °C on sky130A, 0.046 from the copies.
The output's metal between its pin and the drains carries the load's charge both
ways, and on gf180mcuD is held to the bidirectional limit by its average in the
direction with the higher peak; each drain's strap and contacts carry one half
of the period, one way, which the steady limit holds tighter. Three times as
wide, on sky130A as the inverter was before its NMOS went to 1.3 µm, into the
buffer's 100 fF, `inverter_x3` carries six to seven times as much, at 0.55 and
0.45 of its limits ([buffer](../buffer#electromigration)).

Its activity's driver is a gate because an ideal source holds the input at the
rails, where a gate's output is kicked past them through the overlap of its own
transistors' gates, and the gate that it drives kicks it back; the voltage test
reads that transient too (proposals/done/signoff.md, step 7). Four copies, each
a fanout of one, give the sharpest edge that an inverter like it gives, the
fewest after which one more moves its gates' worst by less than the 3.8 mV and
2.1 mV to which the transient converges them, and the even lengths settle there
(a probe of the activity, outside git; decisions/specs.md, "A logic block's
activity drives its input from gates, ..."). These measurements, and the voltage
test's below but where it says otherwise, are of the NMOS 0.84 µm wide on
sky130A, as it was before the [switching threshold](#switching-threshold) took
it to 1.3 µm:

| Copies | gf180mcuD, at 3.63 V | sky130A, at 1.949 V |
| -- | -- | -- |
| None, the 20 ps edges | 3.63 V | 1.949 V |
| 1 | 3.775 V | 2.119 V |
| 2 | 3.831 V | 2.134 V |
| 3 | 3.775 V | 2.119 V |
| 4 | 3.771 V | 2.115 V |
| 5 | 3.771 V | 2.115 V |
| 6 | 3.770 V | 2.116 V |

Its output's worst falls as its input's edge slows, its drain to source from
3.90 V to 3.74 V on gf180mcuD and from 2.08 V to 2.06 V on sky130A with four
copies. So with a gate's edge its gates exceed their figures too, where the
ideal edges held them at the supply: the voltage test reports 8 items over their
figures on gf180mcuD, at 1.1 of the supply alone, and 9 on sky130A, 3 of them at
1.8 V too, where the 20 ps edges gave 2 and 5, and one to six copies give as
many. Two nodes put them there on each PDK: its input `a`, kicked to 3.77 V and
to −0.11 V on gf180mcuD, 2.12 V and −0.09 V on sky130A, which puts 6 and 4 of
the items over their figures; and its output `y`, the other 2 and 5. Each item
is past its figure for at most 135 ps of the 5 ns period on gf180mcuD, 2.7 % of
it, the gates to their drains, which both nodes put there in turn, and 69 ps on
sky130A, 3.5 % of its then-2 ns period. The block gives its own figure for its
core devices' transients in place of the DC figures, the logic blocks'
(`transient_figure` in `inverter_exceptions.txtpb`): 1.05 of the DC figure for
at most 5 % of a period on gf180mcuD, 1.10 for 5 % on sky130A, the measured
worst rounded up with a margin, with its reason, which every overshoot meets
([decisions/signoff.md](../../docs/internal/decisions/signoff.md#the-voltage-check),
"A block may hold its devices' transients to a figure of its own, ..."). With
the NMOS 1.3 µm wide, the voltage test reports 10 items past 1.95 V on sky130A,
the worst 1.08 of it, MN's V_GB and V_GS, each past it for at most 3.3 % of a
period, within the block's own figure for its transients. The figure doesn't
hold a junction's forward bias, which `inverter_exceptions.txtpb` lists where a
node takes it past its figure (currently none). On sky130A, with the NMOS 0.84
µm wide, `y` forward-biased the PMOS's drain junction to 1.15 of 0.1 V, and was
listed; with it 1.3 µm wide, `y`, kicked to 2.051 V at ss, 125 °C and 1.083 of
the supply, forward-biases it by 0.102 V, 1.02 of 0.1 V, within the transient's
tolerance, so it meets the figure and nothing is listed for it. On gf180mcuD,
`y` kicked to 3.74 V forward-biases it by 0.107 V, 0.356 of 0.3 V, Ledare's
rough estimate of a junction's forward bias, which GF180MCU gives no figure of,
so nothing is listed for it. After layout, 8 items are over their DC figures on
gf180mcuD, the worst MN's V_GS at 3.76 V, 1.04 of 3.63 V, past it for 1.4 % of a
period, and 10 on sky130A, the worst MN's V_GB at 2.080 V, 1.07 of 1.95 V, all
within the block's own figure. The longest is MP's V_GB on sky130A, past 1.95 V
for 5.0 % of a period: its n-well reaches `vdd`'s pin through the well's
resistance, which the extraction gives, and settles slowly after an edge. MP's
drain junction is forward-biased by at most 0.092 V on gf180mcuD and 0.083 V on
sky130A. Against the estimate's earlier 0.1 V, SKY130's range for its core PMOS,
it met the figure only within the transient's tolerance at those nodes, 7.4 mV,
one of the reasons the estimate became 0.3 V on 2026-12-05. The test's pool
simulates 15 transients a PDK, 8.4 s of CPU each on sky130A before Commit
69ae9a662 and 0.27 s on gf180mcuD.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/inverter:inverter_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).

### End pads

On gf180mcuD, 10 cuts go without the end pads that DMF.5 asks for (the
sign-off's "Route end pads", a guideline for manufacturing yield), 8 of
`inverter_x3`'s and 26 of the buffer's, whose stages these are, the notch below,
whose fill would stand over a transistor's gate. When the diagram first drew the
block, 8 of its 15 were at `y`'s two vias on the drains, and so were 8 of
`inverter_x3`'s 13: 16 of the buffer's 28; each of those cuts' pads on m2 wanted
the room of its neighbour's, and neither took it, so that the relaxed cut
enclosure (G13) rated them Not OK too, 8 cuts in each stage; as the picture drew
them, a pad's fill stood over the gate. That was gf180mcuD's room for end pads,
which the lowering keeps since commit f52b666f5, not the diagram's, so the
diagram states nothing for it: G13 is OK in each. The lowering stands each via's
two cuts along y, along the drain's strip, as its pads' line ends prefer
(decisions/routing.md), so that each cut is the end of a narrow line on `m1` and
`m2`; the two cuts' pads then stand nearer each other than the layer's space, a
notch that a fill of `y`'s metal would close, but the fill would stand over the
transistor's gate beside the strip, so neither pad is drawn. As the picture drew
it, each remedy traded something else for a line that was not OK before either
(4 cuts went without, against 14): one cut at each of the two vias
(`single_cuts`) leaves 1 without, 1 in `inverter_x3` and 11 in the buffer, at no
area, but makes each a connection by one cut, which the redundant cuts'
guideline counts; two cuts along x leaves 6, 5 and 22, in cells 8 to 9 % larger.
