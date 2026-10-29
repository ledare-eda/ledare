"""Tests electromigration.py: the network that it builds from a cell's
shapes and the currents that it splits over them, on cells of its own on
gf180mcuD; where the devices' currents enter their nets, a capacitor's at
its plates; the report, the worst of every state at every condition, and
what fails it; a use's lifetime, its supplies and a target's opt-out; a
block of blocks measured flat, and a child's shortfalls that its own
target lists; and a DC state simulated at every MOSFET corner with every
passive corner and each supply
through the pool's benches."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path

import numpy as np
from google.protobuf import text_format

from ic.ledare import units, units_pb2
from ic.ledare.child import Child
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import electromigration as em
from ic.ledare.layout import names, operating_point, passives, verification_pb2
from ic.ledare.layout.cell import Cell, Nets, Shape
from ic.ledare.layout.electromigration_case import (
    LOAD_F,
    PERIOD_S,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    chain,
    chain_layout,
    inverter,
    inverter_layout,
    lifetime,
    without_pins,
)
from ic.ledare.layout.electromigration_case_pb2 import Lifetime
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, dc_states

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


# The typical corner and the nominal supply at 125 °C, as a condition's
# description names them.
_TT = "tt, 125 °C, vdd 3.3 V"


def _state(amperes: Mapping[int, float]) -> em.Entering:
    """What enters each region at a state, each one device's current."""
    return em.Entering(dict(amperes), {r: abs(a) for r, a in amperes.items()})


def _measured(
    cell: Cell,
    states: Mapping[str, Mapping[int, float]],
    conditions: Mapping[str, Mapping[str, Mapping[int, float]]] | None = None,
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """`cell` measured at 125 °C, with `states` entering its regions at the
    typical corner and the nominal supply, and at the `conditions` given,
    each the states there."""
    found = {em.At(name, _TT): _state(amperes) for name, amperes in states.items()}
    for condition, at in (conditions or {}).items():
        found |= {em.At(name, condition): _state(a) for name, a in at.items()}
    return em.measure_entering(cell, _TECH, 125, found)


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

    def test_each_distinct_injection_is_solved_once(self) -> None:
        """Vectors of currents into a net that repeat an earlier one are
        solved once, and each maps to its column; two that differ by one
        unit in the last place keep a column each."""
        cell = Cell("wire")
        _wire(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        network = em.networks(cell, _TECH)["a"]
        exit = _pin_exit(network)
        (component,) = em.components(network)
        into = em._injected(network, {0: _MA})
        nudged = em._injected(network, {0: np.nextafter(_MA, 1.0)})
        self.assertNotEqual(into.tobytes(), nudged.tobytes())
        flows, kept, inverse = em._currents(
            network,
            component,
            exit.nodes,
            network.conductances(_TECH, "typical"),
            [into, nudged, into, 2 * into, nudged],
        )
        self.assertEqual(kept, [0, 1, 3])
        self.assertEqual(list(inverse), [0, 1, 0, 2, 1])
        self.assertEqual(flows.shape[1], 3)
        self.assertNotEqual(flows[:, 0].tobytes(), flows[:, 1].tobytes())
        np.testing.assert_allclose(flows[:, 2], 2 * flows[:, 0], rtol=1e-12)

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
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            r"parent places other cells \(X1\): measure it flat \(Flat\)",
        ):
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


def _drawn() -> tuple[Cell, circuit_pb2.Package]:
    drawn = inverter_layout.draw(units.um(2), _GF180)
    return drawn.cell, drawn.schematic.package


def _through_inverter(amperes: float) -> dict[str, dict[str, float]]:
    """`amperes` from vdd through MP and MN to vss, into each terminal."""
    return {
        "MP": {"s": amperes, "d": -amperes, "g": 0.0, "b": 0.0},
        "MN": {"d": amperes, "s": -amperes, "g": 0.0, "b": 0.0},
    }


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


@generator(parameters=NoParameters, ports=[inout("a1"), inout("a2"), inout("b")])
def two_capacitors(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two MIM capacitors 10 um square, from a1 and from a2 to b."""
    mim = pdk.capacitor_class("mim")
    for name, a in (("C1", "a1"), ("C2", "a2")):
        netlist.add(name, mim.capacitor(w=units.um(10), l=units.um(10)), a=a, b="b")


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
            by_net[net] = by_net.get(net, 0.0) + float(amperes)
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

    def test_a_mosfets_gate_and_bulk(self) -> None:
        """A gate's current enters the poly over its fingers' channels, and
        a bulk's the tap of its net nearest each finger: the inverter's
        PMOS's the n-well's tap, vdd's, and its NMOS's vss's."""
        cell, package = _drawn()
        shapes = list(cell.shapes)
        currents = {
            "MP": {"d": 0.0, "g": 2 * _MA, "s": 0.0, "b": 3 * _MA},
            "MN": {"d": 0.0, "g": 5 * _MA, "s": 0.0, "b": 7 * _MA},
        }
        found = em.entering(cell, package, _TECH, currents).amperes
        by: dict[tuple[str, str], float] = {}
        for region, amperes in found.items():
            key = (shapes[region].net, shapes[region].layer)
            by[key] = by.get(key, 0.0) + float(amperes) / _MA
        self.assertAlmostEqual(by[("a", "poly")], -7)
        self.assertAlmostEqual(by[("vdd", "tap")], -3)
        self.assertAlmostEqual(by[("vss", "tap")], -7)

    def test_a_resistors_body_current_enters_at_the_nearest_tap(self) -> None:
        """A resistor's body current, over an activity the charge of its
        capacitance to the well, enters the tap of its body's net nearest
        each strip, shared by its strips; a farther tap gets none."""
        block = resistor(units.um(5), _GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.resistors(_TECH, [("R1", device.pdk_resistor)], ())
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
        currents = {"R1": {"a": _MA, "b": -3 * _MA, "body": 2 * _MA}}
        found = em.entering(cell, block.package, _TECH, currents).amperes
        regions = em.regions(list(cell.shapes))
        self.assertAlmostEqual(float(found[regions[near]]) / _MA, -2)
        self.assertNotIn(regions[far], found)

    def test_a_capacitors_current_enters_where_its_plates_face(self) -> None:
        """A capacitor's current enters its plates over the area where they
        face each other, its top plate's and its bottom plate's under it,
        shared by its top plates' areas: its multipliers', which share one
        bottom plate, half each."""
        block = capacitor(NoParameters(), _GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.capacitor(_TECH, "C1", device.pdk_capacitor)
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        currents = {"C1": {"a": _MA, "b": -_MA}}
        found = em.entering(cell, block.package, _TECH, currents)
        # Its two top plates on capm, of a, and the one bottom plate on m4,
        # of b, under each.
        tops = [k for k, s in enumerate(cell.shapes) if s.layer == "capm"]
        self.assertEqual(len(tops), 2)
        faces = em.plates(list(cell.shapes), _TECH)
        self.assertEqual([top.key for top, _ in faces], tops)
        (bottom,) = {cell.shapes[face.plate] for _, face in faces}
        self.assertEqual((bottom.layer, bottom.net), ("m4", "b"))
        under = [face.key for _, face in faces]
        self.assertEqual(under, [len(cell.shapes) + k for k in tops])
        self.assertEqual(
            {key: round(float(a) / _MA, 9) for key, a in found.amperes.items()},
            {tops[0]: -0.5, tops[1]: -0.5, under[0]: 0.5, under[1]: 0.5},
        )
        # Over a period, it is held where its plates' metal carries it to
        # their cuts and pins: both plates' nets carry it.
        for terminal in drawing.terminals:
            cell.pin(terminal.shape.net, terminal.shape.layer, terminal.shape.rect)
        times = np.linspace(0, 1e-9, 5)
        swing = np.array([0.0, 1.0, 0.0, -1.0, 0.0]) * _MA
        report, problems = em.measure(
            cell,
            block.package,
            _TECH,
            125,
            {
                em.At("charging", _TT): em.Waveforms(
                    times, {"C1": {"a": swing, "b": -swing}}
                )
            },
        )
        self.assertEqual(problems, [])
        carried = {net.net: net.amperes / _MA for net in report.nets}
        self.assertEqual(set(carried), {"a", "b"})
        self.assertAlmostEqual(carried["a"], 0.5)
        layers = {(net.net, m.layer) for net in report.nets for m in net.layers}
        self.assertIn(("a", "capm_via"), layers)
        self.assertIn(("b", "m4"), layers)

    def test_two_capacitors_on_one_bottom_plate(self) -> None:
        """Two capacitors of different top plates' nets that share a bottom
        plate let each its bottom plate's current in under its own top
        plate, not under both."""
        block = two_capacitors(NoParameters(), _GF180)
        cell = Cell(block.name)
        cell.add("m4", Rect(0, 0, 30000, 14000), "b")
        first = len(cell.shapes)
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a1")
        second = len(cell.shapes)
        cell.add("capm", Rect(16000, 2000, 26000, 12000), "a2")
        found = em.entering(
            cell,
            block.package,
            _TECH,
            {"C1": {"a": _MA, "b": -_MA}, "C2": {"a": 2 * _MA, "b": -2 * _MA}},
        )
        n = len(cell.shapes)
        self.assertEqual(
            {key: round(float(a) / _MA, 9) for key, a in found.amperes.items()},
            {first: -1.0, second: -2.0, n + first: 1.0, n + second: 2.0},
        )
        networks = em.networks(cell, _TECH)
        self.assertEqual(set(networks["b"].contacts), {n + first, n + second})

    def test_what_a_capacitors_plates_refuse(self) -> None:
        """A top plate over bottom plates of two nets, and plates that the
        module's capacitors on their nets don't have as many of, fail."""
        block = capacitor(NoParameters(), _GF180)
        cell = Cell(block.name)
        cell.add("m4", Rect(0, 0, 6000, 14000), "b")
        cell.add("m4", Rect(6000, 0, 14000, 14000), "c")
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a")
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            r"the capacitor's top plate of a at .* is over b and c m4 of a net, "
            "its bottom plate, not one",
        ):
            em.plates(list(cell.shapes), _TECH)
        # One top plate, where C1 has two multipliers.
        cell = Cell(block.name)
        cell.add("m4", Rect(0, 0, 14000, 14000), "b")
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a")
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            "the cell has 1 capacitor top plates of a over bottom plates of b, "
            r"where the module's capacitors on them \(C1\) have 2",
        ):
            em.inlets(cell, block.package, _TECH)

    def test_a_passive_that_draws_less_than_a_picoampere(self) -> None:
        """A resistor or a capacitor that draws less than 1 pA at every
        time draws none, where it has its strips or its plates too: a
        capacitor at a DC state carries the simulator's rounding, which
        differs at each capacitor corner."""
        block = capacitor(NoParameters(), _GF180)
        (device,) = block.module.netlist.devices
        drawing = passives.capacitor(_TECH, "C1", device.pdk_capacitor)
        cell = Cell(block.name)
        for shape in drawing.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        quiet = em.entering(
            cell, block.package, _TECH, {"C1": {"a": 3e-13, "b": -3e-13}}
        )
        self.assertEqual(quiet.amperes, {})
        times = np.linspace(0, 1e-9, 3)
        pulse = np.array([0.0, 2e-12, 0.0])
        drawn = em.entering(
            cell,
            block.package,
            _TECH,
            em.Waveforms(times, {"C1": {"a": pulse, "b": -pulse}}),
        )
        self.assertTrue(drawn.amperes)

    def test_a_capacitor_without_plates(self) -> None:
        """A capacitor that draws current where the cell has none of its
        plates fails, rather than losing its current; one that draws none,
        as at a DC state, doesn't."""
        block = capacitor(NoParameters(), _GF180)
        cell = Cell(block.name)
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            "C1, a capacitor between a and b, draws current, and the cell has "
            "none of its plates",
        ):
            em.entering(cell, block.package, _TECH, {"C1": {"a": _MA, "b": -_MA}})
        quiet = em.entering(cell, block.package, _TECH, {"C1": {"a": 0.0, "b": 0.0}})
        self.assertEqual(quiet.amperes, {})

    def test_another_kind_that_draws_current(self) -> None:
        """A device of a kind whose current the check doesn't let in, an
        ideal element, which no module that a layout draws has, fails where
        it draws current, rather than losing it."""
        cell, package = _drawn()
        found = em.inlets(cell, package, _TECH)
        kinds = dict(found.kinds, R9="ideal_resistor")
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            "R9, a ideal_resistor, draws current, and the check knows only how "
            "MOSFETs', resistors' and capacitors' enters their nets",
        ):
            em.Inlets(found.inlets, kinds, found.passives, found.drawn).entering(
                {"R9": {"a": _MA, "b": -_MA}}
            )


class ReportTest(unittest.TestCase):
    """The report of a cell's currents, and what fails it."""

    def test_the_inverters_currents(self) -> None:
        """Its supplies carry what flows through it; y carries nothing
        through its pin, but from MP's drain to MN's; at 0.1 mA nothing is
        over a limit."""
        cell, package = _drawn()
        report, problems = em.measure(
            cell, package, _TECH, 125, {em.At("on", _TT): _through_inverter(0.1 * _MA)}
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
            cell, package, _TECH, 125, {em.At("on", _TT): _through_inverter(20 * _MA)}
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
            cell, package, _TECH, 125, {em.At("on", _TT): _through_inverter(0.1 * _MA)}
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

    def test_the_worst_of_every_state_and_condition(self) -> None:
        """Wire by wire, the worst of every state at every condition, named
        with both: a's m1 at the typical corner and the nominal supply in
        one state, b's at the fast corner and the highest supply in
        another; c's, alike everywhere, as a resistor's current is at every
        corner, names the first state at the typical corner."""
        cell = Cell("conditions")
        regions = {}
        for k, net in enumerate("abc"):
            y = 5000 * k
            regions[net] = _region(cell, net, Rect.centered(1000, y + 200, 360, 360))
            cell.add("m1", Rect(0, y, 10000, y + 400), net)
            cell.pin(net, "m1", Rect(9600, y, 10000, y + 400))
        a, b, c = (regions[net] for net in "abc")
        ff = "ff, 125 °C, vdd 3.63 V"
        report, problems = _measured(
            cell,
            {
                "idle": {a: _MA, b: 0.1 * _MA, c: 0.2 * _MA},
                "loaded": {a: 0.5 * _MA, b: 0.2 * _MA, c: 0.2 * _MA},
            },
            {
                ff: {
                    "idle": {a: 0.8 * _MA, b: 0.1 * _MA, c: 0.2 * _MA},
                    "loaded": {a: 0.4 * _MA, b: 0.3 * _MA, c: 0.2 * _MA},
                }
            },
        )
        self.assertEqual(problems, [])
        self.assertEqual(list(report.states), ["idle", "loaded"])
        for net, state, condition, amperes in (
            ("a", "idle", _TT, 1.0),
            ("b", "loaded", ff, 0.3),
            ("c", "idle", _TT, 0.2),
        ):
            with self.subTest(net=net):
                worst = _layer(report, net, "m1").worst
                self.assertEqual((worst.state, worst.condition), (state, condition))
                self.assertAlmostEqual(worst.value_ma, amperes / 0.4, places=3)
                contact = _layer(report, net, "contact").worst
                self.assertEqual((contact.state, contact.condition), (state, condition))
                carried = next(n.amperes for n in report.nets if n.net == net)
                self.assertAlmostEqual(carried / _MA, amperes)
        self.assertIn(f"; loaded at {ff}, typical resistances", em.summary(report))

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
                f"off at {_TT}: 10 uA enters a piece of a's metal that no pin "
                "leads out of",
                f"small at {_TT}: 0.01 uA enters a piece of a's metal that no pin "
                "leads out of",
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
        on = {em.At("on", _TT): _through_inverter(_MA)}
        report, _ = em.measure(cell, package, _TECH, 90, on)
        self.assertEqual(report.limits_c, 110)
        with self.assertRaisesRegex(ValueError, "no source covers gf180mcuD at 130 °C"):
            em.measure(cell, package, _TECH, 130, on)

    def test_known_overcurrents_arguments(self) -> None:
        self.assertEqual(
            em.known_overcurrents(["vss|via1|2.2|a reason, with | in it"]),
            {("vss", "via1"): em.Known(2.2, "a reason, with | in it")},
        )


def _spec(
    celsius: float = 125,
    cls: type[Spec[units_pb2.Length, Lifetime]] = BiasedSpec,
    pdk: pdk_lib.Pdk = _GF180,
    scales: tuple[float, ...] = (0.9, 1.0, 1.1),
) -> Spec[units_pb2.Length, Lifetime]:
    p = units.um(2)
    return cls(
        inverter(p, pdk),
        pdk,
        p,
        requirements=Lifetime(lifetime=lifetime(celsius, scales)),
    )


def _alike(
    spec: Spec[units_pb2.Length, Lifetime], conditions: Sequence[Condition]
) -> dict[em.At, em.Measured]:
    """0.1 mA through the inverter at every condition."""
    return {
        em.At("midway", condition.describe()): _through_inverter(0.1 * _MA)
        for condition in conditions
    }


def _check(
    spec: Spec[units_pb2.Length, Lifetime] | None,
    no_check: str = "",
    known: Mapping[tuple[str, str], em.Known] | None = None,
    tech: Tech = _TECH,
    simulate: Callable[
        [Spec[units_pb2.Length, Lifetime], Sequence[Condition]],
        Mapping[em.At, em.Measured],
    ] = _alike,
    without: str = "",
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The check of the inverter's layout, its currents at each condition
    those that `simulate` gives; without the pins of the net `without`, if
    any."""
    cell, package = _drawn()
    if without:
        cell = without_pins(cell, without)
    return em.check(
        cell,
        package,
        tech,
        spec,
        type(spec) if spec is not None else None,
        "//t:inverter",
        no_check,
        known or {},
        simulate,
    )


def _chained() -> tuple[Cell, circuit_pb2.Package]:
    """The chain's layout: two of the inverters, 2 um wide."""
    drawn = chain_layout.draw(units.um(2), _GF180)
    return drawn.cell, drawn.schematic.package


def _through_chain(first: float, second: float) -> dict[str, dict[str, float]]:
    """`first` through X1's MOSFETs and `second` through X2's, from vdd to
    vss, named as the chain's flat netlist names them."""
    return {
        names.inside(instance, device): terminals
        for instance, amperes in (("X1", first), ("X2", second))
        for device, terminals in _through_inverter(amperes).items()
    }


def _check_chain(
    first: float,
    second: float,
    no_check: str = "",
    known: Mapping[tuple[str, str], em.Known] | None = None,
    children: Sequence[em.Placed] = (),
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The check of the chain's layout, `first` through X1 and `second`
    through X2 at every condition, its use at the nominal supply alone, its
    children `children`."""
    cell, package = _chained()
    p = units.um(2)
    spec = BiasedSpec(
        chain(p, _GF180),
        _GF180,
        p,
        requirements=Lifetime(lifetime=lifetime(scales=(1.0,))),
    )

    def simulate(
        spec: Spec[units_pb2.Length, Lifetime], conditions: Sequence[Condition]
    ) -> dict[em.At, em.Measured]:
        return {
            em.At("midway", c.describe()): _through_chain(first, second)
            for c in conditions
        }

    return em.check(
        cell,
        package,
        _TECH,
        spec,
        BiasedSpec,
        "//t:chain",
        no_check,
        known or {},
        simulate,
        children,
    )


def _stages(
    known: Mapping[tuple[str, str], em.Known],
    width: units_pb2.Length | None = None,
) -> list[em.Placed]:
    """The chain's child, the inverter at `width`, 2 um by default, as the
    chain places it, whose own target lists `known`."""
    child = Child(
        "stage",
        "//t:inverter",
        f"{inverter.module}:{inverter.name}",
        inverter,
        "",
        width or units.um(2),
    )
    return [em.Placed(child, known)]


class CheckTest(unittest.TestCase):
    """The check as a target runs it: the opt-out, a PDK without limits,
    the use's lifetime."""

    def test_the_opt_out_is_strict_both_ways(self) -> None:
        """A spec that refuses DC states and activities needs the opt-out;
        one that declares either refuses it."""
        _, problems = _check(_spec(cls=IdleSpec))
        (problem,) = problems
        self.assertIn(
            "//t:inverter has a spec that declares no DC state and no activity "
            "(no_operating_point='CMOS logic: no current at rest but leakage', "
            "no_activity='a fixture whose input nothing drives')",
            problem,
        )
        self.assertIn('no_electromigration_check = "why"', problem)
        report, problems = _check(_spec(cls=IdleSpec), no_check="logic")
        self.assertEqual((report.unchecked, problems), ("logic", []))
        self.assertEqual(
            em.summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: unchecked: logic",
        )
        (problem,) = _check(_spec(), no_check="logic")[1]
        self.assertIn(
            "lists no_electromigration_check ('logic'), but its spec declares "
            "the DC state midway, which the check reads",
            problem,
        )
        (problem,) = _check(_spec(cls=LogicSpec), no_check="logic")[1]
        self.assertIn(
            "lists no_electromigration_check ('logic'), but its spec declares "
            "the activity cycling, which the check reads",
            problem,
        )
        (problem,) = _check(None)[1]
        self.assertIn("//t:inverter has no spec", problem)
        self.assertEqual(_check(None, no_check="no spec yet")[1], [])
        (problem,) = _check(
            _spec(cls=IdleSpec), "logic", {("vdd", "m1"): em.Known(2, "why")}
        )[1]
        self.assertIn(
            "lists m1 of vdd, which the check doesn't measure on gf180mcuD: logic",
            problem,
        )

    def test_a_block_of_blocks(self) -> None:
        """A cell that places others is measured flat, its children's wires
        carrying their currents, on its nets as it names it; its target's
        opt-out stays strict, and a shortfall listed that isn't fails."""
        report, problems = _check_chain(0.05 * _MA, 0.1 * _MA)
        self.assertEqual((report.unchecked, problems), ("", []))
        amperes = {net.net: net.amperes / _MA for net in report.nets}
        self.assertEqual(set(amperes), {"vdd", "vss", "mid", "y"})
        for net, expected in (("vdd", 0.15), ("vss", 0.15), ("mid", 0.05), ("y", 0.1)):
            self.assertAlmostEqual(amperes[net], expected, places=9)
        # The stages' rails are theirs, X2's carrying the more; the wire
        # across them, which joins vdd's straps to its pin, is the chain's.
        rail = _layer(report, "vdd", "m1").worst
        self.assertEqual((rail.instance, rail.instance_net), ("X2", "vdd"))
        wire = _layer(report, "vdd", "m4").worst
        self.assertEqual((wire.instance, wire.instance_net), ("", ""))
        (problem,) = _check_chain(0.05 * _MA, 0.1 * _MA, no_check="logic")[1]
        self.assertIn("lists no_electromigration_check ('logic')", problem)
        (problem,) = _check_chain(
            0.05 * _MA, 0.1 * _MA, known={("vdd", "m1"): em.Known(2, "why")}
        )[1]
        self.assertIn("known_overcurrents lists m1 of vdd, whose worst wire", problem)

    def test_a_shortfall_in_a_childs_cell_is_the_parents(self) -> None:
        """Every wire and cut over its limit counts against the parent,
        wherever it lies, as the parent's test has no figure of the
        child's own: the parent lists it. The report names the instance
        that holds it, and marks it for a reader where the child's own
        target lists its net and layer too, not where the instance is the
        child at other parameters."""
        report, problems = _check_chain(20 * _MA, 20 * _MA)
        m1 = _layer(report, "vdd", "m1")
        worst = m1.over[0]
        self.assertIn(worst.instance, ("X1", "X2"))
        self.assertEqual((worst.instance_net, worst.inner), ("vdd", ""))
        self.assertTrue(any("vdd's m1 is over its limit" in p for p in problems))
        # A cut array that a stage's cell draws is the stage's; the
        # chain's own via3 where its m4 lands, the chain's.
        via1 = _layer(report, "vdd", "via1").over[0]
        self.assertIn(via1.instance, ("X1", "X2"))
        self.assertEqual(_layer(report, "vdd", "via3").worst.instance, "")
        ratio = m1.worst.ratio
        listed = {("vdd", "m1"): em.Known(ratio * 1.01, "the stage's own")}
        report, problems = _check_chain(20 * _MA, 20 * _MA, children=_stages(listed))
        m1 = _layer(report, "vdd", "m1")
        self.assertEqual({wire.inner for wire in m1.over}, {"//t:inverter"})
        self.assertTrue(any("vdd's m1 is over its limit" in p for p in problems))
        self.assertIn(
            "some in children's cells whose targets list them too: //t:inverter",
            em.summary(report),
        )
        # The parent lists it.
        report, problems = _check_chain(
            20 * _MA,
            20 * _MA,
            known={("vdd", "m1"): em.Known(ratio * 1.01, "why")},
            children=_stages(listed),
        )
        self.assertFalse([p for p in problems if "m1 of vdd" in p or "vdd's m1" in p])
        # At other parameters, the instance is no child of the chain's.
        report, _ = _check_chain(
            20 * _MA, 20 * _MA, children=_stages(listed, units.um(3))
        )
        self.assertEqual(
            {wire.inner for wire in _layer(report, "vdd", "m1").over}, {""}
        )

    def test_a_pdk_without_limits(self) -> None:
        """A descriptor that gives no limits fails the check, naming the
        PDK, rather than leaving its blocks unchecked; a target that opts
        out stays unchecked, for its own reason."""
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(_GF180.descriptor)
        bare.electromigration.ClearField("columns")
        tech = Tech(pdk_lib.Pdk(bare))
        report, problems = _check(_spec(), tech=tech)
        (problem,) = problems
        self.assertIn(
            "//t:inverter on gf180mcuD: gf180mcuD's descriptor gives no "
            "electromigration limits",
            problem,
        )
        self.assertEqual(report.error, problem)
        self.assertEqual(report.unchecked, "")
        report, problems = _check(_spec(cls=IdleSpec), no_check="logic", tech=tech)
        self.assertEqual((report.unchecked, problems), ("logic", []))

    def test_a_use_hotter_than_every_column(self) -> None:
        """sky130A's limits are tabulated at 90 C alone, so a use at 125 C
        fails, never extrapolated."""
        sky130 = pdk_lib.load("sky130A")
        (problem,) = _check(_spec(pdk=sky130), tech=Tech(sky130))[1]
        self.assertIn(
            "no source covers sky130A at 125 °C: its electromigration limits "
            "are tabulated at 90 °C",
            problem,
        )

    def test_current_with_no_way_out(self) -> None:
        """Current into a piece of metal that no pin leads out of, vdd's
        without its pins, fails the test at each condition, and is the
        report's error, a line each, beside what it measured."""
        report, problems = _check(_spec(), without="vdd")
        # Five MOSFET corners, each with five passive corners, at three
        # supplies.
        self.assertEqual(len(problems), 75)
        self.assertEqual(report.error.splitlines(), problems)
        self.assertEqual(
            problems[0],
            "midway at tt, 125 °C, vdd 2.97 V: -100 uA enters a piece of vdd's "
            "metal that no pin leads out of",
        )
        self.assertIn("vss", [net.net for net in report.nets])
        self.assertIn(
            "  Current with no way out as drawn:\n    midway at tt", em.summary(report)
        )

    def test_one_entry_a_state_and_condition(self) -> None:
        """Two benches at one condition would keep one state's currents
        there in one entry, so reading them fails, naming it."""
        spec = _spec()
        condition = em.conditions_of(spec, _TECH, "//t:inverter")[0]
        with self.assertRaisesRegex(
            em.ElectromigrationError,
            "the DC states or the activities are simulated twice at one "
            "condition: midway at tt, "
            "125 °C, vdd 2.97 V",
        ):
            em._read(
                spec, [em._DcCurrents(spec, condition), em._DcCurrents(spec, condition)]
            )

    def test_the_uses_lifetime(self) -> None:
        report, problems = _check(_spec())
        self.assertEqual(problems, [])
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, "
            "vdd 2.97, 3.3 and 3.63 V",
        )
        self.assertEqual(list(report.states), ["midway"])
        (problem,) = _check(_spec(celsius=130))[1]
        self.assertIn("no source covers gf180mcuD at 130 °C", problem)
        bare = BiasedSpec(
            inverter(units.um(2), _GF180),
            _GF180,
            units.um(2),
            requirements=Lifetime(load=1),
        )
        report, (problem,) = _check(bare)
        self.assertIn(
            "//t:inverter on gf180mcuD: its requirements don't set lifetime", problem
        )
        # Nothing measured: the error alone.
        self.assertEqual(
            em.summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: not measured: {problem}",
        )

    def test_every_corner_at_the_uses_supplies(self) -> None:
        """The use's supplies and temperature, and every combination of a
        MOSFET corner and a passive corner, the typical ones first, are the
        conditions that the check simulates, and nothing else; each figure
        is named with the one at which it is worst, here the highest supply
        and the passive corner, of those that put the most through it, that
        comes first: ll and lh, whose resistors draw alike, put the same,
        and ll, which comes before lh, is named."""
        spec = _spec(celsius=85, scales=(0.8, 1.2))
        conditions = em.conditions_of(spec, _TECH, "//t:inverter")
        corners = ("tt", "ff", "ss", "fs", "sf")
        passives = ("tt", "ll", "hh", "hl", "lh")
        self.assertEqual(
            [
                (c.corner, c.passive_corner, c.temperature_c, c.supply_scale)
                for c in conditions
            ],
            [
                (corner, passive, 85, scale)
                for corner in corners
                for passive in passives
                for scale in (0.8, 1.2)
            ],
        )
        self.assertEqual(
            sorted(corners), [c.name for c in _GF180.descriptor.simulation.corners]
        )
        for corner in _GF180.descriptor.simulation.corners:
            self.assertEqual(sorted(passives), [p.name for p in corner.passive_corners])
        given: list[Condition] = []
        # As a resistor's current, which a low resistance raises.
        drawn = {"tt": 1.0, "ll": 1.2, "hh": 0.8, "hl": 0.8, "lh": 1.2}

        def simulate(
            s: Spec[units_pb2.Length, Lifetime], at: Sequence[Condition]
        ) -> dict[em.At, em.Measured]:
            given.extend(at)
            return {
                em.At("midway", c.describe()): _through_inverter(
                    0.1 * _MA * c.supply_scale * drawn[c.passive_corner]
                )
                for c in at
            }

        report, problems = _check(spec, simulate=simulate)
        self.assertEqual(problems, [])
        self.assertEqual(given, conditions)
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 85 °C, "
            "vdd 2.64 and 3.96 V",
        )
        self.assertEqual(report.limits_c, 85)
        for measured in next(n for n in report.nets if n.net == "vdd").layers:
            self.assertEqual(
                measured.worst.condition, "tt, passives ll, 85 °C, vdd 3.96 V"
            )


def _cycle(times: Sequence[float], into_y: Sequence[float]) -> em.Waveforms:
    """The inverter's currents over a period: `into_y`, at each of `times`,
    flowing from vdd through MP into y where it is positive, and out of y
    through MN to vss where it is negative; its gates and bulks none."""
    t = np.array(times, dtype=float)
    c = np.array(into_y, dtype=float)
    up, down = np.maximum(c, 0), np.maximum(-c, 0)
    none = np.zeros_like(c)
    return em.Waveforms(
        t,
        {
            "MP": {"s": up, "d": -up, "g": none, "b": none},
            "MN": {"d": down, "s": -down, "g": none, "b": none},
        },
    )


def _worst_of(
    report: verification_pb2.ElectromigrationReport, net: str
) -> verification_pb2.WireCurrent:
    """The worst wire or cut of `net`, of its limit."""
    found = next(n for n in report.nets if n.net == net)
    return max((m.worst for m in found.layers), key=lambda w: w.ratio)


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), supply("vdd2"), ground("vss")],
)
def chains(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two chains, two levels of hierarchy, X2 on a supply of its own."""
    netlist.add("X1", chain(p, pdk), a="a", y="m", vdd="vdd", vss="vss")
    netlist.add("X2", chain(p, pdk), a="m", y="y", vdd="vdd2", vss="vss")


@generator(parameters=NoParameters, ports=[inout("n"), inout("t"), ground("vss")])
def passives_parent(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A resistor whose ends it ties to n, and a capacitor from t to vss,
    each a block of its own."""
    netlist.add("X1", resistor(units.um(5), pdk), a="n", b="n", vss="vss")
    netlist.add("X2", capacitor(NoParameters(), pdk), a="t", b="vss")


def _placed(cell: Cell, block_package: circuit_pb2.Package) -> None:
    """Gives `cell` its instances' pins, on its nets, and finishes it."""
    nets = Nets(cell, block_package)
    for instance in cell.instances:
        for pin in instance.pins():
            cell.pin(nets.net(instance.name, pin.net), pin.layer, pin.rect)
    cell.freeze()


def _drawing(name: str, shapes: Sequence[Shape]) -> Cell:
    """A finished cell of `shapes`."""
    cell = Cell(name)
    for shape in shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    cell.freeze()
    return cell


class FlatTest(unittest.TestCase):
    """A cell that places others, measured flat."""

    def test_an_oriented_child_carries_what_it_does_alone(self) -> None:
        """The chain's second stage, turned and mirrored every way, carrying
        what the inverter alone does, puts the same through each wire."""
        p = units.um(2)
        drawn = inverter_layout.draw(p, _GF180)
        leaf = drawn.cell
        at = em.At("on", _TT)
        alone, problems = em.measure(
            leaf, drawn.schematic.package, _TECH, 125, {at: _through_inverter(_MA)}
        )
        self.assertEqual(problems, [])
        block = chain(p, _GF180)
        to_parent = {"a": "mid", "y": "y", "vdd": "vdd", "vss": "vss"}
        for rotation in (0, 90, 180, 270):
            for mirror in (False, True):
                with self.subTest(rotation=rotation, mirror=mirror):
                    parent = Cell(block.name)
                    parent.place("X1", leaf)
                    x2 = parent.place("X2", leaf).orient(rotation, mirror)
                    x2.move(60000 - x2.bbox.x0, 0)
                    _placed(parent, block.package)
                    report, problems = em.measure(
                        parent, block.package, _TECH, 125, {at: _through_chain(0, _MA)}
                    )
                    self.assertEqual(problems, [])
                    for net in alone.nets:
                        for measured in net.layers:
                            got = _layer(report, to_parent[net.net], measured.layer)
                            expected = measured.worst.value_ma
                            self.assertAlmostEqual(
                                got.worst.value_ma,
                                expected,
                                delta=max(1e-9 * expected, 1e-12),
                            )
                            if expected > 1e-9:
                                self.assertEqual(got.worst.instance, "X2")

    def test_two_levels_of_hierarchy(self) -> None:
        """Devices two levels down are named as the simulator names them;
        a shape there is held by the instance one level down, on its net as
        that instance names it; and the nets carry their devices' sums."""
        p = units.um(2)
        inner = chain_layout.draw(p, _GF180).cell
        block = chains(p, _GF180)
        parent = Cell(block.name)
        parent.place("X1", inner)
        x2 = parent.place("X2", inner).orient(180, True)
        x2.move(80000 - x2.bbox.x0, 0)
        _placed(parent, block.package)
        found = em.inlets(parent, block.package, _TECH)
        self.assertEqual(
            set(found.kinds),
            {
                names.inside(outer, names.inside(stage, device))
                for outer in ("X1", "X2")
                for stage in ("X1", "X2")
                for device in ("MP", "MN")
            },
        )
        flat = em.Flat.of(parent, block.package)
        self.assertTrue({("X1", "mid"), ("X2", "vdd")} <= set(flat.held))
        self.assertTrue(
            {"X1/mid", "X2/mid", "m", "vdd2"} <= {s.net for s in flat.cell.shapes}
        )
        currents: dict[str, dict[str, float]] = {}
        for outer, amperes in (("X1", 0.01 * _MA), ("X2", 0.03 * _MA)):
            for stage, times in (("X1", 1), ("X2", 2)):
                for device, terminals in _through_inverter(amperes * times).items():
                    currents[names.inside(outer, names.inside(stage, device))] = (
                        terminals
                    )
        report, problems = em.measure(
            parent, block.package, _TECH, 125, {em.At("on", _TT): currents}
        )
        self.assertEqual(problems, [])
        amperes = {net.net: net.amperes / _MA for net in report.nets}
        for net, expected in (("vdd", 0.03), ("vdd2", 0.09), ("vss", 0.12)):
            self.assertAlmostEqual(amperes[net], expected, places=9)

    def test_a_resistor_and_a_capacitor_in_a_child(self) -> None:
        """A child's resistor whose ends its parent ties to one net lets its
        current in at each end's head, not both at one; a child's
        capacitor at its plates, on the parent's nets."""
        block = passives_parent(NoParameters(), _GF180)
        child_r = block.blocks["X1"]
        (r,) = child_r.module.netlist.devices
        child_c = block.blocks["X2"]
        (c,) = child_c.module.netlist.devices
        parent = Cell(block.name)
        parent.place(
            "X1",
            _drawing(
                child_r.name,
                passives.resistors(_TECH, [("R1", r.pdk_resistor)], ()).shapes,
            ),
        )
        x2 = parent.place(
            "X2",
            _drawing(
                child_c.name, passives.capacitor(_TECH, "C1", c.pdk_capacitor).shapes
            ),
        )
        x2.move(40000, 0)
        parent.freeze()
        found = em.entering(
            parent,
            block.package,
            _TECH,
            {
                "XX1.R1": {"a": _MA, "b": -_MA, "body": 0.0},
                "XX2.C1": {"a": 2 * _MA, "b": -2 * _MA},
            },
        )
        flat = em.Flat.of(parent, block.package)
        shapes = flat.cell.shapes
        heads = sorted(
            round(float(a) / _MA, 9)
            for k, a in found.amperes.items()
            if k < len(shapes) and shapes[k].net == "n"
        )
        self.assertEqual(heads, [-0.5, -0.5, 0.5, 0.5])
        tops = sum(
            float(a)
            for k, a in found.amperes.items()
            if k < len(shapes) and shapes[k].layer == "capm"
        )
        self.assertAlmostEqual(tops / _MA, -2)
        self.assertEqual(
            {
                shapes[k].net
                for k in found.amperes
                if k < len(shapes) and shapes[k].layer == "capm"
            },
            {"t"},
        )

    def test_a_cell_drawn_elsewhere(self) -> None:
        """A cell placed whose shapes the check doesn't know, drawn
        elsewhere, fails, rather than leaving its devices' currents out."""
        block = chain(units.um(2), _GF180)
        parent = Cell(block.name)
        parent.place("X1", Cell.from_gds(block.blocks["X1"].name, b"", []))
        parent.freeze()
        with self.assertRaisesRegex(
            em.ElectromigrationError, r"has cells drawn elsewhere, .*: X1 \("
        ):
            em.Flat.of(parent, block.package)

    def test_the_childrens_arguments(self) -> None:
        """`--child` gives each child, `--known-child` what its own target
        lists, by its field; a field of no child is an error."""
        path = Path(tempfile.mkdtemp()) / "stage.textproto"
        path.write_text(text_format.MessageToString(units.um(2)))
        child = f"stage|//t:inverter|{inverter.module}:{inverter.name}|{path}"
        (found,) = em.placed([child], ["stage|vdd|m1|1.5|why, with | in it"])
        self.assertEqual(
            (found.child.target, found.child.parameters), ("//t:inverter", units.um(2))
        )
        self.assertEqual(
            found.known, {("vdd", "m1"): em.Known(1.5, "why, with | in it")}
        )
        with self.assertRaisesRegex(ValueError, "names no child's field: other"):
            em.placed([child], ["other|vdd|m1|2|why"])

    def test_who_holds_a_cross_section_and_a_cut(self) -> None:
        """A cross-section or a cut whose shapes the cell of one instance
        one level down holds is held by it; one that crosses the cell's own
        shapes too, or a cut of the cell's own, isn't."""
        cell = Cell("held")
        cell.add("m1", Rect(0, 0, 10000, 400), "a")
        cell.add("m1", Rect(10000, 0, 20000, 400), "a")
        cell.add("m2", Rect(1000, 0, 2000, 1000), "a")
        cell.add("via1", Rect.centered(1500, 200, 260, 260), "a")
        cell.add("m2", Rect(15000, 0, 16000, 1000), "a")
        cell.add("via1", Rect.centered(15500, 200, 260, 260), "a")
        mine, its = ("X1", "q"), ("", "")
        held = [mine, its, mine, mine, its, its]
        network = em.networks(cell, _TECH, held=held)["a"]
        by_place = {
            (s.axis, s.at): network.holder(s)
            for s in network.sections
            if s.layer == "m1" and s.axis == "x"
        }
        self.assertEqual(by_place[("x", 10000.0)], its)
        self.assertTrue(
            all(h == mine for (axis, at), h in by_place.items() if at < 10000)
        )
        self.assertTrue(
            all(h == its for (axis, at), h in by_place.items() if at >= 10000)
        )
        self.assertEqual(
            sorted((c.x_nm, c.held) for c in network.cuts if c.layer == "via1"),
            [(1500.0, mine), (15500.0, its)],
        )


class ActivityTest(unittest.TestCase):
    """An activity's currents, each wire held over its period to the
    figures that the PDK limits."""

    def test_the_figures_of_a_current_over_a_period(self) -> None:
        """Its time average's size; its average over the direction with
        the higher peak; its larger direction's average; and its RMS: each
        exact for a current linear between times, also where it changes
        sign within a step."""
        one = np.array([[1.0]])
        figures = em._over_period(
            one, np.array([[0.0, 2.0, 0.0, -1.0, 0.0]]), np.arange(5.0)
        )
        np.testing.assert_allclose(figures[0], [0.25, 0.5, 0.5, np.sqrt(5 / 6)])
        figures = em._over_period(one, np.array([[1.0, -1.0]]), np.array([0.0, 1.0]))
        np.testing.assert_allclose(
            figures[0], [0, 0.25, 0.25, np.sqrt(1 / 3)], atol=1e-15
        )
        # A tall short pulse one way and a long low current the other: the
        # higher peak, not the larger average, chooses the direction.
        figures = em._over_period(
            one,
            np.array([[0.0, 4.0, 0.0, -1.0, -1.0, -1.0, 0.0]]),
            np.array([0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0]),
        )
        np.testing.assert_allclose(figures[0][:3], [0.2, 0.4, 0.6])
        # Two regions' currents, a wire carrying their difference.
        figures = em._over_period(
            np.array([[1.0, -1.0], [2.0, 0.0]]),
            np.array([[1.0, 1.0], [1.0, 1.0]]),
            np.array([0.0, 1.0]),
        )
        np.testing.assert_allclose(figures, [[0, 0, 0, 0], [2, 2, 2, 2]])

    def test_the_limits_that_each_pdk_holds_a_current_to(self) -> None:
        """GF180MCU holds a reversing current's average over the direction
        with the higher peak to its bidirectional limit, and gives no RMS
        limit; SKY130, which gives no bidirectional limit, each direction's
        average to its steady limit, and its metals' RMS to their RMS
        limit. A layer that no source limits is reported by its values."""
        sky130 = Tech(pdk_lib.load("sky130A"))
        nan = float("nan")
        cases = [
            (_TECH, 125, "m1", "", (0.67, 1.0, nan, nan)),
            (_TECH, 125, "contact", "poly", (0.14, 0.21, nan, nan)),
            (_TECH, 125, "capm", "", (0.0, nan, 0.0, nan)),
            (sky130, 90, "m1", "", (2.8, nan, 2.8, 6.1)),
            (sky130, 90, "via1", "", (0.29, nan, 0.29, nan)),
            (sky130, 90, "li", "", (0.0, nan, 0.0, nan)),
        ]
        for tech, celsius, layer, below, expected in cases:
            with self.subTest(pdk=tech.name, layer=layer):
                np.testing.assert_equal(
                    em._figure_limits(tech, celsius, layer, below), expected
                )

    def test_a_wire_whose_current_reverses(self) -> None:
        """On gf180mcuD, 0.9 mA in for 0.4 of the period and 0.45 mA out
        for as long, through a 0.4 um wire to its pin: held to the
        bidirectional limit, 1.0 mA per um, by its average in the direction
        with the higher peak, 0.36 mA, 0.9 mA per um, rather than to the
        steady limit, 0.67, by its time average, 0.18 mA, 0.45 mA per um;
        and its contact alike, against 0.28 mA a cut."""
        cell = Cell("wire")
        _wire(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        times = np.array([0.0, 0.1, 0.4, 0.5, 0.6, 0.9, 1.0])
        into = np.array([0, 0.9, 0.9, 0, -0.45, -0.45, 0]) * _MA
        report, problems = em.measure_entering(
            cell,
            _TECH,
            125,
            {em.At("cycling", _TT): em.Entering({0: into}, {0: np.abs(into)}, times)},
        )
        self.assertEqual(problems, [])
        (net,) = report.nets
        # What it carries, on average over the period, either way.
        self.assertAlmostEqual(net.amperes / _MA, 0.54)
        m1 = _layer(report, "a", "m1").worst
        self.assertEqual((m1.figure, m1.limit_ma), ("bidirectional", 1.0))
        self.assertAlmostEqual(m1.value_ma, 0.9, places=6)
        self.assertAlmostEqual(m1.ratio, 0.9, places=6)
        contact = _layer(report, "a", "contact").worst
        self.assertEqual((contact.figure, contact.limit_ma), ("bidirectional", 0.28))
        self.assertAlmostEqual(contact.value_ma, 0.36, places=6)
        self.assertIn(
            "0.9 mA per um averaged over the direction with the higher peak, m1 "
            "0.4 um wide",
            em.summary(report),
        )

    def test_a_current_mostly_one_way_is_held_by_its_average(self) -> None:
        """On gf180mcuD, 1 mA in for half the period and 0.1 mA out for the
        other half, through the 0.4 um wire: its time average, 0.45 mA,
        1.12 mA per um, 1.68 of the steady limit, binds, where the
        manual's rule for a current that reverses, its average in the
        direction with the higher peak, 0.5 mA, 1.25 mA per um, against the
        bidirectional limit, would hold it to 1.25 of that: the check holds
        a current to both, stricter by up to the two limits' ratio, 1.5."""
        cell = Cell("wire")
        _wire(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        times = np.array([0.0, 0.5, 0.5, 1.0])
        into = np.array([1.0, 1.0, -0.1, -0.1]) * _MA
        report, problems = em.measure_entering(
            cell,
            _TECH,
            125,
            {em.At("pulsed", _TT): em.Entering({0: into}, {0: np.abs(into)}, times)},
        )
        self.assertEqual(problems, [])
        m1 = _layer(report, "a", "m1")
        self.assertEqual((m1.worst.figure, m1.worst.limit_ma), ("average", 0.67))
        self.assertAlmostEqual(m1.worst.value_ma, 1.125, places=6)
        self.assertAlmostEqual(m1.worst.ratio, 1.125 / 0.67, places=6)
        self.assertEqual(len(m1.over), 1)
        figures = em._over_period(np.array([[1.0]]), into[None, :], times)
        np.testing.assert_allclose(figures[0] / _MA, [0.45, 0.5, 0.5, np.sqrt(0.505)])

    def test_currents_that_dont_balance_at_some_time(self) -> None:
        """Over an activity, what enters diffusion that no contact joins to
        metal, and what enters a piece of metal that no pin leads out of,
        balance at each time of the period, not on average: a current in
        and out again within the period fails, named at its worst time."""
        cell = Cell("wire")
        _wire(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        loose = len(cell.shapes)
        cell.add("diff", Rect(0, 5000, 400, 5400), "b")
        times = np.array([0.0, 0.25, 0.5, 0.75, 1.0])
        swing = np.array([0.0, 1.0, 0.0, -1.0, 0.0]) * _MA
        report, problems = em.measure_entering(
            cell,
            _TECH,
            125,
            {
                em.At("swinging", _TT): em.Entering(
                    {0: swing, loose: swing},
                    {0: np.abs(swing), loose: np.abs(swing)},
                    times,
                )
            },
        )
        (problem,) = problems
        self.assertEqual(
            problem,
            f"swinging at {_TT}: 1000 uA enters b's diff at {Rect(0, 5000, 400, 5400)}, "
            "which no contact joins to metal",
        )
        report, problems = em.measure_entering(
            without_pins(cell, "a"),
            _TECH,
            125,
            {
                em.At("swinging", _TT): em.Entering(
                    {0: swing}, {0: np.abs(swing)}, times
                )
            },
        )
        (problem,) = problems
        self.assertEqual(
            problem,
            f"swinging at {_TT}: 1000 uA enters a piece of a's metal that no pin "
            "leads out of, at its worst time",
        )

    def test_a_period_outside_the_transient(self) -> None:
        times = np.array([0.0, 1e-9, 2e-9])
        currents = {"M1": {"d": np.zeros(3)}}
        found = em.Waveforms.over(times, currents, 1e-9, 2e-9)
        self.assertEqual(found.times.tolist(), [1e-9, 2e-9])
        for start, stop in ((-1e-9, 2e-9), (1e-9, 3e-9), (2e-9, 2e-9)):
            with self.subTest(start=start, stop=stop):
                with self.assertRaisesRegex(
                    em.ElectromigrationError,
                    "isn't within the transient's 0 s to 2e-09 s",
                ):
                    em.Waveforms.over(times, currents, start, stop)

    def test_an_output_that_charges_and_discharges(self) -> None:
        """On gf180mcuD, y's current reverses between its pin and the
        drains, where both halves of the period pass; but each drain's
        strap and contacts carry one half, one way, which the steady
        limit holds tighter. vdd's doesn't reverse, and is held to the
        steady limit by its average, as a DC state's current is, 0.4 of
        what a steady current of the pulses' height puts through it."""
        cell, package = _drawn()
        times = [0.0, 0.1, 0.4, 0.5, 0.6, 0.9, 1.0]
        amperes = 0.1 * _MA
        cycle = _cycle(times, [0, amperes, amperes, 0, -amperes, -amperes, 0])
        report, problems = em.measure(
            cell, package, _TECH, 125, {em.At("cycling", _TT): cycle}
        )
        self.assertEqual(problems, [])
        self.assertEqual(
            (list(report.states), list(report.activities)), ([], ["cycling"])
        )
        y = next(n for n in report.nets if n.net == "y")
        figures = {m.layer: (m.worst.figure, m.worst.limit_ma) for m in y.layers}
        self.assertEqual(figures["m1"], ("average", 0.67))
        self.assertEqual(figures["contact"], ("average", 0.18))
        for net in ("vdd", "vss"):
            found = next(n for n in report.nets if n.net == net)
            self.assertEqual({m.worst.figure for m in found.layers}, {"average"})
        steady, _ = em.measure(
            cell, package, _TECH, 125, {em.At("on", _TT): _through_inverter(amperes)}
        )
        for net in ("vdd", "vss"):
            self.assertAlmostEqual(
                _worst_of(report, net).value_ma / _worst_of(steady, net).value_ma, 0.4
            )
        amperes_of = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(amperes_of["vdd"] / amperes, 0.4)
        self.assertIn("; the activity cycling\n", em.summary(report))

    def test_pulses_on_sky130A(self) -> None:
        """On sky130A, short pulses each way are held to the RMS limit on
        the metals, where it is the nearer, and on the cuts, which have
        none, by each direction's average to the steady limit."""
        sky130 = pdk_lib.load("sky130A")
        drawn = inverter_layout.draw(units.um(2), sky130)
        amperes = 0.1 * _MA
        times = [0.0, 0.01, 0.04, 0.05, 0.5, 0.51, 0.54, 0.55, 1.0]
        into_y = [0, amperes, amperes, 0, 0, -amperes, -amperes, 0, 0]
        report, problems = em.measure(
            drawn.cell,
            drawn.schematic.package,
            Tech(sky130),
            90,
            {em.At("cycling", "tt, 90 °C, vdd 1.8 V"): _cycle(times, into_y)},
        )
        self.assertEqual(problems, [])
        cuts = {"mcon", "via1", "via2", "via3", "via4"}
        y = next(n for n in report.nets if n.net == "y")
        figures = set()
        for measured in y.layers:
            if not measured.worst.limit_ma:
                continue
            with self.subTest(layer=measured.layer):
                figure = measured.worst.figure
                figures.add(figure)
                if measured.layer in cuts:
                    # A cut that only one half of the period passes holds
                    # its average, as large as its direction's.
                    self.assertIn(figure, ("average", "each direction"))
                else:
                    self.assertEqual(figure, "rms")
                    self.assertEqual(
                        measured.worst.limit_ma,
                        Tech(sky130).reversing_limit(measured.layer, 90, "rms"),
                    )
        self.assertIn("rms", figures)


class SimulationTest(unittest.TestCase):
    """A DC state's currents, simulated."""

    def test_the_pools_benches_give_the_devices_currents(self) -> None:
        """At every MOSFET corner with every passive corner and each of the
        use's supplies, at its temperature, a bench each, whose two stages
        give what the operating point does in process; both supplies carry
        what flows through the inverter, the most at the fast corner and the
        highest supply, where the report names its wires' worst, with the
        typical passives, as the inverter has no resistor, so that every
        passive corner gives the same."""
        spec = _spec()
        conditions = em.conditions_of(spec, _TECH, "//t:inverter")
        self.assertEqual(len(conditions), 75)
        prepared = em.simulated(spec, conditions)
        self.assertEqual(
            list(prepared), [em.At("midway", c.describe()) for c in conditions]
        )
        state = next(s for s in dc_states(BiasedSpec) if s.name == "midway")
        for condition in (conditions[0], conditions[-1]):
            direct = operating_point.device_currents(
                state.testbench(spec, condition), spec.dut, condition
            )
            found = prepared[em.At("midway", condition.describe())]
            assert not isinstance(found, em.Waveforms)
            self.assertEqual(set(found), {"MP", "MN"})
            for device, terminals in direct.items():
                for terminal, amperes in terminals.items():
                    self.assertAlmostEqual(
                        found[device][terminal], amperes, delta=1e-12
                    )
        through = {
            at: currents["MN"]["d"]
            for at, currents in prepared.items()
            if not isinstance(currents, em.Waveforms)
        }
        most = max(through, key=lambda at: through[at])
        self.assertEqual(most.condition, "ff, 125 °C, vdd 3.63 V")
        nominal = em.At("midway", conditions[1].describe())
        self.assertEqual(nominal.condition, "tt, 125 °C, vdd 3.3 V")
        self.assertGreater(through[most], 1.1 * through[nominal])
        cell, package = _drawn()
        report, problems = em.measure(cell, package, _TECH, 125, prepared)
        self.assertEqual(problems, [])
        amperes = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(amperes["vdd"] / through[most], 1, places=3)
        self.assertAlmostEqual(amperes["vss"] / through[most], 1, places=3)
        worst = _layer(report, "vdd", "m1").worst
        self.assertEqual(worst.condition, most.condition)
        self.assertEqual(em.catalog(_spec(cls=IdleSpec), []).entries, [])
        self.assertEqual(
            em.conditions_of(_spec(cls=IdleSpec), _TECH, "//t:inverter"), []
        )

    def test_an_activitys_benches_give_the_devices_currents(self) -> None:
        """The inverter's input cycling, at every MOSFET corner with every
        passive corner and each of the use's supplies, which its circuit,
        without the PDK's resistors and capacitors, simulates once for every
        passive corner: the devices placed in the testbench, each
        terminal through a 0 V source, give each terminal's current over
        the transient's last period, whose terminals' currents add up to
        nothing, device by device; vdd carries at least the load's charge
        each period, the most at the highest supply. The layout carries
        them with nothing left over, the output's current reversing."""
        spec = _spec(cls=LogicSpec)
        conditions = em.conditions_of(spec, _TECH, "//t:inverter")
        self.assertEqual(len(conditions), 75)
        prepared = em.simulated(spec, conditions)
        self.assertEqual(
            list(prepared), [em.At("cycling", c.describe()) for c in conditions]
        )
        supplied: dict[str, float] = {}
        for condition in conditions:
            found = prepared[em.At("cycling", condition.describe())]
            assert isinstance(found, em.Waveforms)
            self.assertAlmostEqual(found.times[0], PERIOD_S, delta=1e-18)
            self.assertAlmostEqual(found.times[-1], 2 * PERIOD_S, delta=1e-18)
            self.assertEqual(set(found.currents), {"MP", "MN"})
            for device, terminals in found.currents.items():
                total = sum(terminals.values())
                size = sum(np.abs(w) for w in terminals.values())
                self.assertLess(
                    float(np.max(np.abs(total) - 1e-6 * size)), 1e-12, device
                )
            charge = float(found.currents["MP"]["s"] @ em._trapezoid(found.times))
            self.assertGreater(charge, LOAD_F * condition.vdd)
            supplied[condition.describe()] = charge / PERIOD_S
        self.assertEqual(
            max(supplied, key=lambda at: supplied[at])[-8:], "vdd 3.63 V"[-8:]
        )
        cell, package = _drawn()
        report, problems = em.measure(cell, package, _TECH, 125, prepared)
        self.assertEqual(problems, [])
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertLessEqual(
            {m.worst.figure for n in report.nets for m in n.layers},
            {"average", "bidirectional"},
        )
        report, problems = _check(spec, simulate=em.simulated)
        self.assertEqual(problems, [])
        self.assertEqual(
            em.summary(report).splitlines()[0],
            f"Electromigration of {cell.name} on gf180mcuD, at a junction of "
            "125 °C, held to the limits of 125 °C; the activity cycling at tt, "
            "ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, "
            "3.3 and 3.63 V",
        )


if __name__ == "__main__":
    unittest.main()
