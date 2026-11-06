"""Tests the junctions that a block states forward-biased as its layout
draws them (latchup.py): the marker over the runs of diffusion that hold a
stated device's fingers, a mirrored row's run whole, and no other; and the
guard ring that a stated device's row must stand in, which `finish`
refuses without, on Ledare's own fixtures."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import latchup
from ic.ledare.layout.layout import Layout, LayoutError, ring, row, tap
from ic.ledare.layout.routing.pictures import draw, expand
from ic.ledare.layout.routing.pictures.ring_cases import CASES, nmos
from ic.ledare.layout.rows import testing
from ic.ledare.layout.rows.native import place
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist


def _devices(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """A mirrored pair, M1 and M2, of one finger each, sharing their source
    on vss at the axis, and M3 of two fingers, all NMOS 1 um wide."""
    core = pdk.device_class("core")
    netlist = Netlist()
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("M1", one, d="a", g="g1", s="vss", b="vss")
    netlist.add("M2", one, d="b", g="g2", s="vss", b="vss")
    netlist.add(
        "M3",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="c",
        g="g3",
        s="vss",
        b="vss",
    )
    return testing.devices(netlist)


class MarksTest(unittest.TestCase):
    def test_a_stated_device_s_run_is_marked_whole(self) -> None:
        """M1 stated: the mirrored row's run, which M2 shares at the axis,
        is marked at zero overlap, M3's row not."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = _devices(tech.pdk)
                placed = place(
                    tech,
                    (
                        *ring(
                            tap("vss", name="top"),
                            row("M1 | M2", name="pair", sd="up"),
                            tap("vss", name="middle"),
                            name="guard",
                        ),
                        row("M3", name="other", sd="down"),
                        tap("vss", name="bottom"),
                    ),
                    devices,
                )
                found = latchup.marks(placed.shapes, devices, {"M1"}, "latchup_mk")
                pair = next(r for r in placed.rows if r.declaration.name == "pair")
                other = next(r for r in placed.rows if r.declaration.name == "other")
                runs = sorted(
                    s.rect
                    for s in placed.shapes
                    if s.layer == "diff" and s.rect.overlaps(pair.active)
                )
                self.assertEqual(sorted(m.rect for m in found), runs)
                self.assertEqual({m.layer for m in found}, {"latchup_mk"})
                self.assertFalse(any(m.rect.overlaps(other.active) for m in found))
                self.assertEqual(
                    latchup.marks(placed.shapes, devices, set(), "latchup_mk"), []
                )
                self.assertEqual(latchup.unringed(placed, {"M1", "M2"}), [])
                (problem,) = latchup.unringed(placed, {"M3"})
                self.assertIn("M3 is stated forward-biased", problem)
                self.assertIn("'other' stands in no guard ring", problem)


class FinishTest(unittest.TestCase):
    def test_finish_refuses_a_stated_device_without_a_ring(self) -> None:
        """The ring case's NMOS, its drain stated forward-biased, drawn from
        its picture with its tap rows unjoined: `finish` refuses it. On
        gf180mcuD, where the picture draws the rows without their ring too
        (on sky130A its columns need the ring's width)."""
        case = CASES["nmos_marked"]
        for name in ("gf180mcuD",):
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                layout = Layout(nmos(pdk, stated=True), pdk)
                native = layout.place_rows(
                    tap("vss", name="ringtop"),
                    row("M1", name="row", sd="down"),
                    tap("vss", name="bottom"),
                )
                draw(layout, expand(case.routing(), native, name="unringed"), native)
                with self.assertRaises(LayoutError) as raised:
                    layout.finish()
                self.assertIn("'row' stands in no guard ring", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
