"""The junctions that a block states its circuit may forward-bias
(`ForwardBiased`, ledare/schematic/intents.py), as its layout draws them:
GF180MCU's 14.3 asks that "those diffusions must be marked by the
"Latchup_MK" layer with zero overlap to that diffusion and follow the I/O
latchup rules", whose IO.1 (a1) and IO.3 (a1) surround the diffusion by
its region's own taps.

`Layout.finish` draws the PDK's marker (`LayoutRules.latchup_mark`, none on
a PDK without one) over each run of diffusion that holds a stated device's
fingers, every diffusion shape that joins it, so that the marker coincides
with the COMP polygon (`marks`), and refuses a stated device whose row no
guard ring surrounds (`unringed`). Where the PDK gives a second ring's
figures (`LayoutRules.second_ring`, GF180MCU's IO.1 to IO.4), it refuses
one whose ring no second ring of the other region's taps surrounds, and
holds the finished cell to them (`second_rings`): the second ring's
width and contacts and its space from the marked diffusion; and the tap
distance of the other polarity's diffusion near a marked one, on the
assembled cell, its children's markers among them (`near_taps`). The layout draws by
the statement, never by a simulation; the voltage check holds the
statement to the simulations (ledare/signoff/voltages/voltages.py).

The checks are the crate `latchup` (finish/latchup.rs), which this module
calls through ledare.layout._core (proposals/layout_in_rust.md, step 3).
They take exactly the types that they state, read whole before they run:
`shapes` a list or a tuple of `Shape`s or a cell's `Shapes`, `mosfets` a dict of strs to the
circuit's `Mosfet`s, `stated` a set, a frozenset, a dict, a list or a tuple
of strs, `layer` a str, `native` None or the rows' `NativeRows`, its rows'
and rings' records of the rows' own classes, and `figures` the PDK's
`SecondRing`. Anything else is a TypeError that names its type. Names are
valid Unicode text. A list's or a tuple's stated name stands as often as it
is there, as the Python's sorted loops met it, a set's once. Where the
Python read a set of rectangles in its order, the crate reads them in the
order that CPython's set iterated them, as its `set_order` holds. Lengths
and areas are read in 128 bits, where Python's ints were exact: a second
ring of nothing to bound is `Rect.bounding`'s ValueError, a hole's edge past
64 bits `Rect`'s OverflowError, and an area past 128 bits `union_area`'s,
as the Python raised them; a float is compared with an int exactly.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.layout import _core
from ledare.layout.cell import Shape
from ledare.layout.cell import Shapes as CellShapes
from ledare.layout.rows.native import NativeRows
from ledare.pdk import pdk_pb2

# The shapes that the checks take, exactly a list or a tuple of them, and
# the stated devices' names, exactly a set, a frozenset, a dict, a list or
# a tuple of them.
Shapes = list[Shape] | tuple[Shape, ...] | CellShapes
Names = set[str] | frozenset[str] | dict[str, object] | list[str] | tuple[str, ...]


def marks(
    shapes: Shapes,
    mosfets: dict[str, circuit_pb2.Mosfet],
    stated: Names,
    layer: str,
) -> list[Shape]:
    """The marker on `layer` over the runs of diffusion, among a cell's own
    `shapes`, that hold the channels of the `stated` devices of `mosfets`:
    each diffusion shape that joins such a run, so that the markers'
    union is the run's, at zero overlap."""
    return _core.latchup_marks(shapes, mosfets, stated, layer)


def unringed(native: NativeRows | None, stated: Names) -> list[str]:
    """Why the rows don't surround each `stated` device by a guard ring of
    its region's taps, as GF180MCU's IO.1 (a1) and IO.3 (a1) ask of a
    diffusion that a circuit may forward-bias: a row that holds it, each of
    them where its fingers span several, stands in no ring (`ring`), or no
    row of the rows draws it."""
    return _core.latchup_unringed(native, stated)


def second_rings(
    shapes: Shapes,
    native: NativeRows | None,
    mosfets: dict[str, circuit_pb2.Mosfet],
    stated: Names,
    figures: pdk_pb2.SecondRing,
) -> list[str]:
    """What of the PDK's second ring `figures` the cell's own `shapes` fall
    short of around each `stated` device, in each row that holds it whose
    ring surrounds it (`unringed` holds the rest): that ring stands in a
    second ring, of the other region's taps (`NativeRing.around`, IO.1 a2
    and IO.3 a2), each of whose sides is at least `width_nm` wide and
    whose contacts are more than `contact_ratio` of its tap's area (IO.2,
    IO.4), each measured once however many rows it surrounds; and the
    device's marked runs in the row are at most `space_nm` from that
    second ring on each side. The tap distance near the marked diffusion is
    the assembled cell's (`near_taps`)."""
    return _core.latchup_second_rings(shapes, native, mosfets, stated, figures)


def near_taps(shapes: Shapes, layer: str, figures: pdk_pb2.SecondRing) -> list[str]:
    """What of the near figures of `figures` the assembled cell's `shapes`,
    flat, its children's among them (as `Layout.finish` reads a cell
    whole), fall short of: of each run of diffusion that the PDK's marker
    `layer` marks, whoever drew it, an NMOS's outside n-wells or a PMOS's in
    one, each run of the other polarity's diffusion within the near
    figure's reach of it, PMOS in an n-well near NMOS (IO.1 b), NMOS outside
    n-wells near PMOS (IO.3 b), at its furthest point within its distance
    of its region's taps' contacts, as the tap distance measures
    (layout/rows/taps/taps.py), around n-wells."""
    return _core.latchup_near_taps(shapes, layer, figures)
