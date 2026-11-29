"""The row of diffusion that a PDK asks for between a large marker that
keeps the diffusion fill out and a transistor's channel (decisions/rows.md,
"A channel near a large fill-excluding marker needs a substrate tie row
between them, ..."): GF180MCU's DCF.8b of RES_MK and DCF.11b of NDMY,
"There must be at least one row of dummy COMP (or substrate tie) between"
the marker "and the transistor channel active if" the marker's "both side
(x and y) dimensions are greater than" 80 um (`LayoutRules.
intervening_rows`, `InterveningRows` in ledare/pdk/pdk.proto).

`unprotected` holds a finished cell to the rule as the DRC package's own
deck reads it (drc/gf180mcuD/sections/dummy_rows.drc), flat, whoever
drew the marker, the channel or the row, so that `Layout.finish` refuses
what the deck would find, naming the tap row that answers it, before the
DRC test does:

- a region of a layer is its shapes merged as KLayout merges them,
  shapes that touch at a corner alone joined (`_merged`), which isn't
  how Ledare's connectivity joins conductors (`regions`);
- a marker is a region of its layer, which needs a row where its
  bounding box is larger than the figure both ways;
- a channel is a region of diffusion under poly, a tap's diffusion among
  the diffusion as GF180MCU's COMP is both, but for one that touches a
  resistor's marker or body; its active, the region of diffusion that
  holds it, needs a row where an edge of it faces one of the marker's
  nearer than the fill's reach, DCF.1a's 20 um, as the deck's
  `separation` finds them (`separation`): parallel edges on the outer
  sides of each other, by their Euclidean distance, so that diffusion
  wholly inside the marker needs none, and further off the foundry's fill
  draws the row (the package's reading);
- a row is a contacted substrate tie: diffusion under the p implant, of
  a region that a contact touches, outside the n-wells; the corridor
  between the marker's box and the channel's, across the larger of their
  gaps in x and in y, as wide as the channel's side and `gap_nm` past
  each end, its corners sorted where the channel stands inside the
  marker's box, as `RBA::Box` sorts them, must hold rows that cover the
  channel's side from end to end, the first reaching its near end, with
  gaps of at most `gap_nm`, DCF.2a's space between the fill's squares.

Ledare draws no dummy COMP, so its rows are taps: a tap row of the
substrate's net, which spans the rows (`tap`), a resistor row's tap, a
butted tap. The figures are the descriptor's; a PDK that asks for no such
row leaves `intervening_rows` unset, and the check holds nothing.

The check is the crate `intervening_rows` (ledare/layout/finish/), which
this module calls through ledare.layout._core (proposals/done/layout_in_rust.md,
step 3), with the descriptor's figures as it reads them from its message:
each takes exactly the types that it states, a str, exactly a list or a
tuple of `Shape`s or of `Rect`s, a boundary's edges exactly tuples of a
str and three ints, and refuses any other with a TypeError that names its
type; names are valid Unicode text, lengths ints of 64 bits, and `named`
gives exactly a str.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence

from ledare.layout import _core
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.pdk import pdk_pb2


def _joined(a: Rect, b: Rect) -> bool:
    """Whether `a` and `b` share area, an edge or a corner, as KLayout's
    merge joins polygons."""
    return _core.intervening_rows_joined(a, b)


def _merged(rects: Sequence[Rect]) -> list[list[Rect]]:
    """`rects` grouped into the regions that KLayout's merge makes of them,
    those joined (`_joined`), transitively: each group in the order of its
    first rectangle, the groups in the order of theirs, each the rectangles
    given."""
    return _core.intervening_rows_merged(rects)


# An edge of a region's boundary: the side that faces out of the region,
# "left", "right", "bottom" or "top"; where it stands across (its x of a
# left or right edge, its y else); and where it runs from and to along.
Edge = tuple[str, int, int, int]


def boundary(rects: Sequence[Rect]) -> list[Edge]:
    """The edges of the union of `rects`, a region, each with the side that
    faces out of it, collinear stretches joined: by their sides' words,
    then where they stand across, then along."""
    return _core.intervening_rows_boundary(rects)


def separation(marker: Sequence[Edge], active: Sequence[Edge]) -> float | None:
    """The least distance between an edge of `marker` and one of `active`
    that face each other, each on the other's outer side, by the Euclidean
    distance between them, as KLayout's `separation` with the `euclidian`
    metric measures two layers' regions, whose default ignores edges at
    90 degrees: 0 where they abut, which it finds too, collinear edges
    counting only where their spans touch or overlap (it pairs no
    collinear edges further apart along), and None where no edges face
    each other, as of a region wholly inside the other. A KeyError of a
    marker's side of no word."""
    return _core.intervening_rows_separation(marker, active)


def unprotected(
    cell: str,
    shapes: Sequence[Shape],
    rules: pdk_pb2.LayoutRules,
    named: Callable[[Rect], str] = lambda _: "",
) -> list[str]:
    """What breaks `rules`' intervening rows in `shapes`, the flat shapes
    of the cell `cell`: each channel whose diffusion is nearer a large
    marker than the fill's reach, edge to facing edge (`separation`),
    without a row crossing the space between them, naming the marker, the
    channel, as `named` names where it is (a row's name, "" where it is no
    row's), asked of each channel that a problem names, and the tap row
    that answers it, of the net of the cell's substrate ties, where it has
    one, and of a channel beside the marker, as the deck's corridor runs
    across x, a guard ring, whose column answers it. None where the
    descriptor asks for no row."""
    figures = rules.intervening_rows
    return _core.intervening_rows_unprotected(
        cell,
        shapes,
        [(marker.layer, marker.rule) for marker in figures.markers],
        figures.marker_side_nm,
        figures.reach_nm,
        figures.gap_nm,
        named,
    )
