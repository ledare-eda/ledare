<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Design principles for Ledare

A block can be built independently. It cannot be electrically isolated by
putting it in a separate file. A parent can route metal over a matched pair,
change the load on an output or connect to one end of a long supply pin.

These are questions for designing and reviewing changes.
[Concepts](../concepts.md) describes the model authors use today. The
[decisions](decisions.md) record the rules individual tools implement.

## What can a designer decide locally?

A parent chooses a [child target](../concepts.md#blocks-of-blocks), places the
cell it gets and connects its pins. A different child implementation is a
variant. If the child had to inspect its parent to decide where to draw a pin,
we could no longer build and test that child once for many parents.

Distinguish the definition from each placed instance. Two instances may share
the same drawn cell and have different surroundings, effective fill and
extracted behaviour. For example, a parent's route can displace fill in just one
placement. Keep that information with the placement. Editing the shared child to
describe either instance would get the other one wrong.

A good interface lets the author of a parent answer "can I use this child here?"
without reconstructing the child's design from its source and tests. The
[electrical contract proposal](../proposals/electrical_contracts.md) explores
one gap in that interface.

## What does the intent actually constrain?

For each property, write down three things separately.

- **Declaration.** Who asks for it, and which objects do they name?
- **Scope.** Holding those objects fixed, what changes elsewhere can change the
  answer?
- **Evidence.** Which representation and conditions suffice to decide it?

For example, consider three possible claims about the same matched pair.

| Claim | Scope | Evidence |
| -- | -- | -- |
| The two sets of fingers have a common centroid. | The group's own geometry. A rigid placement preserves coincidence. | The drawn fingers and their membership. |
| No unrelated conductor crosses the gates. | The surroundings of each placement. A sibling or an ancestor can introduce metal. | The relevant shapes in the assembled layout and their net identities. |
| The two paths have equal resistance. | Ambiguous until we name the endpoints. Paths to the child's pins and paths through the parent's supply grid are different claims. | A resistance network with the specified endpoints and termination conditions. |

Classify the claim, even within a single matching preset. Both of the first two
claims are geometric, yet only one follows from inspecting the child alone. A
child can declare a restriction on its surroundings without knowing who will
place it. A relationship between two siblings can be declared by the parent that
knows both. See [electrical scope](../intents.md#electrical-scope-and-sign-off)
for today's checks.

Keep **what must hold** separate from **how we try to achieve it**. A Stick
statement that mirrors points guides construction. The schematic's matching
intent still needs independent evidence. Check each part as soon as the
necessary facts exist. A name can be wrong before placement, a spacing can be
wrong after drawing and a coupling can be wrong after extraction.
[Stick's checking stages](../stick_format.md#intents-and-where-each-statement-is-checked)
illustrate the division.

## What survives composition?

For a claim about the assembled circuit, define the answer on that circuit
first. Compute it hierarchically when possible. Reuse a result when the inputs
that matter to **that claim** are unchanged or the transformation is known to
preserve it. A cell fingerprint establishes identity. It says nothing about the
metal added above the cell.

Separate measurement from responsibility. If two siblings together introduce a
shortfall, their parent answers for the interaction, even when the affected
device is deep inside one child. For checks with
[inherited shortfalls](../proposals/done/inherited_shortfalls.md), compare the
same finding and its severity against the verified child. An unchanged shortfall
still exists. Its acceptance belongs with the child.

**Try inserting a wrapper.** Keep geometry, connectivity, conditions and the
scope of every claim fixed. Which verdicts change? Work, names and the place to
report a finding can change. If a violation disappears merely because the
wrapper has its own test target, look for a hidden change of meaning.

## What information must survive a transformation?

Preserve the correspondence between authored objects and their realizations when
a later tool needs it. Two parallel capacitors share a pair of nets. No search
by those nets can recover which device owns a particular plate. Record that
association where the layout still knows it.

Conversely, an extraction that gives one coupling for that net pair provides no
breakdown by capacitor. Keeping both device names cannot recover that breakdown.
State which measurement treats them as one element and why. Keep them distinct
for questions about their individual plates.

This also applies to names. A designer investigating a voltage drop needs to
distinguish the logical net from a particular terminal on it. If the tool cannot
recover the requested location, a reading from some convenient point on the same
net can be worse than no reading at all.

## What does a new abstraction let the user stop reasoning about?

Allow a large vocabulary when each decision requires little local knowledge. For
a language change, try a concrete edit and review it from both sides.

- Can an author tell where to make the change, what else shares the value and
  which variants it affects?
- Could a graphical editor show the controlling declaration and preview the
  edit? If several edits could produce the gesture, what would it ask?
- Could a reviewer see the effective engineering change without expanding
  formulas by hand or trusting the agent that made it?

For example, changing a shared fixture value should make it easy to see which
measurements changed and which kept an override. A shorter source file alone
doesn't answer either question. A
[Stick reference](../stick_format.md#three-sublanguages) points to a definition
even when its dimensions depend on a formula. This makes it possible to find the
declaration without inverting the formula.

Choose the scope of a change by following the concept through its users. If we
learn which device owns a plate, look for other checks guessing that same fact.
If two variants need to share a bench, solve that in verification. Adding unused
physical pins to keep a fixture identical makes a change to test organization
cost silicon. Ask which independent concern has leaked across the boundary
before adding an exception to the pin rule.
