# Ledare concepts

Ledare (Swedish for "conductor") is a library and workflow for designing analog
integrated circuit blocks. It targets open source PDKs (currently SKY130 and
GF180MCU) and an entirely open source, hermetic toolchain driven by Bazel.

This page explains the ideas behind the design. [decisions.md](decisions.md)
records the choices that every change must respect and why they were made,
[decisions/](decisions/) the rest, a file per area, and
[writing_a_block.md](writing_a_block.md) walks through a block's files.

## The theme: software engineering for IC design

Software engineering has a mature way of working that analog IC design mostly
lacks: everything is text under version control, every change is reviewed,
automated tests say whether it still works, builds are reproducible, CI and
remote build machines do the heavy lifting, and tools such as linters and type
checkers catch whole classes of mistakes before anyone looks. Ledare's goal is
to bring that workflow to analog design. The goals below are all parts of it:

* **Every claim about a circuit is a test.** "The comparator offset is below
  5 mV at 3σ over all corners" is checked by `bazel test`, not by someone
  looking at a waveform once. Tests also catch regressions when a block, a
  block it uses, a PDK or a tool changes.
* **Blocks are text, under version control, reviewed like code.** A block is a
  directory of text files (schematic, parameters, benches, specs) that diff
  well and can be depended on by other blocks.
* **Builds are hermetic and reproducible.** Bazel fetches pinned versions of
  every tool and PDK; no host-installed EDA tools are used. The same inputs
  give the same results, including Monte Carlo, so results can be cached.
* **The workflow scales like a software build.** Specs are ordinary Bazel tests
  that run in CI, and the design aims at running simulations on Bazel's remote
  workers with a shared cache. The tools don't depend on where they are
  installed, so their actions are cached across machines; remote execution
  is not set up yet.
* **Software tooling applies to circuits.** Linters, type checking, determinism
  checks and code review work on blocks the way they work on code, and the
  framework adds circuit-specific checks in the same style.
* **The same specification checks the schematic and the layout.** Specs are
  written once and run against both the pre-layout schematic and the
  post-layout extracted netlist.
* **The system is not tied to one PDK.** Individual blocks may support only one
  PDK, but the framework never assumes one.
* **It works well for coding agents as well as humans.** Everything is text,
  every check is automated, and feedback is precise, which is what makes the
  workflow productive for agents. Agents are also to explore a block's
  design space themselves, layout included (see
  [Where layout is going](#where-layout-is-going-techniques-stated-not-drawn)).

## Blocks

The unit of design is the *block*: an op amp, a bandgap, a comparator, a SAR
ADC. Each block lives in its own directory and is split into parts with fixed
responsibilities:

| Part | What it is | What it may do |
|---|---|---|
| Schematic generator | A function from parameters and a PDK to a circuit | Pure computation only |
| Parameters | One textproto per supported PDK, typed by a per-block proto message | Data only |
| Requirements | What a use requires, the conditions and limits that the spec reads: one textproto per supported PDK, typed by a per-block proto message | Data only |
| Bench | Methods that measure properties of a circuit by simulating it | Computation, and simulation through the framework |
| Spec | Test cases that state what the block must achieve | Call benches and record expectations |
| Layout generator | A function from parameters and a PDK to a layout that matches the schematic | Pure computation only |

The split matters because each part has different consumers. Generators are
used by benches, layout, LVS and other blocks. Benches are used by specs,
datasheets and the optimizer. Specs are used by CI, datasheets and the
optimizer.

Blocks build on each other: a generator can instantiate other blocks' generators,
and a bench can reuse another block's bench.

### Blocks of blocks

A block made of other blocks (a buffer of two inverters, an ADC of a
comparator and a capacitor array) composes all of their parts:

* **Parameters** contain the parameters of the blocks inside, as messages of
  their types, so that a sweep or an optimizer sees every size. Each block
  inside is a child: the parent names its target, and the build fills its
  field in from that target's own parameters, so that every cell placed is
  one that its own tests check. A test checks that the schematic and the
  benches place other blocks only so, and the matching test that the
  layout does; what the parent's own code makes, such as an array's unit
  cell, is the parent's.
* **Schematic**: the generator places other generators' blocks like devices.
  Each distinct block is one module of the circuit, named by its content, so
  identical instances share it.
* **Layout**: the layout generator places the layouts of the blocks inside,
  which their own layout generators make from the parameters the schematic
  gave them, and wires them through their pins. The GDS's cells are the
  circuit's modules, so LVS compares them one by one, and a cell is drawn
  once however often it is used. As a designer composes blocks by hand,
  a block's pins are where its own layout puts them, at places that its
  parameters may state, and the parent adapts: it moves and mirrors the
  blocks so that their pins meet, edge to edge where they line up (a
  block drawn to abut its neighbours keeps its other shapes from its
  edges), or draws a short route of its own where they don't.
* **Specs** check the block as a whole, before and after layout.

A block's spec is optional, but a block without one, which nothing can
judge, can't be used by other blocks, nor can one that is known to fail
its spec post-layout, so that building on an unfinished block can't hide
what it lacks.
Every block that a parent places is meant to be a declared target, tested
at its own parameters: a parent that needs a block at other sizes than the
block's own declares a variant of it, with the requirements of its use
([writing_a_block.md](writing_a_block.md#variants)).

### What block code may not do

Block code is deliberately restricted. It may compute whatever it needs, but it
may not have side effects: no file or network I/O, no running tools directly,
no reading environment variables, no unseeded randomness. Simulation is declared
through bench measurements and executed by the framework before their checks run.

This makes every generator a pure function, so its output can be hashed and
cached, and every simulation can be memoized and parallelized by the framework.
It also keeps the mental model of a block small. Work that is genuinely
open-ended (sizing optimizers, device characterization, datasheet rendering,
exploration) belongs in tools that read and write protos, not in blocks.

The restrictions are enforced by lints and tests in the build, not by
convention.

## Schematics

Schematics come in two forms, which produce the same circuit representation:

* **ASCII drawings** for hand-designed cells that people read and review:
  amplifiers, comparator cores, bias circuits. A drawing shows topology in a
  way a list of connections cannot, and it diffs well.
* **Code** for structure that follows from parameters: capacitor arrays,
  binary-weighted banks, repeated slices; also for wiring where every pin
  connects directly to a named net, as in many testbenches. Use `Netlist`
  to keep each part, its value and its connections together. A drawing
  whose wires only lead to net labels adds alignment work without showing
  topology.

Sizes are never in the drawing. A generator maps element names in the drawing
to devices sized from the block's parameters.

### Symmetry and matching

A schematic states in `intents=` what must hold, a declaration per
intent, and the layout chooses techniques that satisfy them. Intents bind
the layout; they are not hints to a placement algorithm:

* **Structural correspondence:** `Symmetric(("M1", "M2"))` declares a
  symmetry of the circuit, which validation checks. `Mirrored(("M1", "M2"))`
  requires alike parts to be physically mirrored even in a circuit that
  is not symmetric about them, such as an OTA's current-mirror load.
* **Geometric matching:** `minimal_match`, `moderate_match` and
  `precise_match` expand into named properties of a matched group,
  such as common centroid and end dummies.
* **Electrical matching:** `ParasiticSymmetry()` requires mirror-related
  nets' wiring capacitances and resistances to agree. `WiringDropMatch`
  and `EqualCouplingPerUnit` require matched wiring drops and per-unit
  drain coupling on a group's shared nets. These are independent of
  structural correspondence and geometric matching.

The matching helpers provide the usual analog-design combinations: moderate
adds wiring drops, and precise adds per-unit coupling too. Their `electrical=`
argument replaces only that helper's electrical contribution; `electrical=()`
emits none. A requirement contributed elsewhere still applies. Every helper
expands before circuit hashing and verification, so checkers consume explicit
properties, not a grade from which they infer extra requirements.

A matched group's members are parts of one kind, each a whole number of
one unit: MOSFETs of one polarity, cell, finger width and length (a
member is its fingers times its multiplier, in units); PDK resistors or
capacitors of one cell and size; or instances of one module. So a group
states a ratio as well as a match: an OTA's tail is `tail_ratio` units of
its bias diode, and a mirror bank's reference diode and four outputs are
2 : 2 : 2 : 4 : 8 units. A part may be in more than one group, at
different levels.

The standard matching presets say how well: minimal, moderate or precise, the grades
by which Hastings (*The Art of Analog Layout*) sorts matching. Here a
preset emits a set of layout requirements rather than a mismatch, each asking
for everything the one below it does, because a layout can be checked for
the techniques it uses but not against a mismatch without a model of what
the layout does to it:

| Level | For | Asks of the layout |
|---|---|---|
| minimal | Devices whose mismatch is a small part of the block's error: bias and tail mirrors, cascodes, switches | Unit devices drawn alike, gates in one direction, next to each other |
| moderate | Mirrors that set ratios, loads, latches, switches whose mismatch is a fair part of an offset | Also: interdigitated or common centroid, the same current direction, dummies at the ends, the same diffusion lengths, the same metal over each member |
| precise | Input pairs of comparators and low-offset amplifiers, references, a DAC's current sources and capacitors | Also: a common centroid whose members have equal second moments (a quad, or ABBA BAAB in one row; a one-row ABBA is moderate's), a compact array, the same well edges, no unrelated metal over the gates |

```python
from ic.ledare.schematic.intents import (
    ParasiticSymmetry, Mirrored, minimal_match, moderate_match,
)

@schematic(
    ...,
    intents=[
        Mirrored(("M1", "M2")),
        Mirrored(("M3", "M4")),
        ParasiticSymmetry(),
        *moderate_match(("M1", "M2")),  # the input pair
        *moderate_match(("M3", "M4")),  # the load
        *minimal_match(("M6", "M5")),   # the tail mirror, 1 : tail_ratio
    ],
)
```

Code generators use `netlist.add_intents(*precise_match(("M1", "M2")))`.
`intents=` may also be a function of the parameters, as the OTA's is.
Validation requires at least two members of one kind and one unit in each
matched group. Intents on the same members combine additively, independently
of declaration order. Identical intents are deduplicated. The resulting
intents are module content and affect its hash; whether a helper or a
handwritten declaration contributed them does not.

`block.intents` exposes each effective intent's category, subject,
property and contributing declarations. `block.describe_intents()` prints the
same inventory. Provenance is authoring metadata, separate from circuit identity.
See [Schematic intents](intents.md) for overrides, direct declarations and scope.

The pairs and the groups say different things, and a block may need
both: a pair says which parts the layout draws as mirror images, which
the symmetry test needs to know which nets to compare; a group says how
well its members must match. A ratioed mirror is a group that no row
mirrors, and a mirrored pair needn't be in a group.

Mirrored pairs are a structural requirement beside the circuit, independent
of the layout that implements it. The rows check the declared relationship
cheaply, the symmetry test checks the extracted parasitics, and the spec
checks the circuit's behaviour. Passing simulation does not waive the
structural requirement: it covers only the effects and conditions that the
models and spec include. The layout chooses the axis, finger arrangement,
spacing and routing within that requirement.

A test per block and PDK, `:<block>_<pdk>_matching`, checks a layout
against its explicit geometric requirements: `ic/ledare/layout/fingers.py` recognises every
transistor finger of the cell from its shapes, with its device, gate
direction, source side, diffusion and the n-wells' edges near it, and
`ic/ledare/layout/matching.py` measures from them each requested geometric property, such as the distance between its members' centroids or
the fraction of their gate area under other nets' metal, against a
tolerance (see "Checks" in [layout.md](layout.md#checks)). It measures
the groups of the blocks that a layout places too, where it places them,
and leaves to a placed block's own test what that test sees in the same
cell. The symmetry test checks the rules that the extracted netlist
shows, of the block's own groups: `WiringDropMatch` asks for the same drops in the
members' wiring, with each device's current at a typical operating point
that the block's spec names, within a tenth of the random spread of the
members' gate voltages' difference (two units' spread, scaled by the
members' numbers of fingers); `EqualCouplingPerUnit` asks for the same coupling of each
member's drain to the nets that they share, per finger. A block whose
layout falls short of a rule on purpose lists it, group by group, with
why, as it lists a rule that it leaves unchecked, such as the drops
without an operating point (`known_mismatches`, which both tests read).
Groups of resistors, capacitors and instances aren't checked yet.
Where the rules and their tolerances come from is in
[proposals/matching.md](proposals/matching.md).

A level bounds the members' difference under a gradient across the die,
in the form a group allows: for unit fingers, their difference of
threshold or current factor per unit of gradient is the distance between
their centroids, which precise's common centroid bounds at 0.014 µm and
moderate's interdigitation at 0.4 of the group's extent. What that
difference does to the block depends on the circuit (an OTA's load
counts a tenth to two thirds of its distance in the offset, for the
threshold), so a bound on the block's offset per unit of gradient is
its spec's (see [Specs](#specs)).

## The circuit representation

Everything downstream of a generator (netlisting, simulation, LVS, layout,
caching, lints) consumes one representation, defined in
`ic/ledare/circuit/circuit.proto`. It is a package of fully elaborated modules:
generators do all the computation, so the circuit has no parameters or
expressions, only concrete devices and connections. Devices are typed, geometry
is in integer nanometers, and the encoding is canonical so that a circuit has a
stable content hash.

Ideal elements (sources, ideal resistors) exist only in testbench modules. A
manufacturable module cannot contain them, even indirectly.

## Specs

A spec declares conditions and bench work, then checks prepared measurements:

```python
class InverterSpec(Spec[InverterParameters, InverterRequirements]):
    def _bench(self, condition: Condition) -> InverterBench:
        return InverterBench(self.dut, condition)

    @spec(pvt, benches=((_bench, InverterBench.transfer_curve.call()),))
    def test_static_levels(self, condition: Condition, bench: InverterBench) -> None:
        curve = bench.transfer_curve()
        expect(curve.high, "output_high", "V").at_least(0.95 * condition.vdd)
```

The factory configures a bench; `.call()` declares a typed measurement without
executing it. Checks receive prepared benches and cannot discover more solver
work. Undeclared calls fail. A bench separates pure request construction from
pure result interpretation; methods still return ordinary domain objects.

Conditions combine with `*`. `MonteCarlo(declaration, samples=100)` supplies an
ordered population of prepared benches for a statistic, and
`Gradients(declaration)` supplies all sixteen signed gradient cases. The check
reduces complete populations with its original sample counts, seeds and units.
Expectations record values and margins instead of aborting at the first failure.

Bazel owns distinct complete solver sessions before check sharding, so identical
requests from different methods share one action. Framework edits producing the
same instructions reuse those actions. Adaptive measurements declare bounded
Step/Done transitions with explicit protobuf state; checks and transitions are
never replayed. Each block/PDK has one check target per schematic or extracted
circuit, defaulting to one shard. The shared pool is a build dependency, so a
cold run selecting one method still prepares the whole pool. Sweeps execute
the same declared protocol.
See [Declared bench measurements](simulations.md) for the API and BUILD controls.

Monte Carlo mismatch doesn't depend on where a device is, so it can't
show what a common centroid buys. A gradient across the die can: a
condition may carry one, of threshold voltage or of current factor, of
NMOS or PMOS fingers, along a direction, and the simulation shifts each
finger of the block under test by its place in the block's layout,
before layout from the cell that its layout generator draws, after it
from the extraction. Neither PDK publishes a gradient, but the offset
that a small one causes is in proportion to it, so a spec measures the
change per unit of gradient, worst over the direction, and bounds it for
the gradients that every spec assumes, an assumption about the process
that `ic/blocks/process.py` states once:

```python
gradient = gradient_sensitivity([bench.offset() for bench in benches])
expect(gradient.threshold.worst, "offset_per_threshold_gradient", "m").at_most(
    budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
)
```

A spec states what the block may cost as well as what it must do, as a
sweep or a search ranks variants by the spec alone: without limits on
power and area, the biggest variants tend to win. It bounds power with a
fixed limit on what a bench measures, the supply current, or the energy
that a cycle of a switching block takes; a limit relative to the bias
that the parameters set checks that the bias works, but a variant with
twice the bias passes it. Once the block has a layout, the spec bounds
its area with a limit on the size of the layout that the block's layout
generator draws from the spec's parameters, which the framework draws in
the spec's process when a test asks (`self.layout_size()`), the same
before and after layout:

```python
@spec()
def test_area(self, condition: Condition) -> None:
    expect(self.layout_size().area, "area", "m^2").at_most(250e-12)
```

Like the other limits, they come from where the block is used, and
where its use gives no budget, from what the block took, with room:
every block's spec has them, but for the area of a block without a
layout yet, whose sweep ranks variants without an area cost, and
[ic/blocks/README.md](../../blocks/README.md#area-and-power) lists where
each comes from.

What a use requires, the conditions under which the spec measures (the
inverter's 10 fF load) and the limits that it holds the measurements to,
are data beside the parameters: a requirements message per block, with a
textproto per PDK whose comments say where each value comes from, which
the spec reads as `self.requirements`. A limit that depends on what the
spec varies stays derived: the inverter's file holds its load and the
energy per load C V² that a cycle may take, and the spec combines them
with the supply at each condition. How a test measures, and the physical
checks of the circuit, such as output levels within a twentieth of the
supply, stay in the spec's code. A sweep varies the parameters and keeps
the requirements.

The report (`SpecReport`, a proto) is what makes specs useful beyond pass/fail:
it drives datasheets, tracks margins over time, and gives an optimizer a signal
to work with.

## PDKs

Blocks never name PDK devices directly. They ask the PDK for a *device class*
(for example `core`, which is 1.8 V on SKY130 and 3.3 V on GF180MCU) and for
devices of that class. The PDK layer also owns design rules, supply ranges,
corner names, Monte Carlo setup and the files for DRC and LVS. Most of it is
data: a textproto descriptor per PDK.

A block declares which PDKs it supports by providing a parameter file for each.
Sizes don't carry over between nodes, so each PDK has its own parameters.

## Layout

A layout generator draws the block's layout with Ledare's layout layer,
starting from the schematic: transistors in rows, written in Python with
their order and symmetry, with the schematic's sizes and routed by net;
the blocks the schematic instantiates with their own layouts; PDK
resistors and MIM capacitors at their sizes; and shapes on named layers
for anything else (see [layout.md](layout.md)). Every shape carries its
net, so a layout's connections are checked as it is made, and a layout is
data (a cell per module) that the framework writes to GDS. The build
checks every layout with DRC (the PDK's signoff deck, in KLayout or Magic)
and LVS against the schematic (Magic extraction and netgen), as tests per
PDK. It then extracts the layout with its parasitic capacitances and wire
resistance, and runs the block's spec again with the extracted netlist in
place of the schematic, if the layout passes LVS: a layout that doesn't
match its schematic gives results that look right and aren't. The layout
labels every net with its schematic name, so the extracted netlist names
nets as the schematic does, and a bench can probe an internal net before and
after layout alike. Electrical intents select the parasitic checks:
`ParasiticSymmetry` compares mirror-related capacitances and resistances,
while `WiringDropMatch` and `EqualCouplingPerUnit` compare a matched group's
wiring. Geometric matching requirements are checked against the drawn cell.
Structural pairs alone do not request electrical equality (see
[Symmetry and matching](#symmetry-and-matching)). To look at a layout,
each block has a target per PDK that renders it as an image
(`:<block>_<pdk>_render`; see
[writing_a_block.md](writing_a_block.md#looking-at-a-layout)). A golden test
(`:<block>_layout_golden`) pins what the layout generator draws on every PDK,
and from variants of the block's transistor sizes, by hashes in a file
checked in beside it, so that a change to the layout code shows which
layouts it changes (see
[layout.md](layout.md#changing-what-layout-code-draws)). A datasheet
shows the spec's results before and after layout:

```sh
bazel run //ic/ledare/spec:datasheet -- \
    bazel-testlogs/ic/blocks/inverter/inverter_sky130A{,_postlayout}/test.outputs/spec_report*.textproto
```

## Sweeps

To explore a block's parameters, a sweep checks many variants of them at once:
each through the spec before layout and, with layout, DRC, LVS, extraction and
the spec after layout. A sweep file lists the variants, or axes whose every
combination is a variant, as changes to the block's parameter file. A
parent's sweep may change its children's sizes, and reports the cells that
no target declares, which a winner must declare before it is adopted. See
[sweeps.md](sweeps.md).

## Where layout is going: techniques stated, not drawn

Designers lay out a block by known techniques: mirror symmetry about an
axis, common centroid, interdigitation, dummies, the way two nets cross,
where the pins go, keeping other nets' metal off matched devices, guard
rings. Today a block states some of them (a row's axis and its order of
places, which way a row is turned, in which channel a pair of nets
crosses the axis, and which nets' columns may cross a group of its rows,
in its items or in a plan, and in a plan how the pair crosses and how
far each port's pins reach),
draws others with shapes, and can't do others at all
([layout_coverage.md](layout_coverage.md) lists them). A plan is the
rows engine's decisions as data: the engine's generator completes one
from the rows that a block writes, a block may edit it or write its own,
and the library draws it by fixed rules (see
[layout.md](layout.md#plans)).

The direction is a layout vocabulary, above all in the rows' plans, in
which a block states which techniques it uses instead of drawing shapes
that follow them. It is to cover most of the variations of a circuit
that are useful in practice, though not everything that shapes can draw;
shapes stay available for the rest.

The aim is design led by agents. A block offers its alternatives as
choices in its parameters, as layout.md shows for how far the StrongARM's
pins reach, and a sweep compares them after layout. An agent can then
explore a block's design space by making those choices, sizes and
techniques together, perhaps with a solver that writes plans. This is how
Ledare means to reach automated analog design. ALIGN and MAGICAL instead
infer constraints from a netlist and leave placement and routing to an
algorithm, so that a designer's constraints mean something only relative
to the algorithm's other choices. In BAG, each generator places and routes
by its own code, a technique that other blocks can't choose and that
nothing but the spec checks.

So every technique that the vocabulary gains comes with four things:

1. **A way to state it**: a statement, which is a choice of the plan or a
   call of the layout API, in the terms designers use, and which a block
   sets through its parameters.
2. **A rule** in the library that draws it, part of the contract that
   every plan relies on, which changes only for DRC, a new PDK or a bug.
3. **A check that the layout does it**, made from the drawn cell rather
   than from the code that drew it, as LVS is, so that it holds whoever
   chose the technique: the rows' generator, a block's author, an agent
   or a solver.
4. **Something that rewards it**: a model that simulation includes, so
   that the spec sees what the technique gains, or until there is one,
   intent in the schematic that asks for it, which a layout without the
   technique fails.

The third asks whether the layout drew what the block stated; the fourth,
why a search should keep it. A search drops a technique that nothing
rewards. Dummies cost area, and nothing here models what they even out at
a row's ends: the etch around the end gates, and the stress that depends
on the diffusion's length (SKY130's models have it, but no netlist gives
them the SA and SB it depends on; GF180MCU's don't have it). A
cross-coupled quad costs wiring, and until gradients were conditions of
a spec, no model had the gradients that it cancels: on GF180MCU the
low-offset OTA's spec couldn't tell a plain pair from its quads, and its
Monte Carlo samples and the symmetry test, which compares mirror images'
parasitics, alike in both, still can't (`ic/blocks/ota/README.md`,
finding 10). A designer adds such techniques from experience; an agent
keeps what something rewards. A layout's sensitivity to gradients needs
no data from the PDK to be measured, only an assumption: a threshold
shift on each finger, or a change of its current factor, in proportion
to its position along a direction. For gradients small beside the devices'
overdrive, the offset it causes is linear in the gradient, so the offset
per unit of gradient, over directions, compares a plain pair with a quad
without knowing the real gradient's size ([Specs](#specs)): at the
low-offset OTA's sizes, its quads take 0.025 µm (GF180MCU) and 0.056 µm
(SKY130), in µV of offset per mV/mm of threshold gradient, and a plain
pair in their places 11.8 and 69.6 µm. Its spec bounds the figure at the
gradients that it assumes, which the quads pass and the plain pair fails
on SKY130; on GF180MCU the plain pair passes it too, and only the
figures, five hundred times the quads', tell the two apart. For a common centroid that
first-order term is about zero, and what is left depends on how the
fingers are spread and where the cell's centre is, which a second-order
measure would have to rank. The blocks drawn with common centroids or
quads, or with plain pairs by choice, that proposals/gradient.md's step 5
lists have such a test, and the reward can fall short of the cost: the
comparators' specs find their plain pairs' offset from the gradients
assumed a fortieth of their limits or less, where their quads cost
decision time, energy and area, and the double tail's kickback too, so
they keep the plain pairs (their READMEs' "Plain pair or quad").

In the sense of the four things, each word has one role, here and in
the proposals that follow from this section: a *technique* is what
designers do (a common centroid); a *statement* is how a block says it
uses one; a *rule* is the library's, which draws a statement; a *check*
is made from the drawn cell and says whether the layout does what was
stated or what intent asks for (what
[proposals/matching.md](proposals/matching.md) calls the rules that a
matching level switches on are checks in this sense); and *intent* is
what the schematic says must hold. A plan's validation and the spec check too, in
the wider sense of the bullet on cheap and expensive checks below.

A technique may come in with fewer of the four, for blocks to choose by
hand, as the plan's options do: unused at first, then chosen by a block
and compared by a sweep. A search should choose it only once it has all
four. The first to have all four is where the pins go: a plan's `Port`
states how far a port's pins reach, the library draws each column from
what it joins to that edge, `finish` checks from the drawn cell that the
pins are what the plan states, and the extraction gives the spec the
capacitance that a shorter pin saves; the schematic declares the edge
where a parent joins each port, which bounds the choice (see
[layout.md](layout.md#pins-and-the-edges-a-parent-joins)). The second
is where a pair crosses the axis: a plan's `Crossing` states its channel,
which a block's items place (`crossing("inp")` between two rows), the
library draws the crossing above that channel's other tracks, `finish`
checks from the drawn cell that each pair crosses there, and the spec
after layout sees the wiring that a crossing next to its nets saves (see
[layout.md](layout.md#where-a-pair-crosses)). The third is a group whose
columns are clear: a block puts a mirrored pair's rows in a group,
`group(name="pair", columns="clear", rows=(...))`, the library keeps the
columns of nets that aren't the group's own beside its rows' diffusion,
pins included, `finish` checks from the drawn cell that no other net's
`m3` crosses that span, and intent rewards it: the matching
test's "no unrelated metal", which a precise group asks for, while the
spec after layout sees what the moved columns cost (see
[layout.md](layout.md#groups-and-columns-kept-clear)). What a cross-coupled quad,
whose nets cross, buys over a plain pair is another matter: its reward
is the offset under gradients, which a spec measures with `Gradients`
(see [Specs](#specs)). Common centroids and cross-coupled quads have a
rule, a check (the matching test's common centroid) and, where a spec
measures gradients, something that rewards them; but they are stated
only as orders of places, which a search would vary place by place (see
"Techniques by name" below).

Intent and technique are to stay apart: the schematic says what must
hold, and the layout's techniques say how. Symmetric pairs are intent: a
symmetry of the circuit, which validation checks. Their parasitic requirements
are separate: `ParasiticSymmetry()` asks for
mirror equality, and a matching preset emits its own electrical requirements.
An author can refine those requirements while retaining the structural ones.
`ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"),))` removes only
that pair's comparison with its mirror image from this declaration, keeping
other capacitance and resistance comparisons. Another declaration can still
require the excluded comparison. Named exceptions express "everything except"
without enumerating the rest of the circuit's nets (see [Schematic intents](intents.md)).
Such a change is a change to the circuit's contract, applying to every layout
variant; it does not depend on the layout's crossing style, does not fit a new
capacitance limit to a measured shortfall, and does not waive the ordinary Spec.
A group coupling requirement remains checked if a mirror equality requirement
that previously covered its comparison is removed.
Mirrored pairs deliberately require a physical relationship: a search that
draws those parts another way must change the schematic's requirement too,
even if its simulations pass (see [Symmetry and matching](#symmetry-and-matching)).
Matched groups' levels (see
[Symmetry and matching](#symmetry-and-matching)) are intent: each asks
for properties of the layout, such as dummies at a row's ends from
moderate up, or a common centroid at precise, which more than one
arrangement meets (a quad, or ABBA BAAB in one row). A search varies the
techniques, and the intent bounds it, so that it can't settle on layouts
that are good only by what the spec happens to measure, as the plain pair
above is: the low-offset OTA's pair and load are precise, and its
matching test fails the plain pair on its centroids, 20.2 µm apart on
GF180MCU. Within those bounds, the spec is all that ranks the variants,
so it must state everything else that a search has to respect, area and
power among them: without a limit, the biggest variants tend to win
([sweeps.md](sweeps.md)). Every block's spec bounds its power, and its
area once it has a layout, by measuring the layout that its layout
generator draws ([Specs](#specs)); but few of the limits are budgets
that a use gives, as no README gives a block a floorplan or the
converter a power budget, and most are what the block took when the
limit was set, with a quarter more
([ic/blocks/README.md](../../blocks/README.md#area-and-power)).

[layout_coverage.md](layout_coverage.md) measures how far the vocabulary
has come: each technique, whether a block can state it, and what checks
it. A proposal that adds a technique says which of the four things it
brings and which it leaves for later.

An explicit [routing-construction API](routing.md) now records a chosen physical
structure between circuit requirements and rectangles. Typed Python objects name
terminals, wires, vias, paths and transformed groups. Layers and topology stay
explicit; local spatial orders and point correspondence constrain metric lowering.
The lowering boundary is already placed native geometry. `Layout.place_rows`
provides that geometry from named row declarations, sharing the existing device
builders, body rules and spacing calculation without automatic routing. Row
orientation and minimum gaps are explicit. Automatic rows remains available.
Blocks adopt authored routing one at a time, each with its own matching,
parasitic and electrical qualification against its unchanged spec;
[routing integration](proposals/routing.md) lists which have. Geometry
regression tests and DRC/LVS also protect the routing specimens; those checks
alone do not establish matching or electrical qualification for other blocks or
parameters. Optional
schematic queries now select intended net partners and unique contacts in an
explicit native row; they leave physical choices to layout Python. Geometric
inspection compares route unions and nearby metal in a chosen frame and reports
construction provenance. These diagnostics do not replace extracted electrical
checks. See [routing integration](proposals/routing.md) for the remaining
block-adoption gates.

Some of what the direction needs is in no design yet. Each is to be
proposed on its own, as the plan was
([proposals/rows_scaffolding.md](proposals/rows_scaffolding.md)) and matching is
([proposals/matching.md](proposals/matching.md)):

* **A unit above the row.** Several techniques belong to a group of
  devices rather than to a row or to the cell: a guard ring around a
  mirrored pair, a common centroid in two dimensions with dummies around
  the array, a well only as wide as its rows, a bias group beside the
  core rather than at the ends of the core's rows. A cell has one stack
  of rows across it today, so each of these needs a block of its own,
  which splits the schematic to suit the layout, or can't be drawn: the
  low-offset OTA has four tap rows across the cell on SKY130 where rings
  around its quads were wanted (layout_coverage.md, "One stack of rows,
  each across the cell"). So a plan needs a group of rows, placed beside
  other groups in one cell, for such techniques to attach to. Dummies at
  the ends of a row's diffusion stay the row's.
  [proposals/groups.md](proposals/groups.md) defines the implemented explicit
  `Plan` and `Stack` foundation, retaining serial groups and their
  `columns="clear"` keep-outs. It proposes independent stacks beside stacks,
  including one-row stacks, with their own axes, body regions and declared
  connections. Miller supplies the integration and post-layout measure;
  rings still need a substrate-coupling measure, and the DAC supplies the
  requirements for checked two-dimensional patterns and dummy coverage.
* **Sensitive nets and aggressors.** `Sensitive(net)` and `Aggressor(net)`
  in `intents=` classify local nets for `Spec.coupling`, including bias and
  clock defaults read from port roles. The query measures extracted wiring
  into each sensitive signal, as a signed difference for a mirrored victim,
  or, asked, what reaches each side alone, which moves both alike.
  The Spec explicitly supplies any limit and swing weights; a classification
  alone adds no acceptance target. Stack-local `shield(net, by=...)` flanks
  columns with grounded or supply metal, checked from the drawn cell,
  including each tap-rail connection. Blocks choose it explicitly and sweeps
  measure its coupling and behavioral costs. [proposals/coupling.md](proposals/coupling.md)'s
  first four steps are built: classifications and measurements, stack-local
  column shields, explicit column spacing, and a deterministic default column
  order. Completion prioritizes sensitive units, then unclassified units, then
  aggressors; mirror pairs and twins stay together, and either member's
  sensitivity wins over aggression. The existing kind/reach/name order breaks ties.
  The result is an ordinary Plan whose column order the author can inspect,
  override and retain. Priority adds no physical separation or performance
  guarantee; shields and spacing remain explicit techniques. No cheap coupling
  estimator or scorecard is required. Track spacing and shielding still need
  their own evidence. In the double tail's quad, pins at their edges and
  crossings next to the quad still do more.
* **Techniques by name.** A block's rows state a common centroid as an
  order of places, which a search would vary place by place, mostly among
  orders that are no common centroid, and nothing says which order is
  which technique: a mirrored pair in one mirrored row is a common
  centroid only as ABBA BAAB (proposals/matching.md, finding !40/2). A
  choice that names the technique and its parameters (a cross-coupled
  quad of M1 and M2, a dummy at each end) is what a designer chooses
  among, and what a search should; the rows stay the form that people
  read.
* **Checks from cheap to expensive, and a scorecard.** The spec after
  layout takes minutes per variant (about three for the StrongARM), too
  long for most of a search's variants. A plan validates in milliseconds,
  `finish` checks connections in milliseconds, and the matching test, a
  check of the cell's geometry, takes about a second. So a
  search can drop most variants before DRC, LVS, extraction and
  simulation, by a scorecard of each layout's measures (size, each net's
  wiring capacitance, the symmetry test's worst ratio) weighted by the
  spec's sensitivities to each net's parasitics, which proposals/rows_scaffolding.md
  lists among its later directions.
* **Models of what techniques buy.** SA and SB for each finger in
  SKY130's netlists (proposals/matching.md, "Not yet at all"), so that a
  search sees what dummies gain, not only what they cost. Linear
  gradients across a block are conditions of its spec
  ([proposals/gradient.md](proposals/gradient.md)), which the specs of the
  blocks that its step 5 lists, drawn with common centroids and quads, or
  with plain pairs by choice, bound; second-order profiles, temperature
  gradients and gradients of resistors and capacitors are not yet.

## Simulation

The framework lowers declared requests to canonical SPICE instructions. A small
solver kernel consumes those instructions and model files, and persists validated
waveforms with volatile headers removed. Its dependencies exclude bench, spec
and framework analysis code. Results hold testbench nets, source currents, and
explicitly probed internal nets. Ordered analyses and seeded session grouping
retain their existing circuit and mismatch state. Typed readers interpret the
completed, read-only data. See [simulations.md](simulations.md).

## Tooling

Bazel builds and tests everything. Tools come from pinned sources: ngspice,
KLayout, and Magic and the Tcl it runs in are built from source, netgen comes
from a pinned conda package, and PDKs come from pinned ciel releases. Python
code is type checked with ty and linted with Ruff as part of the build.
