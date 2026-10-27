# Ledare design decisions

The decisions that every change to Ledare must respect, each in a few lines
with a link to its full entry in an area file; an entry without a link is
complete here. The rest are in [decisions/](decisions/), a file per area,
which you read before changing that area. See "Recording decisions" in
AGENTS.md before adding one.

| File | Covers |
|---|---|
| [schematics.md](decisions/schematics.md) | The circuit format, schematics, and intents: symmetry, matching and coupling declarations |
| [netlists_and_simulation.md](decisions/netlists_and_simulation.md) | Netlisting, the simulator, how Monte Carlo samples deal mismatch, and how bench measurements, Monte Carlo and gradient cases run in Bazel |
| [specs.md](decisions/specs.md) | A use's requirements, what a spec bounds (area, power, delay, offsets under gradients), statistics of Monte Carlo samples, its operating point, sweeps |
| [pdks_and_tools.md](decisions/pdks_and_tools.md) | Which PDKs, where they come from, their corners, how the EDA tools are built and run, type checking of scratch code |
| [layout_library.md](decisions/layout_library.md) | The layout library: cells, layers, passives, hierarchy, pins, composition and supplies, GDS, golden tests |
| [verification.md](decisions/verification.md) | DRC, LVS, extraction, post-layout specs, the symmetry and matching tests |
| [authored_routing.md](decisions/authored_routing.md) | Authored routing on placed terminals; routing pictures, a block's default layout: their syntax, expansion, edit tools and explain; native row placement (`Layout.place_rows`, and frames of rows side by side, `Layout.place_frames`) |
| [rows.md](decisions/rows.md) | The automatic rows engine (`Layout.rows`): rows written as items, plans, its routing, groups and composition |
| [blocks.md](decisions/blocks.md) | Rules that every block's design follows, then decisions that one block's design needed |

## Language and formats

**Python for block code.** Generators, benches, specs and layout
generators are Python, so that a block has one mental model, with numpy
and scipy for benches; tools that only work on protos needn't be (the
schematic parser is Rust). *Rejected:* Starlark with a Rust host; Rust for
block code. Details: [blocks.md](decisions/blocks.md).

**A `.bzl` file of blocks' values holds data and simple composition,
never sizing logic.** A value that several blocks' BUILD files share,
such as the SAR ADC's budget (`ic/blocks/cdac/requirements/sar_adc.bzl`),
is a constant there, in the `requirements/` directory of the block whose
use it states; sizing is Python block code, which the build checks.
Details: [blocks.md](decisions/blocks.md).

**Strict scope, enforced by the build.** Block code may compute anything
but has no side effects (AGENTS.md, "Conventions"), which an import
allowlist, banned calls, a dependency firewall, determinism tests and ty in
strict mode enforce. The allowlist admits the public routing packages
(`ic.ledare.layout.routing` and its `pictures`) beside `layout.layout`, and
no other layout module. *Rejected:* relying on convention. The routing
packages: [authored_routing.md](decisions/authored_routing.md).

**Tests and binaries read a block's parameters and requirements from its
testonly library, `:<name>_parameters`**, typed by its generator and
spec, which reads its built `:<name>_<pdk>_parameters` and
`_requirements`, never the files in its package, which aren't what its
targets use once values merge over them. Details:
[blocks.md](decisions/blocks.md).

**Protobuf for every file format.** Textproto where humans read or write
it, binary otherwise (AGENTS.md, "Conventions"): typed schemas catch
mistakes between components, in any language. *Rejected:* JSON and YAML.
Block parameters and requirements use protobuf editions, so that a field
can be required (`LEGACY_REQUIRED`) or have a default, where proto3 reads
an unset number as 0; the framework's own protos stay proto3. Details:
[blocks.md](decisions/blocks.md).

**The layout engine stays in Python until its model holds**, and so that
its port to Rust stays mechanical, its stages stay functions of plain
data. Details: [layout_library.md](decisions/layout_library.md).

## Schematics and circuits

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
Details: [netlists_and_simulation.md](decisions/netlists_and_simulation.md).

**Ideal elements only in testbench modules.** Validation rejects them in
manufacturable modules, including through instances.

**A block's parameters contain the parameters of the blocks inside it,
which the build fills in from their targets.** A parent names each
child's target in `children`; its `<name>_<pdk>_parameters` fills the
child's field in from that target's built parameters, which the parent's
files may not set, and its `<name>_<pdk>_children` test fails for another
block's module placed at parameters that no child has. *Rejected:* a
generator that computes another block's parameters; block code that reads
the inner block's files. Details: [schematics.md](decisions/schematics.md).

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
hashing.** Structural (`Symmetric`, `Mirrored`), geometric
(`CommonCentroid`, ...) and electrical (`ParasiticSymmetry`, ...) intents
are independent, and the presets (`minimal_match`, ...) emit bundles of
them. They expand into explicit properties in the circuit proto, which
checkers read without inferring anything from a grade; they combine by
union in any order, a declaration narrows only its own contribution, and
provenance stays out of the hash. Details:
[schematics.md](decisions/schematics.md); usage: [intents.md](intents.md).

**Intent is the schematic's; techniques are the layout's.** The schematic
says what must hold, and the layout chooses how. A layout must draw
`Symmetric` and `Mirrored` pairs as mirror images; passing simulation
doesn't excuse another relationship, as the models and conditions needn't
cover what the structure protects against, and accepting another changes
the schematic. A matched group's requirements are techniques that a check
finds in the drawn cell, not a mismatch figure. Details:
[schematics.md](decisions/schematics.md), "Mirrored pairs keep their
structural intent, ..." and "Matched groups say which parts must match,
...".

**Every block declares the matching that its circuit needs, by each
group's role, and checks read the drawn cell and the extraction.** A
group's preset is the one that its role and the block's target ask for
([concepts.md](concepts.md#symmetry-and-matching)). The matching test
measures the geometric requirements from the drawn cell's fingers, and the
symmetry test the electrical ones from the extraction, at the spec's
operating point (`Spec.operating_point`). A layout that falls short on
purpose lists each shortfall, with why, in `known_mismatches`, and the
tests fail on an unlisted shortfall and on a listed one that no longer
falls short. *Rejected:* presets lowered to what a layout meets. Details:
[blocks.md](decisions/blocks.md), [verification.md](decisions/verification.md).

## Specs and simulation

**Arrange-Act-Assert specs with recording expectations.** Specs look like unit
tests, but conditions are declared on the test and `expect` records value,
limit and margin rather than aborting. The output is a `SpecReport` proto.
*Rejected:* plain asserts (pass/fail only, no margins); specs as a list of
data-only objects (too weak for conditions, statistics and functional checks).

**Bench measurements declare their solver work before checks run.** A
spec names bench factories and typed measurement calls in
`@spec(benches=...)`; checks receive prepared benches, can't start a
simulation, and fail on an undeclared call. Bazel runs each distinct
solver session as an action keyed by its canonical request and the models
it simulates with, so that identical sessions share one, and editing
framework, bench or spec Python doesn't invalidate it.
Details: [netlists_and_simulation.md](decisions/netlists_and_simulation.md);
usage: [simulations.md](simulations.md).

**Results are reproducible, Monte Carlo and extraction included.** A build
action that isn't deterministic gives other results on another machine or
after a cache eviction, with nothing changed. So Monte Carlo sample k has
seed k, and Ledare deals each device's mismatch in it from k and the
device's identity, not its place in the netlist, so that a layout change
that keeps a device keeps its values; extraction writes the same netlist
in every run, tools run in UTC, and no golden hash depends on the order of
drawing or on `PYTHONHASHSEED`. Details:
[netlists_and_simulation.md](decisions/netlists_and_simulation.md),
[verification.md](decisions/verification.md),
[pdks_and_tools.md](decisions/pdks_and_tools.md),
[layout_library.md](decisions/layout_library.md).

**A statistic of Monte Carlo samples is checked by its confidence
bound.** A check reduces samples with `spec.sigma` and `spec.mean`, and
`expect` holds the one-sided bound at `spec.CONFIDENCE` (95 %, the same in
every spec) to the limit, not the estimate, so that a margin that the
samples can't support fails rather than passing by luck; a statistic of
samples that don't spread, which measure no mismatch, raises. Details:
[specs.md](decisions/specs.md), "Monte Carlo statistics".

**What a use requires of a block is data, which its spec reads.** The
conditions and limits of a use (a load, a delay, an area) are a
requirements message beside the parameters message, with a textproto per
process, which the spec reads as `self.requirements`. Every block with a
spec declares a message of its own, which holds its limits. How a test
measures, and the circuit's physical checks, stay in the spec's code, and
a sweep varies parameters only. *Rejected:* limits in the parameters (a
sweep would vary them); constants of the spec (another use would need
another spec).
Details: [specs.md](decisions/specs.md).

**Optimizers live outside generators.** Sizing is an external optimization over
the parameters a block declares, using spec margins. Generators never simulate.
*Rejected:* BAG-style design scripts encoding a designer's procedure.

**Sweeps run the block's own spec, through layout.** A sweep checks
variants of a block's parameters with the spec's tests at all their
conditions and the block's requirements, before and after layout, with DRC
and LVS (before layout only, for a block without a layout). *Rejected:* a
sweep with its own conditions or figures of merit (they would drift from
the spec); a Bazel target per variant. Details:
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
layout.** A sweep or a search ranks variants by the spec alone, and
without limits on what a variant costs, the biggest tend to win. Power is
a fixed limit on what the bench measures (supply current, or energy per
cycle, the clocks' included), area one on the size of the cell that the
layout generator draws (`self.layout_size()`), alike before and after
layout; costs have fixed labels (`area`, `supply_current_budget`,
`energy_budget`, ...). A limit comes from the block's use, else its
design's current with 10 % more, else what it took with a quarter more
(delay too), and its comment says which. *Rejected:* limits relative to
the parameters (they move with the variant that they should bound).
Details: [specs.md](decisions/specs.md), "Area, power and delay".

**Gradients across the die are conditions of a spec**, which bounds the
change per unit of gradient at the gradients that `ic/blocks/process.py`
assumes for every spec. Details: [specs.md](decisions/specs.md).

## PDKs and tools

**Devices by role.** Blocks ask the PDK for a device class (`core`,
`thick_oxide`, ...) instead of naming cells. Escape hatch: a block may use a
PDK-specific cell by name, and then declares that it only supports that PDK.

**PDK selection per target, not a global flag.** One `bazel test //...` covers
all PDKs, and each PDK's results are cached independently.

**Corners vary MOSFETs only, and mixed corners are named NMOS first**: "fs"
is a fast NMOS with a slow PMOS on every PDK. Details:
[pdks_and_tools.md](decisions/pdks_and_tools.md).

**Every tool and PDK is pinned and hermetic.** Bazel fetches or builds
pinned versions of every EDA tool and PDK, the same PDK files for
simulation, DRC and LVS, and no host-installed tool is used, so that
actions can run remotely and share a cache. *Rejected:* containers or Nix
on the host; tools by absolute path outside Bazel's inputs. Details:
[pdks_and_tools.md](decisions/pdks_and_tools.md).

**Linux only (for now).** netgen has no native macOS arm64 builds. Details:
[pdks_and_tools.md](decisions/pdks_and_tools.md).

## Layout

**Ledare draws layouts itself, and layouts are data.** A layout is a cell
of rectangles on named layers, each with its net, in integer nanometers
(`ic/ledare/layout/cell.proto`), which the framework writes to GDS; one
implementation draws every PDK, from the rules in its descriptor and on
Ledare's layer names.
*Rejected:* glayout, gdsfactory, kfactory, BAG3, Layout21 and Substrate.
Details: [layout_library.md](decisions/layout_library.md).

**Every shape has a net, and layouts are checked by net as they are made.**
`Layout.finish` reports a short by its two nets and where they touch, and
an open by its net's pieces, in milliseconds and pointing at the code that
drew the shape, before DRC and LVS decide. Details:
[layout_library.md](decisions/layout_library.md).

**Generating a layout needs no PDK files**, only the PDK's descriptor, so
that the layout action stays small and cacheable; DRC checks that the
descriptor's rules agree with the pinned PDK. Details:
[layout_library.md](decisions/layout_library.md).

**A layout is a cell per module, made from the parameters its schematic was
made from.** A cell is named after its schematic module, the LVS
reference's name, and is flat but for the blocks it places, whose cells
their own generators draw from their schematics' parameters; so LVS
reports an error in its block, and a block used many times is drawn once.
Details: [layout_library.md](decisions/layout_library.md).

**A block may lack a layout**, as work that isn't silicon-ready: it then
has the checks before layout, and its sweep stops before layout. A variant
of one states `has_layout = False`, and a parent with a layout needs
children with layouts. Details: [blocks.md](decisions/blocks.md).

**A child's layout never depends on its parent.** Its pins are where its
own layout puts them, at places that its parameters may state; another
arrangement is a variant. The parent moves and mirrors its children so
that their pins meet, by abutment or a short route of its own: nothing is
solved across the hierarchy. A cell that abuts its neighbours states it,
and keeps a margin from those edges. Details:
[layout_library.md](decisions/layout_library.md), "Composition".

**Layout techniques are to be stated, not drawn, each with a rule, a check
and something that rewards it**, so that an agent can explore a block's
sizes and techniques together; a search chooses a technique only once it
has all four. Details: [layout_library.md](decisions/layout_library.md);
the idea:
[concepts.md](concepts.md#where-layout-is-going-techniques-stated-not-drawn).

**Routing is authored on placed terminals, and automatic routing is to be
rebuilt on top of it.** Layout code states a construction on placed
geometry (`Layout.place_rows` for transistors and passives,
`Layout.place_frames` for frames of them side by side), mostly as a
routing picture that expands into it: its wires, vias, topology, layers and
local orders. The lowering sizes and places it by the PDK's rules; it never
chooses a topology, a layer or a detour. It widens only the gaps that the
layout states, between rows or between frames, as `auto` (normally, and
where it states none) or `at_least(n)`, to the room that its constraints
need, every row's order and its x within its frame kept, a frame moving
across as a whole; a gap stated as a number is pinned, though between
frames the rules at the rows' new heights set it, which may move a frame
nearer. A construction fails
where no gaps fit it, or only gaps that the layout pins, saying what room it
needs or what can't hold whatever the gaps, for its author to change the
routing or the gaps. A block's default layout is a picture wherever pictures can
draw it, and each block that adopts authored routing is qualified against
its unchanged spec.
Details: [authored_routing.md](decisions/authored_routing.md),
[blocks.md](decisions/blocks.md); usage: [pictures.md](pictures.md),
[routing.md](routing.md).

**Golden hashes pin what every layout generator draws.** A block's golden
test pins its layouts at its own parameters, on every PDK (other sizes are
Ledare's tests, in `ic/framework_tests`). A change meant to draw the same
must leave the hashes as they are; one meant to draw something else
updates them (`bazel run //ic/ledare/layout:golden_update`), so that its
diff shows which layouts changed. Details:
[layout_library.md](decisions/layout_library.md); usage:
[layout.md](layout.md#changing-what-layout-code-draws).

**A block's checks read what its layout action drew.** The golden,
matching and spec checks and the planning of the spec's simulations read
the cells (and the golden test the `Drawing`) that `name_<pdk>_layout`
wrote, rather than drawing the layout again; so a layout that can't be
drawn fails its action, and them all to build. What no layout action
draws (sweeps' variants, size variants, layouts kept beside a block's,
a parent's children in its matching test) is drawn in process.
*Rejected:* drawing the layout in each check's process, so that only the
tests that measure it fail (it would be drawn again in every run in
which it draws, half a minute a check for the folded cascode). Details:
[specs.md](decisions/specs.md), "Area, power and delay";
[layout_library.md](decisions/layout_library.md).

## Verification

**Every layout is checked by the PDK's signoff DRC and by LVS, and
post-layout results need a layout that passes LVS.** LVS is Magic's
extraction and netgen. The extraction of a layout that doesn't match its
schematic simulates without complaint and is wrong, so the post-layout
spec refuses one without a passing LVS report of the same GDS. Details:
[verification.md](decisions/verification.md).

**Post-layout specs run the same spec on the extracted netlist, which
names nets as the schematic does.** So the reports before and after layout
differ only in `netlist`, and benches don't change: every net is labelled
with its schematic name, and a bench probes an internal net alike before
and after layout. Extraction keeps coupling capacitances and wire
resistance, which matters at DC too. Details:
[verification.md](decisions/verification.md).

**A known post-layout failure is a manual test, and its block can't be used
by other blocks.** `known_postlayout_failures` in `ledare_block` (or
`ledare_variant`) keeps `bazel test //...` green, with the reason in the
BUILD file, and the block's `name` and GDS then fail to build when anything
depends on them, printing it; its library stays usable in its package and
in scratch code. Details: [verification.md](decisions/verification.md).
