"""Tests electromigration.py: the network that it builds from a cell's
shapes and the currents that it splits over them, on cells of its own on
gf180mcuD; where the devices' currents enter their nets; the report and
what fails it; how it finds a use's lifetime and a target's opt-out; and a
DC state simulated in process and through the pool's bench."""

from __future__ import annotations

import unittest
from collections.abc import Mapping

import numpy as np

from ic.ledare import units, units_pb2
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import electromigration as em
from ic.ledare.layout import passives, verification_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration_test_pb2 import Bare, Lifetime, Nested, Twice
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.inverter_case import draw_inverter
from ic.ledare.layout.layout import Layout, layout
from ic.ledare.layout.tech import Tech
from ic.ledare.parameters_pb2 import Electromigration
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ic.ledare.spec import preparation
from ic.ledare.spec.bench import use
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, operating_point

_GF180 = pdk_lib.load("gf180mcuD")
_TECH = Tech(_GF180)
_MA = 1e-3


def _contacted(cell: Cell, net: str, rect: Rect, implant: str = "nplus") -> None:
    """Diffusion of `net` over `rect`, in its implant, with one contact at
    its middle."""
    cell.add("diff", rect, net)
    cell.add(implant, rect.grown(200))
    cell.add("contact", Rect.centered(rect.cx, rect.cy, 220, 220), net)


def _pin_exit(network: em.Network, which: str = "middle") -> em.Exit:
    """Pin 1's exit at its middle or one of its ends."""
    (pin,) = network.pins
    return next(exit for exit in pin if which in exit.name)


def _cut_currents(network: em.Network, flow: np.ndarray, layer: str) -> list[float]:
    """The currents of `layer`'s cuts, in mA, largest first."""
    return sorted(
        (
            abs(float(i)) / _MA
            for cut, i in zip(network.cuts, flow)
            if cut.layer == layer
        ),
        reverse=True,
    )


def _sections(
    network: em.Network, flow: np.ndarray, layer: str
) -> list[tuple[em.Section, float]]:
    """`layer`'s cross-sections and their figures, in mA per um."""
    return [
        (section, abs(float(amperes)) * 1e6 / section.length_nm)
        for section, amperes in zip(network.sections, em.through(network, flow))
        if section.layer == layer
    ]


def _worst(network: em.Network, flow: np.ndarray, layer: str) -> float:
    """The worst cross-section's figure of `layer`, in mA per um."""
    return max(figure for _, figure in _sections(network, flow, layer))


def _wire(cell: Cell, rects: list[Rect], pins: list[Rect], net: str = "a") -> None:
    """m1 shapes of `net` over `rects`, its pins over `pins`, and a contact
    on diffusion under the first rectangle's middle."""
    first = rects[0]
    _contacted(cell, net, Rect.centered(first.cx, first.cy, 220, 220).grown(70))
    for rect in rects:
        cell.add("m1", rect, net)
    for rect in pins:
        cell.pin(net, "m1", rect)


def _turned(rect: Rect) -> Rect:
    """`rect` turned a quarter, about the origin."""
    return Rect(-rect.y1, rect.x0, -rect.y0, rect.x1)


def _region(cell: Cell, net: str, rect: Rect) -> int:
    """Diffusion of `net` over `rect`, contacted (`_contacted`), by its
    region, its index among the cell's shapes."""
    region = len(cell.shapes)
    _contacted(cell, net, rect)
    return region


def _state(amperes: Mapping[int, float]) -> em.Entering:
    """What enters each region at a state, each one device's current."""
    return em.Entering(dict(amperes), {r: abs(a) for r, a in amperes.items()})


def _measured(
    cell: Cell, states: Mapping[str, Mapping[int, float]]
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """`cell` measured at 125 °C, with `states` entering its regions."""
    return em.measure_entering(
        cell, _TECH, 125, {name: _state(found) for name, found in states.items()}
    )


def _layer(
    report: verification_pb2.ElectromigrationReport, net: str, layer: str
) -> verification_pb2.LayerCurrent:
    found = next(n for n in report.nets if n.net == net)
    return next(m for m in found.layers if m.layer == layer)


def _loop(cell: Cell, narrow: int, wide: int, wide_layer: str = "m1") -> int:
    """A loop of net a: two m1 pads 20 um apart, the current entering at a
    contact in the left one's middle and leaving at a pin over the right
    one, joined by a path `narrow` wide on m1 along their top and one
    `wide` wide along their bottom, on `wide_layer`, where a via1 joins it
    to each pad, if that isn't m1. Its contact's region."""
    height = wide + 800 + narrow
    region = _region(cell, "a", Rect.centered(1000, height // 2, 360, 360))
    cell.add("m1", Rect(0, 0, 2000, height), "a")
    cell.add("m1", Rect(22000, 0, 24000, height), "a")
    cell.add("m1", Rect(2000, height - narrow, 22000, height), "a")
    if wide_layer == "m1":
        cell.add("m1", Rect(2000, 0, 22000, wide), "a")
    else:
        cell.add(wide_layer, Rect(0, 0, 24000, wide), "a")
        for x in (1000, 23000):
            cell.add("via1", Rect.centered(x, wide // 2, 260, 260), "a")
    cell.pin("a", "m1", Rect(22000, 0, 24000, height))
    return region


class MeshTest(unittest.TestCase):
    """The mesh of a net's metal, and the cross-sections that the check
    holds to the limits: a wire's current over its width, its metal counted
    once however its shapes were drawn, the same turned a quarter."""

    def test_its_cells_tile_the_metal_within_their_bounds(self) -> None:
        rects = [
            Rect(0, 0, 10000, 400),
            Rect(9600, 0, 10000, 5000),
            Rect(3000, 385, 6000, 1400),
        ]
        for size, aspect in ((280, 3.0), (140, 1.5)):
            mesh = em._mesh(rects, size, aspect)
            area = sum((x1 - x0) * (y1 - y0) for x0, y0, x1, y1 in mesh.cells)
            self.assertAlmostEqual(area, 10000 * 400 + 400 * 4600 + 3000 * 1000)
            for x0, y0, x1, y1 in mesh.cells:
                w, h = x1 - x0, y1 - y0
                self.assertLessEqual(max(w, h), size + 1e-6)
                self.assertLessEqual(max(w, h) / min(w, h), aspect + 1e-6)
                self.assertTrue(
                    any(
                        r.x0 <= x0 and x1 <= r.x1 and r.y0 <= y0 and y1 <= r.y1
                        for r in rects
                    )
                )

    def test_a_straight_wire_carries_its_current_over_its_width(self) -> None:
        """1 mA into a contact at one end of a 0.4 um wire, out at a pin at
        the other: every cross-section across it carries 1 mA, 2.5 mA per
        um; past the pin, nothing; a contact's cut carries all of it."""
        cell = Cell("wire")
        _wire(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        network = em.networks(cell, _TECH)["a"]
        flow = em.flows(network, _TECH, "typical", {0: _MA}, _pin_exit(network))
        (contact,) = network.cuts
        self.assertEqual(
            (contact.below, contact.implant, contact.cuts), ("diff", "nplus", 1)
        )
        self.assertAlmostEqual(_cut_currents(network, flow, "contact")[0], 1.0)
        across = [(s, f) for s, f in _sections(network, flow, "m1") if s.axis == "x"]
        for section, figure in across:
            self.assertEqual(section.length_nm, 400)
            if 400 <= section.at <= 19000:
                self.assertAlmostEqual(figure, 2.5, places=6)
            else:
                self.assertLessEqual(figure, 2.5 + 1e-9)
        self.assertAlmostEqual(_worst(network, flow, "m1"), 2.5, places=6)
        middle = next(s for s, _ in across if 9000 < s.at < 11000)
        self.assertEqual(network.crossed(middle), [Rect(0, 0, 20000, 400)])

    def test_an_l_bend_and_a_t_junction_carry_their_arms_current(self) -> None:
        """An L of a 0.4 um arm and a 0.8 um one carries each arm's current
        over its width, 2.5 and 1.25 mA per um, and no more at its corner; a
        T, the current from its stem out at both ends of its bar, half of it
        along each arm."""
        cell = Cell("l")
        _wire(
            cell,
            [Rect(0, 0, 10000, 400), Rect(9200, 0, 10000, 10000)],
            [Rect(9200, 9000, 10000, 10000)],
        )
        network = em.networks(cell, _TECH)["a"]
        flow = em.flows(network, _TECH, "typical", {0: _MA}, _pin_exit(network))
        figures = _sections(network, flow, "m1")
        self.assertAlmostEqual(
            max(f for s, f in figures if s.axis == "x" and s.at < 9200), 2.5, places=6
        )
        self.assertAlmostEqual(
            max(f for s, f in figures if s.axis == "y" and 400 < s.at < 9000),
            1.25,
            places=6,
        )
        self.assertAlmostEqual(_worst(network, flow, "m1"), 2.5, places=6)

        cell = Cell("t")
        _wire(
            cell,
            [Rect(4800, 400, 5200, 10000), Rect(0, 0, 10000, 400)],
            [Rect(0, 0, 400, 400), Rect(9600, 0, 10000, 400)],
        )
        network = em.networks(cell, _TECH)["a"]
        (component,) = [c for c in em.components(network) if len(c) > 1]
        joined = em.exits(network, component)[0]
        self.assertEqual(joined.name, "every pin joined, at its middle")
        flow = em.flows(network, _TECH, "typical", {0: _MA}, joined)
        figures = _sections(network, flow, "m1")
        stem = [f for s, f in figures if s.axis == "y" and 1000 < s.at < 5000]
        arms = [
            f
            for s, f in figures
            if s.axis == "x" and (600 < s.at < 4400 or 5600 < s.at < 9400)
        ]
        for figure in stem:
            self.assertAlmostEqual(figure, 2.5, places=6)
        for figure in arms:
            self.assertAlmostEqual(figure, 1.25, places=6)

    def test_offset_overlaps_count_once(self) -> None:
        """Two 0.28 um strips that overlap offset across, neither covering
        the other: where they overlap the metal is 0.38 um wide and carries
        the current over that, not each strip as a parallel wire."""
        cell = Cell("offset")
        _wire(
            cell,
            [
                Rect(0, 0, 2000, 280),
                Rect(0, 0, 10000, 280),
                Rect(5000, 100, 15000, 380),
            ],
            [Rect(14600, 100, 15000, 380)],
        )
        network = em.networks(cell, _TECH)["a"]
        flow = em.flows(network, _TECH, "typical", {0: _MA}, _pin_exit(network))
        figures = [(s, f) for s, f in _sections(network, flow, "m1") if s.axis == "x"]
        overlap = [(s, f) for s, f in figures if 5000 < s.at < 10000]
        self.assertTrue(overlap)
        for section, figure in overlap:
            self.assertEqual(section.length_nm, 380)
            self.assertAlmostEqual(figure, 1 / 0.38, places=6)
        self.assertAlmostEqual(_worst(network, flow, "m1"), 1 / 0.28, places=6)

    def test_a_loop_splits_its_current_by_its_paths_widths(self) -> None:
        """Two paths between pads, 0.3 and 0.8 um wide, carry their shares
        of the current by their widths, 0.3 / 1.1 and 0.8 / 1.1, within the
        pads' spreading: their cells are shaped unlike (0.15 um and 0.2 um
        across), so that only each face's shared edge over the distance
        between its cells' centres, not its inverse, splits it so."""
        cell = Cell("loop")
        region = _loop(cell, 300, 800)
        network = em.networks(cell, _TECH)["a"]
        flow = em.flows(network, _TECH, "typical", {region: _MA}, _pin_exit(network))
        middle = {
            (s.low, s.high): f * s.length_nm / 1000
            for s, f in _sections(network, flow, "m1")
            if s.axis == "x" and 11800 < s.at < 12200
        }
        self.assertEqual(sorted(middle), [(0, 800), (1600, 1900)])
        self.assertAlmostEqual(middle[(1600, 1900)], 0.3 / 1.1, delta=0.01)
        self.assertAlmostEqual(middle[(0, 800)] + middle[(1600, 1900)], 1.0)

    def test_a_narrow_corner_overlap_is_refused(self) -> None:
        """Two 1.5 um wires that overlap 0.3 um by 0.3 um at a corner: the
        metal narrows to 0.42 um across the overlap's diagonal, which no
        cross-section crosses, so the check refuses it. Overlapping 1.2 um
        by 1.2 um, the diagonal is wider than either wire; overlapping
        across one's whole width, the union has no such corners."""
        a = Rect(0, 0, 10000, 1500)
        for b, refused in (
            (Rect(9700, 1200, 11200, 11200), True),
            (Rect(8800, 300, 10300, 10300), False),
            (Rect(8500, 0, 10000, 10000), False),
            (Rect(9700, 1200, 10000, 11200), False),
        ):
            with self.subTest(b=str(b)):
                cell = Cell("corner")
                _wire(cell, [a, b], [Rect(b.x0, b.y1 - 1000, b.x1, b.y1)])
                if refused:
                    with self.assertRaisesRegex(
                        em.ElectromigrationError,
                        r"a's m1 shapes \(0, 0\)-\(10, 1.5\) um and "
                        r"\(9.7, 1.2\)-\(11.2, 11.2\) um overlap only at a corner, "
                        r"over \(9.7, 1.2\)-\(10, 1.5\) um, where the metal "
                        r"narrows to 0.424 um",
                    ):
                        em.networks(cell, _TECH)
                else:
                    em.networks(cell, _TECH)

    def test_the_same_turned_a_quarter(self) -> None:
        """An L, a T's bar and an offset overlap, turned a quarter: the
        same cross-sections, the same figures."""
        rects = [
            Rect(0, 0, 10000, 400),
            Rect(9200, 0, 10000, 10000),
            Rect(3000, 300, 7000, 900),
            Rect(9100, 5000, 9900, 6000),
        ]
        pins = [Rect(9200, 9000, 10000, 10000)]
        found = []
        for turn in (False, True):
            cell = Cell("turned" if turn else "upright")
            _wire(
                cell,
                [_turned(r) for r in rects] if turn else rects,
                [_turned(r) for r in pins] if turn else pins,
            )
            network = em.networks(cell, _TECH)["a"]
            flow = em.flows(network, _TECH, "typical", {0: _MA}, _pin_exit(network))
            found.append(
                sorted(
                    (round(s.length_nm, 3), round(f, 6))
                    for s, f in _sections(network, flow, "m1")
                )
            )
        self.assertEqual(found[0], found[1])


class NetworkTest(unittest.TestCase):
    """The network's cuts, contacts and exits."""

    def test_a_compact_array_shares_its_current(self) -> None:
        """Four via1s where a pad meets a strap, an array no longer than
        they are wide, are one resistor whose cuts share its current; four
        along a wire narrower than them are each their own."""
        cell = Cell("array")
        _contacted(cell, "a", Rect(0, 0, 2000, 2000))
        cell.add("m1", Rect(0, 0, 2000, 2000), "a")
        cell.add("m2", Rect(0, 0, 2000, 20000), "a")
        for x in (500, 1020):
            for y in (500, 1020):
                cell.add("via1", Rect(x, y, x + 260, y + 260), "a")
        cell.pin("a", "m2", Rect(0, 18000, 2000, 20000))
        network = em.networks(cell, _TECH)["a"]
        (array,) = [c for c in network.cuts if c.layer == "via1"]
        self.assertEqual(array.cuts, 4)
        self.assertAlmostEqual(array.ohms(_TECH, "typical"), 4.5 / 4)
        flow = em.flows(network, _TECH, "typical", {0: _MA}, _pin_exit(network))
        self.assertEqual(
            [round(i, 9) for i in _cut_currents(network, flow, "via1")], [1.0]
        )
        self.assertAlmostEqual(array.per(_MA), 0.25)

        cell = Cell("row")
        _contacted(cell, "a", Rect(0, 0, 400, 400))
        cell.add("m1", Rect(0, 0, 3000, 400), "a")
        cell.add("m2", Rect(0, 0, 3000, 400), "a")
        for x in range(0, 2080, 520):
            cell.add("via1", Rect(x, 70, x + 260, 330), "a")
        cell.pin("a", "m2", Rect(2600, 0, 3000, 400))
        network = em.networks(cell, _TECH)["a"]
        self.assertEqual(
            [c.cuts for c in network.cuts if c.layer == "via1"], [1, 1, 1, 1]
        )

    def test_a_diffusions_contacts_share_its_current(self) -> None:
        """A finger's row of contacts, each its own: the diffusion joins
        nothing, so each carries its share of what enters it, equally."""
        cell = Cell("finger")
        cell.add("diff", Rect(0, 0, 500, 4000), "s")
        cell.add("pplus", Rect(-200, -200, 700, 4200))
        for y in range(200, 3800, 900):
            cell.add("contact", Rect(140, y, 360, y + 220), "s")
        cell.add("m1", Rect(100, 0, 400, 4000), "s")
        cell.pin("s", "m1", Rect(100, 3600, 400, 4000))
        network = em.networks(cell, _TECH)["s"]
        contacts = [c for c in network.cuts if c.layer == "contact"]
        self.assertEqual(len(contacts), 4)
        self.assertEqual({(c.cuts, c.implant) for c in contacts}, {(1, "pplus")})
        self.assertAlmostEqual(contacts[0].ohms(_TECH, "typical"), 5.2)
        flow = em.flows(
            network, _TECH, "typical", {0: _MA}, _pin_exit(network, "upper")
        )
        self.assertEqual(
            [round(i, 12) for i in _cut_currents(network, flow, "contact")],
            [0.25] * 4,
        )

    def test_a_contact_on_poly(self) -> None:
        cell = Cell("poly")
        cell.add("poly", Rect(0, 0, 1000, 1000), "g")
        cell.add("contact", Rect(390, 390, 610, 610), "g")
        cell.add("m1", Rect(0, 0, 5000, 1000), "g")
        cell.pin("g", "m1", Rect(4000, 0, 5000, 1000))
        (contact,) = em.networks(cell, _TECH)["g"].cuts
        self.assertEqual((contact.below, contact.implant), ("poly", ""))
        self.assertEqual(contact.ohms(_TECH, "typical"), 8.0)

    def test_where_the_current_leaves(self) -> None:
        """Each pin alone, at its middle and at either end, and with two,
        every pin joined at its middle."""
        cell = Cell("straps")
        _contacted(cell, "a", Rect(0, 0, 1000, 1000))
        cell.add("m1", Rect(0, 0, 1000, 20000), "a")
        cell.add("m1", Rect(1000, 0, 30000, 1000), "a")
        cell.add("m1", Rect(29000, 0, 30000, 20000), "a")
        cell.pin("a", "m1", Rect(0, 10000, 1000, 20000))
        cell.pin("a", "m1", Rect(29000, 10000, 30000, 20000))
        network = em.networks(cell, _TECH)["a"]
        (component,) = [c for c in em.components(network) if len(c) > 1]
        names = [exit.name for exit in em.exits(network, component)]
        self.assertEqual(
            names,
            [
                "every pin joined, at its middle",
                "pin m1 (0, 10)-(1, 20) um alone, at its middle",
                "pin m1 (0, 10)-(1, 20) um alone, at its lower end",
                "pin m1 (0, 10)-(1, 20) um alone, at its upper end",
                "pin m1 (29, 10)-(30, 20) um alone, at its middle",
                "pin m1 (29, 10)-(30, 20) um alone, at its lower end",
                "pin m1 (29, 10)-(30, 20) um alone, at its upper end",
            ],
        )
        # Out at the far pin alone, the bottom bar carries all of it; with
        # both joined, less than half.
        alone = em.exits(network, component)[4]
        joined = em.exits(network, component)[0]

        def bar(flow: np.ndarray) -> float:
            return max(
                f
                for s, f in _sections(network, flow, "m1")
                if s.axis == "x" and 2000 < s.at < 28000
            )

        far = em.flows(network, _TECH, "typical", {0: _MA}, alone)
        both = em.flows(network, _TECH, "typical", {0: _MA}, joined)
        self.assertAlmostEqual(bar(far), 1.0, places=6)
        self.assertLess(bar(both), 0.5)

    def test_what_it_refuses(self) -> None:
        cell = Cell("parent")
        child = Cell("child")
        child.add("m1", Rect(0, 0, 1000, 1000), "a")
        child.freeze()
        cell.place("X1", child)
        with self.assertRaisesRegex(em.ElectromigrationError, "step 6"):
            em.networks(cell, _TECH)
        cell = Cell("bare")
        cell.add("m1", Rect(0, 0, 1000, 1000), "a")
        cell.pin("a", "m2", Rect(0, 0, 1000, 1000))
        with self.assertRaisesRegex(
            em.ElectromigrationError, "the pin m2 .* of a has no m2 of its net under it"
        ):
            em.networks(cell, _TECH)
        # A pin over an L, whose middle is over none of it: joining every
        # cell under the pin instead would short the L's arms.
        cell = Cell("hollow")
        cell.add("m1", Rect(0, 0, 4000, 400), "a")
        cell.add("m1", Rect(3600, 0, 4000, 4000), "a")
        cell.pin("a", "m1", Rect(0, 0, 4000, 4000))
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            r"the pin m1 \(0, 0\)-\(4, 4\) um of a: its middle, at \(2, 2\) um, "
            "where the check has the current leave it, is over none of its net's m1",
        ):
            em.networks(cell, _TECH)


_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    draw_inverter(layout)


def _drawn() -> tuple[Cell, circuit_pb2.Package]:
    drawn = inverter_layout.draw(units.um(2), _GF180)
    return drawn.cell, drawn.schematic.package


def _through_inverter(amperes: float) -> dict[str, dict[str, float]]:
    """`amperes` from vdd through MP and MN to vss, into each terminal."""
    return {
        "MP": {"s": amperes, "d": -amperes, "g": 0.0, "b": 0.0},
        "MN": {"d": amperes, "s": -amperes, "g": 0.0, "b": 0.0},
    }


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


class EnteringTest(unittest.TestCase):
    """Where the devices' currents enter their nets."""

    def test_a_mosfets_current_enters_at_its_source_and_drain(self) -> None:
        cell, package = _drawn()
        found = em.entering(cell, package, _TECH, _through_inverter(_MA)).amperes
        regions = em.regions(list(cell.shapes))
        by_net: dict[str, float] = {}
        for region, amperes in found.items():
            net = cell.shapes[region].net
            by_net[net] = by_net.get(net, 0.0) + amperes
            self.assertEqual(regions[region], region)
        self.assertAlmostEqual(by_net["vdd"], -_MA)
        self.assertAlmostEqual(by_net["vss"], _MA)
        self.assertAlmostEqual(by_net["y"], 0.0)

    def test_a_resistors_current_enters_at_its_heads(self) -> None:
        block = resistor(units.um(5), _GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.resistors(_TECH, [("R1", device.pdk_resistor)], ())
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        currents = {"R1": {"a": _MA, "b": -_MA, "body": 0.0}}
        found = em.entering(cell, block.package, _TECH, currents).amperes
        heads = {cell.shapes[region].net: [] for region in found}
        for region, amperes in found.items():
            heads[cell.shapes[region].net].append(amperes / _MA)
        self.assertEqual(sorted(heads["a"]), [-0.5, -0.5])
        self.assertEqual(sorted(heads["b"]), [0.5, 0.5])

    def test_a_resistor_without_strips(self) -> None:
        """A resistor that draws current where the cell has none of its
        strips fails, rather than losing its current; one that draws none
        doesn't."""
        block = resistor(units.um(5), _GF180)
        cell = Cell(block.name)
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            "R1, a resistor between a and b, draws current, and the cell has "
            "none of its strips",
        ):
            em.entering(cell, block.package, _TECH, {"R1": {"a": _MA, "b": -_MA}})
        quiet = em.entering(cell, block.package, _TECH, {"R1": {"a": 0.0, "b": 0.0}})
        self.assertEqual(quiet.amperes, {})


class ReportTest(unittest.TestCase):
    """The report of a cell's currents, and what fails it."""

    def test_the_inverters_currents(self) -> None:
        """Its supplies carry what flows through it; y carries nothing
        through its pin, but from MP's drain to MN's; at 0.1 mA nothing is
        over a limit."""
        cell, package = _drawn()
        report, problems = em.measure(
            cell, package, _TECH, 125, {"on": _through_inverter(0.1 * _MA)}
        )
        self.assertEqual(problems, [])
        self.assertEqual((report.temperature_c, report.limits_c), (125, 125))
        amperes = {net.net: net.amperes for net in report.nets}
        self.assertEqual(set(amperes), {"vdd", "vss", "y"})
        for net in ("vdd", "vss", "y"):
            self.assertAlmostEqual(amperes[net] / _MA, 0.1)
        vdd = next(net for net in report.nets if net.net == "vdd")
        layers = [m.layer for m in vdd.layers]
        self.assertEqual(layers[0], "m1")
        self.assertIn("contact", layers)
        for measured in vdd.layers:
            self.assertLess(measured.worst.ratio, 1)
            self.assertFalse(measured.over)
            self.assertEqual(measured.worst.state, "on")
        self.assertEqual(em.known_problems(report, {}), [])
        self.assertIn("0 wires and 0 cuts over their limits", em.summary(report))

    def test_shortfalls_and_what_lists_them(self) -> None:
        """At 20 mA the supplies' wires fall short: unlisted, each fails;
        listed with the worst ratio accepted, they pass, unless they exceed
        it; and an entry that no longer falls short, or names nothing,
        fails."""
        cell, package = _drawn()
        report, problems = em.measure(
            cell, package, _TECH, 125, {"on": _through_inverter(20 * _MA)}
        )
        self.assertEqual(problems, [])
        short = sorted(
            (net.net, m.layer, m.worst.ratio)
            for net in report.nets
            for m in net.layers
            if m.over
        )
        self.assertTrue(short)
        for net, layer, ratio in short:
            self.assertGreater(ratio, 1)
        unlisted = em.known_problems(report, {})
        self.assertEqual(len(unlisted), len(short))
        self.assertIn(
            "over its limit, which known_overcurrents doesn't list", unlisted[0]
        )
        known = {
            (net, layer): em.Known(ratio * 1.01, "why") for net, layer, ratio in short
        }
        self.assertEqual(em.known_problems(report, known), [])
        listed = next(
            m for net in report.nets for m in net.layers if (net.net, m.layer) in known
        )
        self.assertEqual(listed.known, "why")
        net, layer, ratio = short[0]
        tight = dict(known) | {(net, layer): em.Known(ratio * 0.99, "why")}
        (problem,) = em.known_problems(report, tight)
        self.assertIn(
            f"more than the {ratio * 0.99:g} that known_overcurrents accepts", problem
        )
        # At 0.1 mA, none falls short.
        quiet, _ = em.measure(
            cell, package, _TECH, 125, {"on": _through_inverter(0.1 * _MA)}
        )
        stale = em.known_problems(quiet, {(net, layer): em.Known(ratio, "why")})
        self.assertEqual(len(stale), 1)
        self.assertIn("remove it from the list", stale[0])
        missing = em.known_problems(
            quiet, {("a", "m1"): em.Known(2, "why"), ("vdd", "m5"): em.Known(2, "why")}
        )
        self.assertEqual(
            missing,
            [
                "known_overcurrents lists a, which carries no current in "
                f"{cell.name}'s wires",
                "known_overcurrents lists m5 of vdd, which has no current on m5",
            ],
        )

    def test_the_worst_set_of_resistances(self) -> None:
        """A loop of a 0.3 um m1 path and a 0.8 um m2 path, which a via1
        joins at either end: at the high resistances, the vias' rise most
        and push the current into the m1 path, whose worst the report names
        high; the m2 path's is at the typical ones; the contact, in series
        with both, carries the same at every set, which names typical."""
        cell = Cell("sets")
        region = _loop(cell, 300, 800, "m2")
        report, problems = _measured(cell, {"on": {region: _MA}})
        self.assertEqual(problems, [])
        m1 = _layer(report, "a", "m1")
        self.assertEqual(m1.worst.resistances, "high")
        self.assertEqual(m1.worst.width_um, 0.3)
        self.assertGreater(m1.worst.value_ma * 0.3, 0.75)
        self.assertEqual(_layer(report, "a", "m2").worst.resistances, "typical")
        contact = _layer(report, "a", "contact")
        self.assertEqual(contact.worst.resistances, "typical")
        self.assertAlmostEqual(contact.worst.value_ma, 1.0)

    def test_a_piece_of_metal_without_a_pin(self) -> None:
        """Two contacts on a's metal, which no pin leads out of: what enters
        one leaves through the other ("no pin"); the currents into it
        balance within 0.1 % of their sizes at each state, held to that
        state's own, or the test fails."""
        cell = Cell("pinless")
        first = _region(cell, "a", Rect(0, 0, 400, 400))
        second = _region(cell, "a", Rect(19600, 0, 20000, 400))
        cell.add("m1", Rect(0, 0, 20000, 400), "a")
        report, problems = _measured(
            cell,
            {
                "on": {first: _MA, second: -_MA},
                "near": {first: _MA, second: -0.9995 * _MA},
            },
        )
        self.assertEqual(problems, [])
        m1 = _layer(report, "a", "m1")
        self.assertAlmostEqual(m1.worst.value_ma, 2.5, places=3)
        self.assertEqual(
            m1.worst.exit,
            "no pin, so what enters it leaves through its other terminals",
        )
        _, problems = _measured(
            cell,
            {
                "off": {first: _MA, second: -0.99 * _MA},
                "big": {first: 10 * _MA, second: -10 * _MA},
                "small": {first: 1e-6, second: -0.99e-6},
            },
        )
        self.assertEqual(
            problems,
            [
                "off: 10 uA enters a piece of a's metal that no pin leads out of",
                "small: 0.01 uA enters a piece of a's metal that no pin leads out of",
            ],
        )

    def test_what_isnt_reported(self) -> None:
        """A net that carries less than 1 pA, leakage."""
        cell = Cell("leaky")
        region = _region(cell, "a", Rect(0, 0, 400, 400))
        cell.add("m1", Rect(0, 0, 5000, 400), "a")
        cell.pin("a", "m1", Rect(4600, 0, 5000, 400))
        report, _ = _measured(cell, {"on": {region: 5e-13}})
        self.assertEqual(list(report.nets), [])
        report, _ = _measured(cell, {"on": {region: 5e-12}})
        self.assertEqual([net.net for net in report.nets], ["a"])

    def test_a_rail_is_one_wire(self) -> None:
        """A 0.3 um rail that ten 0.4 um stubs feed, 0.15 mA each, and that
        turns up at its end to a pin: from its second stub on, the rail is
        over its limit, but for the cross-sections across a stub's end and
        the rail, 2.3 um long, and so is the arm that turns up; they are two
        wires, the rail and the arm, however many shapes their
        cross-sections cross."""
        cell = Cell("rail")
        cell.add("m1", Rect(0, 0, 22000, 300), "a")
        cell.add("m1", Rect(21700, 0, 22000, 10000), "a")
        cell.pin("a", "m1", Rect(21700, 9000, 22000, 10000))
        regions = []
        for x in range(1000, 21000, 2000):
            cell.add("m1", Rect(x, -2000, x + 400, 300), "a")
            regions.append(_region(cell, "a", Rect.centered(x + 200, -1700, 360, 360)))
        report, problems = _measured(cell, {"on": dict.fromkeys(regions, 0.15 * _MA)})
        self.assertEqual(problems, [])
        m1 = _layer(report, "a", "m1")
        # The rail's worst is across it, at its middle's height; the arm's
        # across the arm, at its middle's place along x.
        self.assertEqual(
            sorted((w.x_um == 21.85, w.y_um == 0.15) for w in m1.over),
            [(False, True), (True, False)],
        )
        self.assertAlmostEqual(m1.worst.value_ma, 1.5 / 0.3, places=3)
        self.assertIn("m1: ", em.summary(report))
        self.assertIn("; 2 wires over the limit", em.summary(report))
        self.assertIn("2 wires and 0 cuts over their limits", em.summary(report))

    def test_a_cooler_junction_takes_a_hotter_column(self) -> None:
        cell, package = _drawn()
        report, _ = em.measure(cell, package, _TECH, 90, {"on": _through_inverter(_MA)})
        self.assertEqual(report.limits_c, 110)
        with self.assertRaisesRegex(ValueError, "no source covers gf180mcuD at 130 °C"):
            em.measure(cell, package, _TECH, 130, {"on": _through_inverter(_MA)})

    def test_known_overcurrents_arguments(self) -> None:
        self.assertEqual(
            em.known_overcurrents(["vss|via1|2.2|a reason, with | in it"]),
            {("vss", "via1"): em.Known(2.2, "a reason, with | in it")},
        )


def _use(
    celsius: float | None = 125, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> Electromigration:
    found = Electromigration(supply_scales=scales)
    if celsius is not None:
        found.temperature.celsius = celsius
    return found


class UseTest(unittest.TestCase):
    """The use's lifetime, found by its type."""

    def test_found_by_its_type(self) -> None:
        stated = Lifetime(lifetime=_use(), load=1)
        self.assertEqual(em.find_use(stated, "//t:t", "gf180mcuD"), _use())

    def test_what_a_use_leaves_out(self) -> None:
        cases = [
            (Bare(load=1), "have no field of type ledare.Electromigration"),
            (Nested(inner=Lifetime(lifetime=_use())), "have no field of type"),
            (
                Twice(hot=_use(), cold=_use()),
                "have 2 fields of type ledare.Electromigration, hot, cold",
            ),
            (Lifetime(load=1), "don't set lifetime"),
            (Lifetime(lifetime=_use(celsius=None)), "lifetime states no temperature"),
            (Lifetime(lifetime=_use(scales=())), "lifetime states no supply_scales"),
        ]
        for requirements, error in cases:
            with self.subTest(error=error):
                with self.assertRaisesRegex(
                    em.ElectromigrationError, f"//t:t on gf180mcuD: .*{error}"
                ):
                    em.find_use(requirements, "//t:t", "gf180mcuD")
        # A stated 0 C is a temperature.
        em.find_use(Lifetime(lifetime=_use(celsius=0)), "//t:t", "gf180mcuD")


def _bench(dut: Block, condition: Condition) -> Block:
    """The inverter's input at half the supply, so that both conduct."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(condition.vdd / 2), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class _BiasedSpec(Spec[units_pb2.Length, Lifetime]):
    @operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return _bench(self.dut, condition)


class _LogicSpec(
    Spec[units_pb2.Length, Lifetime],
    no_operating_point="CMOS logic: no current at rest but leakage",
):
    pass


def _spec(
    celsius: float = 125,
    cls: type[Spec[units_pb2.Length, Lifetime]] = _BiasedSpec,
    pdk: pdk_lib.Pdk = _GF180,
) -> Spec[units_pb2.Length, Lifetime]:
    p = units.um(2)
    return cls(inverter(p, pdk), pdk, p, requirements=Lifetime(lifetime=_use(celsius)))


def _check(
    spec: Spec[units_pb2.Length, Lifetime] | None,
    no_check: str = "",
    known: Mapping[tuple[str, str], em.Known] | None = None,
    tech: Tech = _TECH,
    parent: bool = False,
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The check of the inverter's layout, or of a parent's that places
    it."""
    cell, package = _drawn()
    if parent:
        child = cell
        cell = Cell("parent")
        cell.place("X1", child)
    return em.check(
        cell,
        package,
        tech,
        spec,
        type(spec) if spec is not None else None,
        "//t:inverter",
        no_check,
        known or {},
        lambda s, condition: {"midway": _through_inverter(0.1 * _MA)},
    )


class CheckTest(unittest.TestCase):
    """The check as a target runs it: the opt-out, a PDK without limits,
    the use's lifetime."""

    def test_the_opt_out_is_strict_both_ways(self) -> None:
        _, problems = _check(_spec(cls=_LogicSpec))
        (problem,) = problems
        self.assertIn(
            "//t:inverter has a spec that declares no DC state "
            "(no_operating_point='CMOS logic: no current at rest but leakage')",
            problem,
        )
        self.assertIn('no_electromigration_check = "why"', problem)
        report, problems = _check(_spec(cls=_LogicSpec), no_check="logic")
        self.assertEqual((report.unchecked, problems), ("logic", []))
        self.assertEqual(
            em.summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: unchecked: logic",
        )
        (problem,) = _check(_spec(), no_check="logic")[1]
        self.assertIn(
            "lists no_electromigration_check ('logic'), but its spec declares DC states (midway)",
            problem,
        )
        (problem,) = _check(None)[1]
        self.assertIn("//t:inverter has no spec", problem)
        self.assertEqual(_check(None, no_check="no spec yet")[1], [])
        (problem,) = _check(
            _spec(cls=_LogicSpec), "logic", {("vdd", "m1"): em.Known(2, "why")}
        )[1]
        self.assertIn(
            "lists m1 of vdd, which the check doesn't measure on gf180mcuD: logic",
            problem,
        )

    def test_a_block_of_blocks(self) -> None:
        """A cell that places others is unchecked until step 6, whose wires
        carry its children's currents; its target's opt-out stays strict,
        and a shortfall listed there fails."""
        report, problems = _check(_spec(), parent=True)
        self.assertEqual(problems, [])
        self.assertEqual(
            report.unchecked,
            "parent places other cells (X1): blocks of blocks are step 6 of "
            "proposals/electromigration.md",
        )
        (problem,) = _check(_spec(), no_check="logic", parent=True)[1]
        self.assertIn("lists no_electromigration_check ('logic')", problem)
        (problem,) = _check(
            _spec(), known={("vdd", "m1"): em.Known(2, "why")}, parent=True
        )[1]
        self.assertIn("lists m1 of vdd, which the check doesn't measure", problem)

    def test_a_pdk_without_limits(self) -> None:
        sky130 = pdk_lib.load("sky130A")
        report, problems = _check(_spec(pdk=sky130), tech=Tech(sky130))
        self.assertEqual(problems, [])
        self.assertEqual(
            report.unchecked, "sky130A's descriptor gives no electromigration limits"
        )

    def test_the_uses_lifetime(self) -> None:
        report, problems = _check(_spec())
        self.assertEqual(problems, [])
        self.assertEqual(report.condition, "tt, 125 °C, vdd 3.3 V")
        self.assertEqual(list(report.states), ["midway"])
        (problem,) = _check(_spec(celsius=130))[1]
        self.assertIn("no source covers gf180mcuD at 130 °C", problem)
        bare = _BiasedSpec(
            inverter(units.um(2), _GF180),
            _GF180,
            units.um(2),
            requirements=Lifetime(load=1),
        )
        (problem,) = _check(bare)[1]
        self.assertIn(
            "//t:inverter on gf180mcuD: its requirements don't set lifetime", problem
        )


class SimulationTest(unittest.TestCase):
    """A DC state's currents, simulated."""

    def test_the_pools_bench_gives_the_devices_currents(self) -> None:
        """At the use's temperature, the bench's two stages give what the
        operating point does in process; both supplies carry what flows
        through the inverter."""
        spec = _spec()
        condition = em.condition_of(spec, _TECH, "//t:inverter")
        assert condition is not None
        self.assertEqual(
            (condition.corner, condition.temperature_c, condition.supply_scale),
            ("tt", 125, 1.0),
        )
        simulated = em._simulated(spec, condition)
        bench = preparation.prepare(
            use(em._DcCurrents(spec, condition), em._DcCurrents.currents.call("midway"))
        )
        prepared = bench.currents("midway")
        self.assertEqual(set(prepared), {"MP", "MN"})
        for device, terminals in simulated["midway"].items():
            for terminal, amperes in terminals.items():
                self.assertAlmostEqual(prepared[device][terminal], amperes, delta=1e-12)
        through = prepared["MN"]["d"]
        self.assertGreater(through, 1e-6)
        cell, package = _drawn()
        report, problems = em.measure(cell, package, _TECH, 125, {"midway": prepared})
        self.assertEqual(problems, [])
        amperes = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(amperes["vdd"] / through, 1, places=3)
        self.assertAlmostEqual(amperes["vss"] / through, 1, places=3)
        self.assertEqual(em.catalog(_spec(cls=_LogicSpec), None).entries, [])
        self.assertIsNone(em.condition_of(_spec(cls=_LogicSpec), _TECH, "//t:inverter"))


if __name__ == "__main__":
    unittest.main()
