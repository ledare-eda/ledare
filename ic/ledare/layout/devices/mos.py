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

The rows are drawn in Rust, by the crate `devices` (mos.rs), which this
module calls through ic.ledare.layout._core with the rules that its `Tech`
holds and the rows' figures that the layout keeps at the least
(`Tech.least_rows`), proposals/done/rows_in_rust.md, step 7: it converts the
arguments and makes Python's values of what the Rust returns.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import _core
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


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
        """The nets of the source and drain regions, left to right (as
        mos.rs's `Group::region` reads them)."""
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
    return Group("", _mosfet(_core.dummy(end, net, fingers)), fingers, dummy=True)


def _mosfet(
    found: tuple[str, str, str, str, str, str, int, int, int, int, int],
) -> circuit_pb2.Mosfet:
    """The MOSFET that the Rust returned as its fields."""
    d, g, s, b, cell, device_class, polarity, width, length, fingers, m = found
    return circuit_pb2.Mosfet(
        d=d,
        g=g,
        s=s,
        b=b,
        cell=cell,
        device_class=device_class,
        polarity=circuit_pb2.Polarity.Name(polarity),
        finger_width_nm=width,
        length_nm=length,
        fingers=fingers,
        multiplier=m,
    )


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
    return _core.shares(a, b, mark)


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


def _dimensions(
    found: tuple[
        int,
        int,
        int,
        int,
        list[str],
        list[tuple[str, int]],
        int,
        int,
        int,
        list[tuple[str, int]],
    ],
) -> Dimensions:
    """The `Dimensions` that the Rust returned as its fields."""
    contact, to_gate, sides, ends, straps, widths, shared, end, gap, room = found
    return Dimensions(
        contact=contact,
        contact_to_gate=to_gate,
        diff_sides=sides,
        diff_ends=ends,
        straps=tuple(straps),
        strap_widths=dict(widths),
        shared=shared,
        end=end,
        gap=gap,
        room=dict(room),
    )


def dimensions(tech: Tech, length: int) -> Dimensions:
    """The pitches of rows of gates `length` long."""
    found = _core.dimensions(tech._core, tech.least_rows, MosError, length)
    return _dimensions(found)


def butted_dimensions(tech: Tech, d: Dimensions) -> Dimensions:
    """`d`, of a butted row (`mos_row`'s `butted`): every contact on its
    diffusion, which its taps butt, within it by the PDK's figure for a
    butted tap's contacts on every side, as GF180MCU's deck holds CO.5a and
    CO.5b of every contact on butted COMP, and so a diffusion's end as long
    as holds its column so. A MosError where the PDK gives no rules for
    butted taps."""
    return _dimensions(_core.butted_dimensions(tech._core, MosError, d))


def butted_region(tech: Tech, d: Dimensions) -> int:
    """How long a butted row's outer region is, from its end gate to the
    butting edge, the row's dimensions `d` (`butted_dimensions`)."""
    return _core.butted_region(tech._core, MosError, d)


def _shape(layer: str, x0: int, y0: int, x1: int, y1: int, net: str) -> Shape:
    return Shape(layer, Rect(x0, y0, x1, y1), net)


def _row(
    found: tuple[
        list[tuple[str, int, int, int, int, str]],
        list[tuple[str, str, tuple[int, int, int, int], bool]],
        tuple[int, int],
        tuple[int, int, int, int],
        str,
        str,
        tuple[int, int, int, int] | None,
        int,
        list[tuple[str, int]],
        list[
            tuple[
                int | None,
                tuple[str, str, str, str, str, str, int, int, int, int, int] | None,
            ]
        ],
        int,
        list[tuple[int, int, int, int]],
    ],
    groups: Sequence[Group] = (),
) -> Row:
    """The `Row` that the Rust returned as its fields: a dummy group that it
    was given by its index among `groups`, whose MOSFET it keeps."""
    shapes, terminals, (bottom, top), active, kind, net, rail, rows = found[:8]
    fingers, made, end, butts = found[8:]
    return Row(
        shapes=[_shape(*shape) for shape in shapes],
        terminals=[
            Terminal(net, side, Rect(*strap), matched)
            for net, side, strap, matched in terminals
        ],
        bottom=bottom,
        top=top,
        active=Rect(*active),
        kind=kind,
        net=net,
        rail=None if rail is None else Rect(*rail),
        contact_rows=rows,
        fingers=dict(fingers),
        dummies=[_dummy(groups, index, mosfet) for index, mosfet in made],
        end=end,
        butts=[Rect(*butt) for butt in butts],
    )


def _dummy(
    groups: Sequence[Group],
    index: int | None,
    mosfet: tuple[str, str, str, str, str, str, int, int, int, int, int] | None,
) -> circuit_pb2.Mosfet:
    """A row's dummy group's MOSFET: the caller's, of a group that it was
    given, by its `index`, else the one that the Rust made."""
    if index is not None:
        return groups[index].mosfet
    assert mosfet is not None
    return _mosfet(mosfet)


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
    found = _core.mos_row(
        tech._core,
        tech.least_rows,
        MosError,
        groups,
        axis,
        join,
        clearance,
        dummies,
        single,
        marks,
        butted,
        # The widths in the order in which a set of them iterates, which
        # says the first too narrow for its contacts.
        list({g.width for g in groups}),
    )
    return _row(found, groups)


def step_room(tech: Tech, d: Dimensions) -> int:
    """The least length of a region stepped between groups of two widths
    (`_stepped`): the wider group's end region, as long as at a diffusion's
    end (`Dimensions.end`, which keeps the diffusion's extension past a
    gate, SKY130's poly.7 and GF180MCU's DF.6), and poly's space to
    diffusion beyond it to the narrower gate, whose end cap stands beside
    the step (SKY130's poly.4, GF180MCU's PL.5b), both at the drawn
    figures (`Tech.relaxed_step_end`, `Tech.drawn_space`: GF180MCU's
    DFM.11 and DFM.8)."""
    return _core.step_room(tech._core, tech.least_rows, d)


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
    found = _core.tap_row(
        tech._core,
        tech.least_rows,
        MosError,
        kind,
        net,
        x0,
        x1,
        rail_width,
        contact_rows,
        array_across,
        height,
    )
    return _row(found)


def contact_rows_within(tech: Tech, width: int) -> int:
    """How many rows of contacts a tap `width` wide holds, one at least: as
    many as its enclosure of them leaves room for at the array's space,
    where the PDK has an array rule and they are as many as it counts, so
    that a tap row or a ring's column of them, whatever its length, is no
    taller (`tap_row`)."""
    return _core.contact_rows_within(tech._core, width)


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
    found = _core.tap_column(
        tech._core,
        tech.least_rows,
        MosError,
        kind,
        net,
        x0,
        reach,
        list(spans),
        rail_width,
        contact_rows,
        width,
    )
    return [_shape(*shape) for shape in found]
