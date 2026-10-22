"""The edit check's own judgements: which edits misalign a composition,
what it compares through an edit, and which orders a move of a column may
change."""

import unittest
from collections.abc import Sequence
from dataclasses import replace

from ic.ledare.layout.routing.authoring import Design, OrderDirection
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
)
from ic.ledare.layout.routing.pictures.editing import Operation
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    Expand,
    Outcome,
    edit_outcomes,
)

# Two pictures stacked, which name columns A and B, and a column drawn over
# them from line x to line y.
UPPER = """
   A     B
x  *-----*
   |     |
"""
LOWER = """
   A     B
   |     |
y  *-----*
"""
TOP = """
x            *
             |
             |
y            *
"""


# A picture, and a column drawn over it right of its column B.
BASE = """
   A     B
x  *-----*
   |     |
y  *-----*
"""
BESIDE = """
x         *
          |
y         *
"""


# The column over BASE, crossing its runs between A and B.
CROSSING = """
x      |
       |
y      |
"""

# Two pictures stacked, with an unnamed column at 18 across the boundary.
HIGH = """
   A     B
x  *-----*       *
   |     |       |
"""
LOW = """
   A     B
   |     |       |
y  *-----*       *
"""


def nothing() -> Expansion:
    routing = Design("nothing").finish()
    return Expansion(routing, routing.graph(), (), {})


def verdicts(
    sources: Sequence[Source], composition: Composition
) -> dict[tuple[str, Operation, int], str]:
    """The verdict on each edit of one line or column, where the composition
    as it is expands and no edit of it does."""
    expanded: list[Picture] = []

    def refusing(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
        if expanded:
            raise PictureError("refused")
        expanded.append(picture)
        return nothing()

    return {
        (o.picture, o.operation, o.at): o.verdict
        for o in edit_outcomes(sources, composition, refusing)
        if o.to is None
    }


class AlignedTest(unittest.TestCase):
    def test_a_refused_edit_is_misaligned_only_if_it_moved_its_picture(self) -> None:
        # Every edit that composes fails to expand: an error where it kept
        # its picture aligned with the others, else a misalignment.
        sources = [Source("UPPER", UPPER), Source("LOWER", LOWER), Source("TOP", TOP)]
        found = verdicts(sources, Composition(("UPPER", "LOWER"), "TOP"))
        self.assertEqual(set(found.values()), {"error", "misaligned"})
        for edit, verdict in (
            # Right of the columns that the stack names: still aligned.
            (("UPPER", "insert_columns", 11), "error"),
            (("LOWER", "insert_columns", 11), "error"),
            # Between them: B moves in one picture of the stack only.
            (("UPPER", "insert_columns", 5), "misaligned"),
            # The overlay's lines follow x, so one inserted after x moves
            # them off the lines below.
            (("TOP", "insert_lines", 2), "misaligned"),
            # Each of its lines stays over its own, but a line comes in
            # below between two that its column stands on.
            (("LOWER", "insert_lines", 2), "misaligned"),
        ):
            with self.subTest(edit=edit):
                self.assertEqual(found.get(edit), verdict)

    def test_an_edit_in_one_picture_is_misaligned_past_what_another_draws(
        self,
    ) -> None:
        # An edit in one picture that moves something it draws past, or
        # onto, what another draws on the same line moved them against each
        # other; one that moves only what has nothing of the other's
        # between kept them aligned.
        sources = [Source("BASE", BASE), Source("BESIDE", BESIDE)]
        found = verdicts(sources, Composition(("BASE",), "BESIDE"))
        for edit, verdict in (
            # The column over BASE comes onto B, or moves away from it.
            (("BESIDE", "delete_columns", 5), "misaligned"),
            (("BESIDE", "insert_columns", 5), "error"),
            # B comes onto the column over it, or nothing moves.
            (("BASE", "insert_columns", 10), "misaligned"),
            (("BASE", "insert_columns", 11), "error"),
        ):
            with self.subTest(edit=edit):
                self.assertEqual(found.get(edit), verdict)

    def test_an_edit_in_a_stack_is_misaligned_across_the_boundary(self) -> None:
        # The column at 18 goes on from one picture into the next: an edit
        # in one that moves it parts the two halves, which the stack
        # refuses; one right of it moves nothing there.
        sources = [Source("HIGH", HIGH), Source("LOW", LOW)]
        found = verdicts(sources, Composition(("HIGH", "LOW")))
        for edit, verdict in (
            (("HIGH", "insert_columns", 12), "misaligned"),
            (("HIGH", "insert_columns", 18), "misaligned"),
            (("LOW", "insert_columns", 15), "misaligned"),
            (("HIGH", "insert_columns", 19), "error"),
            (("LOW", "insert_columns", 19), "error"),
        ):
            with self.subTest(edit=edit):
                self.assertEqual(found.get(edit), verdict)

    def test_a_changed_edit_of_one_line_or_column_is_changed(self) -> None:
        # Only a move that moves its picture against another is let off as
        # unchecked: an edit of one column that moves the column over BASE
        # along BASE's runs is misaligned, and where the expansion then
        # differs, it is changed, which the block's test reports.
        sources = [Source("BASE", BASE), Source("CROSSING", CROSSING)]
        composition = Composition(("BASE",), "CROSSING")
        edit = ("CROSSING", "insert_columns", 5)
        self.assertEqual(verdicts(sources, composition)[edit], "misaligned")
        found = {
            (o.picture, o.operation, o.at): o
            for o in edit_outcomes(sources, composition, losing("a", "b"))
            if o.to is None
        }
        self.assertEqual(found[edit].verdict, "changed", found[edit].detail)
        self.assertEqual(found[edit].change, "orders lost 1, gained 0")


# A picture with vias on two lines and a column between them.
ALONE = """
x  *-----*
   |
   |
y  *--*
"""


def outcomes(expand: Expand) -> dict[tuple[Operation, int], Outcome]:
    """The outcomes of the edits of one line or column, not the moves."""
    found = edit_outcomes([Source("ALONE", ALONE)], Composition(("ALONE",)), expand)
    return {(o.operation, o.at): o for o in found if o.to is None}


def reported(picture: Picture, *, drop: bool = False, row: bool = False) -> Expansion:
    """An empty routing, which reports each via of ``picture`` asymmetric by
    its position, as the symmetry check does, but the first if ``drop``; and
    gives each via's extent, and with ``row``, a row's across line 4 that no
    edit moves."""
    routing = Design("nothing").finish()
    vias = [f"L{a + 1}C{b + 1}" for a, b in sorted(picture.nodes)]
    report = tuple(f"{at} via.{at} has no image" for at in vias)
    extents = {f"via.L{a + 1}C{b + 1}": (a, a, b, b) for a, b in picture.nodes}
    if row:
        extents["row"] = (3, 3, 0, 30)
    return Expansion(routing, routing.graph(), report[drop:], {}, extents)


class ComparedTest(unittest.TestCase):
    def test_the_report_is_compared_through_the_edit(self) -> None:
        # Its positions move with the edit, so it's the same after each.
        found = outcomes(lambda picture, symmetry: reported(picture))
        self.assertEqual(
            {operation for operation, _ in found},
            {"insert_columns", "delete_columns", "insert_lines", "delete_lines"},
        )
        for edit, outcome in found.items():
            with self.subTest(edit=edit):
                self.assertEqual(outcome.verdict, "same", outcome.detail)
        # Without the first via's entry, each edit loses it from the report,
        # where the edit moved it.
        expanded: list[Picture] = []

        def dropping(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            expanded.append(picture)
            return reported(picture, drop=len(expanded) > 1)

        for edit, outcome in outcomes(dropping).items():
            with self.subTest(edit=edit):
                self.assertEqual(outcome.verdict, "symmetry")
                self.assertRegex(
                    outcome.detail, r"^asymmetric: lost \['L1C(\d+) via.L1C\1 has"
                )

    def test_the_pictures_orders_are_compared_through_the_edit(self) -> None:
        # A line inserted or deleted moves the vias on line 4 off the row,
        # which the picture then orders against them; columns don't.
        found = outcomes(lambda picture, symmetry: reported(picture, row=True))
        for (operation, at), outcome in found.items():
            with self.subTest(operation=operation, at=at):
                if operation.endswith("_lines"):
                    self.assertEqual(outcome.verdict, "changed")
                    self.assertIn("the picture orders", outcome.detail)
                else:
                    self.assertEqual(outcome.verdict, "same", outcome.detail)


# Four vias on one line, and a row between columns 5 and 12 with a via
# inside it.
ROWED = """
x      *  *  *     *
r   [ *    ]
"""


# A column from the picture's top edge down to a via, and a via on its
# own.
TOPPED = """
x    |   *
y    *
"""

# A via in column 14 above a run from column 3 to column 32.
WIRED = "x" + " " * 12 + "*\nw *" + "-" * 28 + "*\n"


def ordering(
    picture: Picture,
    *items: str,
    down: int = 0,
    direction: OrderDirection = "left_to_right",
) -> Expansion:
    """An empty routing whose one order runs through ``items``, with each
    via's extent, reaching ``down`` lines below it, and each horizontal
    run's, as far as the cells beyond its ends."""
    routing = Design("nothing").finish()
    orders = (SpatialOrder(direction, items, "order"),) if items else ()
    extents = {f"via.L{a + 1}C{b + 1}": (a, a + down, b, b) for a, b in picture.nodes}
    for run in picture.runs:
        if run.horizontal:
            line, first, last = run.first[0], run.first[1], run.last[1]
            name = f"wire.L{line + 1}C{first + 1}"
            extents[name] = (line, line, first - 1, last + 1)
    return Expansion(routing, replace(routing.graph(), orders=orders), (), {}, extents)


def moved(expand: Expand, at: int, to: int, text: str = ROWED) -> Outcome:
    found = edit_outcomes([Source("ROWED", text)], Composition(("ROWED",)), expand)
    (outcome,) = [
        o for o in found if (o.operation, o.at, o.to) == ("move_column", at, to)
    ]
    return outcome


def losing(
    *items: str, down: int = 0, direction: OrderDirection = "left_to_right"
) -> Expand:
    """An expansion that orders ``items`` before the edit, and not after."""
    calls: list[Picture] = []

    def expand(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
        first = not calls
        calls.append(picture)
        return ordering(
            picture, *(items if first else ()), down=down, direction=direction
        )

    return expand


class ExemptTest(unittest.TestCase):
    """A move may change only the orders between what went along with the
    moved column and what it passed."""

    def test_an_order_between_items_that_stayed_is_compared(self) -> None:
        # The vias in columns 8 and 11 stay, and the order the expansion
        # gives them turns round after a move of column 20: that is
        # reported.
        def turning(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            first = not calls
            calls.append(picture)
            pair = ("via.L1C8", "via.L1C11")
            return ordering(picture, *(pair if first else pair[::-1]))

        calls: list[Picture] = []
        outcome = moved(turning, 20, 18)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)

        # Between the via that went along and the one it passed, it may.
        def geometric(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            vias = sorted(c for c in picture.nodes if c[0] == 0)[:2]
            return ordering(picture, *(f"via.L1C{c + 1}" for _, c in vias))

        outcome = moved(geometric, 8, 13)
        self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_a_column_from_the_top_edge_moves(self) -> None:
        # The column's extent starts on line -1, above the picture, where
        # the edge is: moved past the via, it may lose its order with it.
        calls: list[Picture] = []

        def expand(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            first = not calls
            calls.append(picture)
            found = ordering(picture, *(("wire.L1C6", "via.L1C10") if first else ()))
            # By the column's via, which edits other than the move may take.
            extents = {
                f"wire.L1C{col + 1}": (-1, 1, col, col)
                for line, col in picture.nodes
                if line == 1
            }
            return replace(found, extents={**found.extents, **extents})

        outcome = moved(expand, 6, 11, TOPPED)
        self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_an_order_with_a_wide_item_changes_only_past_its_ends(self) -> None:
        # The via in column 14 moves over the run below it, from column 3 to
        # 32, and passes neither of its ends: losing their order is
        # reported.
        outcome = moved(
            losing("wire.L2C4", "via.L1C14", direction="bottom_to_top"),
            14,
            17,
            WIRED,
        )
        self.assertEqual(outcome.verdict, "changed", outcome.detail)

    def test_an_order_with_a_row_changes_only_by_a_move_within_it(self) -> None:
        # The row stands between its brackets, columns 5 to 12.
        # A via that moves within the row's columns, off its lines, passes
        # neither bracket: losing its order with the row is reported.
        outcome = moved(losing("row.r", "via.L1C8", direction="bottom_to_top"), 8, 10)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)

        # A via that moves right of the row passed nothing of it: losing
        # its order with the row is reported.
        outcome = moved(losing("row.r", "via.L1C14"), 14, 17)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)
        # One that moves within the row passed it.
        outcome = moved(losing("row.r", "via.L2C7"), 7, 10)
        self.assertEqual(outcome.verdict, "same", outcome.detail)
        # Something that reaches the row's line and crosses its bracket
        # enters the row, which the tool refuses for what it draws; given an
        # extent down to the row's line, the via in column 14, moved into
        # the row's columns, didn't pass it.
        outcome = moved(losing("row.r", "via.L1C14", down=1), 14, 10)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)
        # Carried past the whole row, past both its brackets, it passed it,
        # as the tool's swap of the StrongARM's input gates does.
        outcome = moved(losing("row.r", "via.L1C14", down=1), 14, 5)
        self.assertEqual(outcome.verdict, "same", outcome.detail)
        # Short of the row's line, it passed the bracket.
        outcome = moved(losing("row.r", "via.L1C14"), 14, 10)
        self.assertEqual(outcome.verdict, "same", outcome.detail)


if __name__ == "__main__":
    unittest.main()
