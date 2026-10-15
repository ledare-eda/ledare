"""Transistors in rows, from a picture, routed by net.

A picture lists rows from the top of the layout down:

    tap vdd
    M7 M5 | M6 M8
    M9    | M10
    M3    | M4
    M1    | M2
    M0    | M0
    tap vss

* A row of transistors names schematic devices, left to right. A device's
  fingers (fingers x multiplier) are split evenly between all its names in
  the picture. Neighbouring groups share diffusion where they can: each is
  turned to put the same net at the ends that meet.
* `|` is the axis of a symmetric layout: the right half is the mirror image
  of the left, and names at mirrored places are pairs of one size, or the
  same device. Mirroring maps each net to its image (M1's drain to M2's, ...).
  `Layout.rows` checks them against the schematic's symmetric and matched
  pairs (see `Layout._check_pairs`).
* `tap <net>` is a row of taps: substrate taps for the NMOS rows' bulk net,
  or well taps for the PMOS rows' bulk net. Every transistor row needs a
  tap row of its bulk net within the PDK's latch-up distance, with no rows
  between them that are in a well if it isn't, or not in its well if it
  is; and a well tap row needs a PMOS row in its well. The rows in a well
  share a bulk net, as do those outside wells, on the substrate.

Each transistor row has its sources and drains on one side and its gates
on the other; the rows are turned so that nets meet in as few places as
possible while the straps in each channel can be ordered. Between rows are
channels of horizontal "m2" tracks; each net's straps run on "m1" from its
terminals to its track, or straight to the rail of a tap row next to the
channel. A net in more than one place, and every port, gets a vertical
"m3" column joining its tracks and rails; a port's column runs over the
whole height of the cell and is its pin, so that a block placing this one
can reach it from "m4" anywhere along it.

In a symmetric layout, each net is routed as its mirror image is. A net
with terminals on both sides of the axis whose image is another net (the
outputs of a cross-coupled latch) is routed on each side apart, to a
column on that side, and the two nets cross in the channel above the
rows, on four "m2" tracks: one steps up from the lowest to the next just
short of the axis and crosses it there, the other does the same turned
half a turn, down from the highest. Each side's column meets the tracks
its image's does, and the lowest and highest tracks are mirror images.
"""

from __future__ import annotations

import itertools
from collections import defaultdict
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, primitives
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech, TechError


class RowsError(ValueError):
    """The picture can't be laid out as drawn."""


# --- The picture -------------------------------------------------------------


@dataclass(frozen=True)
class Line:
    """A row of the picture: `left` and, for a symmetric row, `right`
    names; or a tap row's net."""

    number: int
    left: tuple[str, ...] = ()
    right: tuple[str, ...] | None = None
    tap: str = ""


def parse(picture: str) -> list[Line]:
    """The rows of `picture`, from the top down."""
    lines: list[Line] = []
    for number, text in enumerate(picture.splitlines(), start=1):
        text = text.split("#", 1)[0].strip()
        if not text:
            continue
        words = text.split()
        if words[0] == "tap":
            if len(words) != 2:
                raise RowsError(f"line {number}: a tap row is `tap <net>`")
            lines.append(Line(number, tap=words[1]))
            continue
        if words.count("|") > 1:
            raise RowsError(f"line {number}: a row has at most one `|`")
        if "|" in words:
            axis = words.index("|")
            left, right = tuple(words[:axis]), tuple(words[axis + 1 :])
            if len(left) != len(right):
                raise RowsError(
                    f"line {number}: the two sides of `|` must have as many "
                    f"names ({len(left)} and {len(right)})"
                )
            if not left:
                raise RowsError(f"line {number}: a row needs transistors")
            lines.append(Line(number, left, right))
        else:
            lines.append(Line(number, tuple(words)))
    if not lines:
        raise RowsError("the picture has no rows")
    return lines


# --- Planning ----------------------------------------------------------------


@dataclass
class _MosRow:
    line: Line
    # The groups of the row, or of its left half if it is symmetric.
    groups: list[mos.Group]
    symmetric: bool
    # For a symmetric row, the groups of its right half before mirroring:
    # the left half's images, turned the same way.
    images: list[mos.Group] = field(default_factory=list)
    # Sources and drains up (True) or down.
    up: bool = True


@dataclass
class _TapRow:
    line: Line
    net: str
    kind: str  # "ptap" or "ntap"


_Row = _MosRow | _TapRow


@dataclass
class Rows:
    """The rows as laid out: shapes and pins, and a description."""

    shapes: list[Shape]
    pins: list[Pin]
    fingers: dict[str, int]
    description: str
    bbox: Rect


def images(lines: Sequence[Line]) -> dict[str, tuple[str, int]]:
    """Each device in a symmetric row, its mirror image under the axis (the
    device itself if it is on the axis), and the number of the first line
    that mirrors it."""
    found: dict[str, tuple[str, int]] = {}
    for line in lines:
        if line.right is None:
            continue
        for a, b in zip(line.left, reversed(line.right)):
            for x, y in ((a, b), (b, a)):
                known, _ = found.setdefault(x, (y, line.number))
                if known != y:
                    raise RowsError(
                        f"line {line.number}: {x} is mirrored to both {known} and {y}"
                    )
    return found


def _mirror_map(
    lines: Sequence[Line], devices: Mapping[str, circuit_pb2.Mosfet]
) -> tuple[dict[str, str], dict[str, str]]:
    """The device and net images under the axis, from the symmetric rows."""
    device_image = {device: image for device, (image, _) in images(lines).items()}
    for name in device_image:
        if name not in devices:
            raise RowsError(f"{name} is not a MOSFET of the schematic")
    candidates: dict[str, set[str]] = defaultdict(set)
    for a, b in sorted(device_image.items()):
        ma, mb = devices[a], devices[b]
        size = (ma.cell, ma.finger_width_nm, ma.length_nm, ma.fingers, ma.multiplier)
        other = (mb.cell, mb.finger_width_nm, mb.length_nm, mb.fingers, mb.multiplier)
        if size != other:
            raise RowsError(f"{a} and {b} are mirror images but differ in size")
        for terminal in ("d", "g", "s", "b"):
            candidates[getattr(ma, terminal)].add(getattr(mb, terminal))
    # A net whose terminals mirror to more than one net (a current mirror's
    # gates, whose diode is on one side) has no image, and neither have the
    # nets it would mirror to: they are routed as they come.
    lost = {net for net, images in candidates.items() if len(images) > 1}
    for net in list(lost):
        lost |= candidates[net]
    net_image = {
        net: images.pop()
        for net, images in candidates.items()
        if net not in lost and not images & lost
    }
    return device_image, net_image


def _flips(groups: list[mos.Group], axis_net: str | None) -> list[mos.Group]:
    """`groups`, each turned to share diffusion with its neighbours as
    often as possible. If `axis_net` is given, the last group's right end
    prefers it (to share diffusion across the axis)."""
    options = [[g, g.flip()] for g in groups]
    # best[i][k]: (shares, choices) for groups[:i+1] with option k last.
    best: list[list[tuple[int, list[int]]]] = [[(0, [0]), (-1, [1])]]
    for i in range(1, len(groups)):
        row = []
        for k in (0, 1):
            candidates = []
            for j in (0, 1):
                score, choices = best[i - 1][j]
                previous, current = options[i - 1][j], options[i][k]
                shares = (
                    previous.regions[-1] == current.regions[0]
                    and previous.width == current.width
                )
                # Prefer unflipped groups when it makes no difference.
                candidates.append((score + 2 * shares - k, choices + [k]))
            row.append(max(candidates, key=lambda c: c[0]))
        best.append(row)
    final = []
    for k in (0, 1):
        score, choices = best[-1][k]
        if axis_net is not None and options[-1][k].regions[-1] == axis_net:
            score += 2
        final.append((score, choices))
    _, choices = max(final, key=lambda c: c[0])
    return [options[i][k] for i, k in enumerate(choices)]


def _plan(
    lines: Sequence[Line],
    devices: Mapping[str, circuit_pb2.Mosfet],
    net_image: Mapping[str, str],
    device_image: Mapping[str, str],
) -> list[_Row]:
    """The rows, bottom up, with their groups."""
    counts: dict[str, int] = defaultdict(int)
    for line in lines:
        for name in line.left + (line.right or ()):
            counts[name] += 1
    for name in counts:
        if name not in devices:
            raise RowsError(f"{name} is not a MOSFET of the schematic")
    fingers: dict[str, int] = {}
    for name, count in counts.items():
        m = devices[name]
        total = m.fingers * m.multiplier
        if total % count:
            raise RowsError(
                f"{name} has {total} fingers, which can't be split evenly between "
                f"its {count} places in the picture"
            )
        fingers[name] = total // count
        if m.device_class != "core":
            raise RowsError(
                f"{name} is a {m.device_class} device; rows only draw core devices"
            )
    rows: list[_Row] = []
    for line in reversed(lines):
        if line.tap:
            rows.append(_TapRow(line, line.tap, kind=""))
            continue
        groups = [mos.Group(n, devices[n], fingers[n]) for n in line.left]
        symmetric = line.right is not None
        axis_net = None
        if symmetric:
            # The last group's right end can share diffusion across the
            # axis if its net is its own image.
            last = groups[-1].mosfet
            for net in (last.s, last.d):
                if net_image.get(net) == net:
                    axis_net = net
                    break
        groups = _flips(groups, axis_net)
        images: list[mos.Group] = []
        if symmetric:
            for g in groups:
                image = device_image[g.device]
                if fingers[image] != g.fingers:
                    raise RowsError(
                        f"line {line.number}: {g.device} and {image} are mirror "
                        f"images but have {g.fingers} and {fingers[image]} fingers "
                        "per place"
                    )
                images.append(mos.Group(image, devices[image], g.fingers, g.flipped))
        rows.append(_MosRow(line, groups, symmetric, images))
    # Tap kinds from the bulk nets of the transistor rows.
    for row in rows:
        if isinstance(row, _TapRow):
            kinds = {
                "ptap" if g.mosfet.polarity == circuit_pb2.NMOS else "ntap"
                for other in rows
                if isinstance(other, _MosRow)
                for g in other.groups
                if g.mosfet.b == row.net
            }
            if len(kinds) != 1:
                raise RowsError(
                    f"line {row.line.number}: tap {row.net} must be the bulk of "
                    "NMOS or of PMOS transistors in the rows"
                )
            row.kind = kinds.pop()
    # A well's taps are for the PMOS rows in it.
    kinds = [row.kind if isinstance(row, _TapRow) else _kind(row) for row in rows]
    for i, row in enumerate(rows):
        if isinstance(row, _TapRow) and row.kind == "ntap":
            j, k = i, i
            while j > 0 and _in_well(kinds[j - 1]):
                j -= 1
            while k < len(rows) - 1 and _in_well(kinds[k + 1]):
                k += 1
            if "pmos" not in kinds[j : k + 1]:
                raise RowsError(
                    f"line {row.line.number}: tap {row.net} is a well's tap, but "
                    "no PMOS row is in its well: put it next to one"
                )
    return rows


def _lost(rows: Sequence[_Row], image: Mapping[str, str]) -> set[str]:
    """The nets of mirrored rows that have no image."""
    return {
        net
        for row in rows
        if isinstance(row, _MosRow) and row.symmetric
        for net in set().union(*_sides(row))
        if net not in image
    }


def _kind(row: _MosRow) -> str:
    return "nmos" if row.groups[0].mosfet.polarity == circuit_pb2.NMOS else "pmos"


def _sides(row: _MosRow) -> tuple[set[str], set[str]]:
    """The nets of a row's sources and drains, and of its gates."""
    groups = row.groups + row.images
    sd = {net for g in groups for net in g.regions}
    gates = {g.mosfet.g for g in groups}
    return sd, gates


def _places(
    rows: Sequence[_Row], ups: Sequence[bool]
) -> dict[str, set[tuple[str, int]]]:
    """Where each net must be joined, for rows turned as `ups` says: the
    channels it is in (channel i is below row i), or the rails of its tap
    rows, which it reaches directly from the channels next to them."""
    places: dict[str, set[tuple[str, int]]] = defaultdict(set)
    rails: dict[int, str] = {
        i: row.net for i, row in enumerate(rows) if isinstance(row, _TapRow)
    }
    mos_rows = [(i, row) for i, row in enumerate(rows) if isinstance(row, _MosRow)]
    for (i, row), up in zip(mos_rows, ups):
        sd, gates = _sides(row)
        for nets, channel in ((sd, i + 1 if up else i), (gates, i if up else i + 1)):
            for net in nets:
                below, above = channel - 1, channel
                if rails.get(below) == net:
                    places[net].add(("rail", below))
                elif rails.get(above) == net:
                    places[net].add(("rail", above))
                else:
                    places[net].add(("channel", channel))
    for i, net in rails.items():
        places[net].add(("rail", i))
    return places


def _orientations(rows: Sequence[_Row]) -> list[tuple[bool, ...]]:
    """The ways to turn the transistor rows (sources and drains up or
    down, bottom up), those that join nets in the fewest places first."""
    count = sum(isinstance(row, _MosRow) for row in rows)
    if count > 12:
        raise RowsError("at most 12 rows of transistors")
    ways = list(itertools.product((True, False), repeat=count))
    return sorted(
        ways, key=lambda ups: sum(len(p) - 1 for p in _places(rows, ups).values())
    )


# --- Drawing -----------------------------------------------------------------


def _mirrored(shapes: list[Shape]) -> list[Shape]:
    out = []
    for shape in shapes:
        r = shape.rect
        out.append(Shape(shape.layer, Rect(-r.x1, r.y0, -r.x0, r.y1), shape.net))
    return out


def _unique(shapes: list[Shape]) -> list[Shape]:
    seen: set[Shape] = set()
    out = []
    for shape in shapes:
        if shape not in seen:
            seen.add(shape)
            out.append(shape)
    return out


def _build_mos(tech: Tech, row: _MosRow) -> mos.Row:
    """A transistor row, centred on x = 0, sources and drains up."""
    if not row.symmetric:
        built = mos.mos_row(tech, row.groups)
        shift = -tech.snap_down((built.active.x0 + built.active.x1) // 2)
        return _shifted(built, shift)
    # Each half from its own devices, the right one mirrored: the halves'
    # shapes are mirror images, with each half's own nets, where they share
    # diffusion alike (they may not where nets have no image). Across the
    # axis, the diffusion is shared if both halves end on one net, and the
    # heads are joined if both end on one gate net with as many groups on
    # their last head: a joined head is symmetric about the axis, so one
    # longer on one side would reach over the other side's other gates.
    last, image_last = row.groups[-1], row.images[-1]
    axis = (
        "shared"
        if last.regions[-1] == image_last.regions[-1] and last.width == image_last.width
        else "gap"
    )
    join = last.mosfet.g == image_last.mosfet.g and (
        _head_run(row.groups) == _head_run(row.images)
    )
    clearance = _routing(tech).axis
    halves = []
    for groups in (row.groups, row.images):
        half = mos.mos_row(tech, groups, axis=axis, join=join, clearance=clearance)
        halves.append(_shifted(half, -half.end))
    left, right = halves
    shapes = _unique(left.shapes + _mirrored(right.shapes))
    # Each half's nitride poly cut keeps apart from its own mirror image
    # (npc.2); where the halves differ, they may be too close to each other.
    cuts = [s.rect for s in shapes if s.layer == "npc"]
    if (
        len(cuts) == 2
        and not cuts[0].touches(cuts[1])
        and cuts[0].distance(cuts[1]) < tech.space("npc")
    ):
        shapes = [s for s in shapes if s.layer != "npc"]
        shapes.append(Shape("npc", Rect.bounding(cuts)))
    terminals = list(left.terminals)
    for t in right.terminals:
        r = t.strap
        mirrored = mos.Terminal(t.net, t.side, Rect(-r.x1, r.y0, -r.x0, r.y1))
        if mirrored not in terminals:
            terminals.append(mirrored)
    fingers: dict[str, int] = defaultdict(int)
    for half in halves:
        for device, count in half.fingers.items():
            fingers[device] += count
    active = Rect(
        min(left.active.x0, -right.active.x1),
        left.active.y0,
        max(left.active.x1, -right.active.x0),
        left.active.y1,
    )
    return mos.Row(
        shapes=shapes,
        terminals=terminals,
        bottom=min(left.bottom, right.bottom),
        top=max(left.top, right.top),
        active=active,
        kind=left.kind,
        fingers=dict(fingers),
    )


def _head_run(groups: Sequence[mos.Group]) -> int:
    """How many groups at the end of a row share the last one's head: as
    `mos.mos_row` joins them, neighbours that share diffusion and a gate
    net."""
    count = 1
    while count < len(groups):
        a, b = groups[-count - 1], groups[-count]
        if not (
            a.regions[-1] == b.regions[0]
            and a.width == b.width
            and a.mosfet.g == b.mosfet.g
        ):
            break
        count += 1
    return count


def _shifted(row: mos.Row, dx: int, dy: int = 0) -> mos.Row:
    return mos.Row(
        shapes=[Shape(s.layer, s.rect.moved(dx, dy), s.net) for s in row.shapes],
        terminals=[
            mos.Terminal(t.net, t.side, t.strap.moved(dx, dy)) for t in row.terminals
        ],
        bottom=row.bottom + dy,
        top=row.top + dy,
        active=row.active.moved(dx, dy),
        kind=row.kind,
        net=row.net,
        rail=row.rail.moved(dx, dy) if row.rail else None,
        fingers=row.fingers,
    )


def _turned(row: mos.Row) -> mos.Row:
    """`row` turned over (y to -y): sources and drains down."""

    def flip(r: Rect) -> Rect:
        return Rect(r.x0, -r.y1, r.x1, -r.y0)

    return mos.Row(
        shapes=[Shape(s.layer, flip(s.rect), s.net) for s in row.shapes],
        terminals=[mos.Terminal(t.net, t.side, flip(t.strap)) for t in row.terminals],
        bottom=-row.top,
        top=-row.bottom,
        active=flip(row.active),
        kind=row.kind,
        net=row.net,
        rail=flip(row.rail) if row.rail else None,
        fingers=row.fingers,
    )


@dataclass
class _Routing:
    """Dimensions of the routing between rows."""

    strap: int  # width of "m1" straps
    track: int  # width of "m2" tracks
    pitch: int  # between tracks' centres
    margin: int  # from a channel's edge to the nearest via's pad
    column: int  # width of "m3" columns
    column_pitch: int
    via1_m1: Rect  # pads around the origin
    via1_m2: Rect
    via2_m2: Rect
    # Straps closer than this (centre to centre) would touch.
    clearance: int
    # The space between tracks on one index.
    track_space: int
    # Straps of a net closer than this land on one via: their own would be
    # too close together.
    landing: int
    # The least length of a track, for the minimum area of "m2".
    min_track: int
    # How far from the axis a strap or column of a mirror pair must be, for
    # its track to keep clear of its image's on the same index.
    axis: int
    # How far from the axis two nets that cross it change tracks (the
    # middle of the step from one track to the next): far enough for the
    # other net's track there to end as far the other side of the axis,
    # clear of the step.
    jog: int
    # How far from the axis the columns of nets that cross it must be, for
    # a track that ends short of the other net's step to reach them.
    twist: int


def _routing(tech: Tech) -> _Routing:
    via1_m1 = primitives.via_pad(tech, "m1", "via1", horizontal=False)
    via1_m2 = primitives.via_pad(tech, "m2", "via1", horizontal=True)
    via2_m2 = primitives.via_pad(tech, "m2", "via2", horizontal=True)
    via2_m3 = primitives.via_pad(tech, "m3", "via2", horizontal=False)
    via3_m3 = primitives.via_pad(tech, "m3", "via3", horizontal=False)
    strap = mos.dimensions(tech, tech.width("poly")).strap_widths["m1"]
    track = _even(tech, max(tech.width("m2"), via1_m2.height, via2_m2.height))
    pad = max(via1_m1.height, via1_m2.height, via2_m2.height)
    pitch = _even(tech, max(track + tech.space("m2"), pad + tech.space("m1")))
    column = _even(tech, max(tech.width("m3"), via2_m3.width, via3_m3.width))
    clearance = max(strap, via1_m1.width) + tech.space("m1")
    via1 = tech.cut("via1")
    jog = track // 2 + tech.snap_up(-(-tech.space("m2") // 2))
    return _Routing(
        strap=strap,
        track=track,
        pitch=pitch,
        margin=tech.space("m1") + pad // 2,
        column=column,
        column_pitch=_even(tech, column + tech.space("m3")),
        via1_m1=via1_m1,
        via1_m2=via1_m2,
        via2_m2=via2_m2,
        clearance=clearance,
        track_space=tech.space("m2"),
        landing=max(clearance, via1.size_nm + via1.space_nm),
        min_track=_even(tech, -(-tech.area("m2") // track)) if tech.area("m2") else 0,
        axis=tech.snap_up(
            max(via1_m2.width, via2_m2.width) // 2 + -(-tech.space("m2") // 2)
        ),
        jog=jog,
        twist=tech.snap_up(
            jog + track // 2 + tech.space("m2") + max(via1_m2.width, via2_m2.width) // 2
        ),
    )


def _even(tech: Tech, value: int) -> int:
    """`value` rounded up to an even number of grid steps."""
    step = 2 * tech.grid
    return -(-value // step) * step


# A net, or the part of a net that a symmetric layout routes on one side of
# the axis ("L" or "R") or across it ("X"); "" for the whole net.
_Seg = tuple[str, str]


def _label(seg: _Seg) -> str:
    net, part = seg
    return f"{net}({part})" if part else net


@dataclass
class _Track:
    seg: _Seg
    x0: int
    x1: int
    index: int = -1


@dataclass
class _Twist:
    """Where two nets that are each other's mirror image cross the axis, on
    four tracks (see `_twist`): `rising` steps up from track `lower` to
    `lower + 1` just left of the axis and crosses it on the upper one, and
    `falling` steps down from track `upper + 1` to `upper` just right of
    it and crosses it on the lower one."""

    rising: str
    falling: str
    lower: int
    upper: int


@dataclass
class _Channel:
    """The tracks between two rows (or below the first, above the last)."""

    tracks: list[_Track] = field(default_factory=list)
    count: int = 0
    # Set when placed: the y of track 0's centre.
    y0: int = 0
    # In the channel above the rows: the crossings, above its other tracks.
    twists: list[_Twist] = field(default_factory=list)


def _assign_tracks(
    channel: int,
    intervals: dict[_Seg, tuple[int, int]],
    lower: Mapping[_Seg, list[int]],
    upper: Mapping[_Seg, list[int]],
    mate: Callable[[_Seg], _Seg],
    routing: _Routing,
) -> _Channel:
    """Puts each track of a channel on a track index, bottom up, so that
    the straps from the row below end below those of other nets from the
    row above where they would meet, mirror images share a track, and
    tracks on one index don't overlap."""
    # Units: a track with its mirror image, which share a track index.
    units: list[tuple[_Seg, ...]] = []
    done: set[_Seg] = set()
    for seg in sorted(intervals):
        if seg in done:
            continue
        other = mate(seg)
        unit = (
            (seg,)
            if other == seg or other not in intervals
            else tuple(sorted((seg, other)))
        )
        units.append(unit)
        done.update(unit)
    unit_of = {seg: unit for unit in units for seg in unit}

    def below() -> dict[tuple[_Seg, ...], set[tuple[_Seg, ...]]]:
        """The units each unit's track must be above: those whose straps
        from below would meet its straps from above."""
        out: dict[tuple[_Seg, ...], set[tuple[_Seg, ...]]] = defaultdict(set)
        for a, xs in lower.items():
            for b, ys in upper.items():
                if unit_of[a] == unit_of[b]:
                    continue
                if any(abs(x - y) < routing.clearance for x in xs for y in ys):
                    out[unit_of[b]].add(unit_of[a])
        return out

    must_be_below = below()
    spacing = routing.track_space
    assigned: dict[tuple[_Seg, ...], int] = {}
    index = 0
    remaining = list(units)
    while remaining:
        ready = [u for u in remaining if all(p in assigned for p in must_be_below[u])]
        if not ready:
            names = ", ".join("/".join(_label(seg) for seg in u) for u in remaining)
            raise RowsError(
                f"channel {channel}: the straps of {names} cross each other's "
                "tracks whichever way they are ordered"
            )
        ready.sort(key=lambda u: min(intervals[seg][0] for seg in u))
        taken: list[tuple[int, int]] = []
        for unit in ready:
            spans = [intervals[seg] for seg in unit]
            if any(
                s[0] < t[1] + spacing and t[0] < s[1] + spacing
                for s in spans
                for t in taken
            ):
                continue
            # The two halves of a unit must not overlap each other either.
            if (
                len(spans) == 2
                and spans[0][0] < spans[1][1] + spacing
                and (spans[1][0] < spans[0][1] + spacing)
            ):
                if taken:
                    continue
                # Alone on its index: mirror images that overlap each other
                # can't share one; split the unit, whose tracks may now
                # have to be in an order.
                remaining.remove(unit)
                for seg in unit:
                    remaining.append((seg,))
                    unit_of[seg] = (seg,)
                must_be_below = below()
                break
            taken.extend(spans)
            assigned[unit] = index
            remaining.remove(unit)
        else:
            index += 1
            continue
    result = _Channel()
    for unit, i in assigned.items():
        for seg in unit:
            x0, x1 = intervals[seg]
            result.tracks.append(_Track(seg, x0, x1, i))
    result.count = max(assigned.values(), default=-1) + 1
    return result


def draw(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> Rows:
    """Lays out `picture` (see the module's docstring) with `devices`, the
    schematic's MOSFETs by name. Every net in `ports` gets a column, its
    pin."""
    try:
        return _draw(tech, picture, devices, ports)
    except (TechError, mos.MosError) as error:
        raise RowsError(str(error)) from error


@dataclass(frozen=True)
class _End:
    """Terminal `index` of row `row`, and where its strap goes: to a track
    in `channel`, or straight to the rail of tap row `rail` (-1 if
    none)."""

    row: int
    index: int
    terminal: mos.Terminal
    channel: int
    facing_up: bool
    rail: int


# Ways of turning the rows that `_draw` tries, cheapest first, before it
# gives up: enough for any picture of up to 8 rows of transistors.
_TRIES = 256


def _draw(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> Rows:
    lines = parse(picture)
    device_image, image = _mirror_map(lines, devices)
    rows = _plan(lines, devices, image, device_image)
    ways = _orientations(rows)
    routing = _routing(tech)
    # Draw each row in its own coordinates, centred, sources and drains up.
    upright = [
        _build_mos(tech, row)
        if isinstance(row, _MosRow)
        else mos.tap_row(tech, row.kind, row.net, 0, 1000)
        for row in rows
    ]
    # Taps first: a port that is a bulk net without its tap row isn't in
    # the rows either, and the tap is what is missing.
    _check_taps(tech, rows, upright, distances=False)
    nets = {row.net for row in rows if isinstance(row, _TapRow)}
    for row in rows:
        if isinstance(row, _MosRow):
            nets.update(*_sides(row))
    for net in ports:
        if net not in nets:
            raise RowsError(f"port {net} is not on any transistor or tap in the rows")
    # Nets of mirrored rows whose terminals mirror to more than one net have
    # no image: their columns go where their terminals are. Other nets of a
    # symmetric layout are their own images.
    lost = _lost(rows, image)
    # The rows turned to join nets in as few places as possible, or if a
    # channel's tracks can't be ordered then, the next fewest.
    routes: _Routes | None = None
    errors: list[RowsError] = []
    for ups in ways[:_TRIES]:
        try:
            routes = _routes(tech, rows, upright, ups, image, ports, lost, routing)
            break
        except RowsError as error:
            errors.append(error)
    if routes is None:
        tried = (
            "however the rows are turned"
            if len(ways) <= _TRIES
            else f"in the {_TRIES} ways of turning the rows that join nets in the "
            "fewest places"
        )
        raise RowsError(
            f"{errors[0]}, {tried}; try another order of rows or of the "
            "transistors in them"
        )
    built, ends = routes.built, routes.ends
    columns, channels = routes.columns, routes.channels
    # Place the rows bottom up.
    offsets = _stack(tech, rows, built, channels, routing)
    placed = [_shifted(r, 0, dy) for r, dy in zip(built, offsets)]
    # The cell's extent across: rows, and columns.
    xs = [r.active.x0 for r in placed] + [r.active.x1 for r in placed]
    for x_list in columns.values():
        xs += [x - routing.column // 2 for x in x_list]
        xs += [x + routing.column // 2 for x in x_list]
    left, right = min(xs), max(xs)
    # Taps across the whole width.
    for i, row in enumerate(rows):
        if isinstance(row, _TapRow):
            tap = mos.tap_row(
                tech, row.kind, row.net, tech.snap_down(left), tech.snap_up(right)
            )
            placed[i] = _shifted(tap, 0, offsets[i])
    shapes: list[Shape] = []
    for r in placed:
        shapes.extend(r.shapes)
    # Channel track positions.
    for c, channel in channels.items():
        low = placed[c - 1].top if c > 0 else None
        high = placed[c].bottom if c < len(rows) else None
        if low is None and high is not None:
            low = high - (
                2 * routing.margin + max(channel.count - 1, 0) * routing.pitch
            )
        if high is None and low is not None:
            high = low + 2 * routing.margin + max(channel.count - 1, 0) * routing.pitch
        assert low is not None and high is not None
        span = (channel.count - 1) * routing.pitch
        channel.y0 = tech.snap_down((low + high - span) // 2)
    rails = {i: row.net for i, row in enumerate(rows) if isinstance(row, _TapRow)}
    shapes.extend(
        _route(tech, placed, ends, routes.seg, channels, columns, routing, rails)
    )
    shapes.extend(_wells(tech, placed))
    # The cell's extent, and port pins on full-height columns.
    bbox = Rect.bounding(s.rect for s in shapes)
    pins: list[Pin] = []
    for net in ports:
        for s, x_list in sorted(columns.items()):
            if s[0] != net:
                continue
            for x in x_list:
                rect = Rect(
                    x - routing.column // 2,
                    bbox.y0,
                    x - routing.column // 2 + routing.column,
                    bbox.y1,
                )
                pins.append(Pin(net, "m3", rect))
    shapes.extend(Shape("m3", pin.rect, pin.net) for pin in pins)
    _check_taps(tech, rows, placed)
    fingers: dict[str, int] = defaultdict(int)
    for r in placed:
        for device, count in r.fingers.items():
            fingers[device] += count
    return Rows(
        shapes=shapes,
        pins=pins,
        fingers=dict(fingers),
        description=_describe(rows, placed, channels, columns, lost),
        bbox=Rect.bounding(s.rect for s in shapes),
    )


@dataclass
class _Routes:
    """The rows turned one way, and their routing: where each terminal's
    strap goes, the nets routed on each side of the axis apart, the
    columns, and the channels' tracks."""

    built: list[mos.Row]
    ends: list[_End]
    split: set[str]
    columns: dict[_Seg, list[int]]
    channels: dict[int, _Channel]

    def seg(self, net: str, x: int) -> _Seg:
        return _seg(self.split, net, x)


def _seg(split: Collection[str], net: str, x: int) -> _Seg:
    """The segment of `net` that a terminal at `x` is on: its side's, if
    the net is in `split`, routed on each side apart."""
    if net in split:
        return (net, "L" if x < 0 else "R")
    return (net, "")


def _routes(
    tech: Tech,
    rows: Sequence[_Row],
    upright: Sequence[mos.Row],
    ups: Sequence[bool],
    image: Mapping[str, str],
    ports: Sequence[str],
    lost: Collection[str],
    routing: _Routing,
) -> _Routes:
    """The rows, drawn `upright`, turned as `ups` says and routed. Raises a
    RowsError if a channel's tracks can't be ordered."""
    for row, up in zip([r for r in rows if isinstance(r, _MosRow)], ups):
        row.up = up
    built = [
        _turned(r) if isinstance(row, _MosRow) and not row.up else r
        for row, r in zip(rows, upright)
    ]
    rails = {i: row.net for i, row in enumerate(rows) if isinstance(row, _TapRow)}
    ends: list[_End] = []
    for i, row in enumerate(rows):
        if not isinstance(row, _MosRow):
            continue
        for k, t in enumerate(built[i].terminals):
            facing_up = (t.side == "sd") == row.up
            channel = i + 1 if facing_up else i
            neighbour = channel if facing_up else channel - 1
            rail = neighbour if rails.get(neighbour) == t.net else -1
            ends.append(_End(i, k, t, channel, facing_up, rail))
    # In a symmetric layout, a net with terminals on both sides of the axis
    # whose mirror image is another net (the outputs of a cross-coupled
    # latch) is routed on each side separately, to a column on that side,
    # and the two columns are joined in the channel above the rows, where
    # it crosses its image on four tracks (see `_twist`). Its shapes are
    # then mirror images of its image's, except where the two cross the
    # axis. One whose image is on one side only (the net's other terminals
    # are in a row that isn't mirrored) has nothing to cross: a track of
    # its own there joins its two columns. A terminal on the axis is on
    # neither side: the gates of a row that isn't mirrored but centred, such
    # as a current mirror's whose diode is on one side, are reached from
    # either.
    symmetric = any(isinstance(r, _MosRow) and r.symmetric for r in rows)
    sides: dict[str, set[bool]] = defaultdict(set)
    for end in ends:
        if end.rail < 0 and end.terminal.strap.cx != 0:
            sides[end.terminal.net].add(end.terminal.strap.cx < 0)
    split = {
        net
        for net, found in sides.items()
        if symmetric and len(found) == 2 and image.get(net, net) != net
    }
    twisted = {net for net in split if image[net] in split}
    crossing = len(rows)

    def mate(s: _Seg) -> _Seg:
        net, part = s
        other = image.get(net, net)
        return (other, {"L": "R", "R": "L"}.get(part, part))

    # Terminals by channel (channel i is below row i), and where each
    # segment must be joined.
    lower: dict[int, dict[_Seg, list[int]]] = defaultdict(lambda: defaultdict(list))
    upper: dict[int, dict[_Seg, list[int]]] = defaultdict(lambda: defaultdict(list))
    places: dict[_Seg, set[tuple[str, int]]] = defaultdict(set)
    terminal_x: dict[_Seg, list[int]] = defaultdict(list)
    for end in ends:
        t = end.terminal
        s = _seg(split, t.net, t.strap.cx)
        terminal_x[s].append(t.strap.cx)
        if end.rail >= 0:
            places[s].add(("rail", end.rail))
            continue
        places[s].add(("channel", end.channel))
        (lower if end.facing_up else upper)[end.channel][s].append(t.strap.cx)
    for i, net in rails.items():
        places[(net, "")].add(("rail", i))
    for net in split:
        for part in ("L", "R"):
            places[(net, part)].add(("channel", crossing))

    def centred(s: _Seg) -> bool:
        return symmetric and s[0] not in lost and image.get(s[0], s[0]) == s[0]

    columns = _columns(
        tech, places, terminal_x, ports, mate, centred, routing, len(rows)
    )
    # Tracks: each segment's span in each channel, including its column;
    # and the crossings of nets that have nothing to cross.
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    keep = routing.axis - half
    channels: dict[int, _Channel] = {}
    for c in range(len(rows) + 1):
        spans: dict[_Seg, list[int]] = defaultdict(list)
        for s, xs in list(lower[c].items()) + list(upper[c].items()):
            spans[s] += xs + columns.get(s, [])
        if c == crossing:
            for net in split - twisted:
                spans[(net, "X")] = columns[(net, "L")] + columns[(net, "R")]
        intervals: dict[_Seg, tuple[int, int]] = {}
        for s, xs in spans.items():
            x0, x1 = min(xs) - half, max(xs) + half
            short = routing.min_track - (x1 - x0)
            if short > 0:
                low, high = x0, x1
                x0 -= tech.snap_up(short // 2)
                x1 += tech.snap_up(short - short // 2)
                # A mirror image's track on one side of the axis keeps as
                # far from it as its columns and straps do, clear of its
                # image's on the same index.
                if mate(s) != s and low > 0 and x0 < min(low, keep):
                    edge = min(low, keep)
                    x0, x1 = edge, x1 + edge - x0
                elif mate(s) != s and high < 0 and x1 > max(high, -keep):
                    edge = max(high, -keep)
                    x0, x1 = x0 - (x1 - edge), edge
            intervals[s] = (tech.snap_down(x0), tech.snap_up(x1))
        channels[c] = _assign_tracks(c, intervals, lower[c], upper[c], mate, routing)
    # The crossings of mirror images, above the channel's other tracks, so
    # that no strap rises past them. A pair's two outer tracks are as far
    # below and above the middle of them all, as are its two inner ones, so
    # that turning them all half a turn about it turns each pair's
    # crossing into itself, and the pairs' couplings to one another are
    # mirror images too.
    above = channels[crossing]
    pairs = [net for net in sorted(twisted) if net < image[net]]
    for k, net in enumerate(pairs):
        top = above.count + 4 * len(pairs) - 2 - 2 * k
        above.twists.append(_Twist(net, image[net], above.count + 2 * k, top))
    above.count += 4 * len(pairs)
    return _Routes(built, ends, split, columns, channels)


def _columns(
    tech: Tech,
    places: Mapping[_Seg, set[tuple[str, int]]],
    terminal_x: Mapping[_Seg, list[int]],
    ports: Sequence[str],
    mate: Callable[[_Seg], _Seg],
    centred: Callable[[_Seg], bool],
    routing: _Routing,
    count: int,
) -> dict[_Seg, list[int]]:
    """The x of each segment's columns: segments in more than one place,
    each side of a net routed on both, which its column joins to the
    crossing (even if that is its only place), and ports. A port's column
    spans every row; other columns the places they join (in row units:
    channel i is at 2i, row i at 2i + 1)."""
    wanted = sorted(
        s
        for s, p in places.items()
        if len(p) > 1 or s[1] in ("L", "R") or s[0] in ports
    )

    def extent(s: _Seg) -> tuple[int, int]:
        if s[0] in ports:
            return 0, 2 * count
        spots = [2 * i if kind == "channel" else 2 * i + 1 for kind, i in places[s]]
        return min(spots), max(spots)

    taken: list[tuple[int, int, int]] = []  # (x, low, high)
    pitch = routing.column_pitch

    def free(x: int, low: int, high: int) -> bool:
        return all(
            abs(x - tx) >= pitch or high < tl or low > th for tx, tl, th in taken
        )

    def median(values: list[int]) -> int:
        ordered = sorted(values)
        return ordered[len(ordered) // 2] if ordered else 0

    result: dict[_Seg, list[int]] = {}
    # Segments with mirror images first, then by how far they span.
    order = sorted(
        wanted,
        key=lambda s: (mate(s) == s, -(extent(s)[1] - extent(s)[0]), s),
    )
    for s in order:
        if s in result:
            continue
        low, high = extent(s)
        other = mate(s)
        preferred = tech.snap_down(median(terminal_x.get(s, [])))
        if other != s and other in wanted:
            # Mirror images: x and -x, on the side of the segment's
            # terminals; a side of a net that crosses the axis clear of
            # where the crossing's tracks change places.
            side = -1 if (s[1] == "L" or (s[1] != "R" and preferred <= 0)) else 1
            least = routing.twist if s[1] else routing.axis
            x = _search(
                lambda x: (
                    x >= least
                    and 2 * x >= pitch
                    and free(side * x, low, high)
                    and free(-side * x, *extent(other))
                ),
                max(abs(preferred), least, -(-pitch // 2)),
                pitch,
            )
            result[s] = [side * x]
            result[other] = [-side * x]
            taken.append((side * x, low, high))
            taken.append((-side * x, *extent(other)))
        elif centred(s):
            # Its own image: on the axis, or a pair of columns either side.
            if free(0, low, high):
                result[s] = [0]
                taken.append((0, low, high))
            else:
                x = _search(
                    lambda x: (
                        2 * x >= pitch and free(x, low, high) and free(-x, low, high)
                    ),
                    max(pitch, abs(preferred)),
                    pitch,
                )
                result[s] = [-x, x]
                taken.append((-x, low, high))
                taken.append((x, low, high))
        else:
            x = _search(lambda x: free(x, low, high), preferred, pitch)
            result[s] = [x]
            taken.append((x, low, high))
    return result


def _search(ok: Callable[[int], bool], start: int, step: int) -> int:
    """The nearest x to `start`, in steps of `step`, for which `ok(x)`."""
    for k in range(10000):
        for x in (start + k * step, start - k * step) if k else (start,):
            if ok(x):
                return x
    raise RowsError("no room for a column")


def _stack(
    tech: Tech,
    rows: Sequence[_Row],
    built: Sequence[mos.Row],
    channels: Mapping[int, _Channel],
    routing: _Routing,
) -> list[int]:
    """The y offset of each row: far enough above the one below for the
    channel between them and for the rules between their shapes, and
    for its well to be apart from the one below."""
    offsets = [0]
    for i in range(1, len(rows)):
        a, b = built[i - 1], built[i]
        count = channels[i].count
        need = 2 * routing.margin + max(count - 1, 0) * routing.pitch if count else 0
        gap = need
        # Rules between the two rows' shapes: the space between shapes of
        # one layer, and the rules between layers.
        tops = _extremes(a.shapes, max, lambda r: r.y1)
        bottoms = _extremes(b.shapes, min, lambda r: r.y0)
        for la, top in tops.items():
            for lb, bottom in bottoms.items():
                space = _space(tech, la, lb)
                if space:
                    gap = max(gap, space - (bottom - b.bottom) - (a.top - top))
        # Between diffusion of different implants or wells.
        gap = max(
            gap,
            _active_gap(tech, a, b) - (b.active.y0 - b.bottom) - (a.top - a.active.y1),
        )
        offset = offsets[-1] + a.top + gap - b.bottom
        # A new well, apart from the last one below. (Wells on the same net
        # may be nearer on some PDKs; the layer's space is for any two.)
        wells = [j for j in range(i) if _in_well(built[j].kind)]
        if _in_well(b.kind) and not _in_well(a.kind) and wells:
            c = built[wells[-1]]
            top = offsets[wells[-1]] + c.active.y1 + _well_reach(tech, c)
            bottom = top + tech.space("nwell") + _well_reach(tech, b)
            offset = max(offset, bottom - b.active.y0)
        offsets.append(tech.snap_up(offset))
    return offsets


def _extremes(
    shapes: Sequence[Shape],
    pick: Callable[[int, int], int],
    edge: Callable[[Rect], int],
) -> dict[str, int]:
    """The highest (or lowest) edge of each layer's shapes."""
    out: dict[str, int] = {}
    for shape in shapes:
        value = edge(shape.rect)
        out[shape.layer] = pick(out.get(shape.layer, value), value)
    return out


# Layers whose rules between rows `_active_gap` gives.
_IMPLANTS = ("nplus", "pplus", "nwell")


def _space(tech: Tech, a: str, b: str) -> int:
    """The space rows' shapes on layers `a` and `b` must keep, or 0."""
    if a in _IMPLANTS or b in _IMPLANTS:
        return 0
    if a == b:
        return tech.cut(a).space_nm if tech.is_cut(a) else tech.layer(a).min_space_nm
    # A rule between two layers is given once, either way round.
    for layer, other in ((a, b), (b, a)):
        try:
            return tech.space(layer, other)
        except TechError:
            pass
    return 0


def _implant(kind: str) -> str:
    return "nplus" if kind in ("nmos", "ntap") else "pplus"


def _in_well(kind: str) -> bool:
    return kind in ("pmos", "ntap")


def _active_layer(kind: str) -> str:
    return "tap" if kind in ("ptap", "ntap") else "diff"


def _implant_reach(tech: Tech, row: mos.Row) -> tuple[int, int]:
    """How far a row's implant reaches below and above its diffusion: as
    far as it must enclose the diffusion, and for transistors, as far along
    the gates' poly as the other implant must keep off it."""
    enclosure = tech.enclosure(_implant(row.kind), _active_layer(row.kind)).sides
    rule = tech.rules.mos.implant_gate_poly_nm
    poly = [s.rect for s in row.shapes if s.layer == "poly"]
    if not rule or not poly:
        return enclosure, enclosure
    below = row.active.y0 - min(r.y0 for r in poly)
    above = max(r.y1 for r in poly) - row.active.y1
    # Poly that ends nearer the gate than the rule must be clear of the
    # other implant altogether, edges included.
    return (
        max(enclosure, min(below + tech.grid, rule)),
        max(enclosure, min(above + tech.grid, rule)),
    )


def _active_gap(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """The least distance between the diffusion of rows `a` (below) and `b`,
    for their implants and wells."""
    la, lb = _active_layer(a.kind), _active_layer(b.kind)
    need = 0
    if _implant(a.kind) != _implant(b.kind):
        need = max(need, _implant_reach(tech, a)[1] + _implant_reach(tech, b)[0])
    if _in_well(a.kind) != _in_well(b.kind):
        inside, outside = (la, lb) if _in_well(a.kind) else (lb, la)
        need = max(
            need, tech.enclosure("nwell", inside).sides + tech.space("nwell", outside)
        )
    return need


def _route(
    tech: Tech,
    placed: Sequence[mos.Row],
    ends: Sequence[_End],
    seg: Callable[[str, int], _Seg],
    channels: Mapping[int, _Channel],
    columns: Mapping[_Seg, list[int]],
    routing: _Routing,
    rails: Mapping[int, str],
) -> list[Shape]:
    """Straps from the terminals to their tracks or rails, the tracks, and
    the columns with their vias."""
    shapes: list[Shape] = []
    track_y: dict[tuple[int, _Seg], int] = {}
    for c, channel in channels.items():
        for track in channel.tracks:
            y = channel.y0 + track.index * routing.pitch
            track_y[(c, track.seg)] = y
            shapes.append(
                Shape(
                    "m2",
                    Rect(
                        track.x0,
                        y - routing.track // 2,
                        track.x1,
                        y - routing.track // 2 + routing.track,
                    ),
                    track.seg[0],
                )
            )
    # Straps, and vias to their tracks: one via for straps of a net that
    # are too close together for two, with a bridge between the straps.
    landings: dict[tuple[int, _Seg], list[Rect]] = defaultdict(list)
    for end in ends:
        # Where the terminal is now that its row is placed.
        t = placed[end.row].terminals[end.index]
        strap = t.strap
        if end.rail >= 0:
            rail = placed[end.rail].rail
            assert rail is not None
            y = rail.cy
        else:
            key = (end.channel, seg(t.net, strap.cx))
            y = track_y[key]
            landings[key].append(strap)
        if end.facing_up:
            rect = Rect(strap.x0, strap.y0, strap.x1, max(strap.y1, y))
        else:
            rect = Rect(strap.x0, min(strap.y0, y), strap.x1, strap.y1)
        shapes.append(Shape("m1", rect, t.net))
    for (channel, s), straps in landings.items():
        y = track_y[(channel, s)]
        net = s[0]
        for cluster in _clusters(sorted(straps, key=lambda r: r.cx), routing.landing):
            # Their middle, rounded towards the axis, as its mirror image's
            # is.
            total = sum(r.cx for r in cluster)
            x = tech.snap_down(abs(total) // len(cluster))
            x = -x if total < 0 else x
            shapes.extend(
                primitives.via(tech, "m1", "m2", x, y, net, landed=("m1", "m2"))
            )
            if len(cluster) > 1:
                pad = routing.via1_m1.height
                shapes.append(
                    Shape(
                        "m1",
                        Rect(
                            min(r.x0 for r in cluster),
                            y - pad // 2,
                            max(r.x1 for r in cluster),
                            y - pad // 2 + pad,
                        ),
                        net,
                    )
                )
    # The crossings, and the y at which each side's column meets them.
    crossings: dict[_Seg, list[int]] = defaultdict(list)
    for channel in channels.values():
        for twist in channel.twists:
            drawn, meets = _twist(
                twist,
                channel.y0 + twist.lower * routing.pitch,
                channel.y0 + twist.upper * routing.pitch,
                columns,
                routing,
            )
            shapes.extend(drawn)
            for s, ys in meets.items():
                crossings[s] += ys
    # Columns, with vias to their segment's tracks (and crossing) and to
    # their net's rails.
    for s, xs in columns.items():
        net, part = s
        ys = [y for (c, other), y in track_y.items() if other == s]
        ys += [y for (c, other), y in track_y.items() if part and other == (net, "X")]
        ys += crossings.get(s, [])
        rail_points = [
            rail.cy
            for i, n in rails.items()
            if n == net and not part
            for rail in [placed[i].rail]
            if rail is not None
        ]
        for x in xs:
            for y in ys:
                shapes.extend(
                    primitives.via(tech, "m2", "m3", x, y, net, landed=("m2", "m3"))
                )
            for y in rail_points:
                shapes.extend(
                    primitives.via(tech, "m1", "m3", x, y, net, landed=("m1", "m3"))
                )
            points = ys + rail_points
            if points:
                low, high = min(points), max(points)
                shapes.append(
                    Shape(
                        "m3",
                        Rect(
                            x - routing.column // 2,
                            low - routing.column // 2,
                            x - routing.column // 2 + routing.column,
                            high + routing.column // 2,
                        ),
                        net,
                    )
                )
    return shapes


def _twist(
    twist: _Twist,
    lower_y: int,
    upper_y: int,
    columns: Mapping[_Seg, list[int]],
    routing: _Routing,
) -> tuple[list[Shape], dict[_Seg, list[int]]]:
    """The shapes of `twist`, whose lower two tracks are at `lower_y` and a
    pitch above, and its upper two at `upper_y` and a pitch above; and the
    y at which each side's column meets them.

    `rising` runs on the lowest track from its left column to just short
    of the axis, steps up to the next track there, and runs on that one
    across the axis to its right column. `falling` does the same turned
    half a turn about the middle of the four tracks: from its right column
    on the highest track, down to the one below it just right of the axis,
    and across to its left column. Each also runs on the other's tracks
    from its columns towards the axis, ending clear of the other's step,
    so that each side's column meets the tracks its mirror image's does.
    The two never meet, so it is all on "m2". Two nets that swap sides
    can't be mirror images where they cross the axis, but here they cross
    it only on the two middle tracks, and turned half a turn, those are
    each other's image; the lowest and the highest tracks, next to what is
    below and above the crossing, are mirror images."""
    a, b = twist.rising, twist.falling
    pitch, track = routing.pitch, routing.track
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    jog = routing.jog

    def towards(net: str, x: int, end: int, y: int) -> Shape:
        """A track from a column at x to `end`, nearer the axis, and long
        enough for the least area of "m2"."""
        if x < 0:
            x0, x1 = min(x - half, end - routing.min_track), end
        else:
            x0, x1 = end, max(x + half, end + routing.min_track)
        return Shape("m2", Rect(x0, y - track // 2, x1, y - track // 2 + track), net)

    low, high = lower_y, lower_y + pitch
    shapes = [
        # `rising`: from its left column to its step, and up and across.
        towards(a, columns[(a, "L")][0], -jog + track // 2, low),
        Shape(
            "m2",
            Rect(
                -jog - track // 2,
                low - track // 2,
                -jog + track // 2,
                high - track // 2 + track,
            ),
            a,
        ),
        towards(a, columns[(a, "R")][0], -jog - track // 2, high),
        # `falling`, from its columns: as far from the axis as `rising` on
        # the lowest track, and clear of its step on the next.
        towards(b, columns[(b, "R")][0], jog - track // 2, low),
        towards(b, columns[(b, "L")][0], -jog - track // 2 - routing.track_space, high),
    ]
    # The upper two tracks: these shapes turned half a turn about the
    # middle of the four, at half of `twice`, with the nets swapped.
    twice = lower_y + upper_y + pitch
    swap = {a: b, b: a}
    shapes += [
        Shape(
            s.layer,
            Rect(-s.rect.x1, twice - s.rect.y1, -s.rect.x0, twice - s.rect.y0),
            swap[s.net],
        )
        for s in shapes
    ]
    meets = {
        (a, "L"): [low, upper_y + pitch],
        (a, "R"): [high, upper_y],
        (b, "L"): [high, upper_y],
        (b, "R"): [low, upper_y + pitch],
    }
    return shapes, meets


def _clusters(straps: list[Rect], clearance: int) -> list[list[Rect]]:
    """`straps`, sorted by x, in groups whose neighbours are closer than
    `clearance`."""
    groups: list[list[Rect]] = []
    for strap in straps:
        if groups and strap.cx - groups[-1][-1].cx < clearance:
            groups[-1].append(strap)
        else:
            groups.append([strap])
    return groups


def _wells(tech: Tech, placed: Sequence[mos.Row]) -> list[Shape]:
    """Implants over each run of rows of one implant, and wells over each
    run of rows in a well, from edge to edge of the rows."""
    shapes: list[Shape] = []
    left = min(r.active.x0 for r in placed)
    right = max(r.active.x1 for r in placed)

    def runs(key: object) -> list[list[int]]:
        assert callable(key)
        out: list[list[int]] = []
        for i, r in enumerate(placed):
            if out and key(placed[out[-1][-1]]) == key(r):
                out[-1].append(i)
            else:
                out.append([i])
        return out

    implant_runs = runs(lambda r: _implant(r.kind))
    for run in implant_runs:
        layer = _implant(placed[run[0]].kind)
        enclosure = max(
            tech.enclosure(layer, _active_layer(placed[i].kind)).sides for i in run
        )
        bottom = placed[run[0]].active.y0 - _implant_reach(tech, placed[run[0]])[0]
        top = placed[run[-1]].active.y1 + _implant_reach(tech, placed[run[-1]])[1]
        # Meet the neighbouring runs' implants halfway, so that none is left
        # between them.
        if run[0] > 0:
            below = placed[run[0] - 1]
            bottom = _boundary(tech, below, placed[run[0]])
        if run[-1] < len(placed) - 1:
            above = placed[run[-1] + 1]
            top = _boundary(tech, placed[run[-1]], above)
        shapes.append(
            Shape(layer, Rect(left - enclosure, bottom, right + enclosure, top))
        )
    enclosure = max(
        (_well_reach(tech, r) for r in placed if _in_well(r.kind)), default=0
    )
    for bottom, top in _well_spans(tech, placed):
        shapes.append(
            Shape("nwell", Rect(left - enclosure, bottom, right + enclosure, top))
        )
    return shapes


def _well_reach(tech: Tech, row: mos.Row) -> int:
    """How far the well of a row in one reaches past its diffusion."""
    return tech.enclosure("nwell", _active_layer(row.kind)).sides


def _well_spans(tech: Tech, rows: Sequence[mos.Row]) -> list[tuple[int, int]]:
    """The bottom and top of the well of each run of `rows` in one: as far
    as its first and last rows' enclosures of their diffusion reach. (Each
    has a PMOS row and its tap, so it is wider than a well's minimum.)"""
    spans: list[tuple[int, int]] = []
    previous = False
    for row in rows:
        inside = _in_well(row.kind)
        if inside:
            top = row.active.y1 + _well_reach(tech, row)
            if previous:
                spans[-1] = (spans[-1][0], top)
            else:
                spans.append((row.active.y0 - _well_reach(tech, row), top))
        previous = inside
    return spans


def _boundary(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """Where the implants of rows `a` (below) and `b` (above) meet: halfway
    between the edges they must reach."""
    top = a.active.y1 + _implant_reach(tech, a)[1]
    bottom = b.active.y0 - _implant_reach(tech, b)[0]
    return tech.snap_down((top + bottom) // 2)


def _check_taps(
    tech: Tech,
    rows: Sequence[_Row],
    placed: Sequence[mos.Row],
    distances: bool = True,
) -> None:
    """Every transistor row needs a tap of its bulk net nearby: in its well
    for PMOS rows, and for NMOS rows outside wells, with no well between
    them (SKY130's LU.2 measures the distance around wells). Without
    `distances`, only that there is one, for rows not yet placed."""
    bulks = _bulks(rows, placed)
    limit = tech.rules.max_tap_distance_nm
    for i, row in enumerate(rows):
        if not isinstance(row, _MosRow):
            continue
        r = placed[i]
        bulk = bulks[i]
        well = _in_well(r.kind)
        reachable = []
        for j, other in enumerate(rows):
            if not isinstance(other, _TapRow) or other.net != bulk:
                continue
            # Taps in the same well, or outside wells as the row is: no
            # row of the other kind between them.
            between = placed[min(i, j) + 1 : max(i, j)]
            if any(_in_well(p.kind) != well for p in between):
                continue
            # From the middle of the tap, where its contacts are, to the
            # furthest edge of the diffusion.
            middle = placed[j].active.cy
            reachable.append(max(abs(r.active.y1 - middle), abs(r.active.y0 - middle)))
        if not reachable:
            raise RowsError(
                f"line {row.line.number}: no `tap {bulk}` row reaches these "
                f"{'PMOS' if well else 'NMOS'} transistors' bulk"
                + (" in their well" if well else " without crossing a well")
            )
        if distances and limit and min(reachable) > limit:
            raise RowsError(
                f"line {row.line.number}: the nearest `tap {bulk}` row is "
                f"{min(reachable) / 1000:g} um away; {tech.name} allows "
                f"{limit / 1000:g} um. Add a tap row nearer."
            )


def _bulks(rows: Sequence[_Row], placed: Sequence[mos.Row]) -> list[str]:
    """The bulk net of each row, which must be one net for the transistors
    of a row, for the rows in a well (which joins them), and for the rows
    outside wells, which are all on the substrate (no PDK here isolates
    NMOS transistors from it)."""
    bulks: list[str] = []
    for row in rows:
        if isinstance(row, _TapRow):
            bulks.append(row.net)
            continue
        nets = {g.mosfet.b for g in row.groups + row.images}
        if len(nets) != 1:
            raise RowsError(
                f"line {row.line.number}: the transistors of a row must share a "
                f"bulk net, not {', '.join(sorted(nets))}"
            )
        bulks.append(nets.pop())
    # Runs of rows in a well, each its own; and the rows outside wells.
    bodies: list[list[int]] = [[]]
    for i, r in enumerate(placed):
        if not _in_well(r.kind):
            bodies[0].append(i)
        elif i and _in_well(placed[i - 1].kind):
            bodies[-1].append(i)
        else:
            bodies.append([i])
    for body in bodies:
        # From the top, as the picture lists them.
        ordered = body[::-1]
        for i in ordered[1:]:
            if bulks[i] != bulks[ordered[0]]:
                nets = ", ".join(sorted({bulks[j] for j in body}))
                if _in_well(placed[i].kind):
                    raise RowsError(
                        f"line {rows[i].line.number}: the rows in a well must "
                        f"share a bulk net, not {nets}; put a row that isn't in a "
                        "well between them"
                    )
                raise RowsError(
                    f"line {rows[i].line.number}: the rows outside wells are all "
                    f"on the substrate, so they must share a bulk net, not {nets}"
                )
    return bulks


def _describe(
    rows: Sequence[_Row],
    placed: Sequence[mos.Row],
    channels: Mapping[int, _Channel],
    columns: Mapping[_Seg, list[int]],
    lost: Collection[str],
) -> str:
    """The plan, for people: rows from the top, with the nets of the tracks
    between them from the top, and the columns."""
    lines: list[str] = []

    def tracks(c: int) -> None:
        channel = channels.get(c)
        if channel is None or not channel.count:
            return
        by_index: dict[int, list[str]] = defaultdict(list)
        for track in channel.tracks:
            by_index[track.index].append(_label(track.seg))
        # A pair's two nets are on all four tracks of its crossings.
        for twist in channel.twists:
            for k in (twist.lower, twist.lower + 1, twist.upper, twist.upper + 1):
                by_index[k] += [
                    _label((net, "X")) for net in (twist.rising, twist.falling)
                ]
        text = " | ".join(
            " ".join(sorted(by_index[k])) for k in reversed(range(channel.count))
        )
        lines.append(f"    tracks: {text}")

    for i in reversed(range(len(rows))):
        tracks(i + 1)
        row, r = rows[i], placed[i]
        if isinstance(row, _TapRow):
            lines.append(f"{row.kind} {row.net}")
        else:
            side = "sources and drains up" if row.up else "sources and drains down"
            names = " ".join(f"{g.device}x{g.fingers}" for g in row.groups)
            mirrored = " | mirrored" if row.symmetric else ""
            lines.append(f"{r.kind} {names}{mirrored} ({side})")
    tracks(0)
    for s in sorted(columns):
        xs = ", ".join(f"{x / 1000:g}" for x in columns[s])
        lines.append(f"column {_label(s)} at x = {xs} um")
    if lost:
        lines.append(f"not mirrored: {', '.join(sorted(lost))}")
    return "\n".join(lines)
