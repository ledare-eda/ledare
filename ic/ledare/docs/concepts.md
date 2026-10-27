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
* **The workflow scales like a software build.** Specs are ordinary Bazel
  tests, and the design aims at running simulations on Bazel's remote
  workers with a shared cache: the tools don't depend on where they are
  installed, so their actions can be cached across machines.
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
datasheets and the optimizer. Specs are used by `bazel test`, sweeps,
datasheets and the optimizer.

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

A parent that needs a block at other sizes than its own declares a variant
of it, with the requirements of its use
([writing_a_block.md](writing_a_block.md#variants)). A block without a
spec, which nothing can judge, or one known to fail its spec post-layout,
can't be used by other blocks, so that building on an unfinished block
can't hide what it lacks.

### What block code may not do

Block code may compute whatever it needs, but it has no side effects (see
"Conventions" in AGENTS.md); simulation is declared through bench
measurements, which the framework runs before their checks. So every
generator is a pure function, whose output can be hashed and cached, every
simulation can be memoized and parallelized by the framework, and the mental
model of a block stays small. Work that is genuinely open-ended (sizing
optimizers, device characterization, datasheet rendering, exploration)
belongs in tools that read and write protos, not in blocks. Lints and tests
in the build enforce this, not convention.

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

Either form produces one representation (`ic/ledare/circuit/circuit.proto`),
which everything downstream consumes: fully elaborated modules of typed
devices, in integer nanometers, with a stable content hash.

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

A matched group's members, two or more, are parts of one kind, each a
whole number of one unit: MOSFETs of one polarity, cell, finger width and
length (a member is its fingers times its multiplier, in units); PDK
resistors or capacitors of one cell and size; or instances of one module.
So a group states a ratio as well as a match: an OTA's tail is
`tail_ratio` units of its bias diode, and a mirror bank's reference diode
and four outputs are 2 : 2 : 2 : 4 : 8 units. A part may be in more than
one group, at different levels.

The standard matching presets say how well: minimal, moderate or precise, the grades
by which Hastings (*The Art of Analog Layout*) sorts matching. Here a
preset emits a set of layout requirements rather than a mismatch, each asking
for everything the one below it does, because a layout can be checked for
the techniques it uses but not against a mismatch without a model of what
the layout does to it:

| Level | For | Asks of the layout |
|---|---|---|
| minimal | Devices whose mismatch is a small part of the block's error: bias and tail mirrors, cascodes, switches | Unit devices drawn alike, gates in one direction, next to each other |
| moderate | Input pairs of amplifiers whose spec limits the offset, mirrors that set ratios, loads, latches, switches whose mismatch is a fair part of an offset | Also: interdigitated or common centroid, the same current direction, dummies at the ends, the same diffusion lengths, the same metal over each member |
| precise | Input pairs of comparators and low-offset amplifiers, references, a DAC's current sources and capacitors | Also: a common centroid whose members have equal second moments (a quad, or ABBA BAAB in one row; a one-row ABBA is moderate's), a compact array, the same well edges, no unrelated metal over the gates |

[Schematic intents](intents.md) shows how a schematic declares them, the
helpers' overrides, and how to inspect what a block's intents add up to.

The pairs and the groups say different things, and a block may need
both: a pair says which parts the layout draws as mirror images, which
the symmetry test needs to know which nets to compare; a group says how
well its members must match. A ratioed mirror is a group that no row
mirrors, and a mirrored pair needn't be in a group.

Mirrored pairs are a structural requirement beside the circuit, independent
of the layout that implements it. The layout's rows check the declared
relationship cheaply, the symmetry test checks the extracted parasitics,
and the spec checks the circuit's behaviour. Passing simulation does not
waive the structural requirement: it covers only the effects and conditions
that the models and spec include. The layout chooses the axis, finger
arrangement, spacing and routing within that requirement.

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
See [Declared bench measurements](simulations.md) for the API and BUILD
controls.

Conditions combine with `*`. `MonteCarlo(declaration, samples=100)` supplies an
ordered population of prepared benches for a statistic, and
`Gradients(declaration)` supplies all sixteen signed gradient cases. The check
reduces complete populations with its original sample counts, seeds and units.
Expectations record values and margins instead of aborting at the first failure.
A statistic of samples is an estimate, so `expect` checks its confidence bound
(`sigma`, `mean`): a margin that the samples can't support fails rather than
passing by luck. Each device's random values depend on the sample and the
device alone, not on where the netlist lists it, so a layout change that keeps
a device keeps them, and the samples before and after layout differ by what the
layout does, to first order (a device's units, alike and in parallel, may
exchange their values).

Monte Carlo mismatch doesn't depend on where a device is, so it can't
show what a common centroid buys; a gradient across the die can. Under
`Gradients`, each finger is shifted by its place in the block's drawn
cell, and a spec bounds the change per unit of gradient at the gradients
that `ic/blocks/process.py` assumes for every spec
([writing_a_block.md](writing_a_block.md#gradients-across-the-die)).

What a use requires, the conditions under which the spec measures (the
inverter's 10 fF load) and the limits that it holds the measurements to,
are data beside the parameters: a requirements message per block, with a
textproto per PDK whose comments say where each value comes from, which
the spec reads as `self.requirements`. How a test measures, and the
physical checks of the circuit, stay in the spec's code. A sweep varies
the parameters and keeps the requirements.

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

A layout generator draws the block's layout with Ledare's layout layer
([layout.md](layout.md)), from the schematic, whose sizes it takes. Its
transistors are placed in named rows (`Layout.place_rows`) and routed
from [routing pictures](pictures.md): drawings of the wires on the placed
rows, which say which contacts join which track, where columns rise and
what lies beside what, but no distances. A picture expands into authored
routing ([routing.md](routing.md)), typed wires and vias that the
lowering sizes and places by the PDK's rules, without choosing a
topology, a layer or a detour. Pictures are a block's default layout
wherever they can state its routing; authored routing written in Python
is a complement for what they can't, and the rows engine (`Layout.rows`),
which routes automatically and whose routing authored routing is to
replace, draws the blocks not yet ported; its decisions are a *plan*,
data that a block may edit or write in full
([layout.md](layout.md#plans)). The blocks inside are placed with their
own layouts, and PDK resistors and MIM capacitors drawn at their sizes,
resistors that stand among the rows in rows of their own, which pictures
route too.
Every shape carries its net, so `finish` checks the connections as the
layout is made; then DRC, LVS, extraction and the spec on the extracted
netlist check it, and a golden test pins what the generator draws at the
block's own parameters.

## Where layout is going: techniques stated, not drawn

Designers lay out a block by known techniques: mirror symmetry about an
axis, common centroid, interdigitation, dummies, the way two nets cross,
where the pins go, keeping other nets' metal off matched devices, guard
rings. A block states some of them today, in its pictures or its rows'
plan, draws others with shapes, and can't do others at all
([layout_coverage.md](layout_coverage.md) lists them).

The direction is a layout vocabulary in which a block states which
techniques it uses instead of drawing shapes that follow them. It is to
cover most of the variations of a circuit that are useful in practice,
though not everything that shapes can draw; shapes stay available for the
rest.

The aim is design led by agents. A block offers its alternatives as
choices in its parameters, as the Miller OTA does for where its second
stage stands (`second_stage`), and a sweep compares them after layout, as
its composition sweeps do. An agent can then explore a block's design
space by making those choices, sizes and techniques together, perhaps
with a solver that writes plans. This is how Ledare means to reach
automated analog design. ALIGN and MAGICAL instead infer constraints from
a netlist and leave placement and routing to an algorithm, so that a
designer's constraints mean something only relative to the algorithm's
other choices. In BAG, each generator places and routes by its own code,
a technique that other blocks can't choose and that nothing but the spec
checks.

So every technique that the vocabulary gains comes with four things:

1. **A way to state it**: a statement, which is a choice in a picture or a
   plan, or a call of the layout API, in the terms designers use, and
   which a block sets through its parameters.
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
rewards: dummies cost area, and nothing here models what they even out
(the etch at a row's ends, and the stress that depends on the diffusion's
length, which no netlist gives the models). A cross-coupled quad costs
wiring, and its reward is the offset per unit of gradient, which a spec
measures under `Gradients` ([Specs](#specs)) and which can fall short of
its cost, as the comparators' plain pairs show (their READMEs' "Plain pair
or quad").

Each word has one role: a *technique* is what designers do (a common
centroid); a *statement* is how a block says it uses one; a *rule* is the
library's, which draws a statement; a *check* is made from the drawn cell
and says whether the layout does what was stated or what intent asks for;
and *intent* is what the schematic says must hold. A technique may come in
with fewer of the four, for blocks to choose by hand, and is compared by a
sweep once a block chooses it; a search should choose it only once it has
all four. [layout_coverage.md](layout_coverage.md) says what each
technique has, and what the direction still needs; a proposal that adds a
technique says which of the four things it brings and which it leaves for
later.

Intent and technique stay apart: the schematic says what must hold, and
the layout's techniques say how. A search varies the techniques, and the
intent bounds it, so that it can't settle on layouts that are good only by
what the spec happens to measure: the low-offset OTA's pair is precise,
and its matching test fails a plain pair in its place, which its spec
passes on GF180MCU. Within those bounds, the spec is all that ranks the
variants, so it must state everything else that a search has to respect,
power and area among them.
