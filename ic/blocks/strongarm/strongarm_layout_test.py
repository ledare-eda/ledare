"""Tests the StrongARM's input pair drawn as its parameters choose: a
cross-coupled quad whose inputs and drains cross the axis above the rows,
between the quad's rows or below them, as README.md's "The quad, crossing
next to it" compares them; and the pair in a group whose columns are
clear, plain or a quad, as "Keeping columns off the pair" compares it.
Each draws and finishes, which checks from the drawn cell that each pair
crosses where its plan says, and that no other net's column crosses a
clear group's span, its rows and their diffusion's extent."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.strongarm.strongarm_layout import strongarm_layout
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare import parameters
from ic.ledare.layout.layout import Crossing, LayoutError, Stack, Transistors
from ic.ledare.pdk import pdk as pdk_lib


def _params(pdk: str, extra: str = "") -> StrongArmParams:
    path = f"_main/ic/blocks/strongarm/params/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    params = parameters.parse(Path(located).read_text(), StrongArmParams, path)
    # Over the file's, as a sweep's variant is: the file states the input
    # pair, which `extra` may choose again.
    text_format.Merge(extra, params)
    return params


def _plan(pdk: str, extra: str) -> Stack:
    """The plan that the layout drew, with `extra` parameters."""
    layout = strongarm_layout.draw(_params(pdk, extra), pdk_lib.load(pdk))
    (plan,) = layout.plans
    return plan.placement


def _quad(crossings: str) -> str:
    return f"input_pair: CROSS_COUPLED_QUAD quad_crossings: {crossings}"


class QuadTest(unittest.TestCase):
    maxDiff = None

    def test_the_quads_pairs_cross_where_the_parameters_say(self) -> None:
        """On sky130A, whose pair's eight multipliers split between the
        quad's four places: above the rows, as the rows engine crosses
        every pair, in the order of their names; or in the channel between
        the quad's rows, after five rows, or below them, above the tail,
        after six, the drains' crossing below the inputs', as their places
        stand. The outputs cross above the rows."""
        cases = {"ABOVE_ROWS": 0, "BETWEEN_QUAD_ROWS": 5, "BELOW_QUAD": 6}
        for crossings, channel in cases.items():
            with self.subTest(crossings):
                plan = _plan("sky130A", _quad(crossings))
                self.assertEqual(
                    [(c.rising, c.falling, c.channel) for c in plan.crossings],
                    [
                        ("M1.d", "M10.d", channel),
                        ("inn", "inp", channel),
                        ("outn", "outp", 0),
                    ],
                )

    def test_a_plain_pair_is_drawn_as_without_the_parameters(self) -> None:
        """PLAIN, and the crossings' place, which a plain pair has none
        to cross, draw what the parameter files draw."""
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk):
                plain = _plan(pdk, "")
                self.assertEqual(
                    _plan(pdk, "input_pair: PLAIN quad_crossings: BELOW_QUAD"), plain
                )
                self.assertEqual(
                    plain.crossings,
                    (
                        Crossing(
                            "outn",
                            "outp",
                            style="two_tracks" if pdk == "gf180mcuD" else "four_tracks",
                            pins="one",
                        ),
                    ),
                )

    def test_a_quad_needs_fingers_that_split_between_its_places(self) -> None:
        """gf180mcuD's pair has six multipliers, which four places can't
        share."""
        with self.assertRaisesRegex(
            LayoutError,
            "M1 has 6 fingers, which can't be split evenly between its 4 places "
            "in the rows",
        ):
            _plan("gf180mcuD", _quad("BELOW_QUAD"))


class ClearTest(unittest.TestCase):
    maxDiff = None

    def test_the_pair_is_kept_clear_where_the_parameters_say(self) -> None:
        """CLEAR puts the pair's rows in a group named pair, the plain
        pair's one row or the quad's two with their crossings between them,
        and draws the rows of the plan without it; ANY, and unset, draw
        what the parameter files draw, without a group."""
        for pdk, quads in (("gf180mcuD", ()), ("sky130A", ("BETWEEN_QUAD_ROWS",))):
            for pair in ("PLAIN", *(_quad(c) for c in quads)):
                extra = pair if pair != "PLAIN" else ""
                with self.subTest(pdk, pair=pair):
                    plain = _plan(pdk, extra)
                    clear = _plan(pdk, f"{extra} input_pair_columns: CLEAR")
                    group = clear.group("pair")
                    self.assertEqual(group.columns, "clear")
                    self.assertEqual(clear.cell_rows(), plain.rows)
                    held = [r for r in group.rows if isinstance(r, Transistors)]
                    self.assertEqual(
                        {n for r in held for n in r.left + (r.right or ())},
                        {"M1", "M2"},
                    )
                    self.assertEqual(
                        _plan(pdk, f"{extra} input_pair_columns: ANY"), plain
                    )


class CrossingTest(unittest.TestCase):
    def test_adopted_styles_and_unset_default_and_clear_groups(
        self,
    ) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_lib.load(name)
            plain = strongarm_layout(_params(name), pdk)
            chosen = "TWO_TRACKS" if name == "gf180mcuD" else "FOUR_TRACKS"
            self.assertEqual(
                strongarm_layout(
                    _params(name, f"outputs_crossing: {chosen}"), pdk
                ).fingerprint(),
                plain.fingerprint(),
            )
            unset = _params(name)
            unset.ClearField("outputs_crossing")
            self.assertEqual(
                strongarm_layout(unset, pdk).fingerprint(),
                strongarm_layout(
                    _params(name, "outputs_crossing: FOUR_TRACKS"), pdk
                ).fingerprint(),
            )
            for pins in ("ONE", "BOTH"):
                for clear in ("ANY", "CLEAR"):
                    with self.subTest(name, pins=pins, clear=clear):
                        drawn = strongarm_layout.draw(
                            _params(
                                name,
                                f"outputs_crossing: TWO_TRACKS outputs_pins: {pins} input_pair_columns: {clear}",
                            ),
                            pdk,
                        )
                        (plan,) = drawn.plans
                        self.assertEqual(
                            plan.placement.crossings[0].style, "two_tracks"
                        )


if __name__ == "__main__":
    unittest.main()
