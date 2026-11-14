"""Tests of what mos.py's wrapper gives and keeps of the rows that the Rust
draws (mos.rs): the caller's own dummy groups, and the marks that the
diffusion's sharing reads first. The drawing itself is tested through the
rows' tests and devices_tests.rs."""

from __future__ import annotations

import types
import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.devices import mos
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


def _mosfet(**fields: int | str) -> circuit_pb2.Mosfet:
    mosfet = circuit_pb2.Mosfet(
        d="d",
        g="g",
        s="s",
        b="vss",
        cell="nfet",
        device_class="core",
        polarity=circuit_pb2.NMOS,
        finger_width_nm=1000,
        length_nm=500,
        fingers=2,
        multiplier=1,
    )
    for name, value in fields.items():
        setattr(mosfet, name, value)
    return mosfet


def _dummy() -> circuit_pb2.Mosfet:
    """The MOSFET of a dummy finger beside a group of `_mosfet`'s on "s",
    as the row makes one (mos.rs's `dummy`): its source and drain on "s",
    its gate on the bulk, one finger and a multiplier of one."""
    return _mosfet(d="s", g="vss", fingers=1)


class _Unmeasured(mos.Group):
    """A group whose width can't be read."""

    @property
    def width(self) -> int:
        raise AttributeError("no width")


class DummiesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load("sky130A"))
        self.group = mos.Group("m", _mosfet(), 2)

    def test_a_dummy_group_given_is_reported_with_its_own_mosfet(self) -> None:
        """A caller's dummy group, whose MOSFET may differ from one that
        the row makes (its multiplier here), is among the row's dummies, as
        it is, beside those that `dummies` draws, in the row's order."""
        own = mos.Group("", _mosfet(d="s", g="vss", multiplier=3), 1, dummy=True)
        row = mos.mos_row(self.tech, [self.group, own], dummies=1)
        self.assertEqual(row.dummies, [_dummy(), own.mosfet, _dummy()])
        self.assertIs(row.dummies[1], own.mosfet)
        self.assertEqual(row.fingers, {"m": 2})

    def test_an_end_s_dummies_without_a_neighbour_are_python_s_key_error(
        self,
    ) -> None:
        """Dummies at the left end whose only neighbour is dummies too share
        no region with a device, which Python's dict of the ends refused by
        the end's index."""
        own = mos.Group("", _mosfet(d="s", g="vss"), 1, dummy=True)
        with self.assertRaises(KeyError) as raised:
            mos.mos_row(self.tech, [own, self.group], dummies=1)
        self.assertEqual(raised.exception.args, (0,))

    def test_a_dummy_as_the_row_makes_one_is_reported(self) -> None:
        lead = mos.Group("", _dummy(), 1, dummy=True)
        row = mos.mos_row(self.tech, [lead, self.group])
        self.assertEqual(row.dummies, [lead.mosfet])


class SharesTest(unittest.TestCase):
    def test_a_break_reads_neither_group(self) -> None:
        """A break shares nothing, whatever the groups are, as it is read
        first: even groups with no regions, or no group at all."""
        nothing = types.SimpleNamespace()
        self.assertFalse(mos.shares(nothing, nothing, mos.BREAK))  # ty: ignore[invalid-argument-type]
        empty = mos.Group("m", _mosfet(), -1)
        self.assertFalse(mos.shares(empty, empty, mos.BREAK))
        with self.assertRaisesRegex(IndexError, "list index out of range"):
            mos.shares(empty, empty)

    def test_widths_are_read_only_where_the_ends_face_one_net(self) -> None:
        """A width is read only where the mark asks it, no `SHARE`, and the
        facing ends are on one net."""
        a = _Unmeasured("a", _mosfet(), 1)
        self.assertTrue(mos.shares(a, a.flip(), mos.SHARE))
        self.assertFalse(mos.shares(a, a))
        with self.assertRaisesRegex(AttributeError, "no width"):
            mos.shares(a, a.flip())

    def test_facing_ends_share_by_their_widths_unless_marked(self) -> None:
        a = mos.Group("a", _mosfet(), 1)
        flipped = a.flip()
        wide = mos.Group("b", _mosfet(finger_width_nm=2000), 1, flipped=True)
        self.assertTrue(mos.shares(a, flipped))
        self.assertFalse(mos.shares(a, a))
        self.assertFalse(mos.shares(a, wide))
        self.assertTrue(mos.shares(a, wide, mos.SHARE))


if __name__ == "__main__":
    unittest.main()
