"""The two copies of the rules that read a group's places alone, the
crate's and matching_measures.py's, held equal at their tolerances'
boundaries (matching_copies_testing.py): groups of transistors drawn as
plain geometry a nanometre either side of each rule's limit, and swept
across it where its value is a fraction, each rule's message and its
quantities the same by both, and each sweep falling on both sides of the
limit. Deleted with the Python's copy (proposals/layout_in_rust.md, step
15h)."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Sequence

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Shape
from ledare.layout.fingers import Direction, Finger, Side
from ledare.layout.geometry import Rect, Within
from ledare.signoff.cell_tree import rect
from ledare.signoff.matching import matching_copies_testing as copies
from ledare.signoff.matching import matching_measures as measures

PLACES = (
    "gate direction",
    "distance",
    "same well",
    "interdigitation",
    "same metal",
    "no MIM above",
    "common centroid",
    "dispersion",
    "compactness",
    "no unrelated conductors",
)


def finger(
    name: str,
    x: int,
    y: int = 0,
    direction: Direction = "y",
    well: Within = "out",
    region: int | None = None,
) -> Finger:
    """A finger of `name`, its channel 500 nm long and 1 um wide from
    (`x`, `y`), its gate along `direction`, 200 nm of diffusion each side."""
    if direction == "y":
        channel = Rect(x, y, x + 500, y + 1000)
        run = Rect(x - 200, y, x + 700, y + 1000)
    else:
        channel = Rect(x, y, x + 1000, y + 500)
        run = Rect(x, y - 200, x + 1000, y + 700)
    side: Side = "left" if direction == "y" else "bottom"
    return Finger(
        "", "pair", name, channel, direction, side, run, 0, 1, well, region, ()
    )


def _net(path: str, net: str) -> str:
    return net


def measured(
    fingers: Sequence[Finger], metal: Sequence[Shape] = ()
) -> measures.Measured:
    """A cell of `fingers` and `metal` alone, as both copies read it."""
    cell = measures.Measured.__new__(measures.Measured)
    cell.fingers = list(fingers)
    cell.units = []
    cell.dummies = set()
    # Each net as given; `Measured` holds a bound `Nets.net` there.
    vars(cell)["net"] = _net
    cell.by_device = defaultdict(list)
    for f in fingers:
        cell.by_device[(f.path, f.device)].append(f)
    cell.units_of = defaultdict(list)
    cell.metal = defaultdict(list)
    for s in metal:
        cell.metal[s.layer].append(s)
    cell.under = defaultdict(list)
    cell.diffusion = []
    cell.contacts = []
    cell.wiring = None
    shapes = [(0, s.layer, rect(s.rect), s.net, s.scope) for s in metal]
    cell.crossed = measures.crossing(fingers, [], shapes, set(), True)
    return cell


def module(names: Sequence[str]) -> circuit_pb2.Module:
    found = circuit_pb2.Module(name="pair")
    for name in names:
        m = found.netlist.devices.add(name=name).mosfet
        m.d, m.g, m.s, m.b = f"d{name}", "g", "s", "b"
        m.device_class, m.polarity = "nfet", circuit_pb2.NMOS
    return found


class BoundariesTest(unittest.TestCase):
    def check(
        self, fingers: Sequence[Finger], metal: Sequence[Shape] = ()
    ) -> dict[str, bool]:
        """Both copies' rules of the group of `fingers`' devices, which must
        be the same; each rule's verdict."""
        names = list(dict.fromkeys(f.device for f in fingers if f.device[0] == "M"))
        cell = measured(fingers, metal)
        out, parts = measures.measure(
            cell, "", module(names), names, PLACES, frozenset()
        )
        copies.same(
            out,
            parts,
            copies.python_places(cell, "", module(names), names, PLACES, frozenset()),
        )
        return {rule: out[rule].passed for rule in PLACES}

    def test_the_distance_at_its_limit(self) -> None:
        verdicts = [
            self.check([finger("M1", 0), finger("M2", 500 + gap)])["distance"]
            for gap in (19_999, 20_000, 20_001)
        ]
        self.assertEqual(verdicts, [True, True, False])
        self.check([finger("M1", 0), finger("M2", 21_000), finger("M3", 42_000)])

    def test_the_common_centroid_at_its_limit(self) -> None:
        verdicts = [
            self.check(
                [finger("M1", 0), finger("M1", 3000), finger("M2", 1500 + apart)]
            )["common centroid"]
            for apart in (-11, -10, 9, 10, 11)
        ]
        self.assertEqual(verdicts, [False, True, True, True, False])

    def test_the_interdigitation_at_its_limit(self) -> None:
        # M1's centres 250 and 10,250 nm, its centroid 5,250; M2's 4 um
        # from it, of the group's extent of 10 um, 0.4, a nanometre either
        # way.
        verdicts = [
            self.check(
                [finger("M1", 0), finger("M1", 10_000), finger("M2", 9000 + step)]
            )["interdigitation"]
            for step in (-1, 0, 1)
        ]
        self.assertEqual(verdicts, [True, True, False])

    def test_the_compactness_at_its_limit(self) -> None:
        verdicts = [
            self.check([finger("M1", 0), finger("M2", 5500 + step)])["compactness"]
            for step in (-1, 0, 1)
        ]
        self.assertEqual(verdicts, [True, True, False])
        # Another device in the array: counted, an int.
        held = self.check([finger("M1", 0), finger("O1", 1000), finger("M2", 2000)])
        self.assertFalse(held["compactness"])

    def test_the_metal_at_its_limits(self) -> None:
        # Metal over M1's channel, 500 nm long: 5 nm of it is 1 %.
        for layer, net, rule, verdicts in (
            ("m1", "g", "same metal", [True, True, False]),
            ("m2", "x", "no unrelated conductors", [True, True, False]),
            ("capm", "g", "no MIM above", [False, False, False]),
        ):
            with self.subTest(rule=rule):
                found = [
                    self.check(
                        [finger("M1", 0), finger("M2", 1000)],
                        [Shape(layer, Rect(0, -100, width, 1100), net, scope="X1")],
                    )[rule]
                    for width in (4, 5, 6)
                ]
                self.assertEqual(found, verdicts)

    def test_the_dispersion_across_its_limit(self) -> None:
        # A quad, M1 and M2 each on a diagonal, 0 % apart; M2's lower
        # finger moved right, its second moment along x grows past 5 % of
        # the group's, about 1 % for each 20 nm.
        verdicts = [
            self.check(
                [
                    finger("M1", 0),
                    finger("M1", 2000, 2000),
                    finger("M2", 2000 + step),
                    finger("M2", 0, 2000),
                ]
            )["dispersion"]
            for step in range(0, 300, 7)
        ]
        self.assertTrue(verdicts[0])
        self.assertFalse(verdicts[-1])

    def test_the_directions_and_wells(self) -> None:
        held = self.check([finger("M1", 0), finger("M2", 2000, direction="x")])
        self.assertFalse(held["gate direction"])
        cases: list[list[tuple[Within, int | None]]] = [
            [("in", 1), ("in", 1)],
            [("in", 1), ("in", 2)],
            [("in", 1), ("out", None)],
            [("across", None), ("across", None)],
        ]
        for wells in cases:
            with self.subTest(wells=wells):
                self.check(
                    [
                        finger(f"M{k}", 2000 * k, well=well, region=region)
                        for k, (well, region) in enumerate(wells, 1)
                    ]
                )


if __name__ == "__main__":
    unittest.main()
