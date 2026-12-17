<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal for checking a block's electrical assumptions in its parent

Status: proposed semantics and first experiment. No new syntax, checks or
qualification rules are implemented here.

A charge pump's bench holds enable high from the start. In the comparator,
enable rises just 8 ns before the first evaluation. The pump can pass every
bench test without ever having to start up in 8 ns. A passing comparator test
might also miss the problem if it never exercises the first decision.

We want a designer to be able to ask two questions independently.

1. Does this instance see conditions its designer permits?
2. Did the child's tests exercise the conditions we actually observed?

## Where Ledare starts

The [children test](../writing_a_block.md#blocks-of-blocks) already compares
declared lifetime temperatures and supply ranges where applicable. More
generally the parent author judges whether the child's requirements cover the
use. The buffer's first stage on gf180mcuD drives 15.8 fF. The inverter bench
uses 10 fF. The author explains why the energy and scaled delay are acceptable.
Turning every fixture value into a limit would reject this use without learning
whether 10 fF was ever meant as a maximum.

The [spec](../concepts.md#specs) already identifies DC states and activities for
other checks. Those checks know which evidence to use because the spec says so.
We could do the same for an instance's operating conditions.

## From intent to evidence

A [schematic intent](../intents.md) states a property every implementation must
satisfy. A layout statement can guide construction toward it. A check reads the
result at the stage where the necessary facts exist.

The electrical analogue is a condition on a use of the child. Suppose its
designer requires at least 8 ns from enable to first evaluation. The parent
might choose a particular clock sequence to provide that interval. The child
bench might exercise the boundary with ideal sources. Neither choice establishes
the interval at the placed instance's pins.

| Concept | Example | Who supplies evidence? |
| -- | -- | -- |
| Assumption | The pump gets at least 8 ns to start. | Each enclosing design exercising that use, at the instance pins. |
| Guarantee | Under the stated conditions the first correction meets its error limit. | The child's spec checks the response under declared tests. The parent still checks the assembled circuit. |
| Coverage | The bench exercises startup near the shortest interval observed in use. | Compare observations from both sets of runs, with their conditions. |

A guarantee here is a design obligation. Passing a finite suite supplies
evidence for the cases it ran. It does not prove behaviour throughout a
continuous range. A parent can meet an assumption the bench never exercised, or
violate one even though its own output happened to pass.

Use the
[scope of the claim](../internal/design_principles.md#what-does-the-intent-actually-constrain)
to decide where to check it. A child can constrain the timing at its pins
without knowing its parent. If the timing depends on the ADC's clock driver, a
standalone comparator test with an ideal driver cannot discharge that obligation
for the ADC. Measure the same pump instance in the ADC's run. A requirement
about sequencing two sibling pumps belongs with the design that knows the
relationship.

## Which stage can answer which question?

- **When resolving a use**, check the named terminals, quantities, units and
  applicable modes. Compare declared ranges where the relationship is known
  statically. A common supply name alone cannot establish local voltage during
  switching.
- **When planning simulations**, declare the observations alongside the existing
  measurements. Identify which runs exercise startup and which are steady state.
  A check cannot discover new simulation work as it runs.
- **On the child's bench**, measure the stimulus delivered to the pins as well
  as the response. A bench that never enables the pump from off gives no startup
  evidence.
- **On parent waveforms**, evaluate the same observation at each relevant
  instance, keeping the run, mode, corner and event together. After extraction
  use the specified physical observation points. Preserve schematic and
  extracted readings separately.

One comparison might report the following illustrative result.

```text
comparator/pump   first evaluation after enable   extracted
slow corner       conversion 2048                 first startup
required          at least 8 ns
observed          5.2 ns                         short by 2.8 ns
child bench       enable high at start           startup unexercised
```

The timing violation and the gap in the bench call for different edits. If the
interval were 9 ns, the bench gap would remain. If the designer had declared no
minimum, the difference would still be worth showing, but there would be no
limit to fail.

## First experiment

Start with one observation on an existing pair of transient runs. Use a bench
with enable high throughout and a parent that starts the pump from off. Then
change each independently. Use a second placement with a different enable time
to check that results stay with the instance.

Define the observation once. For this experiment, take the first rising
evaluation crossing in each intended startup window and the preceding enable
rise in that window. Require enable to remain asserted through evaluation.
Specify the pins, thresholds, edge directions and window before running. Measure
from the same pin crossings in both circuits, even when the source settings
differ.

Check the following distinctions before generalizing.

- An interval below the declared minimum fails. Equality satisfies it.
- A window starting with enable already high lacks an observed start. A run that
  never evaluates provides no interval either. Report the missing event. Neither
  case establishes a pass for a required observation.
- A steady-state test explicitly outside the startup condition is inapplicable.
  An unavailable pin reading in a required test leaves the check unresolved.
  Contradictory terminal identities are an error.
- Keep an accepted omission visible alongside the missing evidence. A reason for
  accepting it supplies no measurement.

Compare the reports with a manual reading of the traces. Try the pump inside a
wrapper that preserves the signals, then change only the outer driver. The first
edit should preserve the measured intervals. The second should show which
descendant's assumption the new driver affects.

## What to leave open

- Where should the condition live? A timing relationship may be intrinsic to the
  circuit while its numerical limit varies by use. Try referencing a single
  requirements field from both the child's test and the parent's check before
  adding a new language.
- Which cases must a parent exercise, and who declares that a mode never occurs?
  Separate missing required evidence from advisory coverage gaps. Comparing
  independent minima and maxima can hide an untested combination of gain code,
  timing and temperature.
- Can we help discover assumptions the author never wrote down? Compare selected
  pin observations first. Avoid treating every difference from an ideal bench as
  a defect.
- What would "maximum load" mean for a switched input? A fixture capacitor,
  extracted capacitance to ground and charge drawn during a transition answer
  different questions. Agree on the observable before proposing a general load
  check.
