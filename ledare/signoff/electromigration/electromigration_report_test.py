# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the check's program (electromigration_report.rs), run as its
action runs it, on the inverter of Ledare's own fixtures, with the test's
verdict on its report (the tests' program, signoff/reading_tests), the pool's planner
(plan.py), and the limits that the answers files give."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import exceptions_pb2, units
from ledare.layout.tech import Tech, TechError
from ledare.pdk import answers, answers_files, descriptor_answers, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.signoff import pool_readings, programs, verification_pb2
from ledare.signoff.electromigration import plan as planner
from ledare.signoff.electromigration.check import PROGRAM
from ledare.signoff.electromigration.limits import limited
from ledare.signoff.electromigration.testing import drawn_inverter, lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.reading_tests import processes
from ledare.spec import preparation_pb2

_TESTING = "ledare.signoff.electromigration.testing"


def _limit(
    tech: Tech, layer: str, celsius: float, figure: str = "unidirectional"
) -> float:
    """`layer`'s `figure` of a current limit at `celsius`, in mA per um of a
    wire's width or per cut: of its one entry, on no conductor below, in
    the column that covers `celsius` (`Tech.limit_column`), as the crate
    `tech` reads it (ledare/layout/model/tech_tests.rs); none of a layer
    that the limits mark unlimited, which the crate refuses."""
    assert layer not in tech.unlimited, f"{layer} is unlimited"
    (limit,) = [
        found
        for found in tech.limit_column(celsius).limits
        if found.layer == layer and not found.below
    ]
    return value_in(getattr(limit, figure), "mA" if tech.is_cut(layer) else "mA/um")


class _Files:
    """The inverter's layout, circuit, parameters and requirements, written
    where a target's arguments would name them."""

    def __init__(self, directory: Path) -> None:
        cell, package = drawn_inverter()
        self.cells = directory / "cells.binpb"
        self.cells.write_bytes(cell.library("gf180mcuD").SerializeToString())
        self.circuit = directory / "circuit.binpb"
        self.circuit.write_bytes(package.SerializeToString())
        self.parameters = directory / "parameters.txtpb"
        self.parameters.write_text(text_format.MessageToString(units.um(2)))
        self.requirements = directory / "requirements.txtpb"
        self.requirements.write_text(
            text_format.MessageToString(Use(lifetime=lifetime()))
        )

    def arguments(self, spec: str, answers: str = "pool") -> list[str]:
        """The command's arguments of the inverter whose spec is `spec`,
        with gf180mcuD's answers file of `answers`' set, the pool's
        programs' of the planner, the check's own of the report."""
        return [
            f"--answers={answers_files.path('gf180mcuD', answers)}",
            "--pdk=gf180mcuD",
            f"--circuit={self.circuit}",
            "--block=//t:inverter",
            f"--generator={_TESTING}:inverter",
            f"--spec={_TESTING}:{spec}",
            f"--parameters-file={self.parameters}",
            f"--requirements-file={self.requirements}",
        ]


class CommandTest(unittest.TestCase):
    """The test and the planner, from their arguments."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.files = _Files(self.directory)

    def _report(
        self, descriptor: bytes | None = None
    ) -> verification_pb2.ElectromigrationReport:
        """The report that the action writes, of the inverter whose spec
        declares no DC state and no activity, from the readings that the
        pool's readings action writes of its empty pool, on gf180mcuD's
        descriptor or `descriptor`."""
        manifest = self.directory / "manifest.binpb"
        manifest.write_bytes(preparation_pb2.Preparation().SerializeToString())
        read = self.directory / "electromigration_readings.binpb"
        status = pool_readings.main(
            [
                *self.files.arguments("IdleSpec")[1:],
                f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                f"--simulation-manifest={manifest}",
                f"--readings=electromigration={read}",
            ]
        )
        self.assertEqual(status, 0)
        written = programs.run(
            PROGRAM,
            [
                "report",
                "--cells={cells}",
                "--circuit={circuit}",
                "--pdk=gf180mcuD",
                "--descriptor={descriptor}",
                "--block=//t:inverter",
                "--answers={answers}",
                "--readings={readings}",
                "--report={report}",
            ],
            {
                "cells": self.files.cells,
                "circuit": self.files.circuit,
                "descriptor": descriptor
                or pdk_lib.load("gf180mcuD").descriptor.SerializeToString(),
                "answers": Path(answers_files.path("gf180mcuD", "electromigration")),
                "readings": read,
            },
            ["report"],
        )["report"]
        report = self.directory / "electromigration_report.binpb"
        report.write_bytes(written)
        return verification_pb2.ElectromigrationReport.FromString(written)

    def _check(
        self, *extra: str
    ) -> tuple[int, str, verification_pb2.ElectromigrationReport]:
        """What the test returns and prints, of the report that the action
        wrote, and the report that it writes."""
        self._report()
        outputs = self.directory / "outputs"
        outputs.mkdir(exist_ok=True)
        status, printed = processes.run(
            processes.READING,
            [
                "electromigration",
                f"--report={self.directory / 'electromigration_report.binpb'}",
                "--block=//t:inverter",
                *extra,
            ],
            outputs,
        )
        report = text_format.Parse(
            (outputs / "electromigration_report.txtpb").read_text(),
            verification_pb2.ElectromigrationReport(),
        )
        return status, printed, report

    def test_the_report_says_what_the_spec_leaves_out(self) -> None:
        """The action measures what the spec declares, without the target's
        opt-out, which reaches the test alone: unchecked, with the spec's
        reasons for each."""
        report = self._report()
        self.assertEqual(
            report.unchecked,
            "its spec declares no DC state and no activity: CMOS logic: no "
            "current at rest but leakage; a fixture whose input nothing drives",
        )
        self.assertEqual(
            (report.no_operating_point, report.no_activity),
            (
                "CMOS logic: no current at rest but leakage",
                "a fixture whose input nothing drives",
            ),
        )

    def test_a_target_that_opts_out(self) -> None:
        """The test of a target whose spec declares no DC state and no
        activity passes where the target opts out, its report unchecked for
        the target's reason, and fails where it doesn't, or where it lists
        a shortfall that the check doesn't measure."""
        unchecked_path = self.directory / "em_unchecked.binpb"
        unchecked_path.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration", unchecked_why="logic"
            ).SerializeToString()
        )
        status, printed, report = self._check(
            f"--listed=electromigration|{unchecked_path}"
        )
        self.assertEqual((status, report.unchecked), (0, "logic"))
        self.assertIn(": unchecked: logic\n", printed)
        status, printed, _ = self._check()
        self.assertEqual(status, 1)
        self.assertIn(
            "The electromigration check fails:\n  //t:inverter has a spec", printed
        )
        both_path = self.directory / "em_both.binpb"
        both_path.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration",
                unchecked_why="logic",
                items=[
                    exceptions_pb2.ExtractedItem(name="vdd: m1", at_most=2, why="why")
                ],
            ).SerializeToString()
        )
        status, printed, _ = self._check(f"--listed=electromigration|{both_path}")
        self.assertEqual(status, 1)
        self.assertIn(
            "known_violations lists vdd: m1, which the check doesn't", printed
        )

    def test_a_descriptor_without_rules(self) -> None:
        """A descriptor whose layout rules the program can't read fails it,
        with tech.py's TechError in the rules' words, as main.py's `Tech`
        raised it."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_lib.load("gf180mcuD").descriptor)
        descriptor.ClearField("layout")
        with self.assertRaisesRegex(
            TechError, "^gf180mcuD's descriptor has no layout rules$"
        ):
            self._report(descriptor.SerializeToString())

    def test_an_empty_report_fails(self) -> None:
        """A report that names no cell, which no action writes whole, is
        refused rather than read as a pass."""
        empty = self.directory / "empty.binpb"
        empty.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "is no ElectromigrationReport"):
            processes.run(
                processes.READING,
                ["electromigration", f"--report={empty}", "--block=//t:inverter"],
                self.directory,
            )

    def test_the_pools_plan(self) -> None:
        """The planner plans each DC state's first stage at every condition
        of the use, every MOSFET corner with every passive corner at each
        supply, its requests once each: the inverter's circuit, without the
        PDK's resistors and capacitors, simulates alike at every passive
        corner. It plans nothing for a spec that declares neither, and
        fails where its last stage leaves a state unfinished."""
        plan = self.directory / "plan.binpb"
        requests = self.directory / "requests"

        def planned(spec: str, *extra: str) -> preparation_pb2.Preparation:
            for path in requests.glob("*"):
                path.unlink()
            arguments = [
                *self.files.arguments(spec),
                f"--simulation-plan-out={plan}",
                f"--simulation-requests-out={requests}",
                *extra,
            ]
            self.assertEqual(planner.main(arguments), 0)
            return preparation_pb2.Preparation.FromString(plan.read_bytes())

        found = planned("BiasedSpec")
        self.assertEqual(len(found.invocations), 75)
        self.assertFalse(any(i.complete for i in found.invocations))
        self.assertEqual(len(list(requests.iterdir())), 15)
        self.assertEqual(list(planned("IdleSpec").invocations), [])
        self.assertEqual(list(requests.iterdir()), [])
        with self.assertRaisesRegex(ValueError, "exceeded their allocated stages"):
            planned("BiasedSpec", "--simulation-final")


# sky130A's column at 125 °C, Ledare's estimate, which the pool's planning
# reads, and its m1's figure there, 0.374 of the 90 °C one, 2.8 mA per um.
_COLUMN = "estimated_electromigration_at_125c"
_M1_AT_90 = 2.8


def _runfile(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(f"_main/ledare/pdk/{path}")
    assert found is not None
    return found


class PlannedLimitsTest(unittest.TestCase):
    """sky130A's limits as the planning and the report take them, from the
    answers files that the answers action writes of the block's arguments,
    the planner's of the column alone and the report's with licon's too:
    Ledare's column at 125 °C, the block's own derating in its place, or
    none, where the block declines it."""

    def _answers(self, taken: list[str], checked: bool, out: Path) -> Path:
        licon = "estimated_licon_electromigration"
        answers.main(
            [
                f"--descriptor={_runfile('sky130A.binpb')}",
                f"--planned={_runfile(f'sky130A_{_COLUMN}_read.binpb')}",
                *(
                    [f"--estimate={_runfile(f'sky130A_{licon}_read.binpb')}"]
                    if checked
                    else []
                ),
                *taken,
                f"--out={out}",
            ]
        )
        return out

    def test_the_column_as_the_arguments_give_it(self) -> None:
        pdk = pdk_lib.load("sky130A")
        directory = Path(tempfile.mkdtemp())
        for overridden, share in (
            ([], 0.374),
            ([f"--estimate-override={_COLUMN}|0.5"], 0.5),
        ):
            for checked in (False, True):
                with self.subTest(overridden=overridden, checked=checked):
                    out = self._answers(overridden, checked, directory / "a.binpb")
                    tech = Tech(limited(pdk, descriptor_answers.read(out)).pdk)
                    self.assertAlmostEqual(_limit(tech, "m1", 125), share * _M1_AT_90)
        out = self._answers(
            [f"--declined-estimate={_COLUMN}"], False, directory / "d.binpb"
        )
        tech = Tech(limited(pdk, descriptor_answers.read(out)).pdk)
        with self.assertRaisesRegex(TechError, "no source covers sky130A at 125 °C"):
            tech.limit_column(125)


if __name__ == "__main__":
    unittest.main()
