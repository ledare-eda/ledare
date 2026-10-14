# Ledare design decisions

Each entry states a decision, why it was made, and what was rejected. Open
questions are at the end.

## Language and formats

**Python for block code.** Generators, benches, specs and layout
generators are Python. Layout generators need a mature geometry and PDK
primitive library, and the only ones covering both SKY130 and GF180MCU are
Python (glayout, on gdsfactory). With layout in Python, writing the other block
parts in a second language would give every block two mental models. Python
also brings numpy and scipy for benches.
*Rejected:* Starlark with a Rust host (purity by construction, but we would have
to build the numerics and the layout library ourselves); Rust for block code
(strong typing, but no layout ecosystem and heavy for circuit authoring).

**Strict scope, enforced by the build.** Block code may compute anything but
has no side effects. This is enforced with an import allowlist, banned calls,
a dependency firewall, determinism tests, and ty type checking in strict mode.
*Rejected:* relying on convention.

**Protobuf for every file format.** Textproto where humans read or write it,
binary otherwise. Typed schemas catch mistakes at the boundaries between
components and allow components in different languages.
*Rejected:* JSON and YAML.

**Block parameters use protobuf editions, not proto3.** Editions let a
parameter declare that it is required (`LEGACY_REQUIRED`, checked when a
parameter file is loaded) or has a default (`[default = 1]`). In proto3 an
unset number reads as 0, which forced `p.fingers or 1` in generators and
silently turned an explicit 0 into 1. Required fields make evolving a message
harder, but parameter files are written for one version of a block. The
framework's internal protos stay proto3.

**Rust for the ASCII schematic parser.** It is a self-contained, compiler-like
component that will grow, which is where strong typing pays off most. Python
calls it as a subprocess with protos in and out; the parse result depends only
on the drawing, so it is cached per drawing.
*Rejected:* a Python port (weaker typing for the most algorithmic code); keeping
retone's C++ (depends on retone's `common/` and Abseil); a PyO3 extension (more
build complexity, and ty would need hand-written stubs).

## Schematics and circuits

**ASCII drawings for hand-designed cells, code for generated structure.** Both
produce the same circuit representation. Drawings are readable for humans in
a way connection lists are not; generated structure (arrays, binary weighting)
is clearer as code.
*Rejected:* code only (hard for humans to follow even for small cells).

**A bracketed pin in a pin list is on the net of the same name.**
`X1(a [vdd] [vss])` connects the pins without wires. In hierarchical cells,
most wires otherwise go to supplies and ports with the pin's own name, and they
buried the few connections that show the circuit. The bracket is the existing
net label, so the syntax adds no new idea, and it only works for pins whose name
is the net's, so a drawing can't become a connection list.
*Rejected:* naming another net (`a=[mid]`), which would allow writing a whole
cell as a connection list; connecting pins named like a supply implicitly, as
global nets do, which hides connections that are easy to get wrong.

**Our own circuit schema, modeled on VLSIR.** VLSIR's structure is right: a
package of modules referenced by name, ports in order, connections by port
name. But its devices are untyped key-value parameters with string
expressions. We keep the structure and type the devices.

**A block's parameters contain the parameters of the blocks inside it.** A
parameter message has fields of the inner blocks' parameter types (a buffer's
`first` and `second` are `InverterParams`), or the generator computes them.
One parameter file then sizes the whole tree, required fields are checked at
every depth (also for computed parameters, when a generator is called), and
an optimizer sees every size. *Rejected:* pointing at the inner block's own
parameter files (file I/O in block code, and the inner block could only be
used at its own sizes).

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

**SKY130 fingers are simulated as parallel devices.** With `nf > 1`, ngspice
picks a SKY130 model bin by total width but evaluates it per finger: `w=8 nf=2`
gave 16 times the current of `w=4 nf=1`, and other sizes fail the model check.
For SKY130 the netlister writes `w = finger width, m = fingers × multiplier`
(`fingers_as_devices` in the PDK descriptor). GF180MCU handles `nf` correctly
and keeps it. LVS is unaffected, since netgen merges parallel devices.

**Parallel MOSFETs tell the mismatch model their number.** The instance
multiplier `m` multiplies one device, random draw and all, so `m=4` gets the
mismatch of a single device: on SKY130, four parallel 2 µm devices had 2.4
times the current spread of one 8 µm device. The netlister also writes the
PDK's parallel-count parameter (`mult` on SKY130, `par` on GF180MCU), after
which the two agree. Found in review.

**Netlists give MOSFETs their layout's source and drain geometry.** Without
`ad`, `as`, `pd` and `ps`, the models leave out junction capacitance, which
made schematics optimistic: for the StrongARM on SKY130, about 25 % of the
gap between schematic and post-layout decision times (measured when the
extraction overstated the outputs' capacitance, which widened the gap). The
netlister computes
them from the diffusion lengths that Ledare's layouts draw, which the PDK
descriptor records (`SourceDrain`): fingers share diffusion regions, with
the drain inside when there is an even number, and each multiplier is a
separate row. A layout test extracts transistors and matched pairs of
several sizes and checks that every net gets the same area and perimeter as
in the netlist. The lengths are glayout's, including its wider spacing for
gates shorter than metal 1's spacing; another layout style would need its
own. *Rejected:* the formulas of xschem's symbols, which assume one
diffusion length and don't match glayout's layouts.

**Typed device terminals.** A MOSFET has `d`, `g`, `s`, `b` fields rather than
a generic terminal list.

**Scalar nets only (for now).** SPICE and LVS are scalar. Buses can be added as
authoring syntax that expands to scalar names.

**Ideal elements only in testbench modules.** Validation rejects them in
manufacturable modules, including through instances.

**Post-layout netlists stay as SPICE files.** A module can refer to an external
SPICE subcircuit, so pre- and post-layout spec runs differ only in which module
the testbench instantiates.

**Module names start with a letter.** A module's name is its generator's
name and a hash, and also the name of its layout's cell. Magic keeps a cell
named `_chain_<hash>`, but its netlists call it `x_chain_<hash>`, for LVS and
extraction alike, so LVS fails and the extracted netlist doesn't fit the
schematic. Validation rejects such modules wherever they are made, layout or
not. (Other names, such as capitalised ones, Magic keeps.)

**Source locations are excluded from the content hash.** Editing whitespace in
a drawing shouldn't invalidate cached simulations.

## Specs

**Arrange-Act-Assert specs with recording expectations.** Specs look like unit
tests, but conditions are declared on the test and `expect` records value,
limit and margin rather than aborting. The output is a `SpecReport` proto.
*Rejected:* plain asserts (pass/fail only, no margins); specs as a list of
data-only objects (too weak for conditions, statistics and functional checks).

**Optimizers live outside generators.** Sizing is an external optimization over
the parameters a block declares, using spec margins. Generators never simulate.
*Rejected:* BAG-style design scripts encoding a designer's procedure.

**Sweeps run the block's own spec, through layout.** A sweep
(`:<block>_sweep`, [sweeps.md](sweeps.md)) checks variants of a block's
parameters with the spec's tests at all their conditions, before and after
layout, with DRC and LVS. Exploring the StrongARM by hand showed why each
part matters: five hand-picked conditions missed the real worst one, so a
change predicted to reach 1.28 ns reached 1.34 ns (with the extraction of
the time); and without LVS, a layout whose n-well wasn't connected to the
supply looked 10 % faster than it was. Variants are textproto merged over the block's parameter file, so a
sweep states only what changes, and the result is a parameter file to copy.
Each variant runs in a process of its own, as many at once as the CPUs and
memory allow, and the report keeps every measurement. *Rejected:* a sweep
with its own conditions or figures of merit, which would drift from the
spec; a Bazel target per variant, which builds one at a time and can't be
generated from a grid.

## PDKs and tools

**Devices by role.** Blocks ask the PDK for a device class (`core`,
`thick_oxide`, ...) instead of naming cells. Escape hatch: a block may use a
PDK-specific cell by name, and then declares that it only supports that PDK.

**Corners vary MOSFETs only.** The standard corners ("tt", "ff", "ss", "fs",
"sf") mean the same on every PDK: MOSFET process corners, with resistors and
capacitors typical. This is how SKY130's corner sections work; GF180MCU's
descriptor follows it. Resistor and capacitor corners will be a separate
dimension of conditions.
*Rejected:* tying passive corners to MOSFET corners (GF180MCU's "ff" would then
mean something different from SKY130's).

**Simulations save only the testbench's nets and sources.** ngspice saves
every node by default, and an extracted netlist has a node per piece of
wire: one StrongARM variant on SKY130, with 30 Monte Carlo samples of 60
clock cycles, took 10.9 GB, in ngspice and in the results Python kept. The
deck saves the testbench's nets and its voltage sources' currents, and nets
inside instances only when named (`probes`); that variant then took 1.8 GB.
The save list is repeated after each `mc_source`, which re-reads the circuit
and resets it (a test checks this). Results are cached by deck, keeping the
64 most recent, so a long-running process doesn't keep them all.

**Monte Carlo sample k has seed k, set with `setseed` before `mc_source`.**
ngspice seeds its random numbers from its process ID at startup (in the
Wallace generator's initialization, after its own fixed seed), so `set
rndseed` has no effect on `agauss` in the netlist, and results differ from run
to run. `.option seed` works but is re-applied by every `mc_source`, so all
samples of a session would be identical. Running `setseed k` and `mc_source`
for every sample gives reproducible values that do not depend on which
session a sample runs in; sessions of several samples (`monte_carlo_session`
in the PDK descriptor) then only save model loading time.

**Mixed corners are named NMOS first.** "fs" is a fast NMOS with a slow PMOS
on every PDK. SKY130 names its corner sections the other way around, so its
descriptor maps "fs" to its "sf" section and vice versa.

**Every PDK passes a conformance suite.** The PDK and simulator pitfalls
recorded here are fixed in descriptors and the netlister, where blocks can't
hit them. `ic/ledare/pdk/conformance_test.py` guards against them coming back
(or appearing in a new PDK) by checking physical invariants through the whole
stack: fingers match parallel devices, mismatch scales with parallel devices,
mismatch is present and reproducible, corners order NMOS and PMOS currents as
named, and resistors and capacitors are typical at every corner and match the
descriptor's estimates. Its first run found SKY130's reversed corner names.

**PDK selection per target, not a global flag.** One `bazel test //...` covers
all PDKs, and each PDK's results are cached independently.

**SKY130 and GF180MCU from the start.** Two PDKs keep the framework honest.
GF180MCU uses the same tools but differs in voltages, metal stacks and model
library structure, which exposes hidden assumptions.

**PDKs from ciel releases.** Pinned by open_pdks commit; the same files are used
by the simulator, DRC and LVS.
*Rejected:* gdsfactory's PDK pip packages (`sky130` depends on the proprietary
`gdsfactoryplus`; they would also be a second, separately versioned source of
PDK data).

**ngspice built from source by Bazel.** Hermetic, relocatable, and usable with
remote execution. Includes KLU and OSDI.

**netgen from a pinned conda package.** Fetched by Bazel, installed offline
by a pinned micromamba. No container runtime needed.
*Rejected:* Docker or rootless runc (needs user namespaces, large images);
building netgen from source (not needed yet; with Tcl built for Magic, it
would be a smaller job than Magic was).

**Magic built from source, without Tk.** Magic's releases fix things that
change Ledare's results: 8.3.679 corrected sidewall coupling, which open_pdks'
tech files had double with older Magic, and conda-forge was still at 8.3.678.
Building it also lets Ledare patch it. Ledare only runs Magic in batch mode
(`-dnull`), so it is built as `configure --without-tk --without-x` builds it:
Tcl only, no X11 libraries, and `magicdnull` as the interpreter. Tcl is built
from source too (`//tools/tcl`): the Bazel Central Registry has none, and the
conda package has no headers or stub library. As for ngspice, configure's
checks run against Bazel's toolchain (`rules_cc_autoconf`). Moving to 8.3.685
left DRC results, LVS netlists and resistor networks unchanged for every
block on both PDKs, and took 20 to 47 % off coupling capacitances: the
inverter's post-layout delay fell by 4 to 5 %, and the StrongARM's decision
time on GF180MCU from 1.04 to 0.93 ns.
*Rejected:* a version-bump PR to conda-forge's feedstock (a dependency on
someone merging it, for every release, and no way to patch); linking against
the conda environment's Tcl (it has no headers); building Tk and X11 (a GUI
Ledare doesn't use).

**The conda environment is relocated after installing, and is a Bazel input.**
Conda writes the install path, which differs per machine, into scripts and
binaries. The repository rule replaces it: scripts get an environment
variable the tool wrappers set, binaries a shorter, nonexistent placeholder,
padded with NULs to the string's length. netgen and Tcl take what they need
from environment variables instead (`CAD_ROOT`, `TCL_LIBRARY`), and netgen's
startup script is passed on
its command line (so netgen runs only with `-batch`, not reading commands from
stdin). The result is the same on every machine, so actions that use
the tools can run remotely and share a cache. The wrappers find the
environment in their runfiles.
*Rejected:* calling the tools by absolute path, with the environment outside
Bazel's inputs (no remote execution, no shared cache); baking the tools into a
remote worker image at a fixed path (an image to maintain, and local and
remote setups would differ); rewriting binaries to `/proc/self/fd/<n>`, a
directory descriptor the wrapper keeps open (breaks when a program closes
inherited descriptors).

**KLayout built from source by Bazel, without Qt.** For PDK DRC decks written
for KLayout (GF180MCU's signoff deck). The decks are Ruby, so the build embeds
a prebuilt relocatable Ruby (bazel-contrib/portable-ruby, as rules_ruby uses)
and runs decks with `strmrun`. Without Qt there is no `RBA::Application`, which
GF180MCU's deck asks for KLayout's version; a patch to the PDK skips that check.
See `tools/klayout/README.md`.
*Rejected:* the `klayout` pip package (built without Ruby, so it cannot run the
decks); conda packages (none on conda-forge; litex-hub's is 0.28.17 from 2024,
and the newest, 0.30.7 on a personal channel, is before the 0.30.9 that the
GF180MCU deck wants for parallel runs); klayout.org's `.deb` and `.rpm`
packages (need the host's Qt 5, Ruby and Python libraries); Nix or container
images (need Nix or a container runtime on the host); building Ruby from source
(its build bootstraps itself through a `miniruby`, which is a large Bazel port
for no gain over a pinned prebuilt release).

**Tools get the runfiles environment.** The wrappers of Magic, netgen and
KLayout find their files in the runfiles. Tests set `RUNFILES_DIR`, but
binaries run with `bazel run` (such as sweeps) don't pass it to their
subprocesses, so `eda.py` adds the runfiles variables to the tools'
environment.

**Throwaway code can skip type checking.** Scratch code is for exploring and
is thrown away; type errors in it only slow that down. Targets tagged
`no-typecheck` skip ty on their own sources (their dependencies are still
checked), and `manual` keeps them out of `//...`; see AGENTS.md. A target
with a deliberate type error checks that the tag works.

**Linux only (for now).** netgen has no native macOS arm64 builds.

## Layout

**Layout generators use glayout, through one Ledare module.** glayout
(on gdsfactory 7.7) has transistor, via, guard ring and routing generators
with design rules for both SKY130 and GF180MCU. Block code imports only
`ic.ledare.layout.layout`, which re-exports the glayout functions blocks use,
so the backend can be replaced (by gdsfactory 9 or KLayout's API) without
touching blocks.

**glayout runs in the main Python environment.** glayout 0.2.0 pins numpy ≤
1.24 and klayout ≤ 0.29, which have no Python 3.12 wheels.
`requirements_overrides.txt` replaces them with numpy 1.26.4 and klayout
0.29.12, which give byte-identical layouts, and drops requirements that are
never imported and have no wheels (with matching patches of the wheels'
metadata, from which rules_python makes dependencies). gdsfactory 7.7 does not
work with numpy 2, so the repo uses numpy 1.26.
*Rejected:* a second Python 3.11 environment for layout (two lock files, and
the framework's protos and PDK code would have to work in both).

**Layout follows the schematic's devices.** `Layout.mosfet("MN")` builds the
schematic device MN with its exact size and refuses sizing arguments, so sizes
are never written twice and LVS only has connections left to catch. A layout
generator takes the same parameters as the schematic generator.

**Matched pairs are symmetric about their centre.** glayout's interdigitated
pair puts the wires of A's source and drain and then B's on the same side of
the transistors, so the two devices' nets have different neighbours: in the
StrongARM, one internal node had 7.2 fF to the tail and the other 5.5 fF,
which gave a 19 mV systematic offset post-layout. `Layout.pair` turns B's
columns half a turn about the row's centre, so B's wires are A's turned too;
the extracted capacitances of the StrongARM's two sides then agree to about
0.02 fF. A test extracts a pair and compares its two sides; glayout's pair
fails it. *Rejected:* glayout's common-centroid pair, which needs at least
two fingers per device in each of its four quarters.

**Matched pairs take their columns from multipliers.** A schematic can only
give a layout's junction capacitance if its devices say which fingers share
diffusion. Fingers do, and multipliers don't, in netlists and in
`Layout.mosfet` alike, so `Layout.pair` makes a column of each device per
multiplier, each column a row of its fingers. Interdigitating fingers one by
one, as the pair did before, gave every finger two diffusion ends that the
schematic didn't know about.

**Wires between rows are vertical tracks that `Layout.wires` places.** A
net's ports (ends of a row's wires) are joined by straight wires out to a
vertical wire beside the rows, one metal up, with the nearest free track for
each net. Mirrored nets get tracks at the same distance on either side. A
track covers the full height of the rows it joins, not just its ports: in a
symmetric pair, a net's ports are higher in their rows than its mirror
image's, and tracks that ended at their ports crossed different wires on the
two sides (which gave the StrongARM a 17 mV offset). Where a straight wire to
an outer track passes a via, the via moves along its track, away from it.

**Each row has its own bulk tie ring.** Rows sharing one ring made the
StrongARM about a quarter less tall, but the ring's top and bottom are then
next to only one row each, and the rows' facing wires are those of opposite
sides of the circuit: the StrongARM's two outputs differed by 0.3 fF to
ground. A ring per row shields every row the same way.

**A layout is a cell per module: flat, except for the blocks it
instantiates.** A layout is one cell named after its schematic module,
`inverter_<hash>`, which is also the name of the LVS reference subcircuit, so
a layout can't be checked against the wrong schematic. Everything a layout
generator draws, including glayout's own subcells, is flattened into it; the
blocks it places with `Layout.instance` stay references to their cells. The
GDS hierarchy is then the circuit's: netgen pairs each cell with the
subcircuit of the same name and compares it on its own, then the cells above
it with it as a black box, so an error is reported in the block it is in, and
a block used many times is drawn once. Magic's DRC (`drc listall`) lists the
errors inside subcells too. Tests check on both PDKs that LVS of two
instances of a cell matches, and fails for a wrong connection between them,
and that DRC finds an error inside a cell that is used twice. *Rejected:* flattening everything (LVS errors would no longer
say which block they are in, and an array's cell would be repeated); keeping
glayout's hierarchy (its cells aren't modules, so their names don't pair them
with subcircuits).

**Blocks' layouts are made from the parameters their schematic was made
from.** A block remembers the generator and parameters that made it
(`Block.origin`, not part of the circuit and its hash) and the blocks placed
in it (`Block.instance`). `Layout.instance("X1", inverter_layout)` makes X1's
layout with those parameters, after checking that `inverter_layout` lays out
the generator that made X1, so the sizes of the blocks inside a block are
written once, in the schematic, as the sizes of devices are. The layout
generator is passed explicitly, so a block can have more than one, and the
dependency is in the code. *Rejected:* passing the parameters to
`Layout.instance` again (written twice, and computed parameters computed
twice); a registry from schematic to layout generators (filled by importing,
and one layout per block).

**A block's layout is made in the process that needs it, not read from its
GDS.** The parent may use a block with other sizes than the block's own
parameter files, and block code doesn't read files. Layout generators are
cached like schematic generators, so a cell is made once per process.
*Rejected:* depending on the child's `name_<pdk>_gds` target (only for its own
parameters, and file I/O in block code).

**A module has one layout.** A GDS has one cell per name, so two different
cells of one module can't both be in it; and gdsfactory, by default, writes
one of them in place of the other with only a warning. When two layouts of
one module meet, their shapes are compared: equal ones (from parameters that
are written differently but make the same circuit, such as `um: 0.84` and
`nm: 840`) are one cell, and different ones are an error. So a layout may
depend only on its block's circuit. *Rejected:* naming cells after their
layout as well (they would no longer pair with subcircuits by name).

**Pins are the ports of a block's cell.** `Layout.pin` marks a port for LVS
and makes it a port of the finished cell, named after the net (`vss`,
`vss_2`, ...), so a parent routes to `first.ports["y"]` without knowing how
the block is drawn inside. A port of a block must be reachable from outside
it; nothing checks that yet, but DRC and LVS fail if it isn't.

**Post-layout netlists of hierarchical layouts are extracted flat.** The
cells are flattened (`eda._flat`) before extraction with resistance, so that
the capacitance and resistance of a wire don't depend on which cell it is
in. Only the top cell's labels are
kept: the subcells' pins are labelled with their own nets' names, which
would join nets of the same name in different blocks (Magic then makes pins
`a_uq0`, ...). A test checks that a hierarchical layout extracted flat has
the capacitance that Magic extracts hierarchically without resistance.
*Rejected:* extracting with resistance hierarchically, cell by cell (not
needed at these sizes, and not tested; see Deferred).

**Pins are pin-layer squares with labels, inside the metal.** Magic only makes
ports from labels on pin shapes (SKY130's `met1.pin`, GF180MCU's `metal2.label`
layer). The square is the metal's minimum width and placed behind the edge of
the shape, so it adds no metal that could violate rules.

**GDS files are written in 1 nm units.** glayout writes both PDKs in 5 nm, their
manufacturing grid, but GF180MCU's KLayout DRC deck requires 1 nm (rule `DBU`).
Only the unit changes: shapes stay on the PDK's grid, which the deck's off-grid
rules check. With 1 nm, the shapes of every layout and Magic's DRC and LVS
reports stayed the same, and the post-layout specs too, to rounding.
*Rejected:* leaving out the deck's `DBU` rule (it is a requirement of the PDK);
rescaling the GDS for DRC (DRC would check a different file than the one that
is used).

**Generating a layout needs no PDK files.** glayout's design rules are its
own; PDK files are only read by DRC and LVS. The layout action depends only on
the PDK descriptor, which keeps it small and cacheable. That glayout's rules
agree with the pinned PDK is what DRC checks.

**The PDK's descriptor names its DRC deck: KLayout's for GF180MCU, Magic's for
SKY130.** GF180MCU's signoff deck is KLayout's, and Magic's deck accepted an
`lvpwell` layer without deep n-well in an early probe, so it is not a
substitute. SKY130's signoff deck is Magic's. Layout tests get both tools and
run the one the descriptor names. Magic still extracts and does LVS on both.

**KLayout DRC leaves out the density rules, and counts the report's items.**
GF180MCU's density rules (COMP, Poly2 and metal coverage: `DCF.1b`, `DCF.1d`,
`PL.8`, `M1.4` to `MT.3`, `MT30.7`) are for whole dies, which fill shapes bring
up to the required coverage; a block alone can't meet them, so the descriptor
runs the deck with `decks=all,-density`. The deck exits successfully whether or
not it finds violations (its own `exit` on failure is commented out), so
violations are the items of the report it writes, and a failing run (nonzero
exit, no report, or a report without rules, as when the options select none) is
an error. A violation in a subcell is one item, however often the cell is used.
Ledare passes the top cell, after checking there is exactly one.

**DRC in Magic is the `drc(full)` deck, counted by error area.** Magic's default
deck is `drc(fast)`, which skips rules. Its error count is per cell (an error
in a subcell counts again in every cell using it), so violations are the error
areas Magic lists for the top cell; a nonzero count with nothing listed is an
error. The DRC and LVS code checks that the GDS has exactly one top cell:
Magic silently creates an empty cell when asked to load one that doesn't
exist, and an empty cell passes DRC.

**LVS is Magic extraction and netgen.** netgen exits successfully when the
netlists differ, so the report's final result decides, and a property error
(e.g. a different width) fails LVS too. Tests check that DRC and LVS catch a
narrow wire, a different device size, a different connection and a different
pin.

**Post-layout specs run the same spec on the extracted netlist.**
`name_<pdk>_postlayout` runs the block's spec with the netlist extracted from
its layout as the block under test, so pre- and post-layout results are the
same expectations and their reports differ only in `netlist`. Benches don't
change: the extracted block has the schematic's ports. Benches that probe a
block's internal nets or devices will need those to survive extraction.

**Post-layout results need a layout that passes LVS.** The extracted netlist
of a layout that doesn't match its schematic simulates without complaint,
and is wrong: an n-well not connected to the supply made a StrongARM look
10 % faster than it was. So `extracted.block` takes the layout's LVS report
along with its extracted netlist, and refuses one that doesn't pass, is of
another cell, or is of another GDS: the report and the netlist each record
the SHA-256 of the GDS they were made from (the netlist in a comment on its
first line), which catches a stale passing report from before a layout
change, when the cell name, made from the schematic, stays the same.
`check.extract_verified` runs LVS and extraction at the same time and
makes the block, for sweeps and scratch code. A post-layout `SpecReport`
holds the LVS report, and datasheets mark one without a passing report
**UNVERIFIED**. In Bazel, LVS is a build action, `name_<pdk>_lvs_report`,
which writes its report whether or not the netlists match; the LVS test
and the post-layout spec test read it, so LVS runs once and alongside
extraction, and the spec test fails without simulating when the layout
doesn't pass. The cost is that simulation also waits for LVS, which is
quick next to it. *Rejected:* LVS and extraction in one action, one after
the other (slower builds for large circuits); simulation as build actions
with a test that only reads their results, so that it needn't wait for LVS
(loses what Bazel gives tests: timeouts, sharding, retries,
`--test_filter`, and `bazel build` would simulate); an LVS report as an
argument without the GDS hash (nothing ties it to the netlist); wrapping
the extracted netlist in a proto with the hash (it would no longer be a
SPICE file to read in `bazel-bin`); checking only in sweeps (Bazel's
post-layout tests and scratch code would still skip LVS).

**A known post-layout failure is a manual test, not a red one.** When a
block meets its spec in the schematic but not post-layout, the design needs
work that may take a while, but `bazel test //...` must stay green.
`known_postlayout_failures` in `ledare_block` tags such a test manual, with
the reason in the BUILD file; the test still runs by name, and its report
still shows what fails. So that a known failure can't go unnoticed, the
layout can't be used either: a block's layout targets are private to its
package, the layout is used elsewhere only through `name_<pdk>_gds`, and for
a known failure that target fails to build, printing the reason. (It is
tagged manual so that `bazel build //...` passes.)

**A block with a known post-layout failure can't be used by other blocks.**
Otherwise a parent would build on a block that isn't finished, and the only
record of that would be a line in the child's BUILD file, which nobody
reading the parent would look at. `name` is then a target that fails when
anything depends on it, printing the reason, and the library is
`name_library`, visible only to the block's package and to scratch code. The
block's source files are private to its package, so they can't be used
without the library either. This holds on every PDK, even those where the
block passes: a parent can only use it once the failure is fixed, or once
the block drops the parameters of the PDK where it fails. Changing a block
that has parents so that it fails post-layout means fixing or removing the
parents first; `bazel test //...` fails until then. A test of a block that is
known to fail (`ic/ledare/known_failure_test`) checks that a parent can't be
built.
*Rejected:* relying on the parent's own post-layout spec (it can be marked
as a known failure too, silencing the child's); private visibility (the
error wouldn't say why, and invites widening the visibility); blocking only
the PDKs where the block fails (a provider passing the known failures to
parents, and parents accepting them in their BUILD files, which hides them
again).

**Extraction: Magic, with coupling capacitances and wire resistance.** Every
net becomes a network of resistors (`extract do resistance`), with its
capacitance to the substrate spread over the network's nodes (see below).
Magic's defaults leave out nets
whose resistance it estimates at under 10 ohms or whose RC delay at under 1
ps; both are off, as resistance matters at DC too (e.g. in a current
mirror's sources) and the estimate leaves out contacts and vias: a GF180MCU
transistor's drain wiring estimated under 10 ohms had 15. Resistance is not
small: glayout's lowest routing layer on SKY130 is local interconnect, 12.8
ohms per square, and its matched pairs reach their gates through poly, so
the StrongARM has 100 to 800 ohms between an output and the latch's gates.
With it, the inverter's post-layout delay at the slow corner grew by 18 %
(SKY130) and 1 % (GF180MCU), and the StrongARM's decision time on GF180MCU
by 2 %; simulating the StrongARM takes 5 times as long (a transient: 1.1 s
against 0.2 s). Extraction is a build action, so its netlist is cached and
can be looked at (`bazel-bin/.../name_<pdk>_extracted.spice`).

**Extraction keeps every resistor.** When Magic prunes resistors under
`minres` (default 1 ohm), it can merge a port's node into a neighbour, which
keeps the neighbour's name and leaves the port connected to nothing. With
`minres` at 1 milliohm it prunes nothing, and extraction fails if a pin of
the netlist is unused. A test checks that a long wire adds its sheet
resistance times its squares, within 5 %, between a pin and a transistor.

**Each net keeps the capacitance Magic extracts for it, spread over its
resistor network.** Magic's resistance extraction (`extresist`, still in
8.3.685) got the networks' capacitance wrong: it spread only a net's
coupling capacitance over the network, as capacitance to the substrate, and
left out the net's own capacitance to the substrate. A net that its network
replaces, which is any net without a label, lost its capacitance to the
substrate and its coupling to other nets: the node between the stages of a
two-inverter buffer had 2.4 fF instead of 5.4 on SKY130. A net with a label
kept both and got its coupling a second time: the StrongARM's outputs had
21.4 fF instead of 12.3 on GF180MCU (both with Magic 8.3.678). Ledare's Magic
is patched (`tools/magic/extresist_capacitance.patch`): a network's nodes
share the net's capacitance to the substrate by area, a net that keeps its
node has its lumped copy taken off with an `adjust` record, and the coupling
capacitances of a net that its network replaces go from the network's
largest node. A test checks that every net has the same capacitances with
resistance as without, labelled or not. Correcting it made the inverter's
post-layout delay 7 % shorter on both PDKs and the StrongARM's decision time
on GF180MCU 22 % shorter; most of what had been attributed to wire
resistance was the doubled coupling.
*Rejected:* correcting Magic's netlist afterwards, from its .ext and .res.ext
files, which Ledare did at first, in Python (it relied on file formats and
node names that Magic doesn't document and could change in any release; it
spread coupling over the nodes of a net, which moved the StrongARM's decision
time by 0.2 % and took twice as long to simulate); spreading coupling over
the networks' nodes in the patch (Magic would have to keep every network
until the end of a cell); labelling every net (no net would lose its
capacitance, but coupling would still count twice).

**Extraction gives the same netlist in every run.** Magic 8.3.685 wrote
different files from the same layout from one run to the next (upstream
issue #538). Some of its hash tables are keyed by where things are in memory,
which address space layout randomization changes from run to run. Their
order decided the order of coupling capacitances in the `.ext` files and
netlists, and which triangles of resistors `extresist` turned into Ys, which
changed the networks: the StrongARM's netlist on SKY130 had one node more or
fewer from one run to the next. A build action that isn't deterministic
gives different post-layout results on another machine or after a cache
eviction, with nothing changed. Ledare's Magic is patched
(`tools/magic/deterministic_extraction.patch`): coupling capacitances are
written sorted by the names of their nodes, triangles are looked for in the
order of a node's list of resistors, and devices are sorted by the names of
their nodes rather than by their addresses. The flattened copy of a
hierarchical layout is written with a fixed time, which Magic copies into its
`.ext` file. A test extracts a layout three times and compares the files;
without the patch, they differed most of the time on SKY130, and sometimes
on GF180MCU.
*Rejected:* running Magic without address randomization (`setarch -R`, or
`personality(ADDR_NO_RANDOMIZE)` in its launcher; the order would still
depend on addresses, which differ with the environment, the build and the
machine, and Docker's default seccomp profile refuses the call); sorting
Magic's files afterwards in Python (it would fix the order but not the
networks, and it would depend on the files' formats again).

**Tools run in UTC.** Magic reads a GDS cell's date in the local time zone
(with `mktime`) and writes it into the cell's `.ext` file, and Bazel doesn't
pass `TZ` to actions and tests, so the date came from the machine's
`/etc/localtime`. Netlists have no date, but LVS tests keep their `.ext`
files in their outputs, which would then differ between machines in
different time zones. `eda.py` sets `TZ=UTC` for Magic, netgen and KLayout,
as it sets the runfiles variables; the extraction test runs in three time
zones.
*Rejected:* `--action_env=TZ=UTC` and `--test_env=TZ=UTC` in `.bazelrc`
(every action's cache key changes, and `bazel run` binaries such as sweeps
don't get it); Magic's `gds datestamp` (it replaces the GDS's dates rather
than reading them the same everywhere, and covers only Magic); patching
Magic to read dates as UTC (`timegm`; a patch for what an environment
variable does).

**Extracted netlists are in physical units.** For GF180MCU, Magic writes
sizes in its internal units with `.option scale=5n`, which ngspice applies to
the whole netlist and so rescales every other device in a testbench;
`ext2spice scale off` avoids that. A test simulates an extracted transistor
next to its schematic in one testbench and checks that they conduct the same
current, which fails with Magic's default.

**The extracted subcircuit is renamed `<module>_extracted`.** Magic names it
after the top cell, which is the schematic module's name, so a netlist with
both (e.g. a testbench comparing them, or a block using another block's
schematic and layout) would define it twice. The netlister also rejects two
modules with the same subcircuit name.

**Layouts are rendered to PNG by KLayout's view, with the PDK's layer
properties.** Looking at a layout is how to see why it is large or where a
wire runs, and coding agents can read images but can't run a GUI. The pip
`klayout` package's `LayoutView` renders without Qt or a display, and the
PDKs' `.lyp` files give the colours and patterns designers know from
KLayout. The descriptor names the file (`klayout_layer_properties`); the
PDK's KLayout files are otherwise left out of its targets, so of them the
tool's runfiles get only the `.lyp`. Each block gets a `<block>_<pdk>_render`
genrule, tagged manual: it is cheap, but nothing checks it, and building
every block's images in `//...` would be waste.
*Rejected:* drawing polygons with matplotlib or gdstk's SVG output (own
colour scheme, and SVG is not an image agents can read); the KLayout we
build from source (it is limited to `strmrun`, without the layout view,
libpng or Python); a test that writes the image to its outputs (a render is
not a check, and tests are for checks).

## Deferred

* **Denser layouts.** Layouts built from glayout's transistors put each
  device's source, drain and gate on wires across its row, give each row a
  tie ring, and route between rows in tracks beside them. On SKY130, the
  StrongARM's wiring adds 8 to 10 fF to each of its outputs and internal
  nodes and makes its decisions twice as slow as its transistors alone would.
* **Optimizer and gm/Id characterization.**

* **More for blocks of blocks.** Running an inner block's spec at the sizes a
  parent gives it (its limits often assume its own load, so a parent would
  opt in per test); simulating a parent with some blocks' extracted netlists
  in place of their schematics (`Block.instance` and `ExternalSpice` modules
  allow it); extracting large hierarchies cell by cell; placement helpers for
  arrays; options for a block's layout that don't change its circuit.

## Open questions

None currently.
