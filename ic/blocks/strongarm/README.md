# StrongARM comparator

A clocked StrongARM latch comparator: an NMOS input pair over a clocked tail,
a cross-coupled latch, and PMOS switches that reset the outputs and internal
nodes while the clock is low. `outp` ends high when `inp` is above `inn`.

* `strongarm.py`: the schematic. The latch's cross-coupled gates are drawn
  with net labels rather than crossing wires.
* `strongarm_bench.py`: runs sequences of clock cycles with given input
  differences in one transient simulation, and finds the input-referred
  offset by stepping the input difference.
* `strongarm_layout.py`: the layout, a picture of rows whose two halves are
  mirror images (`M1 | M2`, ...), so that the two sides' nets get the same
  parasitics.
* `strongarm_spec.py`: correct decisions for ±5 mV inputs, decision time and
  reset level over corners, temperatures and common-mode levels; the 3-sigma
  offset from mismatch over 30 Monte Carlo samples.

## Post-layout

The layout passes DRC and LVS on both PDKs. Its two halves are mirror
images, except where the outputs cross over to the other side's latch
gates (once, above the rows), so its systematic offset stays small: on
gf180mcuD, measured without mismatch, 0 at a common mode of half the
supply and 2 mV at 0.8 of it. The bench steps the input by about 2 mV (120
mV over 60 cycles), so these are known to about ±1 mV.

| | gf180mcuD schematic | gf180mcuD post-layout | sky130A schematic | sky130A post-layout |
|---|---|---|---|---|
| Worst decision time | 0.53 ns | 0.75 ns (limit 1.5) | 0.45 ns | none within 1 ns (limit 0.5) |
| 3-sigma offset | 25.2 mV | 23.6 mV | 24.1 mV | 26.1 mV |
| Mean offset | 1.7 mV | 0.9 mV | 1.3 mV | 2.3 mV |

On sky130A, 12 of the spec's 20 conditions decide in more than 500 ps
post-layout (0.61 ns at tt and -40 °C), and at ss and -40 °C with a common
mode of half the supply no decision completes within the 1 ns evaluation
phase. The sky130A post-layout test is therefore tagged manual
(`known_postlayout_failures` in `BUILD.bazel`), and `:strongarm_sky130A_gds`
fails to build, so the layout can't be used: meeting the spec needs other
sizes, a denser layout, or a slower spec.

The sizes were chosen with the earlier, glayout-based layout, whose wiring
loaded the outputs much more (decisions on gf180mcuD took 0.93 ns
post-layout); with this layout they are worth sweeping again, for a lower
offset on gf180mcuD and to look for sizes that pass on sky130A.
