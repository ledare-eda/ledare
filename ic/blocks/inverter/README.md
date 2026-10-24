# Inverter

A CMOS inverter: the smallest useful block, and the reference block for checking
that Ledare works on every PDK.

* `inverter.py`: the schematic. A parent joins the input and the output
  at the cell's top edge (`edge=`).
* `inverter_bench.py`: measures the DC transfer curve and the propagation delay.
* `inverter_layout.py`: the layout, the PMOS above the NMOS, placed with
  `Layout.place_rows` and routed from its [routing
  picture](../../ledare/docs/pictures.md), `ROUTING` (see [Layout](#layout)).
* `inverter_spec.py`: output levels, switching threshold and gain over corners,
  temperatures and supply; delay driving 10 fF over corners, and the
  energy that a cycle of the input, a rising and a falling edge, takes
  from the supply; and the cell's area.

## Layout

The gates strap on m1 to one via between the rows, from which the input
steps left on m2 to an m3 column up to the top edge, its pin. The drains
join on an m3 column that goes on up to the top edge as the output's
pin. Each pin reaches only the edge where the schematic says a parent
joins it. Both are at the top so that a parent joins one inverter's
output to the next one's input where their pins overlap, as the buffer
does with `Layout.connect`: from a second stage as wide as the first up
to 4.95 times as wide, on both PDKs ([buffer](../buffer)). `vdd`'s strap
stands between the two pins, which keeps the input's column from running
beside the output's: they couple 0.09 fF on sky130A and 0.05 fF on
gf180mcuD (decisions/blocks.md, "Inverter").

The supplies compose by rails and straps
([decisions/layout_library.md](../../ledare/docs/decisions/layout_library.md),
"Supplies compose by rails and straps"). Each tap's rail goes on to the
cell's left and right edges, to meet the rail of a neighbour that abuts
it there at the same height, and the cell's other shapes keep their
margins from those edges (`Layout.abut("left", "right")`), so that a
parent may abut it there; none does yet. The margins take 0.26 µm of the
cell's width on sky130A and 1.26 µm on gf180mcuD, whose n-well keeps
0.7 µm from each edge, half its spacing. Each supply has a strap, an m3
column from the bottom edge to the top, fed on m2 from its transistor's
source: `vdd`'s on the left, `vss`'s on the right. The straps are the
supplies' pins, not the rails: `connect` joins every pin of a net at one
height, and the rails of two inverters of different sizes, as the
buffer's are, stand at different heights.

The feeds, and the 200 nm between the NMOS row and its tap, are what a
picture can't yet do otherwise: the rails span only the rows, and a
picture lands a strap on a rail only beyond the row's straps to it, not
on the rail taken on to the cell's edge
([proposals/routing_pictures.md](../../ledare/docs/proposals/routing_pictures.md),
gap 2). On sky130A, whose NMOS is 0.84 µm wide, the gap gives the NMOS's
drain's via room below its source's, which feeds `vss`'s strap.

The layout passes DRC and LVS on both PDKs. Its spec, the worst over each
test's conditions, before and after layout:

| | sky130A | sky130A post-layout | gf180mcuD | gf180mcuD post-layout |
|---|---|---|---|---|
| Delay driving 10 fF (at most 100 and 400 ps) | 47.1 ps | 58.1 ps | 64.5 ps | 68.8 ps |
| Energy a cycle (at most 64.8 and 218 fJ) | 42.2 fJ | 47.0 fJ | 170 fJ | 182 fJ |
| Area (at most 30.5 and 38.3 µm²) | 2.52 × 5.54 µm, 14.0 µm² | | 3.42 × 6.52 µm, 22.3 µm² | |

The delay after layout is 23 % (sky130A) and 7 % (gf180mcuD) longer than
in the schematic, which has the transistors' junction capacitance but no
wiring.

## What it costs

A cycle of the input may take twice the load's C V² from the supply,
64.8 fJ on SKY130 and 218 fJ on GF180MCU: the load's, and as much again
for the inverter's own, its drains' capacitance, the current through
both transistors at each edge and its wiring. At the worst corner a
cycle takes 42.2 fJ before layout and 47.0 fJ after on SKY130 (1.30 and
1.45 times the load's C V²), 170 and 182 fJ on GF180MCU (1.56 and 1.67
times). It takes at least the load's C V², with which the supply charges
the load when the input falls; the spec checks that too, so that a
measurement with the wrong sign or window fails.

The factor of 2 is a budget, not a rule of fanout. Were an inverter's
drains to have its input's capacitance, one that drives at least that
much would have no more of its own than its load; but the current
through both transistors and the wiring come on top, and the PDKs'
devices differ. By the charge that the input's source drives in over an
edge, at tt and 27 °C before layout (in scratch code), the input is
3.67 fF on SKY130 and 5.26 fF on GF180MCU, so the inverter drives 2.7
and 1.9 times its input's capacitance; with no load, a cycle takes 0.61
and 0.95 times the input's C V². Swept wider, both widths alike
(`inverter_sweep` with `test_delay` and `test_area`), a cycle at the
worst corner takes, before and after layout:

| Width, of the parameters' | SKY130 fanout | SKY130 energy | GF180MCU fanout | GF180MCU energy |
|---|---|---|---|---|
| 1 | 2.72 | 42.2 / 47.0 fJ | 1.90 | 170 / 182 fJ |
| 1.25 | | | 1.52 | 185 / 197 fJ |
| 1.5 | 1.84 | 46.7 / 53.0 fJ | 1.27 | 198 / 213 fJ |
| 2 | 1.38 | 51.1 / 59.0 fJ | 0.95 | 226 / 243 fJ, fails |
| 2.5 | 1.11 | 55.4 / 64.5 fJ | | |
| 3 | 0.92 | 59.6 / 70.5 fJ, fails after layout | | |

So after layout the limit is reached at about 2.5 times the parameters'
widths on SKY130 and 1.6 times on GF180MCU, at a fanout of about 1.1 and
1.2; an inverter of fanout 1 takes about 2.1 and 2.2 times its load's
C V². The cell stays within the area's limit over the table (28.8 µm²
of 30.5 at three times the widths on SKY130, 34.3 µm² of 38.3 at twice
on GF180MCU). Doubling only the NMOS on GF180MCU passes (187 / 200 fJ,
25.7 µm²): within the area's limit, a variant pays nothing for its area.
The limit is what the rows engine's layout took with a quarter more, so
that this layout leaves 54 % of it unused on SKY130 and 42 % on
GF180MCU.

No use gives the inverter room, so its area may be at most a quarter
more than the cell's when the limit was set: 3.64 × 6.71 µm (24.4 µm²)
on SKY130 and 3.62 × 8.44 µm (30.6 µm²) on GF180MCU. See "Area and
power" in [the blocks' README](../README.md#area-and-power).
