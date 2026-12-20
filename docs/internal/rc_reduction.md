<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# RC reduction experiments

Can a sizing run use the candidate's own extraction, keep the effects of its
wiring, and finish substantially sooner? The reference for each comparison is
the full extraction of **the same layout** at the same operating point. A
smaller netlist is useful only if it saves simulation time and preserves the
design decisions the measurement supports.

These experiments run separately from block simulation and sign-off. They add no
circuit form or user setting. The layout, extraction, LVS evidence and planned
simulations stay intact.

## 2026-12-20 — Shorting small wire resistances

The [reducer](../../ledare/circuit/reduction/reduction.rs) takes a flat module's
typed cards and port names. The identity control retains the original cards
exactly. Both experiments visit resistors from smallest to largest, breaking
ties by the ordered pair of node names, and never join two distinct ports.

- **Threshold** accepts each join up to 10 Ω. A chain of 4 Ω resistors can
  disappear however long it is.
- **Bounded** accepts a join if the two groups' existing trees plus the joining
  resistor total at most 10 Ω. Thus any two nodes in a group have a path of at
  most 10 Ω between them. Chords cost nothing. On a branched net this can spend
  the budget on branches that no single path traverses.

The 10 Ω value lets us compare the two rules at a common scale. Neither rule
bounds the change in resistance along a path through multiple groups, or the
error in a measurement. Both can move device terminals. A port keeps its name
and other groups take their first name in lexical order. The reducer returns
this mapping alongside the cards. It retains all PDK devices and their
parameters, drops parasitics within groups and sums parallel capacitances
between groups, including coupling. It leaves parallel resistors between groups
separate.

### How much of the network disappears?

Run the [census](../../framework_tests/private/reduction/BUILD.bazel) from the
repository root.

```sh
timeout -k 60 -s INT 3600 bazel run //framework_tests/private/reduction:census
```

All 30 runs on the five blocks and two PDKs passed the structural checks,
including device preservation, port names, resistive connectivity, total
capacitance per pair of groups and repeatability. The table counts distinct
nodes, including ports. The last column counts how many distinct nodes at ports
or device terminals disappear under the threshold rule.

| Block | PDK | Original | Threshold | Bounded | Terminal nodes lost |
| -- | -- | -: | -: | -: | -: |
| cdac | gf180mcuD | 96 | 30 | 41 | 42 |
| cdac | sky130A | 96 | 18 | 34 | 54 |
| inverter | gf180mcuD | 12 | 9 | 10 | 3 |
| inverter | sky130A | 12 | 12 | 12 | 0 |
| ota | gf180mcuD | 84 | 50 | 63 | 20 |
| ota | sky130A | 111 | 83 | 92 | 1 |
| power_switch | gf180mcuD | 176 | 98 | 147 | 53 |
| power_switch | sky130A | 729 | 530 | 559 | 0 |
| strongarm | gf180mcuD | 112 | 71 | 89 | 23 |
| strongarm | sky130A | 127 | 107 | 107 | 4 |

For the sky130A power switch, all 199 removed nodes are internal to the wiring.
For the sky130A CDAC, 54 of 78 are at device terminals. The array starts with 72
of 96 nodes at ports or device terminals. A method that keeps every terminal
distinct can remove at most 24 nodes. The largest minimum spanning tree of any
group under threshold on the power switch is 141 Ω. This is the sum of tree
edges. It tells us neither the worst path resistance nor the switch's
on-resistance error.

### Do the comparator decisions change?

Run the
[transient comparison](../../framework_tests/private/reduction/transient/transient_test.rs)
explicitly. It is a manual experiment. Its success means that the comparisons
ran, with no acceptance criterion on timing or accuracy.

```sh
timeout -k 60 -s INT 1200 bazel test --test_output=all \
    //framework_tests/private/reduction/transient:transient_test
```

For each PDK the test takes one StrongARM decision transient from the
post-layout plan at TT, −40 °C and half-supply common mode. It changes only a
copy of the DUT cards for each policy. This fixture observes testbench nodes.
Using a fixture with internal probes or placed child pin readings would require
handling their node references too.

The four evaluations alternate the sign of a 5 mV differential input. Delay runs
from the rising clock midpoint to the first half-supply separation of the two
outputs, interpolated on the solver's time grid. Compare each evaluation with
the same evaluation on the full extraction.

All candidates gave the same four output signs (+, −, +, −). The last two
columns give the largest absolute delay difference over the four evaluations.
The second pass quarters the planned maximum step (12.5 ps on gf180mcuD and 7.5
ps on sky130A) for **both** the reference and the candidate.

| PDK | Rule | Cards before → after | Planned | Quarter step |
| -- | -- | -: | -: | -: |
| gf180mcuD | Threshold | 317 → 228 | 1.135 ps | 1.136 ps |
| gf180mcuD | Bounded | 317 → 271 | 3.177 ps | 3.174 ps |
| sky130A | Either | 423 → 363 | 2.429 ps | 2.400 ps |

On gf180mcuD the bounded rule retains more of the wiring yet gives the larger
error. Its signed errors on the finer grid are −3.174, +1.432, −3.104 and +1.432
ps. Threshold makes all four decisions about 1.1 ps earlier. Changing the step
moves the error on any one evaluation by less than 0.05 ps. The polarity
dependence warrants measuring offset and checking whether the two sides were
simplified consistently. A delay difference alone does not establish an offset.

For a timing check, add `--runs_per_test=3 --local_test_jobs=1` to the command
above. In three warm repeats, median compile and solve times at the planned step
were 148, 129 and 129 ms on gf180mcuD and 1287, 1283 and 1324 ms on sky130A
(identity, threshold, bounded). These include file I/O and solver startup and
exclude reduction and waveform analysis. The order was fixed and timings varied
substantially. These short runs do not establish a speedup.

### What to measure next

- For a switched capacitor array, check driving-point resistance and settling as
  well as gain. A short can leave the low-frequency charge ratios nearly
  unchanged while removing the delay.
- For a comparator, compare opposite drives and find the decision boundary.
  Check whether using the schematic's symmetry information reduces the error
  without erasing real layout asymmetry.
- Include longer transients, reduction time and multiple sizes of the same
  design before choosing a rule. Track changes in pass or fail, including points
  near a spec limit.

## 2026-12-20 — Fitting an array at its ports

On a CDAC most of the charge sits on physical devices. Even a perfect reduction
of just the wiring would keep every MIM device. For the special case of a linear
array, try replacing the **entire** array with a passive
[port model](../../ledare/circuit/reduction/ports.rs). Each external port drives
one internal plate through a resistor. Capacitors join pairs of plates and
connect each plate to a common reference.

The [AC experiment](../../framework_tests/private/reduction/array/array_test.rs)
uses the CDAC's weighing fixture. It drives each non-reference port with 1 V in
turn, holding the others at AC ground. The currents into the DUT give one column
of its admittance matrix Y per drive.

```sh
timeout -k 60 -s INT 1200 bazel test --test_output=all \
    //framework_tests/private/reduction/array:array_test
```

### Fitting the resistors

At 1 MHz, take the capacitance matrix K from the extraction with the wire
resistances shorted, dividing the imaginary part of Y by angular frequency. The
negative of each off-diagonal entry gives a mutual capacitance. Each row sum
gives the shunt to the reference.

On the full extraction, measure the real part of `1 / Yii` at each driven port
i. It would be a mistake to put this resistance directly in series with i. Some
of the current flows through the series resistors of the other plates.

For a diagonal matrix R of series resistors and complex frequency s, the port
currents satisfy `I = s K (V − R I)`. Expanding at low frequency gives
`Y = s K − s² K R K + O(s³)`. The leading real term of `1 / Yii` is therefore
the sum over j of `(Kij / Kii)² Rjj`. This is a small linear system for the
series resistors. A single capacitor between two ports with no shunts determines
only the sum of their resistances. The fitter refuses an undetermined split,
negative resistance or a nonzero resistor below the 1 mΩ deck limit. The
reference has no series resistor. Losses in a shared return can therefore appear
in several fitted branches or prevent a passive fit.

The fitter treats a mutual or shunt as zero when its magnitude is at most 10⁻¹²
times the plate's total capacitance. For mutuals use the smaller plate. The
fitter rebuilds the diagonal from the surviving capacitors so a residual shunt
cannot hide an undetermined split. For a series resistance below the deck limit
it allows roundoff up to 10⁻¹² times that port's measured driving resistance.

### Measuring small losses

For a simple series RC driven with 1 V, the in-phase voltage drop across R is
approximately `(ωRC)²` volts at low frequency. Subtracting nearly equal voltages
can lose most of the significant digits in the in-phase current. Even small
device leakage can also distort the apparent resistance. The gf180mcuD array
draws an in-phase current even with the wires shorted.

Check the full extraction at several frequencies. For the sky130A dummy plate,
the real part of `1 / Yii` is 7.069 Ω at 1 MHz, 7.0153 Ω at 10 MHz and 7.0147 Ω
at 100 MHz. The change from 1 to 10 MHz alone exceeds the 1 MHz fitting error
below by two orders of magnitude. Retain the original 1 MHz fit for this
comparison. A future fit could measure resistance in a more stable frequency
range independently of the capacitance measurement.

### What the fit preserves

The two five-bit arrays each go from 264 cards to 35 (seven resistors, seven
shunts and 21 mutual capacitors). Compare all entries of Y at the fitting
frequency and three frequencies left out of the fit. For a drive at j, normalize
each absolute complex current error by the magnitude of the full extraction's
input current at j. The table gives the maximum over all ports and drives.
Resistance error is the largest absolute change in the real part of the
driving-point impedance.

| PDK | Frequency | Max current error | Max resistance error |
| -- | -: | -: | -: |
| gf180mcuD | 1 MHz | 0.00104% | 0.000071 Ω |
| gf180mcuD | 10 MHz | 0.0104% | 0.00028 Ω |
| gf180mcuD | 100 MHz | 0.104% | 0.00036 Ω |
| gf180mcuD | 1 GHz | 1.04% | 0.0081 Ω |
| sky130A | 1 MHz | 0.000094% | 0.00030 Ω |
| sky130A | 10 MHz | 0.00094% | 0.053 Ω |
| sky130A | 100 MHz | 0.0094% | 0.054 Ω |
| sky130A | 1 GHz | 0.094% | 0.054 Ω |

Even at 1 GHz the change in gain is under one part per million in absolute terms
on both arrays. Gain alone would miss the larger errors in individual currents.
The fit targets driving-point losses and leaves the off-diagonal losses and
higher moments unconstrained.

This experiment neglects leakage and uses a single operating point. The model
loses voltage dependence, device identity, mismatch and access to internal
nodes. The test removes the physical device annotations from its private copy.
Neither the fit nor the comparison establishes that the model works for another
array, corner or input bandwidth. For runtime, count the AC solves needed to fit
the array once as well as the transients that reuse it.

## 2026-12-20 — Fitting the wiring around the devices

The [wiring experiment](../../ledare/circuit/reduction/wiring.rs) keeps every
extracted transistor, capacitor cell, resistor cell and diode, in device order
and with its original parameters. The device names still identify the same
fingers and units for stress and mismatch. Only the ideal wire elements and the
device connections **within each net** can change. This allows the same
reduction to serve different stimuli and corners. Whether it is accurate enough
in each case needs measurement.

### What the fit means

Use one resistor-connected component at a time. Find its unique schematic name
by an exact match, then follow resistors. This preserves even internal schematic
names such as `M1.d` that a deck can capture. Use that node as a local zero for
the solve. It remains a live node in the finished circuit.

- **Terminals** keeps every node used by a device or placed pin distinct. It can
  remove intermediate wire nodes. The resulting resistor network reproduces DC
  voltage drops between retained contacts for arbitrary contact currents, to
  solve precision.
- **Mean** groups terminals of fingers of the same schematic MOSFET on the same
  net. Gate, body and channel ends are different roles. The extraction can
  reverse source and drain, so use the net to distinguish the channel ends.
  Count both contacts at a shared diffusion. Leave other devices, ambiguous
  contacts and observed nodes separate.
- **Bands** first solves for Mean's voltages. Each group with at least six nodes
  may split into up to four equal-width bands by its own voltage drop. Solve
  again for the smaller groups. If this gives no usable resistor network, try
  Mean.
- **Ladder** uses Bands on nets with several groups. For one group it instead
  orders the contacts by voltage drop and builds up to four taps. Try fewer
  bands if the split saves too few nodes or needs a resistor below 1 mΩ. The
  last attempt has one tap at the mean. At 1 A total,
  a segment carries the fraction of contacts at its tap and beyond. Divide the
  difference in mean voltage between successive taps by this current. This
  reproduces the mean of each band under the original excitation, even when the
  groups formed by splitting would have required a negative resistor.

For Mean and Bands, inject one ampere per group in turn, split evenly over
**contacts**. Let Q have these current vectors as columns, G be the grounded
conductance matrix and U solve `G U = Q`. Then `Z = Qᵀ U` maps group currents to
the contact-weighted mean voltages of the groups. Realize `Y = inverse(Z)` with
a conductance `−Yij` between groups and each row's sum to the reference.
Reconnect each contact to its group. The
[solver](../../ledare/circuit/reduction/wiring/solve.rs) eliminates one star at
a time, starting with the least connected interior node. The same factor serves
all the current drives on that net.

Positive definiteness alone does not ensure ordinary resistors can realize Y.
Refuse a negative conductance beyond roundoff, a resistance below 1 mΩ or an
ill-conditioned solve. Check the original current balances to 10⁻⁸ A under each
1 A injection and check that multiplying the realized admittance by Z gives the
identity to 10⁻⁹ per entry. These are numerical checks. Nonuniform currents, the
devices' response to individual voltages, and the frequency dependence of the
wiring can all change the simulation.

For a capacitor endpoint use its row of `U Y` to interpolate the original node
voltage from the group voltages. Give the reference the remaining share. A node
can be outside the range of the group means. Discard negative shares and
fractions below 10⁻⁶ and renormalize for this distribution only. On a ladder,
interpolate between taps and clamp at the last tap.

For a capacitor between **distinct schematic nets**, distribute both ends by
the product of their shares. Combining parallel contributions preserves the
total coupling between the two nets. Within a net, first subtract the weight
vectors. Emit a capacitor of value `C × di × (−dj)` for each positive and
negative pair in the difference d. Two points that always move together give
zero. With just two taps, the equivalent is exactly C times the squared
difference of the shares at either tap. A projection onto more taps can
require negative capacitors. Omitting these can overestimate energy. None of
these rules guarantees agreement on fast edges.

Limit a fit to 24 groups and elimination to stars of degree at most 48. Require
more than 10% fewer nodes on the net and no increase in its resistor count.
Leave a refused net's resistor network intact. Its capacitors to other nets can
still change at their other ends. Discard the whole candidate if card count
fails to fall. These are experimental limits on work and fill, distinct from
electrical accuracy checks.

### Using the schematic's intents

**Guarded** is the 10 Ω bounded contraction with one extra rule. Where a group
asks for `WIRING_DROP_MATCH`, keep the full resistor network of each net shared
by two or more members' non-body transistor terminals, resistor ends or
capacitor plates.
**Matched** is Ladder with the same rule. Walk into placed modules. The
[stage adapter](../../framework_tests/private/reduction/experiment.rs) supplies
the schematic and the correspondence of extracted fingers to their devices. All
methods here keep the schematic names and the nodes used in each placed pin's
weighted readings. The comparisons use testbench observations. The adapter
refuses simulations with internal measurements or terminal breaks.

In the gf180mcuD StrongARM, the matched inputs share `tail`. The two sides of
that net are indistinguishable by a list of net pairs exchanged under
reflection. Two joins of 0.412258 Ω and two of three tied joins of 3.9015 Ω fit
in a 10 Ω tree. The name tie-break shorts a contact on one side only. For an
equal half ampere split among each side's six inputs, the missing drop in the
difference of the mean source voltages per ampere is
`3.9015 × (1/6) × (2/6) = 0.21675 Ω`. This is a linear wiring diagnostic.
Measure the input-referred effect on the actual clocked circuit below.

### Survey of the first post-layout fixtures

The [survey](../../framework_tests/private/reduction/survey/BUILD.bazel) uses a
fixed list of 61 block, variant and process combinations. These include related
layouts. It reconstructs the components from each result, checks device order,
parameters and terminal nets, schematic names and pin nodes, card names,
resistance and capacitance values, and total coupling between distinct
components. All checks passed. The coupling check excludes 232 of 18,207
original capacitor cards whose ends were on the same component.

| Method | Nodes | Cards | Smaller specimens | Median card saving per specimen |
| -- | -: | -: | -: | -: |
| Full | 16,642 | 59,528 | — | — |
| Bounded | 12,730 | 50,475 | 53 | 14.51% |
| Guarded | 13,895 | 53,243 | 47 | 8.51% |
| Terminals | 16,497 | 59,154 | 11 | 0% |
| Mean | 6,154 | 24,404 | 45 | 25.55% |
| Bands | 6,096 | 25,985 | 45 | 23.66% |
| Ladder | 6,147 | 26,009 | 45 | 23.03% |
| Matched | 7,299 | 29,617 | 42 | 5.90% |

Three sky130A layouts, the buck stage and the two fully differential OTAs,
account for 31,693 input cards. Large cases dominate the totals. A high overall
reduction says little about a typical small block.

### Comparator decision boundary

The
[boundary test](../../framework_tests/private/reduction/boundary/boundary_test.rs)
uses the StrongARM's actual post-layout clock, bias and load. Scan the
differential input from −2 to +2 mV, first in 400 µV steps. Precede each test by
a +10 mV decision and repeat it after −10 mV. Require both conditioning cycles
to resolve correctly. Pack the sequence into one run. Earlier cycles can still
affect reset. Refine both edges of each bracket to 50 and then 6.25 µV on a
common grid for every method, history and maximum step. The bracket runs from
the last negative decision to the first positive one. An output separation below
half the supply at the end of the evaluation window counts as undecided.

Use TT at 27 °C and 0.5 VDD common mode and SS at −40 °C and 0.8 VDD. Repeat
with a quarter of the planned maximum step. Below are the largest absolute
shifts in **bracket midpoint**, in µV, across both histories and step bounds. A
midpoint can hide a change of width. The test also checks each edge of Ladder
and Matched within two final grid steps of Full.

| Process and point | Threshold | Bounded | Guarded | Ladder | Matched |
| -- | -: | -: | -: | -: | -: |
| gf180mcuD TT | 0 | 143.75 | 0 | 0 | 0 |
| gf180mcuD SS | 12.5 | 275 | 6.25 | 0 | 0 |
| sky130A TT | 6.25 | 6.25 | 6.25 | 0 | 0 |
| sky130A SS | 31.25 | 31.25 | 34.375 | 3.125 | 3.125 |

For gf180mcuD SS at the planned step, Full gave [475, 481.25] µV and Bounded
gave [200, 206.25] µV. The guarded version recovered the full bracket. On
sky130A SS, Full gave [125, 250] µV after the positive history and [131.25, 250]
µV after the negative one. Both fitted models moved only the latter upper edge
by one grid step, at the planned maximum step only. A broad undecided interval
here limits the interpretation. Keeping all the shared wiring helped one
shorting heuristic on one process. It did not consistently improve the fit.

### Power switch under load

The [switch test](../../framework_tests/private/reduction/switch/switch_test.rs)
uses three planned DC points (TT 27 °C at nominal supply, SS 125 °C and FS −40
°C at 0.9 nominal), and three planned sleep cycles at nominal supply (SS 125 °C,
FS −40 °C and FS 125 °C). Increase just the load at the worst DC point on each
process by 10, 15, 20 and 25% to cross the 1% supply-drop limit. These eight
extra calls are stress tests outside the spec.

Compare the on-state drop relative to Full at the same load, energy from the
integral of gate current over the sleep pulse times supply, and wake time from
the start of the falling edge to the domain's first rising half-supply crossing.
Each column gives the maximum absolute discrepancy over both processes and all
relevant calls at the planned step.

| Method | Drop | False passes out of 8 | Gate energy | Wake time |
| -- | -: | -: | -: | -: |
| Threshold | 15.21% | 4 | 0.0785% | 4.094 ps |
| Bounded | 15.21% | 4 | 0.0494% | 1.797 ps |
| Short all wires | 32.02% | 4 | 0.166% | 11.25 ps |
| Terminals | 0% | 0 | 0% | 0 ps |
| Mean | 0.0342% | 0 | 0.0455% | 0.244 ps |
| Bands | 0.0313% | 0 | 0.0098% | 0.273 ps |
| Ladder | 0.0302% | 0 | 0.0151% | 0.317 ps |

At 1.15 times the load on sky130A, Full predicts 16.214 mV against a 16.2 mV
limit, Bounded 14.448 mV and Ladder 16.216 mV. Bounded shortens the network
without joining any of that switch's device or port nodes to one another.
Keeping those terminals distinct alone did not protect the drop. Terminals left
both circuits unchanged. Ladder took gf180mcuD from 444 cards to 77 and sky130A
from 2,566 to 143.

Wake time and energy miss some differences during the edge. For the maximum
waveform discrepancy compare the two piecewise linear traces on the union of
their time grids. On gf180mcuD, Ladder differs by up to 30.0 mV at the planned
maximum step of 20 ps and 27.3 mV at 5 ps, even though the crossing shifts by
less than 0.32 ps. Use the full extraction where such instantaneous voltages
matter.

### Reproducing the wiring experiments

Run the checks explicitly. The survey builds all the plans but runs no solver.
The manual clocked test can take several minutes.

```sh
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    //framework_tests/private/reduction/survey:survey_test \
    //framework_tests/private/reduction/boundary:boundary_test \
    //framework_tests/private/reduction/switch:switch_test
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    --test_arg=--refine=4 --test_arg=--method=ladder \
    //framework_tests/private/reduction/switch:switch_test
```

Each test accepts one or more `--test_arg=--method=...` selectors in lower case
alongside its automatic Full reference. The two solver tests can take
`--test_arg=--only-pdk=gf180mcuD` or `--test_arg=--only-pdk=sky130A`. Keep the
same method list for exact comparisons of a packed scan. Adding a candidate can
change the grid and thus the preceding inputs of every method.
