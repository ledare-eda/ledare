"""Planning the rows: the transistor rows' finger groups, which way they
are turned, and the tap rows' kinds (`plan`).

Rows are bottom up: row 0 is the last row declared, as it is a picture's
last line. A transistor row (`MosRow`) holds its groups left to right,
each some fingers of one device (`mos.Group`), turned to share diffusion
with its neighbours; a mirrored row holds its left half's groups, and its
right half's as the left half's images, in the same order and turned the
same way, which `building` draws and mirrors. A row's kind is "nmos" or
"pmos", and a tap row's "ptap" (substrate taps, the bulk of NMOS rows) or
"ntap" (well taps, the bulk of PMOS rows), as `mos.Row.kind`; PMOS rows
and well taps are in an n-well (`in_well`), and a run of neighbouring
rows in one shares it.

A transistor row's `up` is which way its declaration turns it
(`Transistors.sd`): sources and drains up (True) or down; and up where the
turning is open, as the tests' rows leave it. Its `dummies` are its
declaration's (`Transistors.dummies`): dummy fingers at each of its outer
ends (`ends`), which the row draws (`mos.mos_row`), their gates on the
row's bulk. Its `marks` are its declaration's between its groups (a
mirrored row's left half's, which its right half's mirror): a sharing
mark makes its neighbours share their diffusion, whatever their widths,
so the groups are turned to put one net between them, or the row is
refused; a break mark keeps them apart (`mos.shares`).

Of the ways of turning a row that share as often, the planning takes the
one with the most groups unflipped (rows/planning.rs's `flips`); but where a matched group asks for the
same current direction (`plan`'s `current`), and its members' fingers
have their sources on the left in different fractions as the rows are
turned so, the rows that hold its members are turned another of those
ways that shares as often as drawn, the whole row (`shared`), where one
makes the fractions nearer (rows/planning.rs's `parallel`): the same
current direction as a placement choice, GF180MCU's MP.7.

Errors about a row start with its source: the line of code that declared
it, or, in the tests, a picture's "line 4". After `plan`, every name in the
rows is a core MOSFET of the schematic, each device's fingers are split evenly
between its places, mirrored places have as many fingers, each tap row
is the bulk of transistors of one polarity, and each well tap row has a
PMOS row in its well.

The planning is the rows' crate's (rows/planning.rs), which this calls:
it reads the declarations, the schematic's MOSFETs and a row's groups
(`mos.Group`) by their attributes, and gives each planned group's device,
fingers, turning and matching, of which this makes `mos.Group`s with the
devices' MOSFETs as they were given.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows import _placement
from ic.ledare.layout.rows.declarations import Source, Taps, Transistors, crate


@dataclass
class MosRow:
    # Where the row was declared, for errors: "ota_layout.py:27", or a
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
    # Dummy fingers at each outer end (see `mos.mos_row`).
    dummies: int = 0
    # A tap butted against each outer end, whose region is on the bulk
    # (see `mos.mos_row`).
    butted: bool = False
    # The marks between the groups (`mos.MARKS`), one fewer than the
    # groups, or none, which is no mark anywhere; a mirrored row's right
    # half's are the same, between its images.
    marks: tuple[str, ...] = ()

    @property
    def bulk(self) -> str:
        """The bulk net of the row's transistors."""
        return self.groups[0].mosfet.b

    def ends(self) -> list[str]:
        """The nets of the regions at the row's outer ends, where its
        dummies stand: its left and right ends', or each half's end away
        from the axis if it is mirrored."""
        if self.symmetric:
            return [self.groups[0].regions[0], self.images[0].regions[0]]
        return [self.groups[0].regions[0], self.groups[-1].regions[-1]]


@dataclass
class TapRow:
    source: Source
    net: str
    kind: str  # "ptap" or "ntap"
    # The guard ring of which the row is a tap, and the ring that that ring
    # surrounds, if any (`Taps.ring`, `Taps.around`).
    ring: str = ""
    around: str = ""


# A row as planned; `mos.Row` is a row as drawn.
Row = MosRow | TapRow

# By device, of its fingers that conduct: (those with their source on the
# left, all), as `directions` counts them.
Counts = dict[str, tuple[int, int]]


def shared(
    groups: Sequence[mos.Group], images: Sequence[mos.Group], marks: Sequence[str]
) -> int:
    """How often a row of `groups`, the left half of a mirrored row whose
    right half is `images` mirrored if there are any, shares diffusion as
    drawn: between neighbouring groups (`mos.shares`) in each half, a
    right half's between its images by the same marks, and at the axis,
    where both halves end on one net at one width (`building.build_mos`)."""
    return _placement.shared(groups, images, list(marks))


def directions(row: MosRow) -> Counts:
    """By device, the fingers of `row` that conduct, their source and drain
    on two nets, as drawn: (those with their source on the left, all). A
    group's fingers alternate, its first with its source on the left
    unless it is flipped; a mirrored row's right half is drawn as its
    images mirrored, which turns each of their fingers the other way. A
    row turned over (`MosRow.up`) keeps its left and right."""
    return dict(_placement.directions(row.groups, row.images))


def plan(
    rows: Sequence[Taps | Transistors],
    devices: Mapping[str, circuit_pb2.Mosfet],
    net_image: Mapping[str, str],
    device_image: Mapping[str, str],
    matched: Collection[str] = (),
    current: Sequence[Collection[str]] = (),
) -> list[Row]:
    """The planned rows of `rows` (from the top down), bottom up, with
    their groups, turned as their declarations say, those of the devices
    in `matched`, the schematic's matched transistors, matched
    (`mos.Group.matched`). `current` are the matched groups, by their
    members, that ask for the same current direction, whose rows are
    turned for it where turning them can: another way of turning them
    that shares diffusion as often, which makes the groups' fractions of
    fingers with their source on the left nearer."""
    found = crate.plan(rows, devices, net_image, device_image, matched, current)
    planned: list[Row] = []
    for row, (kind, groups, images, symmetric, up, marks) in zip(
        reversed(rows), found, strict=True
    ):
        if isinstance(row, Taps):
            planned.append(TapRow(row.source, row.net, kind, row.ring, row.around))
            continue
        planned.append(
            MosRow(
                row.source,
                [_group(devices, *g) for g in groups],
                symmetric,
                [_group(devices, *g) for g in images],
                up=up,
                dummies=row.dummies,
                marks=tuple(marks),
                butted=row.butted,
            )
        )
    return planned


def _group(
    devices: Mapping[str, circuit_pb2.Mosfet],
    device: str,
    fingers: int,
    flipped: bool,
    matched: bool,
) -> mos.Group:
    """The group that the Rust planned, of the device's MOSFET as given."""
    return mos.Group(device, devices[device], fingers, flipped, matched=matched)


def in_well(kind: str) -> bool:
    """Whether a row of `kind`, as `mos.Row.kind`, is in an n-well, by the
    rows' crate (rows/checking.rs)."""
    return _placement.in_well(kind)
