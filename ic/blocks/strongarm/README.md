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
  parasitics; the symmetry tests (`:strongarm_<pdk>_symmetry`) check that
  they do.
* `strongarm_spec.py`: correct decisions for ±5 mV inputs, decision time and
  reset level over corners, temperatures and common-mode levels; the 3-sigma
  offset from mismatch over 30 Monte Carlo samples.

## Post-layout

The layout passes DRC and LVS on both PDKs. Its two halves are mirror
images, except where the outputs cross over to the other side's latch
gates, above the rows. They cross there on four `m2` tracks, each on a
track of its own where it crosses the axis, so that the two outputs have
the same parasitics too: their capacitances differ by at most half the
symmetry test's tolerance (0.01 fF plus 1 %). Its systematic offset is
small: measured without mismatch, 0 at common modes of half the supply and
0.8 of it, on both PDKs. The bench steps the input by about 2 mV (120 mV
over 60 cycles), so these are known to about ±1 mV.

| | gf180mcuD schematic | gf180mcuD post-layout | sky130A schematic | sky130A post-layout |
|---|---|---|---|---|
| Worst decision time | 0.53 ns | 0.76 ns (limit 1.5) | 0.45 ns | 0.89 ns (limit 0.5) |
| 3-sigma offset | 25.2 mV | 24.1 mV | 24.1 mV | 25.6 mV |
| Mean offset | 1.7 mV | 0.1 mV | 1.3 mV | 1.9 mV |

Crossing on four tracks rather than on two adds 1.0 fF (gf180mcuD) and
0.7 fF (sky130A) to each output's wiring, almost all of it between them,
which makes decisions 7 to 10 % (gf180mcuD) and 4 to 7 % (sky130A) slower;
on two tracks, the outputs' capacitances to vdd and to vss differed by up
to 16 %, and the worst decision on gf180mcuD took 0.75 ns. Each output
has one pin, on one side of the axis (see "A net that crosses the axis has
one pin" in [decisions.md](../../ledare/docs/decisions.md)): with a pin
on each side, each output's wiring had 6.4 fF rather than 5.3 fF
(gf180mcuD) and 8.0 fF rather than 6.6 fF (sky130A), and the worst
decision took 0.82 ns on gf180mcuD; on sky130A, 14 of the 20 conditions
took more than 500 ps, and at ss and -40 °C none decided within 1 ns.

On sky130A, 9 of the spec's 20 conditions decide in more than 500 ps
post-layout (0.58 ns at tt and -40 °C, and 0.89 ns at ss and -40 °C), all
within the 1 ns evaluation phase. The sky130A post-layout test is
therefore tagged manual (`known_postlayout_failures` in `BUILD.bazel`), and
`:strongarm_sky130A_gds` fails to build, so the layout can't be used:
meeting the spec needs other sizes, a denser layout, or a slower spec.

The sizes were chosen with the earlier, glayout-based layout, whose wiring
loaded the outputs much more (decisions on gf180mcuD took 0.93 ns
post-layout); with this layout they are worth sweeping again, for a lower
offset on gf180mcuD and to look for sizes that pass on sky130A.
