"""The edit check's own judgements: which edits misalign a composition, and
what it compares through an edit."""

import unittest
from collections.abc import Sequence

from ic.ledare.layout.routing.authoring import Design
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


def nothing() -> Expansion:
    routing = Design("nothing").finish()
    return Expansion(routing, routing.graph(), (), {})


class AlignedTest(unittest.TestCase):
    def test_a_refused_edit_is_misaligned_only_if_it_moved_its_picture(self) -> None:
        # Every edit that composes fails to expand: an error where it kept
        # its picture aligned with the others, else a misalignment.
        sources = [Source("UPPER", UPPER), Source("LOWER", LOWER), Source("TOP", TOP)]
        composition = Composition(("UPPER", "LOWER"), "TOP")
        expanded: list[Picture] = []

        def refusing(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            # The composition as it is expands; no edit of it does.
            if expanded:
                raise PictureError("refused")
            expanded.append(picture)
            return nothing()

        verdicts = {
            (o.picture, o.operation, o.at): o.verdict
            for o in edit_outcomes(sources, composition, refusing)
        }
        self.assertEqual(set(verdicts.values()), {"error", "misaligned"})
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
                self.assertEqual(verdicts.get(edit), verdict)


# A picture with vias on two lines and a column between them.
ALONE = """
x  *-----*
   |
   |
y  *--*
"""


def outcomes(expand: Expand) -> dict[tuple[Operation, int], Outcome]:
    found = edit_outcomes([Source("ALONE", ALONE)], Composition(("ALONE",)), expand)
    return {(o.operation, o.at): o for o in found}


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


if __name__ == "__main__":
    unittest.main()
