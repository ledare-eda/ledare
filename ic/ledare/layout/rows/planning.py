"""Planning the rows of a plan: the transistor rows' finger groups, which
way they are turned, and the tap rows' kinds (`plan`); and the nets of
mirrored rows that have no image (`lost_nets`; see `mirroring`).

Rows are bottom up: row 0 is the plan's last row, as it is a picture's
last line. A transistor row (`MosRow`) holds its groups left to right,
each some fingers of one device (`mos.Group`), turned to share diffusion
with its neighbours; a mirrored row holds its left half's groups, and its
right half's as the left half's images, in the same order and turned the
same way, which `building` draws and mirrors. A row's kind is "nmos" or
"pmos", and a tap row's "ptap" (substrate taps, the bulk of NMOS rows) or
"ntap" (well taps, the bulk of PMOS rows), as `mos.Row.kind`; PMOS rows
and well taps are in an n-well (`in_well`), and a run of neighbouring
rows in one shares it.

A transistor row's `up` is which way the plan turns it (`Transistors.sd`):
sources and drains up (True) or down; and up, until the generator turns
it, where a partial plan leaves its turning open. Channel i is below row
i, so a row's terminals that face up are in channel i + 1, and those that
face down in channel i.

Errors about a row start with its source: the line of code that wrote
it, or, in the tests, a picture's "line 4". After `plan`, every name in the rows is a
core MOSFET of the schematic, each device's fingers are split evenly
between its places, mirrored places have as many fingers, each tap row
is the bulk of transistors of one polarity, and each well tap row has a
PMOS row in its well.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.rows.plan import (
    RowsError,
    Source,
    Taps,
    Transistors,
    located,
    tap_item,
)


@dataclass
class MosRow:
    # Where the plan's row was written, for errors: "ota_layout.py:27", or a
    # test's picture's "line 4".
    source: Source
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
    source: Source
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
    rows: Sequence[Taps | Transistors],
    devices: Mapping[str, circuit_pb2.Mosfet],
    net_image: Mapping[str, str],
    device_image: Mapping[str, str],
) -> list[Row]:
    """The planned rows of a plan's `rows` (from the top down), bottom up,
    with their groups, turned as the plan says."""
    counts: dict[str, int] = defaultdict(int)
    for row in rows:
        if isinstance(row, Transistors):
            for name in row.left + (row.right or ()):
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
                f"its {count} places in the rows"
            )
        fingers[name] = total // count
        if m.device_class != "core":
            raise RowsError(
                f"{name} is a {m.device_class} device; rows only draw core devices"
            )
    planned: list[Row] = []
    for row in reversed(rows):
        if isinstance(row, Taps):
            planned.append(TapRow(row.source, row.net, kind=""))
            continue
        groups = [mos.Group(n, devices[n], fingers[n]) for n in row.left]
        symmetric = row.right is not None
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
                        located(
                            row.source,
                            f"{g.device} and {image} are mirror images but have "
                            f"{g.fingers} and {fingers[image]} fingers per place",
                        )
                    )
                images.append(mos.Group(image, devices[image], g.fingers, g.flipped))
        up = row.sd != "down"
        planned.append(MosRow(row.source, groups, symmetric, images, up=up))
    # Tap kinds from the bulk nets of the transistor rows.
    for row in planned:
        if isinstance(row, TapRow):
            kinds = {
                "ptap" if g.mosfet.polarity == circuit_pb2.NMOS else "ntap"
                for other in planned
                if isinstance(other, MosRow)
                for g in other.groups
                if g.mosfet.b == row.net
            }
            if len(kinds) != 1:
                raise RowsError(
                    located(
                        row.source,
                        f"{tap_item(row.net)} must be the bulk of NMOS or of PMOS "
                        "transistors in the rows",
                    )
                )
            row.kind = kinds.pop()
    # A well's taps are for the PMOS rows in it.
    kinds = [row.kind if isinstance(row, TapRow) else _kind(row) for row in planned]
    for i, row in enumerate(planned):
        if isinstance(row, TapRow) and row.kind == "ntap":
            j, k = i, i
            while j > 0 and in_well(kinds[j - 1]):
                j -= 1
            while k < len(planned) - 1 and in_well(kinds[k + 1]):
                k += 1
            if "pmos" not in kinds[j : k + 1]:
                raise RowsError(
                    located(
                        row.source,
                        f"{tap_item(row.net)} is a well's tap, but no PMOS row is in "
                        "its well: put it next to one",
                    )
                )
    return planned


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
