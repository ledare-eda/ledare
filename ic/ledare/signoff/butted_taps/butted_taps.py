"""The butted taps' check of a finished cell: each of the block's devices
at an outer end of a row of its fingers whose source is on its body's
net, against a tap butted there, in the sign-off report's findings.

GF180MCU's LU.8 asks that "Butted substrate contact to source is always the
best for latch-up immunity wherever possible", and its 14.3.4 item 3 to
"Use butted source and substrate contacts as much as possible". The check
reads "wherever possible" as wherever the rows can butt a tap
(`row(..., butted=True)`, ic/ledare/layout/devices/mos.py): at a row's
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
without a finding."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.pdk import signoff_pb2
from ic.ledare.signoff import report_pb2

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
    modules = {m.name: m for m in package.modules}
    devices = {
        d.name: d.mosfet
        for d in modules[package.top].netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }
    taps = [s for s in cell.shapes if s.layer == "tap"]
    out: list[End] = []
    for along, row in rows([f for f in found if not f.path]):
        sides = ("left", "right") if along == "y" else ("bottom", "top")
        for side, order in zip(sides, (row, row[::-1]), strict=True):
            end = next((f for f in order if f.device in devices), None)
            if end is None:
                continue
            mosfet = devices[end.device]
            body = mosfet.b
            if body not in (mosfet.s, mosfet.d) or mosfet.s == mosfet.d:
                continue
            run = order[0].diffusion
            butted = any(t.net == body and _abuts(t.rect, run, side) for t in taps)
            out.append(End(end.device, body, run, side, butted))
    return sorted(out, key=lambda e: (e.device, e.diffusion, e.side))


def rows(
    found: Sequence[fingers_lib.Finger],
) -> list[tuple[fingers_lib.Direction, list[fingers_lib.Finger]]]:
    """`found`'s rows, each of fingers of one direction whose channels
    overlap across the row, ordered along it, with their direction; the
    source's distance to its taps reads them too
    (signoff/source_taps/source_taps.py)."""
    rows: list[tuple[fingers_lib.Direction, list[fingers_lib.Finger]]] = []
    for along in ("y", "x"):
        across: Callable[[Rect], tuple[int, int]] = (
            (lambda r: (r.y0, r.y1)) if along == "y" else (lambda r: (r.x0, r.x1))
        )
        lined = sorted(
            (f for f in found if f.direction == along), key=lambda f: across(f.channel)
        )
        clusters: list[list[fingers_lib.Finger]] = []
        for finger in lined:
            low, _ = across(finger.channel)
            if clusters and low < max(across(f.channel)[1] for f in clusters[-1]):
                clusters[-1].append(finger)
            else:
                clusters.append([finger])
        for cluster in clusters:
            key = (lambda f: f.channel.x0) if along == "y" else (lambda f: f.channel.y0)
            rows.append((along, sorted(cluster, key=key)))
    return rows


def _abuts(tap: Rect, run: Rect, side: str) -> bool:
    """Whether `tap` abuts the run of diffusion `run` at its `side`."""
    if side in ("left", "right"):
        edge = tap.x1 == run.x0 if side == "left" else tap.x0 == run.x1
        return edge and tap.y0 < run.y1 and run.y0 < tap.y1
    edge = tap.y1 == run.y0 if side == "bottom" else tap.y0 == run.y1
    return edge and tap.x0 < run.x1 and run.x0 < tap.x1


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
    short: dict[str, list[End]] = {}
    for end in ends(cell, package, fingers):
        if not end.butted:
            short.setdefault(end.device, []).append(end)
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=device,
            source=hazard.source,
            guideline=hazard.guideline,
            context=(
                f"its source on {found[0].net}, its body's net, stands at its "
                f"row's {_and([e.side for e in found])} end"
                f"{'' if len(found) == 1 else 's'}, where the rows can butt a "
                f"tap, and none butts it there; {hazard.limits.rule} asks for "
                "a butted tap wherever possible"
            ),
        )
        for device, found in sorted(short.items())
    ]


def held(
    cell: Cell,
    package: circuit_pb2.Package,
    fingers: Sequence[fingers_lib.Finger] | None = None,
) -> int:
    """How many devices of the block the check holds (`ends`)."""
    return len({e.device for e in ends(cell, package, fingers)})


def _and(words: Sequence[str]) -> str:
    unique = list(dict.fromkeys(words))
    return unique[0] if len(unique) == 1 else " and ".join(unique)
