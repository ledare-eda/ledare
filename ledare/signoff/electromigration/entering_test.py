"""Tests entering.py: where the devices' currents enter their nets, a
MOSFET's at its fingers, a resistor's at its strips' heads, a capacitor's
at its plates and a diode's at its diffusion and its tap, in a cell and in
the cells that it places; and an activity's period."""

from __future__ import annotations

import dataclasses
import math
import unittest
from collections.abc import Sequence

import numpy as np

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import fingers
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Netlist, generator, ground, inout
from ledare.signoff.electromigration import _network
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import (
    Waveforms,
)
from ledare.signoff.electromigration.inlets import (
    Inlets,
    _draws,
    entering,
    inlets,
    inlets_of,
)
from ledare.signoff.electromigration.measure import measure
from ledare.signoff.electromigration.network import networks
from ledare.signoff.electromigration.shapes import (
    ElectromigrationError,
    Flat,
    plates,
    regions,
)
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    TT,
    drawn_capacitors,
    drawn_inverter,
    through_inverter,
    two_capacitors,
)


@generator(parameters=NoParameters, ports=[inout("a"), inout("b")])
def capacitor(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A MIM capacitor between a and b, of two multipliers 10 um square,
    which share a bottom plate."""
    mim = pdk.capacitor_class("mim")
    netlist.add(
        "C1",
        mim.capacitor(w=units.um(10), l=units.um(10), multiplier=2),
        a="a",
        b="b",
    )


@generator(parameters=units_pb2.Length, ports=[inout("a"), inout("b"), ground("vss")])
def resistor(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A poly resistor of two strips between a and b."""
    poly = pdk.resistor_class("poly_high")
    netlist.add(
        "R1",
        poly.resistor(l=units.length_nm(p), multiplier=2),
        a="a",
        b="b",
        body="vss",
    )


@generator(parameters=NoParameters, ports=[inout("n"), inout("t"), ground("vss")])
def passives_parent(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A resistor whose ends it ties to n, and a capacitor from t to vss,
    each a block of its own."""
    netlist.add("X1", resistor(units.um(5), pdk), a="n", b="n", vss="vss")
    netlist.add("X2", capacitor(NoParameters(), pdk), a="t", b="vss")


@generator(parameters=NoParameters, ports=[inout("g"), ground("vss")])
def diode(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An N+ diode 2 by 1 um from vss, the substrate, to g."""
    netlist.add(
        "D1",
        pdk.diode_class("ndiode").diode(w=units.um(2), l=units.um(1)),
        a="vss",
        c="g",
    )


@generator(
    parameters=NoParameters,
    ports=[inout("g"), inout("vdd1"), inout("vdd2"), ground("vss")],
)
def protection(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Complementary protection diodes on g of one size, an N+ diode from
    vss, D1, and a P+ diode to vdd1, D2; and a P+ diode of the same size
    from g to another well, on vdd2, D3."""
    for name, part, a, c in (
        ("D1", "ndiode", "vss", "g"),
        ("D2", "pdiode", "g", "vdd1"),
        ("D3", "pdiode", "g", "vdd2"),
    ):
        diode = pdk.diode_class(part).diode(w=units.um(2), l=units.um(1))
        netlist.add(name, diode, a=a, c=c)


@generator(parameters=NoParameters, ports=[inout("g"), ground("vss")])
def diode_parent(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """`diode`, a block of its own, on n."""
    netlist.add("X1", diode(NoParameters(), pdk), g="g", vss="vss")


def _drawing(name: str, shapes: Sequence[Shape]) -> Cell:
    """A finished cell of `shapes`."""
    cell = Cell(name)
    for shape in shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    cell.freeze()
    return cell


class EnteringTest(unittest.TestCase):
    """Where the devices' currents enter their nets."""

    def test_a_mosfets_current_enters_at_its_source_and_drain(self) -> None:
        cell, package = drawn_inverter()
        found = entering(cell, package, TECH, through_inverter(MA)).amperes
        region_of = regions(list(cell.shapes))
        by_net: dict[str, float] = {}
        for region, amperes in found.items():
            net = cell.shapes[region].net
            by_net[net] = by_net.get(net, 0.0) + float(amperes)
            self.assertEqual(region_of[region], region)
        self.assertAlmostEqual(by_net["vdd"], -MA)
        self.assertAlmostEqual(by_net["vss"], MA)
        self.assertAlmostEqual(by_net["y"], 0.0)

    def test_a_resistors_current_enters_at_its_heads(self) -> None:
        block = resistor(units.um(5), GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.resistors(TECH, [("R1", device.pdk_resistor)], ())
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        currents = {"R1": {"a": MA, "b": -MA, "body": 0.0}}
        found = entering(cell, block.package, TECH, currents).amperes
        heads = {cell.shapes[region].net: [] for region in found}
        for region, amperes in found.items():
            heads[cell.shapes[region].net].append(amperes / MA)
        self.assertEqual(sorted(heads["a"]), [-0.5, -0.5])
        self.assertEqual(sorted(heads["b"]), [0.5, 0.5])

    def test_a_resistor_without_strips(self) -> None:
        """A resistor that draws current where the cell has none of its
        strips fails, rather than losing its current; one that draws none
        doesn't."""
        block = resistor(units.um(5), GF180)
        cell = Cell(block.name)
        with self.assertRaisesRegex(
            ElectromigrationError,
            "R1, a resistor between a and b, draws current, and the cell has "
            "none of its strips",
        ):
            entering(cell, block.package, TECH, {"R1": {"a": MA, "b": -MA}})
        quiet = entering(cell, block.package, TECH, {"R1": {"a": 0.0, "b": 0.0}})
        self.assertEqual(quiet.amperes, {})

    def test_a_mosfets_gate_and_bulk(self) -> None:
        """A gate's current enters the poly over its fingers' channels, and
        a bulk's the tap of its net nearest each finger: the inverter's
        PMOS's the n-well's tap, vdd's, and its NMOS's vss's."""
        cell, package = drawn_inverter()
        shapes = list(cell.shapes)
        currents = {
            "MP": {"d": 0.0, "g": 2 * MA, "s": 0.0, "b": 3 * MA},
            "MN": {"d": 0.0, "g": 5 * MA, "s": 0.0, "b": 7 * MA},
        }
        found = entering(cell, package, TECH, currents).amperes
        by: dict[tuple[str, str], float] = {}
        for region, amperes in found.items():
            key = (shapes[region].net, shapes[region].layer)
            by[key] = by.get(key, 0.0) + float(amperes) / MA
        self.assertAlmostEqual(by[("a", "poly")], -7)
        self.assertAlmostEqual(by[("vdd", "tap")], -3)
        self.assertAlmostEqual(by[("vss", "tap")], -7)

    def test_a_gate_enters_over_its_whole_channel(self) -> None:
        """Where poly is meshed, a gate's current enters over its finger's
        whole channel, whichever of the poly's shapes over it a face names:
        the inverter's gates drawn each in two rectangles that meet halfway
        along their channels have the faces that they have drawn whole."""
        cell, package = drawn_inverter()
        channels = [f.channel for f in fingers.fingers(cell, package)]

        def faces(drawn: Cell) -> list[Rect]:
            found = inlets_of(Flat.of(drawn, package), package, TECH, poly=True)
            return sorted(
                (face.rect for face in found.faces if face.layer == "poly"),
                key=lambda r: (r.x0, r.y0),
            )

        split = Cell(cell.name)
        for shape in cell.shapes:
            over = [
                c for c in channels if shape.layer == "poly" and shape.rect.overlaps(c)
            ]
            if not over:
                split.add(shape.layer, shape.rect, shape.net)
                continue
            r = shape.rect
            if over[0].height >= over[0].width:
                middle = over[0].cy
                split.add("poly", Rect(r.x0, r.y0, r.x1, middle), shape.net)
                split.add("poly", Rect(r.x0, middle, r.x1, r.y1), shape.net)
            else:
                middle = over[0].cx
                split.add("poly", Rect(r.x0, r.y0, middle, r.y1), shape.net)
                split.add("poly", Rect(middle, r.y0, r.x1, r.y1), shape.net)
        whole = faces(cell)
        self.assertEqual(whole, sorted(channels, key=lambda r: (r.x0, r.y0)))
        self.assertEqual(faces(split), whole)

    def test_a_head_that_its_model_holds(self) -> None:
        """With `held_heads`, a resistor's ends enter over the whole of a
        head that its class's model holds, which `Inlets.held` names; by
        default, as the poly checks take it, where its body meets it."""
        block = resistor(units.um(5), GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.resistors(TECH, [("R1", device.pdk_resistor)], ())
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        flat = Flat.of(cell, block.package)
        heads = sorted(
            s.rect for s in cell.shapes if s.layer == "poly" and s.net in ("a", "b")
        )
        held = inlets_of(flat, block.package, TECH, poly=True, held_heads=True)
        faces = {f.key: f.rect for f in held.faces}
        self.assertEqual(sorted(faces[k] for k in held.held), heads)
        edge = inlets_of(flat, block.package, TECH, poly=True)
        self.assertEqual(edge.held, frozenset())
        self.assertTrue(all(min(f.rect.width, f.rect.height) == 1 for f in edge.faces))

    def test_where_each_terminal_enters(self) -> None:
        """Each inlet's entry, in their order: a finger's channel for its
        source, drain, gate and bulk, the poly over it; a resistor's ends
        at its strips' edges with their heads, its body over the strip."""
        cell, package = drawn_inverter()
        shapes = list(cell.shapes)
        found = inlets_of(Flat.of(cell, package), package, TECH)
        self.assertEqual(len(found.entries), len(found.inlets))
        channels = [s.rect for s in shapes if s.layer == "poly" and s.net == "a"]
        for (_, terminal, _, _, _), entry in zip(found.inlets, found.entries):
            with self.subTest(terminal=terminal):
                self.assertTrue(any(c.contains(entry) for c in channels), entry)
        block = resistor(units.um(5), GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.resistors(TECH, [("R1", device.pdk_resistor)], ())
        strip = Cell(block.name)
        for shape in drawing.shapes:
            strip.add(shape.layer, shape.rect, shape.net)
        found = inlets_of(Flat.of(strip, block.package), block.package, TECH)
        bodies = [s.rect for s in drawing.shapes if not s.net]
        for (_, terminal, _, _, _), entry in zip(found.inlets, found.entries):
            with self.subTest(terminal=terminal):
                if terminal == "body":
                    self.assertIn(entry, bodies)
                else:
                    self.assertEqual(min(entry.width, entry.height), 1)
                    self.assertTrue(any(b.touches(entry) for b in bodies))

    def test_a_resistors_body_current_enters_at_the_nearest_tap(self) -> None:
        """A resistor's body current, over an activity the charge of its
        capacitance to the well, enters the tap of its body's net nearest
        each strip, shared by its strips; a farther tap gets none."""
        block = resistor(units.um(5), GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.resistors(TECH, [("R1", device.pdk_resistor)], ())
        cell = Cell(block.name)
        # The strips without the drawing's own taps, so that the two below
        # are the body's only ones.
        for shape in drawing.shapes:
            if shape.layer != "tap":
                cell.add(shape.layer, shape.rect, shape.net)
        box = Rect.bounding(shape.rect for shape in drawing.shapes)
        near = len(cell.shapes)
        cell.add("tap", Rect(box.x0, box.y1 + 1000, box.x1, box.y1 + 1500), "vss")
        far = len(cell.shapes)
        cell.add("tap", Rect(box.x0, box.y1 + 50000, box.x1, box.y1 + 50500), "vss")
        currents = {"R1": {"a": MA, "b": -3 * MA, "body": 2 * MA}}
        found = entering(cell, block.package, TECH, currents).amperes
        region_of = regions(list(cell.shapes))
        self.assertAlmostEqual(float(found[region_of[near]]) / MA, -2)
        self.assertNotIn(region_of[far], found)

    def test_a_capacitors_current_enters_where_its_plates_face(self) -> None:
        """A capacitor's current enters its plates over the area where they
        face each other, its top plate's and its bottom plate's under it,
        shared by its top plates' areas: its multipliers', which share one
        bottom plate, half each."""
        block = capacitor(NoParameters(), GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.capacitor(TECH, "C1", device.pdk_capacitor)
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        currents = {"C1": {"a": MA, "b": -MA}}
        found = entering(cell, block.package, TECH, currents)
        # Its two top plates on capm, of a, and the one bottom plate on m4,
        # of b, under each.
        tops = [k for k, s in enumerate(cell.shapes) if s.layer == "capm"]
        self.assertEqual(len(tops), 2)
        faces = plates(list(cell.shapes), TECH)
        self.assertEqual([top.key for top, _ in faces], tops)
        (bottom,) = {cell.shapes[face.plate] for _, face in faces}
        self.assertEqual((bottom.layer, bottom.net), ("m4", "b"))
        under = [face.key for _, face in faces]
        self.assertEqual(under, [len(cell.shapes) + k for k in tops])
        self.assertEqual(
            {key: round(float(a) / MA, 9) for key, a in found.amperes.items()},
            {tops[0]: -0.5, tops[1]: -0.5, under[0]: 0.5, under[1]: 0.5},
        )
        # Over a period, it is held where its plates' metal carries it to
        # their cuts and pins: both plates' nets carry it.
        for terminal in drawing.terminals:
            cell.pin(terminal.shape.net, terminal.shape.layer, terminal.shape.rect)
        times = np.linspace(0, 1e-9, 5)
        swing = np.array([0.0, 1.0, 0.0, -1.0, 0.0]) * MA
        report, problems = measure(
            cell,
            block.package,
            TECH,
            125,
            {At("charging", TT): Waveforms(times, {"C1": {"a": swing, "b": -swing}})},
        )
        self.assertEqual(problems, [])
        carried = {net.net: net.amperes / MA for net in report.nets}
        self.assertEqual(set(carried), {"a", "b"})
        self.assertAlmostEqual(carried["a"], 0.5)
        layers = {(net.net, m.layer) for net in report.nets for m in net.layers}
        self.assertIn(("a", "capm_via"), layers)
        self.assertIn(("b", "m4"), layers)

    def test_two_capacitors_on_one_bottom_plate(self) -> None:
        """Two capacitors of different top plates' nets that share a bottom
        plate let each its bottom plate's current in under its own top
        plate, not under both."""
        block = two_capacitors(NoParameters(), GF180)
        cell = Cell(block.name)
        cell.add("m4", Rect(0, 0, 30000, 14000), "b")
        first = len(cell.shapes)
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a1")
        second = len(cell.shapes)
        cell.add("capm", Rect(16000, 2000, 26000, 12000), "a2")
        found = entering(
            cell,
            block.package,
            TECH,
            {"C1": {"a": MA, "b": -MA}, "C2": {"a": 2 * MA, "b": -2 * MA}},
        )
        n = len(cell.shapes)
        self.assertEqual(
            {key: round(float(a) / MA, 9) for key, a in found.amperes.items()},
            {first: -1.0, second: -2.0, n + first: 1.0, n + second: 2.0},
        )
        built = networks(cell, TECH)
        self.assertEqual(set(built["b"].contacts), {n + first, n + second})

    def test_what_a_capacitors_plates_refuse(self) -> None:
        """A top plate over bottom plates of two nets, and plates that the
        module's capacitors on their nets don't have as many of, fail."""
        block = capacitor(NoParameters(), GF180)
        cell = Cell(block.name)
        cell.add("m4", Rect(0, 0, 6000, 14000), "b")
        cell.add("m4", Rect(6000, 0, 14000, 14000), "c")
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a")
        with self.assertRaisesRegex(
            ElectromigrationError,
            r"the capacitor's top plate of a at .* is over b and c m4 of a net, "
            "its bottom plate, not one",
        ):
            plates(list(cell.shapes), TECH)
        # One top plate, where C1 has two multipliers.
        cell = Cell(block.name)
        cell.add("m4", Rect(0, 0, 14000, 14000), "b")
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a")
        with self.assertRaisesRegex(
            ElectromigrationError,
            "the cell has 1 capacitor top plates of a over bottom plates of b, "
            r"where the module's capacitors on them \(C1\) have 2",
        ):
            inlets(cell, block.package, TECH)

    def test_a_passive_that_draws_less_than_a_picoampere(self) -> None:
        """A resistor or a capacitor that draws less than 1 pA at every
        time draws none, where it has its strips or its plates too: a
        capacitor at a DC state carries the simulator's rounding, which
        differs at each capacitor corner. One that draws 1 pA, at a DC state
        or at any time of a period, draws it, shared by its two top plates,
        out of the capacitor into a and into it from b."""
        block = capacitor(NoParameters(), GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.capacitor(TECH, "C1", device.pdk_capacitor)
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        tops = [k for k, s in enumerate(cell.shapes) if s.layer == "capm"]
        bottoms = [len(cell.shapes) + k for k in tops]
        quiet = entering(cell, block.package, TECH, {"C1": {"a": 3e-13, "b": -3e-13}})
        self.assertEqual(quiet.amperes, {})
        times = np.linspace(0, 1e-9, 3)
        low = np.array([0.0, 5e-13, -5e-13])
        quiet = entering(
            cell,
            block.package,
            TECH,
            Waveforms(times, {"C1": {"a": low, "b": -low}}),
        )
        self.assertEqual(quiet.amperes, {})
        steady = entering(cell, block.package, TECH, {"C1": {"a": 1e-12, "b": -1e-12}})
        self.assertEqual(set(steady.amperes), {*tops, *bottoms})
        for top, bottom in zip(tops, bottoms):
            self.assertAlmostEqual(float(steady.amperes[top]), -5e-13, delta=1e-24)
            self.assertAlmostEqual(float(steady.amperes[bottom]), 5e-13, delta=1e-24)
        pulse = np.array([0.0, 2e-12, 0.0])
        drawn = entering(
            cell,
            block.package,
            TECH,
            Waveforms(times, {"C1": {"a": pulse, "b": -pulse}}),
        )
        self.assertEqual(set(drawn.amperes), {*tops, *bottoms})
        for top, bottom in zip(tops, bottoms):
            np.testing.assert_allclose(drawn.amperes[top], -pulse / 2)
            np.testing.assert_allclose(drawn.amperes[bottom], pulse / 2)

    def test_what_the_floor_leaves_out(self) -> None:
        """What a passive that draws less than 1 pA at every time would let
        in is kept apart, by its size, region by region, at a DC state and
        at each time of a period, which the balance tolerates: C2's 0.4 pA,
        out of b under its top plate and into its top plate from a2; C1's
        1.2 pA is let in, and leaves nothing out."""
        cell, package = drawn_capacitors()
        n = len(cell.shapes)
        first, second = 1, 2
        steady = entering(
            cell,
            package,
            TECH,
            {"C1": {"a": 1.2e-12, "b": -1.2e-12}, "C2": {"a": -4e-13, "b": 4e-13}},
        )
        self.assertEqual(set(steady.amperes), {first, n + first})
        self.assertAlmostEqual(float(steady.amperes[n + first]), 1.2e-12, delta=1e-24)
        self.assertEqual(set(steady.left_out), {second, n + second})
        for region in (second, n + second):
            self.assertAlmostEqual(float(steady.left_out[region]), 4e-13, delta=1e-24)
        times = np.linspace(0, 1e-9, 3)
        low = np.array([0.0, 4e-13, -3e-13])
        pulsed = entering(
            cell,
            package,
            TECH,
            Waveforms(
                times,
                {"C1": {"a": 3 * low, "b": -3 * low}, "C2": {"a": low, "b": -low}},
            ),
        )
        self.assertEqual(set(pulsed.amperes), {first, n + first})
        self.assertEqual(set(pulsed.left_out), {second, n + second})
        for region in (second, n + second):
            np.testing.assert_allclose(pulsed.left_out[region], np.abs(low))
        # Every passive drawing 1 pA or more, nothing is left out.
        drawn = entering(
            cell,
            package,
            TECH,
            {"C1": {"a": 1.2e-12, "b": -1.2e-12}, "C2": {"a": -2e-12, "b": 2e-12}},
        )
        self.assertEqual(drawn.left_out, {})

    def test_a_current_that_isnt_finite_where_the_check_reads_it(self) -> None:
        """A current that isn't finite fails where the check reads it, as a
        MOSFET's drain's, and refuses nothing where it doesn't, as the
        inverter's bulks' without the cell's taps, whose current enters
        nowhere in the cell."""
        cell, package = drawn_inverter()
        untapped = _drawing(cell.name, [s for s in cell.shapes if s.layer != "tap"])
        currents = through_inverter(MA)
        currents["MN"]["b"] = math.nan
        currents["MP"]["b"] = math.inf
        found = entering(untapped, package, TECH, currents)
        self.assertEqual(
            {k: round(float(a) / MA, 9) for k, a in found.amperes.items()},
            {
                k: round(float(a) / MA, 9)
                for k, a in entering(
                    untapped, package, TECH, through_inverter(MA)
                ).amperes.items()
            },
        )
        currents["MN"]["d"] = math.nan
        with self.assertRaisesRegex(
            ElectromigrationError,
            "MN's current into its d is nan, not a finite current",
        ):
            entering(untapped, package, TECH, currents)
        with self.assertRaisesRegex(
            ElectromigrationError,
            "MN's current into its b is nan, not a finite current",
        ):
            entering(cell, package, TECH, {"MN": {"b": math.nan}})

    def test_a_capacitor_without_plates(self) -> None:
        """A capacitor that draws current where the cell has none of its
        plates fails, rather than losing its current; one that draws none,
        as at a DC state, doesn't."""
        block = capacitor(NoParameters(), GF180)
        cell = Cell(block.name)
        with self.assertRaisesRegex(
            ElectromigrationError,
            "C1, a capacitor between a and b, draws current, and the cell has "
            "none of its plates",
        ):
            entering(cell, block.package, TECH, {"C1": {"a": MA, "b": -MA}})
        quiet = entering(cell, block.package, TECH, {"C1": {"a": 0.0, "b": 0.0}})
        self.assertEqual(quiet.amperes, {})

    def test_another_kind_that_draws_current(self) -> None:
        """A device of a kind whose current the check doesn't let in, an
        ideal element, which no module that a layout draws has, fails where
        it draws current, rather than losing it."""
        cell, package = drawn_inverter()
        found = inlets(cell, package, TECH)
        kinds = dict(found.kinds, R9="ideal_resistor")
        with self.assertRaisesRegex(
            ElectromigrationError,
            "R9, a ideal_resistor, draws current, and the check knows only how "
            "MOSFETs', resistors', capacitors' and diodes' enters their nets",
        ):
            Inlets(found.inlets, kinds, found.passives, found.drawn).entering(
                {"R9": {"a": MA, "b": -MA}}
            )

    def test_a_resistor_and_a_capacitor_in_a_child(self) -> None:
        """A child's resistor whose ends its parent ties to one net lets its
        current in at each end's head, not both at one; a child's
        capacitor at its plates, on the parent's nets."""
        block = passives_parent(NoParameters(), GF180)
        child_r = block.blocks["X1"]
        (r,) = child_r.module.netlist.devices
        child_c = block.blocks["X2"]
        (c,) = child_c.module.netlist.devices
        parent = Cell(block.name)
        parent.place(
            "X1",
            _drawing(
                child_r.name,
                passives.resistors(TECH, [("R1", r.pdk_resistor)], ()).shapes,
            ),
        )
        x2 = parent.place(
            "X2",
            _drawing(
                child_c.name, passives.capacitor(TECH, "C1", c.pdk_capacitor).shapes
            ),
        )
        x2.move(40000, 0)
        parent.freeze()
        found = entering(
            parent,
            block.package,
            TECH,
            {
                "XX1.R1": {"a": MA, "b": -MA, "body": 0.0},
                "XX2.C1": {"a": 2 * MA, "b": -2 * MA},
            },
        )
        flat = Flat.of(parent, block.package)
        shapes = flat.cell.shapes
        heads = sorted(
            round(float(a) / MA, 9)
            for k, a in found.amperes.items()
            if k < len(shapes) and shapes[k].net == "n"
        )
        self.assertEqual(heads, [-0.5, -0.5, 0.5, 0.5])
        tops = sum(
            float(a)
            for k, a in found.amperes.items()
            if k < len(shapes) and shapes[k].layer == "capm"
        )
        self.assertAlmostEqual(tops / MA, -2)
        self.assertEqual(
            {
                shapes[k].net
                for k in found.amperes
                if k < len(shapes) and shapes[k].layer == "capm"
            },
            {"t"},
        )

    def test_a_placed_fingers_current_enters_its_own_diffusion(self) -> None:
        """A placed block's finger lets its source's current into its own
        cell's diffusion beside its channel, the one by which its source's
        net is recognised (`Finger.source_diffusion`), though the parent
        draws diffusion of the same net beside the channel too, apart from
        it and first among the shapes flat."""
        core = GF180.device_class("core")
        inner = Netlist()
        inner.add("MA", core.nmos(w=400, l=500), d="y", g="a", s="vss", b="vss")
        child = inner.build("one", [inout(net) for net in inner.nets])
        outer = Netlist()
        outer.add("X1", child, a="a", y="y", vss="vss")
        parent = outer.build("two", [inout(net) for net in outer.nets])
        drawn = Cell(child.name)
        drawn.add("diff", Rect(0, 0, 600, 150), "vss")
        drawn.add("diff", Rect(600, 0, 1100, 400))
        drawn.add("diff", Rect(1100, 0, 1700, 400), "y")
        drawn.add("poly", Rect(600, -300, 1100, 700), "a")
        drawn.freeze()
        cell = Cell(parent.name)
        # Beside the channel's left edge above the child's own source
        # diffusion, and apart from it.
        cell.add("diff", Rect(0, 250, 600, 400), "vss")
        cell.place("X1", drawn)
        cell.freeze()
        found = entering(
            cell, parent.package, TECH, {"XX1.MA": {"s": MA, "d": -MA}}
        ).amperes
        shapes = Flat.of(cell, parent.package).cell.shapes
        fed = {(shapes[k].rect, round(float(a) / MA, 9)) for k, a in found.items() if a}
        self.assertEqual(
            fed, {(Rect(0, 0, 600, 150), -1.0), (Rect(1100, 0, 1700, 400), 1.0)}
        )

    def test_a_diodes_current_enters_at_its_diffusion_and_its_tap(self) -> None:
        """An N+ diode's current enters its cathode's net at its diffusion,
        and its anode's, the substrate's, at its tap; in a child's cell, at
        the parent's nets. Where the cell has no diffusion of it, one that
        draws current fails."""
        block = diode_parent(NoParameters(), GF180)
        child = block.blocks["X1"]
        (d,) = child.module.netlist.devices
        drawing = passives.diode(TECH, "D1", d.pdk_diode)
        parent = Cell(block.name)
        parent.place("X1", _drawing(child.name, drawing.shapes))
        parent.freeze()
        found = entering(parent, block.package, TECH, {"XX1.D1": {"a": MA, "c": -MA}})
        shapes = Flat.of(parent, block.package).cell.shapes
        by_layer = {
            (shapes[k].layer, shapes[k].net): round(float(a) / MA, 9)
            for k, a in found.amperes.items()
        }
        self.assertEqual(by_layer, {("tap", "vss"): -1.0, ("diff", "g"): 1.0})
        own = diode(NoParameters(), GF180)
        with self.assertRaisesRegex(
            ElectromigrationError,
            "D1, a diode from vss to g, draws current, and the cell has none of "
            "its diffusions",
        ):
            entering(Cell(own.name), own.package, TECH, {"D1": {"a": MA, "c": -MA}})

    def test_complementary_diodes_and_wells_of_their_own(self) -> None:
        """Diodes of one size on one net each let their current in at their
        own diffusion: an N+ diode's and a P+ diode's, which share their
        marker, by their implants, and two P+ diodes' to two wells, on
        vdd1 and vdd2, by their wells' taps; each other terminal at the tap
        of its own well or of the substrate."""
        block = protection(NoParameters(), GF180)
        devices = {d.name: d for d in block.module.netlist.devices}
        cell = Cell(block.name)
        x = 0
        for name in ("D1", "D2", "D3"):
            drawing = passives.diode(TECH, name, devices[name].pdk_diode)
            box = drawing.bbox
            for shape in drawing.shapes:
                cell.add(shape.layer, shape.rect.moved(x - box.x0, 0), shape.net)
            x += box.width + 5000
        cell.freeze()
        currents = {
            "D1": {"a": 3 * MA, "c": -3 * MA},
            "D2": {"a": MA, "c": -MA},
            "D3": {"a": 2 * MA, "c": -2 * MA},
        }
        found = entering(cell, block.package, TECH, currents).amperes
        by_shape = {
            (
                cell.shapes[k].layer,
                cell.shapes[k].net,
                cell.shapes[k].rect.x0 // 1000,
            ): (round(float(a) / MA, 9))
            for k, a in found.items()
        }
        diffusions = {
            net: sorted(
                (key[2], value)
                for key, value in by_shape.items()
                if key[:2] == ("diff", net)
            )
            for net in ("g",)
        }
        # Into g: 3 mA from D1's cathode, out of g 1 and 2 mA into the P+
        # diodes' anodes, each at its own diffusion, left to right.
        self.assertEqual([value for _, value in diffusions["g"]], [3.0, -1.0, -2.0])
        taps = {key[1]: value for key, value in by_shape.items() if key[0] == "tap"}
        self.assertEqual(taps, {"vss": -3.0, "vdd1": 1.0, "vdd2": 2.0})

    def test_a_period_outside_the_transient(self) -> None:
        times = np.array([0.0, 1e-9, 2e-9])
        currents = {"M1": {"d": np.zeros(3)}}
        found = Waveforms.over(times, currents, 1e-9, 2e-9)
        self.assertEqual(found.times.tolist(), [1e-9, 2e-9])
        for start, stop in ((-1e-9, 2e-9), (1e-9, 3e-9), (2e-9, 2e-9)):
            with self.subTest(start=start, stop=stop):
                with self.assertRaisesRegex(
                    ElectromigrationError,
                    "isn't within the transient's 0 s to 2e-09 s",
                ):
                    Waveforms.over(times, currents, start, stop)


class PartsTest(unittest.TestCase):
    """What the check reads of the currents, and how it finds where they
    enter."""

    def test_where_the_check_takes_currents(self) -> None:
        self.assertEqual(At("midway", TT).describe(), f"midway at {TT}")
        self.assertEqual(At("midway", "").describe(), "midway")

    def test_a_period_interpolated_at_its_start(self) -> None:
        """The period's currents from its start, each interpolated there,
        to the transient's last time."""
        found = Waveforms.over(
            np.array([0.0, 1.0, 2.0]),
            {"M1": {"d": np.array([0.0, 2.0, 4.0]), "s": np.array([1.0, 1.0, -1.0])}},
            0.5,
            2.0,
        )
        self.assertEqual(found.times.tolist(), [0.5, 1.0, 2.0])
        self.assertEqual(found.currents["M1"]["d"].tolist(), [1.0, 2.0, 4.0])
        self.assertEqual(found.currents["M1"]["s"].tolist(), [1.0, 1.0, -1.0])

    def test_what_enters_at_a_state_and_over_a_period(self) -> None:
        """At a DC state, a number for each region, and over a period, one
        at each of its times, with the sum of the sizes of the devices'
        currents into each: the inverter's regions each one device's."""
        cell, package = drawn_inverter()
        steady = entering(cell, package, TECH, through_inverter(MA))
        self.assertIsNone(steady.times)
        self.assertEqual(set(steady.amperes), set(steady.gross))
        for region, amperes in steady.amperes.items():
            self.assertAlmostEqual(float(steady.gross[region]), abs(float(amperes)))
        times = np.array([0.0, 1e-9])
        pulsed = entering(
            cell,
            package,
            TECH,
            Waveforms(
                times,
                {
                    device: {k: np.array([0.0, a]) for k, a in terminals.items()}
                    for device, terminals in through_inverter(MA).items()
                },
            ),
        )
        self.assertIs(pulsed.times, times)
        for region, amperes in steady.amperes.items():
            np.testing.assert_allclose(pulsed.amperes[region], [0.0, amperes])

    def test_what_draws_current(self) -> None:
        """Any of a device's currents of 1 pA or more, either way, at any
        time; less is none."""
        self.assertTrue(_draws([0.0, 1e-12]))
        self.assertTrue(_draws([np.array([0.0, -1e-12, 0.0])]))
        self.assertFalse(_draws([9.99e-13, np.array([0.0, -9.99e-13])]))
        self.assertFalse(_draws([]))


def _bare(name: str = "top") -> tuple[Cell, circuit_pb2.Package]:
    """An open cell, and a circuit of its module, of no devices yet."""
    package = circuit_pb2.Package(top=name)
    package.modules.add(name=name).netlist.SetInParent()
    return Cell(name), package


def _strip(cell: Cell, x: int, nets: tuple[str, str]) -> None:
    """A resistor strip at `x`: a body 1 by 5 um, a head of poly of each of
    `nets` below and above it."""
    cell.add("resistor", Rect(x, 0, x + 1000, 5000))
    cell.add("poly", Rect(x, -1000, x + 1000, 0), nets[0])
    cell.add("poly", Rect(x, 5000, x + 1000, 6000), nets[1])


def _resistor(
    package: circuit_pb2.Package, name: str, nets: tuple[str, str], multiplier: int
) -> None:
    device = package.modules[0].netlist.devices.add(name=name).pdk_resistor
    device.a, device.b, device.body = nets[0], nets[1], "bulk"
    device.multiplier, device.device_class = multiplier, "poly_high"


def _finger(cell: Cell, package: circuit_pb2.Package) -> None:
    """A MOSFET of one finger, 0.1 by 0.4 um, its gate of g, and its
    circuit."""
    cell.add("diff", Rect(0, 0, 100, 400), "s")
    cell.add("diff", Rect(100, 0, 200, 400))
    cell.add("diff", Rect(200, 0, 300, 400), "d")
    cell.add("poly", Rect(100, -100, 200, 500), "g")
    mosfet = package.modules[0].netlist.devices.add(name="M1").mosfet
    mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "g", "s", "vss"
    mosfet.polarity = circuit_pb2.NMOS
    mosfet.finger_width_nm, mosfet.length_nm = 400, 100
    mosfet.fingers = mosfet.multiplier = 1


def _inlets(given: Sequence[object]) -> Sequence[object]:
    """The binding's inlets of `given`, its arguments but the flags and
    the error's class, without poly or held heads."""
    shapes, paths, walk, package, ends, found, refused, rules, holds, junctions = given
    return _network.inlets(
        shapes,
        paths,
        walk,
        package,
        ends,
        found,
        refused,
        rules,
        holds,
        junctions,
        False,
        False,
        ElectromigrationError,
    )[0]


class ReadAsTheirsTest(unittest.TestCase):
    """The crate reads what the Python's `inlets_of` read, at its point:
    the caller's flat geometry, its `Tech`'s rules, and the names only
    where the Python read them."""

    def test_strips_of_nets_that_join_alike(self) -> None:
        """Strips between a and "b\\0c" and between "a\\0b" and c are of
        two pairs of nets, as the Python's frozensets keep them: each
        resistor's own, its count held to its own strips."""
        cell, package = _bare()
        for i, nets in enumerate((("a", "b\x00c"), ("a\x00b", "c"))):
            _strip(cell, 4000 * i, nets)
            _resistor(package, f"R{i}", nets, 2 if i == 0 else 1)
        with self.assertRaisesRegex(
            ElectromigrationError,
            "^the cell has 1 resistor strips between a and b\x00c, where the "
            "module's resistors on them \\(R0\\) have 2$",
        ):
            inlets_of(Flat.of(cell, package), package, TECH)
        package.modules[0].netlist.devices[0].pdk_resistor.multiplier = 1
        found = inlets_of(Flat.of(cell, package), package, TECH)
        self.assertEqual(
            sorted((d, t) for d, t, _, _, _ in found.inlets),
            [("R0", "a"), ("R0", "b"), ("R1", "a"), ("R1", "b")],
        )

    def test_poly_over_a_million_squares(self) -> None:
        """Seventeen shapes of poly, each over 2^20 squares of 2 um, are
        no limit: a cell of no MOSFET lets nothing in; and a gate's current
        enters the first poly over its channel by index, a wide one or
        not."""
        cell, package = _bare()
        for _ in range(17):
            cell.add("poly", Rect(0, 0, 2000 * 1023, 2000 * 1023), "gate")
        self.assertEqual(inlets_of(Flat.of(cell, package), package, TECH).inlets, [])
        cell, package = _bare()
        cell.add("poly", Rect(-(10**7), -(10**7), 10**7, 10**7), "g")
        _finger(cell, package)
        found = inlets_of(Flat.of(cell, package), package, TECH, poly=True)
        (gate,) = (face for face in found.faces if face.layer == "poly")
        self.assertEqual(gate.plate, 0)
        cell, package = _bare()
        _finger(cell, package)
        cell.add("poly", Rect(-(10**7), -(10**7), 10**7, 10**7), "g")
        found = inlets_of(Flat.of(cell, package), package, TECH, poly=True)
        (gate,) = (face for face in found.faces if face.layer == "poly")
        self.assertEqual(gate.plate, 3)

    def test_what_the_python_never_read_raises_nothing_before_it(self) -> None:
        """A shape that the inlets don't read stops none of what they
        raise before it: a resistor body without heads beside metal of
        another source; a missing finger beside metal on a net that isn't
        text, which raises only where the strips are found."""
        cell, package = _bare()
        cell.add("m1", Rect(0, 0, 500, 500), "a", source=99)
        self.assertEqual(inlets_of(Flat.of(cell, package), package, TECH).inlets, [])
        cell.add("resistor", Rect(0, 0, 500, 500))
        with self.assertRaisesRegex(ElectromigrationError, "^the resistor body at "):
            inlets_of(Flat.of(cell, package), package, TECH)
        cell, package = _bare()
        cell.add("m1", Rect(-1, -1, 1, 1), "n\ud800")
        with self.assertRaises(UnicodeEncodeError):
            inlets_of(Flat.of(cell, package), package, TECH)
        bare, package = _bare()
        bare.add("m1", Rect(-1, -1, 1, 1), "n\ud800")
        package.modules[0].netlist.devices.add(name="M1").mosfet.fingers = 1
        package.modules[0].netlist.devices[0].mosfet.multiplier = 1
        with self.assertRaises(fingers.FingerError):
            inlets_of(Flat.of(bare, package), package, TECH)

    def test_what_the_caller_captured(self) -> None:
        """The cell as its `Flat` read it, not as drawn since; and the
        rules as its `Tech` read them, not its descriptor's since."""
        cell, package = _bare()
        flat = Flat.of(cell, package)
        cell.add("resistor", Rect(0, 0, 100, 500))
        self.assertEqual(inlets_of(flat, package, TECH).inlets, [])
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(TECH.pdk.descriptor)
        tech = Tech(dataclasses.replace(GF180, descriptor=descriptor))
        descriptor.ClearField("layout")
        cell, package = _bare()
        cell.add("resistor", Rect(0, 0, 10, 10))
        with self.assertRaisesRegex(ElectromigrationError, "^the resistor body at "):
            inlets_of(Flat.of(cell, package), package, tech)
        # A finger drawn after `Flat.of`: its diffusion is no shape of the
        # flat cell, whose region the Python looked up first, its source's.
        cell, package = _bare()
        flat = Flat.of(cell, package)
        _finger(cell, package)
        with self.assertRaises(KeyError) as raised:
            inlets_of(flat, package, TECH)
        self.assertEqual(raised.exception.args, (0,))

    def test_the_binding_reads_exact_types_and_runs_no_python(self) -> None:
        """What the binding is given is read by its exact type, before
        anything is read of it: a list's or a dict's subclass is refused
        unread, its methods never run."""
        ran: list[str] = []

        class Listed(list):
            def __iter__(self):  # noqa: ANN204
                ran.append("__iter__")
                return super().__iter__()

        class Keyed(dict):
            def __getitem__(self, key):  # noqa: ANN001, ANN204
                ran.append("__getitem__")
                return super().__getitem__(key)

        cell, package = _bare()
        flat = Flat.of(cell, package)
        given = [
            [],
            [],
            [("", cell.name)],
            package.SerializeToString(),
            {},
            [],
            None,
            TECH.rules.SerializeToString(),
            [],
            [],
        ]
        self.assertEqual(_inlets(given), [])
        for k, (wrong, kind) in {
            0: (Listed(), "a list"),
            1: (Listed(), "a list"),
            4: (Keyed(), "a dict"),
            3: (bytearray(), "bytes"),
            6: ("no", "an exception or None"),
        }.items():
            with self.subTest(k):
                refused = list(given)
                refused[k] = wrong
                with self.assertRaisesRegex(TypeError, f"must be {kind}, not"):
                    _inlets(refused)
        self.assertEqual(ran, [])
        del flat


if __name__ == "__main__":
    unittest.main()
