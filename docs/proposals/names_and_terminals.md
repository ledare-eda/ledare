<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: one spelling for what is inside a block, and a voltage read at a device's terminal

Status: proposed on 2026-12-11 against `main` (`20aabb90a`), after
[looks.md](done/looks.md) and
[loops_inside_blocks.md](done/loops_inside_blocks.md), which built part of what
this rests on ([What is built](#what-is-built)). The design choices under
[Decided](#decided) are the user's, of 2026-12-10 and 2026-12-11, made in a
discussion that ran beside those two proposals and didn't know of them; those
under [Open](#open) are not settled, the first because of that. Nothing of this
proposal is built.

A downstream report, "A spec can't read a net at a device's terminal after
layout" (the ADC's `latch_amp`), asked for a probe that names a device's
terminal. Answering it showed that Ledare spells "this thing inside that block"
several ways, and that the dot, which names a terminal, is also a legal
character of a net's name. This proposal settles the spelling and reads a
voltage at a terminal on it:

- **`/` means "inside"** and nothing else: `DUT/X1/mid`, `X1/X3/M3`.
- **`.` means "terminal of"** and nothing else: `M1.d`, `VDD.p`, `DUT/X1/M3.g`.
- **`+` joins a matched group's members**: `M1+M2`, `X1/M1+M2`.
- **`:` is in no name.** A colon and a space stays the punctuation between an
  item and its rule, layer, quantity or cause: `X1/M1+M2: end_dummies`.
- **A net has one name everywhere**: its label, or, unlabelled, its first pin's
  terminal.
- **A voltage is read where it is named**: a label reads the net, a terminal
  reads at that terminal, before layout and after, in a bench's probe and in a
  look's `v`.

## What is built

Since the report was filed, on `main`:

- **A probe's path is written with a slash**, `DUT/tail`, `DUT/X1/mid`, and its
  figure is keyed `X1/mid` ([looks.md](done/looks.md), "A probe's path is
  written with a slash", #410). Its last part is the net, whose name may hold a
  dot.
- **A terminal has a role and a walk.** `ledare.Terminal` names a MOSFET's
  drain, gate or source inside the block under test, `DUT/M11.g`, at which a
  simulation breaks a loop
  ([roles.proto](../../ledare/spec/measurements/roles.proto),
  [terminal.rs](../../ledare/sim/compile/terminal.rs)).
- **A terminal's fingers are found after layout**: the cards that the block's
  places name as the device's, a gate by its position in the card and a drain or
  a source by the net that the card's channel pin is on, as the extraction swaps
  some fingers' drain and source, 4 of the StrongARM's M1's 8
  ([cut.rs](../../ledare/sim/compile/cut.rs)).
- **A look reads a terminal's current**, `i("DUT/M1.d")`, from 0 V meters
  ([looks.md](done/looks.md), "A device's terminal current", #437), and a
  postlayout look may save a node that only the extracted netlist has,
  `v("DUT/opb.t3")`.

Those proposals left two things that this one takes up, each named under their
"Not proposed": "a node of an extracted netlist by a device's terminal, `v` of
the gate of `MNAP1` for the piece of wire that it sits on", and "one spelling
for a placed block's net across authored files and sign-off tables".

## Why

### The same thing still has three spellings

The net `mid` and the device `M3` inside the instance `X1` of a block, today:

| Where | Net | Device | Rule |
| -- | -- | -- | -- |
| Bench probes, a look's terms, spec figure keys | `DUT/X1/mid` | `DUT/X1/M3.g` of its terminal | slashes, a dot before a terminal |
| Layout statements, `finish`'s messages, fan-out intents | `X1/mid` | `X1/M3` | slashes |
| Sign-off items: exceptions files, matching, voltages, aging, the tables | `X1:mid` | `X1:M3`, `X1/X3:M3` | slashes between instances, a colon before the leaf |
| Ledare's vector labels (Arrow) | `v(DUT.X1.mid)` |  | dots, a dot inside a name escaped: `v(DUT.X1.M1\.d)` |
| The deck and the extracted netlist | `XX1.mid`, `v(xdut.xx1.mid)` | `XX1.M3` | ngspice's |

A parent block's author meets one net as `DUT/X1/mid` in the bench and `X1:mid`
in the exceptions file. Sign-off's form was chosen so that one device has one
name in every check's items
([decisions/signoff.md](../internal/decisions/signoff.md), "A check's accepted
shortfalls are entries of `known_violations`, ..."), which rejected "each check
its own form" and, with it, the cell's path `X1/M3`. This proposal applies that
decision's reason to every surface, and so takes the path that the authored
files and now the benches write.

The colon is there for one reason, which [looks.md](done/looks.md) names: "the
name after the colon can be a matched group, whose members a slash joins, so the
colon marks where the path ends". With another sign between a group's members
the colon has no job.

### One text names a net in one place and a terminal in the next

A net's name is a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`
([names.rs](../../ledare/circuit/names.rs)); a part's, a port's, an instance's
and a device's has no dot. Dots reach a net's name from one source: a net that
no label names is named by its first pin, `M1.d`, or `XC.outn` of a pin left
open ([schematic_format.md](../schematic_format.md)).

So `DUT/M1.d` is, today:

| Written as | It is |
| -- | -- |
| A probe, `probes = ["DUT/M1.d"]` | the net named `M1.d` |
| A look's `v("DUT/M1.d")` | the same net |
| A look's `i("DUT/M1.d")` | the current into M1's drain |
| A break, `broken_at = "DUT/M1.d"` | M1's drain |

and `DUT/M2.g`, of a gate on that net, is a terminal in the last two and no net
in the first two.

After layout the net and the terminal are different places. A net that wire
resistance splits is read at its network's node of the most capacitance
([decisions/signoff.md](../internal/decisions/signoff.md), "A net that wire
resistance splits has a node with its name"), and a port's net at the pin.
Neither is the node at a device, which is where the downstream block's arbiter
sees its edge, 47.7 ohm and the gate poly from the pin. A postlayout look can
name that node, `DUT/opb.t3`; a bench can't, as its paths are read on both
netlists, and the name changes with each layout.

## The design

### References

One grammar, read and written by one crate, for every surface where a person
writes or reads a name of something inside a block:

| Reference | Form | Examples |
| -- | -- | -- |
| Path | instances, outermost first, `/` between | `X1`, `X1/X3` |
| Device | path, `/`, device | `M3`, `X1/X3/M3` |
| Terminal | a device or an instance, `.`, its pin | `M1.d`, `X1/M3.g`, `XC.outn` |
| Net | path, `/`, its label; or, unlabelled, its first pin's terminal | `mid`, `X1/mid`, `X1/M1.d` |
| Group | path, `/`, members with `+` between | `M1+M2`, `X1/M1+M2` |

A reference splits without the circuit: at its last `/`, then at `+`, then at
`.`. A group's members are of one module, as today's `X1:M1/M2` holds them. A
bus's brackets stay part of a label, `d[3]`.

A bench's first part is the fixture's element, as today. A pin of a fixture's
element keeps its dot, `VDD.p`, `DUT.vdd`, as it is that element's terminal.

### A label has no dot

A label, a port's name and a script's net argument take letters, digits, `_`,
`[` and `]`. The circuit's net names keep their dots, as an unlabelled net's
name is still its first pin's terminal, written whole; what changes is that an
author can't write a dotted name that isn't one.

### A net has one name

Where a net is asked for (an intent, a statement of a layout, an item of an
exceptions file), an unlabelled net is named by its first pin's terminal and by
no other. Another terminal on the net is refused with the name to write: "`M2.g`
is on the net `M1.d`; write `M1.d`, or label the net".

One name per file was considered and rejected: a file could then say `M2.g`
where the exceptions file and every report say `M1.d`, and a search for the net
would miss half of it. An exceptions file's item is copied from a check's
failure, which prints the one name, so one spelling keeps that a comparison of
strings.

An unlabelled net's name still moves when an edit of the schematic gives the net
another first pin. That is so today, and a label is the remedy
([writing_a_block.md](../writing_a_block.md) advises one for a net that a bench
probes).

### A voltage is read where it is named

A probe, and a look's `v`, take a net by its label or a terminal:

```python
"aligned": transient_readings(
    testbench(ramped, delay = q("0 s")),
    nets = ["fp", "fn", "opb", "onb", "cmp"],
    probes = ["DUT/gp", "DUT/gn", "DUT/MNAP1.g", "DUT/MNAN1.g"],
    ...
)
```

| Written | Before layout | After layout |
| -- | -- | -- |
| A label, `DUT/gp` | the net | the net's named node, as today |
| A terminal, `DUT/MNAP1.g` | the net that the terminal is on, through a port to the parent's net | the mean of the voltages at that terminal of the device's units |

A figure is keyed by the reference inside the instance, `gp`, `MNAP1.g`,
`X1/mid`, the same before layout and after. A terminal on a port's net is taken,
which is the use that started this; a port's net by its label inside the
instance stays refused, as the fixture's net is that reading.

This changes one reading that exists: `DUT/M1.d`, a probe or a look's `v` of an
unlabelled net, reads at the net's node of the most capacitance after layout
today, and at M1's drain with this. To read an unlabelled net as a net, label
it. `v("DUT/M1.d")` and `i("DUT/M1.d")` then name one place, and `DUT/M2.g` is
read as it is written.

A measurement type that takes probes needs no change to take a terminal: the
runner saves the units' nodes beside the type's probes, as it saves a look's
([compile.proto](../../ledare/sim/compile/compile.proto), `Simulation.saves`),
and hands the type one waveform under the reference's name. Whether that holds
without a change of the type protocol is the first thing step 4 settles.

### A terminal of several units

A device of several fingers, or of a multiplier, has a node of its own for each
unit after layout (`opb.t3`, `opb.t5` of the downstream block's two fingers).
The terminal's reading is the mean over the units, each counted once, of the
voltage at the unit's node on the terminal's net, at each point of the analysis.
The runner computes it from the saved nodes after the simulation, so that the
deck gains no element and a check's circuit is the one that it was. The
verification view says "mean of 2 fingers".

Two other readings were considered:

- **The mean only where the author asks for it**, `mean("DUT/MNAP1.g")`, the
  bare terminal refused where its units land on more than one node. Whether a
  bench is valid would then depend on the layout, and a bench that passes before
  layout would be refused after it.
- **The break's cut**, the one node of the net's wiring that separates every
  finger's terminal from the rest of the net
  ([cut.rs](../../ledare/sim/compile/cut.rs)). It is one node of the circuit,
  where the device's strap meets the net, so it leaves out what lies between it
  and the fingers, a gate's poly among it, and a device has none where its
  fingers reach the net by two paths. A break needs it; a reading doesn't.

The mean hides the units' spread, and one unit badly routed among sixteen moves
it by a sixteenth. A reading of one unit is [not proposed](#not-proposed) until
a block needs it; a postlayout look names its node.

### Which terminals

| Device | Terminals read | How a unit's node is found |
| -- | -- | -- |
| MOSFET | `g`, `s`, `d` | as a break finds its fingers ([cut.rs](../../ledare/sim/compile/cut.rs)): the cards that the block's places name, a gate by its position, a drain or a source by its net |
| PDK resistor | `a`, `b` | the device's units, by the nets of their ends, either way round |
| PDK capacitor | `a`, `b` | the device's units, by their plates' nets |

A device with two terminals on one net, a MOS capacitor's `s` and `d` or a
dummy's ends, reads both alike: the mean over all its units' nodes on that net.
A meter refuses such a drain, whose current it can't tell from the source's; a
voltage has no such question.

A MOSFET's `b` and a resistor's `body` are refused: the substrate and a well are
extracted as one node, so a reading of one device's would say nothing of it.

A resistor's node is the wiring above its head's contacts where its class's
model has the head
([third_party/magic/README.md](../../third_party/magic/README.md),
`extresist_resistor_heads.patch`), not the edge of its body.

### Two passives on the same nets

A passive's units are its own by their nets alone, unless another device of its
cell is on the same two nets; such a pool's units are dealt in the netlist's
order ([parallel_passives.md](done/parallel_passives.md)), which says nothing of
whose node is whose. A look's meter refuses every passive's terminal after
layout for that reason. Position can't settle it today either: a drawn cell
records a passive's device only where its drawing is turned a quarter
([cell.proto](../../ledare/layout/cell.proto), `TurnedDevice`), and the checks
find a strip's or a plate's device by its ends' nets
([passive_units.rs](../../ledare/signoff/passive_units.rs)).

Magic gives what the other half needs: a `device` line with the lower left
corner of every device that it extracts, a resistor's and a capacitor's as a
transistor's (Magic 8.3.703, `extract/ExtBasic.c`), which its resistance
extraction repeats with the terminals' nodes (`resis/ResPrint.c`). Ledare reads
a transistor's and a MIM capacitor's this way
([readers.rs](../../ledare/toolbox/extraction/readers.rs)) and keeps the
transistors' alone in the extraction's result.

So step 6 has the drawn cell record each strip's and each plate's device, the
extraction keep a point of each passive, and the places give each extracted
passive its schematic device by where it is, as a transistor's finger. Until
then a terminal of a passive that shares both its nets with another is refused,
naming the other. With it a look's meter can take a passive's terminal after
layout too.

### Vector labels

A vector's label is its identity's path with `/` between its parts:
`v(DUT/X1/M1.d)`. A dot inside a part is no longer escaped; the separator, the
brackets, the parentheses and the backslash are, as today
([label.rs](../../ledare/sim/names/label.rs)). The Arrow plot format's version
goes up by one.

### What stays as it is

- **The deck and the extracted netlist.** `XX1.mid`, `v(xdut.xx1.mid)` and the
  nodes of a net's network, `mid.t3`, are ngspice's and Magic's. A postlayout
  look still names a network's node, which no bench does.
- **`ledare.Terminal`**, the role of the terminal at which a simulation breaks a
  loop, and a look's `i`, which already read a terminal as this writes one.
- **`result.v(net, inside=[...])` and a synthetic result's probe keys**, which
  are a list and a tuple of parts already.
- **A net named after an instance's pin stays refused in a manufacturable
  module** (`X1.outn`;
  [decisions/schematics.md](../internal/decisions/schematics.md), "A
  manufacturable module's net doesn't begin with a name that the extraction
  gives a device"). The reason is the deck's, which this proposal leaves.
- **Layout statements and intents**, whose paths are slashes already
  (`same_metal(["X1/M1", "X1/M2"])`, `X1/clk`).

## Where the code stands

From reading the sources, not from a run. Step 0's census is what the later
steps rest on.

| Surface | Today | Reads or writes it |
| -- | -- | -- |
| A net's and a label's form | dots taken | [circuit/names.rs](../../ledare/circuit/names.rs), [schematic/words/names.rs](../../ledare/schematic/words/names.rs), validation's two copies, the bench's fixture's |
| An unlabelled net's name | its first pin's | [schematic/format/print.rs](../../ledare/schematic/format/print.rs), [schematic/procedural/checks.rs](../../ledare/schematic/procedural/checks.rs) |
| Sign-off's items | `X1:M3`, `X1:M1/M2` | [signoff/items.rs](../../ledare/signoff/items.rs) and [exceptions/items.rs](../../ledare/exceptions/items.rs), with some fifteen more files of `ledare/signoff`, `ledare/layout/finish` and `ledare/view/signoff` that build or split at the colon |
| A probe's path | `DUT/X1/mid`, its last part a net | [sim/compile/probed.rs](../../ledare/sim/compile/probed.rs), [sim/names/probe.rs](../../ledare/sim/names/probe.rs), [spec/runner/lookup.rs](../../ledare/spec/runner/lookup.rs), [spec/format/check.rs](../../ledare/spec/format/check.rs) |
| A terminal's path and its fingers | `DUT/X1/M3.g`, a MOSFET's | [sim/compile/terminal.rs](../../ledare/sim/compile/terminal.rs), [sim/compile/cut.rs](../../ledare/sim/compile/cut.rs) |
| A vector's label | dots, escaped | [sim/names/label.rs](../../ledare/sim/names/label.rs) and its callers |

Two things read here aren't confirmed:

- that an extraction writes every passive as one card a unit, none as cards in
  series ([circuit.proto](../../ledare/circuit/circuit.proto) gives a passive a
  width, a length and a multiplier of parallel copies, and
  [parallel_passives.md](done/parallel_passives.md) says "a card is one unit";
  [looks.md](done/looks.md) names "a passive written as cards in series" as what
  would need a mapping of its ends);
- how the pool gate holds a check's simulation whose saved nodes' names change
  with each extraction, as a terminal's units' do.

## Steps

Each step is a pull request or a few, with `bazel test //...` green after it.
Steps 1 to 3 don't depend on each other beyond step 0.

0. **The references' crate and the census.** One crate with the grammar above:
   its parts, its parser and its writer, and a refusal's words; the probe's and
   the terminal's walks split their paths by it. A census of every place that
   builds or splits a name of the forms in
   [Where the code stands](#where-the-code-stands), by search and by the tests
   that fail when the crate's writer replaces a `format!`, recorded in this
   file.
1. **Labels without dots, and a net's one name.** A label, a port and a script's
   net refuse a dot. Where a net is asked for, a terminal that isn't the net's
   first pin's is refused with the name to write.
2. **Sign-off's items.** `X1/M3`, `X1/mid`, `X1/M1+M2`, in the items' crate, the
   exceptions' validator, the checks, their reports and goldens, the tables and
   the sign-off and layout views. An item of the former spelling has no refusal
   of its own: it gets the error of an item of no form, which shows the form to
   write, as a dotted probe does since #410. This repository's exceptions files
   are rewritten.
3. **Vector labels.** `v(DUT/X1/mid)`, the plot format's version, the pool
   gate's listing.
4. **A MOSFET's terminal's voltage.** A probe and a look's `v` take a terminal;
   the runner saves the units' nodes and gives their mean; a terminal through a
   port before layout; the view's words; the change of `DUT/M1.d`'s reading. A
   framework test of an extracted specimen with a device of two fingers on a
   routed net, whose two gates cross at different times, run before layout and
   after, its mean held against both traces.
5. **A passive's terminal's voltage**, of a device alone on its two nets; the
   refusal of one that isn't.
6. **A passive's units by their places.** The drawn cell records each strip's
   and plate's device; the extraction keeps a point of each passive; the places
   match by position; a terminal of a passive that shares its nets is read, and
   a look's meter takes a passive's terminal after layout.
7. **The docs.** Every public guide that a step hasn't already brought along.
   This file moves to `done/`.

## What it changes of the decisions

- [decisions/specs.md](../internal/decisions/specs.md), "A type's roles are the
  fields of its parameters message ...": `ledare.Probe` is a net or a terminal
  inside the block under test, at which a voltage is read; its name stays and
  its meaning widens, which the entry's "their meanings stay as they are"
  forbade ([Open](#open), 1).
- [decisions/signoff.md](../internal/decisions/signoff.md), "A check's accepted
  shortfalls are entries of `known_violations`, ...": an item's device is named
  by its path with `/`, the form that the entry refused, for the entry's own
  reason, one name in every check's items, now held beyond the checks.
- The same file, "A net that wire resistance splits has a node with its name":
  stands for a net; its rejected alternative, a device's terminal as the net's
  node, stays rejected, as a terminal is now named for itself.
- [decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md),
  "A vector is identified by its plot's role, its quantity and its path; ...":
  its label is no longer in SPICE's notation.
- [decisions/schematics.md](../internal/decisions/schematics.md): a new entry
  for a label's form and a net's one name.
- [looks.md](done/looks.md): "`v("DUT/M1.d")` is that net" becomes "is the
  voltage at that terminal"; its two entries under "Not proposed" that this
  proposal takes up are built here.

## Decided

The user's, of 2026-12-10 and 2026-12-11:

01. What makes a good design decides, not how much text changes; breaks of the
    authored formats are accepted.
02. The dot is no separator of instances, as a net's name holds it (built since,
    as #410).
03. `/` for "inside", `.` for "terminal of", no colon in a name.
04. One name for a net everywhere, stricter than one per file.
05. A voltage is read where it is named, with the change of an unlabelled net's
    reading that it brings.
06. A terminal of several units reads their mean without the author asking.
07. Vector labels follow the same spelling.
08. `+` between a group's members ("that sounds better" than a comma; a colon
    was considered).
09. The whole of it is built, passives among it, not the gates first.
10. No former spelling gets a refusal of its own, for a time or for good: each
    gets the error that its place gives a text of no form.
11. No migration page: the public guides state the spellings, and the one
    downstream project moves by the commits.

## Open

1. **Whether a probe takes a terminal, or a type reads a `ledare.Terminal`
   role's voltage.** Decision 5 was made before `ledare.Terminal` was known to
   the discussion. Proposed: a probe takes both, as decided. A voltage is then
   read through one role wherever it is, every type that takes probes reads a
   terminal without a field more, and `v` and `i` of one text name one place;
   the price is that `ledare.Probe`'s meaning widens. The other way keeps both
   roles' meanings, has each type that wants a terminal's voltage add a field,
   and leaves `DUT/M1.d` a net in a probe and a terminal in a break.
2. **A diode's terminal.** Its diffusion's side is a node of its own and its
   other side is the substrate or a well. Proposed: step 5 reads the diffusion's
   side and refuses the other, once the census has shown how an extracted
   diode's card is tied to its schematic device.
3. **Whether step 6 also changes how a Monte Carlo sample is dealt and what the
   matching test refuses.** With a passive's units known by their places, the
   dealing in the netlist's order and the matching test's refusal of two
   resistors on the same nets could both be replaced. Proposed: not here; step 6
   records the places and reads terminals by them, and those two keep their
   decisions until a proposal of their own.

## Not proposed

- **A reading of one unit of a device by the schematic's names**, as one
  finger's gate.
- **A listing of each pin's resistance to each device's terminal**, read from
  the extraction without a simulation, as
  [framework_feedback.md](framework_feedback.md) proposes for a block with a
  ratio or a sense point. A terminal's voltage is of one test at one condition;
  the listing gives a figure that a block holds a limit on.
- **Deck node names of Ledare's own**, which would lift the refusal of a net
  named after an instance's pin.
- **A name for a matched group**, in place of its members' list.
