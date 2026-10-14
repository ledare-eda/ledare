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
| Worst decision time | 0.59 ns | 1.34 ns (limit 1.5) | 0.49 ns | none within 1 ns (limit 0.5) |
| 3-sigma offset | 23.6 mV | 20.2 mV | 22.7 mV | 22.5 mV |
| Mean offset | 1.5 mV | 1.2 mV | 1.3 mV | 0.4 mV |

The offset is no higher post-layout, and on gf180mcuD lower: the internal
nodes' larger capacitance lengthens the input pair's integration before the
latch fires, which divides the latch's mismatch by more gain.

### What limits the speed

Decisions take 2.3 times as long post-layout on gf180mcuD, and more on
sky130A, almost all of it because of the wiring on the two outputs: 19.5 fF
each on gf180mcuD and 12.8 fF on sky130A, several times the transistors'
own capacitance. In simulations of the extracted netlist (at sizes tried
while exploring), removing only the outputs' capacitance took decisions at
ss and 125 °C on gf180mcuD from 1.33 to 0.76 ns, and at tt and -40 °C on
sky130A from 668 to 387 ps; removing the internal nodes' or the clock's
saved 5 to 10 %. The outputs' wiring is the drain and gate wires
across the three rows they join (the NMOS latch, the PMOS latch and the
output reset switches) and the vertical wires beside those rows. Each output
also has 100 ohms (gf180mcuD) to 800 ohms (sky130A) to the latch's gates,
much of it the poly by which the matched pairs reach their gates.

So sizes that are larger than the schematic needs pay off: the outputs'
wiring is fixed, and the input pair's capacitance is on the internal nodes.
On gf180mcuD the input pair has six multipliers and the tail is 4 µm wide,
up from four and 3 µm, which took post-layout decisions from 1.40 to
1.34 ns and the offset from 24.9 to 23.6 mV. (Wire resistance alone had
made them 24 % slower, over the limit, with a 2 µm tail.)

On sky130A no sizing tried passes post-layout: of 54 combinations of input
pair, tail and reset switch sizes and two row orders, the best decided in
about 650 ps at ss and -40 °C, against 500 ps; larger tails need wider
reset switches, which load the outputs, or decisions depend on the one
before. Halving the outputs' wiring capacitance in simulation brings that
size to about 515 ps. The sky130A post-layout test is therefore tagged
manual (`known_postlayout_failures` in `BUILD.bazel`), and
`:strongarm_sky130A_gds` fails to build, so the layout can't be used:
meeting the spec needs a denser layout, e.g. with the output reset switches
in the PMOS latch's row, or a slower spec. (The schematic has the
transistors' junction capacitance; on sky130A that alone made decisions 25 %
slower, and the tail was made four times as wide to meet the spec again.)

Post-layout simulation also showed that 0.5 µm wide reset switches did not
fully reset the nodes in half a clock period, so that a decision depended on
the one before; the switches are now 1 µm wide on both PDKs.
