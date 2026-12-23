<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Reducing extracted wiring

An extraction turns each schematic wire into a mesh of resistors and capacitors.
The [reducer](../../ledare/circuit/reduction/README.md) replaces parts of those
meshes with smaller passive circuits, so that the simulator solves for fewer
node voltages at each time step. This page describes how it works, what it keeps
and what it has been measured to change. Earlier revisions of this file in Git
hold the record of the first experiments.

## What it keeps

The reducer works on a copy of the extraction's typed cards, for simulation
alone. It never changes the extraction, and no simulation result enters it. It
keeps:

- every device card, in order, with its parameters: each transistor finger and
  each capacitor unit stays its own device;
- the schematic net that each device terminal connects to;
- every schematic net that the extraction has, by name, and in the fits every
  placed pin tap;
- in the general wire fits, the total capacitance between each pair of wires.

Every resistor and capacitor of the result is positive, so it is passive. An
exact transfer of a capacitor onto several taps can need negative capacitors
between taps of one wire. Those are left out, which adds a little capacitance
within that wire. A fit that needs more resistors than the wire had, or an
ill-conditioned solve, leaves the wire alone.

[`reduction_model.rs`](../../ledare/spec/dut/reduction_model.rs) checks each
result again: its devices and their nets, the pin taps, and the schematic nets
that a device or a port touches. It falls back to the full extraction where one
is lost.

It doesn't bound the error of any simulated quantity.

## The levels

**Default** protects the contacts that matching depends on. It tries, in order:

1. **A distributed fit of each wire** (`wiring/fit.rs`). The contacts of one
   terminal of one schematic device form a group. A few taps along the wire
   stand for the group, with resistors that keep its mean voltage drops and, on
   large devices, how its current spreads. Wires that members of a
   `WIRING_DROP_MATCH` group share stay as they were.
2. **Symmetric contacts** (`with_symmetry` in `wiring.rs`). Where the first fit
   removed contacts on a wire that has a mirror image, it keeps the contacts on
   both and pays for them by eliminating interior nodes elsewhere, if that costs
   no nodes or cards in all.
3. **Interior elimination** (`wiring/interior.rs`). It removes nodes that no
   device touches and whose RC delay is at most 0.1 ps. The DC resistance
   between all contacts stays exact.
4. **Logic wiring** (`wiring/logic.rs`), for complementary MOS logic whose
   schematic states no intents, where the others save too little. It moves
   lightly loaded gate and body contacts along short paths.

A block of capacitors alone has a fit of its own (`wiring/plates.rs`).

**Aggressive** compares Default's result with coarser candidates. One moves
lightly loaded contacts, those of channels too, to nearby nodes
(`wiring/logic.rs`). Unless Default chose the logic wiring, it builds on the
distributed fit, and another candidate approximates the impedances between a
wire's terminal groups, each solve within 25 % (`wiring/sparse.rs`). It takes
the smallest candidate that scores at least a tenth below Default's result, by
four times its nodes plus its cards, and has at most four fifths of the
extraction's nodes and nine tenths of its cards. It has no least number of nodes
to save, so it can also change a small block. It can move contacts that matching
depends on.

**Capacitance only** (`Source::capacitance`) isn't a fit: it joins each wire
into one node of its schematic net's name. The total capacitance between each
pair of wires stays, and that within a wire goes. Every block changes, however
small, unless its wires are nodes already. The placed pins that a spec reads by
the extraction's nodes (`Annotated.pins`) then read the joined node, where the
other two levels keep those nodes. A wire that a loop break cuts stays whole,
since a break is between two parts of a wire. What it loses is a wire's drops,
its delay and its damping. A layout usually looks better without them, but not
always. One of this repository's blocks fails its spec with it, on sky130A: the
resistor preamplifier, whose supply current rises to 0.518 mA, over a limit of
0.507 mA. The trapezoidal rule also rings on undamped edges, as
[the StrongARM's README](../../blocks/strongarm/README.md) has it before layout,
which a figure that rectifies or squares a current takes in. The StrongARM's
energy rose to 0.602 pJ that way, over a limit of 0.504 pJ, from 0.496 pJ on the
full extraction, while its type counted the samples of its clocks' currents that
were more than 0. Counted by the time step
([decisions/specs.md](decisions/specs.md#measurement-types), "The charge that a
source drives into a circuit is counted by the time step, ..."), the two are
0.4965 pJ and 0.4961 pJ.

Default keeps the full extraction unless a model drops at least 100 nodes, a
fifth of the nodes and a tenth of the cards. A small block therefore usually
simulates as extracted: of 61 fixtures of this repository's blocks, Default
changed 14, and none of the 31 below 100 nodes.

## Symmetry

Two sides of a circuit can each be accurate and still have the wrong
**difference**. Three rules guard it.

- **No name decides anything** (`wiring/rank.rs`). Nodes and wires are ordered
  by their electrical neighbourhoods, refined for up to 12 rounds. Where two
  nodes still tie, the reducer treats them alike (`wiring/cells.rs`) or skips
  the fit. Renaming a circuit therefore renames its model, and an exact symmetry
  of the extraction stays exact.
- **Nearly equal wires get the same treatment or none.** Wires whose element
  values pair up within 100 ppm are compared after fitting. If their fits differ
  in shape, or by more than 50 ppm of a resistance or 0.00005 of an
  interpolation weight, all of them keep their wiring. This stops a tiny
  difference from tipping the two sides into different fits.
- **Intents say which contacts matter together**, as above, also where the two
  sides are drawn differently.

Averaging the two sides was rejected, as it would hide imbalance that the layout
really has.

What the tests of these rules cover:

- On 474 extractions under three kinds of renaming, and on the eight children of
  a downstream SAR converter, every model matched exactly.
- On the same 474 doubled into mirrored pairs, and 138 rings of three to five
  copies, every exchange or rotation matched exactly.
- With resistors of one copy moved at random by up to 1 ppm, the largest
  imbalance error of an unloaded contact at 1 V and 1 GHz fell from 5.91 mV to
  34 nV on Default, and from 54.6 mV to 83 nV on Aggressive.
- With one copy's resistors all 1 % higher, those errors stay: 458 µV on Default
  and 3.12 mV on Aggressive, against 6.23 mV of real imbalance.

So small differences are safe from being magnified, but a larger real difference
can still be distorted.

## Measured accuracy

The figures in this section and the next are of the reducer before the ordering
and near-match rules, except where stated.

**Block specs.** 14 layouts of this repository's blocks, 22,351 measurements,
each compared with the full extraction's:

|  | Default | Aggressive |
| -- | -: | -: |
| Passes that became failures | 0 | 2 |
| Failures that became passes | 0 | 0 |
| Measurements moved by over 1 % of their scale | 4 | 56 |
| Largest change of a DC gain, dB | 0.0028 | 0.033 |
| Largest change of a phase margin, degrees | 0.0026 | 0.35 |
| Largest change of a systematic offset, µV | 0.94 | 16.7 |
| Largest change of the current DAC's settling, ns | 0.59 | 0.59 |

The scale is the larger of the reading and its limits. Both flipped readings
were within 0.1 % of their limits. Tighter solver settings didn't remove them.
Nothing guarantees that a flip goes that way.

**A 12-bit SAR converter**, all eight children extracted, 97 conversions of a
sine:

|  | Codes equal to Full | Solver CPU, h | Speedup |
| -- | -: | -: | -: |
| Full | — | 15.56 | 1 |
| Default | 97 / 97 | 12.62 | 1.23 |
| Aggressive | 94 / 97 | 10.82 | 1.44 |

Each of the three changed codes moved by one count. All 11 readings of its spec
kept their verdicts. The codes and verdicts are the same with the ordering and
near-match rules. The CPU times are of the reducer before them: the runs with
them had no run of Full beside them, and CPU times of runs at different times
can't be compared (below).

**Mismatch between two equal mirror outputs.** On the gf180mcuD current mirror
bank, Aggressive changed the difference of the two currents by up to 36.6 ppm of
the current, where the layout's own imbalance is at most 3.7 ppm. Moved contacts
on the shared ground return cause most of it. Default kept that layout's full
extraction, and was within 0.000001 ppm on sky130A's. Where a difference of two
outputs matters, use Default or the full extraction.

**Digital timing.** On the converter's SAR logic, Aggressive moved 86 of 13,384
output edges by more than 10 ps. All 638 checks agreed.

## What limits the speedup

A 220 ns slice of the converter, with a fourth version that shorts the wires as
far as names, ports and pin taps allow and keeps the extracted devices.
`capacitance_only` came after it and joins the pin taps too:

| Eight children extracted | Equations | Linear algebra | CPU, s | Speedup |
| -- | -: | -: | -: | -: |
| Full | 21,049 | 60 % | 132 | 1 |
| Default | 15,977 | 58 % | 108 | 1.22 |
| Aggressive | 11,772 | 56 % | 93 | 1.43 |
| Wires shorted | 8,854 | 44 % | 76 | 1.75 |

The linear algebra's share is of the analysis time. The rest is mostly the
evaluation of the devices, which the reducer keeps. On 14 smaller layouts the
median share was 50 % of the analysis and 36 % of the simulator's whole run. The
shorted version loses the voltage drops that an extraction is for.

The rate test of the converter's charge pump alone, on gf180mcuD, with the
current reducer. Default keeps its full extraction, of 643 nodes:

|  | CPU time, of Full's | Speedup |
| -- | -: | -: |
| Full | 1 | 1 |
| Aggressive, 349 nodes | 0.72 | 1.39 |
| Wires shorted | 0.53 | 1.90 |
| Schematic | 0.19 | 5.1 |

So about half of an extraction's cost here is wire resistance, most of what a
reducer of wiring can save. A third is the split devices and the capacitors that
the shorted version keeps. No verdict of the test's 420 readings changed in any
version, but the schematic's `small_delay_gain` was off by up to 0.27, where
Full's is 0.87 to 1.05, and Aggressive's by 0.002.

Compare CPU times only within one run. The same sessions of this pump on Full
took 5.5 s each on a busy machine and 3.8 s on a quieter one. Each row is
relative to Full in its own run: the shorted wires' of 110 sessions, the others'
of 330, in random order.

On those 14 layouts, one simulation ran a median 1.2 times as fast on Default,
from 1.05 on small amplifiers to 2.9 on a sky130A buck stage. Preparing a model
took 5 to 460 ms, once per layout. A short DC test can take longer with it than
without. The near-match rule adds about 16 % to the preparation.

## What was tried and left out

- **Shorting resistors below a limit.** A chain of small resistors can add up to
  a large one. On a downstream charge pump, shorting all resistance turned a
  failing loss of 39.6 mV into a passing 26.3 mV.
- **Lumped models at a block's ports**, which replace the devices too. They lose
  the devices' voltage dependence, mismatch and corners.
- **Checking a model by simulating the full extraction.** It costs the time that
  the model is there to save.
- **Moving small coupling capacitors to neighbouring ones** by a bound on their
  energy. It saved a further 16 % on the converter, but the bound says nothing
  of a small coupling into a floating wire, and one edge moved by a further 16
  ps.
- **Keeping the shared ground return of a mirror in Aggressive.** In its
  variants it changed 84 to 107 of the 474 models and made those 14 to 20 %
  larger at the median, for a case that Default already covers.
- **Comparing nearly equal wires by their voltages rather than their fits.** It
  won back savings on artificial pairs, let errors above 1 mV through on
  Aggressive, and changed no real layout.

The `sensitive` intent protects the shared source of a matched pair in
Aggressive. `aggressor` isn't used. Together they could keep the detail around a
coupling that carries an edge into a sensitive node. That waits for a design
where coupling errors show.

## Checking a change

The unit tests are in `//ledare/circuit/reduction`, among them the properties
above on random circuits (`wiring/random_tests.rs`). The manual targets in
[`framework_tests/private/reduction`](../../framework_tests/private/reduction)
compare against full extractions of real blocks:

- `survey`: the methods that `--method` names on the full extractions of the
  block library, and that a renamed input gives a renamed model;
- `boundary`, `transient`, `switch`, `buck`, `amplifier` and `array`: circuits
  where an error would change a decision;
- `replay`: a block's own spec on both circuits, measurement by measurement.

```sh
timeout -k 60 -s INT 3600 bazel test \
    //framework_tests/private/reduction/survey:survey_test \
    --test_arg=--method=interior --test_arg=--method=automatic \
    --test_arg=--method=logic --test_arg=--method=aggressive
```

Compare solver CPU, not elapsed time, on a shared machine. Compare readings as
well as verdicts, since a verdict far from its limit hides large changes.
