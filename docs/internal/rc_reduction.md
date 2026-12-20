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
