"""Groups of gf180mcuD's via2 cuts placed by hand, each cut a via of its
own, that the PDK's decks read as an array under its space or don't
(`lowering._cluster_gaps`): for the lowering's reading of them, and for
its check against both decks that Ledare runs (cluster_gaps_check_test).

- STAGGER: rows of four cuts, each next row's in the gaps of the row
  before, 0.04 um along x from each neighbour and 0.30 um above it: no
  two face each other within the decks' 0.40 um across rows, but the
  grown squares of each row's cuts merge into a band that the next row's
  overlap, so the decks' shrinking keeps them one cluster, an array.
- CHECKER: a checkerboard of cuts 0.25 um apart both ways, diagonally, no
  two facing: their grown squares meet only at corners, which the
  shrinking parts, so none is an array, though they stand 0.354 um apart.
- SQUARE: four vias of 2 x 2 cuts at the cuts' space, 0.40 um apart both
  ways (an array, by facing cuts), and SQUARE_APART, 0.405 um (none).
- THIN: 2 x 8 cuts and 6 x 2 beside their foot, 0.30 um apart, at the
  cuts' space: an L whose arms are 0.78 um wide, an array to the
  lowering, as to the DRC package's deck by its words ("the PDK omits
  those same narrow-run clusters"), which the PDK's deck drops for its
  narrow parts; but neither deck finds it (MISSES).
- DIAGONAL: a 4 x 4 array at 0.36 um and a cut 0.25 x 0.255 um off its
  corner, which only the DRC package's deck holds, 0.357 um from it.
- SPACED: a 4 x 4 array at 0.30 um, which the PDK's deck holds.
- FEW: 4 x 3 cuts at the cuts' space and one beside them, 13 cuts: none.
"""

from __future__ import annotations

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect

LAYER = "via2"
SIZE = 260


def grid(x: int, y: int, columns: int, rows: int, space: int) -> list[tuple[int, int]]:
    """`columns` x `rows` cuts' corners, `space` apart, from (x, y)."""
    return [
        (x + i * (SIZE + space), y + j * (SIZE + space))
        for i in range(columns)
        for j in range(rows)
    ]


def cuts(corners: list[tuple[int, int]]) -> list[tuple[str, Shape]]:
    """A via of its own at each of `corners`."""
    return [
        (f"v{k}", Shape(LAYER, Rect(x, y, x + SIZE, y + SIZE), "a"))
        for k, (x, y) in enumerate(corners)
    ]


def _stagger(dx: int, dy: int) -> list[tuple[int, int]]:
    pitch = 2 * SIZE + 2 * dx
    return [
        (i * pitch + (j % 2) * (SIZE + dx), j * (SIZE + dy))
        for i in range(4)
        for j in range(4)
    ]


def _square(gap: int) -> list[tuple[int, int]]:
    side = 2 * SIZE + 260
    return [
        corner
        for x, y in ((0, 0), (side + gap, 0), (0, side + gap), (side + gap, side + gap))
        for corner in grid(x, y, 2, 2, 260)
    ]


_CORNER = 4 * (SIZE + 360) - 360

# Each case's cuts, and whether the decks read them as an array under its
# space.
CASES: dict[str, tuple[list[tuple[str, Shape]], bool]] = {
    "stagger": (cuts(_stagger(40, 300)), True),
    "checker": (
        cuts(
            [
                (i * (SIZE + 250), j * (SIZE + 250))
                for i in range(8)
                for j in range(8)
                if (i + j) % 2 == 0
            ]
        ),
        False,
    ),
    "square": (cuts(_square(400)), True),
    "square_apart": (cuts(_square(405)), False),
    "thin": (
        cuts(grid(0, 0, 2, 8, 260) + grid(2 * SIZE + 260 + 300, 0, 6, 2, 260)),
        True,
    ),
    "diagonal": (
        cuts(grid(0, 0, 4, 4, 360) + [(_CORNER + 250, _CORNER + 255)]),
        True,
    ),
    "spaced": (cuts(grid(0, 0, 4, 4, 300)), True),
    "few": (cuts(grid(0, 0, 4, 3, 260) + [(4 * (SIZE + 260) - 260 + 300, 0)]), False),
}

# By deck, as the DRC report names it, the cases that the lowering reads
# as an array under its space and the deck doesn't find, and why: each deck
# holds a part of V2.2b, which the two hold together, but for the thin L.
MISSES: dict[str, dict[str, str]] = {
    "gf180mcu.drc": {
        "thin": (
            "the PDK's deck drops a cluster with a part narrower than 1.86 um "
            "(via.rb:45-46)"
        ),
        "diagonal": (
            "the PDK's deck holds the space only between cuts that face each "
            "other by 0.26 um or more (via.rb:48, projecting >= 0.26)"
        ),
    },
    "own.drc": {
        **{
            case: (
                "the DRC package's deck leaves to the PDK's the arrays that the "
                "PDK's holds (cuts.drc:20-23)"
            )
            for case in ("stagger", "square", "spaced")
        },
        "thin": (
            "the DRC package's deck finds the PDK's narrow clusters with "
            "projection_limits(1.86..1860) (cuts.drc:18), whose integer end "
            "KLayout reads in database units, 1.86 um, so it finds none, takes "
            "the PDK's deck to hold the L, and leaves it to it, which drops it"
        ),
    },
}
