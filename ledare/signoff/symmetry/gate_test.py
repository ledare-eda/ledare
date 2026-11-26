"""The symmetry check's gate's comparison of Python's lines with Rust's
(gate.py): an exact figure the same bits, NaNs among them; a solved one
within its tolerance, never a NaN of one alone; and each solved
comparison's margin counted, whatever its unit's scale."""

from __future__ import annotations

import math
import struct
import unittest

from ledare.signoff.symmetry import gate

V = "56"  # "V", as gate.rs writes a unit, hex
FF = "6646"  # "fF"


def bits(value: float) -> str:
    return struct.pack(">d", value).hex()


def nan(payload: int) -> str:
    return f"{0x7FF8000000000000 | payload:016x}"


def member(unit: str, value: str, other: str, limit: str) -> str:
    """A member comparison's line, its figures' bits given."""
    return f"MC 6e 4d31 4d32 {unit} ~{value} ~{other} ~{limit}"


def pair(unit: str, value: str, mirror: str, limit: str) -> str:
    """A pairs' comparison's line, its figures' bits given."""
    return f"C 71 6d {unit} {value} {mirror} {limit}"


class GroupsTest(unittest.TestCase):
    def differs(self, expected: str, got: str) -> bool:
        return gate.groups_alike([expected], [got], gate.Tally()) != ""

    def test_an_exact_figure_is_the_same_bits(self) -> None:
        # A rule's figures, of the calibration: NaNs of other bits differ.
        rule = "R 71 - 0 ~{} ~3ff0000000000000 ~3ff0000000000000 - false"
        self.assertTrue(self.differs(rule.format(nan(1)), rule.format(nan(2))))
        self.assertFalse(self.differs(rule.format(nan(1)), rule.format(nan(1))))
        # A coupling's values, and every limit.
        one, next_one = bits(1.0), bits(math.nextafter(1.0, 2.0))
        self.assertTrue(
            self.differs(member(FF, one, one, one), member(FF, next_one, one, one))
        )
        self.assertTrue(
            self.differs(member(V, one, one, one), member(V, one, one, next_one))
        )
        self.assertTrue(
            self.differs(member(V, one, one, nan(1)), member(V, one, one, nan(2)))
        )

    def test_a_solved_figure_is_within_its_tolerance(self) -> None:
        limit = bits(1e-3)
        python = member(V, bits(1e-3), bits(2e-3), limit)
        near = member(V, bits(1e-3 * (1 + 1e-9)), bits(2e-3), limit)
        far = member(V, bits(1.1e-3), bits(2e-3), limit)
        self.assertFalse(self.differs(python, near))
        self.assertTrue(self.differs(python, far))
        # A finite value turned NaN, and back, differ; NaNs of both are alike.
        self.assertTrue(self.differs(python, member(V, nan(1), bits(2e-3), limit)))
        self.assertTrue(self.differs(member(V, nan(1), bits(2e-3), limit), python))
        self.assertFalse(
            self.differs(
                member(V, nan(1), bits(2e-3), limit),
                member(V, nan(2), bits(2e-3), limit),
            )
        )

    def test_each_solved_comparison_s_margin_counts(self) -> None:
        # Both drops 0, so their unit's scale and tolerance are 0: still a
        # solved comparison, whose margin is the whole limit.
        tally = gate.Tally()
        gate.group_margins("b", [member(V, bits(0.0), bits(0.0), bits(1e-4))], tally)
        self.assertEqual(tally.groups.solved, 1.0)
        self.assertEqual(tally.groups.near, [])
        # A coupling's is exact, and isn't.
        tally = gate.Tally()
        gate.group_margins("b", [member(FF, bits(1.0), bits(1.2), bits(0.4))], tally)
        self.assertTrue(math.isinf(tally.groups.solved))
        self.assertAlmostEqual(tally.groups.least, 0.5)


class PairsTest(unittest.TestCase):
    def differs(self, expected: str, got: str) -> bool:
        return gate.alike([expected], [got], gate.Tally()) != ""

    def test_a_resistance_is_within_its_tolerance_and_a_capacitance_exact(
        self,
    ) -> None:
        one = bits(1.0)
        python = pair("ohm", one, one, bits(1.02))
        self.assertFalse(
            self.differs(python, pair("ohm", bits(1.0 + 1e-9), one, bits(1.02)))
        )
        self.assertTrue(self.differs(python, pair("ohm", nan(1), one, bits(1.02))))
        self.assertTrue(self.differs(python, pair("ohm", bits(1.1), one, bits(1.02))))
        self.assertFalse(
            self.differs(
                pair("ohm", nan(1), one, bits(1.02)),
                pair("ohm", nan(2), one, bits(1.02)),
            )
        )
        capacitance = pair("fF", one, one, bits(0.02))
        self.assertTrue(
            self.differs(
                capacitance,
                pair("fF", bits(math.nextafter(1.0, 2.0)), one, bits(0.02)),
            )
        )

    def test_a_resistance_s_margin_counts_as_solved(self) -> None:
        tally = gate.Tally()
        gate.margins("b", [pair("ohm", bits(1.0), bits(1.5), bits(1.0))], tally)
        self.assertEqual(tally.pairs.solved, 0.5)
        tally = gate.Tally()
        gate.margins("b", [pair("fF", bits(1.0), bits(1.5), bits(1.0))], tally)
        self.assertTrue(math.isinf(tally.pairs.solved))


if __name__ == "__main__":
    unittest.main()
