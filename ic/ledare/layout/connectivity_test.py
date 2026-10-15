"""Tests the check of shorts and opens by net."""

from __future__ import annotations

import unittest

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.connectivity import Problem, check
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


def _m1(net: str, x0: int, y0: int, x1: int, y1: int) -> Shape:
    return Shape("m1", Rect(x0, y0, x1, y1), net)


class CheckTest(unittest.TestCase):
    def setUp(self) -> None:
        # SKY130, for its local interconnect between contacts and "m1".
        self.tech = Tech(pdk_lib.load("sky130A"))

    def _check(self, *shapes: Shape) -> list[Problem]:
        return check(list(shapes), self.tech)

    def _kinds(self, *shapes: Shape) -> list[str]:
        return [problem.kind for problem in self._check(*shapes)]

    def test_clean_nets(self) -> None:
        self.assertEqual(
            self._check(
                _m1("a", 0, 0, 100, 100),
                _m1("a", 50, 50, 300, 100),
                _m1("b", 400, 0, 500, 100),
                # Over a, but on another layer.
                Shape("m2", Rect(0, 0, 100, 100), "c"),
                # Wells and implants have no nets, and join nothing.
                Shape("nwell", Rect(-1000, -1000, 1000, 1000)),
                Shape("nplus", Rect(-1000, -1000, 1000, 1000)),
            ),
            [],
        )

    def test_short(self) -> None:
        problems = self._check(_m1("a", 0, 0, 100, 100), _m1("b", 100, 20, 200, 80))
        self.assertEqual(len(problems), 1, problems)
        self.assertEqual(problems[0].kind, "short")
        self.assertEqual(
            problems[0].message,
            "a and b are shorted: m1 (0, 0)-(0.1, 0.1) um (a) touches "
            "m1 (0.1, 0.02)-(0.2, 0.08) um (b)",
        )

    def test_short_through_other_shapes_is_reported_once(self) -> None:
        problems = self._check(
            _m1("a", 0, 0, 100, 100),
            _m1("b", 100, 0, 200, 100),
            _m1("b", 200, 0, 300, 100),
            _m1("a", 300, 0, 400, 100),
        )
        self.assertEqual([p.kind for p in problems], ["short"], problems)
        self.assertRegex(problems[0].message, "^a and b are shorted")

    def test_open(self) -> None:
        problems = self._check(
            _m1("a", 0, 0, 100, 100),
            _m1("a", 200, 0, 300, 100),
            _m1("a", 250, 50, 400, 100),
        )
        self.assertEqual(len(problems), 1, problems)
        self.assertEqual(problems[0].kind, "open")
        self.assertEqual(
            problems[0].message,
            "a is in 2 unconnected pieces, e.g. at m1 (0, 0)-(0.1, 0.1) um; "
            "m1 (0.2, 0)-(0.3, 0.1) um",
        )

    def test_layers_join_only_through_cuts(self) -> None:
        m1 = _m1("a", 0, 0, 500, 500)
        m2 = Shape("m2", Rect(0, 0, 500, 500), "a")
        self.assertEqual(self._kinds(m1, m2), ["open"])
        via = Shape("via1", Rect(100, 100, 250, 250), "a")
        self.assertEqual(self._check(m1, m2, via), [])

    def test_contacts_join_diffusion_and_poly_to_li(self) -> None:
        li = Shape("li", Rect(0, 0, 1000, 300), "a")
        diff = Shape("diff", Rect(0, 0, 300, 300), "a")
        poly = Shape("poly", Rect(700, 0, 1000, 300), "a")
        contacts = [
            Shape("contact", Rect(50, 50, 220, 220), "a"),
            Shape("contact", Rect(750, 50, 920, 220), "a"),
        ]
        self.assertEqual(self._check(li, diff, poly, *contacts), [])
        self.assertEqual(self._kinds(li, diff, poly, contacts[0]), ["open"])

    def test_a_cut_shorts_the_nets_it_joins(self) -> None:
        problems = self._check(
            _m1("a", 0, 0, 500, 500),
            Shape("m2", Rect(0, 0, 500, 500), "b"),
            Shape("via1", Rect(100, 100, 250, 250), "a"),
        )
        self.assertEqual([p.kind for p in problems], ["short"], problems)
        self.assertRegex(
            problems[0].message, r"^a and b are shorted: via1 .* \(a\) touches m2"
        )

    def test_a_cut_must_join_two_conductors(self) -> None:
        alone = Shape("via1", Rect(0, 0, 150, 150), "a")
        problems = self._check(alone)
        self.assertEqual([p.kind for p in problems], ["shape"])
        self.assertEqual(
            problems[0].message,
            "via1 (0, 0)-(0.15, 0.15) um (a) joins nothing, not two conductors",
        )
        on_m1 = self._check(alone, _m1("a", 0, 0, 150, 150))
        self.assertEqual([p.kind for p in on_m1], ["shape"])
        self.assertRegex(on_m1[0].message, r"\(a\) joins m1, not two conductors")
        # A cut on the wrong conductors joins nothing either.
        on_li = self._check(alone, Shape("li", Rect(0, 0, 150, 150), "a"))
        self.assertRegex(on_li[0].message, "joins nothing")

    def test_a_cut_must_overlap_what_it_joins(self) -> None:
        """A cut that only touches a conductor's edge doesn't join it."""
        problems = self._check(
            _m1("a", 0, 0, 100, 150),
            Shape("m2", Rect(100, 0, 250, 150), "a"),
            Shape("via1", Rect(100, 0, 250, 150), "a"),
        )
        self.assertEqual(sorted(p.kind for p in problems), ["open", "shape"])

    def test_channels_dont_join_sources_and_drains(self) -> None:
        source = Shape("diff", Rect(0, 0, 300, 1000), "s")
        channel = Shape("diff", Rect(300, 0, 450, 1000))
        drain = Shape("diff", Rect(450, 0, 750, 1000), "d")
        self.assertEqual(self._check(source, channel, drain), [])
        # Without the channel between them, they would be shorted.
        touching = Shape("diff", Rect(300, 0, 600, 1000), "d")
        self.assertEqual(self._kinds(source, touching), ["short"])

    def test_conductors_and_cuts_need_nets(self) -> None:
        for layer in ("m1", "poly", "li", "tap", "contact", "via1"):
            with self.subTest(layer):
                problems = self._check(Shape(layer, Rect(0, 0, 10, 20)))
                self.assertEqual(
                    problems,
                    [Problem("shape", f"{layer} (0, 0)-(0.01, 0.02) um has no net")],
                )
        # A cut without a net doesn't short anything to a net "".
        self.assertEqual(
            self._check(
                _m1("a", 0, 0, 1000, 1000), Shape("via1", Rect(400, 400, 550, 550))
            ),
            [Problem("shape", "via1 (0.4, 0.4)-(0.55, 0.55) um has no net")],
        )

    def test_touching_edges_join_but_corners_dont(self) -> None:
        self.assertEqual(
            self._check(_m1("a", 0, 0, 100, 100), _m1("a", 100, 0, 200, 50)), []
        )
        self.assertEqual(
            self._kinds(_m1("a", 0, 0, 100, 100), _m1("a", 100, 100, 200, 200)),
            ["open"],
        )
        self.assertEqual(
            self._check(_m1("a", 0, 0, 100, 100), _m1("b", 100, 100, 200, 200)), []
        )

    def test_taps_tie_their_well_or_the_substrate(self) -> None:
        def tap(net: str, x: int, implant: str) -> list[Shape]:
            return [
                Shape("tap", Rect(x, 0, x + 500, 500), net),
                Shape(implant, Rect(x - 100, -100, x + 600, 600)),
            ]

        well = Shape("nwell", Rect(-1000, -1000, 3000, 2000))
        other_well = Shape("nwell", Rect(6000, -1000, 9000, 2000))
        # Taps in separate wells, and a p-tap outside them.
        self.assertEqual(
            self._check(
                well,
                other_well,
                *tap("vdd", 0, "nplus"),
                *tap("s2", 7000, "nplus"),
                *tap("vss", 20_000, "pplus"),
            ),
            [],
        )
        problems = self._check(
            *tap("vss", 20_000, "pplus"), *tap("gnd", 30_000, "pplus")
        )
        self.assertEqual(
            problems,
            [
                Problem(
                    "short",
                    "gnd and vss are shorted through the substrate, which taps tie "
                    "to each: tap (30, 0)-(30.5, 0.5) um (gnd); "
                    "tap (20, 0)-(20.5, 0.5) um (vss)",
                )
            ],
        )
        # Wells that touch are one.
        joined = Shape("nwell", Rect(3000, -1000, 6000, 2000))
        problems = self._check(
            well, joined, other_well, *tap("vdd", 0, "nplus"), *tap("s2", 7000, "nplus")
        )
        self.assertEqual([p.kind for p in problems], ["short"], problems)
        self.assertRegex(
            problems[0].message,
            r"^s2 and vdd are shorted through the n-well at \(-1, -1\)-\(3, 2\) um",
        )

    def test_long_shapes_far_from_the_origin(self) -> None:
        """Shapes spanning many squares of the index, at negative
        coordinates, meet where they overlap."""
        problems = self._check(
            _m1("a", -50_000, -30_000, 50_000, -29_800),
            _m1("a", 40_000, -60_000, 40_200, -29_900),
            _m1("b", -45_000, -29_800, -44_800, 0),
        )
        self.assertEqual([p.kind for p in problems], ["short"], problems)


if __name__ == "__main__":
    unittest.main()
