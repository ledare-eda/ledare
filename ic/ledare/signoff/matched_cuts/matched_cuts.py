"""The matched cuts' check of a finished cell: the metal around each cut of a
matched device, on every side, against the PDK's figure, in the sign-off
report's findings (ic/ledare/docs/proposals/done/signoff.md, "Guidelines with a
figure", decision 15).

GF180MCU's CO.6iii asks for a "Minimum Metal1 overlap of contact on all
sides for minimum contact resistance variation", and the third items of its
Vn.3 and Vn.4 the same of Metaln and Metal[n+1] over Vian, 0.12 um each.
The package's guideline deck now checks the geometry on all cuts. The
user decided on 2026-10-30 to hold them on matched devices alone, where
a cut's resistance varying
matters, and to have the rows draw them there, and asked on 2026-10-31 for
the first via too. On gf180mcuD a matched device's cuts are its contacts,
under Metal1 straps, and every Via1 on the Metal1 that joins them, so its
descriptor's answer holds CO.6iii and Vn.3iii and Vn.4iii at Via1
(gf180mcuD.txtpb). SKY130's criteria page asks for li over mcon by 0.12 um
"for reproducible contact resistance" (TCONOVLP), which no deck codes; on
sky130A a matched device's straps are li and m1, so its answer holds the
mcons between them, and the licons and via1s have no figure
(sky130A.txtpb; proposals/done/pdk_rules.md, G22). The check reads the
cell flat, its children's shapes with its own, as the matching test reads
a placed block's groups in its parent:

- a matched device is a MOSFET or a PDK resistor in a matched group of its
  module, of any level, or one that carries a net that its module states
  resistance-critical, its source or drain or a resistor's end on it
  (`intents.enclosed_as_matched`), whose cuts the rows and the resistors
  draw alike: a transistor by its fingers, which `fingers.fingers`
  recognises, and a resistor by its strips,
  each a body of a class that the PDK's layout draws and the heads that
  touch it, on the device's two nets (`_resistor_heads`), a placed block's
  with its own module's groups; a group's capacitors and instances aren't
  held, as the matching test holds none of their rules yet;
- its cuts are its contacts, the cuts that land on the diffusion of its
  sources and drains (the `diff` shapes with a net that touch its channels)
  or on the poly of its gates (the shapes of the gate's net that touch the
  poly over its channels, its head), or on a resistor's heads; the cuts
  between the straps that the rows and the resistors draw over those up to
  "m1" (ic/ledare/layout/mos.py, passives.py), none on gf180mcuD, whose
  straps are Metal1 alone, and on sky130A the mcons over its li; and its
  first vias, the cuts on every "m1" shape of its net that the "m1" over
  those joins, touching, transitively:
  its strap or head, the routing's "m1" that leaves it, and a tap's rail
  that the routing joins it to; not one on "m1" that joins it through a
  higher metal alone, nor those above the first;
- a cut's enclosure by a conductor that the PDK's answer names for its
  layer is the least, over its four sides, of how far that conductor's
  shapes of the cut's net reach past the side along its whole length, none
  where they don't cover the cut, measured up to REACH_NM;
- an item is a device and the cut's layer, "M1: contact", "M1: via1", a
  placed block's device by its path, "X1:M3: contact", as every check
  names a device, its value the least enclosure of its cuts of that layer
  by any of the conductors named for it, which must be at least the figure
  (`at_least`, `may_equal`), so that its ratio is the figure's to the
  value, above 1 where it falls short, infinite where a conductor doesn't
  cover a cut or reaches no further than its side. Each item that falls
  short is a finding, worst first, or, where none does, the one that comes
  nearest.

The descriptor's answer says what it holds: each cut's conductors and their
figure (`limits`); a hazard that a deck answers is DRC's, and one that is
unchecked the report lists without a finding."""

from __future__ import annotations

import math
import re
from collections import defaultdict
from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import assert_never

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import devices as circuit_devices
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import Cell, Nets
from ic.ledare.layout.cut_connections import pieces
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2
from ic.ledare.signoff import items, report_pb2
from ic.ledare.signoff.tap_distance import tap_distance

HAZARD = "matched_cuts"

# The top of the straps that the rows and the resistors draw over a
# device's contacts, as ic/ledare/layout/mos.py and passives.py draw them:
# the cuts below it over a matched device's contacts are theirs, and those
# above the routing's.
STRAPS_TOP = "m1"

# How far past a cut's side its enclosure is measured, in nm: beyond any
# figure that a PDK gives, so that a value that reaches it is within every
# figure.
REACH_NM = 1000

# A layer's shapes of a cell, flat, each with its net as the cell names it,
# or "" for none, by layer.
_ByLayer = dict[str, list[tuple[Rect, str]]]


@dataclass(frozen=True)
class Cut:
    """A cut of a matched device, a transistor or a resistor: the device as
    an item names it, the cut's layer and place, its net as the cell names
    it, and every matched device whose metal the cut serves, `device` the
    first, in the order that `cuts` takes them, so that a block's decline of
    some of them (`declined`) waives the cut only where it declines all."""

    device: str
    layer: str
    rect: Rect
    net: str
    owners: tuple[str, ...] = ()


class StripError(ValueError):
    """Matched resistors of a class that the PDK's layout draws whose strip
    the check doesn't find in their cell: a body of the class's and heads
    on the device's two nets. `problems` lists them all."""

    def __init__(self, cell: str, problems: list[str]) -> None:
        super().__init__(
            f"{cell}: its matched resistors' strips aren't found:\n  "
            + "\n  ".join(problems)
        )
        self.problems = problems


def _flat(cell: Cell, package: circuit_pb2.Package) -> _ByLayer:
    """`cell`'s shapes, flat, by layer, each with its net as the cell names
    it (`Nets`), whose modules `package` has."""
    nets = Nets(cell, package)
    by_layer: _ByLayer = defaultdict(list)
    for path, shape in cell.flat():
        by_layer[shape.layer].append(
            (shape.rect, nets.net(path, shape.net) if shape.net else "")
        )
    return by_layer


def figures(hazard: pdk_pb2.MatchedCuts) -> dict[tuple[str, str], int]:
    """The figures of the PDK's answer to the matched cuts, by the cut's
    layer and the conductor's; none where it doesn't answer it by them."""
    if hazard.WhichOneof("answer") != "limits":
        return {}
    return {(e.cut, e.layer): e.enclosure_nm for e in hazard.limits.enclosures}


def judgements(
    cell: Cell,
    package: circuit_pb2.Package,
    hazard: pdk_pb2.MatchedCuts,
    held: Sequence[Cut],
    guidelines: Mapping[tuple[str, str], str],
) -> list[report_pb2.MatchedCutJudgement]:
    """Every matched cut's measured enclosure for deck comparison, under the
    guideline of the package's deck that holds its cut's layer and
    conductor, `guidelines` (`PackageGuidelines.matched_cuts`): none of a
    figure that no guideline of the deck holds, as no deck codes sky130A's
    TCONOVLP, whose cuts the check alone holds. A coded guideline that the
    PDK left unnamed doesn't pass unseen: its deck's findings, unjudged,
    fail the DRC test's guideline gate."""
    by_layer = _flat(cell, package)
    limits = figures(hazard)
    judged: list[report_pb2.MatchedCutJudgement] = []
    for cut in held:
        for (cut_layer, conductor), required in limits.items():
            if cut.layer != cut_layer:
                continue
            output = guidelines.get((cut_layer, conductor))
            if output is None:
                continue
            shapes = [
                rect
                for rect, net in by_layer.get(conductor, [])
                if net == cut.net and rect.overlaps(cut.rect.grown(REACH_NM))
            ]
            judged.append(
                report_pb2.MatchedCutJudgement(
                    device=cut.device,
                    output=output,
                    cut=cut.rect.proto(),
                    enclosure_nm=enclosure(cut.rect, shapes),
                    required_nm=required,
                )
            )
    return judged


def cuts(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    fingers: Sequence[fingers_lib.Finger],
) -> list[Cut]:
    """The cuts of the matched transistors and resistors of `cell`, whose
    modules `package` has and whose `fingers` are these, on the PDK of
    `tech`: each once, by the first of the matched devices that it serves
    in the order of their names, transistors first, with every one of them
    (`Cut.owners`). Raises a StripError
    where a matched resistor's strip isn't found (`_resistor_heads`)."""
    return _cuts(cell, _flat(cell, package), package, tech, fingers)


def _cuts(
    cell: Cell,
    by_layer: _ByLayer,
    package: circuit_pb2.Package,
    tech: Tech,
    fingers: Sequence[fingers_lib.Finger],
) -> list[Cut]:
    """`cuts`, of `cell`, whose shapes `by_layer` are (`_flat`)."""
    modules = {module.name: module for module in package.modules}
    matched = {
        name: circuit_intents.enclosed_as_matched(module)
        for name, module in modules.items()
        if module.HasField("netlist")
    }
    held = sorted(
        (
            f
            for f in fingers
            if not f.dummy and f.device in matched.get(f.module, frozenset())
        ),
        key=lambda f: _natural(tap_distance.item(f)),
    )
    poly = by_layer.get("poly", [])
    poly_pieces = pieces([r for r, _ in poly], [n for _, n in poly])
    # Each device's lands: the shapes, with their nets, that its contacts
    # land on.
    lands: list[tuple[str, list[tuple[str, Rect, str]]]] = []
    for finger in held:
        # Its sources' and drains' diffusion, and its gates' poly, each
        # shape with its net.
        own = [
            ("diff", rect, net)
            for rect, net in by_layer.get("diff", [])
            if net
            and rect.touches(finger.channel)
            and not rect.overlaps(finger.channel)
        ]
        gates = {
            poly_pieces[i]
            for i, (rect, net) in enumerate(poly)
            if net and rect.overlaps(finger.channel)
        }
        own += [
            ("poly", rect, net)
            for i, (rect, net) in enumerate(poly)
            if net and poly_pieces[i] in gates
        ]
        lands.append((tap_distance.item(finger), own))
    lands += _resistor_heads(cell, package, tech, matched)
    below = {cut.name: tuple(cut.below) for cut in tech.rules.cuts}
    # The conductors below "m1" that the straps over a device's contacts are
    # on, as a cut's stack climbs to it.
    straps = set(tech.conductors[: tech.conductors.index(STRAPS_TOP)])
    # The straps' top, "m1", each net's shapes by those that they join.
    tops = _Joined(by_layer.get(STRAPS_TOP, []))
    # Each cut layer's cuts of a net, to find those on a shape.
    near: dict[tuple[str, str], _Near] = {}

    def on(name: str, net: str, rect: Rect) -> list[Rect]:
        key = (name, net)
        if key not in near:
            near[key] = _Near([r for r, n in by_layer.get(name, []) if n == net])
        return [r for r in near[key].near(rect) if r.overlaps(rect)]

    # Each cut, by its layer and place, with its net and every matched device
    # whose metal it serves, in the order of `lands`.
    found: dict[tuple[str, Rect], tuple[str, list[str]]] = {}
    for device, start in lands:
        # The shapes that the device's cuts land on, each with whether the
        # cuts on it are its first vias above its straps, the last that it
        # holds; and the cuts and the "m1" conductors that it has reached,
        # each once a device, as another device's may be its too.
        landing = [(layer, rect, net, False) for layer, rect, net in start]
        seen: set[tuple[str, Rect]] = set()
        taken: set[tuple[str, int]] = set()
        while landing:
            climbing: list[tuple[str, Rect, str, bool]] = []
            for layer, rect, net, last in landing:
                for name, layers in below.items():
                    if layer not in layers:
                        continue
                    for cut in on(name, net, rect):
                        key = (name, cut)
                        if key in seen:
                            continue
                        seen.add(key)
                        owners = found.setdefault(key, (net, []))[1]
                        if device not in owners:
                            owners.append(device)
                        if last:
                            continue
                        # The conductor over it, where it is one of the
                        # straps below "m1": the cuts on it are the
                        # device's too. On "m1", the straps' top, every
                        # shape of the net that it joins there, the strap
                        # or the head and the routing's metal that leaves
                        # it: the vias that stand on them are the
                        # device's first.
                        above = tech.cut(name).above
                        if above in straps:
                            climbing += [
                                (above, r, n, False)
                                for r, n in by_layer.get(above, [])
                                if n == net and r.overlaps(cut)
                            ]
                        elif above == STRAPS_TOP:
                            climbing += [
                                (above, r, net, True)
                                for r in tops.joining(cut, net, taken)
                            ]
            landing = climbing
    return [
        Cut(owners[0], name, rect, net, tuple(owners))
        for (name, rect), (net, owners) in found.items()
    ]


def _resistor_heads(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    matched: dict[str, frozenset[str]],
) -> list[tuple[str, list[tuple[str, Rect, str]]]]:
    """The heads of the matched resistors of `cell`, whose modules `package`
    has, each device by its item with its heads, their layer and their nets
    as the cell names them, in the order of the items: a resistor is a strip
    of a resistor class that the PDK's layout draws, its body without a net
    (`ResistorLayout.body`), and its heads the shapes of the class's head
    layer of one cell that touch it, whose nets are the device's a and b;
    of several devices on those nets, the first by name. Raises a
    StripError naming each matched resistor of such a class whose strip
    isn't found in a cell placed under its module's name: one drawn as
    strips in series, or whose heads are on other nets."""
    rules = {r.cell: r for r in tech.rules.resistors}
    layers = {r.body for r in rules.values()} | {r.head for r in rules.values()}
    modules = {module.name: module for module in package.modules}
    nets = Nets(cell, package)
    # Each placed cell's module, by its path, as `Cell.flat` names them.
    placed: dict[str, str] = {}

    def visit(c: Cell, path: str) -> None:
        if c.external is None:
            placed[path] = c.name
        for instance in c.instances:
            visit(instance.cell, f"{path}/{instance.name}" if path else instance.name)

    visit(cell, "")
    shapes: dict[str, list[tuple[str, Rect, str]]] = defaultdict(list)
    for path, shape in cell.flat():
        if shape.layer in layers:
            shapes[path].append((shape.layer, shape.rect, shape.net))
    found: dict[str, list[tuple[str, Rect, str]]] = defaultdict(list)
    missing: list[str] = []
    for path, cell_name in placed.items():
        drawn = shapes.get(path, [])
        module = modules.get(cell_name)
        # A cell of no module's name is the fingers' error.
        if module is None or not module.HasField("netlist"):
            continue
        devices = sorted(
            (
                (d.name, d.pdk_resistor)
                for d in module.netlist.devices
                if d.WhichOneof("kind") == "pdk_resistor"
                and d.name in matched.get(module.name, frozenset())
                and d.pdk_resistor.cell in rules
            ),
            key=lambda d: _natural(d[0]),
        )
        for name, device in devices:
            rule = rules[device.cell]
            item = items.device(path.split("/") if path else (), name)
            strips = 0
            for layer, body, net in drawn:
                if layer != rule.body or net:
                    continue
                heads = [
                    (h_layer, rect, h_net)
                    for h_layer, rect, h_net in drawn
                    if h_layer == rule.head and h_net and rect.touches(body)
                ]
                if {h_net for _, _, h_net in heads} != {device.a, device.b}:
                    continue
                strips += 1
                found[item] += [
                    (h_layer, rect, nets.net(path, h_net))
                    for h_layer, rect, h_net in heads
                ]
            if not strips:
                missing.append(
                    f"{item}: no {rule.body} strip of {device.cell} whose heads "
                    f"are on {device.a} and {device.b}"
                )
    if missing:
        raise StripError(cell.name, missing)
    return sorted(found.items(), key=lambda entry: _natural(entry[0]))


def _natural(item: str) -> list[tuple[int, str]]:
    """An item's order among items: its numbers by value, so that M9 comes
    before M10."""
    return [
        (int(part), "") if part.isdigit() else (-1, part)
        for part in re.split(r"(\d+)", item)
        if part
    ]


def enclosure(cut: Rect, shapes: Sequence[Rect]) -> int:
    """How far `shapes`, one conductor's of the cut's net, enclose `cut` on
    every side, in nm: the least, over its four sides, of how far they
    reach past the side along its whole length; -1 where they don't cover
    the cut."""
    if not covered(cut, shapes):
        return -1
    reaches = []
    for side in ("left", "right", "bottom", "top"):
        reaches.append(_reach(cut, shapes, side))
    return min(reaches)


def _strip(cut: Rect, side: str, d: int) -> Rect:
    """The strip `d` wide beyond `cut`'s `side`, as long as the side."""
    if side == "left":
        return Rect(cut.x0 - d, cut.y0, cut.x0, cut.y1)
    if side == "right":
        return Rect(cut.x1, cut.y0, cut.x1 + d, cut.y1)
    if side == "bottom":
        return Rect(cut.x0, cut.y0 - d, cut.x1, cut.y0)
    return Rect(cut.x0, cut.y1, cut.x1, cut.y1 + d)


def _reach(cut: Rect, shapes: Sequence[Rect], side: str) -> int:
    """How far `shapes` cover the strip beyond `cut`'s `side`, along the
    whole side: the furthest of the shapes' edges beyond it to which the
    strip is covered, as coverage only shrinks as the strip widens."""
    if side == "left":
        ends = {cut.x0 - r.x0 for r in shapes}
    elif side == "right":
        ends = {r.x1 - cut.x1 for r in shapes}
    elif side == "bottom":
        ends = {cut.y0 - r.y0 for r in shapes}
    else:
        ends = {r.y1 - cut.y1 for r in shapes}
    reach = 0
    for d in sorted(e for e in ends if e > 0):
        if not covered(_strip(cut, side, d), shapes):
            break
        reach = d
    return reach


class _Near:
    """A layer's shapes of one net by the squares of a grid that they
    touch, to find those near a cut."""

    _SQUARE_NM = 2000

    def __init__(self, rects: Sequence[Rect]) -> None:
        self.rects = rects
        self._squares: dict[tuple[int, int], list[int]] = defaultdict(list)
        for i, r in enumerate(rects):
            for key in self._keys(r):
                self._squares[key].append(i)

    def _keys(self, r: Rect) -> Iterator[tuple[int, int]]:
        size = self._SQUARE_NM
        for ix in range(r.x0 // size, r.x1 // size + 1):
            for iy in range(r.y0 // size, r.y1 // size + 1):
                yield ix, iy

    def touching(self, r: Rect) -> list[int]:
        """The shapes that touch or overlap `r`, by their places in
        `rects`."""
        found = {i for key in self._keys(r) for i in self._squares.get(key, [])}
        return [i for i in sorted(found) if self.rects[i].touches(r)]

    def near(self, r: Rect) -> list[Rect]:
        """The shapes that touch or overlap `r`."""
        return [self.rects[i] for i in self.touching(r)]


class _Joined:
    """A layer's shapes, each net's by the conductor that they make,
    touching or overlapping each other, transitively."""

    def __init__(self, shapes: Sequence[tuple[Rect, str]]) -> None:
        by_net: dict[str, list[Rect]] = defaultdict(list)
        for rect, net in shapes:
            if net:
                by_net[net].append(rect)
        self._rects = dict(by_net)
        self._near = {net: _Near(rects) for net, rects in by_net.items()}
        self._groups = {
            net: _groups(rects, self._near[net]) for net, rects in by_net.items()
        }

    def joining(self, rect: Rect, net: str, taken: set[tuple[str, int]]) -> list[Rect]:
        """The shapes of `net` that make one conductor with those that
        `rect` overlaps, but for the conductors in `taken`, which it adds
        them to: those that a caller's earlier call gave."""
        near = self._near.get(net)
        if near is None:
            return []
        rects = self._rects[net]
        groups = self._groups[net]
        new = {
            groups[i]
            for i in near.touching(rect)
            if rects[i].overlaps(rect) and (net, groups[i]) not in taken
        }
        taken |= {(net, g) for g in new}
        return [r for i, r in enumerate(rects) if groups[i] in new]


def _groups(rects: Sequence[Rect], near: _Near) -> list[int]:
    """Each of `rects`' conductor, by one of its shapes, of those that
    touch or overlap each other, transitively, whose `near` they are."""
    parent = list(range(len(rects)))

    def root(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, rect in enumerate(rects):
        for j in near.touching(rect):
            parent[root(j)] = root(i)
    return [root(i) for i in range(len(rects))]


@dataclass(frozen=True)
class Declined:
    """A statement of a cell that its matched devices' cuts keep their
    layers' own least enclosures (`Layout.no_matched_enclosures`), as the
    check reads it: the path of the instances that place the cell, "" for
    the block's own, its devices as items name them (`items.device`), each
    that it names or every matched transistor and resistor of the cell's
    module where it names none, and its reason."""

    path: str
    devices: tuple[str, ...]
    why: str


def declined(cell: Cell, package: circuit_pb2.Package) -> list[Declined]:
    """The statements of finished `cell`, whose modules `package` has, and
    of the cells that it places, that their matched devices' cuts keep
    their layers' own least enclosures, each with its scope (`Declined`),
    in the order of the cells and of their statements; a statement whose
    scope is empty has no devices, which the sign-off test refuses."""
    modules = {module.name: module for module in package.modules}
    found: list[Declined] = []

    def visit(c: Cell, path: str) -> None:
        module = modules.get(c.name)
        devices: list[str] = []
        if module is not None and module.HasField("netlist"):
            members = circuit_intents.matched_members(module)
            devices = sorted(
                (
                    d.name
                    for d in module.netlist.devices
                    if _transistor_or_resistor(circuit_devices.which(d))
                    and d.name in members
                ),
                key=_natural,
            )
        instances = path.split("/") if path else ()
        for statement in c.no_matched_enclosures:
            names = statement.devices or devices
            found.append(
                Declined(
                    path,
                    tuple(items.device(instances, name) for name in names),
                    statement.why,
                )
            )
        for instance in c.instances:
            visit(instance.cell, f"{path}/{instance.name}" if path else instance.name)

    visit(cell, "")
    return found


def _waived(cut: Cut, excluded: Collection[str]) -> bool:
    """Whether a block's statements waive `cut`: where they decline every
    matched device whose metal it serves, as a cut that a matched device of
    a group that keeps the guideline shares stays that device's."""
    return all(owner in excluded for owner in cut.owners or (cut.device,))


def _held_by(cut: Cut, excluded: Collection[str]) -> str:
    """The device that holds `cut`, which no statement waives: the first of
    its owners that no statement declines."""
    return next(
        (owner for owner in cut.owners or (cut.device,) if owner not in excluded),
        cut.device,
    )


def _measured(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: pdk_pb2.MatchedCuts,
    fingers: Sequence[fingers_lib.Finger] | None,
    held: Sequence[Cut] | None,
) -> list[tuple[Cut, str, int, int]]:
    """Each of `cell`'s matched cuts' enclosures by each conductor that the
    PDK's answer names for its layer: the cut, the conductor, the figure
    and the value, in nm, up to REACH_NM, -1 where it doesn't cover the
    cut (`findings`, which says what `fingers` and `held` are)."""
    by_layer = _flat(cell, package)
    if held is None:
        found = fingers_lib.fingers(cell, package) if fingers is None else fingers
        held = _cuts(cell, by_layer, package, tech, found)
    rules: dict[str, list[tuple[str, int]]] = defaultdict(list)
    for rule in hazard.limits.enclosures:
        rules[rule.cut].append((rule.layer, rule.enclosure_nm))
    near: dict[tuple[str, str], _Near] = {}

    def shapes(layer: str, net: str, cut: Rect) -> list[Rect]:
        key = (layer, net)
        if key not in near:
            near[key] = _Near([r for r, n in by_layer.get(layer, []) if n == net])
        return near[key].near(cut.grown(REACH_NM))

    return [
        (
            cut,
            layer,
            figure,
            min(enclosure(cut.rect, shapes(layer, cut.net, cut.rect)), REACH_NM),
        )
        for cut in held
        for layer, figure in rules.get(cut.layer, [])
    ]


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: pdk_pb2.MatchedCuts,
    *,
    fingers: Sequence[fingers_lib.Finger] | None = None,
    held: Sequence[Cut] | None = None,
) -> list[report_pb2.SignoffFinding]:
    """The matched cuts' findings of finished `cell`, whose modules
    `package` has, on the PDK of `tech`: each matched device's cut layer
    whose cuts the conductors that the PDK names enclose by less than its
    figure on some side, worst first, or, where none does, the one that
    comes nearest; none where the PDK doesn't answer the hazard by its
    figures, or the cell has no matched transistor or resistor, nor of the
    devices whose cuts the cell states keep their least enclosures, which
    `stated` gives (`declined`). The cell's `fingers` are found where they
    aren't given, as the sign-off checks' action gives those that the tap
    distance reads too, and its matched devices' cuts where `held` doesn't
    give them (`cuts`), as the action gives those that the redundant cuts
    read too. Raises a FingerError where they can't be recognised, and a
    StripError where a matched resistor's strip isn't found
    (`_resistor_heads`)."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    excluded = {device for d in declined(cell, package) for device in d.devices}
    # By item: the worst ratio, the value, the figure, the conductor and the
    # cut.
    worst: dict[str, tuple[float, int, int, str, Cut]] = {}
    for cut, layer, figure, value in _measured(
        cell, package, tech, hazard, fingers, held
    ):
        if _waived(cut, excluded):
            continue
        ratio = figure / value if value > 0 else math.inf
        item = f"{_held_by(cut, excluded)}: {cut.layer}"
        before = worst.get(item)
        # The worst, the first from the bottom left among the equally bad.
        if (
            before is None
            or ratio > before[0]
            or (
                ratio == before[0]
                and (cut.rect.y0, cut.rect.x0) < (before[4].rect.y0, before[4].rect.x0)
            )
        ):
            worst[item] = (ratio, value, figure, layer, cut)
    measured = [_finding(item, *values, hazard) for item, values in worst.items()]
    measured.sort(key=lambda f: (-f.ratio, _natural(f.item)))
    falling = [f for f in measured if f.ratio > 1]
    return falling or measured[:1]


def stated(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: pdk_pb2.MatchedCuts,
    *,
    fingers: Sequence[fingers_lib.Finger] | None = None,
    held: Sequence[Cut] | None = None,
) -> list[report_pb2.StatedMatchedCuts]:
    """The block's stated answers of finished `cell`: each statement of its
    cells that their matched devices' cuts keep their layers' own least
    enclosures (`declined`), with its path, its devices and its reason, and
    how many cuts it waives that fall short of the PDK's figure, each cut
    once: those that every matched device whose metal they serve declines,
    and that one of its devices serves, so that a cut that two statements
    waive together counts for both, as removing either would leave it
    short; none where the PDK doesn't answer the hazard by its figures. A
    statement that waives none has 0, which the sign-off test refuses, each
    statement on its own. `fingers` and `held` as `findings` takes them."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    statements = declined(cell, package)
    if not statements:
        return []
    covered = [set(statement.devices) for statement in statements]
    excluded = set().union(*covered)
    # By statement: its cuts, once a cut, whichever of its conductors falls
    # short.
    waived: list[set[tuple[str, Rect]]] = [set() for _ in statements]
    for cut, _, figure, value in _measured(cell, package, tech, hazard, fingers, held):
        if not _waived(cut, excluded) or value >= figure:
            continue
        owners = set(cut.owners or (cut.device,))
        for devices, cuts in zip(covered, waived, strict=True):
            if owners & devices:
                cuts.add((cut.layer, cut.rect))
    counts = [len(cuts) for cuts in waived]
    return [
        report_pb2.StatedMatchedCuts(
            path=statement.path,
            devices=statement.devices,
            cuts=count,
            why=statement.why,
        )
        for statement, count in zip(statements, counts, strict=True)
    ]


def _finding(
    item: str,
    ratio: float,
    value: int,
    figure: int,
    layer: str,
    cut: Cut,
    hazard: pdk_pb2.MatchedCuts,
) -> report_pb2.SignoffFinding:
    """The finding of `item`, a device's cut layer, whose least enclosure,
    `value` nm by `layer` around `cut`, holds against `figure` nm."""
    context = (
        f"{layer} doesn't cover a {cut.layer}"
        if value < 0
        else f"{layer} reaches {value / 1000:g} um past a {cut.layer} on its "
        "narrowest side"
    )
    return report_pb2.SignoffFinding(
        hazard=HAZARD,
        item=item,
        x_um=cut.rect.cx / 1000,
        y_um=cut.rect.cy / 1000,
        value=max(value, 0) / 1000,
        limit=figure / 1000,
        ratio=ratio,
        unit="um",
        at_least=True,
        may_equal=True,
        source=hazard.source,
        guideline=hazard.guideline,
        context=context,
    )


def _transistor_or_resistor(kind: circuit_devices.Kind | None) -> bool:
    """Whether a device of `kind` is a transistor or a resistor, whose cuts
    a matched device's enclosures hold."""
    match kind:
        case "mosfet" | "pdk_resistor":
            return True
        case (
            "pdk_capacitor"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            return False
        case _:
            assert_never(kind)
