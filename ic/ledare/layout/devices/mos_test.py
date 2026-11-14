"""Tests of what mos.py gives and keeps of the rows that the Rust draws
(mos.rs, `_row`): the caller's own dummy groups, through sign-off's
drawing again of a planned row (rows/redrawing.py's `row`), which reads
them as the placement does. The drawing itself, and which neighbours
share their diffusion, are tested in Rust (devices_tests.rs)."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows import redrawing
from ic.ledare.layout.rows.native import MosRow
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


def _row(tech: Tech, groups: list[mos.Group], dummies: int = 0) -> mos.Row:
    """The row of `groups`, left to right, with `dummies` at each end, as
    sign-off draws a planned row again (`redrawing.row`)."""
    return redrawing.row(tech, MosRow(None, groups, False, dummies=dummies), (), (0, 0))


class DummiesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tech = Tech(pdk_lib.load("sky130A"))
        self.group = mos.Group("m", _mosfet(), 2)

    def test_a_dummy_group_given_is_reported_with_its_own_mosfet(self) -> None:
        """A caller's dummy group, whose MOSFET may differ from one that
        the row makes (its multiplier here), is among the row's dummies, as
        it is, beside those that `dummies` draws, in the row's order."""
        own = mos.Group("", _mosfet(d="s", g="vss", multiplier=3), 1, dummy=True)
        row = _row(self.tech, [self.group, own], dummies=1)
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
            _row(self.tech, [own, self.group], dummies=1)
        self.assertEqual(raised.exception.args, (0,))

    def test_a_dummy_as_the_row_makes_one_is_reported(self) -> None:
        lead = mos.Group("", _dummy(), 1, dummy=True)
        row = _row(self.tech, [lead, self.group])
        self.assertEqual(row.dummies, [lead.mosfet])


if __name__ == "__main__":
    unittest.main()
