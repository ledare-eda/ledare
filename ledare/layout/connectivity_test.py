# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the checks of shorts and opens by net, the n-wells' nets, the checks
of floating conductors, of one net's notches and gaps narrower than its
layer's space, and of shapes narrower than their layer's width that their
net's metal doesn't abut."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from typing import Any, cast

from ledare.layout import corner_cases
from ledare.layout.cell import Cell, Pin, Shape
from ledare.layout.connectivity import (
    PlacedPin,
    Problem,
    check,
    cornered,
    facing_gap,
    floating,
    narrow,
    notch_sites,
    notches,
    unspaced,
    well_nets,
)
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2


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
                # Wells and implants join nothing, a well on the net of its
                # taps (`well_nets`) or on none.
                Shape("nwell", Rect(-1000, -1000, 1000, 1000)),
                Shape("nwell", Rect(-1000, -1000, 1000, 1000), "b"),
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

    def test_each_n_well_on_the_net_of_its_taps(self) -> None:
        """The net that `finish` gives each n-well (`well_nets`): that of
        the n-taps in it, or in the n-wells that touch it in turn; none for
        an n-well that no tap ties, which a p-tap outside it doesn't, nor
        for one that taps of two nets tie, a short."""

        def tap(net: str, x: int, implant: str) -> list[Shape]:
            return [
                Shape("tap", Rect(x, 0, x + 500, 500), net),
                Shape(implant, Rect(x - 100, -100, x + 600, 600)),
            ]

        well = Rect(-1000, -1000, 3000, 2000)
        joined = Rect(3000, -1000, 6000, 2000)
        untied = Rect(10_000, -1000, 12_000, 2000)
        shorted = Rect(20_000, -1000, 26_000, 2000)
        self.assertEqual(
            well_nets(
                [
                    Shape("nwell", well),
                    Shape("nwell", joined),
                    Shape("nwell", untied),
                    Shape("nwell", shorted),
                    *tap("vdd", 0, "nplus"),
                    *tap("vss", 14_000, "pplus"),
                    *tap("a", 21_000, "nplus"),
                    *tap("b", 24_000, "nplus"),
                ]
            ),
            {well: "vdd", joined: "vdd"},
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


class FloatingTest(unittest.TestCase):
    """A piece of a net floats where it reaches no device's terminal and no
    pin (decisions/verification.md, "No conductor floats")."""

    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load("sky130A"))
        # A source's diffusion, and li and m1 over it, joined by cuts.
        self.source = [
            Shape("diff", Rect(0, 0, 300, 300), "a"),
            Shape("contact", Rect(50, 50, 220, 220), "a"),
            Shape("li", Rect(0, 0, 300, 300), "a"),
            Shape("mcon", Rect(50, 50, 220, 220), "a"),
            _m1("a", 0, 0, 2000, 300),
        ]

    def _floating(
        self,
        *shapes: Shape,
        pins: tuple[Pin, ...] = (),
        placed: tuple[PlacedPin, ...] = (),
    ) -> list[str]:
        return [p.message for p in floating(list(shapes), self.tech, pins, placed)]

    def test_a_piece_that_reaches_a_terminal_or_a_pin(self) -> None:
        self.assertEqual(self._floating(*self.source), [])
        pin = Pin("b", "m1", Rect(0, 0, 100, 100))
        self.assertEqual(self._floating(_m1("b", 0, 0, 500, 100), pins=(pin,)), [])

    def test_a_piece_that_reaches_nothing(self) -> None:
        self.assertEqual(
            self._floating(*self.source, _m1("a", 3000, 0, 4000, 300)),
            [
                "a piece of net a floats: m1 (3, 0)-(4, 0.3) um reaches no gate, "
                "diffusion, tap, resistor head, capacitor plate or pin"
            ],
        )
        self.assertEqual(
            self._floating(
                _m1("b", 0, 0, 500, 300),
                Shape("via1", Rect(100, 100, 250, 250), "b"),
                Shape("m2", Rect(0, 0, 300, 2000), "b"),
            ),
            [
                "a piece of net b floats: 3 shapes on m1, m2 and via1 within "
                "(0, 0)-(0.5, 2) um, e.g. m1 (0, 0)-(0.5, 0.3) um, reach no "
                "gate, diffusion, tap, resistor head, capacitor plate or pin"
            ],
        )

    def test_only_a_pin_of_its_net_and_layer_reaches_a_piece(self) -> None:
        wire = _m1("b", 0, 0, 500, 100)
        for pin in (
            Pin("c", "m1", Rect(0, 0, 100, 100)),
            Pin("b", "m2", Rect(0, 0, 100, 100)),
            Pin("b", "m1", Rect(600, 0, 700, 100)),
        ):
            with self.subTest(pin):
                self.assertEqual(len(self._floating(wire, pins=(pin,))), 1)

    def test_only_a_net_joins_its_own_shapes(self) -> None:
        # b's wire touches a's, which reaches a source: a short, which
        # `check` reports, leaves b's piece floating.
        self.assertEqual(
            len(self._floating(*self.source, _m1("b", 2000, 0, 2500, 300))), 1
        )

    def test_poly_is_a_gate_over_a_channel(self) -> None:
        poly = Shape("poly", Rect(300, -200, 450, 1200), "g")
        channel = Shape("diff", Rect(300, 0, 450, 1000))
        self.assertEqual(self._floating(poly, channel), [])
        self.assertEqual(len(self._floating(poly)), 1)
        # Beside a channel, it is no gate.
        beside = Shape("diff", Rect(450, 0, 600, 1000))
        self.assertEqual(len(self._floating(poly, beside)), 1)

    def test_taps_heads_and_plates_are_terminals(self) -> None:
        (resistor,) = self.tech.rules.resistors
        (capacitor,) = self.tech.rules.capacitors
        body = Shape(resistor.body, Rect(0, 0, 350, 2000))
        head = Shape(resistor.head, Rect(0, 2000, 350, 4000), "r")
        plate = Shape(capacitor.plate, Rect(0, 0, 2000, 2000), "t")
        bottom = Shape(capacitor.bottom, Rect(-500, -500, 2500, 2500), "b")
        self.assertEqual(
            self._floating(
                Shape("tap", Rect(0, 0, 300, 300), "vss"), body, head, plate, bottom
            ),
            [],
        )
        # A head away from the body, metal under no top plate, or a top
        # plate over no metal of the bottom plate's layer is no terminal.
        self.assertEqual(len(self._floating(head)), 1)
        self.assertEqual(len(self._floating(bottom)), 1)
        self.assertEqual(
            self._floating(plate),
            [
                f"a piece of net t floats: {capacitor.plate} (0, 0)-(2, 2) um "
                "reaches no gate, diffusion, tap, resistor head, capacitor plate "
                "or pin"
            ],
        )
        beside = Shape(capacitor.bottom, Rect(2000, 0, 4000, 2000), "b")
        self.assertEqual(len(self._floating(plate, beside)), 2)

    def test_the_terminals_are_those_of_the_rules_tech_was_made_from(self) -> None:
        """`floating` reads the rules of the descriptor that its `Tech` was
        made from, as `Tech` reads every rule in Rust: a change to
        `tech.rules` after reaches none of them, nor a copy's
        (`with_least_rows`), which shares them."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_lib.load("sky130A").descriptor)
        tech = Tech(pdk_lib.Pdk(descriptor))
        (resistor,) = tech.rules.resistors
        body = Shape(resistor.body, Rect(0, 0, 350, 2000))
        head = Shape(resistor.head, Rect(0, 2000, 350, 4000), "r")
        self.assertEqual(floating([body, head], tech, []), [])
        resistor.head = "m1"
        for checked in (tech, tech.with_least_rows({"poly"})):
            with self.subTest(least_rows=checked.least_rows):
                self.assertEqual(floating([body, head], checked, []), [])

    def test_a_childs_pin_ends_no_piece_but_one_drawn_elsewhere_does(self) -> None:
        """A piece that only a placed child's pin ends floats, and the
        problem names the pin; a pin of a cell drawn elsewhere ends it."""
        wire = _m1("n", 0, 0, 500, 100)
        pin = Pin("n", "m1", Rect(0, 0, 100, 100))
        self.assertEqual(
            self._floating(wire, placed=(PlacedPin("X1", "p", pin),)),
            [
                "a piece of net n floats: m1 (0, 0)-(0.5, 0.1) um reaches no "
                "gate, diffusion, tap, resistor head, capacitor plate or pin; it "
                "holds X1's pin of p, which reaches nothing in X1 and so ends no "
                "piece here: connect n to a terminal, or delete the pin"
            ],
        )
        drawn = PlacedPin("X1", "p", pin, elsewhere=True)
        self.assertEqual(self._floating(wire, placed=(drawn,)), [])


class _Placed(PlacedPin):
    """A subclass of `PlacedPin`, which the checks refuse."""


class ExactTypesTest(unittest.TestCase):
    """`check`, `well_nets` and `floating` take `Shape`s, `Pin`s and
    `PlacedPin`s of exact fields, each refused otherwise with a TypeError
    that names its type, and names that are valid Unicode text."""

    def test_each_value_of_another_type_is_refused(self) -> None:
        tech = Tech(pdk_lib.load("sky130A"))
        wire = _m1("n", 0, 0, 500, 100)
        pin = Pin("n", "m1", Rect(0, 0, 100, 100))
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "shapes must be Shapes, not Pin",
                lambda: check(cast(Any, [wire, pin]), tech),
            ),
            (
                TypeError,
                "exports must be Pins, not Shape",
                lambda: check([wire], tech, cast(Any, [wire])),
            ),
            (
                TypeError,
                "shapes must be Shapes, not tuple",
                lambda: well_nets(cast(Any, [("nwell", Rect(0, 0, 1, 1), "")])),
            ),
            (
                TypeError,
                "pins must be Pins, not Shape",
                lambda: floating([wire], tech, cast(Any, [wire])),
            ),
            (
                TypeError,
                "placed must be PlacedPins, not _Placed",
                lambda: floating([wire], tech, [], [_Placed("X1", "p", pin)]),
            ),
            (
                TypeError,
                "placed must be PlacedPins of a str instance and port and a bool "
                "elsewhere, not one whose port is of type NoneType",
                lambda: floating(
                    [wire], tech, [], [PlacedPin("X1", cast(Any, None), pin)]
                ),
            ),
            (
                TypeError,
                "placed must be PlacedPins of a str instance and port and a bool "
                "elsewhere, not one whose elsewhere is of type int",
                lambda: floating(
                    [wire], tech, [], [PlacedPin("X1", "p", pin, cast(Any, 1))]
                ),
            ),
            (
                TypeError,
                "a PlacedPin's pin must be Pins, not Shape",
                lambda: floating(
                    [wire], tech, [], [PlacedPin("X1", "p", cast(Any, wire))]
                ),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: check([_m1("n\ud800", 0, 0, 500, 100)], tech),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: floating([wire], tech, [], [PlacedPin("X\ud800", "p", pin)]),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_the_facing_gaps_take_shapes_and_refuse_as_the_python_did(self) -> None:
        """`notch_sites`, `narrow` and `unspaced` take a list or a tuple of
        `Shape`s, `metal` read first, and refuse as the Python did, in its
        words, past the 32 bits that KLayout read the corners in and the 64
        bits of a `Rect`."""
        sky = Tech(pdk_lib.load("sky130A"))
        wire = _m1("a", 0, 0, 500, 300)
        pin = Pin("a", "m1", Rect(0, 0, 100, 100))
        sliver = _m1("a", -(2**63), 0, -(2**63) + 100, 800)
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "shapes must be Shapes, not Pin",
                lambda: notch_sites(cast(Any, [wire, pin]), sky),
            ),
            (
                TypeError,
                "metal must be Shapes, not tuple",
                lambda: narrow(cast(Any, [pin]), cast(Any, [()]), sky),
            ),
            (
                TypeError,
                "metal must be Shapes, not Pin",
                lambda: unspaced(cast(Any, [pin]), cast(Any, [pin]), sky),
            ),
            (
                TypeError,
                "shapes must be a list or a tuple of Shapes, not generator",
                lambda: notch_sites(cast(Any, (s for s in [wire])), sky),
            ),
            (
                TypeError,
                "metal must be a list or a tuple of Shapes, not generator",
                lambda: narrow([wire], cast(Any, (s for s in [wire])), sky),
            ),
            (
                TypeError,
                "shapes must be a list or a tuple of Shapes, not generator",
                lambda: narrow(cast(Any, (s for s in [wire])), [wire], sky),
            ),
            (
                TypeError,
                "metal must be a list or a tuple of Shapes, not dict_values",
                lambda: unspaced([wire], cast(Any, {0: wire}.values()), sky),
            ),
            (
                TypeError,
                "shapes must be a list or a tuple of Shapes, not set",
                lambda: unspaced(cast(Any, {wire}), [wire], sky),
            ),
            (
                # A cell's list of another kind than shapes isn't one.
                TypeError,
                "shapes must be a list or a tuple of Shapes, not Pins",
                lambda: notch_sites(cast(Any, Cell("pinned").pins), sky),
            ),
            (
                TypeError,
                "Value out of range: 2147483648, max value is 2147483647 for argument "
                "#3 ('right') in Box.__init__",
                lambda: notches([_m1("a", 0, 0, 2**31, 300)], sky),
            ),
            (
                OverflowError,
                "-9223372036854775848: an edge past the 64 bits that a Rect holds",
                lambda: narrow([sliver], [sliver], sky),
            ),
            (
                OverflowError,
                "a coordinate past the 64 bits that a Rect or a Transform holds",
                lambda: notches([_m1("a", 2**63 - 101, 0, 2**63 - 1, 300)], sky),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertEqual(str(raised.exception), words)

    def test_among_and_least_are_asked_as_the_python_asked_them(self) -> None:
        """`among` by `in`, of each shape of a net as it is met, and
        `least` by its truth and its call, of each pair that doesn't touch on
        a layer with a relaxed space, before its distance is measured; an
        error of either is raised as it is. Each is given equal strs, not
        the shapes' own."""
        sky = Tech(pdk_lib.load("sky130A"))
        below, above = _m1("a", 0, 0, 300, 300), _m1("a", 100, 400, 200, 700)
        diagonal = [_m1("b", 1000, 0, 1300, 300), _m1("b", 1380, 380, 1700, 700)]
        asked: list[object] = []

        class Among:
            def __contains__(self, pair: object) -> bool:
                asked.append(pair)
                return pair == ("m1", "b")

        (site,) = notch_sites([below, above, *diagonal], sky, among=cast(Any, Among()))
        self.assertEqual(site.net, "b")
        self.assertEqual(asked, [("m1", "a"), ("m1", "a"), ("m1", "b"), ("m1", "b")])
        # A site gives back the shapes themselves.
        (gap,) = notch_sites([below, above], sky)
        self.assertIs(gap.shapes[0], below)
        self.assertIs(gap.shapes[1], above)

        gf = Tech(pdk_lib.load("gf180mcuD"))
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        near = Shape("m2", Rect(0, 580, 1000, 860), "b")
        questions: list[tuple[str, str, str]] = []

        def least(x: str, y: str, layer: str) -> object:
            questions.append((x, y, layer))
            return 0

        self.assertEqual(len(unspaced([a], [a, near], gf, cast(Any, least))), 1)
        self.assertEqual(questions, [("a", "b", "m2")])
        # Of a pair 0.4 um apart too, past the relaxed space, 0.31 um, but
        # in a square near: before its distance is measured, as the Python
        # asked it.
        questions.clear()
        far = Shape("m2", Rect(0, 680, 1000, 960), "b")
        self.assertEqual(unspaced([a], [a, far], gf, cast(Any, least)), [])
        self.assertEqual(questions, [("a", "b", "m2")])

        class Falsy:
            calls = 0

            def __bool__(self) -> bool:
                return False

            def __call__(self, *_: object) -> bool:
                Falsy.calls += 1
                return True

        self.assertEqual(len(unspaced([a], [a, near], gf, cast(Any, Falsy()))), 1)
        self.assertEqual(Falsy.calls, 0)

        def refusing(*_: object) -> bool:
            raise LookupError("asked")

        with self.assertRaisesRegex(LookupError, "asked"):
            unspaced([a], [a, near], gf, refusing)

    def test_unspaced_tells_shapes_apart_by_their_objects(self) -> None:
        """A pair once by its first shape, of one object: the same object
        twice in `shapes` once, two equal objects each."""
        gf = Tech(pdk_lib.load("gf180mcuD"))
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        again = Shape("m2", Rect(0, 0, 1000, 280), "a")
        near = Shape("m2", Rect(0, 580, 1000, 860), "b")
        self.assertEqual(len(unspaced([a, a], [a, near], gf)), 1)
        self.assertEqual(len(unspaced([a, again], [a, near], gf)), 2)


class NotchesTest(unittest.TestCase):
    """On SKY130's m1, whose space is 0.14 um."""

    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load("sky130A"))

    def _notches(self, *shapes: Shape) -> list[str]:
        return [p.message for p in notches(list(shapes), self.tech)]

    def test_two_pads_either_side_of_a_bar_less_tall_than_they_are(self) -> None:
        # Two pads 0.1 um apart over a bar between them, which leaves the
        # gap open above and below it: a notch either side, as DRC finds.
        left, right = _m1("a", 0, 0, 300, 800), _m1("a", 400, 0, 700, 800)
        bar = _m1("a", 100, 300, 600, 500)
        self.assertEqual(
            self._notches(left, bar, right),
            [
                "a leaves a gap narrower than m1's space, 0.14 um: m1 (0, "
                "0)-(0.3, 0.8) um and m1 (0.4, 0)-(0.7, 0.8) um face each "
                "other 0.1 um apart, and the metal between them, (0.3, "
                "0)-(0.4, 0.8) um, isn't all drawn, which DRC finds as a "
                "notch or a space"
            ],
        )
        # Filled across the pads' height, it is one conductor.
        fill = _m1("a", 300, 0, 400, 800)
        self.assertEqual(self._notches(left, bar, right, fill), [])

    def test_a_gap_along_y_and_one_without_metal_between(self) -> None:
        # One net's two shapes that nothing joins on the layer face each
        # other too: DRC's space rule doesn't read nets.
        below, above = _m1("a", 0, 0, 300, 300), _m1("a", 100, 400, 200, 700)
        (message,) = self._notches(below, above)
        self.assertIn("face each other 0.1 um apart", message)
        self.assertIn("(0.1, 0.3)-(0.2, 0.4) um", message)

    def test_only_what_faces_under_the_space_on_one_net(self) -> None:
        for shapes in (
            # The space apart.
            (_m1("a", 0, 0, 300, 300), _m1("a", 440, 0, 700, 300)),
            # Touching, and overlapping.
            (_m1("a", 0, 0, 300, 300), _m1("a", 300, 0, 700, 300)),
            (_m1("a", 0, 0, 300, 300), _m1("a", 200, 100, 700, 200)),
            # Corner to corner, which no edges face across.
            (_m1("a", 0, 0, 300, 300), _m1("a", 400, 400, 700, 700)),
            # Two nets, which the routing's proof and DRC hold apart.
            (_m1("a", 0, 0, 300, 300), _m1("b", 400, 0, 700, 300)),
            # On two layers.
            (_m1("a", 0, 0, 300, 300), Shape("m2", Rect(400, 0, 700, 300), "a")),
            # The gap filled by two shapes together.
            (
                _m1("a", 0, 0, 300, 300),
                _m1("a", 400, 0, 700, 300),
                _m1("a", 250, 0, 450, 150),
                _m1("a", 250, 150, 450, 300),
            ),
        ):
            with self.subTest(shapes=shapes):
                self.assertEqual(self._notches(*shapes), [])

    def test_corners_and_necks_as_the_decks_read_them(self) -> None:
        # Each case of corner_cases.py, which corner_check_test holds to
        # the decks: the merged metal's corner gaps, in line or not, its
        # necks, the one that a third shape moves a corner of too, and a
        # corner that it touches at a point, each by its kind, and nothing
        # under the net's metal, past the space or across the width.
        for name, (_, kinds) in corner_cases.CASES.items():
            with self.subTest(case=name):
                shapes = corner_cases.shapes(self.tech, name, "m1")
                found = cornered([s.rect for s in shapes], 140, 140)
                self.assertEqual({m.kind for m in found}, kinds)
                self.assertEqual(len(found), len(kinds))
                self.assertEqual(len(self._notches(*shapes)), len(kinds))

    def test_a_meeting_named(self) -> None:
        moved = corner_cases.shapes(self.tech, "neck_moved", "m1")
        (message,) = self._notches(*moved)
        self.assertEqual(
            message,
            "a's m1 meets itself corner to corner 0.081 um apart, under m1's "
            "least width, 0.14 um, at (1.33, 1.405) and (1.4, 1.365) um, which "
            "DRC finds as a width",
        )

    def test_each_site_says_where_it_is(self) -> None:
        # A gap by the two shapes that face across it, a corner meeting by
        # its two corners; `among` keeps the nets that it names, by layer.
        below, above = _m1("a", 0, 0, 300, 300), _m1("a", 100, 400, 200, 700)
        diagonal = _m1("b", 1000, 0, 1300, 300), _m1("b", 1380, 380, 1700, 700)
        sites = notch_sites([below, above, *diagonal], self.tech)
        self.assertEqual(
            [(s.layer, s.net, s.shapes, s.points) for s in sites],
            [
                ("m1", "a", (below, above), ()),
                ("m1", "b", (), ((1300, 300), (1380, 380))),
            ],
        )
        self.assertEqual(
            [s.problem for s in sites], notches([below, above, *diagonal], self.tech)
        )
        (only,) = notch_sites([below, above, *diagonal], self.tech, among={("m1", "b")})
        self.assertEqual(only.net, "b")
        self.assertEqual(
            notch_sites([below, above], self.tech, among={("m2", "a")}), []
        )


class NarrowTest(unittest.TestCase):
    """On SKY130's m1, whose least width is 0.14 um."""

    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load("sky130A"))

    def _narrow(self, shape: Shape, *metal: Shape) -> list[str]:
        return [p.message for p in narrow([shape], [shape, *metal], self.tech)]

    def test_a_fill_between_two_shapes_is_held_across_its_gap(self) -> None:
        # A fill 0.1 um long between two pads: as narrow as its gap along x,
        # which the pads widen, held to the width across; across a grid step
        # under the width, too narrow.
        left, right = _m1("a", 0, 0, 300, 800), _m1("a", 400, 0, 700, 800)
        self.assertEqual(self._narrow(_m1("a", 300, 0, 400, 140), left, right), [])
        self.assertEqual(
            self._narrow(_m1("a", 300, 0, 400, 135), left, right),
            [
                "a has m1 (0.3, 0)-(0.4, 0.135) um 0.135 um tall, under m1's least "
                "width, 0.14 um, and the metal of its net holds it in no band as "
                "wide along y, which DRC finds"
            ],
        )

    def test_a_shape_is_as_wide_as_its_net_s_union(self) -> None:
        # A strip 0.1 um wide beside the rest of a 0.4 um wide rectangle, or
        # beside two shapes, each holding part of its length, of one net:
        # the union is wide enough on every line through it.
        stub = _m1("a", 300, 0, 400, 800)
        for metal in (
            (_m1("a", 0, 0, 300, 800),),
            (_m1("a", 0, 0, 300, 400), _m1("a", 400, 400, 700, 800)),
            (_m1("a", 0, 0, 300, 400), _m1("a", 0, 400, 300, 800)),
        ):
            with self.subTest(metal=metal):
                self.assertEqual(self._narrow(stub, *metal), [])

    def test_a_sliver_of_its_net_is_narrow(self) -> None:
        # The strip alone, beside metal of its net that holds part of its
        # length only, or beside another net's metal or another layer's.
        stub = _m1("a", 300, 0, 400, 800)
        for metal in (
            (),
            (_m1("a", 400, 100, 700, 800),),
            (_m1("b", 0, 0, 300, 800),),
            (Shape("m2", Rect(0, 0, 300, 800), "a"),),
        ):
            with self.subTest(metal=metal):
                (message,) = self._narrow(stub, *metal)
                self.assertIn("0.1 um wide", message)

    def test_shapes_as_wide_as_the_layer_s_width_or_off_conductors(self) -> None:
        self.assertEqual(self._narrow(_m1("a", 0, 0, 140, 140)), [])
        self.assertEqual(
            self._narrow(Shape("via1", Rect(0, 0, 100, 100), "a")),
            [],
        )


class FacingGapTest(unittest.TestCase):
    def test_a_facing_gap_and_its_strip(self) -> None:
        found = facing_gap(Rect(0, 0, 10, 10), Rect(13, 5, 20, 20), 5)
        assert found is not None
        self.assertEqual(
            (found.gap, found.strip, found.across), (3, Rect(10, 5, 13, 10), 5)
        )
        self.assertIsNone(facing_gap(Rect(0, 0, 10, 10), Rect(13, 5, 20, 20), 3))

    def test_the_extent_across_past_64_bits_is_pythons_int(self) -> None:
        tall = (-(2**63), 2**63 - 1)
        found = facing_gap(
            Rect(0, tall[0], 1, tall[1]), Rect(3, tall[0], 4, tall[1]), 10
        )
        assert found is not None
        self.assertEqual((found.gap, found.across), (2, 2**64 - 1))


class UnspacedTest(unittest.TestCase):
    """On GF180MCU's m2, whose least space is 0.28 um and Ledare's relaxed
    space 0.31 um, and SKY130's m1, at its least 0.14 um alone."""

    def setUp(self) -> None:
        self.gf = Tech(pdk_lib.load("gf180mcuD"))

    def _unspaced(
        self, shape: Shape, other: Shape, least: bool = False, tech: Tech | None = None
    ) -> list[str]:
        return [
            p.message
            for p in unspaced(
                [shape],
                [shape, other],
                tech or self.gf,
                (lambda a, b, layer: True) if least else None,
            )
        ]

    def test_two_nets_keep_the_drawn_space(self) -> None:
        # 0.30 um apart: the least lets them stand, the relaxed space not,
        # but where a statement lets the two stand at the least; 0.31 um
        # apart, the relaxed space, holds; one net's metal asks nothing.
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        near = Shape("m2", Rect(0, 580, 1000, 860), "b")
        self.assertEqual(
            self._unspaced(a, near),
            [
                "a's m2 (0, 0)-(1, 0.28) um and b's m2 (0, 0.58)-(1, 0.86) um "
                "stand 0.300 um apart, under the 0.31 um at which the layout "
                "draws two nets' metal apart there"
            ],
        )
        self.assertEqual(self._unspaced(a, near, least=True), [])
        self.assertEqual(
            self._unspaced(a, Shape("m2", Rect(0, 590, 1000, 870), "b")), []
        )
        self.assertEqual(
            self._unspaced(a, Shape("m2", Rect(0, 300, 1000, 580), "a")), []
        )

    def test_a_space_is_measured_corner_to_corner(self) -> None:
        # Corners 0.20 um apart both ways, 0.283 um: under the relaxed
        # space; 0.25 um both ways, 0.354 um: past it.
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        for gap, found in ((200, True), (250, False)):
            with self.subTest(gap=gap):
                corner = Shape(
                    "m2", Rect(1000 + gap, 280 + gap, 2000 + gap, 560 + gap), "b"
                )
                self.assertEqual(bool(self._unspaced(a, corner)), found)

    def test_wide_metal_keeps_its_space(self) -> None:
        # A shape 10.005 um wide both ways keeps m2's wide space, 0.30 um,
        # which the relaxed space covers, and on m1, whose relaxed space is
        # 0.255 um, asks more.
        wide = Shape("m1", Rect(0, 0, 10005, 10005), "a")
        near = Shape("m1", Rect(0, 10005 + 290, 1000, 10005 + 570), "b")
        self.assertEqual(len(self._unspaced(wide, near, least=True)), 1)
        far = Shape("m1", Rect(0, 10005 + 300, 1000, 10005 + 580), "b")
        self.assertEqual(self._unspaced(wide, far, least=True), [])

    def test_touching_is_a_short_not_a_space(self) -> None:
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        self.assertEqual(
            self._unspaced(a, Shape("m2", Rect(1000, 0, 2000, 280), "b")), []
        )

    def test_without_a_relaxed_space_the_least(self) -> None:
        sky = Tech(pdk_lib.load("sky130A"))
        a = _m1("a", 0, 0, 1000, 140)
        self.assertEqual(self._unspaced(a, _m1("b", 0, 280, 1000, 420), tech=sky), [])
        self.assertEqual(
            len(self._unspaced(a, _m1("b", 0, 275, 1000, 415), tech=sky)), 1
        )

    def test_li_is_a_routing_conductor(self) -> None:
        # sky130A's li, where its matched devices' first vias' metal stands:
        # two nets' 0.10 um apart, under li's 0.17 um space.
        sky = Tech(pdk_lib.load("sky130A"))
        a = Shape("li", Rect(0, 0, 1000, 170), "a")
        near = Shape("li", Rect(0, 270, 1000, 440), "b")
        self.assertEqual(len(self._unspaced(a, near, tech=sky)), 1)
        far = Shape("li", Rect(0, 340, 1000, 510), "b")
        self.assertEqual(self._unspaced(a, far, tech=sky), [])


if __name__ == "__main__":
    unittest.main()
