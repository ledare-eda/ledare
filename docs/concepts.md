<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare concepts

Ledare (Swedish for "conductor") is a library and workflow for designing analog
integrated circuit blocks with open PDKs and a hermetic Bazel build.
[agents.md](agents.md) gives a task-oriented reading map. The sections after
Start here describe individual areas in more detail.

## Start here

### The theme: software engineering for IC design

A block is text under version control, with automated checks for its claims. The
same specification runs on its schematic and its extracted layout. Builds,
simulation and extraction are reproducible, so that their results can be cached,
and are designed to run on remote workers with a shared cache. Tools and PDKs
are pinned; a block declares which PDKs it supports, and the framework assumes
none.

This makes a circuit reviewable and testable like software, by engineers and
coding agents. Specs record measurements and margins as well as pass/fail, so
sweeps and optimizers can compare designs through the same checks that qualify
them.

### Blocks

A block is a circuit such as an amplifier, comparator or capacitor array. Its
parts have separate responsibilities:

| Part | Responsibility |
| -- | -- |
| Schematic | State the circuit, drawn or as a script, which the build makes from its parameters and PDK |
| Parameters | State device sizes and implementation choices, per PDK |
| Requirements | State a use's conditions and limits, per PDK |
| Bench | Measure a configured circuit through declared simulations |
| Spec | Check bench measurements against the requirements |
| Layout | Draw the schematic's circuit from the same parameters, as a stick diagram or a procedural layout |

Parameters describe a design. Requirements judge it and stay fixed during a
sweep. A bench can be reused by specs or other benches. A block's verification
is its bench and the spec that its measurements are held to, a target of its own
(`ledare_verification`) that the block names, and that blocks sharing both name
once; as in IC design, verification unqualified is checking a design against its
specification by simulation, where physical verification (DRC and LVS) and
sign-off (everything a design passes before tapeout) are the layout's checks.
The schematic declares intent, such as symmetry or matching. The layout chooses
how to meet it, and independent checks judge the result. See
[Writing a block](writing_a_block.md) for the files and APIs.

## Blocks of blocks

A parent declares the targets of the blocks it uses. Each child's sizes come
from that target, whose own suite qualifies it at those sizes and requirements.
A different size or use is a declared variant. The parent's spec also checks the
assembled circuit as a whole.

Each child draws its own layout and publishes a checked physical interface
(`interface(...)`) independently of its parent, declaring its exported pins,
landmarks, abutment and continuation offers, and parent connection requirements.
The parent places and connects those cells against their published interfaces. A
block without a spec, or that lists a shortfall that a foundry or its use would
reject, of DRC, of a foundry's rule that Ledare checks, or of its spec after
layout, is unfinished, and cannot be used by another block. See
[Blocks of blocks](writing_a_block.md#blocks-of-blocks).

## What block code may not do

Schematics, benches, specs and layouts have no side effects. Simulation work is
declared to the framework; a check reads prepared measurements. This separation
makes computation deterministic and cacheable. Sizing searches and other
open-ended tools live outside block code and exchange protos with it. The build
enforces these boundaries: a block's purity test admits no layout module, as a
block's layout is never Python.

## Schematics

A schematic is a drawing for topology that a person designs, or a script for
structure that follows from parameters, as an array's bits. A drawn schematic is
a file of data, `<block>.schi`: the block's ports, optional block symbol, placed
parts sized by formulas of the parameters, explicit `wires` and `labels` on an
integer grid, and its intents. A script is Starlark, which can call only what
its host gives it. The build reads either in a build action, with no Python of
the block's, so both are pure by construction, and both produce the same fully
elaborated circuit: typed devices and modules with stable content hashes. See
[Drawn schematics](schematic_format.md),
[Schematic symbols](schematic_symbols.md), and
[Schematic scripts](schematic_scripts.md).

A schematic may also publish named ordered collections of related ports with
`port_group(...)`, such as a DAC's bottom plates or a mirror bank's outputs.
Membership is stored on each port (`Port.group`) without changing the module's
port order or adding bus syntax; every member keeps its own net and electrical
meaning. Parent schematics (`child(...).port_group(...)`), procedural layouts
(`port_group(...)` and `instance(...).port_group(...)`), bench source bindings
(`sources_for(...)`), and the schematic, layout and bench viewers all read that
single declaration.

### Symmetry and matching

The schematic declares what must hold; the layout chooses techniques that
satisfy it. Three independent kinds of intent constrain a layout:

- Structural correspondence states which parts are mirror images.
- Geometric matching requires properties such as a common centroid or equal
  device surroundings.
- Electrical matching requires equalities in extracted wiring capacitances,
  resistances or drops.

A pair's mirror relationship and a group's matching requirements say different
things. A ratioed group need not be a mirror pair, and a pair need not be a
matched group. Matching presets collect requirements; they do not predict a
mismatch value. Simulation passing does not waive a structural or geometric
requirement.

[Schematic intents](intents.md) explains declarations, matching presets, ratios,
overrides and inspection of the complete contract.

### Names inside a block

A thing inside a block has one spelling wherever a person writes or reads it: in
schematics, layouts, benches, specs, looks, exceptions files and reports.

- **`/` means "inside"**: `X1/X3/M3` is device M3 of instance X3 of instance X1,
  and `X1/mid` is net `mid` of X1.
- **`.` means "terminal of" or "port of"**: `M1.d` is M1's drain, `X1/M3.g` the
  gate of X1's M3, and `X1.out` instance X1's port `out`.
- **`+` joins a matched group's members**, `M1+M2`, a placed block's `X1/M1+M2`.
- **No name holds a colon.** A colon and a space separate an item from its rule
  or cause in exceptions files and reports, `X1/M1+M2: end_dummies`.

**A block has ports, and a device has terminals.** A block's port is one thing
seen from inside the block and from outside, with one word: `port("out")` is the
block's own, and `port("X1.out")` that of an instance of it, as the dot says. A
transistor, a resistor, a capacitor, a diode and a bench's source are devices,
`term("M1.d")`, `term("VDD.p")`. A part's ports or terminals are its
connections. The block under test and a bench's driver are blocks,
`port("DUT.inp")`, and so is a block that only wraps a device. Where either may
stand, as at a wire's end, the word that isn't the part's is refused with the
one to write.

**A port is what you connect to. A pin is where you connect to it.** A pin is a
piece of a port's metal that a layout offers its parent, and a port has one or
several: `expose(port("vdd"), pins = {"left": a, "right": b})` gives the block's
port `vdd` two, and its parent lands on one of them with
`pin(port("X1.vdd"), key = "left")`. So pins belong to a port, never to a part:
"the pins of X1's port `vdd`", not "X1's pins". A subcell has no schematic and
so no ports, and its pins are of the block's nets,
`expose(net("tail"), access)`.

A net has one name: an identifier, or the terminal or port that names it, the
first of those on it in alphabetical order (`M1.d`). Where a net is asked for,
another of them is refused with the name to write. Through instances a net keeps
the name of the outermost module that has it. See the nets' rule in
[Drawn schematics](schematic_format.md#geometry-wires-and-labels).

A voltage is read where it is named, and a bench's probe and a look's `v` say
which kind of thing that is. `net("DUT/X1/mid")` reads the net, and
`term("DUT/X1/M1.d")` reads at the device's terminal and `port("DUT/X1.out")` at
the instance's port, before layout and after. See
[A terminal's or a port's voltage](bench_format.md#a-terminals-or-a-ports-voltage).

## Specs

A spec states the conditions and measurements to check. Expectations record
values, limits and margins; checks cannot discover more simulation work as they
run. [Benches and specs as data](bench_format.md) gives their format, and
[Declared simulations](simulations.md) how their simulations are planned and
run.

A spec also states facts about its circuit that checks of the layout read, as
hooks that it declares, never found by a name: whether its block has DC states,
and which is typical, where the symmetry test takes its drops; and whether it
switches, and how its use drives it at most, over which the electromigration
test holds its wires. A spec that answers either neither way is refused when its
files are checked, so that a check can't pass for want of what it reads. A block
with a differential pair at its inputs says which of its DC states and
activities hold each input above the other, which puts its whole tail through
one side, or why its use holds neither, so that its balanced state alone is a
choice that a reviewer reads, not an omission.

Monte Carlo measures random device mismatch, reproducibly. A statistic is an
estimate, so its confidence bound is checked against the limit. Gradients model
variation with position across the die, which ordinary Monte Carlo cannot show;
they let a spec measure what a common centroid buys.
[Writing a spec](writing_a_block.md#spec) covers the statistical and gradient
measurements.

The same requirements judge schematic and post-layout results. The resulting
reports support generated qualification tables, margin tracking and
optimization.

## PDKs

Blocks ask a PDK for devices by role, rather than using foundry cell names
directly. The PDK owns design rules, supply ranges, corner names, mismatch setup
and the files for physical checks. Each supported PDK has its own parameters:
sizes do not transfer between processes.

What a PDK doesn't publish, Ledare estimates where anything gives a basis, in a
file of its own apart from the PDK's, so that a gap is a named figure rather
than a silent zero: a search meets it in what it ranks by. Every result that
rests on an estimate names it and how far to trust it, so that no one mistakes
it for the foundry's. A block that judges an estimate wrong for it declines it,
or gives its own figure in its place, with a reason, which its results name too.

## Layout

A layout draws the circuit that its schematic declares. A leaf block's rows and
routing are the layout IR: the rows' declarations, which native placement turns
into device terminals, and the routing on those terminals, wires, layers,
connections and local orders, with the statements of techniques. A stick diagram
states the IR in a text of its own, for every variant of a leaf block, which
people and agents read and write. A procedural layout, a Starlark script, builds
the same IR by a program, for what a diagram cannot state, as routes that the
sizes choose between. The block's BUILD names either, and the framework draws it
in build actions, with no Python of the block's, as data that the block's checks
and its parents read. The lowering sizes and places the IR by the PDK's rules,
preserving its topology. A block's layout is a diagram or a script, one of them,
never Python: each places its children in rows of cells and states its passives'
rows, and what neither can state yet is a gap of theirs to close.
[Stick diagrams](stick_format.md), [procedural layouts](procedural_layouts.md),
[the lowering](lowering.md) and the [layout guide](layout.md) describe the
respective APIs.

Every shape has a net. Connection checks catch shorts, opens and conductors that
connect nothing while a layout is made; DRC, LVS, geometric matching, extracted
electrical checks and the post-layout spec check different properties. Optional
golden hashes (`layout_golden`) can pin what a layout draws so geometry changes
are visible in review.

## Where layout is going: techniques stated, not drawn

The direction is a vocabulary in which a block states layout techniques as
choices that an agent can explore alongside device sizes. Intent belongs to the
schematic; a technique is the layout's way of meeting it. A technique needs four
things before a search can choose it:

1. A way to state the choice.
2. A library rule that draws it.
3. An independent check that the drawn cell implements it.
4. A reward in the spec's physical model, or schematic intent that requires it
   until that model exists.

A search keeps what its checks reward. For example, geometric intent can require
dummies even when simulation has no model of the effects they control.
Functional performance and cost limits still belong to the spec.
[Layout coverage](layout_coverage.md#direction) develops this direction and
records the vocabulary's capabilities and gaps.
