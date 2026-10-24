"""The rows engine's completion of a partial plan, on the preamplifier's
rows (ic/blocks/preamp) with the tail row's turning stated, as
ic/ledare/docs/layout.md's "Completing a partial plan" writes them. The
block draws these rows from a routing picture; the plans here are the
rows engine's, over its schematic, which the block doesn't draw."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.preamp.preamp import preamp
from ic.blocks.preamp.preamp_pb2 import PreampParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError, Transistors, row, tap
from ic.ledare.layout.rows.plan import stack
from ic.ledare.pdk import pdk as pdk_lib

_PARAMS = "_main/ic/blocks/preamp/parameters/gf180mcuD.textproto"


def _params() -> PreampParameters:
    files = runfiles.Create()
    located = files.Rlocation(_PARAMS) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{_PARAMS} is not in the runfiles")
    return parameters.parse(Path(located).read_text(), PreampParameters, _PARAMS)


class StatedTurningTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.block = preamp(_params(), self.pdk)

    def test_the_tail_row_turned_up_completes_and_draws(self) -> None:
        """The rows engine turns the tail row's sources and drains down;
        stated up, they face the channel above it, which the completed plan
        gives the tracks of `tail` and `vss`, and the plan draws and
        finishes."""
        own = (
            Layout(self.block, self.pdk)
            .plan(
                stack(
                    "core",
                    rows=(
                        tap("vdd"),
                        "M3 | M4",
                        "M1 M2 | M1 M2",
                        "M2 M1 | M2 M1",
                        "M5 M0 | M0 M5",
                        tap("vss"),
                    ),
                )
            )
            .placement
        )
        self.assertEqual(
            own.rows[4], Transistors(("M5", "M0"), ("M0", "M5"), sd="down")
        )
        layout = Layout(self.block, self.pdk)
        drawn = layout.rows(
            stack(
                "core",
                rows=(
                    tap("vdd"),
                    "M3 | M4",
                    "M1 M2 | M1 M2",
                    "M2 M1 | M2 M1",
                    row("M5 M0 | M0 M5", sd="up"),
                    tap("vss"),
                ),
            )
        )
        self.assertEqual(
            drawn.plan.placement.rows[4],
            Transistors(("M5", "M0"), ("M0", "M5"), sd="up"),
        )
        self.assertEqual(drawn.plan.placement.rows[:4], own.rows[:4])
        above = {s.net for band in drawn.plan.placement.channels[4].bands for s in band}
        self.assertLessEqual({"tail", "vss"}, above)
        layout.finish()

    def test_turning_the_completed_plans_row_decides_nothing_again(self) -> None:
        """`with_row` turns the row but leaves the channels' tracks as they
        were, so validation refuses the plan: `tail` and `vss` now have
        straps in the channel above the row, which doesn't list them."""
        layout = Layout(self.block, self.pdk)
        plan = layout.plan(
            stack(
                "core",
                rows=(
                    tap("vdd"),
                    "M3 | M4",
                    "M1 M2 | M1 M2",
                    "M2 M1 | M2 M1",
                    row("M5 M0 | M0 M5", name="tail"),
                    tap("vss"),
                ),
            )
        ).placement
        with self.assertRaises(LayoutError) as raised:
            layout.rows(plan.with_row(plan.row("tail"), sd="up"))
        self.assertIn(
            'channels[4] (below "M2 M1 | M2 M1"): tail has straps here but isn\'t '
            "listed",
            str(raised.exception),
        )


if __name__ == "__main__":
    unittest.main()
