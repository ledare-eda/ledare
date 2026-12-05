# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what the fixtures' files refuse (fixture_files.py): a circuit's
report of a case that gives bins of its own, which the program's report of
the circuit alone wouldn't hold (commit 958e7da20), and a file that names no
case or no part; and a pool check's fixture's files, the report that its
check's program writes of them, and a fixture whose readings defer their
pool's part refused where the check reads it."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.pdk import model_bins_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import fixture_files
from ledare.signoff.fixture_files import Fixture, PoolFixture, Program
from ledare.signoff.readings import condition_part
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ledare.spec.conditions import Condition
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.resistor_currents import resistor_currents_program

# The resistor current check's program, which reads its `ResistorCurrents`
# configuration via `--config`.
_PROGRAMS = {
    "resistor_currents": Program(
        resistor_currents_program.PROGRAM,
        signoff=False,
        configs=lambda fixture: (config_files.resistor_currents(fixture.pdk.name),),
        report=resistor_currents_program.REPORT,
    )
}


def _binned(name: str) -> Fixture:
    """A circuit alone, of no module, by bins of its own, none."""
    return Fixture(
        None,
        circuit_pb2.Package(),
        pdk_testing.load(name),
        bins=model_bins_pb2.ModelBins(),
    )


def _resistor(deferred: bool) -> fixture_files.Case:
    """A block of one high-resistance poly resistor, R1, 350 nm wide, its
    spec declaring a DC state, held, at one condition, at which 0.1 mA runs
    through it, or, where `deferred`, its readings without the pool's
    part."""

    def case(name: str) -> PoolFixture:
        pdk = pdk_testing.load(name)
        package = circuit_pb2.Package(top="top")
        package.modules.add(name="top").netlist.devices.add(
            name="R1",
            pdk_resistor=circuit_pb2.PdkResistor(
                a="a", b="b", device_class="poly_high", width_nm=350, multiplier=1
            ),
        )
        condition = condition_part(Condition(pdk=pdk, temperature_c=27))
        readings = PoolReadings(spec=True, dut=package)
        readings.declared.states.add(name="held")
        readings.declared.no_activity = "held"
        readings.use.temperature_c = 27
        readings.use.conditions.append(condition)
        if not deferred:
            readings.read = True
            readings.currents.add(
                state="held", condition=condition.described
            ).held.devices.add(name="R1", terminals=("a", "b"), values=(1e-4, -1e-4))
        return PoolFixture(package, pdk, readings, deferred=deferred)

    return case


class RefusedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def test_a_circuit_s_report_of_bins_of_its_own(self) -> None:
        written = self.directory / "binned_gf180mcuD.circuit_report.binpb"
        with self.assertRaisesRegex(ValueError, "models' bins"):
            fixture_files.write([str(written)], {"binned": _binned})
        self.assertFalse(written.exists())
        circuit = self.directory / "binned_gf180mcuD.circuit.binpb"
        fixture_files.write([str(circuit)], {"binned": _binned})
        self.assertEqual(circuit.read_bytes(), b"")

    def test_a_file_of_no_case_or_no_part(self) -> None:
        for name, words in (
            ("other_gf180mcuD.circuit.binpb", "names no case"),
            ("binned_gf180mcuD.drawing.binpb", "no fixture's file is a drawing"),
            ("binned_gf180mcuD.txtpb", "isn't <stem>.<part>.binpb"),
        ):
            with self.subTest(name):
                with self.assertRaisesRegex(ValueError, words):
                    fixture_files.write(
                        [str(self.directory / name)], {"binned": _binned}
                    )


class PoolTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.cases = {"held": _resistor(False), "deferred": _resistor(True)}

    def _written(self, name: str) -> bytes:
        path = self.directory / name
        fixture_files.write([str(path)], self.cases, _PROGRAMS)
        return path.read_bytes()

    def test_a_pool_fixture_s_files(self) -> None:
        """Its circuit, its descriptor, its readings and the PDK's own
        sign-off file, as their messages serialize them."""
        fixture = _resistor(False)("sky130A")
        assert isinstance(fixture, PoolFixture)
        for part, expected in (
            ("circuit", fixture.circuit.SerializeToString()),
            ("descriptor", fixture.pdk.descriptor.SerializeToString()),
            ("readings", fixture.readings.SerializeToString(deterministic=True)),
            ("signoff_file", signoff_lib.file_of(fixture.pdk).SerializeToString()),
        ):
            with self.subTest(part):
                self.assertEqual(self._written(f"held_sky130A.{part}.binpb"), expected)

    def test_the_check_s_report(self) -> None:
        """The report that the check's program writes of it, as its action
        writes it: R1's 0.1 mA in 0.35 um."""
        report = resistor_currents_report_pb2.ResistorCurrentsReport.FromString(
            self._written("held_sky130A.resistor_currents_report.binpb")
        )
        self.assertEqual(report.error, "")
        self.assertEqual([f.item for f in report.resistors], ["R1"])
        self.assertAlmostEqual(report.resistors[0].ma_per_um, 0.1 / 0.35)

    def test_a_deferred_pool_that_the_check_reads(self) -> None:
        """A fixture's readings that defer their pool's part, which its
        check reads: refused, as the program asks for it."""
        with self.assertRaisesRegex(ValueError, "reads the pool"):
            self._written("deferred_sky130A.resistor_currents_report.binpb")

    def test_a_deferred_read_that_no_probe_tells(self) -> None:
        """Where every probe of a deferred read fails otherwise, as of a
        file it couldn't write, no part is named as read (the re-check of
        Commit fcb4c4edb), where every part was."""
        real = fixture_files.programs.run
        calls: list[int] = []

        def run(*args: object, **kwargs: object) -> object:
            calls.append(len(calls))
            if len(calls) == 1:
                return real(*args, **kwargs)  # ty: ignore[invalid-argument-type]
            raise OSError("no room left for the probe's files")

        with (
            mock.patch.object(fixture_files.programs, "run", run),
            self.assertRaisesRegex(
                ValueError, "reads a part, which the probes"
            ) as raised,
        ):
            self._written("deferred_sky130A.resistor_currents_report.binpb")
        self.assertNotIn("pool part", str(raised.exception))
        self.assertGreater(len(calls), 1)

    def test_a_report_of_no_program(self) -> None:
        with self.assertRaisesRegex(ValueError, "resistor_currents_report"):
            self._written("held_sky130A.voltages_report.binpb")

    def test_a_hazard_s_reports_are_of_its_program_s_type(self) -> None:
        """The type that a hazard's reports are read as (`--message`,
        check_fixtures.bzl's `messages`, which the golden test reads them
        by) is its program's own (`Program.report`): another is refused
        before a file is written, so that two hazards' types swapped fail
        the build, where a golden of reports that hold their types' shared
        fields alone, the cell and the PDK, would be written again by them
        and pass (commit 8cb21ac42); and a type given for no program."""
        path = self.directory / "held_sky130A.resistor_currents_report.binpb"
        for messages, words in (
            (
                {"resistor_currents": "ledare.HighVoltageWellsReport"},
                "resistor_currents's reports are ledare.ResistorCurrentsReport, its "
                "program's, not ledare.HighVoltageWellsReport",
            ),
            ({"voltages": "ledare.VoltagesReport"}, "no program of voltages"),
        ):
            with self.subTest(messages):
                with self.assertRaisesRegex(ValueError, words):
                    fixture_files.write([str(path)], self.cases, _PROGRAMS, messages)
                self.assertFalse(path.exists())
        fixture_files.write(
            [str(path)],
            self.cases,
            _PROGRAMS,
            {"resistor_currents": "ledare.ResistorCurrentsReport"},
        )
        self.assertTrue(path.exists())
        # The command line's, as the genrule gives them.
        self.assertEqual(
            fixture_files.arguments(
                ["--message=resistor_currents=ledare.ResistorCurrentsReport", "a.binpb"]
            ),
            (["a.binpb"], {"resistor_currents": "ledare.ResistorCurrentsReport"}),
        )


if __name__ == "__main__":
    unittest.main()
