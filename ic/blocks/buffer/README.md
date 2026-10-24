# Buffer

Two inverters in a chain, the second three times as wide as the first, to
drive larger loads than an inverter. The simplest block built from other
blocks: both inverters are instances of [the inverter block](../inverter),
sized by the buffer's parameters.

* `buffer.proto`: the parameters are the two inverters' own parameters
  (`InverterParameters`), so one parameter file sizes the whole buffer.
* `buffer.py`: the schematic, a drawing that places the two inverters with
  pin lists, `X1([a] y [vdd] [vss])`: the bracketed pins are on the nets of
  their names.
* `buffer_layout.py`: the layout places the inverters' layouts
  (`Layout.instance`), made from the sizes in the buffer's parameters, side
  by side, and joins their pins by net with wires across them
  (`Layout.connect`). Its GDS has three cells: the buffer, with the two
  inverters' cells as references. LVS compares each inverter's cell with
  its subcircuit and then the buffer with them as black boxes. The
  wires land on the inverters' supply straps, and the one between them
  where the first's output pin, from its PMOS's drain up to its top edge,
  overlaps the second's input pin, from its gates up to its top edge
  ([inverter](../inverter#layout)). With the first at its parameters'
  sizes, they overlap for any second inverter that the inverter draws
  (from 0.6 times as wide as the first on gf180mcuD, the narrowest whose
  picture fits, and 0.5 times on sky130A, its least NMOS width) up to
  4.95 times as wide on gf180mcuD and 5.0 times on sky130A; at 5.05 times
  its gates stand above the first's top, and `connect` refuses the pins
  (`buffer_layout_test`).
* `buffer_bench.py`: measures the DC transfer curve and the rising and
  falling delays driving a capacitive load.
* `buffer_spec.py`: output levels, switching threshold and gain over corners,
  temperatures and supply; delays driving 100 fF over corners, and the
  energy that a cycle of the input takes from the supply; and the cell's
  area.
* `requirements/`: what a use requires on each PDK, which the spec reads:
  the 100 fF load and the limits on the delays, the energy and the area
  (`BufferRequirements`), with where each comes from.

| Worst over corners, driving 100 fF | sky130A schematic | sky130A post-layout | gf180mcuD schematic | gf180mcuD post-layout |
|---|---|---|---|---|
| Rising delay | 190 ps | 272 ps (limit 400) | 253 ps | 279 ps (limit 500) |
| Falling delay | 182 ps | 233 ps (limit 400) | 266 ps | 288 ps (limit 500) |
| Energy per cycle of the input | 401 fJ | 425 fJ (limit 648) | 1509 fJ | 1576 fJ (limit 2178) |
| Area (the same after layout) | 58 µm² (limit 135) | | 96 µm² (limit 168) | |

## What it costs

As the inverter's: a cycle of the input may take twice the load's C V²
from the supply, 648 fJ on SKY130 and 2178 fJ on GF180MCU, the load's and
as much again for the buffer's own capacitance (the second inverter's
gates, both inverters' drains), the current through each inverter at
each edge and the wiring. At the worst corner a cycle takes 401 fJ
before layout and 425 fJ after on SKY130, 1.24 and 1.31 times the load's
C V², and 1509 and 1576 fJ on GF180MCU, 1.39 and 1.45 times. It takes at
least the load's C V², which the spec checks too, so that a measurement
with the wrong sign or window fails.

A chain has more capacitance of its own than a gate: were each
inverter's drains to have its input's capacitance, the second
inverter's gates and both inverters' drains would be
C (2/f₂ + 1/(f₁ f₂)) for a load C and stages of fanouts f₁ and f₂,
within C only where each stage has a fanout of at least 1 + √2, about
2.4, if the two are alike. By the charge that an input's source drives
in over an edge, at tt and 27 °C before layout (in scratch code), the
buffer's input is 3.67 fF on SKY130 and 5.26 fF on GF180MCU, and the
second inverter's, driving 100 fF, 10.9 and 15.8 fF. So the first
inverter has a fanout of 3.0, and the second 9.2 on SKY130 and 6.3 on
GF180MCU, and by that sum the buffer's own capacitance is about 0.25 and
0.37 of its load's.

No use gives the buffer room, so its area may be at most a quarter more
than the cell's when the limit was set: 8.55 × 12.59 µm (108 µm²) on
SKY130 and 8.64 × 15.46 µm (134 µm²) on GF180MCU.
