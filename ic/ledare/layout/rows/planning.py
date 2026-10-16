"""Planning the rows: the transistor rows' finger groups and the tap
rows' kinds (`plan`), the nets of mirrored rows that have no image
(`lost_nets`; see `mirroring`) and the twins among them (`twin_nets`), and
the ways to turn the transistor rows (`orientations`).

Rows are bottom up: row 0 is the picture's last line. A transistor row
(`MosRow`) holds its groups left to right, each some fingers of one
device (`mos.Group`), turned to share diffusion with its neighbours; a
symmetric row holds its left half's groups, and its right half's as the
left half's images, in the same order and turned the same way, which
`building` draws and mirrors. A row's kind is "nmos" or "pmos", and a tap
row's "ptap" (substrate taps, the bulk of NMOS rows) or "ntap" (well taps,
the bulk of PMOS rows), as `mos.Row.kind`; PMOS rows and well taps are in
an n-well (`in_well`), and a run of neighbouring rows in one shares it.

A way of turning the rows has an `up` for each transistor row, bottom up:
sources and drains up (True) or down. Channel i is below row i, so a row's
terminals that face up are in channel i + 1, and those that face down in
channel i. `routing` sets each row's `up` to the way it tries, so once the
rows are routed, it is the way that routed.

Errors about a row name its line. After `plan`, every name in the
picture is a core MOSFET of the schematic, each device's fingers are split
evenly between its places, mirrored places have as many fingers, each tap
row is the bulk of transistors of one polarity, and each well tap row has
a PMOS row in its well.
"""

from __future__ import annotations

import itertools
from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.rows.picture import Line
from ic.ledare.layout.rows.plan import RowsError


@dataclass
class MosRow:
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
class TapRow:
    line: Line
    net: str
    kind: str  # "ptap" or "ntap"


# A row as planned; `mos.Row` is a row as drawn.
Row = MosRow | TapRow


def _flips(groups: list[mos.Group], axis_net: str | None) -> list[mos.Group]:
    """`groups`, each turned to share diffusion with its neighbours as
    often as possible. If `axis_net` is given, the last group's right end
    prefers it (to share diffusion across the axis)."""
    options = [[g, g.flip()] for g in groups]
    # best[i][k]: ((shares, unflipped), choices) for groups[:i+1] with
    # option k last: the most shares, however many groups that flips, and
    # of those, the most groups unflipped.
    best: list[list[tuple[tuple[int, int], list[int]]]] = [
        [((0, 1), [0]), ((0, 0), [1])]
    ]
    for i in range(1, len(groups)):
        row = []
        for k in (0, 1):
            candidates = []
            for j in (0, 1):
                (shares, unflipped), choices = best[i - 1][j]
                previous, current = options[i - 1][j], options[i][k]
                if (
                    previous.regions[-1] == current.regions[0]
                    and previous.width == current.width
                ):
                    shares += 1
                candidates.append(((shares, unflipped + 1 - k), choices + [k]))
            row.append(max(candidates, key=lambda c: c[0]))
        best.append(row)
    final = []
    for k in (0, 1):
        (shares, unflipped), choices = best[-1][k]
        if axis_net is not None and options[-1][k].regions[-1] == axis_net:
            shares += 1
        final.append(((shares, unflipped), choices))
    _, choices = max(final, key=lambda c: c[0])
    return [options[i][k] for i, k in enumerate(choices)]


def plan(
    lines: Sequence[Line],
    devices: Mapping[str, circuit_pb2.Mosfet],
    net_image: Mapping[str, str],
    device_image: Mapping[str, str],
) -> list[Row]:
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
    rows: list[Row] = []
    for line in reversed(lines):
        if line.tap:
            rows.append(TapRow(line, line.tap, kind=""))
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
        rows.append(MosRow(line, groups, symmetric, images))
    # Tap kinds from the bulk nets of the transistor rows.
    for row in rows:
        if isinstance(row, TapRow):
            kinds = {
                "ptap" if g.mosfet.polarity == circuit_pb2.NMOS else "ntap"
                for other in rows
                if isinstance(other, MosRow)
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
    kinds = [row.kind if isinstance(row, TapRow) else _kind(row) for row in rows]
    for i, row in enumerate(rows):
        if isinstance(row, TapRow) and row.kind == "ntap":
            j, k = i, i
            while j > 0 and in_well(kinds[j - 1]):
                j -= 1
            while k < len(rows) - 1 and in_well(kinds[k + 1]):
                k += 1
            if "pmos" not in kinds[j : k + 1]:
                raise RowsError(
                    f"line {row.line.number}: tap {row.net} is a well's tap, but "
                    "no PMOS row is in its well: put it next to one"
                )
    return rows


def in_well(kind: str) -> bool:
    return kind in ("pmos", "ntap")


def _kind(row: MosRow) -> str:
    return "nmos" if row.groups[0].mosfet.polarity == circuit_pb2.NMOS else "pmos"


def sides(row: MosRow) -> tuple[set[str], set[str]]:
    """The nets of a row's sources and drains, and of its gates."""
    groups = row.groups + row.images
    sd = {net for g in groups for net in g.regions}
    gates = {g.mosfet.g for g in groups}
    return sd, gates


def lost_nets(rows: Sequence[Row], image: Mapping[str, str]) -> set[str]:
    """The lost nets: those of mirrored rows that have no image (see
    `mirroring`)."""
    return {
        net
        for row in rows
        if isinstance(row, MosRow) and row.symmetric
        for net in set().union(*sides(row))
        if net not in image
    }


def twin_nets(rows: Sequence[Row], lost: Collection[str]) -> dict[str, str]:
    """Each lost net's twin, if it has one: the other of two lost nets that
    the mirrored rows map only to each other, or to themselves, as they do
    a current-mirror load's diode node and output (its drains map each to
    the other, its gates the diode node to itself). Lost nets that map to
    more than one other have no twin."""
    near: dict[str, set[str]] = defaultdict(set)
    for row in rows:
        if not (isinstance(row, MosRow) and row.symmetric):
            continue
        for group, image in zip(row.groups, row.images):
            for terminal in ("d", "g", "s", "b"):
                a = getattr(group.mosfet, terminal)
                b = getattr(image.mosfet, terminal)
                if a != b and a in lost:
                    near[a].add(b)
                    near[b].add(a)
    return {
        net: other
        for net, others in near.items()
        if len(others) == 1
        for other in others
        if near[other] == {net}
    }


def _places(
    rows: Sequence[Row], ups: Sequence[bool]
) -> dict[str, set[tuple[str, int]]]:
    """Where each net must be joined, for rows turned as `ups` says: the
    channels it is in (channel i is below row i), or the rails of its tap
    rows, which it reaches directly from the channels next to them."""
    places: dict[str, set[tuple[str, int]]] = defaultdict(set)
    rails: dict[int, str] = {
        i: row.net for i, row in enumerate(rows) if isinstance(row, TapRow)
    }
    mos_rows = [(i, row) for i, row in enumerate(rows) if isinstance(row, MosRow)]
    for (i, row), up in zip(mos_rows, ups):
        sd, gates = sides(row)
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


def orientations(rows: Sequence[Row]) -> list[tuple[bool, ...]]:
    """The ways to turn the transistor rows (sources and drains up or
    down, bottom up), those that join nets in the fewest places first."""
    count = sum(isinstance(row, MosRow) for row in rows)
    if count > 12:
        raise RowsError("at most 12 rows of transistors")
    ways = list(itertools.product((True, False), repeat=count))
    return sorted(
        ways, key=lambda ups: sum(len(p) - 1 for p in _places(rows, ups).values())
    )
