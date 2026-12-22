# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the poly checks: the runs of a net's poly held to each hazard's
figures through the crate (poly_currents.py's `held`), the drop's boundary
among them, both PDKs' answers with Ledare's estimates, and the report of a
target, measured by its program run as a process as a sweep runs it
(poly_currents_program.py), on a resistor of Ledare's own with currents
made up for it, an activity's left out: against gf180mcuD's PL.10 and
Ledare's estimates of 5.3 item 4's width and drop, and against Ledare's
estimate of sky130A's poly current; and the actions' program
(poly_currents_report.rs, of each hazard) run as its action runs it, on the
electromigration check's inverter, whose readings the pool rules that a
block's are simulate (the target `nominal_90_gf180mcuD_pool`,
fixture_pools.bzl)."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.devices import passives
from ledare.layout.tech import Tech
from ledare.pdk import answers_files, check_estimates, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.signoff import (
    fixture_pools,
    pool,
    pool_program,
    pool_readings,
    programs,
    readings_pb2,
)
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.inverter_pools import POOLS
from ledare.signoff.electromigration.testing import inverter_layout, lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.poly_currents import (
    poly_currents_config_pb2,
    poly_currents_report_pb2,
)
from ledare.signoff.readings import Readings
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.poly_currents import (
    narrow_poly_program,
    poly_currents_program,
)
from ledare.toolbox.signoff.poly_currents.poly_currents import CURRENTS, NARROW
from ledare.toolbox.signoff.poly_currents.poly_currents_program import PROGRAMS

GF180 = pdk_testing.load("gf180mcuD")

# Why the checks read no activity, as their reports say (poly_currents.rs's
# `ACTIVITIES_UNCHECKED`).
ACTIVITIES_UNCHECKED = (
    "the check holds the DC states alone: the figure's source doesn't say "
    "whether it is an average, an RMS or a peak, a drop that is critical is a "
    "DC one, and a gate's current over an activity is its charge, which "
    "reverses"
)
SKY130 = pdk_testing.load("sky130A")

# The current that the made-up states put through the resistor.
THROUGH_A = 3e-4


def _read(
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
) -> Readings:
    """The check's readings of `spec`, `target`'s, the pool's part what
    `read` gives, as a test builds them in process
    (signoff/pool_readings.py's `of_spec`)."""
    return pool_readings.of_spec(
        spec,
        target,
        spec.pdk.name if spec is not None else "",
        "poly_currents",
        currents=read,
    )


@schematic_script(parameters=units_pb2.Length)
def load(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """A poly resistor of the least width, `p` long, from vdd to vss."""
    del pdk
    return f"""
        ports([supply("vdd"), ground("vss")])
        resistor("R1", "poly_high", a = net("vdd"), b = net("vss"), body = net("vss"), l = {units.length_nm(p)})
    """


def _biased(dut: Block, condition: Condition) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class LoadSpec(
    Spec[units_pb2.Length, Use], no_activity="a resistor held across its supply"
):
    """The load's spec, which declares one DC state, `biased`."""

    @spec_lib.operating_point(typical=True)
    def biased(self, condition: Condition) -> Block:
        return _biased(self.dut, condition)


class SwitchedSpec(
    Spec[units_pb2.Length, Use], no_operating_point="switched, never at rest"
):
    """The load's spec, which declares an activity alone."""

    @spec_lib.activity
    def switched(self, condition: Condition) -> Activity:
        raise AssertionError("not simulated")


class BothSpec(Spec[units_pb2.Length, Use]):
    """The load's spec, which declares a DC state and an activity."""

    @spec_lib.operating_point(typical=True)
    def biased(self, condition: Condition) -> Block:
        return _biased(self.dut, condition)

    @spec_lib.activity
    def switched(self, condition: Condition) -> Activity:
        raise AssertionError("not simulated")


def _spec(
    kind: type[Spec[Any, Any]] = LoadSpec, pdk: pdk_lib.Pdk = GF180
) -> Spec[Any, Any]:
    p = units.um(10)
    return kind(load(p, pdk), pdk, p, requirements=Use(lifetime=lifetime(90)))


def _cell(block: Block, pdk: pdk_lib.Pdk = GF180) -> Cell:
    """The load, drawn as the passives draw it, a pin over each end's pad."""
    (device,) = block.module.netlist.devices
    drawing = passives.resistors(
        Tech(pdk), [("R1", device.pdk_resistor)], (), tap="down"
    )
    cell = Cell(block.name)
    for shape in drawing.shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    for terminal in drawing.terminals:
        if terminal.name in ("a", "b"):
            cell.pin(terminal.shape.net, "m1", terminal.shape.rect)
    cell.freeze()
    return cell


def _made_up(
    amperes: float = THROUGH_A,
) -> Callable[[Spec[Any, Any], Sequence[Condition]], dict[At, Measured]]:
    """What the pool gives: `amperes` through the resistor, at each DC state
    and condition, and ten times as much over the activity's period, which
    the check leaves out."""

    def read(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> dict[At, Measured]:
        times = np.array([0.0, 1e-9, 2e-9])
        found: dict[At, Measured] = {}
        for condition in conditions:
            found[At("biased", condition.describe())] = {
                "R1": {"a": amperes, "b": -amperes, "body": 0.0}
            }
            found[At("switched", condition.describe())] = Waveforms(
                times,
                {
                    "R1": {
                        "a": 10 * amperes * np.ones(3),
                        "b": -10 * amperes * np.ones(3),
                    }
                },
            )
        return found

    return read


def _answers(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.HazardAnswers]:
    """`pdk`'s catalogue, filled from Ledare's estimates of the poly checks'
    figures, as their programs fill it."""
    return check_estimates.filled(
        signoff_lib.answers(pdk),
        narrow_poly_program.estimated(pdk) + poly_currents_program.estimated(pdk),
    )


def _measured(
    hazard: str,
    answers: check_estimates.Filled[signoff_pb2.HazardAnswers] | None = None,
    spec: Spec[Any, Any] | None = None,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]]
    | None = None,
    pdk: pdk_lib.Pdk = GF180,
) -> poly_currents_report_pb2.PolyCurrentsReport:
    """The report of the hazard's program of the load, its spec `spec`, on
    `pdk`, its answers `answers`, as an answers file keeps them, or, where
    none are given, filled from Ledare's estimates by its program."""
    spec = spec or _spec(pdk=pdk)
    return _given(
        hazard,
        _cell(spec.dut, pdk),
        spec.dut.package,
        pdk,
        _read(spec, "//t", read or _made_up()),
        answers,
    )


# Each hazard's function of what it measures from, its program's.
_MEASURES = {
    CURRENTS: poly_currents_program.measure,
    NARROW: narrow_poly_program.measure,
}


def _given(
    hazard: str,
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    readings: Readings,
    answers: check_estimates.Filled[signoff_pb2.HazardAnswers] | None,
) -> poly_currents_report_pb2.PolyCurrentsReport:
    """The report of the hazard's program, run as a process as a sweep runs
    it, of `cell`, the layout of `package`, on `pdk`, of `readings`, its
    answers `answers` written as an answers file keeps them where given."""
    with tempfile.TemporaryDirectory() as directory:
        path = None
        if answers is not None:
            records, unmade = pool_program.recorded(answers.fills)
            assert not unmade, unmade
            own = signoff_lib.answers(pdk)
            path = Path(directory) / "config.binpb"
            path.write_bytes(
                poly_currents_config_pb2.PolyCurrentsConfig(
                    own=getattr(own, hazard),
                    answers=getattr(answers.answers, hazard),
                    poly_resistance=signoff_lib.poly_resistance(pdk),
                    fills=records,
                ).SerializeToString()
            )
        given = pool.Given(
            target="//t",
            pdk=pdk,
            package=package,
            cell=cell,
            readings=readings,
            answers=path,
        )
        return _MEASURES[hazard](given)


class PartsTest(unittest.TestCase):
    def test_each_pdks_answers(self) -> None:
        """gf180mcuD answers both by its figures, PL.10's 1 mA per um and,
        for 5.3 item 4, no width and no drop, which Ledare's estimates give,
        twice the least and 1 mV; sky130A answers both unchecked, and
        Ledare's estimates give each whole, PL.10's figure and 5.3 item 4's
        guideline, its drop the drop's estimate."""
        own = signoff_lib.answers(GF180)
        self.assertEqual(
            own.narrow_poly.limits.figure.WhichOneof("figure"), "unchecked"
        )
        self.assertEqual(own.narrow_poly.limits.drop.WhichOneof("figure"), "unchecked")
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                answers = _answers(pdk).answers
                self.assertEqual(
                    value_in(answers.poly_currents.limits.figure.at_most, "mA/um"), 1
                )
                narrow = answers.narrow_poly
                self.assertTrue(narrow.guideline)
                self.assertEqual(narrow.limits.figure.least_width_multiple, 2)
                self.assertEqual(value_in(narrow.limits.drop.drop, "mV"), 1)
        sky = signoff_lib.answers(SKY130)
        for hazard in (CURRENTS, NARROW):
            self.assertEqual(getattr(sky, hazard).WhichOneof("answer"), "unchecked")


class MeasureTargetTest(unittest.TestCase):
    def test_what_has_nothing_to_read_is_unchecked(self) -> None:
        """A PDK that answers the hazard unchecked, with no estimate of it,
        reads nothing."""

        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> Mapping[At, Measured]:
            raise AssertionError("read")

        for hazard in (CURRENTS, NARROW):
            with self.subTest(hazard=hazard):
                report = _measured(
                    hazard,
                    check_estimates.filled(signoff_lib.answers(SKY130), []),
                    read=nothing,
                    pdk=SKY130,
                )
                self.assertTrue(
                    report.unchecked.startswith("sky130A answers it unchecked:")
                )

    def test_a_cell_without_poly_reads_nothing(self) -> None:
        """Nothing is at risk, whatever the spec declares, a block without
        one too: the check reads nothing, and reports no reason that it has
        nothing to read; a cell with poly counts each shape."""

        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> Mapping[At, Measured]:
            raise AssertionError("read")

        spec = _spec()
        self.assertGreater(_measured(CURRENTS).poly_shapes, 0)
        for hazard in (CURRENTS, NARROW):
            for given in (None, spec):
                with self.subTest(hazard=hazard, spec=given is not None):
                    report = _given(
                        hazard,
                        Cell("t"),
                        circuit_pb2.Package(top="t"),
                        GF180,
                        _read(given, "//t", nothing),
                        _answers(GF180),
                    )
                    self.assertEqual(
                        (report.poly_shapes, report.unchecked, report.error),
                        (0, "", ""),
                    )
                    self.assertEqual(list(report.nets), [])

    def test_a_figure_that_nothing_gives(self) -> None:
        """gf180mcuD's own answer of the width and the drop, without Ledare's
        estimates."""
        own = check_estimates.filled(signoff_lib.answers(GF180), [])
        report = _measured(NARROW, own)
        self.assertEqual(
            report.unchecked,
            "gf180mcuD gives no figure of it: "
            + signoff_lib.answers(GF180).narrow_poly.limits.figure.unchecked.reason,
        )

    def test_each_net_s_poly_against_pl_10(self) -> None:
        """The resistor's 0.3 mA runs through each head, 1 um wide: 0.3 of
        PL.10's 1 mA per um, on vdd and on vss; the activity's ten times as
        much is left out. Poly's resistance is recorded."""
        report = _measured(CURRENTS, spec=_spec(BothSpec))
        self.assertEqual(report.error, "")
        self.assertEqual(report.source, "GF180MCU design manual, 7.7 (PL.10)")
        self.assertFalse(report.guideline)
        self.assertEqual(list(report.states), ["biased"])
        self.assertEqual(list(report.activities), ["switched"])
        self.assertEqual(report.activities_unchecked, ACTIVITIES_UNCHECKED)
        self.assertEqual([n.item for n in report.nets], ["vdd", "vss"])
        for net in report.nets:
            self.assertAlmostEqual(net.ratio, 0.3)
            self.assertFalse(net.over)
            self.assertAlmostEqual(net.runs[0].width_um, 1.0)
        self.assertEqual(list(report.estimated), [])
        self.assertEqual(
            (report.poly_typical_ohms, report.poly_high_ohms, report.poly_low_ohms),
            (7.3, 15.0, 1.0),
        )

    def test_each_net_s_poly_against_the_estimated_width(self) -> None:
        """Each head against Ledare's estimates, twice PL.1's 0.18 um where
        a run's drop is 1 mV or more: its run along it, 1 um wide, whose
        drop is critical, about 1.4 mV at 0.3 mA at the high resistances, is
        0.36 of the width;
        its run sideways, across its 0.61 um length, drops less and isn't
        held. Both estimates are named, each holding both nets."""
        report = _measured(NARROW)
        self.assertEqual(report.error, "")
        self.assertTrue(report.guideline)
        self.assertAlmostEqual(report.least_um, 0.18)
        self.assertEqual(report.drop_limit_mv, 1.0)
        for net in report.nets:
            self.assertAlmostEqual(net.limit, 0.36)
            self.assertAlmostEqual(net.ratio, 0.36)
            self.assertFalse(net.over)
            worst = net.runs[0]
            self.assertTrue(worst.critical)
            self.assertAlmostEqual(worst.width_um, 1.0)
            self.assertGreaterEqual(worst.drop_mv, 1.0)
            sideways = [r for r in net.runs if not np.isclose(r.width_um, 1.0)]
            self.assertTrue(sideways)
            self.assertFalse(any(r.critical for r in sideways))
        self.assertEqual(
            sorted((e.estimate, e.held) for e in report.estimated),
            [("estimated_narrow_poly", 2), ("estimated_narrow_poly_drop", 2)],
        )

    def test_sky130A_against_ledare_s_estimate_of_pl_10(self) -> None:
        """sky130A's heads against Ledare's estimate of its poly current,
        GF180MCU's PL.10: the bar contact runs the full 2.00 um length of
        the 0.35 x 2.08 um head, so the root-clean cross-sections flank the
        bar along its 2.08 um sides where each 80 nm overhang feeds the
        contact (80/350 / 2.08 = 0.1099 of the figure per mA); so 7.5 mA
        meets it (0.824) and 10 mA falls short (1.099), in proportion."""
        ratios = []
        for amperes, over in ((7.5e-3, False), (10e-3, True)):
            with self.subTest(amperes=amperes):
                report = _measured(CURRENTS, read=_made_up(amperes), pdk=SKY130)
                self.assertEqual(report.error, "")
                self.assertEqual(report.source, "GF180MCU design manual, 7.7 (PL.10)")
                for net in report.nets:
                    self.assertAlmostEqual(net.runs[0].width_um, 2.08)
                    self.assertEqual(net.over, over)
                ratios.append(report.nets[0].ratio)
                (estimated,) = report.estimated
                self.assertEqual(
                    (estimated.estimate, estimated.held), ("estimated_poly_currents", 2)
                )
        self.assertAlmostEqual(ratios[1] / ratios[0], 4 / 3, places=6)
        self.assertAlmostEqual(ratios[0], 0.824, delta=0.01)

    def test_an_activity_alone_reads_nothing(self) -> None:
        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> Mapping[At, Measured]:
            raise AssertionError("read")

        report = _measured(CURRENTS, spec=_spec(SwitchedSpec), read=nothing)
        self.assertEqual((report.unchecked, report.error), ("", ""))
        self.assertEqual(list(report.activities), ["switched"])
        self.assertEqual(report.activities_unchecked, ACTIVITIES_UNCHECKED)
        self.assertEqual(list(report.nets), [])

    def test_a_use_without_a_lifetime_is_an_error(self) -> None:
        spec = _spec()
        spec.requirements.ClearField("lifetime")
        report = _measured(CURRENTS, spec=spec)
        self.assertIn("lifetime", report.error)
        self.assertEqual(list(report.nets), [])


def _run(hazard: str) -> poly_currents_report_pb2.PolyCurrentsReport:
    """The report that the action's program of `hazard` writes of the
    electromigration check's inverter on gf180mcuD, given no pool, at its
    nominal supply, by gf180mcuD's answers file of its set, run as its
    action runs it."""
    spec = POOLS["nominal_90"].spec(GF180)
    drawn = inverter_layout.draw(units.um(2), GF180)
    with tempfile.TemporaryDirectory() as directory:
        # Its readings, as its pools' target wrote them by the pool rules
        # that a block's are, written where its action would read them.
        readings = Path(directory) / "readings.binpb"
        # Of the check's kind, as the readings action writes each check's
        # file: the pools' target's files are the readings with their
        # periods held whole, which state none (`PoolReadings.kind`).
        stated = readings_pb2.PoolReadings.FromString(
            fixture_pools.readings(
                "ledare/toolbox/signoff/poly_currents",
                "nominal_90_gf180mcuD_pool",
                hazard,
            )
        )
        stated.kind = hazard
        readings.write_bytes(stated.SerializeToString(deterministic=True))
        config_path = (
            config_files.poly_currents("gf180mcuD")
            if hazard == CURRENTS
            else config_files.narrow_poly("gf180mcuD")
        )
        written = programs.run(
            PROGRAMS[hazard],
            [
                "report",
                "--cells={cells}",
                "--circuit={circuit}",
                "--pdk=gf180mcuD",
                "--descriptor={descriptor}",
                "--block=//t",
                "--readings={readings}",
                "--pool-answers={pool_answers}",
                "--config={config}",
                "--report={report}",
            ],
            {
                "cells": drawn.cell.library("gf180mcuD").SerializeToString(),
                "circuit": spec.dut.package.SerializeToString(),
                "descriptor": GF180.descriptor.SerializeToString(),
                "readings": readings,
                "pool_answers": Path(answers_files.path("gf180mcuD", "pool")),
                "config": config_path,
            },
            ["report"],
        )["report"]
    return poly_currents_report_pb2.PolyCurrentsReport.FromString(written)


class MainTest(unittest.TestCase):
    def test_the_action_on_the_inverter_simulated(self) -> None:
        """The action's program, given its readings of the DC state
        simulated by its pools, writes the report: the inverter's gate draws
        nothing at it, so no run of poly carries a DC current."""
        report = _run(CURRENTS)
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.states), ["midway"])
        self.assertEqual(list(report.nets), [])

    def test_the_guidelines_action_reads_its_estimates(self) -> None:
        """The guideline's program fills its answer from Ledare's estimates,
        the width and the drop, which hold nothing here."""
        report = _run(NARROW)
        self.assertEqual(report.error, "")
        self.assertTrue(report.guideline)
        self.assertEqual(
            sorted((e.estimate, e.held) for e in report.estimated),
            [("estimated_narrow_poly", 0), ("estimated_narrow_poly_drop", 0)],
        )


if __name__ == "__main__":
    unittest.main()
