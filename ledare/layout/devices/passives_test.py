"""Tests for resistors and capacitors drawn from the PDKs' layout rules.

DRC and LVS of them are in passives_check_test.py.
"""

from __future__ import annotations

import unittest

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import connectivity
from ledare.layout.cell import Shape
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, LayoutError
from ledare.layout.stick.cases import script_rows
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


class FinishTest(unittest.TestCase):
    def test_a_device_left_undrawn_is_refused(self) -> None:
        """`finish` refuses a layout whose rows leave a device of its
        module undrawn: the RC's resistor in a passive row, placed from a
        procedural layout of the row alone, and its capacitor drawn
        nowhere."""
        pdk = pdk_lib.load("gf180mcuD")
        layout = Layout(_rc(pdk), pdk)
        script = 'def layout():\n    place_rows([resistors("r", "R")])\n'
        script_rows.rows(layout, "rc.stk.star", text=script)
        with self.assertRaisesRegex(LayoutError, "C has 1 devices in the schematic"):
            layout.finish()

    def test_a_capacitor_drawn_in_part_is_refused(self) -> None:
        """`finish` refuses a capacitor of two units of which it counts one
        drawn, by the count of each device, not only where it counts none.
        Neither a script's host nor the rows' placement lets a row of one
        unit of it through to `finish` (each refuses "place_rows draws 1
        unit of C in rows units, but the schematic's C has 2"), so the
        state that `finish` reads is made directly: both units placed in a
        script's row, and the count it keeps of C, which `Layout.drawn`
        gives, set to one."""
        pdk = pdk_lib.load("gf180mcuD")
        netlist = Netlist()
        capacitor = pdk.capacitor_class("mim").capacitor(
            w=units.um(5), l=units.um(5), multiplier=2
        )
        netlist.add("C", capacitor, a="top", b="bottom")
        layout = Layout(netlist.build("units", [inout("top"), inout("bottom")]), pdk)
        script = (
            "def layout():\n"
            '    place_rows([capacitor_units("units", "C C", legs = "down")])\n'
        )
        native = script_rows.rows(layout, "units.stk.star", text=script)
        # Otherwise clean: the units' exclusions merged, a pin on each net.
        layout.exclude_fill("C", why="an array, whose units' exclusions merge")
        for net in ("top", "bottom"):
            pin = next(c.shape for c in native.rows[0].contacts if c.shape.net == net)
            layout.cell.pin(net, pin.layer, pin.rect)
        self.assertEqual(layout.drawn["C"], 2)
        layout._draw.set_drawn("C", 1)
        with self.assertRaises(LayoutError) as raised:
            layout.finish()
        # Its problems: the lines after the cell's name, before the rows.
        problems = str(raised.exception).split("\n\n")[0].splitlines()[1:]
        self.assertEqual(
            problems, ["  C has 2 devices in the schematic but 1 in the layout"]
        )


class TransformedTest(unittest.TestCase):
    def test_a_turned_or_mirrored_capacitor_marks_its_length(self) -> None:
        """The length marker turns with its top plate, onto the edge where
        the turned plate's length starts: a half turn takes it from the
        bottom edge to the top one, a mirror about the x axis with it back,
        and a quarter turn of a square plate to its right edge; the
        capacitor as the PDK's device library draws it (`passives`), moved
        and turned as a cell places it."""
        pdk = pdk_lib.load("gf180mcuD")
        tech = Tech(pdk)
        marker = tech.rules.capacitors[0].length_marker
        depth = marker.depth_nm

        def bottom(p: Rect) -> Rect:
            return Rect(p.x0, p.y0, p.x1, p.y0 + depth)

        def top(p: Rect) -> Rect:
            return Rect(p.x0, p.y1 - depth, p.x1, p.y1)

        def right(p: Rect) -> Rect:
            return Rect(p.x1 - depth, p.y0, p.x1, p.y1)

        def left(p: Rect) -> Rect:
            return Rect(p.x0, p.y0, p.x0 + depth, p.y1)

        sizes = {"square": (6, 6), "rectangle": (10, 8)}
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
                    drawing = passives.capacitor(
                        tech, "C", _capacitor(pdk, *sizes[kind])
                    )
                    placed = Transform(3000, 7000, rotation, mirror)
                    shapes = [s.transformed(placed) for s in drawing.shapes]
                    (plate,) = [s.rect for s in shapes if s.layer == "capm"]
                    self.assertEqual(
                        [s.rect for s in shapes if s.layer == marker.layer],
                        [edge(plate)],
                    )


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
