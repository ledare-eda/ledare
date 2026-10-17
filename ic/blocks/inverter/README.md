# Inverter

A CMOS inverter: the smallest useful block, and the reference block for checking
that Ledare works on every PDK.

* `inverter.py`: the schematic.
* `inverter_bench.py`: measures the DC transfer curve and the propagation delay.
* `inverter_layout.py`: the layout, the PMOS above the NMOS; the first block
  with a layout, checked by DRC and LVS on both PDKs. Post-layout, the delay
  driving 10 fF at the slow corner is 29 % (SKY130) and 10 % (GF180MCU)
  longer than in the schematic, which has the transistors' junction
  capacitance but no wiring; the wiring's resistance accounts for 14 and
  0.5 points of that.
* `inverter_spec.py`: output levels, switching threshold and gain over corners,
  temperatures and supply; delay driving 10 fF over corners, and the
  energy that a cycle of the input, a rising and a falling edge, takes
  from the supply; and the cell's area.

## What it costs

A cycle of the input may take twice the load's C V² from the supply,
64.8 fJ on SKY130 and 218 fJ on GF180MCU: the load's, and as much again
for the inverter's own, its drains' capacitance, the current through
both transistors at each edge and its wiring. At the worst corner a
cycle takes 42.2 fJ before layout and 49.3 fJ after on SKY130 (1.30 and
1.52 times the load's C V²), 170 and 188 fJ on GF180MCU (1.56 and 1.72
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
| 1 | 2.72 | 42.2 / 49.3 fJ | 1.90 | 170 / 188 fJ |
| 1.25 | | | 1.52 | 185 / 203 fJ |
| 1.5 | 1.84 | 46.7 / 55.3 fJ | 1.27 | 198 / 219 fJ, fails after layout |
| 2 | 1.38 | 51.1 / 61.4 fJ | 0.95 | 226 / 250 fJ, fails |
| 2.5 | 1.11 | 55.4 / 67.0 fJ, fails after layout | | |
| 3 | 0.92 | 59.6 / 72.9 fJ, fails after layout | | |

So after layout the limit is reached at about 2.3 times the parameters'
widths on SKY130 and 1.5 times on GF180MCU, at a fanout of about 1.2 and
1.3; an inverter of fanout 1 takes about 2.1 and 2.2 times its load's
C V². (From twice the widths, the cell outgrows the area's limit too.)
Doubling only the NMOS on GF180MCU passes (187 / 206 fJ, 34.2 µm²):
within the quarter of room that the area's limit has, a variant pays
nothing for its area.

No use gives the inverter room, so its area may be at most a quarter
more than the cell's when the limit was set: 3.64 × 6.71 µm (24.4 µm²)
on SKY130 and 3.62 × 8.44 µm (30.6 µm²) on GF180MCU. See "Area and
power" in [the blocks' README](../README.md#area-and-power).
