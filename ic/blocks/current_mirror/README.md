# Current mirror

A simple NMOS current mirror: a diode-connected input transistor and an output
transistor `ratio` times as large.

* `current_mirror.py`: the schematic.
* `current_mirror_bench.py`: measures the output current for a given input
  current and output voltage.
* `current_mirror_layout.py`: the layout, one row above a substrate tap, with
  the output transistor's fingers split in two around the input
  transistor's (`M2 M1 M2`), so that both have their centre in the middle
  of the row and a gradient along it changes both alike.
* `current_mirror_spec.py`: the current ratio over corners, temperatures and
  input currents, with the output at half the supply; and the 3-sigma spread of
  the ratio from device mismatch, over 40 Monte Carlo samples.

## Post-layout

The layout passes DRC and LVS on both PDKs, and its spec before and after
layout (the worst case over each test's conditions):

| | sky130A | sky130A post-layout | gf180mcuD | gf180mcuD post-layout |
|---|---|---|---|---|
| Current ratio (target 2) | 2.060 | 2.059 | 2.081 | 2.081 |
| 3-sigma ratio spread | 11.7 % | 10.0 % | 8.7 % | 9.7 % |

The spread differs after layout although the wiring hardly changes the
currents: extraction gives every finger a device of its own, which draw
other random values than the schematic's devices with multipliers (whose
mismatch the PDK scales by the multiplier), and a standard deviation from
40 samples is only known to about 11 %.
