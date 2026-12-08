<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a switch and the controlled sources among a fixture's elements

Status: built, proposed on 2026-12-05 and built by 2026-12-06. The circuit's
`Switch`, the netlister's card, the bench format's `switch`, `vcvs` and `vccs`
with their symbols, and the documents are in place, and the double tail is the
first user ([its adoption](#the-double-tails-decks)). Two things differ from
what is proposed below: ngspice's card reads its control from a node of its own,
which a VCCS into a noiseless resistor holds at `v(cp, cn)`, written before the
module's other cards, where [The simulator](#the-simulator) reads `v(cp,cn)` in
the card itself; and ngspice's compiler refuses a band narrower than its deck's
tolerance allows. Both, the switch's accuracy and their measurements are in
[the ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md), "A
switch is a behavioural current source of its law, ...". The figures below are
of main `0316c0c9a`, from decks run by hand on the pinned ngspice
([What was measured](#what-was-measured)).

A fixture's elements are `dut()`, `vsource`, `isource`, `resistor`, `capacitor`,
`inductor` and `driver(dut())`
([bench_format.md](../../bench_format.md#elements-ground-and-parameters)). There
is no switch and no dependent source among them: only the block under test and a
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
([bench_format.md](../../bench_format.md#what-a-fixture-doesnt-model)), and the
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
- **Its values are bounded,** to avoid the lowering's known failures
  ([measured](#the-card-at-its-values-bounds)), not as a promise that every
  value within them is realised. The validators refuse a value that isn't
  finite, a resistance outside 1 µΩ to 1e15 Ω, an `off` less than twice `on`, a
  threshold more than 1 MV from 0, and a `width` outside 1 nV to 1 MV or below
  1e-9 of the threshold's magnitude. A simulator's compiler that can't hold a
  switch within those bounds to the accuracy that it states refuses it where it
  compiles the deck, naming the element.
- **Its accuracy is step 2's to establish and to hold by a test.** What is
  measured here ([below](#the-card-at-its-values-bounds)) is of ngspice's card
  with the control's low pin grounded, against two allowances that a test can
  keep apart: 1e-8 of the law's for the card's arithmetic, and what the law
  moves by where the control moves by four last places of the greater of its own
  magnitude and the threshold's. The four is what these cases needed, where a
  source drives the control, with three one is outside; it is no bound on a
  control that a circuit makes, whose solve can be further out. Every one of
  2,750 cases is within the two, the worst 2 in 100,000 from the law's current.
  That is not the accuracy that a fixture may rely on. The second allowance
  grows with the control's level over the width, to 6 in 100,000 at a legal band
  at 524,288.001 V; and where both control pins stand at a level the solve loses
  that level's last places too, which the grounded cases don't show: with both
  pins at 3.3 V and no difference between them, a band of 1 nV gave a current
  through the switch 3.2e-6 from the law's, where the card's own current was the
  law's and with both pins grounded it was within 5e-11; with both at 1 MV it
  was wrong altogether. A comparator's band of 20 µV between pins at 3.3 V is
  twenty thousand times wider than that band.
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
  point it is in the state that its control's DC value gives. So where that
  value puts the switch on, a run that opens it in its transient starts from the
  tracking state; where it doesn't, the run starts with the switch as that value
  leaves it.
- **In an AC analysis** it is its linearisation at the operating point: the
  conductance that the control's DC value gives, from `a` to `b`, and a
  transconductance from the control, `v(a, b)` times the conductance's slope,
  which is 0 outside the band and where no voltage is across the switch.
  Measured: a switch that is on, 1 kΩ into 2 pF with 1 MΩ beside it, has a
  resistor's gain and phase at 79.5774715 MHz, the corner of 1 kΩ and 2 pF
  alone, 0.7067533164 and -44.9713664 degrees each.
- **In a noise analysis it is noiseless.** Measured, on SPARSE as a `Noise`
  analysis solves: 4.071372 nV/√Hz at 1 kHz from a 1 kΩ resistor at 27 °C, and 0
  from the switch held on at 1 kΩ. A fixture that wants its on resistance's
  noise puts a `resistor` in series and gives the switch a small `on`.
  bench_format.md says so where it describes the element, and a test holds it
  (step 2).
- **In a Monte Carlo run** it is to have no mismatch, as an ideal element. No
  Monte Carlo deck with one was run here.

### The loop around a logic block

The three elements are enough for the downstream loop: 24 elements in place of
the source that drove `cmp`, 23 more than the fixture has:

- the DAC is twelve `vcvs` in series, of gains 2^i / 4096;
- the input is held by a switch that the block's `sample` closes, into the
  sampler's capacitance;
- the comparator is a pair of switches, one from the supply and one from ground
  to a node, controlled by `v(vin, vdac)` and by `v(vdac, vin)`;
- the falling edge of the block's `cmp_clk` passes its decision on for the
  block's read, through two switches into two capacitors, the first closed while
  `cmp_clk` is high and the second while it is low, each buffered by a `vcvs` of
  gain 1; it is not held from one edge to the next (the conditions below).

**What the comparator needs.** A decision is the one that `vin > vdac` gives
where three things hold, each of which the bench states and none of which the
elements check:

- **Through the sampling aperture the difference keeps its sign and stays at
  least half the band from zero,** the difference that the nodes have, not the
  input's nominal one. The aperture runs until the clock has left the first
  hold's band, when that hold is off, not until the clock's middle: a reversal
  while the first hold still conducts can change the held decision. With the
  clock's fall slowed to 20 ms and the input reversed 0.1 ms after its middle,
  where the difference was 1 mV for a decision of 3.3 V and the first hold stood
  at 3.3 V, the decision passed on was 27.8 nV. At half the band or more one
  switch of the pair is `on` and the other `off` exactly; inside it the pair's
  two resistances are both between the two, and the node's level and its speed
  depend on the difference.
- **The aperture starts a settling time before the clock enters that band:** the
  time that the pair's node and the first hold take to follow the difference,
  some time constants of `on` and their capacitances.
- **The level that the second hold passes on meets the block's threshold for the
  decision that the aperture selected, from its setup before the block reads it
  until it has read it,** which the bench checks over that window and no longer:
  a level that is a valid one and the other decision's fails it. The transfer
  takes some time constants after the first hold is off. The two holds are no
  latch: while the clock is inside their bands both conduct, and each leaks
  through its `off`, so nothing holds the level from one fall to the next. With
  the clock's rise slowed to 20 ms, a decision of 3.3 V that stood through its
  read went to 3.3 nV on that rise, before the next fall.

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
at 8 µV the pair already decides, and at 2 µV and below the held level is in
part the previous decision, more of it at the shorter tracking. A band of 2 µV
gives the same figures at a tenth of each difference, and no run rejects a time
point. An ideal comparator's `vin > vdac` at equality is no requirement that
this one can meet.

**The downstream SAR logic in this loop** ([measured](#the-sar-logics-loop))
converts the bench's four inputs to their four codes, and inputs 0.02 LSB either
side of a threshold to the codes either side.

This is offered as possible, not as the recommended form. A type that drives the
decisions and checks them stays valid, and
[bench_format.md](../../bench_format.md#what-a-fixture-doesnt-model) describes
it.

## The simulator

**ngspice's own switch is not the element's realisation.** `Switch` is outside
the 14 device types of the solver's DC refinement, so one `S` card in a deck
turns the refinement off for the whole deck
([ngspice decisions](../../../ledare/toolbox/ngspice/docs/decisions.md), "Every
deck enables DC KLU residual refinement and nonlinear KCL checking ...").
Without that refinement 119 of the downstream converter's 2,154 extracted decks
failed their operating points, by the same decision.

The netlister instead writes the switch as a behavioural current source, a
conductance that is a function of the control, which ngspice holds as `ASRC`,
one of the 14:

```text
B<name> a b I = v(a,b) * exp(-ln(off) + (ln(off) - ln(on)) * s * s * (3 - 2 * s))
```

where `s` is `min(max(0.5 + (v(cp,cn) - high - low) / width, 0), 1)`, the two
logarithms are written as numbers, and `high` and `low` are the threshold in two
numbers, its first ten digits and the rest. The card rounds nowhere that it
needn't:

- **The threshold stands in two numbers** because ngspice rewrites each number
  of a `B` card to eleven digits, with the startup line of the decks measured
  here and without it. A threshold of π V in one number, with a band of 3.2 nV,
  gave 0.906 of the law's current at the band's middle; in two, each of 305
  numbers was read to a last place, as a source's value was.
- **The place is taken from the band's centre,** never from its low end, which a
  narrow band's threshold absorbs.
- **The logarithms are taken apart,** and `off` is at least twice `on`, so that
  their difference keeps its digits: an `off` ten last places above an `on` of 1
  kΩ gave 1.56 times the law's transconductance.

What the eleven digits cost the width's and the logarithms' numbers is the
card's arithmetic, which the 1e-8 allowance [above](#what) covers in the
combined check.

The law is circuit.proto's, stated on the device's message, and each simulator's
compiler writes it in its own words, so that the law is not one simulator's.

### What was measured

Decks and their scripts in the ignored `scratch/fixture_switch/`, on
`//third_party/ngspice:ngspice` with the decks' options
(`klu klu_refine=apply klu_refine_kcl=on`) and the requests' `.spiceinit`
(`set ngbehavior=hsa`). The switch is 1 kΩ and 1 TΩ, ngspice's own `S` too, but
where a table says otherwise.

The refinement's scope, on a floating chain of five 1 mΩ wires behind 500 GΩ,
whose exact answer is 3.3 V:

| Deck | Result |
| -- | -- |
| The chain alone | in scope, 3.300000000000000 V |
| With an `S` switch elsewhere in the deck | `scope=off reason=Switch`, 3.302639726738357 V |
| With the cubic `B` switch elsewhere in the deck | in scope, 3.300000000000000 V |

#### The card at its values' bounds

Two readings a case, with the control's low pin grounded
(`scratch/fixture_switch/limits.py`): at a DC operating point, the current
through the switch with 1 V across it, read as the current of the source that
holds that voltage; and in an AC analysis at 1 kHz with a unit AC drive on the
control, the control's transconductance, read as the current of the source on
the switch's other pin. Each is held against the law computed apart from the
card in 60 digits, of the control that the deck states. A case's tolerance is
the two allowances [above](#what), kept apart: 1e-8 of the law's for the card's
arithmetic, and what four last places of the control move the law by, computed
from the law at the control moved by as much either way, not estimated. The
transconductance's is 1e-8 of the law's, 1e-8 of `G ln(off / on) / width`, where
`G` is the law's conductance at that control, so that it is defined where the
law's slope is 0, and what those last places move the law's slope by. A figure
that is missing or not finite fails.

How ngspice reads 305 numbers of many digits, which is one place that last
places are lost; the four of the tolerance are what the cases needed, not a sum
of these:

| Number | Read exactly | The worst |
| -- | -- | -- |
| A source's value | 210 | 1 last place |
| A `B` card's number | 0 | 4.5e-11 of it, 309,000 last places |
| A `B` card's number in two, ten digits and the rest | 215 | 1 last place |

| Cases | Outside their tolerance | Within 1e-8 of the law's current | The worst current, of the law's | The worst, of its tolerance: current, transconductance |
| -- | -- | -- | -- | -- |
| 750 at the bounds' corners | 0 | 569 | 2.0e-5 off, in a band of 1.001 mV at -999,999.123456789 V with 1 µΩ and 1e15 Ω | 0.78, 0.50 |
| 2,000 drawn within the bounds, values of many digits among them | 0 | 1,954 | 1.6e-6 off | 0.53, 0.49 |

The corners are five pairs of resistances (the widest, 1 kΩ and 1 TΩ, and three
a factor of 2 apart, at the bounds' two ends and between) in fifteen bands from
the narrowest to the widest, at thresholds of 0, ±3.3, π, 1/3, -13.123567987675,
±1 MV and -999,999.123456789 V, with the control at ten places, two outside the
band, its two ends, two a five-hundredth inside them and four more inside. On
the plateaus the current is the law's within 4.1e-10 at the corners and 9.3e-10
in the drawn cases. With three last places in place of four, one corner is 4 %
outside its tolerance.

| Switch | Control's place | The law's current | ngspice's, as a ratio of the law's |
| -- | -- | -- | -- |
| 1 µΩ and 1e15 Ω, a band of 0.1 V at 1.65 V | on, three quarters, the middle, a quarter, off | 1 MA, 523.3 A, 31.62 µA, 1.911 pA, 1 fA | each within 1e-10 of 1 |
| 1 kΩ and 1 TΩ, a band of 3.2 nV at π V | three quarters, the middle, a quarter | 39.24 µA, 31.62 nA, 25.48 pA | 0.9999993, 1.0000014, 1.0000003 |
| 1 kΩ and 1 TΩ, a band of 1 nV at 0 V, a comparator's | three quarters, the middle, a quarter | the same | each within 1e-10 of 1 |

Four cases outside the bounds, which the validators refuse, each wrong without a
word:

| Switch | What ngspice gives |
| -- | -- |
| `on` of 1e-100 Ω, on | a tenth of the law's current: its `exp` returns at most 1e99 |
| a band of 1e-17 V at 1 V, at its middle, its place taken from the band's low end | 0.00003 of the law's current: the low end rounds to the threshold |
| a band of 1e155 V, at its middle | the law's current, and no transconductance |
| `off` ten last places above an `on` of 1 kΩ, at the band's middle | the law's current, and 1.56 times its transconductance |

They are the reviews' findings, and they are why the bounds are the format's and
not left to a simulator.

Both control pins at one level, the difference between them 0, with a band of 1
nV at 0 V (a review's `review5_differential.py`):

| Switch | Both pins at | The card's own current | The current through the switch | Transconductance |
| -- | -- | -- | -- | -- |
| 1 kΩ and 1 TΩ | 0 V | the law's within 5e-11 | the law's within 5e-11 | the law's |
| 1 kΩ and 1 TΩ | 3.3 V | the same | 3.2e-6 below the law's | the law's |
| 1 µΩ and 1e15 Ω | 1 MV | the law's within 1e-10 | 3.3 times the law's | the law's |

So the card's own current is right where the current through the switch is not.
That fits a solve in which the control's transconductance, 983 S in the first
two rows, multiplies each pin's voltage and the two products cancel to the last
places of the pins' level; the cause wasn't traced further. The 2,750 cases,
whose low pin is grounded, don't show it, and step 2's accuracy is of the pins'
levels as well as of their difference.

#### The transition's law

Five laws of the resistance's logarithm across the band were compared: linear
with a clamp at each end (`clamp`), the cubic above (`cubic`), the quintic
`10 s^3 - 15 s^4 + 6 s^5`, and a `tanh` scaled to be within 3.4e-4 of its ends
at the band's ends (`tanh4`) or closer (`tanh8`); and ngspice's `S` beside them.

- **With a source driving the control,** `clamp`, `cubic` and `tanh4` agree
  closely on the fast edges tested. A 100 kHz sine tracked into 2 pF and held,
  the control's edge 10 ps, 100 ps and 10 ns and the band 0.1, 1 and 3 V:
  `clamp`, `cubic` and `tanh4` hold within about 0.02 mV of each other where the
  edge is 10 ps or 100 ps. Where it is 10 ns, the law sets when in the edge the
  switch opens, and they differ by 0.3 mV at a band of 1 V and 1.9 mV at 3 V.
  None rejects a time point; `S` rejects 3 to 5.

- **A `tanh` that isn't scaled is wrong.** One that is 0.12 and 0.88 at the
  band's ends holds 2.0086 V for 2.0212 V with a band of 3 V: its switch is 7.9
  kΩ where the bench wrote 1 kΩ.

- **Where the switch is in a loop, 16 of the clamp's transients don't start.** A
  switch from the supply to a loaded node, closed where the node is below a
  reference, over 75 cases: bands of 20 µV to 0.1 V, five references and loads
  of 10 kΩ to 100 MΩ. In 70 of them the operating point is inside the band; in
  the other 5 the switch is on and the node below its reference. An `op` and a
  transient are a deck each. A start is direct where ngspice's first Newton
  solve converges, else by its gmin stepping, else by its source stepping, else
  there is none:

  | Law | `op`: direct, gmin, source, none | Transient's start: direct, gmin, source, none | Iterations, median: `op`, transient |
  | -- | -- | -- | -- |
  | `clamp` | 5, 22, 48, 0 | 5, 22, 32, **16** | 2,503, 3,053 |
  | `cubic` | 5, 61, 9, 0 | 5, 61, 9, 0 | 1,018, 1,432 |
  | quintic | 5, 61, 9, 0 | 5, 61, 9, 0 | 1,017, 1,431 |
  | `tanh4` | 5, 65, 5, 0 | 5, 65, 5, 0 | 941, 1,355 |
  | `tanh8` | 5, 65, 5, 0 | 5, 65, 5, 0 | 1,016, 1,430 |
  | `S` | 5, 0, 0, 70 | 5, 0, 0, 70 | 2,964, 2,964 |

  So each law needs stepping in 70 cases, as many as have their point in the
  band. The clamp's `op` found a point in all 75, but 16 of its transients don't
  start, and it needs source stepping in 48 cases for the cubic's 9 and
  `tanh4`'s 5. `S` has no operating point in any of the 70.

The cubic is chosen. Every one of its decks here started, it is `on` and `off`
exactly outside the band, so that a bench's figures are the switch's, and it is
what other simulators' smooth switches do: SIMetrix's and Simscape's references
give the same cubic of the logarithm, and LTspice's describes "a low order
polynomial fit to the logarithm of the switch's conduction". `tanh4` needed
source stepping in 4 cases fewer and 5 to 8 % fewer iterations, but is 0.7 %
above `on` at the band's end. The quintic gained nothing over the cubic.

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
within 0 and 4095. A code is read once, half a period after the start of the
clock's rising edge that begins the next conversion, each of `d0`...`d11` within
a tenth of the supply of a rail and `eoc` high.

The three conditions [above](#the-loop-around-a-logic-block), read from the
loop's waveforms over the twelve trials of each of the four runs' four
conversions, 192 in all, each about the falling edge of `cmp_clk` that samples
it (`sar_loop.py`'s `margins`):

- **The aperture:** from 1 ns before `cmp_clk` enters the first hold's band
  until it has left it, the least difference, signed as at the edge, was 15.861
  to 16.058 µV in the eight conversions whose inputs are 0.02 LSB from a
  threshold, nominally 16.11 µV, outside the half band of 10 µV; and 402.5 µV or
  more in the others. The difference is not the nominal one to better than a few
  tenths of a microvolt, from the DAC's level in these runs, where the held
  input stood at its own, so a bench's margin is of the difference that its run
  shows.
- **The settling before it:** `cmp_clk` was high for 6.47 ns before each trial's
  edge, where the time constants, of 1 kΩ and 100 fF or less, are 0.1 ns or
  less.
- **The level at the read:** `cmp` was last more than 1 % of the supply from its
  rail 0.504 ns after the edge's middle at most. The block reads at `clk`'s next
  rising edge, 31.5 ns after, and over the 2 ns before that, its `cmp_setup`,
  `cmp` was within a microvolt of its rail.

The downstream type drives a trial's decision 7 ns after the scheduled fall of
its pulse, its `decision_time`, and an offset cancellation's 1 ns after, so in
the trials this loop gives the block its decision earlier than that stimulus
does.

Not measured: the loop at another corner or at the bench's clock skews, a wrong
logic's diagnostic, and what the downstream type reads beside the codes: its
outputs' settling and stability and the control waveforms' timing.

#### The double tail's decks

Three requests of the double tail at ss and 125 °C, each with its `RRDP` and
`RRDN` of 100 MΩ as they are and as cubic switches whose control a source drives
with a falling edge of 100 ps:

- the schematic's ComparatorCycles, five cycles of 5 ns
  (`//blocks/double_tail:double_tail_gf180mcuD_simulations_plan_0`);
- the extracted netlist's same request (`..._postlayout_simulations_plan_0`);
- an electromigration activity's metered transient, which solves on SPARSE and
  stores its last period (`..._electromigration_simulations_plan_0`), at 1.1 of
  the supply.

The readings are of the kinds that the spec's types take, not the types' own:
the inputs 150 ps before the middle of the last cycle's rising edge of the
clock, the last decision's time from that middle to the magnitude of the
outputs' difference crossing half the supply, and the supply's charge in the
last cycle.

| Deck | Variant | `inp`, `inn` | Decision's time | Supply's charge | Accepted, rejected |
| -- | -- | -- | -- | -- | -- |
| Schematic | 100 MΩ | 1.651895, 1.646899 V | 456.5 ps | 489.2613 fC | 2,086, 0 |
|  | switch, control starts falling at 1 ns | 1.651894, 1.646898 V | 456.5 ps | 489.2613 fC | 2,092, 0 |
|  | switch, control starts falling at 2.5 ns, as the clock rises | 1.651894, 1.646897 V | 456.5 ps | 489.2613 fC | 2,086, 0 |
| Extracted | 100 MΩ | 1.651864, 1.646867 V | 616.4 ps | 553.2418 fC | 2,086, 0 |
|  | switch, control starts falling at 1 ns | 1.651863, 1.646866 V | 616.4 ps | 553.2418 fC | 2,092, 0 |
|  | switch, control starts falling at 2.5 ns | 1.651862, 1.646864 V | 616.4 ps | 553.2418 fC | 2,086, 0 |
| Metered, SPARSE | 100 MΩ | 2.900903, 2.905899 V | 422.2 ps | 595.9483 fC | 832, 0 |
|  | switch, control starts falling at 1 ns | 2.900902, 2.905898 V | 422.2 ps | 595.9483 fC | 838, 0 |
|  | switch, control starts falling at 2.5 ns | 2.900902, 2.905899 V | 422.2 ps | 595.9483 fC | 832, 0 |

A decision's time is given to four digits, as the script takes it from a
crossing that ngspice has already rounded; the three variants' times are the
same to six. The first cycle's decision time, 470.0 ps on the schematic, and its
charge are the same in the three variants to six digits too, as are the metered
deck's RMS currents of its tail and of an input device. With ngspice's `S` in
the switches' place each deck is out of the refinement's scope, rejects 3 time
points, and its inputs differ from the resistor's by 3 µV at most at the seven
digits read.

So these decks solve with the switch, and their readings move by at most 3 µV on
an input at the seven digits read, and not at all in a decision's time or a
cycle's charge at six. That is not the spec's verdict: its types' own figures,
its offset searches, its Monte Carlo and its gradient tests weren't run, nor its
other conditions, and they are step 4's gate.

Not measured here: a switch in a Monte Carlo deck.

**Adopted** on 2026-12-06: the double tail's bench holds switches `SDP` and
`SDN`, of 1 kΩ and 1 TΩ, which a source opens a quarter of a period into the
first reset. Its gate, every check of its spec before and after layout on both
PDKs, with its Monte Carlo, its offset searches and its gradient test, and the
sign-off checks over its six activities, passes as the resistor's did, and no
limit moves: the largest change of any evaluation is 4.1e-4 of its limit, the
energy's floor, and each activity's stored period is as periodic as the
resistor's. Its first runs, on step 2's card, aborted 18 of the extracted
netlists' transients and stalled one, which the switch's cards since hold. The
values, the figures beside the resistor's and the periods are in
[the double tail's README](../../../blocks/double_tail/README.md#the-dacs-switches).

## Steps

1. **The circuit:** a `Switch` device among circuit.proto's ideal elements, its
   law in its comment, and its facts beside `Vcvs`'s in devices.py and
   devices.rs: its pins, and that it is a testbench's. The validators
   (validate.rs and validate.py, with their parity cases) refuse it outside a
   testbench, and hold [its values' bounds](#what): a value that isn't finite, a
   resistance outside 1 µΩ to 1e15 Ω, an `off` less than twice `on`, a threshold
   more than 1 MV from 0, and a `width` outside 1 nV to 1 MV or below 1e-9 of
   the threshold's magnitude, each refused. Every match over a device's kind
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
   resistor in an AC analysis, it is noiseless, and its current and its
   control's transconductance are the law's, at DC and in an AC analysis, within
   an accuracy that this step states and bench_format.md repeats. Its regression
   is against a reference computed apart from the card, at the bounds' corners
   and in cases drawn within them, thresholds of many digits among them, as
   [measured here](#the-card-at-its-values-bounds) with the control's low pin
   grounded, and with both control pins at a level, which that measurement
   lacks. Where its allowance is of an interval of the control it takes the
   law's greatest excursion over the interval, an extremum inside it included,
   where the probe here takes the interval's two ends. A combination that the
   card can't hold to that accuracy is refused where the deck is compiled.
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
   figure beside the resistor's, and each activity's last period shown to be
   periodic with the switch, its nodes' voltages alike at its start and its end,
   which the metered deck here didn't establish. It is adopted where no limit
   moves, and otherwise the figure that moved is explained before a limit is.
   Then the elements in bench_format.md, with the switch's contract in each
   analysis, and the decisions in specs.md and schematics.md. bench_format.md's
   "What a fixture doesn't model" then shrinks to the behavioural source.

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
  reset is open through every stored period, as the metered deck's was, and that
  the period is then periodic is step 4's to show. The folded cascode's and the
  Miller OTA's `RF` is the feedback of a stage whose step a library type drives
  and times, a larger change for a second user.
- **`off` has no default.** ngspice's own switch's is 1/GMIN, 1 TΩ at its
  default. With 2 pF that is a time constant of 2 s, and 1 GΩ would droop a 1 V
  difference by 0.5 mV in a microsecond, more than half an LSB of 12 bits at 3.3
  V, so the bench states it.
- **The switch is noiseless** ([above](#the-switch-in-each-analysis)): a `B`
  source has no noise to give, and a `resistor` in series states it where a
  fixture wants it.

## Open

- **A fixture of 23 more elements,** 24 in place of one source, is the cost of
  the loop in one drawing. specs.md rejected a bench's own module, `block(...)`,
  until a program generates fixtures; the loop is a case for it, not a reason to
  build it here.

## Rejected

- **A behavioural source**, an expression of the fixture's node voltages and
  `time`, as ngspice's `B`. It is one simulator's expression language inside a
  bench, or node voltages and time added to the bench's own typed expressions; a
  discontinuous expression is the bench author's convergence problem; and a
  wrong model of a neighbour is an error inside a spec that no check reads. The
  switch and the controlled sources draw the second report's loop, measured
  here, whose sampler is the first report's switch.
- **ngspice's `S` switch**, above: outside the refinement, and with no operating
  point in the 70 regulator cases whose point is in its band.
- **The logarithm linear across the band, clamped at its ends,** this proposal's
  first form: 16 of 75 transients didn't start with the switch in a loop. **A
  `tanh`:** not `on` or `off` at the band's ends, so that a bench's resistances
  aren't the switch's there.
- **A switch with the on resistance's noise.** A `B` source has none to give,
  and a resistor in series states it where a fixture wants it.
- **A resistor whose value a waveform gives.** Its control would be a waveform
  of the element's own, a second kind of thing that a type drives, and an output
  of the block under test could not control it.
- **The controlled sources without the switch.** They are linear: they make the
  DAC and no comparator, and no node that is released.
- **Documenting the limit and adding nothing.** Three of this repository's
  fixtures already stand a large resistor in for an open switch.
