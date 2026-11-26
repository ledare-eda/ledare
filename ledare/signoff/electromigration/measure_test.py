"""Tests measure.py: a cell's currents measured, on cells of its own on
gf180mcuD and sky130A, with currents given rather than simulated: the
worst of every state at every condition, a block of blocks measured flat,
an activity's currents over its period, and what the network can't carry
as drawn; and the balance that it holds currents to, and the units of its
figures."""

from __future__ import annotations

import dataclasses
import math
import unittest
from collections.abc import Mapping, Sequence
from typing import TypeVar

import numpy as np
import numpy.typing as npt
from scipy import sparse

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import names
from ledare.layout.cell import Cell, Nets
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Netlist, generator, ground, inp, out, supply
from ledare.signoff import verification_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Entering, Waveforms
from ledare.signoff.electromigration.figures import over_period
from ledare.signoff.electromigration.inlets import inlets
from ledare.signoff.electromigration.measure import (
    Units,
    measure,
    measure_entering,
    unbalanced,
)
from ledare.signoff.electromigration.network import Cut, Network, Section
from ledare.signoff.electromigration.report import known_problems, summary
from ledare.signoff.electromigration.shapes import ElectromigrationError, Flat
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    TT,
    chain,
    diffusion,
    drawn_capacitors,
    drawn_chain,
    drawn_inverter,
    inverter_layout,
    layer_of,
    loop,
    split,
    through_chain,
    through_inverter,
    wired,
    without_pins,
)

# A current at a DC state, or at each time of a period.
_Amperes = TypeVar("_Amperes", float, npt.NDArray[np.float64])


def _state(amperes: Mapping[int, float]) -> Entering:
    """What enters each region at a state, each one device's current."""
    return Entering(dict(amperes), {r: abs(a) for r, a in amperes.items()})


def _measured(
    cell: Cell,
    states: Mapping[str, Mapping[int, float]],
    conditions: Mapping[str, Mapping[str, Mapping[int, float]]] | None = None,
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """`cell` measured at 125 °C, with `states` entering its regions at the
    typical corner and the nominal supply, and at the `conditions` given,
    each the states there."""
    found = {At(name, TT): _state(amperes) for name, amperes in states.items()}
    for condition, at in (conditions or {}).items():
        found |= {At(name, condition): _state(a) for name, a in at.items()}
    return measure_entering(cell, TECH, 125, found)


def _contactless(cell: Cell, at: At, found: Entering) -> list[str]:
    """The problems of what enters diffusion, a tap or poly that no contact
    joins to metal, at `at`, of what enters `cell`'s regions, `found`."""
    _, problems = measure_entering(cell, TECH, 125, {at: found})
    return [p for p in problems if p.endswith("which no contact joins to metal")]


def _cycle(times: Sequence[float], into_y: Sequence[float]) -> Waveforms:
    """The inverter's currents over a period: `into_y`, at each of `times`,
    flowing from vdd through MP into y where it is positive, and out of y
    through MN to vss where it is negative; its gates and bulks none."""
    t = np.array(times, dtype=float)
    c = np.array(into_y, dtype=float)
    up, down = np.maximum(c, 0), np.maximum(-c, 0)
    none = np.zeros_like(c)
    return Waveforms(
        t,
        {
            "MP": {"s": up, "d": -up, "g": none, "b": none},
            "MN": {"d": down, "s": -down, "g": none, "b": none},
        },
    )


def _through_plates(
    first: _Amperes, second: _Amperes
) -> dict[str, dict[str, _Amperes]]:
    """`drawn_capacitors`' currents: `first` into b from a1 through C1, and
    `second` out of b to a2 through C2, into each terminal."""
    return {
        "C1": {"a": first, "b": -first},
        "C2": {"a": -second, "b": second},
    }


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


def _placed(cell: Cell, block_package: circuit_pb2.Package) -> None:
    """Gives `cell` its instances' pins, on its nets, and finishes it."""
    nets = Nets(cell, block_package)
    for instance in cell.instances:
        for pin in instance.pins():
            cell.pin(nets.net(instance.name, pin.net), pin.layer, pin.rect)
    cell.freeze()


class MeasureTest(unittest.TestCase):
    """A cell's currents, the worst of every state and condition, and what
    isn't reported."""

    def test_the_inverters_currents(self) -> None:
        """Its supplies carry what flows through it; y carries nothing
        through its pin, but from MP's drain to MN's; at 0.1 mA nothing is
        over a limit."""
        cell, package = drawn_inverter()
        report, problems = measure(
            cell, package, TECH, 125, {At("on", TT): through_inverter(0.1 * MA)}
        )
        self.assertEqual(problems, [])
        self.assertEqual((report.temperature_c, report.limits_c), (125, 125))
        amperes = {net.net: net.amperes for net in report.nets}
        self.assertEqual(set(amperes), {"vdd", "vss", "y"})
        for net in ("vdd", "vss", "y"):
            self.assertAlmostEqual(amperes[net] / MA, 0.1)
        vdd = next(net for net in report.nets if net.net == "vdd")
        layers = [m.layer for m in vdd.layers]
        self.assertEqual(layers[0], "m1")
        self.assertIn("contact", layers)
        for measured in vdd.layers:
            self.assertLess(measured.worst.ratio, 1)
            self.assertFalse(measured.over)
            self.assertEqual(measured.worst.state, "on")
        self.assertEqual(known_problems(report, {}), [])
        self.assertIn("0 wires and 0 cuts over their limits", summary(report))

    def test_the_worst_set_of_resistances(self) -> None:
        """A loop of a 0.3 um m1 path and a 0.8 um m2 path, which a via1
        joins at either end: at the high resistances, the vias' rise most
        and push the current into the m1 path, whose worst the report names
        high; the m2 path's is at the typical ones; the contact, in series
        with both, carries the same at every set, which names typical."""
        cell = Cell("sets")
        region = loop(cell, 300, 800, "m2")
        report, problems = _measured(cell, {"on": {region: MA}})
        self.assertEqual(problems, [])
        m1 = layer_of(report, "a", "m1")
        self.assertEqual(m1.worst.resistances, "high")
        self.assertEqual(m1.worst.width_um, 0.3)
        self.assertGreater(m1.worst.value_ma * 0.3, 0.75)
        self.assertEqual(layer_of(report, "a", "m2").worst.resistances, "typical")
        contact = layer_of(report, "a", "contact")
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
            regions[net] = diffusion(cell, net, Rect.centered(1000, y + 200, 360, 360))
            cell.add("m1", Rect(0, y, 10000, y + 400), net)
            cell.pin(net, "m1", Rect(9600, y, 10000, y + 400))
        a, b, c = (regions[net] for net in "abc")
        ff = "ff, 125 °C, vdd 3.63 V"
        report, problems = _measured(
            cell,
            {
                "idle": {a: MA, b: 0.1 * MA, c: 0.2 * MA},
                "loaded": {a: 0.5 * MA, b: 0.2 * MA, c: 0.2 * MA},
            },
            {
                ff: {
                    "idle": {a: 0.8 * MA, b: 0.1 * MA, c: 0.2 * MA},
                    "loaded": {a: 0.4 * MA, b: 0.3 * MA, c: 0.2 * MA},
                }
            },
        )
        self.assertEqual(problems, [])
        self.assertEqual(list(report.states), ["idle", "loaded"])
        for net, state, condition, amperes in (
            ("a", "idle", TT, 1.0),
            ("b", "loaded", ff, 0.3),
            ("c", "idle", TT, 0.2),
        ):
            with self.subTest(net=net):
                worst = layer_of(report, net, "m1").worst
                self.assertEqual((worst.state, worst.condition), (state, condition))
                self.assertAlmostEqual(worst.value_ma, amperes / 0.4, places=3)
                contact = layer_of(report, net, "contact").worst
                self.assertEqual((contact.state, contact.condition), (state, condition))
                carried = next(n.amperes for n in report.nets if n.net == net)
                self.assertAlmostEqual(carried / MA, amperes)
        self.assertIn(f"; loaded at {ff}, typical resistances", summary(report))

    def test_a_piece_of_metal_without_a_pin(self) -> None:
        """Two contacts on a's metal, which no pin leads out of: what enters
        one leaves through the other ("no pin"); the currents into it
        balance within 0.1 % of their sizes at each state, held to that
        state's own, or the test fails."""
        cell = Cell("pinless")
        first = diffusion(cell, "a", Rect(0, 0, 400, 400))
        second = diffusion(cell, "a", Rect(19600, 0, 20000, 400))
        cell.add("m1", Rect(0, 0, 20000, 400), "a")
        report, problems = _measured(
            cell,
            {
                "on": {first: MA, second: -MA},
                "near": {first: MA, second: -0.9995 * MA},
            },
        )
        self.assertEqual(problems, [])
        m1 = layer_of(report, "a", "m1")
        self.assertAlmostEqual(m1.worst.value_ma, 2.5, places=3)
        self.assertEqual(
            m1.worst.exit,
            "no pin, so what enters it leaves through its other terminals",
        )
        _, problems = _measured(
            cell,
            {
                "off": {first: MA, second: -0.99 * MA},
                "big": {first: 10 * MA, second: -10 * MA},
                "small": {first: 1e-6, second: -0.99e-6},
            },
        )
        self.assertEqual(
            problems,
            [
                f"off at {TT}: 10 uA enters a piece of a's metal that no pin "
                "leads out of",
                f"small at {TT}: 0.01 uA enters a piece of a's metal that no pin "
                "leads out of",
            ],
        )

    def test_what_the_floor_leaves_out_of_a_piece_without_a_pin(self) -> None:
        """On b's bottom plate, which no pin leads out of, C1 lets in 1.2 pA
        and C2, which draws less than 1 pA, would let out 0.4 pA: with C2's
        current, 0.8 pA is left, under 1 pA, so the piece balances, and it
        balances with C2's left out too, at a DC state and at each time of a
        period, as the balance tolerates what the floor leaves out."""
        cell, package = drawn_capacitors()
        times = np.linspace(0, 1e-9, 3)
        ones = np.ones(3)
        report, problems = measure(
            cell,
            package,
            TECH,
            125,
            {
                At("on", TT): _through_plates(1.2e-12, 4e-13),
                At("cycling", TT): Waveforms(
                    times, _through_plates(1.2e-12 * ones, 4e-13 * ones)
                ),
            },
        )
        self.assertEqual(problems, [])
        # The bottom plate carries C1's current from where it enters to where
        # it leaves, through its other terminals.
        carried = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(carried["b"], 1.2e-12, delta=1e-21)

    def test_an_imbalance_beyond_what_the_floor_left_out_fails(self) -> None:
        """Where C1 lets 5 pA into b's bottom plate, which no pin leads out
        of, 4.6 pA is left with C2's 0.4 pA, more than C2's current could
        explain: the piece fails, at a DC state and over a period, as it
        would with C2's current let in."""
        cell, package = drawn_capacitors()
        times = np.linspace(0, 1e-9, 3)
        ones = np.ones(3)
        _, problems = measure(
            cell,
            package,
            TECH,
            125,
            {
                At("on", TT): _through_plates(5e-12, 4e-13),
                At("cycling", TT): Waveforms(
                    times, _through_plates(5e-12 * ones, 4e-13 * ones)
                ),
            },
        )
        self.assertEqual(
            problems,
            [
                f"on at {TT}: 5e-06 uA enters a piece of b's metal that no pin "
                "leads out of",
                f"cycling at {TT}: 5e-06 uA enters a piece of b's metal that no "
                "pin leads out of, at its worst time",
            ],
        )

    def test_what_the_floor_left_out_of_a_piece_by_its_share(self) -> None:
        """What the floor left out is tolerated on a piece by the piece's
        share of each region, and at each time on its own: the left piece of
        `split`, which no pin leads out of, takes half of the diffusion's
        2.2 pA and 2.6 pA, 1.1 pA and 1.3 pA, beside half of the 0.8 pA and
        0.4 pA left out of it, 0.4 pA and 0.2 pA, so that 1.1 pA could be 0.7
        pA with every current and balances, and 1.3 pA couldn't be under 1.1
        pA and fails; at two DC states, and at two times of a period."""
        cell = Cell("split")
        region = split(cell)
        into, out = np.array([2.2e-12, 2.6e-12]), np.array([8e-13, 4e-13])
        states = {
            At(name, TT): Entering(
                {region: float(a)}, {region: float(a)}, None, {region: float(q)}
            )
            for name, a, q in zip(("early", "late"), into, out)
        }
        _, problems = measure_entering(cell, TECH, 125, states)
        self.assertEqual(
            problems,
            [
                f"late at {TT}: 1.3e-06 uA enters a piece of a's metal that no pin "
                "leads out of"
            ],
        )
        times = np.array([0.0, 1e-9])
        _, problems = measure_entering(
            cell,
            TECH,
            125,
            {
                At("cycling", TT): Entering(
                    {region: into}, {region: into}, times, {region: out}
                )
            },
        )
        self.assertEqual(
            problems,
            [
                f"cycling at {TT}: 1.3e-06 uA enters a piece of a's metal that no "
                "pin leads out of, at its worst time"
            ],
        )
        # The first sample alone, at each time of a period, balances.
        _, problems = measure_entering(
            cell,
            TECH,
            125,
            {
                At("cycling", TT): Entering(
                    {region: np.full(2, into[0])},
                    {region: np.full(2, into[0])},
                    times,
                    {region: np.full(2, out[0])},
                )
            },
        )
        self.assertEqual(problems, [])

    def test_a_current_that_isnt_finite(self) -> None:
        """A passive's current that isn't finite at a DC state or at any
        time, as a simulation that didn't converge gives, fails, rather than
        reading as none, or widening the balance of b's bottom plate, where
        C1's 5 pA would fail."""
        cell, package = drawn_capacitors()
        times = np.linspace(0, 1e-9, 3)
        for measured, at in (
            (_through_plates(5e-12, math.nan), ""),
            (
                Waveforms(
                    times,
                    _through_plates(
                        np.full(3, 5e-12), np.array([3e-13, math.nan, 3e-13])
                    ),
                ),
                " at a time of the period",
            ),
        ):
            with self.assertRaisesRegex(
                ElectromigrationError,
                f"C2's current into its a is nan{at}, not a finite current",
            ):
                measure(cell, package, TECH, 125, {At("on", TT): measured})

    def test_what_isnt_reported(self) -> None:
        """A net that carries less than 1 pA, leakage."""
        cell = Cell("leaky")
        region = diffusion(cell, "a", Rect(0, 0, 400, 400))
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
            regions.append(
                diffusion(cell, "a", Rect.centered(x + 200, -1700, 360, 360))
            )
        report, problems = _measured(cell, {"on": dict.fromkeys(regions, 0.15 * MA)})
        self.assertEqual(problems, [])
        m1 = layer_of(report, "a", "m1")
        # The rail's worst is across it, at its middle's height; the arm's
        # across the arm, at its middle's place along x.
        self.assertEqual(
            sorted((w.x_um == 21.85, w.y_um == 0.15) for w in m1.over),
            [(False, True), (True, False)],
        )
        self.assertAlmostEqual(m1.worst.value_ma, 1.5 / 0.3, places=3)
        self.assertIn("m1: ", summary(report))
        self.assertIn("; 2 wires over the limit", summary(report))
        self.assertIn("2 wires and 0 cuts over their limits", summary(report))

    def test_cuts_that_meet_at_a_corner_on_a_pad(self) -> None:
        """Two via1s, left and right, and two via2s, below and above, alternate
        corner to corner on an m2 pad, as at the preamplifier's vss landing
        on gf180mcuD: the current crosses the pad from each via1 to the
        via2s, half of the 0.1 mA that the rail below brings across the
        0.8 um pad at the via2s' sides, at every size of the mesh. A cut
        joins only the cells under it, as its edges are grid lines, so no
        cell that straddles two cuts' corners joins them past the pad."""
        cell = Cell("landing")
        region = diffusion(cell, "a", Rect.centered(-4000, 400, 360, 360))
        cell.add("m1", Rect(-4500, 150, 1020, 650), "a")
        cell.add("m2", Rect(0, 0, 1020, 800), "a")
        for x in (120, 640):
            cell.add("via1", Rect(x, 270, x + 260, 530), "a")
        for y in (10, 530):
            cell.add("via2", Rect(380, y, 640, y + 260), "a")
        cell.add("m3", Rect(370, -50, 650, 10000), "a")
        cell.pin("a", "m3", Rect(370, 9000, 650, 10000))
        for size in (1.0, 0.5):
            with self.subTest(size=size):
                report, problems = measure_entering(
                    cell, TECH, 125, {At("on", TT): _state({region: 0.1 * MA})}, size
                )
                self.assertEqual(problems, [])
                m2 = layer_of(report, "a", "m2").worst
                self.assertAlmostEqual(m2.value_ma, 0.05 / 0.8, places=9)
                self.assertEqual(m2.width_um, 0.8)

    def test_a_cooler_junction_takes_a_hotter_column(self) -> None:
        cell, package = drawn_inverter()
        on = {At("on", TT): through_inverter(MA)}
        report, _ = measure(cell, package, TECH, 90, on)
        self.assertEqual(report.limits_c, 110)
        with self.assertRaisesRegex(ValueError, "no source covers gf180mcuD at 130 °C"):
            measure(cell, package, TECH, 130, on)


class FlatTest(unittest.TestCase):
    """A cell that places others, measured flat."""

    def test_an_oriented_child_carries_what_it_does_alone(self) -> None:
        """The chain's second stage, turned and mirrored every way, carrying
        what the inverter alone does, puts the same through each wire, beside
        the first stage, level with it, as alone."""
        p = units.um(2)
        drawn = inverter_layout.draw(p, GF180)
        leaf = drawn.cell
        at = At("on", TT)
        alone, problems = measure(
            leaf, drawn.schematic.package, TECH, 125, {at: through_inverter(MA)}
        )
        self.assertEqual(problems, [])
        block = chain(p, GF180)
        to_parent = {"a": "mid", "y": "y", "vdd": "vdd", "vss": "vss"}
        for rotation in (0, 90, 180, 270):
            for mirror in (False, True):
                with self.subTest(rotation=rotation, mirror=mirror):
                    parent = Cell(block.name)
                    parent.place("X1", leaf)
                    x2 = parent.place("X2", leaf).orient(rotation, mirror)
                    # Level with X1, whose edges cross X2's along x: each
                    # piece of a net's metal is meshed on its own edges.
                    x2.move(60000 - x2.bbox.x0, 0)
                    _placed(parent, block.package)
                    report, problems = measure(
                        parent, block.package, TECH, 125, {at: through_chain(0, MA)}
                    )
                    self.assertEqual(problems, [])
                    for net in alone.nets:
                        # A figure within 1e-9 of its net's largest: a layer
                        # that carries next to nothing carries the rounding
                        # of its net's currents, which the factorization's
                        # order, another for the flat cell, moves.
                        largest = max(m.worst.value_ma for m in net.layers)
                        for measured in net.layers:
                            got = layer_of(report, to_parent[net.net], measured.layer)
                            expected = measured.worst.value_ma
                            self.assertAlmostEqual(
                                got.worst.value_ma,
                                expected,
                                delta=max(1e-9 * largest, 1e-12),
                            )
                            if expected > 1e-9:
                                self.assertEqual(got.worst.instance, "X2")

    def test_two_levels_of_hierarchy(self) -> None:
        """Devices two levels down are named as the simulator names them;
        a shape there is held by the instance one level down, on its net as
        that instance names it; and the nets carry their devices' sums."""
        p = units.um(2)
        inner = drawn_chain(p, GF180).cell
        block = chains(p, GF180)
        parent = Cell(block.name)
        parent.place("X1", inner)
        x2 = parent.place("X2", inner).orient(180, True)
        x2.move(80000 - x2.bbox.x0, 0)
        _placed(parent, block.package)
        found = inlets(parent, block.package, TECH)
        self.assertEqual(
            set(found.kinds),
            {
                names.inside(outer, names.inside(stage, device))
                for outer in ("X1", "X2")
                for stage in ("X1", "X2")
                for device in ("MP", "MN")
            },
        )
        flat = Flat.of(parent, block.package)
        self.assertTrue({("X1", "mid"), ("X2", "vdd")} <= set(flat.held))
        self.assertTrue(
            {"X1/mid", "X2/mid", "m", "vdd2"} <= {s.net for s in flat.cell.shapes}
        )
        currents: dict[str, dict[str, float]] = {}
        for outer, amperes in (("X1", 0.01 * MA), ("X2", 0.03 * MA)):
            for stage, times in (("X1", 1), ("X2", 2)):
                for device, terminals in through_inverter(amperes * times).items():
                    currents[names.inside(outer, names.inside(stage, device))] = (
                        terminals
                    )
        report, problems = measure(
            parent, block.package, TECH, 125, {At("on", TT): currents}
        )
        self.assertEqual(problems, [])
        amperes = {net.net: net.amperes / MA for net in report.nets}
        for net, expected in (("vdd", 0.03), ("vdd2", 0.09), ("vss", 0.12)):
            self.assertAlmostEqual(amperes[net], expected, places=9)


class ActivityTest(unittest.TestCase):
    """An activity's currents, each wire held over its period to the
    figures that the PDK limits."""

    def test_repeated_currents_keep_the_total_and_first_condition(self) -> None:
        """Two regions with the same waveform both contribute to what the
        net carries, and equal periods at later conditions keep the first
        one's name on the worst wire and contact."""
        cell = Cell("repeated")
        regions = [
            diffusion(cell, "a", Rect.centered(x, 200, 360, 360)) for x in (1000, 3000)
        ]
        cell.add("m1", Rect(0, 0, 10000, 400), "a")
        cell.pin("a", "m1", Rect(9600, 0, 10000, 400))
        times = np.array([0.0, 0.25, 0.75, 1.0])
        into = np.array([0.0, 0.8, 0.8, 0.0]) * MA
        states = {
            At(name, condition): Entering(
                {region: into.copy() for region in regions},
                {region: np.abs(into) for region in regions},
                times.copy(),
            )
            for name, condition in (("first", TT), ("second", "ff, 125 °C, vdd 3.63 V"))
        }
        report, problems = measure_entering(cell, TECH, 125, states)
        self.assertEqual(problems, [])
        self.assertEqual(list(report.activities), ["first", "second"])
        (net,) = report.nets
        self.assertAlmostEqual(net.amperes / MA, 1.2)
        for layer, expected in (("m1", 3.0), ("contact", 0.6)):
            worst = layer_of(report, "a", layer).worst
            self.assertEqual((worst.state, worst.condition), ("first", TT))
            self.assertAlmostEqual(worst.value_ma, expected, places=6)

    def test_several_activities_each_its_own(self) -> None:
        """Three activities through one wire, each with its own times and
        currents, measured together, each in turn carrying the most: the
        worst names it, at what it gives alone, so that each activity's
        figures are its own."""
        cell = Cell("wire")
        wired(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        steps = {"first": 5, "second": 7, "third": 4}
        for largest in steps:
            with self.subTest(largest=largest):
                states = {}
                for k, (name, count) in enumerate(steps.items()):
                    times = np.linspace(0.0, 1.0, count)
                    peak = 3.0 if name == largest else 1.0 + k / 2
                    into = peak * MA * np.sin(np.pi * times)
                    states[At(name, TT)] = Entering({0: into}, {0: np.abs(into)}, times)
                report, problems = measure_entering(cell, TECH, 125, states)
                self.assertEqual(problems, [])
                worst = layer_of(report, "a", "m1").worst
                alone, _ = measure_entering(
                    cell, TECH, 125, {At(largest, TT): states[At(largest, TT)]}
                )
                self.assertEqual(worst.state, largest)
                self.assertAlmostEqual(
                    worst.value_ma, layer_of(alone, "a", "m1").worst.value_ma, places=12
                )

    def test_a_wire_whose_current_reverses(self) -> None:
        """On gf180mcuD, 0.9 mA in for 0.4 of the period and 0.45 mA out
        for as long, through a 0.4 um wire to its pin: held to the
        bidirectional limit, 1.0 mA per um, by its average in the direction
        with the higher peak, 0.36 mA, 0.9 mA per um, rather than to the
        steady limit, 0.67, by its time average, 0.18 mA, 0.45 mA per um;
        and its contact alike, against 0.28 mA a cut."""
        cell = Cell("wire")
        wired(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        times = np.array([0.0, 0.1, 0.4, 0.5, 0.6, 0.9, 1.0])
        into = np.array([0, 0.9, 0.9, 0, -0.45, -0.45, 0]) * MA
        report, problems = measure_entering(
            cell,
            TECH,
            125,
            {At("cycling", TT): Entering({0: into}, {0: np.abs(into)}, times)},
        )
        self.assertEqual(problems, [])
        (net,) = report.nets
        # What it carries, on average over the period, either way.
        self.assertAlmostEqual(net.amperes / MA, 0.54)
        m1 = layer_of(report, "a", "m1").worst
        self.assertEqual((m1.figure, m1.limit_ma), ("bidirectional", 1.0))
        self.assertAlmostEqual(m1.value_ma, 0.9, places=6)
        self.assertAlmostEqual(m1.ratio, 0.9, places=6)
        contact = layer_of(report, "a", "contact").worst
        self.assertEqual((contact.figure, contact.limit_ma), ("bidirectional", 0.28))
        self.assertAlmostEqual(contact.value_ma, 0.36, places=6)
        self.assertIn(
            "0.9 mA per um averaged over the direction with the higher peak, m1 "
            "0.4 um wide",
            summary(report),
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
        wired(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        times = np.array([0.0, 0.5, 0.5, 1.0])
        into = np.array([1.0, 1.0, -0.1, -0.1]) * MA
        report, problems = measure_entering(
            cell,
            TECH,
            125,
            {At("pulsed", TT): Entering({0: into}, {0: np.abs(into)}, times)},
        )
        self.assertEqual(problems, [])
        m1 = layer_of(report, "a", "m1")
        self.assertEqual((m1.worst.figure, m1.worst.limit_ma), ("average", 0.67))
        self.assertAlmostEqual(m1.worst.value_ma, 1.125, places=6)
        self.assertAlmostEqual(m1.worst.ratio, 1.125 / 0.67, places=6)
        self.assertEqual(len(m1.over), 1)
        figures = over_period(np.array([[1.0]]), into[None, :], times)
        np.testing.assert_allclose(figures[0] / MA, [0.45, 0.5, 0.5, np.sqrt(0.505)])

    def test_currents_that_dont_balance_at_some_time(self) -> None:
        """Over an activity, what enters diffusion that no contact joins to
        metal, and what enters a piece of metal that no pin leads out of,
        balance at each time of the period, not on average: a current in
        and out again within the period fails, named at its worst time."""
        cell = Cell("wire")
        wired(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        loose = len(cell.shapes)
        cell.add("diff", Rect(0, 5000, 400, 5400), "b")
        times = np.array([0.0, 0.25, 0.5, 0.75, 1.0])
        swing = np.array([0.0, 1.0, 0.0, -1.0, 0.0]) * MA
        report, problems = measure_entering(
            cell,
            TECH,
            125,
            {
                At("swinging", TT): Entering(
                    {0: swing, loose: swing},
                    {0: np.abs(swing), loose: np.abs(swing)},
                    times,
                )
            },
        )
        (problem,) = problems
        self.assertEqual(
            problem,
            f"swinging at {TT}: 1000 uA enters b's diff at {Rect(0, 5000, 400, 5400)}, "
            "which no contact joins to metal",
        )
        report, problems = measure_entering(
            without_pins(cell, "a"),
            TECH,
            125,
            {At("swinging", TT): Entering({0: swing}, {0: np.abs(swing)}, times)},
        )
        (problem,) = problems
        self.assertEqual(
            problem,
            f"swinging at {TT}: 1000 uA enters a piece of a's metal that no pin "
            "leads out of, at its worst time",
        )

    def test_an_output_that_charges_and_discharges(self) -> None:
        """On gf180mcuD, y's current reverses between its pin and the
        drains, where both halves of the period pass; but each drain's
        strap and contacts carry one half, one way, which the steady
        limit holds tighter. vdd's doesn't reverse, and is held to the
        steady limit by its average, as a DC state's current is, 0.4 of
        what a steady current of the pulses' height puts through it."""
        cell, package = drawn_inverter()
        times = [0.0, 0.1, 0.4, 0.5, 0.6, 0.9, 1.0]
        amperes = 0.1 * MA
        cycle = _cycle(times, [0, amperes, amperes, 0, -amperes, -amperes, 0])
        report, problems = measure(cell, package, TECH, 125, {At("cycling", TT): cycle})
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
        steady, _ = measure(
            cell, package, TECH, 125, {At("on", TT): through_inverter(amperes)}
        )
        for net in ("vdd", "vss"):
            self.assertAlmostEqual(
                _worst_of(report, net).value_ma / _worst_of(steady, net).value_ma, 0.4
            )
        amperes_of = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(amperes_of["vdd"] / amperes, 0.4)
        self.assertIn("; the activity cycling\n", summary(report))

    def test_pulses_on_sky130A(self) -> None:
        """On sky130A, short pulses each way are held to the RMS limit on
        the metals, where it is the nearer, and on the cuts, which have
        none, by each direction's average to the steady limit."""
        sky130 = pdk_lib.load("sky130A")
        drawn = inverter_layout.draw(units.um(2), sky130)
        amperes = 0.1 * MA
        times = [0.0, 0.01, 0.04, 0.05, 0.5, 0.51, 0.54, 0.55, 1.0]
        into_y = [0, amperes, amperes, 0, 0, -amperes, -amperes, 0, 0]
        report, problems = measure(
            drawn.cell,
            drawn.schematic.package,
            Tech(sky130),
            90,
            {At("cycling", "tt, 90 °C, vdd 1.8 V"): _cycle(times, into_y)},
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


class RulesTest(unittest.TestCase):
    """The rules that the measuring holds a cell to."""

    def test_the_rules_are_those_that_tech_read(self) -> None:
        """A change to the descriptor after its `Tech` was made reaches no
        figure: the measuring reads the descriptor's bytes that `Tech` read
        (`Tech.descriptor_bytes`)."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(GF180.descriptor)
        tech = Tech(dataclasses.replace(GF180, descriptor=descriptor))
        cell = Cell("wire")
        wired(cell, [Rect(0, 0, 5000, 400)], [Rect(4600, 0, 5000, 400)])
        states = {At("on", TT): _state({0: MA})}
        before, _ = measure_entering(cell, tech, 125, states)
        for column in descriptor.signoff.electromigration.limits.columns:
            for limit in column.limits:
                limit.unidirectional.value /= 2
        after, _ = measure_entering(cell, tech, 125, states)
        self.assertEqual(after, before)

    def test_the_header_names_the_column_that_tech_read(self) -> None:
        """The report's column of limits is the one whose figures it holds,
        that `Tech` read, though its descriptor's column changes after."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(GF180.descriptor)
        tech = Tech(dataclasses.replace(GF180, descriptor=descriptor))
        tech.limit_column(125).temperature.value = 135
        cell = Cell("wire")
        wired(cell, [Rect(0, 0, 5000, 400)], [Rect(4600, 0, 5000, 400)])
        report, _ = measure_entering(cell, tech, 125, {At("on", TT): _state({0: MA})})
        self.assertEqual(report.limits_c, 125)


class PartsTest(unittest.TestCase):
    """What the measurement holds currents that don't balance to, and the
    units of its figures."""

    def test_currents_that_add_up_to_nothing(self) -> None:
        """What is left within 0.1 % of the sizes of the currents that make
        it up, or less than 1 pA, adds up to nothing; else what is left, at
        its worst time."""
        self.assertIsNone(unbalanced(1e-7, 1e-3))
        self.assertEqual(unbalanced(1e-5, 1e-3), 1e-5)
        self.assertIsNone(unbalanced(5e-13, 0.0))
        self.assertEqual(unbalanced(1e-12, 0.0), 1e-12)
        self.assertEqual(unbalanced(2e-12, 0.0), 2e-12)
        self.assertEqual(
            unbalanced(np.array([0.0, 2e-5, -3e-5]), np.full(3, 1e-3)), -3e-5
        )
        # Each time held to its own sizes.
        self.assertIsNone(unbalanced(np.array([1e-7, 1e-5]), np.array([1e-3, 1e-1])))

    def test_what_the_floor_left_out_is_tolerated(self) -> None:
        """What is left, less 1.001 times the sizes of the currents that the
        floor left out, against 1 pA and 0.1 % of the sizes of the rest:
        1.2 pA left beside 0.4 pA left out could be 0.8 pA with it, under 1
        pA, and 1.5 uA of 1 mA beside 0.6 uA could be 0.9 uA of 1.0006 mA,
        within 0.1 %; 5 pA beside 0.4 pA, or 2 uA of 1 mA beside 0.6 uA,
        couldn't. Each time held to its own."""
        self.assertIsNone(unbalanced(1.2e-12, 1.2e-12, 4e-13))
        self.assertEqual(unbalanced(-5e-12, 5e-12, 4e-13), -5e-12)
        self.assertIsNone(unbalanced(1.5e-6, 1e-3, 6e-7))
        self.assertEqual(unbalanced(2e-6, 1e-3, 6e-7), 2e-6)
        self.assertEqual(
            unbalanced(
                np.array([1.2e-12, 5e-12, 1.2e-12]),
                np.array([1.2e-12, 5e-12, 1.2e-12]),
                np.array([4e-13, 4e-13, 0.0]),
            ),
            5e-12,
        )
        self.assertIsNone(
            unbalanced(np.array([1.2e-12, 0.0]), np.array([1.2e-12, 0.0]), 4e-13)
        )

    def test_the_units_of_cross_sections_and_cuts(self) -> None:
        """A cross-section's current in mA per um of its length, and a cut's
        in mA a cut, from below."""
        network = Network(
            "a",
            3,
            np.array([0, 1, 0, 1], dtype=np.int64),
            np.array([1, 2, 1, 2], dtype=np.int64),
            [Cut("via1", 1, "m1", "", 0.0, 0.0), Cut("via1", 4, "m1", "", 0.0, 0.0)],
            ["m1"],
            np.zeros(2, dtype=np.int64),
            np.ones(2),
            [Section("m1", "x", 0.0, 0.0, 400.0), Section("m1", "x", 1.0, 0.0, 200.0)],
            sparse.csr_matrix(np.eye(2)),
            {},
            [],
        )
        units_ = Units.of(network)
        np.testing.assert_allclose(units_.per_section, [2500, 5000])
        np.testing.assert_allclose(units_.per_cut, [1000, 250])
        sections, cuts = units_.scaled(
            np.array([[1e-3], [-2e-3]]), np.array([[1e-3], [-1e-3]])
        )
        np.testing.assert_allclose(sections, [[2.5], [-10.0]])
        np.testing.assert_allclose(cuts, [[1.0], [-0.25]])

    def test_current_into_diffusion_that_no_contact_joins(self) -> None:
        """What enters diffusion that no contact joins to metal fails unless
        it adds up to nothing, as series devices' currents into the
        diffusion between them do; contacted diffusion carries it away."""
        cell = Cell("loose")
        wired(cell, [Rect(0, 0, 400, 400), Rect(0, 0, 5000, 400)], [])
        loose = len(cell.shapes)
        cell.add("diff", Rect(0, 5000, 400, 5400), "b")
        at = At("on", TT)
        found = Entering({0: MA, loose: MA}, {0: MA, loose: MA})
        self.assertEqual(
            _contactless(cell, at, found),
            [
                f"on at {TT}: 1000 uA enters b's diff at (0, 5)-(0.4, 5.4) um, "
                "which no contact joins to metal"
            ],
        )
        series = Entering({0: MA, loose: 0.0}, {0: MA, loose: 2 * MA})
        self.assertEqual(_contactless(cell, at, series), [])

    def test_a_constant_current_over_a_period_of_no_time(self) -> None:
        """A current into diffusion that no contact joins, constant over an
        activity's period of no time, is one value, as NumPy broadcasts it
        against the others, and fails as it would at a DC state."""
        cell = Cell("loose")
        cell.add("diff", Rect(0, 5000, 400, 5400), "b")
        at = At("on", TT)
        found = Entering({0: MA}, {0: MA}, np.array([]))
        self.assertEqual(
            _contactless(cell, at, found),
            [
                f"on at {TT}: 1000 uA enters b's diff at (0, 5)-(0.4, 5.4) um, "
                "which no contact joins to metal"
            ],
        )

    def test_what_the_floor_leaves_out_of_diffusion_that_no_contact_joins(
        self,
    ) -> None:
        """Diffusion that no contact joins to metal, where a device lets in
        1.2 pA and a passive that the floor left out would let out 0.4 pA,
        balances, at a DC state and at each time of a period; at 5 pA, more
        than the passive could explain, it fails."""
        cell = Cell("loose")
        wired(cell, [Rect(0, 0, 400, 400), Rect(0, 0, 5000, 400)], [])
        loose = len(cell.shapes)
        cell.add("diff", Rect(0, 5000, 400, 5400), "b")
        at = At("on", TT)

        def entering(
            amperes: float, period: npt.NDArray[np.float64] | None
        ) -> Entering:
            """`amperes` into the loose diffusion, beside the 0.4 pA left
            out, at a DC state, or at each time of `period`."""
            into = amperes if period is None else np.full(len(period), amperes)
            out = 4e-13 if period is None else np.full(len(period), 4e-13)
            return Entering(
                {0: MA, loose: into}, {0: MA, loose: into}, period, {loose: out}
            )

        for period in (None, np.array([0.0, 1.0])):
            self.assertEqual(_contactless(cell, at, entering(1.2e-12, period)), [])
            self.assertEqual(
                _contactless(cell, at, entering(5e-12, period)),
                [
                    f"on at {TT}: 5e-06 uA enters b's diff at (0, 5)-(0.4, 5.4) um, "
                    "which no contact joins to metal"
                ],
            )
        # Each time beside its own: 1.1 pA beside 0.4 pA balances, 1.3 pA
        # beside 0.2 pA doesn't, as it would beside the period's 0.4 pA.
        times = np.array([0.0, 1.0])
        into = np.array([1.1e-12, 1.3e-12])
        cycling = Entering(
            {0: MA, loose: into},
            {0: MA, loose: into},
            times,
            {loose: np.array([4e-13, 2e-13])},
        )
        self.assertEqual(
            _contactless(cell, at, cycling),
            [
                f"on at {TT}: 1.3e-06 uA enters b's diff at (0, 5)-(0.4, 5.4) um, "
                "which no contact joins to metal"
            ],
        )
        # The first sample alone, at each time of a period, balances.
        first = np.full(2, into[0])
        alone = Entering(
            {0: MA, loose: first},
            {0: MA, loose: first},
            times,
            {loose: np.full(2, 4e-13)},
        )
        self.assertEqual(_contactless(cell, at, alone), [])


if __name__ == "__main__":
    unittest.main()
