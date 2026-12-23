# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of a spec of data's tests' calls made and answered in process
(data_run.py), on the signoff tests' loaded inverter
(ledare/signoff/testing.py) and its bench and spec as data
(ledare/tests/data_spec_test): its types made of their modules and refused
where a module or a description doesn't give them; its tests named, and an
unknown test refused; and a test's calls answered one by one, as it
measures them or with their parameters changed, a search's through its
advances, each session held to what ngspice read back of each finger's
stress, of the inverter's netlist as an extraction gives it. The current
DAC's tests run its bench's instances so
(blocks/current_dac/current_dac_bench_test.py)."""

from __future__ import annotations

import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any, cast
from unittest.mock import patch

from python.runfiles import runfiles

from ledare import units
from ledare.circuit import extraction_pb2, extraction_testing
from ledare.pdk import mismatch_estimates, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block
from ledare.signoff import testing
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim import kernel, readback, session_pb2
from ledare.spec import data_run, data_spec, data_spec_pb2
from ledare.spec.dut import program
from ledare.spec.measurements import description_pb2, protocol_pb2
from ledare.spec.measurements.framework import sessions
from ledare.spec.measurements.library.operating_point import OperatingPoint
from ledare.spec.measurements.library.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    Results,
    Step,
)
from ledare.spec.measurements.protocol import ProtocolError, pack, unpack
from ledare.spec.measurements.roles_pb2 import Net, Probe

_OPERATING_POINT = "ledare.spec.measurements.library.operating_point"

# The loaded inverter's supply current at half its supply, through its load,
# in A, as the spec's test measures it and the runner's report recorded it
# of the same session, in process, before data_run.py's `run` went with the
# in-process sweep (proposals/done/bazel_sweeps.md, step 3): what a call
# answered alone gives, as its test measures it.
_SUPPLY = 0.0002568107331384836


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
    """A search whose advance fails at stage 1."""

    def advance(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> Step | Done:
        raise ValueError("the search found nothing")


class _StuckLater(_Searching):
    """A search whose advance fails on stage 2 after advancing once."""

    def advance(
        self,
        parameters: OperatingPointParameters,
        fixture: Fixture,
        results: Results,
    ) -> Step | Done:
        state = cast(OperatingPointParameters, results.state)
        if state.voltages:
            raise ValueError("stage 2 failed to bracket")
        return super().advance(parameters, fixture, results)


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


def _extraction(
    schematic: Block, pdk: pdk_lib.Pdk
) -> tuple[extraction_pb2.Extraction, lvs_report_pb2.LvsReport]:
    """The loaded inverter's extraction and passing LVS report: its NMOS a
    finger with its sa and sb, which Ledare's estimate of a finger's stress
    shifts on gf180mcuD, so that a session of it reads back what ngspice
    simulated of the finger; and its load an ideal resistor of 10 kohm."""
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
    return extraction_testing.extraction(spice, pdk), lvs


class DataRunTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        p = units.um(2)
        schematic = testing.loaded(p, self.pdk)
        self.schematic = schematic
        self.block = program.block_under_test(
            label="//ledare/signoff:loaded",
            parameters=p,
            requirements=Use(lifetime=lifetime(90, (1.0,))),
            pdk=self.pdk,
            schematic=schematic,
            area=False,
            coupling=False,
            cases=False,
            mismatch_estimates=[e.name for e in mismatch_estimates.load(self.pdk)],
            stress_estimates=[e.name for e in stress_estimates.load(self.pdk)],
        )

    def test_its_tests_are_named_and_an_unknown_one_refused(self) -> None:
        found = _found()
        self.assertEqual(data_run.test_names(found), ["test_supply"])
        self.assertEqual(
            list(data_run.calls(found, self.block, ["test_supply"])),
            ["operating_point"],
        )
        with self.assertRaisesRegex(
            ValueError,
            r"loaded\.spec has no test test_none: its tests are test_supply$",
        ):
            data_run.calls(found, self.block, ["test_none"])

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
        self.assertAlmostEqual(
            value_in(found_current.currents["VDD"], "A") / _SUPPLY, 1, places=6
        )
        # Its parameters changed, it reads what they say; and what a plan
        # refuses, its error.
        changed_requests = protocol_pb2.Requests()
        changed_requests.CopyFrom(planned.requests)
        parameters = unpack(request.parameters, OperatingPointParameters)
        parameters.voltages.append(Net(name="y"))
        changed_requests.requests[0].parameters.CopyFrom(pack(parameters))
        changed = data_run.PlannedCalls(
            requests=changed_requests,
            compile_inputs=planned.compile_inputs,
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
        plan_error = refused[request.id].error
        self.assertTrue(
            plan_error.startswith(
                "test supply, measure supply [supply/0/supply/0] (tt, 27 °C, supply 1x), "
                "plan (stage 1): "
            ),
            plan_error,
        )
        self.assertNotIn("plan (stage 1): Traceback", plan_error)
        self.assertIn("none", plan_error.splitlines()[0])
        self.assertIn("\n  Traceback (most recent call last):", plan_error)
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
        self.assertEqual(
            stuck.error.splitlines()[0],
            "test supply, measure supply [supply/0/supply/0] (tt, 27 °C, supply 1x), "
            "advance from stage 1: ValueError: the search found nothing",
        )
        self.assertIn("\n  Traceback (most recent call last):", stuck.error)
        # An advance that fails on a later stage reports that stage, and
        # swept/non-nominal condition values appear in the headline.
        swept_inputs = protocol_pb2.CompileInputs()
        swept_inputs.CopyFrom(planned.compile_inputs)
        swept_condition = swept_inputs.calls[0].condition
        swept_condition.corner = "fs"
        swept_condition.temperature.value = 125.0
        swept_condition.supply_scale.value = 0.9
        swept_axis = swept_condition.swept.add(name="common_mode")
        swept_axis.quantity.value = 0.8
        swept_axis.quantity.unit = "1"
        swept_planned = data_run.PlannedCalls(
            requests=planned.requests, compile_inputs=swept_inputs
        )
        stuck_later = data_run.answered_alone(_StuckLater, swept_planned, self.pdk)[
            request.id
        ]
        self.assertEqual(
            stuck_later.error.splitlines()[0],
            "test supply, measure supply [supply/0/supply/0] "
            "(fs, 125 °C, supply 0.9x, common_mode=0.8), "
            "advance from stage 2: ValueError: stage 2 failed to bracket",
        )
        self.assertIn("\n  Traceback (most recent call last):", stuck_later.error)

    def test_a_test_s_call_is_picked_at_its_condition_and_measured(self) -> None:
        found = _found()
        planned = data_run.call(found, self.block, "test_supply", self.pdk)
        (request,) = planned.requests.requests
        self.assertEqual(list(planned.compile_inputs.fixtures), [request.fixture])
        result = data_run.measured(
            OperatingPoint, planned, self.pdk, OperatingPointResult
        )
        self.assertAlmostEqual(
            value_in(result.currents["VDD"], "A") / _SUPPLY, 1, places=6
        )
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
        with self.assertRaises(ValueError) as raised:
            data_run.measured(
                OperatingPoint,
                data_run.with_parameters(planned, parameters),
                self.pdk,
                OperatingPointResult,
            )
        message = str(raised.exception)
        self.assertTrue(
            message.startswith(
                "test supply, measure supply [supply/0/supply/0] (tt, 27 °C, supply 1x), "
                "plan (stage 1): "
            ),
            message,
        )
        self.assertIn("none", message.splitlines()[0])
        self.assertIn("\n  Traceback (most recent call last):", message)
        with self.assertRaises(ValueError) as raised_adv:
            data_run.measured(_Stuck, planned, self.pdk, OperatingPointResult)
        adv_message = str(raised_adv.exception)
        self.assertEqual(
            adv_message.splitlines()[0],
            "test supply, measure supply [supply/0/supply/0] (tt, 27 °C, supply 1x), "
            "advance from stage 1: ValueError: the search found nothing",
        )
        self.assertIn("\n  Traceback (most recent call last):", adv_message)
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
        parameters.probes.append(Probe(name="DUT/mid"))
        rebound = data_run.with_parameters(planned, parameters)
        view = rebound.requests.views[request.fixture]
        self.assertEqual(
            [(p.path, list(p.inside), p.net) for p in view.probes],
            [("DUT/mid", ["DUT"], "mid")],
        )

        # Clearing the probe drops it from the rebuilt view.
        del parameters.probes[:]
        cleared = data_run.with_parameters(rebound, parameters)
        self.assertEqual(list(cleared.requests.views[request.fixture].probes), [])

        # Rebinding an invalid probe is refused immediately by the resolver.
        parameters.probes.append(Probe(name="DUT/missing"))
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
        (ledare/spec/runner/stages.rs, `read_backs`)."""
        extraction, lvs = _extraction(self.schematic, self.pdk)
        block = program.block_under_test(
            label="//ledare/signoff:loaded",
            parameters=units.um(2),
            requirements=Use(lifetime=lifetime(90, (1.0,))),
            pdk=self.pdk,
            schematic=self.schematic,
            extraction=extraction,
            lvs=lvs,
            area=False,
            coupling=False,
            cases=False,
            stress_estimates=[e.name for e in stress_estimates.load(self.pdk)],
        )
        # Of an extracted block, its source schematic, which `schematic()`
        # reads, as of the schematic itself.
        self.assertEqual(block.schematic, self.schematic.package)
        self.assertEqual(self.block.schematic, self.schematic.package)
        (planned,) = data_run.calls(_found(), block, ["test_supply"]).values()
        (request,) = planned.requests.requests
        answered = data_run.answered_alone(OperatingPoint, planned, self.pdk)
        self.assertEqual(answered[request.id].WhichOneof("outcome"), "result")
        simulated = sessions.simulated

        def reading_back(unread: str | None) -> Any:
            """`sessions.simulated`, of sessions solved by the solve program,
            whose read-back's record its solve program couldn't read,
            `unread`, or of which there is none, its analyses' plots as it
            wrote them."""

            def solve(
                request: bytes,
                plots: Sequence[str],
                model_root: Path,
                ngspice: str,
                environment: Mapping[str, str],
                *,
                timeout: int | None,
                directory: Path,
                program: str | None = None,
            ) -> session_pb2.SessionResult:
                result = kernel.solve(
                    request,
                    plots,
                    model_root,
                    ngspice,
                    environment,
                    timeout=timeout,
                    directory=directory,
                    program=program,
                )
                self.assertTrue(result.records)
                if unread is None:
                    del result.records[:]
                for record in result.records:
                    record.unread = unread or ""
                (directory / kernel.SESSION).write_bytes(
                    result.SerializeToString(deterministic=True)
                )
                return result

            def simulating(*args: Any, **kwargs: Any) -> Any:
                return simulated(*args, **kwargs, solve=solve)

            return simulating

        for unread in ("stress_0.show: garbage", None):
            with self.subTest(unread=unread):
                with patch.object(sessions, "simulated", reading_back(unread)):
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

    def test_layout_reads_walks_through_derived_values(self) -> None:
        base = _found()
        area_spec = data_spec_pb2.DataSpec()
        area_spec.CopyFrom(base)
        area_spec.spec = """spec(
    no_dc_state = "none",
    no_activity = "none",
    no_steering = "none",
    tests = {
        "via_area": test(
            derived = [a := layout().area, b := a * 1.1],
            expect = [at_most(b, q("100 um^2"), label = "area")],
        ),
        "via_width": test(
            derived = [w := layout().width],
            expect = [at_most(q("1 um"), w, label = "width")],
        ),
        "via_coupling": test(
            derived = [c := sum(abs(layout().coupling["y"])), c2 := c * 2],
            expect = [at_most(c2, q("10 fF"), label = "c")],
        ),
    },
)
"""
        self.assertEqual(
            data_run.layout_reads(area_spec, ["test_via_area"]),
            data_run.LayoutReads(
                area=True, gradients=False, samples=False, coupling=False
            ),
        )
        self.assertEqual(
            data_run.layout_reads(area_spec, ["test_via_width"]),
            data_run.LayoutReads(
                area=True, gradients=False, samples=False, coupling=False
            ),
        )
        self.assertEqual(
            data_run.layout_reads(area_spec, ["test_via_coupling"]),
            data_run.LayoutReads(
                area=False, gradients=False, samples=False, coupling=True
            ),
        )


if __name__ == "__main__":
    unittest.main()
