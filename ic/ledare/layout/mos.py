"""Rows of transistors and taps, drawn from a PDK's rules.

A MOS row is a sequence of finger groups: some fingers of one schematic
device side by side, alternately source and drain between the gates.
Neighbouring groups share diffusion where their facing ends are on the same
net and their fingers are of one width, unless a mark between them says
otherwise (`shares`): `SHARE` shares it at any widths, the region stepped
between them where they differ, and `BREAK` never. A row is drawn with its
sources and drains up and its gates down (the caller turns it over as
needed):

* the diffusion, from y = 0 to the fingers' width, with a column of contacts
  in every source and drain region and a strap over them, from the first
  conductor up to "m1"; a region shared between groups of two widths is
  stepped (`_stepped`): the wider group's end region, as long as at a
  diffusion's end and as tall as its fingers, with its contacts, and the
  narrower width across the whole region, so that the step stands a
  diffusion end's length from the wider gate and at least poly's space to
  diffusion from the narrower one;
* the gates, joined below the diffusion by a poly head per group (or per run
  of neighbouring groups on one gate net), with contacts and an "m1" pad;
* each source, drain and gate strap ends at the row's edge, as a
  `Terminal`, for routing to extend.

A row may have dummy fingers at its outer ends (`mos_row`'s `dummies`):
fingers of the end finger's width and length, sharing its outer region,
their sources and drains on that region's net and their gates on the
row's bulk, so that they conduct nothing and stay off. Where the region
is on the bulk they are tied where they are, and otherwise their gates
are a terminal on the bulk (see `mos_row`); the row reports them
(`Row.dummies`).

A matched group (`Group.matched`), a device in a matched group of the
schematic, has the conductors over its contacts, and the cuts between them,
enclosed on every side as the PDK asks for a matched transistor's cuts
(`Tech.matched_enclosure`, GF180MCU's CO.6iii, SKY130's TCONOVLP): its
sources' and drains' straps and its head's pad, and so those of a region or
a head that it shares with another group; its regions between gates, and
its end regions' contacts from their gates, as long as those straps need.
No other group's cuts are drawn otherwise, nor its regions, but a row with
a matched group keeps the heads and the groups that don't share diffusion
as far apart as the matched straps need, and a matched group's top strap
as far from its neighbours as the pad of the first via that the routing
lands on it needs, which the lowering draws by the same figure
(`Dimensions.room`).

Implants and wells are drawn over the rows by `rows` (see
ic/ledare/layout/rows/stacking.py).
"""

from __future__ import annotations

import dataclasses
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech, TechError


class MosError(ValueError):
    """A row can't be drawn as asked."""


@dataclass(frozen=True)
class Group:
    """`fingers` fingers of schematic device `device`, side by side. If
    `flipped`, the drain is at the left end, else the source. A `dummy`
    group is a row's dummy fingers (see `dummy`), of no schematic device
    (`device` is ""). A `matched` group's device is in a matched group of
    the schematic, so its cuts are enclosed as the PDK asks for a matched
    transistor's (`Tech.matched_enclosure`)."""

    device: str
    mosfet: circuit_pb2.Mosfet
    fingers: int
    flipped: bool = False
    dummy: bool = False
    matched: bool = False

    @property
    def regions(self) -> list[str]:
        """The nets of the source and drain regions, left to right."""
        m = self.mosfet
        first, second = (m.d, m.s) if self.flipped else (m.s, m.d)
        return [first if i % 2 == 0 else second for i in range(self.fingers + 1)]

    @property
    def width(self) -> int:
        return self.mosfet.finger_width_nm

    @property
    def length(self) -> int:
        return self.mosfet.length_nm

    def flip(self) -> Group:
        return dataclasses.replace(self, flipped=not self.flipped)


def dummy(end: Group, net: str, fingers: int) -> Group:
    """`fingers` dummy fingers beside group `end`, sharing its region on
    `net`: of its finger width, length and cell, their sources and drains
    on `net` and their gates on its bulk."""
    m = end.mosfet
    mosfet = circuit_pb2.Mosfet(
        d=net,
        g=m.b,
        s=net,
        b=m.b,
        cell=m.cell,
        device_class=m.device_class,
        polarity=m.polarity,
        finger_width_nm=m.finger_width_nm,
        length_nm=m.length_nm,
        fingers=fingers,
        multiplier=1,
    )
    return Group("", mosfet, fingers, dummy=True)


# The marks between neighbouring groups in a row (`shares`): none, which
# shares their diffusion where their facing ends are on one net and their
# fingers of one width; SHARE, which shares it at any widths; BREAK, which
# never does. They are the row strings' glyphs (rows/declarations.py).
SHARE = "~"
BREAK = "/"
MARKS = ("", SHARE, BREAK)


def shares(a: Group, b: Group, mark: str = "") -> bool:
    """Whether neighbouring groups `a` and `b`, left to right, share the
    diffusion between them, as the mark between them (`MARKS`) says: with
    none, where their facing ends are on one net and their fingers of one
    width; with SHARE, where their facing ends are on one net, stepped
    where the widths differ; with BREAK, never."""
    if mark == BREAK:
        return False
    facing = a.regions[-1] == b.regions[0]
    if mark == SHARE:
        return facing
    return facing and a.width == b.width


@dataclass(frozen=True)
class Terminal:
    """The end of a strap on "m1" at a row's edge, for routing to extend:
    `strap` reaches the row's edge on the source and drain side ("sd") or
    the gate side ("gate"). A `matched` terminal's metal is a matched
    group's strap or head (`Group.matched`), whose first via above "m1" the
    routing encloses as the PDK asks for a matched device's cuts."""

    net: str
    side: str
    strap: Rect
    matched: bool = False


@dataclass
class Row:
    """A row's shapes, in its own coordinates (sources and drains up)."""

    shapes: list[Shape]
    terminals: list[Terminal]
    # The row's extent: routing starts beyond these.
    bottom: int
    top: int
    # The diffusion (or tap) extent, for implants and wells.
    active: Rect
    # "nmos", "pmos", "ptap" or "ntap".
    kind: str
    # For tap rows: the net, the rail on "m1" that straps can reach, and
    # how many rows of contacts the tap holds (`tap_row`).
    net: str = ""
    rail: Rect | None = None
    contact_rows: int = 1
    # Fingers drawn per device.
    fingers: dict[str, int] = field(default_factory=dict)
    # The dummy fingers drawn at its ends, each end's as a MOSFET of their
    # nets and size, `fingers` of them (see `dummy`).
    dummies: list[circuit_pb2.Mosfet] = field(default_factory=list)
    # Where the row ends on the right: for the left half of a symmetric
    # row, the axis.
    end: int = 0
    # The taps butted against its outer ends (`mos_row`'s `butted`), outside
    # `active`, which is its transistors' diffusion.
    butts: list[Rect] = field(default_factory=list)

    @property
    def extent(self) -> Rect:
        """Its diffusion and its butted taps, across which its implant and
        well reach and its tap rows span."""
        return Rect.bounding([self.active, *self.butts])


@dataclass(frozen=True)
class Dimensions:
    """The pitches of a PDK's transistor rows."""

    contact: int
    contact_to_gate: int
    # Diffusion's enclosure of contacts, on the sides and the ends.
    diff_sides: int
    diff_ends: int
    # The conductors from the first above contacts up to "m1".
    straps: tuple[str, ...]
    # The width of the straps on each.
    strap_widths: dict[str, int]
    # Lengths along the row of a source or drain region between two gates
    # and at an end of the diffusion (from the gate).
    shared: int
    end: int
    # The space between diffusion that isn't shared.
    gap: int
    # On each strap layer where it is wider than its strap, the room that a
    # strap keeps its neighbours' straps away from: at a matched group's
    # top strap, the pad of the first via that the routing lands on it,
    # which encloses that via as the PDK asks for a matched device's cuts.
    room: dict[str, int] = dataclasses.field(default_factory=dict)


def _strap_width(tech: Tech, layer: str) -> int:
    """The width of a strap on `layer` that can take the cuts below and
    above it along its length."""
    width = tech.width(layer)
    for cut in tech.rules.cuts:
        if cut.above == layer or layer in cut.below:
            width = max(width, cut.size_nm + 2 * tech.enclosure(layer, cut.name).sides)
    return tech.snap_up(width)


def _matched_dimensions(tech: Tech, d: Dimensions, length: int) -> Dimensions:
    """`d`, of rows of gates `length` long, for a row with a matched group:
    each strap layer as wide as encloses the cuts that the stack draws below
    it and above it by the PDK's figure for a matched transistor's cuts
    (`Tech.matched_enclosure`), where wider than `d`'s; the top strap, "m1",
    keeping room for the pad of the first via that the routing lands on it,
    which the lowering draws by the same figure (`Dimensions.room`); and the
    regions between gates long enough for those straps and that room
    (`_apart` keeps the groups that don't share diffusion apart by them),
    and its end regions' contacts as far from their gates as theirs, so
    that an end region's strap keeps its space from the next region's
    across a short gate, as sky130A's li at TCONOVLP's figure needs. A
    strap wider than its region reaches over the gates beside it."""
    widths = dict(d.strap_widths)
    for index, layer in enumerate(d.straps):
        cuts = [
            "contact"
            if index == 0
            else tech.cut_between(d.straps[index - 1], layer).name
        ]
        if index + 1 < len(d.straps):
            cuts.append(tech.cut_between(layer, d.straps[index + 1]).name)
        for cut in cuts:
            around = tech.cut(cut).size_nm + 2 * tech.matched_enclosure(layer, cut)
            widths[layer] = max(widths[layer], tech.snap_up(around))
    room: dict[str, int] = {}
    top = d.straps[-1]
    above = tech.conductors.index(top) + 1
    if above < len(tech.conductors):
        via = tech.cut_between(top, tech.conductors[above])
        figure = tech.snap_up(tech.matched_enclosure(top, via.name))
        if figure and via.size_nm + 2 * figure > widths[top]:
            room[top] = via.size_nm + 2 * figure
    shared = d.shared
    for layer in d.straps:
        wide = room.get(layer, widths[layer])
        shared = max(shared, wide + tech.drawn_space(layer) - length)
    even = 2 * tech.grid
    shared = -(-shared // even) * even
    end = max(d.end, tech.snap_up((shared + d.contact) // 2 + d.diff_sides))
    return dataclasses.replace(
        d, strap_widths=widths, shared=shared, end=end, room=room
    )


def _past(d: Dimensions, layer: str) -> int:
    """How far the strap on `layer` of a region at the end of a diffusion
    reaches past the diffusion's end, in `d`'s straps, or the room that it
    keeps for its first via's pad (`Dimensions.room`): below 0 where it ends
    within it."""
    width = d.room.get(layer, d.strap_widths[layer])
    return width - width // 2 - (d.diff_sides + d.contact // 2)


def _apart(tech: Tech, d: Dimensions, left: Dimensions, right: Dimensions) -> int:
    """The space between the diffusion of neighbouring groups that don't
    share it, whose end regions' straps are `left`'s and `right`'s: `d`'s,
    or as far apart as keeps those straps their layers' space, where they
    reach further."""
    gap = d.gap
    for layer in d.straps:
        gap = max(
            gap, tech.drawn_space(layer) + _past(left, layer) + _past(right, layer)
        )
    even = 2 * tech.grid
    return -(-gap // even) * even


def dimensions(tech: Tech, length: int) -> Dimensions:
    """The pitches of rows of gates `length` long."""
    contact = tech.cut("contact").size_nm
    try:
        contact_to_gate = tech.rules.mos.contact_to_gate_nm
        if not contact_to_gate:
            raise TechError(f"{tech.name} has no contact_to_gate_nm")
        enclosure = tech.enclosure("diff", "contact")
        straps_: list[str] = []
        for layer in tech.conductors:
            straps_.append(layer)
            if layer == "m1":
                break
        widths = {layer: _strap_width(tech, layer) for layer in straps_}
        shared = contact + 2 * contact_to_gate
        for layer in straps_:
            shared = max(shared, widths[layer] + tech.drawn_space(layer) - length)
        shared = max(shared, tech.space("poly"))
        # Even, so that contacts centred in shared regions are on the grid.
        shared = -(-shared // (2 * tech.grid)) * 2 * tech.grid
        end = tech.snap_up(contact_to_gate + contact + enclosure.sides)
        return Dimensions(
            contact=contact,
            contact_to_gate=contact_to_gate,
            diff_sides=enclosure.sides,
            diff_ends=enclosure.ends,
            straps=tuple(straps_),
            strap_widths=widths,
            shared=shared,
            end=end,
            gap=-(-tech.space("diff") // (2 * tech.grid)) * 2 * tech.grid,
        )
    except TechError as error:
        raise MosError(str(error)) from error


def _contact_column(
    tech: Tech, x: int, width: int, d: Dimensions, net: str
) -> list[Shape]:
    """Contacts in a column centred on x, over diffusion `width` tall."""
    if width < d.contact + 2 * d.diff_ends:
        raise MosError(
            f"fingers {width} nm wide are too narrow for contacts on {tech.name} "
            f"(at least {d.contact + 2 * d.diff_ends} nm)"
        )
    region = Rect(
        x - d.contact // 2,
        d.diff_ends,
        x - d.contact // 2 + d.contact,
        width - d.diff_ends,
    )
    return primitives.cuts(tech, "contact", region, net)


def _strap_stack(
    tech: Tech,
    contacts: list[Shape],
    d: Dimensions,
    net: str,
    vertical: bool,
    matched: bool = False,
    least: int = 1,
) -> tuple[list[Shape], Rect]:
    """The conductors over a run of contacts, from the first one up to
    "m1", with the cuts between them. Returns the shapes and the "m1" pad.
    The strap layers are as wide as `d.strap_widths`. If `matched`, each
    encloses the cuts below it and above it on every side by the PDK's
    figure for a matched transistor's cuts (`Tech.matched_enclosure`).
    Each cut between the straps is `least` cuts at least, a pad that holds
    fewer reaching down until it holds them: a gate's head holds two, so
    that every connection that it makes is two cuts at least."""
    shapes: list[Shape] = []
    below = contacts
    pad = Rect.bounding(c.rect for c in contacts)
    for index, layer in enumerate(d.straps):
        # "m1" is extended into a strap or rail, so its pad needn't have the
        # minimum area itself.
        last = index == len(d.straps) - 1
        pad = primitives.enclose(
            tech, layer, below, horizontal=not vertical, area=not last
        )
        if matched:
            pad = pad.union(_around(tech, layer, below))
        width = d.strap_widths[layer]
        if vertical and pad.width < width:
            pad = pad.grown((width - pad.width + 1) // 2, 0)
        if not vertical and pad.height < width:
            pad = pad.grown(0, (width - pad.height + 1) // 2)
        if index + 1 < len(d.straps):
            cut = tech.cut_between(layer, d.straps[index + 1]).name
            enclosure = tech.enclosure(layer, cut)
            sides, ends = enclosure.sides, enclosure.ends
            if matched:
                around = tech.matched_enclosure(layer, cut)
                sides, ends = max(sides, around), max(ends, around)
            inner = pad.grown(-sides, -ends) if vertical else pad.grown(-ends, -sides)
            inner = _at_least_cut(tech, cut, inner)
            above = primitives.cuts(tech, cut, inner, net)
            if len(above) < least:
                # Down, so that the pad's top, nearest the diffusion, stays.
                size, space = tech.cut(cut).size_nm, tech.cut(cut).space_nm
                tall = least * size + (least - 1) * space
                inner = Rect(inner.x0, inner.y1 - tall, inner.x1, inner.y1)
                above = primitives.cuts(tech, cut, inner, net)
                pad = pad.union(
                    primitives.enclose(
                        tech, layer, above, horizontal=not vertical, area=False
                    )
                )
            if matched:
                pad = pad.union(_around(tech, layer, above))
            shapes.append(Shape(layer, pad, net))
            shapes.extend(above)
            below = above
        else:
            shapes.append(Shape(layer, pad, net))
    return shapes, pad


def _around(tech: Tech, layer: str, cuts: list[Shape]) -> Rect:
    """The least rectangle on `layer` that encloses `cuts` on every side by
    the PDK's figure for a matched transistor's cuts, on the grid."""
    enclosure = tech.snap_up(tech.matched_enclosure(layer, cuts[0].layer))
    return Rect.bounding(c.rect for c in cuts).grown(enclosure)


def _at_least_cut(tech: Tech, cut: str, rect: Rect) -> Rect:
    """`rect`, grown about its centre to hold at least one `cut`."""
    size = tech.cut(cut).size_nm
    grow_x = max(0, (size - rect.width + 1) // 2)
    grow_y = max(0, (size - rect.height + 1) // 2)
    return rect.grown(grow_x, grow_y)


def butted_dimensions(tech: Tech, d: Dimensions) -> Dimensions:
    """`d`, of a butted row (`mos_row`'s `butted`): every contact on its
    diffusion, which its taps butt, within it by the PDK's figure for a
    butted tap's contacts on every side, as GF180MCU's deck holds CO.5a and
    CO.5b of every contact on butted COMP, and so a diffusion's end as long
    as holds its column so. A MosError where the PDK gives no rules for
    butted taps."""
    if not tech.rules.mos.HasField("butted"):
        raise MosError(f"{tech.name} gives no rules for butted taps")
    figure = tech.rules.mos.butted.contact_space_nm
    sides = max(d.diff_sides, figure)
    return dataclasses.replace(
        d,
        diff_sides=sides,
        diff_ends=max(d.diff_ends, figure),
        end=max(d.end, tech.snap_up(d.contact_to_gate + d.contact + sides)),
    )


def butted_region(tech: Tech, d: Dimensions) -> int:
    """How long a butted row's outer region is, from its end gate to the
    butting edge, the row's dimensions `d` (`butted_dimensions`)."""
    return _butt(tech, d).region


@dataclass(frozen=True)
class _Butt:
    """How a row's outer end butts a tap (`mos_row`'s `butted`): the tap's
    length from the butting edge, the source region's from it to the end
    gate, and each column of contacts' space to it."""

    tap: int
    region: int
    space: int


def _butt(tech: Tech, d: Dimensions) -> _Butt:
    """The PDK's butted taps (`MosRules.butted`) for rows of dimensions `d`:
    each column of contacts, the tap's and the source region's, at least
    the PDK's space from the butting edge, and the two far enough apart for
    the space of the contacts and of each cut between the straps over them,
    which stand centred on them; the tap as long as the PDK asks and holds
    its column within it by its enclosure and the PDK's figure; and the
    source region as long as the PDK's space from the gate to the butting
    edge and as its column and its space to the gate ask. A MosError where
    the PDK gives no rules for butted taps."""
    if not tech.rules.mos.HasField("butted"):
        raise MosError(f"{tech.name} gives no rules for butted taps")
    rules = tech.rules.mos.butted
    space = max(rules.contact_space_nm, d.diff_sides)
    for layer, above in zip(("contact", *d.straps), d.straps):
        cut = (
            tech.cut("contact")
            if layer == "contact"
            else tech.cut_between(layer, above)
        )
        space = max(space, -(-(cut.size_nm + cut.space_nm - d.contact) // 2))
    space = tech.snap_up(space)
    far = max(tech.enclosure("tap", "contact").sides, rules.contact_space_nm)
    return _Butt(
        tap=tech.snap_up(max(rules.tap_length_nm, space + d.contact + far)),
        region=tech.snap_up(
            max(rules.gate_space_nm, space + d.contact + d.contact_to_gate)
        ),
        space=space,
    )


def _butted_tap(
    tech: Tech,
    shapes: list[Shape],
    d: Dimensions,
    butt: _Butt,
    edge: int,
    left: bool,
    width: int,
    net: str,
    region: list[Shape],
) -> Rect:
    """A tap on `net`, `width` tall, butted against a source region's
    diffusion at x = `edge`, to its left if `left`, with a column of
    contacts `butt.space` from the edge and the straps over them up to
    "m1", each joined to the source region's strap on its layer, which
    `region`, the region's shapes, holds. Returns the tap."""
    rules = tech.rules.mos.butted
    if width < rules.edge_length_nm:
        raise MosError(
            f"fingers {width} nm wide are too narrow to butt a tap on {tech.name} "
            f"(a butting edge is at least {rules.edge_length_nm} nm)"
        )
    enclosure = max(tech.enclosure("tap", "contact").ends, rules.contact_space_nm)
    if width < d.contact + 2 * enclosure:
        raise MosError(
            f"fingers {width} nm wide are too narrow for a butted tap's contacts "
            f"on {tech.name} (at least {d.contact + 2 * enclosure} nm)"
        )
    x0 = edge - butt.space - d.contact if left else edge + butt.space
    contacts = primitives.cuts(
        tech, "contact", Rect(x0, enclosure, x0 + d.contact, width - enclosure), net
    )
    stack, _ = _strap_stack(tech, contacts, d, net, vertical=True)
    shapes.extend([*contacts, *stack])
    for layer in d.straps:
        pads = [s.rect for s in (*stack, *region) if s.layer == layer]
        shapes.append(
            Shape(
                layer,
                Rect(
                    min(r.x0 for r in pads),
                    max(r.y0 for r in pads),
                    max(r.x1 for r in pads),
                    min(r.y1 for r in pads),
                ),
                net,
            )
        )
    tap = (
        Rect(edge - butt.tap, 0, edge, width)
        if left
        else Rect(edge, 0, edge + butt.tap, width)
    )
    shapes.append(Shape("tap", tap, net))
    return tap


def mos_row(
    tech: Tech,
    groups: list[Group],
    axis: str | None = None,
    join: bool = False,
    clearance: int = 0,
    dummies: int = 0,
    single: Collection[str] = (),
    marks: Sequence[str] = (),
    butted: bool = False,
) -> Row:
    """A row of `groups`, left to right, starting at x = 0, `marks` the
    marks between them (`MARKS`, as `shares` reads them), one fewer than
    the groups, or none, which is no mark anywhere.

    If `axis` is given, the row is the left half of a symmetric row whose
    right half the caller mirrors: `axis` is "shared" if the last region
    continues across the axis (it is drawn whole, centred on the row's
    right end), or "gap" if the diffusion ends before it (half the space
    between diffusion is left after it). With "shared", `join` says that
    the last group's gate net is its own mirror image, so its head reaches
    the axis and joins its image's; otherwise the region is long enough to
    keep the heads apart. With "gap", the straps nearest the axis are at
    least `clearance` from it, so that their mirror images' tracks can
    share an index.

    `dummies` dummy fingers (see `dummy`) stand at the row's left end, and
    at its right end unless it is half a symmetric row, whose right end is
    the axis: each end's share the end group's region there, on net E, as
    a neighbouring group would, their head is their own unless the end
    group's gate is on the bulk, and their sources and drains are on E.
    The regions that are only the dummies' get no terminal: a strap on
    "m1" across the tops of their pads joins them to the shared region's,
    which routing joins to E. A dummy head of its own is tied where it is
    if E is the bulk, so that the dummies need nothing routed: "m1" from
    its pad to the outermost region's, round the row's end below the
    diffusion. Otherwise its gate is a terminal on the bulk, which routing
    joins to the bulk's rail or track as any gate. The row reports each
    end's dummies (`Row.dummies`), and not among its `fingers`.

    If `butted`, a tap of the other implant on the row's bulk butts each
    outer end of its diffusion whose region is on the bulk, a source tied
    to its body, of the left end, and the right end unless it is half a
    symmetric row: as tall as the end region and abutting it, its column of
    contacts and the region's each the PDK's space from the butting edge,
    the region as long as the PDK's space from its gate to the edge, and
    their straps joined (`_butt`, `MosRules.butted`); and every contact on
    a run of diffusion that a tap butts within it by the PDK's figure
    (`butted_dimensions`), the row's other runs as they were. A row none of
    whose outer ends is on the bulk is a MosError. The row
    reports the taps (`Row.butts`) apart from its diffusion (`Row.active`).
    """
    if not groups:
        raise MosError("a row needs transistors")
    between = list(marks) or [""] * (len(groups) - 1)
    if len(between) != len(groups) - 1 or any(m not in MARKS for m in between):
        raise MosError(
            f"a row of {len(groups)} groups has {len(groups) - 1} marks between "
            f"them, each one of {MARKS}, not {tuple(marks)}"
        )
    for a, b, mark in zip(groups[:-1], groups[1:], between, strict=True):
        if mark == SHARE and a.regions[-1] != b.regions[0]:
            raise MosError(
                f"{a.device} and {b.device} are marked to share diffusion, but "
                f"their facing ends are on {a.regions[-1]} and {b.regions[0]}"
            )
    if any(g.matched for g in groups) and not tech.holds_matched_cuts():
        # The PDK holds a matched transistor's cuts to nothing more: they are
        # drawn as any other's.
        groups = [dataclasses.replace(g, matched=False) for g in groups]
    if dummies:
        lead = dummy(groups[0], groups[0].regions[0], dummies)
        trail = dummy(groups[-1], groups[-1].regions[-1], dummies)
        groups = [lead, *groups, *([trail] if axis is None else [])]
        between = ["", *between, *([""] if axis is None else [])]
    polarity = groups[0].mosfet.polarity
    if any(g.mosfet.polarity != polarity for g in groups):
        raise MosError(
            "a row's transistors must all be NMOS or all PMOS: "
            + ", ".join(g.device for g in groups)
        )
    lengths = {g.length for g in groups}
    d = dimensions(tech, min(lengths))
    # The straps of a matched group's regions and heads, and the regions
    # between gates of a row with one.
    m = (
        _matched_dimensions(tech, d, min(lengths))
        if any(g.matched for g in groups)
        else d
    )

    bulk = groups[0].mosfet.b
    # Each group's run of diffusion, the groups that share it, by index, and
    # whether a tap butts it: the first run where the left end is on the
    # bulk, the last where the right end is, but at an axis.
    runs = [0]
    for k in range(1, len(groups)):
        sharing = shares(groups[k - 1], groups[k], between[k - 1])
        runs.append(runs[-1] + (0 if sharing else 1))
    butted_runs: set[int] = set()
    if butted:
        if groups[0].regions[0] == bulk:
            butted_runs.add(0)
        if axis is None and groups[-1].regions[-1] == bulk:
            butted_runs.add(runs[-1])
    bd = butted_dimensions(tech, d) if butted else d
    bm = butted_dimensions(tech, m) if butted else m

    def dims(matched: bool, index: int | None = None) -> Dimensions:
        """The dimensions of a group's regions, `index`'s among `groups`: a
        matched group's straps where `matched`, and in a run of diffusion
        that a tap butts every contact within it by the PDK's figure
        (`butted_dimensions`), as GF180MCU's deck holds CO.5a and CO.5b of
        every contact on COMP that touches the other implant's, which a
        separate run doesn't."""
        if index is not None and runs[index] in butted_runs:
            return bm if matched else bd
        return m if matched else d

    def ends_of(index: int) -> Dimensions:
        """The diffusion's dimensions at the ends of `index`'s run, a
        matched group's (`dims`)."""
        return dims(groups[index].matched, index)

    butt = None
    if butted:
        butt = _butt(tech, bd)
        least = bd.contact + 2 * bd.diff_ends
        narrow = [
            g
            for k, g in enumerate(groups)
            if runs[k] in butted_runs and g.width < least
        ]
        if narrow:
            raise MosError(
                f"fingers {narrow[0].width} nm wide are too narrow for the contacts "
                f"of a butted run of diffusion on {tech.name}, each within it by "
                f"{bd.diff_ends} nm (at least {least} nm)"
            )
    if butt is not None:
        ends = [(groups[0], groups[0].regions[0])]
        if axis is None:
            ends.append((groups[-1], groups[-1].regions[-1]))
        if all(net != bulk for _, net in ends):
            named = " and ".join(
                f"{g.device}'s on {net}" if g.device else f"the dummies' on {net}"
                for g, net in ends
            )
            raise MosError(
                f"a butted row's outer ends are {named}; a butted tap butts a "
                f"source on its body's net, {bulk}, at an outer end"
            )
    butts: list[Rect] = []

    shapes: list[Shape] = []
    terminals: list[Terminal] = []
    fingers: dict[str, int] = {}
    row_dummies: list[circuit_pb2.Mosfet] = []
    endcap = tech.extension("poly", "diff")
    poly_contact = tech.enclosure("poly", "contact")
    head_contact_top = _head_contact_top(
        tech, d, {g.width for g in groups}, None if m is d else m
    )
    head_bottom = head_contact_top - d.contact - poly_contact.sides
    # Per group: its gate net, the x of its outer gates' edges, whether it
    # shares diffusion with the group before it, if it is dummies, its end
    # (0 left, 1 right), and whether it is matched.
    heads: list[tuple[str, int, int, bool, int | None, bool]] = []
    # By end: the "m1" pads of the regions that are only the dummies', left
    # to right (so the outermost is the first at the left end and the last
    # at the right end), and of the region they share with the end group;
    # and the terminals of the former, by index, which are dropped.
    own: dict[int, list[Rect]] = defaultdict(list)
    shared: dict[int, Rect] = {}
    dropped: set[int] = set()

    def end_of(index: int) -> int:
        return 0 if index == 0 else 1

    x = 0
    diff_start = 0
    active: list[Rect] = []
    for index, group in enumerate(groups):
        regions = group.regions
        previous = groups[index - 1] if index else None
        sharing = previous is not None and shares(previous, group, between[index - 1])
        if not sharing:
            if previous is not None:
                active.append(Rect(diff_start, 0, x, previous.width))
                x += _apart(
                    tech,
                    d,
                    dims(previous.matched, index - 1),
                    dims(group.matched, index),
                )
            outer = butt is not None and index == 0 and regions[0] == bulk
            if outer:
                assert butt is not None
                x += butt.tap
            diff_start = x
            # The left end region.
            column = x + ends_of(index).diff_sides + d.contact // 2
            if outer:
                assert butt is not None
                column = x + butt.space + d.contact // 2
            first = len(shapes)
            _sd(
                tech,
                shapes,
                terminals,
                dims(group.matched, index),
                column,
                group.width,
                regions[0],
                group.matched,
            )
            if outer:
                assert butt is not None
                butts.append(
                    _butted_tap(
                        tech,
                        shapes,
                        d,
                        butt,
                        x,
                        True,
                        group.width,
                        bulk,
                        shapes[first:],
                    )
                )
            if group.dummy:
                own[end_of(index)].append(terminals[-1].strap)
                dropped.add(len(terminals) - 1)
            x += butt.region if outer and butt is not None else ends_of(index).end
        group_x0 = x
        for finger in range(group.fingers):
            gx = x
            shapes.append(
                Shape(
                    "poly",
                    Rect(gx, head_bottom, gx + group.length, group.width + endcap),
                    group.mosfet.g,
                )
            )
            shapes.append(Shape("diff", Rect(gx, 0, gx + group.length, group.width)))
            x += group.length
            net = regions[finger + 1]
            last = finger == group.fingers - 1
            following = groups[index + 1] if index + 1 < len(groups) else None
            shared_next = (
                last
                and following is not None
                and shares(group, following, between[index])
            )
            if not last or shared_next:
                # A region between gates is as long as a matched strap
                # needs where it is a matched group's, and as an unmatched
                # one's elsewhere, an unmatched group's in the row too.
                region_matched = group.matched or (
                    shared_next and following is not None and following.matched
                )
                spacing = (m if region_matched else d).shared
                column, height = x + spacing // 2, group.width
                if shared_next and following is not None:
                    spacing = _head_spacing(tech, d, m, group, following, spacing)
                    column = x + spacing // 2
                    if following.width != group.width:
                        spacing, column, pieces = _stepped(
                            tech,
                            dims(region_matched, index),
                            x,
                            spacing,
                            group.width,
                            following.width,
                        )
                        height = max(group.width, following.width)
                        # The run so far ends at this gate; the region is
                        # its pieces, and the next run starts at the next
                        # group's first gate.
                        active += [Rect(diff_start, 0, x, group.width), *pieces]
                        diff_start = x + spacing
                _sd(
                    tech,
                    shapes,
                    terminals,
                    dims(region_matched, index),
                    column,
                    height,
                    net,
                    region_matched,
                )
                pad = terminals[-1].strap
                into = following if shared_next else None
                if group.dummy and (into is None or into.dummy):
                    own[end_of(index)].append(pad)
                    dropped.add(len(terminals) - 1)
                elif group.dummy:
                    shared[end_of(index)] = pad
                elif into is not None and into.dummy:
                    shared[1] = pad
                x += spacing
            elif axis == "shared" and following is None:
                # Continues across the axis: the region is centred on the
                # row's right end, and drawn whole.
                axis_region = (m if group.matched else d).shared
                if not join:
                    axis_region = _head_spacing(tech, d, m, group, None, axis_region)
                column = x + axis_region // 2
                _sd(
                    tech,
                    shapes,
                    terminals,
                    dims(group.matched, index),
                    column,
                    group.width,
                    net,
                    group.matched,
                )
                x += axis_region // 2
            else:
                outer = (
                    butt is not None
                    and following is None
                    and axis is None
                    and net == bulk
                )
                end_dims = ends_of(index)
                column = x + end_dims.end - end_dims.diff_sides - d.contact // 2
                if outer:
                    assert butt is not None
                    column = x + butt.region - butt.space - d.contact // 2
                first = len(shapes)
                _sd(
                    tech,
                    shapes,
                    terminals,
                    dims(group.matched, index),
                    column,
                    group.width,
                    net,
                    group.matched,
                )
                if group.dummy:
                    own[end_of(index)].append(terminals[-1].strap)
                    dropped.add(len(terminals) - 1)
                if outer:
                    assert butt is not None
                    x += butt.region
                    butts.append(
                        _butted_tap(
                            tech,
                            shapes,
                            d,
                            butt,
                            x,
                            False,
                            group.width,
                            bulk,
                            shapes[first:],
                        )
                    )
                else:
                    x += end_dims.end
        end = end_of(index) if group.dummy else None
        heads.append(
            (
                group.mosfet.g,
                group_x0,
                group_x0 + _span(group, m if group.matched else d),
                sharing,
                end,
                group.matched,
            )
        )
        if group.dummy:
            row_dummies.append(group.mosfet)
        else:
            fingers[group.device] = fingers.get(group.device, 0) + group.fingers
    width_last = groups[-1].width
    if axis == "shared":
        active.append(Rect(diff_start, 0, 2 * x - (heads[-1][2]), width_last))
    else:
        active.append(Rect(diff_start, 0, x, width_last))
        if axis == "gap":
            strap = ends_of(len(groups) - 1).diff_sides + d.contact // 2
            half = max(d.gap // 2, tech.snap_up(clearance - strap))
            # The last region's straps keep half their layers' space from
            # the axis, as their mirror images do.
            last = dims(groups[-1].matched, len(groups) - 1)
            for layer in d.straps:
                half = max(
                    half,
                    tech.snap_up(-(-tech.drawn_space(layer) // 2) + _past(last, layer)),
                )
            x += half
    # Shared regions' diffusion between gates.
    for rect in _regions_diff(active, shapes):
        shapes.append(rect)
    # The heads: one per run of neighbouring groups on the same gate net,
    # each with its end if it is only dummies'.
    merged: list[tuple[str, int, int, int | None, bool]] = []
    for net, x0, x1, joined, end, matched in heads:
        if merged and joined and merged[-1][0] == net:
            _, start, _, before, either = merged[-1]
            merged[-1] = (
                net,
                start,
                x1,
                before if before == end else None,
                either or matched,
            )
        else:
            merged.append((net, x0, x1, end, matched))
    if axis == "shared" and join:
        # One head across the axis, joining the mirror image's: drawn whole
        # and symmetric about the axis, so that the mirror image draws the
        # same shapes.
        net, x0, _, end, matched = merged[-1]
        merged[-1] = (net, x0, 2 * x - x0, end, matched)
    # The dummies' own regions joined to the region they share, across the
    # tops of their pads. Each end's dummies are on the net of their
    # group's regions.
    ends = {0: groups[0], 1: groups[-1]}
    for end, pads in own.items():
        joined = [*pads, shared[end]]
        top_y = pads[0].y1
        bar = Rect(
            min(p.x0 for p in joined),
            top_y - d.strap_widths["m1"],
            max(p.x1 for p in joined),
            top_y,
        )
        shapes.append(Shape("m1", bar, ends[end].regions[0]))
    bottom = head_bottom
    head_contacts: list[Rect] = []
    for net, x0, x1, end, matched in merged:
        head_shapes, pad = _head(
            tech,
            dims(matched),
            net,
            x0,
            x1,
            head_contact_top,
            matched,
            1 if net in single else 2,
        )
        shapes.extend(head_shapes)
        head_contacts += [s.rect for s in head_shapes if s.layer == "contact"]
        bottom = min(bottom, min(s.rect.y0 for s in head_shapes))
        if end is not None and net == ends[end].regions[0]:
            # Dummies whose regions are on their gates' net, the bulk: the
            # head tied to the outermost region's pad where it is, below
            # the diffusion and round the row's end.
            outer = own[end][0] if end == 0 else own[end][-1]
            down = Rect(outer.x0, pad.y0, outer.x1, outer.y1)
            across = Rect(min(outer.x0, pad.x0), pad.y0, max(outer.x1, pad.x1), pad.y1)
            shapes += [Shape("m1", down, net), Shape("m1", across, net)]
            continue
        centre = tech.snap_down((x0 + x1) // 2)
        width = d.strap_widths["m1"]
        strap = Rect(centre - width // 2, bottom, centre - width // 2 + width, pad.y1)
        terminals.append(Terminal(net, "gate", strap, matched))
    if tech.has("npc"):
        # One cut over all the contacts on poly, which would otherwise be
        # too close together; in half a symmetric row, reaching the axis
        # if it would be too close to its mirror image (npc.2).
        enclosure = tech.enclosure("npc", "contact").sides
        npc = Rect.bounding(head_contacts).grown(enclosure)
        if axis is not None and 2 * (x - npc.x1) < tech.space("npc"):
            npc = Rect(npc.x0, npc.y0, max(npc.x1, x), npc.y1)
        shapes.append(Shape("npc", npc))
    # S/D straps start at their contacts; they reach the top later.
    top = max(g.width for g in groups) + endcap
    terminals = [
        dataclasses.replace(t, strap=Rect(t.strap.x0, t.strap.y0, t.strap.x1, top))
        if t.side == "sd"
        else dataclasses.replace(
            t, strap=Rect(t.strap.x0, bottom, t.strap.x1, t.strap.y1)
        )
        for k, t in enumerate(terminals)
        if k not in dropped
    ]
    return Row(
        shapes=shapes,
        terminals=terminals,
        bottom=bottom,
        top=top,
        active=Rect.bounding(active),
        kind="nmos" if polarity == circuit_pb2.NMOS else "pmos",
        fingers=fingers,
        end=butts[-1].x1 if butts and butts[-1].x0 == x else x,
        dummies=row_dummies,
        butts=butts,
    )


def _head_contact_top(
    tech: Tech, d: Dimensions, widths: set[int], matched: Dimensions | None = None
) -> int:
    """The top of the heads' contacts, below the diffusion: far enough from
    it for the rules between poly contacts and diffusion, including the
    clearance from p+ implant enclosing the diffusion, and from the
    lowest contacts and straps of source and drain regions `widths` tall,
    which a head reaches under where it spans several gates. Narrow fingers
    have them close to the diffusion's edge (on GF180MCU, fingers 0.36 um
    wide put a head's contacts 0.24 um from theirs; CO.2a needs 0.25). In a
    row with a matched group, whose straps are `matched`, far enough for a
    matched head's straps and a matched region's, which reach furthest."""
    if matched is not None:
        d = matched
    poly_contact = tech.enclosure("poly", "contact")
    below = max(
        tech.rules.mos.poly_contact_to_diff_nm,
        tech.drawn_space("poly", "diff") + poly_contact.sides,
    )
    if clearance := tech.rules.mos.poly_contact_to_pplus_nm:
        below = max(below, clearance + tech.enclosure("pplus", "diff").sides)
    # The head's shapes with its contacts' top at y = 0, of one row of
    # contacts and of two (`_head`), whose pads reach up past their top
    # contacts by as much as their straps ask, which differs, and the
    # lowest source or drain shapes, by layer.
    tops: dict[str, int] = {}
    for cuts in (1, 2):
        head, _ = _head(tech, d, "", 0, 1, 0, matched is not None, cuts)
        for shape in head:
            tops[shape.layer] = max(tops.get(shape.layer, shape.rect.y1), shape.rect.y1)
    spaces = {layer: tech.drawn_space(layer) for layer in d.straps}
    spaces["contact"] = tech.cut("contact").space_nm
    for width in widths:
        contacts = _contact_column(tech, 0, width, d, "")
        straps, _ = _strap_stack(
            tech, contacts, d, "", vertical=True, matched=matched is not None
        )
        bottoms: dict[str, int] = {}
        for shape in contacts + straps:
            y = shape.rect.y0
            bottoms[shape.layer] = min(bottoms.get(shape.layer, y), y)
        for layer, space in spaces.items():
            below = max(below, tops[layer] + space - bottoms[layer])
    return -tech.snap_up(below)


def _span(group: Group, d: Dimensions) -> int:
    """The length of a group's gates and the regions between them."""
    return group.fingers * group.length + (group.fingers - 1) * d.shared


def step_room(tech: Tech, d: Dimensions) -> int:
    """The least length of a region stepped between groups of two widths
    (`_stepped`): the wider group's end region, as long as at a diffusion's
    end (`Dimensions.end`, which keeps the diffusion's extension past a
    gate, SKY130's poly.7 and GF180MCU's DF.6), and poly's space to
    diffusion beyond it to the narrower gate, whose end cap stands beside
    the step (SKY130's poly.4, GF180MCU's PL.5b), both at the drawn
    figures (`Tech.relaxed_step_end`, `Tech.drawn_space`: GF180MCU's
    DFM.11 and DFM.8)."""
    return tech.snap_up(tech.relaxed_step_end(d.end) + tech.drawn_space("poly", "diff"))


def _stepped(
    tech: Tech, d: Dimensions, x: int, spacing: int, left: int, right: int
) -> tuple[int, int, list[Rect]]:
    """A region shared between a group of fingers `left` nm wide, whose
    last gate ends at `x`, and one of fingers `right` nm wide: its length,
    `spacing` or `step_room`, the longer; the x of its contacts' column;
    and its diffusion, the wider group's end region, as at a diffusion's
    end, with the column in it as there, and the narrower width across the
    whole region, which a finger of either group's measures its run by
    (fingers.py)."""
    length = max(spacing, step_room(tech, d))
    narrow = Rect(x, 0, x + length, min(left, right))
    # The wider gate stands its end region from the step, lengthened as
    # GF180MCU's DFM.11 asks, its contacts' column where a diffusion's end
    # puts them, the least end from the gate.
    end = tech.relaxed_step_end(d.end)
    if left > right:
        column = x + d.end - d.diff_sides - d.contact // 2
        wide = Rect(x, 0, x + end, left)
    else:
        column = x + length - d.end + d.diff_sides + d.contact // 2
        wide = Rect(x + length - end, 0, x + length, right)
    return length, column, [wide, narrow]


def _head_spacing(
    tech: Tech, d: Dimensions, m: Dimensions, a: Group, b: Group | None, spacing: int
) -> int:
    """The length of the region shared by groups `a` and `b`, of a row whose
    straps are `d` and its matched groups' `m`: enough for their heads to be
    apart, if they are on different gate nets, their poly and, where either
    is matched, their straps. Without `b`, `a` and its own mirror image."""
    if b is not None and a.mosfet.g == b.mosfet.g:
        return spacing
    other = a if b is None else b
    need = (
        tech.space("poly")
        + _overhang(tech, m if a.matched else d, a)
        + _overhang(tech, m if other.matched else d, other)
    )
    if a.matched or other.matched:
        for layer in d.straps:
            need = max(
                need,
                tech.drawn_space(layer)
                + _strap_overhang(tech, d, m, a, layer)
                + _strap_overhang(tech, d, m, other, layer),
            )
    need = -(-need // (2 * tech.grid)) * 2 * tech.grid
    return max(spacing, need)


def _overhang(tech: Tech, d: Dimensions, group: Group) -> int:
    """How far a group's head reaches past its outer gates."""
    enclosure = tech.enclosure("poly", "contact")
    head = d.contact + 2 * enclosure.ends
    return max(0, tech.snap_up((head - _span(group, d) + 1) // 2))


def _strap_overhang(
    tech: Tech, d: Dimensions, m: Dimensions, group: Group, layer: str
) -> int:
    """How far a group's head's strap on `layer` reaches past its outer
    gates, its straps `m` if it is matched, else `d`, as `_head` draws them,
    a grid step more for where the head's middle snaps to."""
    own = m if group.matched else d
    span = _span(group, own)
    shapes, _ = _head(tech, own, "", 0, span, 0, group.matched)
    rects = [s.rect for s in shapes if s.layer == layer]
    reach = max(max(-r.x0 for r in rects), max(r.x1 - span for r in rects))
    return max(0, reach + tech.grid)


def _sd(
    tech: Tech,
    shapes: list[Shape],
    terminals: list[Terminal],
    d: Dimensions,
    column: int,
    width: int,
    net: str,
    matched: bool = False,
) -> None:
    """A source or drain region's contacts and strap, centred on `column`,
    a matched transistor's if `matched` (`_strap_stack`)."""
    contacts = _contact_column(tech, column, width, d, net)
    shapes.extend(contacts)
    stack, pad = _strap_stack(tech, contacts, d, net, vertical=True, matched=matched)
    shapes.extend(stack)
    terminals.append(Terminal(net, "sd", pad, matched))


def _regions_diff(active: list[Rect], shapes: list[Shape]) -> list[Shape]:
    """The diffusion of source and drain regions: each diffusion rectangle
    minus the gates' channels, with the net of the contacts in it."""
    channels = [s.rect for s in shapes if s.layer == "diff"]
    contacts = [s for s in shapes if s.layer == "contact"]
    out: list[Shape] = []
    for rect in active:
        cuts = sorted(c for c in channels if c.x0 >= rect.x0 and c.x1 <= rect.x1)
        x = rect.x0
        for channel in cuts + [Rect(rect.x1, rect.y0, rect.x1 + 1, rect.y1)]:
            if channel.x0 > x:
                region = Rect(x, rect.y0, channel.x0, rect.y1)
                nets = {c.net for c in contacts if region.overlaps(c.rect)}
                if len(nets) != 1:
                    raise MosError(f"diffusion region {region} has nets {nets}")
                out.append(Shape("diff", region, nets.pop()))
            x = channel.x1
    return out


def _head(
    tech: Tech,
    d: Dimensions,
    net: str,
    x0: int,
    x1: int,
    contact_top: int,
    matched: bool = False,
    cuts: int = 2,
) -> tuple[list[Shape], Rect]:
    """A poly head joining gates from x0 to x1 below the diffusion, with
    contacts and the conductors up to an "m1" pad, a matched transistor's if
    `matched` (`_strap_stack`). Returns the shapes and the pad. Each cut of
    the head, its contacts and those between its straps, is `cuts` cuts at
    least: where its gates' span holds fewer contacts in a row, a second
    row stands below the first, the head reaching down for it, so that a
    head makes no connection by one cut; a net stated to keep single cuts
    (`Layout.single_cuts`) passes one."""
    enclosure = tech.enclosure("poly", "contact")
    contact = d.contact
    centre = tech.snap_down((x0 + x1) // 2)
    length = max(x1 - x0 - 2 * enclosure.ends, contact)
    region = Rect(
        centre - length // 2,
        contact_top - contact,
        centre - length // 2 + length,
        contact_top,
    )
    contacts = primitives.cuts(tech, "contact", region, net)
    if len(contacts) < cuts:
        tall = cuts * contact + (cuts - 1) * tech.cut("contact").space_nm
        region = Rect(region.x0, contact_top - tall, region.x1, contact_top)
        contacts = primitives.cuts(tech, "contact", region, net)
    box = Rect.bounding(c.rect for c in contacts)
    head = Rect(
        min(x0, box.x0 - enclosure.ends),
        box.y0 - enclosure.sides,
        max(x1, box.x1 + enclosure.ends),
        box.y1 + enclosure.sides,
    )
    shapes = [Shape("poly", head, net), *contacts]
    stack, pad = _strap_stack(
        tech, contacts, d, net, vertical=False, matched=matched, least=cuts
    )
    shapes.extend(stack)
    return shapes, pad


def tap_row(
    tech: Tech,
    kind: str,
    net: str,
    x0: int,
    x1: int,
    rail_width: int = 0,
    contact_rows: int = 1,
    array_across: bool = False,
    height: int = 0,
) -> Row:
    """A tap from x0 to x1, from y = 0, with `contact_rows` rows of
    contacts along it and a rail on the conductors up to "m1": `rail_width`
    tall, about the tap's middle, where it states one (at least the least
    that it draws, an even number of grid steps, as a wire that continues
    it is centred on the rail's middle), else the least that holds its
    contacts and a via's pad either way. The contacts keep their space,
    and their array space both ways where the PDK has an array rule
    (GF180MCU's CO.2b) and the rows and the columns at that space are both
    as many as it counts; where the rows are that many and the columns are
    only at the contacts' space, the columns are one fewer, at that space,
    no array. The tap is as tall as holds the rows so spaced and its
    enclosure of them, or its least width where that is more. With
    `array_across`, where the rows are as many as an array counts, the
    contacts keep the array's space both ways, however long the tap: a
    guard ring's column (`tap_column`) keeps one geometry across along all
    its spans, short or long, so that it is as wide in each as where it
    stands, and its contacts, which may join its tap rows' in one array as
    the PDK's deck reads one, keep the array's space along it too. The tap
    is at least `height` tall, a tap of a width (`Taps.width`), its rows of
    contacts in its middle."""
    if contact_rows < 1:
        raise MosError(
            f"tap {net}: {contact_rows} rows of contacts; a tap has one or more"
        )
    cut = tech.cut("contact")
    contact = cut.size_nm
    enclosure = tech.enclosure("tap", "contact")
    space = cut.space_nm
    arrayed = bool(cut.array_space_nm) and contact_rows >= cut.array_cuts
    forced = arrayed and array_across
    across = cut.array_space_nm if forced else space
    inner_x0, inner_x1 = x0 + enclosure.ends, x1 - enclosure.ends
    if (
        arrayed
        and not forced
        and primitives.cut_count(tech, "contact", inner_x1 - inner_x0) >= cut.array_cuts
    ):
        pitch = contact + cut.array_space_nm
        if (inner_x1 - inner_x0 + cut.array_space_nm) // pitch >= cut.array_cuts:
            space = across = cut.array_space_nm
        else:
            # Room for an array's columns at the contacts' space alone: as
            # many as stay short of one, as many contacts as the array's
            # space would draw, in a tap less tall.
            columns = cut.array_cuts - 1
            wide = columns * contact + (columns - 1) * space
            inner_x0 = tech.snap_down((inner_x0 + inner_x1 - wide) // 2)
            inner_x1 = inner_x0 + wide
    span = contact_rows * contact + (contact_rows - 1) * across
    height = tech.snap_up(max(tech.width("tap"), span + 2 * enclosure.sides, height))
    tap = Rect(x0, 0, x1, height)
    region = Rect(
        tech.snap_down(inner_x0),
        tech.snap_down((height - span) // 2),
        tech.snap_down(inner_x1),
        tech.snap_down((height - span) // 2) + span,
    )
    contacts = primitives.cuts(
        tech,
        "contact",
        region,
        net,
        primitives.ring_space(tech, contact_rows) if forced else None,
    )
    d = dimensions(tech, tech.width("poly"))
    stack, rail = _strap_stack(tech, contacts, d, net, vertical=False)
    shapes = [Shape("tap", tap, net), *contacts, *stack]
    # Rails on every strap layer from end to end of the tap. The "m1" rail
    # is tall enough to hold a via's pad either way round, so that columns
    # can join it anywhere.
    via1 = tech.cut_between("m1", tech.conductors[tech.conductors.index("m1") + 1])
    pad = via1.size_nm + 2 * tech.enclosure("m1", via1.name).ends
    shapes = [
        Shape(
            s.layer,
            Rect(min(s.rect.x0, x0), s.rect.y0, max(s.rect.x1, x1), s.rect.y1),
            net,
        )
        if s.layer in d.straps
        else s
        for s in shapes
    ]
    rail = Rect(min(rail.x0, x0), rail.y0, max(rail.x1, x1), rail.y1)
    if rail.height < pad:
        grow = tech.snap_up((pad - rail.height + 1) // 2)
        rail = rail.grown(0, grow)
        shapes = [s for s in shapes if s.layer != "m1"] + [Shape("m1", rail, net)]
    if rail_width:
        if rail_width < rail.height or rail_width % (2 * tech.grid):
            raise MosError(
                f"tap {net}: a rail_width of {rail_width} nm; a rail is at least "
                f"{rail.height} nm tall, the least that holds its contacts and a "
                f"via's pad either way, and an even number of {tech.name}'s {tech.grid} nm grid "
                "steps, as a wire that continues it is centred on its middle"
            )
        below = tech.snap_down((rail_width - rail.height) // 2)
        rail = Rect(rail.x0, rail.y0 - below, rail.x1, rail.y0 - below + rail_width)
        shapes = [s for s in shapes if s.layer != "m1"] + [Shape("m1", rail, net)]
    shapes = _strip_cuts(tech, shapes, d.straps, net)
    bottom = min(s.rect.y0 for s in shapes)
    top = max(s.rect.y1 for s in shapes)
    return Row(
        shapes=shapes,
        terminals=[],
        bottom=bottom,
        top=top,
        active=tap,
        kind=kind,
        net=net,
        rail=rail,
        contact_rows=contact_rows,
    )


def contact_rows_within(tech: Tech, width: int) -> int:
    """How many rows of contacts a tap `width` wide holds, one at least: as
    many as its enclosure of them leaves room for at the array's space,
    where the PDK has an array rule and they are as many as it counts, so
    that a tap row or a ring's column of them, whatever its length, is no
    taller (`tap_row`)."""
    cut = tech.cut("contact")
    sides = tech.enclosure("tap", "contact").sides
    rows = 1
    while True:
        more = rows + 1
        space = (
            cut.array_space_nm
            if cut.array_space_nm and more >= cut.array_cuts
            else cut.space_nm
        )
        if more * cut.size_nm + (more - 1) * space + 2 * sides > width:
            return rows
        rows = more


def tap_column(
    tech: Tech,
    kind: str,
    net: str,
    x0: int,
    reach: Mapping[str, tuple[int, int]],
    spans: Sequence[tuple[int, int]],
    rail_width: int = 0,
    contact_rows: int = 1,
    width: int = 0,
) -> list[Shape]:
    """A guard ring's column of taps: a tap row (`tap_row`) turned upright,
    its tap from x0 as wide as a tap row of `contact_rows` and at least
    `width` is tall, with
    its contacts and the strap stack over them in each of `spans` (bottom
    and top, from which a tap row's contacts keep its enclosure), none
    where a span is too short for one, and its tap and each conductor over
    it, by layer, from the bottom to the top that `reach` gives, so that
    they join the ring's tap rows at its corners. `rail_width` is the
    column's rail's, across it, as a tap row's height. Every span is drawn
    at one geometry across, the array's space where its rows are as many as
    an array counts (`tap_row`'s `array_across`), and a span that isn't is
    an error. Where the array's space across needs a taller rail than its
    tap rows' `rail_width`, as a short tap row's contacts keep the
    contacts' space, the column's is the least that it needs."""
    least = _least_tap(tech)
    cut = tech.cut("contact")
    arrayed = bool(cut.array_space_nm) and contact_rows >= cut.array_cuts
    own = tap_row(tech, kind, net, 0, least, 0, contact_rows, arrayed, width).rail
    assert own is not None
    if rail_width < own.height:
        rail_width = 0
    pieces = [
        tap_row(tech, kind, net, lo, hi, rail_width, contact_rows, arrayed, width)
        for lo, hi in spans
        if hi - lo >= least
    ]
    template = tap_row(
        tech, kind, net, 0, least, rail_width, contact_rows, arrayed, width
    )

    def upright(r: Rect) -> Rect:
        return Rect(x0 + r.y0, r.x0, x0 + r.y1, r.x1)

    def extents(row: Row) -> dict[str, tuple[int, int]]:
        out: dict[str, tuple[int, int]] = {}
        for shape in row.shapes:
            if not tech.is_cut(shape.layer):
                rect = upright(shape.rect)
                lo, hi = out.get(shape.layer, (rect.x0, rect.x1))
                out[shape.layer] = (min(lo, rect.x0), max(hi, rect.x1))
        return out

    # One geometry across for every span, which placement measured.
    across = extents(template)
    for piece in pieces:
        if extents(piece) != across:
            raise MosError(
                f"tap {net}: a guard ring's column of {contact_rows} rows of "
                f"contacts is {extents(piece)} across in one span and "
                f"{across} where it stands"
            )
    shapes = [
        Shape(shape.layer, upright(shape.rect), net)
        for piece in pieces
        for shape in piece.shapes
        if tech.is_cut(shape.layer)
    ]
    for layer, (lo, hi) in across.items():
        if layer in reach:
            bottom, top = reach[layer]
            shapes.append(Shape(layer, Rect(lo, bottom, hi, top), net))
    return shapes


def _least_tap(tech: Tech) -> int:
    """The least length of a tap that holds a contact, by its enclosure."""
    return tech.cut("contact").size_nm + 2 * tech.enclosure("tap", "contact").ends


def _strip_cuts(
    tech: Tech, shapes: list[Shape], straps: tuple[str, ...], net: str
) -> list[Shape]:
    """A tap's `shapes` with as many cuts between each two of its strap
    layers as fit along the strips that run from end to end of it, in the
    rows of the cuts that its contacts' strap stack put there, where more
    fit than that stack's, all its rows counted: SKY130's x.18, redundant
    cuts, "recommended at any IP level", which a strap over one contact,
    as a short tap has, would leave a single mcon. Where no more fit, the
    stack's stay as they are."""
    for lower, upper in zip(straps, straps[1:]):
        cut = tech.cut_between(lower, upper).name
        cuts = [s for s in shapes if s.layer == cut]
        (low,) = [s.rect for s in shapes if s.layer == lower]
        (high,) = [s.rect for s in shapes if s.layer == upper]
        ends = max(tech.enclosure(lower, cut).ends, tech.enclosure(upper, cut).ends)
        row = Rect.bounding(c.rect for c in cuts)
        region = Rect(
            tech.snap_up(max(low.x0, high.x0) + ends),
            row.y0,
            tech.snap_down(min(low.x1, high.x1) - ends),
            row.y1,
        )
        filled = primitives.cuts(tech, cut, region, net)
        if len(filled) <= len(cuts):
            continue
        shapes = [s for s in shapes if s.layer != cut] + filled
    return shapes
