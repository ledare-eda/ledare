"""Tests the lowering's records of the objects that the routing keeps its
shapes from (`rows.Object`): each holds frozen values of its own, whatever
its caller gives it and does with what it gave afterwards."""

from __future__ import annotations

import unittest
from types import MappingProxyType
from typing import cast

from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering.rows import Object


class ObjectTest(unittest.TestCase):
    def test_an_object_holds_none_of_what_its_caller_gave_it(self) -> None:
        # A list of layers, as a caller that disregards the type may give,
        # and a dict of spaces, both the caller's, changed after the record
        # is made: the record keeps what they were.
        layers = ["m1", "m3"]
        spaces = {"m3": 1200}
        o = Object(
            Rect(0, 0, 4000, 2000),
            cast("tuple[str, ...]", layers),
            spaces,
            "cc",
            "bound",
        )
        layers.append("m4")
        spaces["m3"] = 0
        spaces["m4"] = 300
        self.assertEqual(o.layers, ("m1", "m3"))
        self.assertIsInstance(o.layers, tuple)
        self.assertEqual(dict(o.spaces), {"m3": 1200})
        self.assertIsInstance(o.spaces, MappingProxyType)
        self.assertEqual(
            (o.rect, o.row, o.role, o.net), (Rect(0, 0, 4000, 2000), "cc", "bound", "")
        )

    def test_an_object_without_layers_or_spaces_has_none(self) -> None:
        # Of no row: no row, role or net; every layer, as no layers say.
        o = Object(Rect(0, 0, 1, 1))
        self.assertEqual(
            (o.layers, dict(o.spaces), o.row, o.role, o.net), ((), {}, "", None, "")
        )


if __name__ == "__main__":
    unittest.main()
