"""The buffer's stages join at its middle node, where the first's output
pin overlaps the second's input pin at their top edges, over the range of
second stages that decisions/blocks.md ("Inverter") states: from the
narrowest that the inverter draws up to 4.95 times the first's widths on
gf180mcuD and 5.1 times on sky130A, where the second stage has a well tap
between its rows, as inverter_x3 has there, and not at 5.05 and 5.2 times,
where the second's gates stand above the first's top. On gf180mcuD the
upper end holds by the 20 nm that the inverter's PMOS stands further below
its tap (ic/blocks/inverter/inverter_layout.py). On sky130A the stages
join at 5.15 times too, at 15 um, but the rows' reach rule refuses that
second stage at 6 um, though the cell drawn at 15 um measures 5.97 um; and
a second stage at the first's own widths with the well tap is the first's
module with another layout, which one cell's hierarchy can't hold.

And on sky130A the buffer and its second stage, inverter_x3, draw every
diffusion within 6 um of its taps, as do the range's ends there, each the
same cell as at 15 um.
"""

from __future__ import annotations

import unittest

from ic.blocks.buffer import buffer_parameters, inverter_x3_parameters
from ic.blocks.buffer.buffer_layout import buffer_layout
from ic.blocks.buffer.buffer_pb2 import BufferParameters
from ic.blocks.inverter.inverter_layout import inverter_layout
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.signoff import tap_distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2

# The narrowest second stage that the inverter draws, as a multiple of the
# first's widths (sky130A's least NMOS width; on gf180mcuD, the narrowest
# whose picture fits), and the widest whose input pin meets the first's
# output pin, on sky130A also at 6 um.
_RANGE = {"gf180mcuD": (0.6, 4.95), "sky130A": (0.5, 5.1)}

# The narrowest second stage whose input pin doesn't meet the first's
# output pin, on the grid of 0.05 that the range is stated on: on sky130A
# the next but one beyond it, as the pins meet at 5.15 times too.
_BEYOND = {"gf180mcuD": 5.05, "sky130A": 5.2}


def _params(pdk: str, k: float) -> BufferParameters:
    """The buffer's parameters, with the second stage k times as wide as
    the first, on a 10 nm grid, and otherwise its own: with a well tap
    between its rows on sky130A."""
    p = buffer_parameters.parameters(pdk)
    p.second.wn.um = round(p.first.wn.um * k, 2)
    p.second.wp.um = round(p.first.wp.um * k, 2)
    return p


def _at_6_um() -> pdk_lib.Pdk:
    """sky130A with a copy of its descriptor at 6 um."""
    six = pdk_pb2.Pdk()
    six.CopyFrom(pdk_lib.load("sky130A").descriptor)
    for rule in six.signoff.tap_distance.limits.rules:
        for step in rule.steps:
            step.distance_nm = 6000
    return pdk_lib.Pdk(six)


class JoinTest(unittest.TestCase):
    def test_the_stages_join_over_the_stated_range(self) -> None:
        # Drawing finishes the cell, which checks that the middle node
        # joins both stages.
        for pdk, ends in _RANGE.items():
            for k in ends:
                with self.subTest(pdk=pdk, k=k):
                    buffer_layout(_params(pdk, k), pdk_lib.load(pdk))

    def test_not_beyond_it(self) -> None:
        for pdk, k in _BEYOND.items():
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(
                    LayoutError, "the pins of mid don't overlap vertically"
                ),
            ):
                buffer_layout(_params(pdk, k), pdk_lib.load(pdk))

    def test_one_step_beyond_on_sky130A_joins_but_its_rows_refuse_6_um(self) -> None:
        # At 5.15 times the pins still join, at 15 um. At 6 um the rows'
        # reach rule (decisions/rows.md, "As a lowering spreads the rows,
        # ..."), which is conservative, refuses the second stage's PMOS
        # between its taps, though the cell drawn at 15 um measures within
        # 6 um: so the range stops at 5.1.
        pdk = pdk_lib.load("sky130A")
        at_six = _at_6_um()
        p = _params("sky130A", 5.15)
        drawn = buffer_layout.draw(p, pdk)
        (worst,) = tap_distance.findings(
            drawn.cell, drawn.schematic.package, Tech(at_six)
        )
        self.assertEqual(worst.item, "X2:MP")
        self.assertLessEqual(worst.value, 6)
        with self.assertRaisesRegex(LayoutError, "contradictory geometry constraints"):
            inverter_layout.draw(p.second, at_six)

    def test_not_at_the_first_stages_widths_with_a_well_tap(self) -> None:
        # Cells are named after their schematic's module, and the well tap
        # doesn't change the circuit: a second stage at the first's widths
        # with one is the first's module drawn otherwise.
        with self.assertRaisesRegex(LayoutError, "two different cells are named"):
            buffer_layout(_params("sky130A", 1.0), pdk_lib.load("sky130A"))


class TapDistanceTest(unittest.TestCase):
    def test_sky130A_draws_every_diffusion_within_6_um_of_its_taps(self) -> None:
        # sky130A holds its blocks to 6 um, SkyWater's tap distance where the
        # chip doesn't mark them low tap density (proposals/signoff.md,
        # decision 4), which its descriptor gives from step 5c of that
        # proposal, and the sign-off test then holds the cell to; until
        # then it gives Magic's 15 um. So this draws the stages and the
        # buffer with a copy of the descriptor at 6 um, as the rows and the
        # lowering will hold them then, each the same cell as at 15 um, so
        # that 5c moves nothing, and measures each as the sign-off check
        # will: every diffusion within 6 um. inverter_x3's PMOS is so only
        # with the well tap between its rows that it sets on sky130A. The
        # buffer places its stages' cells from their generator's cache,
        # which keys them by the PDK's name, so drawn at 6 um it places the
        # cells drawn at 15 um: its own drawing is compared, and the stages
        # are drawn themselves.
        pdk = pdk_lib.load("sky130A")
        at_six = _at_6_um()
        buffers = {"buffer": buffer_parameters.parameters("sky130A")}
        for k in _RANGE["sky130A"]:
            buffers[f"buffer with its second stage {k} times the first"] = _params(
                "sky130A", k
            )
        x3 = inverter_x3_parameters.parameters("sky130A")
        self.assertEqual(buffers["buffer"].second, x3)
        stages = {"inverter_x3": x3, "first stage": buffers["buffer"].first}
        for k in _RANGE["sky130A"]:
            stages[f"second stage {k} times the first"] = _params("sky130A", k).second
        for name, stage in stages.items():
            with self.subTest(name):
                drawn = inverter_layout.draw(stage, at_six)
                self.assertEqual(
                    drawn.cell.fingerprint(),
                    inverter_layout.draw(stage, pdk).cell.fingerprint(),
                )
                self._assert_within(drawn, at_six)
        for name, p in buffers.items():
            with self.subTest(name):
                drawn = buffer_layout.draw(p, at_six)
                self.assertEqual(
                    drawn.cell.fingerprint(),
                    buffer_layout.draw(p, pdk).cell.fingerprint(),
                )
                self._assert_within(drawn, at_six)

    def _assert_within(self, drawn: Layout, at_six: pdk_lib.Pdk) -> None:
        """`drawn`'s diffusions are within 6 um of their taps."""
        found = tap_distance.findings(drawn.cell, drawn.schematic.package, Tech(at_six))
        self.assertTrue(found)
        for finding in found:
            with self.subTest(item=finding.item):
                self.assertEqual(finding.limit, 6)
                self.assertLessEqual(
                    finding.value,
                    6,
                    f"{finding.item}'s diffusion is {finding.value:.3f} um from "
                    f"its taps at ({finding.x_um:g}, {finding.y_um:g}) um",
                )


if __name__ == "__main__":
    unittest.main()
