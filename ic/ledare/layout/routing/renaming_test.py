"""The renamings that the blocks' tests of names use reverse every name's
order, and rename every reference to a name with it: a graph's, and a
picture's columns and lines."""

import unittest
from itertools import combinations
from unittest import mock

from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows, single_cuts, spacing
from ic.ledare.layout.routing import renaming
from ic.ledare.layout.routing.graph import (
    Graph,
    NativeAccess,
    Pin,
    SameMetal,
    Segment,
    Spacing,
    Via,
    Width,
    Within,
)
from ic.ledare.layout.routing.lowering import Object
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import expand, landing_cases, mirror_x, parse
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled,
    relabelled_name,
    relabelled_statements,
    relabelled_symmetry,
    relabelling,
    renamed_statements,
    reversing,
)
from ic.ledare.pdk import pdk as pdks

# Columns A, X, O and B and lines high and low are named, the last in
# front of a comment that names columns too.
PICTURE = """
        A  X  O  B
high    *--*--*--*--->
        |  |  |  |
low  <--*--*--*--*  # a comment, with A B
        |
        v
"""


class ReversingTest(unittest.TestCase):
    def test_every_names_order_is_reversed(self) -> None:
        graph = Graph(
            nodes=(Pin("a", "A"), Pin("b", "B"), Via("v", "m1", "m2", "a")),
            segments=(Segment("s", "m1", "a", "b", "right"),),
            orders=(SpatialOrder("left_to_right", ("a", "row")),),
            accesses=(NativeAccess("k", "a", "v", "up", ("v",)),),
            spacings=(Spacing("apart", ("x",), ("y",), 2),),
            same_metals=(SameMetal("off", ("M1", "M2"), "none"),),
            withins=(
                Within("in", "v", "row", "right", ("m1",)),
                Within("axis", "s", "row", points=True),
            ),
        )
        row = Object(Rect(0, 0, 1, 1), ("m1",), {"m1": 9}, "upper", "bound")
        renamed, objects = reversing(graph, {"row": row})
        # Renamed, each object keeps its record, its layers, spaces, row and
        # role among it.
        self.assertEqual(list(objects.values()), [row])
        old = ["a", "b", "v", "s", "row"]
        new = [*(n.name for n in renamed.nodes), renamed.segments[0].name, *objects]
        # Every two names compare the other way round.
        for (x, y), (p, q) in zip(
            combinations(old, 2), combinations(new, 2), strict=True
        ):
            self.assertEqual(x < y, p > q, (x, y, p, q))
        via = renamed.nodes[2]
        assert isinstance(via, Via)
        self.assertEqual(via.at, renamed.nodes[0].name)
        self.assertEqual(renamed.orders[0].items, (renamed.nodes[0].name, *objects))
        self.assertEqual(renamed.accesses[0].envelope, (via.name,))
        # A spacing is renamed too, and keeps its nets.
        (spaced,) = renamed.spacings
        self.assertNotEqual(spaced.name, "apart")
        self.assertEqual((spaced.a, spaced.b, spaced.times), (("x",), ("y",), 2))
        # And a statement of the same metal, which keeps its members, the
        # module's devices, not the graph's objects.
        (kept,) = renamed.same_metals
        self.assertNotEqual(kept.name, "off")
        self.assertEqual((kept.members, kept.coverage), (("M1", "M2"), "none"))
        # And a within, its item and its object with the names that they
        # take, its end, its layers and whether it holds its item's points
        # as they were: of the via's shapes, and of the segment's points.
        held, axis = renamed.withins
        self.assertNotIn(held.name, ("in", "v", "row"))
        self.assertEqual(
            (held.item, held.object, held.end, held.layers, held.points),
            (via.name, *objects, "right", ("m1",), False),
        )
        self.assertNotEqual(axis.name, "axis")
        self.assertEqual(
            (axis.item, axis.object, axis.end, axis.layers, axis.points),
            (renamed.segments[0].name, *objects, "neither", (), True),
        )
        # A pin keeps its native source.
        pins = [n for n in renamed.nodes if isinstance(n, Pin)]
        self.assertEqual([n.source for n in pins], ["A", "B"])

    def test_a_renamed_spacing_width_or_within_loses_its_label(self) -> None:
        # Renamed, a spacing's, a width's and a within's reasons name them
        # by their new names, as the label is its client's text of the old
        # ones.
        graph = Graph(
            (),
            (),
            spacings=(Spacing("spacing(x)", ("x",), ("y",), 2, label="spacing(x)"),),
            widths=(Width("width(x)", ("x",), 1000, label="width(x)"),),
            withins=(Within("in", "s", "row", label="s in row"),),
        )
        renamed, _ = reversing(graph, {"row": Object(Rect(0, 0, 1, 1))})
        (spaced,), (wide,), (held,) = renamed.spacings, renamed.widths, renamed.withins
        self.assertEqual((spaced.label, wide.label, held.label), ("", "", ""))
        self.assertNotEqual((spaced.name, wide.name), ("spacing(x)", "width(x)"))


class RelabellingTest(unittest.TestCase):
    def test_columns_and_lines_sort_the_other_way_round(self) -> None:
        names = relabelling(PICTURE)
        # The letters among themselves, and the lines' names, each as long
        # as before.
        self.assertEqual(
            {k: names[k] for k in "ABOX"}, {"A": "X", "B": "O", "O": "B", "X": "A"}
        )
        self.assertGreater(names["high"], names["low"])
        self.assertEqual([len(names[n]) for n in ("high", "low")], [4, 3])
        picture = parse(relabelled(PICTURE, names))
        self.assertEqual(
            sorted(picture.header.items()),
            sorted((col, names[ch]) for col, ch in parse(PICTURE).header.items()),
        )
        self.assertEqual(
            sorted(picture.line_names.values()), sorted((names["high"], names["low"]))
        )
        # The comment is the author's, not a name.
        self.assertIn("# a comment, with A B", relabelled(PICTURE, names))
        symmetry = relabelled_symmetry(mirror_x(a="b", A="B", X="O"), names)
        self.assertEqual(symmetry.pairs, {"a": "b", "X": "O", "A": "B"})

    def test_more_lines_than_letters(self) -> None:
        # 30 named lines, more than the 26 letters that the second of a new
        # name's two counts down.
        ladder = "\n     |  |\n".join(f"l{k:02d}  *--*" for k in range(30))
        names = relabelling(f"\n     A  B\n{ladder}\n")
        lines = [f"l{k:02d}" for k in range(30)]
        renamed = [names[line] for line in lines]
        self.assertEqual(renamed, sorted(renamed, reverse=True))
        self.assertEqual(len(set(renamed)), 30)
        self.assertEqual({len(name) for name in renamed}, {3})

    def test_as_many_lines_as_two_letters_name(self) -> None:
        def ladder(n: int) -> str:
            rungs = "\n      |  |\n".join(f"l{k:03d}  *--*" for k in range(n))
            return f"\n      A  B\n{rungs}\n"

        names = relabelling(ladder(442))
        self.assertEqual((names["l000"], names["l441"]), ("qzxx", "aaxx"))
        with self.assertRaisesRegex(ValueError, "at most 442 lines, not 443"):
            relabelling(ladder(443))


class StatementsTest(unittest.TestCase):
    """A block's statements of the vias that keep one cut name them as the
    graph does, so a renaming renames them too."""

    def test_a_cell_s_names_follow_its_column_and_line(self) -> None:
        names = relabelling(PICTURE)
        a, x, high, low = names["A"], names["X"], names["high"], names["low"]
        for name, renamed in (
            ("via.A.high", f"via.{a}.{high}"),
            ("via.X+3.low+1", f"via.{x}+3.{low}+1"),
            ("landing.A.low", f"landing.{a}.{low}"),
            ("bend.X.high.2", f"bend.{x}.{high}.2"),
            # Rows, bundles and numbers keep theirs.
            ("pmos.y.sd.access.2.via", "pmos.y.sd.access.2.via"),
            ("via.C29.L3", "via.C29.L3"),
            ("vss.landing", "vss.landing"),
        ):
            with self.subTest(name):
                self.assertEqual(relabelled_name(name, names), renamed)

    def test_the_vias_that_keep_one_cut_are_renamed(self) -> None:
        names = relabelling(PICTURE)
        whole = single_cuts("b", why="w")
        apart = spacing("a", "b", times=2)
        stated = single_cuts("a", at=("via.A.high", "pmos.a.gate.access.via"), why="w")
        self.assertEqual(
            relabelled_statements((whole, stated, apart), names),
            (
                whole,
                single_cuts(
                    "a",
                    at=(f"via.{names['A']}.{names['high']}", "pmos.a.gate.access.via"),
                    why="w",
                ),
                apart,
            ),
        )
        self.assertEqual(
            renamed_statements(
                (stated,), lambda via: {"via.A.high": "n1"}.get(via, via)
            ),
            (single_cuts("a", at=("n1", "pmos.a.gate.access.via"), why="w"),),
        )

    def test_fingerprints_rename_the_vias_that_keep_one_cut(self) -> None:
        """`fingerprints` renames a layout's statement of vias with the
        graph, on a picture's native rows (landing_cases' "over", whose vss
        vias stand on the axis, their own images): the two lowerings find
        the same vias of it, renamed, and draw the same; with the statement
        left as it was, the renamed lowering finds none of them, which
        `fingerprints` refuses, as the vias may draw the same either way."""
        pdk = pdks.load("gf180mcuD")
        case = landing_cases.CASES["over"]
        layout = Layout(case.block(pdk), pdk)
        native = case.place(layout)
        expansion = expand(case.routing(), native, name="over")
        vias = tuple(
            n.name
            for n in expansion.graph.nodes
            if isinstance(n, Via) and "vss" in n.name
        )
        self.assertTrue(vias)

        def placed() -> tuple[Layout, NativeRows]:
            layout = Layout(case.block(pdk), pdk)
            layout.state(single_cuts("vss", at=vias, why="the test's subject"))
            return layout, case.place(layout)

        layout, native = placed()
        expansion = expand(case.routing(), native, name="over")
        graph = drawn(layout, expansion, native)
        self.assertEqual(layout._vias_found, set(vias))
        first, renamed = fingerprints(placed, graph)
        self.assertEqual(renamed, first)
        with (
            mock.patch.object(renaming, "_restated", lambda layout, names: None),
            self.assertRaisesRegex(
                AssertionError, r"the renamed lowering found \[\] of the vias"
            ),
        ):
            fingerprints(placed, graph)


if __name__ == "__main__":
    unittest.main()
