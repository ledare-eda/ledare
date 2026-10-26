"""The double tail's authored construction (double_tail_authored_layout.py)
places the rows that its pictures route, at the gaps that its own routing
needs, and draws mirror images but for its crossing. Its DRC, LVS and
parasitic-symmetry check are :double_tail_authored_check_test_<pdk>; that it
draws the same whatever its objects are called is ic/framework_tests's."""

import unittest

from ic.blocks.double_tail import double_tail_parameters
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_authored
from ic.blocks.double_tail.double_tail_layout import draw_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.inspection import Frame, difference, inspect
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> DoubleTailParameters:
    return double_tail_parameters.parameters(name)


class DoubleTailAuthoredLayoutTest(unittest.TestCase):
    def test_places_the_rows_that_the_pictures_route(self) -> None:
        # Both layouts place their rows with place_double_tail, whose gaps
        # are auto, so that each lowering widens them to the room that its
        # own routing needs: the pictures' rows placed at the authored
        # construction's gaps are its rows. Neither draws anything on m2
        # and above but its routing.
        for pdk_name in double_tail_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                picture = Layout(double_tail(p, pdk), pdk)
                draw_double_tail(p, picture)
                authored = Layout(double_tail(p, pdk), pdk)
                native = draw_authored(p, authored).native
                assert picture.native_rows is not None
                rows = picture.native_rows.rows
                gaps = [
                    upper.envelope.y0 - lower.envelope.y1
                    for upper, lower in zip(native.rows, native.rows[1:])
                ]
                again = Layout(double_tail(p, pdk), pdk).place_rows(
                    *(row.declaration for row in rows), gaps=gaps
                )
                self.assertEqual(native.shapes, again.shapes)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "m4") for s in native.shapes)
                )
                cell = authored.finish()
                self.assertFalse(authored.plans)
                self.assertEqual(
                    tuple(cell.shapes[: len(native.shapes)]), native.shapes
                )
                self.assertEqual(
                    {pin.net for pin in cell.pins}, set(authored.schematic.pins)
                )
                self.assertEqual(cell.dummies, list(native.dummies))

    def test_mirrors_its_routes(self) -> None:
        # Each route pair is its mirror image but for the outputs' crossing,
        # whose m4 tracks are cross_p and cross_n; each output has as much
        # metal on each layer as the other.
        for pdk_name in double_tail_parameters.PROCESSES:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                p = params(pdk_name)
                target = Layout(double_tail(p, pdk), pdk)
                result = draw_authored(p, target)
                snapshot = tuple(target.cell.shapes)
                reports = {
                    net: inspect(
                        target.schematic,
                        result.drawn,
                        result.native,
                        net=net,
                        frame=Frame("mirror_x", 0, 0),
                        layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
                        radius_nm=1000,
                    )
                    for net in ("inp", "fn", "outp")
                }
                self.assertEqual(tuple(target.cell.shapes), snapshot)
                for net, report in reports.items():
                    self.assertFalse(report.unmapped_nets, net)
                    self.assertFalse(
                        any(
                            c.differences
                            for c in report.comparisons
                            if c.role == c.ROUTE and c.net not in ("outp", "outn")
                        ),
                        net,
                    )
                owners = {
                    owner
                    for comparison in reports["outp"].comparisons
                    if comparison.net in ("outp", "outn")
                    for residual in comparison.differences
                    for owner in residual.owners
                }
                self.assertTrue(owners & {"cross_p", "cross_n"})
                cell = target.finish()
                for layer in {
                    s.layer for s in cell.shapes if s.net in ("outp", "outn")
                }:
                    a = [
                        s.rect
                        for s in cell.shapes
                        if s.net == "outp" and s.layer == layer
                    ]
                    b = [
                        s.rect
                        for s in cell.shapes
                        if s.net == "outn" and s.layer == layer
                    ]
                    self.assertEqual(
                        sum(r.area for r in difference(a)),
                        sum(r.area for r in difference(b)),
                        layer,
                    )


if __name__ == "__main__":
    unittest.main()
