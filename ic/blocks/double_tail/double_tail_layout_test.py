"""The double tail's pictures, its layout (double_tail_layout.py), are kept
formatted and draw a pin of each port on both PDKs. The authored
construction's tests are double_tail_authored_layout_test.py's, and the
tests of Ledare that use these pictures are in ic/framework_tests.
"""

import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_layout import (
    FEEDBACK,
    INPUT,
    LATCH,
    draw_double_tail,
)
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> DoubleTailParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/double_tail/parameters/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), DoubleTailParameters)


class DoubleTailLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text, horizontal in ((LATCH, "m2"), (INPUT, "m2"), (FEEDBACK, "m4")):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text, horizontal=horizontal).formatted(), source)

    def test_draws_a_pin_of_each_port(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                draw_double_tail(params(pdk_name), layout)
                self.assertEqual(
                    {p.net for p in layout.finish().pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )


if __name__ == "__main__":
    unittest.main()
