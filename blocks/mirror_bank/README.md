<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Mirror bank

A bank of binary-weighted NMOS current sinks fed by one reference current: the
reference current flows into `ibias` through the diode-connected M0, and M1 to
M4 mirror it, `outa` and `outb` once, `outc` twice and `outd` four times. Every
transistor is a whole number of copies of one unit transistor, so that the
ratios don't depend on the unit's size or edges: the reference is two units, and
the outputs two, two, four and eight. The layout puts a dummy finger at each end
of its rows, the rows' own, all its terminals on `vss`, which the schematic
doesn't have (see [Dummies and turning](#dummies-and-turning)).

- `mirror_bank.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), with (M1, M2) as
  symmetric pairs: swapping the two unit outputs, with their ports, maps the
  circuit to itself; and its matched groups (see [Matching](#matching)). The
  bench reads each output's weight from the circuit, its transistor's multiplier
  over M0's, `schematic().mosfets["M3"].multiplier`, before and after layout
  alike.
- `mirror_bank.bench`: the bench as data
  ([bench_format.md](../../docs/bench_format.md)), its fixture an ideal current
  source into `ibias` and every output held at one voltage by `VOUT` through a 0
  V source of its own, `AA` to `AD`, that measures its current; and an instance
  of each of the bank's own types: the operating point with the outputs at the
  middle of their range, a DC sweep of the outputs from 0 to the supply, and a 1
  V step on `outd` either way about the middle, retaining the waveforms and
  measuring the bias kick, current errors and recovery (see
  [Output steps](#output-steps)). Each condition's sweep is to its own supply,
  so that a condition stands alone: the three supplies of a corner and
  temperature are three small DC decks, where a sweep to the highest of them
  made one, which the port to data gave up, as a word for a test's highest
  supply would make a condition read its test's others, and the type computing
  it would restate the spec's supplies in the bench.
- `mirror_bank.stk`: the layout, a [stick diagram](../../docs/stick_format.md)
  that the BUILD names (`layout = "mirror_bank.stk"`), which the framework draws
  in build actions: the units in a common-centroid array of six rows between
  four tap rows, placed as native rows, and their routing, with its symmetries
  and its shield (see [Layout](#layout)).
- `mirror_bank.spec`: the spec as data, with the reference current of the
  parameters (5 µA): each output's ratio to the reference about its own weight
  (`each(point.weights)`) with the outputs at half the supply, and the input's
  voltage, over corners, temperatures (-40, 27 and 125 °C) and supplies (0.9, 1
  and 1.1 of the nominal one); over the same conditions, the range of output
  voltages over which each output stays within 2.5 % of its nominal current; the
  3-sigma spread of each ratio from mismatch over 100 Monte Carlo samples at tt
  and each temperature, and at ff and fs at -40 °C, a sum of conditions; the
  3-sigma spread of each ratio's drift over those three temperatures at tt, of
  each sample, the samples paired by their numbers; each ratio's error per unit
  of a gradient across the die; the current that the bank takes, the reference's
  and the outputs'; the outputs' coupling to `ibias`, its aggressors' added
  (`sum(abs(layout().coupling["ibias"]))`); and the cell's area. At the nominal
  condition, a rising and a falling step on `outd` check regressions in the bias
  kick and the other outputs' errors and recovery.
- `measurements/`: the bank's own measurement types, each its module, its proto
  and its tests, which the BUILD declares, each naming an output by its
  ammeter's net: OutputRatios (`output_ratios.py`), the operating point, each
  output's ratio to the reference and to its weight; OutputCompliance
  (`output_compliance.py`), the outputs swept by the source that holds them, and
  each one's span within the band; and OutputStep (`output_step.py`), one
  output's ammeter driven to step it, the others' errors and recovery.
- `requirements/`: what the use below requires on each PDK, which the spec
  reads: the range of the outputs' voltages, whose middle is their nominal
  voltage, and the limits on the ratios, their spread, their drift's spread, the
  input's headroom, the current, the area, the output step and the coupling
  (`MirrorBankRequirements`), with where each comes from.

The output ports are named by letters (`outa`–`outd`), not by their weights
(`out1a`). They were named so originally when the former ASCII pin-list syntax
restricted pin labels to lower-case letters, and the letters stay because the
layout's picture, its reports' labels, and its spec name the outputs by them.

The [qualification record](qualification/README.md) gives the wiring
capacitances, and the sizes that its sweep checks through the whole spec on
demand, with how to rerun it.

## Context and spec

The bank biases several blocks from one reference current (the comparator's
preamplifier, an OTA), or gives a small current-steering DAC its unit sources:
`outa`, `outc` and `outd` as three binary bits, and `outb` a unit for a bias, or
for the DAC's dummy LSB, so that the bank's outputs add up to eight units. The
spec's DC limits follow from the first use; its nominal transient ceilings
protect against regressions. The layout considers both (see "The picture
wanted"), but a DAC would need limits that the spec doesn't have: its matching
measures each output against the reference, whose own error a DAC sees as a gain
error, and not the outputs against each other (a DAC's DNL and INL); its
sampling time would set how far a step on one output may disturb the others (see
[Output steps](#output-steps)), which the nominal regression ceilings don't
establish; and a DAC's switches, not a PMOS diode, would set the output range it
needs.

The [current-steering DAC](../current_dac/README.md) now measures those
requirements with complementary switches and the same long source units. It
draws its own source array, and checks signed DNL and INL, mismatch, gradients
and recovery at its specified sampling time before and after layout; the bank's
ratio spec does not stand in for those checks.

- **Ratio.** With the outputs at half the supply, each output's current is its
  weight times the reference current within 1.5 %. The outputs' drains are then
  at another voltage than the reference's (its gate-source voltage, 0.68 to 1.07
  V), which the units' finite output resistance turns into current.
- **Output range.** Each output sinks within 2.5 % of its nominal current (its
  weight times the reference current) from 0.2 to 0.8 of the supply. The blocks
  it biases take their bias current into an NMOS diode to `vss` (the
  preamplifier's M5, the OTA's M6), which a sink can't feed: a parent turns each
  sink into a source with a PMOS mirror, whose diode-connected input is the
  output's load and puts it a source-gate voltage below the supply. That voltage
  depends on the diode's length and current density, and is highest at a slow
  PMOS corner. On sky130A, at fs and -40 °C, an 8 µm long diode (as long as the
  units, for matching like theirs) at 2.5 µA, a unit's current, drawn as two
  fingers, needs 1.50 V if it is 4 µm wide, as the units are, 1.41 V if 8 µm,
  1.34 V if 16 µm, 1.29 V if 32 µm and 1.25 V if 64 µm. sky130A's models depend
  on the width of a finger, and narrower fingers need less: in fingers of 2 µm,
  as the units' are, 16 µm needs 1.31 V and 20 µm 1.29 V. The low limit, 0.2 of
  the supply, leaves the diode 1.30 V at 0.9 of sky130A's 1.8 V supply, so a
  parent's diode there needs a W/L of about 4 per 2.5 µA in two fingers (32 × 8
  µm puts the output at 0.33 V), or 2.5 in fingers of 2 µm (20 × 8 µm, 0.33 V);
  one of the units' own size would leave the output 0.12 V, below the bank's
  compliance at any condition (at least 0.20 V). On gf180mcuD, even 4 × 8 µm at
  2.5 µA needs at most 1.56 V (at ss and 125 °C), which leaves the output at
  0.47 of 0.9 of its 3.3 V supply. The high limit is above where these long
  diodes put the output (at most 0.56 of the supply: 64 × 8 µm in fingers of 2
  µm on sky130A, 0.88 V at sf and 125 °C, at 1.1 of the supply, 1.98 V, above
  the 1.95 V up to which SKY130's models are valid) and near where a short one
  does at its lowest threshold (2 × 0.15 µm at 100 nA times W/L: 0.32 V at sf
  and 125 °C, 0.84 of 1.98 V). The lowest voltage of the range is each output's
  compliance, and the highest is the output-impedance requirement: from half the
  supply to 0.8 of it, an output may sink at most 2.5 % more than its nominal
  current, less the up to 0.65 % more that it sinks at half the supply (0.8 % on
  gf180mcuD), so its output resistance must be at least about 16 times the
  supply over its current (5.8 Mohm for `outa` on sky130A). gf180mcuD is held to
  the same fractions of its supply. Before layout, the narrower band leaves the
  compliance 11.8 % below its limit on sky130A (0.286 V at sf, 125 °C and 0.9 of
  the supply, against 0.324 V) and 52.7 % on gf180mcuD, the highest output 8.5 %
  and 6.0 % above it, and the ratio at half the supply within 0.65 % and 0.79 %
  of its weight.
- **Input.** The reference's gate voltage, `ibias`, is at least 0.4 V below the
  supply, the room a PMOS current source feeding it needs.
- **Matching.** Each ratio's 3-sigma spread from mismatch is at most 3.5 % of
  its weight, and the band leaves the ratio 2.5 % systematically (the ratio's
  1.5 % at half the supply and a percent more for the rest of the outputs'
  range), so that the bank's error is at most 6 %. The split was 3 % and 3 %
  until the spec held the 95 % bound of its 100 samples' spread to the limit,
  1.13 times the estimate: `outb`'s spread on sky130A at -40 °C, 2.6 % pooled
  over three runs of 100 samples and 3.0 % in the samples that the spec draws,
  has a bound of up to 3.36 %, so the spread takes half a percent from the band,
  which the DC tests show the bank has room for (see "Output range"). Neither
  block that the bank biases says how far its bias current may be off: the
  preamplifier's spec holds its supply current to 10 % of the bias current times
  1 + `tail_ratio`, and the OTA's to 20 %, both with an ideal bias, and they use
  some of that themselves: the preamplifier up to 2.1 % (164.5 µA against 168
  µA), the OTA on sky130A 9.8 % (27.05 µA against 30 µA). Taken as what the bias
  current's error may add, the preamplifier's limit leaves it 7.9 %. The bank's
  ratio may take 2.5 % of that systematically, and the bank's spread adds to
  that of the parent's PMOS mirror: 1.2 % at 3 sigma for a 1:1 mirror of 4 × 8
  µm at 2.5 µA on gf180mcuD, 2.3 % for one of 32 × 8 µm on sky130A (at -40 °C,
  over 100 samples), 3.70 % with the bank's 3.5 % in RSS on gf180mcuD. That
  leaves the preamplifier 1.70 % for the reference current, the PMOS mirror's
  own ratio error and the preamplifier's own mismatch, which its spec doesn't
  measure in the supply current (with the split of 3 and 3 %, 1.67 %), and 0.7 %
  if the spreads add as worst cases, as before. So the budget is tight there: a
  system that biases the preamplifier from the bank would have to hold the
  reference current to about a percent, or revisit the preamplifier's limit. The
  OTA on sky130A is left 3.51 % (10.2 %, less 2.5 % and the RSS of 3.5 and 2.3
  %, 4.19 %), where the split of 3 and 3 % left it 3.42 %. The spread grows as
  the units' overdrive falls, at low temperature and at the fast NMOS corners:
  at -40 °C it is 3 % larger at ff than at tt on gf180mcuD, and 5 % larger at fs
  on sky130A (in the schematics, over the same 100 samples at each corner), so
  the samples are at tt at the three temperatures, and at ff and fs at -40 °C. A
  standard deviation from 100 samples is known to about 7 %.
- **Drift.** Each ratio's drift over -40, 27 and 125 °C at tt, the most less the
  least of each part's ratio, as a fraction of its weight, spreads by at most
  0.85 % at 3 sigma on gf180mcuD and 0.95 % on sky130A. Like the matching limit,
  it bounds the population's spread, not any one part. It is a regression
  ceiling, as no use gives a budget for what a trim at one temperature would
  leave: the largest nominal 95 % bound when the limit was set (0.657 % for
  `outa` on gf180mcuD and 0.722 % for `outb` on sky130A, before layout; 0.615 %
  and 0.711 % after) with about a quarter more. The bound is nominal, as its
  chi-square factor assumes normal samples, which a part's range over
  temperature need not be. Its samples are the matching test's at tt, sample k
  one part at every temperature, so it adds no simulation.
- **Gradients.** Each ratio's error, as a fraction of its weight, per unit of a
  linear gradient across the die, of threshold and of current factor, worst over
  its direction (`gradients` of each output; the bank has no PMOS), with the
  outputs at half the supply, at the nominal condition: what the common-centroid
  array cancels, which Monte Carlo mismatch doesn't model. At the gradients that
  every spec assumes ([process.txtpb](../process.txtpb), 10 mV/mm and 1 %/mm),
  the error from each may be a tenth of the 3.5 % that the spread may be, on top
  of the spread, so both together add at most a fifth to it, as in every spec:
  350 ppm of the weight per mV/mm (the spec's 350 µm/V) and 3500 ppm per %/mm
  (see [Gradients](#gradients)). The share stays the tenth of the mismatch
  budget that every spec gives a gradient, so the limits rose from 300 ppm and
  3000 ppm with the spread's limit.
- **Current.** The bank has no supply: what it costs is the current that its
  parent's supply feeds it, the reference's and every output's, which the blocks
  that it biases draw. With the outputs at half the supply that is at most 49.5
  µA at any condition: the 45 µA that the parameter file chose (5 µA of
  reference, 2.5 µA a unit, and eight times that in the outputs), within 10 %,
  as the OTAs' 30 µA is held to 33 µA. More reference current would match better
  (see "Sizes"); the limit makes a variant pay for it. It takes 45.3 µA at most,
  before and after layout, on both PDKs.
- **Area.** No use gives the bank room, so its area is at most a quarter more
  than it was when the limit was set, 1792 µm² on sky130A and 2167 µm² on
  gf180mcuD: 2240 and 2709 µm². The layout takes 1500 and 1692 µm².

The outputs aren't cascoded. A long simple mirror meets the output range on both
PDKs, and a cascode would need a gate-source voltage and a saturation voltage
below each output, about 0.9 to 1.1 V on sky130A, more than the 0.32 V that the
range's low end leaves there (0.2 of 0.9 of 1.8 V); a wide-swing cascode, with a
bias of its own, would need two saturation voltages, about 0.45 V, still more.

## Output steps

OutputStep (`measurements/output_step.py`), of the bench's `output_step`, holds
the reference current constant and every other output at the level of the source
that holds them (`held`, the outputs' nominal voltage), drives the chosen
output's ammeter (`stepped`) so that its output ramps from `before` to `after`
in `rise`, and observes the response for `observe` after the ramp. Either
direction and every output can be chosen. The sources are ideal; a DAC's
reference driver, switches and loads will give its own conditions.

The returned `OutputStep`, a message of `measurements/output_step.proto`, keeps
`time`, the stepped output's `voltage` and `bias_voltage`, and each output's
current in `outputs`, a map by its net. Time is in seconds from the end of the
ramp; negative samples include the initial hold and ramp. `bias_kick` is a
quantity in V for the largest departure of `ibias` from its initial voltage,
including the ramp. What the step is read at are the measurement's parameters:
at each of `samples`, each output's `error` is a quantity in `1` for the signed
fractional departure of its current from its initial current, interpolated at a
time in the observation window, and `absolute_error` its magnitude; for each of
`fractions`, its `settling` is a quantity in seconds for the first sample after
the last excursion outside that fraction of the initial current, or zero if
always inside and infinity if outside at the end of observation. Using the
initial current matters: a permanent change must not appear to recover to its
new value. A fractional error of a zero initial current is undefined: such an
output keeps its current but has none of these figures, and the other outputs
keep theirs.

The bench's instance, whose `step` is the condition's direction times 0.5 V, and
what the spec reads of its response, `response`:

```python
"output_step": output_step(
    testbench(held, level = middle),
    ammeters = [source("AA"), source("AB"), source("AC"), source("AD")],
    stepped = source("AD"),
    held = source("VOUT"),
    input = net("ibias"),
    before = middle - step,
    after = middle + step,
    rise = q("1e-9 s"),
    observe = q("4e-7 s"),
    samples = [q("2e-8 s")],
    fractions = [q("0.01 1"), q("0.002 1")],
),
```

`response.bias_kick`, `response.outputs["outa"].absolute_error[0]` and
`response.outputs["outa"].settling[0]`.

The spec's `test_output_step` runs that 1 V ramp in 1 ns, rising and falling as
declared conditions (`step_direction`), at tt, 27 C and the nominal supply,
before and after layout on both PDKs. It records the bias kick and, for each of
`outa`, `outb` and `outc`, the magnitude of the current error 20 ns after the
ramp and recovery within 1 % and 0.2 %. They appear in the normal spec reports
and sweeps. The limits are fixed regression ceilings: what the rows engine's
layout of the bank, without a shield, took after layout when they were set (7.12
mV, 2.832 %, 78 and 167 ns on gf180mcuD; 6.19 mV, 4.424 %, 123 and 234 ns on
sky130A), with about a quarter more, rounded outwards; changing parameters
doesn't move them. A DAC's error budget and sampling time still have to set its
acceptance limits.

The worst of both directions and all three unaffected outputs, at the parameter
files' 5 µA reference current:

| PDK, netlist | Bias kick (mV) | Current error at 20 ns (%) | Recovery within 1 % (ns) | Within 0.2 % (ns) |
| -- | -- | -- | -- | -- |
| gf180mcuD, schematic | 2.77 | 1.264 | 32 | 116 |
| gf180mcuD, extracted | 5.24 | 2.015 | 59 | 149 |
| gf180mcuD, ceiling | 9.00 | 3.600 | 100 | 210 |
| sky130A, schematic | 3.23 | 2.320 | 76 | 183 |
| sky130A, extracted | 4.18 | 2.955 | 95 | 207 |
| sky130A, ceiling | 8.00 | 5.600 | 155 | 295 |

The initial hold is 20 ns, the ramp 1 ns and observation 400 ns. The internal
time step is at most 100 ps for this experiment, with a 20 ps transient output
step. The transient integrates with Gear rather than the trapezoidal rule: after
layout, trapezoidal integration rang on every 100 ps time step (about 0.2 % peak
to peak on `outa` and `outb` at 5 ns on gf180mcuD, and still affecting the 0.2 %
settling crossing past 140 ns, and likewise on sky130A). For what the spec
judges, Gear at the same step agrees with both methods at a fifth of the step
(20 ps) on the extracted netlists: the kick within 0.006 mV, the current error
at 20 ns within 0.0003 percentage points, and recovery within 0.1 ns. The peak
of the current error during the ramp, which no line judges, is not converged at
100 ps. A scratch comparison with Gear on both netlists and both PDKs halves the
maximum internal step to 50 ps: the kick moves by less than 0.1 %, the current
error at 20 ns by less than 0.01 %, and recovery by less than 0.08 %, well below
the ceilings' headroom. `mirror_bank_bench_test` checks the schematic's
time-step convergence and the stimulus on both PDKs, the spec's step as its test
calls it, and `output_step_test` the measurements on made-up traces, including a
late excursion and a persistent error that must never count as recovered.

## Coupling regression

The schematic classifies all four outputs as `Aggressor` in `intents=`; `ibias`
is sensitive by its bias-port role. `test_coupling` sums their extracted wiring
capacitances to `ibias`: 7.94 fF on gf180mcuD and 8.82 fF on sky130A. Its fixed
limits, 13.8 and 24.1 fF, are about a quarter more than the rows engine's layout
of the bank, without a shield, took when they were set (11.05 and 19.28 fF).
Before layout the query records zero, excluding intrinsic MOS capacitance. This
assumes outputs may step together; it is a regression ceiling, not a DAC's
charge or sampling-error budget. The output-step checks above continue to
measure the circuit's response. The [shield](#the-shield) changes the routing;
the classifications select the measurement.

## The shield

The diagram states `shield(net("ibias"), by = net("vss"))`: its columns
`shield_left` and `shield_right` flank `ibias`'s column, and land on the tap
rows' rails. Stick's front end checks it against the diagram, and `finish`
against the drawn cell. When the bank drew a routing picture, a spacing,
`spacing("ibias", "outd", times=k)`, was measured against it, on the same
picture without the two shield columns, through the ordinary sweep after layout
on both PDKs, with the gaps that the layout stated before they were `auto`.
There `outd`'s column already stood three columns from `ibias`'s, with `vss`'s
and `outc`'s between, beyond the nearest neighbours between which Magic extracts
sidewall coupling: they are 1.4 µm apart on gf180mcuD's `m3`, five spacings, so
up to four times draws the same, and the lowering fits up to 12 times on
gf180mcuD and 16 on sky130A. The worst over the nominal step bench's directions
and outputs, with the spec's output-to-bias coupling and the matched group's
`equal_metal_coverage`:

|  | Cell | Output-to-bias coupling | Bias kick | `outa` within 1 % | Same metal |
| -- | -- | -- | -- | -- | -- |
| gf180mcuD, shield | 2095 µm² | 5.47 fF | 4.71 mV | 50.9 ns | 7.0 % |
| neither | 2062 µm² | 5.51 fF | 4.73 mV | 51.1 ns | 7.0 % |
| spacing, 8 times | 2087 µm² | 5.51 fF | 4.73 mV | 51.1 ns | 7.0 % |
| spacing, 12 times | 2119 µm² | 5.44 fF | 4.70 mV | 50.5 ns | 7.0 % |
| sky130A, shield | 1757 µm² | 8.76 fF | 4.34 mV | 97.7 ns | 5.53 % |
| neither | 1725 µm² | 8.79 fF | 4.34 mV | 97.9 ns | 5.53 % |
| spacing, 8, 12 or 16 times | 1746 to 1807 µm² | 8.79 fF | 4.34 mV | 97.9 ns | 5.53 % |

The shield takes a little of each, in 1.6 and 1.9 % more area. A spacing takes
nothing on sky130A, however large, and on gf180mcuD only at 12 times, 0.03 fF
and 0.4 ns beyond the shield, in 1.1 % more area than the shield's, where the
wider cell moves the units off its centre: after layout, `outd`'s ratio moves
0.066 ppm per %/mm of current-factor gradient against the shield's 0.051, and
0.020 against 0.016 ppm per mV/mm of threshold gradient. Neither changes
`equal_metal_coverage`, as the columns stand beside the rows, and the full spec
passes with the shield and with 12 (gf180mcuD) and 16 (sky130A) times. The
variants without the shield were scratch layouts that blanked the two columns'
glyphs, each given to the sweep as its `--layout`.

The shield buys the bank little, then, but the bank keeps it: the blocks are
examples and tests of the API as well as designs, and the bank is the block
whose layout states a shield, so that the front end's and `finish`'s checks of
one run on a real layout, through DRC, LVS and the spec (decisions/blocks.md,
"The bank keeps its shield, as the block that exercises a layout's `shield`").

The output crossing uses `m4`, with equal `m3` lifts from the four `m2`
accesses. This separates both tracks from the reference drain feeds and their
pads on `m2`. The bias feeds remain separate from the gates' distribution, so
the reference current keeps its original path. The diagram states the double
spacing between `ibias` and the outputs
(`spacing([net("ibias")], [net("outa"), net("outb")], times = 2)`), and holds
each of the crossing's four `m3` columns beside its own contacts, past the
middle row's inner `vss` contact on its side (`left_to_right` with
`inner(contact_set(...))`), as the picture drew them.

With Magic 8.3.703 and the companion PDK update, the old `m2` crossing exposed
bias-coupling differences of 0.04978 fF on SKY130 and 0.03617 fF on GF180MCU,
past the unchanged symmetry limits. The `m4` crossing, drawn from the diagram,
measures:

| PDK | `ibias`–`outa` (fF) | `ibias`–`outb` (fF) | Difference (fF) | Limit (fF) |
| -- | -- | -- | -- | -- |
| SKY130 | 1.7931 | 1.7862 | 0.0069 | 0.0279 |
| GF180MCU | 1.2619 | 1.2503 | 0.0115 | 0.0226 |

These differences use 25 % and 51 % of their limits; the picture's drew 21 and
31 %. Output-to-ground coupling differs by 0.0005 fF on SKY130 and 0.0049 fF on
GF180MCU, 2 and 19 % of their limits (the picture's 4 and 5 %). All 266 mirror
comparisons pass on each PDK, as do the existing matching and DC-drop checks.
This is electrical margin from layer separation: the rightward bias branches
themselves remain geometrically asymmetric under a half turn.

Scratch alternatives retained in `scratch/mirror-bank-symmetry` explain the
choice. Local drain-to-gate ties reduced bias coupling but shifted reference
current onto the gate feed, failing SKY130's wiring and voltage-drop checks.
Putting the ground collectors between the bias feeds and the crossing kept those
checks but left a SKY130 output-to-ground coupling mismatch. The `m4` output
crossing preserves the original feed construction and clears both coupling
comparisons without changing requirements or listing new failures.

## Sizes

Both PDKs use the same sizes; the parameter files say why. At a given current,
the spread of a unit's current from threshold mismatch depends on its length
alone: the threshold's spread falls with the square root of the area, and the
overdrive grows with the square root of L / W. So the units are long: 4 × 8 µm.
With 2 × 4 µm units, `outa`'s 3-sigma spread at the worst corner and temperature
was 4.2 % on gf180mcuD (and 4 × 4 and 1 × 4 µm units gave the same), with 4 × 8
µm units 2.2 % (over 50 samples at each corner and temperature; over the spec's
100, 2.45 % at ff and -40 °C, and 2.59 % on sky130A, at fs). The width keeps the
overdrive, and so the compliance: on sky130A, 2 × 8 µm units left the band at
0.37 V at sf, 125 °C and 0.9 of the supply, above the limit of 0.32 V there, and
4 × 8 µm units at 0.27 V. The reference is two units, so that each output has an
even number of units, which a common-centroid array places in pairs about its
middle.

## Layout

### The picture wanted

From the principles of matching (Hastings, *The Art of Analog Layout*, on
matched MOSFETs and current mirrors):

1. Units: every transistor whole units of one size, each unit two fingers
   sharing their drain, so that neighbouring units share their sources, every
   finger has a gate beside it on either side at the same spacing (with item 3),
   and half of each unit's current flows each way along the row.
2. A two-dimensional common-centroid array, as square as the units allow: each
   transistor's units in pairs placed symmetrically about the array's centre
   point, so that a gradient in either direction changes every transistor alike.
   The reference in the middle, as its error is in every ratio; the unit outputs
   beside it, crossed, so that their centroids are the middle too; `outc` and
   `outd` dispersed around them. Long units make a row long (a unit's diffusion
   is 17 µm wide and 2 µm tall), so six rows of three units, not two rows of
   nine.
3. A dummy finger at each end of every row, so that the units at the ends have a
   gate beside them at the same spacing as the others. Dummies are off: gate,
   source and drain on `vss`.
4. Sources straight to the `vss` taps, short and alike for every unit, since the
   source's resistance is what moves a mirror's ratio; the drains on tracks of
   their own on the other side of the row from the gates, so that the outputs
   (which in a DAC switch) stay away from the gate net `ibias` that every output
   shares.
5. A tap row between every two rows, so that every row has a tap on one side and
   a row on the other.

```text
tap vss
D  M4 M4 M4 | M4 M4 M4 D
D  M3 M3 M4 | M4 M3 M3 D
tap vss
D  M1 M1 M0 | M0 M2 M2 D
D  M2 M2 M0 | M0 M1 M1 D
tap vss
D  M3 M3 M4 | M4 M3 M3 D
D  M4 M4 M4 | M4 M4 M4 D
tap vss
```

Each name is one finger, and D a dummy. A unit in the middle of a row is split
by the axis, a finger on each side, and the rows split a device's fingers evenly
between its places, so every place of a device with a unit on the axis is one
finger, and a unit elsewhere is two names (`M4 M4`). The lower three rows are
the upper three turned half a turn: M1's two units are left in the upper middle
row and right in the lower, M2's the other way round, so the picture mirrors M1
to M2 and every other device to itself. The layout draws this array, but for
item 4: the rows of each pair face each other, and their sources join in the
channel between them (see [Dummies and turning](#dummies-and-turning)).

### The layout drawn

The diagram, `mirror_bank.stk`, declares the array's six rows, `r5` to `r0` from
the top, each with a dummy at each end (`dummies = 1`), between four tap rows of
`vss`, `tap3` to `tap0` (`rail`), the rows of each pair facing each other
(`sd = "down"` above, `"up"` below). No gap is stated: the lowering widens each
to the room that the routing needs. At the parameter-file sizes, the nine gaps
in order from `tap3` to `tap0`, as the rows' description reports, are:

- GF180MCU: 925, 1150, 925, 480, 2400, 480, 925, 1150 and 925 nm.
- SKY130: 200, 350, 170, 170, 675, 170, 170, 350 and 200 nm.

The diagram states the array's symmetry top to bottom (its frame's `mirror_y()`,
the rows and tap rows each other's images), so that the derived gaps keep every
row as far from the array's middle as its image, and the cell is marked its own
image top to bottom, so that its fill is mirrored too. Without it, the 3.6 µm
units' array on GF180MCU once derived its middle pair 35 nm nearer one tap row
than the other, its members' centroids 35 nm apart. Its tracks route the rows,
and `bazel build :mirror_bank_<pdk>_stick` writes the expansion as text:

- Each row's gates are collected on an `m2` track beside its tap row and fed
  right to `ibias`'s column.
- Each row's sources are collected on `m2` over the row and fed right to `vss`'s
  column `vss`; the rows of a pair join theirs on `m1` in the channel between
  them (`strap`).
- In the outer pairs' channels, `outc`'s and `outd`'s drains are collected on
  `m2` and fed right to their columns; one track collects `outd`'s drains of
  both rows of the pair.
- In the middle rows, the reference's drains, on `ibias`, are collected on `m2`
  over each row and fed to `ibias`'s column, and join on `m1` across the
  channel: M0 is a diode.
- `outa` and `outb` cross between the middle rows on two `m4` tracks, `t_outa`
  and `t_outb`, their four drains' accesses lifted to `m3` columns and joined to
  the tracks. The accesses mirror each other across the axis (`mirror_x`), and
  the lower ones are the upper ones turned half a turn about their own column
  (`half_turn`), so that both nets have the same lengths and via counts. The
  tracks end at the accesses' columns, so each spans the other's span mirrored
  across the axis. No statement holds them at mirror heights about the block's
  centre: on both tracks the outer column runs down to `r2` and the inner one up
  to `r3`, and a half turn turns down into up, so it pairs none of their points.
  The lowering stands them 307.5 nm either side of the middle channel's centre
  on sky130A, and 595 nm above and 645 nm below it on gf180mcuD. Each of the
  four `m3` columns stands beside its own contacts, outward of the middle row's
  inner `vss` contact on its side (`left_to_right`, with `inner`). The lowering
  stands them there unstated too, and the two orders stay as hints for its
  solve: without them its decide passes take 19.7 units of work against 10.6,
  for the same cell. The middle rows' collectors are each other's images in y;
  layer separation reduces the effect of their rightward branches on the
  crossing ("The shield").
- Six `m3` columns stand right of the array, from the left `shield_left`,
  `ibias`, `shield_right`, `vss`, `outc` and `outd`: `ibias` between its
  shields, which land on every tap row's rail on `m2`, as `vss`'s does.

`outa`'s and `outb`'s pins are their crossing tracks, on `m4` across the middle
of the cell; `ibias`'s, `vss`'s, `outc`'s and `outd`'s are lengths of their
columns, on `m3` at its right edge. A parent joins them on those layers. The
cell is 73.955 × 28.76 µm (2127 µm²) on gf180mcuD, 130 nm wider than at the port
since the lowering keeps the room of DMF.5's end pads, and 70.105 × 21.055 µm
(1476 µm²) on sky130A, 400 nm narrower and 180 nm taller, 0.3 % larger, since
the lowering's lengths are one level
([lowering_objective.md](../../docs/proposals/done/lowering_objective.md), step
7), and passes DRC and LVS on both, LVS comparing it with the schematic and the
dummies that its cell reports. When the bank drew its routing picture, the cell
was 75.175 × 28.96 µm (2177 µm²) and 71.74 × 21.68 µm (1555 µm²): the diagram
binds less than the picture's drawing did, and the lowering packs the outer
pairs' channels tighter, 1150 and 350 nm against 1250 and 710, and on sky130A
the middle one, 675 against 760 nm. On sky130A the middle tap rows, `tap1` and
`tap2`, each other's images, hold two rows of contacts each (`contact_rows`, a
table by PDK): with one row in every tap, the substrate's 780 contacts were 2.94
% of its channels' 768 µm², short of Ledare's rough estimate of more than 3 %
(GF180MCU's LU.7, as SkyWater's latch-up rules are under NDA), a shortfall that
the block listed; two hold 4.40 %. gf180mcuD's taps keep one row. The members'
centroids are within 10 nm of each other. The symmetry test compares 266
parasitics on each PDK with their mirror images' (by the symmetric pair,
`outa`'s with `outb`'s), and none differ beyond its limits.

Before and after layout, the range over each test's conditions:

|  | gf180mcuD | post-layout | sky130A | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| `outa`, `outb` ratio | 1.0025 to 1.0079 | 1.0026 to 1.0080 | 1.0003 to 1.0065 | 1.0009 to 1.0071 | 1 ± 1.5 % |
| `outc` ratio | 2.0050 to 2.0157 | 2.0056 to 2.0167 | 2.0006 to 2.0130 | 2.0029 to 2.0154 | 2 ± 1.5 % |
| `outd` ratio | 4.0101 to 4.0314 | 4.0111 to 4.0332 | 4.0013 to 4.0259 | 4.0047 to 4.0297 | 4 ± 1.5 % |
| Compliance (within 2.5 %) | 0.177 to 0.281 V | 0.177 to 0.283 V | 0.215 to 0.286 V | 0.210 to 0.291 V | 0.2 of the supply |
| Highest output (within 2.5 %) | 2.97 to 3.39 V | 2.97 to 3.37 V | 1.62 to 1.95 V | 1.62 to 1.95 V | 0.8 of the supply |
| Input voltage | 0.772 to 1.070 V | 0.772 to 1.070 V | 0.680 to 0.797 V | 0.680 to 0.798 V | at most the supply - 0.4 V |
| Current, the reference's and the outputs' | 45.10 to 45.31 µA | 45.11 to 45.33 µA | 45.01 to 45.26 µA | 45.05 to 45.30 µA | at most 49.5 µA |
| 3-sigma ratio spread, `outa` (its 95 % bound) | 2.45 % (2.78) | 2.43 % (2.75) | 2.59 % (2.93) | 2.59 % (2.93) | 3.5 % |
| `outb` | 2.30 % (2.61) | 2.28 % (2.58) | 2.96 % (3.35) | 2.97 % (3.37) | 3.5 % |
| `outc` | 1.91 % (2.16) | 1.89 % (2.14) | 2.32 % (2.63) | 2.32 % (2.63) | 3.5 % |
| `outd` | 1.83 % (2.07) | 1.81 % (2.05) | 1.97 % (2.24) | 1.97 % (2.24) | 3.5 % |
| Coupling of the outputs to `ibias` |  | 7.94 fF |  | 8.82 fF | at most 13.8 fF, 24.1 fF |
| Area | 2127 µm² | 2127 µm² | 1476 µm² | 1476 µm² | at most 2709 µm², 2240 µm² |

The compliance's worst after layout is the qualification table's today: on
sky130A 0.291 V, 90 % of its 0.324 V limit at 0.9 of the supply, moved from
0.285 V by SKY130's stress model (commit a2f888119, commit b9e1813c8), and on
gf180mcuD 0.283 V, from 0.281 V, by Ledare's rough estimate of the stress
(commit 987361fc9). The spreads, the coupling and the area are today's too, and
the other rows' ranges as at the port.

The port from the routing picture to the diagram moved none of the worst values
that the spec records of the rows above the coupling by more than 0.1 mV, and
the step's by at most 0.7 % (its qualification tables before and after, in its
merge request).

The bank has no supply pin, so its currents don't depend on the supply, and at a
given corner and temperature the band ends above half the supply at one voltage,
whatever the supply; the highest output is the supply where that voltage is
above it. Within the band of 2.5 %, on gf180mcuD that voltage is below the
supply after layout at every corner and temperature at 1.1 of the supply, at -40
and 27 °C at the nominal supply, and nowhere at 0.9 of it; on sky130A, below the
supply at 1.083 of it at -40 °C and, but at ss and sf, at 27 °C, and at the
nominal supply at -40 °C but at sf. The smallest margins are there, `outc`'s:
3.045 V post-layout against 2.904 V on gf180mcuD (at ff), and 1.646 V against
1.56 V on sky130A (at fs), 4.9 and 5.5 %. The spreads before and after layout
are of the same samples, each finger's values dealt by its identity and a
schematic device's its fingers' sum over the root of their number
(ledare/sim/mismatch.py), so they differ by what the layout does, 1 % or less,
and the spec holds each one's 95 % bound to the limit. Every worst spread is at
fs or ff and -40 °C, and at tt every spread grows towards -40 °C. When ngspice
drew the values in the netlist's order, which extraction lists the fingers in,
the spreads after layout were 2.10, 2.00, 2.00 and 1.65 % on gf180mcuD and 2.41,
2.32, 2.31 and 1.86 % on sky130A, and in the cell that the stated gaps drew,
which dealt them to other fingers, 2.08, 2.01, 1.97 and 1.73 % and 2.22, 2.54,
2.12 and 1.85 %.

Condition by condition, layout moves the ratios by +73 to +122 ppm of their
weights (`outa` and `outb`), +284 to +471 ppm (`outc`) and +263 to +438 ppm
(`outd`) on gf180mcuD, and by +375 to +586, +785 to +1221 and +597 to +929 ppm
on sky130A, at least 12 times inside the 1.5 % tolerance; the compliance by up
to 0.4 mV (gf180mcuD) and 4.7 mV (sky130A), before the extraction's stress
(commit a2f888119, commit b9e1813c8 and commit 987361fc9) took its worst after
layout 1.4 and 5.0 mV above the schematic's, the highest output by up to 32 and
46 mV down, and the input by 0.3 and 0.5 mV up. (A ratio's move in ppm of its
weight is the change of the ratio over its weight, the measure of the 1.5 %
tolerance.) `vss` carries the units' source current to its column at the cell's
right edge, and the symmetry test finds the members' mean potentials on it and
on `ibias` at most 21.5 µV (gf180mcuD, the gates' on `ibias`) and 53.6 µV
(sky130A, the sources' on `vss`) apart (see [Matching](#matching)). The currents
are small, 45 µA in all through `vss`. In a DAC, `ibias` is the sensitive net,
the gate of every unit, and the outputs are aggressors; their wiring has 5.19,
5.17, 19.49 and 20.54 fF to the block's other nets (`outa` to `outd`) on
gf180mcuD and 6.82, 6.81, 23.35 and 24.23 fF on sky130A, which a DAC's settling
would see.

### Dummies and turning

A dummy finger at each end of every row gives the end units the gate beside them
that the others have (item 3). The rows draw their own (`row(..., dummies=1)`,
step 6 of [proposals/done/matching.md](../../docs/proposals/done/matching.md)):
a finger of the units' width and length beside each row's end unit, sharing its
source region on `vss`, its outer region joined to that one and its gate tied to
its outer region, all on `m1` where it is, so that it is off, conducts nothing
and needs nothing routed. The cell reports them, and LVS compares them with the
schematic's devices and these.

The rows of each pair between two tap rows face each other, the upper row's
sources and drains down and the lower one's up: their drains share the channel
between them, and their sources join there. A sweep after layout compared this
turning, on the rows engine's layout of the bank, with the rows turned as that
engine chose and with every row's sources towards its tap row, as item 4 wanted,
and the rows' dummies with MD, a schematic dummy. All passed DRC, LVS and the
spec on both PDKs, and fell short of the same matching rules. The other two
turnings made the cell 3.4 to 7.8 % smaller. Turned as the engine chose, `outc`
and `outd` moved 1.9 to 3.3 times as far after layout, from the sources' drops;
with every row's sources towards its tap row, `outd` moved 1.8 times as far on
sky130A, and less on gf180mcuD only through the extraction's tie of the tap
rails through the substrate. MD drew the same layout but for the dummies' ties,
with a part and a parameter that only the layout needed (decisions/blocks.md,
"The mirror bank's dummies are the rows'"). The parameters that chose these for
the rows engine's layout, `dummies`, `dummy_fingers` (MD's) and `turning`, went
with that layout, as did `ibias_shield`, as the layout states its shield (see
[The shield](#the-shield)).

## Matching

The schematic's matched groups (`intents` in `mirror_bank.schi`; see "Matching
helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)):

- the bank, M0 to M4, 2 : 2 : 2 : 4 : 8 units, precise, as a DAC's current
  sources are: the picture was drawn for the bank as a current-steering DAC's
  unit sources too (see "The picture wanted"), though the spec, which holds each
  ratio's spread to 3.5 % at 3 sigma for the bias use, would ask for less;
- the unit outputs M1 and M2, `outa` and `outb`, precise too, between
  themselves: a DAC's LSB and its dummy LSB, which a group of their own keeps
  checked by the rules that the bank falls short of.

What the layout meets (`:mirror_bank_<pdk>_matching`, gf180mcuD / sky130A; the
shortfalls are listed in `known_violations`):

| Group | Level | Meets | Falls short of |
| -- | -- | -- | -- |
| M0 to M4 | precise | minimal | same diffusion lengths (29.7 / 29.8 % apart), dispersion (106 / 118 % of the group's mean squared distance from its centroid), same metal (`m2` over 14.1 to 21.2 % / 7.2 to 10.8 % of the members' gate areas); on gf180mcuD same wiring (on `ibias`, M0's gates 6.83 ohms a finger to M3's and M4's 16.8 and 16.3, 59.3 % apart; on sky130A 8.58 %, within it) |
| M1, M2 | precise | precise | None |

The array meets common centroid (every member's centroid within 10 nm of the
others'), interdigitation, the current direction, compactness and the same well
edges, and the rows' dummies, which the cell reports and compactness lets into
the array, put a gate beside every unit's fingers on both sides. What it falls
short of follows from the array. The reference is the centre units of the two
middle rows and `outa`, `outb` and `outc` end units only, which have 9.0 µm of
diffusion beyond their outer gates against the centre units' 26.0 µm on
gf180mcuD, so their stress terms are 29.7 % apart; on sky130A, 8.54 against
25.11 µm, 29.8 % apart, which SKY130's models, given those SA and SB, turn into
a move of `outa`'s, `outb`'s and `outc`'s ratios by −1880 ppm at tt against the
reference, more than the wiring moves any ratio after layout
([proposals/done/matching.md](../../docs/proposals/done/matching.md), "STI
stress (LOD) on SKY130"). GF180MCU's models leave the effect out. And the
reference's fingers are all near the array's middle and the outputs' around
them, so the reference's second moments along x are 18.1 µm² on gf180mcuD,
against 163 to 309 µm² of the outputs': a gradient's quadratic term moves the
reference against the outputs. That isn't the reference's place but the rows':
with three units a row, a row's centre unit straddles the axis and is its own
image, so M1 and M2, each other's images, can only be end units (309 µm²), and
whichever members have the six centre units have smaller moments, wherever the
reference is; another arrangement of the units in the rows, not of the
reference, would be needed. Neither PDK's extracted transistors carry the
distances from their gates to the diffusion's edges (`sa`, `sb`) that the
models' stress terms would need, so no simulation here shows the first, and the
spec's gradients are linear, so it doesn't show the second.

The columns stand right of the array but the crossing's, so neither group has
unrelated metal over its gates beyond the 1 % that MP.10 allows: on sky130A the
crossing's `m3` and `m4` stand over 0.034 % of M1's and of M2's gate area,
`outb`'s over M1 and `outa`'s over M2, alike. The collectors over the rows are
`m2`: over 21.2 % of M0's gate area on gf180mcuD and 21.1 % of M1's and M2's, as
the middle rows collect the reference's drains as well as their sources, and
over 14 % of M3's and M4's (10.8, 10.6 and 7.2 % on sky130A): the bank's
`equal_metal_coverage` shortfall. The unit outputs have equal coverage and meet
every precise geometric requirement. Stated in the routing picture that the bank
drew then, the same metal held neither way: kept off the gates
(`same_metal(..., coverage="none")`), the lowering refuses after its solver's
budget runs out (commit 3bfb2c465); covered alike (`coverage="equal"`), it
refuses in under 4 s on either PDK, as what covers M0's gates stands where the
rows' contacts put it, and M3's collectors can't stand where they would cover as
much.

After layout, the symmetry test (`:mirror_bank_<pdk>_symmetry`) compares the
members by precise's parasitic rules, at the typical DC state that the spec
declares (`nominal_outputs` in `mirror_bank.spec`: the reference current in and
the outputs at half the supply, as `test_ratios` and `test_matching` simulate
the bank). The same drops are within their limits, a tenth of two units' random
offset scaled to the members' fingers: the largest difference is of the gates'
mean potentials on `ibias`, `outb`'s and `outd`'s 21.5 µV apart on gf180mcuD
(limit 65.9 µV), and of the sources' on `vss`, the reference's and `outc`'s 53.6
µV on sky130A (65.4 µV), 82 % of the limit, which takes the lower 95 % bound of
the units' spread over 100 samples; the unit outputs' are alike. The bank falls
short of the same coupling, which `known_violations` lists: each output's drains
are collected and fed to its column on wiring whose length doesn't follow its
number of fingers, so per finger `outa`'s and `outb`'s 4 couple 0.40 fF to
`vss`, `outc`'s 8 1.37 fF and `outd`'s 16 0.68 fF on gf180mcuD (0.26, 1.38 and
0.68 fF on sky130A), and to `ibias` 0.31, 0.27 and 0.20 fF (0.45, 0.26 and 0.20
fF), where the limit is 0.01 fF and 1 %. A ratioed group's drains can't be wired
alike per finger short of wiring every unit alike. The reference, whose drain is
on `ibias`, is left out, as a diode is, and the unit outputs' coupling is left
to the symmetry test's pairs, which find them alike.

### Gradients

The spec's gradient test measures each output's ratio, with the outputs at half
the supply, at tt, 27 °C and the nominal supply, under linear gradients across
the die, each finger shifted by its place in the cell (see "Gradients across the
die" in
[writing_a_block.md](../../docs/writing_a_block.md#gradients-across-the-die)),
from one set of sixteen operating points for the four outputs (the spec's
`gradients`, by key). A ratio's error per unit of gradient is in ppm of its
weight: per mV/mm of threshold gradient (the spec's µm/V) and per %/mm of
current factor. Worst over the direction, before / after layout:

|  | `outa` | `outb` | `outc` | `outd` |
| -- | -- | -- | -- | -- |
| gf180mcuD, threshold | 0.018 / 0.007 | 0.018 / 0.008 | 0.018 / 0.011 | 0.018 / 0.017 |
| gf180mcuD, current factor | 0.068 / 0.024 | 0.068 / 0.025 | 0.068 / 0.037 | 0.068 / 0.059 |
| sky130A, threshold | 0.040 / 0.030 | 0.040 / 0.029 | 0.040 / 0.030 | 0.040 / 0.010 |
| sky130A, current factor | 0.067 / 0.092 | 0.067 / 0.088 | 0.067 / 0.091 | 0.067 / 0.020 |

- The common centroid cancels each output's error against the reference to a
  common shift, the same for every output before layout, as the array's centre
  is off the cell's, which moves the ratios by the outputs' drain voltage
  against the diode's; after layout the wiring moves it, by up to 0.05 ppm per
  %/mm. Before layout the figures followed the cell drawn, as the gradient took
  each finger's place in it, while the check before layout measured them, which
  now leaves the gradients' test to the check after layout: the diagram's,
  smaller than the picture's, moved them from 0.022 and 0.054 ppm per mV/mm, and
  after layout sky130A's threshold's up to 1.7 times, from 0.018.
- Against the limits, 350 ppm per mV/mm and 3500 ppm per %/mm, the array takes
  at most 0.009 % and 0.003 %. A scratch copy of the bank, drawn by the rows
  engine with each transistor's units together (`M4` in the top two rows and one
  more, `M3` below them, and the reference and the unit outputs in the bottom
  two rows), erred by 52 to 155 ppm per mV/mm and 70 to 171 ppm per %/mm: 31 %
  (gf180mcuD) and 44 % (sky130A) of the threshold's limit. At 10 mV/mm, its
  `outa` would be off by 0.11 % and 0.15 %, against 2.1 and 2.2 % of random
  error at 3 sigma after layout; for it to fail, a spec would have to assume
  more than 32 mV/mm (gf180mcuD) or 23 mV/mm (sky130A).
- So the spec doesn't need the common centroid at the gradients that it assumes,
  though it needs it within a factor of two on sky130A. It stays: the bank is
  precise (see Matching), as a current-steering DAC's sources would be, which
  asks for a common centroid, and the matching test checks it.
- sky130A's extracted netlist has 11,206 resistors, mostly the contacts along
  the poly heads that join a row's gates and along the tap rows, which Magic
  extracts one by one (gf180mcuD's has 350), so its post-layout simulations take
  longer than the schematic's.

### G13's relaxed spaces

On gf180mcuD the layout draws two nets' metal at G13's relaxed space, 10 % above
the least, but the diagram states `allow_min_space` on `m2` there
(`when = gf180`): the rows' m2 tracks at the relaxed space would stand the
matched groups' rows 5.17 µm apart, past the 5 µm that their compactness allows
(see Matching).

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/mirror_bank:mirror_bank_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
