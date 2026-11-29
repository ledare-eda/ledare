# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layout's core in Rust, ledare.layout._core (core_extension.rs),
imported as a layout's program would import it: values cross it both ways,
and its errors are the caller's. tech_test.py and figures_test.py test what
it computes, through tech.py and figures.py."""

import types
import unittest
from collections.abc import Iterator
from dataclasses import dataclass

from ledare.layout import _core
from ledare.pdk import pdk_pb2


class RuleError(ValueError):
    pass


class RowError(ValueError):
    pass


def _descriptor() -> bytes:
    pdk = pdk_pb2.Pdk(name="toy", grid_nm=5)
    pdk.layout.layers.add(name="m1", min_width_nm=100)
    return pdk.SerializeToString()


@dataclass(frozen=True)
class Box:
    """A rectangle as geometry's `Rect` holds one, by its attributes."""

    x0: int
    y0: int
    x1: int
    y1: int


@dataclass(frozen=True)
class Piece:
    """A shape as cell's `Shape` holds one, by its attributes."""

    layer: str
    rect: Box
    net: str = ""


class CoreExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_core.__file__.endswith("ledare/layout/_core.so"))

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

    def test_a_drawing_reads_a_rect_by_its_attributes(self) -> None:
        tech = _core.Tech(_descriptor(), RuleError)
        # A 10 nm square grown to m1's least width, a whole grid step a side.
        square = types.SimpleNamespace(x0=0, y0=0, x1=10, y1=10)
        self.assertEqual(
            _core.at_least(tech, "m1", square, True, False), (-45, -45, 55, 55)
        )

    def test_a_drawing_s_errors_are_the_callers(self) -> None:
        tech = _core.Tech(_descriptor(), RuleError)
        with self.assertRaisesRegex(RowError, "tap vss: 0 rows of contacts"):
            _core.tap_row(tech, set(), RowError, "ptap", "vss", 0, 1000, 0, 0, False, 0)
        with self.assertRaisesRegex(RuleError, "toy has no cut layer 'via1'"):
            _core.cut_count(tech, "via1", 1000)
        # Python's own, as Python raised it: no "m1" among the conductors,
        # which the first via stands on.
        head = types.SimpleNamespace(
            layer="m1", rect=types.SimpleNamespace(x0=0, y0=0, x1=10, y1=10), net="n"
        )
        drawing = types.SimpleNamespace(
            shapes=[],
            terminals=[
                types.SimpleNamespace(device="R1", name="a", shape=head, matched=False)
            ],
            turnable=False,
            clearance=0,
        )
        with self.assertRaisesRegex(ValueError, r"x not in tuple"):
            _core.with_matched_heads(tech, drawing, True)

    def test_bytes_that_arent_a_descriptor_are_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "the descriptor doesn't decode"):
            _core.Tech(b"\xff", RuleError)

    def test_rectangles_cross_by_their_attributes(self) -> None:
        a, b = Box(0, 0, 60, 100), Box(50, 0, 100, 100)
        self.assertTrue(_core.covered(Box(0, 0, 100, 100), [a, b]))
        self.assertEqual(_core.regions([a, Box(200, 0, 210, 10), b]), [[0, 2], [1]])
        # The area of lengths of 64 bits, past 64 bits itself.
        self.assertEqual(_core.union_area([Box(0, 0, 2**62, 2**62)]), 2**124)
        with self.assertRaises(OverflowError):
            _core.covered(Box(0, 0, 2**63, 1), [])
        with self.assertRaises(AttributeError):
            _core.regions([(0, 0, 1, 1)])

    def test_a_rect_writes_its_message_with_the_extension_alone(self) -> None:
        # `Rect.proto` imports cell.proto's module by its name, which the
        # extension's own library carries: this test depends on no other.
        message = _core.Rect(-1, 2, 3, 4).proto()
        self.assertEqual(type(message).__name__, "Rect")
        self.assertEqual(
            (message.x0, message.y0, message.x1, message.y1), (-1, 2, 3, 4)
        )
        self.assertEqual(_core.Rect.of(message), _core.Rect(-1, 2, 3, 4))

    def test_covered_reads_no_further_than_its_answer(self) -> None:
        def read(*boxes: Box) -> Iterator[Box]:
            yield from boxes
            raise RuntimeError("read past the answer")

        self.assertTrue(_core.covered(Box(0, 0, 10, 10), read(Box(0, 0, 10, 10))))
        with self.assertRaisesRegex(RuntimeError, "read past the answer"):
            _core.covered(Box(0, 0, 10, 10), read(Box(0, 0, 5, 10)))

    def test_joined_reads_nothing_where_the_rectangles_touch(self) -> None:
        a, b = Box(0, 0, 10, 10), Box(10, 0, 20, 10)
        self.assertTrue(_core.joined(a, b, [object()]))

        class Unread(list[Box]):
            def __iter__(self) -> Iterator[Box]:
                raise RuntimeError("iterated")

        self.assertTrue(_core.joined(a, b, Unread()))
        with self.assertRaisesRegex(RuntimeError, "iterated"):
            _core.joined(a, Box(30, 0, 40, 10), Unread())
        with self.assertRaises(AttributeError):
            _core.joined(a, Box(30, 0, 40, 10), [object()])

    def test_the_spacing_reads_the_rules_and_raises_the_callers_error(self) -> None:
        tech = _core.Tech(_descriptor(), RuleError)
        self.assertEqual(_core.layer_space(tech, "m1", "m2"), 0)
        with self.assertRaisesRegex(RuleError, "toy has no layer 'm2'"):
            _core.layer_space(tech, "m2", "m2")
        shapes = [Piece("m1", Box(0, 0, 100, 100), "a")]
        self.assertEqual(_core.obstacles_of(tech, shapes, set()), ([0], []))
        self.assertEqual(_core.plate_obstacles(tech, shapes), [])
        with self.assertRaisesRegex(RuleError, "toy has no layer 'm2'"):
            _core.clearance(tech, shapes, [Piece("m2", Box(0, 0, 1, 1))], set())


if __name__ == "__main__":
    unittest.main()
