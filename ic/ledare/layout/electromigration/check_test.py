"""Tests check.py: the check of the inverter and of a chain of two, a
block of blocks, as a target runs it: its opt-out, a PDK without
limits, the use's lifetime and conditions, and a child's shortfalls; and
the opt-out and an unchecked target's report on their own."""

from __future__ import annotations

import unittest
from collections.abc import Mapping, Sequence

from ic.ledare import units, units_pb2
from ic.ledare.child import Child
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import verification_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration.check import (
    check,
    measure_layout,
    opt_out_problem,
)
from ic.ledare.layout.electromigration.entering import At, Measured
from ic.ledare.layout.electromigration.report import Known, Placed, summary
from ic.ledare.layout.electromigration.simulation import conditions_of
from ic.ledare.layout.electromigration.testing import (
    GF180,
    MA,
    TECH,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    chain,
    chain_layout,
    check_inverter,
    drawn_inverter,
    inverter,
    inverter_spec,
    layer_of,
    lifetime,
    through_chain,
    through_inverter,
)
from ic.ledare.layout.electromigration.testing_pb2 import Lifetime
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


def _chained() -> tuple[Cell, circuit_pb2.Package]:
    """The chain's layout: two of the inverters, 2 um wide."""
    drawn = chain_layout.draw(units.um(2), GF180)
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
        requirements=Lifetime(lifetime=lifetime(scales=(1.0,))),
    )

    def simulate(
        spec: Spec[units_pb2.Length, Lifetime], conditions: Sequence[Condition]
    ) -> dict[At, Measured]:
        return {
            At("midway", c.describe()): through_chain(first, second) for c in conditions
        }

    return check(
        cell,
        package,
        TECH,
        spec,
        BiasedSpec,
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
        """A spec that refuses DC states and activities needs the opt-out;
        one that declares either refuses it."""
        _, problems = check_inverter(inverter_spec(cls=IdleSpec))
        (problem,) = problems
        self.assertIn(
            "//t:inverter has a spec that declares no DC state and no activity "
            "(no_operating_point='CMOS logic: no current at rest but leakage', "
            "no_activity='a fixture whose input nothing drives')",
            problem,
        )
        self.assertIn('no_electromigration_check = "why"', problem)
        report, problems = check_inverter(inverter_spec(cls=IdleSpec), no_check="logic")
        self.assertEqual((report.unchecked, problems), ("logic", []))
        self.assertEqual(
            summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: unchecked: logic",
        )
        (problem,) = check_inverter(inverter_spec(), no_check="logic")[1]
        self.assertIn(
            "lists no_electromigration_check ('logic'), but its spec declares "
            "the DC state midway, which the check reads",
            problem,
        )
        (problem,) = check_inverter(inverter_spec(cls=LogicSpec), no_check="logic")[1]
        self.assertIn(
            "lists no_electromigration_check ('logic'), but its spec declares "
            "the activity cycling, which the check reads",
            problem,
        )
        (problem,) = check_inverter(None)[1]
        self.assertIn("//t:inverter has no spec", problem)
        self.assertEqual(check_inverter(None, no_check="no spec yet")[1], [])
        (problem,) = check_inverter(
            inverter_spec(cls=IdleSpec), "logic", {("vdd", "m1"): Known(2, "why")}
        )[1]
        self.assertIn(
            "lists m1 of vdd, which the check doesn't measure on gf180mcuD: logic",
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
        self.assertIn("lists no_electromigration_check ('logic')", problem)
        (problem,) = _check_chain(
            0.05 * MA, 0.1 * MA, known={("vdd", "m1"): Known(2, "why")}
        )[1]
        self.assertIn("known_overcurrents lists m1 of vdd, whose worst wire", problem)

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
        self.assertTrue(any("vdd's m1 is over its limit" in p for p in problems))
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
        self.assertTrue(any("vdd's m1 is over its limit" in p for p in problems))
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
        self.assertFalse([p for p in problems if "m1 of vdd" in p or "vdd's m1" in p])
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
        bare.electromigration.ClearField("columns")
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
            requirements=Lifetime(load=1),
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
        conditions that the check simulates, and nothing else; each figure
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
            s: Spec[units_pb2.Length, Lifetime], at: Sequence[Condition]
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
        for measured in next(n for n in report.nets if n.net == "vdd").layers:
            self.assertEqual(
                measured.worst.condition, "tt, passives ll, 85 °C, vdd 3.96 V"
            )


def _unsimulated(
    spec: Spec[units_pb2.Length, Lifetime], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    raise AssertionError("an unchecked target simulates nothing")


class OptOutTest(unittest.TestCase):
    """A target's opt-out, and what an unchecked target's report says."""

    def test_the_opt_out_says_what_the_spec_does(self) -> None:
        """None is needed where the spec declares a DC state or an activity,
        and one where it declares neither or there is no spec."""
        self.assertIsNone(opt_out_problem(BiasedSpec, "", "//t:a"))
        self.assertIsNone(opt_out_problem(LogicSpec, "", "//t:a"))
        self.assertIsNone(opt_out_problem(IdleSpec, "logic", "//t:a"))
        self.assertIsNone(opt_out_problem(None, "no spec yet", "//t:a"))
        self.assertEqual(
            opt_out_problem(None, "", "//t:a"),
            "//t:a has no spec, so the electromigration check has nothing to read: "
            'its target says so, with why, in its BUILD.bazel: no_electromigration_check = "why"',
        )
        self.assertEqual(
            opt_out_problem(BiasedSpec, "logic", "//t:a"),
            "//t:a lists no_electromigration_check ('logic'), but its spec declares "
            "the DC state midway, which the check reads: remove it from its "
            "BUILD.bazel",
        )

    def test_an_unchecked_layout_simulates_nothing(self) -> None:
        """A target that opts out, a block without a spec, and a spec that
        declares no DC state and no activity are reported as unchecked,
        why, without simulating or measuring."""
        cell, package = drawn_inverter()
        for spec, no_check, why in (
            (inverter_spec(), "logic", "logic"),
            (None, "", "//t:inverter has no spec"),
            (
                inverter_spec(cls=IdleSpec),
                "",
                "its spec declares no DC state and no activity: CMOS logic: no "
                "current at rest but leakage; a fixture whose input nothing drives",
            ),
        ):
            with self.subTest(why=why):
                report, problems = measure_layout(
                    cell, package, TECH, spec, "//t:inverter", _unsimulated, no_check
                )
                self.assertEqual((report.unchecked, problems), (why, []))
                self.assertEqual((report.cell, report.pdk), (cell.name, "gf180mcuD"))
                self.assertEqual(list(report.nets), [])


if __name__ == "__main__":
    unittest.main()
