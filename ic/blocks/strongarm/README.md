# StrongARM comparator

A clocked StrongARM latch comparator: an NMOS input pair over a clocked tail,
a cross-coupled latch, and PMOS switches that reset the outputs and internal
nodes while the clock is low. `outp` ends high when `inp` is above `inn`.

* `strongarm.py`: the schematic. The latch's cross-coupled gates are drawn
  with net labels rather than crossing wires.
* `strongarm_bench.py`: runs sequences of clock cycles with given input
  differences in one transient simulation, and finds the input-referred
  offset by stepping the input difference.
* `strongarm_layout.py`: the layout. Each matched pair is interdigitated in a
  row of its own (`Layout.pair`); the left side's nets run in vertical wires
  to the left of the rows and the right side's in mirror image to the right
  (`Layout.wires`).
* `strongarm_spec.py`: correct decisions for ±5 mV inputs, decision time and
  reset level over corners, temperatures and common-mode levels; the 3-sigma
  offset from mismatch over 30 Monte Carlo samples.

## Post-layout

The layout passes DRC and LVS on both PDKs. Its two sides' extracted
capacitances agree to about 0.02 fF, and their wire resistances closely, so
its systematic offset stays small post-layout: 0.7 mV on gf180mcuD, measured
without mismatch (the mean over 30 Monte Carlo samples below varies by
about 1 mV, and the bench steps the input in 2 mV steps).

| | gf180mcuD schematic | gf180mcuD post-layout | sky130A schematic | sky130A post-layout |
|---|---|---|---|---|
| Worst decision time | 0.63 ns | 1.40 ns (limit 1.5) | 0.49 ns | none within 1 ns (limit 0.5) |
| 3-sigma offset | 24.9 mV | 19.2 mV | 22.7 mV | 22.5 mV |
| Mean offset | 1.8 mV | 3.3 mV | 1.3 mV | 0.4 mV |

The offset is no higher post-layout, and on gf180mcuD lower: the internal
nodes' larger capacitance lengthens the input pair's integration before the
latch fires, which divides the latch's mismatch by more gain.

Decisions take up to 2.2 times as long post-layout on gf180mcuD, and more
on sky130A. The wiring adds about 8 to 10 fF to each output and internal
node on sky130A, and resistance: 100 ohms (gf180mcuD) to 800 ohms (sky130A)
between an output and the latch's gates, much of it the poly by which the
matched pairs reach their gates. Wire resistance alone made gf180mcuD's
decisions at ss and 125 °C 24 % slower, over the limit, so its tail is now
3 µm wide in two fingers. (The schematic has the transistors' junction
capacitance; on sky130A that alone made decisions 25 % slower, and the tail
was made four times as wide to meet the spec again.) On gf180mcuD the spec
still passes;
on sky130A decisions are too slow at most corners, and at ss and sf, -40 °C
and a common mode of half the supply none completes within the evaluation
phase.
The sky130A post-layout test is therefore tagged manual
(`known_postlayout_failures` in `BUILD.bazel`), and
`:strongarm_sky130A_gds` fails to build, so the layout can't be used: meeting
the spec needs a denser layout or a redesign for the slower circuit.

Post-layout simulation also showed that 0.5 µm wide reset switches did not
fully reset the nodes in half a clock period, so that a decision depended on
the one before; the switches are now 1 µm wide on both PDKs.
