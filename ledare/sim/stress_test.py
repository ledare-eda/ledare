# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests stress.py: BSIM4's stress form of a finger, the lines that write it
into a subcircuit, and the extracted module's fingers that it shifts."""

from __future__ import annotations

import math
import unittest

from ledare.circuit import external_spice
from ledare.pdk import testing as pdk_testing
from ledare.sim import stress

# SKY130's nfet_01v8 and pfet_01v8 (its cards and lod.spice), against a
# reference of 0.44 um.
_N = stress.Coefficients(
    kvth0=9.8e-9, ku0=-2.7e-8, wkvth0=2.0e-7, wku0=0.0, reference=4.4e-7
)
_P = stress.Coefficients(
    kvth0=3.29e-8, ku0=4.5e-8, wkvth0=2.0e-7, wku0=2.5e-7, reference=4.4e-7
)


class ShiftTest(unittest.TestCase):
    def test_a_finger_at_the_reference_is_as_it_was(self) -> None:
        for coefficients in (_N, _P):
            vth, mobility = stress.shift(coefficients, 1e-6, 2.8e-7, 4.4e-7, 4.4e-7)
            self.assertAlmostEqual(vth, 0.0, places=15)
            self.assertAlmostEqual(mobility, 1.0, places=15)

    def test_bsim4s_form(self) -> None:
        """A 1 um finger 0.28 um long, its active area 0.27 um on one side
        and 0.44 on the other: OD rises by 1/0.41 - 1/0.58 per um; the
        threshold by KVTH0 / 1.2 of it; the mobility by (1 + rho) /
        (1 + rho_ref)."""
        w, l = 1e-6, 2.8e-7
        od = 1 / (2.7e-7 + 1.4e-7) + 1 / (4.4e-7 + 1.4e-7)
        reference = 2 / (4.4e-7 + 1.4e-7)
        vth, mobility = stress.shift(_N, w, l, 2.7e-7, 4.4e-7)
        self.assertAlmostEqual(vth, 9.8e-9 / 1.2 * (od - reference), places=12)
        self.assertAlmostEqual(
            mobility, (1 - 2.7e-8 * od) / (1 - 2.7e-8 * reference), places=12
        )
        self.assertGreater(vth, 0.0)
        self.assertLess(mobility, 1.0)
        vth, mobility = stress.shift(_P, w, l, 2.7e-7, 4.4e-7)
        self.assertAlmostEqual(
            mobility,
            (1 + 4.5e-8 / 1.25 * od) / (1 + 4.5e-8 / 1.25 * reference),
            places=12,
        )
        self.assertGreater(mobility, 1.0)

    def test_scale_scales_the_coefficients(self) -> None:
        whole = stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7)
        half = stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, scale=0.5)
        self.assertAlmostEqual(half[0], whole[0] / 2, places=15)
        self.assertEqual(
            stress.shift(_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, scale=0.0), (0.0, 1.0)
        )


class LinesTest(unittest.TestCase):
    def test_the_lines_assign_the_shift_and_the_factor(self) -> None:
        """The .param lines assign `THRESHOLD` and `MOBILITY` of the
        estimate's coefficients, in the netlists' unit, read by Python as
        ngspice reads them (`&&`, `==` and `?:` taken as Python's), and
        each other name that they assign begins with `PARAMETER`."""
        for unit, (w, l, sa, sb) in (
            (1.0, (1e-6, 2.8e-7, 2.7e-7, 4.4e-7)),
            (1e-6, (1.0, 0.28, 0.27, 0.44)),
        ):
            for coefficients in (_N, _P):
                for scale, nf in ((1.0, 1), (0.5, 1), (0.0, 1), (1.0, 2)):
                    with self.subTest(unit=unit, scale=scale, nf=nf):
                        values = _evaluated(
                            stress.lines(coefficients, unit),
                            {"w": w, "l": l, "sa": sa, "sb": sb, "nf": nf}
                            | {stress.PARAMETER: scale},
                        )
                        vth, mobility = stress.shift(
                            coefficients,
                            w * unit,
                            l * unit,
                            sa * unit,
                            sb * unit,
                            scale if nf == 1 else 0.0,
                        )
                        self.assertTrue(
                            math.isclose(values[stress.THRESHOLD], vth, rel_tol=1e-12)
                            or abs(vth) < 1e-15
                        )
                        self.assertTrue(
                            math.isclose(
                                values[stress.MOBILITY], mobility, rel_tol=1e-12
                            )
                        )
                        self.assertTrue(
                            all(name.startswith(stress.PARAMETER) for name in values)
                        )

    def test_no_shift_without_sa_or_sb(self) -> None:
        for sa, sb in ((0.0, 4.4e-7), (4.4e-7, 0.0)):
            values = _evaluated(
                stress.lines(_N, 1.0),
                {"w": 1e-6, "l": 2.8e-7, "sa": sa, "sb": sb, "nf": 1}
                | {stress.PARAMETER: 1.0},
            )
            self.assertEqual(values[stress.THRESHOLD], 0.0)
            self.assertEqual(values[stress.MOBILITY], 1.0)


def _evaluated(lines: list[str], given: dict[str, float]) -> dict[str, float]:
    """The values that `lines`, .param lines of ngspice's expressions,
    assign, by name, with the subcircuit's parameters `given`."""
    names = dict(given)
    found: dict[str, float] = {}
    for line in lines:
        name, _, value = line.removeprefix(".param ").partition("=")
        expression = value.strip("'")
        condition, _, rest = expression.partition("?")
        if rest:
            chosen, _, other = rest.partition(":")
            expression = f"({chosen}) if ({condition}) else ({other})"
        expression = expression.replace("&&", " and ")
        found[name] = names[name] = float(eval(expression, {}, names))
    return found


def _parsed(text: str) -> external_spice.Spice:
    """`text`, a module's on gf180mcuD, as the grammar parses it."""
    pdk = pdk_testing.load("gf180mcuD")
    return external_spice.parse("c", text, external_spice.vocabulary(pdk.descriptor))


class FingersTest(unittest.TestCase):
    def test_the_fingers_that_it_shifts_are_counted(self) -> None:
        """`fingers` counts a finger of a cell of the estimate's with SA and
        SB above 0, not one without them or of another cell; the grammar
        gives no card several fingers (`nf`)."""
        spice = _parsed(
            ".subckt c d g s b\n"
            "X0 d g s b nfet_03v3 w=1u l=0.28u sa=1u sb=1u\n"
            "X1 d g s b pfet_03v3 w=1u l=0.28u sa=1u sb=0.5u\n"
            "X2 d g s b nfet_03v3 w=1u l=0.28u sa=0 sb=0\n"
            "X3 d g s b nfet_06v0 w=1u l=1u sa=1u sb=1u\n"
            "R0 d g 1\n"
            ".ends\n"
        )
        self.assertEqual(stress.fingers(spice, {"nfet_03v3", "pfet_03v3"}), 2)
        self.assertEqual(stress.fingers(spice, set()), 0)

    def test_only_the_netlister_writes_the_scale(self) -> None:
        """The scale's name, and those of the subcircuits' parameters that
        `lines` assigns, begin with what the grammar refuses on a card."""
        self.assertTrue(stress.PARAMETER.startswith(external_spice.NETLISTER))
        for line in stress.lines(_N, 1.0):
            name = line.removeprefix(".param ").partition("=")[0]
            self.assertTrue(name.startswith(external_spice.NETLISTER), name)

    def test_a_finger_without_sa_and_sb_is_an_error(self) -> None:
        with self.assertRaisesRegex(ValueError, "X0 has no 'sa'"):
            stress.fingers(
                _parsed(
                    ".subckt c d g s b\nX0 d g s b nfet_03v3 w=1u l=0.28u\n.ends\n"
                ),
                {"nfet_03v3"},
            )


if __name__ == "__main__":
    unittest.main()
