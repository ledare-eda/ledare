# Ledare design decisions

Each entry states a decision, why it was made, and what was rejected. Open
questions are at the end.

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

**The layout engine stays in Python until its model holds; then its
geometric core moves to Rust, whole.** The rows engine's concepts still
change: twins, lost nets' tracks and their tiers, the four-track crossing
and one pin per crossing net all came in the last weeks (!21, !25, !27,
!29, !32), and a split into a generator, a plan format and a library that
draws any plan is proposed (see [proposals/rows_scaffolding.md](proposals/rows_scaffolding.md)).
Ported now, it would be ported twice; in Python, a block's author can read
and step through the code that draws the block; and speed is no reason
yet, as a block's layout generator takes 2 to 21 ms and a random picture
of two to four rows 4 to 6 ms. The geometric core (`tech`, `geometry`,
`primitives`, `mos`, the rows engine, `connectivity`, and `cell`'s `Shape`
and `Pin`, which they return) moves to Rust behind PyO3 when one of these
holds: the plan model has held through three or four new blocks without
its concepts changing; enumerating and scoring plans starts, where
thousands of plans per picture at 5 to 20 ms each take minutes; or the
engine's bugs keep being of the kind types catch. The port is mechanical,
module by module, gated by the golden hashes of every block, test picture
and random picture, with the Python engine as the reference until the two
agree everywhere. From then, Rust owns everything that computes geometry,
and Python everything that runs block code or external tools. So the rest
of the geometry follows the core, by the same rule, calling it through the
extension until it does: `passives` (resistors and capacitors) and
`Layout`'s wiring and spacing (`connect`'s via stacks, `side_by_side`, the
clearances). `Layout` itself, which block code calls, and the code that
writes GDS and runs the checks' tools stay in Python. So that the port
stays mechanical, the engine's stages stay functions of plain data, the
plan's proto holds nothing that only Python has, and the rows' validator
returns plain data (a path into the plan, what is wrong and what would be
valid), which Python renders with the statement and where it was written.
Unlike the schematic parser, which runs once per drawing and is cached by
it, the core is called in-process from block code, so it must be an
extension, and its stubs for ty are part of the port's cost: they cover
the types that Python code and block code use (`Rect`, `Transform`,
`Tech`, `Shape` and `Pin`, about 40 methods today) and the entry points
that `Layout` calls. *Rejected:* Rust for the rows engine alone (it draws
every row with `tech`, `geometry`, `primitives` and `mos`, which would
then exist in both languages, kept in step); a subprocess per call, as the
parser is (layout generators call the core many times per block, each
time with the PDK's rules and the shapes drawn so far); staying in Python
for good (enumeration and a solver need the speed, and Rust's types show
what Python's don't: a stage that changes data that other stages read
must take it as `&mut`, where `routing.routed` sets `MosRow.up` on the
rows it is given without its signature saying so).

## Schematics and circuits

**Schematic requirements compose through `intents=`.** Structural symmetry
(`Symmetric`, `Mirrored`), geometric matching and electrical matching are
independent requirements. `minimal_match`, `moderate_match` and `precise_match`
are ordinary immutable helpers that emit the usual analog-design bundles.
Their `electrical=` argument replaces only that helper's electrical contribution:
omitted means the preset, an empty tuple means none. It cannot subtract a
requirement contributed elsewhere. Expand before hashing into explicit geometric
and electrical properties in the circuit proto; checkers consume those fields,
never infer requirements from a grade. Reports may derive a geometric preset
label for readability, including "custom" for other combinations. Identical
requirements deduplicate, requirements on the same members combine by union,
and declaration order is immaterial. `Block.requirements` and
`describe_intents()` expose the effective contract and every contributing
helper/declaration. Provenance stays outside the circuit hash, so equivalent
handwritten and helper declarations have the same identity.

Code generators call `Netlist.add_intents`; the verb makes its mutation explicit.
The decorator's `intents=` remains a declarative argument. *Rejected:*
`Netlist.intents`, which reads like an accessor.

`Symmetric` and `Mirrored` retain validation and the physical relationship,
without implicit electrical equality. Existing blocks explicitly add
`ParasiticSymmetry()` to retain their old C/R checks and use matching presets
with their old electrical defaults; this migration changes no sizes, layout
choices or Spec limits. A group coupling check may reuse the mirror comparison
only while an active electrical equality requirement covers it. Structural
correspondence alone cannot make that independent requirement disappear.
`ParasiticSymmetry` can select C or R and comparisons touching named local nets;
multiple declarations add requirements. A parent can impose its own equality
on its flattened circuit; a child's declarations remain in its module and
its own checks. This does not export behavioral budgets or prove performance
in a new parent environment.

The electrical intent is named `ParasiticSymmetry`: it states the required
property of wiring parasitics under the declared mirror correspondence.
*Rejected:* `MirrorEquivalent` (suggests a broader equivalence than the C/R
checks establish); `MirrorParasiticsMatch` ("mirror parasitics" does not clearly
express that correspondence).

*Rejected:* keeping implicit electrical effects in multiple grade consumers
(overrides would be incomplete or depend on checker knowledge); a public
string-grade helper (named helpers read directly and support their own
signatures); fixed helpers without electrical overrides (cannot express the
intentional refinements that motivated this split); separate arguments with
projections of a shared preset (easy to omit its electrical projection);
last-declaration-wins overrides (order-dependent and can erase independent
requirements); hashing provenance (equivalent contracts would name different
circuits). Fitted capacitance acceptance budgets, behavior decorators,
sensitivity models and causal diagnostics are not part of this change. The
ordinary Spec continues to judge circuit behavior; characterizations and
layout techniques can proceed independently. These decisions supersede the
implicit electrical coupling of pairs and grades described in older entries.

**Parasitic symmetry supports named capacitance exceptions, local to each
requirement.** `ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"),))`
removes the equality of that unordered net pair and its mirror image from
this declaration only. All other selected capacitance and resistance
comparisons remain, including those involving new nets or extraction-only
substrate nodes. A `nets` inclusion list can further limit the scope.
Another declaration requiring the same comparison restores it, and an
independent group coupling requirement still runs when mirror equality
no longer covers it. This preserves !83's additive, order-independent
composition.

The circuit proto stores named net pairs, not an enumeration of all other
nets. Canonicalization merges the scopes by property, retaining an exception
only if no contributing declaration requires that comparison. Reversed pairs,
either mirror side, duplicates and declaration order give the same contract
and hash. Contract inspection exposes the effective exclusions and their
contributing declarations. Invalid exclusions are preserved for validation
even alongside an unrestricted requirement: both nets must exist, differ,
and identify a nontrivial mirror comparison within the declaration's scope;
capacitance must be enabled. Partial mirrored maps use the same symmetric
fallback as the checker.

*Rejected:* global removal intents or last-declaration-wins overrides (could
erase another declaration's requirement); excluding whole nets (would also
remove unrelated couplings); compiling exceptions to an inclusion list
(new nets would silently escape the contract); accepting misspelled,
out-of-scope or self-mirrored exclusions as no-ops (would hide a mistaken
contract); adding resistance exceptions without a use case.

**StrongARM accepts unequal output-to-supply capacitances through its electrical
contract.** Its five structural pairs and geometric/group requirements stay.
`ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"), ("outp", "vss")))`
removes exactly the two output-to-supply equalities and retains every other
capacitance and resistance comparison. The contract is fixed across PDKs
and crossing styles. A small StrongARM regression checks the exceptions
and retained couplings; framework tests cover composition, validation,
identity, resistance and independent group requirements. The earlier
inclusion-list implementation needed an exhaustive net inventory and a
guard against extraction-only nodes; named exceptions remove that dependency.

The extracted circuit's ordinary Spec bounds the effect of unequal output
loads with unchanged decision, delay, energy, Monte Carlo, gradient and
systematic-offset checks. The ±1.5 mV threshold endpoint and 125 µV half-width
limits remain provisional regression guards, not an ADC allocation. Numerical
refinement still explicitly tests both crossing styles. Raw imbalances and
the clock/load cancellation diagnostics stay in the README; accepting the
trade-off does not establish history independence or performance under
different source, clock, load or reset conditions.

Both retained sweeps pass DRC, LVS, the selected mirror checks and every
schematic/extracted Spec condition. GF180 adopts two tracks: area 240.66
rather than 257.09 µm², worst decision 653.2 rather than 695.3 ps, greatest
energy 1.468 rather than 1.508 pJ, and greatest systematic-offset bracket
magnitude 350 µV rather than 1.05 mV. SKY130 retains four: two tracks save
2.9 % area but worsen delay, energy and the offset bracket, with input-history
dependence in the retained near-threshold probe. The rows engine's default
remains four tracks. This closes the intentional-asymmetry part of
proposals/rows_scaffolding.md's step 4 using !83's intents with named
capacitance exceptions.

*Rejected:* removing all capacitance requirements (would lose useful
regression checks on inputs, clock and internal nodes); selecting outputs
or supplies in the capacitance intent (the selector includes every comparison
touching those nets, restoring the two equalities being removed); a contract
conditional on `outputs_crossing` (a technique must meet the circuit's
requirements, not choose them); fitted capacitance budgets or a global
tolerance relaxation (the measured cancellation has a circuit-specific
effect); `known_asymmetries` (would disable the entire ordinary symmetry
test); enumerating every non-exempt net in an inclusion list (obscures the
contract and can omit new couplings); adopting two tracks on both PDKs for
uniformity (the measured trade-offs differ).

**ASCII drawings for hand-designed cells, code for generated structure.** Both
produce the same circuit representation. Drawings are readable for humans in
a way connection lists are not; generated structure (arrays, binary weighting)
is clearer as code.
*Rejected:* code only (hard for humans to follow even for small cells).

**Code for wiring that only connects pins to named nets.** If every pin
in a drawing only has a wire to a net label (or is a bracketed pin on its
own net), write the connections with `Netlist.add` or `Netlist.place`.
This applies to benches and generators alike. Such a drawing is already
a connection list, spread across an aligned picture and a separate parts
dictionary; code keeps each part, its value and its connections together.
Keep drawings whose arrangement and wires help a reader follow the
topology, as in the inverter's schematic. Testbench netlists use
`Module.TESTBENCH` and build with `ground(GROUND)`, just as drawn benches
do, preserving names used by analyses and probes.
*Rejected:* ASCII for every hand-written circuit (alignment work without
the readability benefit when every wire ends at a label); code for every
bench (a bench may have topology worth drawing); a new wiring API (the
existing `Netlist` already expresses these connections).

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

**A block sized for another target is another block, declared in the
first one's package.** A spec has one set of limits per PDK and a block
one parameter file per PDK, so the same circuit sized for another target
(the OTA for bandwidth, `ota_fast`, or for a low offset, `ota_low_offset`)
is a `ledare_block` of its own: its own spec, parameter files and, if its
picture differs, layout generator in its `srcs`, and the first block's
library in its `deps` for the schematic and the bench. Declarations in
one package can use each other's targets. Each file is in one block's
`srcs`, so that it has one owner and one purity test; Bazel would accept
a file in two (the macro's `exports_files` of it twice), so that is a
convention, not a check. `ledare_block` needs no change: the generator
and the layout generator are named by module, which the library provides.
Only its docstring changed, which said that `srcs` held the generator,
the bench and the spec, and that the layout generator's file must be in
it: they may be in another block's library in `deps`, as `ota_fast` uses
the base OTA's schematic, bench and layout generator, whose purity test
checks them. `ledare_block` names a block's golden test and file after
the block (`ota_fast_layout_golden.textproto`), so each variant pins what
its layout generator draws from its own sizes, also a generator that
another block's library provides.
The schematic's mirrored pairs come with it, so every variant's picture
must mirror them, whether its target needs matching or not.
*Rejected:* a package per variant (it would work alike, through the
library, but the variants' specs, parameters and READMEs would be apart
from the circuit they size, and their results apart from the base's they
are compared with); variants as parameter files under one block (one
spec, one set of limits); a copy of the schematic per variant (two
drawings to keep alike).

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

**Resistors and capacitors are netlisted as the PDKs' schematic symbols
write them.** Ledare wrote them with every geometry parameter and the PDKs'
multiplier parameters, which broke simulation and LVS: `par`, `mult` and
`mf` put nothing in parallel (two `ppolyf_u_1k` with `par=2` had the
resistance of one, in ngspice and in netgen), Magic extracts SKY130's
`res_high_po_0p35` without a `w` (netgen reported a property error), and
GF180MCU's netgen setup knows its MIM capacitor only as `cap_mim_2f0fF`,
with a case-sensitive Tcl search (Ledare's `cap_mim_2f0ff` was a device
mismatch). The PDKs' xschem symbols write what LVS expects: parallel devices
as `m`, alongside the parameter the mismatch model counts them with (`mult`
and `mf` on SKY130), and no `w` for SKY130's fixed-width resistor. The
descriptor's `SpiceGeometry` says which, and spells the MIM capacitor as
the setup does; ngspice ignores case. A conformance test checks that a
multiplier of 2 halves a resistance and doubles a capacitance. *Rejected:* a
Ledare netgen setup that sources the PDK's and adds the missing `equate` and
property deletions (it works, but changes the PDK's signoff LVS to match a
spelling, and multipliers would still need `m`).

**Netlists give MOSFETs their layout's source and drain geometry.** Without
`ad`, `as`, `pd` and `ps`, the models leave out junction capacitance, which
made schematics optimistic: for the StrongARM on SKY130, about 25 % of the
gap between schematic and post-layout decision times (measured when the
extraction overstated the outputs' capacitance, which widened the gap). The
netlister computes them from the diffusion lengths that Ledare's rows draw
(`mos.dimensions`), which the PDK descriptor records (`SourceDrain`): all of
a device's gates, of its fingers and multipliers alike, share one row of
diffusion regions, alternately source and drain, with the source at both
ends when there is an even number of gates. A
test checks the descriptors' lengths against the rows', and a layout test
extracts transistors of several sizes and checks that every net gets the
same area and perimeter as in the netlist. A device that shares diffusion
with its neighbours in a row, or that a picture splits, gets the junctions
of a device alone in a row. *Rejected:* the formulas of xschem's symbols,
which assume one diffusion length; multipliers as separate rows, each with
two ends, as glayout drew them (a transistor of one finger and two
multipliers then had more than twice the drain area in its netlist that it
has in its layout: 2.40 against 1.04 um^2 on GF180MCU).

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

**Symmetry is declared in the schematic, as pairs of mirror images.** A
module lists the devices or instances that are each other's mirror image
(`Netlist.symmetric`, `symmetric=` in `@schematic`, a `SymmetryPair`
constraint); a part in no pair is its own. The pairs map each net to its
mirror image, and validation checks that the map is a symmetry of the
circuit: each net has one mirror image, which maps back to it, paired parts
are the same but for their nets, and a port's mirror image is a port. A
part's two ends (a MOSFET's source and drain, a resistor's or capacitor's)
may be either way round in its mirror image, as they are in the circuit, so
a switch or a capacitor between the two sides is its own mirror image, with
its ends swapped; which way round is found from the other nets' images. An
instance that is its own mirror image maps its ports by its module's own
symmetry, so a symmetric block can sit on the axis of its parent; a module
without pairs claims no symmetry, so it can use a symmetric block any way. After
layout, the map says which parasitics must be equal (see the layout
section). *Rejected:* deriving the map from the rows picture's axis (a
mirrored pair is not always a symmetry: a current mirror's two transistors
are matched, but one is diode-connected; and a symmetry is a property of the
circuit, which the schematic can check before there is a layout).

**A picture's axis mirrors the schematic's pairs.** The pairs and the `|` of
a rows picture say the same thing twice, so `Layout.rows` checks that they
agree, before it draws: a picture with an axis mirrors each symmetric or
mirrored pair that it draws, and puts no paired device on the axis or
mirrors it to another. Every pair of different transistors that it mirrors
must be declared: as symmetric pairs if they are a symmetry of the circuit
(below), and otherwise as mirrored pairs, as for an OTA's current mirror
load, which the layout mirrors to match it, but whose diode is on one side;
either way, their parasitics are then checked, as far as the circuit
allows. Without the check, a symmetric circuit drawn with an axis but
without pairs in its schematic passed its symmetry test without comparing
anything, and so did the OTA, whose pairs it couldn't declare. A picture
without an axis isn't checked: a common centroid row (`M1 M2 M2 M1`) is
symmetric another way. But its nets are routed as they come, so their
parasitics aren't mirror images: the preamplifier's input pair, drawn as a
common-centroid quad without an axis (`M1 M2 M2 M1` over `M2 M1 M1 M2`),
had 18 parasitics that differed from their mirror images' on GF180MCU,
resistances by up to 22 % and capacitances by up to a factor of 2.9. Drawn
as a cross-coupled quad with an axis (`M1 M2 | M1 M2` over
`M2 M1 | M2 M1`), it is common-centroid and mirror symmetric, and passes
the symmetry test. *Rejected:* filling in the right half of the picture
from the pairs (the picture is a drawing of the layout, to be read);
allowing undeclared mirroring where it is no symmetry, as the first version
did (nothing was compared for such pictures).

**The picture's pairs are completed into a symmetry.** The picture draws only
transistors, so a symmetry often needs more pairs than it shows: a
differential pair's load resistors, capacitors or blocks are drawn elsewhere.
Tried with only the picture's pairs, and every other part its own mirror
image, a resistor-loaded pair was no symmetry, so its missing declaration
went unnoticed. `symmetry.complete` searches for a symmetry that has one of
the picture's pairs that aren't declared symmetric (each in turn, mirrored
ones too) and the declared ones. The picture's other pairs may be pairs or
their own mirror images (a current mirror's, mirrored only to match it,
doesn't hide a symmetric pair beside it), and so may mirrored pairs drawn
elsewhere; every other device it draws, on the axis or in a row without
one, is its own mirror image; and a part drawn elsewhere may be its own
mirror image or that of another of its kind and size. Each step gives a
mirror image to the part with the fewest left, by the nets' mirror images
so far, trying each in turn, and which way round its ends are; a part with
one left gets it without a guess. `mirror` checks declared pairs with the
same search, so a part on the axis that joins the two sides, such as an
equalising switch, no longer depends on its name for which way round its
ends are taken. The error names the first symmetry's pairs to declare, also
those drawn elsewhere, and a mirrored pair among them is to be declared
symmetric instead: validation finds a mirrored pair's symmetry with
resistors, capacitors and blocks (below), but takes other transistors for
their own mirror images, so a differential pair declared mirrored, whose
cascodes the picture mirrors, is left to the picture. The pairs that are
in no symmetry, and not mirrored, are to be declared mirrored. The search
gives up after 1000 tries (162 parts take 0.1 s), and then takes the pair
for no symmetry. *Rejected:* finding every symmetry of a schematic without a
picture (a circuit has many that nobody draws as mirror images:
interchangeable bias branches, identical buffers); asking only about the
picture's pairs (above); pairing parts one after another in name order,
guessing which way round each one's ends are (it missed symmetries that a
later part decided).

**A circuit that isn't symmetric declares mirrored pairs, and the nets that
they give mirror images are checked.** A five-transistor OTA's current
mirror load has its diode on one side, so no pairs are a symmetry of it,
but its layout mirrors the input pair and the load to match them, and the
input pair's parasitics matter: the tail's resistances from the two
sources, the inputs' capacitances. Its schematic declares them as mirrored
pairs, a constraint of their own (`MirroredPair`, from `mirrored=` in
`@schematic` or `Netlist.mirrored`); a `MatchGroup`, of two parts or more,
still says only that parts must be matched, arranged however the layout
likes. `symmetry.partial` maps each net that has a mirror image when the
symmetric and the mirrored pairs are pairs and every other part is its own
mirror image: a net whose terminals map it to more than one net has none,
and neither have the nets it would map to, as in the rows (see "Nets whose
terminals mirror to more than one net are routed as they come"). In the
OTA, `inp` and `inn` are each other's, the tail, the bias and the supplies
their own, and `x` (the diode's gate and drain) and `out` have none. A
part's ends go the way round that leaves the most nets a mirror image
(`_most_mirrored`): a search in which a part whose ends go only one way
round without giving a net a second mirror image goes that way, and the
others try both ways, as written first; it keeps the first map that leaves
the most nets one, and gives up after 1000 tries with the best so far.
Validation checks that mirrored parts are alike, as symmetric pairs' are,
that a part is in one pair at most, that a port's mirror image is a port,
and that no mirrored pair is in a symmetry of the circuit (`complete`) with
the symmetric pairs, the other mirrored pairs as pairs or their own mirror
images, and the pairs of resistors, capacitors or blocks that it needs:
such a pair must be declared symmetric, with those, so that `mirrored=`
can't weaken the checks of a symmetric circuit, as a differential pair
declared mirrored without its loads would (the loads, their own mirror
images, would take its outputs' images). Every other transistor is its own
mirror image there, as a rows picture says which transistors it mirrors,
and the schematic must declare those (above): a differential pair whose
cascodes are drawn as a common centroid row is a mirrored pair, though with
the cascodes it would be a symmetry. The symmetry test compares the nets
that have a mirror image, and lists those without one (`unmirrored` in its
report), so that a reader sees what wasn't compared. An instance on its
parent's axis still maps by its block's symmetric pairs only, as its
parent maps its ports by them; the block's own test checks its mirrored
pairs. With symmetric and mirrored pairs, the symmetric ones are a symmetry
by themselves, with the mirrored parts their own mirror images, and the
test compares the parasitics of a net that the mirrored pairs give no
mirror image through it: the tail of a differential pair, fed by a current
mirror that the layout mirrors to match it, whose diode is on one side,
has none by the mirrored pairs, but its resistances from the pair's sources
matter as much as without them. *Rejected:* making symmetric pairs partial
instead, so that they needn't be a symmetry (validation would no longer
catch a wrong pair, such as one whose sides' gates are swapped); a
`MatchGroup` of two (a group of two meant something other than a group of
three, so a one-bit capacitor array and a divider of one unit on each side
of its output, whose layouts don't mirror the two parts that they match,
had to leave their groups out, and any block that matches exactly two
parts would trip over it); comparing nothing for a circuit that isn't
symmetric, as before (the OTA's tail and inputs went unchecked, though its
offset depends on them); taking a part's ends as written where the nets'
mirror images so far don't say which way round they are, as the first
version did (whether a net was compared depended on the name of an
equalising resistor, or on which way round a resistor's ends were
written); comparing only through the map with both kinds of pairs
(declaring a bias mirror as a mirrored pair, as a picture's check asks,
cost the tail the checks that the symmetry gave it); a validation that searches
for a symmetry of the declared pairs alone (a differential pair declared
mirrored without its resistor loads passed, and its outputs went uncompared) or
that lets every other part be paired (a pair whose cascodes are a common
centroid row could be declared neither way).

**Mirrored pairs keep their structural intent, with a name distinct from
matching.** The pair declaration is `mirrored=` in `@schematic`,
`Netlist.mirrored`, and `MirroredPair` in the circuit, formerly `matched=`,
`Netlist.matched`, and `MatchedPair`. `matching=` and `Netlist.match` keep
their meaning: groups whose members must match at a stated level, however
the layout arranges them. The pair's name now says what it requires rather
than sounding like another spelling of the group's declaration.

The pair stays beside the circuit as an independent structural requirement.
Rows check the declared relationship cheaply, extraction checks the
corresponding parasitics, and simulation checks the circuit's behaviour.
These checks complement each other: the models and conditions of a passing
simulation need not cover every effect that the structure protects against.
The layout chooses the axis, finger arrangement, spacing and routing; an
alternative that passes simulation still has to meet the declared pair
relationship. Accepting another relationship changes the design requirement.
The rename preserves validation and checks. `Constraint.mirrored` keeps
field number 3, and the pair's `a` and `b` keep 1 and 2, preserving binary
circuits, content hashes and layout goldens; Python and textproto callers
use the new names.
*Rejected:* keeping `matched` (too easy to confuse with `matching`);
retaining an alias (two names for the same declaration); moving the pair
solely into the layout or deriving the requirement from its rows (changing
the implementation could also remove its checks); removing the pair in
favour of groups and simulation (groups do not declare the mirror map of
distinct nets, and passing simulation alone does not establish the
structural requirement).

**Matched groups say which parts must match, and how well, by a level.**
A `MatchGroup` (`Netlist.match(*members, level=)`, or `matching=` in
`@schematic`) has a level: minimal, moderate or precise, the names of
Hastings's grades of matching, each here a set of layout techniques that
asks for everything the one below it does, not a mismatch (see "Symmetry
and matching" in [concepts.md](concepts.md); what each level asks of a
layout, and how it is to be checked, is in
[proposals/matching.md](proposals/matching.md)). The level is required
(`LEVEL_UNSPECIFIED` is invalid), as a group without one says nothing that
a check can act on. Circuit validation also rejects unknown numeric level
values, which proto3 preserves: it names the value and group before a
layout check tries to choose rules for an unsupported level. Deferring
this to the matching test was rejected because it lets an invalid circuit
pass validation and reports it later as a missing level.
`MatchGroup` keeps its meaning, parts that must match
however a layout arranges them, and only gains the level; the pairs keep
theirs, which parts a layout mirrors, and a block may declare both. A part
may be in several groups at different levels: a folded cascode's sinks
match each other precisely, and their diode matches them moderately.
Variants of one schematic that differ in target, as the OTA's three do,
need levels of their own, so `matching=` may also be a function of the
parameters, as `@generator`'s `ports=` may, and such a family states its
levels in its parameters, which are part of the module's content as its
sizes are. Groups are constraints, part of the content hash, so a block
that declares or changes one gets a new module name, and its golden
entries new hashes with the same shapes: the capacitor array's group is
precise (a DAC's capacitors, whose ratios set its linearity) and the
divider's moderate (the resistors that set its ratio), and both blocks'
entries changed so. The matching test checks a layout against its groups'
levels (see "A layout's matched groups are measured by a test per block
and PDK" in the layout section).
*Rejected:* a target per group in millivolts or percent (a layout can't be
checked against one without a model of what the layout does to the
mismatch, and neither PDK has one: no gradients, no well proximity, and
stress only on SKY130, whose SA and SB no netlist gives; the random part
is the spec's, by Monte Carlo); techniques chosen one by one per group
(`common_centroid=True, dummies=True`, as constraint-driven flows do:
every block would restate the same combinations, and one that leaves a
technique out is the shortfall that a level is there to report); levels
on the symmetric and mirrored pairs (pairs can't say a ratioed mirror, a
bank or a group of three, and they say what is whose mirror image, which
isn't how well parts match); a new message beside `MatchGroup` (two ways
to say that parts match); an optional level (a group that no check can
act on); inferring groups from the circuit (the StrongARM's reset
switches share `clk` and `vdd` without having to match, and no level can
be inferred) or from the rows that a block writes (they are what is to be
checked); levels beside the spec in `ledare_block` rather than in the
parameters (a group's level in two places, and the module without it).

**A matched group is two or more parts of one kind and one unit.**
Validation checks that a group has a level and two members or more, none
named twice, each a part of the module; that they are all MOSFETs, all
PDK resistors, all PDK capacitors, or instances of one module; that
MOSFET members have one polarity, cell, finger width and length, and
resistors and capacitors one cell, width and length; and that no two
groups have the same members, in any order, so that a group's members
name it (`M1/M2`), as they do in the matching test's report and in
`known_mismatches`. Members needn't be of one size: a member is a whole
number of units (a MOSFET's fingers times its multiplier, a resistor's or
capacitor's multiplier), so members of different numbers state a ratio
as well as a match (a current mirror's 1 : 2, the mirror bank's
2 : 2 : 2 : 4 : 8), and the matching test compares members per unit.
*Rejected:* members of one size (a ratioed mirror, which a ratio is what
makes, couldn't be a group); members of any kind (a MOSFET and a resistor
have no unit to compare, and an ideal element matches by definition); two
groups of the same members at two levels (which one holds would be
unclear, and the lower says nothing that the higher doesn't).

**A family's levels are fields of its parameters, of the circuit's own
enum.** The OTA's three blocks share a schematic whose input pair and
load must match moderately in the base OTA and the fast one, and
precisely in the low-offset one, so `OtaParams` has `input_matching`
and `load_matching`, of type `ledare.MatchGroup.Level`, required, and
each parameter file sets them, with why, beside the sizes. `matching=` is
a function of the parameters that turns each into a level with
`schematic.level`, which fails for `LEVEL_UNSPECIFIED`; the tail mirror,
minimal in all three, is a level in the function. A misspelt level fails
as the file is parsed, as an unknown field does.
*Rejected:* strings (`"precise"`, which only the generator would find
misspelt); an enum of the parameters' own, in `parameters.proto` (two
enums for one thing, as a message beside `MatchGroup` would be two ways
to say that parts match); defaults that only the variants that differ
override (a parameter file wouldn't say how well its pair must match, and
a new variant would inherit a level that its target never asked for);
groups in the parameters (`groups { members: "M1" members: "M2" level:
PRECISE }`: every variant would restate which parts are groups, which is
the schematic's, and could leave one out).

**A drawing may be a function of the parameters, for variants that have
parts that others don't.** The mirror bank's schematic dummy MD is a part
only when its parameters choose the schematic's dummies over the rows'
(`dummies: SCHEMATIC`), and a drawing's elements must be the function's
parts, each way. So `@schematic(drawing=...)` takes the drawing, or a
function from the parameters to it, as `matching=` takes the groups: the
mirror bank's draws its units, and MD below them when the parameters
want it. The drawing's text is no part of the circuit, so a variant
drawn with a function names the module that the same parts drawn once
would.
*Rejected:* the schematic as code (`@generator`), whose connection lists
are what drawings are for; two schematics (a parameter that only one of
them reads, and the units drawn twice); MD always in the schematic, with
the layout drawing it only for some variants (`finish` and LVS would find
a device that the layout doesn't draw).

**Source locations are excluded from the content hash.** Editing whitespace in
a drawing shouldn't invalidate cached simulations.

## Specs

**The current-steering DAC opens the two-dimensional array gate with a
working circuit and measured alternatives.** `ic/blocks/current_dac` is a
three-bit binary-weighted NMOS sink DAC, using complementary controls
supplied by its parent and a current receiver. Three
bits give an exhaustive transfer and a major carry, 3 to 4, while leaving
its post-layout Monte Carlo and gradient measurements affordable. A fixed
dummy LSB is permanently steered to the negative output, making eight
LSBs of output current and zero differential current at code four; it is
an electrical load, distinct from the nonconducting row-end dummies. The
5 µA reference gives a 45 µA design current with the reference included.
The example interface updates at 1 MS/s, with 1 ns complementary edges
and a 500 ns recovery allowance. Its numerical accuracy allocation is
explicitly a chosen coarse-trim target, not a requirement of the SAR ADC.
Static transfers cover ideal voltage clamps and the loaded receiver's
complete transfer; updates see 100 ohms to an ideal half-supply source at
each output, with the same resistance in the independent final DC point.
The loaded static case prevents that target from hiding code-dependent
DC drops. Ideal current clamps exposed trapezoidal
ringing in GF180MCU, which interpolation at one sample could hide; the
last-excursion and raw-sample checks caught it. A finite input impedance
defines the receiver boundary without claiming its bandwidth or a
closed-loop TIA response.

The six controls and the dummy switch's permanently high gate have
100-ohm drivers. Their supply cost is charged separately from the 45 µA
DC current: a nonrecovering driver takes charge from its supply and
discharges to ground, so signed net charge would understate that cost.
The fixed energy budget is one extra 5 µA reference branch over the
1 µs update period at nominal supply, independent of a variant's bias.
Transient analyses select Gear integration through the public `Tran.method`
option. Even finite drivers leave trapezoidal current ringing in the
extracted RC network; integrating only positive driver current counts
that numerical oscillation as supply charge. Gear removes it. The long
observation uses a 600 ps maximum step, checked against 50 ps for sampled
recovery and drive energy; fast bias peaks use 20 and 10 ps. Refined Gear
and trapezoidal edge measurements agree. The coarse energy is an estimate,
not a conservative bound; the budget has ample margin for the measured
few-percent discretization error.

Those automated 600/50 ps recovery/energy and 20/10 ps edge refinements,
including the refined Gear/trapezoidal comparison, use schematic DUTs on
both PDKs; the raw-tail regression uses the GF180MCU schematic at tt and
1.1 supply. They do not establish extracted-network convergence. The
selected extracted design passes the broad PVT spec at its production
step; the retained nominal routing characterization reports Gear at
20 ps. That is the scope of those measurements, not a refined PVT
acceptance claim for the alternatives.

The spec bounds every signed endpoint-fitted DNL and INL entry, before
and after layout, and separately bounds absolute gain, offset and current.
Each Monte Carlo sample keeps one physical array over eight operating
points in one simulator session. Each `Op(sources=...)` programs all six
bench control sources before its point; the simulator's `mc_source`
reloads the circuit once per seed before that sequence. Against eight
separate decks the currents agree within 2e-18 A on GF180MCU and bit for
bit on SKY130, including a mismatch sample. Sharing the model load cuts
SKY130's nominal transfer from 64.7 to 7.5 seconds. Gradient finite
differences operate on the signed entries before taking a worst
direction; differentiating a maximum
absolute error could hide its response. The layout uses existing rows,
end dummies and a group whose columns may be clear. It offers a grouped
source placement beside its hand-written common centroid, so sweeps can
measure both without changing the circuit. Precise matching intent stays
precise, with geometric and parasitic shortfalls named individually.
Groups steps 6 to 8, their claims, named helpers and dummy rows, follow
from this block's evidence; this block does not implement them.
*Rejected:* a complete DAC with decoder and receiver (their design would
obscure the source-array experiment); reusing the mirror bank's ratio
spec as a linearity spec (reference error can be gain error, whereas a
DAC's codes depend on its outputs relative to each other); checking only
the fitted transfer (would hide gain and offset); eight independently
sampled DAC instances for Monte Carlo codes (would measure eight arrays
instead of one); claiming receiver settling from voltage-clamped outputs;
loading the device models for every code despite an identical circuit
and one correlated mismatch sample (eight times the SKY130 startup cost);
declaring the switched LSB symmetric with the fixed dummy (their roles
in the circuit differ); building gated pattern APIs before this second
array can test their design.

**Transient integration is selected per analysis.** `Tran(...,
method="trapezoidal")` is the default, and `method="gear"` chooses Gear;
`Simulator.tran` exposes the same keyword-only option. Existing positional
arguments keep their meaning. The DAC uses Gear through this option, with
its refined comparison explicitly choosing trapezoidal integration, instead
of a private analysis subclass. Every transient writes its method, including
the default: ngspice keeps this option across analyses, and a preceding Gear
analysis must not change a later default analysis or the next Monte Carlo
seed's sequence. Runtime validation rejects unknown methods before starting
the simulator. A real RC regression compares both methods with the analytic
response and checks mixed analyses and two seed reloads against standalone
baselines.
*Rejected:* changing the global default to Gear (changes other benches);
putting the choice on `Simulator` (mixed analyses need independent choices);
writing only nondefault options (lets Gear leak into later defaults);
keeping the DAC's private subclass or accepting arbitrary SPICE option
strings (hides a reusable choice and bypasses typed validation).

**Operating points may update independent DC sources.** `Op(sources={...})`
updates top-level testbench voltage and current sources immediately before
its operating point. `Simulator.op` accepts the same keyword-only mapping;
existing positional probes keep their meaning. Keys are exact schematic
device names, resolved through the circuit's typed devices and the
netlister, rather than SPICE element names. Values are finite SI DC values.
The analysis copies and normalizes the mapping, exposes an immutable view
and renders it in name order, so caller mutation and insertion order cannot
change an analysis or its cache identity. Unknown sources and devices of
another kind are rejected before simulation. AC and transient source
descriptions remain unchanged.

Updates persist through later analyses in the same seed until overwritten.
Each Monte Carlo reload restores the schematic source values, then replays
the analysis sequence; separate runs start from the schematic too. The DAC
writes all six controls at every code, including zero, in one replayed
sequence per seed in a shared simulator session. This retains one physical
array realization and the measured benefit
of sharing model loading across all eight operating points.
*Rejected:* a private `Op.command` subclass (the bench must know backend
syntax); arbitrary public commands (untyped changes beyond source values);
mutating the source proto (changes circuit identity); resetting every source
before every point (loses useful partial-update semantics); separate model
loads per code (repeats startup work), or independent mismatch samples per
code (changes the transfer statistic).

**Arrange-Act-Assert specs with recording expectations.** Specs look like unit
tests, but conditions are declared on the test and `expect` records value,
limit and margin rather than aborting. The output is a `SpecReport` proto.
*Rejected:* plain asserts (pass/fail only, no margins); specs as a list of
data-only objects (too weak for conditions, statistics and functional checks).

**The mirror bank measures an output step before it has a DAC budget.**
`MirrorBankBench.output_step` ramps any output's voltage either way,
holding the other outputs at half the supply with an ideal reference
current. Its `OutputStep` keeps the waveforms and measures the peak
`ibias` kick, signed fractional current errors at chosen times and
recovery within a band of each output's current before the step. Time
starts at the ramp's end; recovery uses the first sample after the last
excursion, as `analysis.settling_time` does, and is infinite if the
current is still outside the band when observation ends. A zero initial
current has no fractional error and is refused.
The spec checks the documented 1 V ramp on `outd` in 1 ns, either way,
at tt, 27 C and the nominal supply on both PDKs, before and after
layout: the kick, each other output's current error after 20 ns, and
recovery within 1 % and 0.2 %, over 400 ns. Its fixed ceilings are what
the present layout takes with about a quarter more, rounded outwards;
the block's README gives the baselines and a time-step refinement.
They protect against regressions, as the area limit does, and give a
sweep a measured reward for shielding. A DAC will supply its actual
voltage steps, loads, source impedance and error budget at sampling;
the bench can be reused then. This brings the coupling proposal's step
6 forward in part, independently of its declaration and shields.
*Rejected:* waiting for a DAC before retaining the spike's experiment
(loses a checked measure of what shielding buys); using the extracted
coupling alone as its reward (its effect depends on the circuit and
time); measuring recovery to the final current (a permanent disturbance
would appear to recover); treating the regression ceilings as DAC
requirements (no sampling budget exists); applying nominal ceilings at
every PVT condition (their baselines characterise only nominal operation).

**Optimizers live outside generators.** Sizing is an external optimization over
the parameters a block declares, using spec margins. Generators never simulate.
*Rejected:* BAG-style design scripts encoding a designer's procedure.

**The SKY130 Miller OTA is sized against independent passive model corners.**
Its ordinary PDK corners vary MOSFETs only. Re-sizing for the stage's 1 pF
load exposed phase margins below 40° in the original design at the model
library's independent resistor/capacitor extremes. A block-local sweep tool
selects those library sections, preserves the existing MOS corner mapping,
saves its exact PDK descriptor and also checks endpoint phase margins. The
selected geometry uses three longer parallel RZ strips: their smaller
relative head contribution reduces global resistance spread at the desired
total resistance; parallel strips do not average correlated process errors.
A per-block extra compensation gap keeps the one-sided plate away from the
matched input wiring after the second-stage rows shrink. Five micrometers
clears the extracted mirrored-net comparison; moving it seven gives no
further reduction in the measured coupling. The ordinary spec, PDK
descriptor and matching waivers stay unchanged. The known SKY130 MIM
overlap artifact also needs a conservative AC check: the explicit MIM
model is retained while all extracted capacitance between its plates'
nets is removed. Three 3.9 µm strips passed the ordinary extraction, but
then had only 59.70° at the high output endpoint; 4.3 µm strips retain
margin in this check. The block-local tool verifies and saves its source
GDS/LVS/netlist, gives the perturbed circuit a different name and removes
its extraction-origin marker; its reports deliberately make no LVS claim.
*Rejected:* accepting the new input/output coupling mismatch under an
existing group waiver (it is a different comparison); accepting only the
uncorrected extraction despite its known overlap artifact; tuning only
nominal RZ (still below 50° at a passive corner);
reducing second-stage current alone (loses stability or high-capacitance
bandwidth); treating arbitrary geometry percentages as process bounds;
adding general passive-corner infrastructure before a second block needs it.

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

**A spec bounds the area of the layout that the block's layout generator
draws.** A sweep or a search ranks the variants that a block's intent
allows by its spec alone, so the spec states what a variant may cost as
well as what it must do: without a limit on area, the biggest variants
tend to win ([sweeps.md](sweeps.md)). A spec test measures the layout
with `self.layout_size()`: the width, height and area of the cell that
the block's layout generator draws from the spec's parameters, its
bounding box over every shape, pin and placed block, which is what a
parent places and what a sweep's table gives as its size. It limits them
with `expect` like any other measurement, in SI units:
`expect(size.area, "area", "m^2").at_most(400e-12)`. The margin is then
in the report, the sweep's table and the datasheet, where a search sees
it as it sees the others. The runner draws the layout in the test's
process, once, the first time a test asks, with the layout generator
that `ledare_block` or the sweep names, after checking that it lays out
the block's schematic; layout generators are pure and take
milliseconds, and tests that don't measure the layout don't draw it. The
tests before and after layout both measure it, as their layout is the
same cell, so a block whose layout outgrows its limit fails its spec test
without waiting for DRC, LVS and extraction, and a sweep with
`schematic_only` screens area too. The cost is that the spec test before
layout depends on the layout generator as well: a layout that can't be
drawn (a `LayoutError`, or a picture that doesn't fit a sweep variant's
sizes) fails the tests there that measure it, as it fails the layout.
`ic/ledare/layout_size_test` checks that `ledare_block` passes the layout
generator to both tests. The
datasheet and the sweep's table raise a prefix to the power of its unit's
first symbol, which the prefix belongs to, so that 4.3e-10 m^2 reads
430 µm^2 and 1e-4 A/V^2 reads 100 µA/V^2.
*Rejected:* measuring area only after layout, from the drawn cell (a
layout that outgrows its limit would be found only after DRC, LVS and
extraction, and a `schematic_only` sweep couldn't screen area; a layout
that can't be drawn already fails the block's layout and everything after
it, so failing its area test before layout as well hides nothing);
reading the cell's size from the GDS after layout (only the
post-layout test has the GDS, and it holds the same cell); a limit
declared as data on the spec, which the framework checks (an area is a
measurement like any other, and specs are tests that record
expectations; see "Arrange-Act-Assert specs"); the area of the devices'
gates or diffusion (a parent places the cell, and the devices' area
follows from their sizes, which the schematic has); the cell itself for
specs (they need only its size, and would depend on the layout library's
types); area in µm², as layouts are discussed (every other measurement
is in SI units, and the reports' prefixes would apply to µm again: a
block 2000 µm wide is not 2 kµm wide).

**A spec bounds power with a fixed limit on what its bench measures.** A
block's power is its supply current where it idles, or for a block that
switches the energy that a cycle takes, which only its bench knows how
to set up: the OTA's bench reads the current of its testbench's `VDD`
source, which also feeds the bias current, and a comparator's depends on
its clock and on each cycle's inputs. A bench integrates a switching
block's supply current over a cycle of a transient
(`analysis.integral`), and a clocked block's clocks' too: the charge that
a clock's source drives into the block, which a driver takes from its
supply and returns to ground. The clocks take a sixth to a quarter of the
comparators' energy per decision, and a larger tail would move more of
it there. A block without a supply costs what drives it: the current
that it draws through its ports (the mirrors, the divider), or the
capacitance that it presents (the capacitor array, the RC filter). So
the framework adds nothing for power but the integral: a bench measures
it, and the spec limits it, as `ota_fast`'s `supply_current_budget`
does. A limit relative to the parameters, such as the OTA's supply
current within 20 % of its bias current times 1 + `tail_ratio`, checks
that the bias works, not what it costs: a variant that doubles the bias
current passes it. A spec keeps such a check for what it checks, and
bounds the supply current besides. A budget bounds a measurement from
above only, so a measurement that a bench gets wrong, with the sign of
a source's current flipped or an integral's window cut short, passes
it, and silently disables the limit; so where a bench's cost
measurement has no other check, the spec bounds it from below too, by
what physics gives: a gate's cycle takes at least its load's C V², as
the supply charges the load once; a comparator's decision more than its
output's load's C V², which it charges or recharges; the RC filter's
input at least its capacitor's plates' capacitance at the PDK's
density. A floor catches a flipped sign, and a window that loses the
load's charge, as a gate's cut short does; the comparators' floor is
less than a tenth of a decision's energy, so a window that misses one
of their phases can still clear it.
*Rejected:* the framework measuring the current into the block's supply
ports in every simulation (it would need a source in series with every
supply port of every testbench, and a clocked block's power is over
cycles that only its bench knows); a power limit relative to the
parameters (it moves with the variant it should bound); a clocked
block's energy from its supply alone (a variant would move its cost onto
its clocks' drivers, which nothing bounds); a charge per cycle rather
than an energy (the supply's and the clocks' charges add only where
both swing to one voltage, and an energy reads alike for an inverter and
a comparator); for the floors, a unit test of each bench against an
ideal device (a gate or a comparator has no ideal stand-in that its
bench's netlist accepts, and the spec's floor checks the measurement at
every condition, after layout too), or a two-sided limit on the
budget's label (a value's margin is to the nearer end, so where a block
takes little its margin would be to the floor, and a search would read
less energy as less margin).

**A block's costs are found by their labels.** A spec labels the limit on
its layout's area `area`, and on its width `width` where a floorplan
gives it room; the fixed limit on its supply current
`supply_current_budget`, and on the energy that a cycle takes
`energy_budget`; and for a block without a supply, the limit on the
current that it draws through its ports `current_budget`, and on the
capacitance that it presents `capacitance_budget`
([writing_a_block.md](writing_a_block.md#what-the-block-costs)), so that
reports, sweeps' tables and a scorecard of what blocks cost find them
alike in every block; labels are already the keys by which reports are
compared over time. A floor that checks a cost's measurement has the
measurement's plain name, `energy` or `capacitance`, as `supply_current`
is the OTAs' check that their bias works: it is not a cost, and a
search shouldn't read its margin as one. The capacitor array's `width`
is at least the column that it gives the blocks above it, the one width
limit that is a floor. *Rejected:* a field on the expectation that marks
it as a cost rather than a performance (nothing reads it yet, and while
specs keep to the labels it says no more than they do; it can be added
when a reader, such as a search that weighs costs against performance,
needs more than the label).

**Every block's spec bounds its area and power: from its use, its design,
or what it took.** A search ranks the variants that a block's intent
allows by its spec alone, and without limits on what a variant costs the
biggest tend to win, so every block's spec has them, though no README
gives a block the room that it has in a floorplan, or the converter a
power budget. A limit comes from the first of these that the block has:

* A budget that its use gives. The capacitor array's column bounds the
  widths of the comparators and the preamplifier, which stand in it; the
  switched-capacitor stage's load bounds the array's capacitance, with
  its top plate's to `vss`, at the load less 100 fF for the wiring
  between them. Each is one constant (`ic/blocks/cdac/sar_adc.py`) that
  the specs on both sides read, and the giver's spec holds its side too:
  the array's cell is at least as wide as the column, so that a narrower
  array fails rather than leaving the blocks above it a column that it
  no longer has. Every block on a side reads its constant: the folded
  cascode's spec and its alternative's, the Miller OTA's, both drive the
  stage's load. And a gate's load bounds the energy of its
  cycle at twice the load's C V²: the load's, and as much again for the
  gate's own capacitance, the current through both transistors at each
  edge and its wiring. That is a budget, not a rule of fanout. Were a gate's
  drains to have its input's capacitance, one that drives at least that
  much would have no more of its own than its load; but the current and
  the wiring come on top, and the PDKs' devices differ. After layout the
  limit is reached at a fanout of about 1.2 on SKY130 and 1.3 on
  GF180MCU, by the charge that the input's source drives in: 2.3 and 1.5
  times the inverter's widths (ic/blocks/inverter, "What it costs"). A
  chain has more capacitance of its own than a gate: a buffer's is the
  second inverter's gates and both inverters' drains, within its load's
  only where each stage has a fanout of at least 1 + √2, about 2.4 (the
  buffer's first has 3.0, and its second 9.2 on SKY130 and 6.3 on
  GF180MCU). And an alternative for a use is bounded by what the block it
  stands in for takes: the Miller OTA by the folded cascode's area and
  current for the same stage on GF180MCU, and on SKY130, where the folded
  cascode has no sizes, by the same, for want of its own. *Rejected,*
  for the stage's load: a load of the alternative's own, 2 pF on both
  PDKs, as the Miller OTA first had, to leave room for a larger array on
  sky130A, where the load is 1 pF: its spec then checked a load that the
  array's spec doesn't hold the array to, and a change of the constant
  would leave it behind.
* The current that its design is for, as its README or parameter file
  gives it, with 10 % more: the OTAs' 30 µA, at which their README
  compares them, is held to 33 µA, and the preamplifier's 168 µA, the
  folded-cascode OTA's 560 µA and the mirror bank's 45 µA likewise.
* Otherwise, what it took when the limit was set, the worst over the
  spec's conditions before and after layout, with a quarter more. That
  bounds what a variant may add: within the quarter it passes as the
  block does (twice the inverter's NMOS passes on GF180MCU, at 34.2
  against 38.3 µm²), beyond it it fails. It also lets a change of layout
  code that makes a cell a little larger pass without a new limit: since
  the golden files came (6fd9f52), no change of the rows engine has
  moved a block's cell, and the StrongARM's own changes moved its cell
  by 16 % (its new layout, 5fb7514) and 18 % (its pins, !49), both
  smaller. The spec's comment says that the limit is what the block
  took, so that a search reads it as a budget, not as what a use
  requires, and a change that needs more raises it, with its reason.

[ic/blocks/README.md](../../blocks/README.md#area-and-power) lists each
block's limits and where they come from. This replaces the rule that a
block whose README gives no context has no limit, under which only the
OTAs' supply currents were bounded.
*Rejected:* no limit where no use gives one (a search over such a block,
most of them, lets the biggest variant win, which is what the limits are
for; the objection to limits near what a block takes, that they fail a
change of layout code for no reason that its use gives, is met by the
quarter's room and by the comment that says what the limit is); a copy
of the array's width in each spec of a block in its column (nothing
would notice when the array got narrower, and the copies would still
read as the array's width); a power budget for the converter from a
figure of merit, divided among its blocks (no README gives one, and
dividing it is as much a choice as the quarter, and harder to see as
one: the folded-cascode stage alone draws 1.85 mW, 0.72 pJ per
conversion step of an 8-bit converter at 10 MS/s); a floorplan made up
for the converter, such as a quarter of the array's area for the
comparator (likewise); the comparator's energy
over a conversion against switching the array once, the array's C V²
over its five decisions (0.415 pJ on sky130A at its nominal supply: the
StrongARM takes 0.403 pJ at its worst condition, and the double tail,
its alternative, half as much again as the limit at the nominal
condition and 2.4 times as much at its worst, so the limit would rank
the two by a rule of thumb that no use states); a tenth's room rather
than a quarter (a single change of a block's own layout has moved its
cell by 16 and 18 %, and one that grew a cell as much would fail a
tenth; a quarter is as much a choice, with room for such a change);
for a gate's energy, what it took with a quarter more, as for blocks
without a budget (61.6 fJ on SKY130 and 235 fJ on GF180MCU, against
the 64.8 and 218 fJ of twice the load's C V²: about as much, but it
would follow the gate's size rather than what its load asks of it); a
factor that states a fanout, such as what an inverter of fanout 1 takes
after layout (about 2.1 times its load's C V² on SKY130 and 2.2 times on
GF180MCU: a number per PDK from one inverter's layout and models, which
would move with them and still read as a rule; twice the load's C V² is
one round budget, and the inverter's README gives the fanout that it
asks on each PDK).

**A spec names its block's operating point.** `Spec.operating_point`
returns a testbench that places the block under test once, at a typical
DC operating point, as one of the spec's benches does at the inputs that
its tests use (a current mirror's 10 µA in, as its mismatch test runs);
or None, the default, for a block that has none to name, such as a
clocked comparator. The symmetry test, and a sweep, simulate it at the
nominal condition with the block's schematic under test, for each
device's current, at which they compare the drops in the wiring of the
block's matched groups (see "The symmetry test compares the members of
matched groups" below). The spec knows which inputs are typical, and its
benches build the testbench already. ngspice gives the voltages of the
block's nets, as probes, but currents only of the testbench's voltage
sources, and both PDKs write their MOSFETs as subcircuits, whose inner
devices they name each their own way. So each device's current is that of
a copy of it in a testbench of its own, each terminal held by a voltage
source at the voltage that the operating point gives its net: a device
draws the same current at the same voltages, and the sources' currents
are its terminals'. Of the current mirror, the diode's drain current is
the 10 µA fed in, to the nanoampere. A block whose groups ask for the
drops and whose spec names no operating point fails its symmetry test,
unless `known_mismatches` lists the drops for each such group with why
(a clocked comparator's latch, which has no DC operating point; see "The
symmetry test reads the parasitic rules of `known_mismatches`"), and so
does one whose operating point leaves a group's members off (below 1 nA
a finger, where no current sets their drops): the drops are then never
computed, and a change to the members' wiring would go unnoticed.
*Rejected:* reading a device's current inside its subcircuit
(`@m.xdut.xm1.msky130_fd_pr__nfet_01v8[id]`), which depends on each PDK's
subcircuits and on how ngspice applies a multiplier there; ammeters in
series with the block's devices (ideal elements in a manufacturable
module, and the simulator saves only the testbench's sources' currents);
a bench and inputs named beside the spec in `ledare_block` (they are the
spec's, whose benches build them); the operating point at every
condition of the spec (the drops are held against the random spread at
one, the nominal); passing a block whose spec names none, with its
groups' drops reported as not checked (a spec that forgot to override
`operating_point` would pass, with nothing but a line in the test's
output to show it); failing it with no way out (a clocked comparator has
no DC operating point to name, and its groups' pairs compare their
wiring but for the pins of nets on the axis).

**Gradients across a block are conditions of its spec, which measures what
changes per unit of gradient.** Common centroids, interdigitation and
cross-coupled quads cancel gradients across the die, of threshold voltage
and of current factor, which no model had, so the low-offset OTA's spec
and Monte Carlo passed a plain pair as well as its quads (finding 10 of
`ic/blocks/ota/README.md`), and a search would drop the quads, which cost
wiring. Neither PDK publishes a gradient, but a small one moves a
measurement in proportion to it, so a figure per unit of gradient
compares layouts whatever its real size (proposals/gradient.md). A
`Condition` may carry a `Gradient` (ic/ledare/sim/gradient.py): a
parameter, threshold or current factor; a polarity; a direction; and a
size, in V/m or a fraction per metre, about the centre of the block's
cell. `per_gradient(measure, condition)` measures at sixteen conditions,
as `evaluate` does, each parameter and polarity along x and
along y at ±10 µV/µm or ±1 %/mm, and returns the parts odd in the
gradient, per V/m for the threshold (a measurement in volts gives a
length, 1 µm being 1 µV per mV/mm) and per %/mm for the current factor,
with each parameter's `worst`: the sum of the two polarities' lengths
of (x, y), the most that two gradients of size one, one per polarity,
each in its own direction, move it by. A spec bounds the worst with
`expect`, from its budget and the gradients that it assumes, and the
figures are in its report, its datasheet and a sweep's table like any
other measurement, before and after layout. Of the low-offset OTA at its
sizes, the base OTA's plain pair gives 23.4 µm (gf180mcuD) and
139.1 µm (sky130A) after layout, the quads 0.025 and 0.056 µm; per %/mm,
27.6 and 82.5 µV against 0.11 and 0.04 µV, as the proposal's spike
measured them. `ic/ledare/spec/gradient_test.py` checks the sixteen
conditions on made-up measurements: linear, with a common shift and a
second order, which the odd part leaves out, and with polarities whose
parts cancel under one gradient, which `worst` adds.
*Rejected:* a gradient of threshold alone (it counts an OTA load's
difference by its transconductance over the pair's, 0.12 on gf180mcuD,
where a gradient of current factor counts it as the pair's; and stress
from the package acts mostly on the current factor); one gradient for
NMOS and PMOS (the pair's part and the load's cancel by the sign
convention's accident: SKY130's plain pair gives 139.1 µm per polarity
and 28.9 µm with one gradient, and the polarities' dopings, wells and
responses to stress differ); gradients as random variables in Monte Carlo
(it mixes an assumed distribution of gradients into the random offset,
and needs many samples for what sixteen simulations show); a gradient
size per PDK in its descriptor (the PDKs publish none, and the figure per
unit of gradient needs none: the size that a spec assumes is the
design's, which `ic/blocks/process.py` states for every spec since
proposals/gradient.md's step 5, below); gradients after layout only (the
test before layout would have nothing to measure; and the drawn cell gives
the low-offset OTA's plain pair the extracted netlist's figures within
0.1 %, and its quads, a thousand times smaller, figures 2 to 10 % below the
extracted netlist's, which adds the wiring's mismatch: both rank the
pictures alike); a gradient over matched groups only (a real gradient
shifts every device; the OTA's tail and bias add at most 0.0005 µm on the
axis, but a block's other devices needn't be so small a part); measuring at
one sign of the gradient (the part even in it is a fifth of what the quads
leave at 10 µV/µm); a larger reference gradient (at 100 µV/µm SKY130's
one-row common centroid's figure along a 170 µm row reaches the third
order, 0.052 rather than 0.021 µm).

**A finger's threshold is shifted by a source at its gate, and its
current factor by its instance multiplier.** Under a threshold gradient,
the netlist gives each finger of its polarity a voltage source in series
with its gate, of the finger's shift s: an NMOS finger's gate voltage
lowered by s, a PMOS finger's raised, which acts on its current as a rise
of |Vth| by s does, in a transient as at DC. Under a current-factor
gradient, it scales the finger's instance multiplier `m` by 1 - b: at the
same terminal voltages its current falls by b, with its transconductance
and output conductance, and so do its charges, as they would with its
width or its gate oxide's capacitance, though not with a gradient of
mobility, which stress gives and which leaves the charges as they are;
but it adds no path between the finger's terminals, which the
current-controlled source did (below). A positive shift weakens a finger
of either polarity. Neither names anything inside a PDK's subcircuits:
GF180MCU's pass `m` to their BSIM4 instance, and ngspice multiplies
SKY130's, whose subcircuits don't declare it, by the instance's; and
neither changes the parameter that counts parallel devices for the
mismatch (`par`, `mult`), so a finger keeps the mismatch that it draws
in a Monte Carlo sample. That keeps a sample's mismatch as it was in an
extracted netlist, whose fingers are devices already, and in a schematic
whose MOSFETs have a finger each. A schematic's MOSFET of several
fingers or a multiplier, which a gradient has written a finger at a time
(see "A block under test carries the places of its fingers" below),
draws a mismatch per finger instead of one for the whole device: of the
same statistics, as parallel devices vary like one of their area (the
conformance test's mismatch scaling), but other values. And ngspice
draws a sample's values in the order of the instances' names, so the
devices named after its fingers draw other values too (a scratch probe
on gf180mcuD: a four-finger NMOS split under a gradient left a
one-finger NMOS named before it as it was, to the last digit, and moved
a PMOS named after it by 0.4 to 0.6 %; named after both, it left both as
they were). So for such a block, a sample under a gradient
is another sample than without one, and what a gradient does to the
samples is to be compared over samples, not sample by sample. Each
PDK's conformance test checks, at two fingers 100 µm apart, that one
current at one drain voltage needs gate voltages 1 mV apart at 10 mV/mm
(the NMOS's further along higher, the PMOS's lower) and that the other
polarity's gradient moves neither; that at the same terminal voltages
their currents differ by 0.05 % either way at 1 %/mm; and that sources of
0 V leave a Monte Carlo sample's currents of one-finger devices within
1e-9, and 1 %/mm scales them as it scales the nominal ones.
*Rejected:* a current-controlled source across the channel, which takes
b of the current that a source of 0 V in series with the drain senses,
as proposals/gradient.md proposed (at DC it gives the multiplier's figures,
the OTA's within 0.0001 µV per %/mm, but in a transient the drain's
current includes its charging current, of which it takes b too, from the
drain to the source: the
StrongARM's and the double tail's figures per %/mm on gf180mcuD, before
layout, were 7.4 and 5.3 µV for their NMOS sensed at the drain, 23.9 and
27.8 µV at the source, and 6.9 and 3.7 µV with the multiplier); `delvto`
on the instance line (both PDKs wrap their models in subcircuits, which
take only the parameters that they declare, and ignore it without a
warning); `alter` of each BSIM4 instance's `delvto` (it is the models'
own threshold shift and works, but on GF180MCU it replaces the mismatch
that the subcircuit draws as the same parameter, so that gradients and
Monte Carlo can't be combined, and it names the instance inside each
PDK's subcircuit; on the OTA's figures it differs from the gate source by
0.8 to 3.6 %, which ranks no layout differently); copies of the PDKs'
subcircuits with a threshold parameter (copies of PDK code that changes
with the PDK, and SKY130's subcircuit holds its model cards); `mulu0` by
`alter` for the current factor (it replaces GF180MCU's mismatch of the
current factor likewise); a finger's `w` (it moves the narrow-width
effects too, and SKY130's models are binned by width).

**Gradient netlists allocate unused internal names, ignoring case.**
Splitting fingers and adding gate sources must not alias a circuit's
existing nets or instances: an output named `XMN_f0_gradient_gate` used
to become MN's gate too, without an error. The netlister reserves the
module's names before writing fingers and sources, and uses the usual
name when free, otherwise the first free `_1`, `_2`, ... suffix. Nets
and instances have separate name sets. For extracted SPICE it reserves
every token in each set, including ports and continued lines; reserving
model and parameter tokens too can only skip an extra name. Allocation
is deterministic and keeps the ordinary names where no collision exists.
*Rejected:* a fixed reserved prefix (legal circuit names can still use
it); rejecting collisions (a valid circuit can be simulated with unused
internal names); parsing all of SPICE just to find its names (reserving
tokens safely avoids introducing another parser).

**A block under test carries the places of its fingers, from its drawn
cell.** A gradient shifts each finger by where it is, which neither
netlist says. So a block under test that has a layout generator carries
its fingers' places (`Block.places`): for each, its device, its polarity
and its channel's centre from the cell's centre, in nm, and in an
extracted netlist its SPICE instance. They aren't part of the circuit, as
`Block.origin` isn't, so a module's name, its hash and the golden files
don't change, and the circuit doesn't depend on its layout. The runner,
and a sweep through it, gives them to the block under test before layout
from the fingers that `fingers.py` recognises in the cell that the layout
generator draws in process, and after layout from the extracted
netlist's devices found in the same cell (see "An extracted netlist says
where each transistor is" below), both when a simulation first needs
them, once, so that a spec without a gradient test doesn't draw the
layout for them. Under a gradient, the netlister writes a schematic's
MOSFETs a finger at a time, each with its share of the junctions and
shifted (above), and the blocks that a placed block places in a
subcircuit per instance (`<module>__X1`), as their fingers are at
different places; in an extracted netlist, which has a device per
finger, it shifts each finger on its line. A block without places can't
be simulated under a gradient, which says so. Without a gradient,
netlists are as they were. Written a finger at a time, a device carries
its current written whole within 1e-6 on both PDKs (the conformance
test), and costs no time that shows: the low-offset OTA's operating
point on sky130A took 11 to 13 s split into its 70 fingers or whole,
mostly loading the models, and 0.07 to 0.10 s on gf180mcuD. At the
low-offset OTA's sizes, the plain pair's figures before layout are within
0.1 % of those after; the quads', a thousand times smaller, are 2 to 10 %
below them, as the extraction adds the wiring's mismatch.
*Rejected:* places as part of the circuit (every layout change would
rename the modules, and the schematic would depend on its layout);
drawing the layout whenever a block under test is made (a spec without
a gradient test would draw it for nothing); the places of matched groups
only (see above); devices written whole, each with one shift at its
centroid (a device's fingers are at different places, and a quad's
members' fingers on both sides would get its centroid's shift, which a
gradient across it doesn't give them).

**The matching levels keep their geometric checks; a spec bounds the
block's offset per unit of gradient.** For a group of unit fingers, the
members' difference of threshold or current factor per unit of gradient,
in the worst direction, is the distance between their centroids, which
the matching test measures already: precise's common centroid, within
10 nm along x and along y, bounds it at 0.014 µm, and moderate's
interdigitation at 0.4 of the group's extent along each axis. What that
difference does to the block's measurement depends on the circuit: the
OTA's load counts 0.12 of its distance in the offset for the threshold on
gf180mcuD and 0.65 on sky130A, but as much as the pair's for the current
factor, and common shifts of its thresholds, which the quads leave,
move the systematic offset (0.02 to 0.05 µm). A level is declared in the
schematic, which has no bench, so that bound is the spec's.
*Rejected:* a level's bound on the block's offset per unit of gradient
(a level can't name a bench); validation that a block with a precise
group has a spec with `per_gradient` (only the low-offset OTA's had one
then; whether a level should ask for it is open, as is a bound relative
to the members' random σ, as the drops' rule is).

**Every spec assumes the gradients that `ic/blocks/process.py` states,
and gives each a tenth of its budget.** The blocks whose pairs or arrays
are drawn to cancel gradients, or plain by choice, have a gradient test:
the low-offset OTA, the preamplifier, the StrongARM, the double tail,
the folded cascode and the mirror bank (proposals/gradient.md's step 5).
The size of a gradient is an assumption about the process, not about a
block: the blocks of one die see one. So `ic/blocks/process.py` states it
once, per PDK, as `ic/blocks/cdac/sar_adc.py` states what the converter
gives the blocks around its array, and every spec reads it there: 10 mV/mm
of threshold and 1 %/mm of current factor on both PDKs, each polarity a
gradient of its own in any direction, the low-offset OTA's assumption
until now. Each spec lets the change that each gradient causes be a
tenth of its budget for the random change, at 3 sigma (the offset's, or
the mirror bank's error of a ratio), as the low-offset OTA's did. It
adds to the random change, which the spec's Monte Carlo test still
bounds by the whole budget, so that at worst, both gradients in their
worst directions add a fifth to it; the share is the same in every spec,
so that the specs weigh a gradient alike. A limit is that share over the
assumed gradient: of the comparators' 30 mV, 300 µm (µV of offset per
mV/mm) and 3 mV per %/mm; of the preamplifier's 15 mV, 150 µm and
1.5 mV; of the folded cascode's 16.5 mV (1 % of its full scale), 165 µm
and 1.65 mV; of the mirror bank's 3 %, 300 µm/V (a ratio's error per V/m,
0.03 % per mV/mm) and 0.3 % per %/mm; the low-offset OTA's as before.
`per_gradients` gives several measurements from the same sixteen
simulations, the mirror bank's four outputs' ratios, by key; each
condition's measurement must have the same keys, or it raises
ValueError. A spec's docstring and its README say what its picture and
the other one give, the plain picture where it draws common centroids
and the quad where it draws a plain pair
([ic/blocks/README.md](../../blocks/README.md#gradients) lists them).
*Rejected:* each spec stating its own size, as the low-offset OTA's did
(two specs of one die could assume two processes, and a block could
assume the gradient that its picture passes); the PDK's descriptor, as
above (it holds what the PDK publishes, which has no gradient, and the
size is ours); the framework, beside `per_gradient`'s reference gradients
(those are chosen for the simulator's numbers, linear and above its
tolerances, and happen to be the same sizes; the assumption is the
design's, which the framework doesn't make); a share per block chosen by
what its picture gives (it would pass whatever is drawn); the mean
offset's limit as the budget, a gradient being systematic on one die (its
direction and size vary from die to die, as a random offset does, and
the comparators' 5 mV mean limit is for the layout's own asymmetry);
lowering the Monte Carlo limits to four fifths of the budget, so that
the gradients' shares came out of it (a change of every spec's limit of
its own, which the double tail's 26.3 mV after layout on sky130A, over
four fifths of 30 mV, would fail); one `per_gradient` a measurement, for
the mirror bank's four ratios (64 simulations of one operating point,
where 16 give all four); a measurement that returns a tuple or an array
(its parts unnamed, where the keys name the outputs that the limits'
labels name).

**A clocked comparator's offset under a gradient is found from where its
regeneration starts, with cycles centred on it.** The comparators' specs
find their offset by a step search over decisions, good to the step,
2 mV, where a gradient's offset is microvolts (the StrongARM's plain
pair: 4.7 µm, 47 µV at 10 mV/mm). So their benches find it from the
regeneration's start (`regeneration_offset`, from
`analysis.regeneration_offset`), as proposals/gradient.md's probe did:
three cycles, after one that starts from the initial operating point;
the outputs' difference in each at the time when the first of them to
do so reaches a twentieth of the supply, so that none is read beyond it;
and where a line through them crosses zero, against the inputs'
difference at the clock's edge in the double tail, whose inputs are on
the DAC's floating capacitors. The cycles are first 10 mV apart about
zero, which finds an offset within 10 mV of it, past the 5 mV that the
StrongARM's spec allows its mean offset, the 1 mV that the double tail's
allows without mismatch, and the 3 mV that a gradient at the limits
adds; then a millivolt apart about what they found, and again about
what they find until it is within 50 µV of their middle, three times at
most, so that the cycles either side of it are read alike. (The double
tail's first cycle is at their middle, as the DAC's top plates start at
the sources.) It costs two transients of four cycles a condition,
thirty-two a test: with three at once, 1 to 5 s on gf180mcuD and 80 to
95 s on sky130A, before and after layout. Under each polarity's
threshold and current-factor gradients of `per_gradient` along x, it
moves as the input at which the decisions change does, which a scratch
probe found by bisection to 0.03 µV: within 0.07 to 0.3 % of the NMOS's
threshold figure, 0.005 µm of the PMOS's, which is a tenth of it or
less, and 0.08 µV per %/mm of the current factor's; with a source of
±5 mV at an input's gate, it is that source's within 0.08 µV; and under
a threshold gradient a hundred times the specs', which moves it 6.3 to
6.4 mV on gf180mcuD, the decisions changed 4.5 and 13 µV from it, the
same 0.07 and 0.2 % of the figure as at the specs' gradient. Each
block's bench test checks, in one transient more a condition, that
under those gradients and with that source the decisions change within
a microvolt of it, which bounds a threshold figure's error by 0.1 µm,
2.5 % of the plain pairs' smallest, and a current factor's by 1 µV per
%/mm (the bisection's agreement, not the test's bound, resolves sky130A's
figures of 0.2 to 2.1 µV per %/mm); that with the source it is the
source's within 0.2 µV; that the NMOS's threshold gradient moves it
20 µV or more, either way, so that the test can't pass with nothing
shifted; and that the symmetric schematic's offset is within 0.1 µV of
zero. It isn't a Monte Carlo sample's offset: the latches' own mismatch
acts later than it reads, and the decisions of eight samples tried
changed 5 to 124 µV from it. *Rejected:* the step search (its 2 mV step
is forty times a gradient's offset); a finer step search (steps of
20 µV are still half the plain pair's offset at the reference gradient,
and covering the ±1 mV that an extracted netlist's offset without
mismatch can be takes a hundred cycles); bisection over decisions as the
measure (twelve transients of two cycles a condition, three times the
cycles, for what the line gives within 0.3 %), or as the bench tests'
check (on sky130A each transient loads the models, and the twelve took
the tests 110 s alone and past 300 s at a load average of 100, where
the cycles a microvolt either side take a transient more a condition);
three fixed cycles at -1, 0 and 1 mV, as first built (they find an
offset only within a millivolt of zero, less than the specs allow, so
that a StrongARM 1 to 5 mV from zero without mismatch, which its other
tests pass, would fail its gradient test with an error rather than a
figure; and read when the 1 mV cycle's difference reaches the level,
an offset a few tenths of a millivolt from zero reads the -1 mV cycle
at 1.5 to 4 times it); the cycles 10 mV apart alone, or a wider step
for the three (their figures were 0.02 to 0.13 µm, and 0.1 to 0.6 µV
per %/mm, off the decisions' on gf180mcuD); centring on the offset
without a gradient, measured once for the sixteen conditions (a gradient
at the limit moves it by 3 mV, past the cycles' millivolt); reading
later, at a fifth of the supply (the figures fell 0.9 to 3.5 % short of
the decisions', as the latch saturates); steps of 0.3 mV (the same
within 0.3 %).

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

**A plan owns explicit placement nodes; the first migration has one stack.**
`Plan(placement=Stack(...))` replaces `RowsPlan`. `stack(name, rows=...)`
reads row items; `Layout.plan` completes a `Stack` or `Plan`, and
`Layout.rows` draws a completed plan or completes a stack. The stack owns
its local turnings, twins, crossings, ports, columns and channels. Existing
blocks, protobuf enum references, queries, edits and tests migrate together.
The local geometry algorithms and their golden cells stay unchanged. The old
reader and `RowsPlan` format are removed. This provides
one production model to extend with independent stacks rather than making
composition an alternative execution path. Partial routing is rejected;
completion validates a completed plan without overwriting authored choices.
*Rejected:* compatibility adapters and parallel old/new plan formats (no
compatibility requirement, and two paths would need ongoing reconciliation);
implementing side-by-side row parts on a global axis first (the intended unit
is a stack with its own frame, including a one-row stack); introducing GDS
hierarchy or schematic modules to represent placement groups.

**Simple blocks need not spell out their placement graph.** Variadic
`layout.rows(*items)` completes and draws one stack named `core`.
`layout.stack(*items, name="core")` completes the same local choices without
drawing, returning a `Stack` for its existing port, crossing and row editors;
`layout.rows(core)` draws the edited choices. Both use the ordinary `Plan`
completion and drawing path, and preserve the items' source locations.
The standalone `stack(name, rows=...)` constructor leaves choices open;
`layout.plan(stack_or_plan)` returns a completed `Plan`. Plan-local IDs and
their allocation history belong to that plan: edit an existing plan with
`with_placement`, rather than extracting its stack to start a fresh plan.
This keeps basic block code as concise as before while allowing an explicit
graph where ownership and composition matter.
*Rejected:* requiring an explicit stack wrapper and plan replacement in every
block (boilerplate unrelated to its layout choices); forwarding every stack
editor onto `Plan` (duplicates the local API and becomes ambiguous with
multiple stacks); restoring `RowsPlan` or a second execution path.

**References are objects selected within a stack, not global names.**
Rows and taps have optional labels. `core.row("load")`, `core.tap("well_top")`
and `core.group("pair")` return specific types; a missing or wrong-kind label
fails with the receiver and available choices. Labels are unique through
serial annotations in a stack. The ordered `rows` tuple remains the authored
tree. Editors take current row/group objects and reject equal-looking foreign
or stale references. `row.terminal(device, pin, segment=...)` anchors all
places of that device in the selected row/segment; net and physical access
resolution wait for the composition evaluator. Constructors register nothing.
*Rejected:* unresolved dotted paths, dynamic attributes and a hidden active
plan; `rows["load"]` (overloads an existing ordered heterogeneous tuple);
index-based public row edits (insertion changes what an index selects).
Local track/channel indices remain in this migration, to be replaced by
row-relative references in the composition API where they cross boundaries.

**Logical IDs survive immutable edits and storage, without mutable handles.**
Each placement node has an in-memory lineage token. Constructors create one;
immutable replacement keeps it, so replacing a row is a new version of that
row, not a second occurrence. Repeating a lineage in one placement is rejected.
`Plan` assigns IDs in declaration order, and `with_placement` preserves IDs
of retained nodes and allocates fresh IDs above the stored high-water mark.
Serialization writes only plan-local numeric IDs, never tokens or addresses.
Loading validates positive unique IDs and the next unused ID and reconstructs
owned objects. Editors require the exact object in the current graph; keeping
an ID does not retarget a caller's old reference. Independent plans can reuse
immutable fragments without a global ownership registry. `describe()` recreates
choices with fresh IDs; protobuf preserves edit history. Source metadata is
not stored. Completed plans are the persisted format in this slice.
*Rejected:* IDs derived from names or positions (renaming/insertion breaks
identity); process-global counters or memory addresses (nondeterministic
storage); name/value equality as ownership (accepts foreign or stale nodes);
mutating handles in place (couples independent variants); preserving deleted
node IDs for reuse (stale references could name a different node).

**Composition is planned as explicit demands and bounded evaluation.**
[groups.md](proposals/groups.md) is the maintained proposal, incorporating
the separate review draft. Independent stacks will have local frames and
routing, with module-wide finger allocation and independent geometry checks.
Accesses, routes, pin and passive attachments declare demands before packing.
A deterministic default records its choices; unsupported or conflicting
choices fail for an author or offline optimizer to change. There is no
circuit-specific rescue search inside layout generation. This migration does
not implement those physical mechanisms.
*Rejected:* one global axis, implicit same-net conductor selection, and
freezing child geometry before parent connections are known. A finite set of
composable techniques is the goal; useful concrete techniques can precede
further generalization once their shared requirements are known.

**A shared well is binding; start with a rectangular band.**
The planned `well` declaration requires its members to occupy one legal
connected well. The first construction coordinates contiguous PMOS/tap runs
of adjacent sibling stacks before they are packed: use the largest enclosed
run height, keep shorter runs compact at the band's bottom, and place foreign
rows outside its complete boundary. Local implants, rails and tap coverage
remain explicit. A shared well alone neither removes taps nor proves service.
Unequal inverters and Miller must establish legality, edit behavior and area
on both PDKs before adoption. This is a planned technique, not physical
support in the single-stack migration.
*Rejected:* opportunistically merging independently drawn wells (a declaration
could silently change meaning); enlarging rectangles over foreign diffusion;
satisfying extra alignments through unspecified iteration. Connected local
rectangles with a declared joining strip remain a later valid alternative,
requiring checks for overlap, neck width, notches and complete-boundary
clearance. Their rejection for the first implementation is a scope choice,
not a claim that only rectangular bands can be supported.


**Ledare draws layouts itself, and layouts are data.** A layout is a cell
of rectangles on named layers, each with the net it belongs to, in integer
nanometers (`ic/ledare/layout/cell.proto`); generators build cells with
`ic.ledare.layout.layout`, and the framework writes them to GDS with gdstk.
Primitives (contacts, vias, transistor rows, taps) are drawn from rules in
the PDK's descriptor. Ledare used glayout (on gdsfactory 7.7) at first. Its
transistors couldn't share diffusion, every device had its own tie ring and
wires across its row, and its PDK rules disagree with the signoff decks
(GF180MCU's top metal and MIM option); its routing joined ports named by
strings, so mistakes only showed in DRC and LVS; and it pinned numpy 1.24
and KLayout 0.29, with 56 more packages. On the StrongARM on GF180MCU, the
first layout drawn with rows decided in 0.75 ns post-layout where glayout's
took 0.93 ns (0.82 ns now that its outputs cross on four tracks, to have
the same parasitics).
*Rejected:* gdsfactory 9 or kfactory (global PDK state, a fast-moving API,
and layouts that are objects, not data); BAG3 (YAML, per-PDK plugins,
heavy); Layout21 and Substrate (Rust, without a Python API for block code);
staying with glayout and working around it.

**Layers have Ledare's names, the same on every PDK.** `m1` is the first
metal everywhere, `li` SKY130's local interconnect, `contact` the cut from
diffusion and poly to the first conductor above it. The descriptor maps them
to GDS layers and gives their rules (`LayoutRules` in `pdk.proto`), with the
signoff deck's rule names in comments, so one implementation of each
primitive draws every PDK. A test runs the primitives through each PDK's
DRC and LVS over a range of sizes.
*Rejected:* the PDKs' own layer names (block code would differ per PDK);
glayout's convention of calling SKY130's `li` "met1", which shifts every
metal by one.

**Every shape has a net, and layouts are checked by net as they are made.**
`Layout.finish` checks that shapes connect as their nets say (shapes on one
layer that touch, cuts joining the layers they overlap), and reports shorts
by the two nets' names and where they touch, and opens by the net's pieces.
It takes milliseconds and points at the code that drew the shape; DRC and
LVS, which decide, report Magic's and netgen's view a minute later.
*Rejected:* only LVS; KLayout's LayoutToNetlist (it reports clusters of
shapes rather than which nets meet, and needs a KLayout layout).

**Transistors are drawn in rows, from a picture.** A picture lists rows of
schematic devices and taps from the top down, with `|` for the axis of a
symmetric layout (see layout.md). From it, Ledare splits fingers between a
device's places, turns each group to share diffusion with its neighbours,
turns each row to put its nets' terminals in as few channels as possible
(trying every combination), and routes by net: `m1` straps to `m2` tracks
in the channels between rows (ordered so that straps from the rows above
and below don't meet), `m3` columns joining a net's channels and taps, and
a full-height column for every port, which is its pin. Where a channel's
straps would cross each other's tracks however they are ordered, it turns
the rows the next best way, up to 256 ways. Sizes come from the schematic.
A picture is short, reviewable and easy to change, and says what designers
decide (order, matching, symmetry); the rest is mechanical. (Blocks now
write the same rows as Python items; see "Blocks write their rows in
Python" below.)
*Rejected:* automatic placement (ALIGN-style: unpredictable, and large);
placing each device in code (glayout-style: long, and fragile when sizes
change); tracks over the transistors (denser, but gates can't reach them);
giving up at the best way of turning the rows (a fifth of random pictures
of two or three rows did, and all of them routed turned another way);
turning rows in the picture (one more thing to write, which only the
routing needs).

**Resistors and MIM capacitors are drawn from rules in the PDK's
descriptor.** `ic/ledare/layout/passives.py` draws the schematic's PDK
resistors and capacitors at their sizes from the descriptor's
`ResistorLayout` and `CapacitorLayout`. A resistor is a strip: the body
between two heads with contacts, and markers around parts of it, each a
layer grown by an amount past a part (SKY130's RPM, PSDM and NPC around the
whole strip, GF180MCU's RES_MK and SAB around the body and its PPLUS around
the heads), widened to its layer's minimum width and area; a MIM capacitor
is a top plate over a bottom plate, both reached from the metal above. The
rules are those of the PDKs' own generators (Magic's), with DRC and LVS of
several sizes on both PDKs as the check. The body is a layer of its own,
`resistor`, on poly's GDS layer but not a conductor, so that the
connectivity check doesn't join the ends; the cut from a MIM capacitor's
top plate is `capm_via`, on the via's GDS layer, so that it joins the plate
and not the bottom plate under it. *Rejected:* glayout's (it has no poly
resistor, and its GF180MCU MIM capacitor is option A's, which Magic doesn't
see on gf180mcuD); the PDKs' generators (Tcl in Magic and Python in
KLayout, not data, and SKY130's draws RPM too narrow for its own DRC);
recipes in code per PDK (the rules would be in Python rather than the
descriptor, and every new PDK would need code).

**Resistors are drawn in rows with a substrate tap.** Resistors placed
together are matched ones, so they are drawn side by side at the space
where their markers merge (between 0.4 and 1.2 um apart, GF180MCU's would
fail PP.2, SB.2 or HRES.1), with the markers that reach past the gaps as
one shape. Each multiplier is a strip, and a device's strips are joined at
their ends, so it has one shape per terminal. The body terminal is the
substrate under the resistors, which Magic names `VSUBS` unless a tap ties
it to a net, so a p-tap below the heads ties it to the resistors' body net,
with its implant joined to theirs (the gap between them is narrower than
the implant's space). The body net is then the substrate's, so `finish`
checks that the substrate, and each n-well, has taps of one net (taps on
two nets short them, which LVS reports only as netlists that don't match);
resistors over an n-well, with its net as their body, aren't drawn.
*Rejected:* a resistor at a time, placed by the block (every block would
have to know the spaces at which markers merge); a tap ring (more area for
nothing LVS or extraction needs); taps along the sides (the tap's implant
would meet GF180MCU's salicide block, which HRES.10 allows to overlap the
implant by exactly 0.1 um); refusing a body that isn't the block's ground
port (rows' taps, and those of blocks placed together, short the substrate
just the same, so the check is the cell's, on its flattened shapes).

**MIM capacitors keep their width along x.** Magic extracts a MIM
capacitor's width as its extent along x, so turning one by a quarter swaps
its width and length, which netgen reports as a property error unless it is
square; `Devices.orient` refuses it. The bottom plate's cuts are beside the
top plate, on the left or right, and both terminals are on the metal above
the bottom plate (`m4` on SKY130, `m5` on GF180MCU), as in the PDKs'
generators. GF180MCU's CAP_MK covers the top plate only: Magic drops the
Via4s inside CAP_MK over Metal4, which would leave the bottom plate
unconnected (the PDK's KLayout generator draws it over the whole bottom
plate). A multiplier's top plates share one bottom plate.

**MIM capacitors keep the foundry's fill out from under them.** GF180MCU's
DCF.1a asks for diffusion (the dummy COMP of fill) in every 20 µm square of
a cell larger than 40 µm, except under NDMY. A capacitor has no diffusion
under it, so one of 40 × 40 µm, alone in a cell, failed DRC.
`LayoutRules.fill_exclusion` names the layer that keeps fill out (NDMY;
SKY130 has none), and `passives.capacitor` covers the bottom plate with it,
so that the capacitor's surroundings are the same wherever it is placed.
NDMY shapes must be 20 µm apart or merged (DE.4), the layer's space, which
`side_by_side` keeps between blocks; a shape must be under 15000 µm² (DE.3),
about 120 × 120 µm, which DRC reports for a larger capacitor.
*Rejected:* leaving out the deck's dummy rules, as the density rules are (a
chip's fill would then put dummy diffusion under capacitors, depending on
what is around them); NDMY only over capacitors large enough to fail alone
(in a block, a smaller one can be part of an empty 20 µm square); splitting
the NDMY of a capacitor larger than DE.3 allows (more code for capacitors
of 30 pF and more, which no block has).

**Layout places resistors and capacitors like blocks.** `Layout.resistors`
and `Layout.capacitor` return the devices drawn at the origin, as `Devices`
that the generator moves, turns and places by their bounding boxes, as it
does instances of blocks, and their shapes join the cell when it is
finished. Each counts as drawn as many times as its multiplier, which
`finish` checks. *Rejected:* a position as an argument (the generator
couldn't place a device by its size, which it only knows once drawn).

**Blocks with passives put their pins on columns over the cell's height.**
`Layout.column` draws a vertical wire of a net over the whole height of the
finished cell, its pin if the net is a port, as rows do; `Layout.route`
joins a terminal to it with a wire on the terminal's layer and vias. A
capacitor's metals are those a parent's wires use (`m3` and `m4` on
SKY130, `m4` and `m5` on GF180MCU), so a parent that joins the pins across
a block with a capacitor must pass beside its plates, which `connect` does
(see below). *Rejected:* pins only beside the capacitor, where those metals
are free (a parent could reach them only there, and the rule would be the
block's alone).

**Capacitor arrays place their units one at a time.**
`Layout.capacitor_unit` draws one of a capacitor's multipliers on a bottom
plate of its own, where `Layout.capacitor` draws them side by side on one:
a common-centroid array spreads each capacitor's units over the array,
among other capacitors' units. Each unit counts as one of the device's
multipliers, which `finish` checks, and LVS merges the parallel units into
the schematic's `m`. A wire on a bottom plate must be as wide as the via
pads on it: a wider pad is a notch in the plate, which GF180MCU's MIMTM.1
and SKY130's capm.11 measure as other metal near the plate (a check with
a narrower wire failed both). *Rejected:* neighbouring units of a
capacitor on a shared bottom plate (they would differ from the others in
their surroundings, and in a common-centroid array few units of a
capacitor are neighbours); a device per unit in the schematic (the
schematic would follow the layout, and simulate more devices).

**Blocks without transistors tie their substrate with a tap.** Magic names
the substrate of a cell without taps after a point in it (e.g.
`w_n337_240#`), a node inside the extracted subcircuit, which floats. In
the capacitor array, the top plate's capacitance to the substrate then
reached the bottom plates through it: the LSB was 2.4 % heavier than its
share, the DNL 0.08 to 0.10 LSB instead of 0.005, and the gain looked
like 1. `Layout.substrate_tap` draws a p-tap, which names the substrate
after its net, and the array has a ground port for it, `vss`, which no
device of the schematic uses; LVS matches it as a pin. *Rejected:*
leaving the substrate floating; tying it to ground in testbenches (it is a
node inside the subcircuit).

**Large areas without diffusion keep fill out.** GF180MCU's DCF.1a asks for
diffusion (the dummy COMP of fill) in every 20 µm square of a cell larger
than 40 µm, except under NDMY. A block alone has no fill, so the capacitor
array failed it. `LayoutRules.fill_exclusion` names the layer that keeps
fill out (GF180MCU's NDMY; SKY130 has none), which `Layout.exclude_fill`
draws, over the whole array: fill under capacitors would change their
parasitics and their matching anyway. *Rejected:* leaving out the deck's
dummy rules, as the density rules are (nothing would check them, and the
array would still need NDMY in a chip); drawing COMP fill in the block
(the chip's fill does that).

**The capacitor array is a common-centroid grid, with shielded channels.**
`ic/blocks/cdac` puts its units on an odd-by-odd grid, as square as
possible: the LSB's unit in the centre and every other bit's in pairs of
cells mirrored through it, so that each bit's centroid is the centre and a
linear gradient changes every bit in proportion. The dummy LSB and the
empty cells take the corners. Pairs are dealt ring by ring from the centre
out, and round each ring, each to the bit furthest behind its share, so
that each bit has units at the edges in proportion to its size (half of
each bit's from two units up, with 5 bits). Every unit has a bottom plate
of its own, at one pitch. Below each row, a channel has a track for each
bottom plate net in the row, on the metal above the bottom plates, reached
by wires on the plates' metal that pass under the other tracks; the rows'
top plate wires, on the same metal, run left, and the tracks right, so
they never cross. Tracks on vss at the edges of every channel shield the
tracks from the top plates' wires beside them: without them, the nets on
the outer tracks had about 1 % more capacitance per unit to the top plate,
and the post-layout DNL was 0.06 LSB on SKY130 instead of 0.005.
*Rejected:* dummy units around the array (a top plate over a bottom plate
is a capacitor to LVS, and on GF180MCU one without CAP_MK fails MIMTM.7;
the schematic would need them); routing on the metal below the bottom
plates (GF180MCU's MIMTM.10 allows bottom plates to be reached only from
the metal above); tracks on the bottom plates' metal alone (a unit's wire
would cross the other nets' tracks).


**Symmetric rows mirror nets, and nets that cross the axis cross above the
rows.** In a row with `|`, each half is drawn from its own transistors and
the right one is mirrored, and each net is routed as its image is, so
mirror images get the same parasitics: their tracks share an index, their
columns are at x and -x. A net with terminals on both sides whose image is
another net (a latch's cross-coupled outputs) is routed on each side
separately, to a column on that side, and the two columns are joined in
the channel above the rows, where the two nets cross (see below): apart
from nets with no image (below), that is the only place whose shapes aren't
mirror images. (A net on both sides whose image is on one side only, its
other terminals being in a row that isn't mirrored, has nothing to cross:
one track joins its two columns.) Straps and columns of mirror images keep
far enough from the axis for their tracks to share an index, and so do
tracks lengthened for the minimum area of `m2`, and vias that straps
share are at their middle rounded towards the axis. The first version
routed each net across both halves; the StrongARM on GF180MCU then had a
systematic offset of 8 mV at a common mode of 0.8 of the supply, and
decided wrongly with 5 mV inputs; with this, it measured 0 (to within the
measurement's ±1 mV) at 0.5 and 2 mV at 0.8, and with its outputs' crossing
below, 0 at both. Above the rows is where the generator still crosses
every pair; a plan may name another channel (see "A pair crosses the axis
in the channel that its plan names").

**Nets that cross the axis cross on four `m2` tracks, between two that are
mirror images.** Two nets that swap sides can't be mirror images of each
other where they cross the axis: the axis is its own image, so both would
have to cross it at the same places on the same layers. Crossing once, on
two tracks at different distances from the rail of the tap row below, gave
the StrongARM's outputs up to 16 % different capacitances to vdd and to
vss. So each pair crosses on four tracks of its own: one net runs on the
lowest from its left column to just short of the axis, steps up to the
second track there and runs on it across the axis to its right column; the
other does the same turned half a turn, from its right column on the
highest track, down to the third just right of the axis and across it to
its left column. Each also runs on the other's tracks from its columns
towards the axis, ending clear of the other's step, so that each side's
column meets the tracks its mirror image's does. Neither passes the other
(each crosses the axis on a track of its own), so it is all `m2`. The four
tracks turned half a turn, with the nets swapped, are their own image, and
the lowest and highest, next to whatever is below and above the crossing,
are mirror images, apart by `m2`'s spacing at the axis; only the middle two
and the steps aren't, and they are a track further from what is below and
above. Columns of nets that cross keep 0.89 µm (GF180MCU) and 0.675 µm
(SKY130) from the axis, for the tracks that end short of the other net's
step to reach them. The outputs' capacitances then differ by at most 0.50
(GF180MCU, to vss) and 0.36 (SKY130, to vdd) of the symmetry test's
tolerance, and in `rows_check_test`'s cases (a latch, a latch below its
resets, so that the clock's track is just below the crossing, a
cross-coupled quad, and two quads sharing their loads, with three pairs
crossing) by at most 0.51 (GF180MCU, between the clock and an output in
the latch below its resets). In the preamplifier (`ic/blocks/preamp`), a
cross-coupled quad whose inputs and outputs both cross above its top tap
row, they differ by at most 0.58 (GF180MCU), in the inputs' capacitances
to vdd: the inputs' crossing is the lower one, next to the tap row's
rail. Several pairs cross one above the other, each on four tracks of its
own, so that each net's two tracks are as near its image's as can be (see
"A net that crosses the axis has one pin", next). That was rejected while
the crossings passed under each other on `m1`, when the pairs' couplings
to each other differed by up to 0.83 of the tolerance; on four `m2`
tracks, each pair's lowest and highest tracks are mirror images, so pairs
next to each other couple as mirror images (in the two quads, with three
pairs, within the 0.51 above). The cost is the four
tracks per pair: 1.0 fF (GF180MCU) and 0.7 fF (SKY130) more capacitance on
each of the StrongARM's outputs, almost all of it between them, and
decisions 7 to 10 % (GF180MCU) and 4 to 7 % (SKY130) slower post-layout,
than with one crossing; in the preamplifier, with the sizes it first had,
1.5 % (GF180MCU) and 3 % (SKY130) of the post-layout bandwidth.
*Rejected:* one crossing (above); a crossing on two tracks that twists at
the axis, each net on the lower track on one side and on the upper one on
the other, which leaves one net to pass under the other on `m1` between
vias either side of the axis (`m1`, nearer the substrate, has twice the
capacitance per area of `m2` on GF180MCU: the outputs differed by 0.11 fF
to vss, 6.1 times the tolerance, whichever track the `m1` ran along, and
by 0.09 fF, 4.3 times, on SKY130); two such crossings joined in parallel,
the second the first turned half a turn with the nets swapped, so that
each net passes under the other once (how they crossed at first: the
StrongARM passed, but the lowest and highest tracks each had one net's
`m2` across the axis, so that a net just below the crossing coupled more to
one than to the other, 1.2 times the tolerance on SKY130 for the clock in
the latch below its resets and for the loads' gates in the quads; it cost
1.2 fF on SKY130's outputs, and decisions up to 14 % slower; and its
variants were worse: the second crossing the first's mirror image rather
than turned, 1.1 to 1.9 times the tolerance, or only near the axis, 0.65
of the resistance's tolerance for as much capacitance); `m3` for one net's
crossing (ports' columns run through the channel, such as the StrongARM's
clock on the axis on GF180MCU and its inputs' 0.58 µm from it on SKY130);
a spare track between the crossing and the tracks below it instead (it
only weakens the coupling to what is below the crossing, for a track too);
several pairs' crossings nested, each pair's outer tracks as far below and
above the middle of them all as its inner ones, so that turning them all
half a turn turns each pair's crossing into itself (how they crossed while
both columns of a port that crosses were pins; with one pin, an outer
pair's nets join their columns six tracks apart, and in
`rows_check_test`'s quads their resistances differed by 2.35 ohms on
GF180MCU, more than the tolerance); three tracks (both nets would cross
the axis on the middle one); eight tracks per pair in a common-centroid
order, which would cancel what is below and above to first order (what
remains is already well within the tolerance).

**A net that crosses the axis has one pin.** A port whose net crosses its
image has a column on each side of the axis, joined by the crossing above
the rows. Both columns were pins over the whole height of the cell, but a
parent needs only one: `connect`'s `m4` wire reaches a full-height column
at any height, and the second only added capacitance, an `m3` column over
the whole cell beside those of the other nets that cross, near the axis.
So only one column is the pin, over the whole height: the left one of the
net whose name comes first, and the right one of its image, so that the
pins are mirror images. The other spans the channels it joins and the
crossing. It is still placed among the ports' columns, as if it spanned
the cell: placed after them, by its shorter extent, it moved the
preamplifier's columns on SKY130 so that a channel needed another track,
which put its upper quad row 15.35 µm from its tap, past the 15 µm
latch-up distance.

Each output of the preamplifier on GF180MCU had 10.5 fF of wiring
(extracted with each kind of wiring cut off at its vias, as a node of its
own), against 4.8 fF in a plain pair (`M1 | M2`): 5.2 fF on its two
columns, 1.0 fF on the crossing's tracks (0.42 fF of it to the other
output), 1.0 fF on its other tracks and 3.3 fF on its straps and in the
rows. The second pin was 1.45 fF of it: with one pin, 9.1 fF, and the
worst post-layout bandwidth is 404 MHz rather than 398 (a plain pair's:
413). On SKY130, with the sizes the preamplifier first had there, 12.3 fF
rather than 13.4 fF, and 700 MHz rather than 677 (a plain pair's: 821):
there the quad's own wiring costs most, as each side of each channel has
tracks of both outputs, 2.4 fF between them. The StrongARM's outputs have
5.3 fF rather than 6.4 fF (GF180MCU) and 6.6 fF rather than 8.0 fF
(SKY130), 2.0 and 2.1 fF of it between them rather than 2.9 and 3.3.

With one pin, the path from a side's terminals to the pin, or to the other
side's terminals, passes through the crossing, which isn't a mirror image:
one net joins its columns on the lower two of the pair's four tracks and
the other on the upper two, so their resistances differ by the `m3`
between, at least four track pitches: on GF180MCU 0.78 to 0.79 ohms, 0.46
of the tolerance in the preamplifier and 0.36 in the StrongARM, and on
SKY130 0.26 to 0.30 ohms, 0.13 of the tolerance in the preamplifier (with
the sizes it first had there) and 0.03 in the StrongARM. With two pins,
Magic's extraction made a net's pins one node, which hid the difference.
That is why pairs no longer nest (see the previous entry).

*Rejected:* both pins (above); pins only over the columns' own extent, not
the cell's (each output of the preamplifier 8.0 fF on GF180MCU, and
410 MHz, and 716 MHz on SKY130; but `connect` needs a height where all the
pins it joins are, which only full-height pins guarantee, and only the
block's author or its parent knows where it will be joined; since !49 the
schematic says where, and a plan may make a pin reach only that edge, see
"A port's pins reach over the cell's height, or from what they join to one
edge"); the crossing in the channel nearest the rows that use its nets,
rather than above the rows, as the engine's rule (between the quad's rows,
it pushed the upper row past the latch-up distance from its tap, 21.85 µm
on GF180MCU, and 18.6 µm on SKY130 with only the inputs' crossing there;
between the quad and the loads, the outputs' crossing next to their own
tracks coupled them more, 1.6 fF rather than 0.9 fF between the outputs,
for the same bandwidth; just below the top tap row, 9.1 fF as above it:
with one full-height pin per net, the crossing's channel changes only how
far the other column reaches; a plan may now name the channel, which a
block chooses and a sweep measures: see "A pair crosses the axis in the
channel that its plan names"); the other side's column as the pin (9.4 fF
rather than 9.1 on GF180MCU, 12.2 rather than 12.3 on SKY130: neither is
better on both).

**Nets whose terminals mirror to more than one net are routed as they
come.** A current-mirror load with the diode on one side, such as a
five-transistor OTA's `M3 | M4`, has the same gate net on both sides (`x`)
but different drain nets (`x` and `out`), so `x` would mirror to both `x`
and `out`. Such a net has no image, nor have the nets it would mirror to:
the transistors are still drawn half by half and mirrored, but those nets'
straps go where their terminals are, and `describe()` lists them as "not
mirrored"; their columns and tracks are placed so that the nets with
images keep the same around them on both sides, where they can (see the
next two entries). The rest of the picture keeps its symmetry, and the
pair is still checked to be of one size. *Rejected:* refusing such
pictures, as the first version did (the right half was the left one's
shapes with each net replaced by its image, which can't map one net to
two): an OTA's load then had to be a centred row, `M3 M4`, outside the
picture's symmetry.

**Two nets without an image that the picture mirrors only to each other are
twins, whose columns and tracks are mirror images.** In the OTA, the load's
drains map `x` and `out` to each other, and its gates map `x` to itself:
nothing else. Such lost nets are twins (`generating.twin_nets`). The router
places their columns as it does mirror images', at x and -x, on the sides
of their terminals, both over the places that either joins, or over the
whole cell if either is a port, as `out` is: `x`'s column runs over the
whole height, as `out`'s pin does. It makes their tracks in each channel
mirror images of each other too, on one index: each reaches as far as the
other's image, short of the other by the space of "m2" where both reach the
axis, and where only one has terminals in a channel, the other has a track
there from its column. The lost nets of a larger group (a net that would
mirror to two others, and those two) have no twin, and their columns go
where their terminals are.

Placed where their terminals are, the OTA's twins' columns broke the
symmetry of what the nets with images have beside them: `out`'s, a
full-height pin, ran a column pitch outside `inn`'s column, with nothing
beside `inp`'s, so `inn` had 7 % less capacitance to vss than `inp`, 5.4
(GF180MCU) and 5.6 (SKY130) times the symmetry test's tolerance, and a
quarter to a third less to vdd. With twins, the OTA's 70 parasitics match
within 0.004 (GF180MCU) and 0.001 (SKY130) of the tolerance, and
`rows_check_test`'s case of its picture (`mirror_load`), which differed by
11 and 16 times the tolerance, within 0.02. Twins' tracks matter where only
one twin has terminals in a channel: in a telescopic OTA
(`rows_check_test`'s `cascode`), the load's gates, on `x`, are alone in
their channel, and `x`'s track from them to its column ran under `inp`'s
column, with nothing under `inn`'s, until `out` had a track there too:
`inn`'s and `inp`'s capacitances to the cascodes' gates differed by 0.64
(GF180MCU) and 1.02 (SKY130) times the tolerance, and now by 0.02 and
0.001. The cost, on the OTA: `x` has 1.06 fF (GF180MCU) and 1.34 fF
(SKY130) more capacitance, 12 % and 10 %, nearly all from its column over
the whole height, `out` 0.23 and 0.33 fF more, from its track reaching the
axis, and `inp` 0.32 and 0.37 fF more, as much as `inn` has. Post-layout,
at tt and 27 °C, its unity-gain frequency is 0.98 % (GF180MCU) and 1.59 %
(SKY130) below the schematic's, against 0.90 % and 1.49 % before, and its
phase margin 0.64° and 0.75° lower, against 0.55° and 0.66°; the worst
cases over the spec's conditions fall by 0.010 and 0.015 MHz and by 0.1°.

Twins whose tracks in a channel overlap, as when each has a terminal on
the other's side, can't share an index, and the lost nets of a larger group
have no twin; their tracks are the next entry's.

*Rejected:* taking every lost net for its own image, with a column on the
axis or a pair either side (symmetric by construction, and the OTA passes,
within 0.64 and 0.78 of the tolerance; but each of `x`'s and `out`'s tracks
then runs to both sides, so they no longer share one, the cell is 1.2 and
0.9 µm taller, and the unity-gain frequency at tt is 1.49 % and 2.27 %
below the schematic's); twins' columns at x and -x over their own places
(`x`'s only in the load's channels, so that below them `out`'s pin was
still alone beside `inn`'s: 4.8 and 4.9 times the tolerance); keeping lost
nets' columns away from those of nets with images (two column pitches away,
`inn`'s and `inp`'s capacitances to vss still differed by 5.1 times the
tolerance on both PDKs, and at six pitches, 3.4 and 3.8 µm, by 4.0 and
3.2 times: a full-height column's field reaches far); pairing the nets of a
larger group (which two pair is arbitrary); taking the nets of a larger
group for their own images, with columns either side of the axis (in
`rows_check_test`'s case of one, where x's two drains mirror to y's and
z's, the nets with images differed by up to 1.24 times the tolerance on
GF180MCU and 0.92 on SKY130, against 0.60 and 0.70 with columns where their
terminals are: each of the three nets then has a track across the axis, and
mirrored drains' straps reach different ones; the next entry gives lost
nets' tracks across the axis too, but keeps them beyond the others' tracks,
and `no_twins_n` differs by 0.05 and 0.08); mirroring twins' columns but
not their tracks (the OTA passes, within 0.018 and 0.036 of the tolerance,
and its output has 0.23 and 0.33 fF less, but the telescopic OTA fails on
SKY130, and in an OTA with a second stage below it, whose gate only the
output's track reaches, the inputs differed by up to 0.26 of the tolerance,
against 0.000 with `x`'s track there); giving a twin a track only in a
channel where it has none and the other has one (as good as the rule
chosen, within 0.04 of the tolerance, in every picture measured, and the
OTA's output has the 0.23 and 0.33 fF less, but twins' tracks in a channel
where both have one are then mirror images only as far as their terminals
happen to be, and whether a column of a net with an image passes over the
difference depends on the picture).

**Lost nets' tracks that can't be mirror images of others' are their own,
and keep to one side of the others where the straps let them.** Twins'
tracks in a channel can't share an index where they would overlap, as when
each has a terminal on the other's side, and a lost net without a twin has
no track to share one with. Where their terminals put them, such a track
ran beside one of a mirrored pair's tracks and not the other's. In
`rows_check_test`'s `crossed_gates`, an OTA whose `x` and `out` also drive
the gates of a mirrored pair between the input pair and the tail, crossed,
`out`'s track ran above `inn`'s and not `inp`'s, and `x`'s below `inp`'s
and not `inn`'s: their capacitances to vss differed by 1.41 times the
tolerance on SKY130 (0.54 on GF180MCU, which passes). In `above_no_twins`,
an OTA above `no_twins`' row, `x`'s column over the whole height moves the
columns beside it outwards, and a lost net's track ended beside `a`'s and
nowhere near `b`'s: 1.04 times the tolerance on GF180MCU, and `p`'s and
`q`'s 2.75 times on SKY130.

So each such track reaches across its reach and its mirror image
(overlapping twins', across both's), and is its own image. Its straps
still end at different heights where their images' don't, so where its
straps in the channel (both twins' together, for overlapping twins) all
come from one row, it gets a tier (`generating`)
that keeps it to one side of the tracks of nets with images: overlapping
twins' next to that row, so that the step between their straps' ends is
clear of the others' tracks; a lost net's without a twin beyond the
others, away from that row, so that its straps pass the others' tracks and
run beside the straps of that row's nets with images their whole length,
alike on both sides. Where a lost net's track without a twin gets a tier,
the tracks and straps of nets with images then have the same beside them
on both sides by construction, wherever its terminals are, and the sides
differ only in where its straps end. That is what buys the margin over
the tiers alone (see *Rejected*).

The straps come first, and the tiers order only what they leave free. Each
index takes, of the tracks whose straps let them go on it, those of the
lowest rank: the lowest tier of the track and of the tracks that the
straps put above it, directly or through others, then its own tier. So the
tracks on one index are of one tier, and a track is below one of a lower
tier only where the straps put it below a track of that tier or lower. In
`above_no_twins`, between the tail and the row below it, `t`'s straps from
above meet `u`'s and `y`'s from below, so those lost nets' tracks are
below `t`'s; `z`'s straps meet none from above, and its track is above
`t`'s. In 162 pictures, which make 147 distinct layouts on each PDK
(`rows_check_test`'s 35, 71 like those below, and 56 written in review to
break the change), no track is below
one of a lower tier unless the straps put it below that very one, and no
channel has more tracks than with the first version's order (see
*Rejected*). Tracks of different tiers don't share an index even where
they don't overlap, so that a tier's tracks stay beyond the others'. That
costs tracks: letting the other tracks that the straps let go on an index
fill it after the lowest rank's would save 5 tracks in 5 of the 147
layouts on SKY130, and 23 in 22 on GF180MCU, among them `crossed_gates`'
extra one and one each in `gap_n` and `gap_p`. But a track is then below
one of a lower tier that the straps don't put there in 3 and 24 of them,
and the margins shrink. On GF180MCU, `crossed_gates` differs by 0.54 of
the tolerance, as it did before, rather than 0.20, other crossed pairs by
0.42 to 0.63 rather than about 0.08 to 0.26, and `above_no_twins` and
other OTAs above a row of lost nets by up to 0.87 rather than 0.47; an OTA
below a row of PMOS lost nets fails, by 1.15 times rather than 0.24 (0.77
rather than 0.11 with its nets internal). On SKY130, two crossed OTAs
differ by 0.34 rather than 0.16, and the worst of the 6 layouts that
change by 0.35 rather than 0.27. `gap_n` and `gap_p` stay within 0.001.

In units of the tolerance, SKY130's figure first and GF180MCU's second,
here and below: `crossed_gates` now differs by 0.08 and 0.20; `no_twins_n`
by 0.08 and 0.05 (0.70 and 0.60 before); `no_twins_p` by 0.50 and 0.52, as
before, in a capacitance to the substrate or the n-well (between nets
alone, by 0.43 and 0.40, against 0.32 and 0.32 before);
`above_no_twins` by 0.38 and 0.47, in `c`'s and `e`'s capacitances to `t`:
their columns, over the whole height, pass the OTA's twins' tracks where
those leave the space of "m2" at the axis (with `c` and `e` internal, so
that their columns stay in their row, 0.12 and 0.06, against 4.10 and 3.28
before); and `gap_n` and `gap_p`, a mirrored row in which a lost net drains
the devices either side of `p`'s on one side, and two others those either
side of `q`'s on the other, by 0.000 (2.01 and 1.98, and 1.89 and 1.75,
before). Of 61 pictures of these kinds (crossed pairs of several sizes and
places, OTAs above and below rows of lost nets of either polarity, their
nets ports or not), 14 of the 122 layouts on both PDKs failed, up to 2.75
times the tolerance, and none of them do now; the worst of them, 0.97
(0.97 before too), is a crossed pair beside another mirrored pair, whose
straps run beside the twins', which end a track apart, and of those 122
only two are worse by more than 0.02, each from 0.06 to 0.08. That holds
for those pictures. Of the 56 written in review, none that passed fails
now, but some that failed already fail by more: `no_twins`' row below a
mirrored PMOS pair of three fingers, from 6.6 to 11.0 times on GF180MCU
(now in the pair's gates' capacitances to `y`), and a lost row above a
centred row whose gate is a lost net, from 12.7 to 15.1 times on SKY130. No
block's layout changes: the OTA's twins don't overlap, and it has no other
lost nets. In `rows_check_test`, `no_twins` changes, and `unalike` on
GF180MCU, where its twins overlap.

That isn't every picture. Lost nets' columns without a twin still go where
their terminals are, and nothing keeps them from standing beside one net
of a mirrored pair's columns and not the other's: with a mirrored pair
`N7 | N8` at the ends of `no_twins`' row, `x`'s column ran beside `m`'s
and not `o`'s, which made their capacitances to `x` differ by 24.8 times
the tolerance on GF180MCU (29.3 before). A lost net's track whose straps
in a channel come from both rows gets no tier, and still goes among the
others. And `no_twins`' row on top of a latch, its lost nets' tracks in
the channel where the latch's nets cross, differs by 1.08 times on SKY130
(6.99 before). `layout.md` lists this as a limit.

The cost is the tracks across the axis, and the tiers' order: `no_twins`
is 31 % and 32 % taller (`no_twins_p` 30 % on SKY130), and 7 % and 3 to
5 % wider, since a lost net's track reaches as far as its column's mirror
image, beyond the rows where the column is outside them; its `x`, `y` and
`z` have 80 to 108 % and 95 to 112 % more capacitance (1.1 to 2.4 fF and
0.97 to 2.0 fF), and its nets with images 0.15 to 0.22 fF and 0.09 to
0.19 fF more; `above_no_twins` is 9 % and 3 % taller, and its lost nets
have 54 to 58 % and 5 to 62 % more; `crossed_gates` is as large on SKY130,
but on GF180MCU one track, 0.61 µm (3.5 %), taller: the overlapping twins'
tier puts `inp`'s and `inn`'s tracks above theirs in the channel between
the input pair and the crossed pair, on a third index, where before they
shared `out`'s; its `x` and `out` are within 0.33 fF (6 %) of what they
had.

*Rejected:* tracks across their reach and its image, but on the indices
where they come (overlapping twins' pass but for the step at their straps'
ends, up to 0.63 of the tolerance on GF180MCU beside the inputs' tracks,
against 0.08 with the tiers; but 10 of the 122 layouts fail, up to 2.05
times, among them `no_twins_n` and `no_twins_p` on GF180MCU, by 1.20 and
1.19 times (0.85 and 0.82 on SKY130), where mirrored drains' straps run
beside lost nets' straps that end at different heights); tracks beyond the
others, but only as far as their terminals reach (cheaper, `no_twins` 10 %
and 11 % taller rather than 31 % and 32 %, and its lost nets 4 to 8 % and
6 to 11 % more capacitance rather than 80 to 112 %; but where a lost net's
terminals on one side reach past a pair's track and its images' on the
other don't, its track covers one of the pair's tracks and not the
other's. `gap_n` fails by 3.5 times the tolerance on SKY130 and 4.3 on
GF180MCU, and `gap_p` by 3.7 and 4.5, worse than before; of 24 pictures
of that kind, of several sizes and some with their nets ports, 20 and 23
fail, by up to 16.5 and 21.4 times, and the tracks across the axis pass
them all. `above_no_twins` fails by 1.73 on GF180MCU, where `t`'s straps
hold `u`'s track below `t`'s, over 1.98 µm of `p`'s 3.18 µm and none of
`q`'s (0.78 on SKY130), and so do OTAs above and below a row of PMOS lost
nets, its nets internal, by 1.21 and 1.12: 3 of the 122 layouts fail, all
on GF180MCU, none with the tracks across the axis); lost nets' tracks
without a twin next to the row of their straps, as twins' are (9 of the
122 fail, up to 1.29 times, on GF180MCU); overlapping twins' tracks beyond
the others, as lost nets' without a twin are (`crossed_gates` differs by
0.40 and 0.53 of the tolerance rather than 0.08 and 0.20); taking, of the
tracks that the straps let go on the next index, those of the lowest tier,
as the first version did (a track that the straps hold back then lets
tracks of other tiers take the indices below it, and of ready tracks of
one tier the one furthest left goes first, so in `above_no_twins` `z`'s
track was below `t`'s with nothing holding it there, and so were tracks in
9 and 10 of the 147 layouts; its figures were about the same, 0.37 and
0.47 in `above_no_twins`, and 0.04 and 0.06 with `c` and `e` internal,
against 0.12 and 0.06, but which tiers it kept apart depended on which
tracks the straps let go first, which nothing stated); ranking a track by
its own tier before the lowest tier that waits for it, by the lowest tier
of only the tracks that the straps put directly above it, or by the lowest
tier of the tracks that wait for it, leaving out its own (no case of
`rows_check_test` changes, but each can put a track below one of a lower
tier that the straps don't put it below; `channels_test` has a channel of
each, and checks the rule on random channels with tiers); routing
overlapping twins apart on each side and crossing them above the rows, as
nets that cross the axis are (the load's gates are `x` on both sides, so
`x`'s left side would still have no image, and it costs four more tracks);
drawing the shorter of two twins' mirrored straps on as far as the other's
(not tried: it must stop short of straps from the other row, which the
channel's order doesn't know).

**Mirror images' columns are on the side of both's terminals off the
axis, and each side of a split net has its column on its side.** The
router puts a pair of mirror images' columns at x and -x, the one whose
terminals off the axis (its own and its image's mirrored, as twins' are)
are mostly right of it on the right. Terminals in rows that aren't
mirrored have no image, and a centred row's gates on the axis are on
neither side, as for `split_nets`. At first the median of the first one's
own terminals decided: a net with a drain right of the axis and the gates
of two centred rows went left, and its image right, so that both their
tracks above the pair crossed the axis to their columns, overlapped, and
couldn't share an index. And a side of a net routed on each side apart
whose image is on one side only, so that it has no column to be the
mirror image of, took the nearest free x to its terminals, across the
axis if a column was in the way. The rows engine's unit tests found both
when it was split into modules. Neither changed any block's layout or any
picture that the layout tests draw. Of 600 random pictures per PDK, two
to four rows of NMOS transistors mirrored or centred on random nets, each
routed its first 16 ways, 165 (GF180MCU) and 156 (SKY130) of about 5000
ways put a side's column across the axis; routed the first way that
routes, as `draw` does, the sides changed in 7 pictures on each PDK, and
the split nets' columns in 13 and 12.
*Rejected:* the middle of both's terminals for the column's distance from
the axis too, as twins have it (it moved columns in 50 and 55 of the 600
pictures, and outwards: the outermost columns 6.4 and 5.8 µm further out,
added over them); each one's own terminals off the axis (as good on random
pictures, but which of the two decides then depends on their names
wherever their terminals disagree; with both's, only where those off the
axis are as many on each side).

**A column whose image has none keeps to the side of both's terminals.** A
net whose image has no column (the image is in one place, and the net in
more, or a port) is placed by its own terminals, but kept on the side of
both's terminals off the axis where those are all on one side, and at
least `routing.axis` from it, as mirror images' columns are. Placed by its own terminals alone, it
went across the axis where a column was in the way or a centred row's gate
pulled it there, and its track then reached past its image's, so the two
couldn't share an index. Random pictures found it. It changes no block's
layout or picture of the layout tests; of the 600 random pictures above,
routed the first way that routes, it changes 35 (GF180MCU) and 17
(SKY130), with 14 and 9 fewer tracks, and the outermost columns 4.6 and
3.8 µm further out, added over them; in their first 16 ways, 46 and 29
fewer of the 199 and 271 pairs of mirror images' tracks are on two
indices.
*Rejected:* keeping it on its side, but not as far from the axis as mirror
images' columns (5 and 2 more tracks, and on GF180MCU 3 more pairs of
mirror images' tracks on two indices).

**Mirror images whose tracks would overlap are ordered as two tracks.** A
channel's mirror images share a track index unless their tracks overlap
(as when an unmirrored terminal on the axis is one's), and then each is
ordered as any other track is. `assign_tracks` used to keep such a pair
as one until it was next to be put on an index of its own, so a pair
whose two tracks had to be one below and one above a third was never
next, and the channel was an error though the three had an order: in 14
(GF180MCU) and 19 (SKY130) of the random pictures' 5000 ways, so that 2
and 4 of them were turned a costlier way. Splitting the pair before
ordering removes those errors and the special case; it changes the
indices in 34 and 32 pictures, with 17 and 15 fewer tracks in all than
splitting a pair only when the channel can't be ordered otherwise. An
error names only the tracks whose straps cross each other's (that would
have to be above themselves), not those that only have to be above them,
which it named too.
*Rejected:* splitting a pair only when no track is ready to be put on an
index (it changes only the pictures that were errors, but keeps the
special case, and gives the channels more tracks).

**A device's fingers and multipliers are fingers of one row.** A picture
splits fingers × multiplier fingers between a device's places, and the
fingers of a place share diffusion, as do neighbouring places on the same
net: a multiplier is a parallel device to LVS and to simulation alike, so
nothing requires it to have diffusion of its own.

**Taps are rows of the picture.** `tap vss` is a row of substrate taps for
the NMOS rows whose bulk is `vss`; `tap vdd` of well taps for the PMOS
rows. Rows check that every transistor row has a tap of its bulk within the
PDK's latch-up distance (in its well, for PMOS), and implants and wells
follow from the rows. Tap rows span the cell, so they also shield rows from
each other. A well is drawn over each run of rows in one, and joins their
bulks, so rows check that the rows in a well share a bulk net, as must the
rows outside wells, which share the substrate. *Rejected:* a tie ring per
device or row (glayout's; area, and the rings' wires were most of the
StrongARM's wiring); starting a new well where the bulk net changes (wells
on different nets need their space between them, as a row outside wells
gives them).

**A matrix of rows is checked with each PDK's signoff DRC and with LVS.**
`rows_check_test_<pdk>` lays out pictures of rows (finger counts, widths
and lengths from the minimum up, interdigitated and mirrored rows, taps on
every side, latches, cross-coupled quads whose gates and drains cross the
axis, current-mirror loads whose diode is on one side, alone, with
cascodes, with a second stage, driving a mirrored pair's gates crossed and
above a row of lost nets without a twin, the blocks' own pictures, the
StrongARM's as it was before its PMOS shared one row), via
stacks and a chain of blocks, and runs DRC and LVS on each;
writing it found eleven rules the first rows broke. Cases with symmetric
or mirrored pairs are also extracted and compared with their mirror images,
as blocks' symmetry tests do, unless a case says why its layout gives them
different parasitics on purpose (`asymmetric`, as for mirrored halves
drawn unalike): the first crossing of nets over the axis that passed
the StrongARM's test failed it in other pictures (see "Nets that cross the
axis"), a current-mirror load's picture failed it as the OTA did, and a
telescopic OTA's did on SKY130 until twins' tracks were mirror images too
(see "Two nets without an image"). On SKY130 it also checks the nitride
poly cut's spacing, which Magic's deck doesn't. Where
the PDKs' rules can't be expressed in `LayoutRules`, rows are conservative:
wells keep the spacing of wells on different nets (GF180MCU allows 0.6 µm
for one net, 1.4 µm otherwise), NMOS rows' substrate taps must not be
across a well (SKY130's latch-up rule measures around wells), and a well
tap row needs a PMOS row in its well (a well of taps alone is too narrow).

**Rows only draw core devices.** Thick-oxide devices need markers (GF180's
Dualgate, SKY130's hvi) and their own rules; they can be added to
`LayoutRules` when a block needs them.

**The rows engine is a package with a module per stage.**
`ic/ledare/layout/rows` lays rows out in stages that pass plain data on, in
two parts that meet at a plan (`plan`, the format, which every module may
import; see "The rows engine is split into a generator and a library"
below). The generator's stages are `picture` (a picture's lines) and
`generating` (the plan of a picture's rows: the ways to turn them, the
twins among the nets without an image, and its other choices, made with the
library's routing steps). The library's draw a plan: `mirroring` (devices'
and nets' images, and the segments of nets the router routes), `planning`
(the plan's rows bottom up, turned as it says, and the nets without an
image), `building` (each row's shapes in its own coordinates), `routing`
(where straps go, the columns' x and each channel's tracks, in the plan's
orders), `stacking` (the rows' y, implants and wells) and `wiring` (the
routing's shapes once the rows are placed); `drawing` runs them (`draw`).
It was one module of 1700 lines, grown by special cases whose conventions
were only implicit; now each module's docstring says what it relies on and
guarantees (coordinates, channels' numbering, what a segment's part means,
what the mirror map promises the router, what stacking assumes of a row's
shapes), so that a change to one stage needs only that module and what it
names. The boundaries follow the data, and each module imports only those
of earlier stages, the library's none of the generator's: the routing's
dimensions are a module of their own (`dimensions`, whose `Dimensions` are
named as `mos.Dimensions` are), as drawing a mirrored row needs how far its
straps keep from the axis; `wiring` is apart from `routing`, which has no y
and whose steps the generator runs for each of up to 256 ways of turning
the rows, while wiring draws once, after stacking; the channels' tracks
(`channels`) and the crossings of mirrored nets (`crossing`, the most
intricate geometry, with its own decision above) are modules of their own;
the nets without an image are found from the planned rows, in `planning`,
and the twins among them are the generator's choice, which leaves
`mirroring` needing only a plan's rows; whether a row is in a well is
`planning`'s, as its well check, the tap checks and stacking all need it;
the checks that the generator runs on a picture and `draw` on a plan before
routing (the bulks and taps, and the ports) are `validating`'s, beside that
of a channel's straps, and the check of the taps' distances once the rows
are placed, against the PDK's latch-up distance, is `taps`', beside the tap
rows that reach a row (`reaching`), which both use (none of these is
planning); and `__init__` holds only the documentation and the public API
(`generate`, `draw`, `parse`, `picture_rows`, `images`, `DrawnRows`,
`Line`, `Row`, `RowsPlan`, `RowsError`). Names used across modules have no
underscore; tests may use the modules. It is a Bazel package of its own,
`//ic/ledare/layout/rows`, so that it has its own targets and tests, and
its dependencies are explicit: it draws with the layout package's `cells`
(cells, geometry, the PDK's rules, primitives and `mos`'s rows of
transistors and taps), which don't depend on it, and `layout`, and the
tests that use the engine itself, depend on it. Each module's tests are
beside it, in `<module>_test`, with the fixtures they share (PDKs,
schematics, pictures, and the generator's steps for a given way of turning
the rows, with `draw`'s routing of their plan) in the test-only `testing`;
`rows_test` tests `generate` and `draw` end to end, as `Layout.rows` runs
them, and `golden_test` pins what they draw of `testing`'s pictures (see
"The rows engine's golden test" below). When it was split out of the
module, the package drew exactly what the module did: every block's layout,
and every picture that the layout tests draw (`rows_test`,
`rows_check_test`, `layout_test`, `hierarchy_test` and `check_test`), drawn
on both PDKs before and after, gave the same shapes, pins, descriptions and
errors, and the blocks the same GDS. Of those, the golden tests that came
later pin the blocks' layouts and the pictures in `testing`, not the
pictures that those tests draw inline.
*Rejected:* one module (to change one stage meant reading the rest to find
what it relied on); the package's modules in the layout package's `cells`
library, as `rows.py` was (what the engine needs would be hidden among what
the cells need, and its tests would be the layout package's); the tests of
every stage in one `rows_test`, as they were (a stage's tests would be
apart from its module, among a thousand lines of others'); flat
`rows_*.py` modules beside `layout.py` and `mos.py` (nothing would set the
engine's internals apart from the layout package's modules, or say what the
engine's public API is); a class per stage (the stages are functions of
plain data, and objects would add state to follow without hiding any);
running the stages in `__init__` (the functions it imports would be
attributes of the package, and one named as its module, such as
`dimensions`, would hide the module); routing and wiring in one module, as
they were in the old one (the plan that is retried and the drawing that
isn't would be mixed); the crossing's geometry with the mirror maps (it
needs the routing's dimensions and the channel's tracks, which the maps
don't); the tap checks in `planning` (it would need the PDK's rules and the
drawn rows for them alone).

**Golden hashes pin the blocks' layouts and the rows engine's pictures.**
So that a change meant to draw the same, such as splitting the rows engine
into a generator of plans and a library that draws them, or a port, can
show that it does, golden tests draw their entries (every block's layout,
with variants of its sizes, and pictures of rows: see the next two
decisions for what they pin, and what they don't) and put each in a
canonical form (`Drawing` in `golden.proto`: the cells, sorted by name,
each with its shapes sorted by layer, net and rectangle, its placements by
name and its pins, also those of a cell drawn elsewhere, by net, layer and
rectangle; what was drawn of each device; the bounding box; and
`describe()`). A textproto golden file beside the test has an entry per
line: the SHA-256 of the Drawing without its description, the numbers of
shapes, pins and cells, the bounding box in um and the SHA-256 of the
description; or the error of an entry that can't be drawn. The
description is hashed apart so that a change that rewords it, as the split
may, changes only the description's hashes, and the others still show
that nothing drawn changed; only an entry that `Layout.finish` fails would
show another error, as `finish` puts the description below what is wrong,
and none of the pinned errors is one of those. A cell's name is part of
its Drawing, as it is of the GDS, and placements name the cells they
place; a block's cells are named after the hash of their schematic's
circuit (`ota_7694ef19bb9d`, as `Layout`'s errors name them too), so a
change to a block's schematic, or to the circuit format, that draws the
same shapes changes every entry of the block and of the blocks that place
it, each as "the drawing differs, its facts don't", and its diff shows
the schematic's change beside them. Nothing in a Drawing depends on the
order in which it was drawn or on `PYTHONHASHSEED`, and nothing in it is a
float; but the description prints columns' positions in um with Python's
`%g`, which a port has to reproduce to match its hashes. What is hashed is
the bytes that Python's protobuf writes for the Drawing with
`deterministic=True`: each message's fields in the order of their numbers,
a scalar that is 0 or empty left out and a message field written whenever
it is set, even if empty. `golden.proto` says so where a port will read
it, as protobuf doesn't promise those bytes across languages: a port
writes them whatever its own protobuf library does. An error is pinned
word for word, as its type's name and its message, with the numbers that
some messages print with `%g` (such as how far the nearest tap row is): a
port has to give the same errors, and a change that rewords one shows it
as another error, both texts in the golden file's diff for its reviewer
to read. A failing test names each entry that changed and how (which
facts did, or that the drawing or only the description differs, or how
the error changed, on one line with its line breaks as `\n`, from where
the errors first differ if that is past the 160 characters shown), and
writes the golden file it would write into its outputs, with every error
in full; `--dump` writes each entry's Drawing with a shape, pin or
placement per line, so that a diff of two runs shows each one that
changed whole, with its layer and net. `layout:golden_test`,
`block_golden_test` and `golden_update_test` test the machinery itself,
so that a mistake in it doesn't first show when the golden files are
needed.
*Rejected:* hashing GDS bytes (they follow the order in which shapes were
added, which a refactor may change without changing the layout, and say
nothing of the fingers drawn or the plan); checking in GDS files (binary
diffs that say nothing, of megabytes); the drawings themselves as golden
files (hundreds of thousands of lines to review, where a hash with facts
says which layouts changed and `--dump` how); hashing only the shapes (a
change to the fingers drawn or to the plan's description would pass); one
hash of the drawing and its description (rewording the plan would change
the hash of every entry with rows, and the update would accept any shape
that the same change moved); pinning only an error's type (a picture that
fails for another reason, another net shorted or another rule broken,
would pass); hashing an error's message apart, as the description is (the
diff would show that an error changed, not what it says now; the
description is hashed as every entry with rows has one, of many lines,
where errors are few); showing only an error's first line
(`Layout.finish` puts only the cell's name there); leaving cells' names out
of the Drawing, so that a schematic's change that draws the same shapes
changes no hash (the placements would have to name their cells otherwise,
and the GDS, which has the names, would differ all the same); dumping a
Drawing as `text_format` prints it, a field per line (a diff shows the
number that changed, such as `y0: 3765`, without its shape's layer or
net).

**A block's golden test varies each `MosfetSize` one way at a time.** Each
block with a layout has a golden test, `<block>_layout_golden`, made by
`ledare_block` in its package, so that the StrongARM, whose library only
its package and scratch code can use, has one too: its layout on every PDK
of its parameters, with the cells of the blocks it places, and variants of
its sizes. A variant changes one `MosfetSize` field (in nested messages and
repeated fields too, not in maps) in one of six ways, each for what it
makes the rows engine do: one more finger as wide as the others, and twice
the multiplier, change how many fingers are drawn and, with their parity,
which way finger groups are flipped to share diffusion; twice the fingers,
each half as wide, does so at the same total width; twice the length
changes the gates' pitch; all four move columns and change the channels'
tracks; and fingers 3/2 and 2/3 as wide, rounded down to the 5 nm grid,
change the rows' heights, 2/3 giving some of the StrongARM's fingers
(`latch_n`'s and `reset`'s on GF180MCU, all but `input`'s on SKY130) and
the preamplifier's inputs an odd number of grid steps, which no block's own
sizes have. Of the blocks' 114 variants, 107 are drawn and 7 pin errors
(fingers that can't be split between a device's places, and the
preamplifier's wider inputs, past the latch-up distance from its tap); 23
of the 107 flip finger groups otherwise than the blocks' own parameters, 26
put the columns in another order, and 22 the channels' tracks. None turns
the rows another way: which way they turn follows the picture, which the
rows engine's own golden test varies. Blocks without `MosfetSize` fields
have no variants: the inverter, the buffer and the current mirror are
sized by `Length`s and numbers, and the CDAC, the RC lowpass and the
voltage divider draw resistors and capacitors. What other sizes of their
transistors would make the rows engine do, the other blocks' variants do;
their resistors and capacitors are pinned only as their own parameters
draw them.
*Rejected:* varying `Length` and number fields too (a width, a spacing, a
resistor's length and a ratio look alike to a test that doesn't know the
block, so a change could mean nothing to it); combinations of changes
(their number grows as a power of the changes', and each does what its
parts do); more steps of a change, such as two or three more fingers (they
do again what the first does, at an entry each); random sizes (an entry's
name wouldn't say what was changed, so a failing one wouldn't say what the
engine does otherwise); one golden test for all blocks (it would need every
block's library, past the known-failure gate).

**The rows engine's golden test pins `testing`'s pictures and random
ones.** `rows:golden_test` pins, on each PDK, the nine pictures of
`testing.py` (`INVERTER` to `STUCK`) with their ports and without; the 8
that can't be laid out, from `rows_test`'s tests of errors, now
`testing.faulty`; and 400 random pictures from fixed seeds: 300 of two to
four rows, the first 100 of them those that `routing_test` checks, and 100
of up to six rows between two tap rows. Of the 300, 43 (GF180MCU) and 40
(SKY130) route only turned another way than the cheapest, and of the 100,
23 and 18 do; about half have nets without an image, a quarter twins and
half nets routed on each side of the axis apart. That is 852 entries, 21 of
them errors. Since !56 it also pins `testing`'s quad with its inputs'
crossing placed in each of its seven channels, and both its pairs between
its rows in either order, on each PDK: 18 entries more (see "A pair crosses
the axis in the channel that its plan names"). Since proposals/matching.md's
step 6 it also pins six of the pictures (`INVERTER`, `PAIR`, `MIRROR`,
`QUAD`, `MIRROR_LOAD` and `TURNED`) with one and with two dummies at each
end of every row, and the dummies that the rows report with them, which
LVS, the names check and the fingers take, on each PDK: 24 entries more
(see "A row's dummies are a statement of its plan"). The shared fixtures
also include `LATCH_IN_A_ROW` from `rows_test` and `rows_check_test`,
`TAPS_BETWEEN` from `rows_check_test` (two fingers per transistor), and
`INVERTER_BELOW_TAP` from `layout_test`: twelve more entries, with and
without ports on each PDK. Their existing tests use the shared pictures,
so a change to these arrangements reaches the golden checks too. Adding
these representative cases first keeps the change local while covering
tap arrangements and crossings absent from the original corpus.
*Rejected:* copying their pictures into the golden test (the functional
tests could drift from what it pins); moving all layout fixtures at once
(a larger refactor than these gaps require).

The golden test doesn't pin the other pictures that the stages' tests draw
inline, such as `routing_test`'s `THREE_LOST` below another row;
nor all the cells that the layout package's tests draw with `Layout`:
the other cases of `layout/rows_check_test.py`, among them the corner cases
of nets without an image and of crossings, and the layouts of
`layout_test`, `hierarchy_test` and `check_test`. The shared pictures cover
the arrangements above, but not every size or surrounding shape those
tests draw, or `check_test`'s `_TRANSISTORS` with taps between several
transistor rows. Nor are the resistors, capacitors and via stacks
that `passives_test`, `passives_check_test`, `primitives_test` and
`hierarchy_test` draw outside the blocks pinned: resistors and capacitors
are pinned only as the CDAC, the RC lowpass and the voltage divider draw
them. All of these are guarded only by their own tests' assertions, and
those of `rows_check_test` and `passives_check_test` by DRC and LVS too; a
change meant to draw the same compares what they draw before and after, as
the split of the rows engine into a package did. Pinning them needs the
inline pictures moved into `testing`, and the layout package's cases
(blocks laid out with `Layout`, beside the code that checks them) moved
where a golden test can draw them; that is left to a change of its own (see
"Deferred"). An entry is known by its name, not by what it is drawn from: a
change to `testing`'s pictures, transistors or ports, or to the numbers
that Python's `random` gives for a seed (another Python version may give
others from all its methods but `random()`), changes entries just as a
change to the engine would, so such a change is made and its golden file
updated on its own, not with one to the engine.
*Rejected:* the blocks' hashes only (their layouts have no nets without an
image but the OTA's twins, none turned another way by its sizes, and none
that can't be routed however it is turned); random pictures only (NMOS rows
above a tap row or between two: no wells, nothing but rows); a hash of each
entry's picture, transistors and ports beside its other hashes (it would
tell a change of an entry's input from one of the engine, but such a
change is code, which its diff shows, and a port can't make the random
pictures without Python's `random`, so it gets its inputs from this test
all the same).

**One tool updates every golden file, finding the tests by their tag.**
After a change meant to draw something else, `bazel run
//ic/ledare/layout:golden_update` finds the tests under `//ic` tagged
`layout_golden` with `bazel query`, builds them at once, and runs each with
`bazel run <test> -- --update`, which writes its golden file into the
source tree through `BUILD_WORKSPACE_DIRECTORY`; the change is committed
with its golden files, so that its diff shows which layouts changed. A new
block's test, which `ledare_block` makes and tags, is found without a list
to edit. Running bazel inside `bazel run` works, as `bazel run` runs its
binary once the command is done and Bazel's lock is free, and only `bazel
run` gives a test the source tree to write into. Options after `--`, such
as `--local_resources=cpu=4`, go to the inner `bazel build` and `bazel
run`, and `$BAZEL` names the bazel to run, such as bazelisk. A golden file
that can't be parsed, such as one that a merge of two changes to what is
drawn left conflicts in, fails its test, which says so, and `--update`
writes it anew, as the merged golden file is what the merged code draws.
*Rejected:* a script outside Bazel (one more way of running things, which
would query and run the tests through Bazel all the same); a list of the
golden tests kept by hand (a new block's test would be missed until someone
noticed); updating from `bazel test`, or from one test of every file (a
test can't write into the source tree); a merge driver for golden files
(each clone would have to set it up, and what it merged would still have
to be checked against what the merged code draws).

**The rows' decisions are a plan, stored as a proto.** The rows engine
makes every decision beyond its rules in private: which way each row is
turned, which nets without an image are twins, which pair of crossing nets
crosses lower and which net of a pair rises, the order in which columns
are placed, and each channel's track order. Each time a block needed one
of them otherwise (twins for the OTA, the four-track crossing for the
StrongARM, one pin per crossing net for the preamplifier), it took a
change to the engine that every other block then had to keep passing. So
the decisions become data, a plan (`RowsPlan`, in `rows/plan.py`, stored
as `rows/plan.proto`), which the engine is to be split around: a
generator, today's heuristics, that makes a plan from a picture; a block's
layout generator, which may edit a generated plan or write its own; and a
library that draws any plan that validates, by rules that change only for
DRC, a new PDK or a bug. The format came first, in step 1a, before the
split, which is step 1b (see "The rows engine is split into a generator
and a library" below).
A plan states relations, not positions: each row of transistors, its
devices from left to right and which way it is turned (`sd`); the twins,
any two nets without an image; the crossings from the lowest up, each
with its rising net, its style and its pins; the segments whose columns
are placed, in placing order; and each channel's tracks from the bottom
up, cut into bands whose tracks don't share indices with other bands'.
Probes ran the engine over six layout generators (the OTA's, the
StrongARM's as it was before its PMOS shared one row, the
preamplifier's, the current mirror's and the inverter's, and a scratch
prototype of a SKY130 resistor-load preamplifier, which isn't in the
repository) at their parameters and at sweep-style changes of sizes, on
both PDKs where they lay out. The turning, the twins, the
crossings and the columns' placing order were the same at every size in
75 of the 76 size variants (the 76th, the prototype with a replica, has
`M6` and `M7` in its bottom row and is turned another way), and on both
PDKs in 38 of 38 comparisons, where the columns' order from left to right
changed with sizes in 29 of the 76, their x in column pitches in 38 and
the flips in 27; so fingers per place, flips, the columns' x and track
indices are the library's. Track orders hold less well, as they follow
the straps, which move with sizes: each channel's order, in bands, was the
same at every size in 66 of the 76 and on both PDKs in 36 of the 38, and
the base's orders, applied at the other sizes, were valid in 451 of 459
channels and drew what the engine draws in 449. An order that holds at
every size often exists where the engine's, chosen at one size, doesn't
(in the StrongARM's channel below `M9 | M10`, the engine puts `vdd`'s
track below `M1.d`'s, which two of the sizes forbid, and the other order
is valid at all 12 sizes on both PDKs), so a plan written by hand has to
choose its orders to hold. An order in bands, each track packed on the
lowest index above the bands below and above the earlier tracks it
overlaps or whose straps meet its own, gave the engine's tracks in all
10,562 channels probed; without bands, 65 of the 9,734 channels of
pictures broke the rule that tracks of different tiers never share an
index.
*Rejected:* a plan without a proto (a solver's plans are to be stored,
and a sweep's report should say what was drawn); a checked-in textproto
per block as the way blocks write plans (what varies with parameters
needs code, and block code can't read files); overrides that the engine
re-solves around, engine versions per block, and hints on `rows()` (each
means something only relative to the engine's other choices, which then
can't change); track orders without bands (they miss tiers), with literal
indices (they change with the extents at every size), or with a tier on
each track (numbers that suggest an order the straps can overrule);
columns by their order from left to right or their x in pitches, and
flips (they change with sizes).

**A plan numbers its rows and channels from the top.** A plan lists rows
and channels from the top, as a picture lists rows, and its messages name
a channel by that index and its rows (`channels[3] (below "M1 | M2")`).
The engine computes from the bottom, but converts to the plan's index
before reporting routing errors as `channels[N]: ...`, so an author can
use that index in a plan edit. The conversion changes only diagnostics;
the golden errors are updated while all drawing hashes stay the same.
*Rejected:* rows and channels numbered from the bottom, as the engine
numbers them (the plan's indices would match the engine's messages, but
not the order in which a picture and the plan's listing give the rows);
retaining bottom-based indices only in routing errors (an author following
the error would edit a different channel).

**A plan's Python types are frozen dataclasses beside its proto, kept in
step by tests.** The statements are frozen dataclasses (`Taps`,
`Transistors`, `Twins`, `Crossing`, `Channel` and `RowsPlan`, and `Port`
since !49) and a `NamedTuple`, `Seg`, with `Literal` choices, as
`cell.py`'s `Shape` and `Pin` are beside cell.proto, rather than the
generated messages: the engine keys dicts and sets by segment, and a
plan is shared by the generator's result, an edited copy and what was
drawn, which needs values that hash and don't change, where messages are
mutable and unhashable; `Taps | Transistors` narrows with `isinstance`,
where both fields of a `oneof` read, with defaults; a mirrored row is
`right` set, not a repeated field that happens not to be empty;
`Transistors(("M1",), ("M2",), sd="up")` is less than half as long as its
message; and where a statement was written, its `source`, stays out of
equality and out of the proto. The cost is two definitions to keep in
step: `to_proto` and `from_proto` convert all but sources without loss,
and `plan_test` checks that its plans set every field and enum value of
the proto and every field and `Literal` value of the Python types, and
survive the round trip, so that a field or value added to only one of them
fails. The round trip passes a change of meaning that `to_proto` and
`from_proto` make alike, such as a row's halves swapped in both, so
`plan_test` also pins each test plan's message as text, checked by hand
against plan.proto. Text names fields and enum values, and the binary form
names them by number, so `plan_test` pins every field's and value's number
too: swapping `SD_UP`'s and `SD_DOWN`'s would turn every row of every
binary plan the other way, and pass the rest. It pins what plan.proto
reserves too, none yet: a removed field's or value's name and number,
reserved so that protoc refuses a later field or value that takes them,
which would read old plans' values as its own. Removing one fails the
pinned numbers, with a message that says to reserve it. Choices that a
producer might make otherwise (`sd`, `style`, `pins`, and `reach` since
!49) are required keywords, and the proto's enums have invalid zero
values, so that a plan states each choice, and draws the same if a default
changes. For the same reason, `from_proto` refuses what it can't read
whole: an enum value that plan.py doesn't know, which a proto3 message
keeps as a number, as proto3 enums are open, and a field that plan.proto
doesn't have, which a binary message keeps as an unknown field (text
refuses it when parsed). A plan read without either would draw something
its writer didn't plan. This applies at every composition level: `Beside`,
its child wrappers, body regions and tap coverage records are checked as
well as each stack and its local choices. Binary mutation tests cover each
wrapper, including nested compositions. `to_proto` refuses a mirrored row
with an empty right side, which the message can't hold, and a choice outside
its `Literal`, which only code that ty doesn't check can make.
*Rejected:* the generated messages as the working types (above); defaults
for `sd`, `style` and `pins` (a plan written in code would leave the
choice to the default, which a later change could move); the round trip
as the only check of the stored form (above); a hex dump of one plan's
binary form as the check of the numbers (it covers only the fields that
plan sets, and a failure names no field); reading an unknown enum value
as unspecified, or dropping unknown fields, as proto3 readers do (the
plan would draw without a choice that it states).

**Plans are written in code with strings of labels, and blocks choose
with the plan's own enums.** Wherever an edit or a helper takes several
segments, a string is labels separated by spaces (`segs("inn out(L)")`),
a label being a net's name with its part in parentheses unless it is the
whole net, and a sequence is of `Seg`s: `with_columns` takes `str |
Sequence[Seg]`. A `Seg` is a tuple of two strings, so a `Sequence[Seg |
str]` would accept a bare `Seg("outn", "L")` and read it as the labels
`outn` and `L`; `Sequence[Seg]` doesn't. A channel's bands are in one
string, separated by "/": `tracks("tail out x / vdd")`, `with_tracks(2,
"tail out x / vdd")`. The schematics' net names have no "/" (letters and
digits, and `MP.d` for an unlabelled net), as labels rely on their having
no spaces or parentheses. With a band per argument, `tracks("tail", "out",
"x")` would type-check as three bands of one track each, which validates
wherever the split keeps images and twins together, and draws a taller
channel without a message. A label that names no segment is a
`PlanError`, from `segs`, `tracks`, `Seg.parse` and the edits that read
labels, and so is an empty band in a string of bands (`"a /"`), which is
surely a slip; a `Channel` with an empty band can still be made directly,
and validation decides about it. A block that offers one of the plan's
choices as a parameter, such as how its outputs cross, declares it with
the plan's enum (`ledare.RowsPlan.Crossing.Style`, from plan.proto), so
that a sweep names the choice as a stored plan does; `style_from_proto`,
`pins_from_proto` and `reach_from_proto` give the plan's choice for the
parameter's value, an int at run time, and refuse the unspecified value
and one that plan.py doesn't know. So a block neither hard-codes enum
numbers nor keeps a table of them.
*Rejected:* a band per argument of `tracks` (above); `Sequence[Seg | str]`
for several segments (above); a block's own enum of the plan's choices,
or ints read through a table in its code (another list of the choices to
keep in step with plan.proto, under other names in its sweeps).

**A statement's source is the line of code that made it, found on the
stack.** Each statement (a row, a pair of twins, a crossing, a channel, and
the plan itself) has a `source`: the file and line of the call that made it
("ota_layout.py:31"), from the first frame whose module isn't in the rows
package, so that a helper such as `tracks` names its caller's line. Finding
it costs about 0.9 µs of the 1.3 µs that making a row takes (Python 3.12).
The generator gives rows their picture lines (`generating.picture_rows`),
and `from_proto` gives no statement one. A source stays out of equality and
out of the proto. An edit puts its line on the statements it changes and on
the plan it returns, so that a problem of the plan as a whole (a channel
too few, a crossing missing) names where the plan was last edited. `source`
is keyword-only, declared once on a private base class (`_Statement`) whose
`__post_init__` sets it, so that an argument too many isn't taken for a
source: `Twins("a", "b", "c")` is a `TypeError`, not twins written at "c".
A `Seg` is a tuple, with no room for a field outside equality, so messages
name a column by its index and segment (`columns[4] t`).
*Rejected:* statements named only by their content, without a source
line (the line is cheap and says where to change the plan); `source` as
each statement's last positional field (an argument too many would be
taken for it); sources in the proto (a stored plan would change whenever
the code that made it moved, and the generator's rows have their
picture's lines whichever language made the plan).

**Edits check at once what they can without the schematic.** The edits
(`with_row`, `with_twins`, `crossing`, `crossings_from_bottom`,
`with_columns`, `with_tracks`) return a new plan with their line on what
they change and on the plan, and re-solve nothing. They fail at once,
naming their line and call, for what is wrong whatever the schematic:
what the plan doesn't have (a row or channel past the last, a tap row to
turn, a net that crosses nothing), a net in two crossings, which names no
one pair, a crossing named twice or left out of a new order, a segment
listed twice, and a pair of twins that isn't two names, pairs a net with
itself or shares a net with another pair; and they fail, as `segs` and
`tracks` do, for a label that names no segment and for an empty band in a
string of bands. Such a slip is found where it is made, and the error
names the call that made it; validation, when the plan is drawn, would
name the statement instead, and a column, which has no source, only by
its index. The rest needs the schematic, which the plan doesn't hold, and
is validation's, as is anything about a plan made directly: `segs`,
`tracks` and `Seg.parse` check only that their labels read, and the
statements' constructors check nothing, so `tracks("a a")` and
`Seg("a b")` are left to validation, as they are in a stored plan. A
statement changed with `dataclasses.replace` rather than an edit is
checked only by validation, and keeps the source of the one it was made
from.
*Rejected:* leaving to validation what an edit can check without the
schematic (above); checking duplicates in `segs` and `tracks` too (`segs`
doesn't know what its segments are for, and a plan made directly is
validated whole, as a stored one is).

**`describe` lists a plan as the code that makes it.** `describe` gives
the plan as code, a statement per line, and `plan_test` evaluates each
test plan's listing back to the plan, so that a plan written by hand can
start from a generated one's. Where a label can't name a segment
(`Seg("a b")`) or a band is empty, the listing has the `Seg(...)` or
`Channel(...)` that makes it, and the rows' names in its comments are
string literals, so that this holds whatever the names. It isn't the
description that `Layout.describe()` shows: that lists the rows as drawn,
each channel's tracks index by index, and stays as it is while the golden
hashes pin it. Here and in the rows package, a plan is a `RowsPlan`, what
`Layout.describe()` shows is the rows' description, and the rows that the
stage `planning` gives (`planning.plan`) are planned rows, not a plan.
layout.md, writing_a_block.md, layout.py and golden.proto called the
description the rows' plan while it was the only plan there was, and call
it the rows' description since step 1c made plans usable by blocks, whose
authors meet both. The note on writing a layout in CLAUDE.md (a link to
AGENTS.md) still calls it the plan: it is the coding agents' instructions,
which are the user's to change, not those of the agents that wrote 1c,
and the change, "plan" to "description", is left to the user.
*Rejected:* `describe` as a listing for messages only (an emitter costs
one test, and a plan written by hand can start from it); another name for
the format, so that the description could keep "plan" (the proto's
message is `RowsPlan`, and the design's three producers each make a
plan); renaming the description in those docs before 1c (until then,
their readers met only the description: `Layout.rows` returned
`DrawnRows` from 1b, and its `plan` was left out of those docs).

**Validation's problems are plain data, which `PlanError` renders.** The
validator (`validating.validate`, from step 1c) returns `Problem`s, a
statement's path, what is wrong and
what would be valid, plain data that a validator in another language could
return too. `PlanError.invalid` renders each on a line, as "{source}:
{statement}: {wrong}; {valid}", without the source if the statement has
none and without "; {valid}" if `valid` is empty, then an empty line, a
line `Plan:` and the plan's listing. A path names a statement (`rows[2]`,
or "" for the plan); one that names none, such as a path into a statement
(`rows[2].sd`), is printed as it is, without a source, so a problem of part
of a statement has the statement's path and says in `wrong` which part is
wrong. `RowsError` moved from `picture` to `plan`, so that the format,
whose `PlanError` is a `RowsError`, imports no other module of the
package: `picture` is to be the generator's input, which a stored plan
doesn't depend on.
*Rejected:* validators that format their own messages (each, in whatever
language, would need the statements' sources and the plan's listing);
keeping `RowsError` in `picture`, with `plan` importing it (the format
would import the generator's input).

**The rows engine is split into a generator and a library, which meet at a
plan.** The generator (`rows/generating.py`, `generate`) makes a plan of a
picture by the engine's heuristics: of the ways to turn the transistor
rows, those that join nets in the fewest places first, the first of up to
256 whose channels' straps can all be ordered (`orientations`,
`first_way`); as twins, the lost nets that the rows map only to each other
(`twin_nets`); the crossings in the order of their names, the first name
rising, on four tracks with one pin each; the columns in the engine's
placing order, one of each pair of mirror images or twins listed; and each
channel's tracks in its order (`order_tracks`). The library draws a plan
(`drawing.draw`), by rules that make no choice of the plan's: `planning`
turns each row as its `sd` says, `routing.resolve` places the columns in
the plan's order and packs each channel's tracks in the plan's order
(`channels.pack_tracks`), the pins are the sides that the crossings pin
(`routing.pins`), and the crossings are the plan's, in its order
(`crossing.twists`). `Layout.rows(picture)` is `draw(generate(picture))`
and returns what it drew (`DrawnRows`, which layout.py re-exports): the
bounding box it returned before, the columns' x, the tracks' y by the
plan's channels, the plan and the description, so that a block can draw
beside the rows from where they are rather than by reading pins back out of
the cell. Until step 1c a block could read a plan but neither name its
type nor draw one, and layout.md left out `DrawnRows.plan`; `DrawnRows`
had its `plan` from 1b all the same, so that the type that `Layout.rows`
returns didn't change in 1c, and so that the tests check what was drawn
against the plan it was drawn from. The generator runs the library's steps on the picture's rows
(`routing.segments`, `place_columns`, `channel_extents`), which carry their
lines as sources (`picture_rows`), so it decides from the geometry that is
drawn and raises a picture's errors itself, in their order and with their
text: those checks of a plan's rules are in `validating.py` (the bulks
and taps, the ports, and whether a channel's straps can be ordered at all,
which still names the channel by the engine's numbering from the bottom),
and `draw` ran the first two before it routed, with a picture's text,
until step 1c validated every plan there instead (see "A plan is
validated before anything is drawn" below). Only the taps'
distances, which need the rows stacked, are `draw`'s alone
(`taps.check_distances`), and its error starts with the row's source, a
picture's `line 4`, as before. The stages take plain data, so that one
could be ported without calling back: a segment's mirror image is a mapping
(`mirroring.mates`, which pairs twins too), the segments that are their own
images a set, and `wiring.wires` takes the nets split at the axis instead
of a bound method. `channels.Channel`, the tracks on their indices, is now
`PackedChannel`, so that the package has one `Channel`, the plan's.

A channel's order is its tracks by the index that the engine's ranks and
rounds gave them, then from the left, cut into bands where the rank changes
from one index to the next (the tracks on one index are of one rank). The
library puts each listed track on the lowest index above the bands below,
above the tracks listed before it that it overlaps or whose straps from
below meet its straps from above, and a mirror image or twin in its mate's
band, which its track doesn't overlap, on its mate's index. That gives
every track the index that the engine gave it, by construction: a track the
engine put above its band's first index wasn't taken on the index below
because a track that the straps put below it was taken there, or one before
it, from the left, that it overlaps; either is listed before it, and
nothing listed before it on its own index overlaps it or must be below it.
`channels_test` checks it against a copy of the engine's `assign_tracks` on
600 random channels with random tiers on each PDK, and a probe on the
golden test's pictures compared the 6,664 channels that the generator
orders in every way it tries, 1,308 of them in more than one band and 533
whose straps can't be ordered (with the same error), and 10,000 random
channels: none differed. Every golden hash is unchanged, the rows engine's
852 entries and the blocks' with their size variants, descriptions and
errors included; and the layouts that the golden tests don't pin, drawn
before and after, are the same: the 114 calls of `Layout.rows` in
`layout_test`, `hierarchy_test`, `check_test` and `rows_check_test` (whose
37 cases on each PDK are the same finished cells too), and the 67 pictures
that `rows_test` and `drawing_test` draw.

A picture's rows are now built and routed twice, once at the end of the
generator's search and again by `draw`, which makes the rows engine about
1.5 times as slow. Of the rows golden test's pictures, all but its 16
faulty ones (836), the best of five runs each, a picture takes 4.6 ms
rather than 3.0 ms (`generate` 1.8 ms of it). In the layout generators of
the OTA, the StrongARM (as it was before its PMOS shared one row) and the
preamplifier, `Layout.rows` takes 6.9 to 12.5 ms at their parameters
rather than 4.4 to 8.4 ms, 2.6 to 4.8 ms more per layout, and as much in
their golden tests' size variants; the whole rows golden test takes about
1.3 s more.
*Rejected:* handing the routes of the generator's last way to `draw`, as
the proposal allowed if the cost mattered (a few milliseconds per layout,
against the seconds that its DRC, LVS and extraction take, don't; and it
would be a second way of drawing a picture, which only the golden gate
would check draws what `draw` draws); the plan's own numbering, from the
top, in the engine's channel messages (the golden tests pin them; a later
change may turn them, with its golden files); `pack_tracks` refusing an
order that the straps cross (the generator never makes one, and validation
refuses it, naming the plan's statement); keeping `images` on the
picture's lines for `Layout._check_pairs` beside one on a plan's rows (two
maps of one thing: the check takes the picture's rows, with their lines as
sources, as a plan's check takes its rows from step 1c); `draw` without the
checks of the taps and the ports until plans are validated (it would draw a
plan without a tap or with a port off the rows, where the routing assumes
neither).

**Blocks draw plans: a picture's, edited, or their own.** From step 1c,
`Layout.plan_rows(picture)` gives the generator's plan of a picture for
the block's schematic and PDK, once it has checked the picture's mirrored
pairs as `rows` does, and draws nothing; `Layout.rows` takes a picture or
a plan, and draws one set of rows per cell. A plan's ports are those on
its rows' transistors and taps, as a picture's are. Block code may import
only `ic.ledare.layout.layout` of the layout packages, so it re-exports
what a block needs to write or read a plan: `RowsPlan`, `Taps`,
`Transistors`, `Twins`, `Crossing`, `Channel`, `Seg`, `segs`, `tracks`,
`PlanError` (which an edit raises at once), `style_from_proto` and
`pins_from_proto`, and also the choices' types (`Sd`, `Style`, `Pins`), a
segment's side (`Part`) and `Row`, so that a block's helpers can name what
they take and return; since !49, `Port`, `Reach` and `reach_from_proto`
too. A plan's mirrored pairs are checked as a picture's are
(`_check_pairs`, on its rows), but once it is drawn, as drawing
validates it first, so that the check reads the images only of rows that
validation has passed (as many devices on each side of the axis, each
mirrored to one), and before anything is added to the cell, so that a plan
refused leaves the cell as it was. Each of its problems starts with the
row's source and statement where a picture's starts with its line, and
says "the plan mirrors" where a picture's says "the picture mirrors". A
plan whose pairs are wrong costs a drawing before that is found, and a row
of it too far from its tap is reported before its pairs. layout.md's
section on plans states the library's rules as the contract that every
plan relies on, with an edited plan (the preamplifier's crossings the
other way up) and one written in full (the inverter's).
*Rejected:* checking a plan's pairs before validating it (`images` would
have to refuse what validation refuses, with other words, in another
order); blocks importing `ic.ledare.layout.rows` (they would reach the
generator's and the library's stages, which aren't theirs to call); only
the names that the design listed for blocks (a helper that returns a row
or a choice couldn't name its type). (A block's items have taken the
picture's place since; see the next entry.)

**Blocks write their rows in Python, as items that state a partial plan,
which the generator completes.** A block gives `Layout.rows` its rows
from the top down as items: a row string, `"M5 M6 | M6 M5"`, is a row of
transistors, device names from left to right and `|` the axis;
`tap("vdd")` is a row of taps; and `row("M5 M6 | M6 M5", sd="down")` is a
row of transistors with options, here its turning. The user's reason:
nesting, names and options are plain Python, so that anyone who knows
Python, every engineer and every agent, reads them without docs; only the
row string has a syntax of its own, the device names and the axis.
Groups, rows side by side and what attaches to them (the groups
proposal, !46, whose first step this is) become Python calls and
keywords, `group("pair", ring="vss", rows=(...))`, rather than more
syntax; a technique's name is a Python function that returns rows. The
items are a partial plan: the plan's own statements, `Taps` and
`Transistors`, with a row's turning open (`Transistors.sd` None) where a
row string leaves it, and the twins, the crossings, the columns' order
and the channels' tracks open. `generating.complete` completes it,
keeping what it states: the search tries only the ways of turning the
open rows, which are the ways of turning every row, in their order, less
those that turn a stated row otherwise, so that stating the generator's
own turning changes nothing (`generating_test` checks it on the tests'
pictures and 100 random ones on each PDK), and the 12 rows that it can
turn count the open ones; the rest is decided for those turnings as
before. `Layout.plan_rows(*items)` returns the completed plan,
`Layout.rows(*items)` draws it, and `Layout.rows(plan)` draws a complete
plan alone (its overloads say so to the type checker, and at run time a
plan among items is an error after the call's line); validation refuses
a plan with a turning open, naming the row and its line, and `to_proto`
refuses to store one, as a stored plan is complete. So a block that
wants a row turned otherwise states it and gets the columns and the
tracks decided for it, which `with_row` on a completed plan leaves stale
(proposals/rows_scaffolding.md's "Completing a partial plan"; the preamplifier's
tail row turned up, as layout.md writes it, completes and draws on
GF180MCU, which `preamp_layout_test` checks). A turning stays optional,
as the reason that the picture had for leaving it out holds for most
rows: it is one more thing to write, which only the routing needs.
CLAUDE.md (a link to AGENTS.md) still says that transistors are drawn
"from a picture of rows (`Layout.rows`)" and to "fix the picture": it is
the coding agents' instructions, which are the user's to change, as the
1c entry left its note on the description; "from rows written in Python
(`Layout.rows`)" and "fix the rows or the code that drew the shape"
would say it.

A picture is a partial plan whose turnings are all open: `generate`
completes a picture's rows, for the tests, whose corpora (the rows golden
test's pictures, the stages' inline ones, the layout package's tests')
stay pictures, read by `rows/testing.py`, which blocks can't import. Each
block's picture moved to items row for row, and so did the known-failure
test's block. Every golden hash is unchanged. A scratch probe recorded
every drawing and error that `drawing.draw` made in the layout package's
tests and the golden tests on `main` and on this change, sources taken
out: each of the 4,039 that `main` made (3,099 drawings and 940 errors,
in 24 tests) came out the same with the change, before its messages were
reworded (below), and only the new tests made more.

Messages name rows as blocks write them, as no block can write a picture
any more: a tap row as `tap("vss")` (``the nearest `tap("vss")` row``,
``no `tap("vdd")` row reaches``, `tap("vdd") is a well's tap`, and in a
channel's name in validation's messages and `describe`'s comments,
`channels[1] (below tap("vdd"))`), and a device's places as "in the
rows" where they were "in the picture"; a pair check says "the rows
mirror" where it said "the picture mirrors". That moves 38 golden error
entries and no drawn one: 28 blocks' entries that a device's fingers
can't be split evenly between its places; nine of the rows golden
test's, whose pictures still write `tap vss`; and the preamplifier's
`input width*3/2`, which also named the picture's line (`line 4: the
nearest tap vss row is 21.11 um away`) and names `preamp_layout.py:28`
now, so lines added above a row string in a block's file can move that
block's golden errors. Printing statements as items write them, the rest
of the groups proposal's step 1, was left to a change of its own, as it
moves plan_test's listings and about 40 of validating_test's expected
messages, and the pins change (!49) changes plan.py too. That change is
built now (see "Statements list as the items that make them" below).

A row string has no call of its own to take a line from. Its source is
its line in the call that holds it: the call's position, which Python
3.12 keeps for every instruction (PEP 657) unless it runs with `-X
no_debug_ranges` or `PYTHONNODEBUGRANGES`, finds the call in its file's
syntax tree, read through `linecache` as a traceback reads lines and
parsed once per file's text, and the string's argument there gives the
line. The file is read, and the call found, at every call of
`Layout.rows` and `plan_rows` with items, not only when a message names
a row, as a statement's source is a plain string, which every stage
formats into its messages and which the plan's statements carry. It is
the framework that reads the file, as a traceback would, not block
code, which still does no I/O (its purity test checks the block's own
code); and what it reads is the block's own source, which the block's
targets carry. The call is found by where it ends, as Python moves a
method call's start to the method's name when that is on a later line
(`plan_test` checks a call written so). A string in a tuple or list
written out after `*` has its own line too; of the others, those before
the first `*` of anything else are counted from the front and those
after the last from the end. A string that a helper returns behind such
a `*`, one written between two of them, one in code without a file, and
any where the file can't be read, no longer holds the call as it ran (a
string that differs, or more items than the call's arguments show, as
from a `functools.partial`) or Python keeps no positions, is named by
the call's line and its place among the items, counted from 0
(`ota_layout.py:24, item 3`, the fourth). So a golden error that names
a row string's line depends on the block's file being readable and on
the positions: without them, the preamplifier's would name
`preamp_layout.py:25, item 2`. Bazel runs the tests with both. The
bytecode alone wouldn't give the line, as Python folds a tuple of
strings into one constant at one line. A string that isn't a row fails
at once, after its line: a second `|`, sides of different lengths, no
names, several lines (a picture given whole), `tap ...` or `#`. So does
a turning given to `row(..., sd=...)` that is none of "up", "down" and
None, which the generator would otherwise take for down. `row(...)`
raises a `PlanError`; within `Layout.rows` and `plan_rows`, it is a
`LayoutError` that names the block, as is every error of the rows
there.
*Rejected:* the picture text (a string with a syntax of its own: in a
line, nothing shows which words are keywords and which are names, or
which belong together, as the groups proposal's first version's
`group pair_well: ring tail, cross_coupled_quad M1 M2` showed; every
technique would add a keyword and a rule, a language for every engineer
and agent to learn, with a parser to keep and to port, and no editor or
type checker that knows it); S-expressions (`(group pair (ring vss)
(rows (tap tail) "M1 M2 | M1 M2"))`: nesting without Python's keywords,
so names and options are told apart by position; still a language to
learn and a parser to keep and port, and its errors are the parser's,
not Python's with their lines); a builder object (`b.tap("vdd")`,
`b.row("M3 | M4")`, `with b.group("pair", ring="vss"):`: rows as calls
on an object that keeps state, rather than values, so a helper can't
return rows for a block to put among its own, nesting is a `with`
block's indentation rather than data that a function can take and
return, and a mistake in the order of calls shows only when the builder
is finished); the picture beside the items for blocks (two ways to write
the same rows, to learn and to keep, and two kinds of message for one
mistake); a call for every row, never a bare string (the commonest item
would cost a call each, and a bare string's line is found anyway); a
row's options in its string (`"M1 M2 | M1 M2 sd=up"`: the picture's
keywords again); partial rows as types of their own (two sets of row
types to keep in step; an open `sd` costs one `None`, which validation
refuses in a plan to draw); a bare string's line from the bytecode
(above); reading the block's file only when a message names a row
string, as the groups proposal had it (a statement's source would have
to become a value that is formatted late, in every statement and every
message of the rows); keeping the picture's words in messages where
golden files pin them (`tap vss`, "in the picture": a block's author
would meet two forms of one row, one of which `rows_of` refuses, and the
golden files pin errors to show such changes, not to prevent them).

**The coupling proposal passes plan constraints separately from row
items.** In [proposals/coupling.md](proposals/coupling.md), shields and
spacing are proposed through a keyword-only `constraints=` sequence on
`Layout.rows` and `Layout.plan_rows`. Rows, taps and crossing places stay
positional items: their order says where something is drawn, whereas
shielding and spacing constrain named nets across the whole plan. The
keyword keeps that difference visible in Python, as the proposed proto
already does with separate `shields` and `spacings` fields beside
`rows`. Completion uses the constraints before deciding routing; edits
to a completed plan still leave its other decisions alone. This changes
the proposal only; the API additions remain unbuilt.
*Rejected:* shields and spacing among positional items (their position
would have no meaning in a sequence whose other positions name rows or
channels); adding them only after completion (the routing would already
have been decided without them).

**Statements list as the items that make them, with constructors for what
the items can't hold.** This finishes the groups proposal's step 1
("1, rest"): a tap row's `repr` is `tap("vdd")`, a transistor row's
`row("M3 | M4", sd="up")`, and an open turning's `row("M3 | M4")`.
`RowsPlan.describe` lists those forms, and messages that name a statement
use them too, so that an author sees the form that a block writes. A
listing still evaluates back to its plan, partial and invalid plans
included. A row lists as `row(...)` only when the row parser gives back
its two sides exactly and its turning is one the item accepts; otherwise
it lists as `Transistors(...)`. So empty rows, unequal sides, names with
spaces or syntax in them, and invalid turnings can be shown without
changing or refusing them. A crossing's place likewise falls back to
`CrossingPlace(...)` when its style or pins are choices that
`crossing(...)` refuses. Sources stay out of listings and equality, as
before. `plan_test` evaluates statements and whole plans across open,
stated and invalid turnings, names that the row syntax can't hold, and
crossing places with invalid choices; the expected diagnostics change
with them. No proto or drawing changes: `Layout.describe()` is the rows'
description, whose golden hashes stay as they were.
*Rejected:* constructors for every row (messages would show another form
than the one blocks write); a bare string for an open turning (evaluating
it gives a string, not a `Transistors`); compact row text without parsing
it back (a name with a space becomes two devices, and a name of `|`
becomes an axis); a second grammar to decide what can be listed (it could
disagree with the item's parser); refusing invalid statements while
listing them (the listing is part of the error that must show them).

**A pair crosses the axis in the channel that its plan names.** Every pair
of nets that cross the axis crossed in the channel above the top row
("Symmetric rows mirror nets, and nets that cross the axis cross above the
rows"), which suits nets in the upper rows, as the preamplifier's outputs
are, and costs nets in the lower rows a column on each side up past every
row above them. It is one of the reasons that the StrongARM and the double
tail gave for drawing plain pairs rather than the cross-coupled quads that
their designers wanted (!33/3, !36/1); the sweep below measures how much
of the quads' cost it was. Letting a plan name the channel is the groups
proposal's step 2 (!46), which !56 builds. So a plan states each
crossing's channel, `Crossing(..., channel=k)`, numbered from the top as a
plan numbers channels (plan.proto's `uint32 channel = 5`), and a block's
items place it: `crossing("inp")` between two rows is a `CrossingPlace`, a
partial plan's row (`PartialRow`) but no row, which `generating.complete`
makes the plan's `Crossing` of the pair that `inp` is in, in the channel
where the item stands (after k rows, channel k), with the rising net,
style and pins that the item gives, or the generator's; a completed plan's
crossing moves with `plan.crossing(net, channel=k)`. The channel defaults
to 0, where every crossing was, which the library's contract fixes, so
that a plan that names no channel draws what it drew, and one whose
crossings are all in channel 0 is stored in the bytes it was, as proto3
leaves a zero out: every golden hash held, the blocks' and the rows
engine's. A plan lists its crossings from the lowest up across channels,
as a channel's crossings stand one above the other in the plan's order: a
crossing in a lower channel (a higher number) before any in a higher one.
Validation refuses a channel that the plan doesn't have and crossings out
of that order (stage 2). The edit `crossing(net, channel=)` keeps the
order by sorting the crossings by channel, each keeping its place among
those of its channel, as it names one crossing and not its place among the
others; `crossings_from_bottom`, which names every crossing's place,
refuses at once, with its line, an order that names a crossing before one
of a lower channel, as that is wrong whatever the schematic ("Edits check
at once what they can without the schematic"), rather than sort it into an
order other than the one it names. Of two places in one channel the higher
one's pair crosses above; the generator puts the pairs that no item places
in channel 0, in the order of their names, below any that an item puts
there, and refuses, after the place's line and before it tries any
turning, a place whose net crosses nothing, a second place for one pair
and a rising net outside the pair. A place in channel 0 is an item written
above the top row, and the items read from the top down, so it stands
above what the generator adds to that channel; and the pairs that no item
places keep the tracks next to the top row that they have without it, so
placing one pair in channel 0 moves no other pair's crossing up. A place
left among a plan's rows, which only code that ty doesn't check can leave
there, is the rows stage's one problem, as every other rule would count it
as a row, and `to_proto` refuses it.

The library's rule: each pair on four tracks of its own above its
channel's other tracks, as above the rows, with each side's column
joining it there (`routing.crossed`), so that a pair that crosses next to
its nets has columns as long as its places need. In a channel between two
rows, the straps of the row above, and those of the row below to the rail
of a tap row above, pass the crossing on `m1`, under its `m2`, to their
tracks or rails below it. Away from the axis a strap passes one net on
both middle tracks and its image passes the other at the same heights,
which are mirror images; within the steps, about half a micron either
side of the axis, a strap passes the rising net on the second track and
the falling one on the third, as its image does, which agree only to
first order. `rows_check_test`'s new cases, the quad's inputs crossing
between its rows (by an item, and with its outputs between the quad and
its loads, by an edit), both its pairs there, and its inputs below its
tail, whose straps to the ground's rail pass the crossing at the axis,
pass DRC, LVS and the symmetry test on both PDKs, their mirror images'
parasitics within 0.37 of the tolerance on SKY130 and 0.61 on GF180MCU.
The 0.61 is the coupling of the loads' gates, whose column is on the
axis, to the outputs crossing above the rows, as the StrongARM's clock's
to its outputs (its finding 10), not a strap; the parasitics that the
passing straps touch differ by at most 0.22 on SKY130 and 0.38 on
GF180MCU, both the inputs' coupling to the tail's net in the case whose
inputs cross below the tail (0.10 and 0.17 where they cross between the
quad's rows).

`finish` checks from the drawn cell that each pair crosses where its plan
says (`techniques.misplaced`, the first check of
`ic/ledare/layout/techniques.py`, to which the groups proposal's later
steps add theirs): the cell's bands of diffusion and taps, one per row of
the plan, bound each channel, and each net of a pair has `m2` across the
axis, x = 0, between the bands that bound its crossing's channel. It reads
the cell's shapes, not the routing's data, so that it holds whoever chose
the channel, and takes milliseconds, so it runs on every cell with rows.
`plans_test` draws its random plans with crossings in random channels
(half of them above the rows), and it finds nothing; `techniques_test`
finds a crossing drawn above the rows against a plan that puts it between
a quad's rows, and a pair without its `m2` across the axis. Such plans
may also put a row out of its tap's reach, as a crossing's four tracks
between a row and its tap move them apart, which the taps' distance check
reports once the rows are stacked. `rows:golden_test` pins what the
library draws for crossings outside channel 0, which no picture can
place: `testing`'s quad with its inputs' crossing placed in each of its
seven channels, and both its pairs between its rows in either order, on
each PDK, so that a change to where a crossing's tracks or its sides'
columns are drawn shows in the hashes, where the checks above find only a
crossing in the wrong channel. The blocks' golden tests draw their
parameter files, which state the plain pairs (`input_pair: PLAIN`), so
the blocks' quads are pinned only by their layout tests, which check
their crossings' channels.

The StrongARM and the double tail offer their input pairs as
cross-coupled quads (`input_pair: CROSS_COUPLED_QUAD`), crossing above
the rows, between the quad's rows or below them (`quad_crossings`), each
block naming the places in its own terms and turning them into items.
A sweep after layout compared them with the plain pairs (their READMEs,
"The quad, crossing next to it"). On GF180MCU the double tail's quad,
crossing next to it rather than above the latch, decides in 698 rather
than 730 ps, as `fn`'s, `fp`'s and the inputs' columns no longer run up
through the latch stage, and kicks back 308 rather than 347 µV; but its
kickback follows which columns the inputs' columns and pins end up
beside, not how near the quad they cross, as scratch layouts crossing
elsewhere next to the quad kicked back 298 to 359 µV. The plain pair
decides in 628 ps and kicks back 181 µV in 0.46 of the area,
as the quad's rows, its twelve crossing tracks wherever they are, `fn`
and `fp` side by side on all four of theirs and the inputs' pins beside
the outputs' columns cost more than its crossings' place saves. On
SKY130 the quad fails the spec at the slow corners at 0.9 of the supply
wherever its pairs cross: its `fn` and `fp`, 13 to 15 fF of wiring
rather than 5.4 fF, aren't precharged within the reset phase, and
decisions there are wrong. Between the quad's rows, the crossings move
its rows 8.23 µm apart on GF180MCU (6.71 µm on SKY130), past the 5 µm
that the matching test's compactness allows a precise pair; below the
quad they keep it compact, as fast. The StrongARM's quad (on SKY130: its
pair's six multipliers on GF180MCU can't be split between four places)
decides in 405 ps crossing next to it, within its 500 ps limit at every
condition, where above the rows it takes 588 ps, too slow at one of its
20 conditions, as the inputs' and internal nodes' columns no longer run
up beside the outputs (4.2 rather than 6.6 fF of wiring on each); the
plain pair takes 386 ps in half the area. No block adopts the
quad: what it buys, offset under process gradients, no model had, and
the assumed-gradient measure (proposals/gradient.md, built in parallel)
was to measure it; the choice is to be made with both sides measured, so
the parameter files left the options unset. That measure has since
been built, the comparators' specs measure their gradients with it, and
their parameter files state the plain pairs ("The comparators keep their
plain input pairs", below).
*Rejected:* a validation rule refusing straps that pass a crossing near
the axis, as the groups proposal had it (what the straps touch differs by
at most 0.22 of the tolerance on SKY130 and 0.38 on GF180MCU, and it would
refuse a crossing between a quad's rows wherever a terminal of the row
above is near the axis, as the innermost gates are; the symmetry test
decides, as it does for a column on the axis); a place in channel 0
crossing below the generator's crossings there (an item written above the
rows would cross nearer them than pairs that no item places, and move
those up by its four tracks); a check that nothing else of a pair crosses
the axis outside its channel (a split net's side whose terminal is on the
axis, in a row that isn't mirrored, has a track across it, as
`plans_test`'s random pictures draw); the generator choosing the channel
(above the rows stays its choice: which channel is better is the spec's to
say after layout, as the comparators show, and a search over channels
belongs to a solver that measures); a block parameter holding a channel's
number (its meaning changes with the rows above it; a block names its
places, as `BELOW_QUAD`); a crossing's place stored in the plan (a channel
is a relation that a number states, which validation checks; a place among
rows is a partial plan's, as an open turning is); the crossings by channel
in a map rather than one list (a channel's crossings stand in the plan's
order, which a map would have to state again).

**The comparators keep their plain input pairs, which their parameter
files state.** The StrongARM and the double tail offer their input pairs
as cross-coupled quads, crossing above the rows, between the quad's rows
or below them (above), and their specs now measure what a quad buys, the
offset per unit of a gradient across the die ("A clocked comparator's
offset under a gradient is found from where its regeneration starts,
with cycles centred on it").
A sweep of each over `input_pair` and `quad_crossings`, through layout
and the spec after it, weighed the two sides (their READMEs' "Plain pair
or quad"; after layout, worst over each test's conditions):

| Block, PDK | Input pair | Area | Decision | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient |
|---|---|---|---|---|---|---|---|
| StrongARM, sky130A | Plain | 155 µm² | 386 ps | 643 µV | 0.403 pJ | 4.71 µm | 2.10 µV per %/mm |
| | Quad, next to it | 321 µm² | 405 ps | 459 to 463 µV | 0.434 pJ | 0.088 to 0.089 µm | 0.24 µV per %/mm |
| StrongARM, gf180mcuD | Plain, six multipliers | 257 µm² | 695 ps | 160 µV | 1.51 pJ | 6.34 µm | 10.0 µV per %/mm |
| | Quad, next to it, eight multipliers | 363 µm² | 717 to 722 ps | 153 to 157 µV | 1.81 pJ | 0.25 µm | 2.8 µV per %/mm |
| Double tail, gf180mcuD | Plain | 271 µm² | 628 ps | 181 µV | 2.95 pJ | 6.92 µm | 9.64 µV per %/mm |
| | Quad, next to it | 589 µm² | 697 to 698 ps | 304 to 308 µV | 3.35 pJ | 1.33 to 1.34 µm | 11.5 to 11.7 µV per %/mm |
| Double tail, sky130A | Plain | 223 µm² | 877 ps, over the limit at 6 of 60 conditions | 436 µV | 1.01 pJ | 4.00 µm | 1.02 µV per %/mm |
| | Quad, next to it | 560 µm² | over the limit or not made at 12; wrong at 1 | 644 to 649 µV | 1.28 pJ | 0.23 to 0.24 µm | 0.93 to 0.94 µV per %/mm |

(The StrongARM's kickback, which its spec doesn't measure, is a scratch
probe's, with its inputs on the DAC's top plates as the double tail's
bench drives them; its quad can't be drawn on gf180mcuD at the block's
six multipliers, which four places can't split, so the sweep drew it at
eight.) Everywhere the plain pair passes the gradient limits by 40 to 75
times, and the quad fails the area limit, a quarter more than the plain
pair's cell, at 1.4 to 2.5 times the plain pair's area; it decides 3 to
11 % later and takes 7 to 27 % more energy, and the double tail's on
sky130A fails its decisions, its precharge and its energy limit too, as
the plain pair fails only its decisions' time there. On sky130A the
StrongARM's quad kicks back less, 460 rather than 643 µV, as each
input's wiring couples to the other side's internal node too, which
neutralises part of its coupling to its own side's; the double tail's
kicks back 1.5 to 1.7 times as much on both PDKs, its inputs' pins
beside the outputs' columns. So the parameter files state `input_pair:
PLAIN` on both PDKs, and no quad wins anywhere. The choice
would turn only where a spec assumed a threshold gradient at which the
plain pair fails its limit (300 µm at a tenth of the 30 mV budget): about
640 mV/mm for the StrongARM on sky130A and 470 mV/mm on gf180mcuD, 750
and 430 mV/mm for the double tail, or more; and then only with the
quad's area allowed. No gradient of current factor below 300 %/mm turns
it, and on gf180mcuD none turns the double tail's, whose quad's figure is
the larger: it leaves the switches' and the latch's parts whole, which
the plain pair's partly cancels. That is as the netlist models a
current factor's gradient, by the fingers' multipliers, which scale
their charges with their currents, as a gradient of width or of the
oxide's capacitance would; a clocked comparator's offset depends on its
nodes' charges too, which a gradient of mobility alone would leave as
they are, so for one the latches' and the switches' parts could weigh
otherwise. *Rejected:* the quad crossing next to it, on either block and
PDK (above); leaving `input_pair` unset (the default is the plain pair,
but a reader of the parameter files couldn't tell that the choice was
made, and on what); a pair of eight multipliers on gf180mcuD, so that
the StrongARM's quad can be drawn (the plain pair at eight is over the
area limit already, 335 µm², and decides no faster than at six); raising
the area limits to the quads' cells (the limits are what the blocks
took, and what a quad buys at the gradients that the specs assume
doesn't pay for up to 2.5 times the area).

**Groups of rows come before own extent, for the keep-out.** The groups
proposal ordered its steps 3 (groups that share) and 4 (own extent)
before step 10 (keep-outs, a group whose columns are clear), as step
10's check takes the group's nets from the plans that a `Layout` drew,
which step 4 was to keep, and as its case of a ringed group needs rings,
which need own extent. But of step 4 the keep-out needs only those
plans, and its own case, a precise pair kept clear, is a group that
shares; while own extent's measure finds little in the merged blocks
(every well is on `vdd`, and all of the folded cascode's `tail`, the one
signal net with a well, is worth 0.28° of phase margin), the keep-out's
finds something in nearly every precise group: other nets' metal over
the gates of 15 of the blocks' 16 precise groups and PDKs (!55), and all
4 of the Miller OTA's (!58), which "the rows can't keep columns off
gates yet" was the commonest reason for in the blocks' `known_mismatches`.
So !69 builds step 3, of step 4 the plans that a `Layout` drew
(`Layout.plans`, which `finish` and a block's tests check the cell
against), and step 10 but for its ringed case. Step 10's check from the cell,
`techniques.uncleared`, joins those of `ic/ledare/layout/techniques.py`,
which step 2 began (!56). Own extent (spans, regions, taps, implants and
wells per extent, the own-well rule and the folded cascode's own well)
comes later, with step 5. *Rejected:* the
proposal's order (the keep-out would wait on a design that its own case
doesn't use, while its findings are in nearly every precise group);
step 10 with the ringed case built ahead of rings (step 9 is gated on a
measure of substrate coupling, which nothing has, and a ring needs own
extent); a keep-out without groups, on a row (below).

**A plan's rows may be groups, and the cell's rows are theirs in their
places.** A group (`Group`, written `group(name="pair", rows=(...))`) is
a statement among a plan's rows, which holds rows of its own, groups
among them, as the groups proposal designs it (plan.proto's `Group
group = 3` in `Row`'s `oneof`, with `name = 1`, `rows = 2`, `extent = 3`
and `columns = 5`; 4 and 6 are the design's ring and claim, which come
with their steps). Its extent is `"shared"`, the only one until own
extent: the rows around it and its own are drawn as if it weren't a
group. The cell's rows (`RowsPlan.cell_rows`, `plan.cell_of`) are the
plan's rows with each group's in their places, and every stage takes
them: the generator, validation, the library's stages, `Layout`'s ports
and pairs and the checks from the cell; so channels, crossings' channels
and `with_row` count the cell's rows, a plan whose rows are put in a
group keeps its channels, and a plan without groups is the same plan,
stored in the same bytes and drawn the same: every golden hash held, the
blocks' and the rows engine's. A group's rows are items, read as a
call's (`rows_of`): a row string's source is its line in the `rows=`
tuple, as among a call's arguments. `group` refuses at once a name that
isn't letters, digits and `_`, a choice that isn't one, and rows that
aren't a tuple, with `rows=("M1 | M2",)` suggested for a string, where a
tuple of one row's comma was forgotten; validation refuses those too,
and a name that another group has and a group without a row of
transistors. The edits `group_rows` (the cell's rows `first` to `last`,
neighbours in one list of the plan, in a new group) and `with_group`
change groups, and `group`, `row_of` and `row_name` read them. A problem
names a statement by its path into the plan (`rows[2].rows[1]`), adding
the cell's row where it differs (`(the cell's row 3)`); a group by its
name (`group(name="pair", ...)`); and a channel by the cell's rows and
the group it is in. `describe` lists a group over several lines, its
rows inside it, and its listing gives the plan back. `DrawnRows.groups`
has each group's region, its rows across the cell, and the rows'
description a line per group at its end, only for plans that have
groups. The shared-group oracle, which `plans_test` runs on `testing`'s
pictures and 40 random ones on each PDK: a run of rows, and a run of
those inside it, put in groups, draws the same shapes, pins, columns and
tracks, the description differing only by the groups' lines.
*Rejected:* groups as spans over flat rows (the groups proposal's
reasons: every composition shifts the spans, spans overlap in part, and
neither a listing nor the items could show a group's rows inside it);
paths numbered by the cell's rows only (a group's own statement has no
row of the cell, and the items nest); naming a row as "row 1 of group
pair" (a path reads back into the plan, and the cell's row is what
channels count); a group's description line among the rows' (the
oracle's description would then differ by more than the group's lines);
`group_rows` and `with_group` taking the extent and columns as required
keywords, as the plan's choices are (an edit, as `with_row`, changes
what it names, and `group_rows`' defaults are `group`'s).

**A group whose columns are clear keeps other nets' columns beside its
rows.** A group states `columns="clear"` (plan.proto's
`Group.Columns.CLEAR`; `columns_from_proto` for a block parameter): only
the columns of its own nets, its devices' terminals and bulks and its
tap rows' nets, cross its span, its rows in y and in x the extent of
their diffusion, dummies included. The library's rule 5
(`routing.keep_outs`, `place_columns`): a clear group's span is taken
for the columns of nets that aren't its own wherever their extents meet
its rows, whatever their pins' reach, so that each stands at the nearest
x beside it, in steps of a column pitch from where it would be, its
`m3` clear of the span; mirror images and twins at x and -x, both clear,
and a net that is its own image on the axis or, where the span takes
it, as a pair either side, as where another column takes it. The
generator places its columns so, and a block states the group in its
items, so that the channels are listed for the columns where they are:
an edit that makes a group of a completed plan clear moves columns, and
may give a twin a track from its column or take one, which validation
names in the channels (in `plans_test`, 7 of 284 plans of its pictures
and random ones so edited, where 61 had another net's column over the
group's span without it). The check from the cell, `techniques.uncleared`,
which `finish` runs on the plans that the layout drew: no `m3` of a net
that isn't the group's own crosses its span, the one that rule 5 keeps
clear, read from the shapes: in y the bands of the group's rows (of the
cell's diffusion and taps), and in x the extent of every `diff` shape in
those bands, its devices' channels, sources and drains and the dummies'.
It reads the cell, so it holds whoever drew it, and a block's own column
across a clear group, or over its end regions beside the gates, is
refused too. It checks what `clear` states; "no unrelated metal", the
matching test's rule at precise, is the intent beside it, and asks more, as it
counts the metal of every net that isn't the member's own terminals',
the other members' too: in a quad kept clear each input's column still
crosses the other device's gates (16.5 % of each member's gate area in
`matching_test`'s quad on sky130A, clear or not), where a plain pair
kept clear has none (the tail's gate's column, over 1.25 % of each
member's there, moves beside it). Nothing bounds a column's x but other
columns, as the rails span the cell, so the search always finds room
within its reach of 10000 pitches: none of today's plans lacks it.
Validation names a column that it doesn't, by the column that places it,
the group, its line and its span (`validating_test` narrows the reach to
show it), so that a later bound (own extent's rails) has its message.
`rows_check_test`'s cases pass DRC, LVS and the symmetry test on both
PDKs: a precise pair kept clear in a group inside one that shares, whose
loads' gates' column, which would be on the axis between its halves, the
library moves beside it; the quad kept clear; and the StrongARM's pair
kept clear, whose clock's column, on the axis over the tail, and
supply's pins stand beside it on gf180mcuD (on sky130A, at its earlier
sizes, they are beside it already). *Rejected:* a keep-out on a row
(proposals/matching.md's step 7, `Transistors(..., clear=)`):
one keep-out is enough, and a group is where the other techniques of a
matched group attach (a pattern, dummies around, a ring), as a quad of
two rows is one group, not two rows each kept clear apart; the span of
the gates alone, between the outermost gates (it would have cost less
width where a column crossed only an end region, as the 0.72 µm that
`matching_test`'s plain pair takes on gf180mcuD with nothing over its
gates, but metal over a member's source and drain couples to it too,
and keeping metal off the whole device is the practice that the term
names); the check taking the box around the group's devices' fingers,
recognised as fingers.py recognises them (it leaves out the end regions
beyond the outermost gates and the dummies, which the span holds, so
that a column over them, a block's own or a later rule's, would pass);
the check counting every layer (the keep-out moves columns, which are
`m3`; the other layers' metal over a gate is the matching
test's to count); the check taking the span from the routing's data (it
would check the library against itself); refusing a clear group whose
columns can't be kept off rather than placing them beside it (beside is
what it states); letting a block list the nets to keep off, or those
that may cross (aggressors and sensitive nets are intent of their own,
for another proposal, and the group's own nets are what its devices
say); moving a kept-off column to the nearer side only (a mirrored pair
and a net that is its own image keep their symmetry about the axis, as
everywhere else).

**The blocks offer their precise groups kept clear, and adopt it where it
costs little.** The StrongARM (`input_pair_columns`), the low-offset OTA
(`pair_columns`, and `load_columns` for its load's quad) and the Miller
OTA (`pair_columns` and `load_columns`, its pair's row and its mirror's)
offer their precise groups' rows in a group whose columns are clear, by
a parameter (`ledare.RowsPlan.Group.Columns`; unset, or `ANY`, draws the
rows without a group, as before). A sweep of each on each PDK through
layout, DRC, LVS, the matching test, the symmetry test and the spec
after layout weighed the two sides (the blocks' READMEs; after layout,
worst over each test's conditions; "metal" is other nets' `m3` over each
member's gate area, the matching test's "no unrelated metal", whose
limit is 1 %):

| Block, PDK: groups kept clear | Cell | Spec after layout | Metal over the precise gates | What else moves | Adopted |
|---|---|---|---|---|---|
| StrongARM, sky130A: the pair | 155 → 194 µm², over the limit of 193.75 µm² | passes but for the area; decides in 388 rather than 386 ps, with 0.412 rather than 0.403 pJ | 12.5 % → none | the clock's wiring 4.07 → 7.20 fF, its coupling to each input 0.169 → 0.227 fF | no |
| StrongARM, gf180mcuD: the pair | 257 → 309 µm², 20 % more (limit 321 µm²) | passes; 689 rather than 695 ps, 1.52 rather than 1.51 pJ | 2.67 % → none | the clock's wiring 3.55 → 6.65 fF, to each input 0.029 → 0.212 fF | no |
| Low-offset OTA, gf180mcuD: the pair | 1033 µm², the same | the same to 0.1 % | the pair's 8.31 → 1.31 % (its drains over each other's gates) | the inputs' coupling to each other 1.37 → 1.87 fF | yes |
| Low-offset OTA, gf180mcuD: both quads | 1033 → 1250 µm², 21 % more (limit 1291 µm²) | passes | and the load's 9.33 % → none | the inputs' coupling to each other 6.29 fF | no |
| Low-offset OTA, sky130A: the pair | 3536 → 3642 µm², 3.0 % more | the same to 0.1 % | the pair's 2.12 → 0.475 % | `ibias`'s wiring 15.4 → 30.5 fF | yes |
| Low-offset OTA, sky130A: both quads | 3896 µm², 10.2 % more than neither, 7.0 % more than the pair | passes; offset per gradient 4 % more | the pair's 0.413 %, the load's 2.31 → 0.413 % | the inputs' coupling to each other 9.49 → 19.7 fF | no |
| Miller OTA, gf180mcuD: the pair and the mirror | 2930 µm², the same | 0.8 % or less | 4.5 % and 10 % → none | `out`'s coupling to each input 1.12 → 0.33 fF | yes |
| Miller OTA, sky130A: the pair and the mirror | 1366 → 1443 µm², 5.6 % more (limit 3500 µm²) | 0.3 % or less, over the passive corners too | 14.1 % and 5.5 % → none | `out`'s coupling to each input 1.02 → 0.37 fF | yes |

A block adopts clear where the spec after layout passes, the metal over
its precise groups' gates falls, the cell grows by less than an eighth
(half of the quarter more than the cells' areas that most specs' area
limits allow, !57), and it adds little to a coupling that the block's
README counts as a cost. What clear buys, metal kept off a gate, no
model here simulates (the gate's coupling to that metal is in the
extraction, but stress and the interface's passivation are in no
model), so it shouldn't take most of the room that the limits leave for
a search and for the rows engine's changes, nor what the block measures
against. So the low-offset OTA keeps its pair's quad clear on both PDKs
and its load's on neither: the load's would take 21 % more area on
gf180mcuD, and on both PDKs it would stand the inputs' columns beside
the load, which more than doubles their coupling to each other, from the
reference buffer's output to its reference input (its finding 11). The
Miller OTA keeps its pair and its mirror clear on both PDKs: on
gf180mcuD the columns kept off fit within the width that its second
stage's row sets, and on both `out`, which steps by the full scale, no
longer crosses its first stage. The StrongARM keeps nothing clear: on
sky130A the cell is over its area limit, and on gf180mcuD it takes 20 %
more area, four fifths of that room, for `vdd`'s metal over 2.67 % of
the pair's gates, a quiet net. Its clock's column, on the axis over the
pair's tail, can't stand inside the pair's diffusion, so it stands as
two, one beside each end of the pair. `vdd`'s metal over the pair, all
of it on gf180mcuD and most of the 12.5 % on sky130A, is its pin's,
which spans the cell as the schematic lets a parent join the supplies
anywhere: a scratch layout of the same rows with `vdd`'s pin reaching
the top edge only, where its tap row and the PMOS are, has none of
other nets' metal over the pair on gf180mcuD and the clock's 1.04 % on
sky130A, in the same cells; that needs the schematic to say where a
parent joins `vdd`, which the StrongARM's README weighs. The 3-sigma
offsets of the specs' 30 to 100 Monte Carlo samples differ between layouts by sampling: the
extracted netlists' devices draw other random values where the
extraction lists them in another order (where it lists them in the same
order, as for the Miller OTA on gf180mcuD and the low-offset OTA's pair
on both PDKs, they agree to 0.01 %); with 400 samples, the Miller OTA's
on sky130A are 9.53 and 9.38 mV after layout, without and with clear,
where the spec's 50 give 7.36 and 10.2 mV. *Rejected:* adopting clear
wherever the spec passes within its area limit (the StrongARM on
gf180mcuD and the low-offset OTA's load there take four fifths of that
room or more, for a rule that nothing simulates); judging by the
specs' 3-sigma offsets (they differ by sampling, as above); a keep-out
on the comparators' inputs alone, of the clock (an aggressor is intent
of its own, for another proposal; clear keeps every other net off, and
the clock couples to both inputs alike, as mirror images, so it moves
their common mode and not their difference); the gates' extent rather
than the rows' diffusion as the span (it would still take the axis
between a mirrored pair's halves, where the StrongARM's clock stands
over its tail, so that only a refinement of rule 5, columns over a
row's sources and drains between its gates, would keep the clock
there).

**A plan is validated before anything is drawn, in four stages, the first
with problems reported.** `draw` validates every plan
(`validating.validate`) and draws it only if it is valid, so that a plan
that a block edits or writes is drawn by the library's rules or refused
with messages that name its statements. Validation has four stages: the
rows (their number against the channels', each row's devices and turning,
the fingers and mirror images, the taps and bulks, then the ports); the
twins and crossings; the columns; and the channels (what each lists, its
bands, and its order against the straps). Each stage's checks assume the
rules of those before it: the twins and crossings need the nets' images
and which nets are split, which need rows that can be planned and built;
whether a segment needs a column needs its mirror image and twin; a
channel's tracks need the columns placed. So a stage runs only if those
before it found nothing, and the problems of the first stage that has any
are reported, a line each. Within a stage, a few checks wait in the same
way for others whose rules they assume, and the stage's other checks are
reported together. In the rows, the taps and bulks are checked only once
every row names devices, a mirrored row as many on each side, all core
MOSFETs of the schematic, a row's of one polarity. Then the tap rows' nets
are checked first; once those are right, the well taps' wells and each
row's bulk net; once those are, the bodies' nets (a well's rows on one,
the rows outside wells on the substrate's); once those agree, the taps'
reach, which looks for a tap row of each body's net; and once the taps are
as they must be, the ports, as a port that is only a bulk net without its
tap row is the missing tap. In the channels, a channel's bands are checked
only once it lists exactly its tracks, as a track that isn't listed is in
no band, and its order against the straps only once its bands are right,
as the order is of the units that the bands make; each channel is checked
whatever the others' problems. Each message says what is wrong and what
would be valid, in the plan's words (a statement as code, a channel by its
index from the top and the rows beside it, the x of straps that meet), so
that a block's author can fix it without the engine's code. The rules are
the design's (proposals/rows_scaffolding.md), and three it didn't list: mirror
images have as many fingers per place (`planning` refuses a picture
otherwise); a row's `sd` and a crossing's `style` and `pins` are within
their `Literal`s, which only code that ty doesn't check can break, and
which `draw` would read as "down" and as no pins; and a channel lists no
segment twice and no empty band. A twin that would have a track only from
its column, where its twin has terminals, may be listed whether it gets
one or not, as that depends on the sizes, and is skipped where it gets
none. A valid plan draws: `draw` raises nothing for it but a row too far
from its tap, which shows only once the rows are stacked. To check the
later stages, validation runs the library's steps on the plan (planning
and building the rows, finding the segments, placing the columns and
taking the tracks' extents, as `routing.place` does), checking the plan
between them, and `draw` continues from what it found
(`validating.checked`, then `routing.routed`): it no longer calls
`routing.resolve`, which only the tests' routing (`testing.Picture`)
calls. Validation runs `place`'s first steps itself (the segments, then
the twins and the mates), checking the twins and crossings after the
segments and the columns after the mates, then `place`'s last step,
`routing.place_segments` (the pins, the columns and the tracks' extents),
which `place` ends with too; and `plans_test` checks that validation's
steps give what `place` gives, for every plan that it draws. So validating
costs `draw` only the checks: over the 784 pictures of the rows golden
test's kinds that draw, the best of five runs each, `draw` takes 2.97 ms
per picture rather than 2.80 ms, and `generate` and `draw` together 5.29
ms rather than 5.11 ms (`validate` alone, which builds and routes the rows
as far as the columns, 1.62 ms). A picture's errors are still the
generator's, with their text, and every golden hash is unchanged; `draw`
no longer checks a plan's taps and ports with a picture's text, which says
neither which statement is wrong nor what would be valid. The plans that
the generator makes validate: `generating_test` checks it on the tests'
pictures and 200 random ones per PDK, and the golden test draws 400 more
per PDK, which `draw` would otherwise refuse.
*Rejected:* checking only what `draw` would fail on (mirror images in two
bands, or a track listed after one whose straps it must be below, draw
without an error, asymmetric or with straps that short); every stage's
problems at once (a later stage's checks would have to allow for every
earlier problem, and their messages would mostly follow from it); stopping
at the first problem (one fix per run); every check of a stage at once
(the bands of a channel that doesn't list its tracks, the order of one
whose pair is split between bands, and the taps' reach of a row whose
body's rows differ in bulk net would mostly report what the earlier
problem causes); validating in a pass of its own before `draw` (the rows
would be built and routed once more per plan); `routing.place` taking
validation's checks as callbacks, so that its steps had one copy (the
library's steps would no longer be plain functions of data, and `place`
would carry the validator's state): validation repeats `place`'s first
four lines instead, and shares its last step; a picture's text for a
plan's taps and ports (above).

**Plans that the generator doesn't make are drawn at random in the
tests.** The golden test and `generating_test` draw only generated plans,
so the library's rules had run only on the generator's choices: its
columns' order, its twins and crossings and its track orders. `plans_test`
plans each of the tests' pictures that can be laid out and 40 random
pictures of `routing_test`'s kind per PDK, in each of the first four ways
of turning their rows, those of them that route (the design asked for
every way that routes, but a picture of n rows of transistors has 2^n
ways, and four keep the test to about 12 s), through `testing.Picture`
(whose `plan`, as `generating.plan_way` now does, takes twins and
crossings other than the generator's, and gives the generator's columns
and tracks for them), and changes each plan at random within the rules:
the columns permuted and the other of a pair listed; the crossings
reordered and the other net of a pair rising; the lost nets paired as
twins otherwise; and each channel's tracks in an order at random that
keeps the straps apart, cut into bands at random that keep a pair that
shares an index together, the pair's second track anywhere after its
first, and twins that may be listed where they get no track listed or not.
Each of the 988 plans validates and draws by the library's rules: mirror
images' and twins' columns at x and -x, on the side of their terminals off
the axis, a segment that is its own image on the axis or as a pair either
side of it, each side of a split net on its side, mirror images' and
twins' tracks on one index where they don't overlap, every net connected
and only to itself, the pins over the cell's height, and `DrawnRows`
agreeing with the shapes; and validation's copy of `routing.place`'s
steps, which `draw` routes from, gives what `place` gives. 948 of them
draw otherwise than the generator's plan of their way. Then the
generator's plan of each picture's first way that routes (91 pictures'
plans) is changed 12 times at random, once each time, in a way that may
break a rule (a statement dropped, added, moved, turned or doubled, a port
added): of those 1,092 plans, 868 are PlanErrors with validation's
problems, 221 validate and draw by the rules, and 3 are rows too far from
their tap, as when a row is drawn twice; none raises anything else. With
the check of a channel's order against its straps removed, the drawings
short; with the check that a channel lists its tracks removed, `draw`
raises KeyErrors; with a pair's tracks put on one index only where they
are listed next to each other, pairs listed apart are drawn on different
indices; each fails the test.
*Rejected:* only plans picked by hand (they test the cases thought of); a
search for plans that break the library (a second engine, and slower
tests, for what random changes already find).

**Layout techniques are to be stated, not drawn, each with a rule, a check
and something that rewards it.** The layout vocabulary, above all the
rows' plans, grows so that a block can state most of the techniques that
designers use: mirror symmetry, common centroid, interdigitation, dummies,
crossing styles, pin placement, guard rings. A block offers its
alternatives as choices in its parameters, and a sweep compares them
after layout. An agent, perhaps with a solver, can then explore a block's
sizes and techniques together (see
[concepts.md](concepts.md#where-layout-is-going-techniques-stated-not-drawn)).
Each technique comes with a way to state it; the library's rule that
draws it; a check, made from the drawn cell, that the layout does it; and
something that rewards it: a model in simulation, or until there is one,
intent in the schematic that asks for it, as matched groups' levels ask
for dummies (proposals/matching.md). A search keeps only what
something rewards: on GF180MCU, the low-offset OTA's Monte Carlo passes a
plain pair as well as its quads, since it has none of the gradients that
the quads cancel (`ic/blocks/ota/README.md`, finding 10), which its spec
has measured since gradients became conditions (see "Gradients across a
block are conditions of its spec"). A technique
may come in with fewer of the four, for blocks to choose by hand; a search
chooses it only once it has all four. Intent stays in the schematic and
techniques in the layout; mirrored pairs deliberately constrain the physical
relationship too, as "Mirrored pairs keep their structural intent" explains.
Shapes stay available for what the
vocabulary can't say. What the direction still needs (a group of rows
above the row, techniques chosen by name, checks from cheap to expensive
with a scorecard, and models of what techniques buy) is listed in
concepts.md, each to be proposed on its own.
*Rejected:* inferring constraints from the netlist and leaving placement
and routing to an algorithm (ALIGN's and MAGICAL's way, and the automatic
placement that "Transistors are drawn in rows, from a picture" rejects:
the technique is then the algorithm's, and a designer's constraints mean
something only relative to its other choices, as "The rows' decisions are
a plan" says of overrides that an engine re-solves around); a designer's
procedure as code (BAG's way, rejected for sizing in "Optimizers live
outside generators": each generator's placing and routing code is a
technique of its own, which another block can't choose and which nothing
but the spec checks); shapes as the space that agents explore (too large
to search, and nothing checks what a shape is for); techniques that
nothing rewards (a search drops them).

**A port's pins reach over the cell's height, or from what they join to
one edge, as the plan states.** Every port's pin was a column over the
whole height of the cell, so that a parent's `connect` could join it at
any height; "A net that crosses the axis has one pin" rejected pins over
their columns' own extent because nothing said where a parent joins. The
stress-test blocks measured what a pin over the whole cell costs: the
StrongARM's outputs' pins below the rows that use them are 19 % of each
output's wiring (!33/2), the fast OTA's output pin 28 % of its own
(!38/2), the double tail's pins pass the other stage, where they carry
its outputs' swing to its inputs (!36/3), and the folded cascode's output
and its twin run 53 µm below their terminals, beside the inputs (!40/4).
So a plan states how far each port's pins reach: `Port(net, reach=...)`
in `RowsPlan.ports`, each port of the rows once, `"full"` over the cell's
height, `"top"` from the lowest place that its column joins up to the
cell's top edge, `"bottom"` from the highest down to its bottom. The
generator states `"full"` for every port, so every plan that it makes
draws what it drew before: the golden hashes, the rows engine's 852
entries and the blocks' with their size variants, are unchanged. A
pinned column's extent, which the columns placed after it keep a pitch
from, is its places and on to its edge, so that a later column may take
its x beyond them; a port's twin's column reaches as the port's pin does,
as twins' columns are mirror images. Mirror images that are both ports
(`inp` and `inn`, `outp` and `outn`) must reach alike, and so must twins
that are both ports, which validation checks: in a symmetric layout each
net is routed as its mirror image is, and its pins are part of that. A
pin is drawn from its column's end as wired (its lowest or highest `m3`,
the pad of a via where that passes the column's end) to the edge. The
generator's order of the columns still ranks every port as spanning every
row, so that a plan whose reaches a block edits places its columns in the
generator's order. A `Port` is a statement of its own, as twins and
crossings are, not a choice on a column or a crossing: ports that cross
nothing need it too, and a plan lists the ports, which the schematic
names, not the columns of each, which the routing finds. Like every choice
of the plan it is required, so that a stored plan draws the same if the
generator's choice changes; plan.proto's field is `ports = 6`, and
`Reach`'s zero value chooses nothing. The rows' description names the edge
that a column reaches if it reaches only one (`column outn(L) at x = -0.89
um, reaching the top edge`), so that an edited reach shows in
`describe()`, in `finish`'s errors and in the golden files' description
hashes; a column over the cell's height is described as before, so the
generator's plans keep their descriptions.
*Rejected:* pins over their columns' own extent, reaching no edge (a
parent can't reach such a pin without passing over the cell, and blocks
side by side may have no height where their pins all are, which `connect`
needs; pins that reach one edge overlap near it); a stub at the edge
only (the column runs from its places to the edge already, and the stub
would add nothing to it); the reach on the crossing, as its `pins` are
(ports that cross nothing need it too); a default for ports that a plan
leaves out (the plan would draw otherwise if the default changed);
ranking a column in the generator's order by its reach (a block that
edits a reach would then have columns in an order that the generator
doesn't make); left and right edges (rows' pins are vertical columns,
which `connect`'s horizontal wires join; where along the cell a column
stands is the columns' order, not their reach); mirror images that reach
differently (a plan could then make a symmetric pair's pins asymmetric
by editing one of the two, which only the symmetry test after extraction
would catch; a schematic that declares different edges on two images
still gets pins that keep both, over the cell's height).

**Where a parent joins a port is the schematic's, on the port, and a
plan's pins must keep it.** A port declares the edge where a parent
joins it, `out("outp", edge="top")` (`Port.edge` in circuit.proto, `TOP`
or `BOTTOM`); a port that declares none may be joined anywhere along the
cell's height. The edges are the cell's own, before a parent turns it.
That is intent, which the layout's technique must keep, so it is in the
schematic, as symmetric and mirrored pairs are ("the schematic says what
must hold, and the layout's techniques say how", concepts.md): a search
varies how far pins reach within the edges that the schematic declares,
and can't settle on pins that serve no parent. A parent reads it from
the module of the block it places (`Block.edges`), as it reads the
ports. It is part of the circuit and its hash, so a block that declares
other edges is another module, with a cell of its own: two parents that
join one block at different edges get two cells, as "A module has one
layout" requires. Validation refuses a reach that doesn't keep the
edge, naming both (stage 2, with the twins and crossings): `"top"` keeps
only `edge="top"`, `"bottom"` only `edge="bottom"`, and `"full"`, which
reaches both, any, an undeclared one included. `finish` checks from the
drawn cell that each port with an edge has a pin that reaches it,
whoever drew the pins (rows, `column`, `pin` or `connect`), so a block
that draws above its rows, or a block of blocks whose port is a
`connect` wire across it, can't declare an edge that its pins don't
reach. `connect` already put its wire at a height that all the pins it
joins reach; `hierarchy_test` joins two inverters whose outputs' pins
reach the top and inputs' the bottom, side by side, the first's output
and the second's input between the first's NMOS drain and the second's
gates, and `rows_check_test`'s `chain_at_edges` checks such a chain with
DRC and LVS. Pins that don't overlap are refused as before, with where
each runs (`hierarchy_test` raises one inverter beside the other, so that
its output's pin, reaching the top, starts above the other's input's).
*Rejected:* the edge in the layout generator, as an argument of `@layout`
or a call of `Layout` (one module could then have two layouts, which one
GDS can't hold, and a parent would ask the child's layout generator
rather than its module); the block's parameters (a sweep would vary the
intent that is to bound it); the parent saying where it joins each
instance (a block's cell is drawn once, from its own module, for every
instance); a `Constraint`, as pairs are (a port has one edge, and on the
port nothing needs checking: no second declaration, no port that
doesn't exist); a port without a declared edge as one that a plan may
shorten to either edge (a search would then cut every block's pins
toward edges that no parent asked for, and pins that reach opposite
edges may leave a parent no height where `connect` can join them; a
block whose parent is known declares the edge in one word).

**`finish` checks the pins from the drawn cell.** `pinning.unreached`
checks that each port with an edge has a pin that reaches that edge of
the cell's bounding box. `pinning.unplanned` checks that the pins that
the rows drew are what their plan states: a `"full"` pin spans the rows'
height; a `"top"` pin reaches their top, and its other end is exactly
where its column ends at its lowest cut to the metal below, half the
pin's width or the cut's pad on the pin's layer past the cut's centre,
as `primitives.via` draws the pad from the PDK's rules, a twin's cuts on
the mirrored column counting with half the width (`"bottom"` likewise);
and a crossing port's pins are on the sides that its `pins` say. It
reads the pins and the cell's cuts and the plan's statements, not the
routing's data, so that it holds whoever chose the technique, and takes
milliseconds, so it runs on every cell. Writing it found that a twin
port's pin runs past its own last cut, to its twin's, as twins' columns
reach as far as each other's vias; the check counts the twin's. On
`plans_test`'s random plans, now with random reaches (mirror images' and
twins' alike) and pins on one side or both, it finds nothing, and the
rows' pins and twins' columns end where the `m3` drawn before them does;
`pinning_test` changes pins to break each rule (a pin short of its edge,
or past or short of its column's end, by one grid step too, a twin
port's pin short of its twin's cut, a pin over no cut, a crossing port's
pins on the wrong sides) and it finds each, and adds a via stack under a
pin's column below its end, joined to the column and its track, which
`finish` refuses for the pin alone.
*Rejected:* checking in `draw` (the library would check what it just
drew from its own data, which a check from the cell is meant not to
trust); a Bazel test per block (the check needs the plan, which isn't
stored, and takes milliseconds); the reach that `DrawnRows.reach` reports
(what the routing says, not what the cell has); a grid step of slack at
a pin's end (no layout drawn needs it, and it would pass a pin one step
too long or too short).

**The StrongARM's pins reach the edges where a SAR ADC joins them, one
per output.** The first block to choose its pins: its schematic declares
that the DAC joins its inputs at its bottom edge and the SAR logic its
outputs and clock at its top, and three parameters choose how far the
outputs' and the inputs' pins reach and whether each output has a pin on
one of its columns or both. A sweep on both PDKs (its README, "Pins"):
the outputs' pins reaching the top take a fifth of each output's
capacitance (0.93 fF on SKY130, 0.75 fF on GF180MCU) and 3.0 % and 2.9 %
off the worst decision (398 to 386 ps, 715 to 694 ps); the inputs'
reaching the bottom take 22 % and 31 % off each input's (0.89 and
1.11 fF), which is on the DAC's top plates, and with the outputs', `inn`
and `outp` couple 0.010 rather than 0.303 fF on SKY130 (0.005 rather
than 0.049 fF on GF180MCU); on SKY130 the cell is 9.9 rather than
12.0 µm wide, 18 % less, as the internal nodes' columns take x above the
inputs' shorter pins and the tail's and the supplies' columns, placed
after them, follow them towards the axis. Both columns of each output as
pins, over the cell's height as before !27, add about as much to each
output as the second pin did to the preamplifier's then (1.54 fF on
SKY130 and 1.30 fF on GF180MCU, against 1.45 fF), but here most of it is
between the outputs, which regenerate against each other: each output's
second pin runs beside the other output's first over the whole cell, so
they couple 2.53 rather than 1.37 fF on SKY130, and the worst decision
takes 504 ps, too slow at one of the 20 conditions (788 ps on GF180MCU).
Reaching the top, they add 0.06 to 0.07 fF to each output and 2 to
4 ps, and make the outputs' resistances from the latch's gates to a pin
alike (to 0.01 of the symmetry test's tolerance, rather than 0.39 on
GF180MCU and 0.03 on SKY130), which the spec doesn't see. Each net's
capacitance here is every capacitor on any node of its resistor network,
its terminals' included, as the README's critique sums it. The block
adopts the outputs' pins reaching the top and the inputs' the bottom,
one per output, on both PDKs. Every entry of its golden file changes, as
the edges are part of the circuit and so of its cells' names; all but
the two that can't be drawn change their pins and columns too.
*Rejected:* pins on both of each output's columns (2 to 4 ps slower, for
alike resistances that the symmetry test passes without and the spec
doesn't measure); the outputs' pins alone reaching the top (as fast, but
the inputs keep their capacitance on the DAC and their coupling to the
outputs, and on SKY130 the wider cell); the clock's pin reaching the top
(not tried: its column runs from the tail's gates, above the bottom tap
row, to the PMOS row's, so only the stretch below the tail's gates would
go).

**A layout is a cell per module: flat, except for the blocks it
instantiates.** A layout is one cell named after its schematic module,
`inverter_<hash>`, which is also the name of the LVS reference subcircuit, so
a layout can't be checked against the wrong schematic. Everything a layout
generator draws is in it; the blocks it places with `Layout.instance` are
references to their cells. The
GDS hierarchy is then the circuit's: netgen pairs each cell with the
subcircuit of the same name and compares it on its own, then the cells above
it with it as a black box, so an error is reported in the block it is in, and
a block used many times is drawn once. Magic's DRC (`drc listall`) lists the
errors inside subcells too. Tests check on both PDKs that LVS of two
instances of a cell matches, and fails for a wrong connection between them,
and that DRC finds an error inside a cell that is used twice. *Rejected:* flattening everything (LVS errors would no longer
say which block they are in, and an array's cell would be repeated); cells
for primitives (they aren't modules, so their names wouldn't pair them with
subcircuits).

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

**A module has one layout within a hierarchy.** A GDS has one cell per
name, so two different cells of one module can't both be in it. A block
may offer layout-only parameters, and independent hierarchies may choose
different layouts of the same circuit. `Layout.finish` checks its whole
hierarchy with `Cell.cells`, whose fingerprints include descendants, and
reports a name conflict as a `LayoutError` before checking connections.
Equal cells (including parameters written differently, such as `um: 0.84`
and `nm: 840`, that make the same circuit and layout) are one cell in the
library; the parent's equal direct children share a cell object too.
Finishing a parent changes only its own placements, leaving frozen child
cells and the layout generators' caches alone.

This replaces the process-wide `_block_cells` registry: sweep workers
can check several variants, and a previous layout, successful or failed,
must not constrain a later independent hierarchy. Tests check both PDKs,
independent variants with their generator caches retained, direct and
nested conflicts at `finish`, and a valid hierarchy after a failed one.
*Rejected:* keeping a process-wide registry (the result depends on which
variant ran first); clearing it per top-level call (nested calls and
cached cells still need a hierarchy check); a worker process per variant
(unnecessary isolation, incompatible with the sweep's fork pool through
`max_tasks_per_child`, and no help to callers outside sweeps); naming
cells after their layout as well (they would no longer pair with
subcircuits by name).

**Cells drawn elsewhere are cells too, but no generator places one yet.** A
cell in `cell.proto` is either geometry or `ExternalGds`: a GDS file's
contents, the cell in it, named after the module so that LVS pairs it with
its subcircuit, and its pins, which are all a parent needs to connect to it.
It is for blocks drawn by hand or by another tool, as `ExternalSpice` is for
netlists. `gds.py` writes such a cell as it is, with its subcells, and
refuses names that clash with other cells; `finish` checks a parent's
connections to its pins. Block code can't read files, so a block can't
provide its GDS yet (see Deferred). *Rejected:* reading a GDS into
geometry (its shapes have no nets, which every shape of Ledare's cells
has); leaving it out of the format until a block needs one (it is small and
tested, and the format's readers already handle both kinds).

**Pins are the ports of a block's cell, on its edges' reach.** A pin is a
rectangle of a port's net on a conductor; the cell's pins are what a block
placing it connects to, by net (`Instance.pins("y")`), without knowing how
it is drawn inside. Rows put every port's pin on a column over the whole
height of the cell, on `m3`, and leave `m4` and above free, so a block
placing cells side by side can join any of their pins with one `m4` wire
across them (`Layout.connect`), which is in turn a pin of its own cell. A
net that crosses the axis has a column on each side, and one pin (see
"A net that crosses the axis has one pin"). A plan may make a pin reach
only the top or the bottom edge, where the schematic says that a parent
joins its port, and both of a crossing port's columns pins (see "A
port's pins reach over the cell's height, or from what they join to one
edge, as the plan states").
`finish` checks that every pin is on a shape of its net.
*Rejected:* pins at points (a parent's wire must then go to that point,
around whatever is in the way); a general router for blocks of blocks (not
needed by side-by-side blocks, and hard to keep predictable).

**Blocks side by side are as close as the rules between their shapes allow.**
`Layout.side_by_side` places blocks from left to right, their bottoms level,
and moves each until its shapes keep the PDK's spacing rules (on one layer,
and between layers, such as n-well to diffusion) from those of the blocks
before it, horizontally wherever two shapes are closer together vertically
than the rule. The buffer's inverters are then as far apart as their n-wells
must be (1.27 µm on SKY130, 1.4 µm on GF180MCU), where its glayout layout had
a fixed 4 µm gap. `Layout.connect` puts a net's wire at the lowest height
where it and its vias keep the rules' space from the shapes drawn so far (in
the cell, inside the blocks placed in it, and the resistors and capacitors
that join the cell when it is finished), and where the vias' pads stay on the
pins. The space between two shapes on one layer is the layer's, or more next
to wide metal (`wide_width_nm` and `wide_space_nm` of a `Layer`: SKY130's
met1.3b, met2.3b, met3.3d and met4.5b, GF180MCU's M1.2b to M4.2b and MT.2b),
or a capacitor's `space_nm` next to its bottom plate, which both
`side_by_side` and `connect` recognise as the shape on the plate's metal under
a top plate, as the DRC decks do. A wire keeps it from shapes of its own net
too, unless it joins them: DRC measures space between shapes, not nets, and a
bottom plate can't be joined at all. With only the layer's space from other
nets, a parent's wires across two blocks with capacitors passed `finish` and
failed DRC on both PDKs (MIMTM.1 and M4.2b; met4.5b and met4.2).
*Rejected:* a gap chosen by the block (a guess, wider than the rules
need on one PDK and maybe too narrow on another); cells that abut and share
their wells (their rows would have to be drawn to fit together); placing
`connect`'s wires a pitch from the ones it drew before (it assumed they were
all as wide as the new one, and missed shapes inside the blocks); keep-outs
around capacitors carried in the cell's data (a new kind of shape, where
the rules already say it from the shapes).

**Post-layout netlists of hierarchical layouts are extracted flat.** The
cells are flattened (`eda._flat`) before extraction with resistance, so that
the capacitance and resistance of a wire don't depend on which cell it is
in. The subcells' pins are labelled with their own nets' names, which would
join nets of the same name in different blocks (Magic then makes pins
`a_uq0`, ...), so they are left out; the nets inside the subcells keep their
names with the path of their instances (see below). A test checks that a
hierarchical layout extracted flat has the capacitance that Magic extracts
hierarchically without resistance.
*Rejected:* extracting with resistance hierarchically, cell by cell (not
needed at these sizes, and not tested; see Deferred).

**Pins are pin-layer rectangles with labels, inside the metal.** Magic only
makes ports from labels on pin shapes (SKY130's `met1.pin`, GF180MCU's
`metal2.label` layer). A pin is drawn on the pin layer over its rectangle,
which is on a shape of its net, with the label at its centre, so it adds no
metal that could violate rules: on GF180MCU, Magic reads the pin layer as
metal and KLayout's deck doesn't.

**GDS files are written in 1 nm units.** GF180MCU's KLayout DRC deck
requires 1 nm (rule `DBU`), though both PDKs' manufacturing grid is 5 nm.
Shapes stay on the PDK's grid, which `finish` checks for the cell's
shapes, pins and placements: the GF180MCU deck's off-grid rules check it too,
but SKY130's Magic deck doesn't (Magic rounds what it reads to its grid).
*Rejected:* leaving out the deck's `DBU` rule (it is a requirement of the PDK);
rescaling the GDS for DRC (DRC would check a different file than the one that
is used).

**Generating a layout needs no PDK files.** The rules layouts are drawn
with are in the PDK's descriptor; PDK files are only read by DRC and LVS. The
layout action depends only on the descriptor, which keeps it small and
cacheable. That the descriptor's rules agree with the pinned PDK is what DRC
checks.

**The PDK's descriptor names its DRC decks: KLayout's for GF180MCU, Magic's
and KLayout's for SKY130.** GF180MCU's signoff deck is KLayout's, and Magic's
deck accepted an `lvpwell` layer without deep n-well in an early probe, so it
is not a substitute. SKY130's signoff deck is Magic's, but Magic ignores the
drawn implants (NSDM, PSDM) and nitride poly cut (NPC): it types diffusion
with them and makes its own when it writes GDS, while Ledare's GDS goes to
the masks as drawn. So SKY130's descriptor also names the PDK's KLayout deck
of its manufacturing rules (`sky130A_mr.drc`, front end, back end and grid),
which checks their width and space (npc.1, npc.2, nsdm.1, nsdm.2, psdm.1,
psdm.2), NSDM and PSDM over the same diffusion, and diffusion contacts'
space to NPC (licon.13). It takes half a second for a block. A layout passes
if it passes every deck; a test checks that narrow implants fail on both
PDKs. NPC's enclosure of poly contacts (licon.15, 0.1 µm) is in neither of
SKY130's decks (the KLayout deck's licon.6 is for the SRAM core), so only the
descriptor's rule, with which rows and resistors draw NPC, keeps it. Layout
tests get both tools and run the decks the descriptor names. Magic still
extracts and does LVS on both. *Rejected:* checking the implant rules in
Python over the layout tests' layouts (they would be Ledare's reading of the
rules, and blocks' layouts would go unchecked).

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

**Magic's DRC keeps drawn layers its rules need as mask hints.** For some
layers, Magic's DRC checks a layer it makes up from its own types rather
than the drawn one: SKY130's RPM is the resistor's poly grown by 0.2 um,
0.75 um wide around a single 0.35 um resistor, so rpm.1 (1.27 um) failed
however wide the drawn RPM was, and the PDK's own generated resistor fails
it too. With `gds maskhints`, Magic keeps the drawn layer and checks the
union. The descriptor lists the layers (`MagicDrc.mask_hints`: SKY130's
`RPM`), and a test checks that a resistor fails rpm.1 without them.
*Rejected:* `gds maskhints yes` (it also keeps the drawn HVI, which could
change the results of 5 V devices); placing resistors in pairs, whose made
up RPMs merge (a single resistor would still fail).

**LVS is Magic extraction and netgen.** netgen exits successfully when the
netlists differ, so the report's final result decides, and a property error
(e.g. a different width) fails LVS too. Tests check that DRC and LVS catch a
narrow wire, a different device size, a different connection and a different
pin.

**Post-layout specs run the same spec on the extracted netlist.**
`name_<pdk>_postlayout` runs the block's spec with the netlist extracted from
its layout as the block under test, so pre- and post-layout results are the
same expectations and their reports differ only in `netlist`. Benches don't
change: the extracted block has the schematic's ports, and its nets have the
schematic's names, so a probe of an internal net finds it in both (see
below). Devices inside the block don't survive extraction by name.

**Post-layout results need a layout that passes LVS.** The extracted netlist
of a layout that doesn't match its schematic simulates without complaint,
and is wrong: an n-well not connected to the supply made a StrongARM look
10 % faster than it was. So `extracted.block` takes the layout's LVS report
along with its extracted netlist, and refuses one that doesn't pass, is of
another cell, or is of another GDS: the report and the netlist each record
the SHA-256 of the GDS they were made from (the netlist in a comment on its
first line), which catches a stale passing report from before a layout
change, when the cell name, made from the schematic, stays the same.
`check.extract_verified` runs LVS and then extraction, on one CPU, and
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
ohms per square, and its mirrored pairs reach their gates through poly, so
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
largest node. Correcting it made the inverter's post-layout delay 7 %
shorter on both PDKs and the StrongARM's decision time on GF180MCU 22 %
shorter; most of what had been attributed to wire resistance was the
doubled coupling. A test checks that every net has the same capacitances
with its network as without, labelled or not, in the same extraction:
Magic's extraction for resistance fills the substrate with p-well, which on
SKY130 gives "li" over each diffusion contact 1.3 aF to the substrate that
extraction without resistance leaves out (1.5 to 2 % of the capacitance of
the drains of the test's 4 um transistors).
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

**Every net between devices gets a resistor network.** `extresist` starts a
net's network from its driver, a transistor's source or drain or a port, so
a net with neither, such as one between two resistors, got no network, while
the same kind of net on a port did: in the voltage divider, the ends of
resistors on ports had the resistance of their heads and wiring (57 ohms
each on SKY130, 7 on GF180MCU) and the ends between resistors had none,
which moved the division ratio by 0.7 % on SKY130 and 0.15 % on GF180MCU.
Ledare's Magic is patched (`tools/magic/extresist_device_nets.patch`): a net
with devices' sources or drains (a resistor's ends are those) but no driver
starts its network from its own location. The ratio is then about 0.05 %
off on both PDKs. (Extraction counted the heads twice then, as the models
have them; see "Extraction leaves resistors' heads to their models".) Nets
that have a driver are unchanged: the extracted netlists of the inverter and
the StrongARM are the same, byte for byte. A test checks a net between
resistors.
*Rejected:* leaving out the networks of ports' nets that only have passive
devices (their wires would have no resistance either); balancing the ports'
resistance in the divider's layout (it would depend on the PDK's contacts,
and every block of resistors would meet the same error).

**A net's driver is its strongest transistor.** `extresist` starts a net's
network from its driver, the transistor, or transistors in parallel, with
the largest W/L. Magic 8.3.685 adds their W/L up in an integer, and reads L
from the gate's perimeter, twice the length, so a transistor less than twice
as wide as long counted as 0 and drove nothing, and transistors whose W/L
truncated to the same integer counted the same, the first in sort order
taken. An OTA's mirror net `x`, between fingers 2 µm wide and long, had no
network, and so no wiring resistance, until the patch for nets between
devices started it from the net's own location. Ledare's Magic is patched
(`tools/magic/extresist_driver_wl.patch`): the sum is a float. `x`'s network
now starts from a transistor; it has the same resistors between the same
terminals, and only its inner nodes are numbered differently. The other
blocks' extracted netlists are the same, byte for byte. A test checks a net
between narrow transistors, which fails with neither patch; none can tell
this patch from the other, since the networks are the same but for their
nodes' numbers. Magic still counts a transistor whose gate is on the net as
well, such as a mirror's diode, twice, and a transistor with its source and
drain on one net at its full W/L rather than half; neither is a truncation,
and both only move where a network starts.
*Rejected:* leaving it to the patch for nets between devices (narrow
transistors' nets would still start from wherever Magic puts the node's
location, and close drivers would still tie); reading the true L, from the
device's `l=` parameter or the perimeter over its number of terminals (the
same half scales every ordinary transistor, so the largest is the same).

**Extraction leaves resistors' heads to their models.** The models of
Ledare's resistors have the resistance of their heads, the poly at each end
of the body with its contacts: SKY130's `res_high_po_0p35` has both in
`rend` (`rcon`, 590 ohms), GF180MCU's `ppolyf_u_1k` in `rt1` and `rt2`. Magic's
`extresist` started a resistor's end of its net at the edge of the body, so
extraction counted the heads twice: on SKY130, 50.7 ohms per end of an
upright resistor, where Magic counts a head's licon slot as three contacts
(both ends, 2 % of a 5 µm resistor and 9 % of the shortest), and 90.2 per end
of a turned one, whose head poly Magic gives another 39.5; on GF180MCU, 7.1
either way, 4.0 of contacts and 3.1 of the poly between them and the body
(0.3 % at 5 µm). The error depended on a
resistor's length and orientation, so ratios of resistors of different
lengths, or turned differently, were off too. Ledare's Magic is patched
(`tools/magic/extresist_resistor_heads.patch`): `extresist modelheads` names
the resistor devices whose models have their heads, and before a net's
network is made, the tiles of a terminal type beside the body of such a
device, as Magic extracted it, are marked as heads; contacts on them have no
resistance and each is one node, with the head's area, so the resistor's
ends join the network where the contacts meet the layer above. A head drawn
as a rectangle is one tile, contacts included once Magic has dissolved them.
A resistor class says whether its model has its heads (`heads_in_model` in
the descriptor), and `extract_parasitics` names the cells of those that do.
The extracted netlists of the blocks without resistors are the same, byte for
byte. The voltage divider's post-layout total resistance is 0.3 % (SKY130)
and 0.15 % (GF180MCU) over the schematic's, where it was 2 % and 0.4 %, and
the RC low-pass's cutoff on SKY130 0.5 % higher. Tests check, with the
resistor upright and turned, that each end of a resistor pinned on its pads
has under 3 % of a head's model resistance between the pin and the resistor
(6.9 ohms on SKY130 and 0.16 on GF180MCU, the wiring above the contacts),
and over it when the class's model has no heads or another device is named;
3 % is under the contacts alone, and under the head poly alone on GF180MCU and
on SKY130 turned, so each half of the patch is tested. Another checks that a resistor's end has
its head's capacitance.
*Rejected:* every resistor of the tech file (many have wiring as their
terminals, such as SKY130's `res_generic_m1` with metal1 or GF180MCU's
`rm1`, and their models have no heads: a metal resistor's net would lose its
metal's resistance); the devices of the body's tile type (SKY130 defines six
`res_high_po` devices on `xhrpoly`, and naming one would take the others'
heads too); a nonzero `end_resistance` as the descriptor's switch (it is an
estimate, which a class whose model has no heads may well have, and its
terminal wiring would then lose its resistance); marking the conductor
connected to a head as well (unbounded, it took wires on the head's plane
with it, and every head Ledare draws is one tile); no resistance for `xpc`
in SKY130's tech file, the contact only its high-resistance poly resistors'
heads have (it shares a line with `pc` in each of three groups of extraction
variants, and GF180MCU's heads use `pc`, as gates do); a shorter `l` in
extracted netlists, or a smaller head resistance in the models for
post-layout simulation (`l` also sets the models' mismatch, capacitance and
variation, and SKY130's heads have their own mismatch and GF180MCU's their
own temperature coefficients); correcting the netlist afterwards in Python
(as for capacitance, it would rely on Magic's undocumented node names);
keeping the double count (resistors would be off by an amount that depends
on their size and on the PDK's contacts).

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

**An extracted netlist says where each transistor is.** Magic's
extraction keeps every finger as a device of its own, one per drawn
channel, but its netlist says nothing of where they are. Its `.res.ext`
file does: a `device` line per transistor, with a point of its channel
(the lower left corner, in Magic's units, which `cif scale out` gives in
micrometres) and its substrate, gate and other terminals as the nodes
that the netlist's devices are on, before the nets are named. So
`extract_parasitics` finds each of the netlist's transistors among them,
by its model and its nodes (devices on the same four nodes, in parallel,
are paired in order), and writes its point in nm as a comment line after
the GDS's hash: `* ledare: device X4 at -9820 17420`
(`eda.device_points`). `places.extracted` finds each device's channel in
the drawn cell, the finger whose channel holds its point, and takes that
finger's place, after checking that the finger is of the schematic
device on the device's nets. A device in no channel, two devices in one,
a device of other nets than its channel's device, a device without a
point and a channel without a device are errors that name them. The
post-layout spec test of every block with a layout generator has a test
case, `Places`, that finds them, whether or not the spec simulates a
gradient, so every extraction that a post-layout test makes is checked:
on both PDKs for the blocks that have parameters for both, on gf180mcuD
only for the folded cascode and the preamplifier, and for the double
tail on sky130A, whose post-layout test is a known failure and so
manual, only when that test is run by name. It takes
under a second: 0.7 s for the folded cascode's 178 fingers on
gf180mcuD, drawing the cell included, and 0.1 s or less for most blocks.
*Rejected:* the places in a file of their own beside the netlist (one
more output of the extraction, input of every post-layout test and
sweep, which would have to be tied to the netlist as the LVS report is);
matching the devices to the drawn cell in the extraction's action (it
has the GDS, not the cell or the schematic's devices, which the spec's
process draws anyway); Magic's points as the places (a corner of the
channel, half a finger's width from its centre, whichever way the gate
runs); the order of the netlist's devices (it is neither the `.ext`
file's nor the `.res.ext` file's); LVS's netlists (netgen merges
parallel fingers into one device, and the netlist extracted for it has
no places either).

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

**Layouts label every net with its schematic name.** Magic names a net
without a label after a corner of it (`a_n2645_2430`), which changes when the
layout does, so benches couldn't probe internal nets after layout, and
reports and netlists were hard to read. Every shape of a cell has its net,
so the GDS writer labels each of a cell's nets once, on one of its shapes on
the lowest metal it is on, and names each reference after its instance (GDS
property 61, which Magic reads as the instance's name). The nets of pins
have only their pins' labels: Magic joins the pieces of a net that have one
name, so a second label, at a device, would hide a break between it and the
pin from LVS. The labels are on
the metal's own layer (SKY130 `met1` 68/20, GF180MCU `Metal1` 34/0), which
Magic reads as a net's name; only labels on pin shapes become pins. Each
carries GDS property 1, `net`, which Magic ignores, so that extraction tells
them from pins. A flat copy for naming leaves out the pin shapes of the
blocks it places, on the PDK's pin layers, so that a parent's label on a
block's pin doesn't make a pin of it. DRC and LVS pass as before on both
PDKs.
*Rejected:* recovering the names from netgen's matching after LVS (a
translation after the fact, which depends on how netgen reports what it
matched); a side file of labels next to the GDS (the GDS and LVS's netlists
would still have Magic's names); telling pins from net labels by their
geometry, as labels centred on a square (a via can be such a square, and a
GDS not made by `Layout` would lose its pins).

**Extraction checks the labels against the schematic.** A label is a claim
that a wire is on a net, and LVS doesn't check it: it compares connections,
not names. `names.check` compares each extracted device with the schematic's
by its cell and the names of the nets on its terminals (a MOSFET's source and
drain, and a resistor's or capacitor's ends, either way round), so a label on
the wrong wire, a net without a label, or a schematic device missing from the
netlist fails the extraction. Devices in parallel on the same nets can't be
told apart, and are one. The layout step writes the block's circuit
(`name_<pdk>_circuit.binpb`) for it. *Rejected:* trusting the labels (a label
on the wrong wire would give a net the wrong name, and a bench would probe
the wrong node, with nothing to say so).

**Nets are extracted with only the pins labelled, then renamed.** Magic
builds a net's resistor network around its labels: a labelled net keeps its
node, and its coupling capacitances are on it. With every net labelled, the
StrongARM's capacitances stayed the same, but its decision time on GF180MCU
changed by 2.6 % and its mean offset from 1.76 to 0.81 mV (SKY130: 0.54 to
0.34 mV), and the tail's resistances to the two input transistors differed by
8 %, as the labels are at the same end of both sides' wires. So results would
depend on where labels happen to be. `extract_parasitics` extracts with
resistance from a copy of the layout with only its pins labelled, as before,
and a second extraction, without resistance, from a copy with every label
gives the nets' names: Magic puts a net at the same location (a point and a
layer, in the node records of its .ext file, documented in ext(5)) whatever
its labels. A net without a match, two nets at one location, or two nets with
one name (a net in pieces that aren't connected) is an error. So is a net
that `names.check` finds on the wrong devices, but it doesn't fail the
extraction: the netlist keeps Magic's names and says why
(`eda.naming_error`), and the post-layout and symmetry tests fail with it.
A layout that doesn't pass LVS rarely has the schematic's nets, and its
post-layout test says that it doesn't pass LVS, as before, rather than the
build failing with the names. Post-layout
results stayed the same, to the last digit, for the inverter, the buffer and
the StrongARM on both PDKs, and a test checks that a layout's net labels
change none of its resistors and capacitors. *Rejected:* extracting with the
labels (above); one label per net, at a chosen place (it would still move the
networks).

**Nets inside blocks are named as ngspice names them in the schematic.** In a
flat extraction, net `mid` of instance X1 is `XX1.mid`: the netlister writes
X1 as subcircuit instance XX1, and ngspice names X1's net `xx1.mid` when it
flattens the schematic. So a probe `DUT.X1.mid` finds it before and after
layout, and `result.v("mid", inside=["DUT", "X1"])` reads it, without benches
knowing which they have. The references to blocks carry their instance names
as GDS property 61, which Magic also reads as the instance's name. Flattening
for the names removes the squares of the blocks' pins: Magic makes a label on
a pin shape a pin, so the parent's label at a block's pin would make it a pin
of the flat cell. *Rejected:* `X1.mid`, which reads better but would need
`Result.v` to know whether the block is extracted.

**A net that wire resistance splits has a node with its name.** Magic names
only the nodes of a net's network (`mid.n3`, `mid.t2`), so there was nothing
to probe. The node that gets the net's name is the network's node with the
most capacitance, where patched Magic puts the net's coupling capacitances,
so it is found from the netlist alone. Elsewhere on the net, the voltage
differs by the drop across the network's resistors. *Rejected:* the node
nearest the net's location (it needs the undocumented .res.ext file); a
device's terminal, such as the first schematic device's drain (the copies of
a device with multipliers make the choice arbitrary).

**Probes walk the circuit.** A probe is the path to a net, `DUT.X1.mid`. It
used to be split at dots, so a net named after a terminal (`DUT.M1.d`) became
instance M1's net `d`. `simulator.probe_vector` takes the rest of the path as
a net if the module has a net of that name, and otherwise follows the next
instance; in a module of SPICE text, such as an extracted layout, the rest
names a node of its flat netlist. A probe of a net that doesn't exist is an
error, not a missing vector later, and so is a probe of a port inside an
instance (`DUT.y`): ngspice has no node of that name, as the port's node is
the parent's net. *Rejected:* forbidding dots in net names
(the drawing parser names unlabelled nets after a terminal, `M1.d`).

**The mirror images of nets must have the same parasitics.**
`name_<pdk>_symmetry` compares the extracted netlist through the schematic's
mirror map (see `mirror.py`): each capacitance between two nets (or a net and
the substrate) with that between their mirror images, and each resistance
between two terminals of a net's network (a device's, as `M1.d`, or the
pin's) with that between the terminals' mirror images. The copies of a
device with multipliers are compared as sorted lists. A part's two ends are
one terminal there, as either may be on a net's mirror image. The bulk terminals are
left out, as no current flows through them, and so are pins of nets on the
axis, which are on one side where the parent connects them. Terminals that
the network doesn't connect are an error. With mirrored pairs, the map is
partial (see above), and a net without a mirror image is left out, its
capacitances and its resistances, unless the module has symmetric pairs too,
whose symmetry compares it. Only a block whose own module has symmetric or
mirrored pairs is compared through a mirror map: a parent without pairs
needn't use a symmetric block symmetrically, and the block's own test
checks it. (The members of the block's own matched groups are compared
too, also without pairs; see "The symmetry test compares the members of
matched groups".) Magic's extraction
of a symmetric layout is not exactly symmetric: the first StrongARM layout's
capacitances differed by up to 0.035 fF, 0.6 % (GF180MCU) and 0.012 fF,
1.1 % (SKY130), and its resistances by up to 2 % (0.65 ohms on the tail,
GF180MCU) and 1.3 % (19 of 1500 ohms between latch sources on vdd, SKY130). So capacitances may
differ by 0.01 fF plus 1 %, which still finds the 0.3 fF (2.5 %) by which a
shared tie ring made the StrongARM's outputs differ, and resistances by 1 ohm
plus 2 %. A test extracts a mirrored pair and finds no difference, and one
with a 5 µm wire on one drain and finds it. The test runs for every block
with a layout, also one that is known to fail post-layout, and passes
trivially without symmetric or mirrored pairs, or matched groups, which it
compares too. Sweeps report it too, in column `sym`. The StrongARM drawn
with rows failed it at first: its latch's outputs crossed once, on two
tracks at different distances from the vdd
rail, which gave them up to 16 % different capacitances to vdd and to vss
(all else matched within 0.011 fF and 0.17 %). With the outputs crossing on
four tracks (see "Nets that cross the axis"), it passes, as do the
preamplifier, whose inputs and outputs both cross, and the pictures with
crossings in `rows_check_test`. The OTA failed it at first, for another
reason: `out` has no mirror image, so its pin column went where its
terminals are, a column pitch outside `inn`'s, with nothing beside
`inp`'s, and took some of `inn`'s field: `inn` had 7 % less capacitance to
vss than `inp` (0.24 fF on GF180MCU, 0.27 fF on SKY130) and 31 % and 24 %
less to vdd, while the other 68 parasitics compared, the tail's and the
inputs' resistances among them, matched. With `x`'s column and tracks
placed as `out`'s mirror images (see "Two nets without an image that the
picture mirrors only to each other are twins"), it passes, within 0.004
of the tolerance. `known_asymmetries` in `ledare_block` records why a
layout is known to fail the test, and tags it manual, as
`known_postlayout_failures` does the spec test.
*Rejected:* comparing each net's total resistance (the pair test did; it
says nothing about where the resistance is); comparing the geometry (only
parasitics say what the circuit sees, and the routing of nets that cross
the axis isn't symmetric); the resistance from the pin only
(on a net on the axis, its pin is on one side).

**Resistances between terminals come from a sparse factorization of the
net's network.** The symmetry test compares the effective resistance
between two terminals of a net's resistor network with that between their
mirror images. It took the pseudo-inverse of the network's whole Laplacian
(`numpy.linalg.pinv`, a singular value decomposition), whose time grows
with the cube of the network's nodes. Magic's extraction gives a resistor
per contact, and the mirror bank's (`ic/blocks/mirror_bank`) on SKY130,
with gates 8 µm long contacted along their length and four rows of taps,
has 10,172 resistors, 4,279 of them on its gate net and 5,823 on vss: its
symmetry test, a small one (60 s), took 689 s on a loaded machine. Now one
node of the part of the network that the terminals are in is grounded,
which makes its Laplacian invertible, and a sparse LU factorization
(scipy's `splu`) gives the columns of its inverse G at the terminals; the
effective resistance between a and b is G[a, a] + G[b, b] - 2 G[a, b]
(the grounded node's row and column of G are zero). It takes 1.0 s for
the same netlist, with the same verdict on its 410 parasitics. Every
other block's symmetry test, and `check_test` and `rows_check_test`, pass
as before. A test checks it against the pseudo-inverse on random
networks, and against the known resistances of a ladder of 20,000 rungs.
*Rejected:* a larger size for the test (it would still grow with the
cube of the contacts: twice as many, eight times as long); a dense solve
of the grounded Laplacian (still cubic, and 128 MB for a net of 4,000
nodes); merging resistors in parallel, as a contact array's, before
comparing (fewer nodes, but a pass over the netlist that the comparison
doesn't need, and long wires would still be many nodes).

**A cell's transistor fingers are recognised from its shapes.** The checks
of matched groups (proposals/matching.md) measure fingers: where each
member's are, which way their current flows, how much diffusion is
beyond them, which wells are near. `fingers.py` finds every MOSFET finger
of a finished cell and of the cells placed in it from what `cell.proto`
already says: a `diff` shape without a net is a channel, the `poly` that
crosses it, past it on two opposite sides, is its gate and says which way
it runs, and the `diff` shapes that touch its other two sides are its
source and drain; the MOSFET of the cell's module with that gate and
those two nets is its device. With each finger come the side its source
is on (left or right of a gate along y, below or above one along x; none
for a device whose source and drain are one net), the run of diffusion it
is in (diffusion as wide as the channel, joined along its length, which
gives its SA and SB), whether it is in an n-well, and the pieces of the
n-wells' outline within 20 µm, nearest first. A placed block's fingers
are found among its own cell's shapes, with its module's nets, and named
by their path (`X1/M1`); their diffusion and wells are anyone's, as a
parent's shapes beside a block's rows change them. A channel whose gate
and nets are no device's, or two devices' (parallel devices on the same
nets, whatever their polarity or cell; LVS merges those of one cell and
length), is an error, and so is a device with other than its fingers
times its multiplier: the matching rules would otherwise measure members
with fingers missing. The rows' own dummies,
when a plan can draw them (proposals/matching.md's step 6), are to be
reported by the layout, and taken as such. Its tests check, on
`testing`'s pictures, on the 800 random pictures of the rows engine's
golden test that can be laid out (`testing.random_pictures`, which both
tests draw), and on `rows_check_test`'s layouts, that each device has
the fingers that the rows drew, with their sources where the rows' flips
put them and their runs of diffusion where the rows share it or leave a
gap, each run ending as far beyond its outer gates as the rows draw it;
or, where two devices are on the same nets, that the error names them.
They also check transistors drawn with shapes, gates both ways, and
blocks placed mirrored and turned by quarters, and beside a parent's
diffusion and wells.
*Rejected:* the rows engine's own account of what it drew (`DrawnRows`,
`Layout.drawn`), which would trust the code that the checks check, and
miss transistors drawn with shapes and what a parent draws over or
beside its blocks; finding each finger's gate and nets among the shapes
of every cell at once, with nets named as in the top cell, as `finish`
checks connections (a finger's device is its own module's, which its own
cell's nets name); telling parallel devices apart by order (a guess
that would put a ratio's fingers in the wrong member without saying so),
or by implant and well (which tell apart only devices of different
polarity or cell, which no block has on the same three nets, and no
group may hold together); the n-wells' rectangles for their outline (a
well drawn as several rectangles has edges inside it that are none).

**Every block's golden test recognises its layouts' fingers.**
`block_golden` runs `fingers` on each layout that it draws, of the
block's parameters and of their variants, the blocks it places included,
and fails, naming the entries, if they aren't the schematic's; the
entries are pinned as before. `--update` writes the golden file all the
same, and names those entries without failing, so that `golden_update`
goes on to the other blocks' files; the test fails until they are fixed.
So the recognition that the matching test relies on is tried on every
block's layout, at sizes that change the fingers' parity and widths,
where the matching test (below) draws only the layouts of the block's
parameters. Every block and variant passes.
*Rejected:* a test per block for the fingers alone (a target in every
block's package, which the matching test would replace); the rows
engine's test pictures only (blocks place blocks, put passives beside
rows and draw rows that no test picture has); `--update` failing for
fingers that aren't the schematic's too (`golden_update` would stop at
the first such block, and leave the later blocks' files as they were).

**A layout's matched groups are measured by a test per block and PDK,
from the drawn cell.** `:<block>_<pdk>_matching`
(`ic/ledare/layout/matching.py`) draws the layout in process, as the
golden test does, so it needs neither PDK files nor extraction and takes
about a second; recognises the cell's fingers (`fingers.py`); and
measures each group of transistors of the block's module by every rule
of its level, with the tolerances of proposals/matching.md: unit devices,
gate direction and distance (minimal); current direction,
interdigitation, dummies, the same diffusion lengths and the same metal
(moderate); common centroid, dispersion, compactness, the same well
edges and no unrelated metal (precise). Its `MatchingReport`
(`verification.proto`) has each rule's value, limit and verdict, what was
measured in words, and the highest level that each group meets; the test
prints the rules that fall short. Groups of resistors, capacitors and
instances are listed as not checked until they have rules of their own.
On today's blocks, with the groups that proposals/matching.md assumed
added to their modules by a scratch probe, the test gives the verdicts of
the proposal's probe on all 94 groups and PDKs that it measures, and its
numbers, in 1 to 85 ms per layout: the current mirror's diffusion
lengths 66.5 and 68.1 % apart (GF180MCU, SKY130), the low-offset OTA's
quads' centroids 0 µm apart and its plain pair's 20.2 and 84.5 µm, the
mirror bank's bank 29.7 % apart on diffusion lengths, the folded
cascode's input pair 14.7 % of its gate area under other nets' columns.
Where the proposal left a choice open: no unrelated metal counts other
nets' metal on every layer at once, as metal over a gate couples to it
whatever its layer (the probe took the worst layer, which on today's
blocks gives the same numbers, all of it being on `m3`), and names each
member that has any with the nets over it, as a pair's halves under
different nets couple to them unalike; the metal is every conductor that
can lie over a channel: SKY130's local interconnect, `li`, its wiring
layer below `m1`, then `m1` to `m5`, and MIM capacitors' top plates, a
sheet of metal that a capacitor array can put over transistors; a dummy,
which compactness lets into a group's array, is a MOSFET whose source
and drain are one net and whose gate is on its bulk, as the mirror bank's
`MD` was, or one that the layout reports, as the rows' own dummies are
since proposals/matching.md's step 6; the well-edge sum is averaged over
each channel at 5 × 5 points; and centroids within 10 nm of each other
are interdigitated whatever the group's extent, so that a group in one
row passes along y.
A value is in its rule's own terms: micrometres for distances, percent of
a mean or of the gate area, a fraction of the group's extent for
interdigitation, a number of fingers for dummies and gate direction. A
sweep's `match` column counts the rules that the groups fall short of
(sweeps.md).
*Rejected:* measuring the golden test's variants too (the golden test
recognises their fingers already, and a block lists its shortfalls for
its parameters); the rows' account of what they drew, or failing
`Layout.rows` for a picture that falls short (proposals/matching.md's
"Rejected"); a test target per rule (thirteen per block and PDK for what
one report says); the worst layer for no unrelated metal (other nets'
`m3` over half a gate and `m4` over the other half would pass); the
routing metals alone (`li` over a gate is as near it as `m1`, and a MIM
plate covers more of it than a wire does).

**A placed block's groups are measured in the parent, and a shortfall
is the block's only where the block's own test draws the cell placed.**
A parent's wires run over the blocks it places, and its diffusion,
transistors and wells can come beside them; and a parent places a block
at sizes of its own, which the block's own matching test, drawing only
the block's parameters, never sees (the buffer's second inverter is three
times as wide as the inverter's). So the matching test also measures the
groups of every block placed in the cell, by every rule of their levels,
named by the instance's path as `Cell.flat` gives it (`X1:M1/M2`,
`X1/X3:M1/M2`), with their nets as the parent names them. A rule that
such a group falls short of is the placed block's (`inner`), and not
counted, only if the cell of the parent's instance that holds the group,
one level down (X1's for `X1/X3:M1/M2`), is one that its block's own
matching test draws, and the group falls short of the rule there, by
itself, by as much: no quantity that the verdict depends on is larger in
the parent beyond rounding (the value; each layer's spread for the same
metal, each member's share for no unrelated metal, the other devices'
fingers in the array for compactness). That test reports it then, and
the parent's `known_mismatches` can't list it. A shortfall that the
parent's shapes add to, or of a block placed as a cell that no test of
its own draws, counts against the parent, which lists it if it is on
purpose. So a level of a hierarchy reports what its own shapes and sizes
add, and what no other test sees. To know which cells blocks' own tests
draw, `ledare_block` gives each block's library its layout generator and
parameter files as data (`_block_params`, which adds nothing to the
runfiles of what uses the library), and each matching test, in a file of
arguments, those of every block that its library depends on, which an
aspect gathers (`_matching_tested`); the test draws those whose module is
placed in the cell and compares cells by their fingerprints. A test
places a block of two transistors drawn side by side twice, as the cell
its own test draws, with an `m4` wire over one member of the first: that
group falls short of the same metal and of no unrelated metal in the
parent, and both fall short of four rules by themselves, which are their
block's; a wire over a member that a column of the block's own already
crosses makes both metal rules the parent's; and placed as another cell,
every shortfall is the parent's. `ic/ledare/known_failure_test`'s
`mismatched_parent` places the `mismatched` block under a wire of `b`
across its gates, and lists only what the wire adds (the purity lint lets
the framework's test blocks import each other, as it lets `ic.blocks`).
*Rejected:* only the rules that a parent's shapes can change, the rest
being the block's own test's, as proposals/matching.md proposed (a block
at sizes that no test of its own draws can fall short of any rule:
current direction depends on the fingers a place); leaving to the
block's test whatever the cell one level down falls short of by itself,
whatever cell it is (the same: at other sizes, no test would report it);
comparing verdicts rather than quantities (a parent's wire over a gate
that a column of the block's own already crosses would never count);
every shortfall counting in every parent (a block placed as its own test
draws it would have its shortfalls listed again in every BUILD file up
the hierarchy); comparing with the group's own block's cell rather than
the instance one level down (what a block between adds would be reported
again by every block above it); when the cell one level down isn't one
that a block's test draws, comparing with the nearest cell further down
that is (the report would have to say which; so this cell's test reports
such shortfalls again, and its block lists them); the parameter files in
the runfiles of the blocks' libraries (every spec test that uses a block
would rerun when one changed).

**Shortfalls are listed by PDK, group and rule, and the matching test is
strict both ways.** `known_mismatches = {"sky130A": {"M1/M2":
{"dummies": "why"}}}` in `ledare_block` lists the rules that a layout
falls short of on purpose, with why; a group is named by its members in
any order. The test passes if the rules that fall short are exactly
those listed, and fails, naming each, if another one does, if a listed
one doesn't, or if an entry names no group, a group that isn't checked,
a rule that isn't measured for its group, or no reason (an empty reason
would list nothing, and `ledare_block` fails on one first). Unlike
`known_asymmetries`, the test isn't tagged manual, so a listed group's
other rules stay checked: the low-offset OTA can list its quads' dummies
and unrelated metal, and drawn as a plain pair it still fails, on common
centroid. The entries reach the test as arguments,
`--known=<group>|<rule>|<why>` (`known_mismatches_args`), quoted for
Bazel's splitting of `args`, with `$` doubled for its make variables.
`ic/ledare/known_failure_test`'s `mismatched` block, a precise pair drawn
side by side, lists its four shortfalls, one with `$`, `|` and `'` in its
reason, and passes; `known_mismatches_test` there gets the same
arguments and checks that they parse to the reasons as written.
*Rejected:* `known_asymmetries`' form, or a list by group only
(proposals/matching.md's "Rejected"); a file of shortfalls beside the
BUILD file (the BUILD file is where a block records what it is known to
fail, and a file would need a format and a target of its own); a file of
the entries, written from the BUILD file's dict by a rule and given to
the test as data, which needs no quoting (a rule per block and PDK for
what the macro can put in the test's `args` itself; the blocks that the
test needs to know as drawn by their own tests come in a file only
because an aspect gathers them, which a macro can't); the entries as JSON
in one argument (Ledare has no JSON formats, and the argument would still
need quoting).

**The symmetry test compares the members of matched groups, by their
wiring at the block's operating point.** For each matched group of
MOSFETs in the block's own module, the symmetry test compares its members
by the parasitic rules of the group's level (proposals/matching.md, "From
the extracted parasitics"), also in a block without pairs, where it used
to compare nothing (the current mirror). It compares two members on each
net that they share, every member's gate or one of every member's source
and drain. From moderate up, the same drops: each member's mean, over
its fingers in the extracted netlist, of the potential of its terminal
on the net, with every device's current at the block's operating point
(above) flowing into the net at its terminals and out at the net's pin,
which stands in for where a parent connects it (a net without a pin has
currents that add up to zero, so any node will do). Two members of n_a
and n_b unit fingers may differ
by sigma * sqrt((1 / n_a + 1 / n_b) / 2) / 10, a tenth of the random
spread of their gate voltages' difference, where sigma is that of two
unit fingers, each diode-connected and fed the members' current per
finger, over 100 Monte Carlo samples of mismatch at the nominal
condition: an offset a tenth of the random one widens the offset's spread
by half a percent. The drops compare members that are each other's
mirror image too. The net that they share is then its own image, whose
pin the pairs leave out, as it is on one side where a parent connects
it; so the pairs compare the resistances between the members' terminals
and other devices' on it, but never the members' drops to the pin, where
the current that a mirror load's sources draw from the supply comes in.
With 300 ohms to one of an OTA load's sources and 3 to the other, the
pairs find nothing, and the drops find the sources 3 mV apart at 10 µA.
At precise, the same coupling too: each member's drain's capacitance to
the net per unit finger, within the capacitances' 0.01 fF plus 1 %; a
member whose drain is on a net that the members share is left out, as a
diode's is, on the gates' net, whose capacitance is every member's
gate's; and two members that are each other's mirror image are left to
the pairs, which compare the capacitances between their drains' nets and
the net within the same tolerance, unless the mirrored pairs give one of
those nets no image (`x` and `out` of an OTA). Groups of resistors,
capacitors and instances are reported as not compared, as is a group
whose members are in parallel, which the extracted netlist can't tell
apart. The drops aren't computed without an operating point, or with the
members off at it, below 1 nA a finger, where no current sets them: the
test then fails unless `known_mismatches` lists them (see "A spec names
its block's operating point"). The report lists every group, with each
rule's number of comparisons, the worst of them and those over their
limits, and sweeps count, in their `sym` column, the rules that groups
fall short of (`1 short`) and those that a block leaves unchecked
(`1 unchecked`), and show `-` where nothing was compared. With the groups
that the blocks' authors would declare (step 4 of the proposal is
theirs), it gives the proposal's measurements on both PDKs: the current
mirror's members' sources 4.3 and 58 µV apart at 5 µA a finger
(GF180MCU, SKY130), within 317 and 293 µV, two units being 5.18 and
4.78 mV apart at one sigma; the mirror bank's reference's sources 10.4
and 21.4 µV above `outc`'s, within 74.6 and 76.3 µV, and `outd`'s gates
6.0 and 2.3 µV above the reference's; and its outputs' drains 0.282,
0.281, 0.317 and 0.391 fF per finger to `ibias` on GF180MCU, 0.596,
0.595, 0.619 and 0.598 fF on SKY130, which fall short of the same
coupling, as their capacitances to `vss` per finger do (0.76 to 0.28 fF
on GF180MCU, as `outd`'s 16 fingers have little more wiring than
`outa`'s 4). The groups of mirror images that the proposal assumes are
far within the drops' limits: the OTA's load's sources 0.06 and 1.6 µV
apart on `vdd`, within
170 and 215 µV, and its input pair's 0.13 and 0.53 µV on the tail; the
low-offset OTA's, the preamplifier's, the folded cascode's and the mirror
bank's unit outputs' at most 0.14 µV. The same coupling finds two of
them short where the mirrored pairs give a drain's net no image: the
low-offset OTA's input pair, its drains 0.133 and 0.211 fF per finger to
the tail on GF180MCU (`x`, `out`), 0.123 and 0.594 fF on SKY130, and the
folded cascode's load M9, M10, its drains 0.520 and 0.252 fF per finger
to its gates' net `x`. With groups, the test takes seconds on GF180MCU
and up to about 80 s on SKY130 (2 to 13 s, and 29 to 78 s, for the two
mirrors on a shared machine), most of it the Monte Carlo, one for each
unit and current per finger, so it is medium.
*Rejected:* a limit in ohms, as the pairs' 1 ohm plus 2 % (a pair's mirror
images can be wired alike, so that a difference beyond the extraction's
asymmetry is a layout to fix, but a ratioed group's members can't be:
the current mirror's 11.1 ohms on SKY130 would fail at 55 µV, a fiftieth
of its members' random offset, and a group at 1 mA a finger would pass at
1 mV); leaving the drops of members that are each other's mirror image
to the pairs (they never compare those members' drops to the pin, so an
OTA load's sources could be any distance from the supply's pin; what
they do compare, the resistances to the other terminals, is part of the
drops, so a difference there may be reported by both, each under its own
limit); another reference than the pin for such members, such as a point
on the axis (the extracted netlist has no coordinates, the pin is what a
parent connects, and today's pins put the members within 1.6 µV of each
other); comparing a placed block's groups again in its parent's test,
with the parent's wiring (the block's own test compares them, with its
pins standing in for the parent's connections, and no block places one
with groups of MOSFETs yet); comparing a member's terminals on a net
whichever they are (a cross-coupled latch's drain against its partner's
gate says nothing about how they match); leaving a diode out of its
gates' net only (on the sources' net, its drain's capacitance is that of
every member's gate: 18.5 fF per finger in the mirror bank on GF180MCU,
against its outputs' 0.28 to 0.76 fF); a mismatch coefficient per
device cell in the PDK's descriptor instead of the Monte Carlo (the
spread of a gate voltage
depends on the bias as well as on the device); the extracted netlist's
operating point (no easier to read, and the random spread that the drops
are held against is the schematic's); a test of their own for the
groups' parasitics (the symmetry test has the extracted netlist, the
networks and their factorization).

**The symmetry test reads the parasitic rules of `known_mismatches`, and
the matching test the others.** `known_mismatches` lists the parasitic
rules as it lists the geometric ones (see "Shortfalls are listed by PDK,
group and rule" above), and with them what the block leaves unchecked
(the drops, without an operating point): `{"sky130A": {"M1/M2":
{"same coupling": "why"}}}`; a group is named by its members in any order
(`M6/M5` is `M5/M6`, M9 before M10). `ledare_block` gives its entries
for the parasitic rules, "same drops" and "same coupling" (named as the
matching test names its rules, in lower case: "same metal"), to the
symmetry test, and every other entry to the matching test, each as
`--known=<group>|<rule>|<why>` (`known_mismatches_args`); so a misspelt
rule reaches the matching test, which names it as no rule of either
test's. The symmetry test passes if the groups fall short of, or leave
unchecked, exactly those: it fails, naming them, on a rule that falls
short or isn't checked and isn't listed, and on a listed one that the
group meets, that its level doesn't ask for, or of a group that isn't
compared (of resistors), that the block doesn't have, or of a placed
block's group (`X1:M1/M2`), which its own block's test compares. Its
output gives each listed rule's reason. A shortfall of matching is often
a trade-off that lasts, so the test keeps running, and the block's other
groups and rules stay checked. The blocks of `ic/blocks` list theirs
since they declared their groups (see "Blocks declare their groups at the
levels their targets ask for" below): the mirror bank's bank, the
low-offset OTA's pair and the folded cascode's mirror the same coupling,
and the clocked comparators their groups' drops, unchecked.
`ic/ledare/known_failure_test`'s `mismatched` block, a
precise pair whose halves, side by side, couple their drains
unalike to the source that they share, lists the same coupling with its
four geometric shortfalls, and the same drops, which it leaves
unchecked, as its spec names no operating point; so `bazel test //...`
checks that each test gets its own entries from one dict. A temporary
group on the current mirror, listed as falling short of the same drops
with a reason holding `'` and `$`, failed its GF180MCU test as it
should, naming the rule that it meets, with the reason intact;
`check_test` runs the test so, with a spec that names an operating point
and one that names none.
*Rejected:* `known_asymmetries`' form, by PDK only, with the test tagged
manual (a block that accepts a shortfall would leave its other groups
unchecked for as long as it keeps it); by group only (a listed group's
other rules would go unchecked); every entry passed to both tests, each
ignoring the other's rules (neither could then tell a misspelt rule from
the other test's); a dict of its own for the parasitic rules (a block
would list one group's shortfalls in two places, under two forms, though
both tests hold the group to the same level); the proposal's names, "the
same drops" and "the same coupling" (one dict would name rules in two
forms, and the matching test's departures from the proposal had already
named these two `same drops` and `same coupling`); rejecting a listed
rule that isn't checked (a clocked comparator could then neither name an
operating point nor pass).

**Blocks declare their groups at the levels their targets ask for, and
list what their layouts fall short of, each with why.** Every block whose
transistors must match declares them (the current mirror, the three OTAs,
the preamplifier, the StrongARM, the double tail, the mirror bank and the
folded cascode; the capacitor array and the divider have declared
theirs since groups got levels), at the level that the group's role
and the block's target ask for, the spec's limits or a use the block is
drawn for: precise for comparators' input pairs, the low-offset OTA's
pair and load, the folded cascode's pairs that make its offset, and the
mirror bank's array, drawn for a DAC's sources as well as for the bias
that its spec covers; moderate for the input pairs and loads of
amplifiers whose spec limits the offset that their mismatch makes (the
base and the fast OTA's), latches, loads, ratioed mirrors (among them
the folded cascode's that set its sinks' current against its tail's)
and switches whose mismatch is a fair part of an offset; minimal for
tail and bias mirrors that set only a current, cascodes and reset
switches. Each README's "Matching" says why each group has its level and
what its layout meets. The layouts are as they were: what they fall
short of is in `known_mismatches`, rule by rule, with a reason of its own
(which nets' columns, which end of which run of diffusion, which picture
would meet the rule and what it cost), and every matching test passes.
The parasitic rules of step 5, which came before this step, hold the
groups too: the spec of each block with a DC operating point names the
one that its tests simulate (`operating_point`: the current mirror at
10 µA in, the OTAs as the followers that `test_operating_point`
measures, the preamplifier with its inputs equal, the mirror bank at its
reference current, the folded cascode with its output where it idles),
at which every group's drops are within their limits, the folded
cascode's MB1 and MB2 nearest (199 of 262 µV); the clocked comparators,
which have none, list their groups' drops as unchecked; and three groups
fall short of the same coupling, as step 5 measured them: the mirror
bank's bank, whose outputs' drain wiring is about as long whatever their
fingers, the low-offset OTA's pair, whose drains `x` and `out` the rows
put at different distances from the tail, and the folded cascode's
mirror M9, M10, with `x` beside one's drain and `out` beside the
other's. Every symmetry test passes.
Of the 57 groups and PDKs, the 17 minimal ones meet their level and none
of the 24 moderate or 16 precise ones does: dummies are missing in every
block but the mirror bank, whose dummies are the schematic's, and some
not only at a row's end; other nets' columns cross 15 of the 16 precise
cases' gates; the OTAs' moderate pairs and loads and the StrongARM's and
the double tail's input pairs are plain pairs; mirrored single fingers
face opposite ways; and a ratioed mirror's ends have shorter diffusion.
proposals/matching.md's steps 6 and 7, dummies and gates clear of
columns, are what most of the entries wait on.
*Rejected:* levels lowered to what the layouts meet (the tests would pass
and say nothing of what a layout lacks, and steps 6 and 7 would have
nothing to show), such as the fast OTA's pair and load minimal because
its plain pairs keep `x` and `out` short for its bandwidth (its spec
limits the offset that their mismatch makes, 23.8 of 30 mV on SKY130,
and the reason why its layout falls short belongs in `known_mismatches`);
changing the pictures in the same change (what is drawn, the post-layout
results and the READMEs' measurements would change with it, and a
picture is a trade-off that a sweep compares, as the StrongARM's and the
double tail's were); one reason per rule for every block (a rule falls
short for different reasons in different groups, a missing dummy at a
row's end, at the axis or beside fingers of another width, and the
reason is what tells a reader what would fix it); one change per block,
as proposals/matching.md planned (the same declarations and reasons nine
times over, reviewed more easily together); the drops listed as
unchecked in the blocks that have a DC operating point, rather than
named (a spec that could name one and doesn't is what the symmetry test
fails, so that a forgotten one shows, and the benches build the
testbenches already).

**A row's dummies are a statement of its plan: fingers at its outer ends,
tied to its bulk, which the layout reports for LVS and the checks.** The
matching test's dummies rule asks that every finger of a moderate or
precise group have a gate beside it on both sides, and the only dummies
were the mirror bank's MD, a schematic device that the picture named at
its rows' ends, with a parameter that only the layout needs, its gate a
net that the rows routed and that steered their turning (its finding 2).
proposals/matching.md's step 6 makes dummies at a row's ends a plan option,
on which proposals/groups.md's step 8 (rows of dummies around an array)
builds. A plan's `Transistors(..., dummies=n)` (plan.proto's `uint32
dummies = 4`, 0 for none) puts n dummy fingers at each outer end of the
row's diffusion, each half's outer end in a mirrored row, so that the
halves stay mirror images; a block writes it as `row("M4 M4 | M4 M4",
dummies=1)`, and an edit as `plan.with_row(k, dummies=1)`; `row`,
`with_row` and `to_proto` refuse at once, with their line, dummies that
aren't a whole number from 0, and validation a plan that has them, with
the row's line (stage 1). The generator keeps a row's dummies and never
adds any: choosing them from a group's level would change every block
drawn from such rows, a decision of its own, with measurements across
blocks. Zero is what every row meant before, which the library's contract
fixes, and proto3 leaves it out, so a plan without dummies is stored in
the bytes it was, and every golden hash held, the blocks' and the rows
engine's; the rows engine's golden test pins six of its pictures with one
and two dummies at each end of every row on both PDKs, 24 new entries.

The library's rule, as the field draws dummies: a dummy is a finger of the
end finger's width and length, so that the end gate has a poly neighbour
of its own length and its diffusion runs on, sharing the end finger's
outer region; its sources and drains are on that region's net, so that it
conducts nothing; and its gate is on the row's bulk, so that it is off.
The region it shares with the end finger is sized as between any two
neighbouring groups on different gates, since their gates are on different
nets and their heads apart: the row's pitch, as between a group's own
gates, where the heads allow it, and longer where a head reaches past the
gates it joins (a head is a contact and its enclosure, 330 nm long on
sky130A, against a single 150 nm gate). So the dummy is at the row's pitch
on gf180mcuD and on sky130A for gates of 300 nm and more, the mirror
bank's 8 µm units among them, but at sky130A's 150 nm, where a head
reaches 90 nm past a single gate, it is 300 nm from an end group of two
fingers or more and 390 nm from one of a single finger, against the row's
280 nm (two dummies, whose head spans both, are 280 and 300 nm from them);
`drawing_test` pins those. Its own regions get no terminal: a strap on
`m1` across the tops of their pads joins them to the shared region's.
Where a row ends on its bulk, as the mirror bank's units' sources do,
every terminal of the dummy is on the bulk, and its head is tied where it
is, on `m1` round the row's end below the diffusion to its outermost
region: the dummy needs nothing routed and adds no terminal to the row.
Where a row ends on another net (an input pair's tail, a load's output)
the dummy's gate is a terminal on the bulk, routed as a gate is, to the
bulk's rail if it faces a tap row of it and to the bulk's track otherwise,
which counts when the rows are turned; the dummy loads the net with its
junctions and its gate's overlap. A row with dummies prefers to end on its
bulk: of the flips that share diffusion as often, counting the axis as
shared wherever the net there is its own image (and so its image's), the
one with the most outer ends on the bulk. Without that the mirror bank's
rows ended on their outputs' drains, as the flips' old preference for a
source at the axis put the units' sources there, and every dummy's gate
was routed. So a row may end on its bulk only because it has dummies, and
its terminals then differ from what they are without them (the mirror
bank's top row ends on `outd` without dummies and on `vss` with them).
Rows without dummies keep the old preference, so nothing they draw moved.

The layout reports the dummies, as the schematic doesn't have them: the
rows give them (`DrawnRows.dummies`, those of one size on one set of nets
as one MOSFET with their fingers added up), `finish` names them `dummy1`,
`dummy2`, ..., skipping the module's devices' and instances' names, and
the cell keeps them (`Cell.dummies`, cell.proto's `repeated Device dummies
= 4` in `Geometry`), so that a placed block's dummies come with its cell,
from a cache too. LVS compares the layout with the circuit as drawn: the
schematic's netlist with each cell's dummies added to its module's
subcircuit (`dummies.netlist`), which `ledare_block`'s layout writes from
the cell, beside the cell as data (`<block>_<pdk>_cells.binpb`). LVS then
checks the dummies as it checks every device, by their connections and
sizes, in the netlist that Magic extracts, which stays as extracted; it
needs nothing of the PDKs' netgen setups; and post-layout simulation has
the dummies from extraction, as what they are, devices that stay off and
load the nets they share. The extraction's names check takes an extracted
device on a reported dummy's nets as that dummy, through the instances'
connections in a placed block, and reports a dummy that isn't extracted
and a device that is "no schematic device or dummy". The fingers'
recognition takes a channel on a reported dummy's nets as a dummy finger
(`Finger.dummy`), dummies on one set of nets told apart by their size,
and checks each dummy's count as it checks a device's; the matching
test's dummies rule counts their gates as neighbours, its diffusion
lengths their diffusion, and compactness lets them into an array as it
does the schematic's. The places of a block's fingers for simulations
under a gradient (`places.py`) leave dummies out: the schematic has none
to shift before layout, and after it the device in a dummy's channel
must be that dummy, on its nets, and stays as it is, off. `finish`
checks them from the drawn cell (`techniques.undummied`): each row of
transistors has as many at each outer end of its band as its plan
states, none where it states none: the outermost fingers, their gates on
the row's bulk, their diffusion of one net, the innermost sharing it with
the next finger in, which is the end device's, with its gate and its
source and drain. `rows_check_test`'s new cases, rows that end on their
bulk, rows that end on other nets, and rows of one finger that end on
the bulk at one end and on a drain at the other, mirrored and not, with
one and two dummies at each end, pass DRC, LVS and the names check on
both PDKs, and the mirrored ones the symmetry test.

Dummies at a row's ends don't reach every diffusion end that the rule
finds: at an axis where the halves' nets differ (the StrongARM's NMOS
latch, the low-offset OTA's load on GF180MCU, a quad of a finger a
place), and beside a neighbour of another width (the double tail's pair
beside its tail, the StrongARM's PMOS latch on GF180MCU). Those stay
listed in `known_mismatches`. And no block but the mirror bank chooses
them yet: with a dummy at each end of every row (a scratch probe on the
blocks' parameters), the current mirror's row, which ends on `vss`, meets
the dummies rule and brings its diffusion lengths from 68 to 30 % apart
on SKY130 (−5.8 % to −1.5 % of the ratio, by proposals/matching.md's
measure), but its cell is 31 % larger, past its area limit of a quarter
more; the OTAs', the Miller OTA's, the preamplifier's, the comparators'
and the folded cascode's rows end on tails, drains and bias nets, so
their dummies' gates are routed, which turns rows otherwise in all of
them but the low-offset OTA and the folded cascode, and the cells are
3.3 to 51 % larger (the Miller OTA's 3.3 % on sky130A and 3.4 % on
gf180mcuD, the others' 8 % or more). Each is a trade-off for a sweep
after layout, which the blocks' `known_mismatches` now say.
*Rejected:* a dummy whose head is off its gate's centre, on the side
away from the end finger, or above the diffusion, so that the region it
shares is always the row's pitch (off-centre, it gains 20 nm beside an
end group of two fingers or more on sky130A at 150 nm, and leaves 300 nm
beside one of a single finger, whose own head reaches towards the dummy;
above the diffusion, it sits among the sources' and drains' straps, a
geometry that no row has had through DRC; and the difference is that
between any two groups on different gates in the same rows); a dummy's
gate on its own sources' and drains' net, so that every dummy is tied
where it is (on another net than the bulk its gate
would load that net with its channel's capacitance to the bulk, and the
matching test, as practitioners, takes a dummy to be off by its gate on
the bulk); a dummy's outer region on the bulk, as the field ties a dummy
that stands apart (beside a region on another net, it would be an off
transistor from that net to the bulk, leaking, more so when hot, and a
terminal of the bulk on the row's other side); its outer region left
without contacts (a net of one terminal, which LVS and the names check
flag, and a node that charges); every dummy's gate routed, as MD's was
(the dummies would steer the turning where they need not: the mirror
bank's rows turned by MD's gates are what it chooses now by stating its
turning, and the in-place ties give the same results); dummies shorter
than the end finger (less area, but a gate pitch and a diffusion's
stress that differ from the row's, as the mirror bank's finding 11
measured; a later option, as the field draws dummies like the devices
beside them); naming a dummy by the device beside it (two ends of
different devices on one set of nets would be two names for parallel
devices); the dummies in the schematic, as MD (a part and a parameter
that only the layout needs, simulated before layout); netgen told to
ignore them (its setups are the PDKs', for every block; ignoring devices
whose terminals are all on one net would leave out those at a row that
ends on another net, and hide a device drawn there by mistake); removing
them from the extracted netlist before LVS (LVS would no longer compare
what Magic extracted, and post-layout simulation would need its own
netlist); marking them in the GDS (neither Magic nor netgen reads such a
mark, and the cell's data is where Ledare keeps what a layout drew);
reporting them only in `Layout.drawn` (a placed block comes from a
cache as a cell, and a parent's LVS needs its children's dummies).

**The mirror bank's dummies are the rows', with each pair of rows turned
to face each other.** Its dummies were MD, a schematic transistor that
its picture named at the ends of its six rows, all its terminals on
`vss`. Its parameters now choose them (`dummies`: `SCHEMATIC`, MD, the
default, or `ROWS`, `row(..., dummies=1)`) and how the rows are turned
(`turning`: `OPEN`, the engine's; `PAIRS_FACING`, each pair of rows
between two tap rows facing each other, as the engine turned them for
MD, whose gates on `vss` reached the tap rows' rails; or
`SOURCES_TO_TAPS`, every row's sources and drains towards its tap row,
as its README's picture wanted); its schematic's drawing has MD only
when they choose it. A sweep through layout, DRC, LVS, the matching test
and the spec after layout compared MD and the rows' dummies with each of
the three turnings, on both PDKs. All pass, and all fall short of the
same matching rules; the diffusion lengths are as far apart in all four,
the dummies being of the units' length, and the dispersion grows as the
rows come closer together (104.9 % with MD and with the pairs facing on
gf180mcuD, 105.3 % turned by the engine and 108.5 % with the sources to
the taps; 110.4, 110.5 and 112.8 % on sky130A). With the pairs facing, the
rows' dummies draw MD's layout but for the dummies' ties, and give what
MD gives, within 1 ppm of each ratio's weight after layout, with the
same dispersion, spreads, drops and coupling, in the same cell: their
ties on `m1` replace MD's gate straps, which carry no current. Turned by
the engine, which the rows' dummies no longer steer, the outer pairs'
sources go to the tap rows' rails and the reference's pair faces
itself, for a cell 3.9 % smaller on gf180mcuD and 3.4 % on sky130A, but
with the reference's sources above the outputs', so that `outc` and
`outd` move 1.9 to 3.3 times as far after layout (up to +454 ppm on
gf180mcuD and +569 ppm on sky130A, against +165 and +305 ppm). With
every row's sources to its tap row, the cell is 7.8 % smaller on
gf180mcuD and 6.9 % on sky130A, and on gf180mcuD the ratios move least
(`outd` by up to +109 ppm), but only through the extraction's tie of the
tap rails' middles through the substrate, at 0.072 Ω each: with those
ties at 1 kΩ, the order of the substrate between two rails, the README's
finding 1 measured the same turning (with MD) moving `outd` by up to
+513 ppm, against +178 ppm with the pairs facing; on sky130A, whose
extraction has no such tie, `outd` moves by up to +364 ppm, 1.8 times as
far as with the pairs facing. The parameter files choose the
rows' dummies with the pairs facing: the bank's layout as it was but
for the dummies' ties, without a schematic device and a parameter that
only the layout needs, with the turning that its ratios want stated
rather than left to what dummies' gates steer, and with the ratios that
depend least on how the substrate ties the rails. Its golden hashes
changed with it (its module, and 12 fewer shapes); its README's
"Dummies" has the sweep's figures, and `mirror_bank_layout_test` draws
every choice.
*Rejected:* the rows turned by the engine (3.4 to 3.9 % of the area for
ratio errors two to three times as large, from the sources' drops, in a
bank whose ratios are its spec); every row's sources to its tap row
(6.9 to 7.8 % of the area, for ratios that hold on gf180mcuD only while
the substrate ties the tap rails as the extraction does, and move further
on sky130A); keeping MD (a part and a parameter for the layout alone,
which the same layout no longer needs); MD and `dummy_fingers` removed
from the block (the comparison could not be repeated, and `SCHEMATIC`
keeps its parameter in one place, unused by the parameter files).

**Bazel schedules spec conditions; an action uses one CPU unless it declares
more.** A spec test has one unittest case per method and condition, spread
over eight single-CPU Bazel shards by default (`ledare_block.shard_count`).
Blocks declare expensive methods in `test_schedule`, using
`spec_test(shard_count=..., workers=..., size=...)`: each method gets its
own target, with that many condition shards, each reserving `workers`
CPUs. Other methods remain single-CPU actions. The public spec label is a
test suite containing every group, before and after layout. Explicitly
testing that label still checks every method; stale method names fail at
runtime. This lets block writers balance PVT conditions independently and
keep useful sample parallelism for Monte Carlo statistics and gradients,
without charging their CPU budget to cheap conditions. A statistic still
uses every sample, and a finite difference every paired measurement; their
seeds, limits and reductions are unchanged. Each shard writes its own
partial report, and the datasheet merges groups and shards by block, PDK,
module and netlist, keeping the worst margin and summing counts.

`parallel_py_test(workers=N)` sets `LEDARE_WORKERS=N` and `cpu:N` together;
spec groups, standalone parallel tests and `symmetry_workers` use it.
Nested evaluations share the budget: an inner evaluation runs in its
caller's worker, unless the outer evaluation has only one condition, in
which case the inner one can use the pool. Thus eight workers cannot turn
into sixty-four simulators. PDK conformance keeps twelve gradient workers,
comparator benches four bounded workers, and `check.extract_verified` runs
LVS and PEX concurrently only within the same budget (two CPUs for its
integration tests). Symmetry calibration and expensive statistics use
eight workers where declared by the blocks. The rows checks keep their
four workers and `cpu:4`, and the sweep integration test has two
single-worker variants and `cpu:2`. Increasing a test's size changes its
timeout and memory estimate, independently of its CPU reservation.
CPU reservations inform Bazel's scheduler; they are not OS CPU quotas.
The pinned Bazel resource manager deliberately allows some overallocation
(it checks that 60 % of an incoming CPU request fits, then accounts for the
full request). The action's worker bound still holds. Inflating CPU tags to
compensate would misstate the resources and couple declarations to that
scheduler heuristic, so the tags state the actual worker limit.
Standalone sweeps explicitly choose their own `--jobs` and `--workers`,
outside Bazel's action scheduler. `LEDARE_WORKERS` defaults to one in other
Bazel tests. Each evaluation inherits and isolates its context,
also when serial, so recording and the nested-worker marker stay local.
Type checking, linting, Rust code generation and linking are also capped
at one worker: `TY_MAX_PARALLELISM=1`, a Ruff launcher that sets
`RAYON_NUM_THREADS=1`, `rules_rust`'s `codegen_units=1`, and LLD's
`--threads=1` in both target and exec configurations. Rust's test harness
gets `--test-threads=1`. The BLAS/OpenMP test limits remain in place.
*Rejected:* serializing every sample (would make the large Monte Carlo and
gradient cases substantially slower); sizing every spec action for eight
CPUs (large reservations keep cheap conditions waiting); sharding whole
methods only (a PVT test's conditions would still occupy one shard);
automatically splitting arbitrary statistics across Bazel actions (Bazel
cannot infer their reduction or capture a Python callback; it would need a
new measurement and reduction protocol); changing timeout sizes to cover
oversubscription (doesn't fix resource accounting); declaring extra CPUs
without bounding nested pools (eight workers could still spawn eight each).

**Monte Carlo measurements can be declared build actions, with the complete
statistic checked by a test.** `@spec(measurements=MonteCarlo("measure", n))`
names a pure measurement method and its sampling plan; the test receives
`MeasuredValues`, every sample in sample-number order. A measurement returns
a scalar or a string-keyed mapping of numbers. `spec_test(batches=N)` creates
N independent single-CPU actions with declared binary protobuf outputs,
followed by the method's one-CPU check shards. N is a BUILD choice, not a
worker limit of eight, so local scheduling and future remote execution can
distribute much larger sample populations. Each action constructs only its
own samples. Sessions, rather than individual samples, are distributed
round-robin across batches over all outer conditions: SKY130 loads its
models once per eight seeds, and splitting those seeds between actions
would repeat the whole session. Sample k still has seed k, with no change
to limits, sample counts, ddof or aggregation. The final check validates the
plan/circuit identity, batch coordinates, session ownership, and complete,
unique sample coverage before applying the original statistic. Expectations
inside measurement methods are errors: only checks record expectations.
Simulation exceptions fail their build action, allowing retries instead of
caching an error as a successful sample artifact. A hermetic timeout launcher
bounds each batch, killing its process group on expiry or cancellation;
Bazel filters `timeout` out of Starlark execution requirements, so declaring
that key does not bound an action. The launcher waits while the runner does
the work. Each action reserves one CPU and an estimated 512 MB locally.
Runfiles carry the hermetic Python/simulator/PDK tools, and parameters,
extraction and LVS reports are explicit action inputs in the target
configuration. The executable uses the execution configuration. Post-layout
measurements verify LVS before simulating, as the previous runner did.

The OTA variants and mirror bank use this path first, exercising scalar
and keyed results and multiple PVT conditions. Other worker pools retain their correct CPU accounting. Gradients and
symmetry calibration move to build actions in the following decision. Sweeps evaluate the declared plan in process under their own
worker budget. The cost is that sample simulations are build dependencies:
`bazel build` of the test computes them, and test filters apply afterwards.
The method targets retain useful selection granularity. More batches can
also add startup overhead and empty actions once there are fewer sessions
than batches, so BUILD files choose the granularity.
*Rejected:* serializing all samples (loses useful parallelism); more
in-process workers as the only scaling mechanism (one action cannot span
remote workers); averaging per-batch deviations or checking batches
separately (changes the statistical claim); passing test undeclared outputs
between shards (they are not declared build dependencies); capturing arbitrary
Python callbacks (Bazel's action graph is declared before tests execute,
and callbacks do not declare their reduction); one action per sample without
respecting simulator sessions (duplicates model loading and simulations).

**Gradient cases and symmetry calibration use single-CPU Bazel actions.**
`Gradients("measure")` declares the sixteen cases that `per_gradient` already
uses: both parameters and polarities, both axes and signs. The named method
returns a scalar or keyed values, and the check reduces all cases with
`MeasuredValues.gradient()` or `.gradients()`. These share the existing
callback path's case construction and finite-difference reduction. Case IDs
identify outputs without changing Monte Carlo seeds. The six block gradient
methods use `gradient_test()` instead of eight in-process workers;
outer conditions remain declared, budgets and reference gradients unchanged.
Adaptive simulator calls within a measurement remain sequential. Sweeps
execute the same plan under their explicit worker budget.

Symmetry requires a run-time planning phase: each group's calibration depends
on the currents at the operating point named by the block's spec. A declared
single-CPU action computes those currents and records exactly the distinct
(unit geometry, current per finger) requests that the existing group
comparison makes. It runs that comparison with a collecting sigma callback;
the provisional results are discarded. Request selection depends only on
the devices, currents and extracted connectivity, never on sigma, so this
reuses the existing rules for off and parallel-merged groups instead of
maintaining a second selector. The plan is a binary protobuf bound to the
PDK descriptor, circuit and extracted netlist. The generator/package equality
and extraction naming checks remain in force.

`symmetry_batches` (default one; sixteen for blocks previously using eight
workers) distributes complete simulator sessions across all calibrations.
Each action uses one worker and CPU, with a finite process-group deadline
(`symmetry_batch_timeout`, default 300 seconds, also used for planning).
The generic batch executable depends on the framework and PDK, not block
code; target-configuration inputs and hermetic execution tools are declared.
The final single-CPU symmetry test validates plan identity, batch ownership,
and complete unique seed coverage, computes each full 100-sample standard
deviation in seed order with ddof=1, and runs the original comparisons and
known-shortfall checks. Missing samples and simulation failures cannot produce
a passing or cached-error calibration. Blocks without an operating point or
active calibration requests have empty batches. This adds planning/startup
overhead, but allows different geometries and biases to run concurrently as
well as samples within each calibration. Samples that share a SKY130 session
stay together to avoid duplicated model loading.
*Rejected:* serializing the gradient and calibration simulations (loses useful
parallelism); retaining wide worker pools as the only scaling mechanism
(cannot distribute one action across remote workers); declaring every
possible unit/current in BUILD (currents are simulation results); a separate
group-selection implementation (can drift from the actual symmetry checks);
combining partial deviations or omitting samples (changes limits); splitting
adaptive iterations between actions (later simulations depend on earlier
results); generating Bazel targets after planning (the static batch actions
can read a dynamic manifest without changing the action graph).

**Gradient scheduling defaults come from the framework's case definition.**
Blocks identify a gradient method with `"test_gradient": gradient_test()`;
they need not repeat the number of gradient cases in BUILD. The shared
`gradient_cases.bzl` defines their stable order once, exports it to the Bazel
helper, and writes the typed Python constant consumed by both declared and
callback measurements. The default is one batch per case (sixteen today),
so a nominal-only method gets one case per action. For multiple outer
conditions or different startup costs, `gradient_test(batches=N)` overrides
the grouping while preserving all required cases. The required measurement
population and the scheduling choice are separate. Symmetry calibration is
a different Monte Carlo plan and retains its own batching controls.
*Rejected:* repeating a fixed `batches=16` in every block (duplicates framework
knowledge); a second independent case count in Starlark (can drift from
Python); making all `spec_test` entries batched by default (ordinary methods
have no measurement plan); discovering Python decorators during Bazel
analysis (requires executing block code before its dependencies are built).

**Declared measurements require an explicit Bazel scheduling choice.** A
method with `@spec(measurements=MonteCarlo(...))` or `Gradients(...)` must
choose `batches` or explicitly choose `workers` in `test_schedule`.
`gradient_test()` supplies the framework's default batch count. A value of
one is valid: `spec_test(batches=1)` creates one single-CPU measurement
action; `spec_test(workers=1)` deliberately evaluates measurements in the
check's process. `spec_test` distinguishes an omitted worker count from an
explicit one, while both still reserve one CPU by default. A bare
`spec_test()` or a shard-only override cannot accidentally enable inline
measurements. The macro passes inline permission only to the selected
method's runner when `workers` was explicitly set and there are no batches.

The Bazel runner validates selected methods before loading parameters,
building the circuit, or partitioning tests into shards, so an empty shard
cannot hide a missing choice. The error names the spec, its unscheduled
methods and the BUILD entries to add. Methods assigned to other targets
are excluded from this check. Sweeps and standalone `run_spec` keep their
in-process evaluation path and explicit worker budgets. Callback-based
`evaluate` and nested evaluations retain the existing default of one
worker; no new scheduling requirement applies to callbacks. This catches
forgotten BUILD declarations without forbidding deliberate serial work.
*Rejected:* silently computing declared measurements inline (a forgotten
entry can turn a distributed calculation into an unexpectedly slow test);
requiring multiple workers or batches (serial execution is a valid choice);
requiring batches alone (an explicit in-process worker budget is also a
valid choice); treating every scheduling entry as permission to run inline
(a shard or timeout override says nothing about sample execution);
enforcing the requirement in `SpecRun` or `evaluate` (would also reject
sweeps, standalone callers and legitimate serial nested evaluations).

**Two-track crossings were introduced as an explicit, unused option, measured
before adoption.** `RowsPlan.Crossing.Style.TWO_TRACKS = 2`
(`"two_tracks"`) gives each net one straight `m2` track of its own above
the channel's other tracks, the rising net lower. Four tracks remain
the default and keep their enum value and geometry. Mixed styles stack
by their actual track counts, and the two-track pair's columns need
`Dimensions.axis` from the axis rather than room for the four-track
steps (`Dimensions.twist`). The generator, validation and drawing use
the same column placement, including the groups' keep-outs. The check
from the drawn cell reads each net's highest `m2` across the axis in
its channel and the horizontal metal at those heights and one track
outside them: four tracks have both nets on all four heights, two
tracks each net only on its own axis track. It reads no router track
counts. Random plans mix styles, channels, rising nets, pin choices and
clear groups; DRC, LVS and extraction check a two-track latch and a
mixed-style quad with its columns clear on both PDKs. Sixteen new
golden entries pin the option, without changing an existing entry.

The StrongARM offers `outputs_crossing`, field 12 of its parameters,
of the plan's enum, leaving its parameter files unchanged. Its
`experiments/two_track_<pdk>.textproto` sweeps and its README's
"Two-track crossing experiment" record what the option buys and the
asymmetries it introduces. The gf180mcuD sweep passes every existing
spec before and after layout: the worst decision falls from 695.3 to
653.2 ps, the area from 257.09 to 240.66 µm², and the greatest energy
from 1.508 to 1.468 pJ. Two of 120 parasitics fail the unchanged
symmetry tolerance, both capacitances from the outputs to a supply;
none of the resistance comparisons fail. A decision-based scratch
probe without mismatch, resolving to ±12.5 µV over five corners, three
temperatures and two common modes, finds less systematic offset with
two tracks, although its clock coupling differs by more, 10.89 rather
than 6.07 aF. At tt, 27 °C and a common mode of 0.8 of the supply,
its +237.5 µV becomes -1362.5 µV with only the clock couplings made
equal in the extracted netlist, +1612.5 µV with only the supply
couplings equal, and -12.5 µV with both equal. The supply-load imbalance
partly cancels the clock's effect. Those edited extracts diagnose the
mechanism; they are not physical layouts or new signoff results.

On sky130A both styles also pass the existing specs, but two tracks
take 388.8 rather than 385.6 ps and 0.4108 rather than 0.4034 pJ, for
150.28 rather than 154.83 µm². Its two symmetry failures are again
output capacitances to the supplies. The outputs' closer pin columns
displace the clock from the axis to two columns at ±3.15 µm; its
wiring grows from 4.067 to 6.938 fF and a channel gains a track, while
the outputs' mutual capacitance grows from 1.368 to 1.425 fF despite
the shorter crossing. This is a choice of geometry whose consequences
depend on the circuit and the PDK, not a universally faster default.

No schematic constraint or universal symmetry grade is added. A
`SymmetryPair` says which parts form a circuit symmetry and determines
the net correspondence; a separate `NetSymmetry` with a generic
`STRICT` or `RELAXED` tolerance would describe a different concept
without establishing an electrical budget. Matching's levels select
physical checks, while the extraction already measures the parasitics
here and the circuit decides their effect (proposals/coupling.md,
"Not a level"). The current tolerances remain a useful regression
check, not a claim that every difference within one percentage has the
same cost. Intentional acceptance should be scoped to actual
comparisons, keep all others checked, and leave behavioral budgets in
the spec. The experiment initially left its representation open; !83's
explicit intents and "StrongARM accepts unequal output-to-supply
capacitances through its electrical contract" above now resolve it and
adopt two tracks on GF180. The one-layout-per-hierarchy part of
proposals/rows_scaffolding.md's step 4 is now built separately (see
"A module has one layout within a hierarchy").
*Rejected:* restoring the old packing of crossing tracks with the
channel's other tracks (would compare packing and crossing geometry
together, and leave their order to the columns); changing the default
crossing (would move every existing layout before its block chose it);
loosening the symmetry tolerance globally, or automatically when the
plan selects two tracks (would let the technique change its own
requirement); a new pair of universal electrical grades inferred from
this circuit's passing spec (the measured cancellation contradicts
ranking its imbalances by a common percentage); marking the entire
StrongARM symmetry test manual (would stop checking the other
comparisons); treating its Monte Carlo mean alone as the systematic
offset (30 samples leave random sampling error, and the current
statistic covers only nominal conditions at half-supply).

**Retained extracted-circuit experiments share provenance and measurements.**
The DAC and StrongARM characterization tools use `extracted.from_files` to
bind passing LVS and the extraction fingerprint to the actual GDS bytes.
Their circuit interventions use `extracted.diagnostic`: a distinct module
and subcircuit, an explicit unverified label, and no `* ledare:` metadata
(including device positions). The block owns which elements change; the
framework owns discarding the physical identity. A diagnostic never becomes
a verified extract by presenting the original LVS report. StrongARM retains
its decision-threshold scan and all three capacitor equalizations in a
textproto-driven tool, outside its pure block sources.

`parasitics.capacitances` aggregates extracted wiring capacitors by known
flat schematic nets in farads. Mirror checks and both characterization tools
use it; intrinsic MOS capacitance remains in the device models. Absolute
control-to-bias coupling in the DAC and signed output-to-clock differences
in StrongARM query the same data, without pretending the DAC has mirrored
victims. This measurement primitive implements neither sensitive/aggressor
declarations nor routing policy from proposals/coupling.md. Static supply
loading and swinging-aggressor coupling also remain distinct quantities.
The 25 uV input scan step is resolution, not numerical convergence evidence
or an application offset allocation.
*Rejected:* copying the DAC's provenance/parsing machinery into StrongARM
(would permit their checks to drift); retaining an extraction fingerprint on
an edited circuit (false provenance); treating a diagnostic's electrical
result as acceptance of a layout; deriving a universal capacitance or offset
budget from the measured cancellation.


**StrongARM's deterministic threshold is checked separately from capacitance intent.**
The existing `decision_threshold` scan returns resolved negative and positive
endpoints, widening the bracket for undecided cycles and rejecting absent or
nonmonotonic transitions. `test_systematic_offset` checks both endpoints
against a provisional 1.5 mV regression guard and the half-width against
125 uV over five corners, three temperatures and two common modes, before
and after layout. Monte Carlo and gradient checks remain separate. These
values cover the retained experiment with headroom; they are not an ADC
allocation. The README records source, clock, load, deadline and history
limitations. The behavior check and numerical evidence can be reviewed and
used without the proposed capacitance-balance declarations or bounds.
*Rejected:* returning a midpoint without its unresolved interval (would hide
lost precision); deriving an application offset allocation from the measured
layouts; making the circuit check depend on an intent API (the physical
comparison and the resulting circuit behavior guard different things).

**StrongARM numerical refinement uses the public transient API on extracted
circuits.** Its bench optionally accepts a maximum step and integration
method, forwarding them to the simulator API introduced by !79. The
production default stays trapezoidal with 400 steps per period. Selected
cases exercise both PDKs and crossing styles, the largest GF180 systematic
offset and its cancellation example, and SKY130's widest brackets. They
compare 400, 800 and 1600 steps per period and Gear at 1600, preserving
negative/positive threshold endpoints and native output samples. Automated
checks draw and verify their own GDS/LVS/extraction, allow at most one 25 uV
scan bin of endpoint movement relative to refined trapezoidal integration,
and compare refined native waveforms within 2 % of supply, including equal
decision classifications (undecided included) at 800 and 1600 steps and
Gear. Near-threshold traces may remain undecided after a short input history;
they must separate by a quarter-supply with the expected polarity and no
later sign reversal. This is a regression criterion for these cases, not a universal
simulator accuracy claim. SKY130's widest two-track case also exposes
input-history dependence: at ss, -40 C, CM 0.8 and 1600 steps, -950 uV
resolves after -10 mV but not after +10 mV; repeating it resolves on the
second cycle. A ramp bracket is conditional on its sequence. Native trace
decisions, including unresolved ones, are retained explicitly. The short-history
-550 uV probe resolves at 400 steps but is undecided with all three refined
settings. Retaining the production default does not certify that marginal
classification. Application
acceptance needs preceding-input/decision and reset coverage; scan resolution,
timestep/method sensitivity and application allocation remain separate.

*Rejected:* copying the DAC's private transient command (duplicates an API
already proposed in !79); switching the framework's default to Gear (would
change all benches); validating only schematic DUTs (misses extracted RC
networks); accepting matching scalar midpoints while ignoring metastability
or raw samples; copying the DAC's 100 ohm application boundary into a
comparator without an application requirement.

**Bench measurements declare solver work before checks run.** Specs name bench
factories and typed measurement calls in `@spec(benches=...)`. Factories configure
benches; preparation functions produce simulation requests, and readers consume
completed, read-only waveform data. Population declarations own Monte Carlo and
gradient cases. Undeclared calls fail instead of executing a solver. Adaptive
measurements use explicit protobuf state and bounded Step/Done transitions, each
invoked once after its preceding results. The public immediate simulator and
condition sampling APIs are removed. Sweeps execute the same declared protocol.

Bazel plans requests before sharding checks and gives each distinct complete
solver session one action in a block/PDK/netlist pool. Canonical protobuf requests
and a small circuit-independent kernel isolate solver cache keys from framework,
bench and spec Python. Ordered analyses and seeded session grouping retain their
existing numerical semantics. Raw numeric payloads are persisted with volatile
headers removed. Model files and initialization remain explicit solver inputs;
post-layout planning still requires verified extraction. A fixed BUILD stage
capacity bounds adaptive action expansion; request counts use map_directory.
The shared pool means a cold method-specific test builds the pool's simulations.
This supersedes the earlier scalar measurement batching and inline scheduling
choices above.
*Rejected:* replaying specs to discover requests (can repeat expensive arbitrary
computation); method names as orchestration strings (poor navigation and typing);
serializing arbitrary domain objects (unnecessary restrictions on bench results);
independent request pools per shard (duplicates solver work); including full
framework runfiles in solver actions (defeats caching); splitting seeded sessions
or merging approximately similar analyses (can change numerical semantics).


**Prepared-data spec checks share one target per circuit and PDK.** With solver
sessions in independent build actions, per-method scheduling no longer separates
expensive computation. The migrated check targets took about 1 to 4 seconds
each, while splitting methods and conditions repeated Python startup and bench
catalog construction. Remove `test_schedule` and `spec_test`: each schematic or
post-layout circuit has one check target, defaulting to one shard and small size.
Whole-target `shard_count` and `size` remain available for expensive result
processing; existing simulation-era overrides are removed. Simulation stage,
planning and solver budgets remain in `simulation_schedule`, including the
low-offset OTA's longer extracted DC deadline. Method selection uses the runner's
repeatable `--test` argument after the shared pool is built. This supersedes the
per-method check scheduling choices above.
*Rejected:* retaining old method targets and timeouts for hypothetical future
processing costs (adds BUILD/API complexity and repeated work without a measured
need); removing whole-target sharding (unnecessarily prevents parallelizing
large waveform reductions); moving solver timeouts back onto checks (checks
cannot bound their build dependencies).

**Published spatial mismatch coefficients inform, but do not calibrate, the
blocks' assumed gradient bounds.** The gradient proposal now records primary
measurements, their process and package, units and statistical meaning. Its
current API uses declared `Gradients` populations and prepared-data reductions;
the historical spike remains labeled separately. The measured distance term
describes the spread of pair differences, whereas `process.py` supplies a
deterministic gradient bound in any direction. Replacing that bound needs
applicable process and package data and an explicit coverage and budget choice.
The physical assumption and the numerical finite-difference reference remain
separate, even when their values coincide.
*Rejected:* replacing SKY130 or GF180MCU assumptions with another process's
distance coefficient (neither process nor coverage transfers automatically);
interpreting a package-induced percentage excursion as a percentage per mm
(the spatial profile and derivative matter); treating current-factor scaling
as a mobility-only stress model (the multiplier also scales charge).

**The SKY130 resistor-load preamplifier uses an input-pair replica to bias
its tail.** `resistor_preamp` retains the existing preamp's SKY130 gain,
bandwidth, load, common-mode, current-ratio, offset and recovery requirements.
A plain diode-referenced tail mirror loses too much current at the low input
common mode, particularly at sf, -40 °C and 0.9 of the supply. M6/M7 copy
the input pair at `1 / tail_ratio` of its fingers, with the same finger
width and length, and place M5's drain near the main tail's voltage. The
selected ratio is eight, with 50 µA reference current; shorter bias devices
reduce the loop's capacitance. Two parallel 3.4 µm poly strips per load
reduce modeled body/contact mismatch at similar resistance to a single
1.4 µm strip, whose hot-corner offset exceeded 15 mV. The model's `mult`
scales mismatch; SPICE `m` scales conductance. Bias-node voltages are checked
at balanced DC and throughout recovery, since an ideal reference source hides
impossible compliance. Current and area exploration ceilings are 500 µA and
1000 µm², explicitly provisional rather than allocated ADC budgets. The
width is limited by the capacitor-array column. The block's README records
the verification and the passive-model and ADC-integration limits.
*Rejected:* widening the input pair and plain mirror until the tail behaves
(adds capacitance and loses recovery/bandwidth); accepting a schematic-only
pass (extracted capacitance invalidated the first candidates); reducing the
load, gain or recovery requirements; widening the input pair alone to fix
resistor-dominated offset at the cost of speed; calling a load-length
sensitivity sweep a foundry resistor-process-corner validation.

**Resistors around transistor rows use `DrawnRows`; this block needs no
reserved-column extension.** The resistor-load preamp places its loads from
the rows' bounding box and reported output columns, connects their bodies
to the reported ground columns, and puts full-height supply columns outside
both the rows and loads. The tail can occupy multiple rows, stated by the
block's `tail_rows` parameter, to trade width for height. Output columns
reach only upwards from the input rows, then extend as one continuous pin
to the complete cell's top edge; separate adjacent pin records would prevent
`Layout.connect` from finding a common via location. The input quad is
a clear-column group; its own crossed input/output columns still cover 10.625%
of its gates, recorded as a matching shortfall while electrical symmetry
and MOS-gradient checks remain active. No existing layout or rows-engine
rule changes for rows-scaffolding step 6.
*Rejected:* recovering output coordinates by reading finished pins; copying
rows placement/routing calculations into block code; adding a plan-level
reservation for `vdd` when placing it outside the reported bounds suffices;
hiding the quad's remaining metal overlap or treating unsupported resistor
matching and spatial gradients as passing checks.

**Coupling classifications use the typed intents API and an explicit Spec
query.** `Sensitive(net)` and `Aggressor(net)` produce local net constraints;
`Netlist.add_intents` and parameter-dependent `intents=` compose them just like
other declarations. Canonicalization deduplicates them independently of order.
Bias and clock ports supply sensitive and aggressor defaults, respectively,
read from roles without adding constraints or changing undeclared modules'
identities. Contract inspection includes those defaults and their sources in
the coupling category. Validation rejects unknown and supply/ground nets and
requires sensitive nets to be closed under their structural mirror map;
aggressors need not be. These are classifications, with no implied equality,
numerical noise limit, routing rule or mandatory Spec-coverage requirement.

`Spec.coupling` uses the shared SI-unit wiring-capacitance query. It returns
each classified aggressor's absolute coupling to a single-ended victim or
signed difference to a mirrored victim and its image, excluding that pair as
aggressors. Missing capacitances and schematic wiring are zero; a query of an
unclassified victim is an error even before layout. Extracted `Block`s retain
their source schematic as non-circuit metadata, so declarations, internal and
flat net names and structural images survive the ExternalSpice replacement.
Diagnostic copies keep that correspondence while still discarding physical
provenance. The metadata neither alters the simulated circuit nor claims that
a diagnostic is verified. A bare external block without that source cannot
silently report zero. Child classifications remain local; propagation and
budgets across hierarchy are deferred.

The mirror bank and double tail declare their nets and add nominal Spec
expectations. Verified extractions reproduce the coupling proposal's values:
11.05026 and 19.28045 fF summed into the bank's bias, and 0.0612474 and
0.0940644 fC weighted into each double-tail input difference on GF180MCU and
SKY130. Fixed ceilings, about a quarter more, are 13.8/24.1 fF and
0.077/0.118 fC. The latter explicitly assumes half of a 0.1 VDD differential
swing per output, half of 45 mV per integrating node, and VDD per clock.
These are regression comparisons, not an application allocation or a waveform
model. Behavioral checks still judge kickback, offset and settling. The cheap
query needs no solver request; those benches use the declared simulation API.
No shapes change; the two blocks' explicit constraints change module names
and golden hashes.

The SKY130 double tail's full post-layout spec remains manual for its known
decision-time failures. A separate non-manual test runs only `test_coupling`
against its generated extraction, passing LVS report and actual GDS digest,
so that both PDKs' coupling ceilings run under `bazel test //...` without
requiring unrelated failing simulations. It uses the filtered `run_spec` API;
enabling the full known-failing spec would obscure the new regression check.

The maintained coupling proposal now expresses future shields and spacing as
stack-local routing choices within `Plan.placement`. This supersedes its older
`Layout.plan_rows(..., constraints=...)` sketch and the earlier decision about
that keyword: local axes and routing belong to `Stack`, while `Plan` retains
object identities and immutable placement edits. This is a design update only;
at step 1's landing, steps 2 to 5 remained unimplemented with their evidence gates.

*Rejected:* reviving separate `sensitive=`/`aggressors=` keywords or mutation
methods (would duplicate the authoring API); storing role defaults as new
constraints (would rename every existing bias/clock block); treating these
classifications as an automatic quantitative guarantee (no limit or timing is
declared); adding an unstated requirement that every classification has a Spec
bound (outside the proposal's step 1); reconstructing an extracted block's
schematic from a generator (loses hand-built circuits and their correspondence);
copying capacitance parsing into Spec (would drift from mirror and diagnostic
queries); automatically propagating child budgets (no hierarchy allocation);
silently dropping unknown victims or missing source metadata (would hide broken
checks); a plan-global shield axis or routing order (conflicts with explicit
stacks); implementing routing techniques before their own steps.

**Compose independent row stacks as translations of local frames.** `Beside`
holds stacks or nested compositions left-to-right, aligned at their bottom or
top bounding-box edge. Finger allocation counts every occurrence in the
module before local completion; local drawings carry that allocation without
resizing or cloning the schematic devices. A generic `Plan` retains the
placement's concrete type, so ordinary row helpers still return `DrawnRows`;
composition returns a `DrawnComposition` with typed current-stack selection.
The first frame retains its origin. Packing uses the existing shape-clearance
rules, extracted into a shared module, and reserves exported columns and their
twins before extending their reach to the composition envelope.
*Rejected:* a common axis or equal row counts (would discard the point of
composition); allocating a full device independently in every stack (silently
multiplies schematic fingers); creating schematic child cells for physical
frames (changes electrical hierarchy); coordinate placement as the block-facing
composition API; automatic route discovery in this placement slice.

**Own-region membership and tap service are binding completed-plan records.**
For compositions, each contiguous local PMOS/tap run owns a rectangular well;
substrate rows/taps have a local service region but still share the substrate
bulk net. Completion writes typed `BodyRegion` and `TapCoverage` references.
Authored memberships must match the supported local topology; authored service
can select its eligible taps. Whole-plan immutable edits rewrite references by
logical identity and retain their IDs; stale external objects still fail.
The one-stack helpers keep their existing implicit local body rules. Shared
bands, cross-stack tap service and arbitrary well polygons are subsequent
constructions, not consequences of equal bulk net names.
*Rejected:* inferred sharing by overlap or net; a candidate well declaration
that can be ignored; distinct substrate service records interpreted as isolation;
rerunning default completion over explicit but invalid body/tap choices.

**Frame metadata supplies attribution candidates, not proof of geometry.**
Composition's finish check recognises fingers from actual shapes and schematic
nets, requires unique complete row coverage, checks row order and reflection
about each translated axis, and retains the schematic device correspondence.
Tap projection, contacts, distances and connected local well membership are
checked from the actual cell, as are the existing crossing, dummy and clear-column
techniques in each local frame. Expected well/substrate membership comes from
the binding body-region declarations, revalidated against the schematic, rather
than the generated row-kind metadata. A paired mutation of wells and row kinds
must still fail. Existing module-wide extraction and electrical
matching checks are unchanged. Mutation regressions cover wrong transforms,
overlapping row attribution, missing shapes and added well bridges. Both PDKs
exercise unequal/nested frames, a folded schematic pair, crossings and dummies
through DRC/LVS and extracted-name checks.
*Rejected:* global horizontal-band inference for the whole module; checking only
the shapes returned by the generator; trusting generated row kinds to decide
whether actual diffusion belongs in a well; assigning invented device identities to
ambiguous parallel transistors; weakening electrical equality to permit local
geometric reflection. Small fixtures use explicit existing metal operations
until the separate bounded-access/connection slice is implemented.

**Declared connections use compact terminal/rail exits and ordered corridor
lanes.** An access binds an exact stack, row occurrence, terminal or tap,
expected net and exit side. A terminal extends its existing m2 track; a tap
uses `rail_side`, an m1 extension with an outside via1/m2 landing at the
rail's y. The full via footprint, including intermediate-pad minimum area,
contributes to a fixed intrinsic envelope. Track extents and reflected mate
stubs are demanded before channel ordering/validation; rail pads before row
stacking. Root pins keep their reach to the final cell envelope,
while internal nets retain only local routing and compact exits.
*Rejected:* adding tall internal columns as access points; finding whichever
same-net metal is convenient after drawing; recursive "outside all exits"
bounds; extending tap diffusion to provide routing metal; an adjacent-channel
rail technique in this first slice (side exits suffice for the concrete
fixtures and need no synthetic channel). Other rail techniques can be added
when a concrete attachment needs them.

**Connection completion fills finite choices without geometric rescue.**
Endpoints and sides are authored. Missing corridors use the unique adjacent
join, missing lanes follow declaration order; explicit lane/channel choices
are binding. One m2-arm/m3-trunk tree connects several endpoints across one
gap. Nested children expose their boundary leaf stacks; hidden interior
accesses require explicit intermediate routes. The first slice defers a
child-export/path abstraction and passive/instance attachment demands. A
complete declared plan must connect every shared net and use every access.
Plans with no connection declarations retain the existing explicit-metal
workflow. Positive, fanout, nested and reflected-mate fixtures pass physical
checks on both PDKs; an opposing-arm fixture demonstrates default failure
and a legal authored lane reorder.
*Rejected:* endpoint search, iterative widening or circuit-specific routing
repairs; silently mixing omitted shared-net demands with declared routing;
implicit transit through intervening stacks; a general passive router before
its attachment requirements have a concrete production case.

**Connection certificates are checked against actual shapes.** Stored
landing origins, segments, mate rectangles and track-y maps cannot certify
themselves. Resolve the declarations afresh at the independently attributed
row positions, then check conductor-union and cut coverage, lane capacity,
root reach and spacing in the actual cell. Preserve same-net notch spacing
and non-joinable capacitor-plate obstacles. Flattened, net-resolved instance
shapes count as obstacles, but cannot certify a parent route; opaque external
GDS exposes only its pins to this check. Explicit route arms/vias remain
required even when another same-net path supplies global connectivity.
Root reach is checked even without declared routes and uses the final cell
bounds, including geometry added after composition. Shared internal exports
are not schematic ports and do not require root pins.
*Rejected:* trusting a cached generator shape list, accepting a different
surviving same-net stub, or using global connectivity alone to prove a
particular declared route; skipping root reach for imperative wiring or
checking it only against the earlier composition bounds.

**Column shields are stack-local routing requirements checked from metal.**
`Shield(net, by=...)` is stored in `Stack.shields`, independently of ordered
rows and columns. The immutable `shield` editor retains row references and
Plan IDs. State shields before completion so the generator orders tracks for
the resulting columns; authored completed plans retain their explicit orders
and validate against the same library rules. Completion and drawing reserve
each victim and its two flanks together, including routing images and twins.
Only equal-net columns at exactly one x can share metal, and keep-outs apply
to victims and shields alike. Unchosen shields leave existing shapes unchanged.

Layout checks supply/ground roles after image/twin expansion, both before and
after completion, so a mapped signal net cannot become a shield. The rows
library checks that each victim has a column and a matching tap rail inside
its extent. Wiring follows the actual victim metal, including pin reach,
merges overlapping shared shields and joins every crossed tap rail through
an `m1`–`m3` via stack. It adds no channel tracks. `finish` independently reads
the cell's victim strips, continuous shield metal a pitch away, and local
via1/m2/via2 paths to each rail; connectivity checks the complete nets. Unit
corruptions remove shield metal or one rail's via even where another rail
keeps the shield connected globally. Physical cases cover axis, mirrored and
shared shields on both PDKs through DRC/LVS and extracted mirror comparisons.

Independent stacks retain their own shield requirements after composition.
Packing reserves exported columns' flanks through the composition envelope,
and drawing extends both together. Frame checks attribute victim columns by
their local bounds but check their entire actual reach, so another stack's
same-net column is not implicitly shielded. Bounded-access completion,
drawing and independent connection checks include the shield columns and via
footprints in their intrinsic envelopes. Unequal-height and nested fixtures,
both alignments, same-net victims in separate frames, and declared exits cover
this integration; removing only an exported shield extension must fail even
when the local shield and rail connections survive.

The mirror bank chooses `ibias_shield` through its parameters after comparing
both settings with sweeps. A full GF180MCU sweep checks all electrical specs;
retained focused sweeps compare coupling, nominal output steps and area on
both PDKs, and the normal block tests check all specs on the adopted layouts.
GF180MCU reduces output-to-bias coupling from 11.05026
to 8.14833 fF (`outd` 6.26036 to 3.37388 fF), the worst nominal step kick
from 7.115 to 5.422 mV and `outa`'s 1 % settling from 77.75 to 60.55 ns,
in the same 68.98 × 31.41 µm cell. SKY130 reduces total coupling from
19.28045 to 16.32657 fF (`outd` 9.56077 to 6.62093 fF), the worst nominal
kick from 6.185 to 5.258 mV and `outa`'s 1 % settling from 123.15 to
111.95 ns in the same 66.74 × 26.845 µm cell. Grounded flanks add unequal gate-metal
coverage: 7 % of M0, 4.81 % of M4 and 2.62 % of M1/M2/M3 on GF180MCU.
SKY130 covers 8.88 %, 6.22 % and 3.56 %, respectively.
This introduces a `same metal` geometric shortfall there; the deliberate
tradeoff is listed in `known_mismatches` and the README, alongside SKY130's
existing shortfall. Electrical tests do not model metal-induced stress.
The coupling and transient limits retain their unshielded regression
baselines. The bank's golden shapes change, while its schematic identity
and all other blocks' unchosen layouts stay the same.

*Rejected:* putting shields among positional row items or on a global axis
(routing belongs to Stack); deriving shields automatically from `Sensitive`
(step 4 remains gated); adding only after completion (track ordering must be
able to use the constrained geometry); joining shields to channel tracks
(adds unrelated tracks and vias); trusting router column coordinates or
net labels alone to certify a shield (misses missing metal or rail vias);
checking only the authored shield net's role (its image may be a signal);
checking shields only in the original frame bounds (misses exported reach);
applying one stack's declarations to every same-net column in the module
(composition retains independent routing scopes);
waiving metal-coverage shortfalls implicitly because electrical tests pass;
changing numerical limits during the comparison (would confound the retained
regression baseline).

**Column spacing's evidence gate is met by a transient/matching trade-off.**
The mirror bank's retained comparison (`ic/blocks/mirror_bank/column_spacing.py`)
uses the unchanged schematic, sizes and picture through the ordinary sweep,
DRC, LVS, extraction, matching and declared spec protocol. On GF180MCU, ten
pitches between `outd` and `ibias` reduce the nominal worst kick from 7.115 to
5.800 mV and 1 % recovery from 77.75 to 64.75 ns at unchanged area, preserving
`same metal` at 0.875 % against its 1 % limit. The production shield does better
electrically, 5.422 mV and 60.55 ns, but raises that geometric difference to
4.375 %. Moving the existing ground columns has the same matching shortfall.
The existing clear group changes no shapes. All 720 column orders reduce to
28 physical cells; their GF180MCU nominal sweeps give a smaller transient
improvement, with the fastest ordinary order retained as `best_order`.
Spacing has lower wiring loading than the shields too. This meets coupling
proposal step 3's evidence gate for an explicit choice alongside the built
shield, without changing any requirement,
limit, exception or default. Step 2's adopted shielding and its recorded
metal-coverage exception remain as they are. Steps 4 and 5 remain gated;
step 6 still needs an application's sampling budget.

The retained tool instruments the existing placer with bounded exclusion
bands rather than copying its algorithm, and reuses the ordinary bank's
build and selected specs. Its tests compare baseline/clear shapes, actual
column distances, the coverage trade-off and restoration of the placer.
It is outside the pure block sources; the shield control uses the production
API, while spacing remains experimental. The future statement, storage,
validation and independent shape check remain step 3's implementation work.

*Rejected:* ranking solely by coupling or settling (ignores a newly failed
matching requirement); inferring a numerical mismatch penalty from metal
coverage or Monte Carlo differences (the model does not represent that
effect); changing the shield adoption or its recorded exception in this study;
claiming spacing always helps (larger spacings can worsen coverage); using this explicit
choice as evidence for automatic routing; changing production defaults as
part of establishing the gate.

**Column spacing is a stack-local lower bound, checked from actual metal.**
Coupling proposal step 3 implements `Spacing(a, b, pitches=k)` and
`Stack.spacing(...)`, stored independently in `Stack.spacings` and its proto.
Canonical nonempty net sets make equivalent edits idempotent; overlapping
bounds combine by maximum. Disjoint sets and a positive uint32 pitch count
are checked at construction, and completion requires every effective net to
have a column. The immutable edit preserves row identities and Plan IDs.
Completion retains the statements while choosing tracks around their column
positions; completed plans retain and validate their authored orders.

Every pair across the sets is constrained along with its simultaneous routing
image or twin pair. Independently closing each set would impose extra pairs
that the author did not request. The existing finite column search applies
these bounds where extents overlap, including pin reach, within the same
reservation of ordinary columns, shields and clear groups. Multiple bounds
use the strongest distance. A shield cannot also be required more than its
one pitch from its victim. Unchosen spacing changes no cells or golden hashes.

`finish` independently measures the actual `m3` gap, at least
`k * column_pitch - column_width` where y overlaps. This equals the stated
centre separation at the library's ordinary column width and also catches
widened columns and landing metal. Tiled extensions stay attributed to a local
frame when they join its column; each rectangle is checked at its own y so
separate extents do not acquire a constraint. Translated frame checks retain
stack scope when nets are shared, with both alignments and unequal heights.
Unit corruptions shift, add or widen metal, including only an exported tile;
physical cases cover axis/mirror columns, sets, twins, crossings, shields and
clear groups through both PDKs' DRC/LVS and extracted mirror checks.

The bank replay now states spacing through this API instead of injecting
exclusion bands. Its ten-pitch replays reproduce the GF180MCU and SKY130
measurements, including the passing GF180MCU metal-coverage bound. The ordinary
bank keeps its adopted shielding, parameters, limits and recorded exceptions.
Automatic routing, track rules and an application sampling budget keep their
separate evidence gates.

*Rejected:* treating the two net sets as independent mirror closures (adds
unrequested pairs); summing bounds (they are minimum distances); assigning
spacing by global net name across frames; checking router or pin coordinates
instead of metal (misses added, shifted or widened shapes); using a bounding
box across rectangles at different heights (invents overlap); keeping the
experimental exclusion-band router as the implementation; changing a block's
production choice or matching contract as part of offering the technique.

**Spacing attributes export metal through complete physical connections.**
Independent review exposed asymmetric widening and remote `m3` landings
that preserve root pins and pass DRC/LVS while violating the declared gap.
Attribution starts with actual `m3` overlapping the local frame and follows
all same-net conductor and cut shapes. Same-layer contact joins conductors;
cross-layer overlap needs a cut connecting those layers in the PDK. Paths
may leave the frame's x projection and return, so the traversal keeps them
intact. Only reached `m3` overlapping that projection enters the comparison,
at each rectangle's own y extent. Another stack's columns outside the
projection stay excluded even when the nets are joined.

Regressions widen exported tiles on one side and add via-connected landings
through direct paths or outside detours, on both PDKs with top and bottom
alignment and unchanged root pins. Valid originals and shared-net scopes
pass; removing the remote via is a negative control for attribution.

*Rejected:* equal-centre grouping (misses asymmetric widening); following
only continuous `m3` (misses via-connected landings); clipping intermediate
paths (loses re-entering connections); joining cross-layer overlap without
a cut or using net labels alone (includes disconnected metal); measuring
all reached `m3` throughout the module (spreads a stack's constraint);
measuring a component's bounding box (invents metal and y overlap).

**Passive attachment demands belong to the placement graph.** A `PassiveStack`
is a physical composition leaf made from existing intrinsic resistor/capacitor
drawings. Device order is top-to-bottom. An optional straight join between
adjacent devices aligns the selected terminal centres in x and connects on the
higher terminal metal. Without a join, intrinsic device centres align.
Resistor flips, capacitor contact sides, joins and access sides are binding
stored choices with typed references and retained plan-local IDs.
The local drawing measures terminal via stacks, side arms, body returns and
clearances before vertical packing; the enclosing `Beside` sees that complete
footprint before spacing frames or extending root pins. Passive side exits
descend to m2 outside the intrinsic geometry, including capacitor plate
clearance, and reuse the existing ordered m2/m3 corridor tree. This avoids
putting high-metal via stacks into already packed transistor channels.
*Rejected:* a Miller-specific compensation helper; placing passives after
packing and reaching whichever internal column survived; coordinate offsets
as the attachment contract; a second general router; implicit detours when a
straight join or side exit conflicts. The first slice requires transistor
columns for root pins; passive-only module pins, arbitrary device rotations,
hidden-child exports and instance attachments remain separate extensions.

**Passive geometry and connections are checked in the finished module.**
Re-resolve passive geometry from the schematic, native drawing rules and
declarations. Check actual conductor/cut coverage for each intrinsic device,
join and side access, and include all passive shapes in route obstacles.
Generated local bindings cannot move a landing or excuse a missing cut or
body contact. A resistor's reconstructed substrate contact belongs to its
passive frame, so transistor-row attribution excludes only that declared
extent; extra tap geometry still fails. Resistor bodies and NMOS bodies share
the same substrate net. Root pin reach includes the passive envelope.
Both left/right attachments, capacitor resizing and actual-shape mutations
are regression cases. Finished-plan revalidation carries schematic port-edge
intent; same-net spacing distinguishes a filled facing gap in a T/L-shaped
conductor union from a real unfilled notch.
Contact/via cuts can coincide exactly, but cannot partly overlap or abut like
metal: their union would violate the cut dimensions. A resized Miller repair
exposed that distinction through DRC; the actual-shape checker now rejects it
before DRC. All six newly failing Miller perturbations have explicit existing-API
repairs through DRC/LVS, with no repair search or size-specific dispatch in the
generator. Both MIM terminals still cannot share a straight side exit; that
bounded construction limitation is documented and checked on both PDKs.
*Rejected:* trusting passive placement metadata or global connectivity alone;
assigning a resistor contact to a transistor tap row; treating separate
passive frames as substrate isolation; requiring the whole bounding rectangle
of an L-shaped conductor to be filled to prove its two arms are joined.

**Compositions can declare a minimum physical separation.** `Beside.min_gap`
is a nonnegative integer distance in nanometers between adjacent child
envelopes. Packing takes the maximum of this requirement, physical clearance
and corridor capacity; it does not add the gap to the other requirements.
Nesting scopes the requirement to selected siblings. The finished-cell checker
checks the separation of their leaf frames. The Miller trial needs deliberate
separation between the core and the second-stage well to retain the input
pair's well-edge matching; minimum DRC spacing alone does not express that
intent. Zero preserves existing packing.
Frame bounds are reconstructed from the declarations, then extended by the
actual attributed wells, diffusion, taps and passive bodies/plates. Stored
bounds alone cannot prove separation or corridor capacity. Mutation checks
cover forged smaller bounds and expanded or abutting body geometry, including
compositions without declared routes. Parent metal routing does not enlarge a
device frame's intrinsic envelope.
*Rejected:* absolute child coordinates; a Miller-specific well-offset rule;
reserving unused routing lanes to create physical space; automatically
searching for a gap that passes a matching metric; trusting generated frame
bounds when actual well or passive geometry extends into the declared gap.

**Coupling classifications guide deterministic column-order completion.**
Coupling proposal step 4 reads the existing local `Sensitive` and `Aggressor`
classifications, including bias/clock role defaults, only while completing
open row stacks. A segment and its mirror image or twin are one placement
unit. Sensitive units come first, unclassified units next, aggressors last;
either member's sensitivity takes precedence over aggression. Within a class,
retain the existing kind (paired first), reach (longest first, with ports
ranking as spanning every row) and segment-name order. Thus classifications
and input collection order cannot split a pair or make tie-breaking unstable.
Compositions pass the module's classifications to each local stack; nets with
no column there have no effect. Child-module classifications remain local.

The result uses the existing `Stack.columns` and Plan storage. Completed and
authored plans are validated without reapplying the heuristic; `with_columns`
remains the explicit override. The fixed drawing rules and nearest-legal-x
placer stay unchanged. Ordering is a best-effort first attempt, with no
physical-neighbour, minimum-separation or performance guarantee. Explicit
shields and spacing retain those physical contracts. The ordinary checks
still judge generated and authored layouts alike.

This supersedes the original proposal's automatic supply-neighbour/separation
policy and its coupling-benefit/scorecard gate. The framework prioritizes
expressible design choices and predictable manual control over optimizing its
default. Checks cover priority, both-role precedence, whole mirror/twin units,
role defaults, nested composition, deterministic completion, serialization and
manual overrides. A cheap coupling estimator is dropped because it has no
immediate consumer; extraction and behavioral benches already evaluate layouts.

The StrongARM plain pair explicitly retains its characterized column and
selected channel-track orders through the existing Plan editors. The new
default changes clock/load cancellation enough to fail its retained GF180
numerical-refinement cases. Authored choices preserve its nominal geometry
on both PDKs and both crossing styles, with unchanged contracts and limits;
the generator remains available for unchosen alternatives and other blocks.
The double-tail plain pair likewise retains its characterized column and
input-channel orders, preserving the nominal layouts behind the proposal's
measurements. Quads continue to use completion defaults. These are concrete
manual choices, not block exceptions in the framework.

*Rejected:* simulation-driven or score-based selection inside completion
(unneeded for a deterministic starting order); silently adding shields or
extra spacing (those are authored techniques with costs); treating priority
as a physical guarantee (the existing placer chooses x from terminals and
available space); reading classifications again when drawing a completed plan
(would undermine stored/manual choices); requiring a new motivating coupling
case or improved electrical performance to accept this completion policy;
adding an estimator or a new plan format without a consumer.

**Extract the routing-construction core on placed terminals first.**
`layout/routing` owns typed authoring, retained groups and paths, graph values,
spatial orders, transforms, metric constraints and geometry lowering. Explicit
metal layers, topology and obstacle-side choices stay above lowering; bounded
metric solving assigns coordinates, and clearance proofs use the original
constraints rather than an optimizer's selected solution. Names remain inspectable
while layout Python uses typed object references. Thin imports preserve the active
research entry points, but the production dependency graph excludes experiments,
blocks, baseline-generation workflows and private row reconstruction. *Rejected:*
promoting the whole research package; requiring source round-trip or automatic
routing before integration; using an already routed rows result as a public
placement API. Native placement through rows and block-default changes are later
steps, with separate qualification.

**Preserve physical meaning while extracting the core.** Pre-extraction resistor
specimens pin bends, branches, doglegs and explicit layer transitions on both PDKs
using the existing golden format and update workflow. Transferred tests exercise
native access bounds, straight-run normalization, partial correspondence, ambiguous
orders, contradictory constraints and typed reference ownership. DRC/LVS check the
finished specimens. The constructor exporter uses supported module paths, without
promising to recover arbitrary original Python. *Rejected:* making geometric
reflection an electrical-matching claim; changing solver objectives during a
package extraction; treating unchanged bounding boxes as equivalent geometry.

**Expose native rows before authored routing, with explicit spacing.**
`Layout.place_rows` consumes the existing named `row` and `tap` objects, top to
bottom, with stated transistor orientations. It shares device building, native
row validation, implant/well construction and the spacing calculation with
`Layout.rows`, but never completes a routing plan. Public results resolve the
original declaration objects and expose real terminal windows, supporting metal,
active regions, envelopes and named bindings. Layout owns finger/dummy
registration and preserves schematic pair checks, tap reach, dummy placement and
normal finish checks. The automatic routing geometry goldens are unchanged.
*Rejected:* drawing automatic routes merely to recover placement; allowing groups,
stacks or completed plans while ignoring their routing directives; duplicating
MOS/tap geometry in the routing package; registering devices from block code via
private Layout fields.

**Minimum native-envelope gaps are placement choices, not inferred capacity.**
A gap list specifies nonnegative integer nm between adjacent rows, top to bottom;
omission means zero additional space, with PDK clearances still enforced. Tap
rails span native diffusion, and routing cannot move the rows. Insufficient
space requires a placement or routing edit. This is an initial flat-stack
contract, not a claim that every useful placement is expressible yet.
*Rejected:* using automatic routing track counts to silently reserve space;
choosing orientations by topology search; adding a joint placement/routing solver
before a concrete need. The complete current-mirror specimen validates the public
boundary with M2/M3 collectors and dummies on both PDKs; adopting it as a block
default remains separate from this placement integration.


**Adopt authored routing one complete block at a time.** The interleaved current
mirror owns its native-row/M1/M2 construction and uses it by default. The core's
mirror regression fixtures call that construction through a test-only adapter,
so there is one implementation and no production dependency from routing to
blocks. The previous automatic generator remains callable for paired sweeps.
Parameters, electrical limits and the two existing dummy/diffusion matching
exceptions are unchanged; SKY130's obsolete same-metal exception is removed.
Geometry goldens, physical parameter tests and paired full-spec sweeps establish
the documented discrete qualification points. Larger or odd-finger cases remain
useful boundary probes, not implicitly qualified variants. *Rejected:* adopting
all experimental blocks together; weakening limits to pass a new default;
claiming that DRC/LVS alone qualifies every accepted parameter combination.

**Keep terminal-specific topology in the block construction.** Odd finger groups
can expose multiple native gate bars. The mirror joins every bar and reference
drain with M1, merging coincident x positions and connecting the resulting points
in physical order. It explicitly reserves a 2 um collector channel rather than
searching placements during lowering. This favors an inspectable first adoption
over minimum area; the SKY130 area overhead and parasitic tradeoffs are recorded
in the block's qualification. The optional regression-fixture dummies require
native ties to VSS; isolated dummy gates raise a named error. *Rejected:* relying
on the nominal row's single gate/drain contact; silently leaving dummy gates
open; adding new routing or topology-inference machinery for this block.

**Allow block authors to import the public routing package.** The purity boundary
admits exactly `ic.ledare.layout.routing`, alongside `layout.layout`; its `Path`
is a routing object, not a filesystem path. Internal layout imports and filesystem
`Path` remain forbidden. *Rejected:* allowing all layout internals, or making
block authors bypass the purity check to use the supported construction API.


**Keep intent assistance optional and bound to the authoring context.**
`MatchedNets` validates full flat circuit symmetry and directly scoped parasitic
requirements, including additive capacitance exclusions. Both public construction
forms validate; device matching alone cannot manufacture a net pair. The query
retains its schematic identity and snapshot, and terminal selection resolves the
actual row declaration through `Layout.native_rows`. One atomic native bundle
prevents a missing, ambiguous or colliding second terminal from leaving partial
state. Layers, escape sides, topology, orders and physical frames remain explicit.
*Rejected:* querying intents implicitly during lowering; selecting the first of
several contacts; accepting another schematic merely because net strings match;
silently extending partial correspondence or descending through hierarchy.

**Inspect exact geometric unions with explicit scope and candidate provenance.**
The optional `routing:inspection` library accepts named lowering results and a
native-geometry snapshot, with an explicit reflection/half-turn frame, layer list
and radius. It compares rectangle unions and clipped surroundings without
changing geometry. Unmapped neighbors are reported, and unsupported hierarchy or
partial intent selection raises an error. The report uses a package-owned proto;
normalized runs retain every contributing segment name as candidate provenance,
not exact per-segment attribution. Native row shapes use geometric owner names.
*Rejected:* summing overlapping rectangles; choosing a physical frame from circuit
symmetry; presenting equal geometry as matching/signoff; calling the viewing
radius a coupling cutoff; requiring a persistent routing schema or Python source
round-trip to provide useful inspection.

**Separate assistance integration from further block adoption.** A complete
native-row specimen checks explicit versus assisted construction equivalence,
inspection and DRC/LVS on both PDKs. Existing block defaults and geometry goldens
stay unchanged. The bank and comparator need independent parameter, matching and
electrical qualification before changing defaults; the archived comparator's
selected measurements are not full qualification. *Rejected:* promoting the
archived private row reconstruction with these optional helpers, or bundling
unqualified whole-block migrations into a diagnostic facility.

**Port the complete OTA construction as opt-in layout generators.** The OTA owns
the checkpoint's bundles, collectors, partial reflections, diode/tail/supply
connections and M3-trunk/M3-branch/M4-branch alternatives. Native placement uses
`Layout.place_rows` with named, explicitly oriented rows and stated channel gaps,
not the archived freeze/reconstruction adapter. The ordinary OTA sweep selects
each generator through `--layout`, retaining the same schematic, parameters and
specification. Physical tests and separate geometry goldens cover all six nominal
PDK/output cases; electrical and matching qualification remain distinct. The
automatic layout stays the default while that qualification is incomplete.
*Rejected:* importing the private experimental adapter; copying automatic routes
to recover native placement; changing the default or weakening the specification
to accept an unfinished candidate; adding a second parameter selector when the
existing sweep layout override already makes all three alternatives accessible.

**Adopt the OTA's compact authored M3 trunk at the existing sizes.** A gap sweep
compares stated native-envelope reserves through the unchanged spec and physical
checks. The common-PDK construction uses 600, 1000, 1200 and 600 nm top to bottom;
the next tighter screened point is geometrically infeasible on SKY130. Row gaps
are an optional four-element parameter override, validated by native placement,
so future sweeps can compare reserves without editing generators. Automatic rows
and the low-offset quads reject that override. The old automatic generator stays
explicitly selectable; the fast OTA retains it because its ratio-nine tail is
outside this construction's topology. The low-offset gradient comparison also
keeps its historical automatic reference. *Rejected:* relaxing area or electrical
limits; choosing independent unqualified gaps per PDK; silently falling back to
automatic routing for unsupported contacts; switching the fast or low-offset
variants on the strength of the base OTA's qualification.

**Keep full-height port access when adopting the authored OTA.** The standalone
construction's local M1/M2/M3 segment exports do not preserve the unchanged
no-edge port contract: a parent follower cannot join `inn` to `out`, and some
local pins cannot accommodate a parent's via. The default lowers that same core
without local exports and joins its anchors to full-height M3 columns using the
public `column`, `wire` and `via` methods. Paired bias/supply columns and an
unexported full-height `x` counterpart preserve the input surroundings. A parent
follower regression connects every port on both PDKs. The three output specimens
retain their local exports; their standalone qualification does not promise
hierarchical pin compatibility. *Rejected:* silently changing the schematic's
edge intent, keeping unconnectable pins because electrical simulation passes,
or removing the local exports from an already drawn cell by mutating its pins.

**Budget a block's layout golden independently of its prepared-data checks.**
`layout_golden_size` defaults to small and lets the OTA reserve a medium timeout
for its 38 complete authored layout/parameter cases. The metric solver retains its
30-second per-object budget. *Rejected:* increasing every block's timeout or
weakening the solver's bound to accommodate a larger regression suite.

**Port the complete mirror bank to public native placement and authored routing.**
The block owns `bank_authored_layout.py`, including its typed `AccessFeed` records,
intent-selected unit-output terminals and composed partial transforms. Six native
rows, four taps and explicit envelope gaps replace the archived private
freeze/reconstruction adapter. The nominal device placement and dummies remain
those of the reference; collectors and external M3 trunks replace automatic
routing. `automatic_mirror_bank_layout` retains the previous generator for paired
qualification and historical turning/column studies, never as a default fallback.
*Rejected:* importing the research package into production; recovering native
placement by first drawing automatic routes; duplicating counterpart net names;
switching only the crossing while leaving the rest on the old routing path.

**Balance the crossing's surroundings as well as its own construction.**
Equal access dimensions and via counts left two capacitance mismatches in the
archived bank. An explicit half-turn now relates the crossing tracks in the
native terminal frame. Reflecting the middle pair's bias and ground collector
constructions in y balances their surrounding conductors. The additional ground
feed must also be supplied to each outer row pair: adding it only in the middle
passes the unit-output parasitic comparisons but fails the bank-wide wiring-drop
requirement. The final construction keeps the original electrical limits and
parasitic tolerances, and removes the now-obsolete unrelated-metal exceptions.
The ratioed bank's unequal diffusion, second moments, gate-metal coverage and
per-finger coupling remain explicit shortfalls; unit-output balance does not
establish matching of differently weighted outputs.
*Rejected:* excluding bias/ground capacitances from schematic intent; increasing
comparison tolerances; treating selected electrical tests as full qualification;
adding a wiring-drop exception for the new middle-only ground-feed imbalance;
changing the generic lowerer's objective to silently balance this block.

**State the bank's supported contact topology rather than falling back silently.**
The authored construction requires ROWS dummies, PAIRS_FACING orientation and
four reference fingers, one per named placement; the unit-output query deliberately
requires one source/drain contact per selected net in each middle row. Unsupported
arrangements fail with a named error before placement. Width/length probes and
full-spec sweeps document discrete qualification points on both PDKs; golden
size mutations outside that topology retain their errors. The retained automatic
generator still supports the historical dummy and orientation experiments.
*Rejected:* choosing an arbitrary contact of a resized output; claiming every
parameter value is qualified because the nominal layout passes; preserving a
hidden automatic route through parameters while intending to retire that API.

**Size the bank's geometry golden for its complete authored construction.**
`ledare_block.layout_golden_size` defaults to small; the bank selects medium.
Its multi-row transforms and the golden's width/length variants exceed the
small test's minute under concurrent simulation load. The medium test retains a
finite five-minute bound. At bank adoption the metric solver retained its
30-second budget; the comparator's subsequent budget decision appears below.
Other blocks' golden sizes, circuit limits and comparison tolerances are unchanged.
*Rejected:* overriding timeouts only in local commands, so ordinary `bazel test
//...` still times out; raising every block's golden timeout; removing size
mutations or suppressing constraint failures to reduce the regression's work.

**Port the comparator construction through native rows, retaining comparisons.**
The double-tail block owns its complete authored routing, including paired supply
trunks, direct/reversed feedback and paired outer-output tracks. Explicit PDK
native-envelope gaps retain the nominal transistor row coordinates; tap rails
span native diffusion instead of inheriting automatic-routing column extents.
Clock-gate via pads have an explicit order below the PMOS tail collector so the
chosen topology also works for wider PMOS fingers. The block returns public
native/routing/lowering records for inspection; files belong to its analysis
tool. Physical comparisons and goldens cover all four constructions on both PDKs,
while unchanged-spec sweeps decide electrical qualification separately.
*Rejected:* reconstructing private rows from an automatically routed cell;
copying checkpoint geometry without accounting for public tap-rail extents;
removing the simpler comparison constructions; inferring topology or adding
framework machinery for this block; treating equal output metal areas or DRC/LVS
as sufficient evidence for default adoption.

**Adopt the qualified plain-pair comparator, retaining explicit alternatives.**
The double tail now uses authored routing by default on both PDKs. SKY130 keeps
its input stage and one-finger switches and uses a 7 um PMOS latch with a 28 um
tail: the full unchanged spec passes at 496 ps worst decision and 1.216 pJ
supply/clock energy. A larger 8/32 um latch passes timing but exceeds energy and
adds a capacitance mismatch; two-finger switches are faster but also add an
output/ground mismatch. The known SKY130 post-layout failure is removed, as is
GF180's obsolete unrelated-metal exception. The explicit input quad still chooses
the automatic construction; the former automatic generator remains named for
reproducible comparisons. Default pins use their authored M1/M2/M3 layers; no
port declares an edge contract. *Rejected:* relaxing timing, energy or parasitic
intent; choosing the faster mismatched variants; silently routing a plain pair
automatically when authored geometry fails; claiming that the old quad study
qualifies it at the new SKY130 sizes.

**Keep the comparator's parameter-dependent routes explicit.** Independent review
exposed assumptions about single PMOS drain contacts and space beyond the last
supply strap. Reflection uses corresponding extreme contacts; a narrow native
rail gets an authored M1 extension for its supply via. Feedback branches can
approach both gates from the axis side when their between-gate lane closes, and
coincident ground straps share one explicit joint. Nominal geometry stays the
same. The qualification notes disclose three remaining SKY130 golden boundaries
(doubled input-tail fingers/multiplier and doubled PMOS latch length), where the
automatic construction still draws. *Rejected:* silently selecting automatic
routing after a lowering error, accepting an unproved separation, or implying
that nominal electrical qualification covers arbitrary parameter choices.

**Budget metric CPU work separately from scheduling delay.** A metric lowering
keeps a 60 CPU-second work limit and a 300 wall-second outer limit, with each MILP
call bounded by the smaller remaining budget. Parallel Bazel simulation exposed
false failures from the former 30-second wall-only limit in otherwise identical
nominal geometry. A subsequent parallel repository run also exhausted a 30 CPU-second
work limit on nominal GF180, so the retained work budget is 60 CPU seconds.
Objectives, integer validation and original-constraint clearance
proofs are unchanged. The complete double-tail parameter golden can select a
larger Bazel test size through `layout_golden_size`; the bank retains medium and
other blocks retain the small default. *Rejected:* removing finite limits, changing geometric acceptance
or compaction to avoid a timeout, or treating scheduling failures as stable
unsupported parameter cases in goldens.

**Adopt authored routing for the voltage divider.** The divider is the fourth
block to use the routing-construction API by default, and the first without
transistor rows: `Layout.resistors` still places the units and their tap, and
straight M1 wires join neighbouring units and the last unit to the tap's rail.
The research checkpoint's edited divider program is the starting point; its
baseline generator, which sent every other joint over the array, is not ported,
since the straight joint replaced it there. The last unit is upright for every
chain length, turning the first over when the chain is even, so that the ground
return stays a straight wire. The previous M3-column construction remains
callable for paired sweeps. Parameters and spec limits are unchanged; the
qualification record covers eight discrete points on both PDKs. *Rejected:* a
path around the row for even chains, which would need an order and a detour where
turning the units differently needs neither; keeping the research program's
odd-only restriction.

**Give the divider native M1 pins.** The ports' pins are on the units' M1
terminals and joints, not on M3 columns over the cell's height. No block places
the divider, the current mirror's authored pins are on M1 and M2 as well, and
columns are the convention of automatic rows and the imperative `column` helper,
which authored blocks should not need. The cost is a parent's: its `connect`
must find a height that every joined pin shares, and its wiring to `vin` and
`vss` is now outside the cell, in series with the chain. At the nominal sizes the
ratio's post-layout error falls from 0.05 % to below 0.005 %, partly because that wiring moved out.
*Rejected:* M3 columns drawn with `Layout.column` beside authored M1 joints,
which keeps the old helper alive in a default layout; M3 columns built from
routing wires and vias, whose extent to the cell's edges the routing API cannot
state without the finished cell's bounds; deciding the interface for a parent
that does not exist yet.

**Export a native terminal as a port without a wire.** `Design.export` accepts a
`Terminal` as well as a `Wire`; the port's pin is then the terminal's placed
window, which already carries the net. Lowering accepts such a terminal without
an incident segment or via, constraining its point to its window; an unexported
terminal without one is still an error. The divider's input has nothing to
connect inside the cell. *Rejected:* a stub wire whose only purpose is to carry
the pin; pinning the terminal with `Layout.pin` outside the routing design, which
would leave the retained `Routing` without the complete port interface.

## Deferred

* **Denser layouts.** Rows put every port on its own column, and every
  channel between rows has a track per net in it. Tracks over the
  transistors and shared columns for supplies would make cells smaller and
  their nets lighter. Pins only where a parent needs them came with !49
  (see "A port's pins reach over the cell's height, or from what they
  join to one edge"): the StrongARM's outputs on SKY130 had about 4.8 fF
  of wiring each, as much as their 5 fF load, a fifth of it on the pins'
  columns below the rows that use them, so it met its 0.5 ns limit
  post-layout only with a larger input pair and latch than its schematic
  needs (see its README).
* **Optimizer and gm/Id characterization.**
* **Low-threshold devices.** The PDKs' descriptors have core and
  thick-oxide devices only, and rows draw core ones. SKY130's core PMOS
  threshold, 1.04 V at fs and -40 °C, keeps the outputs of the
  preamplifier's diode-connected loads below the StrongARM's input range
  there, whatever their size, so the preamplifier has no SKY130
  parameters; its low-threshold PMOS would need a device class, and rows
  that draw its marker layer (`lvtn`).
* **Names for the StrongARM's internal nodes.** Its drawing doesn't label
  them, so they are `M1.d` and `M10.d`, which is what reports and probes
  call them.

* **Pinning the remaining layout test cases.** The rows golden test now
  pins the shared latch in a row, taps between devices and inverter below
  its tap. It doesn't draw the other pictures that the rows engine's
  stages' tests draw inline, nor all the layouts of the layout package's
  tests: the other cases of
  `layout/rows_check_test.py`, and what `layout_test`, `hierarchy_test`,
  `check_test`, `passives_test`, `passives_check_test` and
  `primitives_test` draw. Moving them into `testing`, or where a golden
  test can draw them, would pin them too, so that a change meant to draw
  the same needn't compare them by
  hand (see "The rows engine's golden test").

* **More for blocks of blocks.** Running an inner block's spec at the sizes a
  parent gives it (its limits often assume its own load, so a parent would
  opt in per test); simulating a parent with some blocks' extracted netlists
  in place of their schematics (`Block.instance` and `ExternalSpice` modules
  allow it); extracting large hierarchies cell by cell; placement helpers for
  arrays;
  placing cells drawn elsewhere (`ExternalGds`), whose GDS the framework
  would read for the block.

## Open questions

None currently.
