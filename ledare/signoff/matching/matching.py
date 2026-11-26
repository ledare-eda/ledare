"""How well a layout's transistors, resistors and capacitors match: the
rules that the levels of its schematic's matched groups ask for, measured
from the drawn cell.

A matched group (`MatchGroup`; matching presets in `intents=`) has explicit
geometric properties. The usual presets are: minimal, moderate or precise, each a set
of layout techniques that asks for everything the one below it does (see
"Matching helpers and overrides" in docs/intents.md). Each technique is a
rule here (`RULES`), with a tolerance, measured from the transistor fingers
that fingers.py recognises in the cell's shapes, not from what the code
that drew the cell says it drew, so that a rule holds whoever chose the
technique. Members are compared per unit, finger for finger, so a ratioed
group, such as a current mirror's 1 : 2, is compared as one of one size.
A member's centroid is the mean of its fingers' centres, weighted by their
gate area; the group's array is the bounding box of its members' channels.

Minimal:

* unit devices: every finger of every member has one channel width and
  length (LVS adds up the widths of parallel fingers, so it passes fingers
  drawn unequal);
* gate direction: every gate runs one way;
* distance: the members are joined, linking every two whose nearest
  fingers are within 20 um of each other;
* same well: every finger's channel of every member wholly in one
  connected n-well, the n-well shapes that overlap or touch, or every one
  in none, none across a well's edge, as GF180MCU's MP.13 asks of matched
  pairs, "same well (either both Nwell or both Pwell) underneath", read
  as one well of whichever kind, which Ledare holds on every PDK
  (`SAME_WELL`, decided by the user, 2026-11-05): so a PMOS group in two
  wells apart falls short, which DRC, LVS and the validation's one
  polarity allow;
* same contact positions: every member's contacts standing alike in its
  sources and drains, as GF180MCU's DFM.10 asks of identical devices, one
  with a contact at its diffusion's corner having "higher drain
  resistance", which Ledare holds on every PDK (`SAME_CONTACT_POSITIONS`):
  on each side of each finger's channel, the number of its contacts, the
  offset of their span from the middle of the gate's width, the widest
  stretch of the width that no contact reaches and the nearest and the
  farthest contact's distances from the gate, each member's sources
  compared with every other member's sources and its drains with their
  drains, as whole distributions, per unit: the numbers equal and the
  places within 10 nm.

Moderate, also:

* current direction: every member has the same fraction of its fingers
  with its source on the left (below, for a gate along x);
* interdigitation: the members' centroids are within 0.4 of the group's
  extent (between its outermost fingers' centres) of each other, along x
  and along y;
* dummies: every finger of every member has a gate beside it on both
  sides, in its run of diffusion (any device's: a dummy, the schematic's
  or one that the cell reports, as the rows draw at their ends, or
  another member's finger);
* same diffusion lengths: each member's mean of 1/(SA + L/2) + 1/(SB + L/2),
  by which BSIM4's stress model shifts threshold and mobility, within 2 %
  of each other's;
* same metal: on each metal, the fractions of the members' gate area under
  it, of any net, within 1 % of the gate area of each other;
* no MIM above: none of any member's gate area under a MIM capacitor's top
  plate, as GF180MCU's G.MIM and G.MIMTM, its MIM options A's and B's, ask
  of "sensitive matching analog circuitry", a guideline that Ledare holds on
  every PDK (`NO_MIM_ABOVE`, decided by the user, 2026-10-30), which a MIM
  over every member alike, as the same metal allows, would break;
* non-minimum size: every finger of every member, as drawn, its width and
  its length each at least the PDK's multiple of its class's and
  polarity's least (`MosfetCell.min_finger_width_nm`, `min_length_nm`), as
  GF180MCU's MP.9 asks of matched pairs, twice, where the PDK's sign-off
  file states the multiple (`MatchedSizes`, `Sizes`); a PDK that answers it
  unchecked, as SKY130 does, has it left out of the report, which the
  sign-off table's matching line says why (`NON_MINIMUM_SIZE`, decided by
  the user, 2026-10-30);
* same wiring: on each net that every member is on, each member's wiring
  to the net's node, its units' drawn metal's, cuts' and poly's
  resistance from their terminals, in parallel, per unit, within 10 % of
  the largest's, as GF180MCU's MP.6 asks of matched pairs, "Metal
  connection width and lengths to each identical node of the matched pair
  shall be similar", which Ledare holds on every PDK (`EQUAL_WIRING`;
  matching_wiring.py).

Precise, also:

* common centroid: the members' centroids within 10 nm of each other,
  along x and along y;
* dispersion: each member's second moments about the group's centroid,
  along x and along y, within 5 % of the group's mean squared distance
  from it, so that a gradient's quadratic terms change each member alike;
* compactness: nothing but the group in its array (another device's
  finger, other than a dummy, the schematic's (its source and drain on
  one net and its gate on its bulk) or one that the cell reports, or a
  member of a group that shares a member with this one; or another
  device's resistor strip or capacitor plate, as MP.11 asks of every
  device), and no gap wider than 5 um between neighbouring fingers
  in a row of it, or between its neighbouring rows;
* same well edges: each member's mean, over its fingers, of the sum over
  the n-wells' edges within 20 um of (1 um / d)^2, d the distance from a
  point of the channel to the edge, averaged over the channel (the
  weighting of BSIM4's well-proximity model), within 0.01 plus 2 % of the
  largest;
* no unrelated conductors: at most 1 % of any member's gate area over or
  under conductors of nets other than its own terminals', metal, poly or
  diffusion, as GF180MCU's MP.10 asks of matched pairs, "There shall not
  be any unrelated (not as a direct part of the device or its direct
  connection) conductors (metal, poly or salicided diffusion), over or
  under the matched pair devices" (`NO_UNRELATED_CONDUCTORS`).

docs/proposals/done/matching.md has the measurements that the
tolerances come from.

A group of PDK resistors or of MIM capacitors is measured by the same
rules, from its units, a resistor's strips and a capacitor's top plates,
which signoff/passive_units.py recognises in the cell's shapes, as fingers
are:
the distance, interdigitation, common centroid, dispersion and the metal
over them as above, each unit as a finger's channel, a plate's same metal
on the conductors above it alone and its no unrelated conductors on every
one over or under it, the same well, each strip's
body as a finger's channel, and the same wiring, from each strip's heads
and each plate; the rules that read what a strip or a plate
is by matching_passives.py's measures; and those that guard against what
a kind doesn't have, the diffusion lengths and well edges of a strip of
the gate's conductor and of a plate, and a plate's gate and current
directions, its well and a MIM above it, passed, saying why
(`MatchingRule.inapplicable`); a group of strips of another conductor
that asks for the first two isn't checked, as no rule measures them on a
strip (`matching_passives.unmeasured`). So
GF180MCU's matched-pair guidelines (10.6.2's MP.1 to MP.13) and its MIMs'
G.MIMTM hold the resistors and capacitors that its 10.6.1 names as they
hold transistors, to the same tolerances.

`report` measures every group of the cell's module, and of the blocks
placed in it, by every explicitly requested geometric property. A placed block's group is
measured where the parent puts it, with its nets as the parent names them,
as the parent's wires run over its blocks and its diffusion and wells come
beside them. A rule that such a group falls short of is the placed
block's (`inner`), not the parent's, only if the cell of the parent's
instance that holds the group (X1's, for `X1/X3:M1/M2`) is one that its
block's own matching test checks, at the block's parameters (`tested`),
and the group falls short of the rule there by itself by as much: that
test reports it then. Otherwise the shortfall counts against the parent,
whose shapes add to it, or whose own code made the cell (an array's unit
cell), which no other test draws.

A cell placed that another block's code made (`foreign`) must be one that
a block's own test checks, of the blocks that the block depends on; the
children test holds its module to a child's parameters
(ledare/children.py). One that no test draws fails the test
(`untested`): only a module of the block's own code may be a cell that no
test of its own checks. A sweep, which doesn't read which cells blocks'
tests draw, nor whose code the modules are, gives `report` neither, so
that its variants, which may place a child at other sizes, are reported,
all their shortfalls the parent's.

A block lists the rules that its groups fall short of on purpose
(`known_violation` entries of `matching` in its target's exceptions file,
each item a group and a rule, "M1/M2: dummies"). Its check is a build action,
`:<block>_<pdk>_matching_report` (`report`, the command), which measures
the layout and writes its MatchingReport, binary, whether or not it
passes, without what the block lists; and a test, `:<block>_<pdk>_matching`
(ledare/signoff/reading.py's `matching`, with matching_reading.py's
verdict, which this program doesn't contain), which reads that report and
passes if the rules that fall short are exactly those that the block
lists, and it places no cell of another block's code that no test of its
own checks. Groups of instances are listed as not checked, until they have
rules of their own.

    matching report --layout=<stick:... or script:...> --parameters-file=<path>
                    --pdk=<pdk> --cells=<path>
                    [--tested=<path> ...]
                    [--other=<target>|<module:function>|<module>,... ...]
                    --report=<path>

`--cells` is the cells that the block's layout action drew (a binary
Library), which the action reads rather than drawing the layout, building
only the schematic, from the layout's schematic generator; a
cell of another module than the schematic's is an error. A sweep, which
has no layout action, gives `report` the cell that it draws itself. A
`--tested` entry is the cells (a binary Library) that the layout action
of a block that the block places, at any depth, drew at the parameters
of the child's target, which its own matching test checks, and which the
block's layout action placed: the action reads them rather than drawing
the child again (`tested_cells`). An `--other` entry is a block whose
code another block's is, as the children test reads it (ledare/child.py).
`ledare_block` gives the action the cells of every child that the
block's target declares, at any depth, and the code of every block that
its library depends on. An action given neither takes every module
placed as the block's own and every shortfall as the block's. The action
names its files by their paths, as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import assert_never

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare import child as child_lib
from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.circuit import intents as circuit_intents
from ledare.layout import cell_pb2, references
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import Drawer
from ledare.layout.tech import Tech
from ledare.pdk import (
    check_estimates,
    estimates_pb2,
    pdk_pb2,
    signoff_answers,
    signoff_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.matching_estimates_listing import ESTIMATES
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.schematic.schematic import Block
from ledare.signoff import passive_units
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.matching import matching_measures as measures
from ledare.signoff.matching import matching_passives as passives
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.matching.matching_measures import (
    NON_MINIMUM,
    ROUNDING,
    SAME_CONTACTS,
    Measured,
    Parts,
    Sizes,
    drawing,
)
from ledare.signoff.matching.matching_rules import group_name, meets, natural
from ledare.signoff.matching.matching_wiring import SAME_WIRING


def checked_sizes(
    pdk: Pdk, filled: check_estimates.Filled[signoff_pb2.Signoff] | None = None
) -> tuple[Sizes | None, list[check_estimates.Fill]]:
    """What the non-minimum size holds a matched group's fingers to on
    `pdk` (`Sizes.of`): its sign-off file's `matching.sizes`, or, where it
    states no multiple, Ledare's estimate of one, with the estimates that
    it rests on, which the report names: of `filled`, the catalogue filled,
    as the action's answers file keeps it (ledare/pdk/signoff_answers.py),
    or, where none is given, as a sweep and the tests run it, filled here,
    each estimate from its library (ledare/pdk/check_estimates.py)."""
    if filled is None:
        estimated = check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)
        filled = check_estimates.filled(signoff_lib.load(pdk), estimated)
    return Sizes.of(pdk, filled.answers.matching.sizes), filled.of("matching")


def poly_ohms(pdk: Pdk) -> float | None:
    """Poly's typical resistance per square on `pdk`, in ohms, by which the
    same wiring meshes a net's poly: its sign-off file's
    (`Signoff.poly_resistance`), as the poly checks read it; None where it
    gives none."""
    given = signoff_lib.load(pdk).poly_resistance
    if given.layer != "poly" or not given.HasField("typical"):
        return None
    ohms = quantity.value_in(given.typical, "ohm")
    return ohms if ohms > 0 else None


@dataclass(frozen=True)
class Group:
    """A matched group of the module of the cell placed at `path` ("" for
    the top cell)."""

    path: str
    module: circuit_pb2.Module
    members: tuple[str, ...]
    level: str
    rules: tuple[str, ...] = ()

    @property
    def name(self) -> str:
        return group_name(self.path, self.members)


# --- Groups and cells -------------------------------------------------------


def _placed(
    cell: Cell, modules: Mapping[str, circuit_pb2.Module], path: str = ""
) -> Iterator[tuple[str, Cell, circuit_pb2.Module]]:
    """`cell` and the cells placed in it, with their paths and modules;
    cells drawn elsewhere, which have no netlist, left out."""
    module = modules.get(cell.name)
    if module is None or cell.external is not None or not module.HasField("netlist"):
        return
    yield path, cell, module
    for instance in cell.instances:
        yield from _placed(
            instance.cell, modules, f"{path}/{instance.name}" if path else instance.name
        )


def modules_of(package: circuit_pb2.Package) -> dict[str, circuit_pb2.Module]:
    """`package`'s modules, by name."""
    return {module.name: module for module in package.modules}


def groups(cell: Cell, package: circuit_pb2.Package) -> list[Group]:
    """The matched groups of `cell`'s module, sorted by name, then those of
    the cells placed in it, by path and name."""
    modules = {module.name: module for module in package.modules}
    found: list[Group] = []
    for path, _, module in _placed(cell, modules):
        for intent in module.netlist.intents:
            if intent.WhichOneof("kind") != "match":
                continue
            match = intent.match
            if not match.geometry:
                continue
            level = circuit_intents.geometric_grade(match.geometry)
            members = tuple(sorted(match.members, key=natural))
            rules = tuple(circuit_intents.GEOMETRY[p] for p in match.geometry)
            found.append(Group(path, module, members, level, rules))
    found.sort(key=lambda g: (g.path != "", g.path, g.name))
    return found


def foreign_modules(
    schematic: Block, others: Sequence[child_lib.Other]
) -> dict[str, str]:
    """The modules that another block's code made, of those that
    `schematic` places and that its own modules place, by name, each with
    whose code it is ("made by <module:function>, the code of <target>"):
    of `others`, the blocks that the block depends on, the one that
    declares the generator that made it, or else that defines it in its
    sources, as the children test classifies modules (ledare/child.py's
    `whose`). Inside such a module, its own block's tests look."""
    parent = schematic.origin.generator if schematic.origin else None
    found: dict[str, str] = {}
    visited: set[int] = set()

    def visit(block: Block) -> None:
        if id(block) in visited:
            return
        visited.add(id(block))
        for placed in block.blocks.values():
            made = placed.origin
            owner = (
                None
                if made is None
                else child_lib.whose(made.generator, parent, others)
            )
            if owner is None:
                # The block's own, or a module without a generator, its
                # maker's: what it places is the block's too.
                visit(placed)
            else:
                reference, other = owner
                found[placed.name] = f"made by {reference}, the code of {other.target}"

    visit(schematic)
    return found


def _untested(
    cell: Cell,
    modules: Mapping[str, circuit_pb2.Module],
    drawn: Collection[str],
    foreign: Mapping[str, str],
) -> list[str]:
    """The cells placed in `cell` whose modules another block's code made
    (`foreign`, by name, with whose code each is) and that no test of
    its own draws (`drawn`, their fingerprints), each named by its first
    instance's path, with whose code it is and how many more instances it
    has, by every path to it: inside a cell of the block's own code placed
    twice, it has two. Inside a cell that a block's own test checks, that
    test looks; inside one of the block's own modules, this one; cells
    drawn elsewhere, which have no netlist, are left out."""
    found: dict[str, tuple[str, int]] = {}
    fingerprints: dict[str, str] = {}

    def visit(parent: Cell, prefix: str) -> None:
        for instance in sorted(parent.instances, key=lambda i: natural(i.name)):
            placed = instance.cell
            module = modules.get(placed.name)
            if module is None or placed.external is not None:
                continue
            if not module.HasField("netlist"):
                continue
            where = prefix + instance.name
            if placed.name not in foreign:
                visit(placed, where + "/")
                continue
            # One cell of a name in a hierarchy (Cell.cells).
            if placed.name not in fingerprints:
                fingerprints[placed.name] = placed.fingerprint()
            if fingerprints[placed.name] not in drawn:
                first, more = found.get(placed.name, (where, -1))
                found[placed.name] = (first, more + 1)

    visit(cell, "")
    return [
        f"{where}, {foreign[name]}"
        + (f" (and {more} more instance{'s' if more > 1 else ''})" if more else "")
        for name, (where, more) in found.items()
    ]


# The kinds of device that the rules measure, as `_measured` names them:
# a transistor's fingers, a resistor's strips and a capacitor's plates.
_KINDS = ("mosfet", "resistor", "capacitor")


def _measured(kind: circuit_devices.Kind | None) -> str:
    """The kind of device that the rules measure of a device of the
    circuit's `kind` (`_KINDS`), or, where they measure none, the circuit's
    kind."""
    match kind:
        case "mosfet":
            return "mosfet"
        case "pdk_resistor":
            return "resistor"
        case "pdk_capacitor":
            return "capacitor"
        case (
            "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            return kind
        case None:
            return ""
        case _:
            assert_never(kind)


def _kind(group: Group) -> str:
    """The kind of `group`'s members: "mosfet", "resistor", "capacitor",
    or what else they are ("instance"), one kind, as validation holds a
    group to (circuit/validate.py)."""
    devices = {d.name: d for d in group.module.netlist.devices}
    kinds = {
        _measured(circuit_devices.which(devices[m])) if m in devices else "instance"
        for m in group.members
    }
    return " and ".join(sorted(kinds))


def _unchecked(group: Group, layout: pdk_pb2.LayoutRules | None = None) -> str:
    """Why `group`'s rules aren't measured; "" if they are: a group of
    instances, or of resistors of another conductor than the gate's, by
    the PDK's `layout` of their cells, that asks for a rule that weighs a
    channel's diffusion and wells (`matching_passives.unmeasured`)."""
    kind = _kind(group)
    if kind not in _KINDS:
        return f"its members are {kind}s, which have no rules yet"
    if kind != "resistor" or layout is None:
        return ""
    devices = {d.name: d for d in group.module.netlist.devices}
    cells = {devices[m].pdk_resistor.cell for m in group.members}
    heads = {r.head for r in layout.resistors if r.cell in cells}
    return passives.unmeasured(kind, heads, group.rules)


def _passives(package: circuit_pb2.Package) -> bool:
    """Whether any module of `package` has a PDK resistor or capacitor,
    whose units a group's compactness counts as another device's."""
    return any(
        (kind := circuit_devices.which(d)) is not None
        and circuit_devices.KINDS[kind].unit_passive
        for module in package.modules
        if module.HasField("netlist")
        for d in module.netlist.devices
    )


def _measure(
    measured: Measured,
    path: str,
    group: Group,
    rules: Sequence[str],
    related: frozenset[str],
    sizes: Sizes | None,
) -> tuple[dict[str, matching_report_pb2.MatchingRule], dict[str, Parts]]:
    """`rules` of `group`, measured where the cell placed at `path` in
    `measured` holds it, by its kind's measures: a group of transistors'
    (matching_measures.py), or of resistors' or capacitors'
    (matching_passives.py)."""
    kind = _kind(group)
    if kind == "resistor" or kind == "capacitor":
        return passives.measure(
            measured, path, group.module, group.members, kind, rules, related, sizes
        )
    return measures.measure(
        measured, path, group.module, group.members, rules, related, sizes
    )


def _related(group: Group, every: Sequence[Group]) -> frozenset[str]:
    """The members of the groups of `group`'s cell that share a member
    with it, but for its own."""
    mine = set(group.members)
    return (
        frozenset(
            member
            for other in every
            if other.path == group.path and set(other.members) & mine
            for member in other.members
        )
        - mine
    )


def _meets(
    rules: Sequence[matching_report_pb2.MatchingRule],
    level: str,
    unmeasured: Collection[str] = (),
) -> str:
    """The highest level up to `level` whose rules all pass, or "none"
    (`matching_rules.meets`)."""
    return meets({r.rule: r.passed for r in rules}, level, unmeasured)


def report(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: str,
    tested: Collection[Cell] = (),
    foreign: Mapping[str, str] | None = None,
    sizes: Sizes | None = None,
    estimated: Sequence[check_estimates.Fill] = (),
    layout: pdk_pb2.LayoutRules | None = None,
    tech: Tech | None = None,
    poly: float | None = None,
) -> matching_report_pb2.MatchingReport:
    """How well finished `cell` meets the levels of its module's matched
    groups and those of the blocks placed in it; `package` has the
    circuit's modules, which the cells are named after: what the check's
    action measures, without what the block lists, which its test reads
    (ledare/signoff/matching/matching_reading.py). `tested` are cells that their
    blocks' own matching tests check: a placed block's group falls short of
    a rule in its own right (`inner`) only where the parent places it as
    one of them. `foreign` are the modules that other blocks' code made, by
    name, with whose code each is (`foreign_modules`): a cell of one that
    isn't one of `tested` is listed as `untested`, which fails the test. A
    sweep gives neither `tested` nor `foreign`. `sizes` is what the PDK
    holds the non-minimum size to (`Sizes.of`); where it is None, the PDK
    states no multiple and a group's rule of it isn't measured or
    reported. `estimated` are Ledare's estimates that `sizes` rests on
    (`checked_sizes`), which the report names with how many groups each
    held. `layout` is the PDK's layout rules, which say how it draws its
    resistors and capacitors, whose units signoff/passive_units.py
    recognises; by
    default `pdk`'s descriptor's, where the circuit has some and a group is
    checked. `tech` is the PDK's rules and resistances, by which the same
    wiring reads the cell's nets (matching_wiring.py), and `poly` poly's
    typical resistance per square, by which it meshes their poly; by
    default `pdk`'s, and its sign-off file's (`poly_ohms`), where a checked
    group asks for it."""
    out = matching_report_pb2.MatchingReport(cell=cell.name, pdk=pdk)
    every = groups(cell, package)
    if layout is None and any(
        _passives(package) or SAME_CONTACTS in g.rules for g in every
    ):
        layout = pdk_lib.load(pdk).descriptor.layout
    checked = [g for g in every if not _unchecked(g, layout)]
    children = {instance.name: instance.cell for instance in cell.instances}
    drawn = {c.fingerprint() for c in tested}
    if foreign:
        modules = {module.name: module for module in package.modules}
        out.untested.extend(_untested(cell, modules, drawn, foreign))
    # The instances of this cell whose cells a block's own test checks, which
    # hold groups.
    own = {
        head
        for head in {g.path.partition("/")[0] for g in checked if g.path}
        if children[head].fingerprint() in drawn
    }
    # The passives' units are recognised where a group is checked and the
    # circuit has passives: a group of them is measured by them, and a
    # group's compactness counts them as other devices.
    recognised = layout if checked and _passives(package) else None
    # The cell's nets' wiring is read where a group asks for the same
    # wiring, as the electromigration check reads them.
    if any(SAME_WIRING in g.rules for g in checked):
        if tech is None:
            tech = Tech(pdk_lib.load(pdk))
        if poly is None:
            poly = poly_ohms(tech.pdk)
    wired = tech if any(SAME_WIRING in g.rules for g in checked) else None
    # The cuts to the sources' and drains' diffusion, whose places the same
    # contact positions compares.
    contacts = frozenset(
        c.name for c in (layout.cuts if layout else ()) if measures.DIFFUSION in c.below
    )

    # What each cell's groups read: of a group of transistors, its rules,
    # whose geometry crosses to the crate; and whether a group of passives
    # is measured there, which the Python's rules read until they are the
    # crate's. The cell's own measures all the checked groups, and each
    # placed cell that its block's test checks those that it holds.
    def reads(groups: Sequence[Group]) -> tuple[frozenset[str], bool]:
        transistors = [g for g in groups if _kind(g) not in ("resistor", "capacitor")]
        return (
            frozenset(rule for g in transistors for rule in g.rules),
            len(transistors) < len(groups),
        )

    measured: dict[str, Measured] = {}
    try:
        if checked:
            asked, places = reads(checked)
            measured[""] = Measured(
                cell,
                package,
                recognised,
                wired,
                poly,
                contacts=contacts,
                reads=asked,
                places=places,
            )
        for head in own:
            asked, places = reads(
                [g for g in checked if g.path.partition("/")[0] == head]
            )
            measured[head] = Measured(
                children[head],
                package,
                recognised,
                wired,
                poly,
                contacts=contacts,
                reads=asked,
                places=places,
            )
    except (
        fingers_lib.FingerError,
        passive_units.UnitError,
        ElectromigrationError,
    ) as error:
        out.error = str(error)
        return out
    holders = {path: held for path, held, _ in _placed(cell, modules_of(package))}
    # Each cell's last group, after which what it read is released.
    last = {"": checked[-1] if checked else None} | {
        head: [g for g in checked if g.path.partition("/")[0] == head][-1]
        for head in own
    }
    for group in every:
        entry = out.groups.add(
            name=group.name,
            module=group.module.name,
            level=group.level,
            unchecked=_unchecked(group, layout),
            waivers=[
                matching_report_pb2.MatchingWaiver(drawing=drawing, why=why)
                for drawing, why in _waivers(holders, group)
            ],
        )
        if entry.unchecked:
            continue
        related = _related(group, every)
        rules = tuple(r for r in group.rules if r != NON_MINIMUM or sizes)
        head, _, rest = group.path.partition("/")
        try:
            results, parts = _measure(
                measured[""], group.path, group, rules, related, sizes
            )
            failing = [rule for rule in rules if not results[rule].passed]
            # The rules that fall short here, measured in the cell of the
            # instance that holds the group, by itself: those that fall
            # short there by as much are that cell's, which its own test
            # measures.
            alone, alone_parts = (
                _measure(measured[head], rest, group, failing, related, sizes)
                if head in own and failing
                else ({}, {})
            )
        except ElectromigrationError as error:
            # A net's network that the same wiring can't build.
            out.error = str(error)
            return out
        if head in own and failing:
            for rule in failing:
                results[rule].inner = not alone[rule].passed and not _adds(
                    parts[rule], alone_parts[rule]
                )
        entry.rules.extend(results[rule] for rule in rules)
        entry.meets = _meets(entry.rules, group.level, () if sizes else (NON_MINIMUM,))
        for at, its_last in last.items():
            if its_last is group:
                measured[at].release()
    held = sum(
        any(rule.rule == NON_MINIMUM for rule in group.rules) for group in out.groups
    )
    for fill in estimated:
        words = fill.words(held)
        out.estimated.append(words)
        for group in out.groups:
            for rule in group.rules:
                if rule.rule == NON_MINIMUM and fill.field == "sizes":
                    rule.estimate = words.estimate
    return out


def _waivers(holders: Mapping[str, Cell], group: Group) -> list[tuple[str, str]]:
    """Each waiver of `group`'s keep-off that a drawing states, by the
    drawing's path in the report's cell, as the conductors' drawings are
    named there (`MatchingCrossing.drawing`), in the order of their paths,
    with its reason. `holders` are the report's cell and the cells placed
    in it, by their paths (`_placed`). Every cell that encloses the group
    may state one, the cell that holds it and each that places that cell,
    at any depth: the holder names its members bare ("M1"), and an
    enclosing cell by their paths from it ("X3/M1" in X1's cell, "X1/X3/M1"
    in the report's), as a parent waives a placed block's group by its
    members' paths; each of them by its own drawing, at its path, and by
    each of its flattened subcells' (`Cell.subcells`), nested ones too, at
    theirs. Each covers its own drawing's conductors alone, so that where
    the cell and a subcell both waive the group, the cell's covers its own
    straps and the subcell's its own columns, and a parent's waiver covers
    its own routing over a placed block, never the block's own
    (decisions/verification.md, "A drawing's waiver of a matched group's
    keep-off covers that drawing's conductors alone ...")."""
    parts = group.path.split("/") if group.path else []
    found: dict[str, str] = {}
    for depth in range(len(parts) + 1):
        at = "/".join(parts[:depth])
        holder = holders.get(at)
        if holder is None:
            continue
        rest = "/".join(parts[depth:])
        members = {f"{rest}/{m}" if rest else m for m in group.members}
        stated = [("", s) for s in holder.allow_unrelated_conductors] + [
            (scope.path, s)
            for scope in holder.subcells
            for s in scope.allow_unrelated_conductors
        ]
        for path, s in stated:
            if set(s.members) == members:
                found.setdefault(drawing(at, path), s.why)
    return sorted(found.items())


def _adds(here: Parts, alone: Parts) -> bool:
    """Whether a placed block's group falls further short of a rule where
    it is placed (`here`) than in the cell that holds it by itself
    (`alone`): whether any quantity that the rule's verdict depends on is
    larger there, beyond rounding. The non-minimum size's value, a ratio
    that is worse where it is smaller, is the fingers' own, the same
    wherever the group is placed, so it never adds."""
    return any(
        value > alone.get(name, 0.0) + ROUNDING * max(1.0, abs(alone.get(name, 0.0)))
        for name, value in here.items()
    )


# --- The action --------------------------------------------------------------


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _generator(spec: str, locate: Callable[[str], Path] = _runfile) -> Drawer:
    """The layout that `spec` names, a block's stick diagram or procedural
    layout, its files found by `locate` (ledare/layout/references.py)."""
    return references.resolve(spec, locate)


def _params(
    generator: Drawer,
    path: str,
    locate: Callable[[str], Path] = _runfile,
) -> Message:
    return parameters.parse(
        locate(path).read_text(), generator.schematic.parameters_type, path
    )


def tested_cells(
    entries: Sequence[str],
    cell: Cell,
    pdk: Pdk,
    locate: Callable[[str], Path] = _runfile,
) -> list[Cell]:
    """The cells placed in `cell`, at any depth, that their blocks' own
    matching tests check, of those that `--tested` entries name: each the
    cells, a binary Library that `locate` finds, that a child's layout
    action drew on `pdk` at its target's parameters, which the layout
    action of `cell`'s block placed as data, read here rather than drawn
    again. A ValueError for cells drawn on another PDK."""
    placed = set(cell.cells()) - {cell.name}
    found: list[Cell] = []
    for path in entries:
        library = cell_pb2.Library.FromString(locate(path).read_bytes())
        if library.pdk != pdk.name:
            raise ValueError(
                f"{path} has the cells of {library.top} on {library.pdk}, not on "
                f"{pdk.name}"
            )
        # Only a block placed here is read: a block's cell is named after
        # its module.
        if library.top in placed:
            found.append(from_library(library))
    return found


def layout_of(
    generator: Drawer,
    params: Message,
    pdk: Pdk,
    cells: str,
    locate: Callable[[str], Path] = _runfile,
) -> tuple[Cell, Block]:
    """The layout that `generator` draws from `params` on `pdk`, read from
    `cells`, the cells that the block's layout action drew, which `locate`
    finds, and its schematic, built here."""
    schematic = generator.schematic(params, pdk)
    library = cell_pb2.Library.FromString(locate(cells).read_bytes())
    if library.top != schematic.name:
        raise ValueError(
            f"{cells} has the cells of {library.top}, not of the module that "
            f"{generator.name} lays out from these parameters, {schematic.name}"
        )
    return from_library(library), schematic


def measure(args: argparse.Namespace) -> matching_report_pb2.MatchingReport:
    """The report that the check's action writes: the layout measured,
    without what the block lists, from the files at the arguments' paths."""
    generator = _generator(args.layout, Path)
    params = _params(generator, args.parameters_file, Path)
    pdk = pdk_lib.load(args.pdk)
    cell, schematic = layout_of(generator, params, pdk, args.cells, Path)
    sizes, estimated = checked_sizes(pdk, signoff_answers.read(Path(args.answers)))
    return report(
        cell,
        schematic.package,
        pdk.name,
        sizes=sizes,
        estimated=estimated,
        layout=pdk.descriptor.layout,
        tech=Tech(pdk),
        tested=tested_cells(args.tested, cell, pdk, Path),
        foreign=foreign_modules(
            schematic, [child_lib.other(entry) for entry in args.other]
        ),
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Measures a block's layout by its matched groups' rules.",
    )
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("report")
    measuring.add_argument(
        "--layout",
        required=True,
        help="the layout's reference, stick:... or script:...",
    )
    measuring.add_argument("--parameters-file", required=True, help="path")
    measuring.add_argument("--pdk", required=True)
    measuring.add_argument(
        "--cells",
        required=True,
        help="path of the cells that the layout action drew, a Library",
    )
    measuring.add_argument(
        "--tested",
        action="append",
        default=[],
        help="path of the cells that a child's layout action drew, a Library",
    )
    measuring.add_argument(
        "--other",
        action="append",
        default=[],
        help="<target>|<module:function>|<module>,...",
    )
    measuring.add_argument(
        "--answers",
        required=True,
        help="path of the PDK's catalogue filled from Ledare's estimates of "
        "the check's figures, a SignoffAnswers (ledare/pdk/answers.bzl)",
    )
    measuring.add_argument("--report", required=True, help="path to write")
    args = arguments.parse(parser, argv)
    measured = measure(args)
    Path(args.report).write_bytes(measured.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
