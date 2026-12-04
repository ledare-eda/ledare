# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests passive_shapes.py: what makes a top plate a plate, on gf180mcuD's
layout rules, as the matching test and the electromigration check both
read them. What makes a resistor body a strip is the crate
`passive_shapes`' tests' (devices/passive_shapes_tests.rs)."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from typing import Any, cast

from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect
from ledare.layout.passive_shapes import Plate, plates
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing

RULES = pdk_testing.load("gf180mcuD").descriptor.layout

# A body 1 um wide and 5 um long, upright, without a net.
BODY = Shape("resistor", Rect(0, 0, 1000, 5000))


class PlatesTest(unittest.TestCase):
    def test_a_top_plate_over_its_bottom_plate(self) -> None:
        """A top plate over bottom plates of one net is a plate; over two
        nets', or none, it isn't."""
        shapes = [
            Shape("capm", Rect(0, 0, 5000, 5000), "a"),
            Shape("m4", Rect(-600, -600, 2500, 5600), "b"),
            Shape("m4", Rect(2500, -600, 5600, 5600), "b"),
        ]
        self.assertEqual(plates(shapes, RULES), ([Plate(0, (1, 2))], []))
        shapes[2] = Shape("m4", Rect(2500, -600, 5600, 5600), "c")
        self.assertEqual(
            plates(shapes, RULES),
            ([], [(0, "over b and c m4 of a net, its bottom plate, not one")]),
        )


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class BoundaryTest(unittest.TestCase):
    def test_they_take_exactly_the_types_that_they_state(self) -> None:
        """A list or a tuple of Shapes and a LayoutRules, as protobuf's
        serializer writes it, each refused otherwise with the error that
        names it, never read another way, nor printed, as its `__repr__`
        could raise in the TypeError's place; names are valid Unicode
        text."""
        shapes = [BODY, Shape("poly", Rect(0, -1000, 1000, 0), "b")]
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = []
        for call in (plates,):
            refused += [
                (
                    TypeError,
                    "shapes must be a list or a tuple of Shapes, not generator",
                    lambda call=call: call(cast(Any, (s for s in shapes)), RULES),
                ),
                (
                    TypeError,
                    "shapes must be a list or a tuple of Shapes, not Unprintable",
                    lambda call=call: call(cast(Any, Unprintable()), RULES),
                ),
                (
                    TypeError,
                    "shapes must be Shapes, not Pin",
                    lambda call=call: call(
                        cast(Any, [Pin("a", "m1", Rect(0, 0, 1, 1))]), RULES
                    ),
                ),
                (
                    TypeError,
                    "shapes must be Shapes, not Unprintable",
                    lambda call=call: call(cast(Any, [Unprintable()]), RULES),
                ),
                (
                    TypeError,
                    "rules must be a LayoutRules, not Pdk",
                    lambda call=call: call(
                        shapes, cast(Any, pdk_testing.load("gf180mcuD").descriptor)
                    ),
                ),
                (
                    ValueError,
                    "rules's bytes don't decode and encode back to themselves",
                    lambda call=call: call(
                        shapes,
                        pdk_pb2.LayoutRules.FromString(bytes.fromhex("a0068100")),
                    ),
                ),
                (
                    ValueError,
                    "rules's bytes don't decode and encode back to themselves",
                    lambda call=call: call(
                        shapes, pdk_pb2.LayoutRules.FromString(bytes.fromhex("0801"))
                    ),
                ),
                (
                    UnicodeEncodeError,
                    "surrogates not allowed",
                    lambda call=call: call(
                        [Shape("poly", Rect(0, 0, 1, 1), "x\ud800")], RULES
                    ),
                ),
            ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        # A tuple is taken as a list is, and what it gives is the module's
        # own values. `strips`, whose refusals here were its binding's, goes
        # with that binding (F-2); its answer here is the crate
        # `passive_shapes`' `a_head_on_the_lower_end_alone_makes_no_strip`.
        self.assertEqual(plates(tuple(shapes), RULES), plates(shapes, RULES))
        self.assertIs(type(plates([], RULES)[0]), list)


if __name__ == "__main__":
    unittest.main()
