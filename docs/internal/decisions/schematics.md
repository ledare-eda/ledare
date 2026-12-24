<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: schematics and circuits

The circuit format, schematics and their intents: symmetry, matching and
coupling declarations; schematic scripts; and drawn schematics' files.

[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## Intents

**Schematic intents compose through the schematic's one list of them,
`intents`.** Structural symmetry (`Symmetric`, `Mirrored`), geometric matching
and electrical matching are independent requirements. `minimal_match`,
`moderate_match` and `precise_match` are ordinary immutable helpers that emit
the usual analog-design bundles. Their `electrical` argument replaces only that
helper's electrical contribution: omitted means the preset, an empty tuple means
none. It cannot subtract a requirement contributed elsewhere. Expand before
hashing into explicit geometric and electrical properties in the circuit proto;
checkers consume those fields, never infer requirements from a grade. Reports
may derive a geometric preset label for readability, a preset less some of its
intents too, and "custom" for other combinations (below, "A matching helper
leaves out ..."). Identical requirements deduplicate, requirements on the same
members combine by union, and declaration order is immaterial. `Block.intents`
and `describe_intents()` expose the effective contract and every contributing
helper/declaration. `describe_intents()` names each intent's subject by its
members joined by "+", whatever the subject is: a matched group's members,
`M1+M2`, a symmetric or mirrored pair, a dummy switch and its device,
`MD11+M11`, and a list of nets (the user's decision of 2026-12-12, step 2 of
proposals/done/names_and_terminals.md). *Rejected:* "/", which joined them until
then and now means only "inside" (that proposal's decision 3); "+" for a matched
group alone and another sign for the other subjects ("+" joins a set's members,
decision 8, and the U-shaped diffusion's items join their nets by it too).
Provenance stays outside the circuit hash, so equivalent handwritten and helper
declarations have the same identity.

A drawn schematic's file states them as one list,
`intents = [precise_match([part("M1"), part("M2")]), ...]`, and a script as
`intents([...])`, of the vocabulary's words, each a declaration of
ledare/schematic/intents.py by its class's name in snake case ("A `.schi` file
is written in Python's syntax with none of Python's meaning, ..." and "A
schematic in code is a script, ...", below). An intent that only some variants
have takes a `when`, and a preset that a parameter chooses is `preset_match`
(below, "A schematic's parts that some variants lack are entries with a `when`,
..." and "The preset that a parameter chooses is
`preset_match(members, level = ...)`, ..."), so no block states its intents as a
function of its parameters. Python that builds a module with a `Netlist`, as
Ledare's fixtures and a bench's testbench do, calls `Netlist.add_intents`; the
verb makes its mutation explicit. *Rejected:* `Netlist.intents`, which reads
like an accessor.

The expanded declarations are called intents too. A declaration's `expand()`
gives the circuit's `Intent` messages (`circuit_pb2.Netlist.intents`), always
written `circuit_pb2.Intent` to tell them from the declarations' base class; the
Python API presents them as `EffectiveIntent` records (`Block.intents`), and
`ledare/circuit/intents.py` holds the circuit's matching properties, their
presets and `classified_nets`. "Requirements" is left for what a use of a block
asks of it, its conditions and limits (proposed in commit d2ebd35f8), and
"constraint" for layout's (the router's and its solver's). *Rejected:* calling
the expanded declarations requirements (one word would name what a schematic
states and what a use asks of a block); calling them constraints, as the proto
did (one word would name them and the router's constraints); aliasing the proto
class to another name (two names for one thing).

`Symmetric` and `Mirrored` validate the physical relationship without implicit
electrical equality. `ParasiticSymmetry` and the matching helpers' electrical
contributions declare those checks separately. A group coupling check may reuse
the mirror comparison only while an active electrical equality requirement
covers it. Structural correspondence alone cannot make that independent
requirement disappear. `ParasiticSymmetry` can select C or R and comparisons
touching named local nets; multiple declarations add requirements. A parent can
impose its own equality on its flattened circuit; a child's declarations remain
in its module and its own checks. This does not export behavioral budgets or
prove performance in a new parent environment.

**A block may state a source-coupled differential pair independently of symmetry
with `DifferentialPair(a, b)` (`differential_pair(part("M1"), part("M2"))`).**
Intentional mismatch — such as a comparator preamplifier variant whose input
devices are skewed in width to inject a deliberate offset — cannot declare
`Symmetric` or `Mirrored` because both require identical devices and govern
layout mirroring. Without a separate circuit-level declaration, the
electromigration steering check saw no differential pair at that variant's
inputs and refused its shared spec's `steered` hooks. `DifferentialPair` states
the circuit role without implying symmetry, matching or layout mirroring:
validation checks topology alone (two distinct MOSFETs of one polarity, distinct
gates, exactly one shared source/drain net that is neither a supply/ground nor a
gate of the pair, neither device with shorted drain and source, and each MOSFET
in at most one `DifferentialPair`), allowing unequal sizes, device classes and
cells, and preserving drain/source interchangeability. It overlaps freely with
`Symmetric` and `Mirrored` so a parametric schematic can declare
`differential_pair` unconditionally while gating `symmetric` on its matched
flag, and existing matched blocks keep unchanged circuit hashes. It establishes
no mirror map for `ParasiticSymmetry`, adds no symmetry axis to layout or
schematic views, and imposes no mirror-alignment rule on `.schi` drawings.
*Rejected:* inferring differential pairs purely from topology (misclassifies
current-steering DAC switches, CMOS logic stacks, and switches sharing an
internal node); relaxing `Mirrored` to allow unequal sizes (breaks layout
mirroring invariants); dropping `steered` hooks per variant or downgrading a
steering refusal to a note (weakens electromigration steering enforcement).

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
ordinary Spec continues to judge circuit behavior; characterizations and layout
techniques can proceed independently.

**A matching helper leaves out some of its preset's geometric intents with
`without=`, by their classes, and a report labels a group by its set of intents,
"minimal without same well" where the set is the preset nearest it less some of
its intents, "custom" where it adds to its nearest (decided by the user,
2026-11-05).** `without=` is `electrical=`'s geometric counterpart:
`minimal_match(("M8", "M5", "M7"), without=(SameWell,))` is minimal but the same
well, as the Miller OTA's bias mirror asks. A class that isn't one of the
preset's geometric intents is an error, and so is leaving out every one of them,
as a group needs a property that a check acts on ("A matched group is two or
more parts of one kind and one unit", below). The label is circuit/intents.py's
`geometric_grade`, from the set alone, as the set alone is the module's content:
the preset nearest the set, counting the intents that it leaves out and adds
together, ties to the smaller; "P without X" where that preset holds the set, X
what the set leaves of it in the intents' order; "custom" where the set adds to
it, so that a preset with a higher preset's intent beside it reads custom, not
the higher preset less many. The presets nest, so of those that hold a set the
smallest leaves out the fewest. The matching test holds such a group to each
level up to its preset less what it leaves out and says that it meets one named
so (signoff/matching/matching_rules.py's `meets`). The label names what the set
leaves out by the intents' labels, their words in prose, as a report names each
rule by its word, the one that `without=` takes in a drawing or a script
(signoff.md, "The matching and symmetry checks name a group's rule by its intent
word, ..."). An empty set, a group of electrical intents alone, is "custom".
*Rejected:* listing the intents by hand (what the Miller OTA did: three
declarations for one preset less one, which read "custom" and hid that the group
is minimal but the same well); a label from the call site (the helper's call is
provenance, outside the module's content, so two declarations of one set would
read differently); the preset with the fewest left out alone (every geometric
set lies within precise, so nothing would read custom, and a minimal group with
a common centroid would read "precise without" eleven intents).

**Parasitic symmetry supports named capacitance exceptions, local to each
requirement.** `ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"),))`
removes the equality of that unordered net pair and its mirror image from this
declaration only. All other selected capacitance and resistance comparisons
remain, including those involving new nets or extraction-only substrate nodes. A
`nets` inclusion list can further limit the scope. Another declaration requiring
the same comparison restores it, and an independent group coupling requirement
still runs when mirror equality no longer covers it. This preserves commit
19655312d's additive, order-independent composition.

The circuit proto stores named net pairs, not an enumeration of all other nets.
Canonicalization merges the scopes by property, retaining an exception only if
no contributing declaration requires that comparison. Reversed pairs, either
mirror side, duplicates and declaration order give the same contract and hash.
Contract inspection exposes the effective exclusions and their contributing
declarations. Invalid exclusions are preserved for validation even alongside an
unrestricted requirement: both nets must exist, differ, and identify a
nontrivial mirror comparison within the declaration's scope; capacitance must be
enabled. Partial mirrored maps use the same symmetric fallback as the checker.

*Rejected:* global removal intents or last-declaration-wins overrides (could
erase another declaration's requirement); excluding whole nets (would also
remove unrelated couplings); compiling exceptions to an inclusion list (new nets
would silently escape the contract); accepting misspelled, out-of-scope or
self-mirrored exclusions as no-ops (would hide a mistaken contract); adding
resistance exceptions without a use case.

**Coupling classifications use the typed intents API and an explicit Spec
query.** `Sensitive(net)` and `Aggressor(net)` produce local net intents;
`Netlist.add_intents` and a schematic's `intents` compose them just like other
declarations. Canonicalization deduplicates them independently of order. Bias
and clock ports supply sensitive and aggressor defaults, respectively, read from
roles without adding intents or changing undeclared modules' identities.
Contract inspection includes those defaults and their sources in the coupling
category. Validation rejects unknown and supply/ground nets and requires
sensitive nets to be closed under their structural mirror map; aggressors need
not be. These are classifications, with no implied equality, numerical noise
limit, routing rule or mandatory Spec-coverage requirement.

dut.py's `coupling` uses the shared SI-unit wiring-capacitance query. It gives
each classified aggressor's absolute coupling to a single-ended victim or signed
difference to a mirrored victim and its image, excluding that pair as
aggressors; asked with `difference=False`, a mirrored victim's absolute coupling
too, as a spec bounds what moves both alike (the StrongARM's clock into its
outputs), which the difference cancels. Missing capacitances and schematic
wiring are zero; a query of an unclassified victim is an error even before
layout. Extracted `Block`s retain their source schematic as non-circuit
metadata, so declarations, internal and flat net names and structural images
survive the replacement by a module of cards. Diagnostic copies keep that
correspondence while still discarding physical provenance. The metadata neither
alters the simulated circuit nor claims that a diagnostic is verified. A bare
external block without that source cannot silently report zero. Child
classifications remain local; propagation and budgets across hierarchy are
deferred.

The mirror bank and double tail declare their nets and add nominal Spec
expectations. Verified extractions reproduce the coupling proposal's values:
11.05026 and 19.28045 fF summed into the bank's bias, and 0.0612474 and
0.0940644 fC weighted into each double-tail input difference on GF180MCU and
SKY130. Fixed ceilings, about a quarter more, are 13.8/24.1 fF and 0.077/0.118
fC. The latter explicitly assumes half of a 0.1 VDD differential swing per
output, half of 45 mV per integrating node, and VDD per clock. These are
regression comparisons, not an application allocation or a waveform model.
Behavioral checks still judge kickback, offset and settling. The cheap query
needs no solver request; those benches use the declared simulation API. No
shapes change; the two blocks' explicit intents change module names and golden
hashes.

The SKY130 double tail's full post-layout spec runs under `bazel test //...`,
its coupling ceilings with it, as no post-layout test is manual (signoff.md, "A
post-layout shortfall is listed by expectation, ..."). A separate test,
`double_tail_sky130A_coupling_test`, still runs only `test_coupling` against the
generated extraction, its passing LVS report and the actual GDS digest, through
the runner's steps in process (ledare/spec/data_run.py) of that test alone, and
holds what the spec doesn't: that the extracted coupling into each input is
above zero, so that an extraction that lost the coupling capacitors, which the
ceiling alone would pass, fails it.

Shields and spacing are stack-local routing choices within `Plan.placement`:
local axes and routing belong to `Stack`, while `Plan` retains object identities
and immutable placement edits. Their rules and checks are in rows.md, "Coupling
techniques".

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

**A dummy switch is a device of the schematic that `DummySwitch` names with its
switch, its node and its ratio; validation holds its nets, clocks and width, and
`finish` holds it beside its switch.** A dummy switch cancels a clocked switch's
charge injection and clock feedthrough, as practitioners use it: a MOSFET whose
drain and source are both on one of the switch's nodes, gated by the complement
of the switch's clock, takes from that node as it turns on the charge that the
switch pushes into it as it turns off. The technique and its device are a "dummy
switch"; "the dummy" stands for one only beside its named switch, as the
statement's fields and messages pair them ("the dummy and its switch"); and it
never takes the words of the rows' dummies (`row(..., dummies=n)`, `EndDummies`,
the matching test's `end_dummies`), whose gates are on the bulk.

- The dummy is simulated before layout and after it, as any device, so the
  schematic draws it, and the spec's simulations reward it (the voltage check's
  forward bias, the energy, the kickback).
  `dummy_switch(part("MD3"), switch = part("M3"), node = net("fn"), ratio = (1, 2))`
  states what it is for, `DummySwitch` in Python, expanded into the circuit's
  `Intent` as `DummySwitch` (circuit.proto), its ratio in lowest terms, so that
  it names the module as its other content does.

- The ratio is the dummy's whole width (its fingers' times their number and its
  multiplier) to its switch's, at one length, stated, never inferred from the
  sizes and never by default. Half is the textbook's, for a switch whose charge
  splits evenly between its nodes; the StrongARM's dummies on its internal nodes
  are twice their switches' width, as they also take the input pair's charge.
  `dummy_switch_size` gives the dummy's `MosfetSize` from its switch's: the
  ratio times its fingers, of its width, where that is a whole number, so that
  the two share diffusion at one width, else as many fingers, each the ratio as
  wide. A block's parameters choose a dummy switch with a `ledare.Ratio` field
  of its own, unset for none, which its rows read, and its schematic's parts,
  wires, labels and intents with a `when` ("A schematic's parts that some
  variants lack are entries with a `when`, ...", below), so that a sweep
  compares the block with and without it, and at other ratios. A block may
  require the field instead, where the drawn schematic's own port is the
  complement that gates its dummies, rather than leave it unset for none, which
  would leave that port with nothing to drive: the StrongARM's `clkb`
  (blocks.md, "The StrongARM's reset switches have dummy switches on `clkb`,
  ..."); a sweep then compares it at other ratios only.

- A clock port's complement is stated on both ports, each naming the other
  (`Port.complement`), so that "the opposite clock" is something a check reads,
  and so that one circuit has one spelling, which reads the same from either
  port:

  ```python
  clock("clk", complement = port("clkb")), clock("clkb", complement = port("clk"))
  ```

  The switch's clock and the dummy's are the module's clock ports, which state
  their role and complement: an internal clock net, such as a buffered or a
  bootstrapped gate, states neither, so a switch on one is refused. A block that
  needs one would extend the statement to name its clocks.

- Validation refuses a ratio that isn't a positive fraction in lowest terms; a
  dummy or a switch that isn't a MOSFET, or that is the other; a dummy of
  another polarity, cell, length or bulk than its switch; a node that isn't the
  switch's drain or source, or that is a supply or ground; a dummy whose drain
  and source aren't both on the node; a switch whose gate isn't a clock port
  with a stated complement, or a dummy whose gate isn't on it; a width that
  isn't the ratio of the switch's; a device stated the dummy of two switches or
  nodes, and two dummies of one switch on one node. A complement must name
  another clock port, which names it back: validation refuses one that a port
  states alone, naming both ports and the statement that the other lacks, and
  one that names a third port as its own complement.

- `finish` checks, from the drawn cell, whatever drew it, that each group of a
  dummy's fingers, those joined one to the next by its node's diffusion, has a
  finger beside one of its switch's, the region between them of the node's
  diffusion where both fingers are
  (`techniques::dummy_switches::stray_dummy_switches`,
  `layout/finish/dummy_switches.rs`): so that the dummy's clock edge reaches it
  when the switch's reaches the switch, and the dummy adds little junction to
  the node. A dummy that a layout can't put there fails to draw, as an undummied
  row does.

*Rejected:* a statement in the rows only (the schematic must have the device,
for the spec to simulate and reward it); a part type for the dummy (a part in a
drawing can't name its switch); half by rule, or by default (the StrongARM's
internal nodes need twice; a default would decide what the block's author
didn't); the dummy's size as a `MosfetSize` parameter of its own (a sweep that
resized the switch would have to resize its dummy too, or be refused); "any
other clock port" for the opposite clock (weaker as soon as a block has three
clocks); a complement that either port states, or both (a statement on one port
reads as a relation one way, clkb clk's complement but clk not clkb's, and which
port states it is arbitrary; one circuit would have three spellings, each its
own hash); a helper that makes both ports at once (it needs a splat in
`ports=[...]`, for what the two `clock` calls state and validation's message
spells out); a dummy switch on an internal clock net (nothing in the circuit
says which net is a clock and which its complement); a check of the dummy's
place in the sign-off checks, with a listable shortfall (no block would accept a
dummy switch apart from its switch: it would then state none); naming it after
the rows' dummies; the ratio unset for none in every block, where the block's
own port is the complement (the StrongARM's `clkb` would have nothing to drive
in the schematic without its dummies, a port of no use that every variant still
has).

**A block states the junctions that its circuit may forward-bias as intents,
`ForwardBiased(device, terminal, why)`, a MOSFET's junction with its body at its
drain or its source, with why, where its sources say that a node goes beyond its
supplies: the layout marks and rings it by the statement, never by a simulation
(G7 of proposals/done/pdk_rules.md).** GF180MCU's 14.3 asks that a diffusion
"expected ... to be forward biased" be marked by Latchup_MK and follow the I/O
latch-up rules. Which junctions a circuit forward-biases is the circuit's, as a
speed-critical net is its use's, and a check reads it from the circuit, so it is
an intent (`circuit_pb2.ForwardBiased`), module content that names the module;
the layout and the voltage check read it (rows.md, "A stated forward-biased
junction's diffusion is marked ..."; signoff.md, "A block's statements of its
forward-biased junctions ..."). A placed block's statement is its own, about its
own devices. Validation refuses a part that isn't a MOSFET of the module, a
terminal but "d" or "s", and an empty reason. A diode is no junction to state:
G15's `diode_bias` holds every diode reverse-biased, so that 14.3.3's diode
under DC forward bias is one that no block may have. The buck stage states one,
MN's drain, which its `lx` pulls below vss in each dead time (blocks.md, "Buck
stage"); G7 found no other block's junction forward-biased past its figure on
gf180mcuD. *Rejected:* a statement of the layout's, as `exclude_fill` is (the
voltage check reads the circuit, not the cell, and a junction's bias is the
circuit's, whatever its layout); marking the junctions that the simulations
forward-bias (the layout draws by the statement, so that a use's corner the
bench doesn't simulate is still marked where the circuit's author knows of it);
a net rather than a junction (a node's junctions are several devices', and only
some may be in rows to ring).

**A block states its speed-critical nets as intents, `SpeedCritical(net)`,
module content that names the module, and only where its README, spec or
requirements say that its use needs the net's edges fast.** GF180MCU's 14.1.4.1
c asks that speed-critical circuits of high fanout be partitioned (signoff.md,
"Each net that a block states speed-critical ..."), and only the block's use
knows which of its nets are. The statement is a property of the circuit that a
check reads from the circuit, as `Sensitive` and `Aggressor` are, so it is an
intent (`circuit_pb2.SpeedCritical`), expanded into the module's netlist,
deduplicated and ordered by canonicalization, in a schematic's `intents` or
`Netlist.add_intents`, with a `when` where a variant's nets differ. Validation
refuses a net that the module doesn't have, and a supply or a ground, whose
edges no use needs fast. No port's role implies it: a clock port is an aggressor
by default, which selects a coupling measurement and renames nothing, but a
clock is speed-critical only where the block's use says so. As content, a
statement renames the module that makes it and every module that places it, so
their simulations rerun once. `describe_intents` lists it in a category of its
own, `speed`, and `Block.speed_critical` gives the stated nets. A block states
one where its own documents say so, quoting them in a comment beside it.

*Rejected:* a key of the block's BUILD.bazel, as `single_cuts` is a parameter
(the fanout is the circuit's, which every variant of the circuit has, and a
check of the circuit reads it from the circuit, as a parent's check reads its
child's); a hook of the spec (the sign-off action reads the circuit, not the
spec, and a block without a spec has nets too); provenance, outside the hash (a
statement would change what the block's checks hold without changing its name,
as no other intent does); a default for clock ports (a rule would decide what
only the use knows).

**A block states as `AgingCritical(device)` each MOSFET whose parameters its use
needs stable over its life.** GF180MCU's 14.1.4.1 b asks a longer channel than
the least of an NMOS whose "linear region drive current or Tran conductance" is
critical and that sees a high V_DS, and only the block's use knows which of its
devices need it, as only it knows which nets are speed-critical. It is a
property of the circuit, which a check reads from the circuit, so it takes
`SpeedCritical`'s form: an intent (`circuit_pb2.AgingCritical`), module content
that renames the module and every module that places it, in a schematic's
`intents` or `Netlist.add_intents`. Validation refuses a name that the module
doesn't have and a part that is no MOSFET; a PMOS may be stated, as the need is
the block's whatever the polarity. A child's statement stays its own, held where
the child is placed, by its path, `X1/M3`. `describe_intents` lists it under
`aging`, and `Block.aging_critical` gives the stated devices. Today only the hot
carrier check reads it (signoff.md, "A MOSFET at its class's least channel
length that ..."); NBTI and TDDB aren't checked. The author reviews each device
that works in its linear region or whose transconductance sets a figure of the
spec, and states those whose use needs them stable, with a comment beside each
that says why, whatever the block's documents call them. *Rejected:* an entry of
the block's BUILD.bazel (the check reads the circuit, and an entry there is a
shortfall that the block accepts, not a need); a field of the spec (a block
without a spec has devices too); NMOS alone (one PDK's reading in the circuit
format); the name `DriftCritical` ("drift" reads to analog designers as offset
drift with temperature, which no check here touches); a statement only where a
block's documents call a device critical (a block whose documents never use the
word would state nothing).

`EqualWiring`, MP.6's, is decided beside its rule: signoff.md, "A matched group
from moderate up asks for the same wiring, ...".

**A block states its resistance-critical nets as intents,
`ResistanceCritical(net)`, and every transistor whose source or drain, and every
PDK resistor one of whose ends, is on one has its cuts drawn and held as a
matched device's; no block states one.** GF180MCU's CO.6iii, Vn.3iii and Vn.4iii
ask for 0.12 um of metal around a contact and a via "for minimum contact
resistance variation", and SKY130's TCONOVLP for li around an mcon "for
reproducible contact resistance", guidelines that Ledare holds on matched
devices' cuts, where a cut's variation is mismatch (signoff.md, "The matched
cuts hold each matched device's contacts ..."). A net elsewhere whose cuts'
variation matters, a sense resistor's, a reference's or a degeneration's, is the
block's use's to say, as a speed-critical net is, so it is an intent of the same
form (`circuit_pb2.ResistanceCritical`), module content, in a schematic's
`intents` or `Netlist.add_intents`. The name is the field's: layout engineers
mark the nets whose resistance a circuit's accuracy rests on as
resistance-critical, as they mark those whose delay matters speed-critical,
which `SpeedCritical` names. A device is the unit, as the rows, the resistors
and the check draw and hold a matched device's cuts together, and as the net's
current passes through a device's cuts at both its ends, a sense resistor's two
heads, a degeneration's transistor's source and its resistor's head: each device
that carries the net's current (`intents.carrying`) joins the matched groups'
members in `intents.enclosed_as_matched`, which the rows, the resistors, the
lowering's first vias and the matched cuts' check read, on each PDK where it
gives a figure, gf180mcuD's contacts and first via1s and sky130A's mcons. A gate
carries no current, so a net that only gates are on is refused, as are a net
that the module doesn't have and a supply or a ground, whose every device would
be drawn so; a placed block's devices are its own statement's. A block that
declines the figure (`no_matched_enclosures`) declines it of matched groups
alone. `describe_intents` lists it in a category of its own, `resistance`, and
`Block.resistance_critical` gives the stated nets. No block states one: G9
measured the candidates that their specs and READMEs suggest, drawn so. The
Miller OTA's nulling resistor RZ, about 1.8 kOhm, and the RC low-pass's poly
resistor are each far larger than their cuts, whose variation their poly's own
spread outweighs; drawn so, RZ cost nothing and the low-pass's area didn't
change. The power switch's and the buck stage's drops, which their specs bound
over corners, pass through many cuts in parallel, whose variation averages;
drawn so, sky130A's power switch grew 23.4 % and its buck stage 25.9 %, each
past its area ceiling, and gf180mcuD's 3.5 % and 0.4 %. A block states one where
its own documents name such a net, quoting them beside it.

*Rejected:* the net's cuts alone, region by region (the rows and the check take
a device's cuts as one, and its current passes through its cuts at both its
ends); a statement of devices (the use says which signal's resistance matters, a
net, as for a speed-critical one); a key of the block's BUILD.bazel (the reasons
of `SpeedCritical`'s); Via2 to Via4 on every matched device's net at the figure,
decision 4's other reading in proposals/done/pdk_rules.md (signoff.md, "A
matched device's vias above its first via1s keep ...": its cost, measured);
every cut at the figure (proposals/done/signoff.md's decision 15).

## Symmetry and matching

**Symmetry is declared in the schematic, as pairs of mirror images.** A module
lists the devices or instances that are each other's mirror image (`symmetric`
in its `intents`, `Symmetric` in `Netlist.add_intents`, expanded to a
`SymmetryPair` intent); a part in no pair is its own. The pairs map each net to
its mirror image, and validation checks that the map is a symmetry of the
circuit: each net has one mirror image, which maps back to it, paired parts are
the same but for their nets, and a port's mirror image is a port. A part's two
ends (a MOSFET's source and drain, a resistor's or capacitor's) may be either
way round in its mirror image, as they are in the circuit, so a switch or a
capacitor between the two sides is its own mirror image, with its ends swapped;
which way round is found from the other nets' images. An instance that is its
own mirror image maps its ports by its module's own symmetry, so a symmetric
block can sit on the axis of its parent; a module without pairs claims no
symmetry, so it can use a symmetric block any way. After layout, an electrical
`ParasiticSymmetry` intent selects comparisons under this map; structural
correspondence alone imposes no electrical equality. *Rejected:* deriving the
map from the rows picture's axis (a mirrored pair is not always a symmetry: a
current mirror's two transistors are matched, but one is diode-connected; and a
symmetry is a property of the circuit, which the schematic can check before
there is a layout).

**A circuit that isn't symmetric declares mirrored pairs, and the nets that they
give mirror images are checked.** A five-transistor OTA's current mirror load
has its diode on one side, so no pairs are a symmetry of it, but its layout
mirrors the input pair and the load to match them, and the input pair's
parasitics matter: the tail's resistances from the two sources, the inputs'
capacitances. Its schematic declares them as mirrored pairs, an intent of their
own (`mirrored` in its `intents`, `Mirrored` in `Netlist.add_intents`, expanded
to `MirroredPair`); a `MatchGroup`, of two parts or more, still says only that
parts must be matched, arranged however the layout likes. `symmetry.partial`
maps each net that has a mirror image when the symmetric and the mirrored pairs
are pairs and every other part is its own mirror image: a net whose terminals
map it to more than one net has none, and neither have the nets it would map to,
as in the rows (see "Nets whose terminals mirror to more than one net are routed
as they come"). In the OTA, `inp` and `inn` are each other's, the tail, the bias
and the supplies their own, and `x` (the diode's gate and drain) and `out` have
none. A part's ends go the way round that leaves the most nets a mirror image
(`_most_mirrored`): a search in which a part whose ends go only one way round
without giving a net a second mirror image goes that way, and the others try
both ways, as written first; it keeps the first map that leaves the most nets
one, and gives up after 1000 tries with the best so far. Validation checks that
mirrored parts are alike, as symmetric pairs' are, that a part is in one pair at
most, that a port's mirror image is a port, and that no mirrored pair is in a
symmetry of the circuit (`complete`) with the symmetric pairs, the other
mirrored pairs as pairs or their own mirror images, and the pairs of resistors,
capacitors or blocks that it needs: such a pair must be declared symmetric, with
those, so that `Mirrored` can't weaken the checks of a symmetric circuit, as a
differential pair declared mirrored without its loads would (the loads, their
own mirror images, would take its outputs' images). Every other transistor is
its own mirror image there, as a layout's rows say which transistors they
mirror, and the schematic must declare those (above): a differential pair whose
cascodes are drawn as a common centroid row is a mirrored pair, though with the
cascodes it would be a symmetry. The symmetry test compares the nets that have a
mirror image where `ParasiticSymmetry` asks it to, and, for any module with
pairs, lists those without one (`unmirrored` in its report), so that a reader
sees what wasn't compared. An instance on its parent's axis still maps by its
block's symmetric pairs only, as its parent maps its ports by them; the block's
own test checks its mirrored pairs. With symmetric and mirrored pairs, the
symmetric ones are a symmetry by themselves, with the mirrored parts their own
mirror images, and the test compares the parasitics of a net that the mirrored
pairs give no mirror image through it: the tail of a differential pair, fed by a
current mirror that the layout mirrors to match it, whose diode is on one side,
has none by the mirrored pairs, but its resistances from the pair's sources
matter as much as without them. *Rejected:* making symmetric pairs partial
instead, so that they needn't be a symmetry (validation would no longer catch a
wrong pair, such as one whose sides' gates are swapped); a `MatchGroup` of two
(a group of two meant something other than a group of three, so a one-bit
capacitor array and a divider of one unit on each side of its output, whose
layouts don't mirror the two parts that they match, had to leave their groups
out, and any block that matches exactly two parts would trip over it); comparing
nothing for a circuit that isn't symmetric, as before (the OTA's tail and inputs
went unchecked, though its offset depends on them); taking a part's ends as
written where the nets' mirror images so far don't say which way round they are,
as the first version did (whether a net was compared depended on the name of an
equalising resistor, or on which way round a resistor's ends were written);
comparing only through the map with both kinds of pairs (declaring a bias mirror
as a mirrored pair, as a picture's check asks, cost the tail the checks that the
symmetry gave it); a validation that searches for a symmetry of the declared
pairs alone (a differential pair declared mirrored without its resistor loads
passed, and its outputs went uncompared) or that lets every other part be paired
(a pair whose cascodes are a common centroid row could be declared neither way).

**Mirrored pairs keep their structural intent, with a name distinct from
matching.** `Mirrored` declares a physical mirror relationship; matching helpers
declare a group's properties however the layout arranges its members. The layout
chooses the axis, finger arrangement, spacing and routing within those
requirements. A passing simulation does not waive the relationship: its models
and conditions need not cover everything that structure protects against.
Accepting another relationship changes the schematic's contract. Electrical
equalities require their own intents. *Rejected:* the pair's former name
`matched`, or an alias of it (easily confused with matching; two names for one
declaration); deriving the requirement from the layout (changing the drawing
could remove its checks); replacing pairs with groups and simulation (groups do
not declare a net mirror map, and simulation does not prove the structural
relationship).

**Matched groups say which parts must match, with explicit properties.**
`minimal_match`, `moderate_match` and `precise_match` emit cumulative bundles of
geometric and electrical requirements. Each expands before hashing into a
`MatchGroup` with named properties; no level is stored on the group. Checkers
consume those properties rather than inferring rules from a grade. A group may
also request properties individually, and intents on the same members combine by
union. A parameter can choose different presets for a family of uses
(`preset_match`, below).

Groups constrain matching independently of structural pairs. The random part of
mismatch is measured by the spec's Monte Carlo populations; geometric intent
asks for checkable layout properties while physical models are incomplete. The
helper defaults and electrical overrides are in
[intents.md](../../intents.md#matching-helpers-and-overrides). *Rejected:* a
target mismatch in millivolts or percent on a layout group (no model connects
every layout effect to it); a stored grade interpreted by every checker
(overrides would be incomplete); groups inferred from topology or layout (the
implementation could erase its own requirement); last-declaration-wins semantics
(could remove independent requirements).

**A matched group is two or more parts of one kind and one unit.** Validation
requires distinct members of the module, all MOSFETs, all PDK resistors, all PDK
capacitors, or instances of one module. MOSFET members have the same polarity,
cell, finger width and length; passives the same cell, width and length. Members
may have different whole numbers of units (a MOSFET's fingers times its
multiplier, or a passive's multiplier), so a group states a ratio as well as a
match. Checks compare members per unit; the symmetry test's coupling compares a
passive group's members on the same two nets together, one electrical element of
their units summed, as the capacitance between the nets is theirs at once
(signoff.md, "The symmetry test's coupling of a group of resistors or capacitors
compares its electrical elements, ..."). Properties on identical member sets
merge; overlapping groups can impose independent requirements. Validation also
rejects a group with no properties, which says nothing that a check can act on
(the merge leaves it out, so that validation sees it), a property value that the
circuit doesn't define (proto3 keeps it; left to the checks, an invalid circuit
would pass validation), and two unmerged groups with the same members, as a
group's members name it in reports and in a target's `known_violations`
(`M1+M2: end_dummies`). *Rejected:* equal total sizes only (would exclude
ratioed mirrors and arrays); mixed device kinds (have no common unit); duplicate
groups with competing grades (explicit properties combine unambiguously
instead).

**A family's preset choices are typed parameters that expand into intents.** The
OTA's `input_matching` and `load_matching` use `ledare.MatchGroup.Level` in the
parameter message. Its schematic, `ota.schi`, states each group's level as
`preset_match(members, level = p().input_matching)`, which maps each valid enum
to its preset; an unspecified value fails ("The preset that a parameter chooses
is `preset_match(members, level = ...)`, ...", below). The circuit stores the
expanded properties, not the parameter enum. Each parameter file states its
choices and why its use needs them. *Rejected:* string choices (misspellings
surface late); a second enum of identical choices (duplicates the preset
vocabulary); implicit defaults (a new variant could inherit a contract its use
never chose); member lists in parameters (which parts form a group belongs to
the schematic).

## Circuits and drawings

**Circuits are fully elaborated, with geometry in integer nanometers.** A
circuit has no parameters or expressions: generators compute every value, so
hashing is exact, netlisting trivial and LVS straightforward, and sweeps and
Monte Carlo belong to simulation requests. Sizes and shapes are integer
nanometers, which keeps floating-point noise out of netlists and hashes and lets
the PDK refuse an off-grid size when a device is made, before DRC; a MOSFET's
width is its finger's (next entry, "MOSFET width is stored per finger"). Ideal
elements belong to testbench modules: validation rejects them in a
manufacturable module, and a manufacturable module's instance of a testbench
module, so none reaches a manufacturable module through an instance either.

**MOSFET width is stored per finger.** The circuit's `finger_width_nm`
(`ledare/circuit/circuit.proto`) is the width of one finger, which is what
layout draws directly and keeps every finger on the grid. For how the ngspice
simulator's netlister writes total width `w = finger width × nf` in SPICE
netlists, see
[ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#netlists)
("The netlister writes MOSFET width as total width, `w = finger width × nf`.").

**Our own circuit schema, modeled on VLSIR.** VLSIR's structure is right: a
package of modules referenced by name, ports in order, connections by port name.
But its devices are untyped key-value parameters with string expressions. We
keep the structure and type the devices.

**Drawn schematics with explicit geometry for hand-designed cells, code for
generated structure.** Both produce the same circuit representation. A drawn
schematic states its parts' grid coordinates, orientations, `wires`, `labels`,
and optional block `symbol`, which render deterministically to SVG and PNG so
humans and agents can read and review the circuit topology like a textbook
schematic; generated structure (arrays, binary weighting) is clearer as code,
which is a script, `<block>.schi.star` ("A schematic in code is a script, ...",
below), and a block's schematic is one of the two ("A block's code makes no
generator in code, ...", below). A block's drawing is its drawn schematic's
file, `<block>.schi` ("A drawn schematic is a file, `<block>.schi`, ...",
below). *Rejected:* code only (hard for humans to follow even for small cells);
ASCII art drawings for `.schi` and `.bench` files (replaced once all drawn
blocks and benches moved to explicit geometry: ASCII diagrams were fragile to
align, carried no real device or block symbols, and could not render clean
vector schematics;
[../proposals/done/schematic_geometry.md](../../proposals/done/schematic_geometry.md)).

**A diode's terminals are `a`, its anode, and `c`, its cathode.** The built-in
diode symbol states the polarity visually (`a` at the anode, `c` at the cathode,
conducting downward in canonical orientation), and LVS checks polarity against
the substrate or well. *Rejected:* terminals named for the symbols of one PDK
(GF's `p` and `m`, SKY130's `d0` and `d1`).

**Source locations are excluded from the content hash.** Editing whitespace or
geometry coordinates in a drawing shouldn't invalidate cached simulations.

**Code for wiring that only connects parts to named nets.** If every connection
in a schematic would sit under a label rather than connecting through wires that
show the topology, write the connections in code: a block's schematic as a
script ("A schematic in code is a script, ...", below), and a testbench of
Ledare's Python tests and fixtures with `Netlist.add` or `Netlist.place`. Such a
drawing is already a connection list, spread across coordinates and labels; code
keeps each part, its value and its connections together. Keep drawings whose
arrangement and wires help a reader follow the topology, as in the inverter's
schematic; a block's bench draws its fixture in its `.bench`
([bench_format.md, A bench](../../bench_format.md#a-bench)). A testbench built
with `Netlist` uses `Module.TESTBENCH` and builds with `ground(GROUND)`,
preserving the names that analyses and probes use. *Rejected:* drawn schematics
for every hand-written circuit (placement work without the readability benefit
when every connection ends at a label); code for every testbench (a bench may
have topology worth drawing); a new wiring API for Python testbenches (the
existing `Netlist` already expresses these connections).

**A manufacturable module's net that is no port joins two connections at least,
and a port one; a connection left open on purpose is `no_connect()` in its net's
place, and a port that joins none states `no_connect=True`.** A mistyped net's
name is a second net, which nothing else would find: validation counts no net's
connections, and LVS compares the layout with the same circuit. So
`Netlist.build` and `schematic_geometry` refuse it, in code and drawings alike,
naming the part, its connection and, as a hint at the name meant, the module's
nearest net by name. A drawn schematic holds every present terminal and port
connected and every non-port net to at least two of them when its connectivity
is resolved.

- **`no_connect()`** puts the connection on a net of its own, named by the
  connection as a drawing names an unlabelled net (`XC.outn`), or by its
  argument (`no_connect("spare")`). A second connection on that net, or a port
  of its name, is refused. A drawing has no spelling of it: no drawn block
  leaves a connection open, and one that must can be code.
- **A port's `no_connect=True`**, as the capacitor array's and the power
  switch's `vss`, the substrate that the layout taps and no device has a
  connection on (`ground("vss", no_connect=True)`), is refused where a
  connection is on the port.
- **Neither leaves a mark in the circuit**, whose bytes name its module: an open
  connection is its net, and a port so stated the port, as before.
- **Testbench modules aren't held:** a programmatically built testbench may
  leave a node on one connection to read it, or declare one that it doesn't use;
  a `.bench` fixture likewise allows a single-connection labeled net for
  probing, while its geometry checker requires at least one element connection
  on every net (refusing floating nets).
- **A gate left open still fails** the floating gates' check ("A gate needs a
  path to a port ...").

*Rejected:* `netlist.net(name)` as the statement of an open connection (it is
how a drawing states each of its labels, and a bench a node); a mark in the
circuit (every module's name would change); the check in validation (it reads a
circuit, which holds no statement of what is open on purpose); ports left out of
the rule (a port that nothing connects would pass unstated, where the Starlark
scripts of proposals/done/procedural_schematics.md, "Nets", state it as Python
does).

**No two of a module's nets, and no two of its parts, differ only in case.**
ngspice lowercases the deck that it reads, and netgen reads SPICE alike, so `en`
and `eN` would be one node, and `M1` and `m1` one card; the netlister refused
them (netlists_and_simulation.md, "Netlists"), but only when a spec simulated
the block, once a run, naming the module's hash. Names are ASCII (`names.rs`),
so the fold is ASCII's and exact. A script's host refuses the later spelling in
the order of the text, at a port's word or the first connection on the net,
naming the earlier one ("A script's errors stand at its places", below); a
drawing refuses it at its port, label or wire, the nets in their names' order,
and a part at its own; validation refuses it in every module, a testbench's too,
which SPICE reads alike, naming the module, for a module made otherwise and a
parent that places it. A bench's fixture refuses its own
(ledare/spec/format/geometry.rs). *Rejected:* names whose case is significant,
written to SPICE under an escape (every reader of a deck, of a simulation's
vectors, of an extracted netlist and of LVS would undo it, for nets that a
reader would take for one); net names in lower case alone (a net of a connection
left open is named by its part, `XC.outn`, whose name is capitalised); the
netlister's check alone (it finds the mistake late and nowhere in the script).

**A manufacturable module's net doesn't begin with a name that the extraction
gives a device.** Magic's extraction names a block's devices `X0`, `X1`, ...,
and the nodes of a net's resistor network `<net>.t0`, `<net>.n1`, ...
(signoff.md, "A net that wire resistance splits has a node with its name"), so a
block's net `x2`, or `X1.y`, has extracted nodes whose first name is a device's,
which ngspice reads as nodes inside that device; the grammar of Magic's netlist
refuses them (netlists_and_simulation.md, "Netlists"), but only when a
post-layout spec reads the extraction, after layout, DRC and LVS have passed, as
a downstream flip-flop's series node `x2` found. So a net whose first name,
before its first `.`, is `x` or `X` and a number as Magic's `%d` prints it,
without a leading zero (`x0`, `X12`; `x01` passes, as ngspice keeps `x01.t0`
apart from `x1.t0`), is refused where it is written: a script's host at a port's
word or the net's first connection, a drawing at its port, label or wire, and
validation in every manufacturable module, naming the module
(`schematic_words::extracted_device_name`, validate.rs's and validate.py's
`extracted_device_name`). A testbench's nets aren't extracted, and are its own.
A part may still be named `X1`; a net named after its connection, `X1.outn`, may
not. The name alone, `x2` beside `X2`, is a node of its own in ngspice
(ledare/sim/cards_ngspice_test.py), which the extracted netlist's grammar and
the deck compiler take; it is refused here because the extraction splits the
nets between devices into networks of dotted nodes. *Rejected:* renaming the
extraction's devices (any X card's name is spelled as some net's could be, so a
renaming would have to avoid each block's nets, and device names reach the
extraction's device records, the symmetry test and goldens); refusing `x` and
digits as the net's whole name alone (`X1.y` collides alike); the extracted
netlist's check alone (it finds the mistake after layout and in no schematic);
refusing only what joins a node inside the device's subcircuit (it needs each
PDK cell's inner nodes, which the grammar doesn't read).

**A net's name is an identifier or the connection that names it, and a net has
that one name wherever an author asks for it.** A net's name, as a drawing's
wire or label or a script's net argument states it, is a letter or `_`, then
letters, digits, `_`, `[` and `]`, or a connection's form, a part, `.` and a
connection of it that is on the net and is the first of the net's connections in
alphabetical order, by bytes (`wire(net("M1.d"), [term("M3.s"), term("M1.d")])`,
the StrongARM's); a script's `no_connect()` meets it as it names its net,
`XC.outn`. A name of no connection's form (`a.b.c`, `bus[0].tap`) is refused at
its reference. A dotted name of another connection on the net or of no
connection on it (`a.b`) is refused (`schematic_words::dotted_net_problem`,
which reads a connection's form by `circuit_references`), once the module's
connections are on their nets, as a name connects the connections that state it
and is then held to them: a drawing at the wire's or the label's statement, a
script at the first connection on the net in the order of the text. Where a net
is asked for, another connection on it, a device's terminal or an instance's
port by a connection's form, is refused with the name to write: a script's and a
drawing's intents, "`sensitive` names `M3.s`, which is on the net `M1.d`; write
`M1.d`" (`schematic_words::connection_on_net`, `on_the_net`), and every step of
a layout that refuses a net through `statements::net_problem`, "'M3.s' is on the
net 'M1.d'; write 'M1.d'" (routing.md, "A net that the schematic hasn't is
refused in one wording, ..."). An exceptions file's item that names a net by
another of its connections, or a placed block's net by another of its names, is
refused as stale, as an item that no check finds, without the name to write: a
check's findings print the one name, and an item is copied from a finding, so
the hint adds little. A dot means "terminal of"
(proposals/done/names_and_terminals.md, "References"), and one net named two
ways would be two texts where a search, a sign-off item's comparison of strings
or a reader of a connection's form as a terminal meets one of them. It is a rule
of what an author writes, not of the circuit: validation, the circuit's messages
and Ledare's own modules, whose dotted nets no author writes (an extracted
block's flat `XX1.mid`, the metered testbench's), are as they were, as is
Python's `Netlist`, which builds testbenches and fixtures. A net named by a
connection is renamed when an edit gives it an earlier connection, as before; a
name of its own is the remedy. *Rejected:* the exceptions' extraction given each
reader's circuit, or each check's refusal of a stale item given the circuit, to
tell such an item the name to write (a circuit wired into the extraction's
action or every check's reading, which read no schematic, for a hint at a name
that the reports print); one name per file (a file could say `M3.s` where the
reports say `M1.d`, and a search for the net would miss half of it); the rule in
validation (it would refuse Ledare's own modules' dotted nets, and a circuit
holds no place to stand an error at); a check of a name at its call (its
connections aren't known until the module's are on their nets); any dotted name
taken (a probe of `M1.d` is to read the terminal, which a net of that name of
another connection would contradict).

**A block's parameters contain the parameters of the blocks inside it, which the
build fills in from their targets.** A parameter message has fields of the inner
blocks' parameter types (a buffer's `first` and `second` are
`InverterParameters`), so required fields are checked at every depth and a sweep
or an optimizer sees every size. A parent names each such field's block, a
target, in `children`; its `<name>_<pdk>_parameters` fills the field in from
that target's built parameters, which the parent's own files may not set, and
every block's `<name>_<pdk>_children` test fails if its schematic or a bench
places another block's module at parameters that no child has, so that every
cell placed is one that its own tests check. A module of the block's own code is
its own. A script's child is the child's built circuit, `child("dac")`, where a
Python generator calls the child's generator: the build gives the parent's host
action the circuit that the child's target built at the parameters that fill in
the field. *Rejected:* a generator that computes another block's parameters (no
target checks the cell that it places); block code that reads the inner block's
files (file I/O). The next entry says how.

**A parent names its children's targets; the build fills in their fields, and a
test checks the instances.** A block's parameters contain those of the blocks
inside it (above), and `ledare_block`'s `children` maps each such field, a
message of a block's parameters type, to the target of the block placed with it,
its `name`, as `{"mismatched": ":mismatched"}` in
ledare/tests/known_failure_test. The block's LedareBlockInfo names its children,
each with its label, generator, processes and built parameter files, so that a
check, and a variant's parameters, are built from the block's target alone.
`name_<pdk>_parameters` is `_block_parameters`, a rule of ledare.bzl that reads
each child's built binary parameters and descriptor set on the process from its
LedareBlockInfo and runs `//ledare/params:merge_parameters` to merge the
parent's optional Stage-1 compiled file without the check of required fields,
fill each child's field from the child's `.binpb` file, check the whole, and
write deterministic `name_<pdk>_parameters.binpb`. It fails if the parent's file
sets a child's field, which would state the child's sizes twice, if the field
isn't a message of the type that the child takes, or if the child has no
parameters on the process. The children are among the dependencies of the
parent's code, `name_code`, so that an unfinished child fails the parent's
`name`, printing its entries, as it fails the rule. A parent whose schematic is
a script reads its children's circuits: each child's `name_schematic_circuits`
gathers its `name_<pdk>_schematic_circuit` on each of its processes, and the
parent's `name` takes them, so that its LedareBlockInfo gives each child's
`circuits`, which the parent's host action reads, a variant's from its block's
provider, as a layout takes its children's cells (blocks.md, "A block's
schematic is a script or Python's, never both, ..."). A parent of Python's takes
none. The children test builds a script's parent through its generator, of its
generator file, whose children are the children's generators, so it classifies
their modules as a Python parent's.

Every block's `name_<pdk>_children` builds the block's schematic from the
complete parameters, and its spec's benches, as the first stage of each
measurement builds them at each condition, and every DC state that its spec
declares at the nominal condition; it fails, naming the instance by its path and
how its parameters differ from the nearest child's, if a module that another
block's code made doesn't have the generator, the same object, and the
parameters of one of the children (ledare/children.py), and for a child whose
use runs cooler than the block's (`cooler`; specs.md, "A child's use runs no
cooler than its parent's, ..."), for which it reads each child's spec and
requirements too. A module is classified in that order: a child's (a child's
generator at its parameters), whose inside its own tests check; misplaced (a
child's generator at other parameters); the block's own (its generator, wherever
that is defined, as `ota_low_offset`'s is the OTA's), whose inside the test
checks but not its parameters, so an array's unit cell needs no target; and
misplaced if another block that the block depends on declares the generator, or
else defines it in its sources, which the `_depended_on` aspect gathers from
those blocks' LedareBlockInfo and PyInfo, and the block's own otherwise, as a
helper's. A target of the same block's code, LedareBlockInfo's `owner`, is no
other block, so a variant's block's helpers are the variant's own. A generator
knows the module that defines it (`Generator.module`) for that last rule.
Nothing is simulated, so a later stage of a measurement, and a DC state at
another condition, must not place a block that the first stage and the nominal
one don't. A block that names no children has the test too, so a parent that
forgets them fails. An undeclared instance takes no entry of `known_violations`,
as a post-layout shortfall does, because declaring a variant of the child at the
sizes that the parent needs is the fix. A child fills in one message: a repeated
field or a map, which no parent has, can't be named by one target, and the
merger refuses one; a list of targets that the macro flattens could name a
repeated field's elements. A block without a spec, as `dac_comparator` is, has
no benches, so the test builds its schematic alone. A sweep reports rather than
fails, as it may vary a child's fields: its arguments carry the children on each
process and the other blocks, as the test's do; it classifies each variant's
schematic and benches alike (`undeclared` in children.py), names in the
variant's report each module that the test would fail for, compared with the
child whose field the variant changed where that holds its parameters, and
checks the variant all the same, also where its benches can't be built, which
the report says. A winner that needs such a cell makes it a target before it is
adopted: a child's module at other parameters as a variant of the child, another
block's module that is no child by naming its target in `children` (sweeps.md,
"Children"). *Rejected:* a composition script per parent, as
`composed_parameters.py` was (a tool of each parent's own, and nothing checked
that the cells placed were the children's); the parent restating its children's
sizes (written twice, at sizes that no target checks); the test only for a
parent that names children (a parent that forgets them would pass); comparing
circuits rather than generators and parameters (a parameter that only the layout
reads, `pins`, makes another cell of one circuit); the block's own modules
first, as the test first classified them (a child whose generator's module
counted as the block's was never checked); classifying by module alone (a
declared generator that a shared helper or factory defines would be the block's
own, and the block's own generator in a helper library in `deps` another
block's); the check in the action that builds the parameters, which every target
of the parent needs (one finding would stop all of them, and building the
benches needs the spec and its requirements, which the parameters don't); the
children from the macro's attribute alone (a variant, in another package, has
only the block's target); simulating later stages to find their benches (the
test would need the pools' results); a sweep that refuses or skips a variant
that places such a cell (a parent's sweep is how its children's sizes are
explored, before one is declared), or that doesn't name it (its winner would
fail the children test only once adopted, and the `match` column counts the
cell's shortfalls as the parent's, without saying which cell it is); a sweep
that classifies only the benches of the tests that it runs (a winner's children
test builds them all).

**A block at other sizes, or for another use, is a variant of it; another block
only where its measurements or layout differ.** A spec has one set of limits per
PDK and a block one set of parameters per PDK, so the same circuit at other
sizes, or for a use with other conditions and limits, needs a target of its own,
which runs the whole suite there. Where the spec measures it as it measures the
block, and the block's layout generator draws it, though its parameters may
choose another of its layout's arrangements (the StrongARM's stated `pins`, the
inverter's well tap that `inverter_x3` sets on sky130A; layout_library.md, "A
child's layout never depends on its parent, ..."), that target is a
`ledare_variant` of the block: a declared parameter set, with requirements of
its own and every check of its block, at its parameters and requirements, under
its own name (`current_mirror_ratio1_sky130A_postlayout`). It has no code: its
`name` forwards the block's target, so a parent imports the block's code through
it, and its checks read the block's generator, spec and layout generator from
the block's LedareBlockInfo (blocks.md, "A variant is made from its block's
target, ..."). A size that keeps the block's requirements lives with the block
(the current mirror's five, the voltage divider's `units2_2`); a variant for one
parent's use lives with that parent, which names it as its child (the buffer's
second stage, `inverter_x3`). How it may differ from its block is the next
entry's. Where how a target is measured differs, or it needs a layout generator
of its own, it is a `ledare_block` of its own, declared in the first one's
package: `ota_low_offset` measures its offset's drift and its offset under
gradients, which the OTA's spec doesn't, and draws its own layout, while
`ota_fast`, which the OTA's spec measures as it needs, is a variant (blocks.md,
"ota_fast is a variant of the OTA; ..."). Such a block has its own spec,
parameters and, if it draws with one of its own, layout generator in its `srcs`,
and the first block's library in its `deps` for the schematic and the bench.
Declarations in one package can use each other's targets. Each file is in one
block's `srcs`, so that it has one owner and one purity test; Bazel would accept
a file in two, so that is a convention, not a check. The generator and the
layout generator are named by module, which the library provides, so they may be
in another block's library in `deps`, as `ota_low_offset` uses the base OTA's
schematic and bench, whose purity test checks them. `ledare_block` and
`ledare_variant` make a target's golden test (`<name>_layout_golden`) when it
sets `layout_golden =` (the OTAs' and the current mirror's are in `golden/`), so
each opted-in target pins what its layout generator draws from its own sizes.
The schematic's mirrored pairs come with it, so every variant's layout must
mirror them, whether its target needs matching or not. *Rejected:* a block per
size, as the current mirror's five were (each restated the block's generator,
spec and layout, and had code, binaries and a purity test of no sources of its
own); variants as parameter files under one block (one spec, one set of limits,
and no checks at the variants' sizes); spec subclasses for another use
(subclasses of a class with state are fragile); per-block variant macros, or a
struct of a block's arguments (boilerplate in every block, and a package naming
another package's sources); a package per variant (the variants' parameters and
results apart from the block they size, which they are compared with); a copy of
the schematic per variant (two drawings to keep alike).

**A variant states its parameters as what differs from its block's, in files,
and outside the block's package only the fields that the block exposes, which
are checked of what it states (proposals/done/symbolic_block_macros.md, step
2).** Where a target's parameters differ from a block's in a field or two, it
states those fields rather than copies of the files: a variant's merge over its
block's (above). `ledare_block` and `ledare_variant` take files,
`parameters_files` and `requirements_files`, each keyed by process (the PDK's
name), textproto files or files that a rule writes, and `processes`, the
processes on which the target states no file. Per process, a block's file comes
first, then a parent's children's fields, which it may not set (above); a
variant's block's built file comes first, then the variant's file, merged over
it as a sweep's variant merges (`parameters.replaced`), by the fields that the
file sets, so that its `[]` leaves the block's values, then the block's
children's fields, filled in again. A block's processes are the keys of
`parameters_files` and its `processes`, each a key of the block's `pdks` table,
checked when the BUILD file loads, as a misspelled one would leave the PDK meant
with its file's values; its requirements name the same ones, and there is no
value for all processes. A variant's are the keys of its files and its
`processes`, each one of its block's, which its rules check, and `processes`
keeps a process as the block has it. A dict that a BUILD file composes, of a
`.bzl` file's constants or shared by several targets, reaches a target as a file
that `ledare_values` writes (ledare/values.bzl; blocks.md, "A block's parameters
and requirements are compiled to deterministic binary protos ..."), which maps
each dict onto the message by its descriptor (`with_values`): nested dicts
become messages, lists repeated fields, enum names their values, and
`{"um": 3.6}` a `Length`. Over a file of its own a key replaces the file's
value, a list or a map too (`[]` and a map's `{}` empty them), and a dict for a
message is merged field by field, but for a quantity, which merges whole
(specs.md, "A BUILD file states a quantity whole, ..."); no value unsets a
field, so a block that needs one unset has files of its own. For a variant,
given its block and the kind of values, it writes an overlay, the fields that
the dict and its own file set, which the variant's merge applies as it applies a
file; so a variant can't empty a list or a map of its block's, as its file
can't, nor set a `oneof` back to a member that its file switched away from, nor
set a field of implicit presence to its default, which no file holds, as it
isn't written, and which `write_values` refuses of a variant's dict, naming the
target, the process and the field's path, rather than leave the block's value
silently (no block's message has such a field); and the user would have a
variant state its values otherwise, one by one, which is a proposal of its own
(the user's decision 15 there). What a variant needs of its block's unset, a
singular field too, or a list or a map emptied, it names in `clear`, a path of
field names joined by `.`, which `merge_parameters` clears of its block's built
parameters before its own merge over them, as a sweep file's `clear` did
(proposals/done/bazel_sweeps.md, step 1): it may clear what it may set, never a
field that a child fills in, and no required field, which the merge would then
find unset in the base that it checks. Step 2 found no variant whose built file
that changed: each target's built parameters and requirements are the bytes that
they were. A check holds each value to its field's kind and the keys to the
fields' names, so that a misspelled or ill-typed field fails that build, naming
the target, the process and the field's path. A dict reaches
`//ledare/params:write_values` as `json.encode` on its command line, an action's
argument, not a file format, so the rule against JSON files stands. In the
package of the block whose parameters message it is, which LedareBlockInfo's
`owner` names (the block's own label, which a variant copies, so that a variant
of a variant, or of an alias, is judged by the block that owns the message, not
by the target that it names), a variant may set any parameter: the block's
author declares it. So may a sweep's variant, wherever its sweep's package is
(blocks.md, "A sweep's targets are `testonly`, ..."). Elsewhere, it may set only
the fields of the block's parameters message that the block exposes,
`[(ledare.variant) = true]` (an option of `ledare/parameters.proto`), each
whole, and the step fails, naming the field and the fields that the block
exposes, if its file sets another; and `ledare_values` fails so for a variant's
values, checking each field that its own file sets and each key of its dict
before it joins them, from the block's LedareBlockInfo and its own label, as a
key can leave nothing in the overlay, as an empty list does, which a check of
the overlay would pass (the same check as the merge's, on the params crate's
public API, which `write_values_test` holds equal to it). The members of a oneof
are exposed alike, or the step fails: setting an exposed member would clear an
unexposed one. A block exposes the sizes that a parent would choose, not the
choices that its layout and spec rest on: the exposed fields are its public API,
which other packages' variants depend on, and which it changes as it would an
API, so the user decides on them. It exposes a field once a variant in another
package needs it, not before: the inverter exposes its widths, which the
buffer's second stage sets, and not its length, which no variant elsewhere sets,
so that no other package changes its channel length before the inverter's
package decides that it supports another. Only the fields of the parameters
message are read, not those of the messages in it, so a top-level field is
exposed whole or not at all. Deferred: an option that lists a top-level field's
sub-paths that variants may set (`(ledare.variant_paths) = "w"`), for a size
message such as `ledare.MosfetSize`, of which a block would expose the width
alone; no block needs it yet. A variant may change any requirement, tighter or
looser, with no option: what a use requires is the use's to state, and the
variant's checks hold it to that. No variant sets a field that one of its
block's children fills in, which is the child's target's. *Rejected:* copied
parameter files (the base's comments and sizes, kept alike by hand); inline
textproto snippets, `overrides`, which this replaced (a dict can be computed, by
comprehensions and from `.bzl` constants, and its errors name the field's path);
inline dicts on the macros, `parameters` and `requirements`, which this replaced
(no symbolic macro's attribute holds a nested dict, and a value that a file can
state is a file's, with its comments; the user's decision of 2026-12-02,
proposals/done/symbolic_block_macros.md, decision 6); `ledare_values` writing a
variant's whole merged file (it would keep a dict's power to empty a list, but
the variant's merge would then have to skip its block's values, and couldn't
check which fields the variant set); checking the overlay rather than what the
variant states (a key that leaves nothing, as an empty list, would pass where
the merge of a dict refused it); `proto.encode_text` on structs (neither runs in
BUILD files, it quotes enum names, which the parser refuses, and it encodes
nested dicts as maps); `ParseDict` alone (it also takes the fields' JSON names,
`inputPair`, numbers as strings, a bool as a number, an enum's number, and None,
which clears a field); a value for all processes (which processes a block has
would be implicit); appending a repeated field's values to the base's, as
`MergeFrom` does (a base that states pins would get each port's twice); merging
when a test reads the file (each tool that reads parameter files would need the
values, and a typo would fail every test rather than one build); choosing in the
layout code by the block's name (a choice that no parameter file states, which
sweeps and goldens wouldn't see); every field settable from any package (a
block's every parameter would be its API, and its owner couldn't change a layout
choice without breaking another package's variant); every size that a parent
might choose exposed before a variant needs it, as the inverter's length was
proposed (an API without a user, which another package could start to depend on
without the block's owner deciding that the block supports it); the exposed
fields listed in BUILD (beside neither the message nor its descriptor, which the
step checks against, and in every block's BUILD file); the option read at every
depth (a message type that blocks share, `ledare.MosfetSize`, would expose its
fields in every block that has one, and a child's fields are the child's); a
requirement option like the parameters' (a use states what it requires, which
the block can't foresee).

**Typed device terminals.** A MOSFET has `d`, `g`, `s`, `b` fields rather than a
generic terminal list.

**Code that branches on a device's kind matches every kind, and what is a kind's
alone is in `devices.KINDS`.** `devices.kind` returns `devices.Kind`, a
`Literal` of `Device`'s oneof, which a test holds to the proto. A site that does
something different by kind is a `match` with a case for every kind, those that
it leaves alone in a case of their own with whatever message it gives them, and
`typing.assert_never` last; a fact of a kind that a site reads as data (its
terminals, its ends that are the same either way round, whether it is ideal, the
descriptor's, the device sizes' and the voltage figures' fields of its classes,
its SPICE letter and its extracted netlist's, whether it is a passive of units)
is a field of its entry of `devices.KINDS`, which has no defaults. A new kind is
then a change that ty and the tests enumerate: each match that lacks its case
fails ty, the table's entry fails until it states every fact, and a test ties
the table to `Kind` and to the protos' fields that it names. G15's junction
diodes (commit 70e853967) had to find every site by grep, and one that is missed
fails silently, as a chain's `else` or a set of kinds treats the new kind as
another. A test of one kind alone, as a filter of MOSFETs, stays a comparison: a
new kind is none of it. Logic stays where it is: the table holds facts, never a
choice that a site makes. In Rust, a site matches `device::Kind` with an arm for
each variant and no `_`, so that the compiler names it, and
`circuit::devices::facts` gives the facts of `KINDS` that the Rust reads, which
the circuit parity test holds to the table ("The circuit's library is Python's
and Rust's, ...", below). *Rejected:* `if`/`elif` chains with a fallback and
sets of kinds (a new kind silently takes the fallback or is left out); a
wildcard case or arm (ty or the compiler can't name the site); each module's own
dict of a kind's facts (the same fact in several places, each to be found); the
facts as options of the proto (a generated table for what only Python reads).

**The circuit's library is Python's and Rust's: the crates `circuit` and
`pdk_classes` copy what a script's finish, the rows' placement and the
procedural layouts' host call of it, and the circuit parity test holds the two
equal, so that a change of one changes both.** The finish of a schematic script
is Rust's (proposals/done/procedural_schematics.md, "Step 7 in detail"), and so
are the rows' placement's request and its pairs' check (the crate `rows_inputs`,
proposals/done/procedural_layouts.md, step 2a), which read `circuit`'s symmetry
(`pairs`, `mirrored`, `partial`, `complete`) and its intents' `matched_members`,
`resistance_critical` and `enclosed_as_matched`, and a layout script's
`matched_nets` (the crate `procedural_layout`, step 3b), which reads its
symmetry and electrical.py's `covers`; but the benches' testbenches and Ledare's
`Netlist` and circuit-parity tests build circuits in Python in their process,
and sign-off reads a circuit's symmetry and intents there, so Python's library
stays until it has no caller but Ledare's tests; then the copies end. What only
the Rust calls is the Rust's alone, held by its crate's tests, not copied: the
intents' `asking`, the groups that ask for a geometric property, which the rows'
request reads, and whose Python went with its last caller, the Python request
(step 2a). A module's name ends in its content's hash, so the copy writes the
Python's bytes and words: each function keeps its Python's name, fails where the
Python raises, with the Python's error in its words, `Missing` for a `KeyError`
of a lookup and `Unsupported` for a `ValueError` of an input that no caller
gives, and never panics. `circuit` (//ledare/circuit:circuit_rust) copies what
the finish calls of ledare/circuit, `pdk_classes`
(//ledare/pdk:pdk_classes_rust) pdk.py's `Pdk` and its classes with parts.py's
PDK parts, and `procedural_finish`, the finish's crate, is on both, none of them
the host's. ledare/circuit/parity holds them: `parity.py` answers in Python what
`circuit_answers` answers in Rust, of every block's, variant's and fixture
block's circuit, as it is and scrambled (`name_circuit_parity_test`, which
`//blocks:circuit_parity_tests` gathers), and of a corpus of cases, wire cases
and requests (`cases_test`), a request's devices and intents replayed by its own
copy of the Python finish's few lines, and fails on a difference, printing both
sides. A change of the library changes both languages in one MR, or the parity
fails. *Rejected:* Python's library calling the Rust through a PyO3 extension,
so that nothing is written twice, as layout_library.md's pieces moved
(proposals/done/procedural_schematics.md, the user's decision 16): it would join
Python to Rust for the drawings, the one caller that matters, which a schematic
format of data is to replace; a Rust test of the Python's outputs alone (it
holds no error, and a script's circuit is the Rust's); one crate for all of it
(a reader of circuits would carry the PDK's parts, which Python keeps in another
library).

**Scalar nets only (for now).** SPICE and LVS are scalar. Buses can be added as
authoring syntax that expands to scalar names.

**Post-layout netlists stay as SPICE files.** A module can refer to an external
SPICE subcircuit, so pre- and post-layout spec runs differ only in which module
the testbench instantiates.

**Module names start with a letter.** A module's name is its generator's name
and a hash, and also the name of its layout's cell; a script's generator is
named by its file's name, which no Python module's name need be since the build
writes none (proposals/done/symbolic_block_macros.md, step 1), so the validation
alone holds it. Magic keeps a cell named `_chain_<hash>`, but its netlists call
it `x_chain_<hash>`, for LVS and extraction alike, so LVS fails and the
extracted netlist doesn't fit the schematic. Validation rejects such modules
wherever they are made, layout or not. (Other names, such as capitalised ones,
Magic keeps.)

**A gate needs a path to a port through channels and resistors.** Validation
rejects a manufacturable module with a floating gate: in a graph of its nets,
each MOSFET's drain and source and each resistor's ends are joined and its ports
are driven, and a gate floats on a net in a part of the graph that no port is in
(ledare/circuit/floating.py). Only capacitors, if anything, set such a net: it
has no DC potential, and in processing it collects charge that nothing drains.
Electrical rule checkers (Calibre PERC, CVC) report it, GF180MCU's ANT.16 calls
a failing antenna node with no connection to COMP an error, and neither PDK's
decks check the circuit (proposals/done/signoff.md, "Floating gates"). It needs
no figure from a PDK, so it is an invariant on every PDK, as a short is, and
fails where the mistake is made, naming the module, the nets and the gates on
them (`X1/M2` for a child's).

- **A switch that is off is still a path**: a node sampled through it is defined
  while it conducts.
- **A module is checked with what it places**, each child joining its ports as
  its own channels and resistors do, so a parent finds a child's input that only
  the parent's capacitor feeds. A child's own floating gate is the child's
  problem alone, not repeated in each parent.
- **The check can't see through a module of cards.** A module of cards, as an
  extracted layout is, joins all of its ports, the most that what it holds could
  join, as it makes no potential of its own. So a parent's gate that only such a
  child's port reaches passes wherever another of its ports reaches a parent's
  port, as its supplies always do. Seeing through it would take the reach of the
  schematic that it was extracted from, which `extracted.block` holds
  (`Block.schematic`) and validation, reading the package alone, doesn't; a
  manufacturable module that places one, which none does yet, would need it.
  *Rejected:* each of its ports driven (never stricter than joining them, and
  blind also where none of them reaches a parent's port); none of its ports
  joined (it would refuse every gate that an extracted child drives, as an
  extracted inverter drives the next one's).
- **Testbench modules aren't checked**: their sources drive what a bench means
  them to.
- **A node meant to float**, a floating-gate device or a capacitively coupled
  input with no reset, would need an intent, `Floating(net, why)`, once a block
  has one.

*Rejected:* a gate's net without a drain, source or resistor's end on it (it
passes a net that a drain reaches from another floating net); checking each
module alone, its ports driven (a child's input that its parent feeds through a
capacitor alone would pass in both); a switch as no path (every sampled node
would float); a check after layout or a test per block (the mistake is the
schematic's, and validation finds it when the module is built, in every target
that builds it); entries in a block's lists (an invariant takes none).

**Ordered port groups live on `Port.group` as one contiguous run per group in
their own namespace, included in canonical circuit identity and tracked by value
identity in schematic scripts (`proposals/done/port_groups.md`).** A module's
flat `ports` list remains the module's port order; each member stores its
optional group name in `Port.group` (empty when ungrouped, so ungrouped circuits
keep byte-identical serialization and content hashes). Because a parent script
can change its elaborated circuit when a child's group membership or order
changes without changing the ports' order, `Port.group` is hashed into the
module's canonical identity and preserved through post-layout extraction.
Validation in both Rust and Python enforces the existing `is_name` identifier
rule and requires every group to occupy one contiguous run; both `.schi` and
`.schi.star` reject empty groups, nested groups, and duplicate group
declarations (including adjacent duplicates, which would otherwise silently
merge into one run). Group names occupy their own namespace separate from nets:
a group never claims a net position, so adding a group never breaks private
routing or reserves a net name in a parent. In `.schi.star`, port and port-group
reuse and unused-declaration tracking key on value identity rather than
spelling, so reusing the same value twice or discarding a `port_group(...)` and
declaring another with the same name is refused cleanly. *Rejected:* a separate
table of group member names (must be kept in sync with `ports`); reserving group
names against net names (breaks existing private nets and leaks grouping into
parent net naming); tracking discarded groups by name alone (masks a discarded
declaration when a second same-named group is passed to `ports`).

## Scripts

A schematic in code, its format, its host and finish, and the Python that
imports its generator ([../schematic_scripts.md](../../schematic_scripts.md);
[../proposals/done/procedural_schematics.md](../../proposals/done/procedural_schematics.md)).
A change to a script reads the entries that govern the part it changes.

**A schematic in code is a script, `<block>.schi.star`, that a Rust host
evaluates in a build action.** Its file is Starlark that the `starlark` crate
(0.14.2) evaluates, statements at the top level, with no `load`, no type
annotations, no f-strings, and of the crate's library Starlark's specified
functions alone, no `print`, `struct`, `json` or `debug`. The host gives it no
PDK, clock, randomness, file or environment, so a script is a function of its
inputs and pure by construction, where a Python generator's purity is a lint's
word, which "catches mistakes, not determined circumvention" (blocks.md, "Strict
scope, enforced by the build"); and none of Ledare's programs need import a
block's Python to build its circuit. A schematic needs little of a language:
none of the five that blocks wrote with `@generator` imported numpy, used
`while` or defined a class. Its name says its dialect: Ledare has two Starlark
dialects whose words don't mix, a schematic script's and a procedural layout's,
`<block>.stk.star` (routing.md, "A layout in code is a procedural layout, ..."),
so a reader, an editor or an agent tells from the file's name which host runs
it, and the build refuses a bare `.star` with that reason (the user's decision
of 2026-11-20). The double extension pairs it with `.schi` by role, as both fill
a block's `schematic`: a `.schi` is a drawn schematic, a drawing and its
intents, and a `.schi.star` gives a block what a `.schi` gives it, its circuit
and its intents, but as a netlist that the script states, with no drawing.
`.star` stays last, which editors, GitLab and Buildifier know. A drawing stays
the form of a schematic that a person designs ("Drawn schematics with explicit
geometry for hand-designed cells, code for generated structure", above); a
script is for parts that follow from the parameters, and for wiring that only
connects parts to named nets. A script states one module, the block's, by
declarations at its top level, as a BUILD file declares its package's targets:
`ports([...])` once, each `inp`, `out`, `inout`, `supply`, `ground`, `bias` or
`clock`; each device by its kind's word, `nmos("M1", "core", d = ..., ...)`,
with the PDK's class by the name that its descriptor gives it as its second
argument, always written; `instance(name, child("dac"), **pins)`; and
`intents([...])` once at most, in the order of the declarations, which the
module holds canonical ("Schematic intents compose through the schematic's one
list of them, `intents`", above), of the words of every declaration of
ledare/schematic/intents.py, each its class's name in snake case taking what the
class takes, `symmetric(part("XP"), part("XN"))`, a group property alone over
its members, `common_centroid([part("C0"), part("C1")])`, and the three presets
by their helpers' names; so a script states whatever a drawn schematic's
`intents` can, and the finish makes each class from its word's declaration. A
group property's word is the name that a preset's `without` and `electrical`
give it, and the finish reads both from one table. A dummy switch's `ratio` is
an int or a pair of ints, `(1, 2)`, its numerator and its denominator, which the
declarations hold as given and the finish's `Fraction` reduces: Starlark has no
fraction, and Python's `DummySwitch` takes an exact `Fraction` or an int and
refuses a float. Its size is a word, `dummy_switch_size(size, ratio)` at its
`size`, from its switch's `ledare.MosfetSize` and a ratio written alike, of the
shared vocabulary (below, "The words of a schematic are one crate's, ..."),
whose tests pin its results and its refusals' words: its rule, more fingers
where that is a whole number and narrower ones otherwise, is a conditional over
an exact fraction, which each script and each drawn schematic would state again
(the user's decisions 04 and 11 of proposals/done/schematic_format.md). A
MOSFET's `size` takes `copies = n` beside it, that many of the size in parallel,
its multiplier the size's times `n`, so that a size scaled by a ratio, a
mirror's output, is said in one; a part that takes its four sizes by keyword
says it with `multiplier`. Ports and intents are each one list of the values
that their words give, and devices and instances bare calls: a reader finds a
module's intents in one place, in the shape of a drawn schematic's
`intents = [...]`. No intent needs to be a statement of its own: the five
scripts state their seven intents at the top level, after the parts, none in a
`for` or an `if`, and the five generators that they replaced each called
`add_intents` once or twice, at the end. *Rejected:* intents as statements under
`intent.`, `intent.symmetric("XP", "XN")` (it bought an intent in a `for` or an
`if`, which no script, generator or drawing uses, and gave scripts a second
shape beside drawings'; a comprehension or a function of the script's builds the
list where intents follow from the parameters); a word for each of intents.py's
declarations as a block needs it (a block in code couldn't state the others
until then, once scripts are the only schematics in code); one word for every
group property, `group(members, "common_centroid")` (a name in a string where
each has a word, and a drawn schematic writes `common_centroid(...)`); a ratio
as a float (`1/3` isn't one) or a string, `"1/2"` (a syntax of its own to
parse); a dummy's size as the script's arithmetic (the rule by hand in each
script, as the current DAC wrote four sizes by keyword to scale a multiplier);
CPython in a WASM sandbox with an allowlist (Python's whole language and
Ledare's Python closure in the sandbox, and a WASI build of CPython and
protobuf, for generators that use a small part of it); a script that exports a
function returning the module (the file isn't the module, and a duplicate name
in a dict is lost without an error); a bare `.star`, the dialect told by the
BUILD's word alone (it served while there was one dialect; with two, a file read
alone doesn't say which host runs it, nor which words it may use); a single
extension of the format's own, `.psci`, `.pschi` or `.pstk` (editors, GitLab and
Buildifier know none of them); `cdac.schematic.star` (a word of its own, where
`.schi` already names what fills a block's `schematic`); `load`, for a function
that two scripts share (no script needs one, and it wants a loader and its files
among each action's inputs); the crate's type checking before a script runs
(every declared variant evaluates its whole script in the build, and the host
checks each call's arguments); f-strings (a bare name alone, and a second way to
format beside `%`); `print` (an action's stderr, which Bazel shows for every
action); a function for each class, `mim_capacitor(...)` (the classes are each
PDK's data, and a new class would be a new builtin); a default class (`"core"`
chooses an oxide and a voltage rating); the class by a keyword (Ledare's `kind`
is a MOSFET or a resistor, and the descriptor's own word, `class`, Starlark
reserves).

**The host writes the declarations as the script states them, and the finish
makes the circuit from them.** The host knows no PDK: it writes a `Declarations`
(ledare/schematic/procedural/declarations.proto), the ports as stated, the parts
in the script's order, each with its class and size as given or its child and
its connections' nets, the intents with a preset unexpanded, and the nets left
open, each with its place. The finish makes each device from the PDK's class,
with the class's checks of its size and the grid, expands each preset, names the
module by its content's hash, and writes the package canonical and validated,
with the nets' images. It is Rust, the crate `procedural_finish` and its program
`script_circuit` (ledare/schematic/procedural/), on the circuit's library and
the PDK's classes, the crates `circuit` and `pdk_classes`, which copy Python's
and which the circuit parity test holds to it ("The circuit's library is
Python's and Rust's, ...", above), so its circuit is the bytes that Python's
replay of the declarations on `Pdk`, `Netlist` and the intents made, and a
module's name didn't move (proposals/done/procedural_schematics.md, "Step 7 in
detail"). Its words for `Netlist`'s checks are `Netlist`'s, but for the nearest
net and a drawing's label, which a script meets only in declarations that the
host didn't write. It writes each intent as expanded with its source,
`IntentSources`, only where asked (`--sources`), which a generator in Python
asks and the build's action doesn't, so no output that a check reads depends on
them. So a block's `name_<pdk>_schematic_circuit` is two actions, the host's,
`name_<pdk>_declarations.binpb` from the script, the parameters in binary and
the children's circuits, and the finish's, the circuit and the images from the
declarations, the script, whose text its errors' places are in, the PDK's
descriptor and the children's circuits (blocks.md, "A block's schematic is a
file or Python's, never both, ..."). Each is data in, data out, and what reads
their outputs relies on it; neither runs Python. *Rejected:* a PDK object in the
script (a script's circuit is built for one PDK, which a parameter tells a
script that must differ); the host making the circuit, or the finish in the
host's crate (the host's program would link the finish and rerun at each edit of
it, the finish's would carry the interpreter, and the circuit's library is no
script's: a data schematic's finish, a sign-off program in Rust and Stick's
front end can share it); the finish in Python, replaying the declarations on
`Pdk`, `Netlist` and the intents (a script's actions would run Python, and an
edit of Ledare's circuit code would rerun every script's finish); a request on
stdin, as the lowering's program takes one (the inputs are files that the build
writes already, as Stick's programs take theirs).

**The words of a schematic are one crate's, `schematic_words`, which the
scripts' host, the finish and a drawn schematic's front end read, and a `match`
and tests hold each to it.** ledare/schematic/words/ holds the vocabulary, on
the declarations' and the circuit's protos alone: the port words, each with its
direction, its role and whether it takes a complement; the device words, each
with its kind, its pins and its sizes; the intent words, each with what it takes
by position and by keyword; each keyword with its default; and the twenty group
properties' words, stated once, each with its class's name and its property. Its
constructors make the declarations' messages from plain values, a keyword left
out its default, with the checks that no file's syntax words: a name's and a
net's form, the host's rule moved as it was; a ratio whose denominator is 0 as
written, or isn't positive as read from the parameters, as `units.fraction`
refuses one; a `ledare.MosfetSize` as the four sizes, and its `copies`; and a
dummy switch's size from its switch's, `dummy_switch_size`. Reading a word's
arguments, and where its errors stand, stay each front end's, so the host still
words each refusal in its order
([../proposals/done/schematic_format.md](../../proposals/done/schematic_format.md),
"The words, shared"). `word_of` and `DeviceWord::of` match every case of the
declarations' intents and every device's kind, with no `_`, so that a case or a
kind that declarations.proto gains fails to compile until it has a word
([../decisions.md](../decisions.md), "Code that branches on a device's kind
matches every kind, ..."). The `starlark` crate's macro needs each of the host's
functions' names when it compiles, so the host can't look its words up: its test
holds the words that it gives a script to the tables', every one and no other
but its own (`p`, `value_in`, `child`, `ports`, `intents`, `instance` and
`no_connect`), and each to its entry's direction and role, kind and connections,
or intent. The finish reads the group properties' words too, to expand a group
and a preset's `without` and `electrical`, each with its class's name, the
source that it gives a group, as a drawing's `CommonCentroid(...)` gives one;
the circuit parity test's copy of the Python finish reads intents.py's classes,
and the parity holds it to the Rust. *Rejected:* the vocabulary in the host's
crate (a drawn schematic's front end would link Starlark); a table in each front
end (what a word takes stated twice, held together by review alone); the host's
functions written from the tables by a build script or a procedural macro (code
that writes code, for words that a test holds as well); the finish's own table
of the group properties held to the vocabulary's by a test (a third copy of
twenty words, where the finish can read the one); validation's rule of names,
ledare/circuit/names.rs (it takes a name with one final newline, as Python's `$`
does, which would widen what a script may state).

**What the hosts of procedural scripts share is one crate's, `procedural_host`,
which depends on no circuit, schematic or layout crate.** ledare/procedural/
holds what the schematic's host and the procedural layout's share
([../proposals/done/procedural_layouts.md](../../proposals/done/procedural_layouts.md),
"The host"): the dialect, the bounds and the run, the places and the
diagnostics, and `p()` and `value_in`, with the parameters' reading, their
values, the call and the refusals of an argument that the words read their calls
by, and references to a circuit's objects as values. It depends on `starlark`,
`file_format`, the quantity's crates and the references' kinds
(`reference_kinds`, spellings alone, of no circuit message) alone; anything that
names a circuit, a schematic or a layout is a host's own, in its crate, so
neither host links what only the other needs, and an edit of one's protos
rebuilds no program of the other's. What crosses the line stays on the host's
side: the schematic's place in its declarations' `Place` is the schematic's
crate's, as declarations.proto imports the circuit's protos, and a layout's
place in its `Expanded`'s `Origin` will be the layout's. The evaluator's `extra`
is the crate's `Host`, which holds the host's own state, and a host's words take
it by its type, `Host::state::<S>()`: `p()` and `value_in` are
`#[starlark_module]` functions, which can't be generic over a host's state. A
`Host::state` of a type that its run wasn't given panics, as a fault of Ledare's
Rust: the host that runs a script gives the state that its words read, and no
script can cause it. *Rejected:* the layout's host depending on the schematic's
crate (a layout's program would link the circuit's declarations and the
schematic's words); a host's state as the evaluator's `extra` itself, and the
shared words generic over it (a `#[starlark_module]` function has no type
parameter, so each host would write `p()` and `value_in` again); a trait of the
hosts' states that `p()` reaches through `extra` (`extra` gives a concrete type
by its type id alone, so `p()` would still need to know the host's type); shared
code that converts a place to a host's message (it would depend on each host's
protos, the circuit's among them).

**A script's comparison of a reference with a string is an error, which the host
raises by replacing the script's operators.** Starlark compares values of
different types as unequal, so `contact.net in ["vdd"]` would be False of every
net and the script would take the wrong branch silently. The string on the left
answers for the pair, and no value of the host's can refuse it. The host
replaces `==`, `!=`, `in` and `not in` in the parsed script by functions of its
own (`AstModule::replace_binary_operators`), under names that no script can
write and Starlark suggests for no misspelt one. Each refuses a reference beside
a string, member by member of lists and tuples and among a dict's keys, and
otherwise does what the operator does. A replaced comparison counts as a step. A
dict's `.get` still misses silently, as a string and a reference are different
keys, and two dicts whose values differ so are unequal. *Rejected:* a patch of
the `starlark` crate (its label in the crates' lockfile breaks a project that
uses Ledare as a module, and a dict's lookup panics on an error of equality); a
reference that equals its spelling (a net and a part of one name would be one
key, or equality would not be transitive).

**A script reads its parameters as a stick diagram does, a quantity through
`value_in`, and a child as its built circuit.** `p()` is the parameters message,
read through buffa's reflection by the code that Stick's front end shares
(`ledare/file_format/`): an int, a bool and a string as themselves, an enum as
its value's name in lower case, a `ledare.Length` as an int of nm, which a
device's `w` and `l` take, a `double` as a float, a repeated field as a list,
and a message by its fields. A `ledare.Quantity` is read as a number in a unit
that the script names, `value_in(p().reference_current, "A")`, as Python reads
one, since no script needs a quantity as a value. `child(field)` is the built
circuit of the child that the BUILD's `children` names for that field, whose
`ports` a parent reads; so a script can't place a child at parameters that no
target has, which the children test checks of a Python schematic. A field named
as a word that Starlark's lexer keeps, `load` or `class`, can't be read by its
name after a dot, which doesn't parse, and `getattr(p(), "load")` reads it, so
no field needs another name. A field with no reading, as a `ledare.Ratio`, fails
where it is read, in the crate's words. *Rejected:* refusing a field with no
reading at `p()` (a block whose script never reads it would fail); quantities as
values with arithmetic, as benches and specs have (new code, for a reading that
no script needs yet); `child().ports` as values of the port words (a child's
edges are its cell's, and a parent's own ports state its own); the host
depending on Stick's front end for `p()` (Ruff's parser and a layout's checks in
a schematic's program).

**A script's errors stand at its places.** Each is rendered as Stick's
diagnostics are: the path, line and column of the call that made it, the
message, the line with carets under the call, and each call of the script's own
functions that made it, as `called here`. A word whose call fails stops the run;
after a run, the module's checks report every failure in the order of the text.
A port or an intent that its word gave and no `ports` or `intents` took is such
a failure, at its word's call, so that a list that a script forgets to give
fails rather than vanishes; and `intents` refuses, at its call, a list that
holds one intent twice, the same value, which would state it twice (two calls of
a word that state the same intent are two intents, as two statements were). The
finish's errors of a part's class or size, and of a preset, stand at the
declaration's place; validation's, which reads the module whole, at no place.
Declarations that the host never writes, as an intent of no word, a part of no
kind or an instance of a child that the finish isn't given, are no script's
error: the finish refuses them as its caller's, on stderr with exit 2, as a
program's inputs that don't read. The crate's own errors keep its words. A
failing action names its target, so its block and process, and prints the
errors. So an author fixes a script where its error is, as a stick diagram's, in
one form of diagnostic for both, which `file_format::render` writes; a Python
generator's error is a traceback through Ledare's code. *Rejected:* the crate's
checks of a word's keywords, with its words (they would word a connection left
out as any call's missing parameter, where the host's say that `no_connect()`
leaves one open); the finish's errors at no place, as validation's (a part's
class or size would be found by its name alone); the first error alone after a
run (an author would fix the nets' rule's failures one build at a time); a port
or an intent that nothing took dropped without an error (a forgotten `intents`
call would drop the module's intents unseen).

**The host bounds a script's calls' depth and its steps, and not its memory.**
The crate allows recursion, which Starlark doesn't, and the host gives no
`while`, so the host sets the crate's bounds: 50 frames, the crate's default,
set so that an upgrade changes no outcome, and 1,000,000 steps, a step a call, a
comparison by `==`, `!=`, `in` or `not in`, or a turn of a loop, which the crate
checks every 1,000 and at the run's end, so the outcome is the same in every
run; the step bound's error has no place. Each of the five schematics in code
takes under two hundred steps. *Rejected:* a bound on memory (the crate checks
it only every 1,000 steps, by a measure that it calls no stable API, so a script
could pass on one version and fail on the next); a clock or cancellation (the
outcome would depend on the machine).

**What a schematic names of its circuit is a reference that says its kind,
`net("tail")`, `term("M1.d")`, `part("M1")` or `port("inp")`, in drawings and
scripts alike.** A reviewer reads a file without each word's signature in their
head, and one spelling can be of several kinds: `M1.d` is a net and a terminal
in `wire(net("M1.d"), [term("M3.s"), term("M1.d")])`. So every such name is
wrapped, not only where a word could take two kinds, as the reader can't tell
which words could. A name that a call declares, a class, a direction and a word
of the format's own stay strings. The kinds, their names' forms and their
refusals are one crate's, `reference_kinds`, which a string or another kind is
refused through with what to write. A reference declares nothing and is looked
up where the word that takes it is checked, so it may stand before the
declaration. A drawing's pin of a symbol is `symbol_pin`, and `forward_biased`
takes one terminal. `Declarations` and the circuit hold names as before.
*Rejected:* references only where a word takes two kinds (the reader would need
to know which); keywords in their place, `symmetric(a = "M1")` (a role isn't a
kind); the string taken too (two spellings of everything).

**A block's connections are ports, `port("X1.y")`, and a device's are terminals,
`term("M1.d")`.** The two words are Verilog's, whose modules have ports and
whose built-in transistors have terminals, and an analog designer's, for whom a
drain is no port. A port keeps its word seen from inside its block, `port("y")`,
and from outside, `port("X1.y")`: it is one thing, and the dot says whose. The
types tell the two apart, `OwnPort` and `PartPort`, in a signature and a
refusal, and nowhere in what an author writes. A block is whatever presents a
module: an instance, a bench's `dut()` and its `driver(...)`, which no file
defines. A device is everything else, a bench's sources and passives among them.
A front end that knows the part holds the word to it and says which to write,
and `pin("M1.g")`, which designers will write from habit, is refused with both.
`term` is short in the reference alone, as a wire holds two or three: the type,
the guides and the messages say "terminal". Where either may be meant they say
"connection", as in "the net `x` joins one connection", and a module's ports
stand in its port order. "Pin" is left to a port's metal in a layout
(routing.md, "A piece of a port's metal is a pin, ..."), to the place on a
symbol where a port or a terminal is drawn, and to a SPICE card's. *Rejected:*
`pin` for both (no more than the timing constraints' `get_pins`, a digital
flow's word, it leaves a block's port two words by the side that it is seen
from); `port` for both (nearly every connection in a schematic is a device's,
and `port("M1.g")` hides the block's own ports among them); `terminal("M1.d")`
in full (too long at each end of each wire).

**A net exists by being named; a net that is no port joins two connections at
least, and a connection left open is `no_connect()`.** A net's name is what a
bench, a spec, a stick diagram and an intent call it, `net("top")` at each use.
A mistyped name would be a second net, so the host holds a script's declarations
to the rule that `Netlist.build` holds every manufacturable module to ("A
manufacturable module's net that is no port joins two connections at least,
...", above), with each failure at its place and the nearest net named: a
connection left open is `no_connect()` or `no_connect("spare")` in its net's
place, and a port that nothing connects `no_connect = True` on its word.
*Rejected:* nets declared before use, `top = net("top")` (the name written
twice, and each file read with its bindings at hand); None for a connection left
open (what a missed `dict.get` gives); the rule in validation (a connection left
open would need a mark in the circuit, which would change the hashes of the
modules that hold one).

**A script states its block's symbol and nothing else of a picture.** A block
whose schematic is a script has no internal drawing, as its topology follows
from its parameters, but parent schematics and testbenches still draw instances
of it. So a script may call `symbol(...)` once at most using the same words as a
`.schi` file (`box`, `triangle`, `trapezoid`, `drawn`, `symbol_pin`), with
outline pin lists computed in Starlark from its parameters or children's ports,
falling back to the default port-based box when omitted
([../schematic_scripts.md](../../schematic_scripts.md);
[../proposals/done/schematic_geometry.md](../../proposals/done/schematic_geometry.md),
"Symbols" and Step 5A). The host validates the symbol through
`schematic_geometry` and writes it to its own binary `ledare.schematic.Symbol`
file beside the declarations (`--symbol`), never inside `Declarations`,
`Package`, or `NetImages` and never as an input to the finish. Editing
`symbol(...)` still reruns the front end, the finish (which reads the script
text for source diagnostics and `Declarations` with its source `place` spans),
and the generated Python module (which embeds the script text, so the Python
that imports it reruns), while `circuit.binpb` and `net_images.binpb` stay
byte-identical so downstream actions that depend only on the circuit or net
images keep their cache entries. The manual `<name>_<pdk>_schematic_render`
target renders only its symbol SVG and PNG. *Rejected:* generating an internal
schematic layout from a script (generated arrays and switch matrices read better
as code than as auto-laid-out pictures); carrying the symbol inside
`Declarations` (would mix picture data into circuit-only `Declarations` and
require passing child symbols into the finish); a separate sidecar file for a
script's symbol (could not compute dynamic pin lists from `p()` or
`child(...).ports`).

**Python reads a block's generator from its generator file, which the block's
rule writes, through one loader, ledare/block.py, one object for each identity;
the build writes no Python module of a block
(proposals/done/symbolic_block_macros.md, step 1; the user's decision of
2026-12-02).** The block's rule writes `name_generator.binpb`, a binary
`ledare.SchematicGenerator` (ledare/block.proto), from the schematic file
(blocks.md, "A block's schematic is a file: ..."), through a Rust binary
(`ledare/schematic/procedural/generator_file.rs`, reading and writing
`block.proto` with buffa and inspecting the descriptor set with
`buffa-descriptor`), a flat table of records, the block's first: of each, the
file's text, with its path for a problem's place; the parameters message's full
name and the path of the `.proto` file that defines it (`parameters_proto`, e.g.
`blocks/ota/ota.proto`), which the writer finds in the block's descriptor set so
the record stays language-neutral; its children's records by their indices in
the table, each after the record that names it; the package of the block whose
rule wrote it; and the paths in the runfiles of its front end's program, the
scripts' host or `schi_declarations`, which take one form of flags, and of the
finish. The writer takes the children's records from their own files, each
distinct record once however many places name it, so that no depth of a
hierarchy nests the message deeper and the reader builds the table from its last
record up, with no recursion. So it names no file, and what reads it needs
neither the schematic file nor the descriptor set, nor the children's files.
LedareBlockInfo carries it, a variant's its block's, and a block that isn't
finished has one, from `name_library`'s rule. ledare/block.py makes a
`ScriptGenerator` of it (ledare/schematic/procedural/script.py), which builds a
block by running both programs from its process, as the build's actions run
them, deriving Python's `_pb2` module from `parameters_proto` and finding the
class by the message's name within it while checking that the class's descriptor
names `parameters_message` and that one identity names one proto. A generator
file states its identity, the package, the schematic file, the parameters
message's full name and the children's identities, what one module that the
build wrote of a file was of, and the loader makes one object of each in a
process, published under a lock that two threads' first loads of one identity
share, keyed by its children's objects, so that no key holds a hierarchy whole:
so `ota` and `ota_low_offset`, two blocks of one package on one file, of one
message and children, share a generator, a block and its variants do, and a
`framework_tests` specimen on another package's file has its own, and the
comparisons by identity of the children test, the matching check's origins, the
sweep and a layout's child cells (`id(generator)`) hold as they did. The loader
refuses a table that no writer writes: a child before its parent, a field named
twice, a record held twice, or a record that the first doesn't reach. The
block's rule also writes `name_generator_identity.binpb`, a binary
`ledare.GeneratorIdentity`, from the generator file with the same Rust binary in
`--generator` mode (script.bzl, `generator_identity_action`): its table with
each record's identity alone, each distinct identity once, in the reverse
post-order of the block's, children by field, so that one identity is one set of
bytes, which LedareBlockInfo's `generator_identity` carries. Both sides name the
parameters by the message's full name, so they can't disagree. The framework's
programs that build a schematic, the children test, the matching check's
origins, a spec check's `dut`, the sweep and a block's
`name_generated_module_test`, take the file's path, `--generator=<path>`, a
child's in `--child=<field>|<target>|<generator file>|<parameters>` and another
block's in `--other=<target>|<generator file>|<modules>`, and each action
declares the files that it names as inputs, from the provider and, for
`--other`, the `_depended_on` aspect; the drawers take it in a layout's
reference, `generator=<path>`; the pool's readings, a Rust program that builds
no block, take a child's identity file in the place of its generator file and
compare its bytes, so that two blocks of one generator are one to them, as they
were by `module:function`, and an edit of a schematic's text reruns the small
action that writes the identity, whose output doesn't change, and none of them;
a block's `name_generated_module_test` names its description by its path in the
runfiles, so that a block of any repository finds its own, and `block.load`
reads a label's `//` as its caller's repository. A test or a tool reads it
through the block's description (blocks.md, "A test or a tool reads a block's
parameters, requirements and generator from its description, ..."), or, where it
may not depend on the block's target, as the drawers' tests may not, a file that
`generator_file` (script.bzl) writes of the block's file without the block, of
one identity with the block's; ledare/tests/schi_test's fixture has one with no
block. The programs still take "module:function" for a generator that Python
makes, which Ledare's own tests of them name, as no block has one
(ledare/child.py, `generator`), and messages name a generator of a file by the
file, `blocks/inverter/inverter.schi`. It asks the finish for the intents'
sources, which the build's action doesn't, so that its block carries them and
describes its intents as a drawing's does, `(from precise_match)`, and each
instance's child is the block that the child's generator built. A name that a
layout or a bench needs of the schematic, as a capacitor array's bottom plates,
is read from the circuit. *Rejected:* the module that the build wrote of a
schematic file, `<stem>.py`, a `ScriptGenerator` of the same contents, which the
first block of a package that named the file made and a later one shared, and
which Python imported, as `generator` was its `module:function` (a Python module
that the build writes of a block, which the user decided against, a target that
a symbolic macro can't find, and an import that brought the children's modules
with it, where a path makes no file an input); a module of each block, under the
block's name, or a schematic target that owns one (still a module that the build
writes); the children's generator files named by their paths in the parent's (a
program would find each in two ways, in the runfiles or in the execution root,
by a path of its configuration, where the parent's table is read alone, and an
action reads one file a generator, which an edit of a child's schematic changes
as it would change the child's file that the action would read); the children's
generators nested in their parent's record (each child adds two levels of
protobuf's nesting, so a chain of 51 failed to parse, where the layout's
traversal allows 100 levels, and a generator that two places share was written
twice); the identity as text that the rule computes at analysis, each child's
inside its parent's, on the readings' command line (a child that two fields
share doubles its parent's, so a hierarchy of 11 levels gave 151,511 bytes,
which Linux refused as one argument, and a schematic's name may hold the
argument's `|`); a digest of the identity written by an action (a file all the
same, which the readings compare as cheaply as the table, and which no one can
read when two blocks' children differ); the parameters' `.proto` file (or Python
module and class) in the identity (two descriptor sets of one message can name
two paths, where the build's identity named one message); the parameters' Python
module and class stored in the record itself (ties the binary format to Python,
where storing `parameters_proto` beside `parameters_message` keeps it
language-neutral and lets each loader derive its own binding); identity by the
file's path (two blocks of one file would have two generators, which the
children test's case of a parent whose generator another block declares rests
on, and the pool's readings would name an instance of each by its own target,
where they named both by the first); a reference of a script's own through every
tool, as a diagram's `stick:` (eleven programs would learn it); the file written
by the rule alone (at analysis it can read neither the schematic nor the
descriptor set, which names the parameters' `.proto` file); a block without its
intents' sources (its intents would read otherwise than a drawing's, for an
output that the finish writes at no cost); the sources in the nets' images (a
file that Stick's checks read, for what only Python's inventory reads).

**A block's code makes no generator in code: its schematic is a drawing, a
`.schi` file, or a script, and no check enforces it.** With every block that
wrote `@generator` ported (proposals/done/procedural_schematics.md, step 6), and
every one that wrote `@schematic` (proposals/done/schematic_format.md, steps 5
and 7), a third way would bring back what the files removed, a block's Python in
the path from its parameters to its circuit, pure by a lint's word. The guides
teach the two files alone. Ledare has neither `@schematic` (the user's decision
of 2026-11-20) nor `@generator`: `ledare_block` accepts only `.schi` and
`.schi.star` files, and in-process Python test fixtures write `.schi.star`
strings via `//ledare/schematic/procedural:testing` (`schematic_script` /
`build_script`), running the Rust script host and finish in-process. `Generator`
(for a block's generator file's, `schematic_script`, and Ledare's tests and
fixtures that wrap a `Netlist` directly) and `Netlist` (for Python testbenches
and Ledare's unit tests and fixtures, such as
`ledare/schematic/schematic_test.py` and `ledare/tests/script_test/alike.py`'s
Python-vs-Rust parity test) remain. Nothing refuses a `Generator` in a block's
code: Python that a block's author may write is being narrowed as a whole, so a
check of one spelling of it isn't worth keeping. *Rejected:* a scanner of block
code's sources, an aspect that refused the decorator and the class by their
imports and as the module's attributes (commit 636bc1f1c evaded it with a helper
module whose generator the block imported, an alias bound again in a function's
scope, and the class re-exported by `ledare.layout.layout`; closing those is
writing a resolver of Python's names); keeping `@generator` in a `testonly`
library (leaves a second Python schematic DSL beside `.schi.star` in every test
and fixture); `@schematic` kept for Ledare's tests (a third way to state a
drawing's module, beside a `.schi` file and `draw`, Python's route from a
drawing, since deleted, which only its own tests and three fixtures used).

## Drawn schematics' files

A drawn schematic as data, `<block>.schi`, its format, its front end and its
build ([../schematic_format.md](../../schematic_format.md);
[../schematic_symbols.md](../../schematic_symbols.md);
[../proposals/done/schematic_format.md](../../proposals/done/schematic_format.md);
[../proposals/done/schematic_geometry.md](../../proposals/done/schematic_geometry.md)).
A change to a `.schi` file, to its front end, ledare/schematic/format/, to its
renderer, ledare/schematic/render/, or to its interactive view,
ledare/view/schematic/, reads the applicable entries here and in
[Scripts](#scripts). The front end writes a script's declarations, and the
finish, the generator file and the build are shared.

**A drawn schematic is a file, `<block>.schi`, that a Rust front end reads in a
build action; it writes the declarations that a script's host writes, plus its
resolved scene and block symbol, and the same finish makes the circuit.** A file
states the block's schematic as data: the formulas that it binds, then
`schematic(ports = [...], symbol = ..., parts = {...}, wires = [...], labels = [...], intents = [...], requires = [...], doc = ...)`,
with no legacy ASCII `drawing` or `sheet`. The crate `schematic_format` reads it
with Ruff's parser, types its formulas and paths against the block's parameters'
descriptor, validates its `symbol` eagerly against `ports`, and in each variant
evaluates its formulas, resolves connectivity and geometry through
`schematic_geometry` (given each part's pins and each child's ports and symbol),
checks the module's intents, and writes `Declarations`, its parts sorted by
name, alongside its `Scene` and `Symbol` when requested. Its program,
`schi_declarations`, takes the scripts' host's flags (plus `--child-symbol`,
`--scene`, and `--symbol`) and exits as it does, so that the build's action and
a generator in Python run it in the host's place ("Python reads a block's
generator from its generator file, ...", above), and the finish, which holds the
nets' rule and validates the module again, is unchanged. Every drawn block's
circuit stayed byte-identical across the move to geometry, and
ledare/tests/schi_test pins one file's circuit and its nets' images, at two
sizes on both PDKs, in a golden. *Rejected:* keeping legacy ASCII `drawing` and
`sheet` in `.schi` after all blocks moved to geometry (two representations and
the deleted ASCII drawing parser in `schematic_format`); a script for each drawn
schematic (a connection list is what a drawing is for, "Drawn schematics with
explicit geometry for hand-designed cells, ...", above); a textproto (people
read and write the file, with formulas and geometry, as a stick diagram, a bench
and a spec are in Python's syntax); the geometry in a file of its own, beside
the parts (each is checked against the other, and one file keeps them together);
a bench's `fixture` for both (its elements are ideal, with quantities; a
schematic's are the PDK's devices, with exact sizes); the front end on Stick's
crate for the formulas (a layout's checks in a schematic's program: the formulas
are a crate of their own, `formulas`, which both link); `.sch`, xschem's and
KiCad's, and `.sci`, Scilab's.

**A `.schi` file is written in Python's syntax with none of Python's meaning:
its words are the scripts', its formulas Stick's, its geometry
`schematic_geometry`'s, and its prose the bench format's.** A word stands before
`(`, always with its brackets, a keyword before `=` in a call, and any other
bare name is a formula that the file binds at its top, as in a stick diagram
(routing.md, "A stick diagram is written in Python's expression syntax with none
of Python's meaning, ..."). A port's, a device's and an intent's word is the
vocabulary's, with a script's arguments in their order ("The words of a
schematic are one crate's, `schematic_words`, ...", above), so that one
vocabulary reads in both, and a test holds the words that the reader reads to
the tables'. Geometry and data make two things other: a part is an entry of a
dict, its key its name, with `at = (x, y)` (and optional `flip`, `turn`) and no
connections' nets, which `wires`, `labels`, and port `at` connect, and no
`no_connect()`, as a drawing leaves no connection open; and the format has words
of its own, `schematic`, `wire`, `label`, `x`, `y`, `box`, `triangle`,
`trapezoid`, `drawn`, `symbol_pin`, `instance(child("field"))`, `p()`,
`preset_match` and `require`. A formula is the crate `formulas`' (routing.md, "A
diagram's formulas are typed once, ..."), without `pdk()`: a schematic that must
differ between PDKs reads a parameter, as a script does. A position that takes a
message, a part's `size` a `ledare.MosfetSize` and a dummy switch's `ratio` a
`ledare.Ratio`, takes a path to it, `p().input`, as no formula yields a message.
`require(test, why = ...)` states what parameters the schematic is for, where
Python raised `ValueError`: a variant that fails one is refused with its `why`
and the values that its test read, every one that fails reported. A variant
evaluates its `require`s first, with the formulas that they read, and one that
fails any stops there, its errors those `require`s and any formula's that one
reads, never the other formulas', the parts', the geometry's or the module's,
which are what a `require` exists to prevent, so a variant that the Python
refused with one error is refused with one. The document keeps its file comment
(routing.md, "Stick diagrams, drawn schematics, benches and specs keep leading
`#` lines ..."). A note is a `doc`, optional, the last keyword, of `schematic`,
a port, a part, a wire, a label, or an intent, and prose, a `doc` and a `why`,
is the bench format's (specs.md, "A long prose string is printed as a `"""`
block, ..."). It has one canonical text, which `schi_fmt` writes from its shape
alone, as `stick_fmt` does, and `//:format.check` holds every file to it.
*Rejected:* the front ends sharing the reading of a word's arguments (one reads
Starlark's values as a script runs, the other a typed tree with formulas, and
their errors stand at other places); every `require` evaluated beside the
formulas and the parts, as at first (the resistor preamplifier's
`tail_ratio = 0` was refused four times, its `require` and a `//` by zero at
both replica formulas and a `copies` of 0 at M0, which the `require` guards);
comments alongside entries (the formatter couldn't keep them in place); a test
of each block that holds its file to its canonical text, as a bench's
(`//:format.check` holds it, as it holds a stick diagram).

**A `.schi` file reads the fields of its parameters that it names, and no
other.** Each formula and path reads its own field of the variant's parameters,
as a stick diagram's do, where a script's `p()` reads the whole message when it
is called ("A script reads its parameters as a stick diagram does, ...", above),
so an enum's number that names no value, in a field that the file never reads,
fails nothing, and a block's tests that set one to see its layout refuse it keep
passing. Its formulas and paths are typed once, before any variant is evaluated,
so a file that types is typed for every variant; a path reads a message marked
`LEGACY_REQUIRED`, or one that may be unset where its entry's `when` says that
it is set ("A schematic's parts that some variants lack are entries with a
`when`, ...", below), as a formula reads one where a test says so. *Rejected:*
the parameters read whole, as a script's (a field that the file never reads
would fail it).

**A schematic's parts, wires, labels, and intents that some variants lack are
entries with a `when`, and an entry's `when` narrows what it reads.** A part, a
wire, a label, or an intent with `when = cond` exists only where `cond` holds,
as a stick diagram's entry does (routing.md, "Stick diagrams"): switches,
formulas of type `Bool` bound at the top, each maybe under `not`, joined by
`and`, read and evaluated by the crate `formulas`, which both front ends share
(`When`, `Switches`). A wire, label, or intent that names a part absent in a
variant is refused naming the part's `when`, and a present part whose
connections are left unconnected because its wires or labels carry another
`when` is refused as unconnected. A formula or a path of an entry that doesn't
exist in a variant isn't evaluated there. The front end reads each switch of an
entry's `when` for the tests of `None` that hold where it does, or fail under
`not`, and types the entry's formulas and paths where they hold
(`formulas::Holds`), so the double tail's dummy switches, an optional message,
read `p().dummy_switches.precharge` under `when = dummies`,
`dummies = p().dummy_switches != None`; elsewhere a field of a message that may
be unset is refused when the file is read. A port takes no `when`: no drawn
block's ports follow from its parameters, and a block whose ports do is a
script. *Rejected:* separate sheets for conditional parts (unneeded once
individual wires and labels carry `when`); a drawing as a formula of the
parameters; the schematic as a script (its connection lists are what drawings
are for); two schematics, one with the parts and one without; the parts in every
variant's schematic, with the layout drawing them only for some; the double
tail's path read as Python reads an unset message, its fields their defaults;
narrowing through any switch's name in a formula, as `x if dummies else y`.

**A wire's end names its connection, and the picture is checked against the
netlist that the statements give.** Connectivity comes from the explicit net
names on `wire(net, ...)`, `label(net, at = ...)`, and port attachments
(`at = term("M1.d")` / `port("name")`), and picture checks then verify that the
drawn geometry matches that connectivity (no cross-net touches, no loose ends,
nothing left unconnected, and every disconnected piece of a net labelled).
*Rejected:* deriving connectivity from touching coordinates alone, as GUI
schematic editors do (an off-by-one coordinate silently disconnects or shorts a
net instead of producing a targeted diagnostic).

**A wire states the lines that it runs along, its tracks, and its bends follow
from them and from its ends' connections.** A wire starts at an anchor
(`term("M1.d")`, `port("name")`, or `(x, y)`), uses only alternating `x(n)` /
`y(n)` routing tracks in the middle, and ends at an anchor or a final track
landing on another wire or label of the same net; a 2-step wire auto-routes
straight or along the single L-bend matching its outward pin directions (and a
2-step MOSFET `b`↔`s`/`d` wire draws a tight outer-perimeter hook). *Rejected:*
listing every bend as an explicit `(x, y)` coordinate (moving a part breaks
every incident corner and duplicates coordinates across both axes).

**A schematic's geometry is no part of its circuit.** Moving a part, rerouting a
wire, or editing a block symbol changes `Scene` and `Symbol` without changing
the electrical content of `Declarations` or the compiled `Package` (`circuit`)
and `NetImages` (`net_images`) outputs (`Declarations` still carries source
spans for diagnostics). Actions whose relevant inputs are those compiled
electrical outputs — such as simulations and Stick or procedural layouts — keep
their cache entries when only the picture moves; Python modules that import the
generated schematic module still depend on the `.schi` source text embedded in
it.

**A device's symbol is Ledare's, one a kind, and a block states its own: an
outline of Ledare's sized from its pins, or artwork in a subset of SVG, with its
pins a table.** Built-in devices have fixed integer-grid symbols in
`schematic_geometry` (including compact 3-terminal MOSFETs and 2-terminal
resistors when their substrate ties to the module's sole default rail); a block
states `symbol = box(...)` / `triangle(...)` / `trapezoid(...)` or
`drawn(box = ..., pins = ..., art = ...)` in a restricted, style-free SVG subset
using semantic classes (`outline`, `pin`, `thin`, `fill`, `mark`, `label`),
defaulting to a port-derived `box` when omitted
([../schematic_symbols.md](../../schematic_symbols.md)). *Rejected:* a box from
the child's ports alone (amplifiers, comparators, and inverters lose their
iconic shapes); a large ad-hoc vocabulary of marks and outlines (unbounded
format surface); pins that each parent places independently (every parent would
invent its own symbol for the same child).

**A switch's and the controlled sources' symbols are Ledare's built-in ideal
symbols, `device:switch`, `device:vcvs` and `device:vccs`, each on a MOSFET's
box `(-2, -2)..(1, 2)`: its contact or output vertical, `a` or `p` up at
`(0, -2)` and `b` or `n` down at `(0, 2)`, as a resistor's and a source's ends
are, and its control on the left, `cp` at `(-2, -1)` and `cn` at `(-2, 1)`,
signed `+` and `−` between their stubs as upright marks.** An analog designer
reads a dependent source as a diamond, the vcvs's holding its output's `+` and
`−` as the voltage source's circle does and the vccs's the current source's
arrow `p -> n`, and a controlled switch as an open blade with a dashed linkage
to its control; the control stands where a MOSFET's gate is, either side of its
row, so that a switch's control lines up with a transistor's gate and a bench
draws a sampler's clock as it draws a pass gate's. The signs are marks of the
artwork, as the voltage source's are, rather than pin labels, which a quarter
turn moves beside their stubs, where `−` read as a dash of the stub. A
controlled source's text room shows its one value as the file writes it, as a
passive's does, and a switch's its four, each after its keyword in their
signature's order, `on q("1 kohm"), off q("1e12 ohm"), threshold ..., width ...`
(ledare/spec/format/geometry.rs, `format_element_value`), as the bench takes
them by keyword because `on` and `off` are both resistances
([specs](specs.md#the-format-of-benches-and-specs), "A fixture's switch and
controlled sources are elements, ..."). *Rejected:* the control on the right (it
would stand in the text room, where the value is written); the signs beside each
stub's end (`−` read as a longer stub); a switch's values without their keywords
(two resistances and two voltages, read by their order alone); its `on` and
`off` alone (its threshold and band are as much what the bench chose).

**A scene is what every reader of a schematic's picture reads, and it names
parts and nets as the circuit does.** `schi_declarations` resolves geometry into
a canonical `ledare.schematic.Scene` protobuf, which `schematic_svg`,
`schematic_png`, and any future viewer read without reparsing `.schi` files;
every part, pin, wire, flag, and label carries the same names as the compiled
circuit.

**The schematic PNG renderer embeds fonts from a checksum-pinned Bazel
archive.** The archive supplies Roboto Regular and Bold and their licence, which
the font targets carry as Bazel package metadata. The embedded bytes make
rendering independent of the host's font installation. The release archive keeps
the upstream files out of Ledare's source tree.

**A symbol's bodies are hollow: a block's outline, a port flag and an inversion
bubble fill with nothing, so a drawing may not count on a body to hide what is
under it.** The user's request of 2026-11-26: filled with the page's colour,
they showed as patches of it where the drawing stands on a panel of its own
colour, as the verification view's grey. The fill hid nothing in any drawing of
the repository when it was removed (commit 3878b6302 counts them): the picture
checks keep flags and other parts out of a part's box and wires out of it but
for the way to a pin, the built-in artwork's stubs end at a body's edge, a
bubble stands past its outline's tip, and what a built-in symbol draws inside
its outline, its signs, pins' names and marks, is drawn after it. The checks
don't hold that for every symbol: a custom symbol with a pin inside its outline
has its wire drawn across the outline's inside, and its shapes are drawn in the
order they are declared; hollow, such a symbol shows that wire. A body takes the
pointer over its inside all the same (`pointer-events: all`), as a flag has no
target of its own. *Rejected:* a fill of the panel's colour, which each host
would set (one panel of several colours, or a grid behind the drawing, would
still show patches).

**A check of the picture refuses; a style note reports.** Hard geometric and
electrical invariants (connectivity, nets' rule, valid coordinates/transforms,
symbol and flag clearance, wire grammar and clearance, cross-net isolation, no
collinear same-net overlap, no loose ends, connected net pieces, upright
supply/ground labels) fail the build; aesthetic and readability checks
(`CURRENT_FLOW`, `PAIR_ALIGNMENT`, `SIGNAL_LABEL`, `REDUNDANT_TRACK`,
`FOUR_WAY_JUNCTION`, `TEXT_OVER_WIRE`, `TEXT_OVERFLOW`) print non-fatal notes to
stderr
([../schematic_symbols.md, Drawing and layout conventions](../../schematic_symbols.md#drawing-and-layout-conventions)).

**A `.schi` file has no loops, functions or comprehensions: a block that needs
one is a script.** The user's decision 03 of 2026-11-19. A value that depends on
a parameter is a formula, and parts or ports that follow from a parameter, as an
array's bits, are a script's ("Drawn schematics with explicit geometry for
hand-designed cells, ...", above). Without them the file is typed before any
variant is evaluated, and a GUI can edit it and print it back. *Rejected:*
loops, functions or comprehensions (they cost the format its typing before a
variant and its editing by a GUI, to save a few repeated lines in the mirror
bank and the cascodes).

**The preset that a parameter chooses is `preset_match(members, level = ...)`,
whose level is typed against `ledare.MatchGroup.Level`'s names, and the
declarations hold the preset that it chose.** A block whose variants ask for
different levels of one group, as the OTA's `input_matching`, states it once:
`level` is a formula of a string type whose values are each a name of the enum
in lower case, `"minimal"`, `"moderate"`, `"precise"` or `"level_unspecified"`,
so a field of that enum fits, and a literal or a table of them; `"precis"`, a
`string` field or another enum's fails when the file is typed, and a variant
whose level is `"level_unspecified"` is refused, as Python refuses it. It takes
`without` and `electrical`, as the three presets do, and the finish learns no
new word. *Rejected:* three entries of the three presets, each with a condition
(three entries and three switches for each group); the level as any string,
checked in each variant (a misspelt level would surface late, which "A family's
preset choices are typed parameters that expand into intents", above, rejects of
string choices).

**The schematic view, `name_<pdk>_schematic_view`, reads a drawn schematic's
scene, its declarations and its `.schi` file (and transitively those of its
drawn children through a provider of the view's own), never its circuit: which
intents exist from the declarations, and each as written, and why, from the file
through the format's own reader.** The user's decision of 2026-11-25 (extended
for hierarchy by the entry below, 2026-11-27). An intent is part of its module's
content hash, so a reason in `circuit.proto`'s `Intent` would rename the module,
and rerun its simulations, whenever its words changed; the file has them, which
`read_shape` reads as the formatter does, with no schema, after the build has
read and typed it. A declaration's place is its entry's, so the view joins the
two by where an entry's call starts, and an intent whose `when` fails in the
variant, which has no declaration, is listed apart and marks nothing. The scene
draws and holds each part's box and the room of its name and size, which an
intent's marks are drawn around, so no script measures an element ("The
schematic view marks by colour, never dimming the rest, ...", below). A script
states no drawing, so a `.schi.star` block's view fails analysis, saying so
([../schematic_format.md](../../schematic_format.md#the-interactive-view)).
*Rejected:* reasons in `circuit.proto` (above); a parser of the view's own, as
the mock's Python over the `intents` list and its regular expressions over the
SVG; the circuit's intents (a preset expanded is not what the file states); a
script's block's view as its symbol (a symbol shows none of the parts that its
intents name).

**The schematic view is a fragment that its host supplies Alpine to: its drawing
and zoom are plain script, and its panel an Alpine component that it mounts when
Alpine is there; a whole page holds Alpine once, after its fragment.** The
user's decisions of 2026-11-25: Alpine for the view's interaction, pinned in
`package.json` and checked by its integrity in `pnpm-lock.yaml`, which the build
embeds (`ledare/view/common/alpine`, shared by all views under `ledare/view`),
never a CDN; zoom and pan as the layout view's; shared chrome styles,
Declarative Shadow DOM encapsulation (`chrome.css` + `schematic_view.css`),
`serde_json` payload serialization, and `esbuild`-bundled browser ES modules
(`ledare/view/common`, `ledare/view/schematic/js/*.mjs`). The panel is a
`<template>` inside the open Shadow Root (wrapped in `.shell` so host
`div { display: block }` resets never collapse the flex layout) that
`common/js/alpine.mjs` mounts at once where `window.Alpine` is, else on
`alpine:init`, calling `Alpine.initTree` directly (since Alpine's
`document.body` observer does not walk Shadow Roots) and honoring any `x-ignore`
host ancestor (walking across outer Shadow Roots too) consistently regardless of
load order, so Alpine initializes it once whether it starts before or after the
script, and a host without Alpine still shows a drawing to pan and zoom. Its
`x-data` calls a function on its own element, so the fragment names nothing
global, and its component declares every property, so that a host's component
around it shares none. Both schematic and layout views scope keyboard shortcuts
across all `.ledare-view` elements (traversing `composedPath()` and
`shadowRoot.activeElement`) and cross-probe parts and nets via `ledare:select`
on `window` gated by a matching `data-probe-group` (`<block>@<pdk>` from Bazel
rules so same-named targets in different packages stay isolated, defaulting to
`<title>@<pdk>`) so unrelated circuits on one page never select or clear each
other. Like the layout view, the schematic zooms about the pointer by
exp(−deltaY × 0.005) on Ctrl or ⌘ wheel and by the ratio of successive
cumulative `scale` values during Safari's trackpad pinch. The shared handler
ignores continuation events after cancellation until a fresh `gesturestart`. It
yields to touch input from the first active contact on iOS Safari so a pinch
zooms once. The frame pans by native scroll.

The drawing is the renderer's for a page (`schematic_svg::render_embedded`): the
file's drawing with its rules inside the view's Shadow Root, in the host's
theme's CSS variables with fallbacks of the system's colours, and targets for a
pointer; a file's output is unchanged, so the golden SVGs hold it. *Rejected:*
Alpine in each fragment (a page of two would start two); `#id`-prefixed inline
Rust CSS `format!` strings (no CSS tooling/formatting and weaker isolation than
Declarative Shadow DOM); a component registered by name with `Alpine.data` (a
name that every fragment shares, and markup with directives that a started
Alpine initializes before the script has registered it); markup under `x-ignore`
that the script releases (Alpine runs an added `x-data` again); rewriting the
renderer's style in the view (the mock's regular expressions); the layout view's
canvas (the drawing is an SVG, which the browser draws sharp at every zoom).

**The standalone schematic page fills its browser viewport. Inline T3 Code views
and fragments use their configured height, which defaults to 560 px.** The
whole-page stylesheet sizes the view to the viewport, with a 480 px minimum so
short browser windows can scroll to the drawing and its panels. The gutter sits
outside the view so responsive breakpoints use the view's usable width. T3 Code
injects `#t3-theme` into the inline page. The viewport rule is scoped to pages
without that marker so the view stays in document flow for T3 Code to measure.
`--height` gives a fixed size in either context. *Rejected:* viewport sizing in
the shared fragment, which would take sizing control away from the tabbed block
view and other hosts, and unconditional viewport sizing in the whole page, which
would make an inline frame's measured height depend on the frame height that
measurement is meant to determine.

**The schematic view scrolls nothing but itself: a pinned intent's row is
brought into view by its list's own scroll offsets, never by `scrollIntoView`.**
The view is shown inline in a chat and embedded in other pages, where
`scrollIntoView` scrolls every scrolling ancestor, the host's page among them,
and would jump the conversation that holds the view. In a frame narrower than
860 px the list of intents shows some of its rows, and an intent pinned by a
link in the inspector or by a script could be out of sight in it (the user,
2026-11-26, on a screenshot at a chat's 728 px). The row is revealed once, when
its intent is pinned, as little as shows it whole, so that the reader scrolls on
freely. The distance is the two bounding rectangles', taken in the list's own
pixels, in which its offsets count, as a host may scale the view; under a
transform that is no scale, a turn or a skew, the rectangles don't say where the
row is, and a scroll that left it further out is undone. A list that isn't laid
out when its intent is pinned, in a host not shown, has its row revealed when it
gets its size (a `ResizeObserver` on the list). *Rejected:* `scrollIntoView`,
with or without `block: "nearest"`, which chooses how far and not what scrolls;
revealing at every paint (the list would snap back as the reader scrolls it);
revealing a list that wasn't laid out at the next paint (the pointer on another
row causes one, and the list moved under it); leaving it to whoever pins (a link
in the inspector pins too).

**The schematic view marks by colour, never dimming the rest, and what is
selected by a heavier line too; an intent's dashed box goes around each part's
symbol and the room of its name and size, so that the box crosses neither text;
inside the box the wires and their junctions take the intent's colour too, so
that all within the dashed line is one colour.** The user's decisions of
2026-11-25 (commit 2d0a4477c), 2026-11-26 and, of what is selected, 2026-11-27.
Colour, not dimming: the drawing is lines that overlap, which show through each
other at an opacity below 1, and the colours, the boxes and a pair's axis
already say what is marked; a layout differs ("The layout view marks what is
focused in one colour in every mode, ...", layout_library.md). The box: drawn
around the symbol alone, it crossed the Miller OTA's "3/0.5 ×8" and ran over
"M1", where an outside designer reads them. The room is the scene's `text_room`,
which the renderer lays the texts in, so the view measures nothing and the
drawing is unchanged. The wires: a wire that reaches a part's lead kept the
drawing's colour inside the box, between its edge and the lead, so the box's
colour stopped short of its line. The marks draw the drawing's wires and
junctions again, in the intents' colour, clipped to the boxes of the intents
that are shown (`frame-wires`, filled once by the script from the drawing
itself), so that no geometry is computed and the colour changes exactly at the
dashed line. One set of copies serves every intent, its clip the boxes that are
shown, so that a wire is drawn once where two shown intents' boxes overlap, a
pinned intent's and one pointed at. The drawing's own wires are hidden there, by
a mask whose holes are the same boxes: a copy drawn over its wire, or over
another copy, let a soft edge show around it, a greyer or a heavier line than
the part's leads beside it. A net's label or a port's flag inside a box keeps
its colour: it names the net, not the part. No drawn block's schematic runs
another net's wire through a box (each part's text room is kept clear), so the
copies are every wire's, not only the part's own. A net that is selected or
pointed at keeps its own colour inside the box too, its copies hidden while it
is, so that the whole net shows. What is selected is drawn heavier than what is
pointed at, in the same colour, a part's outline, a net's wires and its port's
flag alike, and a click on what is selected keeps it selected, a click on
nothing or `Esc` letting it go (the user's decisions of 2026-11-27, applying to
paneled and panel-less views alike through their shared selection code). One
rule for all three: a net's wires were heavier pointed at as selected, and a
flag never, so that a selected net showed as one pointed at. The click: it
leaves the pointer on what it selects, so a second click that cleared the
selection changed the weight alone, which read as a second kind of selection.
*Rejected:* dimming the rest (above); the box pulled in to the pins' ends (the
user's other option, declined: the box is drawn to hold the part's name and size
clear of its edge, above); the texts moved clear of the box (the drawing would
change with what is marked, and the style notes `TEXT_OVER_WIRE` and
`TEXT_OVERFLOW` hold the texts where they stand); the marks under the drawing,
with a halo behind the texts (the dashed edge would still run through them, cut
by the halo); the texts' boxes measured in the page (a script that measures
elements, which the entry above rejects); the copies over their wires on a
ground of the page's colour (the frame's ground is the host's, which may be
translucent, so no colour paints the wire out); a set of copies for each intent
(two shown at once drew a wire twice where their boxes overlap, and a schematic
of fifteen intents with boxes held each wire fifteen times).

**A view of a scene alone, as of a bench's fixture, is the schematic view
without its bar and panel (`render_scene`, `html::scene_fragment`): it marks,
tells and follows what is pointed at and selected in plain script, draws its
host's annotations, each at a net, a part, a pin or a point, in the drawing's
coordinates, and tells the page's other views a net by the names that its host
gives (`outside`); a host of several holds the script once and places copies.**
A fixture has parts and nets but no `.schi` file, declarations or intents, and
its page, a verification view, says what each element is to a measurement, so it
has no inspector. Without a panel the view needs no Alpine, so a page that holds
none needs none; a verification view's page holds Alpine for its own
interaction, as the owner decided (specs.md, "The page's interaction is an
Alpine component ..."). The marking, telling and following are one code with the
panel's (`painter`, `tell`, `followed` in `select.mjs`), so a block's view and a
scene-alone view share the same selection rules. An annotation is the host's
general hook, a measurement's roles now and operating points later; its anchors
are the scene's (`model::anchors`), which every view's data holds, and a host
may give annotations at any time (`annotate`); each tag stands beside its anchor
clear of the drawing's own texts and of the other tags, as the browser measures
them. A value's tag writes its text in the page's foreground on its ground, or
on no more than a tint of its state's colour over it, in every state (`strong`,
`near`, `past`, `bad`, alone and together), and marks its state by its outline,
a warning or destructive one solid or dashed, so that every tag's text reads at
4.5:1 at least whatever a host's theme sets (html_tests.rs holds every
combination under the page's tokens and a host's); a tag of a device past
saturation filled with the host's warning colour and written in its warning
foreground read at 1.7:1 on the owner's host, whose warning foreground is a
warning-coloured text tone (the owner's report of 2026-11-27). A fixture stands
in several places of a page at once, so the host places copies, each under an id
of its own, its Shadow Root attached from its template (`place`, rewriting
per-level mark ids to the copy's id so copies never collide), and holds the
script once (`html::shared`), not once a view. A host whose nets are known
elsewhere by other names, a fixture's that the block under test's ports are on
by the ports', gives them; the view tells the page the first of them, or nothing
where it has none, and its own name as `local`, by which its host knows what it
selected. *Rejected:* the verification view's own picture code (a second
drawing, its own tags and no zoom); an Alpine panel without intents (Alpine on a
page that holds none); one live view moved between places (a fixture twice in
one section); the script in each fixture's view (some 25 KB a view); annotations
drawn by the host over the drawing (they would not pan and zoom with it).

**Hierarchical inspection in the schematic view lives in one self-contained page
or fragment that embeds each distinct drawn module once, joined by the child's
parameter field, switched in plain script (`levels.mjs`) and wired into the
Alpine panel (`panel.mjs`), and fed by a Bazel provider of the view's own.** The
user's decisions of 2026-11-27. A parent block's view stays self-contained
("holds everything that it shows ... and loads nothing") by embedding each
distinct drawn descendant module once inside an inert
`<template class="level-tpl">` instantiated on first visit, so the page holds
every level's drawing but a deep hierarchy costs live elements only for the
levels opened, and a module placed by several instances (or at several depths)
is rendered once; one `LedareSchematicView` action renders all levels from the
raw files, with no intermediate per-module artifact. Child data is optional per
instance and as a whole so standalone invocations and leaf blocks stay unchanged
with no dead controls, while a wrong supply (unknown module, unplaced field,
cycle, unreferenced module, or a module without the ports that its instance's
ports are of) fails with an error naming it; a script child (`.schi.star`, no
scene) passes a reason instead of failing the parent's view. Instances join to
their child modules through `Declarations`' `Instance.child` field (the parent's
parameter field and BUILD `children` key), not `ScenePart.child_module`, which
strips content hashes and collides when a parent places both a block and a
variant of it (as `//blocks/buffer` places `//blocks/inverter` and
`:inverter_x3`, both named `inverter`). Level switching itself (lazy level
instantiation, `open`, `goTo`/`up`, leaving a level, camera save and restore,
breadcrumb sync before camera restore, and active probe group) lives in plain
script (`js/levels.mjs`) beside `select.mjs`, as the marking does, so that it
needs no Alpine and a view without a panel may use it; panel-only pieces (each
level's panes, inspector **Open** button, parent-net rows) stay in `panel.mjs`.
Navigation uses double-click, inspector **Open**, `Enter` on a selected
instance, breadcrumb buttons and `Backspace` for one level up while `Esc` keeps
clearing selection; `Enter` and `Backspace` are the view's only where the key's
target is inside the view or is the page's body, with nothing focused: a page's
one view gets every other key from wherever the focus is, and a key that a
page's own control would get must stay its. At a child's level, port nets
dynamically show the parent net they are tied to through the active instance
path, and `ledare:select` cross-probing switches to the child's own probe group
(`<child block>@<pdk>`), since the names shown are the child's; leaving a level
clears its selection and says so in that level's group, so that no view that
follows this one keeps showing what it no longer does. The level shown is the
view's: its drawing, its elements' index and its module's data are `view.svg`,
`view.index` and `view.data`, and all of it `view.level`, which every code that
marks, tells, follows or annotates reads, so that none of it reads the root's
while a child is shown. A host's annotations (`annotate`) are the level shown's,
at its own anchors, and each level keeps its own, which show again with it; a
level without a layer for tags, as a paneled view's, still marks. A paneled view
with a hierarchy carries its levels and its script, where views of a scene alone
that open levels are placed copies of their host's ("A view of a scene alone
opens the levels that its host holds once, ...", below). In Bazel, the
children's scenes, declarations and `.schi` files travel in providers of the
view's own, gathered for each block as its cells and circuits are
(`name_schematic_views`) and read by the view's rules alone, so that a variant
gets them through its block, no BUILD file names them, `_BlockCircuitsInfo`
carries no scenes, and no parent's circuit, declarations or front-end action
gains an input. *Rejected:* separate HTML pages linking to each other (breaks
self-containment and inline fragments); drawing a child's schematic inside its
parent's symbol box (unreadable at scale and breaks symbol-level topology);
joining on the display module name `ScenePart.child_module` (ambiguous across
variants of one block); path-qualified cross-probing into a parent's layout view
(out of scope); drawing root annotations onto a child's drawing (anchors and
names belong to the root; each level keeps its own); adding scenes to
`_BlockCircuitsInfo` (would couple parent front-end and circuit actions to child
drawings); an intermediate per-module HTML artifact (an extra action and format
for no caching gain over rendering the scene directly).

**A view of a scene alone opens the levels that its host holds once: a part that
its host links to a level (`SceneOptions::children`) descends as a paneled
view's instance does, the level's drawing imported from the host's
`.schematic-views` (`html::shared_levels`, `shared_with_levels`), and a view
whose drawing is itself such a level (`html::level_fragment`) imports it when it
is placed; its breadcrumb stands over its frame's top left corner, shown once
the reader has descended, and its box is its host's whole width and one height
at every level.** The owner's requests of 2026-11-27, that a verification view's
fixture open its block under test and the block its children (specs.md, "A
verification view's drawings descend into the block under test and its children,
..."). Held once: a fixture's view and the block's view each holding the block's
hierarchy would grow a page by it once a view; the level templates, the root's
first, then each distinct drawn module below it as `Hierarchy` orders them
(`hierarchy`, which the paneled view's `render` uses too), stand once in the
host's `.schematic-views` beside its views and its script, each with a layer for
its host's annotations and its marks under ids of its own (`level-<index>`),
with what the script knows of each, its anchors among it, in a
`<script class="levels">`; a copy imports a level when it first opens it and
leaves the template for the next. The behaviour is the paneled view's
(`levels.mjs`, shared by `plain`): double-click and `Enter` on a selected block
descend, `Backspace` and the breadcrumb go up, a parent's zoom and scroll come
back, leaving a level lets its selection go in its probe group, and going up
selects the block that was open; and the host hears each change (`onLevel`, with
the path of instances entered), may go anywhere itself (`open`, `goTo`, `up`,
`openPath`, `path`), and annotates the level shown. The breadcrumb is the bar's
look, its rules made the breadcrumb's wherever it stands (`.crumbs`), on the
view's surface as the zoom's buttons are, and hidden at the root, so that a view
nobody descended in looks as it did. A path too long for its row shortens its
names with an ellipsis, each whole on hover: the level shown gives way first, to
a few characters, then the levels above it, each to its name or about five
characters, whichever is less, so that each is told apart and clicked, and the
row never grows past its box or under the zoom's buttons (the owner's review: a
long name left the ancestors 12 px wide, with no text). A view whose height
follows its drawing's proportion (`Height::Drawing`) takes its host's whole
width (`width:100%`), and its proportion is the tallest of its own drawing's and
the levels' that it may show (`SceneOptions::level_boxes`), within the same
least and most heights: its box neither narrows nor changes its height as the
reader descends, as the owner asked ("stay at max width all the time"), and each
level is fitted at least as large as its own proportion would draw it. A
proportion and a most height alone narrowed the box below its host's width
wherever the drawing's height reached the most, as the verification view's
fixtures' did at its root before. Once descended, a level is fitted in the box
below the breadcrumb's row, which the zoom's buttons share, with the row's
height and a gap kept free at the top, and its host's annotations' tags counted
in what is fitted (`zoom.mjs`, `insetBox`), so that at the fit nothing of the
drawing or its tags lies under the breadcrumb or the buttons (the owner's
decision of 2026-11-27: MP's tag stood under the breadcrumb inside the buffer's
inverter); the zoom's world is then a view box of the frame's own proportion,
which the level's drawing, marks and notes share, so that zooming in works from
it as from any drawing's, and may pass under them. At the root, where no
breadcrumb shows, the fit is the drawing's own, as before. The hierarchy's flags
are read alike by every program that views one (`HierarchyFlags`,
`load_modules`). *Rejected:* each view embedding the levels it opens (a page
holds the block's hierarchy once a view); a bar for the breadcrumb (a view of a
scene alone has none, and a page that holds several would gain one each); a
breadcrumb outside the frame (the frame's height, which the fit is measured in,
would change with it); the root's own proportion kept at every level (a short
fixture's box showed a block at a fraction of its height); each level's own
proportion (the box's width and height changed at every step, which the owner
found unsettling); the breadcrumb over the drawing at the fit (it hid a tag); a
padding of the frame below the breadcrumb (the box would change its size, and a
zoomed drawing could not pass under it); annotations always the root's (a host
could annotate no child's values).

**The schematic viewer adds a **Ports** tab beside **Intents** (retaining
**Intents** as the default active tab) and reads undrawn script children's
declarations via `--module-declarations` so child instance port groups inspect
without reparsing child scripts (`proposals/done/port_groups.md`).** The
**Ports** tab lists declared port groups (collapsible, with member count) and
ungrouped ports in declaration order; hovering or selecting a group highlights
every member's port flags, wires, and pins without moving flags or altering
symbols. For child instances, `_schematic_view_hierarchy` passes each undrawn
child's already-elaborated `declarations.binpb` via `--module-declarations`
(keeping the child's `.schi.star` source absent from parent view actions), so
the parent's part inspector displays ordered child port groups (`b0 → b0p`,
keeping distinct tied parent nets separate and marking open ports `open`) for
both drawn and scripted children. *Rejected:* making **Ports** the default tab
(the user chose to retain **Intents** as the default highlight view); reading
child `.schi.star` sources in the viewer (duplicates script evaluation and
breaks action isolation); collapsing tied pins into one net entry (hides which
child port belongs to the group).

**The schematic view's sidebar marks its active tab by a 2 px line in the
selection colour along the tab's bottom edge, and dims the other tab, rather
than by the shared chrome's filled primary background.** The user's decision of
2026-12-19, who disliked the selected tab's solid blue fill. The line spans the
whole tab, from the sidebar's border to the next tab, which it meets with no gap
so that the line runs up to that tab's hover background, and lies on the head's
bottom border; in the narrow strip the tabs fill the head's height and run from
the strip's left border to the head's divider, so the line lies on the strip's
bottom edge there too. The tabs are 28 px tall in the wide layout and 24 px in
the compact one, whose sidebar row is a fixed 128 px that a 28 px tab cramped
(the user's choice, halfway between the earlier 21 px and 28 px); the narrow
strip's 30 px is unchanged. The other tab is dimmed, as with no fill the weight
of the label alone barely told the tabs apart. The rule lives in
`schematic_view.css`, so the layout view's tabs and the toolbars' segmented
buttons keep the fill. *Rejected:* a line inset from the tab's edges (it read as
a text underline, most of all under the narrow strip's short tabs); a gap
between the tabs (a strip of card between the line and the other tab's hover
background, which the user rejected); moving the rule into `chrome.css` for
every view (not asked for; the toolbars' buttons switch a mode, where a fill
still fits).
