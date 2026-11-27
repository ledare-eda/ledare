"""Tests the poly checks: the runs of a net's poly held to each hazard's
figures through the crate (poly_currents.py's `held`), the drop's boundary
among them, both PDKs' answers with Ledare's estimates, and the report of a
target, measured by its program run as a process as a sweep runs it
(poly_currents_program.py), on a resistor of Ledare's own with currents
made up for it, an activity's left out: against gf180mcuD's PL.10 and
Ledare's estimates of 5.3 item 4's width and drop, and against Ledare's
estimate of sky130A's poly current; and the actions' program
(poly_currents_report.rs, of each hazard) run as its action runs it, on the
electromigration check's inverter, simulated in process."""

from __future__ import annotations

import dataclasses
import math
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
from ledare.pdk import answers_files, check_estimates, signoff_answers_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import value_in
from ledare.schematic import parts
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    supply,
)
from ledare.signoff import pool, pool_program, pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.poly import Run
from ledare.signoff.electromigration.testing import (
    inverter_layout,
    inverter_spec,
    lifetime,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.poly_currents import (
    narrow_poly_program,
    poly_currents,
    poly_currents_program,
    poly_currents_report_pb2,
)
from ledare.signoff.poly_currents.poly_currents import CURRENTS, NARROW
from ledare.signoff.poly_currents.poly_currents_program import PROGRAMS
from ledare.signoff.readings import Readings
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec

GF180 = pdk_lib.load("gf180mcuD")

# Why the checks read no activity, as their reports say (poly_currents.rs's
# `ACTIVITIES_UNCHECKED`).
ACTIVITIES_UNCHECKED = (
    "the check holds the DC states alone: the figure's source doesn't say "
    "whether it is an average, an RMS or a peak, a drop that is critical is a "
    "DC one, and a gate's current over an activity is its charge, which "
    "reverses"
)
SKY130 = pdk_lib.load("sky130A")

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


@generator(parameters=units_pb2.Length, ports=[supply("vdd"), ground("vss")])
def load(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A poly resistor of the least width, `p` long, from vdd to vss."""
    resistor = pdk.resistor_class("poly_high").resistor(l=units.length_nm(p))
    netlist.add("R1", resistor, a="vdd", b="vss", body="vss")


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
    drawing = passives.resistors(Tech(pdk), [("R1", device.pdk_resistor)], ())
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


def _answers(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """`pdk`'s catalogue, filled from Ledare's estimates of the poly checks'
    figures, as their programs fill it."""
    return check_estimates.filled(
        signoff_lib.load(pdk),
        narrow_poly_program.estimated(pdk) + poly_currents_program.estimated(pdk),
    )


def _measured(
    hazard: str,
    answers: check_estimates.Filled[signoff_pb2.Signoff] | None = None,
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
    answers: check_estimates.Filled[signoff_pb2.Signoff] | None,
) -> poly_currents_report_pb2.PolyCurrentsReport:
    """The report of the hazard's program, run as a process as a sweep runs
    it, of `cell`, the layout of `package`, on `pdk`, of `readings`, its
    answers `answers` written as an answers file keeps them where given."""
    with tempfile.TemporaryDirectory() as directory:
        path = None
        if answers is not None:
            records, unmade = pool_program.recorded(answers.fills)
            assert not unmade, unmade
            path = Path(directory) / "answers.binpb"
            path.write_bytes(
                signoff_answers_pb2.SignoffAnswers(
                    answers=answers.answers, fills=records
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


def _run_of(
    net: str, ma_per_um: float, narrowest_um: float, drop_mv: float = 0.0
) -> Run:
    return Run(
        net=net,
        ma_per_um=ma_per_um,
        width_um=narrowest_um,
        narrowest_um=narrowest_um,
        x_um=0.0,
        y_um=0.0,
        at=At("s", "c"),
        resistances="typical",
        exit="e",
        shapes=(),
        instance="",
        instance_net="",
        drop_mv=drop_mv,
    )


class PartsTest(unittest.TestCase):
    def test_each_pdks_answers(self) -> None:
        """gf180mcuD answers both by its figures, PL.10's 1 mA per um and,
        for 5.3 item 4, no width and no drop, which Ledare's estimates give,
        twice the least and 1 mV; sky130A answers both unchecked, and
        Ledare's estimates give each whole, PL.10's figure and 5.3 item 4's
        guideline, its drop the drop's estimate."""
        own = signoff_lib.load(GF180)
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
        sky = signoff_lib.load(SKY130)
        for hazard in (CURRENTS, NARROW):
            self.assertEqual(getattr(sky, hazard).WhichOneof("answer"), "unchecked")

    def test_a_net_held_to_a_current(self) -> None:
        """Each net's worst run by its current per um, over the figure
        beyond the operating point's tolerance alone."""
        (vdd,) = poly_currents.held(
            [_run_of("vdd", 0.5, 1.0), _run_of("vdd", 1.5, 2.0)], CURRENTS, 1.0
        )
        self.assertEqual((vdd.item, vdd.limit, vdd.over), ("vdd", 1.0, True))
        self.assertAlmostEqual(vdd.ratio, 1.5)
        self.assertEqual([r.over for r in vdd.runs], [True, False])
        (within,) = poly_currents.held(
            [_run_of("vdd", 1.0 + 1e-12, 1.0)], CURRENTS, 1.0
        )
        self.assertFalse(within.over)

    def test_a_net_is_held_by_its_runs_judged_figures(self) -> None:
        """A net's verdict is its runs' as judged: runs either side of the
        operating point's tolerance at the limit give the over one's
        ratio and verdict, the over listed first whatever their order;
        and a run that names a cross-section among tied ones is held by
        its judged figure, not its own."""
        (vdd,) = poly_currents.held(
            [_run_of("vdd", 1.0000008, 1.0), _run_of("vdd", 1.0000012, 2.0)],
            CURRENTS,
            1.0,
        )
        self.assertEqual((vdd.ratio, vdd.over), (1.0000012, True))
        self.assertEqual(
            [(r.over, r.ma_per_um) for r in vdd.runs],
            [(True, 1.0000012), (False, 1.0000008)],
        )
        named = dataclasses.replace(_run_of("vdd", 1.0, 1.0), judged_ma_per_um=1.5)
        (judged,) = poly_currents.held([named], CURRENTS, 1.2)
        self.assertTrue(judged.over)
        self.assertEqual(judged.runs[0].judged_ma_per_um, 1.5)
        self.assertEqual(judged.runs[0].ma_per_um, 1.0)
        dropped = dataclasses.replace(
            named, drop_mv=0.9999998, judged_drop_mv=1.0000002
        )
        (narrow,) = poly_currents.held([dropped], NARROW, 2.0, 0.18, 1.0)
        self.assertTrue(narrow.runs[0].critical)

    def test_tied_runs_are_listed_in_the_net_s_order(self) -> None:
        """Runs of ratios tied, 5e-8 apart, are listed in the net's order,
        whichever a solver's rounding makes the larger; 5 ppm apart, the
        larger first."""
        for later in (1.5 + 7.5e-8, 1.5 - 7.5e-8):
            (vdd,) = poly_currents.held(
                [_run_of("vdd", 1.5, 1.0), _run_of("vdd", later, 2.0)], CURRENTS, 1.0
            )
            self.assertEqual([r.ma_per_um for r in vdd.runs], [1.5, later])
        (apart,) = poly_currents.held(
            [_run_of("vdd", 1.5, 1.0), _run_of("vdd", 1.5 * (1 + 5e-6), 2.0)],
            CURRENTS,
            1.0,
        )
        self.assertEqual([r.ma_per_um for r in apart.runs], [1.5 * (1 + 5e-6), 1.5])

    def test_a_run_of_nan_is_held_and_listed_as_base_did(self) -> None:
        """A run whose current per um is NaN, which orders against none,
        leaves its net held as base held it, by its runs' order, and every
        run listed, the whole net in base's order, a run over its limit not
        apart, where the ties found none tied with a NaN and listed none."""
        for currents in (
            (math.nan, 0.9),
            (0.9, math.nan),
            (0.5, math.nan, 0.9),
            (math.nan, 2.0),
            (0.5, math.nan, 2.0),
        ):
            runs = [_run_of("vdd", ma, float(x)) for x, ma in enumerate(currents, 1)]
            with self.subTest(currents):
                (vdd,) = poly_currents.held(runs, CURRENTS, 1.0)
                first = sorted(currents, key=lambda ma: -ma)[0]
                self.assertEqual(math.isnan(vdd.ratio), math.isnan(first))
                listed = [r.ma_per_um for r in vdd.runs]
                self.assertEqual(
                    [str(ma) for ma in listed],
                    [str(ma) for ma in sorted(currents, key=lambda ma: -ma)],
                )

    def test_a_net_held_to_a_width_where_its_drop_is_critical(self) -> None:
        """Each net's worst run of those whose drop is critical, 1 mV or
        more, by its narrowest width, over the figure, twice 0.18 um, where
        narrower; a run narrower whose drop is less is no shortfall."""
        (a,) = poly_currents.held(
            [_run_of("a", 0.1, 0.36, 2.0), _run_of("a", 0.1, 0.18, 2.0)],
            NARROW,
            2.0,
            0.18,
            1.0,
        )
        self.assertAlmostEqual(a.limit, 0.36)
        self.assertAlmostEqual(a.ratio, 2.0)
        self.assertTrue(a.over)
        self.assertEqual([r.over for r in a.runs], [True, False])
        (quiet,) = poly_currents.held(
            [_run_of("a", 0.1, 0.18, 0.5)], NARROW, 2.0, 0.18, 1.0
        )
        self.assertEqual(
            (quiet.ratio, quiet.over, quiet.runs[0].critical), (0.0, False, False)
        )

    def test_the_drops_boundary(self) -> None:
        """A drop just below the figure isn't critical, and one at it is."""
        for drop, over in ((1.0 - 1e-6, False), (1.0, True)):
            with self.subTest(drop_mv=drop):
                (a,) = poly_currents.held(
                    [_run_of("a", 0.1, 0.18, drop)], NARROW, 2.0, 0.18, 1.0
                )
                self.assertEqual(a.over, over)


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
                    check_estimates.filled(signoff_lib.load(SKY130), []),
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
        own = check_estimates.filled(signoff_lib.load(GF180), [])
        report = _measured(NARROW, own)
        self.assertEqual(
            report.unchecked,
            "gf180mcuD gives no figure of it: "
            + signoff_lib.load(GF180).narrow_poly.limits.figure.unchecked.reason,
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
        GF180MCU's PL.10: the worst run, each head's 0.35 um end where the
        body meets it, carries about a tenth of the resistor's current, as
        the head's contacts take the rest, 0.083 of the figure at 0.3 mA
        (as measured); so 3 mA meets it and 4 mA falls short, in
        proportion."""
        ratios = []
        for amperes, over in ((3e-3, False), (4e-3, True)):
            with self.subTest(amperes=amperes):
                report = _measured(CURRENTS, read=_made_up(amperes), pdk=SKY130)
                self.assertEqual(report.error, "")
                self.assertEqual(report.source, "GF180MCU design manual, 7.7 (PL.10)")
                for net in report.nets:
                    self.assertAlmostEqual(net.runs[0].width_um, 0.35)
                    self.assertEqual(net.over, over)
                ratios.append(report.nets[0].ratio)
                (estimated,) = report.estimated
                self.assertEqual(
                    (estimated.estimate, estimated.held), ("estimated_poly_currents", 2)
                )
        self.assertAlmostEqual(ratios[1] / ratios[0], 4 / 3, places=6)
        self.assertAlmostEqual(ratios[0], 0.833, delta=0.01)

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
    spec = inverter_spec(celsius=90, pdk=GF180, scales=(1.0,))
    drawn = inverter_layout.draw(units.um(2), GF180)
    with tempfile.TemporaryDirectory() as directory:
        # Its readings, simulated in process, as a sweep reads them,
        # written where its action would read them.
        readings = Path(directory) / "readings.binpb"
        readings.write_bytes(
            pool_readings.in_process(spec, "//t", "gf180mcuD", hazard, None)
            .complete()
            .SerializeToString(deterministic=True)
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
                "--answers={answers}",
                "--report={report}",
            ],
            {
                "cells": drawn.cell.library("gf180mcuD").SerializeToString(),
                "circuit": spec.dut.package.SerializeToString(),
                "descriptor": GF180.descriptor.SerializeToString(),
                "readings": readings,
                "pool_answers": Path(answers_files.path("gf180mcuD", "pool")),
                "answers": Path(answers_files.path("gf180mcuD", hazard)),
            },
            ["report"],
        )["report"]
    return poly_currents_report_pb2.PolyCurrentsReport.FromString(written)


class MainTest(unittest.TestCase):
    def test_the_action_on_the_inverter_simulated(self) -> None:
        """The action's program, given its readings of the DC state
        simulated in process, writes the report: the inverter's gate draws nothing at
        it, so no run of poly carries a DC current."""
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
