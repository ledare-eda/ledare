"""Tests of a spec of data's tests run in process (data_run.py), on the
signoff tests' loaded inverter (ledare/signoff/testing.py) and its bench and
spec as data (ledare/tests/data_spec_test): its types made of their modules
and refused where a module or a description doesn't give them; its report,
of every test or of those that a sweep names, recorded as a check's; and
an unknown test refused. The OTA's sweep is held to the Python spec's,
variant by variant (blocks/ota/ota_sweep_data_test.py)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import cast

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import units
from ledare.pdk import mismatch_estimates, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Generator
from ledare.signoff import testing
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.spec import _runner, data_run, data_spec, data_spec_pb2, spec_report_pb2
from ledare.spec.conditions import Condition
from ledare.spec.dut import dut, dut_pb2
from ledare.spec.measurements import description_pb2, program, protocol_pb2
from ledare.spec.measurements.measurement_type import Fixture, Simulation
from ledare.spec.measurements.operating_point import OperatingPoint
from ledare.spec.measurements.operating_point_pb2 import OperatingPointParameters

_OPERATING_POINT = "ledare.spec.measurements.operating_point"

# The loaded inverter's generator, as a check's `dut` program reads one, of
# any message.
_LOADED = cast(Generator[Message], testing.loaded)


class _Noting(OperatingPoint):
    """An operating point that notes, in its instance, that it planned,
    which a type mustn't: it refuses a second call's plan."""

    def plan(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        if getattr(self, "planned", False):
            raise RuntimeError("it planned before")
        self.planned = True
        return super().plan(parameters, fixture, condition)


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(f"_main/{path}") if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _found(module: str = _OPERATING_POINT) -> data_spec_pb2.DataSpec:
    """The loaded inverter's spec of data, its type of `module`."""
    fixture = "ledare/tests/data_spec_test"
    return data_spec.bundled(
        data_spec.Files(
            bench=_runfile(f"{fixture}/loaded.bench"),
            spec=_runfile(f"{fixture}/loaded.spec"),
            descriptors=_runfile(f"{fixture}/loaded_descriptors.binpb"),
            types={
                "operating_point": _runfile(
                    "ledare/spec/measurements/operating_point_description.binpb"
                )
            },
            parameters_type="ledare.Length",
            requirements_type="ledare.electromigration.testing.Use",
            modules={"operating_point": module} if module else {},
        )
    )


class DataRunTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        p = units.um(2)
        schematic = testing.loaded(p, self.pdk)
        self.block = dut.block_under_test(
            label="//ledare/signoff:loaded",
            reference="ledare.signoff.testing:loaded",
            generator=_LOADED,
            parameters=p,
            requirements=Use(lifetime=lifetime(90, (1.0,))),
            pdk=self.pdk,
            schematic=schematic,
            dut=schematic,
            lvs=None,
            places=None,
            area=None,
            estimated=mismatch_estimates.load(self.pdk),
            stressed=stress_estimates.load(self.pdk),
            declined=(),
            overrides={},
            process=None,
            cases=False,
        )

    def _run(
        self, tests: list[str], block: dut_pb2.BlockUnderTest | None = None
    ) -> spec_report_pb2.SpecReport:
        found = _found()
        with tempfile.TemporaryDirectory() as directory:
            return data_run.run(
                found,
                data_run.measurement_types(found),
                block or self.block,
                self.pdk,
                tests,
                Path(directory),
            )

    def test_its_report_records_each_test_as_a_check_s(self) -> None:
        report = self._run([])
        self.assertEqual(
            (report.block, report.pdk, report.netlist),
            (
                "//ledare/signoff:loaded",
                "gf180mcuD",
                spec_report_pb2.SpecReport.SCHEMATIC,
            ),
        )
        (found,) = report.measurements
        self.assertEqual(
            (found.test, found.label, found.unit), ("test_supply", "supply", "A")
        )
        self.assertTrue(found.passed)
        # The inverter's current at half the supply, through its load.
        self.assertGreater(found.value, 0)
        self.assertLess(found.value, 1e-3)
        self.assertEqual(len(report.expectations), 1)
        # Of the test that a sweep names, the same; and an unknown one
        # refused, saying which there are.
        self.assertEqual(self._run(["test_supply"]), report)
        with self.assertRaisesRegex(
            ValueError,
            r"loaded\.spec has no test test_none: its tests are test_supply$",
        ):
            self._run(["test_none"])
        self.assertEqual(data_run.test_names(_found()), ["test_supply"])

    def test_each_file_of_calls_has_a_fresh_instance(self) -> None:
        found = _found()
        runner = _runner.Runner(
            found.bench_path,
            found.bench,
            found.spec_path,
            found.spec,
            found.descriptors,
            [(kind.name, kind.description) for kind in found.types],
            found.parameters_type,
            found.requirements_type,
            self.block.SerializeToString(deterministic=True),
            [],
        )
        calls = runner.plan()

        def errors(answered: list[bytes]) -> list[str]:
            return [
                response.error
                for given in answered
                for response in protocol_pb2.Responses.FromString(given).responses
                if response.HasField("error")
            ]

        # Of a fresh instance each, what one call notes no later call sees,
        # as a program's instance answers one file of calls.
        types: dict[str, data_run.Made] = {"operating_point": _Noting}
        self.assertEqual(errors(data_run.answered(types, calls)), [])
        self.assertEqual(errors(data_run.answered(types, calls)), [])
        # Where one instance answered both, the second would see it.
        shared = _Noting()
        requests = protocol_pb2.Requests.FromString(calls["operating_point"])
        program.respond(shared, requests)
        (second,) = program.respond(shared, requests).responses
        self.assertIn("it planned before", second.error)

    def test_a_type_is_made_of_its_module_or_refused(self) -> None:
        (made,) = data_run.measurement_types(_found()).values()
        self.assertIs(made, OperatingPoint)
        with self.assertRaisesRegex(
            ValueError, r"names no module of its type operating_point"
        ):
            data_run.measurement_types(_found(module=""))
        with self.assertRaisesRegex(
            ValueError,
            r"ledare\.spec\.measurements\.program has no class OperatingPoint",
        ):
            data_run.measurement_types(
                _found(module="ledare.spec.measurements.program")
            )
        # A stale description, of other stages than the class's own.
        stale = _found()
        described = description_pb2.Description.FromString(stale.types[0].description)
        described.max_stages += 1
        stale.types[0].description = described.SerializeToString(deterministic=True)
        with self.assertRaisesRegex(
            ValueError,
            r"OperatingPoint isn't the type operating_point that .*loaded\.spec's "
            "spec of data describes",
        ):
            data_run.measurement_types(stale)


if __name__ == "__main__":
    unittest.main()
