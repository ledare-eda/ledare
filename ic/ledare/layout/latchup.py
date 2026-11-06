"""The junctions that a block states its circuit may forward-bias
(`ForwardBiased`, ic/ledare/schematic/intents.py), as its layout draws them:
GF180MCU's 14.3 asks that "those diffusions must be marked by the
"Latchup_MK" layer with zero overlap to that diffusion and follow the I/O
latchup rules", whose IO.1 (a1) and IO.3 (a1) surround the diffusion by
its region's own taps.

`Layout.finish` draws the PDK's marker (`LayoutRules.latchup_mark`, none on
a PDK without one) over each run of diffusion that holds a stated device's
fingers, every diffusion shape that joins it, so that the marker coincides
with the COMP polygon (`marks`), and refuses a stated device whose row no
guard ring surrounds (`unringed`). The layout draws by the statement, never
by a simulation; the voltage check holds the statement to the simulations
(ic/ledare/layout/signoff/voltages.py).
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.declarations import Transistors
from ic.ledare.layout.rows.native import NativeRows


def marks(
    shapes: Iterable[Shape],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    stated: Collection[str],
    layer: str,
) -> list[Shape]:
    """The marker on `layer` over the runs of diffusion, among a cell's own
    `shapes`, that hold the channels of the `stated` devices of `mosfets`:
    each diffusion shape that joins such a run, so that the markers'
    union is the run's, at zero overlap."""
    shapes = list(shapes)
    regions = [s.rect for s in shapes if s.layer == "diff"]
    channels = [c for d, c in fingers.channels(shapes, mosfets) if d in stated]
    marked: set[Rect] = set()
    frontier = [r for r in regions if any(_meets(r, c) for c in channels)]
    while frontier:
        rect = frontier.pop()
        if rect in marked:
            continue
        marked.add(rect)
        frontier += [r for r in regions if r not in marked and _meets(r, rect)]
    return [Shape(layer, r) for r in sorted(marked, key=lambda r: (r.y0, r.x0))]


def unringed(native: NativeRows | None, stated: Collection[str]) -> list[str]:
    """Why the rows don't surround each `stated` device by a guard ring of
    its region's taps, as GF180MCU's IO.1 (a1) and IO.3 (a1) ask of a
    diffusion that a circuit may forward-bias: its row stands in no ring
    (`ring`), or no row of the rows draws it."""
    problems: list[str] = []
    ringed = {name for r in (native.rings if native else ()) for name in r.rows}
    rows = {
        name: r.declaration.name
        for r in (native.rows if native else ())
        if isinstance(r.declaration, Transistors)
        for name in (*r.declaration.left, *(r.declaration.right or ()))
    }
    for device in sorted(stated):
        row = rows.get(device)
        if row is None:
            problems.append(
                f"{device} is stated forward-biased (ForwardBiased), but no row "
                "draws it, which a guard ring could surround: draw it in a "
                "row(...) within a ring(...)"
            )
        elif row not in ringed:
            problems.append(
                f"{device} is stated forward-biased (ForwardBiased), and its row "
                f"{row!r} stands in no guard ring, which GF180MCU's I/O latch-up "
                "rules ask of a forward-biased diffusion (IO.1 a1, IO.3 a1): "
                "state ring(...) around it"
            )
    return problems


def _meets(a: Rect, b: Rect) -> bool:
    """Whether `a` and `b` overlap or touch along an edge."""
    return (
        a.x0 <= b.x1
        and b.x0 <= a.x1
        and a.y0 <= b.y1
        and b.y0 <= a.y1
        and (min(a.x1, b.x1) > max(a.x0, b.x0) or min(a.y1, b.y1) > max(a.y0, b.y0))
    )
