"""Tests measure.py: a cell's currents measured, of cells drawn on
gf180mcuD and sky130A, with currents given rather than simulated: the
inverter's, two capacitors' that the floor leaves out of a piece without a
pin, a block of blocks measured flat, an activity's currents over its
period; the report's header that it writes, its DC states and activities
named once in their order; and the rules that it reads. The cases of cells
of its own and what enters their regions are the crate's
(measuring_tests.rs)."""

from __future__ import annotations

import dataclasses
import math
import unittest
from collections.abc import Mapping, Sequence
from typing import TypeVar

import numpy as np
import numpy.typing as npt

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
from ledare.signoff.electromigration.inlets import inlets
from ledare.signoff.electromigration.measure import measure, measure_entering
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
    through_chain,
    through_inverter,
    wired,
)

# A current at a DC state, or at each time of a period.
_Amperes = TypeVar("_Amperes", float, npt.NDArray[np.float64])


def _state(amperes: Mapping[int, float]) -> Entering:
    """What enters each region at a state, each one device's current."""
    return Entering(dict(amperes), {r: abs(a) for r, a in amperes.items()})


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


class HeaderTest(unittest.TestCase):
    """What measure.py writes of the report's header beside the crate's
    nets, whose figures of the same cells are the crate's
    (measuring_tests.rs): its DC states and its activities, each named
    once, in the order first given."""

    def test_the_states_and_activities_by_their_first_entries(self) -> None:
        """Two DC states at two conditions, four entries, named once each in
        their order; two activities, the second at a later condition, in
        the order given."""
        cell = Cell("conditions")
        regions = {}
        for k, net in enumerate("abc"):
            y = 5000 * k
            regions[net] = diffusion(cell, net, Rect.centered(1000, y + 200, 360, 360))
            cell.add("m1", Rect(0, y, 10000, y + 400), net)
            cell.pin(net, "m1", Rect(9600, y, 10000, y + 400))
        a, b, c = (regions[net] for net in "abc")
        ff = "ff, 125 °C, vdd 3.63 V"
        held = {
            At("idle", TT): _state({a: MA, b: 0.1 * MA, c: 0.2 * MA}),
            At("loaded", TT): _state({a: 0.5 * MA, b: 0.2 * MA, c: 0.2 * MA}),
            At("idle", ff): _state({a: 0.8 * MA, b: 0.1 * MA, c: 0.2 * MA}),
            At("loaded", ff): _state({a: 0.4 * MA, b: 0.3 * MA, c: 0.2 * MA}),
        }
        report, problems = measure_entering(cell, TECH, 125, held)
        self.assertEqual(problems, [])
        self.assertEqual(list(report.states), ["idle", "loaded"])
        cell = Cell("repeated")
        regions_of = [
            diffusion(cell, "a", Rect.centered(x, 200, 360, 360)) for x in (1000, 3000)
        ]
        cell.add("m1", Rect(0, 0, 10000, 400), "a")
        cell.pin("a", "m1", Rect(9600, 0, 10000, 400))
        times = np.array([0.0, 0.25, 0.75, 1.0])
        into = np.array([0.0, 0.8, 0.8, 0.0]) * MA
        periods = {
            At(name, condition): Entering(
                {region: into.copy() for region in regions_of},
                {region: np.abs(into) for region in regions_of},
                times.copy(),
            )
            for name, condition in (("first", TT), ("second", ff))
        }
        report, problems = measure_entering(cell, TECH, 125, periods)
        self.assertEqual(problems, [])
        self.assertEqual(list(report.activities), ["first", "second"])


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


if __name__ == "__main__":
    unittest.main()
