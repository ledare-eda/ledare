"""Ledare's authored routing on the double tail's authored construction
(ic/blocks/double_tail/double_tail_authored_layout.py): the lowering draws
its graph the same whatever its objects are called.

The block's own tests of the construction are in
ic/blocks/double_tail/double_tail_authored_layout_test.py.
"""

import unittest

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_authored
from ic.blocks.double_tail.double_tail_layout import place_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare import built
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.renaming import fingerprints
from ic.ledare.pdk import pdk as pdks

# The double tail's parameters on each PDK, which BUILD passes.
_PARAMETER_FILES = built.parameter_files()


def params(name: str) -> DoubleTailParameters:
    return _PARAMETER_FILES.read(name, DoubleTailParameters)


class DoubleTailAuthoredTest(unittest.TestCase):
    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the construction's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py).
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            p = params(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(double_tail(p, pdk), pdk)
                return layout, place_double_tail(layout)

            with self.subTest(pdk=pdk_name):
                graph = draw_authored(
                    p, Layout(double_tail(p, pdk), pdk)
                ).routing.graph()
                first, renamed = fingerprints(placed, graph)
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
