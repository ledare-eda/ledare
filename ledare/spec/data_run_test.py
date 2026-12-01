# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of a spec of data's tests run in process (data_run.py), on the
signoff tests' loaded inverter (ledare/signoff/testing.py) and its bench and
spec as data (ledare/tests/data_spec_test): its types made of their modules
and refused where a module or a description doesn't give them; its report,
of every test or of those that a sweep names, recorded as a check's; an
unknown test refused; and a test's calls answered one by one, as it
measures them or with their parameters changed, a search's through its
advances, each session held to what ngspice read back of each finger's
stress, of the inverter's netlist as an extraction gives it. The OTA's
sweep runs its specs of data so (framework_tests/private/block_studies/ota/ota_sweep_data_test.py), and
the current DAC's tests run its bench's instances so
(framework_tests/private/block_studies/current_dac/current_dac_bench_test.py)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import Any, cast
from unittest.mock import patch

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import units
from ledare.layout import extracted
from ledare.pdk import mismatch_estimates, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Generator
from ledare.signoff import testing
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim import readback, session_cache, session_pb2
from ledare.spec import _runner, data_run, data_spec, data_spec_pb2, spec_report_pb2
from ledare.spec.dut import dut, dut_pb2
from ledare.spec.measurements import description_pb2, program, protocol_pb2
from ledare.spec.measurements.library.operating_point import OperatingPoint
from ledare.spec.measurements.library.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    Results,
    Simulation,
    Step,
)
from ledare.spec.measurements.protocol import ProtocolError, pack, unpack
from ledare.spec.measurements.roles_pb2 import Net, Probe

_OPERATING_POINT = "ledare.spec.measurements.library.operating_point"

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
    ) -> Simulation:
        if getattr(self, "planned", False):
            raise RuntimeError("it planned before")
        self.planned = True
        return super().plan(parameters, fixture)


class _Searching:
    """An operating point found in two stages, a search's: its plan's of
    its parameters, then its advance's of them and y's voltage, each its
    state, and its result the last stage's, of y's voltage."""

    parameters = OperatingPointParameters
    result = OperatingPointResult
    max_stages = 3

    def plan(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
    ) -> Step:
        return Step(
            simulations=(OperatingPoint().plan(parameters, fixture),),
            state=parameters,
        )

    def advance(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> Step | Done:
        state = cast(OperatingPointParameters, results.state)
        if state.voltages:
            return Done(state=state)
        widened = OperatingPointParameters()
        widened.CopyFrom(state)
        widened.voltages.append(Net(name="y"))
        return Step(
            simulations=(OperatingPoint().plan(widened, fixture),),
            state=widened,
        )

    def extract(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> OperatingPointResult:
        state = cast(OperatingPointParameters, results.state)
        return OperatingPoint().extract(state, fixture, results)


class _Stuck(_Searching):
    """A search whose advance fails."""

    def advance(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> Step | Done:
        raise ValueError("the search found nothing")


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(own_path(f"{path}")) if files is not None else None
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
                    "ledare/spec/measurements/library/operating_point_description.binpb"
                )
            },
            parameters_type="ledare.Length",
            requirements_type="ledare.electromigration.testing.Use",
            modules={"operating_point": module} if module else {},
        )
    )


def _extracted(schematic: Block, pdk: pdk_lib.Pdk) -> Block:
    """The loaded inverter's netlist as an extraction gives it, as LVS
    passed it: its NMOS a finger with its sa and sb, which Ledare's
    estimate of a finger's stress shifts on gf180mcuD, so that a session of
    it reads back what ngspice simulated of the finger; and its load an
    ideal resistor of 10 kohm."""
    core = pdk.device_class("core").descriptor
    spice = (
        "* ledare: extracted from the GDS with sha256 5c1e\n"
        f".subckt {schematic.name} a y vdd vss\n"
        f"X0 y a vss vss {core.nmos.cell} w=2e-06 l=2.8e-07 sa=4.4e-07 sb=3e-06\n"
        "R1 vdd y 10000\n"
        ".ends\n"
    )
    lvs = lvs_report_pb2.LvsReport(
        cell=schematic.name,
        netlists_match=True,
        properties_match=True,
        result="Circuits match uniquely.",
        gds_sha256="5c1e",
    )
    return extracted.block(schematic, spice, lvs, pdk)


class DataRunTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        p = units.um(2)
        schematic = testing.loaded(p, self.pdk)
        self.schematic = schematic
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
            coupling=False,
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
        calls, compile_inputs = runner.plan()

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
        compiled = data_run.compiled(types, calls, compile_inputs)
        self.assertEqual(errors(compiled), [])
        for raw in compiled:
            for response in protocol_pb2.Responses.FromString(raw).responses:
                self.assertEqual(response.WhichOneof("outcome"), "planned")
                self.assertEqual(len(response.planned.plans), 0)
                self.assertGreater(len(response.planned.simulations), 0)
        # Where one instance answered both, the second would see it.
        shared = _Noting()
        requests = protocol_pb2.Requests.FromString(calls["operating_point"])
        program.respond(shared, requests)
        (second,) = program.respond(shared, requests).responses
        self.assertIn("it planned before", second.error)

    def test_a_call_is_answered_alone_as_its_test_measures_it(self) -> None:
        found = _found()
        given = data_run.calls(found, self.block, ["test_supply"])
        self.assertEqual(list(given), ["operating_point"])
        planned = given["operating_point"]
        (request,) = planned.requests.requests
        (compile_call,) = planned.compile_inputs.calls
        # At the test's condition, the nominal one, on the fixture that it
        # places the block in.
        condition = compile_call.condition
        self.assertEqual(
            (condition.corner, value_in(condition.temperature, "degC")), ("tt", 27)
        )
        self.assertIn(request.fixture, planned.compile_inputs.fixtures)
        answered = data_run.answered_alone(OperatingPoint, planned, self.pdk)
        found_current = unpack(answered[request.id].result, OperatingPointResult)
        (measured,) = self._run(["test_supply"]).measurements
        self.assertEqual(value_in(found_current.currents["VDD"], "A"), measured.value)
        # Its parameters changed, it reads what they say; and what a plan
        # refuses, its error.
        changed_requests = protocol_pb2.Requests()
        changed_requests.CopyFrom(planned.requests)
        parameters = unpack(request.parameters, OperatingPointParameters)
        parameters.voltages.append(Net(name="y"))
        changed_requests.requests[0].parameters.CopyFrom(pack(parameters))
        changed = data_run.PlannedCalls(
            requests=changed_requests, compile_inputs=planned.compile_inputs
        )
        voltages = unpack(
            data_run.answered_alone(OperatingPoint, changed, self.pdk)[
                request.id
            ].result,
            OperatingPointResult,
        ).voltages
        self.assertEqual(list(voltages), ["y"])
        parameters.voltages.append(Net(name="none"))
        changed_requests.requests[0].parameters.CopyFrom(pack(parameters))
        refused = data_run.answered_alone(OperatingPoint, changed, self.pdk)
        self.assertIn("none", refused[request.id].error)
        # A search, through its advances, extracted from its last stage's
        # results and its end's state, y's voltage, which its first stage
        # didn't save; and the error of an advance that fails.
        searched = unpack(
            data_run.answered_alone(_Searching, planned, self.pdk)[request.id].result,
            OperatingPointResult,
        )
        self.assertEqual(list(searched.voltages), ["y"])
        self.assertEqual(voltages["y"], searched.voltages["y"])
        stuck = data_run.answered_alone(_Stuck, planned, self.pdk)[request.id]
        self.assertIn("the search found nothing", stuck.error)

    def test_a_test_s_call_is_picked_at_its_condition_and_measured(self) -> None:
        found = _found()
        planned = data_run.call(found, self.block, "test_supply", self.pdk)
        (request,) = planned.requests.requests
        self.assertEqual(list(planned.compile_inputs.fixtures), [request.fixture])
        result = data_run.measured(
            OperatingPoint, planned, self.pdk, OperatingPointResult
        )
        (measured,) = self._run(["test_supply"]).measurements
        self.assertEqual(value_in(result.currents["VDD"], "A"), measured.value)
        # Its parameters changed, it measures what they say; and what its
        # type refuses, the error.
        parameters = data_run.parameters_of(planned, OperatingPointParameters)
        parameters.voltages.append(Net(name="y"))
        changed = data_run.with_parameters(planned, parameters)
        voltages = data_run.measured(
            OperatingPoint, changed, self.pdk, OperatingPointResult
        ).voltages
        self.assertEqual(list(voltages), ["y"])
        parameters.voltages.append(Net(name="none"))
        with self.assertRaisesRegex(ValueError, "none"):
            data_run.measured(
                OperatingPoint,
                data_run.with_parameters(planned, parameters),
                self.pdk,
                OperatingPointResult,
            )
        # A condition at which the test calls none.
        with self.assertRaisesRegex(ValueError, "test_supply calls 0 instances"):
            data_run.call(found, self.block, "test_supply", self.pdk, supply_scale=2.0)

    def test_with_parameters_rebuilds_fixture_view_for_rebound_probes(self) -> None:
        found = _found()
        planned = data_run.call(found, self.block, "test_supply", self.pdk)
        (request,) = planned.requests.requests
        # Add an internal net to the fixture's DUT module so we can rebind a
        # probe onto a call whose bench bound none.
        fixture = planned.compile_inputs.fixtures[request.fixture]
        top = next(
            m for m in fixture.testbench.modules if m.name == fixture.testbench.top
        )
        dut_mod_name = next(i.module for i in top.netlist.instances if i.name == "DUT")
        dut_mod = next(m for m in fixture.testbench.modules if m.name == dut_mod_name)
        dut_mod.netlist.nets.append("mid")

        parameters = data_run.parameters_of(planned, OperatingPointParameters)
        parameters.probes.append(Probe(name="DUT.mid"))
        rebound = data_run.with_parameters(planned, parameters)
        view = rebound.requests.views[request.fixture]
        self.assertEqual(
            [(p.path, list(p.inside), p.net) for p in view.probes],
            [("DUT.mid", ["DUT"], "mid")],
        )

        # Clearing the probe drops it from the rebuilt view.
        del parameters.probes[:]
        cleared = data_run.with_parameters(rebound, parameters)
        self.assertEqual(list(cleared.requests.views[request.fixture].probes), [])

        # Rebinding an invalid probe is refused immediately by the resolver.
        parameters.probes.append(Probe(name="DUT.missing"))
        with self.assertRaisesRegex(
            ProtocolError, "has no instance 'missing' or net 'missing'"
        ):
            data_run.with_parameters(planned, parameters)

    def test_a_call_answered_alone_is_held_to_what_ngspice_read_back(self) -> None:
        """Of the extracted inverter, whose finger takes Ledare's estimate
        of its stress, the session reads back what ngspice simulated of it,
        which holds; and where its analysis's output is ngspice's and what
        it read back of the finger isn't, or there is none, the call is
        refused before its type reads the session, as the pool refuses it
        (`preparation.check_read_back`)."""
        block = dut.block_under_test(
            label="//ledare/signoff:loaded",
            reference="ledare.signoff.testing:loaded",
            generator=_LOADED,
            parameters=units.um(2),
            requirements=Use(lifetime=lifetime(90, (1.0,))),
            pdk=self.pdk,
            schematic=self.schematic,
            dut=_extracted(self.schematic, self.pdk),
            lvs=lvs_report_pb2.LvsReport(
                cell=self.schematic.name,
                netlists_match=True,
                properties_match=True,
                result="Circuits match uniquely.",
                gds_sha256="5c1e",
            ),
            places=None,
            area=None,
            coupling=False,
            estimated=(),
            stressed=stress_estimates.load(self.pdk),
            declined=(),
            overrides={},
            process=None,
            cases=False,
        )
        # Of an extracted block, its source schematic, which `schematic()`
        # reads, as of the schematic itself.
        self.assertEqual(block.schematic, self.schematic.package)
        self.assertEqual(self.block.schematic, self.schematic.package)
        (planned,) = data_run.calls(_found(), block, ["test_supply"]).values()
        (request,) = planned.requests.requests
        answered = data_run.answered_alone(OperatingPoint, planned, self.pdk)
        self.assertEqual(answered[request.id].WhichOneof("outcome"), "result")
        execute = session_cache.execute

        def reading_back(read: bytes | None) -> Any:
            """`session_cache.execute`, its result's read-back `read`, or
            none, its analyses' outputs as ngspice wrote them."""

            def executed(*args: Any, **kwargs: Any) -> session_pb2.SessionResult:
                result = execute(*args, **kwargs)
                shown = [
                    wave for wave in result.waveforms if wave.name.startswith("stress_")
                ]
                self.assertEqual([wave.name for wave in shown], ["stress_0.show"])
                kept = [
                    wave
                    for wave in result.waveforms
                    if not wave.name.startswith("stress_")
                ]
                del result.waveforms[:]
                result.waveforms.extend(kept)
                if read is not None:
                    result.waveforms.add(name="stress_0.show", raw=read)
                return result

            return executed

        for read in (b"garbage\n", None):
            with self.subTest(read=read):
                with patch.object(session_cache, "execute", reading_back(read)):
                    with self.assertRaisesRegex(
                        readback.ReadbackError, rf"{request.id}: session "
                    ):
                        data_run.answered_alone(OperatingPoint, planned, self.pdk)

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
