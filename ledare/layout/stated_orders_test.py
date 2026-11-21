"""A layout's statement of an order (`order`), as `Layout.state` and
`finish` hold it: one that the lowering held finishes; one that names an
object that no lowering's graph held, as a misspelled name, or that the
layout states after the lowering that held its objects, is refused at
finish, as the statements of cuts' names and sides are; and one that means
nothing is refused when made. On segment_cases.py's three vias, as
routing/lowering/sides_test holds a side's statement; as the pictures'
expansion_test held them on its latch (stick_blocks.md, 7e5)."""

from __future__ import annotations

import re
import unittest

from ledare.layout.layout import Layout, LayoutError, Ordered, order
from ledare.layout.routing import segment_cases
from ledare.layout.routing.lowered import apply_lowering
from ledare.pdk import pdk as pdks

# The pads' vias, vq beyond vp to the left, which the graph joins on m2.
_HELD = order("vq", "vp", "left of")


def _lowered(*stated: Ordered, after: bool = False) -> Layout:
    """The three vias lowered on sky130A, with ``stated`` stated before
    the lowering, or after it where ``after``."""
    prepared, graph = segment_cases.three_vias(pdks.load("sky130A"))
    layout = prepared.layout
    if not after:
        layout.state(*stated)
    apply_lowering(layout, graph, prepared.pins, prepared.objects)
    if after:
        layout.state(*stated)
    return layout


class StatedOrdersTest(unittest.TestCase):
    def test_a_stated_order_that_no_lowering_held_is_refused_at_finish(
        self,
    ) -> None:
        _lowered(_HELD).finish()
        for case, (stated, after) in {
            "misspelled": (order("vq", "vpp", "left of"), False),
            "after its lowering": (_HELD, True),
        }.items():
            with self.subTest(case=case):
                layout = _lowered(stated, after=after)
                with self.assertRaisesRegex(
                    LayoutError,
                    re.escape(str(stated)) + ": no routing lowering of the layout "
                    "held both objects that it names",
                ):
                    layout.finish()

    def test_an_order_that_means_nothing_is_refused(self) -> None:
        for args, message in (
            (("vq", "vp", "beside"), "relate the two by"),
            (("vq", "vq", "below"), "names vq twice"),
            (("", "vp", "below"), "name two objects"),
        ):
            with (
                self.subTest(args=args),
                self.assertRaisesRegex(LayoutError, message),
            ):
                order(*args)


if __name__ == "__main__":
    unittest.main()
