# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The cases that testdata/cornered.txtpb records, each with the meetings
that KLayout's width and space checks find (`klayout_cornered`), which the
crate `cornered` is held to (cornered_tests.rs), and with it `finish`'s
corners (the crate `connectivity`'s `notch_sites`) and the lowering's, but on the cases
of `EXACT`. Each case is chosen by what it tells apart, not by volume:
corner_cases.py's cases at sky130A's m1; each behaviour of the crate's doc;
a polygon past the box scanner's 100 edges; and the smallest cases on which
KLayout's answer would change with the order in which it scans a polygon or
the way it rounds a crossing to the grid, which a probe against KLayout
found among millions and shrank, a set for each change:

- `scan_order`: a polygon's pairs in its own order up to 100 edges, and
  the edge further right first past them, swapped;
- `hole_order`: the holes sorted by their points' count and then their
  points, reversed;
- `left_turn`: a contour turning left where the metal touches itself at a
  corner, turning right;
- `contour_start`: each contour from its least point by y and then x, by x
  and then y;
- `half_down`: a crossing's half rounded down, rounded up.

The crate computes the geometry exactly, so that no order decides its
answer; it gives KLayout's on each but those of `EXACT`.

`cornered_update` writes the file from them, the same bytes each time;
cornered_answers_test recomputes them through KLayout.
"""

import math
from collections.abc import Sequence

import klayout.db as kdb

from ledare.layout import corner_cases, cornered_pb2
from ledare.layout.connectivity import Cornered
from ledare.layout.geometry import Rect

PATH = "ledare/layout/testdata/cornered.txtpb"

HEADER = """\
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# proto-file: ledare/layout/cornered.proto
# proto-message: ledare.CorneredCases
#
# KLayout's answers, which the crate `cornered` is held to but on the cases
# where KLayout's arithmetic parts from the exact, which cornered_tests.rs
# names: each case's meetings as KLayout's width and space checks find them
# (cornered_answers.py). Written by cornered_update; don't edit it by hand.

"""

Box = tuple[int, int, int, int]

# sky130A's m1: its least space and least width.
_M1 = 140

_SQUARE = (0, 0, 10, 10)
_TOUCHING = [_SQUARE, (10, 10, 20, 20)]
_L = [(0, 0, 30, 10), (0, 0, 10, 30)]


def _scanned() -> list[Box]:
    """A polygon of 18 edges whose pair (2, 3) to (6, 1) the edge from (6, 1)
    up to (6, 2) shields only when the scanner hands it from its right
    edge."""
    return [
        (7, 0, 8, 6),
        (1, 4, 8, 8),
        (2, 0, 4, 6),
        (0, 0, 2, 3),
        (4, 2, 8, 4),
        (6, 1, 8, 2),
        (8, 6, 20, 7),
    ]


def _comb(teeth: int) -> list[Box]:
    """`_scanned` with a comb of `teeth` teeth far to its right: of 20, a
    polygon of 100 edges, whose pairs the scanner hands over in its order;
    of 21, one of 104, whose pairs it sweeps, the edge further right
    first."""
    comb = [(22 + 6 * k, 8, 24 + 6 * k, 12) for k in range(teeth)]
    return [*_scanned(), (20, 6, 150, 8), *comb]


# Two meetings 2^26 nm apart, one of a square greater by 1 whose float
# distance is the same, and whose first point comes first: Python orders it
# first.
_FAR = 1 << 26
_TIED = [
    _SQUARE,
    (_FAR + 10, 10, _FAR + 20, 20),
    (-_FAR - 10, -11, -_FAR, -1),
]


# Each case: its name, its rectangles, the width and the space.
CASES: list[tuple[str, list[Box], int, int]] = [
    *(
        (
            f"corner_cases_{name}",
            [(r.x0, r.y0, r.x1, r.y1) for r in draw(_M1, _M1)],
            _M1,
            _M1,
        )
        for name, (draw, _) in corner_cases.CASES.items()
    ),
    ("corner_gap_in_line", [_SQUARE, (13, 10, 20, 20)], 10, 10),
    ("corner_gap_diagonal", [_SQUARE, (13, 14, 20, 20)], 10, 10),
    # 5 apart: found under a space of 6, not of 5.
    ("corner_gap_under_the_space", [_SQUARE, (13, 14, 20, 20)], 10, 6),
    ("corner_gap_at_the_space", [_SQUARE, (13, 14, 20, 20)], 10, 5),
    ("neck", [_SQUARE, (7, 7, 20, 20)], 10, 10),
    ("touching_at_a_point", _TOUCHING, 10, 10),
    # The ends across the polygon that the point makes, too.
    ("touching_at_a_point_wide", _TOUCHING, 25, 25),
    ("no_width", _TOUCHING, 0, 10),
    ("no_space", _TOUCHING, 10, 0),
    ("unshielded", [_SQUARE, (13, 13, 20, 20)], 10, 10),
    ("shielded_by_a_strip", [_SQUARE, (11, -5, 12, 30), (13, 13, 20, 20)], 10, 10),
    (
        "square_between_corners",
        [_SQUARE, (11, 11, 15, 15), (16, 16, 26, 26)],
        10,
        10,
    ),
    ("facing", [_SQUARE, (13, 0, 20, 10)], 10, 10),
    ("facing_offset_up", [_SQUARE, (13, 5, 20, 15)], 10, 10),
    ("facing_offset_down", [_SQUARE, (13, -5, 20, 5)], 10, 10),
    ("perpendicular", _L, 10, 10),
    ("perpendicular_and_facing", [*_L, (13, 13, 30, 30)], 10, 10),
    # The boundary cut where it leaves a rectangle, and not where one holds it.
    ("space_cut_at_a_corner", [_SQUARE, (10, 0, 20, 10), (10, 13, 20, 20)], 10, 10),
    ("space_uncut", [(0, 0, 20, 10), (10, 13, 20, 20)], 10, 10),
    ("nothing", [], 10, 10),
    ("one_rectangle", [_SQUARE], 100, 100),
    ("polygon_order", _scanned(), 6, 1),
    ("a_hundred_edges", _comb(20), 6, 1),
    ("past_a_hundred_edges", _comb(21), 6, 1),
    # Two edges 4 mm long whose corners are the space apart: KLayout's
    # doubles find a stretch near enough, rounded to a point.
    ("long_edges_at_the_space", [(-10, -4000000, 0, 0), (4, 3, 10, 4000003)], 0, 5),
    # A square, 3541, whose correctly rounded root glibc's pow(x, 0.5) misses
    # by a bit.
    ("python_distance", [_SQUARE, (35, 64, 45, 74)], 0, 60),
    ("tied_float_distances", _TIED, 0, _FAR + 1),
    ("scan_order_1", [(0, 3, 2, 6), (1, 0, 4, 4), (0, 0, 3, 1)], 5, 1),
    ("scan_order_2", [(1, 1, 3, 6), (0, 5, 3, 6), (0, 0, 2, 3)], 5, 1),
    ("scan_order_3", [(0, 6, 2, 11), (0, 0, 2, 4), (1, 0, 9, 8)], 5, 4),
    (
        "hole_order_1",
        [
            (4, 14, 11, 15),
            (0, 8, 6, 16),
            (6, 0, 12, 8),
            (9, 4, 15, 12),
            (7, 10, 10, 14),
            (10, 15, 15, 17),
            (12, 12, 15, 17),
        ],
        7,
        3,
    ),
    (
        "hole_order_2",
        [
            (0, 5, 5, 6),
            (0, 7, 2, 11),
            (7, 4, 13, 10),
            (2, 11, 7, 16),
            (1, 0, 7, 5),
            (3, 8, 8, 12),
            (0, 4, 4, 10),
        ],
        5,
        1,
    ),
    ("left_turn_1", [(0, 0, 2, 3), (1, 1, 5, 5), (0, 5, 1, 6)], 5, 4),
    ("left_turn_2", [(0, 6, 5, 7), (5, 0, 9, 6), (7, 5, 12, 7)], 5, 8),
    ("left_turn_3", [(4, 5, 8, 11), (0, 3, 5, 7), (5, 0, 6, 3)], 5, 7),
    ("contour_start_1", [(2, 0, 4, 5), (0, 3, 3, 6), (1, 0, 3, 1)], 5, 8),
    ("contour_start_2", [(0, 1, 1, 4), (3, 0, 6, 3), (0, 2, 4, 5)], 7, 7),
    ("contour_start_3", [(1, 0, 5, 1), (2, 0, 5, 5), (0, 3, 3, 7)], 7, 8),
    ("half_down_1", [(4, 5, 6, 7), (0, 0, 3, 4), (5, 6, 7, 7)], 1, 6),
    ("half_down_2", [(1, 3, 3, 7), (4, 0, 6, 2), (0, 4, 1, 6)], 1, 7),
    ("half_down_3", [(4, 0, 5, 5), (0, 4, 2, 6), (3, 1, 4, 3)], 1, 7),
]

# The cases whose exact answer isn't KLayout's, where KLayout's arithmetic
# parts from the exact, which cornered_tests.rs (`exact`) names, each with
# why, and holds the crate to the exact answer: a stretch at the distance on
# long edges, which KLayout's doubles find, and a shield whose two crossings
# of the sides KLayout rounds to one grid point.
EXACT = frozenset(
    {
        "long_edges_at_the_space",
        "polygon_order",
        "a_hundred_edges",
        "hole_order_1",
        "hole_order_2",
        "left_turn_3",
    }
)


def klayout_cornered(rects: Sequence[Rect], width: int, space: int) -> list[Cornered]:
    """Where the merged metal of ``rects`` meets itself corner to corner
    nearer than ``width`` inside it or ``space`` outside it, as KLayout
    finds it, the PDKs' decks' engine: its width and space checks, with a
    euclidean metric, on a flat region of the rectangles, whose edge pairs
    whose projections on each other don't overlap are these, each by its
    two nearest ends, in Python's order. One thread: KLayout's checks of a
    flat region run on the calling thread alone."""
    region = kdb.Region()
    for r in rects:
        region.insert(kdb.Box(r.x0, r.y0, r.x1, r.y1))
    found: set[Cornered] = set()
    for kind, pairs in (
        ("width", region.width_check(width, False, kdb.Metrics.Euclidian)),
        ("space", region.space_check(space, False, kdb.Metrics.Euclidian)),
    ):
        for pair in pairs.each():
            a, b = pair.first, pair.second
            if _projected(a, b) > 0:
                continue
            p, q = min(
                ((p, q) for p in (a.p1, a.p2) for q in (b.p1, b.p2)),
                key=lambda pq: (pq[0].x - pq[1].x) ** 2 + (pq[0].y - pq[1].y) ** 2,
            )
            first, second = sorted(((p.x, p.y), (q.x, q.y)))
            # The square root of the exact square, correctly rounded, as
            # IEEE 754 requires of every platform's sqrt and as the crate
            # `cornered` computes it: `** 0.5` is libm's pow, which needn't
            # round correctly and differs between libms.
            distance = math.sqrt((p.x - q.x) ** 2 + (p.y - q.y) ** 2)
            found.add(Cornered(kind, distance, first, second))
    return sorted(found)


def _projected(a: kdb.Edge, b: kdb.Edge) -> int:
    """How far two parallel axis-aligned edges overlap, projected on each
    other: 0 where they don't, or meet at a point."""
    if a.p1.y == a.p2.y and b.p1.y == b.p2.y:
        low, high = sorted((a.p1.x, a.p2.x)), sorted((b.p1.x, b.p2.x))
    elif a.p1.x == a.p2.x and b.p1.x == b.p2.x:
        low, high = sorted((a.p1.y, a.p2.y)), sorted((b.p1.y, b.p2.y))
    else:
        return 0
    return max(0, min(low[1], high[1]) - max(low[0], high[0]))


def answer(rects: list[Box], width: int, space: int) -> list[tuple]:
    """The meetings that KLayout gives, as (kind, squared, first, second,
    distance)."""
    found = []
    for m in klayout_cornered([Rect(*r) for r in rects], width, space):
        (ax, ay), (bx, by) = m.first, m.second
        squared = (ax - bx) ** 2 + (ay - by) ** 2
        found.append((m.kind, squared, m.first, m.second, m.distance))
    return found


def recorded(case: cornered_pb2.CorneredCase) -> list[tuple]:
    """A recorded case's meetings, as `answer` gives them."""
    return [
        (
            m.kind,
            m.squared,
            (m.first.x, m.first.y),
            (m.second.x, m.second.y),
            m.distance,
        )
        for m in case.meetings
    ]


def answers() -> cornered_pb2.CorneredCases:
    """Each case with KLayout's answer."""
    cases = cornered_pb2.CorneredCases()
    for name, rects, width, space in CASES:
        case = cases.cases.add(name=name, width=width, space=space)
        for x0, y0, x1, y1 in rects:
            case.rects.add(x0=x0, y0=y0, x1=x1, y1=y1)
        for kind, squared, (ax, ay), (bx, by), distance in answer(rects, width, space):
            meeting = case.meetings.add(kind=kind, squared=squared, distance=distance)
            meeting.first.x, meeting.first.y = ax, ay
            meeting.second.x, meeting.second.y = bx, by
    return cases


# A field of the text: a scalar's "name: value", or a message's name and
# fields.
Field = str | tuple[str, list["Field"]]

# The repository's textproto format's line length (tools/format).
_COLUMNS = 80


def _lines(field: Field, indent: str) -> list[str]:
    """`field`'s lines, as the repository's textproto format leaves them: a
    message on one line where it fits and holds scalars alone or a single
    message that does, else its fields one a line."""
    if isinstance(field, str):
        return [indent + field]
    name, fields = field
    inner = [_lines(f, "") for f in fields]
    one = f"{indent}{name} {{ {' '.join(lines[0] for lines in inner)} }}"
    scalars = all(isinstance(f, str) for f in fields)
    single = len(fields) == 1 and len(inner[0]) == 1
    if len(one) <= _COLUMNS and (scalars or single):
        return [one]
    nested = [line for f in fields for line in _lines(f, indent + "  ")]
    return [f"{indent}{name} {{", *nested, f"{indent}}}"]


def text(cases: cornered_pb2.CorneredCases) -> str:
    """`cases` as the file holds them: the header, then each case in the
    repository's textproto format."""
    lines = []
    for case in cases.cases:
        fields: list[Field] = [
            f'name: "{case.name}"',
            f"width: {case.width}",
            f"space: {case.space}",
        ]
        fields += [
            ("rects", [f"x0: {r.x0}", f"y0: {r.y0}", f"x1: {r.x1}", f"y1: {r.y1}"])
            for r in case.rects
        ]
        fields += [
            (
                "meetings",
                [
                    f'kind: "{m.kind}"',
                    f"squared: {m.squared}",
                    ("first", [f"x: {m.first.x}", f"y: {m.first.y}"]),
                    ("second", [f"x: {m.second.x}", f"y: {m.second.y}"]),
                    # The shortest decimal that reads back as the same float.
                    f"distance: {m.distance!r}",
                ],
            )
            for m in case.meetings
        ]
        lines += _lines(("cases", fields), "")
    return HEADER + "\n".join(lines) + "\n"
