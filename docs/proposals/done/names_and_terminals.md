<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: one spelling for what is inside a block, and a voltage read at a device's terminal

Status: implemented (proposed on 2026-12-11 against `main` (`20aabb90a`), after
[looks.md](looks.md) and [loops_inside_blocks.md](loops_inside_blocks.md), which
built part of what this rests on ([What is built](#what-is-built)). The design
choices under [Decided](#decided) are the user's, of 2026-12-10 to 2026-12-12,
made in a discussion that ran beside those two proposals and didn't know of them
until the last three. Revised on 2026-12-11 after five reviews, then to read an
instance's pin at the pin, and on 2026-12-12 to settle the three points that
were open and, once step 4's first prototype had shown that Magic's reduction
takes out the place of most pins' points, to read a point as a weighted mean of
the nodes that stand for it). The text below is the proposal as approved; the
decisions that each step recorded in `docs/internal/decisions/` state what was
built. Built across these pull requests, each reviewed by Sol xhigh until it
approved, except where noted:

- **#451:** the proposal.
- **#456:** its revision to read an instance's pin's points as weighted means of
  the extracted nodes.
- **#457 (step 0):** the references' crate, which splits references, and the
  census of the names ([The census](#the-census)).
- **#459 (step 1):** a dotted net name held to the pin that names it, and a net
  asked for by another pin refused with the name to write.
- **#460 (step 2, 1 of 2):** sign-off's items spelled as references, `X1/M3`,
  `X1/mid`, `X1/M1+M2`.
- **#462 (step 2, 2 of 2):** the layout's and the schematic's group words
  spelled as references.
- **#461 (step 3):** vector labels in the references' spelling, and the plot
  format at version 3.
- **#458 (step 4):** where each placed block's pin is in its parent's
  extraction, recorded as weighted points of the networks.
- **#463 (step 5, 1 of 6):** every PDK passive and diode keyed to its cards, and
  the placed blocks' pins carried into the fixture.
- **#464 (step 5, 2 of 6):** a voltage read at a device's terminal or an
  instance's pin resolved, saved and bound in the compile program.
- **#465 (step 5, 3 of 6):** a reading's weighted nodes named in a probe's
  result, their sum read in `Result.v`, and held in the gate.
- **#466 (step 5, 4 of 6):** a probe of a terminal or a pin lit and read by its
  net in the views, and a reading's mean shown beside its nodes.
- **#468 (step 5, 5 of 6):** the voltage at each terminal and each instance's
  pin published of an activity's stored entry.
- **#469 (step 5, 6 of 6):** the voltage read at a device's terminal or an
  instance's pin where a probe or a look names it.
- **#467 (step 6):** each strip and top plate that a cell draws recorded with
  its device.
- **#470 (step 6):** a point of each passive kept in the extraction, a
  resistor's joined to its card by its size as ext2spice prints it.
- **#471 (step 6):** a pooled passive's cards given their devices by their
  places, and its terminal read and metered after layout.
- **This pull request (step 7):** the public guides brought along, this status,
  and the move to `done/`.

While the merge train was paused, the orchestrator merged #460 to #471 itself,
after full local gates, at the user's request. The last doc commits of some of
them, from the orchestrator after the review approved, were checked by the
orchestrator rather than in a separate review round; each pull request's
description says so.

Known limits, each recorded in the decision named:

- **A simulation that applies a threshold gradient meters nothing**: each of its
  meters is refused, naming the gradient
  ([decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "A voltage at a device's terminal or an instance's pin is a reading of
  weighted nodes, ...").
- **A cell that declares a diode's junction by indexed keys, `a0` and `p0`, is
  refused**, as pinned Magic prints such a card's junction as 0
  ([decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "Code that reads an extracted netlist reads its typed result, ...").
- **A sky130A resistor of one strip from 999.9 µm long is refused**, as its card
  writes the length in micrometres with ext2spice's `k`, which the grammar of
  Magic's netlist refuses
  ([decisions/signoff.md](../../internal/decisions/signoff.md), "The extraction
  keeps a point of each passive, ..."; and
  [decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "Ledare writes the SPICE that ngspice reads of an extracted block ...").
- **A surplus MIM capacitor's `.ext` record is joined without a check**: it is
  dropped without a word, and where a card's cell, nodes and size have more
  records than cards, the cards take the first corners in their order, so that a
  card may take a corner that isn't its own
  ([decisions/signoff.md](../../internal/decisions/signoff.md), "The extraction
  keeps a point of each passive, ...").
- **The matching test's reading of passives in parallel by their places** is
  left for later ([Not proposed](#not-proposed)), for the user to look into next
  ([Decided](#decided), 15).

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
- **A net has one name everywhere**: an identifier, or the one pin that names
  it.
- **A voltage is read where it is named**: a net's identifier reads the net, a
  device's terminal reads at that terminal, and an instance's pin at that pin,
  before layout and after, in a bench's probe and in a look's `v`.

## What is built

Since the report was filed, on `main`:

- **A probe's path is written with a slash**, `DUT/tail`, `DUT/X1/mid`, and its
  figure is keyed `X1/mid` ([looks.md](looks.md), "A probe's path is written
  with a slash", #410). Its last part is the net, whose name may hold a dot.
- **A terminal has a role and a walk.** `ledare.Terminal` names a MOSFET's
  drain, gate or source inside the block under test, `DUT/M11.g`, at which a
  simulation breaks a loop
  ([roles.proto](../../../ledare/spec/measurements/roles.proto),
  [terminal.rs](../../../ledare/sim/compile/terminal.rs)).
- **A terminal's fingers are found after layout**: the cards that the block's
  places name as the device's, a gate by its position in the card and a drain or
  a source by the net that the card's channel pin is on, as the extraction swaps
  some fingers' drain and source, 4 of the StrongARM's M1's 8
  ([cut.rs](../../../ledare/sim/compile/cut.rs)).
- **A look reads a terminal's current**, `i("DUT/M1.d")`, from 0 V meters
  ([looks.md](looks.md), "A device's terminal current", #437), and a postlayout
  look may save a node that only the extracted netlist has, `v("DUT/opb.t3")`.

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
([decisions/signoff.md](../../internal/decisions/signoff.md), "A check's
accepted shortfalls and opt-outs live in the target's exceptions file; ..."),
which rejected "each check its own form" and, with it, the cell's path `X1/M3`.
This proposal applies that decision's reason to every surface, and so takes the
path that the authored files and now the benches write.

The colon is there for one reason, which [looks.md](looks.md) names: "the name
after the colon can be a matched group, whose members a slash joins, so the
colon marks where the path ends". With another sign between a group's members
the colon has no job.

### One text names a net in one place and a terminal in the next

A net's name is a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`
([names.rs](../../../ledare/circuit/names.rs)); a part's, a port's, an
instance's and a device's has no dot. An author's dotted net name is a pin's:

- **In a drawing** every wire states its net's name, and a name of a pin's form,
  `wire("M1.d", ["M3.s", "M1.d"])`, must be that of a pin on the net, the first
  of them in alphabetical order
  ([geometry/check.rs](../../../ledare/schematic/geometry/check.rs)).
- **In a script** a pin left open with `no_connect()` is on a net of its own
  named by it, `XC.outn`
  ([procedural/checks.rs](../../../ledare/schematic/procedural/checks.rs)). A
  script's other net arguments are held to a net's form alone.

Ledare's own modules hold other dotted names, which no author writes: an
extracted block's flat nets (`XX1.mid`) and the nets that sign-off's metered
transform gives a block's inner nets in an activity's testbench.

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
([decisions/signoff.md](../../internal/decisions/signoff.md), "A net that wire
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
| Pin | path, `/`, a part, `.`, its pin | `M1.d`, `X1/M3.g`, `XC.outn` |
| Net | path, `/`, its name: an identifier, or the pin that names it | `mid`, `d[3]`, `X1/mid`, `X1/M1.d` |
| Group | path, `/`, members with `+` between | `M1+M2`, `X1/M1+M2` |

**What the crate does is syntax**, at two levels. It splits a text at its last
`/` into a path and a leaf, and gives the leaf whole to a reader that takes a
net by the name that the circuit has, dotted or not: the compile contract's
probes and saves, the pool gate, an extracted block's flat nodes
(`DUT/XX1.mid`). For a reader of what an author writes it splits a leaf too,
into an identifier (`mid`, `d[3]`), a pin's form (a part, `.`, a pin) or a group
(members at `+`). It writes each back. It needs no circuit for either, where
today's sign-off items need the check's kind to read a leaf and a dotted bench
path needed the circuit to find its instances.

**What a leaf names is its place's to say and the circuit's to hold**, as it is
today: a field that takes a device reads an identifier as a device, one that
takes a net reads it as a net's name, and neither is told from the text. Of a
pin's form:

| Where it is written | A device's pin, `M1.d` | An instance's pin, `XC.outn` |
| -- | -- | -- |
| Where a net is asked for | the net that it names ([below](#a-net-has-one-name)) | the same |
| Where a voltage is read | the device's terminal ([below](#a-voltage-is-read-where-it-is-named)) | the instance's pin ([below](#an-instances-pin)) |
| A break, a look's `i` | the device's terminal, as today | refused, as today |

**A postlayout look's node keeps its spelling.** A look after layout may name a
node that only the extracted netlist has, by the node's name there whole: a
piece of a net's wiring, `DUT/opb.t3`, or a flat net with or without one,
`DUT/XX1.mid`, `DUT/XX1.mid.n0` ([looks.md](../../looks.md)). Such a look's `v`
reads a leaf first as the block's schematic reads it, an identifier as a net and
a pin's form as a device's terminal or an instance's pin, and where the
schematic has no such net or pin, a part of the name without that pin among
them, as the extracted block's node of exactly that name, which the cards' walk
finds as it does today ([probed.rs](../../../ledare/sim/compile/probed.rs)). No
device's pin is spelled as a piece's suffix, a lower-case letter and digits (a
MOSFET's `d`, `g`, `s`, `b`, a resistor's `a`, `b`, `body`, a capacitor's `a`,
`b`), so the order decides where an instance has a port named so in a module
that has a net of the instance's name, or where an extracted flat name,
`XX1.mid`, is also the pin of a sibling instance named `XX1`; the schematic's
reading comes first in both. A bench and a look before layout take no such node,
as today.

A group's members are of one module, as today's `X1:M1/M2` holds them. A bench's
first part is the fixture's element, as today, and a pin of a fixture's element
keeps its dot, `VDD.p`, `DUT.vdd`.

### A dotted net name is a pin's

The drawing's rule becomes every author's: a net's name is an identifier with a
bus's brackets, or a pin's form, a part of the module, `.`, and a pin of it that
is on the net and is the first of the net's pins in alphabetical order. A wire's
name and a script's net argument are held to it; a script's `no_connect()` meets
it as it is. So `wire("M1.d", [...])` stays as the StrongARM writes it, and
`d = "a.b"` of no such pin is refused, as is a name of two dots.

The check is made once the module's pins are on their nets, as the drawing's is:
a name connects the pins that state it, and is then held to those pins, so
nothing is asked before it is known.

It is a rule of what an author writes, not of the circuit's message: Ledare's
own modules keep the dotted nets that they have
([above](#one-text-names-a-net-in-one-place-and-a-terminal-in-the-next)).

### A net has one name

A net is named in its own module, by its identifier or by the one pin whose form
the rule above allows. Where a net is asked for, another pin on the net is
refused. An intent and a statement of a layout are refused with the name to
write: "`M2.g` is on the net `M1.d`; write `M1.d`". An item of an exceptions
file that names a net by another of its pins is refused as stale, as an item
that no check finds, without that hint: a check's findings print the one name,
and an item is copied from a finding, so the hint adds little. A placed block's
net in an item, by another of its names, is refused so too. Rejected: giving the
exceptions' extraction each reader's circuit, to refuse such an item with the
name to write, and giving each check's refusal of a stale item the circuit; each
wires a circuit into what reads no schematic today, the extraction's action or
every check's reading, for a hint at a name that the reports already print
(decided on 2026-12-12, in step 1's review).

Through instances a net keeps the name of the outermost module that has it, as
the flat netlist names it
([net_names.rs](../../../ledare/circuit/net_names.rs)): `X1/mid` is a net of
X1's own, and the net on X1's port `out` is the parent's, by the parent's name,
at every level below. A port's net by its name inside the instance stays refused
where a probe asks for it, as today.

One name per file was considered and rejected: a file could then say `M2.g`
where the exceptions file and every report say `M1.d`, and a search for the net
would miss half of it. An exceptions file's item is copied from a check's
failure, which prints the one name, so one spelling keeps that a comparison of
strings.

A net named by a pin is renamed when an edit of the schematic gives it an
earlier pin. That is so today, and a name of its own is the remedy
([writing_a_block.md](../../writing_a_block.md) advises one for a net that a
bench probes).

### A voltage is read where it is named

A probe, and a look's `v`, take a net by its identifier, a device's terminal or
an instance's pin:

```python
"aligned": transient_readings(
    testbench(ramped, delay = q("0 s")),
    nets = ["fp", "fn", "opb", "onb", "cmp"],
    probes = ["DUT/gp", "DUT/gn", "DUT/MNAP1.g", "DUT/MNAN1.g"],
    ...
)
```

`transient_readings` is the downstream `latch_amp`'s own type, whose `probes`
are `ledare.Probe`, so its bench reads the arbiter's gates with no change of the
type ([Decided](#decided), 13).

| Written | Before layout | After layout |
| -- | -- | -- |
| An identifier, `DUT/gp` | the net | the net's named node, as today |
| A device's terminal, `DUT/MNAP1.g` | the net that the terminal is on, through a port to the parent's net | the mean of the voltages at that terminal of the device's units |
| An instance's pin, `DUT/X1.out` | the net that the pin is on | the mean over the pin's points of each point's weighted mean of the extracted nodes that stand for it ([below](#an-instances-pin)) |

A figure is keyed by the reference inside the instance, `gp`, `MNAP1.g`,
`X1/mid`, the same before layout and after. A terminal on a port's net is taken,
which is the use that started this.

**What it changes of readings that exist.** A pin's form in a probe or a look's
`v` is the net of that name today, read after layout at the net's node of the
most capacitance. With this it is the terminal, of every kind of device at once
([Which terminals](#which-terminals)): `DUT/M1.d` reads at M1's drain. To read
such a net as a net, give it a name of its own. `v("DUT/M1.d")` and
`i("DUT/M1.d")` then name one place, and `DUT/M2.g` is read as it is written.

**Only what an author writes is read so.** The bench's checker and the look's
lowering tell a net from a terminal, and the compile contract carries them
apart: `Simulation.probes` and a look's `saves` stay lists of nets, by the names
that the circuit has, dotted or not
([compile.proto](../../../ledare/sim/compile/compile.proto)), and a terminal's
voltage travels in a list of its own, as a terminal's current does
(`Simulation.meters`). So the probes that Ledare's own planners make from nets'
names, as sign-off's of a DC state's operating point
([transform.rs](../../../ledare/signoff/measure/transform.rs),
`current_probes`), read what they read.

**How it reaches a type.** The compile program resolves a terminal to its units'
nodes by the terminal's walk and the break's mapping of fingers, saves each node
once, and binds the terminal to them, each occurrence in its order, as it binds
a meter's terminal to its pins' sources. A probe's result today names one vector
of the analysis's plot
([protocol.proto](../../../ledare/spec/measurements/protocol.proto),
`ProbedResult`, `Series`), and the pool gate holds each probe to one vector of
the deck ([held.rs](../../../ledare/spec/gate/held.rs)); neither holds a reading
of several nodes. Proposed: a terminal's or a pin's result names the vectors of
the nodes that it reads with a weight of each, 1/n of each of a terminal's n
occurrences and a point's weights over the pin's number of points, and the
framework's `Result.v` gives their weighted sum, so that a type's code is as it
was and the solvers' plots are as they were. A node that is the deck's ground
has no vector and reads 0 V with its weight, as a terminal's occurrence there
does ([A terminal of several units](#a-terminal-of-several-units)); no reading
drops its share and spreads it over the rest. The gate walks a terminal by the
terminal's walk and a pin by step 4's record of its points' weights, and holds
each node that either reads, and its weight, as it holds a probe's. The other
way, a plot of the runner's own with the mean as a vector, apart from the
solver's, whose vectors' names stay the lowered deck's alone
([decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
"A vector is identified by its plot's role, its quantity and its path; ..."),
keeps the protocol and copies every plot of a call that reads a terminal. Step 5
decides between them on what the views and the testing helpers need. Either way
a type that takes probes takes a terminal with no change of its own.

### In a look

A look's `v` of a terminal or of an instance's pin follows where the query reads
from ([looks.md](../../looks.md)):

| The query | A terminal's or an instance's pin's voltage |
| -- | -- |
| Of the look's own, `simulate` | planned as a bench's is, of any terminal or pin that a probe takes; none of a simulation that breaks a loop, which saves no probe, save or meter today and no terminal's voltage with this |
| Of a test | read where the call's type probes that terminal or pin, of its probe; else refused, the check saying to `simulate` it, as of a net that the type doesn't save |
| Of an activity, its transient's plots or, with `keep_bias_point`, its capture | the voltage of the net that the terminal or the pin is on, 0 V where that is the testbench's ground, as a net's is there today, which the stored entry then publishes of the terminal's or the pin's path, a terminal's beside its meter, as it publishes a net's of a net's path today: the pool's metered testbench is the block's schematic with each terminal on its net through a 0 V source ([transform.rs](../../../ledare/signoff/measure/transform.rs), `metered`), so the two are one there |
| Of the bias point, `keep_bias_point`, of a test or of the look's own | refused, as a terminal's current is there: the capture holds the block's nets, each at its named node, and no unit's or pin's |

So the StrongARM's activity look's `v("DUT/M1.d")` reads what it read, and
`v("DUT/M1.g")` there reads the gate's net. An activity's capture reads its
terms through the paths that its transient's plots do
([bias.rs](../../../ledare/spec/look/bias.rs)), so the NAND2's look of an
activity's bias point, which reads `i("DUT/MNA.d")` today, reads
`v("DUT/MNA.d")` by the same path.

### A terminal of several units

A device of several fingers, or of a multiplier, has a node of its own for each
unit after layout (`opb.t3`, `opb.t5` of the downstream block's two fingers).
The terminal's reading is the mean, at each point of the analysis, over the
terminal's occurrences: one for each unit's pin that is the terminal. Units that
share a node count once each, and the node is saved once. An occurrence on the
deck's ground, as a source of a block whose `vss` the fixture grounds, before
layout or where a finger sits on the block's pin, has no vector and is 0 V, and
counts as any; an occurrence on a piece of the ground's wiring after layout
(`vss.t27`) is a node like another. The deck gains no element, so a check's
circuit is the one that it was. The verification view says "mean of 2 fingers".

Two other readings were considered:

- **The mean only where the author asks for it**, `mean("DUT/MNAP1.g")`, the
  bare terminal refused where its units land on more than one node. Whether a
  bench is valid would then depend on the layout, and a bench that passes before
  layout would be refused after it.
- **The break's cut**, the one node of the net's wiring that separates every
  finger's terminal from the rest of the net
  ([cut.rs](../../../ledare/sim/compile/cut.rs)). It is one node of the circuit,
  where the device's strap meets the net, so it leaves out what lies between it
  and the fingers, a gate's poly among it, and a device has none where its
  fingers reach the net by two paths. A break needs it; a reading doesn't.

Under a threshold gradient the simulator puts a source in each finger's gate's
path, between the wiring and the model's gate
([decisions/specs.md](../../internal/decisions/specs.md), "A finger's threshold
is shifted by a source at its gate, ..."). A gate's reading is the wiring's side
of it, the net's node, as the source is the device's shifted threshold and no
part of the net.

The mean hides the units' spread, and one unit badly routed among sixteen moves
it by a sixteenth. A reading of one unit is [not proposed](#not-proposed) until
a block needs it; a postlayout look names its node.

### Which terminals

Every kind of device has an answer, so that a pin's form is read one way from
the pull request that turns this on ([step 5](#steps)):

| Device | Terminals | After layout, a unit's pin is found |
| -- | -- | -- |
| MOSFET | `g`; `s`, `d` | as a break finds it ([cut.rs](../../../ledare/sim/compile/cut.rs)): the cards that the block's places name; a gate by its position in the card; a drain or a source as the one channel pin on the terminal's net |
| PDK resistor | `a`, `b` | the device's cards ([below](#whose-card-a-passives-is)), an end by its net, either way round |
| PDK capacitor | `a`, `b` | the device's cards, a plate by its position |
| An element that no layout draws, inside an instance: an ideal one, a source, a switch of a testbench's module that the fixture places | each | it has none: its net, before layout and after |
| MOSFET's `b`, a resistor's `body` | refused, in every query, an activity's too | a body is the substrate or a well, which devices share, as a break takes none for it; the node that the extraction puts its pin on, a piece of its supply's wiring (the SKY130 resistor chain's three bodies are on `vss.t0`, `vss.t1` and `vss.t2`), isn't the device's own. The net is read by its name |
| PDK diode | its diffusion's side, an N+ diode's cathode `c` and a P+ diode's anode `a`; the other side, the substrate or the n-well, refused as a body is | by the diode's card, which nothing ties to its schematic device today ([places.rs](../../../ledare/spec/dut/places/places.rs) passes a diode by): step 0's census finds how the card is tied, and step 5 reads the terminal by that tie; until a tie is found, a diode's terminal is refused, naming the device |

A fixture's own element isn't inside an instance, and its pin is no path: a
probe names what is inside the block under test, and a look's bare `v("out")` is
a fixture's net, both as today.

**Pins that can't be told apart share a reading, and no others do.** A finger
whose two channel pins are both on the terminal's net, a MOS capacitor's or a
dummy switch's (the StrongARM's MD9), has no drain to tell from its source, and
a resistor with both ends on one net none to tell from the other. Of such a
device `s` and `d`, or `a` and `b`, read alike: the mean over both pins of every
unit, each an occurrence. A break and a meter refuse these, as a current through
one of two such pins isn't known; a voltage has no such question. A gate is told
by its position always, so a diode-connected device's `g` and `d`, on one net as
the preamplifier's loads' are, are two readings at two sets of nodes.

A resistor's node is the wiring above its head's contacts where its class's
model has the head
([third_party/magic/README.md](../../../third_party/magic/README.md),
`extresist_resistor_heads.patch`), not the edge of its body.

### An instance's pin

`DUT/X1.out` is where X1's pin `out` is: before layout, the net that the pin is
on; after layout, the voltage at the pin's points, where Magic would put the
pin's port's nodes in the parent's extraction, each read from the nodes of that
net's wiring that stand for it. It is X1's boundary, where X1's own post-layout
spec drives its port ideally: a supply's drop at a block's `vdd`, an edge's
arrival at a block's input. A pin of an instance at any depth is read so,
`DUT/X1/X3.out`, and a pin left open with `no_connect()` as any.

**A pin of several points reads their mean**, as a terminal of several units
does ([decision 6](#decided)), whether of several shapes or of a shape over
several of Magic's tiles. The resistor preamp has two shapes of each of its
supplies' pins, and its supply parent joins both
([resistor_preamp_supply_parent.stk.star](../../../blocks/resistor_preamp/resistor_preamp_supply_parent.stk.star));
X1's own extraction makes them one node, its port, which says nothing of which a
parent should read.

No extraction keeps such a node today. Magic 8.3.703 makes a node of a net's
network where a device's terminal, a contact, a port or a junction of its wiring
needs one, and a label that is no port asks for none: "Only ports are connection
points. Other labels are annotations" (`resis/ResMain.c`, `ResMakeLabelPorts`).
A parent's resistive extraction is of a flattened copy that holds its blocks'
shapes, their pins' among them, and the top cell's pin labels alone
([flat.rs](../../../ledare/toolbox/extraction/flat.rs)). A block's pin can't be
made a port of the copy: it would be a pin of the extracted subcircuit, and
Magic merges a net's ports of one name into one node, which would short the
wiring between the block's pin and the parent's. Magic's black-box extraction,
of subcells that aren't flattened, makes a drivepoint named `instance/pin` of a
subcell's signal and clock ports (`resis/ResRex.c`, `resPortFunc`), but Ledare
extracts flat.

So step 4:

- **Patches Magic to report points without changing its network**: a point and a
  conductor that the extraction's script gives, as it gives
  `extresist modelheads` its resistor cells, with a name of its own, which Magic
  carries through its reduction and reports at its end, in a file of its own, as
  weights on the nodes of the reduced network
  ([A point's weights](#a-points-weights)); neither a pin of the subcircuit nor
  merged with the net's ports. Ledare carries 13 patches of Magic's source,
  seven of which change its resistance extraction
  ([third_party/magic/README.md](../../../third_party/magic/README.md)).

- **Puts a placed block's pin's points where Magic would put the pin's port in
  the parent's extraction**: each shape's lower left corner as it stands in the
  parent's frame, which a mirrored block's turns (the DAC comparator mirrors
  `XP`), at the point nearest it of each tile of its conductor that the shape
  covers in the parent's extraction (`ResAddPortFunc`, with Ledare's
  `extresist_port_in_tile.patch`), at every level. So a pin that its parent
  passes through as its own, as the resistor preamp's supply parent passes
  `ibias`, has its points on the parent's port's and reads that port. A point at
  each tile and not the shape as one node: a shape made one node would take the
  resistance across it out of the parent's network.

- **Leaves Magic's network as it is.** Magic cuts each tile, shares its area and
  reduces the network as it does without the points, and every choice of a net's
  is made of that network: Magic's of where the coupling of a net whose own node
  is gone goes, the subnode of the largest share (`resis/ResPrint.c`,
  `ResPrintExtCaps`); Ledare's move of a portless net's coupling to the node
  that its resistances centre on, where the coupling sits on one node and the
  network is within the size that it centres
  ([coupling_center.rs](../../../ledare/toolbox/extraction/coupling_center.rs));
  and the net's named node, its node of the most capacitance
  ([named.rs](../../../ledare/toolbox/extraction/named.rs)). Magic's `.ext` and
  `.res.ext`, the extracted netlist and the typed result apart from the points'
  record are the same, byte for byte, with the points and without them, and no
  simulation of a parent changes; the points' own report is new.

- **Records each point's weights**, or why it is unbound, in the extraction's
  typed result ([extraction.proto](../../../ledare/circuit/extraction.proto)),
  by the pin's instance path and name, which the probe's walk reads.

- **Holds that by** those outputs with the points and without them, the same
  byte for byte, of every block here that places another; each point's weights
  on every such parent, each at least 0 and summing to 1, on nodes of its pin's
  net that the netlist has; each point's weighted reading at DC against the
  point's voltage in a reference network that the patch writes: Magic's tiles as
  it cuts them, before any change of the network, with each point a node of its
  own and each join of no resistance kept as a join (`extresist simplify off` is
  no such network, as Magic's series check in `ResDoneWithNode` and `ResFixRes`
  still remove nodes under it, the diagram parent's `ibias` breakpoint among
  them). Both networks are solved alike: the nodes of one port of the top cell
  held as one node, as the deck has them once Magic has merged a port's nodes of
  one name (the diagram parent's `vdd` has six before the merge); the same
  currents drawn at each device terminal, where each network has it, which set
  the net's nodes apart, on a net without a port too (one port of an unloaded
  net sets every node alike, which any weights would pass); and one datum held
  at 0 V, a port's node, or on a net without a port a node that the reduction
  keeps. The readings agree within a tolerance that the step states from the
  approximate changes below; and each binding by itself: the supply parent's
  `vdd` stub and its passed-through `ibias`, the diagram parent's `ibias` on a
  junction that the reduction takes out, a pin of two shapes, and the DAC
  comparator's mirrored `XP`. The step reports how many nodes a point's weights
  reach on each parent, which step 5 saves.

#### A point's weights

**A point is read as a weighted mean of the final network's nodes**, each weight
at least 0 and its weights summing to 1, so that its reading lies between its
nodes' voltages. It starts where it lies: on a breakpoint, or on a tile that
Magic cuts no resistor of, a stub of one breakpoint, whose whole area that
breakpoint takes (the SKY130 resistor preamp's `vdd` pin, which its supply
parent leaves unported beyond a via), with all its weight on that node; on a
segment of a cut tile at its share s of the segment's resistance, with 1 − s on
the segment's one end and s on the other. From the first tile that Magic cuts,
every change that its resistance extraction (Magic 8.3.703, with Ledare's
patches and `extresist prune`) and Ledare's own folds make to the network moves
the weights by what it does to the nodes, whichever function makes it:

- a node that the change removes, joining its resistors between its neighbours,
  gives its weight to its distinct neighbours in proportion to its conductances
  to them, all of it to one if it has one: a node between two resistors joined
  in series, `ResSimplifyNet`'s fold of a small resistor in series among them,
  which also moves the node's device terminals to one of its ends; a dead end; a
  node whose two resistors go to one neighbour (Magic's series check,
  `ResSeriesCheck`, which `ResDoneWithNode` runs while the tiles are still being
  cut); and a node of `ResEliminateNodes`' star-mesh;
- a node merged into another, by any of Magic's merges of two nodes
  (`ResMergeNodes`: a join of no resistance, as SKY130's taps make, the fold of
  a small resistor, `ResScrunchNet`, and the merge of a port's nodes of one
  name) or by Ledare's join of a resistor under 1 mΩ
  ([small_resistors.rs](../../../ledare/toolbox/extraction/small_resistors.rs)),
  gives its weight to the node that it is merged into;
- a change that keeps its nodes, a merge in parallel, a delta-to-wye or a
  resistor pruned as negligible, moves none.

**What the reading is.** It is a reconstruction from the network that is
simulated: the voltage that a node at the point would have there if it were put
back carrying no current, neither a device's nor a capacitance's. At DC it is
the point's voltage in the network as Magic cut it wherever the changes are
exact and move no device's terminal: a removal of a node that holds no device's
terminal and a parallel merge are exact; a removal that moves a device's
terminal to a neighbour, whose current then enters there, a merge, a pruned
resistor, and a delta-to-wye, to each of whose arms Magic adds 0.5 mΩ
(`resis/ResMerge.c`, `ResTriangleCheck`), are as close as each change is to the
network that it changes, which the DC check's tolerance states. In a transient
it is as close as Magic's move of a removed node's capacitance to its
neighbours, which the simulated network makes of every node, read or not.

The weights are kept under the final netlist's names, after Ledare's folds and
its choices of names. A point on a net that the extraction doesn't split has all
its weight on the net's node. A point on no conductor of its pin's net is
recorded unbound, with why, and a probe of its pin is refused, naming the pin
and the point.

Two other bindings were considered (the user's decision of 2026-12-12):

- **A node of its own at each point**, kept from the reduction or added on the
  resistor that the reduction made through the point, the first design. Magic's
  reduction takes out the place of most of the points that the pins here have,
  by eliminating the junction that a point is on or merging its resistor in
  parallel or into a wye, which left unbound every point of the resistor preamp
  supply parent's `vdd`, 30 of the 34 of its `vss`, and every point of the
  inputs of the DAC comparator's and of the diagram parent's children: the
  readings of a supply's drop and an input's edge that this is for. A node kept
  by Magic would also change the network, which a comparison of figures would
  then have to hold.
- **A lost point moved to the surviving node nearest it.** It reads off by the
  drop across what the reduction took out, as across the 62 mΩ via pad that the
  supply parent's `vdd` point is carried onto, the size of the drop that such a
  reading is for.

A current into an instance's pin, `i("DUT/X1.out")`, stays refused, as today
([Not proposed](#not-proposed)).

### Whose card a passive's is

An extracted passive is a card, a unit. Which schematic device's it is, the
post-layout check finds today for mismatch
([places.rs](../../../ledare/spec/dut/places/places.rs), `units`), by a key: its
cell, its size, its nets in the flat netlist of the whole block under test, a
capacitor's plates in their order, and a resistor's either way round with its
body. Schematic devices of one key are a pool, whose cards are dealt in the
netlist's order ([parallel_passives.md](parallel_passives.md)), which says
nothing of whose node is whose; a look's meter refuses every passive's terminal
after layout for that. `units` keys the passives of cells that vary alone, those
with mismatch data or an estimate.

Step 5 keys every PDK passive so, and reads a terminal of a device that is its
key's only one in the flat netlist. Two capacitors of two sizes on the same nets
are two keys, and each is read; two of a child's instances on the same nets of
the parent are one, and neither is, the refusal naming the other.

Step 6 gives a pool's devices their own cards by where they are. No cell records
that today: a cell holds a device's turn where its drawing is turned, a
resistor's head's cuts by name and a subcell's count of the capacitors that a
plate can't tell apart ([cell.proto](../../../ledare/layout/cell.proto)), and
the checks find a strip's or a plate's device by its ends' nets
([passive_units.rs](../../../ledare/signoff/passive_units.rs)). So:

- **The drawn cell records each strip's and each plate's device** and where it
  is, which a placement carries into its placer's frame as a finger's place is
  carried.

- **The extraction keeps a point of each passive.** Magic writes the lower left
  corner of every device that it extracts, a resistor's and a capacitor's as a
  transistor's, in its `.ext` file (Magic 8.3.703, `extract/ExtBasic.c`); its
  resistance extraction repeats the line with the terminals' nodes for the
  devices that it gave a terminal another node (`resis/ResPrint.c`), not for
  all. Ledare joins the two files and the netlist for a MIM capacitor already
  ([readers.rs](../../../ledare/toolbox/extraction/readers.rs), `plate_points`):
  the two files' records by cell and corner, then the netlist's cards by cell,
  terminal nodes and size, and the cards and corners that share all of those
  each sorted, by name and by corner, and paired in that order. A resistor needs
  a join of its own, which step 6 writes and holds by a fixture of each PDK's
  resistor classes, as the `.ext` file and the card state a resistor's size in
  different terms, and the `.res.ext` file states none, giving the corner by
  which the `.ext` record is found and the terminals' nodes:

  - Magic's `.ext` record gives its own `l` and `w`, as it measured them;
  - the card gives the PDK's parameters, as GF180MCU's `r_length` and `r_width`
    of `ppolyf_u_1k`, after the arithmetic of the PDK's extraction rule, as
    SKY130's `l = l + 0.16`;
  - a class of a fixed width, SKY130's `poly_high`, which the voltage divider
    draws, gives a length alone in both the `.ext` record and the card, and the
    typed sizes' reader gives its card the class's width
    ([sizes.rs](../../../ledare/toolbox/extraction/sizes.rs)).

  So the join brings a record's size to the card's, by its class's names and
  arithmetic, which the PDK's descriptor is to state, before it compares them,
  and puts a record's terminals in the card's order. A record that joins no card
  is the extraction's error, naming it, so that a join that fails isn't taken
  for a device without a point. A card that no record is left for, as the
  resistance extraction gave its device no other node, has no point.

- **The places give each card its device** by the strip or plate that holds its
  point. A card with no point, or whose point no strip or plate holds, has no
  device by its place: a terminal of its key's pool is refused as before, naming
  the card, and nothing else fails.

With it a look's meter can take a passive's terminal after layout too.

### Vector labels

A vector's label is its identity's path with `/` between its parts. A part is
what it is today, so a net inside a schematic's instances is `v(DUT/X1/M1.d)`
where it is `v(DUT.X1.M1\.d)`, and an extracted block's flat net, one part, is
`v(DUT/XX1.mid)` where it is `v(DUT.XX1\.mid)`. A dot inside a part is no longer
escaped; the separator, the brackets, the parentheses and the backslash are
([label.rs](../../../ledare/sim/names/label.rs)).

It changes the names of the vectors in the plots that the solve programs write
and every reader of them, and the format's version goes up by one. A look's
tables name their columns by the look's own terms, which hold slashes already,
and stay.

### What stays as it is

- **The deck and the extracted netlist.** `XX1.mid`, `v(xdut.xx1.mid)` and the
  nodes of a net's network, `mid.t3`, are ngspice's and Magic's.
- **`ledare.Terminal`**, the role of the terminal at which a simulation breaks a
  loop, and a look's `i`, which already read a terminal as this writes one.
- **`result.v(net, inside=[...])` and a synthetic result's probe keys**, which
  are a list and a tuple of parts already.
- **A manufacturable module's net doesn't begin with `x` or `X` and a number**,
  as the extraction names its devices so (`X1.outn` is refused and `XA.outn`
  taken; [decisions/schematics.md](../../internal/decisions/schematics.md), "A
  manufacturable module's net doesn't begin with a name that the extraction
  gives a device"). The reason is the deck's, which this proposal leaves.
- **Layout statements and intents**, whose paths are slashes already
  (`same_metal(["X1/M1", "X1/M2"])`, `X1/clk`).
- **Ledare's own modules' dotted nets**, which no author writes.
- **A port of the block in an activity's query.** Its stored entry publishes the
  net that a port of the block is on under the port's own path, `DUT/vss` of a
  fixture's `gnd`, and a query's `v` reads it so, of its transient's plots and
  of its capture; a bench's probe and a look's other queries refuse a port, as
  today.
- **A card's name in a look's table of devices**, the deck's own, its parts
  joined by dots, in `card` and, of a device that no schematic device is joined
  to, in `device` ([bias.rs](../../../ledare/spec/look/bias.rs)): it is
  ngspice's name of a card, not a path of the block's.

## Where the code stands

From reading the sources, not from a run. Step 0's census is what the later
steps rest on.

| Surface | Today | Reads or writes it |
| -- | -- | -- |
| A net's form | a letter or `_`, then letters, digits, `_`, `.`, `[`, `]` | [circuit/names.rs](../../../ledare/circuit/names.rs), [schematic/words/names.rs](../../../ledare/schematic/words/names.rs), validation's two copies, the bench's fixture's |
| A net named by a pin | a drawing holds it to the net's alphabetically first pin; a script's `no_connect()` makes one; a script's other nets aren't held | [schematic/geometry/check.rs](../../../ledare/schematic/geometry/check.rs), [schematic/procedural/checks.rs](../../../ledare/schematic/procedural/checks.rs) |
| Sign-off's items | `X1:M3`, `X1:M1/M2` | [signoff/items.rs](../../../ledare/signoff/items.rs) and [exceptions/items.rs](../../../ledare/exceptions/items.rs), with some fifteen more files of `ledare/signoff`, `ledare/layout/finish` and `ledare/view/signoff` that build or split at the colon, and the sweeps' report tables, which carry `X1:M1/M2` |
| A probe's path | `DUT/X1/mid`, its last part a net, dotted or not | [sim/compile/probed.rs](../../../ledare/sim/compile/probed.rs), [sim/names/probe.rs](../../../ledare/sim/names/probe.rs), [spec/runner/lookup.rs](../../../ledare/spec/runner/lookup.rs), [spec/format/check.rs](../../../ledare/spec/format/check.rs), the framework's Python decode and testing helpers |
| A probe's result and its hold | one vector of the analysis's plot; the gate holds each probe and each save to one vector of the deck | [protocol.proto](../../../ledare/spec/measurements/protocol.proto), [spec/runner/stages.rs](../../../ledare/spec/runner/stages.rs), [spec/gate/held.rs](../../../ledare/spec/gate/held.rs) |
| A terminal's path and its fingers | `DUT/X1/M3.g`, a MOSFET's | [sim/compile/terminal.rs](../../../ledare/sim/compile/terminal.rs), [sim/compile/cut.rs](../../../ledare/sim/compile/cut.rs) |
| Whose card a passive's is | by a key, of the cells that vary alone; a pool's dealt in the netlist's order | [spec/dut/places/places.rs](../../../ledare/spec/dut/places/places.rs) |
| A placed block's pin after layout | no node of its own: the resistive extraction's flattened copy holds the blocks' pin shapes and the top cell's pin labels alone, and Magic makes no node at a label that is no port | [toolbox/extraction/flat.rs](../../../ledare/toolbox/extraction/flat.rs), [toolbox/extraction/extract.rs](../../../ledare/toolbox/extraction/extract.rs), [third_party/magic](../../../third_party/magic/README.md) |
| A vector's label | dots, escaped | [sim/names/label.rs](../../../ledare/sim/names/label.rs), its callers, and the plots' readers ([sim/waveforms](../../../ledare/sim/waveforms/read.rs)) |

That an extraction writes every passive as one card a unit, none as cards in
series, is confirmed ([The census](#the-census), "One card a unit").
[looks.md](looks.md) names "a passive written as cards in series" as what would
need a mapping of its ends. Step 5 holds every passive to a card a unit, and
refuses a terminal of one that isn't so.

## The census

Step 0's, of the known places that build or split a name of the forms above, by
a search of the separators and of their writers' callers, and by tests: each
writer of a sign-off item and of a vector's label was made to write the new
spelling, and the tests that read them were run, then the writers put back. The
references' crate is
[circuit/references.rs](../../../ledare/circuit/references.rs)
(`circuit_references`); the probe's two walks, `probed` of
[sim/compile/probed.rs](../../../ledare/sim/compile/probed.rs) and of
[sim/names/probe.rs](../../../ledare/sim/names/probe.rs), and the terminal's,
`walk_with` of
[sim/compile/terminal.rs](../../../ledare/sim/compile/terminal.rs), split their
paths by it, and nothing else does yet. Each later step moves the places below
onto the crate's syntax as it changes them.

**The census is the list known at step 0, not a proof that it is whole.** Each
of steps 1, 2, 3, 5 and 6 begins by rerunning these searches for its own
surface; the tests that pin a spelling, and fail when the step's writer changes,
decide what else the step changes; and the step adds to this census each place
that it finds. A review holds a step to that process. The searches, with `rg`,
over `ledare/`, `blocks/`, `framework_tests/` and `tools/`, in `*.rs`, `*.py`,
`*.mjs`, `*.star` and `*.bzl` files and then in the `*.txtpb` goldens and
exceptions files and the `*.commented.txt` goldens:

- **a slash**: `join("/")`, `"/".join`, `'/'.join`, `format!` of `{…}/{…}`,
  `push('/')`, `split('/')`, `split_once('/')`, `rsplit_once('/')`,
  `.split("/")`, `.split('/')`;
- **a colon**: `format!` of `{…}:{…}`, `push(':')`, `split(':')`,
  `split_once(':')`, `rsplit_once(':')`, `rfind(':')`, `contains(':')`,
  `.partition(":")`, `.partition(':')`, f-strings of `{…}:{…}`;
- **JavaScript**: `includes(":")`, `includes("/")`, `indexOf(":")`,
  `split("/")`, `split(":")`, a regular expression's split, `split(/[:/]/)` and
  its kin, `join("/")`, `join(".")`;
- **a sign-off quantity's words**: `"capacitance between`, `"resistance on`,
  `"coupling placement of`, the words that the symmetry check writes with names
  in them, joined by `join(" and ")`;
- **in data**: `"X…:` items; a `/` inside a quoted item's name, with a rule's
  `: …` after it or without, `(name|group): "[^"]*/[^"]*"`, over the exceptions
  files and every `*.txtpb`; and a group's members joined by `/` outside quotes,
  such as `M1/M2`, in the `*.commented.txt` goldens;
- **a dot or a plus**: `format!` of `{…}.{…}`, `split_once('.')`,
  `rsplit_once('.')`, `.partition(".")`, `join("+")`, `split('+')`;
- **a label**: `format_path`, `escape_component`, `label(` and
  `Identity::voltage` callers, `join(".")` beside a `v(`,
  `replaceAll("/", ".")`; in data, `v(DUT.`;
- **the writers' callers**: `signoff_items::device`, `flat_device`,
  `items.device`, `net_problem`, `nets_problem`, `is_net_name`, `_NET`,
  `Net::new`.

Each hit is read where it stands: the joins of instances' paths, files, Bazel
labels, layers, a view's ids and a cell's own names of its pieces keep their
separators.

### Who builds or splits a name

| Surface | Files, functions | Step |
| -- | -- | -- |
| A net's form | [circuit/names.rs](../../../ledare/circuit/names.rs) `is_net_name`, its callers [circuit/validate.rs](../../../ledare/circuit/validate.rs) `check_netlist` and [sim/compile/vectors.rs](../../../ledare/sim/compile/vectors.rs) `is_node`; validate.py `_NET` (`_check_netlist`); [schematic/words/names.rs](../../../ledare/schematic/words/names.rs) `is_net`, `Net::new` (by `schematic/procedural/words.rs` `net_name`); [spec/measurements/measurement_type.py](../../../ledare/spec/measurements/measurement_type.py) `_NET_NAME`; [toolbox/ngspice/compile/adapt.rs](../../../ledare/toolbox/ngspice/compile/adapt.rs) `is_net_name` (a noise output's); [spec/format/geometry.rs](../../../ledare/spec/format/geometry.rs) `validate_fixture_nets`. Step 1 leaves each as it is: a form of characters, which a net named by a pin meets, and validation's and the simulation's take the dotted nets of Ledare's own modules; the rule of a dotted name is held where the module's pins are on their nets (the next row) | 1 |
| A net named by a pin | the drawing: [schematic/geometry/check.rs](../../../ledare/schematic/geometry/check.rs) `is_pin_form_net_name`, `resolve_statements` (the first pin in alphabetical order), and the reader's names of an unlabelled net, `schematic/format/read.rs` `label_call`, `wire_call`, `schematic/format/declare.rs` `pins`, `schematic/format/print.rs` `pin_ref`; a script: [schematic/words/parts.rs](../../../ledare/schematic/words/parts.rs) `open_pin`, `schematic/procedural/netlist.rs` `connect`, `schematic/procedural/finish.rs` `connections`, [schematic/procedural/checks.rs](../../../ledare/schematic/procedural/checks.rs) `check` (`no_connect()`'s net, `XC.outn`). Step 1 holds both to one rule, [schematic/words/nets.rs](../../../ledare/schematic/words/nets.rs) `dotted_net_problem`, which reads a pin's form by the crate and takes the place of `is_pin_form_net_name`, and the script's writers of a pin's form of a net, `open_pin`, `connect`, `connections` and `check`, write it by the crate's `pin`; a drawing's `"Part.pin"` of a label's `at` or a wire's end, which `label_call`, `wire_call`, `pins` and `pin_ref` read and write, names a pin, not a net, and stays. The drawing's own test, `geometry/check_tests.rs` `enforces_net_name_form_and_pin_named_nets`, took `bus[0].tap` and now holds it refused, as the rule does `a.b.c` | 1 |
| A net asked for by an intent | a script's: [schematic/procedural/checks.rs](../../../ledare/schematic/procedural/checks.rs) `check` (`named`, the intents' nets against `module_nets`); a drawing's: [schematic/format/module.rs](../../../ledare/schematic/format/module.rs) `check_intents` (`named`); each refused "no net of the module" of a pin's form that names another pin on a net, and step 1 says "`sensitive` names `M3.s`, which is on the net `M1.d`; write `M1.d`" (`schematic_words::pin_on_net`, `on_the_net`). The drawing's golden `schematic/format/declare_fixtures_golden.commented.txt` holds it of `intent_names.schi`'s `resistance_critical("M2.d")`. Validation's check of an intent's net, [circuit/validate.rs](../../../ledare/circuit/validate.rs) (`refers to unknown net`), and the mirror parasitics' exclusions, `circuit/electrical.rs`, are the circuit's messages, which stay | 1 |
| The layout's diagnostic of a net that a statement names | [layout/statements/statements.rs](../../../ledare/layout/statements/statements.rs) `net_problem` and `nets_problem`, which serve the layout statements and both front ends: `layout/statements/state.rs` (`problem`, `single_cuts_problem`), `statements.rs` itself (`generated_problem`, `block_width_problem_by`), `layout/rows/checking.rs` `unknown_nets`, the procedural layout's `Inputs::net_problem` (`layout/procedural/host.rs`, called by `routing.rs` and `cells.rs`) and `layout/procedural/matched.rs` `matched_nets`, and the Stick front end's `Facts::net_problem` (`layout/stick/frontend/facts.rs`, called by `resolve.rs`). A statement that names the StrongARM's net `M1.d` by another pin on it, `M3.s` ([strongarm.schi](../../../blocks/strongarm/strongarm.schi), `wire("M1.d", ["M3.s", "M1.d"])`), is told today that the block has no net `M3.s`; step 1 has `net_problem` find a pin's form among the module's devices' terminals and instances' ports (`pin_net`), by the crate's `Leaf::parse`, so that it says "'M3.s' is on the net 'M1.d'; write 'M1.d'", in the quoting of its other words, at every step that calls it. No other check of a layout asks for a net of the schematic by its name: the rest that the searches find (`finish/`'s `relaxed_*.rs`, `stated_metal.rs`, `procedural/stating.rs`) compare a statement's nets, which these checked, with drawn shapes' | 1 |
| A net asked for by an exceptions file's item | the items that name a net: [exceptions/items.rs](../../../ledare/exceptions/items.rs) `net`, `net_and_layer`, `node_problem` (a voltage's node) and `u_item` (a U's nets), and the symmetry test's words, `symmetry_item`; each validates a form alone, with no circuit, as `exceptions_extract` reads no schematic, and an item of a net that no check finds is refused where each check's reading judges what its exceptions file lists, each in its own words, with the check's report and no circuit (of the net's checks: `electromigration/electromigration_reading.rs`, `high_voltage_wells/high_voltage_wells_reading.rs`, `voltages/voltages_words.rs`, `answers_reading.rs` `signoff_problems` of the toolbox checks', `layout_reading.rs` of the symmetry test's). Such an item, of another pin on a net or of a placed block's net by another of its names, is refused there as stale, as an item that no check finds, without the name to write ([A net has one name](#a-net-has-one-name)), and step 1 changes none of these places. No exceptions file here names a net by a pin's form | 1 |
| Sign-off's items, `X1:M3`, `X1/X3:mid`: writers | [signoff/items.rs](../../../ledare/signoff/items.rs) `device`, `flat_device`, and its Python binding (`items_extension.rs` `device`, `items.py`), called by `signoff/symmetry/compare.rs`, `signoff/voltages/devices.rs` (`named`, `local_named`), `signoff/cells/cells.rs`, `signoff/cells/matched.rs` (`item_of` and three more), `signoff/well_bias/well_bias.rs`, `signoff/tap_distance/tap_distance.rs`, `signoff/tap_contacts/tap_contacts.rs`; writers of their own: `signoff/inheritance.rs` `lift_device`, `signoff/cells/cells.rs` (`stated_cut_parts`, `channel_holder`), `signoff/matching/report.rs` `member_name`, `signoff/table/matching.rs` `members_of`. Found by step 2: `signoff/symmetry/compare.rs` `flat_mirror`'s `net_names` and `device_names`, which the quantities' words read too; items.py's own join of a name that isn't a str of UTF-8, and items_test.py, which holds the binding to it | 2 |
| Sign-off's items: readers | [exceptions/items.rs](../../../ledare/exceptions/items.rs) `device_problem`, `node_problem`, `group_problem` and each check's item validator that asks for a colon; `signoff/measure/transform.rs` `inside_of` and `where_of`; `signoff/voltages/voltages_words.rs` `statement`; `signoff/table/symmetry.rs` `flat_forms` (an item to the flat netlist's `XX1.XX3.mid`); `signoff/table/matching.rs` `holder_of`; `signoff/matching/matching_reading.rs`; `signoff/layout_reading.rs` `group_name`; [view/layout/js/focus.mjs](../../../ledare/view/layout/js/focus.mjs), which takes `X1:M3` and `X1/M3` alike; the sign-off view's `describeMissing` ([view/signoff/js/layout.mjs](../../../ledare/view/signoff/js/layout.mjs)), which tells a placed block's device or net by `includes(":")` or `includes("/")` and finds its instance by `split(/[:/]/)`, and its test in `view/signoff/signoff_view_test.mjs` of `X1:M3`. Found by step 2: `signoff/table/matching.rs` `inner_notes`, which finds a group's holder by its path, and `signoff/layout_reading.rs`'s refusals of a placed block's group, which told it by its colon; the layout view's `view/layout/gds_view_test.mjs` and the words of a focus in `focus.mjs` and [writing_a_block.md](../../writing_a_block.md); the tests of a check's report or listing that name its items or groups beyond the packages of [What the tests hold](#what-the-tests-hold): `ledare/layout/check_test.py`, `ledare/layout/generate_test.py`, `ledare/layout/stick/cases/uncontacted_check_test.py`, `framework_tests/private/folded_cascode_cut_test.py` and `signoff_view_blocks_test.rs`, and under `ledare/tests`, `capacitor_units_test/eight_bit_test.py`, `inheritance_test/inheritance_test.py`, `known_failure_test`'s `reports_test.py`, `mismatched_signoff_table_inputs_test.rs` and the sign-off table's line that its `BUILD.bazel` states, `parallel_resistor_drops_test`, `stick_block_test/turned_checks_test.py`, `subcell_test/cut_turned_test.py` and `tiled_array_test/tiled_test.py`; the sign-off view's fixture, `view/signoff/fixture_page.rs`; and the public guides that show an item, [layout.md](../../layout.md), [stick_format.md](../../stick_format.md), [intents.md](../../intents.md) and [writing_a_block.md](../../writing_a_block.md); and, found in its review, the exceptions' `symmetry_item`, which took a parasitic's words by their prefix alone and now reads their nets and terminals by the crate; both views' reading of a placed block's reference, which took any text with a `/` for one and now holds it to the grammar first (`view/common/js/references.mjs` `holderOf`, as the views have no binding of the crate); and `ledare/listing.bzl`'s example of a U's item | 2 |
| A matched group, `X1:M1/M2` | [signoff/matching/matching_rules.rs](../../../ledare/signoff/matching/matching_rules.rs) `group_name`, `normal_name`, and matching_rules.py `group_name`; the schematic's inventory of intents, schematic.py `describe_intents` (`geometric: R1/R2: unit_devices`), and its golden `ledare/tests/schi_test/alike_golden.commented.txt`; [circuit/intents.rs](../../../ledare/circuit/intents.rs) `placed_groups`; [layout/finish/placed_gates.rs](../../../ledare/layout/finish/placed_gates.rs) `record`; [layout/rows/matched.rs](../../../ledare/layout/rows/matched.rs) `record`; and, of a group without a path, members joined by `/` in messages: `circuit/validate.rs` `label`, validate.py's `/`-join. Found by step 2: matching_rules_test.py's names, which hold the crate to matching_rules.py; and the tables' tests' groups of instances, `X1/X2`, which the respelling of a path can't tell from one, now `X1+X2`; and the blocks' READMEs that name a group or an item in code, StrongARM's `M7+MD7` and `M8+MD8`, and fd_ota's pairs, `M1+M2`, `M3+M4`, `M11+M12`, `CCa+CCb` and the rows' pairs; a README's prose, "the input pair M1/M2", is human prose, out of the scope of the rule that the layout's diagnostics' row below states, and stays; and [intents.md](../../intents.md)'s example of `describe_intents`' output, `M1/M2: common_centroid`, which read as an exceptions item that the validator refuses, labelled the inventory's output beside the item's spelling in the first pull request and `M1+M2: common_centroid` in the second, which moves the inventory to `+`. Decided for step 2 (the user's, 2026-12-12): `describe_intents` joins every subject's members by `+`, a symmetric pair's, a dummy switch's and its device's and a list of nets as a matched group's, as `/` means only "inside" (decision 3), `+` joins a set's members (decision 8) and the U's items join their nets so; recorded in decisions/schematics.md, "Schematic intents compose through the schematic's one list of them, `intents`.". Found by step 2's second pull request: validation's messages that `ledare/circuit/circuit_test.py`, `circuit/validate_tests.rs` and `schematic/schematic_test.py` state, the schematic finish's golden `schematic/procedural/finish_golden.commented.txt`, and `schematic/dummy_switch_test.py`'s inventory | 2 |
| The symmetry test's and the drops' groups, `M1/M2` | [signoff/symmetry/groups.rs](../../../ledare/signoff/symmetry/groups.rs) `group_name` and `compare_groups`, which labels each group compared, and mirror_rules.py `group_name`; the sign-off table's validation of a symmetry or drops item, [signoff/table/symmetry.rs](../../../ledare/signoff/table/symmetry.rs) `placed_by_members`, which rebuilds the group's spelling from a place's devices joined by `/` and compares it with the report's group, so that a report written `M1+M2` fails it until it joins by the crate's `group` too; a test of the table's validation holds the new spelling. The words of a card of several devices, `M1+M2.d` ([below](#a-device-that-one-card-may-be)): their writer, [signoff/symmetry/compare.rs](../../../ledare/signoff/symmetry/compare.rs) `terminal`, which writes the resistances' comparisons and the coupling placements' quantities ("coupling placement of n to m at M1+M2.d"); their readers in [signoff/table/symmetry.rs](../../../ledare/signoff/table/symmetry.rs): `words_of`, of the capacitances' and the resistances' words alone, which strips one pin from each side of " and ", splits the devices at `+`, and finds each item's flat form by `flat_forms`; and `coupling_placement_problems`, which checks a coupling placement's places by their structure and its rating, and reads none of its words; and its test in `signoff/table/symmetry_tests.rs`, of a nested pair in parallel, `XX1.XX3.M1a+XX1.XX3.M1b.d`, whose order of devices it holds. The three quantities' writers in `compare.rs` write the flat netlist's names, `XX1.mid`: `compare`'s `capacitance` closure, "capacitance between XX1.mid and vss", whose nets it joins by " and " and whose place names them `X1:mid` (`capacitance_of`), the resistances' "resistance on …" and `coupling_placements`' "coupling placement of …"; the nested place's test in `symmetry_tests.rs` holds the two spellings side by side, which `flat_forms` bridges. Step 2 moves the three writers to the canonical names together, and `flat_forms` then goes. Found by step 2: `compare_groups`' label of each group compared, joined by `/` beside `group_name`; the symmetry calibration's planner's tests, `signoff/measure/symmetry_plan_tests.rs`, which hold its groups' names; and the key's terminal `d/s`, `M1.d/s`, which `compare`'s `describe` writes beside `terminal`; and `signoff/table/symmetry_tests.rs` `the_contract_on_edge_inputs`, whose fixture split a group's members at `/` and so placed one device named `M1+M2`, now split at `+` | 2 |
| Matched groups' and Us' items in authored and test data | the exceptions files whose items hold a `/`, a group's with its rule, `M1/M2: common_centroid`, or a U's, `M7/MD7`, which step 2's validators refuse until they are rewritten: in `blocks/`, `cdac`, `current_dac`, `current_mirror`, `double_tail` (`M1/M2: common_centroid` and 18 more), `fd_ota` (both files), `folded_cascode`, `mirror_bank`, `ota` (both files), `preamp`, `resistor_preamp`, `strongarm` and `voltage_divider` (`R0/R1/R2/R3: current_direction`); `framework_tests/private`'s `current_dac_bits_exceptions.txtpb` and `folded_cascode_cut_exceptions.txtpb`; and under `ledare/`, `exceptions/exceptions_test_fixture.txtpb`, `tests/capacitor_units_test` (eight files), `tests/inheritance_test/negative_exceptions.txtpb`, `tests/known_failure_test` (four files), `tests/pdk_packages_test/shared_ok_exceptions.txtpb`, `tests/stick_block_test` (two files), `tests/subcell_test/cut_exceptions.txtpb` and `tests/tiled_array_test/tiled_exceptions.txtpb`. Goldens and test data that hold a group so: `signoff/matching/testdata/sized_*.txtpb` and the placed blocks' four, `placed_tested_foreign.txtpb`, `placed_tested_both_foreign.txtpb`, `placed_told_nothing.txtpb` and `placed_untested_foreign.txtpb` (`X1:MA/MB`), `layout/routing/lowering/testdata/rows.txtpb` (`group: "XC:M1/M2"`), the sweeps' `in_process_testdata/columns/19` to `25_test_symmetry_counts_rules_compared.txtpb` and `tables/08`, `09` and `18`, and the `*.commented.txt` goldens in the layout diagnostics' row. Found by step 2: `blocks/buffer/buffer_exceptions.txtpb` (`X1:MN: V_DS`), the comments of `blocks/inverter/inverter_exceptions.txtpb` and `blocks/buffer/inverter_x3_exceptions.txtpb`, and `ledare/tests/inheritance_test/exceptions.txtpb` | 2 |
| The U-shaped diffusion's items, `M7/MD7`, `vss` | the devices on a U's floor, or its diffusion's nets, joined by `/` in order of their names: the finding's writer, [signoff/u_shaped_diffusion/u_shaped_diffusion.rs](../../../ledare/signoff/u_shaped_diffusion/u_shaped_diffusion.rs) `findings_of`; the exceptions' validator, [exceptions/items.rs](../../../ledare/exceptions/items.rs) `u_item`; the table's, [signoff/table/signoff.rs](../../../ledare/signoff/table/signoff.rs) `finding_place_problem` (its `u_shaped_diffusion` arm and `members_in_order`); the golden `signoff/u_shaped_diffusion/testdata/u_shaped_diffusion_reports_golden.txtpb`; and [blocks/strongarm](../../../blocks/strongarm/strongarm_exceptions.txtpb)'s gf180mcuD items `M7/MD7` and `M8/MD8` (`ledare/tests/thick_oxide_test`'s items name one device each). A set's members are joined by `+` ([Decided](#decided), 3 and 8), `M7+MD7`, nets alike; the writer, both validators, the golden and the exceptions files move together, and the check keeps no spelling of its own. A U holds the block's own shapes alone, as a placed block's are its own layout's (the check's module doc), so no U's devices span placed blocks, and the group's form, `X1/M1+M2`, writes every item | 2 |
| The layout's diagnostics of a matched group, `M1/M2` | Step 2's rule for a pair or a group in words, as the review of its second pull request settled it. Its scope is the text that Ledare writes (messages, records, reports, labels), the text that Ledare reads (items, statements, references, arguments), the tests and fixtures that model either (fixture inputs, expectations, assertion labels), and a name in code font in the docs, which a reader would copy. Within it, the former joins, `/` and `:`, go wherever they name a pair or a group of devices, nets or instances, as they read as paths now; a pair or a group given as an item-like label, the `name:` prefix of a finding or a refusal, or a name that a reader would copy into an exceptions file or a statement, joins its members by `+`; and a comma list within a sentence, or an echo of what an author wrote (an authored call's arguments, an exclusion's list), may stay as it is. Human prose is out of its scope unless it is a name in code font: a README's sentences, a decision's text, an exceptions item's `why`, comments and docstrings; so a README's "the input pair M1/M2", the prose of decisions/routing.md and the reasons of `blocks/fd_ota`'s exceptions files stay. Places: the Stick front end, [layout/stick/frontend/checks.rs](../../../ledare/layout/stick/frontend/checks.rs) `group`; the layout model, [layout/model/cuts.rs](../../../ledare/layout/model/cuts.rs) `part_refused`; the procedural centroids, `layout/procedural/centroids.rs` `partial`; the Stick expansion, `layout/stick/expansion/symmetry.rs` `check_partial`; the finishing, `layout/draw/finishing_techniques.rs` `unstated_partials`; `layout/statements/statements.rs` `block_same_metal_problem`, `matched_statement_problem`; `layout/rows/centroids.rs` `uncentred` (whose members the Stick expansion's `layout/stick/expansion/symmetry.rs` writes, "MA/MB stand in rows …", golden `layout/stick/expansion/fixtures_golden.commented.txt`); the lowering's `layout/routing/lowering/passes/keep_off.rs` `own_intent_groups` ("no unrelated conductors over M1/M2"); their goldens, `layout/stick/frontend/check_fixtures_golden.commented.txt` and `layout/procedural/fixtures_golden.commented.txt`, and the messages that their tests state. Found by step 2's second pull request: the tests that state those messages, `layout/rows/centroids_tests.rs`, `layout/procedural/centroids_tests.rs` and `feet_tests.rs`, `layout/routing/lowering/passes/keep_off_coverage_tests.rs`, `keep_off_tests.rs` and `keep_off_placed_tests.rs`, `layout/stick/expansion/expand_tests.rs`, `layout/draw/draw_stated_techniques_test.rs`, `draw_placed_gates_test.rs` and `draw_subcell_gates_test.rs`, `layout/draw/lowering_cases/matched_gates_tests.rs`, `layout/model/cuts_tests.rs`, `layout/procedural/plan_tests.rs`, the statements' and the rows' record's tests, `framework_tests/private/mirror_bank_stick_test.py`, `ledare/tests/tiled_array_test/guard_test.py` and `ledare/tests/script_layout_test/subcells_test.py`; and the double tail's size variants' goldens, `framework_tests/private/golden/double_tail_size_variants_golden.txtpb` and `double_tail_procedural_size_variants_golden.txtpb`, whose refusals name a group's keep-off; and, found in its review, the statements' `no_matched_enclosures` refusal in `layout/statements/state.rs`, which named the group by its members joined by ", ", with its tests in `state_tests.rs` and `layout/draw/draw_layout_rules_test.rs`; the lowering request's round-trip fixture, `layout/draw/lowering_request_tests.rs`, which wrote a record's group by the former spelling; the comments that describe a group's spelling, placed.proto's `MatchedGroup.group`, `layout/rows/centroids.rs` `Uncentred` and `circuit/match_properties.rs` `Named.word`; and `circuit/names_tests.rs`' items in natural order; and, found in its second review, the routing inspection's names of a net and its counterpart, `layout/routing/inspection.py` (`inspect`'s error of a net without geometry, `describe`'s heading and its comparisons' lines), `a/b`, which read as a path, now `a+b`, and a net that is its own counterpart by its one name, which `inspection_test.py` holds and [lowering.md](../../lowering.md) states; and `layout/draw/lowering_cases/expansion_cases.rs`' label of a mirrored pair; and, found in its third review, the messages that named a pair by a parenthesized comma or a `/`: `MatchedNets`' refusal of a pair that no intent covers, `layout/routing/assistance.py`, and the procedural layouts' `matched_nets`, `layout/procedural/matched.rs`, `ina, inb:`, now `ina+inb:`, as [lowering.md](../../lowering.md) states, with their tests in `matched_tests.rs`; the rows' advice to declare the pairs that they mirror, `layout/rows/inputs.rs` `named`, `(M1, M2)`, and the circuit's, `circuit/symmetry.rs` and symmetry.py, "the mirrored pairs (M1, M2)", now `M1+M2` with a comma between pairs, and the tests that state them, `layout/rows/inputs_tests.rs`, `placing_tests.rs`, `layout/procedural/feet_tests.rs`, `layout/draw/draw_passive_rows_test.rs`, `layout/pairs_test.py`, `circuit/symmetry_tests.rs` and `schematic/schematic_test.py`; and the tests' labels of a pair, `M1/M2` and `M3/M4` in `inputs_tests.rs`, `bn/bp` and `C1/C2` in `ledare/tests/capacitor_units_test`'s `pair_symmetry_test.py` and `imaged_symmetry_test.py`, and the docstrings of `ledare/tests/frame_fill_test/refusals_test.py`'s schematics; and, found in its fourth review, the listing's tests, `ledare/listing_tests.rs`, whose fixtures held a symmetry's and a matching's valid items in the former spelling, `M1/M2: end_dummies`, now `M1+M2`; the tests' labels of a pair, `inp/inn` in `layout/draw/lowering_cases/expansion_e4.rs` and `{m0}/{m1}` in `signoff/matching/wiring_tests.rs`; and the docstrings of `ledare/tests/frame_fill_test`'s `equivalent_diffusion.schi.star`, `aligned_subcells.schi.star`, `complementary_pairs.schi.star` and `self_image_cap.schi.star`. Kept under the rule: the capacitance exclusion's error, `capacitance exclusion 'ref', 'sink' is its own mirror image` (`circuit/electrical.rs`, electrical.py), a list within a sentence; the fill exclusion's refusal of `'X0', 'X2'` (`layout/rows/native.rs`), a list within a sentence, and the procedural and Stick summaries' `XP, XN` (`layout/procedural/describe.rs`, `layout/stick/expansion/expanded_text.rs`), which echo an authored exclusion; the authored calls that the procedural words print back, `about = (inp, inn)`; and the inheritance's `` takes `…` (X1, X2) `` (`signoff/judge/drc.rs`), which lists a cell's placements; and, found in its fifth review, the argument file's test, `ledare/arguments_test.args` and `arguments_test.py`, whose `--known` arguments held the groups `M1/M2` and `M3/M4`, now `M1+M2` and `M3+M4`; and, out of the rule's scope but changed with the frame fill fixtures' docstrings to close the set, the comments of the OTA in `schematic/geometry/circuits_tests.rs`, `M3+M4:` and `M1+M2:`, and the docstrings of `ledare/tests/resistor_images_test`'s `half_turn.schi.star` and `half_turn_odd_width.schi.star` and of `ledare/tests/parallel_resistor_drops_test/parallel_resistor_drops.schi.star`; the docstring of a fixture in `layout/rows_check_test.py`, "L2/R2 share gate net g2", is prose and stays; and, found in its sixth review, the layout view's labels of a track's differential pair of nets and of a lane's nets, `view/layout/logical/tracks.rs`, now joined by `+` through the crate, and the test sources' messages and labels that the sweep below the table records; and, found in its seventh review, the layout view's label of a lane whose two segments' names give its nets, which joined them by `/` | 2 |
| The toolbox's checks' items | the checks under `ledare/toolbox/signoff`, each writing a device or a net of a placed block through `signoff_items::device` (`X1:M3`), and a placed block's own item for inheritance through it again of the path below the block's instance: `hot_carriers/hot_carriers.rs` (`mosfets`, the item; `device_findings`, the `instance` and `local_device`, and the aging-critical words `"{item}: {name}"`; `enter`, the items of `AgingCritical` statements), `diode_bias/diode_bias.rs` `findings`, `voltages/voltages.rs` (`findings`, `forward_biased`, and `item`, which writes `"{name}: {quantity}"`, of which step 2 changes the circuit's reference `{name}` alone; its `junction_key`, `"{class}: {polarity}"`, `core: nmos`, keys the PDK's figures and overrides, as `pdks/sky130A/BUILD.bazel` names them, and is no reference and stays), `mos_capacitors/mos_capacitors.rs` `measured_capacitors` (the device and its local name), `resistor_currents/resistor_currents.rs` (`finding`, `state_findings`, `transient_findings`), `device_sizes/device_sizes.rs` `devices`; their goldens, each `ledare/toolbox/signoff/<check>/testdata/*_reports_golden.txtpb`, their fixture programs `*_fixtures.py` and their tests' expected items (`hot_carriers_tests.rs`'s `X1:M1`). [blocks/buffer](../../../blocks/buffer/buffer_exceptions.txtpb) waives the hot carriers' `X1:MN: V_DS`. `high_voltage_wells/high_voltage_wells.rs` (`net`, `on_nets`) takes its nets' names from the layout's cell tree, `X1/mid` already (`layout/model/cell_tree_nets.rs`). Found by step 2: the sign-off program's binary report fixtures, `toolbox/signoff/program/testdata/<pdk>/antenna.report.binpb`, which program_test.py holds to the program's bytes | 2 |
| The speed-critical fanout's finding | [toolbox/signoff/speed_critical_fanout/speed_critical_fanout.rs](../../../ledare/toolbox/signoff/speed_critical_fanout/speed_critical_fanout.rs) `measured_nets` and `gates`, field by field: `item`, the declaring path and the net joined by `/`, `X1/X3/clk`, the new spelling already; `local_item`, the same below the holder's instance; `net`, the net by the outermost module that has it, through `signoff_items::device`, `X1:clk`; `devices` and `local_devices`, the driven gates through `signoff_items::device`, `X1/X2:M1`. One finding holds both spellings today, which step 2 makes one; its golden `testdata/speed_critical_fanout_reports_golden.txtpb`, its fixtures `speed_critical_fanout_fixtures.py` and the expected names of `speed_critical_fanout_tests.rs`. Step 2 writes `item` and `local_item` by `signoff_items::device` too | 2 |
| A probe's path: walks | `probed` of [sim/compile/probed.rs](../../../ledare/sim/compile/probed.rs) (re-exported by `spec/runner/lookup.rs` and `toolbox/ngspice/compile/lib.rs`) and of [sim/names/probe.rs](../../../ledare/sim/names/probe.rs), on the crate; [spec/look/look.rs](../../../ledare/spec/look/look.rs), which walks a look's saves by `sim_names::probed` | 0 |
| A probe's path: readers of its form | [spec/format/check.rs](../../../ledare/spec/format/check.rs) `role` (`Binds::Probe`: the element and a rest, unsplit), [spec/format/look_check.rs](../../../ledare/spec/format/look_check.rs) `query` (a term's element and path; a current's terminal told by a dot in the last part); measurement_type.py `ProbedNet.name` (a path inside the instance, `/`-joined); `spec/look/bias.rs` `captured` (a term split at `/`); `sim/capture.rs` `nested_of` (a card to `X1/MN`); `view/spec/op.rs` `net_key`; the bench view's scripts that read a probe's path: `view/spec/js/selectors.mjs` `binds`, `view/spec/js/tab_schematic.template.mjs` `readNets`, the parser that `blockNotes` uses, `view/spec/js/embedded.mjs`, and `view/spec/js/tab_curve.mjs` `roleVectors`; and `tab_schematic.template.mjs` `insideNotes`, which reads no probe's path but renders the nested nets' values, a path that the same test covers. The census lists them and doesn't describe what each does with a nested probe, as `framework_tests/private/child_forms/buffer_parent.bench`'s `DUT/XBUF/mid` is. Step 5 reads them, holds by a test of that nested probe what each does today (`roleVectors` by a fixture of saved curves with the same probe, as `buffer_parent.bench`'s operating points make none), and keeps it for a terminal's and a pin's probe, the net that the terminal or the pin is on given by the view's data, as a terminal joined by dots, `XM1.d`, would name a net that isn't there; and `roleVectors`, which derives one label of a probe, needs the reading's binding, or a vector of its own, to name the vectors that a weighted reading reads; sign-off's planners, `signoff/measure/transform.rs` `current_probes` (writes `DUT/X1/mid`) | 5, which turns on a pin's form in a probe and a look's `v` |
| A terminal's path | `walk_with` of [sim/compile/terminal.rs](../../../ledare/sim/compile/terminal.rs), on the crate (a break, `terminal_with`; a meter, `metered_with`; their callers `spec/runner/plan.rs`, `toolbox/ngspice/compile/adapt.rs`, `toolbox/ngspice/compile/meters.rs`); spec/look/look.rs `terminal`, a look's own walk, which splits the pin at the leaf's last dot where `walk_with` splits at the first (the same for every name of the circuit's, as neither part holds a dot); measurement_type.py `Fixture.terminal` (`partition(".")`); spec/format/check.rs `role` (`Binds::Terminal`); `signoff/measure/transform.rs` `metered_paths`, which writes an activity's terminal paths, `DUT/X1/M1.d`, and from step 5 each terminal's but a body's and each instance's pin's reading too, `DUT/X1.out` by the crate's `pin` and `join` (`instance_pins`), which `toolbox/signoff/pools/em_plan.rs` publishes (entries.proto's `Path.reading`). Found in step 2's review: the crate's identifier and a pin's names take one final `\n`, as `circuit_names::is_name` reads validate.py's `$`, where the views' `view/common/js/references.mjs` refuses it; step 5 leaves it so, waived when step 5 was planned: the crate follows validate.py's rule of a net's name, `references.mjs` is the stricter, and no authored reference ends in a newline, so none is read otherwise, where tightening the crate would draw and lower every block again. Step 5 adds the reading's walk, [sim/compile/reading.rs](../../../ledare/sim/compile/reading.rs) `reading_with`, which splits a path at its last slash and its leaf at its first dot by the crate, of a device's terminal or an instance's pin, and joins a node's path by the crate's `join` (`Node::path`); `sim/compile/cut.rs` `reading_fingers`; and the compile program's `toolbox/ngspice/compile/readings.rs`, `adapt.rs` (`simulation_of`, `ExtractedFixture::records`), `deck.rs` `compile_simulation`, `batch.rs` and `bindings.rs` `build_bindings`, which carry and bind `Simulation.readings` (compile.proto) and `Bindings.readings` (index.proto); the views' words, `view/spec/fill.rs` `reading_net` (`Role.on`, of the reading's walk) and `html.rs`, `view/spec/curves.rs` `reads_of`, `read_of`, `reading_key`, `curves_of` (`AnalysisCurve.readings`, `ReadingCurve.series`) and `call_embedded_size` and `results_html.rs` (`analysis.r`), and the readers that take them, `selectors.mjs` `binds`, `tab_schematic.template.mjs` `readNets` and `tab_curve.mjs` `roleVectors`, `vectorName`, `bindingIn` and `curveWords`, each held first by a test of the nested probe `DUT/XBUF/mid` (`selectors_test`, `tab_schematic_test`, `embedded_test`, and `tab_curve_labels.rs`'s probes), and `embedded.mjs`, `insideNotes` and `op.rs` `net_key` unchanged; and the reading's result, protocol.proto's `ProbedResult.terms` (`WeightedSeries`), `FixtureView.Probe.reading` and `CompileCall.readings`, which `spec/runner/stages.rs` (`Labels::readings`, `Labels::reading`, `decode_analysis`, which splits a reading's path into its instances and its leaf by the crate) and `spec/runner/rounds.rs` `reading` write and carry, `spec/gate/held.rs` `meant_bindings` holds, and measurement_type.py (`Result._weighted`, `Fixture.readings`), protocol.py (`simulation_proto`, `planned_proto`), program.py `_simulations` and testing.py `analysis_result` (`readings`) read and write; the framework's `spec/measurements/framework/decode_extension.rs` `named_vectors`, which holds a reading's nodes' vectors in memory for a type that reads in process; and the gate's resolver, `spec/gate/resolve.rs` `Deck::node_vector`, which names a node that a look's meter carries up by the deck's own connections, of a probe, a look's save and a reading alike, and `Deck::terminal_vector`, which names a metered terminal's occurrence by the node that the deck's own card joins at the terminal (`spec/gate/held.rs` `terminal_card`); which of a look's paths of a pin's form a terminal or a pin is, of the block's schematic, `sim_compile_reading::PinsInside::names` (reading.rs), which `spec/look/look.rs` `pins_of` and `spec/runner/main.rs`'s `lowered_look` give the format's `check_look_with` (look_check.rs, of the form alone, `pin_form`, where no schematic is), and `spec/look/round.rs` `held`, `terms.rs` `labels` and `bias.rs` read; `spec/look/look.rs` `activities_walked`, the check's walk of an activity's paths in its tables; `spec/look/look.rs` `nested_spellings` and `capture_hint`, by which the capture's reader (`bias.rs`) refuses an extracted block's flat node of a query of the bias point that no binding of its name reads, `DUT/XX1.mid`, naming its nested path, `DUT/X1/mid`, where that is a net that the capture holds and the schematic names no terminal or pin by; and `spec/runner/lookup.rs` `fixture_view_of`, a view's diode's side of the PDK's classes, which the framework's Python `fixture_view` (`decode_extension.rs`, decode.py) gives the PDK that it is given | 5 |
| Places and cards | a finger's device, already a path, `X1/M1`: [spec/dut/places/places.rs](../../../ledare/spec/dut/places/places.rs) `finger_name`, `units` (the passives' key, by flat nets of `circuit/net_names.rs`), `toolbox/ngspice/compile/netlister.rs` (`place.device.rsplit_once('/')`), `sim/compile/cut.rs`; a card's name, the deck's own, `spec/look/bias.rs`. Step 5 adds: places.rs `pools`, every PDK resistor's, capacitor's and diode's key, with its devices' paths and its cards, and `junctions_of` and `placed_pins_proto`; `spec/dut/extracted.rs` `of_extraction` and `spec/dut/block_under_test.rs`, which carry them into the fixture's annotations (compile.proto's `Annotated.pools` and `Annotated.pins`, `Pool`, `PlacedPin`); [toolbox/extraction/readers.rs](../../../ledare/toolbox/extraction/readers.rs) `diode_junctions`, a diode's area and perimeter of Magic's `.ext` record of its device, paired with its card by what Magic prints of the record, which [third_party/magic/ext2spice.rs](../../../third_party/magic/ext2spice.rs), a Rust port of Magic's code, computes, and which `sizes.rs` `junctioned` writes in the typed result (extraction.proto's `Device.junction`); and the fixture's test of them on each PDK, `tests/passives_fixture/pools_test.py`. No shipped fixture places a block in a placed block, leaves a placed block's pin open or has a pin's point that the extraction doesn't bind, so a reading of such a pin is held by `sim/compile/reading_tests.rs` alone (`a_pin_at_two_levels_and_one_left_open_read_their_nets_and_their_points`, `an_instances_pin_reads_the_mean_of_its_points_weighted_nodes`); the resistor preamp's supply parent's `vdd`, of two shapes, and its `ibias` are read as the compile program binds them and held to step 4's weights in `blocks/resistor_preamp/resistor_preamp_layout_test.py` (`_bound`), and two_rc's pins in `tests/passives_fixture/readings_test.rs`. Step 6 adds: a placed block's strip's or plate's device, `X1/R1`, which [layout/model/placed_passives.rs](../../../ledare/layout/model/placed_passives.rs) `passives` writes by the crate's `join` of the block's path and the device that its cell records; places.rs `place_cards`, which gives a passive pool's card the device of the strip or plate that holds its point (compile.proto's `Pool.placed`), comparing that path with the pool's devices' paths as `pools` writes them; and its readers, `sim/compile/reading.rs` `pool_cards` and `passive_pins`, which take a device's cards by its path, and `toolbox/ngspice/compile/meters.rs` `passive`, a meter of a passive's terminal after layout | 5 and 6; the cards' names stay |
| A vector's label | [sim/names/label.rs](../../../ledare/sim/names/label.rs) `escape_component`, `format_path`, `label`; its callers `sim/names/identity.rs`, `sim/waveforms/write.rs` and `writer_extension.rs` (the Python writer), `sim/waveforms/read.rs` `columns`, `sim/capture.rs`, `spec/runner/stages.rs`, `spec/gate/held.rs` `held_plot`, `toolbox/ngspice/convert/plots.rs`, `toolbox/ngspice/compile/deck_tables.rs`, `view/spec/op.rs`; testing.py `_voltage_key`; [signoff/measure/extract.rs](../../../ledare/signoff/measure/extract.rs) `unbound_voltage`, which names a missing vector by joining its path with a literal dot and takes the label's writer instead; [view/spec/js/tab_curve.mjs](../../../ledare/view/spec/js/tab_curve.mjs) `spelledOf` and `roleVectors`, which rebuild a probe's label by replacing its `/` with `.`. Found by step 3's searches and tests: the plot format's version, `sim/waveforms/write.rs` `VERSION`, its refusal of a former one in `read_tests.rs` and the bytes that `pinned_bytes_test` holds (`testdata/ac.arrow`, `testdata/transient.arrow`); extract.rs's `Analysis::i` and its position's `i`, which name a missing source's current as `i({source})` by hand and take the label's writer too; the readers' test helpers that split a label: `signoff/measure/testing.rs` `names_of`, which splits a probe's label at `.` into its path, and `signoff/measure/symmetry_plan_tests.rs`'s plot fixture, which wrote a label by a dot join; and an independent writer of labels in a test, `toolbox/ngspice/session_deck/session_deck_test.py` `_label` and `_escaped`; the labels that tests hold, in `sim/names/tests.rs`, `sim/capture_tests.rs`, `sim/waveforms/writer_extension_test.py` and `pinned_bytes_test.rs`, `spec/look/tables_tests.rs`, `spec/runner/stages_tests.rs`, `spec/measurements/testing/testing_test.py`, `view/spec/op_tests.rs`, `toolbox/ngspice/convert/tests.rs`, `toolbox/ngspice/compile/batch_tests.rs` and `acceptance_e2e_test.rs`, and `signoff/measure/extract_tests.rs` (a kept device's two channel currents' words, `METERED6/m0[channel_current]`); `tab_curve_test.mjs`'s labels, now of the writer's (`view/spec/tab_curve_labels.rs`); the label's spelling in [measurement_types.md](../../measurement_types.md) and in the decisions' `netlists_and_simulation.md` and `specs.md` (a look's column named by a label, rejected) | 3 |

A last search for a `/` join, `join("/")`, `format!("{}/{}")` and their kin,
under `ledare/layout`, `ledare/signoff`, `ledare/exceptions`, `ledare/view` and
`ledare/sweep`, found no other group or item: the rest join instances' paths,
which keep `/`, or are files, Bazel labels, layers, a view's ids, a cell's own
names of its pieces (`run/contact.via`). The layout view's label of a track's
differential pair of nets and of a lane of several nets
(`view/layout/logical/tracks.rs`), which this search took for display text that
names no reference, is a label that Ledare writes, and joins its nets by `+`
since the sixth review of step 2's second pull request. Since its seventh, so
does the label of a lane whose two segments' names give its nets (`outp_feed`
and `outn_feed`, `outp+outn`), as the tests of `tracks.rs` hold; a lane whose
segments' names give no nets keeps their names, shortened for the heading
(`fb_`, `out_`), joined by `/`, as no reader would copy them. The colons beyond
those above are Bazel labels, file positions and keys of the views' own.

That sixth review swept the test sources under `ledare/layout`, `ledare/view`,
`ledare/circuit`, `ledare/schematic`, `ledare/signoff` and `ledare/tests` for an
assertion's or a panic's message, or a test's label, that joins a pair or a
group by `/`, with these searches:

- `rg -n '"\{\}/\{\}'` over `*.{rs,py,mjs}`;
- `rg -n '\{[^{}\s"]*\}/\{[^{}\s"]*\}|\$\{[^{}]*\}/\$\{[^{}]*\}'` over
  `*.{rs,py,mjs,star}`;
- `rg -n -U --multiline-dotall '(assert(_eq|_ne)?!|panic!|\.expect\(|unwrap_or_else)\((?:[^;]{0,400}?)format!\("[^"]*\}/\{'`
  over `*.rs`;
- `rg -n '(self\.assert\w*\(|msg=|subTest\().*\}/\{'` over `*.py`;
- the spaced separator `/`: every string literal that holds it, in the test
  sources and the rest, and every `join(" / ")` (from the seventh review);
- and a scan of every string literal within an assertion's, a panic's, an
  `expect`'s or a label's span (Rust's `assert*!`, `panic!`, `unreachable!`,
  `.expect(`, `.unwrap_or_else(` and `let …label… = format!(`; Python's
  `self.assert*(`, `self.fail(`, `subTest(`, `raise …Error(`, `msg=` and
  `assert`; JavaScript's `assert*(`, `test(` and `throw new …Error(`) for a
  token `a/b`, each reviewed by hand, over the test sources and then the rest.

It changed `layout/draw/lowering_cases/expansion_cases.rs` (`XS+XU`),
`expansion_e4.rs` (the joins' `{a}+{b}` and `{column}+{row}`),
`most_gap_joins.rs` (`{a}+{b}`), `layout/stick/frontend/tests.rs` (`on_c+op_c`
and `op_c+on_c`) and `layout/routing/lowering/rules/spacings_tests.rs`
(`a+b on m2`). What it kept joins an instance's path, a net and its layer, a
file, a GDS layer and its datatype, a ratio or a unit (`n/d`, `W/L`, `V/V`), a
spec's test and measure, a parameter's values (a tap's `down` and `up`, widths),
a cell's own names of its pieces, which the expansion writes
(`t.g/upper.g.gate.1.via`, `strap.x/g`), or the symmetry key's internal labels
of its terminals (`d/s`), or is prose (`top/bottom`, `Link A1/B`). The spaced
separator found the layout view's heading of a lane, above, and otherwise the
rows' pictures, whose `/` marks a break in a row (`M1 / M2`), arithmetic and
ratios (`{n} / {d}`, `value / limit`), CSS's aspect ratios, a spec's titles
(`response / gain`) and prose.

Step 5's rerun of the searches, of a dot's splits and of the callers of the
probe's and the terminal's walks and roles (`probed(`, `probed_with`,
`walk_with`, `terminal_with`, `metered_with`, `Binds::Probe`, `.probe(`,
`ProbedNet`), found beyond the rows above: the format's description of the role,
[spec/format/roles.rs](../../../ledare/spec/format/roles.rs) (`Binds::Probe`,
`ledare.Probe`); the framework's decode, `spec/measurements/framework/decode.py`
and `decode_extension.rs`, whose fixture view resolves a role's probes by the
runner's walk; the library's types that read a probe, `operating_point.py`,
`input_recovery.py`, `comparator.py` and `comparator_cycles.py`, each by
`Fixture.probe` and `Result.v` and with the role's path whole among its
simulation's probes, which read a terminal and a pin with no change of theirs;
the compile program's save and binding of a probe,
`toolbox/ngspice/compile/deck.rs` and `bindings.rs`; and the bench view's word
of a role, `view/spec/fill.rs`. The other splits at a dot are of numbers, files,
Bazel labels, a geometry fixture's pin reference (`spec/format/read.rs`
`pin_ref`), the layout view's own names, and the deck's and Magic's. Its last
pull request, which reads a pin's form as a terminal or a pin, adds: the
runner's [spec/runner/lookup.rs](../../../ledare/spec/runner/lookup.rs)
(`reads_pin`, `reading_probe`, `records`, `LookupCache::resolve_reading`) and
`plan.rs` (`call`, a probe of a pin's form a reading, a look's of one read or
saved by `names_pin`); `sim/compile/reading.rs` `names_pin` and `diode_side`,
which `toolbox/ngspice/compile/readings.rs` `side` reads; the lowering's
`spec/runner/lowered.rs` (`read`, `Lowered::readings`), `plan::Own::readings`
and `main.rs`; the look's `spec/look/look.rs` `walked`, `terms.rs` (`Term::pin`,
`Labelled::Weighted`), `tables.rs` (`weighted`, `probes`), `round.rs` (the first
round's hold and listing), `activities.rs` (`published`, `unpublished`) and
`bias.rs` (`captured`); and the format's `spec/format/look_check.rs`, a pin's
form of a query of the bias point, and `check.rs` and `roles.rs`, the probe's
words; and the one probe of a pin's form that the repository wrote, the
StrongARM's `strongarm_history_test.py`, whose `precharged` probes of `DUT/M1.d`
and `DUT/M10.d` read those drains, the nets that they name, and after layout
each drain's fingers' mean, its fixture carrying the fingers' places from the
layout's cells.

One form is the design's to settle ([below](#a-device-that-one-card-may-be)):
the symmetry test already writes `+` in a name, with another meaning.

### A device that one card may be

The symmetry test's comparison of resistances names a terminal by the devices
that one extracted card may be, joined by `+`, and the terminal after a dot:
"resistance on n1 between M1+M2.d and the pin"
([signoff/symmetry/compare.rs](../../../ledare/signoff/symmetry/compare.rs),
`extracted_cards` and `terminal`; `compare_tests.rs` holds `M1+M2`). Those are
the schematic devices of one key, in parallel, that `net_names::matched` can't
tell apart, so the card is one of them, not their group; the words are in the
report's findings' quantities, which no exceptions file names, and no golden
holds one. With `+` joining a group's members, `M1+M2.d` reads as the group's
terminal, which the grammar refuses (a member of a group is a device's name). So
step 2 writes it as words, each device's terminal in the grammar's form:
"resistance on n1 between M1.d or M2.d and the pin".

Step 2 changes the writer, its readers and their tests together: `terminal` for
the resistances' comparisons and the coupling placements' quantities; `words_of`
in [signoff/table/symmetry.rs](../../../ledare/signoff/table/symmetry.rs), the
reader of the resistances' and the capacitances' words, and its test of a nested
pair; and the coupling placements' expected words in the tests, which
`coupling_placement_problems` doesn't read, so that its check of the places
stays as it is. The writer names each member by its path in the schematic, which
the walk that gives the card's members has
(`net_names::walk_schematic_with_paths`), not by rewriting the flat netlist's
name: `XX1.XX3.M1a` is `X1/X3/M1a`, so the nested pair is "X1/X3/M1a.d or
X1/X3/M1b.d", written by the crate's `join` and `pin`, and the reader splits at
" or " and reads each by the crate. Each member takes its own pin's label, which
`Terminal.members` gives it, as members in parallel may meet one extracted
terminal by different pins: the reversed pair of
[compare_tests.rs](../../../ledare/signoff/symmetry/compare_tests.rs), whose
R1's `a` and R2's `b` are on one terminal, is "R1.a or R2.b". The quantities'
nets, `XX1.XX3.n` today, in all three quantities, capacitance, resistance and
coupling placement, are a placed block's nets in a sign-off report, so a net has
one name there too ([Decided](#decided), 4): `X1/X3/n`, by the flat net's path,
and `flat_forms`, which turns an item into the flat netlist's spelling for the
reader, goes with the flat spelling. Kept as it is, it would be a text that
looks like a reference and isn't one; a name of the pool of its own would be a
new form for one check's words.

A mirror image with no paths has no extracted terminal, so no `Terminal.members`
to read: the writer (`compare`'s `describe`, of a key for which no image's group
was stored) words it from the comparison's key, whose pins `end` has made one
either way round, `d/s` of a drain or a source and `a/b` of a resistor's end,
which `compare_tests.rs` pins as "M1.d/s", a text that the references' grammar
refuses. Step 2 writes each device of the key with each pin that the key stands
for, by the crate's `pin`, joined by " or ": "M1.d or M1.s", "R1.a or R1.b", and
of a card of several devices each device's each pin. The writer, `words_of`,
which reads the same words, and that pinned test change together.

### What the tests hold

With `signoff_items::device` and `flat_device` writing `X1/M3`, and the group
writers (`matching_rules.rs` `group_name`, `intents.rs`, `placed_gates.rs`,
`rows/matched.rs`) and the other item writers above writing `X1/M1+M2`, 28 test
targets of `//ledare/signoff/...`, `//ledare/exceptions/...`,
`//ledare/circuit/...`, `//ledare/layout/finish/...`,
`//ledare/layout/rows/...`, `//ledare/view/signoff/...`, `//ledare/tables/...`
and `//ledare/sweep/...` failed: `//ledare/circuit:circuit_rust_test`;
`//ledare/layout/finish:placed_gates_rust_test`;
`//ledare/layout/rows:matched_cell_test` and `rows_rust_test`; in
`//ledare/signoff`, `answers_reading_rust_test`,
`conformance_reports_golden_test`, `items_rust_test`, `items_test` and
`layout_reading_rust_test`; `cells:cells_rust_test`;
`matched_cuts:matched_cuts_fixtures_test` and
`matched_cuts_reports_golden_test`; `matching:matching_check_rust_test`,
`matching_passives_test`, `matching_reading_rust_test`,
`matching_rules_rust_test`, `matching_rules_test` and `matching_test`;
`measure:measure_rust_test`; `reading_tests:reading_program_rust_test`;
`symmetry:mirror_test` and `symmetry_rust_test`;
`table:signoff_table_rust_test`; `tap_contacts:tap_contacts_fixtures_test`;
`tap_distance:tap_distance_rust_test`; `voltages:devices_rust_test`;
`well_bias:well_bias_fixtures_test` and `well_bias_rust_test`. The exceptions'
validator's tests, the sign-off view's, the tables' and the sweeps' passed: they
read items as text of their own fixtures. Beyond those packages, the exceptions
files and goldens that carry the colon's items are
[blocks/buffer](../../../blocks/buffer/buffer_exceptions.txtpb)'s and those of
`ledare/tests/inheritance_test`, `known_failure_test`, `stick_block_test`,
`ledare/signoff/matching/testdata`, `ledare/signoff/matched_cuts/testdata`,
`ledare/signoff/testdata`, `ledare/toolbox/signoff/diode_bias/testdata`,
`ledare/layout/routing/lowering/testdata` and
`ledare/sweep/in_process_testdata`.

With `format_path` joining a label's parts by `/` and escaping a `/` and no dot,
11 of the 14 test targets that hold a label failed:
`//ledare/sim/names:names_test`, `//ledare/sim:capture_test`,
`//ledare/sim/waveforms:writer_extension_test`,
`//ledare/spec/measurements/testing:testing_test`,
`//ledare/spec/runner:stages_test`, `//ledare/spec/look:look_test`,
`//ledare/signoff/measure:measure_rust_test`,
`//ledare/toolbox/ngspice/compile:acceptance_e2e_test` and `batch_compile_test`,
`//ledare/toolbox/ngspice/convert:convert_test`,
`//ledare/view/spec:bench_view_library_test`.
`//ledare/spec/gate:pool_gate_test` and
`//ledare/sim/waveforms:pinned_bytes_test` passed, and so did
`//ledare/view/spec:tab_curve_test`, though `tab_curve.mjs`'s `roleVectors`
would then find no probe's vector: its test reads a fixture written by hand, so
step 3 changes the script and adds a fixture of the writer's.

The probe's and the terminal's paths are slashed already, and the crate's
writers write them as they are written, so no test reads a change of them.

### A diode's card

The passives fixture's `diode` and `two_diodes` blocks
(`//ledare/tests/passives_fixture`), an N+ diode of 1 by 1 µm from `vss` to `g`
and two of them in blocks of their own, extracted on each PDK:

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| The card | an X card of the subcircuit, `X0 vss.t2 g.t1 sky130_fd_pr__diode_pw2nd_05v5 perim=4.0 area=1.0` (the P+ diode, `sky130_fd_pr__diode_pd2nw_05v5`, is a subcircuit too) | a D card of the model, `D0 vss.t2 g.t1 diode_nd2ps_03v3 pj=4u area=1p` (the P+ diode, `diode_pd2nw_03v3`, too) |
| Its name | Magic's count, `X0`, `X1`, nothing of the schematic's `D` or of `X1/D` | the same, `D0`, `D1` |
| Its nets | anode and cathode, in the cell's order, each the node of a piece of its net, `vss.t2`, `g.t1`, which is where a terminal is read | the same |
| Its size | `area` in µm² and `perim` in µm, after the extraction divides out Magic's factors of 1e12 and 1e6 (`DiodeSpice`, extract.rs `in_netlist_units`) | `area` in m² and `pj` in m |
| The typed result | `Device.cell`, `nets`, `parameters`; `size` is unset, as of every device that isn't a PDK resistor's or capacitor's ([extraction.proto](../../../ledare/circuit/extraction.proto)) | the same |

A schematic's diode has no multiplier (circuit.proto's `PdkDiode`: `a`, `c`,
`cell`, `device_class`, `width_nm`, `length_nm`), so it is one card. A key like
a passive's identifies the card where its key is the device's alone:
`circuit/net_names.rs` already keys a diode by its cell and its flat nets in
their order (`Key::Diode`, which `matched` gives every extracted device), and in
`two_diodes` the two are one key, `(diode_pw2nd, [vss, g])`, a pool, as two
passives in parallel are. The size isn't in that key: the card gives an area and
a perimeter where the schematic gives a width and a length, which the netlists
write as `w·l` and `2(w + l)` in the PDK's units. Magic's `.ext` file gives each
diode a `device` line with its lower left corner as it gives a resistor's (the
records in
[extract_tests.rs](../../../ledare/toolbox/extraction/extract_tests.rs)), so
step 6's join by place could tie a diode too.

So [places.rs](../../../ledare/spec/dut/places/places.rs) needs, for step 5: a
diode's arm in the key of every PDK device that `units` passes by today
(`device::Kind::PdkDiode(_) => continue`), not limited to the cells that vary,
as a diode has no mismatch; its nets in order, a diode's two pins being no two
ends either way round; and its size as an area and a perimeter, which the
extraction's typed result records for a diode in the netlist's units, as it
records a passive's width and length, so that a reader needn't read the
simulator's parameters by `DiodeSpice`'s names. The size is in the key as a
passive's is ([Whose card a passive's is](#whose-card-a-passives-is)): two
diodes of one cell on the same nets but of two sizes are two keys, and each is
read; of one size, one key, and neither is. The diode's terminal is then the
node of its card at the pin's position, the anode first: an N+ diode's `c`, the
second, and a P+ diode's `a`, the first.

### One card a unit

Every PDK passive class of both PDKs is held to a card a unit wherever its cell
varies, as `units` refuses a pool without a card of its key for each schematic
unit: SKY130's `sky130_fd_pr__res_high_po_0p35` and `sky130_fd_pr__cap_mim_m3_1`
and GF180MCU's `ppolyf_u` and `cap_mim_2f0fF` are its `mismatch_cells`, and
GF180MCU's `ppolyf_u_1k` varies by its estimate unless a spec declines it. The
extraction doesn't depend on whether a cell varies, and by hand, the passives
fixture's `rc` and `rc_and_r` on each PDK write each resistor and each capacitor
as one card, a 40 µm `ppolyf_u_1k` among them, and each diode above is one card.

## Steps

Each step is a pull request or a few, with `bazel test //...` green after it.
Steps 1 to 3 need step 0 and none of each other: each takes the leaves that the
circuit has, a dotted net's name among them, whatever step 1 holds an author to.
Step 4 needs none of them, and step 5 needs steps 0 and 4.

0. **The references' crate and the census.** One crate with the grammar's
   syntax: a text's path and leaf, a leaf's forms, their writer, and a refusal's
   words. It resolves nothing. The probe's and the terminal's walks split their
   paths by it, the probe's taking its leaf whole, and keep what they resolve,
   so that every probe, a look's save of a postlayout node and a dotted net's
   read are as they were. A census of the known places that build or split a
   name of the forms in [Where the code stands](#where-the-code-stands), by
   search and by the tests that fail when the crate's writer replaces a
   `format!`, recorded in this file, with how an extracted diode's card is tied
   to its schematic device on each PDK ([Which terminals](#which-terminals)).
1. **A dotted net name is a pin's, and a net has one name.** A script's net
   argument is held to the drawing's rule. Where an intent or a layout's
   statement asks for a net, a pin that isn't the one that names the net is
   refused with the name to write; an exceptions file's item of such a pin is
   refused as stale ([A net has one name](#a-net-has-one-name)). It begins by
   rerunning the census's searches for its surface ([The census](#the-census)),
   and records in the census each place that it adds.
2. **Sign-off's items.** `X1/M3`, `X1/mid`, `X1/M1+M2`, in the items' crate, the
   exceptions' validator, the checks and sign-off's own readers of an item
   ([transform.rs](../../../ledare/signoff/measure/transform.rs), `inside_of`),
   their reports and goldens, the rows' record of a placed block's matched
   groups, the tables, the sweeps' report tables and their readers, and the
   sign-off and layout views. An item of the former spelling has no refusal of
   its own: it gets the error of an item of no form, which shows the form to
   write, as a dotted probe does since #410. This repository's exceptions files
   are rewritten. It begins by rerunning the census's searches for its surface
   ([The census](#the-census)), and records in the census each place that it
   adds.
3. **Vector labels.** The label's writer, the plot format's version, the plots'
   readers, the verification views, the pool gate's listing and the Python
   writer's tests. It begins by rerunning the census's searches for its surface
   ([The census](#the-census)), and records in the census each place that it
   adds.
4. **The points of each placed block's pin.** The Magic patch, the points in the
   extraction's script, the typed result's record of their weights, and the
   tests: the outputs the same byte for byte with the points and without them,
   the weights' bounds, the readings against the reference network, and each
   binding by itself ([An instance's pin](#an-instances-pin)). No reading
   changes: a probe reads no instance's pin until step 5.
5. **A terminal's voltage.** Of every kind of device in
   [Which terminals](#which-terminals), a passive that is its key's only one
   among them, and of an instance's pin. Its pull requests build first what no
   authored text reaches: the compile contract's list and the compile program's
   resolving, saving and binding; the result and the framework's reading of it;
   the gate's hold; the views' words; the Python fixture, decode and testing
   helpers; what an activity's stored entry publishes of a terminal's or a pin's
   path. The last turns on the checker's and the lowering's reading of a pin's
   form, for a probe and a look's `v` at once, with the readings that it
   changes, so that no kind is read as a terminal while another is read as a
   net. Framework tests, each run before layout and after: a device of two
   fingers on a routed net whose two gates cross at different times, its mean
   held against both traces; a device whose drain and source are on one net; a
   diode-connected device's gate and drain, held apart; a terminal on a port's
   net; a source on the fixture's ground; a look's `v` of a terminal in each
   kind of query; a passive alone of its key and the refusal of one that isn't;
   a diode's diffusion's side, and the refusal of its other side; an instance's
   pin at two levels, one left open and one of two shapes, the resistor preamp's
   supply parent's, held to the weights that step 4 records; a pin whose weights
   reach both the deck's ground and a node of its wiring, the ground's share
   read as 0 V; a pin with an unbound point, refused. It begins by rerunning the
   census's searches for its surface ([The census](#the-census)), and records in
   the census each place that it adds.
6. **A passive's cards by their places.** The drawn cell records each strip's
   and plate's device and place; the extraction keeps a point of each passive;
   the places match by position; a terminal of a passive in a pool is read, and
   a look's meter takes a passive's terminal after layout. It begins by
   rerunning the census's searches for its surface ([The census](#the-census)),
   and records in the census each place that it adds.
7. **The docs.** Every public guide that a step hasn't already brought along.
   This file moves to `done/`, and the matching test's reading of passives in
   parallel by their places ([Not proposed](#not-proposed)) is brought to the
   user, who asked to look into it then.

## What it changes of the decisions

- [decisions/specs.md](../../internal/decisions/specs.md), "A type's roles are
  the fields of its parameters message ...": `ledare.Probe` is a net, a device's
  terminal or an instance's pin inside the block under test, at which a voltage
  is read; its name stays and its meaning widens, which the entry's "their
  meanings stay as they are" forbade ([Decided](#decided), 13). The rule stays
  for every other role, `ledare.Terminal` among them.
- The same file, "A look's query that simulates saves each net inside the block
  that its columns read ...": a column's `v` of a pin's form is a terminal's or
  an instance's pin's voltage, which travels apart from the saves; the saves
  stay nets.
- The same file, "An activity's query reads the block's electromigration pool
  ...", which tells the StrongARM's net `DUT/M1.d` from its terminal by `v` and
  `i`: both name the terminal, and `v` reads the net that it is on.
- [decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md),
  "Probes walk the circuit.": a probe's path as an author writes it ends in a
  net's identifier, a device's terminal or an instance's pin; the walk of a net
  by its name, dotted or not, stays the compile contract's.
- The same file, "A break moves a device's terminal onto a node of its own,
  ...", which sets the terminal's walk apart from the probe's and reads
  `DUT/M1.d` as a net in a probe: a probe reads it as the terminal.
- The same file, "A look's meter of a device's terminal is a 0 V source in the
  testbench ...": step 6 lifts its refusal of a passive's terminal after layout.
- The same file, "A simulated series is an Arrow IPC file, ..." and "A vector is
  identified by its plot's role, its quantity and its path; ...": the label is
  no longer in SPICE's notation, and the format's version goes up.
- [decisions/signoff.md](../../internal/decisions/signoff.md), "A check's
  accepted shortfalls and opt-outs live in the target's exceptions file; ...":
  an item's device is named by its path with `/`, the form that the entry
  refused, for the entry's own reason, one name in every check's items, now held
  beyond the checks.
- The same file, "A placed block's groups are measured in the parent, ..." and
  "Shortfalls are listed by PDK, `matching` and item, a group and a rule, ...":
  a group is `M1+M2`, a placed block's `X1/M1+M2`.
- The same file, "The symmetry test reads `symmetry` and `drops`, ...": its
  items' groups are spelled so too.
- [decisions/routing.md](../../internal/decisions/routing.md), "A statement of
  the same metal over a matched group's gates, ...", which names the matching
  test's group of a placed block's members `X1:M1/M2`: it is `X1/M1+M2`; the
  statement's own paths, `X1/M1`, stay. "A row of cells records the matched
  groups of the blocks that it places, ...", whose record names a placed block's
  group so ([matched.rs](../../../ledare/layout/rows/matched.rs)), follows in
  step 2.
- [decisions/layout_library.md](../../internal/decisions/layout_library.md), "A
  host page drives the layout view's focus through ...": a placed block's device
  in a focus is `X1/M3`.
- [decisions/signoff.md](../../internal/decisions/signoff.md), "A finding keeps
  every node that may put it where it is worst, ..." and "A sign-off report's
  findings are flat, ...": a node and a device of a placed block are `X1/mid`
  and `X1/M3`, in a finding's item and in its `nets` and `devices`.
- The same file, "Nets are extracted with only the pins labelled, then
  renamed.": the resistive extraction also carries each point of each placed
  block's pin through Magic's reduction, which no label makes, and records its
  weights on the final network's nodes, changing nothing of the network.
- The same file, "A net that wire resistance splits has a node with its name":
  stands for a net; its rejected alternative, a device's terminal as the net's
  node, stays rejected, as a terminal is now named for itself.
- [decisions/schematics.md](../../internal/decisions/schematics.md), "A block
  states as `AgingCritical(device)` each MOSFET ...": a placed block's is
  `X1/MN`. A new entry for a dotted net name's form and a net's one name.
- [decisions/routing.md](../../internal/decisions/routing.md), "A net that the
  schematic hasn't is refused in one wording, ...": a net that the schematic
  has, asked for by another pin on it, is refused with the name to write.
- [looks.md](looks.md): "`v("DUT/M1.d")` is that net" becomes "is the voltage at
  that terminal"; a look's saves hold nets alone, and a terminal's voltage is no
  save; a passive's terminal is metered after layout from step 6; its two
  entries under "Not proposed" that this proposal takes up are built here.

## Decided

The user's, of 2026-12-10 to 2026-12-12:

01. What makes a good design decides, not how much text changes; breaks of the
    authored formats are accepted.
02. The dot is no separator of instances, as a net's name holds it (built since,
    as #410).
03. `/` for "inside", `.` for "terminal of", no colon in a name.
04. One name for a net everywhere, stricter than one per file.
05. A voltage is read where it is named, with the change of the reading of a net
    named by a pin that it brings.
06. A terminal of several units reads their mean without the author asking.
07. Vector labels follow the same spelling.
08. `+` between a group's members ("that sounds better" than a comma; a colon
    was considered).
09. The whole of it is built, passives among it, not the gates first.
10. No former spelling gets a refusal of its own, for a time or for good: each
    gets the error that its place gives a text of no form.
11. No migration page: the public guides state the spellings, and the one
    downstream project moves by the commits.
12. An instance's pin is read at the pin, rather than refused: after layout,
    each of its points as a weighted mean of the extracted nodes that stand for
    it, which a patch to Magic reports without changing the network (revised on
    2026-12-12 from a node kept or added at each point, which Magic's reduction
    left unbound for most of the pins that the reading is for).
13. A probe takes a net, a device's terminal and an instance's pin, and
    `ledare.Probe`'s meaning widens, rather than a type reading a terminal's
    voltage through a field of a terminal's role. A voltage is read through one
    role wherever it is, every type that takes probes reads a terminal and a pin
    without a field more, and one text names one place in a probe, a look's `v`
    and `i` and a break. The other way keeps `DUT/M1.d` a net in a probe and a
    terminal elsewhere, and widens a role all the same, as `ledare.Terminal`, a
    MOSFET's terminal alone, would have to take a passive's terminal and an
    instance's pin, or a third role would. No bench or spec in this repository
    probes a pin's form today.
14. A diode's diffusion's side is read and its other side, the substrate or the
    n-well, is refused as a body is, once step 0's census has found how an
    extracted diode's card is tied to its schematic device; until then a diode's
    terminal is refused ([Which terminals](#which-terminals)). Refusing a
    diode's terminals until a block reads one was the simpler choice; no block
    in this repository places a diode yet.
15. Step 6 changes neither how a Monte Carlo sample is dealt nor what the
    matching test refuses; it records the places and reads terminals by them.
    Dealing by place would move every pooled block's Monte Carlo statistics by
    their sampling error, for a circuit that differs only in the wiring of
    devices in parallel, and would deal a card that has no place by the
    netlist's order all the same. The matching test's reading of passives in
    parallel is a larger change of sign-off, which the user is to look into once
    this is built ([Not proposed](#not-proposed)).

## Not proposed

- **A reading of one unit of a device by the schematic's names**, as one
  finger's gate.
- **A listing of each pin's resistance to each device's terminal**, read from
  the extraction without a simulation, as
  [framework_feedback.md](../framework_feedback.md) proposes for a block with a
  ratio or a sense point. A terminal's voltage is of one test at one condition;
  the listing gives a figure that a block holds a limit on.
- **Deck node names of Ledare's own**, which would lift the rule of a net that
  begins with a name that the extraction gives a device.
- **A current into an instance's pin**, `i("DUT/X1.out")`, which would split the
  pin's wiring as a meter splits a device's terminal.
- **A Monte Carlo sample dealt by the passives' places** ([Decided](#decided),
  15).
- **The matching test's reading of passives in parallel by their places**, which
  step 6's record makes possible. The matching test refuses two resistors on the
  same two nets and two capacitors on the same plates' nets the same way round,
  as it can't tell their strips and plates apart
  ([passive_units.rs](../../../ledare/signoff/passive_units.rs)), and every
  other reader of a passive in sign-off would have to take them right too
  ([parallel_passives.md](parallel_passives.md), "Passives in parallel in the
  sign-off checks"). The user asked, on 2026-12-12, to look into it once this is
  built ([step 7](#steps)).
- **A name for a matched group**, in place of its members' list.
