# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the bindings of `check`, `narrow` and `unspaced`, which three
soundness tests read live drawings through (drawers_test.py,
check_test.py and framework_tests/proof_soundness_test.py): the values
that they take and refuse, and how they ask `least`. What the checks find
is the crate `connectivity`'s own tests' (finish/connectivity_tests.rs),
which F-1a ported this file's other cases to."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from typing import Any, cast

from ledare.layout.cell import Pin, Shape
from ledare.layout.connectivity import check, narrow, unspaced
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing


def _m1(net: str, x0: int, y0: int, x1: int, y1: int) -> Shape:
    return Shape("m1", Rect(x0, y0, x1, y1), net)


class ExactTypesTest(unittest.TestCase):
    """`check`, `narrow` and `unspaced` take `Shape`s and `Pin`s of exact
    fields, each refused otherwise with a TypeError that names its type,
    and names that are valid Unicode text."""

    def test_check_refuses_each_value_of_another_type(self) -> None:
        tech = Tech(pdk_testing.load("sky130A"))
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
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: check([_m1("n\ud800", 0, 0, 500, 100)], tech),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))

    def test_narrow_and_unspaced_take_shapes_and_refuse_as_the_python_did(
        self,
    ) -> None:
        """`narrow` and `unspaced` take a list or a tuple of `Shape`s,
        `metal` read first, and refuse as the Python did, in its words,
        past the 64 bits of a `Rect`."""
        sky = Tech(pdk_testing.load("sky130A"))
        wire = _m1("a", 0, 0, 500, 300)
        pin = Pin("a", "m1", Rect(0, 0, 100, 100))
        sliver = _m1("a", -(2**63), 0, -(2**63) + 100, 800)
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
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
                OverflowError,
                "-9223372036854775848: an edge past the 64 bits that a Rect holds",
                lambda: narrow([sliver], [sliver], sky),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertEqual(str(raised.exception), words)

    def test_least_is_asked_as_the_python_asked_it(self) -> None:
        """`least` by its truth and its call, of each pair that doesn't
        touch on a layer with a relaxed space, before its distance is
        measured; an error of it is raised as it is. It is given equal
        strs, not the shapes' own."""
        gf = Tech(pdk_testing.load("gf180mcuD"))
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
        gf = Tech(pdk_testing.load("gf180mcuD"))
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        again = Shape("m2", Rect(0, 0, 1000, 280), "a")
        near = Shape("m2", Rect(0, 580, 1000, 860), "b")
        self.assertEqual(len(unspaced([a, a], [a, near], gf)), 1)
        self.assertEqual(len(unspaced([a, again], [a, near], gf)), 2)


class ProblemsTest(unittest.TestCase):
    """Each kept binding gives what its crate finds, in its words, so that a
    binding that took its arguments and found nothing fails here; what the
    crate finds is its own tests'."""

    def test_check_finds_a_short(self) -> None:
        # The old CheckTest.test_short (connectivity_tests.rs's `a_short`).
        tech = Tech(pdk_testing.load("sky130A"))
        found = check([_m1("a", 0, 0, 100, 100), _m1("b", 100, 20, 200, 80)], tech)
        self.assertEqual(
            [(p.kind, p.message) for p in found],
            [
                (
                    "short",
                    "a and b are shorted: m1 (0, 0)-(0.1, 0.1) um (a) touches "
                    "m1 (0.1, 0.02)-(0.2, 0.08) um (b)",
                )
            ],
        )

    def test_narrow_finds_a_sliver(self) -> None:
        # The old NarrowTest.test_a_sliver_of_its_net_is_narrow's strip alone
        # (connectivity_tests.rs's `a_sliver_of_its_net_is_narrow`).
        tech = Tech(pdk_testing.load("sky130A"))
        stub = _m1("a", 300, 0, 400, 800)
        self.assertEqual(
            [(p.kind, p.message) for p in narrow([stub], [stub], tech)],
            [
                (
                    "narrow",
                    "a has m1 (0.3, 0)-(0.4, 0.8) um 0.1 um wide, under m1's least "
                    "width, 0.14 um, and the metal of its net holds it in no band as "
                    "wide along x, which DRC finds",
                )
            ],
        )

    def test_unspaced_finds_two_nets_too_near(self) -> None:
        # The old UnspacedTest.test_two_nets_keep_the_drawn_space
        # (connectivity_tests.rs's `two_nets_keep_the_drawn_space`).
        gf = Tech(pdk_testing.load("gf180mcuD"))
        a = Shape("m2", Rect(0, 0, 1000, 280), "a")
        near = Shape("m2", Rect(0, 580, 1000, 860), "b")
        self.assertEqual(
            [(p.kind, p.message) for p in unspaced([a], [a, near], gf)],
            [
                (
                    "unspaced",
                    "a's m2 (0, 0)-(1, 0.28) um and b's m2 (0, 0.58)-(1, 0.86) um "
                    "stand 0.300 um apart, under the 0.31 um at which the layout "
                    "draws two nets' metal apart there",
                )
            ],
        )


if __name__ == "__main__":
    unittest.main()
