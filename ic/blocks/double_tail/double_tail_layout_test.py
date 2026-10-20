"""Tests the double tail's input pair drawn as its parameters choose: a
cross-coupled quad whose inputs and drains cross the axis above the rows,
between the quad's rows or below them, as README.md's "The quad, crossing
next to it" compares them. Each draws and finishes, which checks from the
drawn cell that each pair crosses where its plan says."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail_layout import double_tail_layout
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare import parameters
from ic.ledare.layout.layout import Crossing, DrawnRows, Stack
from ic.ledare.pdk import pdk as pdk_lib

_PDKS = ("gf180mcuD", "sky130A")


def _params(pdk: str, extra: str = "") -> DoubleTailParams:
    path = f"_main/ic/blocks/double_tail/params/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    params = parameters.parse(Path(located).read_text(), DoubleTailParams, path)
    # Over the file's, as a sweep's variant is: the file states the input
    # pair, which `extra` may choose again.
    text_format.Merge(extra, params)
    return params


def _plan(pdk: str, extra: str) -> Stack:
    """The plan that the layout drew, with `extra` parameters."""
    layout = double_tail_layout.draw(_params(pdk, extra), pdk_lib.load(pdk))
    drawn = layout._rows
    assert isinstance(drawn, DrawnRows)
    return drawn.plan.placement


def _quad(crossings: str) -> str:
    return f"input_pair: CROSS_COUPLED_QUAD quad_crossings: {crossings}"


class QuadTest(unittest.TestCase):
    maxDiff = None

    def test_the_quads_pairs_cross_where_the_parameters_say(self) -> None:
        """Above the rows, as the rows engine crosses every pair, in the
        order of their names; or in the channel between the quad's rows,
        after six rows, or below them, after seven, the drains' crossing
        below the inputs', as their places stand. The outputs cross above
        the rows."""
        cases = {"ABOVE_ROWS": 0, "BETWEEN_QUAD_ROWS": 6, "BELOW_QUAD": 7}
        for pdk in _PDKS:
            for crossings, channel in cases.items():
                with self.subTest(pdk, crossings=crossings):
                    plan = _plan(pdk, _quad(crossings))
                    self.assertEqual(
                        [(c.rising, c.falling, c.channel) for c in plan.crossings],
                        [
                            ("fn", "fp", channel),
                            ("inn", "inp", channel),
                            ("outn", "outp", 0),
                        ],
                    )

    def test_a_plain_pair_is_drawn_as_without_the_parameters(self) -> None:
        """PLAIN, and the crossings' place, which a plain pair has none
        to cross, draw what the parameter files draw."""
        for pdk in _PDKS:
            with self.subTest(pdk):
                plain = _plan(pdk, "")
                self.assertEqual(
                    _plan(pdk, "input_pair: PLAIN quad_crossings: BELOW_QUAD"), plain
                )
                self.assertEqual(
                    plain.crossings,
                    (Crossing("outn", "outp", style="four_tracks", pins="one"),),
                )


if __name__ == "__main__":
    unittest.main()
