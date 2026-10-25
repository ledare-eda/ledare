# Ledare design decisions: schematics and circuits

The circuit format, schematics and their intents: symmetry, matching and
coupling declarations.

Older entries here name the declarations that intents replaced:
`symmetric=`, `mirrored=` and `matching=` in `@schematic`, and
`Netlist.symmetric`, `Netlist.mirrored` and `Netlist.match`. They are now
`Symmetric`, `Mirrored` and the matching helpers in `intents=` or
`Netlist.add_intents` (see "Schematic intents compose through
`intents=`"). A group's level is now a preset, which a block's parameters
may still choose, and which expands into explicit properties before
hashing; the circuit no longer stores the level. Entries older than the
rename of `Block.requirements` to `Block.intents` call intents
requirements.

The decisions that every change must respect are in
[../decisions.md](../decisions.md); this file has the rest for its area,
and the full entries that some of those summarise. Entries refer to each
other by title; a title that isn't in this file is in another file of
this directory or in ../decisions.md. A new entry records a choice that
later changes must respect, with the reason and the rejected
alternatives; see "Recording decisions" in AGENTS.md.

## Intents

**Schematic intents compose through `intents=`.** Structural symmetry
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
and declaration order is immaterial. `Block.intents` and
`describe_intents()` expose the effective contract and every contributing
helper/declaration. Provenance stays outside the circuit hash, so equivalent
handwritten and helper declarations have the same identity.

Code generators call `Netlist.add_intents`; the verb makes its mutation explicit.
The decorator's `intents=` remains a declarative argument. *Rejected:*
`Netlist.intents`, which reads like an accessor.

The expanded declarations are called intents too. A declaration's
`expand()` gives the circuit's `Intent` messages
(`circuit_pb2.Netlist.intents`), always written `circuit_pb2.Intent` to
tell them from the declarations' base class; the Python API presents them
as `EffectiveIntent` records (`Block.intents`), and
`ic/ledare/circuit/intents.py` holds the circuit's matching properties,
their presets and `classified_nets`. "Requirements" is left for what a use
of a block asks of it, its conditions and limits (proposed in !154), and
"constraint" for layout's (the router's and its solver's). *Rejected:*
calling the expanded declarations requirements (one word would name what a
schematic states and what a use asks of a block); calling them
constraints, as the proto did (one word would name them and the router's
constraints); aliasing the proto class to another name (two names for one
thing).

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

**Coupling classifications use the typed intents API and an explicit Spec
query.** `Sensitive(net)` and `Aggressor(net)` produce local net intents;
`Netlist.add_intents` and parameter-dependent `intents=` compose them just like
other declarations. Canonicalization deduplicates them independently of order.
Bias and clock ports supply sensitive and aggressor defaults, respectively,
read from roles without adding intents or changing undeclared modules'
identities. Contract inspection includes those defaults and their sources in
the coupling category. Validation rejects unknown and supply/ground nets and
requires sensitive nets to be closed under their structural mirror map;
aggressors need not be. These are classifications, with no implied equality,
numerical noise limit, routing rule or mandatory Spec-coverage requirement.

`Spec.coupling` uses the shared SI-unit wiring-capacitance query. It returns
each classified aggressor's absolute coupling to a single-ended victim or
signed difference to a mirrored victim and its image, excluding that pair as
aggressors; asked with `difference=False`, a mirrored victim's absolute
coupling too, as a spec bounds what moves both alike (the StrongARM's
clock into its outputs), which the difference cancels. Missing capacitances and schematic wiring are zero; a query of an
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
No shapes change; the two blocks' explicit intents change module names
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
intents (would rename every existing bias/clock block); treating these
classifications as an automatic quantitative guarantee (no limit or timing is
declared); adding an unstated requirement that every classification has a Spec
bound (outside the proposal's step 1); reconstructing an extracted block's
schematic from a generator (loses hand-built circuits and their correspondence);
copying capacitance parsing into Spec (would drift from mirror and diagnostic
queries); automatically propagating child budgets (no hierarchy allocation);
silently dropping unknown victims or missing source metadata (would hide broken
checks); a plan-global shield axis or routing order (conflicts with explicit
stacks); implementing routing techniques before their own steps.

## Symmetry and matching

**Symmetry is declared in the schematic, as pairs of mirror images.** A
module lists the devices or instances that are each other's mirror image
(`Netlist.symmetric`, `symmetric=` in `@schematic`, a `SymmetryPair`
intent); a part in no pair is its own. The pairs map each net to its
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

**A circuit that isn't symmetric declares mirrored pairs, and the nets that
they give mirror images are checked.** A five-transistor OTA's current
mirror load has its diode on one side, so no pairs are a symmetry of it,
but its layout mirrors the input pair and the load to match them, and the
input pair's parasitics matter: the tail's resistances from the two
sources, the inputs' capacitances. Its schematic declares them as mirrored
pairs, an intent of their own (`MirroredPair`, from `mirrored=` in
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
The rename preserves validation and checks. `Intent.mirrored` keeps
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
and matching" in [concepts.md](../concepts.md); what each level asks of a
layout, and how it is to be checked, is in
[proposals/matching.md](../proposals/matching.md)). The level is required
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
sizes are. Groups are intents, part of the content hash, so a block
that declares or changes one gets a new module name, and its golden
entries new hashes with the same shapes: the capacitor array's group is
precise (a DAC's capacitors, whose ratios set its linearity) and the
divider's moderate (the resistors that set its ratio), and both blocks'
entries changed so. The matching test checks a layout against its groups'
levels (see "A layout's matched groups are measured by a test per block
and PDK" in verification.md).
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
precisely in the low-offset one, so `OtaParameters` has `input_matching`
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

## Circuits and drawings

**Our own circuit schema, modeled on VLSIR.** VLSIR's structure is right: a
package of modules referenced by name, ports in order, connections by port
name. But its devices are untyped key-value parameters with string
expressions. We keep the structure and type the devices.

**ASCII drawings for hand-designed cells, code for generated structure.** Both
produce the same circuit representation. Drawings are readable for humans in
a way connection lists are not; generated structure (arrays, binary weighting)
is clearer as code.
*Rejected:* code only (hard for humans to follow even for small cells).

**Rust for the ASCII schematic parser.** It is a self-contained, compiler-like
component that will grow, which is where strong typing pays off most. Python
calls it as a subprocess with protos in and out; the parse result depends only
on the drawing, so it is cached per drawing.
*Rejected:* a Python port (weaker typing for the most algorithmic code); keeping
retone's C++ (depends on retone's `common/` and Abseil); a PyO3 extension (more
build complexity, and ty would need hand-written stubs).

**Source locations are excluded from the content hash.** Editing whitespace in
a drawing shouldn't invalidate cached simulations.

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
files (file I/O). The next entry says how.

**A parent names its children's targets; the build fills in their
fields, and a test checks the instances.** A block's parameters contain
those of the blocks inside it (above), and `ledare_block`'s
`children` maps each such field, a message of a block's parameters type,
to the target of the block placed with it, its `name`, as
`{"mismatched": ":mismatched"}` in ic/ledare/known_failure_test. The
block's LedareBlockInfo names its children, each with its label,
generator, processes and built parameter files, so that a check, and a
variant's parameters, are built from the block's target alone.
`name_<pdk>_parameters` is then `_block_parameters`, a rule of
ledare.bzl that reads each child's built parameters
on the process from its LedareBlockInfo and has the parent's
`name_merged_parameters` parse the parent's file and values without the
check of required fields, set each child's field from the child's file,
and then check the whole. It fails if the parent's file or values set a
child's field, which would state the child's sizes twice, if the field
isn't a message of the type that the child's generator takes, or if the
child has no parameters on the process. The children are among the
dependencies of the parent's code, `name_code`, so that the merger
imports their generators and a child known to fail post-layout fails the
parent's `name`, with its reason, as it fails the rule.

Every block's `name_<pdk>_children` builds the block's schematic from the
complete parameters, and its spec's benches, as the first stage of each
measurement builds them at each condition, and its operating point at the
nominal condition; it fails, naming the instance by its path and how its
parameters differ from the nearest child's, if a module that another
block's code made doesn't have the generator, the same object, and the
parameters of one of the children (ic/ledare/children.py). A module is
classified in that order: a child's (a child's generator at its
parameters), whose inside its own tests check; misplaced (a child's
generator at other parameters); the block's own (its generator, wherever
that is defined, as `ota_low_offset`'s is the OTA's), whose inside the test
checks but not its parameters, so an array's unit cell needs no target;
and misplaced if another block that the block depends on declares the
generator, or else defines it in its sources, which the `_depended_on`
aspect gathers from those blocks' LedareBlockInfo and PyInfo, and the
block's own otherwise, as a helper's. A target of the same block's code,
LedareBlockInfo's `owner`, is no other block, so a variant's block's
helpers are the variant's own. A generator knows the module that
defines it (`Generator.module`) for that last rule. Nothing is simulated,
so a later stage of a measurement, and an operating point at another
condition, must not place a block that the first stage and the nominal
one don't. A block that names no children has the test too, so a parent
that forgets them fails. An undeclared instance has no `known_*`
exemption, as a known post-layout failure has, because declaring a
variant of the child at the sizes that the parent needs is the fix.
A child fills in one message: a repeated field or a map, which no parent
has, can't be named by one target, and the merger refuses one; a list of
targets that the macro flattens could name a repeated field's elements.
A block without a spec, as `dac_comparator` is, has no benches, so the
test builds its schematic alone. A sweep
reports rather than fails, as it may vary a child's fields: its arguments
carry the children on each process and the other blocks, as the test's
do; it classifies each variant's schematic and benches alike
(`undeclared` in children.py), names in the variant's report each module
that the test would fail for, compared with the child whose field the
variant changed where that holds its parameters, and checks the variant
all the same, also where its benches can't be built, which the report
says. A winner that needs such a cell makes it a target before it is
adopted: a child's module at other parameters as a variant of the child,
another block's module that is no child by naming its target in
`children` (sweeps.md, "Children").
*Rejected:* a composition script per parent, as `composed_parameters.py`
was (a tool of each parent's own, and nothing checked that the cells
placed were the children's); the parent restating its children's sizes
(written twice, at sizes that no target checks); the test only for a
parent that names children (a parent that forgets them would pass);
comparing circuits rather than generators and parameters (a parameter
that only the layout reads, `pins`, makes another cell of one circuit);
the block's own modules first, as the test first classified them (a child
whose generator's module counted as the block's was never checked);
classifying by module alone (a declared generator that a shared helper or
factory defines would be the block's own, and the block's own generator
in a helper library in `deps` another block's); the check in the action
that builds the parameters, which every target of the parent needs (one
finding would stop all of them, and building the benches needs the spec
and its requirements, which the parameters don't); the children from the
macro's attribute alone (a variant, in another package, has only the
block's target); simulating later stages to find their benches (the test
would need the pools' results); a sweep that refuses or skips a variant
that places such a cell (a parent's sweep is how its children's sizes are
explored, before one is declared), or that doesn't name it (its winner
would fail the children test only once adopted, and the `match` column
counts the cell's shortfalls as the parent's, without saying which cell it
is); a sweep that classifies only the benches of the tests that it runs
(a winner's children test builds them all).

**A block at other sizes, or for another use, is a variant of it; another
block only where its measurements or layout differ.** A spec has one set
of limits per PDK and a block one set of parameters per PDK, so the same
circuit at other sizes, or for a use with other conditions and limits,
needs a target of its own, which runs the whole suite there. Where the
spec measures it as it measures the block, and the layout draws it alike,
that target is a `ledare_variant` of the block: a declared parameter set,
with requirements of its own and every check of its block, at its
parameters and requirements, under its own name
(`current_mirror_ratio1_sky130A_postlayout`). It has no code: its `name`
forwards the block's target, so a parent imports the block's code through
it, and its checks read the block's generator, spec and layout generator
from the block's LedareBlockInfo (blocks.md, "A variant is made from its
block's target, ..."). A size that keeps the block's requirements lives
with the block (the current mirror's five, the voltage divider's
`units2_2`); a variant for one parent's use lives with that parent, which
names it as its child (the buffer's second stage, `inverter_x3`). How it
may differ from its block is the next entry's.
Where how a target is measured or drawn differs, it is a `ledare_block`
of its own, declared in the first one's package: `ota_low_offset`
measures its offset's drift and its offset under gradients, which the
OTA's spec doesn't, and draws its own layout, while `ota_fast`, which the
OTA's spec measures as it needs, is a variant (blocks.md, "ota_fast is a
variant of the OTA; ..."). Such a block has its own spec,
parameters and, if its picture differs, layout generator in its `srcs`,
and the first block's library in its `deps` for the schematic and the
bench. Declarations in one package can use each other's targets. Each
file is in one block's `srcs`, so that it has one owner and one purity
test; Bazel would accept a file in two (the macro's `exports_files` of it
twice), so that is a convention, not a check. The generator and the
layout generator are named by module, which the library provides, so
they may be in another block's library in `deps`, as `ota_low_offset`
uses the base OTA's schematic and bench, whose purity test checks them.
`ledare_block` and `ledare_variant` name a target's golden test and
file after it (`ota_fast_layout_golden.textproto`), at the path that
`layout_golden =` gives if set (the OTAs' and the current mirror's are in
`golden/`), so each pins what its layout generator draws from its own
sizes. The schematic's mirrored pairs come with it, so every variant's
picture must mirror them, whether its target needs matching or not.
*Rejected:* a block per size, as the current mirror's five were (each
restated the block's generator, spec and layout, and had code, binaries
and a purity test of no sources of its own); variants as parameter files
under one block (one spec, one set of limits, and no checks at the
variants' sizes); spec subclasses for another
use (subclasses of a class with state are fragile); per-block variant
macros, or a struct of a block's arguments (boilerplate in every block,
and a package naming another package's sources); a package per variant
(the variants' parameters and results apart from the block they size,
which they are compared with); a copy of the schematic per variant (two
drawings to keep alike).

**A variant states its parameters as what differs from its block's, and
outside the block's package only the fields that the block exposes.**
Where a target's parameters differ from a block's in a field or two, it
states those fields rather than copies of the files: a variant's merge
over its block's (above). `ledare_block` and `ledare_variant` take four
attributes, each keyed by process (the PDK's name): `parameters_files`
and `requirements_files`, textproto files, and `parameters` and
`requirements`, Starlark dicts such as `{"sky130A": {"w": {"um": 3.6}},
...}`. Per process, a block's file comes first, then its dict, then a
parent's children's fields, which neither may set (above); a variant's
block's built file comes first, then the variant's file, merged over it
as a sweep's variant merges (`parameters.replaced`), so that its `[]`
leaves the block's values where the dict's empties them, then its dict,
then the block's children's fields, filled in again. A
block's processes are the keys that it names, each a PDK of
`ic/ledare/pdk/pdks.bzl`, checked when the BUILD file loads, as a
misspelled one would leave the PDK meant with its file's values; its
parameters and requirements name the same ones, and there is no value
for all processes. A variant's are the keys of its four dicts, each one
of its block's, which its rules check, and `{}` keeps a process as the
block has it. The step that builds `<name>_<pdk>_parameters` or
`_requirements` maps each dict onto the message by its descriptor, with
`json_format.ParseDict`: nested dicts become messages, lists repeated
fields, enum names their values, and `{"um": 3.6}` a `Length`. A key
replaces the file's value, a list or a map too (`[]` and a map's `{}`
empty them), and a dict for a message is merged field by field, as a
sweep's variant merges, though its `pins: []` leaves the base's values;
no value unsets a field, so a block that needs one unset has files of
its own. The step imports the block's generator or spec from
`<name>_code`, the block's code, which `name` forwards (`name` depends
on the built parameters, which its LedareBlockInfo holds), so that a
block whose generator is in its own `srcs` states values too; a variant's
runs the block's binary, which its LedareBlockInfo names. A check
before it holds each value to its field's kind and the keys to the
fields' names, so that a misspelled or ill-typed field fails that build,
naming the target, the process and the field's path. A dict reaches the
step as `json.encode` on its command line, an action's argument, not a
file format, so the rule against JSON files stands.
In the package of the block whose parameters message it is, which
LedareBlockInfo's `owner` names (the block's own label, which a variant
copies, so that a variant of a variant, or of an alias, is judged by the
block that owns the message, not by the target that it names), a variant
may set any parameter: the block's author declares it. Elsewhere, it may
set only the fields of the block's parameters message that the block
exposes, `[(ledare.variant) = true]` (an option of
`ic/ledare/parameters.proto`), each whole, and the step fails, naming the
field and the fields that the block exposes, if its file or its dict sets
another. The members of a oneof are exposed alike, or the step fails:
setting an exposed member would clear an unexposed one. A block exposes the
sizes that a parent would choose, not the choices that its layout and spec
rest on: the exposed fields are its public API, which other packages'
variants depend on, and which it changes as it would an API, so the user
decides on them. It exposes a field once a variant in another package
needs it, not before: the inverter exposes its widths, which the buffer's
second stage sets, and not its length, which no variant elsewhere sets,
so that no other package changes its channel length before the inverter's
package decides that it supports another. Only the fields of the parameters
message are read, not those of the messages in it, so a top-level field is
exposed whole or not at all. Deferred: an option that lists a top-level
field's sub-paths that variants may set (`(ledare.variant_paths) = "w"`),
for a size message such as `ledare.MosfetSize`, of which a block would
expose the width alone; no block needs it yet. A variant may change any requirement, tighter or looser,
with no option: what a use requires is the use's to state, and the
variant's checks hold it to that. No variant sets a field that one of its
block's children fills in, which is the child's target's.
*Rejected:* copied parameter files (the base's comments and sizes, kept
alike by hand); inline textproto snippets, `overrides`, which this
replaced (a dict can be computed, by comprehensions and from `.bzl`
constants, and its errors name the field's path);
`proto.encode_text` on structs (neither runs in BUILD files, it quotes
enum names, which the parser refuses, and it encodes nested dicts as
maps); `ParseDict` alone (it also takes the fields' JSON names,
`inputPair`, numbers as strings, a bool as a number, an enum's number,
and None, which clears a field); a value for all processes (which
processes a block has would be implicit); appending a repeated field's
values to the base's, as `MergeFrom` does (a base that states pins would
get each port's twice, and the OTA's `routing_gaps_nm` would grow);
merging when a test reads the file (each tool that reads parameter files
would need the values, and a typo would fail every test rather than one
build); choosing in the layout code by the block's name (a choice that
no parameter file states, which sweeps and goldens wouldn't see); every
field settable from any package (a block's every parameter would be its
API, and its owner couldn't change a layout choice without breaking
another package's variant); every size that a parent might choose
exposed before a variant needs it, as the inverter's length was proposed
(an API without a user, which another package could start to depend on
without the block's owner deciding that the block supports it); the
exposed fields listed in BUILD (beside
neither the message nor its descriptor, which the step checks against,
and in every block's BUILD file); the option read at every depth (a
message type that blocks share, `ledare.MosfetSize`, would expose its
fields in every block that has one, and a child's fields are the
child's); a requirement option like the parameters' (a use states what it
requires, which the block can't foresee).

**Typed device terminals.** A MOSFET has `d`, `g`, `s`, `b` fields rather than
a generic terminal list.

**Scalar nets only (for now).** SPICE and LVS are scalar. Buses can be added as
authoring syntax that expands to scalar names.

**Post-layout netlists stay as SPICE files.** A module can refer to an external
SPICE subcircuit, so pre- and post-layout spec runs differ only in which module
the testbench instantiates.

**Module names start with a letter.** A module's name is its generator's
name and a hash, and also the name of its layout's cell. Magic keeps a cell
named `_chain_<hash>`, but its netlists call it `x_chain_<hash>`, for LVS and
extraction alike, so LVS fails and the extracted netlist doesn't fit the
schematic. Validation rejects such modules wherever they are made, layout or
not. (Other names, such as capitalised ones, Magic keeps.)

**A drawing may be a function of the parameters, for variants that have
parts that others don't.** The mirror bank's schematic dummy MD was a
part only when its parameters chose the schematic's dummies over the
rows' (`dummies: SCHEMATIC`, until its picture became its layout), as the
resistor-load preamplifier's replica is only with `replica_bias`, and a
drawing's elements must be the function's parts, each way. So
`@schematic(drawing=...)` takes the drawing, or a function from the
parameters to it, as `matching=` takes the groups: the preamplifier's
draws its core, and the replica or the diode below it. The drawing's
text is no part of the circuit, so a variant drawn with a function names
the module that the same parts drawn once would.
*Rejected:* the schematic as code (`@generator`), whose connection lists
are what drawings are for; two schematics (a parameter that only one of
them reads, and the units drawn twice); MD always in the schematic, with
the layout drawing it only for some variants (`finish` and LVS would find
a device that the layout doesn't draw).
