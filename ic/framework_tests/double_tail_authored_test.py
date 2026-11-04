"""Ledare's authored routing on the double tail's authored construction
(ic/blocks/double_tail/double_tail_authored_layout.py): the lowering draws
its graph the same whatever its objects are called.

The block's own tests of the construction are in
ic/blocks/double_tail/double_tail_authored_layout_test.py.
"""

import unittest

from ic.blocks.double_tail import double_tail_parameters
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_layout import draw_authored, place_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.renaming import fingerprints
from ic.ledare.pdk import pdk as pdks


def params(name: str, dummy_switches: bool) -> DoubleTailParameters:
    """The parameter file's, which state the dummy switches, or without
    them."""
    p = double_tail_parameters.parameters(name)
    if not dummy_switches:
        p.ClearField("dummy_switches")
    return p


class DoubleTailAuthoredTest(unittest.TestCase):
    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the construction's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py), with
        # the dummy switches' routes and without them.
        for pdk_name in double_tail_parameters.PROCESSES:
            pdk = pdks.load(pdk_name)
            for dummy_switches in (True, False):
                p = params(pdk_name, dummy_switches)

                def placed(
                    p: DoubleTailParameters = p, dummy_switches: bool = dummy_switches
                ) -> tuple[Layout, NativeRows]:
                    layout = Layout(double_tail(p, pdk), pdk)
                    return layout, place_double_tail(layout, dummy_switches)

                with self.subTest(pdk=pdk_name, dummy_switches=dummy_switches):
                    graph = draw_authored(
                        p, Layout(double_tail(p, pdk), pdk)
                    ).routing.graph()
                    first, renamed = fingerprints(placed, graph)
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
