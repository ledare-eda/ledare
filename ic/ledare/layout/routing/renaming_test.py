"""The renamings that the blocks' tests of names use reverse every name's
order, and rename every reference to a name with it: a graph's, and a
picture's columns and lines."""

import unittest
from itertools import combinations

from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.graph import (
    Graph,
    NativeAccess,
    Pin,
    SameMetal,
    Segment,
    Spacing,
    Via,
)
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import mirror_x, parse
from ic.ledare.layout.routing.renaming import (
    relabelled,
    relabelled_symmetry,
    relabelling,
    reversing,
)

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
        )
        renamed, objects, layers, spaces = reversing(
            graph, {"row": Rect(0, 0, 1, 1)}, {"row": ("m1",)}, {"row": {"m1": 9}}
        )
        self.assertEqual(layers, {next(iter(objects)): ("m1",)})
        self.assertEqual(spaces, {next(iter(objects)): {"m1": 9}})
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
        # A pin keeps its native source.
        pins = [n for n in renamed.nodes if isinstance(n, Pin)]
        self.assertEqual([n.source for n in pins], ["A", "B"])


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


if __name__ == "__main__":
    unittest.main()
