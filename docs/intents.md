<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Schematic intents

A schematic's `intents` state what must hold for a valid implementation of it.
These declarations constrain every layout variant; a layout chooses the
techniques that satisfy them. Functional limits remain in the ordinary Spec. A
drawn schematic states them in its `.schi` file
([schematic_format.md, Intents](schematic_format.md#intents)):

```python
schematic(
    ...
    intents = [
        symmetric(part("M1"), part("M2")),
        symmetric(part("M3"), part("M4")),
        parasitic_symmetry(),
        precise_match([part("M1"), part("M2")]),
        moderate_match([part("M3"), part("M4")]),
    ],
)
```

A script states the same words in `intents([...])`
([schematic_scripts.md, The words](schematic_scripts.md#the-words)). Each word
is a declaration of `ledare.schematic.intents`, its class's name in snake case,
`symmetric` for `Symmetric`, which Python that builds a `Netlist`, as a bench's
testbench, passes to `Netlist.add_intents`; the reports name each intent's
source by its class, `(from Symmetric)`.

`symmetric` must describe a symmetry of the circuit. Use `mirrored` for alike
parts the layout must mirror in an asymmetric circuit. Both preserve the
physical relationship; neither implies electrical equality. A ratioed mirror can
be a matched group without either structural declaration.

Use `differential_pair(part("M1"), part("M2"))` to name two same-polarity
MOSFETs that form a source-coupled differential pair independently of symmetry
or matching — for example, an intentionally mismatched input pair that cannot be
`symmetric` or `mirrored`. Validation checks topology alone: two distinct
MOSFETs of one polarity with distinct gates, exactly one shared source or drain
net that is neither a supply, ground nor gate of the pair, distinct opposite
ends (neither device's drain and source shorted), and each MOSFET in at most one
`differential_pair`. It allows unequal widths, lengths, device classes or
models, imposes no layout mirroring or matching rule, establishes no mirror map
for `parasitic_symmetry`, and may overlap freely with `symmetric` or `mirrored`
so a schematic can declare it unconditionally alongside a conditional
`symmetric`. When its gates reach two distinct input ports (directly, or through
a placed child whose explicit differential pair connects directly to two
inputs), the electromigration steering check recognizes it alongside pairs
established by `symmetric` and `mirrored`.

Validation requires at least two members of one kind and one unit in each
matched group. Members are MOSFETs of one polarity, cell, finger width and
length, PDK resistors or capacitors of one cell and size, or instances of one
module. Their whole numbers of units can state a ratio as well as a match, and a
part can belong to overlapping groups with different presets. Intents on the
same members combine additively, independently of declaration order, and
identical intents are deduplicated. The resulting intents are module content and
affect its hash; whether a preset or a property stated alone contributed them
does not.

## Matching helpers and overrides

Each preset expands into explicit requirements of its group. They use Hastings's
(*The Art of Analog Layout*) grades as cumulative presets of checkable
properties. A preset does not predict a mismatch: physical models do not cover
every effect of these techniques.

| Preset | Typical use | Geometric requirements added | Default electrical requirements |
| -- | -- | -- | -- |
| `minimal_match` | Devices whose mismatch is a small part of the block's error: bias and tail mirrors, cascodes, switches | Unit devices drawn alike, gates in one direction, next to each other, in one connected n-well or none (GF180MCU's MP.13), with their contacts placed alike in their sources and drains (GF180MCU's DFM.10) | None |
| `moderate_match` | Input pairs of amplifiers whose spec limits the offset, mirrors that set ratios, loads, latches, switches whose mismatch is a fair part of an offset | Also: interdigitation or common centroid, the same current direction, end dummies, equal diffusion lengths and metal coverage, no MIM capacitor over the gates (GF180MCU's G.MIM), fingers' L and W a multiple of their class's least where the PDK states one (GF180MCU's MP.9, twice), the same wiring to the nets that the members share (GF180MCU's MP.6) | Matched wiring drops |
| `precise_match` | Comparator and low-offset input pairs, references, DAC sources and capacitors | Also: common centroid with equal second moments (a quad, or ABBA BAAB in one row; one-row ABBA meets moderate), compact placement, equal well edges, no unrelated conductors over or under the gates, strips and plates (GF180MCU's MP.10) | Matched wiring drops and per-unit coupling |

An electrical override selects the preset's electrical contribution, naming the
group properties by their words:

```python
precise_match([part("M1"), part("M2")], electrical = ["wiring_drop_match"])
```

This emits all precise geometric requirements and matched wiring drops.
`electrical = []` emits geometry alone; omitting the argument emits the preset's
usual electrical requirements.

A geometric override leaves some of the preset's geometric intents out, by their
words:

```python
minimal_match([part("M8"), part("M5"), part("M7")], without = ["same_well"])
```

This emits minimal's `unit_devices`, `gate_direction`, `proximity` and
`same_contact_positions`, but not `same_well`: the Miller OTA's bias mirror,
whose M7 needs its mirror's units, drawn one way and near them, but not its
n-well. A word that isn't one of the preset's geometric intents, or one that
leaves out all of them, is an error, which names the word where the name spells
one otherwise (`end dummies`) or is a report's former name for one (`dummies`).
Reports and the sign-off table label such a group by its set of intents, however
the block wrote it: "minimal without same well", the preset nearest the set,
counting what it leaves out and what it adds, less what it leaves out. A set
that adds to its nearest preset, as `minimal_match` with `common_centroid`
beside it, reads "custom"; ties go to the smaller preset.

The checks name each rule by its intent's word, the same word that `without` and
`electrical` take: the matching and symmetry reports, the tests' output
(`M1+M2: end_dummies falls short`) and the sign-off table's items, and a
target's `known_violations` items, `M1+M2: end_dummies`. Where a rule's name
stands in a sentence, as in a level's label, it is the word in prose, its
underscores spaces: "minimal without same well", "precise without equal well
edges"; `no_mim_above` reads "no MIM above" and `non_minimum_size` "non-minimum
size". So a rule that a report says falls short is listed by the name that the
report gives it, and a geometric one is left out with `without` by that name
too; an electrical one is left out by naming the others in `electrical`, as
`precise_match(..., electrical = ["wiring_drop_match"])` leaves out
`equal_coupling_per_unit`.

Every other declaration still applies. For example, `parasitic_symmetry()` still
requires capacitance equality under the mirror mapping even when a preset omits
`equal_coupling_per_unit`. Likewise, removing mirror equality does not remove an
independent group coupling requirement. To refine the complete contract, inspect
all its effective intents, including overlapping groups.

Individual properties can also be stated directly, each over its members:

```python
intents = [
    minimal_match([part("M1"), part("M2")]),
    common_centroid([part("M1"), part("M2")]),
    wiring_drop_match([part("M1"), part("M2")]),
],
```

The geometric declarations are `unit_devices`, `gate_direction`, `proximity`,
`same_well`, `same_contact_positions`, `current_direction`, `interdigitation`,
`end_dummies`, `equal_diffusion_lengths`, `equal_metal_coverage`,
`no_mim_above`, `non_minimum_size`, `equal_wiring`, `common_centroid`,
`equal_second_moments`, `compact_placement`, `equal_well_edges`, and
`no_unrelated_conductors`, each the word of its class in
`ledare.schematic.intents`, as `same_well` is `SameWell`'s. `same_well` asks
that every member's fingers and resistor strips lie in one connected n-well, its
shapes overlapping or touching, or every one in none, none across a well's edge,
as GF180MCU's MP.13 asks of matched pairs, on every PDK: members in two wells
apart fall short; every preset includes it, and it doesn't apply to a
capacitor's plates. `same_contact_positions` asks that every member's contacts
stand alike in its sources, and in its drains: their number, equal, and within
10 nm the offset of each side's contacts from the middle of the gate's width,
the widest stretch along it without one and the nearest and farthest ones'
distances from the gate, each member's sources and drains compared with the
others' as whole distributions, per unit, as GF180MCU's DFM.10 warns that a
contact at one member's diffusion's corner raises its drain resistance; every
preset includes it, and it doesn't apply to a resistor's strips or a capacitor's
plates. `no_mim_above` asks that no MIM capacitor's top plate stand over any
member's gate, as GF180MCU's G.MIM and G.MIMTM ask of matched circuitry;
`non_minimum_size` that every member's fingers be at least a multiple of their
class's least L and W, which the PDK's sign-off file states (GF180MCU's MP.9,
twice; on sky130A, Ledare's estimate of it); and `equal_wiring` that each
member's wiring to each net that the members share, its units' metal's, cuts'
and poly's resistance to the net's pins, in parallel and per unit, be within 10
% of the largest member's, as GF180MCU's MP.6 asks that a matched pair's
connections be similar, a tolerance of Ledare's own; the moderate and precise
presets include the three. The resistance stands in for MP.6's widths and
lengths and doesn't establish them: a wire twice as wide and twice as long has
the same resistance and another capacitance, which the symmetry test's coupling
compares where a group asks for it, and a contact's resistance dilutes a
difference in the metal. `no_unrelated_conductors` asks that no other net's
metal, poly or diffusion lie over or under 1 % of any member's gates, strips or
plates, as GF180MCU's MP.10 asks. Each names a checked property, not a
particular arrangement of rows. A group of resistors or of MIM capacitors asks
for the same properties, which the matching test measures on its strips and
plates; one that its kind can't break, such as a plate's current direction,
passes, and its report says why.

The matching test, and the routing over resistors, give each strip and top plate
the device that the block's cell records drawing it: native rows record every
strip and plate that they draw, dummies too, whether a stick diagram or a
procedural layout places them, and a subcell's or a tile's records move into the
block's cell. So two resistors on the same two end nets, or two capacitors on
the same plates' nets the same way round, are each measured as their own device,
members of one group or not. The record names the device alone: each unit's nets
and layers, and its size and its class's markers where those tell the devices on
its nets apart, must still be its device's, and every device has its own
multiplier of units. Sign-off validates each cell's records against its drawing
even when the cell has no matched groups. On both supported PDKs, the matched
cuts check reports an error if a record names a unit twice, names one that the
cell doesn't draw, leaves one out or contradicts the drawing. Redraw the cell to
regenerate its records.

For a hand-built or older cell with no records, checks that need to recognise
its passives use the units' nets. When matching reads that cell, even units
outside a group must be unambiguous. Recognition fails on two capacitors on the
same plates' nets the same way round (whatever their sizes or cells) or two
resistors on the same two end nets (whatever their sizes, cells or body nets);
two capacitors back to back are recognised, and tied-end dummies (both ends on
one net) are told apart by size and pooled where of one size. The checks that
share a current over a device's units share it equally, whichever device each
unit is: the electromigration and poly current checks and `equal_wiring` over
the strips or plates in parallel of one cell and size on a cell's same local
nets, and the symmetry test's drops over the extracted cards of one cell and
size on the flat netlist's same nets. A capacitor pools only with those whose
top and bottom plates are on its nets the same way round, so two back to back
are two pools.

Separately, the block's post-layout spec check, when it builds the shared
fixture for its tests, maps each extracted passive whose cell the PDK lists for
mismatch or has a loaded Ledare mismatch estimate for (even if the block
declines that estimate) by pooling schematic passives on the flat netlist that
an extracted card can't be told apart among — capacitors by cell, ordered top
and bottom plates' nets and size in whole nm; resistors by cell, unordered end
nets, body net and size in whole nm — and dealing each pool's cards in netlist
order to its devices by name, each as many as its multiplier
([simulations.md](simulations.md#populations)). So passives of different sizes,
back-to-back capacitors, tied-end dummies, and passives joined in parallel
across child instances can be mapped for post-layout simulation when their
extracted cards agree with the schematic: each mapped passive's width and length
must equal its schematic device's in whole nm (rounded half to even as LVS reads
capacitor sizes, using a resistor class's fixed width where it states no width
parameter), even for resistors where LVS allows a size tolerance, and a card
missing its size, of no candidate's plate order or size, or a pool whose count
differs from its multipliers' sum is refused (even for nominal tests). Where no
intent needs two alike passives apart, write two capacitors of one cell and size
on the same plates' nets the same way round, or two resistors of one cell, size
and body net on the same two nets, as one device with a multiplier; replace the
two names with the merged device in any matched group that still has two or more
distinct members, and drop any group left with only the merged device
(validation requires at least two distinct members in a matched group). In a
cell that records no units, the recognition's refusal of two capacitors of one
cell and size says so, and a layout draws such a capacitor in several subcells
and fill exclusions where it needs to, as a large array's tiles do
([procedural_layouts.md, Subcells](procedural_layouts.md#subcells)).

## Electrical scope and sign-off

`parasitic_symmetry` requires wiring parasitics to match under the mirror
mapping established by `symmetric` and `mirrored`. It compares capacitances
between corresponding nets and resistances between corresponding terminals.

`parasitic_symmetry()` requests both capacitance and wiring resistance symmetry.
`parasitic_symmetry(capacitance = False)` requests only resistance;
`parasitic_symmetry(resistance = False)` requests only capacitance. Both false
is an error. `nets = [net("inp"), net("inn")]` selects comparisons touching
either named local net, on either side of the mirror comparison. Unknown nets
are errors. An empty selection means the entire flattened circuit. Separate
declarations combine additively. These scopes select equality requirements, not
behavioral budgets.

For symmetry everywhere except particular capacitance comparisons, name the
exceptions directly:

```python
parasitic_symmetry(exclude_capacitances = [(net("outp"), net("vdd")), (net("outp"), net("vss"))])
```

Each unordered pair identifies its comparison with its mirror image. Naming
`(net("vdd"), net("outn"))` means the same exception as
`(net("outp"), net("vdd"))` when `outp` and `outn` are mirror images and `vdd`
is its own. All resistance comparisons and all other capacitance comparisons
remain required, including coupling to newly introduced nets and extraction-only
substrate nodes. With a `nets` selection, the exclusions refine only that
selected scope.

Exclusions apply to the declaration that contains them. Another declaration can
still require the comparison, and an independent `equal_coupling_per_unit`
requirement still applies. Declarations combine by union, in either order: an
unrestricted `parasitic_symmetry()` beside the declaration above restores both
equalities. The canonical proto records the combined scope and only the
exceptions that no declaration requires, with duplicate and mirror-equivalent
pairs normalized. Exclusions affect the circuit hash.

Exclusions must name two distinct local schematic nets and a nontrivial mirror
comparison within the declaration's scope. Unknown nets, a capacitor that is its
own mirror image, nets with no usable mirror mapping, and exclusions with
`capacitance = False` are errors. Invalid declarations remain errors even
alongside a broader valid declaration.

`wiring_drop_match` compares wiring drops on a group's shared nets, at the
typical DC state that the spec declares, with unit mismatch calibration.
`equal_coupling_per_unit` compares drain wiring capacitance per finger to those
shared nets. The tolerances and comparisons are unchanged. MOSFETs in parallel,
on the same gate, source and drain, are each compared by their own fingers'
drops, at their own current per finger. For the coupling, the members whose
drains are on one net are one electrical element, `{M1+M2}` in the report, per
finger of all of them, as the capacitance is of them all; a MOSFET outside the
group in parallel with a member, a placed block's too, leaves the coupling
unchecked. A group of resistors or capacitors is compared by each member's own
ends: the share of its voltage that its wiring takes, and per unit the coupling
of its end that the members don't share to the net that they share, each to a
tenth of two units' random spread, a resistor's coupling to the capacitances'
tolerance. For the coupling, members on the same two nets, in parallel whatever
their way round or body, are one electrical element: the capacitance between the
two nets is per unit of all their units, the members of one element are never
compared with each other, and the report names the element `{C7_0+C7_2}`. A bit
split into two members so compares as the bit unsplit. The group must hold the
whole element: a device of the same kind as the members on a compared pair of
nets, outside the group (a resistor for a group of resistors, a capacitor for a
group of capacitors), whatever its cell, size or way round, a placed block's
too, leaves the coupling unchecked, as the capacitance is of its units too. A
group of one element has nothing to compare and needs no listing. A geometric
preset label in a report describes geometry only; the listed electrical rules
state what was actually requested. Where the spec declares no DC state, the
drops have nothing to read, and the block's target says so once, in its
exceptions file: `unchecked { check: "drops" why: "..." }`. The drops are a DC
check: of a capacitor group, the wiring's share of its bias at the typical
state, never its settling or switching. A member's drops are of its own cards:
where members are in parallel on the same nets, of one size and, of capacitors,
their plates the same way round, or are MOSFETs, the layout's cells tell the
cards apart, each card the member whose drawn strip, plate or finger holds the
point that the extraction gives it. The drops also need whose each card of any
MOSFETs in parallel on the group's nets is, members or not, as each takes its
own device's current. Where that evidence is missing, a card without a point or
a cell drawn before the cells recorded their units, the drops alone are left
unchecked; where it contradicts itself, the symmetry check fails. A group whose
drops fall short, whose members are off at the typical state, or whose members'
cards can't be told apart for want of evidence, is listed by group under `drops`
in its `known_violation` entries, and a shortfall of the coupling, or the
coupling unchecked, as `M1+M2: equal_coupling_per_unit` under `symmetry`, by the
whole group's members even where the shortfall is an element's:
`C6+C7_0+C7_2: equal_coupling_per_unit`. No listing names an element.

Under `parasitic_symmetry`, each terminal of MOSFETs in parallel is its own
device's, so the wiring to one of two halves in parallel is compared with the
wiring to the other.

The symmetry test doesn't compare every group yet. It leaves a group of
instances uncompared, and its report says why. Such a group fails the symmetry
test unless the target's exceptions file lists the group alone under `symmetry`,
by its members in any order, with why the block accepts it unchecked:

```textproto
known_violation {
  check: "symmetry"
  pdk: "gf180mcuD"
  why: "X1 and X2 match in their own blocks. Their wiring here remains unverified."
  item { name: "X1+X2" }
}
```

The listing accepts the omission alone. A group's rule that falls short is still
listed by its rule, and a group listed alone that the test compares, that has no
electrical intents, or that the block doesn't have fails the test as stale. The
sign-off table says the reason and the acceptance, and rates the Symmetry line
as [writing_a_block.md](writing_a_block.md#build) states. A group with no
electrical intents is never compared and needs no listing.

A child's intents remain part of its module. Geometric matching checks continue
to examine placed children in their parent environment. Electrical group checks
remain local to each block's own sign-off. A parent's explicit
`parasitic_symmetry` can additionally constrain its flattened circuit; it is an
independent parent intent. This feature does not propagate standalone behavioral
guarantees into a parent or allocate error budgets across hierarchy.

No behavior decorator or extra Spec test is introduced. Removing an equality
intent changes the contract but provides no performance evidence by itself: all
ordinary pre-layout and extracted Spec tests remain required. Existing blocks
migrate with their old intents intact. Adopting intentional asymmetry, including
StrongARM two-track crossings, is a separate evidence-backed change to a block's
intents.

## Sensitive nets and aggressors

`sensitive(net("inp"))` and `aggressor(net("out"))` classify local nets for
extracted wiring-coupling measurements. Add them to the schematic's `intents`,
with a `when` where only some variants have the net. A net can be both; the
double tail's integrating nodes and outputs are examples.

`Block.sensitive` includes bias ports and `Block.aggressors` includes clock
ports. These defaults are read from port roles, not stored as added intents.
Explicit declarations affect the module's content hash; defaults change no
existing identity. Validation requires existing local nets, rejects supply and
ground classifications, and requires a sensitive net's structural mirror image
to be sensitive too. Aggressors need not include their images.

A spec reads a sensitive net's coupling as `layout().coupling["net"]`, a map of
farads by aggressor, excluding the victim and its image
([bench_format.md](bench_format.md#a-spec)). For a victim with a distinct
structural image each value is `C(aggressor, net) - C(aggressor, image)`, what
moves the pair apart; for a single-ended victim it is the absolute capacitance.
Values include extracted wiring only and are zero before layout. Reading a net
that is not sensitive is an error. Extracted blocks retain source-schematic
metadata so internal names and images remain available. A child's
classifications remain local to that child.

Classifications select a measurement. They selected the rows engine's default
column-placement priority too (sensitive units first, unclassified next,
aggressors last), until it was deleted (commit 6e86266a7); a picture states its
columns' order. These classifications carry no numerical acceptance limit,
geometric spacing guarantee or waiver of another intent. The Spec explicitly
records any coupling bound and supplies swings or other weights. There is no
automatic coverage check requiring a bound for every sensitive net. Behavioral
benches still check the resulting kickback, offset or settling.

## Speed-critical nets

`speed_critical(net("clk"))` states that the block's use needs a net's edges
fast, as a comparator's clock, whose edge starts the decision that its spec
times. Add it to the schematic's `intents` where the block's README, spec or
requirements say so, with a `doc` that quotes them; no port's role implies it, a
clock's neither:

```python
intents = [
    ...
    speed_critical(net("clk"), doc = "The clock, whose edge its use times: ..."),
],
```

The sign-off checks hold each stated net's fanout, the devices whose gates it
drives, to the PDK's figure, GF180MCU's 14.1.4.1 c, "In the event of high fanout
(>10), speed-critical circuits should preferably be partitioned so that each
driver has smaller number of fanouts", and on sky130A, which gives none,
Ledare's estimate of it, GF180MCU's: a guideline, in the table's Guidelines part
([layout.md, Checks](layout.md#checks)). A device counts once, whatever its
fingers or multiplier, as a logic gate's input does, and so does each device of
a placed block whose port is on the net, at every level. The count stops at the
net: it counts the gates on the named net itself, never through a resistor or a
conducting channel, so a clock that a resistor or a pass device carries on to
eleven gates counts none of them, and the net beyond needs a statement of its
own. A child's statement stays its own: its net is held within it, named by its
path, `X1/clk`, in its parent's check too.

Validation refuses a net that the module doesn't have, and a supply or a ground.
A statement is module content, as the other intents are: it changes the module's
name, so the simulations of the block and of every block that places it rerun.
`describe_intents` lists it, and `Block.speed_critical` gives the stated nets:

```text
speed: clk: speed-critical (from SpeedCritical)
```

## Resistance-critical nets

`resistance_critical(net("isense"))` states that the block's use needs the
resistance of a net's cuts to vary little, as a sense resistor's, a reference's
or a degeneration's. Add it to the schematic's `intents` where the block's
README, spec or requirements say so:

```python
intents = [
    ...
    resistance_critical(net("isense")),
],
```

Every transistor with its source or drain on the net, and every PDK resistor
with an end on it, then has its cuts drawn and held as a matched device's
([layout.md, Checks](layout.md#checks)): the metal around its contacts and first
vias that the PDK asks for "for minimum contact resistance variation",
GF180MCU's CO.6iii and its Vn.3iii and Vn.4iii at Via1, and SKY130's TCONOVLP,
li around an mcon. A device's cuts at both its ends are drawn so, as its current
passes through both; a gate carries none, so a net that only gates are on is
refused, as are a net that the module doesn't have and a supply or a ground. A
child's devices are its own statement's. It costs area: drawn so, a large power
switch on sky130A grew by a quarter. A cut's variation matters where few cuts
carry the current and the resistance that they add is a fair part of what the
circuit measures; a poly resistor of kilohms, or a drop through many cuts in
parallel, gains little. A statement is module content: it renames the module,
and `describe_intents` lists it, `Block.resistance_critical` giving the stated
nets:

```text
resistance: isense: resistance-critical (from ResistanceCritical)
```

## Forward-biased junctions

`forward_biased(term("M1.d"), why = "a pad drives the output beyond the supplies")`
states that the circuit may forward-bias a MOSFET's junction with its body, at
its drain or its source, `d` or `s`, with why, where the block's sources say so.
The layout marks the junction's run of diffusion by the PDK's layer for it
(GF180MCU's Latchup_MK) and refuses the device unless its row stands in a guard
ring (`ring`, see layout.md), and on gf180mcuD in a second ring of the other
region's taps around that, with the other polarity's diffusion near it close to
its taps. On gf180mcuD the voltage check takes a stated junction's forward bias
as the block's; it fails a junction past its figure that the block doesn't
state, whatever known_violations lists, and a statement of which the bench gives
no evidence, unless known_violations lists its item with the evidence that the
bench lacks. A known_violations entry for a junction that needs its statement, a
node's (`fn: PMOS forward bias`) or the item's, is refused, and no `at_most`
helps. Besides the statement, the way out is to give the block's own figure in
an `estimate_override` of `estimated_forward_bias`, which is the PDK package's
estimate of the figure there, with why, from the block's own evidence of where
its junctions conduct (see [Writing a block](writing_a_block.md#build)). A diode
can't be stated: the diode bias check holds every diode reverse-biased.

## Aging-critical devices

`aging_critical(part("MN"))` states that the block's use needs a MOSFET's
parameters, its linear-region drive current or its transconductance, stable over
its life. Review each device that works in its linear region, as a switch or a
bias stack's transistor does, and each whose transconductance sets a figure of
the spec, and state those whose use needs them stable, each with a `doc` that
says why:

```python
intents = [
    ...
    aging_critical(part("MN"), doc = "The switch whose drive sets ..."),
],
```

Today only the hot carrier check reads it (NBTI and TDDB aren't checked), for
GF180MCU's 14.1.4.1 b: a stated device at its class's least length that conducts
at a high |V_DS| is a finding of its own, `MN: aging-critical`, which a block
lists only with a reason about the device's stability. A longer device passes.
Either polarity may be stated; a placed block's statement is named by its path,
`X1/MN`. `describe_intents` lists it, and `Block.aging_critical` gives the
stated devices.

## Dummy switches

A dummy switch cancels a clocked switch's charge injection and clock
feedthrough. As a switch turns off, it pushes the charge of its channel, and of
its gate's overlap, into its nodes; a dummy switch beside it, its drain and
source both on one of those nodes and its gate on the complement of the switch's
clock, turns on at the same edge and takes about as much back. It is a device of
the schematic, simulated before and after layout like any other, so draw it, and
state what it is for:

```python
dummies = p().dummy_switches != None

schematic(
    ports = [
        ...
        clock("clk", complement = port("clkb")),
        clock("clkb", complement = port("clk")),
        ...
    ],
    parts = {
        "M11": pmos("core", size = p().tail2, at = (56, 8)),
        "MD11": pmos(
            "core",
            size = dummy_switch_size(p().tail2, p().dummy_switches),
            at = (64, 8),
            flip = True,
            when = dummies,
        ),
        ...
    },
    wires = [
        ...
        wire(net("tail2"), [term("MD11.s"), y(5), x(60), y(15)], when = dummies),
        wire(net("tail2"), [term("MD11.d"), y(11), x(60)], when = dummies),
    ],
    labels = [
        ...
        label(net("clk"), at = term("MD11.g"), when = dummies),
        label(net("vdd"), at = term("MD11.b"), when = dummies),
    ],
    intents = [
        ...
        dummy_switch(
            part("MD11"),
            switch = part("M11"),
            node = net("tail2"),
            ratio = p().dummy_switches,
            when = dummies,
        ),
    ],
)
```

([schematic_format.md, What only some variants have](schematic_format.md#what-only-some-variants-have);
the double tail's, [double_tail.schi](../blocks/double_tail/double_tail.schi),
states three.)

- **The ratio** is the dummy's whole width (fingers' width times their number
  and the multiplier) to its switch's, at the switch's length, stated exactly:
  an int, a pair of ints, `(1, 2)`, or a `ledare.Ratio` of the parameters. Half
  is the usual choice, for a switch whose charge splits evenly between its two
  nodes; a dummy switch may be wider where it also takes other devices' charge.
  `dummy_switch_size` gives the dummy's size from the switch's: the ratio times
  its fingers, of its width, where that is a whole number, so that the rows
  share their diffusion at one width, else as many fingers, each the ratio as
  wide.
- **The parameters** choose it: a `ledare.Ratio` field of the block's own
  (`dummy_switches { numerator: 1 denominator: 2 }`), unset for none, which the
  parts, wires, labels and intents that draw it read with a `when`, and the
  layout's rows read too, so that a sweep compares the block with and without
  it, and at other ratios. Where the complement is a port of the block's own, as
  the StrongARM's `clkb`, the field may be required instead of unset for none,
  which would leave that port nothing to drive in the schematic without the
  dummies.
- **The clock** of the switch is a clock port whose complement both ports state,
  each naming the other, as above. Validation refuses a complement that one port
  states alone, and one that names a third port as its own.

Validation refuses a dummy of another polarity, cell, length or bulk than its
switch, a node that isn't the switch's drain or source, a dummy whose drain and
source aren't both on the node, a gate that isn't on the complement of the
switch's clock, and a width that isn't the ratio of the switch's. `finish`
refuses a layout whose dummy doesn't stand beside its switch: each group of the
dummy's fingers needs a finger next to one of its switch's, sharing the node's
diffusion, as a row puts it (`row("MD11 M11 M9 | M10 M11 MD11", ...)`; see
[layout.md, Rows](layout.md#rows)). A dummy switch whose fingers are narrower
than its switch's shares that diffusion where the row marks the two with `~`,
stepped between their widths: `row("MD3 ~ M3 | M4 ~ MD4", ...)`.

The intent does not cover a switch gated by an internal net: a buffered, delayed
or bootstrapped gate is no clock port and states no complement, so validation
refuses a `dummy_switch` on it. Devices that compensate a switch's charge in
another way are no dummy switch either: those of the other polarity, those sized
on their own rather than as a ratio of the switch's width at its length, and
those gated by a delayed copy of the clock. Draw them without the intent and let
the spec measure what they are for, such as a held value's error and its
input-dependent part, before and after layout. Nothing then holds their size to
the switch's or checks that they stand beside it.

A dummy switch is not a dummy of the rows (`row(..., dummies=n)`), whose gates
are on the bulk and which the schematic doesn't have. `describe_intents` lists
it:

```text
structural: MD11+M11: dummy switch on tail2, 1/2 as wide (from DummySwitch)
```

## Inspecting the contract

`block.intents` returns immutable records with `category`, `subject`, `property`
and `sources`. `block.describe_intents()` prints that same inventory:

```text
structural: M1+M2: symmetry (from Symmetric)
geometric: M1+M2: common_centroid (from precise_match)
electrical: M1+M2: wiring_drop_match (from precise_match)
```

The actual inventory includes every effective intent, not just these example
lines. Equivalent intents are deduplicated with all contributing sources
retained. An empty subject on mirror equality means all mirror-related nets.
Capacitance intents expose their effective `exclude_capacitances`; the
description prints these after `except`. The canonical circuit proto stores the
effective properties, so checkers and downstream tools can inspect the contract
without running the authoring helpers. Provenance does not change the module's
identity.

Where a parameter chooses a group's preset, state it with `preset_match`, as the
OTA's [ota.schi](../blocks/ota/ota.schi) does:
`preset_match([part("M1"), part("M2")], level = p().input_matching)`, a level of
`ledare.MatchGroup.Level`
([schematic_format.md, Intents](schematic_format.md#intents)). An intent that
only some variants have takes a `when`. A script states its intents as one list,
`intents([...])`, of the same words; see the CDAC and current DAC
([schematic_scripts.md](schematic_scripts.md#the-words)).
