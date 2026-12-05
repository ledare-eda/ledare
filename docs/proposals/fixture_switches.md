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
([bench_format.md](../bench_format.md#elements-ground-and-parameters)). None
changes its conductance in a transient and none is controlled by a net's
voltage, so a fixture can't hold a neighbour of the block under test that
switches or decides. This proposal adds three elements: a voltage-controlled
switch, `switch`, and the two linear controlled sources that the circuit format
already has, `vcvs` and `vccs`. It declines a behavioural source.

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
present. That proof is sound for a deterministic block, and the converter's own
bench closes the real loop. What it costs is a weaker diagnostic: a wrong logic
is reported at its first wrong decision, not as the code that the loop would
have converted.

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
  place in the band from 0 to 1, its logarithm goes from `off`'s to `on`'s as
  `3 s^2 - 2 s^3`, so that its slope is 0 at both ends
  ([The transition's law](#the-transitions-law)). Each of the four is written;
  none has a default.
- **`vcvs(gain)`** and **`vccs(transconductance)`** have pins `p`, `n`, `cp` and
  `cn`, as parts.py's and circuit.proto's `Vcvs` and `Vccs` have.
- The control is a net, never a waveform of the element's own. A fixture's
  `vsource` pulses it, a type drives that source, or an output of the block
  under test controls it. So the rule that a simulation drives independent
  sources alone stands as it is.
- At DC the switch is in the state that its control's DC value gives. A fixture
  that opens a switch during a transient has one run whose start is the tracking
  state.

The switch carries no charge and couples nothing from its control: it is the
neighbour without its charge injection and its clock feedthrough. A block's
bench that uses it measures the block's own share, and the neighbour's share is
measured where the real neighbour is placed, in their parent.

### The loop around a logic block

The three elements are enough for the downstream loop, at about twenty elements
in one fixture:

- the DAC is twelve `vcvs` in series, of gains 2^i / 4096;
- the comparator is a pair of switches, one from the supply and one from ground
  to a node, controlled by `v(vin, vdac)` and by `v(vdac, vin)`, whose `width`
  is its resolution;
- its clocked hold is a third switch into a capacitor, controlled by the clock,
  and a `vcvs` of gain 1 that buffers the capacitor onto the block's input.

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
B<name> a b I = v(a,b) * exp(ln(1/off) + ln(off/on) * s * s * (3 - 2 * s))
```

where `s` is `min(max((v(cp,cn) - lo) / width, 0), 1)` and `lo` is
`threshold - width / 2`.

The law is circuit.proto's, stated on the device's message, and each simulator's
compiler writes it in its own words, so that a fixture means the same on another
simulator.

### What was measured

Decks and their scripts in the ignored `scratch/fixture_switch/`, on
`//third_party/ngspice:ngspice` with the decks' options
(`klu klu_refine=apply klu_refine_kcl=on`). The switch is 1 kΩ and 1 TΩ
throughout.

The refinement's scope, on a floating chain of five 1 mΩ wires behind 500 GΩ,
whose exact answer is 3.3 V:

| Deck | Result |
| -- | -- |
| The chain alone | in scope, 3.300000000000000 V |
| With an `S` switch elsewhere in the deck | `scope=off reason=Switch`, 3.302639726738357 V |
| With a `B` source's switch elsewhere in the deck, its law a `tanh` | in scope, 3.300000000000000 V |

The comparator of
[The loop around a logic block](#the-loop-around-a-logic-block) under the law
above, its band 20 µV, with the DAC's level 0.4 mV either side of the input: it
decides 3.3 V and 3.3 nV, right in each of four clock periods, with no time
point rejected.

#### The transition's law

Five laws of the resistance's logarithm across the band were compared: linear
with a clamp at each end (`clamp`), the cubic above (`cubic`), the quintic
`10 s^3 - 15 s^4 + 6 s^5`, and a `tanh` scaled to be within 3.4e-4 of its ends
at the band's ends (`tanh4`) or closer (`tanh8`); and ngspice's `S` beside them.

- **Where the control is a source,** the laws agree. A 100 kHz sine tracked into
  2 pF and held, the control's edge 10 ps, 100 ps and 10 ns and the band 0.1, 1
  and 3 V: `clamp`, `cubic` and `tanh4` hold within 0.02 mV of each other where
  the edge is 10 ps or 100 ps. Where it is 10 ns, the law sets when in the edge
  the switch opens, and they differ by 0.3 mV at a band of 1 V and 1.9 mV at 3
  V. None rejects a time point; `S` rejects 3 to 5.

- **A `tanh` that isn't scaled is wrong.** One that is 0.12 and 0.88 at the
  band's ends holds 2.0086 V for 2.0212 V with a band of 3 V: its switch is 7.9
  kΩ where the bench wrote 1 kΩ.

- **Where the switch is in a loop, the clamp fails.** A switch from the supply
  to a loaded node, closed where the node is below a reference, has its
  operating point inside the band. Over 75 cases (bands of 20 µV to 0.1 V, five
  references, loads of 10 kΩ to 100 MΩ):

  | Law | Transients that found no operating point | Cases that fell back to gmin or source stepping | Iterations, median |
  | -- | -- | -- | -- |
  | `clamp` | 16 | 48 | 5,658 |
  | `cubic` | 0 | 9 | 2,450 |
  | quintic | 0 | 9 | 2,448 |
  | `tanh4` | 0 | 5 | 2,296 |
  | `tanh8` | 0 | 5 | 2,446 |

  ngspice's `S` had no operating point in the six of them that were tried.

The cubic is chosen. It never failed, it is `on` and `off` exactly outside the
band, so that a bench's figures are the switch's, and it is what other
simulators' smooth switches do: SIMetrix's and Simscape's references give the
same cubic of the logarithm, and LTspice's describes "a low order polynomial fit
to the logarithm of the switch's conduction". `tanh4` needed a fallback in 5
cases for the cubic's 9, but is 0.7 % above `on` at the band's end. The quintic
gained nothing over the cubic.

#### The double tail's deck

A request of the double tail's spec check
(`//blocks/double_tail:double_tail_gf180mcuD_simulations_plan_0`: ss, 125 °C,
ComparatorCycles' five cycles of 5 ns), its `RRDP` and `RRDN` of 100 MΩ replaced
by switches that a source opens over 100 ps:

| Variant | Refinement | `inp` before the fifth cycle | First decision's time | Charge from the supply | Time points accepted, rejected |
| -- | -- | -- | -- | -- | -- |
| 100 MΩ, as it is | in scope | 1.651895 V | 3.019959 ns | 2.219306 pC | 2,086, 0 |
| `cubic`, open from 1 ns | in scope | 1.651894 V | 3.019959 ns | 2.219306 pC | 2,092, 0 |
| `cubic`, open from 2.5 ns, as the clock rises | in scope | 1.651894 V | 3.019959 ns | 2.219306 pC | 2,086, 0 |
| `S`, open from 2.5 ns | `scope=off reason=Switch` | 1.651892 V | 3.020001 ns | 2.219684 pC | 2,089, 3 |

`clamp` and `tanh4` gave the cubic's figures, and the first and the fifth
decisions agree in every variant. So the double tail's figures don't move with
the switch, by more than 2 µV on its inputs.

Not measured: a switch beside a block's extracted netlist, a Monte Carlo deck,
and any deck on SPARSE (a `Noise` analysis's and an activity's metered
transient's operating points).

## Steps

1. **The circuit:** a `Switch` device among circuit.proto's ideal elements, its
   law in its comment; the validators (validate.rs and validate.py, with their
   parity cases) refuse it outside a testbench and refuse `on` or `off` that
   isn't positive, `off` below `on`, and a `width` that isn't positive. Every
   reader of a device's kind states what it does with one: floating.rs counts it
   as a resistor's path, and sign-off's readers refuse it as they refuse `Vcvs`.
2. **The netlister:** spice_writer.rs writes the `B` card; a test on ngspice's
   debug line holds that a deck with a switch stays in the refinement's scope,
   beside `decks_ngspice_test.py`'s.
3. **The format:** the three words in roles.rs's `ElementKind`, format.proto's
   `Element`, the reader, the checker (each value's dimension: ohm, V, V/V, S),
   the printer, the runner's testbench builder and the bench view; a symbol for
   each among the schematic geometry's ideal symbols.
4. **The first user and the documents:** the double tail's `RDP` and `RDN` as
   switches that a source of its fixture opens in the first reset, with its
   spec's figures before and after; the elements in bench_format.md; the
   decisions in specs.md and schematics.md. bench_format.md's "What a fixture
   doesn't model" then shrinks to the behavioural source.

Steps 1 and 2 change no existing deck: no fixture has the element until step 4.

## Decided

- **The transition's law is the cubic of the resistance's logarithm**
  ([above](#the-transitions-law)), by measurement and by other simulators'
  practice, on 2026-12-05.
- **The first user is the double tail.** Its fixture is one comparator on two
  held nodes, the case of the downstream report, its change is two resistors for
  two switches and a source, and its request's figures don't move
  ([above](#the-double-tails-deck)), so that the step shows the element without
  a limit to look at again. The folded cascode's and the Miller OTA's `RF` is
  the feedback of a stage whose step a library type drives and times, a larger
  change for a second user.
- **`off` has no default.** ngspice's own is 1 TΩ. With 2 pF that is a time
  constant of 2 s, and 1 GΩ would droop a 1 V difference by 0.5 mV in a
  microsecond, more than half an LSB of 12 bits at 3.3 V, so the bench states
  it.

## Open

- **A fixture of twenty elements** is the cost of the loop in one drawing.
  specs.md rejected a bench's own module, `block(...)`, until a program
  generates fixtures; the loop is a case for it, not a reason to build it here.

## Rejected

- **A behavioural source**, an expression of the fixture's node voltages and
  `time`, as ngspice's `B`. It is one simulator's expression language inside a
  bench, or node voltages and time added to the bench's own typed expressions; a
  discontinuous expression is the bench author's convergence problem; and a
  wrong model of a neighbour is an error inside a spec that no check reads. The
  switch and the controlled sources cover both reports.
- **ngspice's `S` switch**, above: outside the refinement, and with no operating
  point where it is in a loop.
- **The logarithm linear across the band, clamped at its ends,** this proposal's
  first form: 16 of 75 transients found no operating point with the switch in a
  loop. **A `tanh`:** never `on` or `off`, so that a bench's resistances aren't
  the switch's.
- **A resistor whose value a waveform gives.** Its control would be a waveform
  of the element's own, a second kind of thing that a type drives, and an output
  of the block under test could not control it.
- **The controlled sources without the switch.** They are linear: they make the
  DAC and no comparator, and no node that is released.
- **Documenting the limit and adding nothing.** Three of this repository's
  fixtures already stand a large resistor in for an open switch.
