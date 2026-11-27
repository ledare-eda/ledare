"""Tests check.py: the check of the inverter and of a chain of two, a
block of blocks, as a target runs it, its program run as a process: its
opt-out, a PDK without limits, the use's lifetime and conditions, and a
child's shortfalls; the opt-out and an unchecked target's report on their
own; and the steered states that a block with a differential pair at its
inputs declares, and how its pair splits its current at them, of the
program's crate through the extension."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Mapping, Sequence
from typing import Any

from ledare import units, units_pb2
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout import names
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.intents import Mirrored, Symmetric
from ledare.schematic.schematic import Block, Netlist, generator, ground, inp, out
from ledare.signoff import diagrams, pool_readings, verification_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.check import (
    differential_inputs,
    measure_target,
    steered_splits,
    steering_problem,
)
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.limits import limits_of
from ledare.signoff.electromigration.report import Known, judge, summary
from ledare.signoff.electromigration.simulation import conditions_of
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    Placed,
    chain,
    check,
    check_inverter,
    drawn_chain,
    drawn_inverter,
    estimated_column,
    estimated_plate,
    inverter,
    inverter_spec,
    layer_of,
    lifetime,
    through_chain,
    through_inverter,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.electromigration.ties import NOISE
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec, activity, operating_point


def _read(
    spec: Spec[Any, Any] | None,
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    target: str = "//t:inverter",
) -> Readings:
    """The electromigration check's readings of `spec`, `target`'s on
    gf180mcuD, its currents those that `simulate` gives, as a test builds
    them in process."""
    return pool_readings.of_spec(
        spec, target, "gf180mcuD", "electromigration", currents=simulate
    )


def _declared(spec_class: type[Spec[Any, Any]]) -> Readings:
    """What `spec_class` declares and refuses, as the electromigration
    check's readings give it, the conditions of its use and its pool's
    part without."""
    return Readings(
        PoolReadings(
            spec=True, declared=pool_readings.declared_part(spec_class, steering=True)
        )
    )


def _chained() -> tuple[Cell, circuit_pb2.Package]:
    """The chain's layout: two of the inverters, 2 um wide."""
    drawn = drawn_chain(units.um(2), GF180)
    return drawn.cell, drawn.schematic.package


def _check_chain(
    first: float,
    second: float,
    no_check: str = "",
    known: Mapping[tuple[str, str], Known] | None = None,
    children: Sequence[Placed] = (),
) -> tuple[verification_pb2.ElectromigrationReport, list[str]]:
    """The check of the chain's layout, `first` through X1 and `second`
    through X2 at every condition, its use at the nominal supply alone, its
    children `children`."""
    cell, package = _chained()
    p = units.um(2)
    spec = BiasedSpec(
        chain(p, GF180),
        GF180,
        p,
        requirements=Use(lifetime=lifetime(scales=(1.0,))),
    )

    def simulate(
        spec: Spec[units_pb2.Length, Use], conditions: Sequence[Condition]
    ) -> dict[At, Measured]:
        return {
            At("midway", c.describe()): through_chain(first, second) for c in conditions
        }

    return check(
        cell,
        package,
        TECH,
        spec,
        "//t:chain",
        no_check,
        known or {},
        simulate,
        children,
    )


def _stages(
    known: Mapping[tuple[str, str], Known],
    width: units_pb2.Length | None = None,
) -> list[Placed]:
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
    return [Placed(child, known)]


class CheckTest(unittest.TestCase):
    """The check as a target runs it: the opt-out, a PDK without limits,
    the use's lifetime."""

    def test_the_opt_out_is_strict_both_ways(self) -> None:
        """The shared verdict on the opt-out (signoff/pool_reading_test.py),
        by the check's key and what it reads; with it, the report is
        unchecked, and a listed layer is stale."""
        (problem,) = check_inverter(inverter_spec(), no_check="logic")[1]
        self.assertIn(
            "//t:inverter's unchecked names electromigration ('logic'), but its "
            "spec declares the DC state midway, at which the check reads its "
            "wires' and cuts' currents",
            problem,
        )
        report, problems = check_inverter(inverter_spec(cls=IdleSpec), no_check="logic")
        self.assertEqual((report.unchecked, problems), ("logic", []))
        self.assertEqual(
            summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: unchecked: logic",
        )
        (problem,) = check_inverter(
            inverter_spec(cls=IdleSpec), "logic", {("vdd", "m1"): Known(2.0, "why")}
        )[1]
        self.assertIn(
            "known_violations lists vdd: m1, which the check doesn't measure on "
            "gf180mcuD: logic",
            problem,
        )

    def test_a_block_of_blocks(self) -> None:
        """A cell that places others is measured flat, its children's wires
        carrying their currents, on its nets as it names it; its target's
        opt-out stays strict, and a shortfall listed that isn't fails."""
        report, problems = _check_chain(0.05 * MA, 0.1 * MA)
        self.assertEqual((report.unchecked, problems), ("", []))
        amperes = {net.net: net.amperes / MA for net in report.nets}
        self.assertEqual(set(amperes), {"vdd", "vss", "mid", "y"})
        for net, expected in (("vdd", 0.15), ("vss", 0.15), ("mid", 0.05), ("y", 0.1)):
            self.assertAlmostEqual(amperes[net], expected, places=9)
        # The stages' rails are theirs, X2's carrying the more; the wire
        # across them, which joins vdd's straps to its pin, is the chain's.
        rail = layer_of(report, "vdd", "m1").worst
        self.assertEqual((rail.instance, rail.instance_net), ("X2", "vdd"))
        wire = layer_of(report, "vdd", "m4").worst
        self.assertEqual((wire.instance, wire.instance_net), ("", ""))
        (problem,) = _check_chain(0.05 * MA, 0.1 * MA, no_check="logic")[1]
        self.assertIn("unchecked names electromigration ('logic')", problem)
        (problem,) = _check_chain(
            0.05 * MA, 0.1 * MA, known={("vdd", "m1"): Known(2.0, "why")}
        )[1]
        self.assertIn("known_violations lists vdd: m1, whose worst wire", problem)

    def test_a_shortfall_in_a_childs_cell_is_the_parents(self) -> None:
        """Every wire and cut over its limit counts against the parent,
        wherever it lies, as the parent's test has no figure of the
        child's own: the parent lists it. The report names the instance
        that holds it, and marks it for a reader where the child's own
        target lists its net and layer too, not where the instance is the
        child at other parameters."""
        report, problems = _check_chain(20 * MA, 20 * MA)
        m1 = layer_of(report, "vdd", "m1")
        worst = m1.over[0]
        self.assertIn(worst.instance, ("X1", "X2"))
        self.assertEqual((worst.instance_net, worst.inner), ("vdd", ""))
        self.assertTrue(any("vdd: m1 is over its limit" in p for p in problems))
        # A cut array that a stage's cell draws is the stage's; the
        # chain's own via3 where its m4 lands, the chain's.
        via1 = layer_of(report, "vdd", "via1").over[0]
        self.assertIn(via1.instance, ("X1", "X2"))
        self.assertEqual(layer_of(report, "vdd", "via3").worst.instance, "")
        ratio = m1.worst.ratio
        listed = {("vdd", "m1"): Known(ratio * 1.01, "the stage's own")}
        report, problems = _check_chain(20 * MA, 20 * MA, children=_stages(listed))
        m1 = layer_of(report, "vdd", "m1")
        self.assertEqual({wire.inner for wire in m1.over}, {"//t:inverter"})
        self.assertTrue(any("vdd: m1 is over its limit" in p for p in problems))
        self.assertIn(
            "some in children's cells whose targets list them too: //t:inverter",
            summary(report),
        )
        # The parent lists it.
        report, problems = _check_chain(
            20 * MA,
            20 * MA,
            known={("vdd", "m1"): Known(ratio * 1.01, "why")},
            children=_stages(listed),
        )
        self.assertFalse([p for p in problems if "vdd: m1" in p])
        # At other parameters, the instance is no child of the chain's.
        report, _ = _check_chain(
            20 * MA, 20 * MA, children=_stages(listed, units.um(3))
        )
        self.assertEqual(
            {wire.inner for wire in layer_of(report, "vdd", "m1").over}, {""}
        )

    def test_a_pdk_without_limits(self) -> None:
        """A descriptor that gives no limits fails the check, naming the
        PDK, rather than leaving its blocks unchecked; a target that opts
        out stays unchecked, for its own reason."""
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        bare.signoff.electromigration.limits.ClearField("columns")
        tech = Tech(pdk_lib.Pdk(bare))
        report, problems = check_inverter(inverter_spec(), tech=tech)
        (problem,) = problems
        self.assertIn(
            "//t:inverter on gf180mcuD: gf180mcuD's descriptor gives no "
            "electromigration limits",
            problem,
        )
        self.assertEqual(report.error, problem)
        self.assertEqual(report.unchecked, "")
        report, problems = check_inverter(
            inverter_spec(cls=IdleSpec), no_check="logic", tech=tech
        )
        self.assertEqual((report.unchecked, problems), ("logic", []))

    def test_a_use_hotter_than_every_column(self) -> None:
        """sky130A's limits are tabulated at 90 C alone, so a use at 125 C
        fails, never extrapolated."""
        sky130 = pdk_lib.load("sky130A")
        (problem,) = check_inverter(inverter_spec(pdk=sky130), tech=Tech(sky130))[1]
        self.assertIn(
            "no source covers sky130A at 125 °C: its electromigration limits "
            "are tabulated at 90 °C",
            problem,
        )

    def test_whose_each_limit_is(self) -> None:
        """At a use above gf180mcuD's hottest column, held to a column of
        Ledare's own: each limited layer names it, the report its words,
        with how many layers it held, and its derating; the MIM top
        plate's figure, which the inverter has no plate to hold, held none.
        At a use that the PDK's own columns cover, the column holds
        nothing, and isn't named."""
        filled = limits_of(GF180, [estimated_column()], [estimated_plate()])
        cell, package = drawn_inverter()

        def simulate(
            spec: Spec[units_pb2.Length, Use], conditions: Sequence[Condition]
        ) -> Mapping[At, Measured]:
            return {
                At("midway", condition.describe()): through_inverter(0.1 * MA)
                for condition in conditions
            }

        report = measure_target(
            cell,
            package,
            Tech(filled.pdk),
            _read(inverter_spec(celsius=150, scales=(1.0,)), simulate),
            "//t:inverter",
            limits=filled,
            in_process=True,
        )
        self.assertEqual(report.error, "")
        self.assertEqual(report.limits_c, 150)
        limited = [m for net in report.nets for m in net.layers if m.worst.limit_ma]
        self.assertTrue(limited)
        self.assertEqual({m.estimate for m in limited}, {"estimated_column"})
        self.assertEqual(
            [(e.figure, e.estimate, e.held) for e in report.estimated],
            [
                ("150 °C", "estimated_column", len(limited)),
                ("150 °C: capm", "estimated_plate", 0),
            ],
        )
        self.assertEqual(report.estimated_derating, 0.5)
        report = measure_target(
            cell,
            package,
            Tech(filled.pdk),
            _read(inverter_spec(scales=(1.0,)), simulate),
            "//t:inverter",
            limits=filled,
            in_process=True,
        )
        self.assertEqual(report.limits_c, 125)
        self.assertEqual({m.estimate for net in report.nets for m in net.layers}, {""})
        self.assertEqual(
            [(e.figure, e.held) for e in report.estimated], [("125 °C: capm", 0)]
        )
        self.assertEqual(report.estimated_derating, 0)
        # Declined, the column leaves the use above the hottest uncovered,
        # and the report's error names the decline.
        declined = limits_of(
            GF180,
            [estimated_column()],
            [estimated_plate()],
            declined=["estimated_column"],
        )
        uncovered = measure_target(
            cell,
            package,
            Tech(declined.pdk),
            _read(inverter_spec(celsius=150, scales=(1.0,)), simulate),
            "//t:inverter",
            limits=declined,
        )
        self.assertIn("no source covers gf180mcuD at 150 °C", uncovered.error)
        self.assertIn("the target declines estimated_column", uncovered.error)

    def test_current_with_no_way_out(self) -> None:
        """Current into a piece of metal that no pin leads out of, vdd's
        without its pins, fails the test at each condition, and is the
        report's error, a line each, beside what it measured."""
        report, problems = check_inverter(inverter_spec(), without="vdd")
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
            "  Current with no way out as drawn:\n    midway at tt", summary(report)
        )

    def test_the_uses_lifetime(self) -> None:
        report, problems = check_inverter(inverter_spec())
        self.assertEqual(problems, [])
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, "
            "vdd 2.97, 3.3 and 3.63 V",
        )
        self.assertEqual(list(report.states), ["midway"])
        (problem,) = check_inverter(inverter_spec(celsius=130))[1]
        self.assertIn("no source covers gf180mcuD at 130 °C", problem)
        bare = BiasedSpec(
            inverter(units.um(2), GF180),
            GF180,
            units.um(2),
            requirements=Use(load=1),
        )
        report, (problem,) = check_inverter(bare)
        self.assertIn(
            "//t:inverter on gf180mcuD: its requirements don't set lifetime", problem
        )
        # Nothing measured: the error alone.
        self.assertEqual(
            summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: not measured: {problem}",
        )

    def test_every_corner_at_the_uses_supplies(self) -> None:
        """The use's supplies and temperature, and every combination of a
        MOSFET corner and a passive corner, the typical ones first, are the
        conditions that the check simulates, and nothing else; its supplies
        as it states them, 1.2 of nominal too, which a test's would be capped
        at gf180mcuD's 3.63 V, as a use's are never capped (`use_supplies`):
        the voltage check holds them to the figures; each figure
        is named with the one at which it is worst, here the highest supply
        and the passive corner, of those that put the most through it, that
        comes first: ll and lh, whose resistors draw alike, put the same,
        and ll, which comes before lh, is named."""
        spec = inverter_spec(celsius=85, scales=(0.8, 1.2))
        conditions = conditions_of(spec, TECH, "//t:inverter")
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
            sorted(corners), [c.name for c in GF180.descriptor.simulation.corners]
        )
        for corner in GF180.descriptor.simulation.corners:
            self.assertEqual(sorted(passives), [p.name for p in corner.passive_corners])
        given: list[Condition] = []
        # As a resistor's current, which a low resistance raises.
        drawn = {"tt": 1.0, "ll": 1.2, "hh": 0.8, "hl": 0.8, "lh": 1.2}

        def simulate(
            s: Spec[units_pb2.Length, Use], at: Sequence[Condition]
        ) -> dict[At, Measured]:
            given.extend(at)
            return {
                At("midway", c.describe()): through_inverter(
                    0.1 * MA * c.supply_scale * drawn[c.passive_corner]
                )
                for c in at
            }

        report, problems = check_inverter(spec, simulate=simulate)
        self.assertEqual(problems, [])
        self.assertEqual(given, conditions)
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 85 °C, "
            "vdd 2.64 and 3.96 V",
        )
        self.assertEqual(report.limits_c, 85)
        # Each layer that carries vdd's current names the condition that puts
        # the most through it; m2, which carries only the solve's rounding,
        # 1e-14 of the net's largest, ties at every condition, and names the
        # first (`ties.NOISE`).
        vdd = next(n for n in report.nets if n.net == "vdd").layers
        largest = max(measured.worst.ratio for measured in vdd)
        for measured in vdd:
            with self.subTest(measured.layer):
                carries = measured.worst.ratio > NOISE * largest
                self.assertEqual(carries, measured.layer != "m2")
                self.assertEqual(
                    measured.worst.condition,
                    "tt, passives ll, 85 °C, vdd 3.96 V"
                    if carries
                    else "tt, 85 °C, vdd 2.64 V",
                )


def _unsimulated(
    spec: Spec[units_pb2.Length, Use], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    raise AssertionError("an unchecked target simulates nothing")


class OptOutTest(unittest.TestCase):
    """What an unchecked target's report says of its spec."""

    def test_the_report_says_what_the_spec_declares_and_refuses(self) -> None:
        """A spec that declares DC states and refuses activities, and one
        that declares activities and refuses DC states: the report of what
        the check measured says what each declares and why it declares none
        of the other, as does that of a spec that refuses both."""
        for spec, declared, no_operating_point, no_activity in (
            (
                inverter_spec(),
                ["the DC state midway"],
                "",
                "the inverter held midway, biased at DC",
            ),
            (
                inverter_spec(cls=LogicSpec),
                ["the activity cycling"],
                "CMOS logic: no current at rest but leakage",
                "",
            ),
            (
                inverter_spec(cls=IdleSpec),
                [],
                "CMOS logic: no current at rest but leakage",
                "a fixture whose input nothing drives",
            ),
        ):
            with self.subTest(spec=type(spec).__name__):
                report, _ = check_inverter(spec)
                self.assertEqual(
                    (
                        list(report.declared),
                        report.no_operating_point,
                        report.no_activity,
                    ),
                    (declared, no_operating_point, no_activity),
                )
                self.assertEqual(report.steering, "")

    def test_an_unchecked_layout_simulates_nothing(self) -> None:
        """A block without a spec, and a spec that declares no DC state and
        no activity, are reported as unchecked, why, without simulating or
        measuring."""
        cell, package = drawn_inverter()
        for spec, why in (
            (None, "//t:inverter has no spec"),
            (
                inverter_spec(cls=IdleSpec),
                "its spec declares no DC state and no activity: CMOS logic: no "
                "current at rest but leakage; a fixture whose input nothing drives",
            ),
        ):
            with self.subTest(why=why):
                report = measure_target(
                    cell,
                    package,
                    TECH,
                    _read(spec, _unsimulated),
                    "//t:inverter",
                    in_process=True,
                )
                self.assertEqual((report.unchecked, report.error), (why, ""))
                self.assertEqual((report.cell, report.pdk), (cell.name, "gf180mcuD"))
                self.assertEqual(list(report.nets), [])


@generator(
    parameters=units_pb2.Length,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        inp("tail"),
        ground("vss"),
    ],
)
def differential_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A differential pair, M1 on inp and M2 on inn, mirror images; `tail`
    an input too, but its own mirror image."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.length_nm(p), l=core.min_length_nm)
    netlist.add("M1", nmos, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="tail", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))


@generator(
    parameters=units_pb2.Length,
    ports=[inp("inp"), inp("inn"), out("out"), inp("tail"), ground("vss")],
)
def one_sided_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A pair that only mirrored pairs map, as a five-transistor OTA's,
    whose load's diode is on one side: inp and inn are mirror images, out
    has none."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    nmos, pmos = core.nmos(w=width, l=length), core.pmos(w=width, l=length)
    netlist.add("M1", nmos, d="x", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="out", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="x", g="x", s="tail", b="tail")
    netlist.add("M4", pmos, d="out", g="x", s="tail", b="tail")
    netlist.add_intents(Mirrored(("M1", "M2")), Mirrored(("M3", "M4")))


@generator(
    parameters=units_pb2.Length,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        inp("tail"),
        inp("clkp"),
        inp("clkn"),
        inp("plp"),
        inp("pln"),
        ground("vss"),
    ],
)
def placed_pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A block of blocks: `differential_pair` on its axis, X1; two
    switches, mirror images, from its outputs to vss, their gates on clkp
    and clkn, as a clock's; two capacitors, mirror images, their bottom
    plates on plp and pln, as a capacitor DAC's; and a replica of the pair,
    mirror images whose drains are joined too, on inp and inn."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    nmos = core.nmos(w=width, l=length)
    mim = pdk.capacitor_class("mim")
    plate = mim.capacitor(w=mim.descriptor.min_width_nm, l=mim.descriptor.min_length_nm)
    netlist.add(
        "X1",
        differential_pair(p, pdk),
        inp="inp",
        inn="inn",
        outp="outp",
        outn="outn",
        tail="tail",
        vss="vss",
    )
    netlist.add("MS1", nmos, d="outn", g="clkp", s="vss", b="vss")
    netlist.add("MS2", nmos, d="outp", g="clkn", s="vss", b="vss")
    netlist.add("CP", plate, a="outp", b="plp")
    netlist.add("CN", plate, a="outn", b="pln")
    netlist.add("M6", nmos, d="tail", g="inp", s="ref", b="vss")
    netlist.add("M7", nmos, d="tail", g="inn", s="ref", b="vss")
    netlist.add_intents(
        Symmetric(("MS1", "MS2")), Symmetric(("CP", "CN")), Symmetric(("M6", "M7"))
    )


def _held(dut: Block) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.net("a")
    return netlist.build("held", [inp("a")])


class _Steered(Spec[units_pb2.Length, Use], no_activity="a fixture"):
    """Each input of the pair held above the other in a DC state."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        return _held(self.dut)

    @operating_point(steered="inp")
    def high_inp(self, condition: Condition) -> Block:
        return _held(self.dut)

    @operating_point(steered="inn")
    def high_inn(self, condition: Condition) -> Block:
        return _held(self.dut)


class _Slewing(Spec[units_pb2.Length, Use]):
    """Both inputs of the pair held above the other in turn, in one
    activity."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        return _held(self.dut)

    @activity(steered=("inn", "inp"))
    def slewing(self, condition: Condition) -> Activity:
        raise AssertionError("checking the marks builds nothing")


class _OneWay(Spec[units_pb2.Length, Use], no_activity="a fixture"):
    """inp held above inn, and nothing the other way."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        return _held(self.dut)

    @operating_point(steered="inp")
    def high_inp(self, condition: Condition) -> Block:
        return _held(self.dut)


class _Wrong(Spec[units_pb2.Length, Use], no_activity="a fixture"):
    """A mark on a port that no pair maps to another input."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        return _held(self.dut)

    @operating_point(steered="tail")
    def held_high(self, condition: Condition) -> Block:
        return _held(self.dut)


class _Balanced(
    Spec[units_pb2.Length, Use],
    no_activity="a fixture",
    no_steering="a follower of a DC level",
):
    """No input held apart, and why."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        return _held(self.dut)


class SteeringTest(unittest.TestCase):
    """A block whose schematic has a differential pair at its inputs, two
    input ports that its symmetric or mirrored pairs map to each other,
    declares a hook that holds each above the other, or says why its use
    doesn't, strictly both ways (steering_problem)."""

    def setUp(self) -> None:
        self.pair = differential_pair(units.um(2), GF180).package
        _, self.inverter = drawn_inverter()

    def test_the_pairs_are_the_schematics(self) -> None:
        """Two inputs, mirror images, on the gates of a source-coupled
        pair, which symmetric or mirrored pairs make mirror images."""
        for package in (self.pair, one_sided_pair(units.um(2), GF180).package):
            found = differential_inputs(package)
            self.assertEqual(
                [(p.input, p.image, p.on_input, p.on_image) for p in found],
                [("inn", "inp", (("M2", "d"),), (("M1", "d"),))],
            )
        self.assertEqual(differential_inputs(self.inverter), [])

    def test_a_pair_on_a_placed_blocks_axis(self) -> None:
        """A block on its parent's axis lends the parent its pair, named by
        the flat netlist; mirrored inputs that reach only capacitors' plates,
        or switches whose sources are on ground, as a clock's, or a replica
        whose drains are joined, aren't a pair."""
        found = differential_inputs(placed_pair(units.um(2), GF180).package)
        self.assertEqual(
            [(p.input, p.image, p.on_input, p.on_image) for p in found],
            [("inn", "inp", (("XX1.M2", "d"),), (("XX1.M1", "d"),))],
        )

    def test_pairs_that_are_no_symmetry(self) -> None:
        """A schematic whose symmetric pairs are no symmetry says so,
        rather than which inputs are a pair."""
        broken = circuit_pb2.Package()
        broken.CopyFrom(self.pair)
        top = next(m for m in broken.modules if m.name == broken.top)
        m2 = next(d for d in top.netlist.devices if d.name == "M2")
        m2.mosfet.finger_width_nm += 10
        self.assertIn(
            "//t:pair's schematic's pairs can't say which inputs are a pair: ",
            steering_problem(_declared(_Steered), broken, "//t:pair") or "",
        )

    def test_each_input_held_high_or_a_reason(self) -> None:
        for spec in (_Steered, _Slewing, _Balanced):
            with self.subTest(spec=spec.__name__):
                self.assertIsNone(
                    steering_problem(_declared(spec), self.pair, "//t:pair")
                )
        self.assertEqual(
            steering_problem(_declared(_OneWay), self.pair, "//t:pair"),
            "//t:pair's schematic has a differential pair at its inputs (inn and "
            "inp), but its spec declares no DC state or activity that holds inn "
            "above inp, as wear follows the most current that each side carries: "
            "mark the hook that does, @operating_point(steered=...) or "
            "@activity(steered=...) with the input that it holds high, or say why "
            'its use holds no input apart, no_steering="why" in its class statement '
            '(decisions/specs.md, "A block with a differential pair at its inputs '
            'declares its steered states, ...")',
        )
        self.assertIn(
            "holds inn above inp, inp above inn,",
            steering_problem(_declared(BiasedSpec), self.pair, "//t:pair") or "",
        )

    def test_a_block_without_a_pair_needs_neither(self) -> None:
        self.assertIsNone(
            steering_problem(_declared(BiasedSpec), self.inverter, "//t:inv")
        )
        self.assertEqual(
            steering_problem(_declared(_Balanced), self.inverter, "//t:inv"),
            "//t:inv's spec says no_steering='a follower of a DC level', but its "
            "schematic has no differential pair at its inputs, two input ports "
            "that its symmetric or mirrored pairs map to each other, on the gates "
            "of a source-coupled pair: remove it from the spec's class statement",
        )
        self.assertEqual(
            steering_problem(_declared(_Steered), self.inverter, "//t:inv"),
            "//t:inv's spec marks high_inn's 'inn', high_inp's 'inp' steered, but "
            "no differential pair of its schematic has such an input (its pairs "
            "of inputs: none): a steered hook names an input port that the "
            "schematic's symmetric or mirrored pairs map to another input, both on "
            'the gates of a source-coupled pair (decisions/specs.md, "A block with '
            'a differential pair at its inputs declares its steered states, ...")',
        )

    def test_a_mark_names_an_input_of_a_pair(self) -> None:
        self.assertIn(
            "marks held_high's 'tail' steered, but no differential pair of its "
            "schematic has such an input (its pairs of inputs: inn and inp)",
            steering_problem(_declared(_Wrong), self.pair, "//t:pair") or "",
        )

    def test_the_test_fails_on_it_whatever_was_measured(self) -> None:
        """The target's test fails on it alone, whatever its action
        measured, unless the target opts out, where the check reads
        nothing."""
        measured = verification_pb2.ElectromigrationReport(
            cell="inv", pdk="gf180mcuD", states=["midway"], error="no way out"
        )
        # What the program declares of the spec in the report (check.rs's
        # `declare`).
        declared = _declared(_Balanced)
        measured.declared.extend(declared.declared)
        measured.steering = steering_problem(declared, self.inverter, "//t:inv") or ""
        self.assertIn("says no_steering='a follower of a DC level'", measured.steering)
        problems = judge(measured, "//t:inv", "", {})
        self.assertEqual(problems, [measured.steering])
        unchecked = verification_pb2.ElectromigrationReport(
            cell="pair", pdk="gf180mcuD", unchecked="its spec declares neither"
        )
        problems = judge(unchecked, "//t:pair", "logic", {})
        self.assertEqual((unchecked.unchecked, problems), ("logic", []))
        # Nothing measured and no error: the test fails, saying so.
        bare = verification_pb2.ElectromigrationReport(
            cell="inv", pdk="gf180mcuD", declared=["the DC state midway"]
        )
        self.assertEqual(
            judge(bare, "//t:inv", "", {}), ["the check measured nothing of inv"]
        )

    def test_how_the_pair_splits_its_current(self) -> None:
        """At each steered DC state, the share through the drains of the
        MOSFETs on the input held high, where it is the most even of the
        conditions, for people."""

        def pair(through_m1: float, through_m2: float) -> dict[str, dict[str, float]]:
            return {
                "M1": {"d": through_m1, "g": 0.0, "s": -through_m1, "b": 0.0},
                "M2": {"d": through_m2, "g": 0.0, "s": -through_m2, "b": 0.0},
            }

        currents: dict[At, Measured] = {
            At("high_inp", "tt"): pair(99e-6, 1e-6),
            At("high_inp", "ss"): pair(95e-6, 5e-6),
            At("high_inn", "tt"): pair(0.0, 0.1 * MA),
            At("balanced", "tt"): pair(50e-6, 50e-6),
        }
        found = steered_splits(_declared(_Steered), self.pair, currents)
        self.assertEqual(
            [
                (
                    s.state,
                    s.input,
                    s.image,
                    list(s.input_devices),
                    list(s.image_devices),
                )
                for s in found
            ],
            [
                ("high_inn", "inn", "inp", ["M2"], ["M1"]),
                ("high_inp", "inp", "inn", ["M1"], ["M2"]),
            ],
        )
        self.assertEqual(
            [(s.input_share, s.condition) for s in found], [(1.0, "tt"), (0.95, "ss")]
        )
        self.assertAlmostEqual(found[1].amperes, 100e-6)
        placed = steered_splits(
            _declared(_Steered),
            placed_pair(units.um(2), GF180).package,
            {
                At("high_inp", "tt"): {
                    names.inside("X1", device): terminals
                    for device, terminals in pair(99e-6, 1e-6).items()
                }
            },
        )
        self.assertEqual(
            [(list(s.input_devices), list(s.image_devices)) for s in placed],
            [(["XX1.M1"], ["XX1.M2"])],
        )
        report = verification_pb2.ElectromigrationReport(
            cell="pair", pdk="gf180mcuD", states=["high_inp"], steered=found[1:]
        )
        self.assertIn(
            "  high_inp holds inp above inn: the pair's drains split 95.0 % (M1, "
            "on inp) to 5.0 % (M2, on inn) at its most even, 0.1 mA in all, at ss",
            summary(report),
        )

    def test_the_report_has_the_splits(self) -> None:
        """The program puts each steered DC state's split in the report that
        it measures: of the pair's row, placed unrouted, each state's
        currents through M1's and M2's drains."""
        block = differential_pair(units.um(2), GF180)
        layout, _ = diagrams.rows(
            block,
            "pair.stk",
            GF180,
            text=diagrams.frame_of(
                'nmos := row("M1 M2", sd = "down")', 'ground := rail("vss")'
            ),
        )
        layout.cell.freeze()
        spec = _Steered(
            block, GF180, units.um(2), requirements=Use(lifetime=lifetime(125, (1.0,)))
        )

        def simulate(
            spec: Spec[units_pb2.Length, Use], conditions: Sequence[Condition]
        ) -> dict[At, Measured]:
            return {
                At(state, condition.describe()): {
                    "M1": {"d": first, "g": 0.0, "s": -first, "b": 0.0},
                    "M2": {"d": second, "g": 0.0, "s": -second, "b": 0.0},
                }
                for condition in conditions
                for state, first, second in (
                    ("balanced", 5e-5, 5e-5),
                    ("high_inp", 1e-4, 0.0),
                    ("high_inn", 0.0, 1e-4),
                )
            }

        report = measure_target(
            layout.cell,
            block.package,
            TECH,
            _read(spec, simulate, "//t:pair"),
            "//t:pair",
            in_process=True,
        )
        self.assertEqual(
            [(s.state, s.input, s.input_share) for s in report.steered],
            [("high_inn", "inn", 1.0), ("high_inp", "inp", 1.0)],
        )

    def test_a_spec_that_declares_nothing_has_no_steering_problem(self) -> None:
        """Of a spec that declares no DC state and no activity, which the
        check reports as unchecked, nothing is said of its steered states,
        though the schematic has a pair at its inputs."""
        block = differential_pair(units.um(2), GF180)
        spec = IdleSpec(
            block, GF180, units.um(2), requirements=Use(lifetime=lifetime())
        )
        report = measure_target(
            Cell(block.name),
            block.package,
            TECH,
            _read(spec, _unsimulated, "//t:pair"),
            "//t:pair",
            in_process=True,
        )
        self.assertTrue(report.unchecked)
        self.assertEqual(report.steering, "")


if __name__ == "__main__":
    unittest.main()
