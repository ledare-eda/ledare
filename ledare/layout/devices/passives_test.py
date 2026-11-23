"""Tests for resistors and capacitors drawn from the PDKs' layout rules.

DRC and LVS of them are in passives_check_test.py.
"""

from __future__ import annotations

import unittest

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import connectivity
from ledare.layout.cell import Shape, TurnedDeviceRecord
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")


def _resistor(
    pdk: pdk_lib.Pdk, length_um: float, a: str = "a", b: str = "b", multiplier: int = 1
) -> circuit_pb2.PdkResistor:
    part = pdk.resistor_class("poly_high").resistor(
        l=units.um(length_um), multiplier=multiplier
    )
    return part.device("R", {"a": a, "b": b, "body": "vss"}).pdk_resistor


def _capacitor(
    pdk: pdk_lib.Pdk, width_um: float, length_um: float, multiplier: int = 1
) -> circuit_pb2.PdkCapacitor:
    part = pdk.capacitor_class("mim").capacitor(
        w=units.um(width_um), l=units.um(length_um), multiplier=multiplier
    )
    return part.device("C", {"a": "top", "b": "bottom"}).pdk_capacitor


def _layers(drawing: passives.Drawing, layer: str) -> list[Rect]:
    return [s.rect for s in drawing.shapes if s.layer == layer]


def _terminal(drawing: passives.Drawing, device: str, name: str) -> Shape:
    (shape,) = {
        t.shape for t in drawing.terminals if (t.device, t.name) == (device, name)
    }
    return shape


class ResistorsTest(unittest.TestCase):
    def test_strip_heads_terminals_and_tap(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                rules = tech.rules.resistors[0]
                device = _resistor(pdk, 5)
                drawing = passives.resistors(tech, [("R", device)])
                (body,) = _layers(drawing, rules.body)
                self.assertEqual(body, Rect(0, 0, device.width_nm, 5000))
                a, b = _terminal(drawing, "R", "a"), _terminal(drawing, "R", "b")
                self.assertEqual(
                    (a.layer, a.net, b.layer, b.net), ("m1", "a", "m1", "b")
                )
                self.assertGreater(a.rect.cy, body.y1)
                self.assertLess(b.rect.cy, body.y0)
                # The tap is below the heads, by the rules' space.
                tap = _terminal(drawing, "R", "body")
                self.assertEqual((tap.layer, tap.net), ("m1", "vss"))
                (diffusion,) = _layers(drawing, "tap")
                heads = [r for r in _layers(drawing, rules.head)]
                self.assertEqual(
                    min(r.y0 for r in heads) - diffusion.y1, rules.tap_space_nm
                )
                self.assertEqual(connectivity.check(drawing.shapes, tech), [])

    def test_devices_unpack_from_any_pair(self) -> None:
        """A device given as a list of its name and resistor draws as one given
        as a tuple, as Python unpacks either."""
        pdk = pdk_lib.load("sky130A")
        tech = Tech(pdk)
        device = _resistor(pdk, 5)
        self.assertEqual(
            passives.resistors(tech, [["R", device]]),  # ty: ignore[invalid-argument-type]
            passives.resistors(tech, [("R", device)]),
        )
        with self.assertRaisesRegex(ValueError, "too many values to unpack"):
            passives.resistors(tech, [["R", device, device]])  # ty: ignore[invalid-argument-type]

    def test_markers_meet_their_layers_minimums(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                rules = tech.rules.resistors[0]
                shortest = pdk.resistor_class("poly_high").descriptor.min_length_nm
                drawing = passives.resistors(
                    tech, [("R", _resistor(pdk, shortest / 1000))]
                )
                (body,) = _layers(drawing, rules.body)
                for marker in rules.markers:
                    layer = tech.layer(marker.layer)
                    rects = _layers(drawing, marker.layer)
                    self.assertTrue(rects, marker.layer)
                    # Shapes that touch others merge with them.
                    for rect in rects:
                        if not any(o != rect and o.touches(rect) for o in rects):
                            self.assertGreaterEqual(rect.width, layer.min_width_nm)
                            self.assertGreaterEqual(rect.area, layer.min_area_nm2)
                    if marker.part != marker.HEADS:
                        self.assertTrue(any(r.contains(body) for r in rects))

    def test_row_merges_markers_and_flips(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                rules = tech.rules.resistors[0]
                devices = [
                    (f"R{k}", _resistor(pdk, 5, f"a{k}", f"b{k}")) for k in range(3)
                ]
                drawing = passives.resistors(tech, devices, flipped=["R1"])
                bodies = sorted(_layers(drawing, rules.body))
                width = devices[0][1].width_nm
                self.assertEqual(
                    [r.x0 for r in bodies],
                    [k * (width + rules.space_nm) for k in range(3)],
                )
                # R1 is turned over: its a is at the bottom, next to R0's b.
                self.assertLess(_terminal(drawing, "R1", "a").rect.cy, 0)
                self.assertGreater(_terminal(drawing, "R1", "b").rect.cy, 5000)
                # Markers that reach past the gaps between the strips are one
                # shape across the row.
                for marker in rules.markers:
                    if 2 * marker.sides_nm >= rules.space_nm:
                        expected = 2 if marker.part == marker.HEADS else 1
                        rects = _layers(drawing, marker.layer)
                        heights = {(r.y0, r.y1) for r in rects}
                        self.assertEqual(len(heights), len(rects), marker.layer)
                        self.assertGreaterEqual(len(rects), expected)
                self.assertEqual(connectivity.check(drawing.shapes, tech), [])

    def test_multiplier_strips_are_joined(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                drawing = passives.resistors(
                    tech, [("R", _resistor(pdk, 5, multiplier=2))]
                )
                rules = tech.rules.resistors[0]
                bodies = _layers(drawing, rules.body)
                self.assertEqual(len(bodies), 2)
                a = _terminal(drawing, "R", "a")
                self.assertLess(a.rect.x0, min(r.x1 for r in bodies))
                self.assertGreater(a.rect.x1, max(r.x0 for r in bodies))
                self.assertEqual(connectivity.check(drawing.shapes, tech), [])

    def test_sky130_strip_space_keeps_slots_and_npc_apart(self) -> None:
        """poly.9, licon.2c and npc.5: separate NPC, merged RPM and PSDM."""
        pdk = pdk_lib.load("sky130A")
        tech = Tech(pdk)
        drawing = passives.resistors(tech, [("R", _resistor(pdk, 5, multiplier=3))])
        bodies = sorted(_layers(drawing, "resistor"))
        for left, right in zip(bodies, bodies[1:]):
            self.assertEqual(right.x0 - left.x1, 480)
        slots = [r for r in _layers(drawing, "contact") if r.height == 2000]
        self.assertEqual(len(slots), 2 * len(bodies))
        for left in slots:
            for right in slots:
                if left.x1 < right.x0:
                    self.assertGreaterEqual(left.distance(right), 510)
        npc = sorted(_layers(drawing, "npc"))
        self.assertEqual(len(npc), len(bodies))
        for marker, body in zip(npc, bodies):
            self.assertEqual((body.x0 - marker.x0, marker.x1 - body.x1), (95, 95))
        for left, right in zip(npc, npc[1:]):
            self.assertGreaterEqual(right.x0 - left.x1, 270)
        self.assertEqual(len(_layers(drawing, "rpm")), 1)
        # One PSDM rectangle spans the strips; the others cover the tap
        # and bridge it to that rectangle.
        self.assertEqual(
            len([r for r in _layers(drawing, "pplus") if r.contains(bodies[0])]), 1
        )
        self.assertTrue(
            any(all(r.contains(b) for b in bodies) for r in _layers(drawing, "pplus"))
        )

    def test_a_row_is_of_one_size_and_body(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        tech = Tech(pdk)
        other = _resistor(pdk, 6)
        with self.assertRaisesRegex(passives.PassivesError, "differ in size"):
            passives.resistors(tech, [("R0", _resistor(pdk, 5)), ("R1", other)])
        other = _resistor(pdk, 5)
        other.body = "sub"
        with self.assertRaisesRegex(passives.PassivesError, "body nets"):
            passives.resistors(tech, [("R0", _resistor(pdk, 5)), ("R1", other)])


class CapacitorTest(unittest.TestCase):
    def test_plate_and_terminals(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                rules = tech.rules.capacitors[0]
                top = tech.cut(rules.plate_cut).above
                drawing = passives.capacitor(tech, "C", _capacitor(pdk, 10, 8))
                # The width is along x, as Magic extracts it.
                self.assertEqual(
                    _layers(drawing, rules.plate), [Rect(0, 0, 10000, 8000)]
                )
                (bottom,) = _layers(drawing, rules.bottom)
                around = tech.enclosure(rules.bottom, rules.plate).sides
                self.assertEqual((bottom.x0, bottom.y0), (-around, -around))
                a, b = _terminal(drawing, "C", "a"), _terminal(drawing, "C", "b")
                self.assertEqual(
                    (a.layer, a.net, b.layer, b.net), (top, "top", top, "bottom")
                )
                self.assertTrue(Rect(0, 0, 10000, 8000).contains(a.rect))
                self.assertGreater(b.rect.x0, 10000)
                self.assertFalse(drawing.turnable)
                self.assertEqual(drawing.clearance, rules.space_nm)
                self.assertEqual(connectivity.check(drawing.shapes, tech), [])

    def test_multiplier_shares_the_bottom_plate(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                rules = tech.rules.capacitors[0]
                drawing = passives.capacitor(tech, "C", _capacitor(pdk, 5, 5, 2))
                plates = sorted(_layers(drawing, rules.plate))
                self.assertEqual(plates[1].x0 - plates[0].x1, rules.plate_space_nm)
                self.assertEqual(len(_layers(drawing, rules.bottom)), 1)
                self.assertTrue(drawing.turnable)
                self.assertEqual(connectivity.check(drawing.shapes, tech), [])

    def test_fill_is_kept_out_of_the_bottom_plate(self) -> None:
        """GF180MCU's fill exclusion, NDMY, covers the bottom plate, a
        unit's too, and its poly and metal fill's, PMNDMY, nothing."""
        pdk = pdk_lib.load("gf180mcuD")
        tech = Tech(pdk)
        for drawing in (
            passives.capacitor(tech, "C", _capacitor(pdk, 5, 5, 2), "left"),
            passives.capacitor_unit(tech, "C", _capacitor(pdk, 5, 5, 2)),
        ):
            (bottom,) = _layers(drawing, "m4")
            self.assertEqual(_layers(drawing, "ndmy"), [bottom])
            self.assertEqual(_layers(drawing, "pmndmy"), [])

    def test_contacts_on_the_left(self) -> None:
        pdk = pdk_lib.load("sky130A")
        tech = Tech(pdk)
        drawing = passives.capacitor(tech, "C", _capacitor(pdk, 5, 4), "left")
        (plate,) = _layers(drawing, "capm")
        self.assertLess(_terminal(drawing, "C", "b").rect.x1, plate.x0)
        with self.assertRaisesRegex(passives.PassivesError, "left or right"):
            passives.capacitor(tech, "C", _capacitor(pdk, 5, 4), "top")

    def test_unit_on_a_bottom_plate_of_its_own(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                rules = tech.rules.capacitors[0]
                top = tech.cut(rules.plate_cut).above
                drawing = passives.capacitor_unit(
                    tech, "C", _capacitor(pdk, 6, 5, multiplier=4)
                )
                plate = Rect(0, 0, 6000, 5000)
                self.assertEqual(_layers(drawing, rules.plate), [plate])
                around = tech.enclosure(rules.bottom, rules.plate).sides
                self.assertEqual(_layers(drawing, rules.bottom), [plate.grown(around)])
                a, b = _terminal(drawing, "C", "a"), _terminal(drawing, "C", "b")
                self.assertEqual((a.layer, a.net), (top, "top"))
                self.assertTrue(plate.contains(a.rect))
                self.assertEqual(
                    (b.layer, b.net, b.rect),
                    (rules.bottom, "bottom", plate.grown(around)),
                )
                self.assertFalse(drawing.turnable)
                self.assertEqual(drawing.clearance, rules.space_nm)
                self.assertEqual(connectivity.check(drawing.shapes, tech), [])

    def test_each_top_plate_marks_its_length(self) -> None:
        """Where the PDK has a length marker (GF180MCU's MIM_L_MK), each
        top plate, a multiplier's and a unit's, carries one inside it,
        along its edge at the start of its length (y = 0) and across its
        width, the plates mirrored with their contacts on the left too."""
        marked = set()
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            tech = Tech(pdk)
            rules = tech.rules.capacitors[0]
            if not rules.HasField("length_marker"):
                continue
            marker = rules.length_marker
            device = _capacitor(pdk, 10, 8, multiplier=3)
            for kind, drawing in (
                ("right", passives.capacitor(tech, "C", device)),
                ("left", passives.capacitor(tech, "C", device, "left")),
                ("unit", passives.capacitor_unit(tech, "C", device)),
            ):
                with self.subTest(pdk=name, kind=kind):
                    plates = sorted(_layers(drawing, rules.plate))
                    self.assertEqual(len(plates), 1 if kind == "unit" else 3)
                    self.assertEqual(
                        sorted(_layers(drawing, marker.layer)),
                        [
                            Rect(p.x0, p.y0, p.x1, p.y0 + marker.depth_nm)
                            for p in plates
                        ],
                    )
                    self.assertEqual(connectivity.check(drawing.shapes, tech), [])
            marked.add(name)
        self.assertIn("gf180mcuD", marked)


def _rc(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5), multiplier=2)
    capacitor = pdk.capacitor_class("mim").capacitor(w=units.um(10), l=units.um(8))
    netlist.add("R", resistor, a="a", b="b", body="vss")
    netlist.add("C", capacitor, a="b", b="vss")
    return netlist.build("rc", [inout("a"), inout("b"), ground("vss")])


class LayoutTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(_rc(self.pdk), self.pdk)

    def test_devices_are_drawn_where_they_are_placed(self) -> None:
        """The resistor, the columns of a and b, the capacitor and the
        column of vss, left to right, as the passives fixture's RC has
        them."""
        layout = self.layout
        r = layout.resistors("R")
        pitch = layout.column_pitch()
        x_a = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch)
        x_b = x_a + pitch
        c = layout.capacitor("C")
        c.place(left=x_b + pitch + c.clearance, bottom=r.bbox.y0)
        x_vss = layout.tech.snap_up(c.bbox.x1 + c.clearance + pitch)
        layout.route("a", r.terminal("R", "a"), x_a)
        layout.route("b", r.terminal("R", "b"), x_b)
        layout.route("b", c.terminal("C", "a"), x_b)
        layout.route("vss", c.terminal("C", "b"), x_vss)
        layout.route("vss", r.terminal("R", "body"), x_vss)
        for net, x in (("a", x_a), ("b", x_b), ("vss", x_vss)):
            layout.column(net, x)
        cell = layout.finish()
        layers = {shape.layer for shape in cell.shapes}
        self.assertTrue({"resistor", "capm", "cap_mk", "res_mk"} <= layers)
        (plate,) = [s.rect for s in cell.shapes if s.layer == "capm"]
        self.assertTrue(c.bbox.contains(plate))
        self.assertGreater(plate.x0, x_b)
        # Columns span the cell, and are the ports' pins.
        box = cell.bbox
        pins = {pin.net: pin for pin in cell.pins}
        self.assertEqual(set(pins), {"a", "b", "vss"})
        for pin in pins.values():
            self.assertEqual(
                (pin.layer, pin.rect.y0, pin.rect.y1), ("m3", box.y0, box.y1)
            )

    def test_a_multiplier_counts_as_devices(self) -> None:
        self.layout.resistors("R")
        with self.assertRaisesRegex(LayoutError, "C has 1 devices in the schematic"):
            self.layout.finish()

    def test_devices_are_drawn_once_and_by_kind(self) -> None:
        self.layout.resistors("R")
        with self.assertRaisesRegex(LayoutError, "more than once"):
            self.layout.resistors("R")
        with self.assertRaisesRegex(LayoutError, "not a pdk resistor"):
            self.layout.resistors("C")

    def test_a_capacitor_turned_a_quarter_is_recorded(self) -> None:
        """A MIM capacitor that isn't square may be turned a quarter: the
        layout records it, with its top plates where they stand, for the
        cell (`Cell.turned`), which LVS's reference reads to swap its width
        and length, and the extraction to find it by its plates; a half
        turn, mirrored or not, swaps neither and isn't recorded."""
        c = self.layout.capacitor("C")
        c.orient(180, mirror=True)
        self.assertEqual(self.layout._turned_devices(), [])
        c.orient(90, mirror=True)
        plate = self.layout.tech.rules.capacitors[0].plate
        plates = tuple(
            sorted(
                c.transform.rect(s.rect) for s in c.drawing.shapes if s.layer == plate
            )
        )
        self.assertTrue(plates)
        self.assertEqual(
            self.layout._turned_devices(), [TurnedDeviceRecord("C", 90, True, plates)]
        )

    def test_a_turned_or_mirrored_capacitor_marks_its_length(self) -> None:
        """The length marker turns with its top plate, onto the edge where
        the turned plate's length starts: a half turn takes it from the
        bottom edge to the top one, a mirror about the x axis with it back,
        and a quarter turn of a square plate to its right edge."""
        marker = self.layout.tech.rules.capacitors[0].length_marker
        depth = marker.depth_nm
        netlist = Netlist()
        square = self.pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(6))
        netlist.add("C", square, a="top", b="bottom")
        block = netlist.build("square", [inout("top"), inout("bottom")])

        def bottom(p: Rect) -> Rect:
            return Rect(p.x0, p.y0, p.x1, p.y0 + depth)

        def top(p: Rect) -> Rect:
            return Rect(p.x0, p.y1 - depth, p.x1, p.y1)

        def right(p: Rect) -> Rect:
            return Rect(p.x1 - depth, p.y0, p.x1, p.y1)

        def left(p: Rect) -> Rect:
            return Rect(p.x0, p.y0, p.x0 + depth, p.y1)

        for rotation, mirror, edge in (
            (0, True, top),
            (180, False, top),
            (180, True, bottom),
            (90, False, right),
            (90, True, left),
            (270, False, left),
        ):
            # Only a square plate turns by a quarter.
            for kind in ("square",) if rotation % 180 else ("square", "rectangle"):
                with self.subTest(rotation=rotation, mirror=mirror, kind=kind):
                    layout = Layout(
                        block if kind == "square" else _rc(self.pdk), self.pdk
                    )
                    c = layout.capacitor("C").move(3000, 7000)
                    c.orient(rotation, mirror)
                    (plate,) = [s.rect for s in c.shapes if s.layer == "capm"]
                    self.assertEqual(
                        [s.rect for s in c.shapes if s.layer == marker.layer],
                        [edge(plate)],
                    )

    def test_units_count_as_multipliers(self) -> None:
        netlist = Netlist()
        capacitor = self.pdk.capacitor_class("mim").capacitor(
            w=units.um(5), l=units.um(5), multiplier=2
        )
        netlist.add("C", capacitor, a="top", b="bottom")
        block = netlist.build("units", [inout("top"), inout("bottom")])
        layout = Layout(block, self.pdk)
        first = layout.capacitor_unit("C")
        self.assertTrue(first.drawing.turnable)
        with self.assertRaisesRegex(
            LayoutError, "C has 2 devices in the schematic but 1"
        ):
            layout.finish()
        layout.capacitor_unit("C")
        with self.assertRaisesRegex(LayoutError, "C has only 2 units"):
            layout.capacitor_unit("C")
        with self.assertRaisesRegex(LayoutError, "more than once"):
            layout.capacitor("C")
        with self.assertRaisesRegex(LayoutError, "not a pdk capacitor"):
            self.layout.capacitor_unit("R")
        self.layout.capacitor("C")
        with self.assertRaisesRegex(LayoutError, "more than once"):
            self.layout.capacitor_unit("C")

    def test_wires_are_horizontal_or_vertical(self) -> None:
        self.layout.wire("a", "m1", (0, 0), (1000, 0), (1000, 2000))
        shapes = self.layout.cell.shapes
        self.assertEqual(
            [s.rect for s in shapes],
            [Rect(-115, -115, 1115, 115), Rect(885, -115, 1115, 2115)],
        )
        with self.assertRaisesRegex(LayoutError, "not horizontal or vertical"):
            self.layout.wire("a", "m1", (0, 0), (1000, 1000))


class MatchedHeadsTest(unittest.TestCase):
    def test_a_matched_head_holds_two_first_vias(self) -> None:
        """On gf180mcuD a matched resistor's head grows to hold two first
        vias side by side, each within it by the figure, 1.02 x 0.50 um; an
        unmatched one stays, but for `least`, which makes every head a via's
        pad either way; the body isn't a head."""
        tech = Tech(pdk_lib.load("gf180mcuD"))
        head = Shape("m1", Rect(0, 0, 1000, 300), "a")
        drawing = passives.Drawing(
            [head],
            [
                passives.Terminal("R1", "a", head, matched=True),
                passives.Terminal("R1", "b", Shape("m1", Rect(0, 900, 300, 1100), "b")),
                passives.Terminal(
                    "R1", "body", Shape("m1", Rect(0, 2000, 100, 2100), "s"), True
                ),
            ],
            True,
            0,
        )
        grown = {
            t.name: t.shape.rect
            for t in passives.matched_heads(tech, drawing).terminals
        }
        self.assertGreaterEqual(grown["a"].width, 1020)
        self.assertGreaterEqual(grown["a"].height, 500)
        self.assertEqual(grown["b"], Rect(0, 900, 300, 1100))
        self.assertEqual(grown["body"], Rect(0, 2000, 100, 2100))
        least = {
            t.name: t.shape.rect
            for t in passives.matched_heads(tech, drawing, least=True).terminals
        }
        self.assertGreaterEqual(min(least["b"].width, least["b"].height), 380)


class DiodeTest(unittest.TestCase):
    def test_diffusion_marker_tap_and_terminals(self) -> None:
        """A diode's diffusion is its width by its length at the origin,
        under its class's markers and in its implant, on its cathode's net
        for N+ in the substrate and on its anode's for P+ in an n-well; the
        tap below it, or around it where its class's layout asks for a
        ring, is on the other terminal's net, its rail that terminal; the
        well, where its layout draws one, encloses both; and the shapes
        connect as their nets say."""
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            tech = Tech(pdk)
            for c in pdk.descriptor.diode_classes:
                with self.subTest(pdk=name, diode_class=c.name):
                    rules = next(d for d in tech.rules.diodes if d.cell == c.cell)
                    part = pdk.diode_class(c.name).diode(w=2000, l=1000)
                    device = part.device("D", {"a": "an", "c": "ca"}).pdk_diode
                    drawing = passives.diode(tech, "D", device)
                    inner, outer = (
                        ("ca", "an") if c.junction == c.N_IN_SUBSTRATE else ("an", "ca")
                    )
                    diffusion = Rect(0, 0, 2000, 1000)
                    self.assertEqual(
                        [(s.rect, s.net) for s in drawing.shapes if s.layer == "diff"],
                        [(diffusion, inner)],
                    )
                    for marker in rules.markers:
                        self.assertIn(diffusion, _layers(drawing, marker.layer))
                    self.assertTrue(
                        any(
                            r.contains(diffusion)
                            for r in _layers(drawing, rules.implant)
                        )
                    )
                    taps = [s for s in drawing.shapes if s.layer == "tap"]
                    self.assertEqual({s.net for s in taps}, {outer})
                    self.assertEqual(
                        any(t.rect.y0 >= diffusion.y1 for t in taps), rules.ring
                    )
                    if rules.well:
                        (well,) = _layers(drawing, rules.well)
                        for shape in [*taps, Shape("diff", diffusion)]:
                            self.assertTrue(well.contains(shape.rect))
                    d = {t.name: t.shape for t in drawing.terminals if t.device == "D"}
                    self.assertEqual(
                        (d["a"].layer, d["a"].net, d["c"].layer, d["c"].net),
                        ("m1", "an", "m1", "ca"),
                    )
                    self.assertEqual(connectivity.check(drawing.shapes, tech), [])


if __name__ == "__main__":
    unittest.main()
