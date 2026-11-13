"""The layout's core in Rust, ic.ledare.layout._core (core_extension.rs),
imported as a layout's program would import it: values cross it both ways,
and its errors are the caller's. tech_test.py and figures_test.py test what
it computes, through tech.py and figures.py."""

import unittest

from ic.ledare.layout import _core
from ic.ledare.pdk import pdk_pb2


class RuleError(ValueError):
    pass


def _descriptor() -> bytes:
    pdk = pdk_pb2.Pdk(name="toy", grid_nm=5)
    pdk.layout.layers.add(name="m1", min_width_nm=100)
    return pdk.SerializeToString()


class CoreExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_core.__file__.endswith("ic/ledare/layout/_core.so"))

    def test_lengths_cross_both_ways(self) -> None:
        tech = _core.Tech(_descriptor(), RuleError)
        # Both ends of 64 bits, rounded as Python's integers round.
        low, high = -(2**63) + 4, 2**63 - 1
        self.assertEqual(tech.snap_up(low), -(-low // 5) * 5)
        self.assertEqual(tech.snap_down(high), high // 5 * 5)
        self.assertEqual(tech.width("m1"), 100)

    def test_a_length_past_64_bits_is_refused(self) -> None:
        tech = _core.Tech(_descriptor(), RuleError)
        with self.assertRaises(OverflowError):
            tech.snap_up(2**63)
        # Nor reached in its arithmetic, which Python's integers would hold.
        with self.assertRaisesRegex(OverflowError, "a length past 64 bits"):
            tech.snap_up(-(2**63))

    def test_its_errors_are_the_callers(self) -> None:
        with self.assertRaisesRegex(RuleError, "toy has no layer 'm2'"):
            _core.Tech(_descriptor(), RuleError).width("m2")
        with self.assertRaisesRegex(RuleError, "bare's descriptor has no layout"):
            _core.Tech(pdk_pb2.Pdk(name="bare").SerializeToString(), RuleError)

    def test_bytes_that_arent_a_descriptor_are_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "the descriptor doesn't decode"):
            _core.Tech(b"\xff", RuleError)


if __name__ == "__main__":
    unittest.main()
