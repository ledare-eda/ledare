"""Tests the redundant cuts' check of finished cells (redundant_cuts.py) and
the sign-off report that the action writes with it (main.py): where two
cuts fit in the shapes that a single one lands on, on shapes made up for it
by sky130A's via1, and the inverter of Ledare's layout tests drawn on both
PDKs, each held to its PDK's answer."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import inverter_case
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.signoff import main, redundant_cuts
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk import signoff_pb2
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply

PDKS = ("gf180mcuD", "sky130A")
SKY130 = pdk_lib.load("sky130A")
TECH = Tech(SKY130)
RULES = signoff_lib.load(SKY130).redundant_cuts

# sky130A's via1: its size and space, and the enclosure of it by m1 and by
# m2, the same on its sides and on its ends (via.4a, via.5a, met2.4,
# met2.5).
SIZE, SPACE = TECH.cut("via1").size_nm, TECH.cut("via1").space_nm
SIDES, ENDS = TECH.enclosure("m1", "via1").sides, TECH.enclosure("m1", "via1").ends
assert TECH.enclosure("m2", "via1") == TECH.enclosure("m1", "via1")


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    block = netlist.build(
        "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )
    layout = Layout(block, pdk)
    inverter_case.draw_inverter(layout)
    return block, layout.finish()


def _pad(length: int, cuts: int = 1, gap: int = SPACE) -> Cell:
    """m1 and m2 over each other, `length` long and a via1 and its ends'
    enclosures tall, of net a, with `cuts` via1s from its left end, `gap`
    apart, each enclosed by the ends along x."""
    cell = Cell("pad")
    height = SIZE + 2 * SIDES
    for layer in ("m1", "m2"):
        cell.add(layer, Rect(0, 0, length, height), "a")
    for i in range(cuts):
        x = ENDS + i * (SIZE + gap)
        cell.add("via1", Rect(x, SIDES, x + SIZE, SIDES + SIZE), "a")
    cell.freeze()
    return cell


def _items(cell: Cell) -> list[str]:
    found = redundant_cuts.findings(cell, circuit_pb2.Package(), TECH, RULES)
    return [f.item for f in found]


class FitsTest(unittest.TestCase):
    """Whether two cuts fit where a single one lands, by the enclosures and
    the space of sky130A's via1."""

    def test_a_pad_two_cuts_long(self) -> None:
        """Two cuts fit in a pad as long as both, their space and its ends'
        enclosures, and not in one a grid step shorter."""
        enough = 2 * ENDS + 2 * SIZE + SPACE
        self.assertEqual(_items(_pad(enough)), ["a: via1"])
        self.assertEqual(_items(_pad(enough - 5)), [])

    def test_a_matched_device_s_cut_holds_a_second_to_its_figure(self) -> None:
        """Beside a matched device's cut, by its layer and place, a second
        fits where it would have the metal that the matched cuts' figure
        asks of each conductor: a pad long enough for two at the layers'
        enclosures but not at a figure 50 nm larger has no room for two
        there, and one long enough at the figure has."""
        enough = 2 * ENDS + 2 * SIZE + SPACE
        cell = _pad(enough)
        (cut,) = [s.rect for s in cell.shapes if s.layer == "via1"]
        figure = ENDS + 50
        matched = {("via1", cut): {"m1": figure, "m2": figure}}
        found = redundant_cuts.findings(
            cell, circuit_pb2.Package(), TECH, RULES, matched
        )
        self.assertEqual(found, [])
        room = 2 * figure + 2 * SIZE + SPACE
        cell = _pad(room)
        (cut,) = [s.rect for s in cell.shapes if s.layer == "via1"]
        tall = Cell("tall_pad")
        for shape in cell.shapes:
            rect = shape.rect
            if shape.layer != "via1":
                rect = Rect(rect.x0, rect.y0 - figure, rect.x1, rect.y1 + figure)
            tall.add(shape.layer, rect, shape.net)
        tall.freeze()
        matched = {("via1", cut): {"m1": figure, "m2": figure}}
        found = redundant_cuts.findings(
            tall, circuit_pb2.Package(), TECH, RULES, matched
        )
        self.assertEqual([f.item for f in found], ["a: via1"])

    def test_a_pad_that_has_two_already(self) -> None:
        """A connection by two cuts is redundant already, however long."""
        self.assertEqual(_items(_pad(10_000, cuts=2)), [])

    def test_the_sides_enclosure_either_way_round(self) -> None:
        """A pad as tall as two cuts and their space with the sides'
        enclosure, and as long as one with the ends', fits the second above
        the first, the ends then along y."""
        cell = Cell("tall")
        width = SIZE + 2 * SIDES
        height = 2 * SIZE + SPACE + 2 * ENDS
        for layer in ("m1", "m2"):
            cell.add(layer, Rect(0, 0, width, height), "a")
        cell.add("via1", Rect(SIDES, ENDS, SIDES + SIZE, ENDS + SIZE), "a")
        cell.freeze()
        self.assertEqual(_items(cell), ["a: via1"])

    def test_another_cut_near_takes_the_room(self) -> None:
        """A cut of another connection beside the pad's end, within the space
        of where the second would go, leaves no room for it. The other's
        metal is nearer than DRC would pass, as legal metal keeps its cuts
        further, to test the space alone."""
        length = 2 * ENDS + 2 * SIZE + SPACE
        cell = Cell("crowded")
        height = SIZE + 2 * SIDES
        for layer in ("m1", "m2"):
            cell.add(layer, Rect(0, 0, length, height), "a")
        cell.add("via1", Rect(ENDS, SIDES, ENDS + SIZE, SIDES + SIZE), "a")
        # Another net's m1 and m2 a grid step beyond the pad's right end,
        # its via1 at their left end, closer than the space to where the
        # second would go.
        x = length + 5
        for layer in ("m1", "m2"):
            cell.add(layer, Rect(x, 0, x + 1000, height), "b")
        cell.add("via1", Rect(x + SIDES, SIDES, x + SIDES + SIZE, SIDES + SIZE), "b")
        cell.freeze()
        self.assertEqual(_items(cell), ["b: via1"])

    def test_a_piece_of_touching_shapes_is_one_conductor(self) -> None:
        """Two m2 shapes that touch are one piece, and two via1s between it
        and one m1 one connection, which needs no other."""
        length = 4000
        cell = Cell("touching")
        height = SIZE + 2 * SIDES
        cell.add("m1", Rect(0, 0, length, height), "a")
        cell.add("m2", Rect(0, 0, length // 2, height), "a")
        cell.add("m2", Rect(length // 2, 0, length, height), "a")
        for x in (ENDS, length - ENDS - SIZE):
            cell.add("via1", Rect(x, SIDES, x + SIZE, SIDES + SIZE), "a")
        cell.freeze()
        self.assertEqual(_items(cell), [])

    def test_a_cut_that_lands_on_nothing_is_no_connection(self) -> None:
        cell = Cell("unlanded")
        cell.add("m1", Rect(0, 0, 2000, 300), "a")
        cell.add("via1", Rect(ENDS, SIDES, ENDS + SIZE, SIDES + SIZE), "a")
        cell.freeze()
        self.assertEqual(_items(cell), [])


class FindingsTest(unittest.TestCase):
    def test_an_item_per_net_and_cut_at_its_first(self) -> None:
        """Two pads of one net, each a connection by one via1 with room for
        two: one finding, at the lower pad's cut, that counts both."""
        length = 2 * ENDS + 2 * SIZE + SPACE
        cell = Cell("two")
        height = SIZE + 2 * SIDES
        for y in (0, 2000):
            for layer in ("m1", "m2"):
                cell.add(layer, Rect(0, y, length, y + height), "a")
            cell.add("via1", Rect(ENDS, y + SIDES, ENDS + SIZE, y + SIDES + SIZE), "a")
        cell.freeze()
        (found,) = redundant_cuts.findings(cell, circuit_pb2.Package(), TECH, RULES)
        self.assertEqual(found.hazard, "redundant_cuts")
        self.assertEqual(found.item, "a: via1")
        self.assertEqual((found.value, found.limit, found.ratio), (0, 0, 0))
        self.assertAlmostEqual(found.y_um, (SIDES + SIZE / 2) / 1000)
        self.assertIn("2 connections by one via1", found.context)
        self.assertIn("with room for two", found.context)
        self.assertTrue(found.guideline)
        self.assertEqual(found.source, RULES.source)

    def test_the_inverter_s_taps_hold_as_many_cuts_as_fit(self) -> None:
        """The rows fill a tap's strips with as many cuts as fit, so the
        inverter of Ledare's layout tests has no single cut with room for
        two, on either PDK, by its answer."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                answer = signoff_lib.load(pdk).redundant_cuts
                self.assertEqual(
                    redundant_cuts.findings(cell, block.package, Tech(pdk), answer),
                    [],
                )

    def test_shapes_of_two_nets_that_touch_are_two_pieces(self) -> None:
        """Two pads of two nets that touch, each m1 under m2 with one via1,
        are two connections, each with room for two, not one by two cuts: a
        conductor's piece is one net's."""
        length = 2 * ENDS + 2 * SIZE + SPACE
        cell = Cell("touching_nets")
        height = SIZE + 2 * SIDES
        for net, x in (("a", 0), ("b", length)):
            for layer in ("m1", "m2"):
                cell.add(layer, Rect(x, 0, x + length, height), net)
            cut = x + ENDS
            cell.add("via1", Rect(cut, SIDES, cut + SIZE, SIDES + SIZE), net)
        cell.freeze()
        self.assertEqual(_items(cell), ["a: via1", "b: via1"])

    def test_a_pdk_that_doesn_t_answer_by_its_cuts_finds_nothing(self) -> None:
        unchecked = signoff_pb2.RedundantCuts()
        unchecked.unchecked.reason = "made up"
        self.assertEqual(
            redundant_cuts.findings(
                _pad(10_000), circuit_pb2.Package(), TECH, unchecked
            ),
            [],
        )


class ReportTest(unittest.TestCase):
    def test_it_runs_on_both_pdks(self) -> None:
        """The report of the sign-off checks' action says that the check ran
        on both PDKs, which answer it by the cuts that they hold, sky130A by
        x.18 and gf180mcuD by its notes, and found nothing."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = main.measure(cell.library(pdk.name), block.package, pdk)
                self.assertIn("redundant_cuts", found.checked)
                self.assertNotIn("redundant_cuts", [u.hazard for u in found.unchecked])
                self.assertNotIn("redundant_cuts", [f.hazard for f in found.findings])


if __name__ == "__main__":
    unittest.main()
