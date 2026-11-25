"""The butted taps' check of a finished cell: each of the block's devices
at an outer end of a row of its fingers whose source is on its body's
net, against a tap butted there, in the sign-off report's findings.

GF180MCU's LU.8 asks that "Butted substrate contact to source is always the
best for latch-up immunity wherever possible", and its 14.3.4 item 3 to
"Use butted source and substrate contacts as much as possible". The check
reads "wherever possible" as wherever the rows can butt a tap
(`row(..., butted=True)`, ledare/layout/devices/mos.py): at a row's
outer ends, the device nearest each, past any dummies, which the rows turn
to put its source there where they butt it, whichever of its terminals
stands there now; a source between gates, or at a mirrored row's axis,
they can't. A
row is the fingers whose channels overlap across it, so that frames side
by side in one band are read as one row, their inner ends not held. It
holds the block's own devices, the cell's own fingers (`fingers.Finger`,
its path ""), as a placed block's rows are its own layout's, which its own
sign-off holds. A device is held where its source is on its body's net, by
the circuit, and it is at a row's outer end; it falls short where no tap
on that net abuts the row's diffusion there. The rows' own check
(`techniques.unbutted`, in `Layout.finish`) holds a row that states its
taps butted to drawing them, so a stated device never falls short here.

Its item is the device, by its name, as the well bias names one ("M3").
The rule states no figure, so a finding has value, limit and ratio 0, and
every one falls short; its `context` says which end and net. The
descriptor's answer says whether it runs: by its rule (`limits`); a hazard
that a deck answers is DRC's, and one that is unchecked the report lists
without a finding.

The check is the crate `butted_taps`' (butted_taps.rs), which this module
calls through the sign-off report's extension, `ledare.signoff._report`,
the fingers and the cell's own taps as plain data and the circuit and the
answer as their bytes (proposals/layout_in_rust.md, step 15b)."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import cast

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.cell_tree import rect
from ledare.signoff.messages import serialized

HAZARD = "butted_taps"


@dataclass(frozen=True)
class End:
    """A row's outer end, its nearest device's source on its body's net:
    the device, the net, the outermost run of diffusion, its side ("left"
    or "right", "bottom" or "top" for gates along x), and whether a tap on
    the net abuts the run there."""

    device: str
    net: str
    diffusion: Rect
    side: str
    butted: bool


_Finger = tuple[str, str, str, tuple[int, int, int, int], tuple[int, int, int, int]]


def _fingers(found: Sequence[fingers_lib.Finger]) -> list[_Finger]:
    return [
        (f.path, f.device, f.direction, rect(f.channel), rect(f.diffusion))
        for f in found
    ]


def _taps(cell: Cell) -> list[tuple[str, tuple[int, int, int, int]]]:
    """The cell's own taps, by their nets."""
    return [(s.net, rect(s.rect)) for s in cell.shapes if s.layer == "tap"]


def ends(
    cell: Cell,
    package: circuit_pb2.Package,
    found: Sequence[fingers_lib.Finger] | None = None,
) -> list[End]:
    """Each outer end of a row of the block's own fingers in finished `cell`,
    whose circuit is `package`, where the device nearest it, past any
    dummies, has its source on its body's net, by the circuit, whichever
    of its terminals stands there: by device and side, with whether a tap
    on that net abuts the row's diffusion there. A row is the fingers whose
    channels overlap across it, left to right (bottom to top for gates
    along x). The cell's fingers are found where they aren't given. Raises
    a FingerError where its fingers can't be recognised."""
    if found is None:
        found = fingers_lib.fingers(cell, package)
    out = _report.butted_ends(
        _fingers(found),
        serialized(package, circuit_pb2.Package, "modules"),
        _taps(cell),
    )
    return [End(d, net, Rect(*run), side, butted) for d, net, run, side, butted in out]


def rows(
    found: Sequence[fingers_lib.Finger],
) -> list[tuple[fingers_lib.Direction, list[fingers_lib.Finger]]]:
    """`found`'s rows, each of fingers of one direction whose channels
    overlap across the row, ordered along it, with their direction; the
    source's distance to its taps reads them too
    (signoff/source_taps/source_taps.py)."""
    return [
        (cast(fingers_lib.Direction, along), [found[i] for i in row])
        for along, row in _report.butted_rows(_fingers(found))
    ]


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    hazard: signoff_pb2.ButtedTaps,
    *,
    fingers: Sequence[fingers_lib.Finger] | None = None,
) -> list[report_pb2.SignoffFinding]:
    """The butted taps' findings of finished `cell`, whose circuit is
    `package`: each device at a row's end (`ends`) that no tap butts, by
    its item, once; none where the PDK doesn't answer the hazard by its
    rule."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    if fingers is None:
        fingers = fingers_lib.fingers(cell, package)
    out = _report.butted_findings(
        _fingers(fingers),
        serialized(package, circuit_pb2.Package, "modules"),
        _taps(cell),
        serialized(hazard, signoff_pb2.ButtedTaps, "limits"),
    )
    return [report_pb2.SignoffFinding.FromString(f) for f in out]


def held(
    cell: Cell,
    package: circuit_pb2.Package,
    fingers: Sequence[fingers_lib.Finger] | None = None,
) -> int:
    """How many devices of the block the check holds (`ends`)."""
    if fingers is None:
        fingers = fingers_lib.fingers(cell, package)
    return _report.butted_held(
        _fingers(fingers),
        serialized(package, circuit_pb2.Package, "modules"),
        _taps(cell),
    )
