# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of `placed_rows`: row records read from `finish_placed --records` on a
nested-ring gf180mcuD diagram (outer `vdd` ring around inner `vss` ring) and
width-derived tap `contact_rows`, plus `of_block`, `layout` and `reference` on
`inverter.stk`."""

from __future__ import annotations

import unittest
from unittest.mock import patch

from ledare import units, units_pb2
from ledare.layout.errors import LayoutError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Netlist, ground, inp, out, supply
from ledare.signoff import placed_rows


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {2 * width}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
    """


holder = schematic_script(
    "holder",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("inverter"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
    """,
    parameters=units_pb2.Length,
    children={"inverter": inverter},
    module=__name__,
)


class PlacedRowsTest(unittest.TestCase):
    def test_nested_rings_on_gf180mcuD(self) -> None:
        """An outer `vdd` ring around an inner `vss` ring on gf180mcuD sets
        `around` on the outer tap row's declaration: `placed_rows.rows` reads
        both guard rings, width-derived tap `contact_rows` and transistor rows
        from `finish_placed --records`."""
        pdk = pdk_testing.load("gf180mcuD")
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
                'outer_top := rail(net("vdd"))',
                'inner_top := rail(net("vss"))',
                'nmos := row("M1", sd = "down")',
                'inner_bottom := rail(net("vss"), ring = inner_top)',
                'outer_bottom := rail(net("vdd"), ring = outer_top)',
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
        pdk = pdk_testing.load("gf180mcuD")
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

    def test_layout_caching_and_reference(self) -> None:
        """`layout` caches drawn cells by parameters and `Pdk` object identity
        (drawing once per key), and `reference` formats the build-style stick
        diagram reference."""
        pdk = pdk_testing.load("gf180mcuD")
        inv_layout = placed_rows.layout(inverter, "inverter.stk")
        with patch.object(
            placed_rows, "of_block", wraps=placed_rows.of_block
        ) as of_block:
            first = inv_layout(units.um(2), pdk)
            second = inv_layout(units.um(2), pdk)
            drawn = inv_layout.draw(units.um(2), pdk)
            self.assertIs(first, second)
            self.assertIs(drawn.cell, first)
            self.assertEqual(of_block.call_count, 1)
            self.assertEqual(drawn.cell.name, drawn.schematic.module.name)
            self.assertEqual({p.net for p in drawn.cell.pins}, {"a", "y", "vdd", "vss"})

            # A distinct `Pdk` instance with the same descriptor is a key of
            # its own (`decisions/layout_library.md`).
            copied_pdk = pdk_lib.Pdk(pdk.descriptor)
            other = inv_layout(units.um(2), copied_pdk)
            self.assertIsNot(other, first)
            self.assertEqual(of_block.call_count, 2)

        ref = placed_rows.reference("mod:inv", "inverter.stk")
        self.assertTrue(ref.startswith("stick:generator=mod:inv;"))
        self.assertIn(
            "diagram=" + own_path("ledare/signoff/testdata/inverter.stk") + ";", ref
        )
        self.assertIn("subcell_depth=1", ref)

    def test_of_block_and_layout_with_child(self) -> None:
        """`of_block` and `layout` pass `--cells` to `place_rows` and
        `--child-cells` to `draw`, placing a child cell in a parent diagram
        (`inverter_holder.stk`)."""
        pdk = pdk_testing.load("gf180mcuD")
        inv_layout = placed_rows.layout(inverter, "inverter.stk")
        child = inv_layout(units.um(2), pdk)
        parent = holder(units.um(2), pdk)

        cell = placed_rows.of_block(
            parent, "inverter_holder.stk", pdk, children=[child]
        )
        self.assertEqual(cell.name, parent.module.name)
        self.assertEqual([i.name for i in cell.instances], ["X1"])
        self.assertEqual(cell.instances[0].cell.name, child.name)
        self.assertEqual({p.net for p in cell.pins}, {"a", "y", "vdd", "vss"})

        holder_layout = placed_rows.layout(holder, "inverter_holder.stk")
        with patch.object(
            placed_rows, "of_block", wraps=placed_rows.of_block
        ) as of_block:
            first = holder_layout(units.um(2), pdk, children=[child])
            second = holder_layout(units.um(2), pdk, children=[child])
            self.assertIs(first, second)
            self.assertEqual(of_block.call_count, 1)

    def test_subcell_diagram_refused(self) -> None:
        """Diagrams declaring `def` subcells are explicitly refused by
        `stick_declarations` since `placed_rows` does not draw subcells."""
        pdk = pdk_testing.load("gf180mcuD")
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
        block = netlist.build("with_subcell", [inp("g"), supply("vdd"), ground("vss")])
        diagram = (
            "def sub():\n"
            "    return layout(\n"
            "        frames = [\n"
            "            frame(\n"
            "                columns = [left_end(n), right_end(n)],\n"
            '                rows = [n := row("M1", sd = "down")],\n'
            "            ),\n"
            "        ],\n"
            "    )\n\n"
            "layout(\n"
            "    frames = [\n"
            "        frame(\n"
            "            columns = [left_end(s), right_end(s)],\n"
            "            rows = [s := cell(sub())],\n"
            "        ),\n"
            "    ],\n"
            ")\n"
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"the subcell `sub`: subcells aren't drawn yet, so a block's build "
            r"stops at a diagram that has one; `stick_check` reads and checks it",
        ):
            placed_rows.rows(block, "nested_def.stk", pdk, diagram)


if __name__ == "__main__":
    unittest.main()
