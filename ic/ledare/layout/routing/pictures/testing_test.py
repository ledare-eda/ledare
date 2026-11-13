"""The edit check's own judgements: which edits misalign a composition,
what it compares through an edit, and which orders a move of a column may
change."""

import sys
import unittest
from collections.abc import Sequence
from dataclasses import replace
from unittest.mock import patch

from ic.ledare.layout.routing.authoring import Design, OrderDirection
from ic.ledare.layout.routing.graph import Graph, Pin, Via
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    mirror_x,
    overlay,
    parse,
)
from ic.ledare.layout.routing.pictures import (
    edits_fixture_alternative as alternative,
)
from ic.ledare.layout.routing.pictures import edits_fixture_default as default
from ic.ledare.layout.routing.pictures.editing import Operation
from ic.ledare.layout.routing.pictures.naming import Names
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    ALIKE,
    Composition,
    Expand,
    Kind,
    Outcome,
    assert_edits_keep_routing,
    edit_outcomes,
    summary,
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


# A picture, and a column drawn over it right of its column B, from the top
# edge to the bottom one: vias there would touch B's.
BASE = """
   A     B
x  *-----*
   |     |
y  *-----*
"""
# An overlay that retraces BASE's B alone: a strict header names only
# columns the picture draws, so it can't repeat BASE's unused A.
SPARSE = """
         B
x        *
         |
y        *
"""
BESIDE = """
x         ^
          |
y         v
"""


# The column over BASE, crossing its runs between A and B.
CROSSING = """
x      |
       |
y      |
"""

# A second column drawn over BASE with BESIDE, right beside BESIDE's, with
# vias at its ends: a block may draw one overlay over another, on the
# lines of the pictures below, where runs of two layers stand over the same
# cells, which one picture can't draw.
FAR = """
x          *
           |
y          *
"""

# A column right of BASE's B, from via to via, which a test draws twice,
# the second over the first on another layer, its vias stacked on the
# first's: over nothing of BASE, where `overlay` makes them one node that
# isn't an overlay's.
COLUMN = """
x            *
             |
y            *
"""

# A track along BASE's x line, on another layer, its vias stacked on A's
# and B's, which draws on line x alone.
TOPLINE = """
x  *-----*
"""

# BASE on five lines, its second named m; a column right of B from x to y;
# and a track from a via on that column, which splits it, to a via right of
# it, on the line below m, which the track's picture names, blank.
BASE5 = """
   A     B
x  *-----*
m  |     |
   |     |
   |     |
y  *-----*
"""
COLUMN5 = """
x            *
             |
             |
             |
y            *
"""
TRACK = """
m
             *-----*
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


class DeclarationsTest(unittest.TestCase):
    def test_expansion_callbacks_must_name_exactly_the_compositions(self) -> None:
        composition = Composition(("BASE",), "TOP")
        for callbacks in (
            {},
            {composition: unchanged, Composition(("TOP",)): unchanged},
        ):
            with (
                self.subTest(compositions=[str(c) for c in callbacks]),
                self.assertRaisesRegex(
                    AssertionError,
                    "the expansion callbacks by composition must name the compositions",
                ),
            ):
                assert_edits_keep_routing(
                    self,
                    default,
                    [(composition, default.routing())],
                    callbacks,
                    expected="",
                )

    def test_each_composition_expands_its_original_and_edits_with_its_callback(
        self,
    ) -> None:
        compositions = [
            (Composition(("BASE",)), parse(default.BASE)),
            (Composition(("BASE",), "TOP"), default.routing()),
        ]
        sources = [Source("BASE", default.BASE), Source("TOP", default.TOP)]
        declarations = {c: (mirror_x(A="B"),) for c, _ in compositions}
        calls: dict[Composition, list[Picture]] = {c: [] for c, _ in compositions}

        def callback(composition: Composition) -> Expand:
            def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
                calls[composition].append(picture)
                # edit_outcomes also tries the unmodified picture without
                # declarations, for comparison if an edit is refused.
                self.assertIn(symmetry, (declarations[composition], ()))
                return nothing()

            return expanded

        expected = "".join(
            summary(c, edit_outcomes(sources, c, unchanged, declarations[c]))
            for c, _ in compositions
        )
        assert_edits_keep_routing(
            self,
            default,
            compositions,
            {c: callback(c) for c, _ in compositions},
            symmetry=declarations,
            expected=expected,
        )
        for composition, original in compositions:
            with self.subTest(composition=str(composition)):
                self.assertEqual(calls[composition][0], original)
                self.assertGreater(len(calls[composition]), 2)
                self.assertTrue(any(p != original for p in calls[composition]))

    def test_one_callback_still_serves_every_composition(self) -> None:
        compositions = [
            (Composition(("BASE",)), parse(default.BASE)),
            (Composition(("BASE",), "TOP"), default.routing()),
        ]
        # Check selection directly; the edit comparison is exercised above
        # and by every existing single-callback test.
        with patch(
            "ic.ledare.layout.routing.pictures.testing.edit_outcomes", return_value=[]
        ) as edited:
            assert_edits_keep_routing(
                self,
                default,
                compositions,
                unchanged,
                expected="".join(summary(c, []) for c, _ in compositions),
            )
        self.assertEqual(edited.call_count, 2)
        self.assertTrue(
            all(call.args[2] is unchanged for call in edited.call_args_list)
        )

    def test_declarations_by_composition_must_name_the_compositions(self) -> None:
        # Declarations by composition, as for a layout and its alternative
        # in one module, give each composition's: a mapping that leaves one
        # out, or names one that isn't checked, is refused before any edit.
        stacked = Composition(("UPPER", "LOWER"), "TOP")
        other = Composition(("BASE",), "BESIDE")
        for symmetry in ({}, {stacked: (), other: ()}):
            with (
                self.subTest(compositions=[str(c) for c in symmetry]),
                self.assertRaisesRegex(
                    AssertionError,
                    "the declarations by composition must name the compositions",
                ),
            ):
                assert_edits_keep_routing(
                    self,
                    sys.modules[__name__],
                    [(stacked, parse(BASE))],
                    lambda picture, declarations: nothing(),
                    symmetry=symmetry,
                    expected="",
                )


def unchanged(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
    """An expansion that no edit changes."""
    return nothing()


class ImportedTest(unittest.TestCase):
    """A module's compositions may use pictures of the modules that it
    imports them from (``imported``), as an alternative layout in a file of
    its own draws over a picture of the default's: here the alternative's
    own BASE under the default's TOP (edits_fixture_*.py)."""

    composition = Composition(("BASE",), "TOP")

    def expected(self) -> str:
        """The summary of the alternative's composition, from its own BASE
        and the default's TOP."""
        sources = [Source("BASE", alternative.BASE), Source("TOP", default.TOP)]
        return summary(
            self.composition, edit_outcomes(sources, self.composition, unchanged)
        )

    def test_a_borrowed_picture_is_edited_under_its_own_name(self) -> None:
        expected = self.expected()
        self.assertIn("\n  TOP: ", expected)
        assert_edits_keep_routing(
            self,
            alternative,
            [(self.composition, alternative.routing())],
            unchanged,
            expected=expected,
            imported=[default],
        )

    def test_every_picture_of_the_module_must_still_be_used(self) -> None:
        # The default's TOP alone, which imported supplies, leaves the
        # alternative's own BASE unused.
        with self.assertRaisesRegex(
            AssertionError, "Items in the first set but not the second:\n'BASE'"
        ):
            assert_edits_keep_routing(
                self,
                alternative,
                [(Composition(("TOP",)), parse(default.TOP))],
                unchanged,
                expected="",
                imported=[default],
            )

    def test_a_picture_of_neither_module_is_refused(self) -> None:
        with self.assertRaisesRegex(
            AssertionError, "Items in the second set but not the first:\n'MISSING'"
        ):
            assert_edits_keep_routing(
                self,
                alternative,
                [(Composition(("BASE",), "MISSING"), alternative.routing())],
                unchanged,
                expected="",
                imported=[default],
            )

    def test_the_modules_own_picture_wins_over_an_imported_one(self) -> None:
        # Both modules define BASE. The check composes the alternative's
        # own, which gives the picture that the alternative draws; the
        # default's would give another.
        self.assertNotEqual(default.routing(), alternative.routing())
        assert_edits_keep_routing(
            self,
            alternative,
            [(self.composition, alternative.routing())],
            unchanged,
            expected=self.expected(),
            imported=[default],
        )


class OnlyTest(unittest.TestCase):
    """Two test classes may split a long check between them, each trying
    one kind of edit (``only``), as the folded cascode's picture test does:
    here on the default's BASE under its TOP (edits_fixture_default.py)."""

    maxDiff = None
    composition = Composition(("BASE",), "TOP")
    sources = (Source("BASE", default.BASE), Source("TOP", default.TOP))

    def test_the_two_kinds_give_every_outcome_once(self) -> None:
        every = edit_outcomes(self.sources, self.composition, unchanged)
        lines = edit_outcomes(
            self.sources, self.composition, unchanged, only="lines and columns"
        )
        moves = edit_outcomes(
            self.sources, self.composition, unchanged, only="moves and swaps"
        )
        self.assertTrue(lines and moves)
        self.assertEqual(lines, [o for o in every if o.to is None])
        self.assertEqual(moves, [o for o in every if o.to is not None])
        # The summary of a kind counts that kind's alone, whatever else it
        # is given.
        kinds: tuple[tuple[Kind, list[Outcome]], ...] = (
            ("lines and columns", lines),
            ("moves and swaps", moves),
        )
        for kind, outcomes in kinds:
            with self.subTest(kind=kind):
                self.assertEqual(
                    summary(self.composition, every, kind),
                    summary(self.composition, outcomes, kind),
                )

    def test_each_kind_pins_its_own_summary(self) -> None:
        # The first line says which kind the check tried, and each
        # constant's count is of that kind: for the moves and swaps, the
        # count that the whole check's summary gives on its "moves and
        # swaps:" line.
        assert_edits_keep_routing(
            self,
            default,
            [(self.composition, default.routing())],
            unchanged,
            expected="""
            BASE under TOP (lines and columns only)
              BASE: 8 same, 9 misaligned
              TOP: 9 same, 10 misaligned
              all alike: 15 same
            """,
            only="lines and columns",
        )
        assert_edits_keep_routing(
            self,
            default,
            [(self.composition, default.routing())],
            unchanged,
            expected="""
            BASE under TOP (moves and swaps only)
              BASE: 8 same
              TOP: 7 misaligned
              all alike: 9 same, 8 misaligned
            """,
            only="moves and swaps",
        )


class AlignedTest(unittest.TestCase):
    def test_sparse_headers_align_only_the_columns_they_share(self) -> None:
        sources = [Source("BASE", BASE), Source("SPARSE", SPARSE)]
        found = {
            (o.picture, o.operation, o.at, o.to): o
            for o in edit_outcomes(
                sources,
                Composition(("BASE",), "SPARSE"),
                everything,
                only="moves and swaps",
            )
        }
        for edit, verdict in (
            # A moves without moving or passing B, which the overlay draws.
            (("BASE", "move_column", 4, 6), "same"),
            # Moving the shared B in just one picture parts them.
            (("BASE", "move_column", 10, 8), "misaligned"),
            (("SPARSE", "move_column", 10, 8), "misaligned"),
            (("BASE", "move_column", 10, 9), "misaligned"),
            # The same edits in both pictures keep B aligned.
            ((ALIKE, "move_column", 4, 6), "same"),
            ((ALIKE, "move_column", 10, 8), "same"),
        ):
            with self.subTest(edit=edit):
                self.assertIn(edit, found)
                self.assertEqual(found[edit].verdict, verdict, found[edit].detail)

    def test_sparse_headers_do_not_hide_expansion_failures(self) -> None:
        calls: list[Picture] = []

        def refusing(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            if calls:
                raise PictureError("refused")
            calls.append(picture)
            return nothing()

        found = {
            (o.picture, o.operation, o.at, o.to): o.verdict
            for o in edit_outcomes(
                [Source("BASE", BASE), Source("SPARSE", SPARSE)],
                Composition(("BASE",), "SPARSE"),
                refusing,
                only="moves and swaps",
            )
        }
        # Sparse headers don't excuse an expansion failure for a move
        # that kept the pictures aligned; moving B alone still misaligns.
        self.assertEqual(found.get(("BASE", "move_column", 4, 6)), "error")
        self.assertEqual(found.get((ALIKE, "move_column", 4, 6)), "error")
        self.assertEqual(found.get(("BASE", "move_column", 10, 8)), "misaligned")

    def test_sparse_headers_do_not_exempt_graph_changes(self) -> None:
        calls: list[Picture] = []

        def dropping(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            found = named(picture)
            nodes = () if calls else (Via("a", "m2", "m3"),)
            calls.append(picture)
            return replace(found, graph=replace(found.graph, nodes=nodes))

        for field, expanded in (("nodes", dropping), ("orders", losing("a", "b"))):
            with self.subTest(field=field):
                found = edit_outcomes(
                    [Source("BASE", BASE), Source("SPARSE", SPARSE)],
                    Composition(("BASE",), "SPARSE"),
                    expanded,
                    only="moves and swaps",
                )
                (outcome,) = [
                    o
                    for o in found
                    if (o.picture, o.operation, o.at, o.to)
                    == ("BASE", "move_column", 4, 6)
                ]
                self.assertEqual(outcome.verdict, "changed", outcome.detail)
                self.assertEqual(outcome.change, f"{field} lost 1, gained 0")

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

    def test_an_edit_made_alike_keeps_the_pictures_aligned(self) -> None:
        # Made in each picture where it falls, an edit that moves one
        # picture against another, alone, keeps them aligned, so that it is
        # checked: here, as every edit fails to expand, an error. A line of
        # the composed picture, counted through the stack, goes into the
        # overlay too where the overlay's lines go on across it, before its
        # named line y: TOP's lines follow x as far as its line 3.
        sources = [Source("UPPER", UPPER), Source("LOWER", LOWER), Source("TOP", TOP)]
        composition = Composition(("UPPER", "LOWER"), "TOP")
        found = verdicts(sources, composition)
        for edit, verdict in (
            (("UPPER", "insert_columns", 5), "misaligned"),
            ((ALIKE, "insert_columns", 5), "error"),
            (("LOWER", "insert_lines", 2), "misaligned"),
            ((ALIKE, "insert_lines", 4), "error"),
            ((ALIKE, "insert_lines", 2), "error"),
        ):
            with self.subTest(edit=edit):
                self.assertEqual(found.get(edit), verdict)
        # Above the overlay's first line, or right of the stack, which only
        # TOP reaches, an edit falls in one picture, which it is tried in.
        self.assertNotIn((ALIKE, "insert_lines", 1), found)
        self.assertNotIn((ALIKE, "insert_columns", 12), found)
        self.assertIn(("TOP", "insert_columns", 12), found)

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


# A track from a via to a port beside its end.
FREE = """
x  *----- @a
   |
y  *
"""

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


def named(picture: Picture) -> Expansion:
    """An empty routing, which names the vias and the runs of ``picture`` as
    the expansion does: by its lines' and columns' names, which ALONE's
    unnamed columns and lines give by their numbers or as offsets."""
    routing = Design("nothing").finish()
    names = Names(picture)
    return Expansion(
        routing,
        routing.graph(),
        (),
        {cell: names.via(cell) for cell in picture.nodes},
        wires={run.index: names.wire(run) for run in picture.runs},
    )


def reported(picture: Picture, *, drop: bool = False, row: bool = False) -> Expansion:
    """An empty routing, which reports each via of ``picture`` asymmetric by
    its name, as the symmetry check does, but the first if ``drop``; and
    gives each via's extent, and with ``row``, a row's across line 4 that no
    edit moves."""
    found = named(picture)
    vias = [found.points[cell] for cell in sorted(picture.nodes)]
    report = tuple(f"{via} has no image" for via in vias)
    extents = {found.points[(a, b)]: (a, a, b, b) for a, b in picture.nodes}
    if row:
        extents["row"] = (3, 3, 0, 30)
    return replace(found, asymmetric=report[drop:], extents=extents)


class OverlaysTest(unittest.TestCase):
    """A composition may draw several overlays, each over the composition
    of those before it, in order: BASE, BESIDE over it, and FAR over both."""

    composition = Composition(("BASE",), ("BESIDE", "FAR"))
    sources = (Source("BASE", BASE), Source("BESIDE", BESIDE), Source("FAR", FAR))

    def test_it_composes_each_overlay_over_those_before(self) -> None:
        self.assertEqual(self.composition.names, ("BASE", "BESIDE", "FAR"))
        self.assertEqual(self.composition.overlays, ("BESIDE", "FAR"))
        self.assertEqual(str(self.composition), "BASE under BESIDE under FAR")
        self.assertEqual(
            self.composition.picture({s.name: s for s in self.sources}),
            overlay(overlay(parse(BASE), parse(BESIDE)), parse(FAR)),
        )
        # One overlay, named alone, as before.
        one = Composition(("BASE",), "BESIDE")
        self.assertEqual((one.overlays, str(one)), (("BESIDE",), "BASE under BESIDE"))

    def test_an_edit_in_one_overlay_is_misaligned_past_another(self) -> None:
        # An overlay's edit that moves its column onto the other overlay's,
        # on the same lines, moved them against each other; one that moves
        # nothing of either past the other kept them aligned. An edit made
        # alike goes into each overlay whose lines go on across it.
        found = verdicts(list(self.sources), self.composition)
        for edit, verdict in (
            # FAR's column comes onto BESIDE's, or BESIDE's onto FAR's.
            (("FAR", "delete_columns", 10), "misaligned"),
            (("BESIDE", "insert_columns", 10), "misaligned"),
            # FAR's column moves right, away from BESIDE's; BESIDE's edit,
            # right of its own column, moves nothing.
            (("FAR", "insert_columns", 12), "error"),
            (("BESIDE", "insert_columns", 12), "error"),
            # A line below x, in BASE and in both overlays alike.
            ((ALIKE, "insert_lines", 2), "error"),
            (("BASE", "insert_lines", 2), "misaligned"),
        ):
            with self.subTest(edit=edit):
                self.assertEqual(found.get(edit), verdict)

    def test_an_overlays_element_is_renamed_through_its_own_edit(self) -> None:
        # The names fall back to offsets from B (via.B+2.x), so an edit
        # that moves FAR's column renames its vias and its wire, which the
        # report names: through FAR's edit, not BESIDE's, which draws on the
        # same lines, the report is the same.
        found = edit_outcomes(list(self.sources), self.composition, everything)
        mine = [
            o
            for o in found
            if o.picture == "FAR" and o.to is None and o.verdict != "misaligned"
        ]
        self.assertIn(("insert_columns", 11), [(o.operation, o.at) for o in mine])
        for outcome in mine:
            with self.subTest(edit=(outcome.operation, outcome.at)):
                self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_an_edit_misaligns_the_second_overlay_alone(self) -> None:
        # TOPLINE draws on line x alone, so a line inserted below x in BASE
        # leaves it where it was, and moves FAR's column off the lines it
        # stands on: misaligned by the second overlay alone.
        sources = [Source("BASE", BASE), Source("TOPLINE", TOPLINE, horizontal="m4")]
        sources.append(Source("FAR", FAR))
        found = verdicts(sources, Composition(("BASE",), ("TOPLINE", "FAR")))
        self.assertEqual(found.get(("BASE", "insert_lines", 2)), "misaligned")
        self.assertEqual(found.get((ALIKE, "insert_lines", 2)), "error")

    def test_a_via_stacked_on_another_overlays_is_moved_by_their_edits(
        self,
    ) -> None:
        # COLUMN twice, its vias stacked: `overlay` makes each one node that
        # isn't an overlay's, though BASE draws nothing there, so an edit of
        # BASE alone mustn't move it. Every edit of BASE's lines and columns
        # that keeps the pictures aligned, and every edit made alike, keeps
        # the report, which names every via and wire.
        sources = [
            Source("BASE", BASE),
            Source("FIRST", COLUMN),
            Source("SECOND", COLUMN, vertical="m4"),
        ]
        composition = Composition(("BASE",), ("FIRST", "SECOND"))
        found = [
            o
            for o in edit_outcomes(sources, composition, everything)
            if o.picture in ("BASE", ALIKE) and o.to is None
        ]
        edits = {(o.picture, o.operation, o.at) for o in found}
        self.assertIn(("BASE", "insert_columns", 4), edits)
        self.assertIn((ALIKE, "insert_columns", 11), edits)
        for o in found:
            with self.subTest(edit=(o.picture, o.operation, o.at)):
                self.assertIn(o.verdict, ("same", "misaligned"), o.detail)

    def test_a_via_stacked_on_another_overlays_is_the_lower_ones(self) -> None:
        # SECOND's vias stack on FIRST's: moved with FIRST's column, the via
        # went along, and may lose its order with A's via, which the move
        # passes; FIRST's via stays where SECOND's moves away from it, and
        # losing the order is a change, which the tool doesn't check.
        sources = [
            Source("BASE", BASE),
            Source("FIRST", COLUMN),
            Source("SECOND", COLUMN, vertical="m4"),
        ]
        composition = Composition(("BASE",), ("FIRST", "SECOND"))
        found = {
            (o.picture, o.operation, o.at, o.to): o.verdict
            for o in edit_outcomes(sources, composition, losing("via.A.x", "via.B+4.x"))
        }
        self.assertEqual(found.get(("FIRST", "move_column", 14, 10)), "same")
        self.assertEqual(found.get(("SECOND", "move_column", 14, 10)), "unchecked")

    def test_a_move_carries_only_its_own_overlays_nodes(self) -> None:
        # TRACK's via splits COLUMN5's column, and is the first via of its
        # track, which the expansion orders in its track's place. Moved
        # alone, COLUMN5's column leaves the via where it was: the order
        # between it and A's via, which the move passes, is lost, unchecked.
        # Moved with it, or the track's own via moved, it went along, and
        # may lose that order.
        sources = [
            Source("BASE", BASE5),
            Source("FIRST", COLUMN5),
            Source("SECOND", TRACK, horizontal="m4"),
        ]
        composition = Composition(("BASE",), ("FIRST", "SECOND"))
        found = {
            (o.picture, o.operation, o.at, o.to): o.verdict
            for o in edit_outcomes(
                sources, composition, losing_vias("via.A.x", "via.B+4.m+1")
            )
        }
        for edit, verdict in (
            (("FIRST", "move_column", 14, 6), "unchecked"),
            (("SECOND", "move_column", 14, 6), "same"),
            ((ALIKE, "move_column", 14, 6), "same"),
        ):
            with self.subTest(edit=edit):
                self.assertEqual(found.get(edit), verdict)

    def test_a_named_line_is_deleted_nowhere(self) -> None:
        # TRACK names m, which BASE5 names too, as an overlay names only
        # lines below it that have names: the tools refuse to delete it, in
        # BASE5 alone or in every picture alike, as a line's name is part
        # of what a picture says; an unnamed line is deleted in each.
        sources = [
            Source("BASE", BASE5),
            Source("FIRST", COLUMN5),
            Source("SECOND", TRACK, horizontal="m4"),
        ]
        found = verdicts(sources, Composition(("BASE",), ("FIRST", "SECOND")))
        self.assertNotIn(("BASE", "delete_lines", 2), found)
        self.assertNotIn((ALIKE, "delete_lines", 2), found)
        self.assertIn(("BASE", "delete_lines", 3), found)
        self.assertIn(("FIRST", "delete_lines", 3), found)

    def test_compositions_that_print_alike_are_equal(self) -> None:
        # A mapping of declarations by composition is looked up by them.
        self.assertEqual(Composition(("B",), "T"), Composition(("B",), ("T",)))
        self.assertEqual(
            hash(Composition(("B",), "T")), hash(Composition(("B",), ("T",)))
        )
        self.assertEqual(Composition(("B",)), Composition(("B",), ()))


class ComparedTest(unittest.TestCase):
    def test_the_report_is_compared_through_the_edit(self) -> None:
        # Its names follow the edit, so it's the same after each, though the
        # vias' columns have no names but their numbers.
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
                    outcome.detail, r"^asymmetric: lost \['via\.C\d+\.x has"
                )

    def test_where_the_picture_draws_what_the_graph_orders_not_is_its_own(
        self,
    ) -> None:
        # A line inserted or deleted moves the vias on line 4 off the row,
        # which the graph orders against nothing: the lowering completes
        # their orders by the IR's rule, which reads nothing of where the
        # picture draws them, so no edit changes the routing.
        found = outcomes(lambda picture, symmetry: reported(picture, row=True))
        self.assertTrue(any(op.endswith("_lines") for op, _ in found))
        for (operation, at), outcome in found.items():
            with self.subTest(operation=operation, at=at):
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
    layers: tuple[str, ...] = (),
) -> Expansion:
    """An empty routing whose one order, on ``layers``, runs through
    ``items``, with each via's extent, reaching ``down`` lines below it, and
    each horizontal run's, as far as the cells beyond its ends."""
    found = named(picture)
    orders = (SpatialOrder(direction, items, "order", layers),) if items else ()
    extents = {found.points[(a, b)]: (a, a + down, b, b) for a, b in picture.nodes}
    for run in picture.runs:
        if run.horizontal:
            line, first, last = run.first[0], run.first[1], run.last[1]
            extents[found.wires[run.index]] = (line, line, first - 1, last + 1)
    graph = replace(found.graph, orders=orders)
    return replace(found, graph=graph, extents=extents)


def moved(expand: Expand, at: int, to: int, text: str = ROWED) -> Outcome:
    found = edit_outcomes([Source("ROWED", text)], Composition(("ROWED",)), expand)
    (outcome,) = [
        o for o in found if (o.operation, o.at, o.to) == ("move_column", at, to)
    ]
    return outcome


def losing(
    *items: str,
    down: int = 0,
    direction: OrderDirection = "left_to_right",
    layers: tuple[str, ...] = (),
) -> Expand:
    """An expansion that orders ``items`` before the edit, and not after."""
    calls: list[Picture] = []

    def expand(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
        first = not calls
        calls.append(picture)
        return ordering(
            picture,
            *(items if first else ()),
            down=down,
            direction=direction,
            layers=layers,
        )

    return expand


def landings(picture: Picture, symmetry: Sequence[Symmetry] = ()) -> Expansion:
    """The vias of ``picture``'s first line, named in order along it as a
    rail's landings are, each at a pin named after it."""
    vias = sorted(cell for cell in picture.nodes if cell[0] == 0)
    names = {cell: f"x.landing.{k}" for k, cell in enumerate(vias)}
    nodes: list[Pin | Via] = []
    for name in names.values():
        nodes += [Pin(f"{name}.pin", "rail"), Via(name, "m1", "m2", f"{name}.pin")]
    routing = Design("nothing").finish()
    return Expansion(routing, Graph(tuple(nodes), ()), (), names)


def everything(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
    """An empty routing whose report names every via and wire of
    ``picture``, as ``named`` names them, so that a name that an edit moves
    wrongly changes it."""
    found = named(picture)
    names = [*found.points.values(), *found.wires.values()]
    return replace(found, asymmetric=tuple(f"{n} has no image" for n in names))


def losing_vias(*items: str) -> Expand:
    """``losing``'s expansion, with every via of the picture a via from m2
    to m3 in its graph, which the edit check orders in place of its track
    where it is the track's first (``_first_columns``)."""
    lose = losing(*items)

    def expand(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
        found = lose(picture, symmetry)
        vias = tuple(Via(name, "m2", "m3") for name in found.points.values())
        return replace(found, graph=replace(found.graph, nodes=vias))

    return expand


class RenamedTest(unittest.TestCase):
    """What an edit renames, the comparison follows: names that fall back to
    positions, the orders named after their items, and pins named after
    their vias."""

    def test_an_order_is_renamed_with_what_it_orders(self) -> None:
        # ALONE's columns have no names, so an edit before its vias renames
        # them, and the order named after two of them, labelled so, as a
        # picture labels its orders.
        def ordered(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            found = named(picture)
            a, b = (found.points[cell] for cell in sorted(picture.nodes)[:2])
            name = f"order.{a}.{b}"
            order = SpatialOrder("left_to_right", (a, b), name, label=name)
            return replace(found, graph=replace(found.graph, orders=(order,)))

        found = outcomes(ordered)
        self.assertIn(("insert_columns", 4), found)
        for edit, outcome in found.items():
            with self.subTest(edit=edit):
                self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_a_free_end_is_renamed_where_its_run_ends(self) -> None:
        # A track from a via to a port, which it ends beside, and an empty
        # routing that reports its free end by name. Deleting the track's
        # last cell leaves its end a cell to the left, under a name that
        # changes with it (C8 for C9).
        def ends(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            found = named(picture)
            names = Names(picture)
            free = {
                cell: names.end(cell)
                for run in picture.runs
                for node, cell in ((run.start, run.first), (run.end, run.last))
                if node is None
            }
            report = tuple(f"{name} has no image" for name in free.values())
            return replace(found, points={**found.points, **free}, asymmetric=report)

        found = edit_outcomes([Source("FREE", FREE)], Composition(("FREE",)), ends)
        edits = {(o.operation, o.at): o for o in found if o.to is None}
        self.assertIn(("delete_columns", 9), edits)
        for edit, outcome in edits.items():
            with self.subTest(edit=edit):
                self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_a_pin_is_renamed_with_its_via(self) -> None:
        # A via moved past others on its line, as the last to the front
        # (20>7), or swapped with one, renames those between, and their pins
        # with them.
        found = edit_outcomes(
            [Source("ROWED", ROWED)], Composition(("ROWED",)), landings
        )
        moves = {(o.operation, o.at, o.to): o for o in found if o.to is not None}
        self.assertIn(("move_column", 20, 7), moves)
        for edit, outcome in moves.items():
            with self.subTest(edit=edit):
                self.assertEqual(outcome.verdict, "same", outcome.detail)


def changing(before: Sequence[SpatialOrder], after: Sequence[SpatialOrder]) -> Expand:
    """An expansion with the orders ``before`` before the edit and ``after``
    after it, and ``ordering``'s extents."""
    calls: list[Picture] = []

    def expand(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
        first = not calls
        calls.append(picture)
        expansion = ordering(picture)
        orders = tuple(before if first else after)
        return replace(expansion, graph=replace(expansion.graph, orders=orders))

    return expand


class ExemptTest(unittest.TestCase):
    """A move may change only the orders between what went along with the
    moved column and what it passed."""

    def test_an_order_lost_on_a_layer_is_compared(self) -> None:
        # Column 20 moves to 18 and passes none of the vias in columns 8, 11
        # and 14: what their orders lose on a layer is reported, though
        # orders on other layers still put them in the same order. One on
        # every layer keeps apart their shapes on different layers too, which
        # orders on some layers don't.
        a, b, c = "via.C8.x", "via.C11.x", "via.C14.x"

        def order(*items: str, layers: tuple[str, ...] = ()) -> SpatialOrder:
            return SpatialOrder("left_to_right", items, "order", layers)

        cases = {
            "narrowed": (
                [order(a, b, layers=("m2", "m3"))],
                [order(a, b, layers=("m3",))],
            ),
            "from every layer": ([order(a, b)], [order(a, b, layers=("m3",))]),
            "lost on m2 under m3": (
                [order(a, c, layers=("m2",)), order(a, b, c, layers=("m3",))],
                [order(a, b, c, layers=("m3",))],
            ),
        }
        for name, (before, after) in cases.items():
            with self.subTest(name):
                outcome = moved(changing(before, after), 20, 18)
                self.assertEqual(outcome.verdict, "changed", outcome.detail)

    def test_an_order_between_items_that_stayed_is_compared(self) -> None:
        # The vias in columns 8 and 11 stay, and the order the expansion
        # gives them turns round after a move of column 20: that is
        # reported.
        def turning(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            first = not calls
            calls.append(picture)
            pair = ("via.C8.x", "via.C11.x")
            return ordering(picture, *(pair if first else pair[::-1]))

        calls: list[Picture] = []
        outcome = moved(turning, 20, 18)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)

        # Between the via that went along and the one it passed, it may.
        def geometric(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            vias = sorted(c for c in picture.nodes if c[0] == 0)[:2]
            return ordering(picture, *(Names(picture).via(c) for c in vias))

        outcome = moved(geometric, 8, 13)
        self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_a_column_from_the_top_edge_moves(self) -> None:
        # The column's extent starts on line -1, above the picture, where
        # the edge is: moved past the via, it may lose its order with it.
        calls: list[Picture] = []

        def expand(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            first = not calls
            calls.append(picture)
            column = ("wire.C6.x-y", "via.C10.x")
            found = ordering(picture, *(column if first else ()))
            # By the column's via, which edits other than the move may take.
            extents = {
                found.wires[run.index]: (-1, 1, run.first[1], run.first[1])
                for run in picture.runs
                if not run.horizontal
            }
            return replace(found, extents={**found.extents, **extents})

        outcome = moved(expand, 6, 11, TOPPED)
        self.assertEqual(outcome.verdict, "same", outcome.detail)

    def test_an_order_with_a_wide_item_changes_only_past_its_ends(self) -> None:
        # The via in column 14 moves over the run below it, from column 3 to
        # 32, and passes neither of its ends: losing their order is
        # reported, whether it separates every layer or, as a picture's
        # orders do, the layers where they face.
        for layers in ((), ("m2",)):
            with self.subTest(layers=layers):
                outcome = moved(
                    losing(
                        "wire.w.C3-C32",
                        "via.C14.x",
                        direction="bottom_to_top",
                        layers=layers,
                    ),
                    14,
                    17,
                    WIRED,
                )
                self.assertEqual(outcome.verdict, "changed", outcome.detail)

    def test_an_order_with_a_row_changes_only_by_a_move_within_it(self) -> None:
        # The row stands between its brackets, columns 5 to 12.
        # A via that moves within the row's columns, off its lines, passes
        # neither bracket: losing its order with the row is reported.
        outcome = moved(losing("row.r", "via.C8.x", direction="bottom_to_top"), 8, 10)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)

        # A via that moves right of the row passed nothing of it: losing
        # its order with the row is reported.
        outcome = moved(losing("row.r", "via.C14.x"), 14, 17)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)
        # One that moves within the row passed it.
        outcome = moved(losing("row.r", "via.C7.r"), 7, 10)
        self.assertEqual(outcome.verdict, "same", outcome.detail)
        # Something that reaches the row's line and crosses its bracket
        # enters the row, which the tool refuses for what it draws; given an
        # extent down to the row's line, the via in column 14, moved into
        # the row's columns, didn't pass it.
        outcome = moved(losing("row.r", "via.C14.x", down=1), 14, 10)
        self.assertEqual(outcome.verdict, "changed", outcome.detail)
        # Carried past the whole row, past both its brackets, it passed it,
        # as the tool's swap of the StrongARM's input gates does.
        outcome = moved(losing("row.r", "via.C14.x", down=1), 14, 5)
        self.assertEqual(outcome.verdict, "same", outcome.detail)
        # Short of the row's line, it passed the bracket.
        outcome = moved(losing("row.r", "via.C14.x"), 14, 10)
        self.assertEqual(outcome.verdict, "same", outcome.detail)


if __name__ == "__main__":
    unittest.main()
