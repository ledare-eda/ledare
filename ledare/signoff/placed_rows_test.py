"""Tests of `placed_rows`: row records read from `finish_placed --records` on a
nested-ring gf180mcuD diagram (outer `vdd` ring around inner `vss` ring) and
width-derived tap `contact_rows`, plus `of_block` on `inverter.stk`."""

from __future__ import annotations

import unittest

from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground, inp, out, supply
from ledare.signoff import placed_rows


class PlacedRowsTest(unittest.TestCase):
    def test_nested_rings_on_gf180mcuD(self) -> None:
        """An outer `vdd` ring around an inner `vss` ring on gf180mcuD sets
        `around` on the outer tap row's declaration: `placed_rows.rows` reads
        both guard rings, width-derived tap `contact_rows` and transistor rows
        from `finish_placed --records`."""
        pdk = pdk_lib.load("gf180mcuD")
        core = pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1",
            core.nmos(w=1000, l=core.min_length_nm),
            d="vdd",
            g="g",
            s="vss",
            b="vss",
        )
        block = netlist.build("nested_rings", [inp("g"), supply("vdd"), ground("vss")])
        placed = placed_rows.rows(
            block,
            "nested_rings.stk",
            pdk,
            placed_rows.frame_of(
                'outer_top := rail("vdd")',
                'inner_top := rail("vss")',
                'nmos := row("M1", sd = "down")',
                'inner_bottom := rail("vss", ring = inner_top)',
                'outer_bottom := rail("vdd", ring = outer_top)',
            ),
        )
        self.assertEqual(len(placed.guard_rings), 2)
        inner = next(r for r in placed.guard_rings if not r.around)
        outer = next(r for r in placed.guard_rings if r.around)
        self.assertEqual(
            (inner.net, inner.well, inner.devices), ("vss", False, ("M1",))
        )
        self.assertEqual(
            (outer.net, outer.well, outer.devices, outer.around),
            ("vdd", True, ("M1",), inner.name),
        )
        self.assertEqual(len(placed.tap_rows), 4)
        by_tap = {t.tap: t for t in placed.tap_rows}
        # On gf180mcuD, the outer ring's `around` widens its tap to the 2 um
        # `second_ring` width, so `row_records` derives > 1 contact row from
        # the width, while the inner ring keeps 1 contact row.
        self.assertGreater(by_tap[outer.top].contact_rows, 1)
        self.assertEqual(by_tap[inner.top].contact_rows, 1)
        self.assertTrue(all(t.rail_height > 0 for t in placed.tap_rows))
        self.assertEqual(len(placed.transistor_rows), 1)
        self.assertEqual([g.device for g in placed.transistor_rows[0].groups], ["M1"])

    def test_of_block_draws_inverter(self) -> None:
        """`of_block` draws `testdata/inverter.stk` through the Rust chain and
        returns the finished frozen cell."""
        pdk = pdk_lib.load("gf180mcuD")
        core = pdk.device_class("core")
        netlist = Netlist()
        w, l = 1000, core.min_length_nm
        netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
        netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
        block = netlist.build(
            "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
        )
        cell = placed_rows.of_block(block, "inverter.stk", pdk)
        self.assertEqual(cell.name, block.module.name)
        self.assertEqual(len(cell.transistor_rows), 2)
        self.assertEqual(len(cell.tap_rows), 2)
        self.assertEqual({p.net for p in cell.pins}, {"a", "y", "vdd", "vss"})


if __name__ == "__main__":
    unittest.main()
