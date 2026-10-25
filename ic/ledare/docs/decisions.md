# Ledare design decisions

These are the decisions that every change to Ledare must respect. Each
states a decision, why it was made, and what was rejected. The decisions
that matter only within one area, and the full entries that some of these
summarise, are in [decisions/](decisions/), a file per area. Read an area's
file before changing that area:

| File | Covers |
|---|---|
| [schematics.md](decisions/schematics.md) | The circuit format, schematics, and intents: symmetry, matching and coupling declarations |
| [netlists_and_simulation.md](decisions/netlists_and_simulation.md) | Netlisting, the simulator, and how bench measurements, Monte Carlo and gradient cases run in Bazel |
| [specs.md](decisions/specs.md) | A use's requirements, what a spec bounds (area, power, delay, offsets under gradients), its operating point, sweeps |
| [pdks_and_tools.md](decisions/pdks_and_tools.md) | Where PDKs come from, how the EDA tools are built and run, type checking of scratch code |
| [layout_library.md](decisions/layout_library.md) | The layout library: cells, layers, passives, hierarchy, pins, composition and supplies, GDS, golden tests |
| [verification.md](decisions/verification.md) | DRC, LVS, extraction, post-layout specs, the symmetry and matching tests |
| [authored_routing.md](decisions/authored_routing.md) | Authored routing on placed terminals, and native row placement |
| [rows.md](decisions/rows.md) | The automatic rows engine: pictures, plans, its routing, groups and composition |
| [blocks.md](decisions/blocks.md) | Rules that every block's design follows, then decisions that one block's design needed |

A new decision goes in its area's file, with the reason and the rejected
alternatives. It goes here too, in a few lines, only if a change anywhere
in Ledare could go wrong without it. Most decisions don't: one that matters
only within one area or for one block never goes here, and a test's size, a
timeout or a block's adopting a technique needs no entry at all. See
"Recording decisions" in AGENTS.md.

## Language and formats

**Python for block code.** Generators, benches, specs and layout
generators are Python. Layout generators were first written with glayout,
the only primitive library covering both SKY130 and GF180MCU, which is
Python; Ledare now draws layouts itself (see Layout), still in Python. Writing
some block parts in a second language would give every block two mental
models. Python also brings numpy and scipy for benches. Tools that only work
on Ledare's data (protos in and out) needn't be Python: the schematic parser
is Rust.
*Rejected:* Starlark with a Rust host (purity by construction, but we would have
to build the numerics and the layout library ourselves); Rust for block code
(strong typing, but no layout ecosystem and heavy for circuit authoring).

**A `.bzl` file of blocks' values holds data and simple composition,
never sizing logic.** A value that several blocks' BUILD files share,
such as the SAR ADC's budget (`ic/blocks/cdac/requirements/sar_adc.bzl`),
is a constant there, in the `requirements/` directory of the block whose
use it states; sizing is Python block code, which the build checks.
Details: [blocks.md](decisions/blocks.md).

**Strict scope, enforced by the build.** Block code may compute anything but
has no side effects. This is enforced with an import allowlist, banned calls,
a dependency firewall, determinism tests, and ty type checking in strict mode.
*Rejected:* relying on convention.

**Allow block authors to import the public routing package.** The purity boundary
admits exactly `ic.ledare.layout.routing` and `ic.ledare.layout.routing.pictures`,
alongside `layout.layout`; the routing `Path` is a routing object, not a filesystem
path. Internal layout imports and filesystem `Path` remain forbidden. *Rejected:*
allowing all layout internals, or making block authors bypass the purity check to
use the supported construction API.

**Tests of Ledare that need real blocks are in ic/framework_tests.**
Dependencies run from `ic/framework_tests` to `ic/blocks` to `ic/ledare`,
tests included, which visibility enforces. A block's package holds what a
production block would have, so that the blocks stay examples, and a test
that checks Ledare on a block (explain, edit invariance, what the rows
engine or the lowering completes, the block's layouts at sizes that no
block declares) is a framework test; Ledare's own
fixtures copy no block. *Rejected:* tests in
Ledare that depend on blocks; framework tests in the blocks' packages;
Ledare fixtures that copy a block; the package inside `ic/blocks`.
Details: [blocks.md](decisions/blocks.md).

**Tests and binaries read a block's parameters and requirements from its
testonly library, `:<name>_parameters`**, typed by its generator and
spec, which reads its built `:<name>_<pdk>_parameters` and
`_requirements`, never the files in its package, which aren't what its
targets use once values merge over them. Details:
[blocks.md](decisions/blocks.md).

**Protobuf for every file format.** Textproto where humans read or write it,
binary otherwise. Typed schemas catch mistakes at the boundaries between
components and allow components in different languages.
*Rejected:* JSON and YAML.

**Block parameters and requirements use protobuf editions, not
proto3.** Editions let a parameter or a requirement declare that it is
required (`LEGACY_REQUIRED`, checked when its file is loaded) or has a
default (`[default = 1]`). In proto3 an
unset number reads as 0, which forced `p.fingers or 1` in generators and
silently turned an explicit 0 into 1. Required fields make evolving a message
harder, but parameter files are written for one version of a block. The
framework's internal protos stay proto3.

**The layout engine stays in Python until its model holds.** Its concepts
still change, and in Python a block's author can read and step through the
code that draws the block. Its geometric core moves to Rust, whole, behind
PyO3, once its model has held through several new blocks, once searching
over layouts needs the speed, or once its bugs keep being of the kind that
types catch. So that the port stays mechanical, gated by the golden hashes,
the engine's stages stay functions of plain data. *Rejected:* Rust for part
of the engine (the geometry would exist in both languages, kept in step); a
subprocess per call, as the parser is (layout code calls the core many
times per block); staying in Python for good (a search over layouts needs
the speed). Details: [layout_library.md](decisions/layout_library.md).

## Schematics and circuits

**Our own circuit schema, modeled on VLSIR.** VLSIR's structure is right: a
package of modules referenced by name, ports in order, connections by port
name. But its devices are untyped key-value parameters with string
expressions. We keep the structure and type the devices.

**Fully elaborated circuits.** No parameters or expressions in the circuit;
generators do the computation. This keeps hashing exact, netlisting trivial and
LVS straightforward. Sweeps and Monte Carlo belong to simulation requests.

**Geometry in integer nanometers.** Avoids floating-point noise in netlists
and hashes, and makes off-grid sizes detectable before DRC.

**MOSFET width is stored per finger.** The circuit's `finger_width_nm` is the
width of one finger, which is what layout draws and keeps every finger on the
grid. In SPICE netlists for both SKY130 and GF180MCU, `w` is the *total* width:
netgen matches two extracted 2 µm fingers against `w=4 nf=2`, and reports
property errors for `w=2 nf=2`. The netlister writes `w = finger width × nf`.

**Ideal elements only in testbench modules.** Validation rejects them in
manufacturable modules, including through instances.

**ASCII drawings for hand-designed cells, code for generated structure.** Both
produce the same circuit representation. Drawings are readable for humans in
a way connection lists are not; generated structure (arrays, binary weighting)
is clearer as code.
*Rejected:* code only (hard for humans to follow even for small cells).

**A block's parameters contain the parameters of the blocks inside it,
which the build fills in from their targets.** A parameter message has
fields of the inner blocks' parameter types (a buffer's `first` and
`second` are `InverterParameters`), so required fields are checked at every
depth and a sweep or an optimizer sees every size. A parent names each such
field's block, a target, in `children`; its `<name>_<pdk>_parameters` fills
the field in from that target's built parameters, which the parent's own
files may not set, and every block's `<name>_<pdk>_children` test fails if
its schematic or a bench places another block's module at parameters that
no child has, so that every cell placed is one that its own tests check. A
module of the block's own code is its own.
*Rejected:* a generator that computes another block's parameters (no target
checks the cell that it places); block code that reads the inner block's
files (file I/O). Details: [schematics.md](decisions/schematics.md), "A
parent names its children's targets, ...".

**Every use of a block depends on a declared target, whose whole suite
runs at that use's parameters and requirements.** A parent names a block's
target, or a variant of it, as each child; sweeps, scratch code and tests
of a layout generator at other sizes aren't uses. *Rejected:* a qualified
grid of parameters; children at unqualified parameters. Details:
[blocks.md](decisions/blocks.md).

**A block at other sizes, or for another use, is a variant of it; another
block only where its measurements or layout differ.** A `ledare_variant`,
in any package, merges its parameters and requirements over the block's
and runs the block's whole suite; outside the block's package it may set
only the parameters that the block exposes, `(ledare.variant)`, its public
API. *Rejected:* a block per size (each restates the block's entry
points); every field settable from any package. Details:
[schematics.md](decisions/schematics.md) and
[blocks.md](decisions/blocks.md), "A variant is made from its block's
target, ...".

**A schematic states what must hold as intents, which expand before
hashing.** Structural correspondence (`Symmetric`, `Mirrored`), geometric
matching (`CommonCentroid`, `EndDummies`, ...) and electrical matching
(`ParasiticSymmetry`, `WiringDropMatch`, `EqualCouplingPerUnit`) are
independent intents, declared in `intents=` or with
`Netlist.add_intents`. The helpers `minimal_match`, `moderate_match` and
`precise_match` emit the usual bundles, by Hastings's grades of matching,
and their `electrical=` replaces only that helper's electrical
contribution. Everything expands into explicit properties in the circuit
proto before hashing; checkers consume those, and never infer intents
from a grade. Intents combine by union, whatever the order of
declaration, and a declaration narrows only its own contribution:
`ParasiticSymmetry(exclude_capacitances=...)` names its exceptions, and
can't remove what another declaration requires. Provenance
(`Block.intents`, `describe_intents()`) stays out of the hash.
*Rejected:* electrical intents implied by pairs and grades;
last-declaration-wins overrides and global removals (order-dependent, and
they can erase another declaration's intent); hashing provenance
(equivalent contracts would name different circuits). Details:
[schematics.md](decisions/schematics.md); usage: [intents.md](intents.md).

**Intent is the schematic's; techniques are the layout's.** The schematic
says what must hold, and the layout chooses how. `Symmetric` pairs are a
symmetry of the circuit, which validation checks before there is a layout.
`Mirrored` pairs are alike parts that the layout must draw as mirror images
in a circuit that isn't symmetric about them (an OTA's current-mirror
load). Both are structural requirements: a layout must draw them so (rows
with an axis are checked against them, and, where declared,
`ParasiticSymmetry` compares their parasitics), and passing simulation
doesn't excuse another relationship, as the models and conditions need not
cover every effect that the structure protects against; accepting another
relationship changes the schematic. A matched group is two or more parts of
one kind and one unit, so that it states a ratio as well as a match, and
its geometric requirements are techniques that a check finds in the drawn
cell, not a mismatch figure, which a layout can't be checked against
without a model of what the layout does to it. *Rejected:* deriving pairs
from a layout's axis (a symmetry is the circuit's, checked before there is
a layout); inferring groups from the circuit (alike parts needn't match,
and no level can be inferred) or from a layout's rows (they are what is
checked); a mismatch target per group; groups and simulation instead of
pairs (groups don't give the mirror map of distinct nets). Details:
[schematics.md](decisions/schematics.md).

**Every block declares the matching that its circuit needs, by each group's
role, and lists what its layout falls short of.** A block whose parts must
match declares them at the preset that the group's role and the block's
target ask for: precise for comparators' input pairs, the pairs and loads
of amplifiers held to a low offset (the low-offset OTA's, the folded
cascode's and the Miller OTA's), and a DAC's sources; moderate for other
amplifiers' input pairs and loads whose offset the spec limits, latches,
loads, ratioed mirrors and switches whose mismatch is a fair part of an
offset; minimal for tail and bias mirrors that set only a current, cascodes
and reset switches. A layout that falls short lists each rule in
`known_mismatches`, with a reason of its own. A spec with a DC operating
point names it (`Spec.operating_point`), so that its groups' wiring drops
are checked; a block without one lists the drops as unchecked in
`known_mismatches`. *Rejected:* presets lowered to what a layout meets (the
tests would pass and say nothing of what the layout lacks). Details:
[blocks.md](decisions/blocks.md).

## Specs and simulation

**Arrange-Act-Assert specs with recording expectations.** Specs look like unit
tests, but conditions are declared on the test and `expect` records value,
limit and margin rather than aborting. The output is a `SpecReport` proto.
*Rejected:* plain asserts (pass/fail only, no margins); specs as a list of
data-only objects (too weak for conditions, statistics and functional checks).

**Bench measurements declare their solver work before checks run.** Specs
name bench factories and typed measurement calls in `@spec(benches=...)`;
checks receive prepared benches, can't start a simulation, and fail on an
undeclared call. Bazel plans the requests and runs each distinct solver
session as an action of its own, keyed by canonical protobuf requests and a
small circuit-independent kernel, so that identical requests share one
action, and editing framework, bench or spec Python doesn't invalidate
them. Adaptive measurements are bounded Step/Done transitions with explicit
protobuf state. Each circuit and PDK then has one check target.
*Rejected:* replaying specs to discover their requests (repeats arbitrary
computation); request pools per method or shard (duplicate solver work);
full framework runfiles in solver actions (defeats caching). Details:
[netlists_and_simulation.md](decisions/netlists_and_simulation.md); usage:
[simulations.md](simulations.md).

**Results are reproducible, Monte Carlo and extraction included.** A build
action that isn't deterministic gives different results on another machine
or after a cache eviction, with nothing changed. Monte Carlo sample k has
seed k, set with `setseed` before `mc_source`, so that a sample doesn't
depend on the session it runs in. Ledare's Magic is patched so that
extraction writes the same netlist in every run, and tools run in UTC.
Nothing in a layout's golden hash depends on the order in which it was
drawn or on `PYTHONHASHSEED`. Details:
[netlists_and_simulation.md](decisions/netlists_and_simulation.md),
[verification.md](decisions/verification.md),
[pdks_and_tools.md](decisions/pdks_and_tools.md),
[layout_library.md](decisions/layout_library.md).

**What a use requires of a block is data, which its spec reads.** The
conditions and limits of a use (a load, a delay, an area) are a message
beside the block's parameters message, with a textproto per process
(`requirements/<pdk>.textproto`, `ledare_block`'s `requirements_files`,
over which its `requirements` merge), checked when built. The spec
declares both types, `Spec[InverterParameters, InverterRequirements]`,
and reads
`self.requirements`. What a use sets is a requirement; how a test
measures, and the physical checks of the circuit, stay in the spec's
code. A sweep varies parameters only. Every block with a spec declares
a message of its own; one that has moved only some of its limits says so
in its comment. *Rejected:* limits in the parameters message (a sweep
would vary them); constants of the spec (another use would need another
spec). Details: [specs.md](decisions/specs.md).

**Optimizers live outside generators.** Sizing is an external optimization over
the parameters a block declares, using spec margins. Generators never simulate.
*Rejected:* BAG-style design scripts encoding a designer's procedure.

**Sweeps run the block's own spec, through layout.** A sweep checks
variants of a block's parameters, textproto merged over its parameter
file, with the spec's tests at all their conditions and the block's
requirements, before and after layout, with DRC and LVS, or for a block
without a layout, before layout only. Exploring the StrongARM by hand showed why: five
hand-picked conditions missed the real worst one, and without LVS, a layout
whose n-well wasn't connected to the supply looked 10 % faster than it was.
*Rejected:* a sweep with its own conditions or figures of merit (they would
drift from the spec); a Bazel target per variant. Details:
[specs.md](decisions/specs.md); usage: [sweeps.md](sweeps.md).

**A block may lack a spec; then nothing may use it.** A block without
one, as work before its spec (`dac_comparator`), has the checks that need
no spec, but no spec checks, requirements or sweep, and as nothing can
judge it, its `name` and its GDS fail to build, and no variant or parent
may name it. The cost: a demo block without a spec passes
`bazel test //...`. *Rejected:* a status that says so
(`work_in_progress`), where the missing spec decides. Details:
[specs.md](decisions/specs.md).

**Every block's spec bounds its power, and its area once it has a
layout.** A sweep or a search ranks
variants by the spec alone, and without limits on what a variant costs, the
biggest variants tend to win. Area is the size of the layout that the
block's layout generator draws (`self.layout_size()`), measured alike
before and after layout, and its limit comes with the layout; until then
a sweep of a block without one ranks variants without an area cost, which
is acceptable for work that isn't silicon-ready. Power is a fixed limit on what the bench measures
(supply current, or energy per cycle, the clocks' included), as a limit
relative to the parameters moves with the variant it should bound. A limit
comes from the block's use where it gives one, else from the current that
the design is for, with 10 % more, else from what the block took with a
quarter more, which the limit's comment says, in the block's requirement
files, or in its spec, for blocks not yet moved. Costs have fixed labels
(`area`, `supply_current_budget`, `energy_budget`, ...). *Rejected:* no
limit where no use gives one; limits relative to the parameters; area
measured only by the spec test after layout (a cell that outgrows its
limit would show only after DRC, LVS and extraction); an area measure
before there is a layout (a second measure with another meaning); an
area test that a block without a layout passes (vacuous). Details:
[specs.md](decisions/specs.md).

**Gradients across the die are conditions of a spec, which bounds what
changes per unit of gradient.** Monte Carlo mismatch doesn't depend on
where a device is, so it can't reward a common centroid. A gradient
condition shifts each finger's threshold or current factor by its place in
the block's drawn cell. Neither PDK publishes a gradient, but a small one
moves a measurement in proportion to it, so a spec measures the figure per
unit of gradient, worst over directions, and bounds it by a tenth of its
budget over the gradients that `ic/blocks/process.py` assumes for every
spec. *Rejected:* gradients as random variables in Monte Carlo; a gradient
size per PDK in its descriptor (the PDKs publish none, and the size is the
design's assumption); each spec assuming its own. Details:
[specs.md](decisions/specs.md).

## PDKs and tools

**Devices by role.** Blocks ask the PDK for a device class (`core`,
`thick_oxide`, ...) instead of naming cells. Escape hatch: a block may use a
PDK-specific cell by name, and then declares that it only supports that PDK.

**PDK selection per target, not a global flag.** One `bazel test //...` covers
all PDKs, and each PDK's results are cached independently.

**SKY130 and GF180MCU from the start.** Two PDKs keep the framework honest.
GF180MCU uses the same tools but differs in voltages, metal stacks and model
library structure, which exposes hidden assumptions.

**Corners vary MOSFETs only.** The standard corners ("tt", "ff", "ss", "fs",
"sf") mean the same on every PDK: MOSFET process corners, with resistors and
capacitors typical. This is how SKY130's corner sections work; GF180MCU's
descriptor follows it. Resistor and capacitor corners will be a separate
dimension of conditions.
*Rejected:* tying passive corners to MOSFET corners (GF180MCU's "ff" would then
mean something different from SKY130's).

**Mixed corners are named NMOS first.** "fs" is a fast NMOS with a slow PMOS
on every PDK. SKY130 names its corner sections the other way around, so its
descriptor maps "fs" to its "sf" section and vice versa.

**Every tool and PDK is pinned and hermetic.** PDKs come from ciel
releases, pinned by open_pdks commit, the same files for simulation, DRC
and LVS. Bazel builds ngspice, Magic (with Tcl, without Tk) and KLayout
(without Qt) from source, and installs netgen from a pinned conda package,
relocated so that the result is the same on every machine. No
host-installed EDA tool is used, so that actions can run remotely and
share a cache. *Rejected:* containers or Nix on the host; tools by absolute
path outside Bazel's inputs; gdsfactory's PDK packages. Details:
[pdks_and_tools.md](decisions/pdks_and_tools.md).

**Linux only (for now).** netgen has no native macOS arm64 builds.

## Layout

**Ledare draws layouts itself, and layouts are data.** A layout is a cell
of rectangles on named layers, each with its net, in integer nanometers
(`ic/ledare/layout/cell.proto`), which the framework writes to GDS.
Primitives are drawn from rules in the PDK's descriptor, on Ledare's layer
names (`m1` is the first metal on every PDK), so that one implementation
draws every PDK. *Rejected:* glayout, which Ledare used at first (no shared
diffusion, rules that disagreed with the signoff decks, and ports joined by
strings, whose mistakes showed only in DRC and LVS); gdsfactory 9 or
kfactory (global PDK state, and layouts that are objects, not data); BAG3;
Layout21 and Substrate (Rust, without a Python API for block code).
Details: [layout_library.md](decisions/layout_library.md).

**Every shape has a net, and layouts are checked by net as they are made.**
`Layout.finish` checks that shapes connect as their nets say (shapes on one
layer that touch, cuts joining the layers they overlap), and reports shorts
by the two nets' names and where they touch, and opens by the net's pieces.
It takes milliseconds and points at the code that drew the shape; DRC and
LVS, which decide, report Magic's and netgen's view a minute later.
*Rejected:* only LVS; KLayout's LayoutToNetlist (it reports clusters of
shapes rather than which nets meet, and needs a KLayout layout).

**Generating a layout needs no PDK files.** The rules layouts are drawn
with are in the PDK's descriptor; PDK files are only read by DRC and LVS. The
layout action depends only on the descriptor, which keeps it small and
cacheable. That the descriptor's rules agree with the pinned PDK is what DRC
checks.

**A layout is a cell per module, made from the parameters its schematic was
made from.** A cell is named after its schematic module, which is also the
LVS reference subcircuit's name, so a layout can't be checked against the
wrong schematic. It is flat except for the blocks it places, whose cells
their own layout generators make from the parameters that their schematics
were made from, so that the GDS hierarchy is the circuit's: LVS reports an
error in the block it is in, and a block used many times is drawn once.
*Rejected:* flattening everything (LVS errors would no longer say which
block they are in); passing the parameters to `Layout.instance` again
(written twice). Details: [layout_library.md](decisions/layout_library.md).

**A block may lack a layout**, as work that isn't silicon-ready: it then
has the checks before layout, and its sweep stops before layout. A variant
of one states `has_layout = False`, and a parent with a layout needs
children with layouts. Details: [blocks.md](decisions/blocks.md).

**A child's layout never depends on its parent.** Its pins are where its
own layout puts them, at places that its parameters may state, before any
parent exists; a different arrangement is another block, sized for the
consumer that needs it. The parent adapts locally, moving and mirroring the children so
that their pins meet, by abutment where they line up, or routing between
them, solving only its own routing. Nothing is solved across the
hierarchy. A cell that abuts its neighbours states it and keeps a margin
from those edges, so that two neighbours' shapes are as far apart as the
rules want. *Rejected:* a parent choosing where a child's
pins go (the cell would no longer be drawn once, from its own parameters,
nor be the one its own tests check). Details:
[layout_library.md](decisions/layout_library.md), "Composition".

**Layout techniques are to be stated, not drawn, each with a rule, a check
and something that rewards it.** The layout vocabulary grows so that a
block can state most of the techniques that designers use (mirror symmetry,
common centroid, dummies, crossings, pin placement, guard rings), and a
block offers its alternatives as choices in its parameters, which a sweep
compares after layout, so that an agent can explore sizes and techniques
together. Each technique comes with a way to state it; the library's rule
that draws it; a check, made from the drawn cell, that the layout does it;
and something that rewards it: a model in simulation, or until there is
one, intent in the schematic that asks for it. A technique may come in with
fewer of the four, for blocks to choose by hand; a search chooses it only
once it has all four. *Rejected:* inferring constraints from the netlist
and leaving placement and routing to an algorithm (ALIGN's and MAGICAL's
way: a designer's constraints then mean something only relative to the
algorithm's other choices); a designer's procedure as code (BAG's: a
technique that no other block can choose, and that nothing but the spec
checks); shapes as the space that agents explore (too large, and nothing
checks what a shape is for). Details:
[layout_library.md](decisions/layout_library.md); the direction:
[concepts.md](concepts.md#where-layout-is-going-techniques-stated-not-drawn).

**Routing is authored on placed terminals, and automatic routing is to be
rebuilt on top of it.** The rows engine routes automatically, tuned by
editing its plan, but its routing was often inefficient, and neither fixes
nor more ways to tune it made it good (!101). `ic.ledare.layout.routing`
instead records a chosen construction: layout Python names terminals,
wires, vias, paths and transformed groups by typed objects, not
coordinates, and states their topology, layers and local spatial orders
explicitly. Lowering sizes and places that construction on already placed
geometry (`Layout.place_rows` for transistors) by the PDK's rules, and
checks its modelled clearances: it never chooses a detour, a layer or a
topology. Placement reserves no routing space beyond its explicit gaps, and
lowering can't move rows, so a construction that doesn't fit fails, for its
author to change the routing or the gaps. Reflecting a construction is a
geometric constraint, not a claim that its parasitics match. Intents may
help select what to route (`MatchedNets`), optionally, without making
physical choices. Higher-level helpers, including ones that take hints from
intents, and a quick automatic default are to be built on this API. Blocks
adopt it one at a time, each qualified against its unchanged spec, and keep
their existing generators (`Layout.rows` for transistor rows) until then.
*Rejected:* further tuning of the automatic router; topology search inside
lowering; a joint placement and routing solver before a concrete need;
adopting blocks without their own qualification. Details:
[authored_routing.md](decisions/authored_routing.md); usage:
[routing.md](routing.md).

**Golden hashes pin what every layout generator draws.** Each block's
golden test (`:<block>_layout_golden`) draws its layout on every PDK of
its own parameters, an entry each: every use of a block is to be a
declared target, so a size that no target declares needn't draw. What
layouts draw at other sizes is Ledare's to know: `ic/framework_tests`
pins the picture layouts' size variants (one more finger, twice the
fingers, each half as wide, or twice the length), and the rows engine and
the routing library
pin their own specimens. Each is a file of hashes of a canonical form,
checked in beside its test. A change meant to draw the same shows that
it does; a change meant to draw something else updates the files (`bazel
run //ic/ledare/layout:golden_update`), so that its diff shows which
layouts changed. *Rejected:* qualifying a block over a grid of its
parameters, as a pcell is; size variants in every block's golden (up to
86 entries, which a reviewer can't read, and no claim about the block).
Details: [layout_library.md](decisions/layout_library.md); usage:
[layout.md](layout.md#changing-what-layout-code-draws).

## Verification

**Every layout is checked by the PDK's signoff DRC and by LVS, and
post-layout results need a layout that passes LVS.** DRC runs each PDK's
signoff deck (KLayout's for GF180MCU; Magic's, with KLayout's deck of the
manufacturing rules, for SKY130), and LVS is Magic's extraction and
netgen. The extracted netlist of a layout that doesn't match its schematic
simulates without complaint and is wrong (an n-well not connected to the
supply made a StrongARM look 10 % faster), so the post-layout spec refuses
an extraction without a passing LVS report of the same GDS. Details:
[verification.md](decisions/verification.md).

**Post-layout specs run the same spec on the extracted netlist.**
`name_<pdk>_postlayout` runs the block's spec with the netlist extracted from
its layout as the block under test, so pre- and post-layout results are the
same expectations and their reports differ only in `netlist`. Benches don't
change: the extracted block has the schematic's ports, and its nets have the
schematic's names, so a probe of an internal net finds it in both (see
below). Devices inside the block don't survive extraction by name.

**Extraction keeps coupling capacitances and wire resistance, and names
nets as the schematic does.** Magic extracts every net as a network of
resistors, with its coupling capacitances, without its defaults' pruning,
as resistance matters at DC too (a current mirror's sources). Layouts label
every net with its schematic name, extraction checks the labels against
the schematic, and nets inside placed blocks are named as ngspice names
them, so that a bench probes an internal net alike before and after
layout. Details: [verification.md](decisions/verification.md).

**A known post-layout failure is a manual test, and its block can't be used
by other blocks.** `known_postlayout_failures` in `ledare_block` (or
`ledare_variant`, whose reasons are its own) keeps
`bazel test //...` green while a design needs work, with the reason in the
BUILD file. The block (`name`) and its GDS then fail to build when anything
depends on them, printing the reason, so that a parent can't build on an
unfinished block; its library stays usable in its package and in scratch
code. *Rejected:* relying on the parent's own post-layout spec (it can be
marked as a known failure too); private visibility (the error wouldn't say
why). Details: [verification.md](decisions/verification.md).

**Matching and parasitic requirements are checked from the drawn cell and
the extraction, and a shortfall is listed with why.** The matching test
(`:<block>_<pdk>_matching`) recognises every finger of the drawn cell from
its shapes and measures each group's geometric requirements; the symmetry
test compares the extracted parasitics of mirror-image nets where
`ParasiticSymmetry` asks, and of matched groups' members by their
electrical requirements. Checks read the drawn cell, not the code that drew
it, so that they hold whoever chose the technique. A layout that falls
short on purpose lists the shortfall by PDK, group and rule, with why, in
`known_mismatches`; the tests are strict both ways, failing on an unlisted
shortfall and on a listed one that no longer falls short. Details:
[verification.md](decisions/verification.md).

## Deferred

Some area files list deferred work of their own.

* **Optimizer and gm/Id characterization.**

* **More for blocks of blocks.** Simulating a parent
  with some blocks' extracted netlists in place of their schematics
  (`Block.instance` and `ExternalSpice` modules allow it); extracting large
  hierarchies cell by cell; placement helpers for arrays;
  placing cells drawn elsewhere (`ExternalGds`), whose GDS the framework
  would read for the block.

## Open questions

None currently.
