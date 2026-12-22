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
  last attempt has one tap at the mean. At 1 A total, a segment carries the
  fraction of contacts at its tap and beyond. Divide the difference in mean
  voltage between successive taps by this current. This reproduces the mean of
  each band under the original excitation, even when the groups formed by
  splitting would have required a negative resistor.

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

For a capacitor between **distinct schematic nets**, distribute both ends by the
product of their shares. Combining parallel contributions preserves the total
coupling between the two nets. Within a net, first subtract the weight vectors.
Emit a capacitor of value `C × di × (−dj)` for each positive and negative pair
in the difference d. Two points that always move together give zero. With just
two taps, the equivalent is exactly C times the squared difference of the shares
at either tap. A projection onto more taps can require negative capacitors.
Omitting these can overestimate energy. None of these rules guarantees agreement
on fast edges.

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
capacitor plates. **Matched** is Ladder with the same rule. Walk into placed
modules. The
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

### Switching converter

The [buck test](../../framework_tests/private/reduction/buck/buck_test.rs)
measures the drop from the conducting rail to the switch node at 5 mA and runs
the converter with both switches and its output filter. It uses
[the block's definition of loss](../../blocks/buck_stage/measurements/converter_period.py)
over the last of twelve periods. Charge the gate drivers only while high. Deduct
the integral of switch-node voltage times inductor current from supply and
driver energy. Compare loss per cycle, mean and minimum inductor current, drift
of mean current from the preceding cycle, and sampled undershoot. Interpolate
the switch-node and output voltages on the union of the two models' time grids
for the peak voltage errors.

For each process, use the whole planned grid of 45 operating conditions per
switch and 20 transients. The latter cover five corners at −40 and 125 °C, at
low and high supply. Each entry below is the maximum absolute difference from
Full for Ladder. Percentages are relative to the measured quantity in Full. The
last two columns compare waveforms during the last period.

| PDK | High-side drop | Low-side drop | Loss | Mean current | Minimum current | Drift (ppm) | Undershoot (mV) | Switch node (mV) | Output (µV) |
| -- | -: | -: | -: | -: | -: | -: | -: | -: | -: |
| gf180mcuD | 0.05163% | 0.00667% | 0.19934% | 0.00305% | 0.00405% | 6.53 | 10.56 | 68.14 | 87.17 |
| sky130A | 0.17314% | 0.03985% | 0.82460% | 0.01010% | 0.01706% | 37.99 | 10.11 | 121.65 | 85.59 |

All 220 conditions passed the corresponding block limits in Full and Ladder.
None exercised a failure boundary. At the worst sky130A high-side point the drop
was 28.548 mV against a limit of 32.4 mV. Bounded gave 19.042 mV, enough to more
than triple the apparent headroom. Ladder gave 28.568 mV.

For a tighter comparison, count discrepancies above 1% in either drop or loss,
0.2% in mean or minimum current and 100 ppm in drift. These are regression
checks for these two layouts. Ladder cleared all 340 checks. **Mean** missed 73
of the 90 sky130A drop checks, with up to 2.48% error. **Bounded** missed all
180 drop checks, with up to 51.0% error. Separating fingers at different voltage
drops mattered. Neither PDK's buck declares a matched wiring group. On gf180mcuD
Ladder took the circuit from 1,026 nodes and 3,294 cards to 30 and 359. On
sky130A it took 3,909 nodes and 14,127 cards to 33 and 770.

The switch node needs a separate numerical check. At sky130A SS, −40 °C and 1.95
V the largest loss difference coincided with the largest switch-node difference.
Replaying those two decks with the maximum step reduced from 2.5 ns to 625 ps
changed the signed loss difference from −0.825% to +0.249%. Tightening the
relative tolerance from 0.001 to 0.00001 and the transient error factor from 1
to 0.1 at 625 ps gave +0.020% and 0.35 mV peak waveform difference. A similar
replay at gf180mcuD FS, −40 °C and 2.97 V still differed by 27.5 mV at the
switch node. These two tolerance replays were separate diagnostics on saved
decks. The manual test reports both waveform and sampled undershoot errors
without a pass limit. Its step option changes only the maximum step.

### Amplifier bias, gain and steps

The
[amplifier test](../../framework_tests/private/reduction/amplifier/amplifier.rs)
runs the fully differential amplifier (`fd_ota`) and the low-offset variant
(`ota_low_offset`) at TT 27 °C on both processes, SS 125 °C on gf180mcuD and FS
−40 °C on sky130A. The latter two points stress the low-offset variant's drift.
Use nominal supplies and passives at TT. At the other points use 0.9 supply for
the operating point and the fully differential AC and step cases, nominal supply
for the follower. Only the fully differential AC and step use extreme passive
corners (HH at SS and HL at FS).

Compare the 1 Hz to 10 GHz open-loop response and, for the follower, the loop
gain derived from its loaded closed-loop transfer. Interpolate dB gain and
unwrapped phase against log frequency at the first downward unity crossing. For
complex response error, divide the magnitude of the difference by the larger of
one and Full's magnitude. Take the maximum over both responses up to Full's
unity frequency. The step is the switched-capacitor stage's planned up and
return for the fully differential amplifier. The low-offset variant has no
transient spec. Apply a diagnostic 10 mV input ramp over 2 ns to the loaded
follower. Compare the entire waveform, including both edges where present.
Entries are absolute maxima over the four cases per amplifier.

| Amplifier | Method | Offset (µV) | Supply current | Unity frequency | Phase margin (°) | Complex response through unity | Step peak (µV) |
| -- | -- | -: | -: | -: | -: | -: | -: |
| Fully differential | Bounded | 15.09 | 0.62564% | 0.62239% | 0.21425 | 0.63186% | 1,982 |
| Fully differential | Ladder | \<0.00001 | 0.000029% | 0.000854% | 0.000774 | 0.001074% | 3.56 |
| Fully differential | Matched | \<0.00001 | 0.000044% | 0.000821% | 0.000762 | 0.001056% | 3.57 |
| Low-offset | Bounded | 5.428 | 0.003759% | 0.003322% | 0.003424 | 0.017013% | 5.55 |
| Low-offset | Ladder | 0.397 | 0.000006% | 0.000387% | 0.000304 | 0.013872% | 0.535 |
| Low-offset | Matched | 0.00112 | \<0.000001% | 0.000002% | 0.000035 | 0.013375% | 0.142 |

On sky130A the low-offset circuit went from 594 nodes to 151 with Ladder and 521
with Matched. One shared net, `x`, accounts for all 370 nodes retained by the
guard. The offset improvement at FS is substantial. The largest complex error
over the **entire** AC sweep was 0.335% with Ladder and 0.337% with Matched,
both at 6.31 GHz where the original loop gain was only 0.019. The guard helped
offset much more than AC. On the fully differential amplifier there was little
offset error for it to correct.

Halving the maximum transient step and doubling the AC samples per decade on the
low-offset FS case moved Full's unity frequency from 2.71112 to 2.71194 MHz and
sampled settling by 0.25 ns. The Ladder peak difference changed from 0.535 to
0.675 µV. Tiny differences here depend on numerical resolution.

### Reproducing the converter and amplifier checks

The default converter test samples 15 DC conditions per switch and three
transients on each PDK. Use the two longer runs below for the converter tables.
The full switching grid can take many minutes.

```sh
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    --test_arg=--scope=dc //framework_tests/private/reduction/buck:buck_test
timeout -k 60 -s INT 7200 bazel test --test_output=all \
    --test_arg=--scope=grid --test_arg=--method=ladder \
    //framework_tests/private/reduction/buck:buck_test
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    //framework_tests/private/reduction/amplifier:fd_ota_test \
    //framework_tests/private/reduction/amplifier:ota_low_offset_test
```

For the finer grids, add `--test_arg=--precision=fine` to an amplifier run or
use `--test_arg=--scope=switching --test_arg=--refine=4` on the converter. The
same method and PDK selectors apply as in the other solver experiments.

## 2026-12-21 — Choosing a model for sizing

Redraw, extract and try to reduce **each new size**. This avoids carrying an old
layout's wire model across a change in routing. Use the full extraction for a
close call, a final decision or a quantity the comparison hasn't exercised. The
cost screen below has no input about the required accuracy of a particular
measurement.

### Where a short changes a sizing decision

Two sweeps built first-stage post-layout plans directly from the block
generators. A plan here includes a drawn layout, extraction and LVS. It doesn't
qualify the layout for sign-off. The exploratory runs used the generated
fixtures and the same compiler, models and kernel on both sides. They compared
selected readings, separately from the tests of the blocks.

In the first sweep, 64 of 68 variants built without a diagram edit. On each PDK,
set the power switch's header width to 60, 70, 75, 80, 85, 90, 95, 105, 110 and
120% of its original value. Separately set both its rail and wire widths to 0.5,
0.75, 1, 1.25, 1.75 and 2 µm. Set the input width of each of the StrongARM, OTA
and fully differential OTA to 80, 90, 95, 105, 110 and 120%, keeping finger
counts fixed. All four failures were on sky130A. The first three routing widths
failed on the switch. The widest OTA exceeded the 6 µm limit to a well contact.
The remaining 55 of 56 transistor sizing changes worked on the first attempt.

At the switch's 1% supply drop limit, Full failed 64 of 1,305 readings (29
layouts × 45 operating points). Bounded reported 26 of these as passing. It
would have accepted four whole designs on this criterion, both 85% widths, the
sky130A 80% width and the gf180mcuD 0.75 µm wiring. Ladder changed no verdict.
The largest relative error in drop was 22.76% for Bounded and 0.057% for Ladder.

- On 12 StrongARM layouts with 20 inputs and four clock cycles each, both
  methods kept all 960 polarities and deadline decisions. The largest delay
  change was 8.31 ps with Bounded, 1.15 ps with Ladder and 1.13 ps with Matched.
  These inputs are easier than the decision-boundary scan above.
- On 11 OTAs at 15 conditions each and 12 fully differential OTAs at five
  conditions each, Matched kept the sampled DC gain, unity frequency and phase
  margin decisions. Its largest errors across the two sweeps were 0.00037 dB,
  0.00091% and 0.00087°. The five are TT at 27 °C and nominal supply, SS at 125
  °C low, FF at −40 °C high, FS at −40 °C low and SF at 125 °C high, with
  passive corners tt, hh, ll, hl and lh respectively.

### Leaving every contact on a wire in place

There is still work to do on a wire where the contacts have to stay apart.
[Interior](../../ledare/circuit/reduction/wiring/interior.rs) eliminates only
nodes between contacts. It fixes the net's schematic name, every original device
terminal and all additional observations. Eliminating a star of conductances gᵢ
adds gᵢgⱼ / Σg in parallel between each pair of neighbors. This preserves DC
between **all** the remaining terminals, even for different currents in
individual fingers. Store the shares gᵢ / Σg, then work backwards to express the
eliminated voltages at the final nodes. Use those shares at both ends of each
capacitor, as in the wire fit above. The charge approximation can still change
high-frequency response.

The local time test is inspired by
[Sheehan's TICER](https://www.cecs.uci.edu/~papers/compendium94-03/papers/1999/iccad99/pdffiles/03d_1.pdf).
Visit candidates by increasing current degree, breaking ties by node index.
Count each incident capacitance in full at both ends. At a pivot, add C / Σg to
the longest accumulated time from any previously eliminated neighbor. Keep the
node if the sum exceeds 0.1 ps. Otherwise distribute its load by the conductance
shares and propagate that time to all neighbors. This heuristic screens out slow
interiors. It gives no bound on a pole or on a circuit measurement.

Stop at degree 12. Reject a wire with more than 64 weights for any one node, an
unrepresentable resistor or a failed solve. Cap the number of capacitor
products, including parallel contributions, at 64 times the input card count.
Keep the input deck if the rewrite cannot retain an anchor, represent its values
or reduce the number of cards.

### Automatic selection

[Source::sizing](../../ledare/circuit/reduction/wiring.rs) tries Matched first.
If the savings are too small, try Interior on the wires that Matched left alone,
including shared matched nets. Call this combination Hybrid. Accept the first
result that saves at least 100 nodes, 20% of nodes **and** 10% of all cards.
Otherwise keep Full, byte for byte. The thresholds are fixed for the experiment.
No block name, process name, stimulus or spec limit enters the choice.

We recorded the original rule and results below before adding a limit on each
wire's resistor count. See
[the follow-up](#limiting-the-number-of-resistors-on-each-wire) for the current
rule, including the cost of the extra fallback.

We chose the screen on the 61-layout survey and the first sizing sweep. In a
timing pilot we took one planned dynamic call per block and process, preferring
TT, temperature closest to 27 °C, supply closest to nominal and typical passives
in that order. Break ties by plan order. On the 21 of 25 calls where a wire fit
changed the deck, Matched's median speedup was 1.07×. On the nine where it saved
at least 100 nodes the median was 1.33× and it won all 54 paired runs. Smaller
reductions could cost time. In particular, on the sky130A StrongARM the median
was 0.99×.

| Sample | Full | Matched | Hybrid | Nodes before → after | Cards before → after |
| -- | -: | -: | -: | -: | -: |
| Original survey | 47 | 11 | 3 | 16,642 → 7,276 | 59,528 → 29,209 |
| First sizing sweep | 23 | 41 | 0 | 30,375 → 11,665 | 111,452 → 50,331 |
| Second sizing sweep | 6 | 24 | 8 | 30,988 → 11,535 | 110,653 → 49,519 |

The three Hybrid cases on the original survey are all on sky130A. On the
low-offset OTA, Matched takes 594 nodes to 521, Interior alone to 216 and Hybrid
to 170. On the mirror bank the counts are 276, 264, 127 and 117. On the current
DAC they are 368, 304, 204 and 162.

### What the matching intent buys

Pair Monte Carlo samples by stimulus and sample number. Check the compiled seeds
and the active parameter overrides at each solve, since the compiler can group
or order the sessions differently. The table gives the largest absolute change
in input offset in µV **within a pair**, alongside the sample standard deviation
of Full. A systematic shift can be almost invisible in the standard deviation.
These are exploratory replays of the planned offset samples with ordinary PDK
mismatch and layout annotations retained.

| Amplifier | PDK | Samples | Full σ | Bounded | Ladder | Automatic |
| -- | -- | -: | -: | -: | -: | -: |
| Miller | gf180mcuD | 50 | 2,167 | 1.788 | 0.746 | 0.0212 |
| Miller | sky130A | 50 | 2,860 | 9.847 | 1.768 | 0.123 |
| Fully differential | gf180mcuD | 50 | 3,115 | 3.166 | 0.00140 | 0.00140 |
| Fully differential | sky130A | 50 | 2,291 | 17.287 | 0.0454 | 0.0454 |
| Low offset | gf180mcuD | 100 | 729 | 0.662 | 0.00214 | Full |
| Low offset | sky130A | 100 | 484 | 5.931 | 0.521 | 0.00241 |

The Miller and sky130A low-offset results favor keeping the shared matched
contacts. On the latter, Matched alone also gave 0.00241 µV. Reducing the
interiors recovered most of the size saving while keeping the improvement. On
the sky130A mirror bank and current DAC, Automatic changed any one of four
branch currents by at most 0.000072 nA and any differential code current by at
most 0.00409 nA respectively, over 100 samples at one bank bias and 100 per DAC
code. For 16 process gradients the corresponding maxima were 0.000023 and
0.00214 nA.

Protecting **more** of the intent information has mixed results. In a separate
experiment we kept every node on each top-level net paired with a distinct net
by the schematic symmetry analysis, in addition to the Matched guard. On the
sky130A fully differential OTA that cut the worst paired error from 0.0454 to
0.000254 µV. It cost 246 nodes. On both Miller OTAs the error was unchanged to
three significant figures. Guarding all nets marked sensitive also did little
for either Miller.

On sky130A StrongARM the largest delay error over 160 decisions fell from 0.872
to 0.368 ps with the symmetry guard, at 115 nodes instead of 85. Keeping the
speed-critical, sensitive and aggressor nets as well took 125 of the original
127 nodes for 0.351 ps. On gf180mcuD double-tail the Matched guard alone took
the largest error over 540 decisions from 0.399 to 0.00712 ps. Automatic returns
Full on both comparators on cost grounds. The results support using the matching
intent automatically. A blanket rule for all classified nets loses much of the
saving.

### A second sizing sweep

We fixed the selection rule, size thresholds and test plan before generating
these variants. They exercise new layouts of known families. They test how well
the choice survives resizing, with no claim about the distribution of blocks in
a new design.

For each row, use both PDKs except where indicated. Multiply the two dimensions
by (0.75, 1.15), (0.85, 0.75), (1.10, 0.90) and (1.20, 1.25) in turn. Keep the
rest of the block fixed. Dimensions in µm are given as gf180mcuD / sky130A where
the two differ.

| Block | First dimension | Second dimension | Plans built |
| -- | -- | -- | -: |
| `buck_stage` | High-side W 900 / 2,200 | Low-side W 304 / 400 | 6 / 8 |
| `miller_ota` | Input W 48 / 24 | Driver W 60 / 36 | 6 / 8 |
| `fd_ota` | Input W 24 / 48 | Load W 4 / 8 | 8 / 8 |
| `folded_cascode` (gf180mcuD library) | Input W 96 | N-bias W 8 | 4 / 4 |
| `mirror_bank` | Unit W 4 | Unit L 8 | 8 / 8 |
| `current_dac` | Unit W 4 | Steering W 4 | 6 / 8 |

The first and last pairs failed on the sky130A buck and Miller, and the first
two on the gf180mcuD current DAC. We left the diagrams alone. Of the 38 built
layouts, six kept Full, the gf180mcuD mirror banks and current DACs. The sky130A
versions used Hybrid. All other cases used Matched.

The table covers **only the 32 changed layouts**. It compares selected scalar
limits from the specs, evaluated on waveforms or operating points. Use all
planned bias and DC drop conditions. For open loop take TT, SS, FF, FS and SF at
the temperatures and supplies above with all available passive corners. Test
steps or switching at the pilot's preferred condition and at SS, 125 °C, low
supply, preferring hh when available. Use the nearest planned condition where
the exact one is missing. In the mirror bank both selectors pick the same step,
so count it once and take the opposite direction too. Test all four DAC
transitions at TT nominal and SS hot low. Count each limit at each point once.

| Quantity | Checks | Full failures | Largest absolute change |
| -- | -: | -: | -- |
| Amplifier supply current ceiling | 810 | 0 | 0.000472% |
| Systematic offset | 810 | 44 | 1.08 µV |
| Open-loop gain | 370 | 18 | 0.00144 dB |
| Unity frequency | 370 | 4 | 0.00131% |
| Phase margin | 370 | 2 | 0.00249° |
| Switch drop in the buck | 540 | 6 | 0.200% |
| Buck loss, average and minimum current | 36 | 0 | 0.386%, 0.00909%, 0.0169% |
| Period drift and undershoot | 24 | 0 | 19.8 ppm, 8.38 mV |
| Mirror current ratios and bias kick | 728 | 0 | 0.000028 nA, 0.565 µV |
| Sampled DAC error | 32 | 0 | 4.88 × 10⁻⁸ LSB |

All **4,090 decisions agreed**, including 74 failures. The rows are correlated,
often strongly. These counts give no independent-trials error rate. The
percentages compare with Full and the mirror ratio row reports the branch
current at the same 5 µA reference. Over the 36 amplifier steps the largest
pointwise error was 24.9 µV. For the 12 buck periods it was 0.121 mV at the
output but 101 mV on the switching node. In that 101 mV case, tightening
`reltol` from 10⁻³ to 10⁻⁶ at the planned 2.5 ns maximum step brought the peak
down to 0.441 mV and the loss error from −0.386% to +0.0199%. At 625 ps and the
tighter tolerance the figures were 0.320 mV and +0.0199%.

The current during an edge is particularly sensitive to time stepping. Take the
second sky130A current DAC variant, transition 17 in the stage plan. On the
planned grid the differential currents differed by up to 29.9 µA and integrated
drive energy by 0.748%. Changing the maximum step from 600 to 150 ps still gave
29.6 µA. Also tightening `reltol` from 10⁻³ to 10⁻⁶ gave 0.141 µA and 0.000504%.
At 9.375 ps over the first 40 ns the largest difference was 0.142 µA. In a
mirror bank trial the largest difference grew from 0.090 to 7.41 µA on
tightening `reltol`, right at the end of the 1 ns piecewise-linear ramp. The
difference was below 0.001 nA from 1 ns later in that replay. Agreement on
sampled values gives little assurance about peaks at a discontinuity in slope.

### How much time comes back?

For each changed layout, alternate Full and Automatic in six pairs on the
preferred dynamic call. Compare compiler plus serial solver elapsed time. Charge
Automatic the median of seven separate timings of model preparation, once per
call, even though several calls can share a model. Use the same estimate for the
CPU figures. Check repeated waveforms within each method. On the pilot, reuse
timings for byte-identical fitted decks and time the three new Hybrid cases
separately. The machine was shared. Neither time includes drawing, extraction,
LVS, Bazel overhead or measurement scripts.

| Sample | Changed layouts | Faster pairs | Median speedup | Range of medians | Median CPU ratio |
| -- | -: | -: | -: | -: | -: |
| Pilot | 12 of 25 | 69 / 72 | 1.17× | 1.06–2.98× | 1.16× |
| Second sweep | 32 of 38 | 179 / 192 | 1.19× | 1.04–2.90× | 1.18× |
| Of which Matched | 24 | 138 / 144 | 1.22× | 1.07–2.90× | 1.23× |
| Of which Hybrid | 8 | 41 / 48 | 1.08× | 1.04–1.20× | 1.07× |

Each speedup is the median of paired Full / Automatic ratios for one layout.
Summing the median times across all 38 calls once each gives 235 s → 154 s,
counting the six unchanged calls at the measured Full time plus preparation. The
large buck stages account for much of the difference. Hybrid's smaller savings
are easier to lose to solver noise.

### Limiting the number of resistors on each wire

The initial rule let a large saving on one wire hide a dense network on another.
This happened in all eleven Hybrid layouts. On the survey current DAC, reducing
`ibias` removed 419 resistors. On `vss`, removing 25 nodes took 186 resistors to
373\. On the low-offset OTA, removing nine nodes on `tail` took 43 resistors to
121\. Even a low-degree pivot can make the final set of contacts expensive to
simulate.

Compare three policies on those eleven layouts. The first is the original rule.
The second skips a pivot if it would take the wire above 125% of its original
resistor count. The third lets the count grow during elimination but discards
the wire's fit if it would finish with more resistors than it started with.
Parallel conductances combine before counting. Simply stopping at degree three
ruled out all eleven Hybrid reductions.

Run each method and Full eight times on the same preferred dynamic call. Rotate
the order so every method comes first twice, second twice and so on. Include the
median of nine preparation times. Compare on the ten layouts where **all three**
methods gave a reduction.

| Resistor limit | Pairs faster than Full | Median speedup | Range of medians | Median CPU ratio |
| -- | -: | -: | -: | -: |
| Initial | 69 / 80 | 1.07× | 1.01–1.19× | 1.07× |
| 125% throughout | 77 / 80 | 1.10× | 1.06–1.22× | 1.10× |
| 100% at the end | 78 / 80 | 1.12× | 1.09–1.25× | 1.12× |

**Use the final count.** It also beat the initial method directly in 73 of 80
pairs. This costs one opportunity. The second sky130A mirror bank variant could
save 98 nodes after the guard, so the 100-node cutoff now keeps Full. The rule
has no setting for the designer.

This is a follow-up on the same data. The figures above the follow-up are for
the original rule. The current implementation gives the following totals.

| Sample | Full | Matched | Hybrid | Nodes before → after | Cards before → after |
| -- | -: | -: | -: | -: | -: |
| Original survey | 47 | 11 | 3 | 16,642 → 7,341 | 59,528 → 28,809 |
| First sizing sweep | 23 | 41 | 0 | 30,375 → 11,665 | 111,452 → 50,331 |
| Second sizing sweep | 7 | 24 | 7 | 30,988 → 11,869 | 110,653 → 48,573 |

Only the eleven Hybrid selections changed cards. On the three survey cases we
repeated the paired mismatch and gradient runs. The maxima for the mirror bank,
current DAC and low-offset OTA stayed within the rounding above. On the second
sweep repeat the readings on the seven revised reductions, checking their
references against the original runs. All 578 limits agreed. Including the 24
byte-identical Matched reductions, the 31 reduced layouts kept **3,908 of 3,908
decisions**, including all 74 failures. The largest sampled DAC error change was
3.63 × 10⁻⁸ LSB. Keeping Full for the eighth layout removes 182 comparisons. No
unchanged layout counts as an agreement.

### Repeating the selection

The [survey](../../framework_tests/private/reduction/survey/survey_test.rs)
checks the original layouts, including identical terminals for Interior and the
savings criteria for Automatic. The manual solver comparisons accept the same
methods. The two sizing sweeps, extra intent guards, Monte Carlo pairs and
repeated timings above were exploratory runs.

```sh
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    --test_arg=--method=matched --test_arg=--method=interior \
    --test_arg=--method=automatic \
    //framework_tests/private/reduction/survey:survey_test
timeout -k 60 -s INT 5400 bazel test --test_output=all \
    --test_arg=--method=automatic \
    //framework_tests/private/reduction/buck:buck_test \
    //framework_tests/private/reduction/switch:switch_test \
    //framework_tests/private/reduction/boundary:boundary_test \
    //framework_tests/private/reduction/amplifier:fd_ota_test \
    //framework_tests/private/reduction/amplifier:ota_low_offset_test
```

## 2026-12-21 — Replaying a block's own spec

A sizing decision can depend on a fitted statistic, a worst corner or a limit
applied to several readings. The
[paired test](../../framework_tests/private/reduction/replay/replay.bzl) runs
the block's own planning, measurements and checks on both copies of a candidate.
One copy uses the sweep's ordinary post-layout simulation pool. The other starts
with the same drawing, extraction and LVS result. A
[private DUT action](../../framework_tests/private/reduction/replay/sizing.rs)
runs the ordinary action and applies Automatic to a copy of the resulting
circuit before planning. It recomputes wiring coupling when requested and adds a
warning with both sizes to the trial report. Its LVS and extraction evidence
describe the original layout. Use the ordinary report for sign-off.

The [comparison](../../framework_tests/private/reduction/replay/compare.py)
checks the plans, annotations, ordered devices and the compiled index, including
bindings, simulator seeds, read-backs, estimates and outputs. A deck's hash
changes and its slot can move within a simulator session. Compare the session
grouping and the files assigned to each member after accounting for those names.
Check device pin and port connectivity through resistors independently of tap
positions and sum capacitance between each pair of resistor-connected
components.

The two reports must cover the same conditions and agree on every verdict. A
worst case can move. Check the reported readings, limits, estimates, members and
reductions for changes greater than 1% of the larger of the absolute reference
reading and absolute finite limits. For intermediate condition reductions, which
can have different units, use the magnitude of the reference item. This is a
regression check on these examples. It has no special significance for an
arbitrary measurement.

The mirror bank used 3 × 9.2 µm units and its coupling, drift, gradient,
matching, output range, output step and ratio tests. The power switch used a
212.5 µm header and its drop, off-current and gate energy tests. These are
selected tests, excluding the geometric area checks.

| Specimen | Selection | Nodes | Cards | Simulations per side | Checks | Full failures | Changed decisions |
| -- | -- | -- | -- | -- | -- | -- | -- |
| mirror_bank sky130A | Hybrid | 331 → 151 | 1269 → 442 | 908 | 683 | 12 | 0 |
| power_switch gf180mcuD | Matched | 176 → 14 | 444 → 77 | 100 | 200 | 2 | 0 |

The mirror's 3σ ratio changed by at most 2.94 × 10⁻¹⁰ in absolute ratio, its
bias kick by 0.564 µV and its 1% settling time by zero at the sampled
resolution. One output's 0.2% settling time moved by 0.1 ns. The 45 DC sweeps
reproduced all 12 output range failures. Both output range measures moved by at
most 59 nV. The drift statistic moved by less than 2.19 × 10⁻¹⁰ in absolute
ratio and the bias coupling was unchanged. The switch still failed the two
voltage drop budget checks. The largest changes were 0.563 µV in drop and 0.684
fJ in gate energy. A separate check of the actual simulator requests matched the
active parameter overrides, seed and analysis command for each of the 1,008
pairs.

### Repeating the comparison

Declare the two examples in scratch so their simulation pools stay outside the
default scope of the simulation regression gate. The first call to `bazel test`
checks the plans and compiled indices before spending time on the solver. The
full tests repeat those checks after solving.

```sh
mkdir -p scratch
d=$(mktemp -d scratch/rc_replay_XXXXXXXX)
cat > "$d/BUILD.bazel" <<'BZL'
load("//framework_tests/private/reduction/replay:replay.bzl", "sizing_examples")

package(default_testonly = True)

sizing_examples(name = "test")
BZL
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    "//$d:mirror_test_preflight" "//$d:switch_test_preflight"
timeout -k 60 -s INT 7200 bazel test --test_output=all \
    "//$d:mirror_test" "//$d:switch_test"
```

For another experiment, load `sizing_test` in the same way and copy an
invocation from `sizing_examples`. Choose one geometry and one process on a
block with a one-stage spec. The comparison requires a smaller deck and a flat
extraction. By default it requires observations at the testbench boundary. For
probes and loop breaks, see
[Holding the measurement wire](#holding-the-measurement-wire). It assumes every
wire holding coupling has a port or device terminal and only the generated
testbench top changes name. Without `observations = True`, a probe or break
inside the DUT can fail during compilation. Building an intermediate trial
report alone skips the checks.

### More calls on the same layouts

I also replayed the following selected test methods in scratch. These extend the
coverage of the earlier sizing experiments on the same geometries. They do not
supply independent layout samples. Widths are overrides in µm. Each amplifier
ran frequency response, operating point and offset. The two GF180 amplifiers
also ran slewing and the low-offset OTA ran gradient.

| Block | Process | Widths | Simulations per side | Checks | Full failures |
| -- | -- | -- | -- | -- | -- |
| current_dac | sky130A | unit 3.4, steering 3 | 3088 | 7959 | 0 |
| ota_low_offset | sky130A | defaults | 281 | 229 | 0 |
| fd_ota | gf180mcuD | input 20.4, load 3 | 815 | 2162 | 0 |
| miller_ota | gf180mcuD | input 40.8, driver 45 | 590 | 1712 | 0 |
| buck_stage | gf180mcuD | high side 765, low side 228 | 110 | 300 | 1 |

The DAC ran transfer, code transition, matching and gradient. The buck ran
high-side drop, low-side drop and switching. The compiled requests again agreed
on all 4884 pairs. All 12,362 readings and all 122 expectation summaries agreed
on pass or fail. Three summaries picked a different worst condition. DAC code
transition settling shifted by up to 1.047 ns and drive energy by up to 3.402
fJ. The latter was as much as 0.926% of the comparison scale. A wider trial of
the fully differential OTA hit the internal-observation check on a common-mode
loop-gain measurement that breaks a gate connection. The original comparison ran
this check only after solving. I also omitted the separate common-mode transient
test here because 450 limits changed with its readings. The first harness
required identical limits.

One **passing** buck reading failed the 1% comparison. At ff, −40 °C and 2.97 V,
undershoot changed from 655.86 to 644.48 mV against a limit of 1 V. On repeating
this pair at `reltol=1e-6` in place of `1e-3`, the full result itself moved to
642.36 mV. With the tighter tolerance and maximum time steps of 2500, 625,
156.25 and 39.0625 ps the absolute differences were 0.581, 0.580, 0.566 and
0.588 mV. Refining only the maximum step to 156.25 ps still gave a 10.59 mV
difference. Even at the tighter tolerance, the maximum difference between the
two switch node waveforms stayed at 25.27–25.28 mV. Keep the original warning. A
single coarse replay does not separate solver sensitivity from the error of the
reduced circuit.

## 2026-12-21 — Keeping every capacitor in a reduced array

The fitted port model above removes the PDK capacitors. That wins most on
circuit size, but it loses per-unit mismatch, geometry and the device model's
dependence on bias. The
[plate experiment](../../ledare/circuit/reduction/wiring/plates.rs) keeps all
three. Start with the extraction and the mapping of units to devices. Use the
capacitor class's nominal density and the drawn unit area to estimate the
charging currents **only while choosing the wires**. The resulting simulation
still uses the extracted device cards. Only their connections can change.

### Choosing which parts of a wire to keep

Require a passive array of known capacitor units. Every resistor-connected
component must have one port. The solver treats the return wire like every other
plate. An observation inside a plate, an unrecognized circuit topology, an
unsuccessful fit or insufficient savings can leave the original in place. The
paired replay checks the schematic first. A resistor or another device kind goes
through the general wiring experiment. If the mismatch annotations omit
capacitor units, the array stays at Full. The fit itself rejects inconsistent
device metadata. The private check supports 2 to 24 ports and at most four
million node–port pairs. These are experiment limits. Calibration needs
independent equations for the lossy wires. A two-port capacitor with resistance
on both plates has only one independent loss and stays at Full.

Consider a slow ramp on one port with all the others held. Let H copy each
port's voltage onto its entire wire, C be the nominal nodal capacitance matrix
including the wiring, and G the conductance matrix. Put Q = CH. Set U to zero at
ports and solve GU = Q on the other rows. A column of Q gives the charging
currents under a unit ramp. Its column of U gives the associated voltage drops.
At small complex frequency s the port admittance is

```
Y(s) = s K − s² M + O(s³),   K = Hᵀ Q,   M = Qᵀ U.
```

K gives the low-frequency capacitive divider. The diagonal Mjj is the loss under
drive j. In particular Re(1/Yjj) tends to Mjj/Kjj². The other entries matter to
current ratios and settling. Two models can agree in every driving-point
resistance and still disagree on those entries.

The [algorithm](../../ledare/circuit/reduction/wiring/plates/flow.rs) uses one
factorization per wire for all the drives.

1. Divide the wire into 24 voltage bands, evenly spaced in the square root of
   the drop relative to its maximum on that wire's own ramp. Keep the port
   separate. Under each **other** drive i, check each edge's share (Ua − Ub)²/(R
   Mii) of that drive's total loss. Protect both ends above 1% and cut bands at
   their voltages. Combine only connected pieces in one band. Identical voltages
   on different branches need not imply a shared tap.
2. Sum each group's charge and assign a mean drop weighted by the local charging
   current. For each crossing resistor multiply R by the ratio of the new drop
   to the old. This preserves that edge's current in the chosen excitation. Keep
   the original R where the old drop is negligible or the new drop would vanish
   or change sign. Combine parallel edges and reconnect the original devices and
   wire capacitors. Each wire keeps its total coupling to every other wire.
3. Recompute the coarse wires' contributions to M. Scaling every R in one wire
   scales that wire's contribution linearly. Solve for positive scales matching
   the diagonal at the driven ports with loss in their own wire. Hold the other
   scales at one. Reject singular systems, scales outside [0.8, 1.25] or
   sub-milliohm resistors.
4. Check **every** entry of M. Require |ΔMij| ≤ 0.005 √(Mii Mjj) and |ΔMij|/Kjj
   ≤ 0.6 ps. If necessary try 0.5%, 0.25%, 0.1% and 0.05% for the protection
   threshold. Take the first acceptable circuit meeting the same node and card
   savings screens as Automatic.

All emitted R and C are passive. The fit checks on M are low-frequency screens
on a nominal linear approximation. They give no bound on a PDK device's
nonlinear response, on a comparator decision or on a waveform error at arbitrary
frequency.

### What the electrical checks selected

On the downstream 12-bit gf180mcuD array, drive each of 14 signal ports
separately by 1 V AC, with all other ports held. Measure the admittance from
source currents including the PDK models. Report the largest relative change in
Re(1/Yjj) at 10 MHz and the largest |ΔYij|/|Yjj| at 1 GHz. Across these models,
the 1 MHz weighing point can lose precision in the small real current on lightly
loaded plates. These are comparisons with the same full extraction, with no
change to fixtures or parameters.

| Model with all 1,028 PDK devices | Nodes | Cards | R change at 10 MHz, upper bound | Y error at 1 GHz, upper bound |
| -- | -- | -- | -- | -- |
| Full | 3053 | 8262 | — | — |
| One ladder per plate, 16 bands and diagonal calibration | 124 | 1347 | 1.122% | 2.95% |
| Connected pieces, 32 bands and calibration | 468 | 2086 | 0.456% | 0.376% |
| Connected pieces, protected edges and calibration | 503 | 2165 | 0.00942% | 0.103% |

The size of the first reduction alone made it a tempting choice. Its resistance
error before calibration reached 37%. The connected pieces kept separate paths
to different parts of the array, and protecting edges that carry the smaller
plates' return currents improved their driving resistances. In a separate check,
scaling the unit density uniformly by ±20% with the last wiring held fixed
changed the maximum relative diagonal loss error to at most 0.057% on this
array.

For the last model, the maximum paired change across 200 top-drive mismatch
samples was at most 0.000021 ppm in the sum of the plate current ratios,
0.0000042 LSB in a DNL entry and 0.0000029 LSB in an INL entry. The standard
deviation of the largest absolute INL was 0.21534807 LSB with the full
extraction and 0.21534800 LSB with the reduced wiring. The simulator commands,
mismatch seeds and active parameter overrides agreed for all 200 pairs.

A second development set used the in-tree CDAC at five to ten bits, with two
unit sizes per PDK and the matching list of permitted single cuts for each
geometry. Of 24 attempted layouts, the eight larger gf180mcuD drawings failed
the DE.3 area check. The five- and six-bit cases on both processes kept Full. On
the eight changed seven- to ten-bit sky130A cases the same electrical check gave
at most 0.207% in resistance and 0.090% in normalized admittance. This is a
different family of arrays from the downstream 12-bit design.

### Fresh layouts of the 12-bit child

Freeze the model before drawing another 16 variants, changing the access wire
width, tile wire width, shield width, unit aspect ratio or row spacing. All 16
produced an extraction. The 1.5 µm tile top wire kept Full. Exclude that
fallback from the electrical and speed comparisons. Each of the remaining 15
went from 3,053 nodes and 8,262 cards to 504–795 nodes and 2,167–2,816 cards.
For the same 14 drives at 1, 10, 100 and 1,000 MHz the largest resistance change
at 10 MHz was below 0.0131% and the largest normalized admittance change at 1
GHz was below 0.132%. All 15 AC batches ran faster, with a median ratio of 1.88×
for compilation and solving in one order-alternated pair per layout. That omits
the cost of drawing, extraction and reduction.

Replay both of the child's own linearity and settling tests at their planned 1
MHz, including all 4,096 codes for each DNL and INL calculation. Run the
downstream measurement program and report action on both sides. All 105 verdicts
agreed, including two failures. The 1 µm shield had 0.27328 LSB DNL against 0.25
LSB, and the 8 µm access wire had a top time constant of 1,067 ps against 830
ps. The largest changes in the reported figures were 0.0000057 LSB DNL,
0.0000015 LSB INL, 5.84 × 10⁻¹⁰ in gain, 0.0021 ps on the slowest bottom plate
and 0.00028 ps on the top plate.

### In a schematic parent

Run four downstream ADC transients with the same 12-bit child. Remove the
schematic stand-in whenever substituting any extraction or fit. The control with
the stand-in uses the schematic array and its 33.5 µm square MIM in the parent.
Keep one warm-up per run and measure 52 conversions on 26 DC levels, including
inputs deliberately close to a transition. Read codes after conversion. Sample
the top plate at the comparator's decision edge, comparing through the last
common bit trial when the two codes differ. Integrate the reference supply's
power on each solver's own grid over the same conversion windows.

| Array | Different codes | Common bit trials | Largest top change, LSB | Total reference energy change | Full time / trial time |
| -- | -- | -- | -- | -- | -- |
| Schematic and stand-in | 11 | 604 | 0.284 | −10.36% | 1.41× |
| Device-free port fit | 0 | 624 | 0.00203 | +0.0272% | 1.37× |
| Calibrated 16-band ladder | 1 | 622 | 0.00120 | −0.00040% | 1.32× |
| Protected connected pieces | 0 | 624 | 0.000035 | −0.00011% | 1.26× |

These are selected inputs. The fraction changing code does not estimate an ADC
error rate. The four Full runs took 5,456 s total and the last model 4,332 s.
The runs shared the machine with other work. In a separate balanced timing check
on the first conversion of one run, the last model won eight of eight pairs with
a median ratio of 1.37× wall and 1.31× CPU. The device-free fit won 1.50× and
1.42× respectively, with no per-unit mismatch left to sample.

Count a trial as settled when the top plate stays within 0.25 LSB of its value
0.5 ns before the next bit starts. Measure the time left before the comparator
edge. With the protected pieces, the minimum across all bit trials stayed at
6.01669 ns. An individual bit's margin could still move by one 100 ps maximum
time step. A brief excursion can change which sample is last outside that band.
This made one bit look 27 ns different with the device-free fit. Repeating that
conversion at a 25 ps maximum step and `reltol=1e-5` brought its largest
difference over the twelve bits to 0.120 ns with that fit and 0.00570 ns with
the protected pieces.

Check the one code disagreement the same way, keeping the preceding conversions.
At 2.034705 V the original Full run gave 2555 then 2556. The 16-band ladder gave
2556 twice. At the finer setting **Full itself** gave 2556 twice. The protected
pieces followed Full at both settings. A one-code difference near a transition
calls for checking both simulations.

### Repeating the array checks

The downstream converter and the twelve-bit layout are external experiments. For
an in-tree example, put the following in
`scratch/research/plate_example/BUILD.bazel`. It draws an eight-bit sky130A
array. The two sides of the comparison have the same unit capacitors. The
private [DUT action](../../framework_tests/private/reduction/replay/sizing.rs)
tries the array model on capacitor arrays before planning the simulations. The
action keeps the full extraction when an array does not qualify.

```bzl
load("//framework_tests/private/reduction/array:plates.bzl", "plates_example")

package(default_testonly = True)

plates_example(name = "plates")
```

Check the plans before solving. Run the block's own linearity and mismatch tests
on both circuits. The separate AC test drives all ten signal ports in turn at 1,
10, 100 and 1,000 MHz.

```sh
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    //scratch/research/plate_example:plates_preflight
timeout -k 60 -s INT 5400 bazel test --test_output=all \
    //scratch/research/plate_example:plates \
    //scratch/research/plate_example:plates_ac
```

On this example the array went from 757 to 273 nodes and 2,063 to 895 cards. The
maximum relative change in driving resistance was below 0.05493% at 10 MHz. The
largest normalized admittance change over the frequency grid was below 0.00797%
at 1 GHz. The gain changed by less than 2.49 × 10⁻¹³. All six limits agreed,
including the two failures. The 50 mismatch samples gave changes below 5.48 ×
10⁻¹² LSB in the reported 3σ DNL and 1.07 × 10⁻¹² LSB in the 3σ INL. These are
differences between the two simulations at the same seeds. They say little about
the uncertainty in a 3σ estimate from 50 samples.

## 2026-12-21 — Fresh sizing candidates and circuit decisions

### Noise, output range and a moving limit

Set each finger to 2 µm on the ordinary [OTA](../../blocks/ota/ota.spec). Sweep
the input, load and bias counts together through (12, 8, 2), (24, 16, 2), (36,
24, 4) and (48, 32, 8) on each process. Keep the two smallest gf180mcuD layouts
at Full by the size rule. On the other six, replay the block's operating point,
frequency response, integrated noise and DC output swing. Add the common-mode
recovery test omitted above, using the earlier gf180mcuD fully differential OTA
with 20.4 µm inputs and 3 µm loads. The separate common-mode loop-gain
measurement still needs an internal break.

The 990 pairs included 90 noise sweeps, 90 DC sweeps and 450 common-mode
transients. We checked the compiled simulator requests, including the active
seeds and overrides. All 1,710 limits passed on both sides. Of these, 450
compare with a limit computed from that side's own simulation. The worst
condition stayed the same in all 58 summaries. For each expectation and process,
compare every pair of sizes by the margin at its worst condition. All 63 strict
orderings agreed.

| Quantity | Largest difference |
| -- | -: |
| Integrated output noise | 12.3 nV |
| Low and high output limits | 0.919 and 4.30 µV |
| Systematic offset | 0.164 µV |
| DC gain | 0.0000754 dB |
| Phase margin | 0.000145° |
| Common-mode recovery level | 47.6 nV |
| Common-mode settling time | 0 at the measured resolution |

As a check on timing outside the isolated solver harness, the Bazel profile
captured all 60 simulator actions per side for each of the four sky130A sizes.
Summed action durations fell from 7,581 to 4,664 seconds. The per-layout ratios
were 1.55×, 1.72×, 1.62× and 1.60×. These are concurrent action totals on a
loaded machine. Neither elapsed build time nor speedup of an individual noise
analysis can be inferred from them.

### Changing device counts and wiring together

Preselect 48 variations, four per block and process combination. Change finger
counts against rail widths on a header switch, segment devices and change track
widths on a buck stage, vary compensation capacitors, nulling resistors and
driver segmentation on two OTAs, and change routing, unit or steering geometry
on a folded cascode, a low-offset OTA, a mirror bank and a current DAC. Run the
existing layout and extraction on every candidate. Do not repair rejected
geometries. Use the same private `sizing_test` comparison, including the cases
where limits fail in Full.

Thirteen did not yield a usable layout and plan. Of the 35 built, the sizing
rule kept one fully differential OTA at Full. Two of the mirror bank choices
gave exactly the same extraction cards as an earlier default. Of the 34 with
reductions, 32 thus provided new circuits. In the Bazel profile the median
durations of the layout and extraction actions for those 34 were 3.68 and 0.65
seconds. They exclude other steps, queueing and solver time.

For the 32 new circuits, take the planned transient closest to typical, or an AC
sweep where no transient is available. Repeat six paired trials per circuit in
alternating order. With the **previous** automatic model the median of the
per-circuit wall-time ratios was 1.295×, with a range of 0.981–3.053×. The
corresponding CPU median was 1.295×. The smaller model was faster in 172 of the
192 pairs. Include compilation, solve and model preparation. These are
single-call timings, separate from the cost of drawing or checking the complete
spec.

Across the 32 new circuits the compiled plans gave 21,771 paired simulations.
The analysis commands, active parameter changes and seeds agreed in every pair.
The earlier automatic model agreed with Full on 51,713 of 51,715 reported
checks. It preserved all 132 failures and introduced two more, both on one buck
stage. Six other buck readings moved by more than 1% of the comparison scale. We
investigate these below. No verdict changed among the 601 expectation summaries
or the 32 whole designs. Eight summaries changed which condition was worst. A
summary can hide an error because another condition fails on both sides.

Compare candidates on the same block, process and expectation by the margin of
that worst condition. Use relative margin where the report defines one, absolute
margin elsewhere. In 719 strict pairwise orderings there were five reversals. In
184 groups with at least two candidates, three winners changed. All five
reversals were on the compensated Miller OTA. The Full readings in each reversed
pair differed by less than 2 × 10⁻⁸ dB in gain, 10 fA in current or 15 pV in
offset. These are essentially ties. The counts share layouts, conditions and
simulations. They are evidence about these sizing decisions. They cannot be
treated as independent trials.

As a check on the single-call timings, 30 of those layouts had equal, nonzero
counts of simulator actions in the two build profiles. Summing the 4,327
recorded durations on each side gave 26,309 seconds in Full and 22,564 in the
earlier model. The median per-layout ratio was 1.19× and 27 of the 30 totals
fell. The cache and concurrent load affect these counts and durations. We
excluded one layout missing both sides and one missing the reduced side.

## 2026-12-21 — Following the current through a wide switch

The first clear counterexample to the automatic sizing rule came from changing a
buck stage's geometry. The limit on the high-side switch's drop is 2% of the
supply. At two operating points the old model rejected a passing drop.
Tightening the relative tolerance to 10⁻⁹ reproduced both disagreements. Keeping
the gates intact made no difference. On the first point, reducing **either** the
supply wire alone or the switch node alone was enough to cross the limit.

| Drop as a percentage of supply | Full | Previous automatic | Revised automatic |
| -- | -: | -: | -: |
| sky130A, TT, −40 °C, 1.62 V | 1.998886 | 2.001787 | 1.998874 |
| sky130A, TT, 27 °C, 1.62 V | 1.997569 | 2.000490 | 1.997569 |

These two readings changed in a sweep. A second test deliberately looks for a
disagreement in **each** condition, however small the error. On a
[power switch](../../blocks/power_switch/power_switch.spec), replace the load
current by a voltage source that holds the output at 99% of the supply. Its
current is the load at which the design just passes. Do this separately on Full,
the previous automatic model and Bounded. Return to the ordinary current source
and load Full and the previous model at the midpoint of their two boundary
currents, then 0.1% to either side of that midpoint. The sweep used 29 earlier
switch layouts and seven new ones, with 45 conditions each.

- Bounded overestimated the allowable current at all 1,620 points, by 1.67% to
  32.27%. The previous automatic rule moved it by at most 0.0643% in either
  direction.
- As predicted from the voltage clamp, every pair disagreed at its own midpoint.
  There were 1,080 false passes and 540 false failures. Even the larger of the
  two margins there was within 3.24 parts per million of the supply. All 1,620
  pairs passed on the lower side and failed on the upper side. This is a way of
  measuring the width and direction of the error. The midpoint counts say
  nothing about the frequency of mistakes in use.

### A second current distribution

In the two pilot switches we read the current of each extracted finger at the
clamp and solved the two wires with those currents. Dividing each channel's
remaining voltage drop by its current gave resistances whose standard deviations
were 2.22% and 3.56% of their means. Across the 60 gf180mcuD fingers and 96
sky130A fingers, respectively, the correlations of resistance with
`1/(sa + l/2) + 1/(sb + l/2)` were −0.9998 and −0.9989. These are distances from
the channel center to the diffusion edges, also used in the
[stress calculation](../../ledare/toolbox/ngspice/compile/writer/stress.rs). The
fit uses the geometry. It needs no device currents, model coefficients, choice
of bias or prior simulation.

[Spokes](../../ledare/circuit/reduction/wiring/fit/spokes.rs) adds a second
linear solve to the uniform-current experiment. Average the inverse-distance sum
at a shared contact and standardize it across contacts, counting each finger.
Call the result `t`. For unit-total uniform injection `q`, solve for the drops
`v` as before. Also find the voltages under the zero-total injection `q t` by
subtracting two nonnegative solves. Record the power dissipated by that second
excitation.

Cluster the contacts by both standardized drop and geometry, with up to eight
groups. Suppose a fraction `f` of the contacts forms a group with means `vᵢ` and
`tᵢ`. Give the wire a common stem of resistance `s` and each group a branch of
`(vᵢ − s)/f`. At uniform current the drop at that group is exactly `vᵢ`. The
second pattern dissipates `Σ f (vᵢ − s) tᵢ²`. Match this to the original power
by choosing `s`, clipping to the interval that keeps the resistors passive and
printable. For a body on the same wire, the two arms share a resistance given by
the original cross impedance. Use a ladder of up to eight taps on the body arm.
Interpolate each wire capacitor on a segment of the fitted tree using its
responses to the current drives. All original PDK devices remain, including the
stress parameters of **each** finger.

Merely using more ladder taps helped little on the two pilot switches. Replacing
the ladder arms with four independent branches without fitting the second
current pattern brought the largest boundary error on the other 34 switches down
from 642 to 169 ppm. On all 36, eight geometry-based branches reduced the median
per-layout maximum from 44.0 to 4.84 ppm and the maximum from 642 to 16.6 ppm.
Twelve improved the median to 2.44 ppm but raised the maximum to 31.2 ppm. One
body tap could work at DC and still lose the shape of a switching edge. This led
to the separate body ladder.

### Fresh switch layouts

Before drawing, fix the rule above, the 24 new geometries, the measurements and
two targets. Reduce the largest boundary error on at least 80% of the eligible
switches and keep the error under 100 ppm at every sampled point. The variations
change length, width and finger count together. Two layouts did not build. One
87-node switch stayed Full under both rules. Another had 119 nodes, small enough
that the additional taps put it back below the 100-node saving required for
selection. The remaining 20 distinct switches, ten per PDK, all improved.

| Error in the current for a 1% drop, ppm | Previous median | Revised median | Previous maximum | Revised maximum |
| -- | -: | -: | -: | -: |
| gf180mcuD | 21.17 | 1.28 | 34.13 | 6.99 |
| sky130A | 427.49 | 6.49 | 734.31 | 20.52 |
| Together | 92.93 | 4.17 | 734.31 | 20.52 |

Each entry summarizes the **maximum over 45 conditions per layout**. The corner
giving the smallest allowable current remained the same in all 20 cases. That
minimum changed by at most 6.28 ppm. In the actual loaded tests both methods
agreed with Full on all 4,000 comparisons, including 165 failures. Each switch
contributes two limits at 45 powered and 45 off-state points, and two limits at
ten gate-energy points. The largest revised absolute errors in those three
quantities were below 0.144 µV, 0.476 pA and 2.00 fJ.

The table below gives maxima over all 200 transients. Wake-up is the first
rising half-supply crossing of the switched rail after the gate starts to fall.
Compare voltages by interpolation at the union of both time grids. The tight run
quarters the maximum step and sets `reltol` to 10⁻⁶ on both sides.

| Two simulations | Peak rail difference (mV) | Wake-up difference (ps) | Gate energy difference (ppm) |
| -- | -: | -: | -: |
| Full and previous, planned | 99.48 | 1.087 | 382 |
| Full and revised, planned | 70.62 | 0.303 | 389 |
| Full and previous, tight | 87.30 | 0.957 | 10.03 |
| Full and revised, tight | 4.33 | 0.026 | 0.22 |
| Full planned and Full tight | 111.79 | 0.621 | 1,080 |

The 20 circuits together went from 8,441 to 687 nodes and 28,298 to 2,835 cards.
The previous model used only 277 nodes and 2,112 cards. Time a planned transient
on each design six times, using each permutation of the three methods once.
Include compilation, solve and the median of seven preparations for the reduced
methods. The median of the per-design paired wall-time ratios was 1.40× over
Full (1.22–1.83×), with wins in 114/120 pairs. The corresponding CPU ratio was
1.41×. Directly against the previous rule the wall-time ratio was 0.96×. The
additional taps cost a little simulation time. These timings are on a shared
machine.

To reproduce the clamp on the two default geometries, run

```sh
timeout -k 60 -s INT 3600 bazel test \
  //framework_tests/private/reduction/switch:switch_test \
  --test_arg=--scope=limit --test_output=all
```

Compare Full, Matched (the previous automatic choice on these switches) and
Automatic. On gf180mcuD the largest boundary error fell from 23.0 to 2.20 ppm,
and on sky130A from 490 to 12.3 ppm.

### Two switches on a wire

The high-side device in the failing
[buck stage](../../blocks/buck_stage/buck_stage.spec) has 550 fingers. On the
first failing condition, the drops in the two wires under uniform current had a
correlation of 0.961 across the fingers. A finger near the supply feed also
tended to be near the output feed. Even if the wiring loss for a uniform current
is right, concentrating the contacts at their mean voltage changes how the
device shares current among the fingers. Replacing the channels by the
individual resistances measured in Full and solving the linear network predicted
a 1,439 ppm change in drop for the previous model. The simulator measured 1,451
ppm.

An alternative [mesh](../../ledare/circuit/reduction/wiring/fit/balanced.rs)
preserves both the mean impedance matrix and the spread of channel voltages. As
in Bands, partition each channel's contacts by their drops when it alone carries
unit current shared equally among its fingers. Write `A[b,i]` for the fraction
of terminal group `i` in band `b`, `Z` for the impedance matrix of the bands and
`B = Aᵀ Z A` for the original group matrix. Averaging within each band loses
some variance.

For each channel, expand its own bands' drops about their mean by the ratio of
the original to the banded standard deviation. Let `D` be the correction to
`Z A`, zero on the other bands. Because `Aᵀ D = 0`, we can apply the correction
without changing the mean.

```text
L = I + D B⁻¹ Aᵀ
Z* = L Z Lᵀ
Z* A = Z A + D
Aᵀ Z* A = B
```

The transformation preserves reciprocity and positive definiteness. Accept it
only if the result can be built with positive resistors within the original
resistor count. Try up to eight voltage bands per channel, tapering to five if
necessary, with up to four for a body. Skip scaling a flat response and refuse
an expansion over 35%. Project the wiring capacitances using the transformed
responses, with the same passive interpolation and conservation checks as
before. The fit matches the spread under the selected drives. It makes no claim
to preserve every correlation or to bound the voltage error in operation.

Applying this mesh wherever possible **hurt all 16** of the isolated switches
whose Spokes model it changed in a 36-layout comparison. Choose by connectivity.
Where exactly two MOS devices each have at least 24 distinct internal channel
nodes on a shared wire, try the mesh on that wire and the devices' other channel
ends. This covers the two power switches in a half bridge. The fit accepts one
channel, one channel with its own body, or two channels. For one channel, try
Spokes if the mesh was skipped or refused. Both require more than 16 nodes on
the wire and at least 16 finger contacts at eight or more internal nodes per
channel group. In all other cases use the previous Ladder algorithm. Matching
protection, observation checks, the interior pass and the whole-circuit savings
test still apply. The private library calls this first pass `Distributed`. The
selection `Matched` now denotes that pass with the matching guard in automatic
sizing. The explicit Matched control in the experiments still uses Ladder.

The development panel had six sky130A and eight gf180mcuD buck stages. Each
supplied 45 high-side and 45 low-side operating points with two checks apiece.
The new rule agreed with Full on 2,520/2,520, including 14 failures, recovering
both disagreements above. The worst relative drop error across both sides fell
from 0.972% to 0.0730%. Of the 14 per-layout maxima, all six improved on sky130A
and two of eight on gf180mcuD. On gf180mcuD the largest high-side error rose
slightly, from 0.07279% to 0.07297%.

For switching, use the planned conditions closest to nominal and to slow, hot,
low supply. All 168 limits agreed and all passed. Repeat the TT pair with half
the maximum step and `reltol` of 10⁻⁶. The table reports the largest difference
from Full at the **same** solver settings. The tighter run reduced the error of
the new method relative to the old one in gate energy and both current measures
on all 14 designs. On the planned grid only three designs improved in gate
energy.

| Error | Planned, previous | Planned, revised | Tight, previous | Tight, revised |
| -- | -: | -: | -: | -: |
| Gate energy, % | 0.5214 | 0.5704 | 0.1045 | 0.0319 |
| Period average current, % | 0.01391 | 0.01292 | 0.00754 | 0.00269 |
| Period minimum current, % | 0.02563 | 0.02467 | 0.00862 | 0.00313 |
| Undershoot, mV | 9.65 | 9.14 | 1.262 | 0.506 |
| Switch node waveform, mV | 113.1 | 104.6 | 108.6 | 33.5 |
| Output waveform, mV | 0.128 | 0.121 | 0.119 | 0.049 |

Revisit all six switching warnings in the structural sweep, plus the gf180mcuD
warning in the earlier spec replay. The revised method still showed large
differences on the planned grid. Across the five inductor drift warnings the
largest difference dropped from 26.5 ppm to 0.039 ppm with the tighter settings,
then below 0.017 ppm with a quarter of the planned maximum step. At the sky130A
fast, cold, high-supply point the undershoot difference fell from 11.20 mV to
0.0013 mV and then 0.0019 mV. At the gf180mcuD fast, cold, low-supply point the
difference fell from 11.30 mV to 0.591 mV and then 0.582 mV. There the largest
instantaneous difference on the switch node still reached 25.3 mV. An accurate
peak measurement does not imply matching waveforms.

Finally, replay the whole structural sweep through the ordinary spec runner with
Distributed. Of the 32 distinct reduced layouts, seven switches and three buck
stages changed. Recheck all 21,771 compiled pairs. Now all 51,715 verdicts
agreed, including the 132 failures. Nine summaries changed worst condition. The
same five near ties reversed. The private comparison test still failed on two
buck stages. It flagged the previous six switching differences and a seventh at
the sky130A slow, cold, low-supply corner, where the inductor drift moved by
12.1 ppm against a 1,000 ppm limit.

### Another 24 buck stages

Fix that choice between the mesh and Spokes before drawing another 12 new
designs on each process. Change both devices' sizes and finger counts together
with wire, rail and output widths. Seven layouts failed to build. Ten on
gf180mcuD and seven on sky130A built and reduced. As above, check the device
cards and all analysis commands on both sides against Full, with the same
overrides and seeds. Each design gives 90 operating points. Check for positive
drop and for meeting the drop budget separately.

Both the previous and revised methods agreed with Full on **3,060 of 3,060
checks**, including 21 failures. Both kept the same order in all 132 comparisons
of the worst drop of one layout with another's on the same process, comparing
each side separately. The table gives relative errors in the drop itself. Take
the largest absolute relative error over conditions on each layout before
computing each median.

| Process and side | Previous median, % | Revised median, % | Previous maximum, % | Revised maximum, % |
| -- | -: | -: | -: | -: |
| sky130A high | 0.13405 | 0.00292 | 0.18267 | 0.00591 |
| sky130A low | 0.03185 | 0.05246 | 0.06533 | 0.06498 |
| gf180mcuD high | 0.01908 | 0.01321 | 0.05866 | 0.05871 |
| gf180mcuD low | 0.00569 | 0.00419 | 0.01078 | 0.00763 |

We wanted every drop within 0.1% and both the median and maximum, taking the
worse of the two sides on each circuit, to improve on each process. The first
target held across the panel, up from 10/17. The second held on sky130A. On
gf180mcuD the worst error rose from 0.05866% to 0.05871%. On sky130A the low
side became less accurate on five of the seven layouts. A passive realization
and accurate response to uniform current still leave room for error when the
devices switch or draw nonuniform current.

### Repeating the sizing comparisons

The
[structural sweep](../../framework_tests/private/reduction/replay/sweeps.bzl)
lists all 48 original selections. The
[power sweeps](../../framework_tests/private/reduction/replay/power.bzl) include
all 24 new switches and 24 new buck stages, including the geometries that did
not build. For example, put the following in a scratch package's BUILD file.

```starlark
load("//framework_tests/private/reduction/replay:power.bzl", "BRIDGES", "SWITCHES")
load("//framework_tests/private/reduction/replay:replay.bzl", "sizing_test")
load("//framework_tests/private/reduction/replay:sweeps.bzl", "structural_cases")

sizing_test(
    name = "header",
    block = "//blocks/power_switch",
    pdk = "sky130A",
    parameters = SWITCHES["sky130A"][6],
    tests = ["test_drop", "test_off_current", "test_gate_energy"],
)

sizing_test(
    name = "bridge",
    block = "//blocks/buck_stage",
    pdk = "gf180mcuD",
    parameters = BRIDGES["gf180mcuD"][11],
    tests = ["test_high_side_drop", "test_low_side_drop"],
)

case = structural_cases("sky130A", 0)["switch"]

sizing_test(
    name = "step",
    block = case["block"],
    pdk = "sky130A",
    parameters = case["parameters"],
    tests = case["tests"],
)
```

With the package at `scratch/power`, these commands first check the pairs of
plans and then run the measurements.

```sh
timeout -k 60 -s INT 3600 bazel test \
  //scratch/power:header_preflight //scratch/power:bridge_preflight \
  //scratch/power:step_preflight
timeout -k 60 -s INT 10800 bazel test --test_output=all \
  //scratch/power:header //scratch/power:bridge //scratch/power:step
```

These comparisons use the current automatic rule. To include all switching tests
on a buck stage, add `test_switching` to its tests. The 1% warning in the
comparison test can fail even when the two specs agree. The focused
voltage-clamp measurement and the spec comparison exercise different loads.

## 2026-12-21 — When the body joins partway along a rail

The seventh drift warning [in the structural sweep](#two-switches-on-a-wire) was
solver-sensitive too. With the slow, cold sky130A devices at low supply,
tightening to `reltol=1e-6` and halving the maximum step reduced the discrepancy
from 12.1 ppm to 0.019 ppm. At a quarter step it was 0.0044 ppm. Full itself
moved from 36.97 to 25.04 ppm.

### Switching on the 17 fresh buck layouts

The [DC comparison](#another-24-buck-stages) tested the original Automatic
against Distributed. With those same models, run the two planned switching cases
closest to nominal and to slow, hot, low supply on each of the 17 new layouts.
The switching plan covers the extremes of temperature and supply. The first
choice is TT at −40 °C and 2.97 V on gf180mcuD or 1.95 V on sky130A. The second
is SS at 125 °C and 2.97 V or 1.62 V respectively. Rerun the TT case with half
the maximum step and `reltol=1e-6`. This is also how the preceding 14-layout
experiment picked its two points.

Both models agreed with Full on all 204 planned and 102 tighter checks, all
passing. With Distributed three planned inductor drift errors exceeded 1% of the
1,000 ppm limit, all at the hot SS point. The largest was 25.72 ppm. At the
tighter settings the largest of the three discrepancies fell to 0.0264 ppm. At a
quarter of the planned maximum step it rose to 3.04 ppm. Drift did not converge
monotonically. At the tighter TT settings Distributed improved the gate energy
and both current measurements on **every** layout. The median of the peak
switch-node waveform errors fell from 19.65 to 2.59 mV. The largest such error
barely moved, from 116.25 to 116.24 mV.

Time the planned TT pulse, running all six orders of Full and the two models on
each design. Check repeat waveforms, and include compilation, one serial solve
and the median of seven separate model preparations on every reduced call.
Distributed beat Full in 100 of 102 pairs, with a median speedup of 1.79× across
the 17 per-layout medians (1.51–3.05×, CPU median 1.73×). The old rule reached
1.87×, and Distributed beat it in only 31 of 102 pairs. These shared-machine
measurements put a price on improving accuracy.

### Why the mesh failed to help the worst case

On gf180mcuD design 11 the largest high-side drop error survived even at DC. At
ff, −40 °C, 3.63 V and `reltol=1e-9`, Full lost 0.698753% of supply. Distributed
overestimated the drop by 587 ppm of the drop itself. Keep only the supply wire
at Full and that error becomes −6.3 ppm. Keep only the output wire at Full and
it stays at 588 ppm.

For this transistor the positive mesh fit failed, and Spokes needed a common
section of 0.674 Ω to couple the channel contacts to the body contacts. Yet one
ampere distributed over the channel produced just 0.554 V at the nearest channel
contact. A tree with that common section *before* all the contacts cannot
reproduce that voltage with positive branch resistances.

Instead, try a ladder with the body connected **partway along** the channel.
Group the channel contacts into up to eight voltage bands. For a rise ΔV in mean
voltage from one tap to the next under unit load, use ΔV divided by the
remaining current for the segment's resistance. Split the segment where the
channel voltage reaches the measured cross impedance in volts. A unit body
current traverses the whole prefix to this junction. Its voltage there is the
sum of the prefix resistances, which can exceed the voltage under unit channel
load. Start a second ladder at that voltage, tapering to fewer body bands if
needed. This preserves both mean impedances and their cross term. Use the same
three response coordinates as Spokes for capacitor placement.

A body junction can coincide with a channel tap or sit beyond the **mean**
channel drop. It must still be reachable on the ladder. Reject a set of body
bands if any segment is too small, then retry with fewer. This method inherits
the Spokes requirement for complete and varying diffusion geometry. So far only
gf180mcuD high-side buck rails have used this fallback on actual layouts. We
also let the earlier mesh retry a coarser partition if the voltage spread
correction is too large. A different band boundary can split a cluster that the
finer partition grouped together. Neither that retry nor the junction and taper
checks changed a model on the 286 existing inputs.

Compare three alternatives on the 11 earlier layouts that take this fallback.
All were on gf180mcuD, including five of the 17 above. Here they are development
data. One alternative retried the mesh with a single body group. Another
clustered the channel contacts using both voltage and diffusion geometry and
corrected their voltage spread and covariance with geometry. The table reports
maximum errors over the 11 layouts. The last two columns use the tighter TT
pulse.

| Fallback | High-side drop, % | Gate energy, % | Switch node, mV |
| -- | -: | -: | -: |
| Previous | 0.07297 | 0.12736 | 116.24 |
| Mesh, one body group | 0.00167 | 0.12058 | 113.11 |
| Tapped ladder | 0.00273 | 0.00798 | 8.52 |
| Tapped with covariance | 0.00225 | 0.00792 | 8.49 |

Choose the ordinary tapped ladder as the simpler of the two with small transient
errors. Reserve it for the single-channel, shared-body case on a paired switch
after both the mesh and Spokes fail. Applying it ahead of Spokes to isolated
switches was expensive in accuracy. Of 57 layouts with clamp measurements, 56
gave a reduced deck with both ladder variants. Across these the worst current
error grew from 20.5 ppm to 466 ppm with the ladder, or 410 ppm with the
covariance adjustment. Neither variant improved any of the 26 sky130A layouts.

### A fresh check of the fallback

Freeze this rule, then change switch sizes, finger counts and routing widths
together in another 20 gf180mcuD and six sky130A layouts. One gf180mcuD and four
sky130A layouts failed to build. The new fallback changed 15 of the other 21,
all on gf180mcuD. The six other reduced models stayed identical. Compare only
those 15 new pairs here. Verify the devices, commands, conditions and overrides
against Full on all 1,395 triples of simulations.

- All 2,700 DC decisions agreed, including one failure. All 210 pairs of
  worst-case drops retained their order, comparing the sides separately. The
  high-side error improved on all 15 layouts. Taking the worse of the sides on
  each layout, the median fell from 0.03887% to 0.00442% and the maximum from
  0.11070% to 0.00865%, below the 0.02% target.
- All 180 planned and 90 tighter switching decisions agreed. One TT drift error
  was 16.14 ppm on the planned grid. It fell to 0.0013 ppm and 0.0027 ppm on the
  two finer grids above.
- The table gives maxima at each precision. Peak waveform errors use linear
  interpolation on the union of the two time grids. With the tighter settings
  the new ladder improved both waveforms, gate energy, average and minimum
  current on all 15 layouts. On the planned grid only three improved in gate
  energy. There was no consistent improvement in drift.

| Error | Planned, previous | Planned, tapped | Tight, previous | Tight, tapped |
| -- | -: | -: | -: | -: |
| Gate energy, % | 0.2886 | 0.4204 | 0.1581 | 0.01146 |
| Period average current, % | 0.00811 | 0.00276 | 0.01036 | 0.00105 |
| Period minimum current, % | 0.00822 | 0.00591 | 0.01177 | 0.00137 |
| Undershoot, mV | 6.51 | 5.85 | 1.124 | 0.304 |
| Switch node waveform, mV | 131.59 | 54.79 | 131.95 | 9.47 |
| Output waveform, mV | 0.142 | 0.069 | 0.160 | 0.022 |

Across the 15 layouts, Full used 15,518 nodes and 49,831 cards. Distributed used
568 nodes and 7,260 cards and the new fallback took these totals to 793 and
7,695. Repeat the six timing permutations on the TT pulse as above. The tapped
models beat Full in 88 of 90 pairs with a median 1.69× speedup (range
1.57–1.98×, CPU median 1.69×). The previous fit reached 1.75×. The new model was
faster than that fit in only 22 of 90 pairs.

The [power sweeps](../../framework_tests/private/reduction/replay/power.bzl)
give all 26 inputs in `TAPPED`. For example, in the
[bridge comparison](#repeating-the-sizing-comparisons), also load `TAPPED`, use
`parameters = TAPPED["gf180mcuD"][16]` and add `"test_switching"`. That runs all
20 planned switching points as well as both drop tests. On this design the model
used 53 of the original 1,133 nodes and 546 of 3,592 cards. All 300 decisions
matched the ordinary spec runner's Full result with no comparison warning.

## 2026-12-21 — Loading an internal net through a child

The original request was to put the effects of a child's layout on a schematic
net inside a parent. A capacitor on the parent would cover only one of those
effects. Instead, choose which child extractions to reduce. Let the child load
the parent through its existing pins. There is no additional device to omit from
layout or to remove when switching back to Full.

### Trying it in scratch

The private
[replay helper](../../framework_tests/private/reduction/replay/replay.bzl)
accepts `"reduced"` alongside `"extracted"` and `"schematic"`. This spelling
belongs only to the experiment. The public variant rules are unchanged. The
following is a complete example for `scratch/header/BUILD.bazel`.

```bzl
load("//framework_tests/private/reduction/parent:domain.bzl", "domain_example")

package(default_testonly = True)

domain_example(name = "header")
domain_example(name = "header_sky", pdk = "sky130A")
```

```sh
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    //scratch/header:header_preflight //scratch/header:header_sky_preflight
timeout -k 60 -s INT 3600 bazel build //scratch/header:header_candidate
timeout -k 60 -s INT 3600 bazel test --test_output=all \
    //scratch/header:header //scratch/header:header_sky
```

The first command plans and compiles both sides without running the solvers. The
second builds just one candidate report. The third solves and compares both
sides. They share cached actions. The
[example](../../framework_tests/private/reduction/parent/domain.bzl) declares a
parent with a one-stage spec. Its comparison is equivalent to the following call
in the same package, with a different name.

```bzl
load("//framework_tests/private/reduction/replay:replay.bzl", "child_test")

child_test(
    name = "compare",
    block = ":header_domain",
    child_forms = {"controller": "extracted", "header": "reduced"},
    pdk = "gf180mcuD",
    tests = ["test_awake", "test_cycle"],
)
```

The schematic parent has no layout. Both sides start with the same extracted
children, including their annotations and LVS results. The
[adapter](../../framework_tests/private/reduction/replay/child.rs) changes only
temporary copies of the selected inputs, then runs the ordinary splice program.
The latter requires passing child LVS. The cell name and GDS hash identify the
**original** layout. LVS says nothing about the approximation. The report gives
the old and new counts for each requested reduction and calls out a fallback to
Full. A reduction that changes the parent's contents also changes its generated
name.

Run preflight before using that candidate. It checks the block under test, the
planned fixtures and conditions, the compiled index and the exact input of each
changed child. Device parameters and order, pin annotations, the partition of
terminals into wires, placed pin taps on those wires and total capacitance
between each pair of wires must agree. Parent probes may read its own schematic
nets. The comparison rejects observations inside a rewritten child and the other
internal measurement operations. Do not mix forms for fields that resolve to the
same extracted module name. A request that leaves all selected children
unchanged fails the comparison, so a fallback cannot masquerade as an accurate
reduction.

The [fixture](../../framework_tests/private/reduction/parent/domain.bench) reads
`DUT/sleep`, a gate driven by the extracted inverter. No port exposes it. The 45
operating points use a 1 mA load. Five transients measure the energy of a wake
cycle with a resistive load. These are maximum absolute differences from running
both children extracted.

| PDK | Switch nodes | Switch cards | Supply drop | Cycle energy | Verdicts agreeing | Full failures |
| -- | -- | -- | -- | -- | -- | -- |
| gf180mcuD | 176 → 35 | 444 → 114 | 39.0 nV | 0.166 fJ | 145/145 | 2 |
| sky130A | 729 → 35 | 2,566 → 179 | 103 nV | 0.0509 fJ | 145/145 | 0 |

### The downstream converter with two choices at once

The external `sar_adc_mismatched_after_layout` uses several simulation stages.
For this experiment take its saved splice inputs and its first-stage `test_sine`
requests. Use its own compiler, ngspice models, measurement code and spec
runner. The private `reduced_splice` tool can replay the existing `--parent`,
`--declarations` and `--child` arguments with a new `--out` path. This avoids
redeclaring the block. The comparison above is the in-tree reproduction of the
mechanism. The converter, its saved inputs and the following runs are external.

Here Full means that the array, driver and sampler are extracted. Keep the
comparator's own combination of child forms and the SAR logic schematic. The
parent already omits the stand-in capacitor in this configuration. All four
selections below start with this same parent.

- Reduce the CDAC to 503 of 3,053 nodes and 2,165 of 8,262 cards.
- Reduce the driver to 1,797 of 2,533 nodes and 5,679 of 7,084 cards.
- Do both, or leave both at Full. The sampler stayed at 148 nodes and 477 cards
  when separately offered for reduction. Selecting it as well left the two
  corresponding simulation plans identical.

Check all eight compiled requests for each of the four selections. Only the
intended child bodies, the parent's generated name and testbench name comments
can differ. The solver outputs below compare the original Full requests with
direct substitution of those same reduced child bodies.

At nominal supply, TT and 27 °C, take two warm-up conversions per session, then
13 measured conversions in each of the first seven sessions and six in the last
one. Compare the array and driver separately on the first two sessions. Run
their combination on all eight. Compare codes, then the state of all twelve
bits, the top plate and the held sample at the falling comparator clock.
Integrate the reference supply on the simulator's own grid for each measured
conversion.

| Reduced children | Codes agreeing | Bit decisions agreeing | Largest top change, LSB | Total reference energy change | Full / trial solver CPU |
| -- | -- | -- | -- | -- | -- |
| Array | 26/26 | 312/312 | 0.0000236 | −0.000219% | 1.10× |
| Driver | 26/26 | 312/312 | 0.0000383 | −0.0279% | 0.98× |
| Both | 97/97 | 1,164/1,164 | 0.0000225 | −0.0163% | 1.16× |

The driver contributed most of the reference energy difference on the two
sessions. Reducing the driver alone did not save CPU there. With both reductions
the eight solves took 19,026 CPU seconds against 22,069, a 13.8% saving. Summed
solver wall times were 25,535 s and 28,980 s on a shared machine. These figures
exclude preparation and are single runs.

All eleven sine readings agreed on pass or fail. Both runs failed the upper code
check at 4,095 against a maximum of 4,094. Seven readings were identical,
including gain (0.987148) and SINAD (71.016 dB). Power went from 2.591543 to
2.591212 mW. The maximum decision error went from 0.380082 to 0.380109 LSB. The
largest shift of the last comparator output edge relative to its clock was 0.167
ps when present. The DAC settling margin uses the first sample back inside 0.25
LSB after the last excursion. A bit's margin could move by one 100 ps step, even
though the least margin over the twelve bits in each word changed by less than
0.001 ps. This is one sampled sine test. It does not measure transition
locations or qualify the other stages of the converter spec.

Repeat the two-child run from the spliced parent through ordinary planning,
compilation and measurement. All 34 saved vectors agreed sample for sample with
direct substitution in all eight sessions (1,372,642 time points in total). The
eleven readings again gave the same decisions as Full, including the clipping
failure. This second run used 19,602 CPU seconds and 29,886 summed wall seconds.
Against the same Full run, CPU time fell by 11% and wall time rose by 3%. The
repeat supports the electrical comparison, but the elapsed times do not
establish a speedup for the whole converter.

## Holding the measurement wire

The common-mode loop in `fd_ota` is measured by opening `DUT/M11.g`. On the
GF180 extraction the compiler splits `cm`, with `cm.t6` and `cm.t7` on the
device side. The ordinary sizing model moved the split to `cm.t6` with no wire
left on the device side. On SKY130 it lost five device-side nodes. Checking only
that the path still compiles would miss both changes.

In the private
[sizing comparison](../../framework_tests/private/reduction/replay/replay.bzl),
`observations = True` takes the paths from a schematic plan and resolves them on
the extracted DUT with the compiler's own probe and terminal walks. It holds
every node connected by wiring resistors to any requested tap or break. It can
still move the far ends of coupling capacitors on other wires. The placement
check compares resistor cards, capacitors with both ends on held nodes, device
contacts and, for each break, the split node, separated subtree and the card
names and terminal positions moved by the cut. A test deferred until layout
contributes no paths to the schematic plan. Preflight repeats the check on both
actual post-layout plans and rejects a changed measurement wire even in that
case. The schematic stage costs one additional planning pass. The action graph
for the example below had one layout, one extraction and no solver action for
preflight.

As a check of name resolution alone, run the verifier with the same original
plan on both sides. It resolved the voltage probes in 2,332 calls across ten
plans, including probes inside a child of the downstream comparator. It also
resolved the breaks in 5,625 calls across 25 amplifier plans. These counts
include repeated measurements at different biases. Only the loop experiments
below compare electrical results here.

### Measuring the common-mode loop

Compare Full with the ordinary and protected sizing models over all 225 AC
conditions of each layout. Take the falling unity crossing of the broken-loop
response, interpolate in log frequency, and unwrap the phase as in the
[block measurement](../../ledare/spec/measurements/library/broken_loop_gain.py).
The table gives peak absolute differences from Full. The last column counts
conditions with a smaller phase error after protecting the wire.

| Layout | Nodes, Full / ordinary / protected | Phase, ordinary (°) | Phase, protected (°) | Unity frequency, protected (%) | Improved |
| -- | -- | -- | -- | -- | -- |
| GF180 | 564 / 419 / 420 | 0.0001193 | 0.0000497 | 0.0000361 | 225 |
| GF180 resized | 564 / 419 / 420 | 0.0001181 | 0.0000505 | 0.0000364 | 225 |
| SKY130 | 2,035 / 1,037 / 1,041 | 0.0000474 | 0.0000297 | 0.0005000 | 148 |

Both sizing models agreed with Full on all 675 decisions at 60°. The lowest Full
margin was 65.16°, so these cases say little about decisions right at the limit.
Protection preserved each actual split. It added one node on GF180 and four on
SKY130. On SKY130 the worst unity frequency difference rose slightly from
0.000497%. One pass over those 225 SKY130 conditions took 2,106 s for Full,
1,825 s for protected and 1,397 s for ordinary. The runs shared the machine and
were not interleaved.

On the resized GF180 case, replay the six tests below through the ordinary
Ledare compiler, solver and measurements. All 3,287 checks in 1,490 paired
simulations passed on both sides. The 225 phase margins in each report agree
with the separate AC experiment to within 5 × 10⁻¹⁴ degrees. This also covers
the dynamic limits on the common-mode transient that the first replay omitted.

To try it, put this in a fresh scratch package. Run the `:loop_preflight` test
there first, then `:loop`. Internal voltage probes and loop breaks are the only
supported internal observations. Omit `observations = True` for a test without
either. This path uses the general wiring model.

```starlark
load("//framework_tests/private/reduction/replay:replay.bzl", "sizing_test")

package(default_testonly = True)

sizing_test(
    name = "loop",
    block = "//blocks/fd_ota",
    observations = True,
    parameters = {
        "input": {"w": {"nm": 20400}},
        "load": {"w": {"nm": 3000}},
    },
    pdk = "gf180mcuD",
    tests = [
        "test_frequency_response",
        "test_operating_point",
        "test_slewing",
        "test_offset",
        "test_common_mode_loop",
        "test_common_mode_loop_gain",
    ],
)
```

The manual
[loop comparison](../../framework_tests/private/reduction/amplifier/loop_test.rs)
samples five cases per process on the two default layouts. The second command
runs all 225 on each. Both include the unprotected control.

```sh
d=//framework_tests/private/reduction/amplifier:loop_test
timeout -k 60 -s INT 3600 bazel test --test_output=all "$d"
timeout -k 60 -s INT 18000 bazel run "$d" -- --scope=all
```

## A long bank of gates behind one contact

The converter's codes agreed, but most of the difference in reference energy
came from the driver. Look at that child on its own. Use the same downstream
checkout and GF180 extraction as in
[the parent experiment](#the-downstream-converter-with-two-choices-at-once).
Keep every extracted device. Compare the previous automatic choice, the revised
choice and Full on the driver's own post-layout plan.

### A problem hidden by a passing limit

There are 45 operating conditions and seven distinct transients per condition.
Compile the 360 planned calls on each side. Check that the 315 distinct solves
give the requested simulator inputs, then run the original measurement and
report code. In both comparisons all 3,016 readings and 68 summaries passed. The
1% check flagged two collections under the original reduction. Three individual
members exceeded the threshold.

- At FF, −20 °C, 3.63 V, two of the six metered conversions lost 1.86 and 5.01
  pJ of reference energy. The latter is only 0.166% of 3,026 pJ, but 2.75% of
  the scale used to check the overhead floor. The ideal switching energy cancels
  in the comparison.
- At TT, −20 °C, 3.3 V, the first conversion with late control edges had 99.29
  mV of positive pin overshoot against 95.69 mV in Full. The limit was 300 mV.
  With relative tolerance tightened from 0.001 to 0.000001 the discrepancy grew
  to 3.95 mV. Reducing the maximum step from 200 to 12.5 ps at that tolerance
  still gave 3.94 mV.

Restore parts of the extraction at the tighter tolerance and the original
maximum step. Keeping all twelve output wires left the discrepancy at 3.95 mV.
Keeping all bit-driver gate wires brought it down to 0.0021 mV. Restoring just
the gate wire of the most significant pull-up brought it to 0.0060 mV.

That wire has 199 nodes and 265 resistors. It drives 132 gate contacts. Relative
to the named root, the transistors driving the wire lie on a different branch
from the gate bank. The joint fit to bands of contacts could not give a passive
mesh. Falling back to one mean for the gates put them all at the same voltage
during switching.

### A separate ladder

Try [a ladder for the gate branch](../../ledare/circuit/reduction/wiring/fit.rs)
just before the fallback to one mean. Keep the existing fit for all other
contacts. Require one gate group with at least eight nodes and one or more other
groups, each at a single node. Ground the root and apply unit current
distributed over the gate contacts. With positive resistances, every node in a
component receiving current rises above zero. Require exact zero at the other
contacts and reject any edge away from the root crossing between zero and
positive responses. This checks separation in the resistive network. The
capacitors can still couple the branches.

Use the earlier ladder construction, preserving the mean drop in each band for
that current distribution. Move capacitor endpoints with the weights from their
own side. Try up to eight taps, at most one per three gate nodes, and try fewer
when a segment is too small or the two sides together exceed the wire's normal
budgets. Keep the single mean if there is no useful split. The choice uses the
extraction and the terminal roles. It needs no waveform or stimulus.

With two, four, eight and twelve taps the overshoot error was 0.998, 0.266,
0.0811 and 0.0459 mV respectively at the tighter tolerance. Choose eight before
drawing more layouts. This adds seven nodes and thirty cards to the previous
driver model. The revised model has 1,804 nodes and 5,709 cards against 2,533
and 7,084 in Full.

### A fresh check on the driver

Fix twelve changes to the downstream driver before laying them out. Four use 88,
116, 145 or 176 pull-up fingers on the most significant bit at 10 µm per finger.
Two keep 132 fingers but use 6 or 8 µm per finger. Two change wire, rail, pin
and supply widths to 2 or 5.6 µm. Two change the drivers of both largest bits
together and two change the devices controlling the pull-up. All twelve drew,
gave distinct extractions and exercised the new ladder. In total Full had 30,167
nodes and 84,574 cards. The previous choice kept 20,820 and 66,349, the revised
one 20,904 and 66,703.

Run six planned transients on each layout. Use late at TT cold, metered at FF
cold, rejecting at FF room, keeping at TT room, early and least at SS hot. Cold,
room and hot are −20, 27 and 120 °C. Supply factors are 1 for TT, 1.1 for FF and
0.9 for SS. Repeat late at the tighter tolerance. Check the compiled requests
outside the changed wiring and compare voltages, energy, settling and sampled
top-plate values using the same inputs on all three circuits. The table gives
absolute differences from Full. Take each layout's largest difference before
summarizing across layouts.

| Quantity | Previous median | Revised median | Previous maximum | Revised maximum | Improved out of 12 |
| -- | -- | -- | -- | -- | -- |
| Late first overshoot, mV | 1.088 | 0.0258 | 3.661 | 0.0984 | 11 |
| Late first overshoot, tighter, mV | 1.182 | 0.0335 | 3.963 | 0.0830 | 10 |
| Metered reference energy, pJ | 4.495 | 0.0988 | 26.119 | 0.516 | 12 |
| Sampled top, LSB | 0.000422 | 0.0000206 | 0.003974 | 0.000381 | 12 |
| Peak pin waveform difference, mV | 33.10 | 3.76 | 56.74 | 14.62 | 12 |
| Settling, ns | 0.151 | 0.0246 | 0.200 | 0.200 | 8 |

Both reductions agreed with all 3,036 planned scalar limit decisions including
three failures and all 336 tighter decisions including one failure. These are
selected checks reconstructed from the traces. Only the original layout got the
complete driver spec replay. Including compilation and charging preparation on
each run, the revised circuit was faster on 52 of 72 wall times and all 72 CPU
times. Median ratios were 1.12× and 1.14×. The previous choice gave 1.15× and
1.16×.

### Back on the original driver

The revised choice cleared both collection warnings. On the planned grid the
overshoot change was 0.0773 mV. At the tighter tolerance it stayed between
0.0808 and 0.0824 mV at 200, 50 and 12.5 ps maximum steps. Across all 315
distinct cases the largest change in metered reference energy was 0.1122 pJ.
Over 11,340 bit windows the sampled top moved at most 0.000145 LSB and settling
by up to 0.200 ns. A voltage maximum taken anywhere on the trace can still be
more sensitive. The worst pin waveform difference was 24.41 mV. On that stimulus
the change fell to 0.392 mV just by tightening the tolerance, and to 0.440 mV
when also dividing the maximum step by nine. In the case with the largest
settling discrepancy, tightening the tolerance and dividing the maximum step by
sixteen brought it down to 0.0101 ns.

Some of the finest runs did not reach the stop time. In four cases the Full
transient failed at a 12.5 ps maximum step. Discard incomplete traces. At 200/9
ps and the tighter tolerance the worst metered stimulus gave 5.09 pJ of error
with the previous circuit and 0.111 pJ with the revised one.

Timing the original 315 solves against a second set run hours later gave 0.77×
median wall speed and 1.04× CPU. Repeat all seven stimuli in five conditions
with a fresh compile and solve, once in each execution order. Use TT at room
temperature and nominal supply, SS and FS hot at low supply, FF and SF cold at
high supply. Check every trace against the earlier solve of the same model. Add
the entire median preparation cost of 74.6 ms from eleven runs to each reduced
timing. The revised model won 57 of 70 wall and 69 of 70 CPU comparisons. Take
the median of the two ratios for each condition and stimulus. The median of
those 35 values was 1.16× wall and 1.13× CPU. The sums gave 1.14× and 1.12×.
This is a modest saving on the driver in isolation.

### Back in the converter

Repeat the eight sessions of the
[parent sine test](#the-downstream-converter-with-two-choices-at-once) with the
same reduced array and the revised driver. Use the downstream splice, compiler,
solver and measurements. Check the frozen model against the private child
selector and check the compiled requests outside the two child bodies as before.
Use the same Full run for both comparisons.

| Difference from Full | Previous driver | Revised driver |
| -- | -- | -- |
| Total reference energy | −0.01625% | −0.000538% |
| Worst reference energy per word, pJ | 0.779 | 0.0283 |
| Worst sampled top, LSB | 0.0000225 | 0.0000183 |
| Worst held sample, LSB | 0.000171 | 0.0000236 |
| Worst last comparator edge relative to the clock, ps | 0.167 | 0.0109 |

All 97 codes, 1,164 bit decisions and eleven spec outcomes agreed again,
including the upper code failure. Individual DAC settling margins still moved by
up to one 100 ps step. The lowest margin within each word moved by less than
0.001 ps. The sine report's power estimate moved by 11.1 nW on 2.592 mW.

The eight revised solves used 19,934 CPU seconds against 22,069 for Full, a 9.7%
saving. Summed solver wall times were 31,040 s against 28,980 s. These ran at
different times on a shared machine. The reason to keep the extra seven nodes is
the improvement in reference energy. Even in this long test we have no reliable
wall time saving for the whole converter.

## 2026-12-21 — Choosing the narrowest passing switch

Would an agent pick the same device if it sized on reduced extractions? Use the
previous current sweep to put the drop limit near the middle of each new grid.
Freeze the grids and compare all sizes, including failures. Leave the channel
length, finger count, wiring and requirements alone. Step each finger by 10 nm.
Every width drew, extracted and passed LVS.

| PDK | Fingers | Total width range, µm | Full nodes | Reduced nodes | Cards, Full → reduced |
| -- | -: | -- | -: | -: | -- |
| gf180mcuD | 50 | 218–226 | 176 | 35 | 444 → 114–115 |
| sky130A | 120 | 504–523.2 | 729 | 35 | 2,566 → 179 |

Run the block's own drop, off current, gate energy and area tests on both sides.
Each layout had 90 operating points and ten gate transients. All 3,400 pairs
agreed on analysis commands, conditions, seeds and active device overrides. All
6,834 checks agreed, including nine failures per process. Each failure was a
drop over budget. The maximum absolute drop difference was 0.027 µV on gf180mcuD
and 0.111 µV on sky130A. The respective gate energy errors stayed below 0.767 fJ
and 0.235 fJ.

The **first passing width in each grid** was the same. Subtract the worst drop
from its limit at the critical corner. Negative margins fail.

| PDK and corner | Width, µm | Full margin, µV | Reduced margin, µV |
| -- | -: | -: | -: |
| gf180mcuD, SS, 125 °C, 2.97 V | 222 | −17.472 | −17.470 |
|  | 222.5 | +45.804 | +45.806 |
| sky130A, FS, −40 °C, 1.62 V | 513.6 | −23.403 | −23.476 |
|  | 514.8 | +7.278 | +7.204 |

Rank each width by its least signed fractional margin across all its checks. For
this experiment divide the margin by the larger magnitude of the measured value
and its finite limit. Count a zero value at a zero limit as zero. All 136 pairs
on each process kept their order. Repeat the ranking using the smallest
`relative_margin` recorded in the report. All pairs still agreed between Full
and reduced. The two rankings test different things. With the report's scale,
the smallest margin on every passing switch was on the check that gate energy is
nonnegative. The grid brackets a crossing. It cannot tell us the optimum between
points or at other finger counts.

As a separate comparison, run the same sweeps at schematic level. The schematic
passed **every width**, picking 218 and 504 µm. Each of those choices failed
after layout. There were 18 false passes and no false failures among the 6,800
common checks. Area has no schematic measurement. Across all 765 drop
measurements per process the schematic underestimated drop by 20–24% on
gf180mcuD and 29–44% on sky130A, relative to Full. This comparison includes all
the differences between a schematic and an extracted switch, including the
treatment of the fingers. It does not isolate wire resistance.

### Cost of confirming a choice

Measure the complete paired post-layout sweep once with three Bazel jobs. Use
the execution log's `executionWallTime` for the Ledare actions. There were 13
shared actions per size, covering parameter evaluation, schematic generation,
placement and routing, fill, extraction and LVS. Charge them once to each
proposed workflow. Each side added 57 actions per size, including building the
DUT, planning, compiling, 40 solver sessions, extracting measurements and
writing the report. All 4,318 Ledare actions ran. All 2,720 solver session
identifiers were distinct. Exclude tool builds, Bazel analysis and the
comparison tests themselves.

These are sums of action durations, in seconds, on a shared machine. The two
arms ran interleaved. The table estimates the work for each strategy from those
actions. It cannot predict elapsed time with parallel jobs. The first column is
included in each of the other three.

| PDK | Shared | Full at all 17 | Reduced at all 17 | Reduced plus two Full checks |
| -- | -: | -: | -: | -: |
| gf180mcuD | 53.8 | 212.3 | 188.3 | 204.1 |
| sky130A | 59.0 | 4,617.8 | 2,884.4 | 3,437.5 |

The two Full checks repeat every measurement at the selected width and the next
narrower one, using their existing layouts and extractions. This cost 3.9% less
work than Full throughout on gf180mcuD and 25.6% less on sky130A. On the smaller
extraction most of the saving went into confirmation. Even before that
confirmation, one gf180mcuD size took longer with reduction. For the 17 widths
the median speedup on just the solver sessions was 1.13× on gf180mcuD and 1.60×
on sky130A. Adding preparation and reporting gave median per-width ratios of
1.17× and 1.60×. Including the 13 shared actions for each width as well, from
parameter evaluation through layout, extraction and LVS, gave 1.12× and 1.58×.

For comparison, repeating every size with a reduced measurement within 0.1% of
its review scale of a limit would send back one point per process. That was the
failing 222 µm size on gf180mcuD and the passing 514.8 µm size on sky130A. Both
choices survived. Such a screen can miss either neighbour and cannot certify the
result.

### Repeating the width sweep

Put the following in `scratch/widths/BUILD.bazel`. The
[macro](../../framework_tests/private/reduction/replay/widths.bzl) keeps all
pools in scratch. Each sizing test verifies its two plans and reports. The
[choice check](../../framework_tests/private/reduction/replay/widths.py)
compares the Full and reduced rankings. It also reads the schematic reports to
count false passes and failures and find the first passing width.

```starlark
load("//framework_tests/private/reduction/replay:widths.bzl", "width_cases")

width_cases(name = "pick")
```

```sh
timeout -k 60 -s INT 21600 bazel test --test_output=all //scratch/widths:pick
```

For just one post-layout comparison, use `//scratch/widths:pick_s09` for the
first passing sky130A size or `//scratch/widths:pick_g08` for the last failing
gf180mcuD size.

## 2026-12-21 — Following current through both sides of a switch

A wide switch can put most of its current through the fingers nearest the
supply. If the same fingers are also nearest the load, both wires favour the
same path. A reduction that tests one wire at a time can miss this.

Consider the low side of `BRIDGES["sky130A"][9]`, at point 29 of the low-side
drop test. The 94 fingers span a ground rail and the switch node. With
`reltol=1e-9`, Full lost 0.937111% of the supply. The two fitted meshes lost
0.936502%, a relative error of −650 ppm. Keeping the original ground rail left
−655 ppm. Keeping the original switch node instead left −70.6 ppm. Restoring
both wires while still reducing the gates brought the error below 0.002 ppm.

As a diagnostic, replace each channel by its own Full operating-point voltage
divided by its current and solve the resulting resistor network. That predicts
−653 ppm. Giving identical resistance to every finger, 0.9462 Ω for the 94 in
parallel, predicts −669 ppm. With that same load and just one wire at a time,
shorting the other wire in both models, the errors were **+18.4** and **+18.2**
ppm. Even their sign was misleading.

### A second load on the same fit

The [joint fit](../../ledare/circuit/reduction/wiring/joint.rs) uses neither
operating-point data nor a transistor model. After fitting the wires separately,
use the original device cards to pair each channel's two contacts. Require a
mesh on the one-channel rail and another on the common wire with both switches.
Require every contact in each corresponding group, with no finger at the wire's
root. Reversing source and drain makes no difference. Adjust only the individual
rail. This keeps the other switch's fit independent.

1. Drive each group uniformly with one ampere. Sum the mean drops on the two
   wires to get a resistance $R$. For $N$ fingers, put a resistor $N R / 2$
   across each finger's contacts. Inject one ampere between the two wire roots
   and compare the voltage on the two networks. The resistors exist only for
   this calculation.
2. If the reduced network underestimates that resistance by more than 5 ppm,
   increase the cost of uneven current. Let $f_i$ be the fraction of fingers
   attached to channel tap $i$ on the rail. Add `t (diag(1/f) − 11ᵀ)` to the
   channel part of its impedance matrix, with `1` the all-ones vector. Leave the
   body and cross terms alone. This correction annihilates $f$, so the
   uniform-drive drops and the earlier capacitor interpolation for that drive
   still apply.
3. At unit current the extra loss for a fixed distribution $I$ is
   `t ∑ᵢ (Iᵢ − fᵢ)² / fᵢ`, always nonnegative. At the physical solution the loss
   is stationary under redistributions, so the sum is also the derivative of
   resistance with respect to $t$. Use up to four Newton steps with a ceiling of
   15% of the mean rail resistance. At each step invert the proposed impedance,
   try to realize it with the original mesh edges and check the impedance again.
   Halve the step if necessary. Accept only positive, representable resistors
   and a smaller absolute load error. Refuse a step if an existing conductance
   is within $10^{-12}$ of zero relative to the smaller terminal diagonal. Check
   both orientations of a mutual edge.

The scalar correction preserves the uniform drive. It cannot match arbitrary
transistor currents or certify high-frequency behaviour. The seven sky130A
stages drawn from `BRIDGES` determined the load. With one eighth, one quarter
and one half of $R$ in parallel across the fingers, the peak errors across both
sides were 0.01032%, 0.00576% and 0.00382% respectively. One quarter was
slightly better on the high side. Across all **13** development layouts the
chosen half-load gave a peak error of 0.00466% against 0.06498% with the earlier
fit.

### Trying new contact arrangements

Freeze that rule, then try the 24 new sky130A layouts in `CONTACTS` in
[power.bzl](../../framework_tests/private/reduction/replay/power.bzl). Vary both
switches and all three wire widths. Nine failed to draw. All 15 distinct
extractions changed. The target was less than 0.02% relative error on both drops
at all 45 operating points per side, the same decisions and the same ordering by
worst drop. The table gives absolute relative errors in percent. Take each
layout's worst error over conditions before aggregating.

| Layouts | Fit | Worst high side | Worst low side | Median worse side | Worst of either side |
| -- | -- | -: | -: | -: | -: |
| 13 earlier | Separate | 0.00956 | 0.06498 | 0.05246 | 0.06498 |
| 13 earlier | Joint | 0.00466 | 0.00318 | 0.00314 | 0.00466 |
| 15 new | Separate | 0.05030 | 0.07445 | 0.05041 | 0.07445 |
| 15 new | Joint | 0.05030 | 0.00442 | 0.00339 | 0.05030 |

The low side improved on all 15. Eight high sides improved. The remaining seven
tied, including the one miss on the 432-finger high side of
`CONTACTS["sky130A"][7]`. Its rail used a tree. All 2,700 drop checks agreed and
passed. All 210 comparisons of worst drop kept their order. On the 13 earlier
layouts all 2,340 checks agreed, including eleven failures.

Repeat the switching test at TT, −40 °C and 1.95 V and at SS, 125 °C and 1.62 V.
Also repeat TT with `reltol=1e-6` and half the maximum step. Across the 15 new
layouts, all 180 planned and 90 tightened verdicts agreed. The six warnings for
Joint on the planned grid were all inductor drift. All six differences fell
below 0.078 ppm on that tighter setting or its SS equivalent and below 0.022 ppm
at a quarter of the planned maximum step. Improvements depend on the measurement
and resolution. Peak planned gate energy error changed from 0.721% to 0.717%,
while the median rose from 0.279% to 0.308%. On tighter TT every layout
improved, the peak from 0.00711% to 0.00425%. The peak switch-node discrepancy
on that grid rose from 0.555 to 0.592 mV.

Run TT six times per layout, once in each order of the three methods. Include
preparation, compilation and solving as in the previous timing comparisons.
Against Full the separate and joint fits each won 84 of 90 pairs. The median of
layout medians was 2.86× and 2.80× respectively. The 432-finger case accounted
for all six losses for each method. Joint took about 2.7 times as long as Full
there.

### A simpler way to keep the mesh

On that outlier try eliminating the two branch points in the rail tree, then
applying the same correction on the resulting terminal network. The high-side
error fell to 0.0130%. The same experiment on 36 fresh layouts in `TREES` gave
33 builds. Only four changed, all on sky130A. Two improved and two regressed.
The worst error fell from 0.0413% to 0.0302%, still above the target. Matching a
single load could overshoot at another load. We dropped that approach.

Instead, before falling back to a tree, try fewer bands of body contacts. The
[mesh](../../ledare/circuit/reduction/wiring/fit/balanced.rs) first tries eight
through five channel bands at the ordinary four body bands. If none works, retry
with three, then two body bands. Require at least two occupied body bands on a
retry. The earlier single-band experiment lost too much of the body's transient
response.

Of 97 existing inputs this changed just the five problem layouts above. These
are now development cases. All five improved. The largest error over both sides
went from 0.0503% to 0.00355%. The high side alone reached 0.00221%. All 900
drop checks and 20 comparisons of worst drops agreed. The 60 planned and 30
tighter switching decisions agreed. Both planned drift warnings fell below 0.012
ppm on the two finer grids. Peak gate energy error on the tighter TT run fell
from 0.00425% to 0.000783%. With the retries all 30 TT timing pairs beat Full.
The median speedup was 2.82× and the 432-finger case went from the slowest to
2.71× as fast as Full.

Also check the 22 sky130A layouts from `TREES` that changed when testing the
joint load alone, before retrying fewer body bands. All 3,960 drop limits and
462 pairwise comparisons agreed with Full. The median of the per-layout worst
errors over both drops fell from 0.0331% to 0.00283%. Nineteen of 22 improved,
but the worst case was still 0.0413%. This includes the layouts used to diagnose
the tree fallback.

The two planned switching conditions and the tighter TT run gave 264 and 132
decisions respectively, with no disagreements. Planned review warnings went from
nine to ten. On the tighter run the peak energy error fell from 0.00694% to
0.00399% and the peak drift discrepancy rose from 0.100 to 0.106 ppm.

All 19 warnings were for period-to-period drift. Repeat each flagged condition
with half and a quarter of the maximum step and `reltol=1e-6`. The largest
discrepancies at those step bounds were 0.0276 and 0.0236 ppm with the separate
fit and 0.106 and 0.0303 ppm with Joint. These maxima cover 37 of the 38
comparisons. On `TREES[5]`, the separate fit ran out of its 720 s budget at the
quarter-step setting on the cold TT case. The last reported simulation time was
about 1.445 µs of 3 µs.

### Comparing with Full on 31 more layouts

We next fixed both the joint load and the body-band retry. The 48 new
`BODY_BANDS` designs varied both switches and the three wire widths. We chose
them before drawing and concentrated on wide high-side switches. Sixteen of the
40 sky130A and one of the eight gf180mcuD layouts failed to draw. None of the 31
builds used the additional body-band retry. So this panel tests the joint load
and its fallback to the previous model. It provides no evidence on the accuracy
of the retry itself.

Compare both reductions with Full at the same 90 DC conditions on each layout.
Verify the analysis commands, seeds and active device overrides on all 2,790
triples. For each layout take the largest absolute relative error over the two
drops and all conditions, in percent.

| Process | Layouts | Separate median | Separate worst | Joint median | Joint worst |
| -- | -: | -: | -: | -: | -: |
| sky130A | 24 | 0.04336 | 0.08251 | 0.00325 | 0.00461 |
| gf180mcuD | 7 | 0.00486 | 0.00557 | 0.00486 | 0.00557 |

All 24 sky130A layouts improved. The seven gf180mcuD models were unchanged.
Every layout was within the 0.02% goal. Both methods agreed with Full on all
5,580 limits, including 48 failures. Sorting each process by worst high-side and
low-side drop also preserved all 594 pairwise comparisons. The improvement is in
the accuracy of the predicted margin. It would be invisible in a count of
changed verdicts on this panel.

### Can a resistor test predict which models to decline?

For each switch, let $Z$ be the sum of the two matrices of contact voltages per
unit finger current with the rail roots grounded. For identical probe resistors
$r$ across the $N$ fingers, the effective resistance is `(1ᵀ (Z + rI)⁻¹ 1)⁻¹`,
using the identity matrix and an all-ones vector.

Compute the matrices independently with sparse grounded solves on Full and each
emitted network. Set `r = ρ N R`, using Full's uniform-current resistance $R$
above. The fit itself uses just `ρ = 0.5`. For a diagnostic, flag a switch if
**any** of eleven loads (0.25, 0.375, 0.5, 0.75, 1, 1.5, 2, 3, 4, 6 and 8) gives
a relative error of at least 200 ppm. Compare with the same threshold on the
worst measured drop across its 45 bias conditions. The synthetic loads share a
linear model. Treat the two switches on one layout as related observations.

We chose the range after seeing the first 45 of 50 sky130A development layouts
and recorded the predictions on the 31 additional layouts before running their
DC tests. The earlier 50 include the five layouts used to choose the body retry.

| Layouts | Fit | Switches | Over 200 ppm in simulation | Flagged | Missed |
| -- | -- | -: | -: | -: | -: |
| 50 development | Separate | 100 | 49 | 76 | 0 |
| 50 development | Joint with retries | 100 | 0 | 0 | 0 |
| 24 additional sky130A | Separate | 48 | 22 | 41 | 0 |
| 24 additional sky130A | Joint with retries | 48 | 0 | 0 | 0 |
| 7 additional gf180mcuD | Either | 14 | 0 | 12 | 0 |

For the 48 new sky130A switches the rank correlation between this estimate and
the measured error fell from 0.955 with the separate fits to 0.065 after the
correction. On gf180mcuD we would have rejected 12 of 14 good switches. The
worst measured error there was only 55.7 ppm. Keep the resistor test as a
diagnostic. In particular there are no measured failures of the corrected model
here from which to estimate its false negative rate. This test gives no bound on
switching accuracy or runtime.

### Where the second attempt matters

To exercise the body-band retry, take the five development cases that needed it.
For each, make seven variants. Vary mainly the low-side dimensions in two, the
high-side dimensions in two, finger counts in two and wire widths in one. These
35 new sky130A layouts are in `NEIGHBOURS`. They all drew. We chose the
neighbourhoods to provoke retries. Their frequency here says little about how
often a new block would need one.

Fifteen models were unchanged. On the other 20 the new fit kept **more**
elements on fewer nodes. It added 48 to 54 cards per layout and saved an
additional one to four nodes. The 20 layouts went from 61,261 nodes and 221,343
cards in Full to 977 nodes and 16,133 cards. All five families contributed at
least three new examples.

As in the previous comparison, measure both on-state voltage drops over 90
operating points per layout. Check that Full, Joint and Joint with the retry
used the same conditions, simulator commands and device overrides. For each side
take the largest absolute relative error on each layout.

| Side | Joint worst | With retry worst | Layouts improved |
| -- | -: | -: | -: |
| High | 0.05199% | 0.00222% | 20 of 20 |
| Low | 0.00393% | 0.00393% | 7 of 20 |

The high-side improvement cuts the worst error over both sides from 0.0520% to
0.00393%. The median of the per-layout maxima falls from 0.0356% to 0.00244%. On
the low side, three worst errors rose, each by less than $10^{-12}$ percentage
points, and ten stayed exactly the same. No individual low-side measurement
changed by as much as one part per billion between the two fits. Both fits
ranked all 190 pairs correctly on each side. All 3,600 limits passed in all
three versions. This group says more about the predicted margin than about
detecting failures.

At cold TT high supply and hot SS low supply, both fits agreed with Full on all
240 switching limits. The retry lowered the largest discrepancy in gate energy
from 0.890% to 0.886% and the largest discrepancy in drift from 46.8 to 36.1
ppm. There were 11 review warnings before the retry and 12 after it. At cold TT
with half the maximum step and `reltol=1e-6`, all 120 decisions agreed. The
maximum gate energy error fell from 0.00435% to 0.000873%. The peak drift error
rose from 0.106 to 0.122 ppm and the peak switch-node voltage difference from
0.472 to 0.505 mV.

We timed one cold TT transient, running all six orders of the three models on
each layout. Charge each run for compilation and solving, plus the median of
seven preparations for each reduced model. We checked the settings and device
overrides against Full in all 1,980 triples, including the 120 timing repeats.
Both fits beat Full in all 120 timed comparisons. The median of the per-layout
median ratios was 2.74× for Joint and 2.75× for Joint with the retry. The retry
won 59 of the 120 direct comparisons, with a median ratio of 0.998×. The smaller
error in on-state drop is the reason to keep the retry.

Recheck the 23 warnings, all in drift, at both step bounds with `reltol=1e-6`.
Four of the 46 comparisons reached the initial 720 s limit. They finished when
allowed 3,000 s. The peak drift errors at half and quarter step were 0.0673 and
0.0210 ppm for Joint, 0.658 and 1.21 ppm with the retry. Full's own reading
moved by up to 37.6 ppm from the planned grid. The retry helps DC drop much more
consistently than it helps transient drift.

### When the smaller model takes longer

For the seven sky130A layouts in `BRIDGES`, expand the switching test to all 20
operating conditions per layout. Check the compiled commands, seeds and
overrides again. Of 840 limits, no verdicts differed from Full. At the planned
resolution the separate fit had 38 review warnings, the joint fit 49. Of the
latter, 47 were changes in drift larger than 10 ppm of the load current. Two
were changes in undershoot larger than 10 mV. A warning asks how well the
simulation resolves the measurement. It can fire far from a failing spec.

We reran both Full and Joint on the 47 affected conditions, with half and a
quarter of the maximum step and `reltol=1e-6`. Eight of the 94 pairs did not
complete under their solver time limits. All eight were on one layout,
`BRIDGES["sky130A"][11]`. Among the 86 completed pairs the peak discrepancy in
drift was 0.130 ppm at half step and 0.0358 ppm at quarter step. The two
undershoot discrepancies fell below 0.0021 mV on both grids. We have no such
conclusion for the timeouts.

On that layout, at switching condition 14 with the tighter tolerance, the
half-step Full transient took 185 s. Joint took 2,145 s and saved 42,249 points
to Full's 12,186. With the step bound cut to a quarter, Full took 181 s and
Joint took 97 s. Cutting it to a third instead again cost Joint about 1,989 s.
At condition 0, Joint reached a 3,000 s timeout at all three step bounds. We
kept each timeout as a missing result. A comparison of the finished waveforms
alone would hide the problem.

### Does keeping more channel taps help?

Try changing just the upper limit on the number of channel bands in the balanced
mesh, from eight to ten. Leave the other wire models and all load, body and gate
settings alone. On the 50 development layouts the largest error across the
eleven synthetic loads above, measured for each of 100 switches, had a median of
80.4 ppm and a maximum of 172.8 ppm with eight bands. With ten these fell to
61.3 and 132.7 ppm.

On the 31 layouts in `BODY_BANDS`, require an improvement in the median and
maximum of the actual per-layout worst drop errors, no decision changes and no
new stalled switching runs. Only 15 layouts improved. The median error **rose**
from 0.003345% to 0.003697% and the maximum rose slightly from 0.005571% to
0.005580%. Both fits agreed on all 5,580 DC checks and all 594 rankings. This
includes the same 48 failures as before. The test resistors were poor predictors
of the small remaining errors.

At TT cold high supply and SS hot low supply the 372 switching limits also
agreed. There were eleven review warnings with eight bands and ten with ten. At
TT with half the maximum step and `reltol=1e-6` all 31 eight-band runs
completed. The ten-band run on `BODY_BANDS["sky130A"][14]` failed under its 560
s solver budget, still below 0.99 µs in a 3 µs simulation. All 186 checks with
eight bands and the 180 available checks with ten agreed with Full.

Two development cases illustrate why increasing model detail is an unreliable
fix for this slowdown. Use the tighter TT settings and the same Full and reduced
inputs for each comparison. These are individual solver CPU times, in seconds,
from a shared machine.

| sky130A design | Full | Eight | Ten |
| -- | -: | -: | -: |
| `TREES[5]` | 77.4 | 614.1 | 30.3 |
| `TREES[11]` | 85.2 | 32.4 | 428.4 |

On the second design, ten bands roughly doubled the number of saved points from
12,432 in Full to 25,291. Count an interval as quiet here when both gate
voltages changed by less than 10 nV and the switch node by less than 0.1 mV.
Full had 1,100 quiet intervals shorter than 50 ps, eight bands had 1,161 and ten
had 13,150. CPU time per saved point also rose to 2.47 times Full's. This
describes the work. It does not identify the cause of the simulator's step
choices.

Keep eight. The additional bands missed both the accuracy and runtime goals. The
number of bands is an upper limit, since a fit may use fewer occupied bands or
need another topology.

Recheck all 21 warnings on these 31 layouts at `reltol=1e-6` with half and a
quarter of the maximum step. Forty of the 42 comparisons finished. Both missing
results were with eight bands on `BODY_BANDS["sky130A"][2]`, switching points 1
and 10 at the quarter step, under a 720 s limit. Among the completed comparisons
the warned drift readings differed from Full by at most 0.224 ppm at half step
and 0.043 ppm at quarter step. The warned undershoots differed by less than
0.002 mV. No checked limits changed on completed runs. The difficulty with tight
settings extends to both models.

It is tempting to choose ten from the earlier layouts. On those 50 sky130A
development cases it reduced the worst DC error on 30 layouts. The median of the
per-layout maxima fell from 0.00290% to 0.00270%, and the largest from 0.00565%
to 0.00549%. Each model agreed with Full on 9,000 drop limits, including eleven
failures, the 2,450 comparisons of worst drops, 600 ordinary switching limits
and 300 tighter ones. The ordinary switching runs had 20 review warnings with
eight bands and 23 with ten. Neither had any at tighter TT.

Check identical commands, seeds and overrides in all 4,650 triples. Reuse
recorded solves only for identical inputs. The following numbers are sums of
solver CPU seconds. The reduced columns give the number of cases using less CPU
than Full in parentheses. These are diagnostic single timings, sometimes hours
apart on the shared machine.

| Conditions on 50 layouts | Full | Eight | Ten |
| -- | -: | -: | -: |
| 90 DC points | 7,870 | 3,245 (50) | 3,132 (50) |
| Cold TT | 1,442 | 517 (50) | 493 (50) |
| Hot SS | 1,360 | 487 (50) | 477 (50) |
| Cold TT, half step bound, tighter tolerance | 4,744 | 4,303 (45) | 2,109 (49) |

On the last row, the median speedup with eight bands was 2.72× but the ratio of
totals was only 1.10×. One case accounted for 1,714 s. Ten bands saved
considerable time on this panel and introduced a different outlier. Neither
count eliminated the risk.

On the 35 layouts near the five body-band retries, keep the same two ordinary
conditions and the tighter TT run. Reuse earlier runs only for identical inputs.
Check the commands and device settings in all 3,255 triples. Each fit agreed
with Full on 6,300 DC limits, 1,190 pairwise drop rankings and 630 switching
limits. All limits passed. There were 21 review warnings on the ordinary grid
with eight bands, 16 with ten and none for either at tighter TT.

Here the worst relative error in high-side drop **rose** from 0.00246% to
0.00290% with more bands. On the low side it rose from 0.00436% to 0.00553%.
Eight bands took less solver CPU time in 32 of 35 DC comparisons with ten, and
in 62 of 70 ordinary transients. At tighter TT the medians again favoured eight
bands, 2.75× versus 2.65× over Full. Three of the smaller models and one of the
larger ones took more CPU than Full. The ratios of sums favoured ten, 1.79×
versus 2.35× respectively. The comparisons use CPU times from jobs run at
different times. With no consistent advantage in either accuracy or cost, keep
eight.

### The same difficult cases at Ledare's usual tolerance

Do the slow runs above also make ordinary sizing expensive? Take the seven
problematic switching conditions on `BRIDGES["sky130A"][11]`, one each on
`TREES` indices 3, 5, 11 and 15, and one on `BODY_BANDS["sky130A"][14]`. These
are twelve cases on six sky130A layouts deliberately chosen after seeing slow
runs with a tighter tolerance.

Keep the compiler's ordinary trapezoidal integration and `reltol=1e-3`. Use the
planned maximum step, half that, and a quarter. Run Full, eight bands and ten
bands on each, using each of the six orders twice per step setting. Check the
analysis commands, seeds and overrides. All 108 solves finished. Each reduced
model beat Full in all 36 comparisons both in elapsed time and in CPU time.
These ratios cover solving alone.

| Channel bands | Smallest elapsed speedup | Median elapsed speedup | Median CPU speedup | Saved points |
| -- | -: | -: | -: | -: |
| Full | 1× | 1× | 1× | 145,715 |
| Up to eight | 2.42× | 2.97× | 2.98× | 150,667 |
| Up to ten | 1.79× | 2.96× | 2.92× | 150,669 |

All 216 limits per model passed. With eight bands, the counts of measurements
differing by more than 1% of scale were eight, three and two as the step bound
fell. Peak drift discrepancies were 64.9, 34.0 and 30.1 ppm respectively.
Reducing the step alone did not remove the warnings. The dramatic slowdowns at
the tighter tolerance did not recur here, even on runs with more saved points
than Full. These results argue for checking marginal decisions with Full at
adequate resolution. They give no assurance about arbitrary tolerances or
mixed-signal loads.

### Is it the integration method?

On seven of the slow SKY130 cases change only the integration method to Gear.
Keep `reltol=1e-6` and `trtol=1`. At half the planned maximum step, take
switching points 0 and 14 on `BRIDGES` index 11 and point 1 on each of `TREES`
indices 5 and 11 and `BODY_BANDS` index 14. At a quarter of the maximum step,
use the two timeouts on `BODY_BANDS` index 2. This covers five layouts. Give
each solve 900 s and compare to Full using the same integration method.

- Full and ten bands completed all seven cases. Eight bands completed three.
  Both bridge runs and both quarter-step runs timed out with eight bands.
- In the ten finished comparisons all 60 limits agreed, with no warnings. Gate
  energy differences were below 0.00054% and drift differences below 0.128 ppm.
  Even with ten bands one transient took 400 CPU seconds against 104 for Full.
- Both Full integration methods agreed on all 42 limits. Their peak gate energy
  difference was 0.00231% of the trapezoidal result or less. Both quarter-step
  cases also finished with all three networks at the usual trapezoidal
  tolerance, with all twelve limits per model agreeing.

Changing the integrator did not reliably resolve the slow cases. These are
stress tests. Keep the requested settings when comparing the cost of two
networks.

### Repeating the joint switch check

Use this in `scratch/joint/BUILD.bazel` to reproduce the DC comparison on the
layout that motivated the second attempt at a mesh.

```starlark
load("//framework_tests/private/reduction/replay:power.bzl", "CONTACTS")
load("//framework_tests/private/reduction/replay:replay.bzl", "sizing_test")

sizing_test(
    name = "joint",
    block = "//blocks/buck_stage",
    pdk = "sky130A",
    parameters = CONTACTS["sky130A"][7],
    tests = ["test_high_side_drop", "test_low_side_drop"],
)
```

```sh
timeout -k 60 -s INT 21600 bazel test --test_output=all //scratch/joint:joint_preflight //scratch/joint:joint
```

The test compares Full with the current automatic model. The same file that
declares `CONTACTS` lists `TREES`, `BODY_BANDS` and `NEIGHBOURS`. The original
indices include the cases that did not draw.

## Using symmetry to decide which contacts to keep

A differential amplifier can amplify a small difference between two wires. A
schematic symmetry identifies the two sides. Their extracted resistances and
capacitances may genuinely differ, even on a good layout. Averaging the two
sides could erase the very offset we want to measure.

Here we keep the individual device contacts on **both** members of each distinct
pair. Each side still uses its own extracted resistors and capacitors. The
interior pass can eliminate other nodes while preserving the DC response between
the original contacts. Its charge projection remains an approximation. Nets
mapped to themselves get no extra protection from this rule. The existing guard
on shared matched wires still applies there.

### Which intents help

We tried several alternatives on the same 301 extractions. Some geometries recur
in that set. Start with the previous automatic choice (**Base**). **Extra** lets
the interior pass run even if the first fit was already small enough. The other
trials add contacts to keep before that extra pass. Count a model as smaller
only when it passes the usual savings cutoffs. The last column counts changed
reductions with no increase in either nodes or cards relative to Base. It tests
size, before measuring speed or accuracy.

| Trial | Reduced out of 301 | Changed reductions no larger than Base |
| -- | -: | -: |
| Base | 204 | — |
| Extra | 204 | 19 |
| Distinct symmetry pairs | 181 | 19 |
| Sensitive nets | 180 | 4 |
| Speed-critical nets | 204 | 19 |
| Symmetry, sensitive, speed-critical and aggressor nets | 167 | 2 |
| Every terminal | 43 | 1 |

A blanket guard can lose too many useful reductions. We tried a narrower choice.
Only when the original fit clears the savings cutoffs on its own, look up the
top module's [symmetry map](../../ledare/circuit/symmetry.rs). If Base removed a
device contact on a distinct pair that the match guard did not already protect,
try the paired fit and the extra pass together. An untouched pair must never
trigger extra elimination on unrelated wires. Keep the alternative only when
neither count increases. Missing or ambiguous pairs give no new constraint. This
uses the schematic already in the extraction metadata. Neither a simulator
result nor an additional designer setting enters the choice.

### Mismatch introduced by elimination order

Keeping both gate contacts still leaves a choice of which interior nodes to
remove. Consider two identical branches, each with three 10 Ω segments and a 16
fF shunt at each of the two intermediate nodes. Either node costs 80 fs in
isolation. After one goes, the other reaches 240 fs including the propagated
delay, above the 100 fs cutoff. The old degree queue broke ties by node name.
Reversing the names on one branch made it eliminate the opposite end.

Drive both roots with an ideal voltage and compare the complex gains to the
unloaded ends. We evaluated the RC cards from a synthetic pair with 18 such
branches per gate and opposite naming orders. At 1 GHz, in parts per million of
unit gain, the error of interest is the magnitude of the change in `H₁ − H₂`.
Compute the difference **before** taking the magnitude.

| Shunts per node on each side (fF) | Full imbalance | Error by name | Error from root |
| -- | -: | -: | -: |
| 16 and 16 | 0 | 1.516 | 0 |
| 16 and 16.016 | 3.016 | 1.517 | 0.00202 |
| 19.99 and 20.01 | 3.770 | 1.578 | 1.578 |

The [interior pass](../../ledare/circuit/reduction/wiring/interior.rs) now
visits each simple series path from the schematic root towards its first fixed
contact. Only the two fixed endpoints can be shared with another path. A branch
point, stub or loop goes through the usual degree queue. This rule applies even
without an intent. It left all 474 archived automatic models byte-identical.
Ordering the whole mesh by distance from the root as a secondary key changed 64
of them.

On the first row the individual gain error is still 1.011 ppm. Both branches
make the same error. On the last row the two sides straddle the cutoff, so only
one reduces. This is a counterexample to a general claim of mismatch
preservation even for nearly identical series paths. These are unloaded wire
calculations, with no transistor response included.

### Where the error entered

On the standard sky130A `fd_ota`, use the same 50 mismatch draws and compare the
input offset with Full draw by draw. The largest error in Base was 45.36 nV,
against a Full sample standard deviation of 2.29 mV. Nearly all that error came
from one pair of internal nodes. The numbers below are differences from Full,
not the offset of the amplifier itself.

| Contacts kept in addition to the match guard | Nodes | Largest offset error (nV) |
| -- | -: | -: |
| Base, no extra pass | 1,037 | 45.36 |
| Extra, no additional guard | 661 | 45.36 |
| Sensitive nets | 954 | 45.39 |
| Just the input gates `inn` and `inp` | 699 | 45.36 |
| Just the outputs `outn` and `outp` | 783 | 45.32 |
| Just `xa` and `xb` | 747 | 0.538 |
| Both `xa` and `xb` and the outputs | 869 | 0.254 |
| All distinct pairs | 907 | 0.254 |
| All four sets of named nets | 1,200 | 0.0084 |

This also explains why protecting only the obvious high-impedance inputs would
have missed the improvement. The input pair terminates on gates. The `xa` and
`xb` wires carry channel current. Three other pairs have only passive terminals
and gave the same result as Extra when protected individually.

### Slewing and noise

The 19 size-compatible cases were 15 fully differential and four single-ended
amplifiers on sky130A. Compare one typical positive slew per differential
amplifier and the 15 noise conditions per single-ended amplifier. Use the same
frequency grid and the library's
[RMS integration](../../ledare/spec/measurements/library/output_noise.py) on the
spec band. The spec checks the integrated output noise. Input noise and the
worst error at any frequency are additional diagnostics. In both sets of
comparisons the rows with a percent sign report relative errors, all others
absolute errors. The maxima in fJ and in percent can occur on different runs.

| Largest difference from Full | Base | Extra | Paired |
| -- | -: | -: | -: |
| Differential output during the slew (µV) | 3.56 | 3.56 | 0.158 |
| Differential output at the end (µV) | 0.425 | 0.425 | 0.000113 |
| Supply energy over the slew (fJ) | 0.0920 | 0.0917 | 0.0636 |
| Supply energy over the slew (%) | 0.0000423 | 0.0000422 | 0.0000292 |
| Input noise at one frequency (%) | 1.94 | 1.94 | 0.0538 |
| Integrated input noise (%) | 0.270 | 0.270 | 0.00729 |
| Integrated output noise (%) | 0.00353 | 0.00353 | 0.000191 |

Rotate all four models through all four timing positions on each layout. Use the
median ratio per layout, then the median across layouts. Charge model
preparation on elapsed time. The CPU ratios below cover compilation and
simulation. A ratio above one favours the denominator. The medians of the paired
ratios need not multiply.

| Family | Time | Full / Base | Full / Extra | Full / Paired | Base / Paired | Extra / Paired |
| -- | -- | -: | -: | -: | -: | -: |
| Differential | Elapsed | 1.442 | 1.685 | 1.478 | 1.002 | 0.875 |
| Differential | CPU | 1.466 | 1.622 | 1.431 | 0.980 | 0.882 |
| Single-ended | Elapsed | 1.378 | 1.413 | 1.231 | 0.925 | 0.833 |
| Single-ended | CPU | 1.298 | 1.349 | 1.202 | 0.926 | 0.889 |

So the counts alone miss a cost. On the noise tests the paired choice cost about
8% more CPU time than Base even though both counts fell. Extra was faster again.
The accuracy benefit here was largest in two diagnostics outside the
single-ended amplifier's noise limit.

### Transferring the rule to new amplifiers

Freeze the choice before drawing 20 more amplifiers. Vary finger sizes,
segmentation, compensation and drive. Draw eight of each family on sky130A and
two of each on gf180mcuD. Keep a second group of eight earlier sky130A layouts
for regression. All 28 built. The additional protection changed eight fresh
differential and four fresh single-ended models, all on sky130A. Seven fresh
models kept the previous choice. One stayed at Full. Keep those eight out of the
improvement counts.

Compare the programmed tests of each changed layout against Full. Use the same
plans, seeds, device perturbations, fixture, limits and measurements. The fresh
runs include AC, operating point, mismatch, DC sweep and noise cases, plus slew
on two differential layouts. The four single-ended regression layouts omit the
mismatch test.

| Group | Layouts | Simulation pairs | Measurements | Full failures | Changed verdicts | Summaries | Worst condition changed |
| -- | -: | -: | -: | -: | -: | -: | -: |
| Regression | 8 | 1,920 | 4,088 | 35 | 0 | 80 | 0 |
| Fresh, changed | 12 | 3,580 | 7,344 | 78 | 0 | 120 | 1 |

All summary verdicts agreed too. Four fresh layouts failed at least one test in
both versions. No reading triggered the 1% review screen.

For a separate offset check, compare 50 individual mismatch draws on each of the
24 layouts with an offset test. The perturbations for a given sample must match
across wiring choices. Reuse an identical deck within a layout. Compute offset
from the same voltages as the spec. Show only the 16 layouts where the new
choice changed the cards. The other eight comprise seven unchanged reductions
and one unchanged Full extraction. The table reports the largest absolute
displacement from Full over all samples in each group, in nV. The last column
counts individual samples where Paired was closer to Full than Base, then
farther, then tied. The 400 samples on the eight fresh differential layouts use
the same 50 seed numbers on each. They are not 400 independent designs.

| Layouts | Base | Extra | Paired | Closer / farther / tied |
| -- | -: | -: | -: | -: |
| Four earlier differential | 45.71 | 45.71 | 0.247 | 196 / 4 / 0 |
| Eight fresh differential | 74.97 | 74.97 | 0.345 | 398 / 2 / 0 |
| Four fresh single-ended | 43.96 | 67.76 | 26.09 | 74 / 23 / 103 |

The maximum error fell on **each** fresh differential layout. On the four
changed single-ended layouts one maximum improved, one worsened and two tied.
The paired choice kept the differential amplifiers' reported three-sigma offsets
within 0.163 nV of Full. The underlying offsets are on a millivolt scale. The
benefit in these examples is small in absolute units, even where the ratio of
errors looks impressive.

A control that kept **every** terminal and the exact resistive response between
them moved individual single-ended offsets by up to 33.9 nV on `single_s0` and
160 nV on `single_s2`. These DC results show that changing the equation system
can move the numerical solution on this scale even without approximating the
resistive response. We cannot distinguish a single-ended offset advantage for
Paired from that variation.

### Cost and precision on new layouts

Repeat the four-way comparison on the twelve fresh layouts where the contact
rule changes the model. Include one TT rising edge on each of eight differential
amplifiers and 15 noise conditions on each of four single-ended amplifiers.
Check the same devices, conditions, random seeds and signal definitions, compare
the complete output traces and integrate the same output noise spectra as the
spec. The table gives the largest errors against Full in each family. For
spectra use the largest pointwise relative error and, separately, the relative
error in the integrated RMS value. Only integrated output noise is the spec's
noise measurement.

| Quantity | Base | Extra | Paired |
| -- | -: | -: | -: |
| Differential output, peak (µV) | 5.56 | 5.57 | 0.177 |
| Differential output, final (nV) | 19.5 | 19.1 | 0.170 |
| Supply energy over the slew (fJ) | 0.1740 | 0.1740 | 0.0635 |
| Supply energy over the slew (%) | 0.0000800 | 0.0000801 | 0.0000292 |
| Input noise at one frequency (%) | 1.95 | 1.95 | 0.0486 |
| Integrated input noise (%) | 0.281 | 0.281 | 0.00725 |
| Integrated output noise (%) | 0.00360 | 0.00361 | 0.000170 |

| Family | Time | Full / Base | Full / Extra | Full / Paired | Base / Paired | Extra / Paired |
| -- | -- | -: | -: | -: | -: | -: |
| Differential | Elapsed | 1.479 | 1.660 | 1.454 | 0.954 | 0.845 |
| Differential | CPU | 1.457 | 1.659 | 1.452 | 0.974 | 0.881 |
| Single-ended | Elapsed | 1.217 | 1.293 | 1.198 | 0.950 | 0.872 |
| Single-ended | CPU | 1.237 | 1.343 | 1.199 | 0.958 | 0.890 |

The comparisons use the same timing convention as above. Paired beat Full in 44
of 48 elapsed comparisons and all 48 on CPU. It beat Base in 19 of 48 and 11 of
48 respectively. It beat Extra in 9 of 48 elapsed comparisons and none of the 48
CPU comparisons. The typical elapsed cost of the extra protection was about 5%
against Base in each family. Extra still ran fastest here. Its errors stayed
close to Base's, so doing more interior elimination alone does little to explain
Paired's improvement.

The 1.95% input noise discrepancy needs context. It occurred on `single_s6` at
7.94 GHz, near the end of the 1 Hz to 10 GHz sweep. Through 1 GHz, the largest
pointwise differences on the four fresh single-ended cases were 0.0260% for Base
and Extra and 0.000954% for Paired. Through 100 MHz all three were below
0.00071%. The programmed limit concerns integrated output noise.

For the accuracy-oriented setting we favour Paired when it fits. On these fresh
layouts it still saves time over Full in both families and reduces the worst
differential slew error from about 5.6 µV to 0.18 µV. The largest pointwise
error in input noise falls from 1.95% to below 0.05%. The intent gives a reason
to prefer keeping the two physical sets of contacts. We can do so without
knowing which parent will be using them or which signal it will measure. This
choice rests on the slew and noise data. It does not depend on resolving the
single-ended DC differences. We are accepting about 15–18% more elapsed time
than Extra on these layouts to keep those two errors small. An application that
cares only about the programmed limits may prefer the faster alternative. The
size check controls model growth. It predicts neither elapsed time nor a bound
on error.

To repeat a changed member of each family, put this in
`scratch/symmetry_demo/BUILD.bazel`. Use the same
[preflight and paired check](#repeating-the-comparison) on `diff` and `single`.
The [case list](../../framework_tests/private/reduction/replay/sweeps.bzl) also
includes sizes that retained the earlier choice.

```starlark
load("//framework_tests/private/reduction/replay:replay.bzl", "sizing_test")
load("//framework_tests/private/reduction/replay:sweeps.bzl", "symmetry_cases")

cases = symmetry_cases("sky130A", 1)

sizing_test(
    name = "diff",
    block = cases["diff"]["block"],
    pdk = "sky130A",
    parameters = cases["diff"]["parameters"],
    tests = cases["diff"]["tests"],
)

sizing_test(
    name = "single",
    block = cases["single"]["block"],
    pdk = "sky130A",
    parameters = cases["single"]["parameters"],
    tests = cases["single"]["tests"],
)
```

### Is it worth reducing a small block?

Remove just the requirement to save 100 nodes from the algorithm with paired
protection. Keep both relative savings checks. Of the 47 original examples where
we had kept Full, 18 now shrink by 5 to 83 nodes. Choose one ordinary boundary
measurement per layout, preferring transient, then AC, DC sweep and operating
point. Repeat each pair four times, alternating order. Compare compile and solve
time. Charge each reduced run the median of seven separate model builds, even if
the same model could serve many simulations. All four repeats of each version
gave identical vectors.

| Analysis | Layouts | Median elapsed ratio | Median CPU ratio | Elapsed wins | CPU wins |
| -- | -: | -: | -: | -: | -: |
| Operating point | 5 | 0.98 | 0.99 | 8/20 | 8/20 |
| AC | 6 | 1.07 | 1.00 | 15/24 | 13/24 |
| Transient | 7 | 1.11 | 1.05 | 28/28 | 28/28 |

Ratios are Full over reduced, taking the median within layout first. The
transients kept the same sequences of half-supply crossings. The largest shift
was 2.82 ps. At a fixed time on an edge the outputs could still differ by 39.5
mV.

Four layouts won every pair by both clocks with both medians above 1.05. Replay
a larger selection on these. On sky130A `ota_fast` and gf180mcuD `preamp`, 321
pairs including noise on the OTA and DC sweeps on the preamp gave 427 passing
checks on each side. This omits the long OTA DC sweeps and the preamp mismatch
sweeps. On the two gf180mcuD StrongARM layouts, use the normal and late
complementary clock tests and area. In 80 pairs all 244 checks passed on both
sides. Decision time changed by at most 2.1 fs.

A harder test for these small savings is to **let the measurements change the
next input**. Replay the adaptive comparator offset tests on the base StrongARM
on both processes and `double_tail` on sky130A. These models save 29, 42 and 33
nodes respectively. Let each side plan and run its own later stages. Check the
actual simulator requests, including seeds, allowing the two input sources to
follow their own centre. Each StrongARM needed 76, 46 and 60 simulations and the
double tail 194 and 16. Of the 574 pairs, only the 16 gradient cases on each
layout needed a different centre. The largest change in the differential input
was 3.56 µV, or 1.78 µV per source at fixed common mode. StrongARM bracket
endpoints moved by at most one 6.25 µV step. The reported mean and three-sigma
offsets changed by at most 1.40 and 0.508 µV. All 194 checks passed on both
sides and all 19 summaries kept the same worst conditions.

These are selected examples. The cost of the common work dominates some of them.
Keep the 100-node floor for the default. The experiments also show why the
saving on a small block in isolation is a poor guide to what happens when that
block is repeated in a large transient.
