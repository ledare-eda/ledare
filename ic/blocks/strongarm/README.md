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
capacitances agree to about 0.02 fF, so its systematic offset stays near
zero post-layout:

| | gf180mcuD schematic | gf180mcuD post-layout | sky130A schematic | sky130A post-layout |
|---|---|---|---|---|
| Worst decision time | 0.50 ns | 1.26 ns (limit 1.5) | 0.46 ns | none within 1 ns (limit 0.5) |
| 3-sigma offset | 23.3 mV | 19.9 mV | 22.9 mV | 20.4 mV |
| Mean offset | 1.7 mV | 0.1 mV | 1.5 mV | 1.1 mV |

The offset is a little lower post-layout: the internal nodes' larger
capacitance lengthens the input pair's integration before the latch fires,
which divides the latch's mismatch by more gain.

Decisions take about 2.5 times as long post-layout. Most of it is wiring
capacitance on the outputs and internal nodes, about 8 to 10 fF each on
sky130A; the transistors' junction capacitance, which the schematic netlist
leaves out, adds about 25 % on its own. On gf180mcuD the spec still passes;
on sky130A decisions are too slow at every corner, and at ss and sf with a
common mode of half the supply none completes within the evaluation phase.
The sky130A post-layout test is therefore tagged manual
(`known_postlayout_failures` in `BUILD.bazel`), and
`:strongarm_sky130A_gds` fails to build, so the layout can't be used: meeting
the spec needs a denser layout or a redesign for the slower circuit.

Post-layout simulation also showed that 0.5 µm wide reset switches did not
fully reset the nodes in half a clock period, so that a decision depended on
the one before; the switches are now 1 µm wide on both PDKs.
