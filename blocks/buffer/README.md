<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Buffer

Two inverters in a chain, the second about three times as wide as the first (on
sky130A three times the first's earlier widths; see [Its stages](#its-stages)),
to drive larger loads than an inverter. The simplest block built from other
blocks: both inverters are instances of [the inverter block](../inverter), each
at the parameters of a target of it, whose own suite checks the cell placed: the
inverter's own target for the first, and for the second `inverter_x3`, a variant
of the inverter declared here, with the buffer's load (see
[Its stages](#its-stages)).

- `BUILD.bazel`: the buffer names its stages' targets, its children,
  `{"first": "//blocks/inverter", "second": ":inverter_x3"}`, and declares
  `inverter_x3`.
- `buffer.proto`: the parameters are the two inverters' own parameters
  (`InverterParameters`), which the build fills in from the children's targets,
  so the buffer has no parameter files.
- `buffer.schi`: the schematic, drawn
  ([schematic_format.md](../../docs/schematic_format.md)), which places the two
  inverters (`instance(child("first"), at = ...)` and
  `instance(child("second"), at = ...)`), defines the buffer's triangle
  `symbol`, and connects their pins with `wires` and `labels`. The build writes
  `buffer.py` from it, whose `buffer` is the generator that the layout's tools
  import.
- `buffer.stk`: the layout, a stick diagram
  ([stick_format.md](../../docs/stick_format.md#rows-of-cells)), which places
  the inverters' cells, made from the sizes in the buffer's parameters, in a row
  of cells, `cells("X1 X2")`, and joins their pins by net with five `m4` tracks
  over them, the ports' from the cell's left edge to its right, each its pin.
  The build gives its drawing the cells that the inverters' own targets drew
  (`children` in `BUILD.bazel`), and the lowering draws its wires and their
  vias, two cuts on every pin. Its GDS has three cells: the buffer, with the two
  inverters' cells as references. LVS compares each inverter's cell with its
  subcircuit and then the buffer with them as black boxes. The wires land on the
  inverters' supply straps, and `mid`'s between them on the first's output pin,
  which spans its m3 column from its NMOS's drain up to its top edge, and the
  second's input pin, which spans its m3 column from bottom to top
  ([inverter](../inverter#layout)). The tracks keep their written order, so
  `mid`'s stands on top where the second stage is no wider than the first, as
  its pins end below the first's upper output, and third, under `y`'s and
  `vdd`'s, where it is wider, as `y`'s goes over the first's top
  (decisions/blocks.md, "The buffer's layout is its stick diagram, ..."). A
  diagram reads no child's size, so it states each order by `when` on the
  stages' widths; an order that follows the children's sizes waits for a second
  parent that needs one (docs/stick_format.md, "Rows of cells"). With the first
  at its parameters' sizes, the wires join any second inverter that the inverter
  draws (from 0.6 times as wide as the first on gf180mcuD, the narrowest that
  its diagram draws, and 0.35 times on sky130A, its least NMOS width) up to 7.8
  times as wide on gf180mcuD, and on sky130A, with the well tap between its rows
  that `inverter_x3` has there ([Its stages](#its-stages)), 4.4 times
  (`buffer_layout_test`, which draws the range's ends, and a probe of every 0.05
  times in between at the port), as both signal pins export their whole columns.
  Past them, at 7.85 and 4.45 times, the rows' reach rule refuses the stage, at
  gf180mcuD's 20 µm and sky130A's 6 µm (below); the pins once stopped meeting
  first, at 5.55 and 4.35 times, where the second's gates stood above the
  first's top. With the first stage's NMOS 0.84 µm wide, as it was on sky130A
  before its threshold was re-centred
  ([inverter](../inverter#switching-threshold)), the range went up to 5.1 times
  there, where the reach rule refused 5.15 times. A second stage at the first's
  own widths with the well tap can't be placed beside the first, as it is the
  same circuit drawn otherwise, and the cells are named after their circuits.
  The wires run over the inverters on m4, where an inverter's fill gives way to
  them in the buffer's layout, and the inverter states nothing for them
  ([inverter](../inverter#layout)): each inverter keeps its own fill and its
  marks on every layer that the PDK fills, in its placement's fill cell, and the
  buffer's own fill keeps off the inverters by those marks. On gf180mcuD, the
  marks that no foundry should see, `COMP_BLK` and `Poly2_BLK`, are stripped
  from the inverters' fill cells once the buffer's fill has kept out, and only
  the buffer's top keeps them.
- `buffer.bench`: the bench as data
  ([bench_format.md](../../docs/bench_format.md)): its fixtures, the input at a
  source that the transfer curve sweeps, the input's ideal edges of one cycle,
  and the input cycling without pause, driven by copies of its first stage,
  `driver(dut(), child = part("X1"))`; a LogicTransfer of the input swept from
  ground to the supply, and a PropagationDelay and an EnergyPerCycle of the
  cycle, which plan one request.
- `buffer.spec`: the spec as data: output levels, switching threshold and gain
  over corners, temperatures and supply; the rising and the falling delay, each,
  driving 100 fF over corners, and the energy that a cycle of the input takes
  from the supply; and the cell's area.
  `//framework_tests/private/spec_format:buffer_format_test` holds both files to
  their canonical text and checks them.
- `requirements/`: what a use requires on each PDK, which the spec reads: the
  limits on the delays, the energy and the area (`BufferRequirements`), with
  where each comes from; and in `requirements/inverter_x3/`, what the buffer
  requires of its second stage (`InverterRequirements`). The 100 fF load, which
  both drive, how often their input cycles and where their chip runs for its
  lifetime are `_SHARED` in `BUILD.bazel`, which puts them into both's
  requirements, so that each is written once (see
  [Electromigration](#electromigration)).

Its figures today are its qualification table's, which
`bazel run //blocks/buffer:buffer_qualification_table` renders at any commit
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables));
this README gives those of past changes, each dated. At the port to its stick
diagram (2026-11-21, [What it costs](#what-it-costs)), the slower edge after
layout, the falling one, took 230.2 ps on sky130A and 303.1 ps on gf180mcuD,
32.3 % and 15.8 % of its limit left, and the other 189.1 and 296.4 ps. At the
change that widened the inverter's NMOS on sky130A, the falling edge took 217
and 293 ps after layout, 36.1 % and 18.6 % left; the extraction's new
capacitance coefficients (Magic 8.3.703 with open_pdks', commit 357825159) took
it to 229.5 and 302.4 ps, the cells unchanged. No use gives the buffer a delay,
so its limit is what its cell took after layout at the worst corner, ss, when
the limit was set, with a quarter more, as its area's is: in the earlier layout,
its slower edge's 272 ps on sky130A and 288 ps on gf180mcuD, so 340 and 360 ps
(`requirements/`), which left then 19 % and 20 % of the limit to the slower edge
after layout, as the well tap between the second stage's rows on sky130A slowed
it by 1.1 % ([Its stages](#its-stages)), and 31 % and 23 % to the other. Its
stages have limits of their own ([Its stages](#its-stages)).

## What it costs

As the inverter's: a cycle of the input may take twice the load's C V² from the
supply, 648 fJ on SKY130 and 2178 fJ on GF180MCU, the load's and as much again
for the buffer's own capacitance (the second inverter's gates, both inverters'
drains), the current through each inverter at each edge and the wiring. At its
port to its stick diagram (2026-11-21, below), at the worst corner a cycle took
403 fJ before layout and 444 fJ after on SKY130, 1.24 and 1.37 times the load's
C V², and 1509 and 1634 fJ on GF180MCU, 1.39 and 1.50 times. It takes at least
the load's C V², which the spec checks too, so that a measurement with the wrong
sign or window fails.

A chain has more capacitance of its own than a gate: were each inverter's drains
to have its input's capacitance, the second inverter's gates and both inverters'
drains would be C (2/f₂ + 1/(f₁ f₂)) for a load C and stages of fanouts f₁ and
f₂, within C only where each stage has a fanout of at least 1 + √2, about 2.4,
if the two are alike. By the charge that an input's source drives in over an
edge, at tt and 27 °C before layout (in scratch code, with the first stage's
earlier widths on SKY130, its NMOS 0.84 µm), the buffer's input is 3.67 fF on
SKY130 and 5.26 fF on GF180MCU, and the second inverter's, driving 100 fF, 10.9
and 15.8 fF. So the first inverter has a fanout of 3.0, and the second 9.2 on
SKY130 and 6.3 on GF180MCU, and by that sum the buffer's own capacitance is
about 0.25 and 0.37 of its load's.

No use gives the buffer room, so its area may be at most a quarter more than the
cell's when the limit was set: 8.55 × 12.59 µm (108 µm²) on SKY130 and 8.64 ×
15.46 µm (134 µm²) on GF180MCU.

Its port from Python's `side_by_side` and `connect` to its stick diagram
(2026-11-21, commit 65826b4a0) moved its figures so, worst over corners, driving
100 fF, the stages unchanged, from the qualification tables rendered at the
commit before and at the port:

| At the port, before → after | sky130A | gf180mcuD |
| -- | -- | -- |
| Area | 65.32 → 66.99 µm² (limit 135) | 110.2 → 110.8 µm² (limit 167.5) |
| Rising delay, post-layout | 189.5 → 189.1 ps (limit 340) | 295.6 → 296.4 ps (limit 360) |
| Falling delay, post-layout | 230.8 → 230.2 ps (limit 340) | 302.4 → 303.1 ps (limit 360) |
| Energy per cycle, post-layout | 444.6 → 444.4 fJ (limit 648) | 1633 → 1634 fJ (limit 2178) |

Before layout they didn't move: 166 and 185 ps, rising and falling, and 403 fJ
on sky130A; 253 and 266 ps and 1509 fJ on gf180mcuD. Since the lowering's
lengths are one level
([lowering_objective.md](../../docs/proposals/done/lowering_objective.md), step
7), the inverter's cell on gf180mcuD is 335 nm narrower, and the buffer, which
places it, 106.0 µm² rather than 110.8; after layout its rising delay is 297.4
ps rather than 296.4, its falling delay 304.0 ps rather than 303.1 and its
energy 1636 fJ rather than 1634, and the sign-off's route end pads leave 20
landings without a pad where they left 18. The area is all width, 5.475 → 5.615
µm and 7.61 → 7.655 µm: a row of cells keeps between two cells' shapes the
largest space that any rule asks between their layers, whatever their widths and
nets (decisions/routing.md, "At a seam between two cells, ..."), where
`side_by_side` kept the space that their shapes needed, so the stages stand 0.28
and 0.30 µm apart, where they stood 0.14 and 0.255 µm apart. Both stages state
that they abut their neighbours at their sides ([inverter](../inverter#layout)),
so once a row of cells places two such cells edge to edge, the buffer narrows to
the stages' own widths, 5.335 and 7.355 µm.

## Its stages

Each stage is a target of the inverter, and the buffer's children test
(`buffer_<pdk>_children`) checks that the schematic and the benches place the
inverter only at their parameters, so that each cell in the buffer's GDS is one
whose own spec, layout, DRC, LVS, symmetry, matching and golden tests pass at
those parameters, before and after layout.

The second stage is `inverter_x3`: the inverter at 3.0 and 7.5 µm on GF180MCU,
three times its widths, and at 2.52 and 6.3 µm on SKY130, three times the widths
that it had there before its NMOS went to 1.3 µm
([inverter](../inverter#switching-threshold)), so 1.9 times its NMOS's width and
three times its PMOS's; its threshold stays in its window at them, 14.9 % inside
after layout. A variant in another package may set the widths as the inverter
exposes them (`(ledare.variant)` in `inverter.proto`), and its length, which it
doesn't expose. The inverter's own requirements are for 10 fF, and at these
widths it fails their energy budget (its README, "What it costs"), as its own
capacitance is as much as that load or more; but it drives the buffer's 100 fF,
so its requirements are the buffer's use of it (`requirements/inverter_x3/` and
`BUILD.bazel`, with why each value is what it is): the buffer's load; a delay a
quarter over what it took alone at that load, as for the buffer (below); the
inverter's energy budget, twice the load's C V², at the buffer's load, as the
buffer's own is; and, as no use gives the buffer room, its cell's area when the
limit was set, with a quarter more, as for the inverter. Worst over corners,
driving 100 fF:

| `inverter_x3` | sky130A schematic | sky130A post-layout | gf180mcuD schematic | gf180mcuD post-layout |
| -- | -- | -- | -- | -- |
| Delay, the average of the rising and the falling one | 112 ps | 121 ps (limit 184.9) | 149 ps | 156 ps (limit 193) |
| Energy per cycle of the input | 354 fJ | 370 fJ (limit 648) | 1275 fJ | 1318 fJ (limit 2178) |
| Area (the same after layout) | 31.2 µm² (limit 35.5) |  | 50.8 µm² (limit 57.9) |  |

So a cycle takes 1.14 times the load's C V² after layout on SKY130 and 1.21
times on GF180MCU, and the margins after layout are 34.5 and 19.0 % of the
delay's limits, 42.9 and 39.5 % of the energy's and 12.1 and 12.2 % of the
area's, in its qualification results today (`inverter_x3_qualification_table`),
the delays after the extraction's new capacitance coefficients (commit
357825159); at the change that widened the inverter's NMOS on sky130A, 35.3 and
19.9 % of the delay's limits. When the limits were set, in the earlier layout,
the cells were 29.8 and 46.3 µm² and the delays after layout 148 and 154 ps.

On sky130A `inverter_x3` also sets the well tap between the inverter's rows
(`well_tap_between_rows` in `BUILD.bazel`, which the inverter exposes as it does
its widths), so that its PMOS, 6.3 µm wide, has a tap on each side: with its one
tap row it was 6.575 µm from a tap at its furthest, beyond sky130A's 6 µm
(proposals/done/signoff.md, decision 4), and the buffer with it, which places
it; with the well tap it is 3.715 µm, 0.62 of 6 µm. The inverter's stick diagram
draws it where the parameters ask ([inverter](../inverter#layout)). Its stage's
cell is 2.615 × 11.93 µm on sky130A, 31.20 µm², and the buffer 5.475 × 11.93 µm,
65.32 µm², as its Python placed the stages (5.615 µm wide, 66.99 µm², drawn from
its diagram; see [What it costs](#what-it-costs)), since the inverter draws from
its diagram, its pin columns a via's pad wide (commit 65b6f54fb). When the well
tap was decided, as its picture drew it, the cell was 0.525 µm taller, 2.52 ×
11.81 µm, 29.76 µm² rather than 28.44 (4.7 %), and the buffer 5.18 × 11.81 µm,
61.18 µm² rather than 58.46; after layout the stage's delay is 0.6 % longer
(148.8 ps rather than 147.9), and the buffer's edges 1.1 % and 1.0 % slower
(274.5 and 235.2 ps rather than 271.6 and 232.8) and its cycle 0.3 % costlier
(426.3 fJ rather than 424.9). In the extraction the stage's input couples 0.93
fF to `vdd` rather than 0.67, its column crossing the well tap's rail, and the
buffer's `mid` 1.51 fF to `vdd` rather than 1.24. gf180mcuD's 20 µm holds its
PMOS without it, 7.98 µm, 0.40 of 20 µm, so there it doesn't: there the well tap
would cost the stage and the buffer 8.9 % of their area, 1.21 µm of height
(decisions/blocks.md, "Where one construction draws a block on both PDKs, its
tap rows go on both, ..."). The sign-off tests hold `inverter_x3`'s sky130A cell
and the buffer's to the 6 µm that the descriptor gives.

This stage's delay limit is a quarter over what it takes alone, from a 20 ps
input edge, at the buffer's load (`requirements/inverter_x3/`); the first's is
the inverter's own at 10 fF, which the buffer judges by scaling it to the
stage's load (below). The buffer's delay is the first stage's and then this
one's, so a quarter more in each stage is about a quarter more in the buffer,
which the buffer's own test checks. A share of the buffer's limit in proportion
to what the stages take alone wouldn't hold the buffer: alone they take 149 and
60.8 ps on SKY130, 210 ps together, where the buffer's slower edge takes 275 ps,
as in the buffer this stage's input is the first's slower edge and the wire
between them loads the first. Such a share, 1.62 times what this stage takes,
would pass a stage with which the buffer fails.

The first stage is the inverter's own target, whose requirements the buffer
judges cover its use, as `BUILD.bazel` records: it drives the second stage's
input, 10.9 fF on SKY130 and 15.8 fF on GF180MCU (by the charge that the input's
source drives in over an edge, before layout, at tt and 27 °C, without the wire
between the stages; see "What it costs"), not the inverter's 10 fF, but at those
loads the inverter's spec finds 1.40 and 1.42 times the load's C V² after
layout, within its 2, and 60.8 and 89.7 ps. The inverter's delay limit at 10 fF
is a quarter over what it takes there, and the buffer applies the same rule at
the stage's load: 1.25 times what the stage takes there, 76.0 and 112.1 ps (the
inverter's limit scaled by 60.8 / 57.7 and 89.7 / 68.3). It can't fail when it
is set; the recipe below holds a later measurement to it. The inverter's own
limit, which is for 10 fF, is 19 % over the stage's delay on SKY130 and under it
on GF180MCU. The buffer's own spec measures the stage at its load. A variant for
those loads would run another whole suite for the cell that the inverter's own
targets check. To measure them again, declare the inverter at those loads and
with those limits in `scratch/BUILD.bazel`, run its spec after layout, and
delete it, as a variant's tests aren't tagged manual:

```starlark
load("//ledare:ledare.bzl", "ledare_variant")
ledare_variant(name = "first_stage", block = "//blocks/inverter", requirements = {"gf180mcuD": {"load": {"unit": "F", "value": 15.8e-15}, "max_delay": {"unit": "s", "value": 112.1e-12}}, "sky130A": {"load": {"unit": "F", "value": 10.9e-15}, "max_delay": {"unit": "s", "value": 76.0e-12}}})
```

and
`bazel test //scratch:first_stage_sky130A_postlayout //scratch:first_stage_gf180mcuD_postlayout`.

`buffer_layout_test` draws the buffer with second stages from 0.35 times the
first's widths on sky130A and 0.6 on gf180mcuD up to 4.4 and 7.8 times, which no
target declares: those draws check the layout generator, and aren't uses of the
inverter.

## Electromigration

The SKY130 activity rate follows the shared comparator period, relaxed from 2 ns
to 3 ns with the user's authorization on November 18, 2026. Sizes, layouts,
loads and physical limits are unchanged. The November 18, 2026, normal run with
the revised rate passed all nine buffer spec expectations and all eight of
`inverter_x3`, before and after layout. Both passed the physical checks with
retained listings, including LVS. The buffer's extracted rising and falling
delays were 188.621 and 229.494 ps against 340 ps, and energy per cycle 443.752
fJ against 648 fJ; `inverter_x3`'s average delay was 121.047 ps against 184.875
ps and energy 369.621 fJ against 648 fJ. Both schematics omit the PDK's
diffusion-length stress; extraction includes it and Ledare's rough estimate of
uncovered diffusion resistance, at most 19 mΩ per terminal in the buffer's four
transistors and 2.9 mΩ in the stage's two. The buffer includes three floating
fill squares reduced through their capacitor network; the stage alone omitted
fill and wiring on m3 and m4, which it then left open to its parent. The
[upgrade report](../../third_party/magic/upgrade-8.3.703.md) records the run.

The SKY130 current ratios, voltage excursions and duration fractions below are
historical measurements at 500 MHz (2 ns), not results at the revised rate.

The buffer's spec declares an activity (`cycling`), its input cycling without
pause at its use's rate into its 100 fF, from a gate, in place of the driver
that no use states: four copies of its first stage, the first taking the bench's
20 ps edges (`driver(dut(), child = part("X1"))` of its bench,
decisions/specs.md, "A logic block's driver is an element of its fixture, ...");
and its second stage's target, `inverter_x3`, the inverter's (`cycling`), into
the same load, from four copies of itself. The rate is the inverter's, as the
buffer's README describes no use: the fastest clock of any block here, the SAR
ADC's comparator's, 200 MHz on gf180mcuD and 333333333.333 Hz (about 333.333
MHz) on sky130A; and so is the lifetime, 125 °C at 0.9 to 1.1 of the supply and
90 °C at 0.9 to 1.083 of it, where SKY130's models of its 1.8 V devices hold,
one chip's for the buffer and its stage, so that the stage states no cooler
temperature than the buffer (`_RATE`, `_LIFETIME` and `_SHARED` in
`BUILD.bazel`).

Sign-off simulates the blocks' extractions since 2026-12
([decisions/signoff.md](../../docs/internal/decisions/signoff.md#the-electromigration-test),
"Sign-off simulates the netlist that a target's spec check simulates after
layout ..."). After layout, the buffer's worst is 0.54 of its limit on
gf180mcuD, its `m4` supply wires' 0.36 mA/µm, and 0.36 on sky130A, the second
stage's `vdd` `m1`, 2.17 mA/µm RMS, each at ff; `inverter_x3`'s 0.52, its
sources' `m1` straps, 0.345 mA/µm, and 0.37, the same `m1` as the buffer's, 2.26
mA/µm RMS. 16 items are over their DC figures in the buffer on gf180mcuD, the
worst the first stage's gates at 3.752 V, and 20 on sky130A, at 2.069 V; in
`inverter_x3` 8, at 3.789 V, and 11, at 2.092 V. Of these the transients' own
figure (below) holds all but the PMOSs' gate-to-body voltages where an n-well is
slow: a well reaches `vdd`'s pin through its own resistance, about 2 kOhm in the
extractions, so each edge of the output kicks it, and it is still a few mV off
`vdd` for 12 % of a period on gf180mcuD and 10 % on sky130A, and 14 and 12 % in
`inverter_x3`, where the figure allows 5 %. Both list them (`vdd: overshoot` and
`a: overshoot`), and `inverter_x3` on sky130A the 0.114 V by which its PMOS's
source is then above the well, past the 0.1 V that SKY130's models cover. `mid`
forward-biases no junction past its figure any more, 0.083 V on sky130A, so the
buffer lists none for it. The rest of this section is of the schematic.

The buffer's electromigration test measures its cell with its stages' cells,
flat, over its activity: its wires and theirs carry what its input's cycling
puts through them, the first stage driving the second's input and the second the
100 fF, at every MOSFET corner with every passive corner and 0.9, 1.0 and 1.1 of
the supply (1.083 on sky130A). Without the PDK's resistors and capacitors, it
draws the same at every passive corner, whose typical one each figure names.
Each figure is of its limit, and each worst at the highest supply. They are
historical, every one of them, the flat layout's worst ratios among them:
measured on the layout as the buffer's Python drew it, before its port to its
stick diagram, whose wires are the lowering's; today's are its electromigration
report's, whose worst its sign-off table renders
(`bazel run //blocks/buffer:buffer_signoff_table`), and its test passes on both
PDKs:

|  | gf180mcuD, 125 °C | sky130A, 90 °C |
| -- | -- | -- |
| Worst | 0.56: the second stage's sources' `m1` straps to `vdd`'s and `vss`'s rails, 0.23 µm, 0.375 mA/µm on average, at ff | 0.43: the second stage's `vdd` `m1`, 0.14 µm, 2.62 mA/µm RMS, at ff |
| The buffer's own wires | 0.54: its `m4` supply wires, 0.28 µm, 0.364 mA/µm, joined at an end, at ff; 0.48 the one `via3` where each lands on a stage's strap, 0.086 mA | 0.12: the `via3` where `vdd` lands, 0.058 mA a cut in one direction, at ss; 0.10 its `m4` wires, `y`'s, 0.33 µm, 1.43 mA/µm RMS |
| The second stage alone (`inverter_x3`'s test, from four copies of itself) | 0.55: the same straps, 0.370 mA/µm, at ff | 0.45: the same `m1`, 2.715 mA/µm RMS, at ff |

So nothing falls short, and `buffer_exceptions.txtpb` lists no electromigration
shortfall. On sky130A its contacts carry at most 0.06 of `licon`'s figure at 90
°C, 0.28 mA, Ledare's rough estimate of it, GF180MCU's COMP contact's at 110 °C
(pdks/sky130A/sky130A_estimates.txtpb). Its first stage, the inverter, states
125 °C in its own use there, at which its own test holds it to Ledare's rough
estimate of SKY130's limits; placed in the buffer, its wires are held at the
buffer's 90 °C (decisions/specs.md, "A child's use runs no cooler than its
parent's, ..."). In the buffer, the second stage's wires carry the most, as
alone, its input driven by the first stage rather than by copies of itself: a
little more on gf180mcuD (0.375 against 0.370 mA/µm) and a little less RMS on
sky130A (2.62 against 2.715 mA/µm). Driven by the 20 ps edges themselves, as
until commit 5e7a6a6ab, the buffer's figures were the same within 0.001 of its
limits, and the stage's alone 0.555 at ss and 0.449 at ff. No layer's worst wire
is the first stage's, and `mid`, between them, carries at most 0.09 of its limit
on gf180mcuD (a `via1`, 0.016 mA) and 0.09 on sky130A (`m2`, RMS). Over the same
activity the voltage test reports 16 items over their figures on gf180mcuD, at
1.1 of the supply alone, and 17 on sky130A, 4 of them at 1.8 V too, the first
stage's gates kicked furthest, to 3.77 V and 2.12 V, the copies' output and the
first stage's own kick back, and the second stage's to 3.73 V and 2.06 V, which
the first stage's output gives it ([inverter](../inverter#electromigration);
proposals/done/signoff.md, step 7). Three nodes put them there on each PDK:
`mid`, between the stages, which puts 8 of the items over their figures on
gf180mcuD and 9 on sky130A; the input `a`, 6 and 4; and the output `y`, 2 and 4;
and two put inverter_x3's 8 and 8 there, its input `a`, 6 and 4, and its output
`y`, 2 and 4. Each is past its figure for at most 2.7 % of the 5 ns period on
gf180mcuD and 3.5 % of the then-2 ns period on sky130A. The buffer and
inverter_x3 each give the logic blocks' own figure for their core devices'
transients in place of the DC figures (`transient_figure` in
`buffer_exceptions.txtpb` and `inverter_x3_exceptions.txtpb`), as the inverter
does ([inverter](../inverter#electromigration)), which every overshoot meets;
the buffer's holds its stages' devices too, flat. It doesn't hold a junction's
forward bias: on sky130A the buffer listed `mid`, which forward-biased the first
stage's PMOS drain junction past 0.1 V on the schematic. On gf180mcuD, `mid`
kicked to 3.73 V forward-biases the first stage's PMOS drain junction by 0.103
V, 0.342 of 0.3 V, Ledare's rough estimate of a junction's forward bias, as the
inverter's does (against the estimate's earlier 0.1 V it met the figure only
within the transient's tolerance, 7.4 mV); inverter_x3's reaches 0.056 V. The
children test checks that each stage's lifetime is the buffer's, as `_SHARED`
and the inverter's requirement files state one chip's; and the buffer's
`rate_test` that the rate of all three is the SAR ADC's comparator clock, which
they copy.

## Sign-off

The buffer and `inverter_x3` were requalified on 2026-12-02, when the inverter's
diagram stopped leaving m3 and m4 open (proposals/done/fill_under_parents.md,
step 3). The buffer's drawn layout is the same, its golden changing only in the
records of its cells; its GDS gained each stage's marks on m3 and m4 in the
stage's fill cell, `inverter_x3`'s GDS its own, and nothing else. Their
extracted netlists changed only in their headers, the GDS's hash, and
`inverter_x3`'s own fill's line, which no longer names m3 and m4; their specs,
run again after layout on both PDKs, met all their expectations, the buffer's
nine and `inverter_x3`'s eight, with the same figures, their qualification and
sign-off tables unchanged but for `inverter_x3`'s Spec line, which no longer
says that its results leave out the fill and wiring over it on m3 and m4.

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/buffer:buffer_signoff_table` prints, and its second stage's,
the inverter's variant, by `inverter_x3_signoff_table`
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)). On
gf180mcuD, the 18 cuts that go without DMF.5's end pads are all its stages', at
`y`'s two vias on each inverter's drains, for the cause that the inverter's
README gives ([End pads](../inverter#end-pads)): the lowering gives every via of
the buffer's own wires its end pads, where 8 of its 26 cuts without them were
the buffer's own when its Python drew them. The redundant cuts' check finds none
of the buffer's own vias with one cut: the single cuts that it accepts are its
stages', which their own diagram states, and `buffer_exceptions.txtpb` lists
them with their counts and reasons.
