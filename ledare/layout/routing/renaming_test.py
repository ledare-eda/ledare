"""The renamings that the tests of names use reverse every name's order,
and rename every reference to a name with it: a graph's, and the vias that
a layout's statements name."""

import unittest
from itertools import combinations
from pathlib import Path
from unittest import mock

from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, NativeRows, single_cuts, spacing
from ledare.layout.routing import graph_texts, renaming, segment_cases
from ledare.layout.routing.graph import (
    Distance,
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
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.orders import SpatialOrder
from ledare.layout.routing.renaming import (
    fingerprints,
    renamed_statements,
    reversing,
)
from ledare.pdk import pdk as pdks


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
            distances=(Distance("near", "v", "s", 340),),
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
        # And a distance, its two items with the names that they take, its
        # bound as it was.
        (near,) = renamed.distances
        self.assertNotIn(near.name, ("near", "v", "s"))
        self.assertEqual(
            (near.first, near.second, near.most),
            (via.name, renamed.segments[0].name, 340),
        )
        # A pin keeps its native source.
        pins = [n for n in renamed.nodes if isinstance(n, Pin)]
        self.assertEqual([n.source for n in pins], ["A", "B"])

    def test_a_renamed_spacing_width_within_or_distance_loses_its_label(
        self,
    ) -> None:
        # Renamed, a spacing's, a width's, a within's and a distance's
        # reasons name them
        # by their new names, as the label is its client's text of the old
        # ones.
        graph = Graph(
            (),
            (),
            spacings=(Spacing("spacing(x)", ("x",), ("y",), 2, label="spacing(x)"),),
            widths=(Width("width(x)", ("x",), 1000, label="width(x)"),),
            withins=(Within("in", "s", "row", label="s in row"),),
            distances=(Distance("near", "s", "t", 340, label="most_gap(s, t, 340)"),),
        )
        renamed, _ = reversing(graph, {"row": Object(Rect(0, 0, 1, 1))})
        (spaced,), (wide,), (held,) = renamed.spacings, renamed.widths, renamed.withins
        (near,) = renamed.distances
        self.assertEqual(
            (spaced.label, wide.label, held.label, near.label), ("", "", "", "")
        )
        self.assertNotEqual((spaced.name, wide.name), ("spacing(x)", "width(x)"))


class StatementsTest(unittest.TestCase):
    """A block's statements of the vias that keep one cut name them as the
    graph does, so a renaming renames them too."""

    def test_the_vias_that_keep_one_cut_are_renamed(self) -> None:
        whole = single_cuts("b", why="w")
        apart = spacing("a", "b", times=2)
        stated = single_cuts("a", at=("vp", "vq"), why="w")
        self.assertEqual(
            renamed_statements(
                (whole, stated, apart), lambda via: {"vq": "n1"}.get(via, via)
            ),
            (whole, single_cuts("a", at=("n1", "vp"), why="w"), apart),
        )

    def test_fingerprints_rename_the_vias_that_keep_one_cut(self) -> None:
        """`fingerprints` renames a layout's statement of vias with the
        graph, on `segment_cases.three_vias`' mirrored pads, whose graph
        is kept as text (testdata/mirrored_pads.txtpb) and whose pads'
        vias, each the other's image, a second cut's pad fits neither way:
        the two lowerings find the same vias of it, renamed, and draw the
        same; with the statement left as it was, the renamed lowering finds
        none of them, which `fingerprints` refuses, as the vias draw the
        same either way."""
        pdk = pdks.load("gf180mcuD")
        graph = graph_texts.read(
            Path(__file__).parent / "testdata" / "mirrored_pads.txtpb"
        )
        vias = ("image.vp", "vp")
        layouts: list[Layout] = []

        def placed() -> tuple[Layout, NativeRows]:
            prepared, _ = segment_cases.three_vias(pdk, mirrored=True)
            layout = prepared.layout
            layout.state(single_cuts("link", at=vias, why="the test's subject"))
            objects = {name: o.rect for name, o in prepared.objects.items()}
            layouts.append(layout)
            return layout, NativeRows((), (), {}, (), prepared.pins, objects, "", {})

        first, renamed = fingerprints(placed, graph)
        self.assertEqual(renamed, first)
        # The first lowering found both vias by their names, and the
        # renamed one the same two by their new names.
        self.assertEqual(layouts[0]._vias_found, set(vias))
        self.assertEqual(len(layouts[1]._vias_found), 2)
        self.assertNotEqual(layouts[1]._vias_found, set(vias))
        with (
            mock.patch.object(renaming, "_restated", lambda layout, names: None),
            self.assertRaisesRegex(
                AssertionError, r"the renamed lowering found \[\] of the vias"
            ),
        ):
            fingerprints(placed, graph)


if __name__ == "__main__":
    unittest.main()
