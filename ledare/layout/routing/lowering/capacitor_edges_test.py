"""The mock half of capacitor_edges_test's tests: `finish` leaves its
projection of MIM plates undone where the descriptor restricts no layer
under them, a test of `Layout`'s own work, which goes with `Layout`. The
rest of the tests, of `finish`'s and the lowering's checks of edges under
MIM plates, are held in Rust (draw/lowering_cases/capacitor_edges_tests.rs),
this one's refusal among them, in its whole words."""

from __future__ import annotations

import unittest
from unittest import mock

from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick.cases import case_drawing
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, inout


def _block(process: pdks.Pdk, multiplier: int = 1) -> Netlist:
    """A 10 um MIM capacitor C from top to bottom, `multiplier` of it, and
    a resistor R from wire to bottom, which no case draws."""
    netlist = Netlist()
    netlist.add(
        "C",
        process.capacitor_class("mim").capacitor(
            w=10000, l=10000, multiplier=multiplier
        ),
        a="top",
        b="bottom",
    )
    netlist.add(
        "R",
        process.resistor_class("poly_high").resistor(l=1000),
        a="wire",
        b="bottom",
        body="bottom",
    )
    return netlist


def _placed(
    pdk: str = "sky130A", multiplier: int = 1, turned: int = 0
) -> tuple[Layout, int, int]:
    """The capacitor, `multiplier` of it, placed as a row of its own, its
    bottom plate reaching past its top plates on the right, turned
    `turned`, its terminals pinned; and its first top plate's lower left
    corner, from which each case's shapes stand as they stood from the
    origin where `Layout`'s own `capacitor`, since deleted, drew it."""
    process = pdks.load(pdk)
    block = _block(process, multiplier).build(
        "capacitor_edges", [inout(n) for n in ("top", "bottom", "wire")]
    )
    layout = Layout(block, process)
    row = case_drawing.capacitors("cap", "C", contacts="right")
    if turned:
        row.capacitors.turned.add(instance="C", degrees=turned)
    native = layout.place_declarations(case_drawing.declarations(row))
    for name, pin in native.pins.items():
        if name.startswith("cap.C."):
            layout.cell.pin(pin.net, pin.layer, pin.rect)
    plate = next(
        s.rect
        for s in layout._drawn_shapes()
        if s.layer == next(c.plate for c in layout.tech.rules.capacitors)
    )
    return layout, plate.x0, plate.y0


class CapacitorEdgesTest(unittest.TestCase):
    def test_finish_skips_projection_work_without_restricted_layers(self) -> None:
        # The lowering's projection work, its proof's, is the crate
        # `proofs`', in the lowering's program.
        layout, _, _ = _placed("gf180mcuD")
        with mock.patch(
            "ledare.layout.layout._plate_problems",
            side_effect=AssertionError("unused"),
        ):
            with self.assertRaises(LayoutError):
                layout.finish()  # The fixture's resistor is not drawn.


if __name__ == "__main__":
    unittest.main()
