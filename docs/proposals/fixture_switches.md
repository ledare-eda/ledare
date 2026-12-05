<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a switch and the controlled sources among a fixture's elements

Status: proposed on 2026-12-05. Nothing is built. The figures are of main
`0316c0c9a`, from decks run by hand on the pinned ngspice
([What was measured](#what-was-measured)).

A fixture's elements are `dut()`, `vsource`, `isource`, `resistor`, `capacitor`,
`inductor` and `driver(dut())`
([bench_format.md](../bench_format.md#elements-ground-and-parameters)). There is
no switch and no dependent source among them: only the block under test and a
driver's gates change their conductance with a voltage, and only an independent
source follows a waveform. So a fixture can't hold a neighbour of the block
under test that switches or decides. This proposal adds three elements: a
voltage-controlled switch, `switch`, and the two linear controlled sources that
the circuit format already has, `vcvs` and `vccs`. It declines a behavioural
source.

## Why

Two reports from a downstream 12-bit SAR ADC, and three of this repository's
blocks, need a fixture node that is driven for part of a transient and left to
itself for the rest:

- The downstream comparator's bench measures what the comparator leaves on the
  sampler's 2 pF hold capacitor. The sampler tracks through about 1 kΩ and then
  opens. The bench has two fixtures' worth of runs, the resistor at 1 kΩ and at
  100 MΩ, so the moment of opening is never simulated, and the open run starts
  from an operating point instead of from the state that the offset cancellation
  leaves.
- The double tail's bench puts 100 MΩ beside each of the DAC's capacitors "so
  that the inputs have a level at DC" (blocks/double_tail/double_tail.bench,
  `RDP`).
- The folded cascode's and the Miller OTA's switched-capacitor fixtures put 1 GΩ
  from the level shift to `inn` as the DC feedback, where a stage of that kind
  usually has a reset switch, which "moves the output by 0.01 % of a step in a
  settling time" (blocks/folded_cascode/folded_cascode.bench, `RF`).

The second downstream report asks for a closed loop around a SAR logic block: an
ideal DAC from the block's twelve outputs and an ideal clocked comparator back
to its `cmp` input. Its workaround is a type of about 600 lines that drives
`cmp` with the decisions that an ideal comparator would make if the logic were
right, then checks each against the DAC level that the simulated outputs
present. Agreement makes that run the loop's only so far as the driven waveform
is the comparator's own, in its initial state, its sampling times and the delay
and edge of each decision
([bench_format.md](../bench_format.md#what-a-fixture-doesnt-model)), and the
converter's own bench closes the real loop. What it costs beside is a weaker
diagnostic: a wrong logic is reported at its first wrong decision, not as the
code that the loop would have converted.

## What

```python
"SW": switch(
    on = q("1 kohm"),
    off = q("1e12 ohm"),
    threshold = condition().vdd / 2,
    width = q("0.1 V"),
    at = (10, 26),
),
"EBUF": vcvs(q("1 V/V"), at = (40, 26)),
"GSUM": vccs(q("1 mS"), at = (40, 40)),
```

- **`switch`** has pins `a`, `b`, `cp` and `cn`. Its resistance from `a` to `b`
  is `on` where `v(cp, cn)` is at least `threshold + width / 2` and `off` where
  it is at most `threshold - width / 2`. Between them, with `s` the control's
  place in the band from 0 to 1, `1/2 + (v(cp, cn) - threshold) / width`, its
  logarithm goes from `off`'s to `on`'s as `3 s^2 - 2 s^3`, so that its slope is
  0 at both ends ([The transition's law](#the-transitions-law)). Each of the
  four is written; none has a default.
- **Its values are bounded,** so that every simulator can realise the law and
  none approximates it unseen ([measured](#the-card-at-its-values-bounds)). The
  validators refuse a value that isn't finite, a resistance outside 1 µΩ to 1e15
  Ω, an `off` below `on`, and a `width` below 1 nV or below 1e-9 of the
  threshold's magnitude. A simulator's compiler that can't write a switch within
  those bounds to its law refuses it where it compiles the deck, naming the
  element. The law is stated so as to round nowhere that it needn't: the place
  from the band's centre, never from its low end, which a narrow band's
  threshold would absorb, and the two resistances' logarithms apart, never their
  ratio's, which can overflow for finite values.
- **`vcvs(gain)`** and **`vccs(transconductance)`** have pins `p`, `n`, `cp` and
  `cn`, as parts.py's and circuit.proto's `Vcvs` and `Vccs` have.
- The control is a net, never a waveform of the element's own. A fixture's
  `vsource` pulses it, a type drives that source, or an output of the block
  under test controls it. So the rule that a simulation drives independent
  sources alone stands as it is.

The switch carries no charge, so it injects none and its control has no
capacitive feedthrough: it is the neighbour without those. Inside its band the
control does modulate the current through it, a transconductance of `v(a, b)`
times the conductance's slope: 9.830 µS at the middle of a band of 0.1 V with 1
V across a switch of 1 kΩ and 1 TΩ, as its law gives and ngspice's AC analysis
returns. A block's bench that uses it measures the block's own share, and the
neighbour's share is measured where the real neighbour is placed, in their
parent.

### The switch in each analysis

- **At DC and in a transient** it is the law above of its control at that
  instant. It has no state, so no hysteresis, and no charge. At an operating
  point it is in the state that its control's DC value gives, so a fixture that
  opens a switch during a transient has one run whose start is the tracking
  state.
- **In an AC analysis** it is its linearisation at the operating point: the
  conductance that the control's DC value gives, from `a` to `b`, and a
  transconductance from the control, `v(a, b)` times the conductance's slope,
  which is 0 outside the band and where no voltage is across the switch.
  Measured: a switch that is on, 1 kΩ into 2 pF with 1 MΩ beside it, has a
  resistor's gain and phase at their corner, 0.7067533164 and -44.9713664
  degrees each.
- **In a noise analysis it is noiseless,** as the controlled sources are.
  Measured, on SPARSE as a `Noise` analysis solves: 4.071372 nV/√Hz at 1 kHz
  from a 1 kΩ resistor at 27 °C, and 0 from the switch held on at 1 kΩ. A
  fixture that wants its on resistance's noise puts a `resistor` in series and
  gives the switch a small `on`. bench_format.md says so where it describes the
  element, and a test holds it (step 2).
- **In a Monte Carlo run** it has no mismatch, as no ideal element has.

### The loop around a logic block

The three elements are enough for the downstream loop, at 24 elements beside the
fixture's own:

- the DAC is twelve `vcvs` in series, of gains 2^i / 4096;
- the input is held by a switch that the block's `sample` closes, into the
  sampler's capacitance;
- the comparator is a pair of switches, one from the supply and one from ground
  to a node, controlled by `v(vin, vdac)` and by `v(vdac, vin)`;
- its decision is taken at the falling edge of the block's `cmp_clk` and held
  until the next by two switches into two capacitors, the first closed while
  `cmp_clk` is high and the second while it is low, each buffered by a `vcvs` of
  gain 1.

**What the comparator needs.** A decision is the one that `vin > vdac` gives
where three things hold, each of which the bench states and none of which the
elements check:

- **The difference at the sampling edge is at least half the band,** the
  difference that the nodes have there, not the input's nominal one. Then one
  switch of the pair is `on` and the other `off` exactly. Inside the band the
  pair's two resistances are both between the two, and the node's level and its
  speed depend on the difference.
- **That difference has stood for long enough before the edge** for the pair's
  node and the first hold to follow it: some time constants of `on` and their
  capacitances.
- **The second hold's transfer after the edge is over before the block reads the
  decision.**

Measured on the pair and one hold alone, with the previous decision the opposite
one, a band of 20 µV, switches of 1 kΩ and a hold capacitor of 100 fF, the level
held of a supply of 3.3 V where the new decision is 0 V:

| Difference | Tracked for 49 ns | Tracked for 5 ns |
| -- | -- | -- |
| 0 | 3.249 V | 3.294 V |
| 1 µV | 3.064 V | 3.271 V |
| 2 µV, a tenth of the band | 2.351 V | 3.169 V |
| 8 µV | 10.5 nV, decided | 12.9 nV, decided |
| 10 µV, half the band | 3.3 nV, decided | 3.3 nV, decided |

So half the band is where the plateaus are certain, not where deciding starts:
at 8 µV the pair already decides, and below that the held level is in part the
previous decision, more of it the shorter the tracking. A band of 2 µV gives the
same figures at a tenth of each difference, and no run rejects a time point. An
ideal comparator's `vin > vdac` at equality is no requirement that this one can
meet.

**The downstream SAR logic in this loop** ([measured](#the-sar-logics-loop))
converts the bench's four inputs to their four codes, and inputs 0.02 LSB either
side of a threshold to the codes either side.

This is offered as possible, not as the recommended form. A type that drives the
decisions and checks them stays valid, and
[bench_format.md](../bench_format.md#what-a-fixture-doesnt-model) describes it.

## The simulator

**ngspice's own switch is not the element's realisation.** `Switch` is outside
the 14 device types of the solver's DC refinement, so one `S` card in a deck
turns the refinement off for the whole deck
([ngspice decisions](../../ledare/toolbox/ngspice/docs/decisions.md), "Every
deck enables DC KLU residual refinement and nonlinear KCL checking ..."). That
refinement is what solves the downstream converter's extracted decks, the
comparator's among them.

The netlister instead writes the switch as a behavioural current source, a
conductance that is a function of the control, which ngspice holds as `ASRC`,
one of the 14:

```text
B<name> a b I = v(a,b) * exp(-ln(off) + (ln(off) - ln(on)) * s * s * (3 - 2 * s))
```

where `s` is `min(max(0.5 + (v(cp,cn) - threshold) / width, 0), 1)` and the two
logarithms are written as numbers.

The law is circuit.proto's, stated on the device's message, and each simulator's
compiler writes it in its own words, so that a fixture means the same on another
simulator.

### What was measured

Decks and their scripts in the ignored `scratch/fixture_switch/`, on
`//third_party/ngspice:ngspice` with the decks' options
(`klu klu_refine=apply klu_refine_kcl=on`) and the requests' `.spiceinit`
(`set ngbehavior=hsa`). The switch is 1 kΩ and 1 TΩ throughout, ngspice's own
`S` too.

The refinement's scope, on a floating chain of five 1 mΩ wires behind 500 GΩ,
whose exact answer is 3.3 V:

| Deck | Result |
| -- | -- |
| The chain alone | in scope, 3.300000000000000 V |
| With an `S` switch elsewhere in the deck | `scope=off reason=Switch`, 3.302639726738357 V |
| With the cubic `B` switch elsewhere in the deck | in scope, 3.300000000000000 V |

#### The card at its values' bounds

The card's current with 1 V across the switch, against the law's
(`scratch/fixture_switch/limits.py`):

| Switch | Control | The law's | ngspice's, as a ratio of the law's |
| -- | -- | -- | -- |
| 1 µΩ and 1e15 Ω, a band of 0.1 V at 1.65 V | on, three quarters, the middle, a quarter, off | 1 MA, 523.3 A, 31.62 µA, 1.911 pA, 1 fA | each within 1e-10 of 1 |
| 1 kΩ and 1 TΩ, a band of 1 nV at 3.3 V | three quarters, the middle, a quarter | 39.24 µA, 31.62 nA, 25.48 pA | 0.999996, 0.999997, 0.999988 |
| the same at a threshold of 0 V, a comparator's | three quarters, the middle, a quarter | the same | each within 1e-10 of 1 |
| `on` of 1e-100 Ω, which the validators refuse | on | 1e100 A | 0.1: ngspice's `exp` returns at most 1e99 |
| a band of 1e-17 V at 1 V, which they refuse | the middle, its place from the band's low end | 31.62 nA | 0.00003: the low end rounds to the threshold |

So within the bounds the card is the law to ten digits, but for the narrowest
band at a threshold far above it, where the control's own value, a double near
3.3 V, places it in the band to no better than a part in two million, and the
current is right to five digits. The two refused cases are the review's, each
wrong without a word, which is why the bounds are the format's and not left to a
simulator.

#### The transition's law

Five laws of the resistance's logarithm across the band were compared: linear
with a clamp at each end (`clamp`), the cubic above (`cubic`), the quintic
`10 s^3 - 15 s^4 + 6 s^5`, and a `tanh` scaled to be within 3.4e-4 of its ends
at the band's ends (`tanh4`) or closer (`tanh8`); and ngspice's `S` beside them.

- **Where the control is a source,** the laws agree. A 100 kHz sine tracked into
  2 pF and held, the control's edge 10 ps, 100 ps and 10 ns and the band 0.1, 1
  and 3 V: `clamp`, `cubic` and `tanh4` hold within about 0.02 mV of each other
  where the edge is 10 ps or 100 ps. Where it is 10 ns, the law sets when in the
  edge the switch opens, and they differ by 0.3 mV at a band of 1 V and 1.9 mV
  at 3 V. None rejects a time point; `S` rejects 3 to 5.

- **A `tanh` that isn't scaled is wrong.** One that is 0.12 and 0.88 at the
  band's ends holds 2.0086 V for 2.0212 V with a band of 3 V: its switch is 7.9
  kΩ where the bench wrote 1 kΩ.

- **Where the switch is in a loop, the clamp fails.** A switch from the supply
  to a loaded node, closed where the node is below a reference, over 75 cases:
  bands of 20 µV to 0.1 V, five references and loads of 10 kΩ to 100 MΩ. In 70
  of them the operating point is inside the band; in the other 5 the switch is
  on and the node below its reference. An `op` and a transient are a deck each.
  A start is direct where ngspice's first Newton solve converges, else by its
  gmin stepping, else by its source stepping, else there is none:

  | Law | `op`: direct, gmin, source, none | Transient's start: direct, gmin, source, none | Iterations, median: `op`, transient |
  | -- | -- | -- | -- |
  | `clamp` | 5, 22, 48, 0 | 5, 22, 32, **16** | 2,503, 3,053 |
  | `cubic` | 5, 61, 9, 0 | 5, 61, 9, 0 | 1,018, 1,432 |
  | quintic | 5, 61, 9, 0 | 5, 61, 9, 0 | 1,017, 1,431 |
  | `tanh4` | 5, 65, 5, 0 | 5, 65, 5, 0 | 941, 1,355 |
  | `tanh8` | 5, 65, 5, 0 | 5, 65, 5, 0 | 1,016, 1,430 |
  | `S` | 5, 0, 0, 70 | 5, 0, 0, 70 | 2,964, 2,964 |

  So every law needs stepping wherever the point is in the band. The clamp's
  `op` always finds one, but 16 of its transients don't start, and it needs
  source stepping in 48 cases for the cubic's 9 and `tanh4`'s 5. `S` has no
  operating point in any of the 70.

The cubic is chosen. Its every deck started, it is `on` and `off` exactly
outside the band, so that a bench's figures are the switch's, and it is what
other simulators' smooth switches do: SIMetrix's and Simscape's references give
the same cubic of the logarithm, and LTspice's describes "a low order polynomial
fit to the logarithm of the switch's conduction". `tanh4` needed source stepping
in 4 cases fewer and 5 to 8 % fewer iterations, but is 0.7 % above `on` at the
band's end. The quintic gained nothing over the cubic.

#### The SAR logic's loop

The downstream SAR logic's `conversions` request (typical, 27 °C; four
conversions in 4.3 µs; its netlist the downstream's pin's, Ledare `35571c24d`,
on this repository's ngspice and models), as its type drives `cmp` and with
`cmp` from [the loop above](#the-loop-around-a-logic-block), its band 20 µV:

| Deck | Inputs, in LSB | Codes read from `d0`...`d11` | Refinement | Time points accepted, rejected | Iterations |
| -- | -- | -- | -- | -- | -- |
| `cmp` driven by the type | the bench's | 2730, 1365, 0, 4095 | in scope | 48,560, 924 | 151,241 |
| The loop | the bench's: 2730.5, 1365.5, 0.3, 4095.5 | 2730, 1365, 0, 4095 | in scope | 48,431, 946 | 150,284 |
| The loop | 0.02 above a threshold: 2730.02, 1365.02, 1.02, 4095.02 | 2730, 1365, 1, 4095 | in scope | 48,414, 932 | 150,191 |
| The loop | 0.02 below one: 2729.98, 1364.98, 0.98, 4094.98 | 2729, 1364, 0, 4094 | in scope | 48,452, 972 | 150,342 |
| The loop | 2048.5, 2047.5, 1.5, 3003.5 | 2048, 2047, 1, 3003 | in scope | 48,394, 943 | 150,102 |

Each code is the ideal converter's of its input, the floor of its level in LSB
within 0 and 4095. A code is read once, half a period into the next conversion's
first period, each of `d0`...`d11` within a tenth of the supply of a rail and
`eoc` high.

The three conditions [above](#the-loop-around-a-logic-block), read from the
loop's waveforms at the twelve falling edges of `cmp_clk` that are a
conversion's trials:

- **The difference:** the inputs 0.02 LSB from a threshold are 16.11 µV from it
  nominally. The least `|vin - vdac|` at a trial's edge was 15.875 to 16.352 µV
  over those eight conversions, outside the half band of 10 µV, and 402.5 µV or
  more in the other runs. The held input is not the nominal one to better than a
  few tenths of a microvolt, so a bench's margin is of the difference that its
  run shows.
- **Its standing:** in the conversion whose every edge was read, `cmp_clk` is
  high for 6.5 ns before each trial's edge, and the difference a nanosecond
  before the edge was within 0.3 µV of the edge's; the time constants are 0.1
  ns.
- **The transfer:** at each conversion's closest edge the pair's node and the
  first hold were at their rail, and over every trial `cmp` came within 1 % of
  the supply of its rail at most 0.50 ns after the edge. The downstream type's
  own decisions appear 7 ns after the edge, its `decision_time`, so this loop
  gives the block its decision earlier than its comparator would.

Not measured: the loop at another corner or at the bench's clock skews, a wrong
logic's diagnostic, and what the downstream type reads beside the codes: its
outputs' settling and stability and the control waveforms' timing.

#### The double tail's decks

Three requests of the double tail at ss and 125 °C, each with its `RRDP` and
`RRDN` of 100 MΩ as they are and as cubic switches that a source opens over 100
ps:

- the schematic's ComparatorCycles, five cycles of 5 ns
  (`//blocks/double_tail:double_tail_gf180mcuD_simulations_plan_0`);
- the extracted netlist's same request (`..._postlayout_simulations_plan_0`);
- an electromigration activity's metered transient, which solves on SPARSE and
  stores its last period (`..._electromigration_simulations_plan_0`), at 1.1 of
  the supply.

The readings are of the kinds that the spec's types take, not the types' own:
the inputs 150 ps before the middle of the last cycle's rising edge of the
clock, the last decision's time from that middle to the outputs' difference
crossing half the supply, and the supply's charge in the last cycle.

| Deck | Variant | `inp`, `inn` | Decision's time | Supply's charge | Accepted, rejected |
| -- | -- | -- | -- | -- | -- |
| Schematic | 100 MΩ | 1.651895, 1.646899 V | 456.530 ps | 489.2613 fC | 2,086, 0 |
|  | switch, open from 1 ns | 1.651894, 1.646898 V | 456.530 ps | 489.2613 fC | 2,092, 0 |
|  | switch, open from 2.5 ns, as the clock rises | 1.651894, 1.646897 V | 456.530 ps | 489.2613 fC | 2,086, 0 |
| Extracted | 100 MΩ | 1.651864, 1.646867 V | 616.380 ps | 553.2418 fC | 2,086, 0 |
|  | switch, open from 1 ns | 1.651863, 1.646866 V | 616.380 ps | 553.2418 fC | 2,092, 0 |
|  | switch, open from 2.5 ns | 1.651862, 1.646864 V | 616.380 ps | 553.2418 fC | 2,086, 0 |
| Metered, SPARSE | 100 MΩ | 2.900903, 2.905899 V | 422.188 ps | 595.9483 fC | 832, 0 |
|  | switch, open from 1 ns | 2.900902, 2.905898 V | 422.188 ps | 595.9483 fC | 838, 0 |
|  | switch, open from 2.5 ns | 2.900902, 2.905899 V | 422.188 ps | 595.9483 fC | 832, 0 |

The first cycle's decision time, 469.959 ps on the schematic, and its charge are
the same in the three variants to six digits, as are the metered deck's RMS
currents of its tail and of an input device. With ngspice's `S` in the switches'
place each deck is out of the refinement's scope, rejects 3 time points, and its
inputs differ from the resistor's by about 3 µV.

So these decks solve with the switch, and their readings move by at most 3 µV on
an input at the seven digits read, and not at all in a decision's time or a
cycle's charge at six. That is not the spec's verdict: its types' own figures,
its offset searches, its Monte Carlo and its gradient tests weren't run, nor its
other conditions, and they are step 4's gate.

Not measured anywhere: a switch in a Monte Carlo deck.

## Steps

1. **The circuit:** a `Switch` device among circuit.proto's ideal elements, its
   law in its comment, and its facts beside `Vcvs`'s in devices.py and
   devices.rs: its pins, and that it is a testbench's. The validators
   (validate.rs and validate.py, with their parity cases) refuse it outside a
   testbench, and refuse a value that isn't finite, an `on` or a `width` that
   isn't more than 0 and an `off` below `on`. Every match over a device's kind
   gains the switch's arm, each saying what it does with one. Today those are in
   ledare/circuit (devices, validate, floating, net_names, intents and the
   parity answers), the ngspice compiler (adapt.rs and deck.rs: a switch is no
   cornered passive and no independent source, so a drive of one is refused in
   the words that refuse a `vcvs`), ledare/spec/runner's lookup.rs, sign-off
   (measure's transform.rs and extract.rs, electromigration's entering.rs,
   symmetry and the table's voltages.rs), the layout's statements and finishing,
   the bench view's fill.rs, the mismatch models' `class_cells`
   (ledare/toolbox/ngspice/models/mismatch_models.py, whose match is exhaustive
   though its class filter passes no ideal element), and the tests of
   ledare/sim/names and of matching's reports. The bench view's
   card_names_test.py wants a specimen of every device kind and holds its card's
   name to the netlister's, so the switch gets one there. Two of them aren't the
   ideal elements' usual refusal: floating.rs's `gates` reads manufacturable
   modules only, so a testbench's switch is never a path there; and
   transform.rs's `metered` copies a testbench's own devices as they are, so an
   activity's metered deck keeps its fixture's switch, as
   [the double tail's](#the-double-tails-decks) did by hand.
2. **The netlister:** spice_writer.rs writes the `B` card. An operating point's
   capture already lists `b` devices (`show ... b : i v`), so its reader says
   what a switch's line is. Tests on the pinned ngspice hold the switch's
   contract: a deck with one stays in the refinement's scope (beside
   `decks_ngspice_test.py`'s, on ngspice's debug line), an on switch is a
   resistor in an AC analysis, and it is noiseless.
3. **The format:** the three words in roles.rs's `ElementKind` and
   format.proto's `Element`; the reader, the checker (each value's dimension:
   ohm, V, V/V, S) and the printer; walk.rs's walk of a fixture's expressions
   and hooks_spec.rs's retention of the formulas that a hook's fixture reads,
   each of which lists an element's values by its kind, so that a switch's named
   values reach a sign-off activity's fixture; geometry.rs and the runner's
   testbench builder and its validation; a symbol for each among the schematic
   geometry's ideal symbols, and the bench view.
4. **The first user and the documents:** the double tail's `RDP` and `RDN` as
   switches that a source of its fixture opens in the first reset. Its gate is
   its spec's checks before and after layout, with its Monte Carlo, its offset
   searches and its gradient test, and its six activities' sign-off checks, each
   figure beside the resistor's: it is adopted where no limit moves, and
   otherwise the figure that moved is explained before a limit is. Then the
   elements in bench_format.md, with the switch's contract in each analysis, and
   the decisions in specs.md and schematics.md. bench_format.md's "What a
   fixture doesn't model" then shrinks to the behavioural source.

Steps 1 and 2 change no existing deck: no fixture has the element until step 4.

## Decided

- **The transition's law is the cubic of the resistance's logarithm**
  ([above](#the-transitions-law)), by measurement and by other simulators'
  practice, on 2026-12-05.
- **The first user is the double tail, if its gate holds.** Its fixture is one
  comparator on two held nodes, the case of the downstream report, its change is
  two resistors for two switches and a source, and three of its decks solve with
  the switch with their inputs within 3 µV of the resistor's and their decision
  times and charges the same to six digits ([above](#the-double-tails-decks)).
  Whether its spec's figures move is step 4's gate, not this proposal's finding.
  An activity's last period is to be periodic (specs.md, "A spec's activities
  are what its use sustains at most, ..."): a switch that opens in the first
  reset is open through every stored period, as the metered deck's was. The
  folded cascode's and the Miller OTA's `RF` is the feedback of a stage whose
  step a library type drives and times, a larger change for a second user.
- **`off` has no default.** ngspice's own switch's is 1/GMIN, 1 TΩ at its
  default. With 2 pF that is a time constant of 2 s, and 1 GΩ would droop a 1 V
  difference by 0.5 mV in a microsecond, more than half an LSB of 12 bits at 3.3
  V, so the bench states it.
- **The switch is noiseless,** as every ideal element but a resistor is
  ([above](#the-switch-in-each-analysis)).

## Open

- **A fixture of 24 more elements** is the cost of the loop in one drawing.
  specs.md rejected a bench's own module, `block(...)`, until a program
  generates fixtures; the loop is a case for it, not a reason to build it here.

## Rejected

- **A behavioural source**, an expression of the fixture's node voltages and
  `time`, as ngspice's `B`. It is one simulator's expression language inside a
  bench, or node voltages and time added to the bench's own typed expressions; a
  discontinuous expression is the bench author's convergence problem; and a
  wrong model of a neighbour is an error inside a spec that no check reads. The
  switch and the controlled sources draw both reports' fixtures.
- **ngspice's `S` switch**, above: outside the refinement, and with no operating
  point in the 70 regulator cases whose point is in its band.
- **The logarithm linear across the band, clamped at its ends,** this proposal's
  first form: 16 of 75 transients didn't start with the switch in a loop. **A
  `tanh`:** never `on` or `off`, so that a bench's resistances aren't the
  switch's.
- **A switch with the on resistance's noise.** A `B` source has none to give,
  and a resistor in series states it where a fixture wants it.
- **A resistor whose value a waveform gives.** Its control would be a waveform
  of the element's own, a second kind of thing that a type drives, and an output
  of the block under test could not control it.
- **The controlled sources without the switch.** They are linear: they make the
  DAC and no comparator, and no node that is released.
- **Documenting the limit and adding nothing.** Three of this repository's
  fixtures already stand a large resistor in for an open switch.
