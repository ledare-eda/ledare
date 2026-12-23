# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type's program answers each request on its own: what the call gives,
or why it fails, a search's stages in turn, and an extraction only of the
type's result."""

from __future__ import annotations

import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from typing import Any, cast

import numpy as np
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity import quantity_test_pb2
from ledare.quantity.quantity import Quantity
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim.compile import compile_pb2
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurement_pb2 import NamedValue
from ledare.spec.measurements import description_pb2, figure, program, protocol_pb2
from ledare.spec.measurements.framework import measured
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program as found_program
from ledare.spec.measurements.harness import run
from ledare.spec.measurements.library.amplifier_offset import AmplifierOffset
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.library.operating_point import OperatingPoint
from ledare.spec.measurements.library.operating_point_pb2 import (
    OperatingPointParameters,
)
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Done,
    Drive,
    Fixture,
    MeasurementType,
    Noise,
    Op,
    Results,
    Simulation,
    Step,
    Tran,
    drive,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    pack,
    state_of,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.measurements.testing import testing
from ledare.spec.preparation_pb2 import WorkflowState
from ledare.toolbox.ngspice import request_pb2

_PDK = pdk_testing.load("gf180mcuD")


def _testbench(vin: parts.IdealPart | None = None) -> Block:
    """A divider of the input, inp, through R1 to out and R2 to ground, VIN
    at 1 V or as `vin` drives it."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", vin or parts.vsource(1.0), p="inp", n="gnd")
    netlist.add("R1", parts.resistor(1e3), a="inp", b="out")
    netlist.add("R2", parts.resistor(1e3), a="out", b="gnd")
    return netlist.build("divider", [ground("gnd")])


def _condition() -> Condition:
    (condition,) = nominal.resolve(_PDK)
    return condition


def _offset(inp: str = "inp", held: str = "out") -> AmplifierOffsetParameters:
    return AmplifierOffsetParameters(inp=Net(name=inp), held=Net(name=held))


def _request(
    parameters: Message,
    call: str = "plan",
    stage: int = 1,
    *,
    request_id: str | None = None,
    **fields: Message,
) -> protocol_pb2.Request:
    request = protocol_pb2.Request(
        id=call if request_id is None else request_id,
        parameters=pack(parameters),
        fixture="divider",
    )
    match call:
        case "plan":
            request.plan.SetInParent()
        case "advance":
            request.advance.state.CopyFrom(fields["state"])
            request.advance.stage = stage
        case "extract":
            if "state" in fields:
                request.extract.state.CopyFrom(fields["state"])
            else:
                request.extract.SetInParent()
        case "show":
            request.show.result.CopyFrom(fields["result"])
    return request


def _answers(
    measurement_type: MeasurementType[Any, Any],
    *requests: protocol_pb2.Request,
    bench: Block | None = None,
    compile_plans: bool = False,
) -> list[protocol_pb2.Response]:
    """The responses to `requests`, together in one file, with the
    divider's fixture view. With `compile_plans`, compiles the responses by
    the PDK's compile program, of their `CompileInputs`."""
    fixture = fixture_proto(bench or _testbench())
    given = protocol_pb2.Requests(
        requests=requests,
        views={"divider": fixture_view(fixture, _PDK)},
    )
    responses = program.respond(measurement_type, given)
    if compile_plans:
        compile_inputs = protocol_pb2.CompileInputs(
            fixtures={"divider": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture=request.fixture,
                    condition=condition_proto(_condition()),
                )
                for request in requests
            ],
        )
        responses = compile_responses(compile_inputs, responses, pdk=_PDK)
    return list(responses.responses)


def _answer(
    measurement_type: MeasurementType[Any, Any],
    request: protocol_pb2.Request,
    *,
    bench: Block | None = None,
    compile_plans: bool = False,
) -> protocol_pb2.Response:
    """The response to `request`, alone in its requests."""
    (response,) = _answers(
        measurement_type, request, bench=bench, compile_plans=compile_plans
    )
    return response


def _compile_plan_proto(
    bench: Block,
    plan: compile_pb2.Simulation,
    call: str = "c",
) -> protocol_pb2.PlannedSimulation:
    """Compiles one literal `compile_pb2.Simulation` proto of `bench` at the
    nominal condition through the Rust deck compiler, without calling
    `simulation_proto`, as the call `call`'s, which its planned simulation
    names as its invocation."""
    compiled = compile_responses(
        protocol_pb2.CompileInputs(
            fixtures={"divider": fixture_proto(bench)},
            calls=[
                protocol_pb2.CompileCall(
                    id=call,
                    fixture="divider",
                    condition=condition_proto(_condition()),
                )
            ],
        ),
        protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id=call,
                    planned=protocol_pb2.Planned(plans=[plan]),
                )
            ]
        ),
        pdk=_PDK,
    )
    (resp,) = compiled.responses
    assert resp.WhichOneof("outcome") == "planned", resp
    (sim,) = resp.planned.simulations
    return sim


def _request_of(
    simulation: protocol_pb2.PlannedSimulation,
) -> request_pb2.SessionRequest:
    """The request of `simulation`'s session, compiled alone by `_PDK`'s
    compile program."""
    return measured.alone(simulation, _PDK).request


def _undriven(vin: parts.IdealPart) -> request_pb2.SessionRequest:
    """The request of an operating point of the divider built with VIN as
    `vin` drives it, as a bench would build it."""
    op_plan = compile_pb2.Simulation(
        analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
    )
    return _request_of(_compile_plan_proto(_testbench(vin), op_plan))


class _Gives:
    """A type of one stage whose extraction gives `given`."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def __init__(
        self,
        given: Message,
        plan: Simulation | tuple[Simulation, ...] | Step | None = None,
    ) -> None:
        self.given = given
        self.planned = plan or Simulation(analyses=(Op(),))

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Simulation | tuple[Simulation, ...] | Step:
        return self.planned

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        # What a type might give, its result or not, which the program checks.
        return cast(AmplifierOffsetResult, self.given)


class _Shows(_Gives):
    """A type of one stage that shows `shown` of what it extracted."""

    def __init__(self, given: Message, shown: object) -> None:
        super().__init__(given)
        self.shown = shown

    def show(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
        result: AmplifierOffsetResult,
    ) -> object:
        return self.shown


def _offset_figure(field: str = "offset", unit: str = "mV") -> figure.Figure:
    """A figure of an offset's one point, its field on its x axis."""
    return figure.figure(
        [
            figure.panel(
                figure.axis("offset", unit),
                figure.axis("samples", "1"),
                [figure.curve("count", [0.0, 1.0], [1.0, 2.0])],
                markers=[figure.marker(1.0, 2.0, "offset", field)],
            )
        ],
        "The offset is where the count is.",
        [figure.place(field, 0, "x")],
    )


def _input(count: float) -> parts.IdealPart:
    """VIN as stage `count` of `_Search` drives it: at `count` volts, then
    twice that, piecewise linear."""
    return parts.vsource(count, transient=[(0.0, count), (1e-9, 2 * count)])


class _Search:
    """A search of three stages, which counts them in its state, a
    NamedValue, drives VIN at each stage as `_input` does, and gives the
    count as its offset; at most `max_stages` stages."""

    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def __init__(
        self, plan: Simulation | Step | None = None, max_stages: int = 3
    ) -> None:
        self.planned = plan
        self.max_stages = max_stages

    @staticmethod
    def _stage(count: float) -> Step:
        driven = drive("VIN", count, transient=[(0.0, count), (1e-9, 2 * count)])
        return Step(
            (Simulation((Op(),), drives=(driven,)),),
            NamedValue(name="stages", value=count),
        )

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Simulation | Step:
        return self.planned or self._stage(1)

    def advance(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> Step | Done:
        state = results.state
        assert isinstance(state, NamedValue)
        if state.value < 3:
            return self._stage(state.value + 1)
        return Done(NamedValue(name="done", value=state.value))

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        state = results.state
        assert isinstance(state, NamedValue)
        return AmplifierOffsetResult(offset=Quantity(value=state.value, unit="V"))


def _error(response: protocol_pb2.Response) -> str:
    assert response.WhichOneof("outcome") == "error", response
    return response.error


class RequestTest(unittest.TestCase):
    def test_a_plan_is_its_simulations(self) -> None:
        raw = _answer(AmplifierOffset(), _request(_offset()))
        self.assertEqual(raw.id, "plan")
        self.assertEqual(len(raw.planned.simulations), 0)
        (plan,) = raw.planned.plans
        self.assertEqual([a.WhichOneof("kind") for a in plan.analyses], ["op"])
        self.assertFalse(raw.planned.HasField("state"))

        compiled = _answer(AmplifierOffset(), _request(_offset()), compile_plans=True)
        self.assertEqual(len(compiled.planned.plans), 0)
        (simulation,) = compiled.planned.simulations
        alone = measured.alone(simulation, _PDK)
        self.assertIn("\noption reltol=1e-6\nop\n", alone.request.deck)
        self.assertEqual(alone.located.seed, 0)
        self.assertFalse(compiled.planned.HasField("state"))

    def test_a_probe_that_its_view_reads_a_voltage_at_is_a_reading(self) -> None:
        # A probe whose path the fixture's view marks a reading, a device's
        # terminal or an instance's port, crosses among its simulation's
        # readings (proposals/done/names_and_terminals.md, step 5); the type
        # planned it among its probes, as any.
        view = fixture_view(fixture_proto(_testbench()), _PDK)
        view.probes.add(path="DUT/M1.g", inside=["DUT"], net="M1.g", reading=True)
        planned = Simulation(analyses=(Op(),), probes=("DUT/M1.g", "DUT/mid"))
        (response,) = program.respond(
            _Gives(AmplifierOffsetResult(), planned),
            protocol_pb2.Requests(
                requests=[_request(_offset())], views={"divider": view}
            ),
        ).responses
        (plan,) = response.planned.plans
        self.assertEqual(list(plan.probes), ["DUT/mid"])
        self.assertEqual(list(plan.readings), ["DUT/M1.g"])

    def test_a_request_is_refused_with_why(self) -> None:
        wrong = _request(OperatingPointParameters(voltages=[Net(name="out")]))
        unbound = _request(AmplifierOffsetParameters(inp=Net(name="inp")))
        missing_ground = _request(_offset(), "extract")
        no_ground = testing.analysis_result(ground="gnd", sweep=[0.0])
        no_ground.ground = ""
        missing_ground.extract.results.add(analyses=[no_ground])
        cases = {
            "a ledare.measurements.OperatingPointParameters, where a ": wrong,
            "the role held is unbound": unbound,
            "the role held: the fixture has no net 'nowhere'": _request(
                _offset(held="nowhere")
            ),
            "a request that names no call": protocol_pb2.Request(
                parameters=pack(_offset()), fixture="divider"
            ),
            "the requests have no fixture view 'elsewhere'": protocol_pb2.Request(
                parameters=pack(_offset()), fixture="elsewhere"
            ),
            "an analysis result names no ground": missing_ground,
        }
        for words, request in cases.items():
            with self.subTest(words=words):
                error = _error(_answer(AmplifierOffset(), request))
                self.assertIn(words, error)
                self.assertNotIn(".runfiles/", error)
                self.assertNotIn("/execroot/", error)

    def test_a_source_is_a_voltage_source(self) -> None:
        request = _request(OperatingPointParameters(currents=[Source(name="R1")]))
        error = _error(_answer(OperatingPoint(), request))
        self.assertIn(
            "the role currents: the fixture has no voltage source 'R1'", error
        )

    def test_an_extraction_gives_the_types_result(self) -> None:
        good = AmplifierOffsetResult(offset=Quantity(value=1e-3, unit="V"))
        response = _answer(_Gives(good), _request(_offset(), "extract"))
        self.assertEqual(unpack(response.result, AmplifierOffsetResult), good)
        for given, words in (
            (Quantity(value=1.0, unit="V"), "extracted a Quantity, not its result"),
            (
                AmplifierOffsetResult(offset=Quantity(value=1.0, unit="A")),
                '_Gives: offset: "A" is no unit of dimension "V"',
            ),
            (
                AmplifierOffsetResult(offset=Quantity(value=1.0, unit="mV")),
                '_Gives: offset is in "mV", where its field states "V": return it in '
                '"V", or state [(ledare.dimension) = "mV"] on the field',
            ),
        ):
            with self.subTest(words=words):
                request = _request(_offset(), "extract")
                error = _error(_answer(_Gives(given), request))
                self.assertIn(words, error)

    def test_an_extraction_holds_every_quantity_to_its_fields_unit(self) -> None:
        """`_checked` refuses a quantity in another unit of its field's
        dimension in nested messages, repeated fields and maps too, while
        leaving `any` open to any valid unit."""

        class _GivesComplex:
            parameters = AmplifierOffsetParameters
            result = quantity_test_pb2.Measured

            def __init__(self, given: quantity_test_pb2.Measured) -> None:
                self.given = given

            def plan(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
            ) -> Simulation:
                return Simulation(analyses=(Op(),))

            def extract(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> quantity_test_pb2.Measured:
                return self.given

        good = quantity_test_pb2.Measured(
            min_gain=Quantity(value=100.0, unit="V/V"),
            currents=[Quantity(value=1e-6, unit="A")],
            stage=quantity_test_pb2.Stage(max_delay=Quantity(value=1e-9, unit="s")),
            voltages={"out": Quantity(value=0.9, unit="V")},
            condition=Quantity(value=40.0, unit="dB"),
            dimensions={"w": Quantity(value=2.0, unit="um")},
        )
        response = _answer(_GivesComplex(good), _request(_offset(), "extract"))
        self.assertEqual(unpack(response.result, quantity_test_pb2.Measured), good)
        for given, words in (
            (
                quantity_test_pb2.Measured(min_gain=Quantity(value=40.0, unit="dB")),
                '_GivesComplex: min_gain: "dB" is no unit of dimension "V/V": a field '
                'of "V/V" takes linear units, and "dB" is a ratio in dB',
            ),
            (
                quantity_test_pb2.Measured(
                    voltages={"out": Quantity(value=0.0, unit="dBV")}
                ),
                "_GivesComplex: voltages['out'] is in \"dBV\", a level, where its field "
                'states "V": return it in "V", and let the spec state its limit in "dBV"',
            ),
            (
                quantity_test_pb2.Measured(currents=[Quantity(value=1e-6, unit="uA")]),
                '_GivesComplex: currents[0] is in "uA", where its field states "A": '
                'return it in "A", or state [(ledare.dimension) = "uA"] on the field',
            ),
            (
                quantity_test_pb2.Measured(
                    stage=quantity_test_pb2.Stage(
                        max_delay=Quantity(value=1.0, unit="ns")
                    )
                ),
                '_GivesComplex: stage.max_delay is in "ns", where its field states '
                '"s": return it in "s", or state [(ledare.dimension) = "ns"] on the '
                "field",
            ),
            (
                quantity_test_pb2.Measured(
                    voltages={"out": Quantity(value=900.0, unit="mV")}
                ),
                "_GivesComplex: voltages['out'] is in \"mV\", where its field states "
                '"V": return it in "V", or state [(ledare.dimension) = "mV"] on the '
                "field",
            ),
        ):
            with self.subTest(words=words):
                error = _error(
                    _answer(_GivesComplex(given), _request(_offset(), "extract"))
                )
                self.assertIn(words, error)

    def test_a_result_with_an_extension_range_is_refused(self) -> None:
        """`describe`, `extract` and `show` refuse a result message that
        declares an extension range directly or reaches one through a nested
        field, while parameters remain free to declare extension ranges."""

        class _DirectExt:
            parameters = AmplifierOffsetParameters
            result = quantity_test_pb2.Requirements

            def plan(
                self, parameters: AmplifierOffsetParameters, fixture: Fixture
            ) -> Simulation:
                return Simulation(analyses=(Op(),))

            def extract(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> quantity_test_pb2.Requirements:
                return quantity_test_pb2.Requirements()

            def show(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
                result: quantity_test_pb2.Requirements,
            ) -> object:
                return _offset_figure()

        class _NestedExt:
            parameters = AmplifierOffsetParameters
            result = quantity_test_pb2.ReachesExtensions

            def plan(
                self, parameters: AmplifierOffsetParameters, fixture: Fixture
            ) -> Simulation:
                return Simulation(analyses=(Op(),))

            def extract(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> quantity_test_pb2.ReachesExtensions:
                return quantity_test_pb2.ReachesExtensions()

        class _ExtParameters:
            parameters = quantity_test_pb2.Requirements
            result = AmplifierOffsetResult

            def plan(
                self, parameters: quantity_test_pb2.Requirements, fixture: Fixture
            ) -> Simulation:
                return Simulation(analyses=(Op(),))

            def extract(
                self,
                parameters: quantity_test_pb2.Requirements,
                fixture: Fixture,
                results: Results,
            ) -> AmplifierOffsetResult:
                return AmplifierOffsetResult(offset=Quantity(value=0.0, unit="V"))

        want = (
            "ledare.quantity_test.Requirements declares an extension range, which "
            "a measurement type's result may not: state the figure as a field of "
            "the result's message"
        )
        with self.assertRaisesRegex(ProtocolError, f"_DirectExt: {want}"):
            program.describe(_DirectExt())
        self.assertIn(
            f"_DirectExt: {want}",
            _error(_answer(_DirectExt(), _request(_offset(), "extract"))),
        )
        self.assertIn(
            f"_DirectExt: {want}",
            _error(
                _answer(
                    _DirectExt(),
                    _request(
                        _offset(), "show", result=pack(quantity_test_pb2.Requirements())
                    ),
                )
            ),
        )
        with self.assertRaisesRegex(ProtocolError, f"_NestedExt: {want}"):
            program.describe(_NestedExt())
        self.assertIn(
            f"_NestedExt: {want}",
            _error(_answer(_NestedExt(), _request(_offset(), "extract"))),
        )
        # Parameters may still declare extension ranges.
        described = program.describe(_ExtParameters())
        self.assertEqual(described.parameters, "ledare.quantity_test.Requirements")
        self.assertEqual(described.result, "ledare.measurements.AmplifierOffsetResult")

    def test_a_result_that_states_a_level_is_refused(self) -> None:
        """`describe`, `plan`, `extract` and `show` refuse a result message
        whose Quantity field states a level, which a requirement's field may:
        a type gives a figure in its linear unit, so that a type that would
        give one is refused before it plans, also where nothing asked it to
        describe itself, as `testing.executed`'s callers don't, each request
        with its own error."""

        class _LevelResult:
            parameters = AmplifierOffsetParameters
            result = quantity_test_pb2.LevelResult

            def __init__(self) -> None:
                self.planned = False

            def plan(
                self, parameters: AmplifierOffsetParameters, fixture: Fixture
            ) -> Simulation:
                self.planned = True
                return Simulation(analyses=(Op(),))

            def extract(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> quantity_test_pb2.LevelResult:
                return quantity_test_pb2.LevelResult()

            def show(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
                result: quantity_test_pb2.LevelResult,
            ) -> object:
                return _offset_figure()

        want = (
            '_LevelResult: ledare.quantity_test.LevelResult.power: dimension "dBm" '
            "is a level, and a measurement type gives a figure in its linear unit"
        )
        with self.assertRaisesRegex(ProtocolError, f"^{want}"):
            program.describe(_LevelResult())
        # A plan request, as a standalone run sends without a description:
        # refused before the type plans, each request its own error.
        planning = _LevelResult()
        first, second = _answers(
            planning,
            _request(_offset(), request_id="first"),
            _request(_offset(), request_id="second"),
        )
        self.assertFalse(planning.planned)
        for response in (first, second):
            self.assertIn(want, _error(response))
            self.assertFalse(response.HasField("planned"))
        self.assertEqual([first.id, second.id], ["first", "second"])
        self.assertIn(
            want, _error(_answer(_LevelResult(), _request(_offset(), "extract")))
        )
        self.assertIn(
            want,
            _error(
                _answer(
                    _LevelResult(),
                    _request(
                        _offset(),
                        "show",
                        result=pack(quantity_test_pb2.LevelResult()),
                    ),
                )
            ),
        )

    def test_a_type_of_one_stage_plans_no_step(self) -> None:
        step = Step((Simulation((Op(),)),), NamedValue(name="stages", value=1))
        error = _error(
            _answer(_Gives(AmplifierOffsetResult(), step), _request(_offset()))
        )
        self.assertIn("planned a Step, which only a search", error)
        error = _error(
            _answer(
                _Gives(AmplifierOffsetResult()),
                _request(_offset(), "advance", state=WorkflowState()),
            )
        )
        self.assertIn("is no search, which alone advances", error)


class SearchTest(unittest.TestCase):
    def test_its_stages_and_its_end(self) -> None:
        """Each stage drives VIN with a waveform of its own, whose request
        is the divider's built with it."""
        search = _Search()
        response = _answer(search, _request(_offset()), compile_plans=True)
        counts, requests = [], []
        while True:
            (simulation,) = response.planned.simulations
            requests.append(_request_of(simulation))
            state = response.planned.state
            found = state_of(state)
            assert isinstance(found, NamedValue)
            counts.append(found.value)
            response = _answer(
                search,
                _request(_offset(), "advance", stage=len(counts), state=state),
                compile_plans=True,
            )
            if response.WhichOneof("outcome") == "done":
                state = response.done
                break
        self.assertEqual(counts, [1.0, 2.0, 3.0])
        self.assertEqual(requests, [_undriven(_input(count)) for count in counts])
        self.assertEqual(len({r.deck for r in requests}), 3)
        response = _answer(search, _request(_offset(), "extract", state=state))
        found = unpack(response.result, AmplifierOffsetResult)
        self.assertEqual(found.offset, Quantity(value=3.0, unit="V"))

    def test_a_search_plans_its_first_step(self) -> None:
        search = _Search(Simulation((Op(),)))
        error = _error(_answer(search, _request(_offset())))
        self.assertIn("is a search, whose plan is its first Step", error)

    def test_no_stage_past_its_max_stages(self) -> None:
        """A search of at most two stages that plans a third is refused
        where it plans it, and so is an advance from a stage past it."""
        search = _Search(max_stages=2)
        state = _answer(search, _request(_offset())).planned.state
        state = _answer(
            search, _request(_offset(), "advance", stage=1, state=state)
        ).planned.state
        error = _error(
            _answer(search, _request(_offset(), "advance", stage=2, state=state))
        )
        self.assertIn(
            "_Search, request 'advance': stage 2 planned a stage 3, past its "
            "max_stages, 2",
            error,
        )
        for stage in (0, 3):
            with self.subTest(stage=stage):
                error = _error(
                    _answer(
                        search,
                        _request(_offset(), "advance", stage=stage, state=state),
                    )
                )
                self.assertIn(
                    f"an advance from stage {stage}, of a search of at most 2", error
                )


class DriveTest(unittest.TestCase):
    def test_each_simulation_is_driven_as_it_says(self) -> None:
        """Two simulations of one stage that drive VIN otherwise are two
        requests, each the divider's built with VIN so, by a role or by
        the element's name."""
        pulsed = parts.pulse(0.0, 0.7, rise_s=1e-9, width_s=1e-6, period_s=2e-6)
        plan = (
            Simulation((Op(),), drives=(drive("VIN", 0.3),)),
            Simulation(
                (Op(),),
                drives=(drive(Source(name="VIN"), 0.7, ac=1.0, transient=pulsed),),
            ),
        )
        response = _answer(
            _Gives(AmplifierOffsetResult(), plan),
            _request(_offset()),
            compile_plans=True,
        )
        first, second = (_request_of(s) for s in response.planned.simulations)
        self.assertNotEqual(first, second)
        self.assertEqual(first, _undriven(parts.vsource(0.3)))
        self.assertEqual(
            second, _undriven(parts.vsource(0.7, ac=1.0, transient=pulsed))
        )

    def test_a_name_travels_with_its_simulation_and_changes_no_request(
        self,
    ) -> None:
        """A type's names of its simulations are written beside its plans,
        compiled into each simulation's stage file, and change neither the
        plans nor any request: a named stage's requests are the unnamed
        one's, to the byte (proposals/done/looks.md, step 10)."""
        plan = (
            Simulation((Op(),), drives=(drive("VIN", 0.3),)),
            Simulation((Op(),), drives=(drive("VIN", 0.7),)),
        )
        named = (replace(plan[0], name="level 0.3 V"), plan[1])
        found = _answer(_Gives(AmplifierOffsetResult(), named), _request(_offset()))
        bare = _answer(_Gives(AmplifierOffsetResult(), plan), _request(_offset()))
        self.assertEqual(list(found.planned.names), ["level 0.3 V", ""])
        self.assertEqual(list(found.planned.plans), list(bare.planned.plans))
        compiled, unnamed = (
            _answer(
                _Gives(AmplifierOffsetResult(), given),
                _request(_offset()),
                compile_plans=True,
            ).planned.simulations
            for given in (named, plan)
        )
        self.assertEqual(
            [s.simulation.simulations[0].name for s in compiled],
            ["level 0.3 V", ""],
        )
        self.assertEqual(
            [_request_of(s).SerializeToString(deterministic=True) for s in compiled],
            [_request_of(s).SerializeToString(deterministic=True) for s in unnamed],
        )
        error = _error(
            _answer(
                _Gives(AmplifierOffsetResult(), (named[0], named[0])),
                _request(_offset()),
            )
        )
        self.assertIn("two simulations of a stage are named 'level 0.3 V'", error)

    def test_a_drive_is_its_own(self) -> None:
        value = circuit_pb2.SourceValue(dc=0.3)
        made = Drive("VIN", value)
        value.dc = 0.9
        made.value.dc = 0.9
        self.assertEqual(made.value, circuit_pb2.SourceValue(dc=0.3))

    def test_batched_instances_on_one_fixture_are_independent(self) -> None:
        """Requests in one file on one fixture plan as each would alone,
        though a type changes the copy of a source that its fixture gives
        it."""
        alone_first = _answer(
            _Copies(), _request(_offset(), request_id="0"), compile_plans=True
        )
        alone_second = _answer(
            _Copies(), _request(_offset(), request_id="1"), compile_plans=True
        )
        first, second = _answers(
            _Copies(),
            _request(_offset(), request_id="0"),
            _request(_offset(), request_id="1"),
            compile_plans=True,
        )
        self.assertEqual(first, alone_first)
        self.assertEqual(second, alone_second)
        self.assertEqual(
            _request_of(alone_first.planned.simulations[0]),
            _undriven(parts.vsource(0.5)),
        )

    def test_a_type_that_changes_its_view_changes_no_request(self) -> None:
        """A type's fixture is its view, and its simulations are compiled from
        `CompileInputs`: what it changes of its view, during its plan, reaches
        no request."""
        for response in _answers(
            _Changes(),
            _request(_offset(), request_id="0"),
            _request(_offset(), request_id="1"),
            compile_plans=True,
        ):
            self.assertEqual(
                _request_of(response.planned.simulations[0]),
                _undriven(parts.vsource(1.0)),
            )

    def test_a_view_kept_reaches_no_other_request(self) -> None:
        """A type that keeps its first view, of fixture A, and its first
        plan's list of analyses, and changes both, and the view that it is
        given, in each later call, on B and then on A again, plans each
        request as a type that keeps nothing plans it alone."""
        fixtures = {
            "A": fixture_proto(_testbench()),
            "B": fixture_proto(_testbench(parts.vsource(2.0))),
        }
        views = {
            name: fixture_view(fixture, _PDK) for name, fixture in fixtures.items()
        }
        requests = [_request(_offset()) for _ in ("A", "B", "A")]
        for index, (request, name) in enumerate(zip(requests, ("A", "B", "A"))):
            request.id, request.fixture = str(index), name
        batch = protocol_pb2.Requests(views=views, requests=requests)
        batch_inputs = protocol_pb2.CompileInputs(
            fixtures=fixtures,
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture=request.fixture,
                    condition=condition_proto(_condition()),
                )
                for request in requests
            ],
        )
        kept = compile_responses(
            batch_inputs, program.respond(_Keeps(), batch), pdk=_PDK
        ).responses
        for request, found in zip(requests, kept):
            with self.subTest(request=request.id, fixture=request.fixture):
                single = protocol_pb2.Requests(
                    views={request.fixture: views[request.fixture]},
                    requests=[request],
                )
                single_inputs = protocol_pb2.CompileInputs(
                    fixtures={request.fixture: fixtures[request.fixture]},
                    calls=[
                        protocol_pb2.CompileCall(
                            id=request.id,
                            fixture=request.fixture,
                            condition=condition_proto(_condition()),
                        )
                    ],
                )
                (alone,) = compile_responses(
                    single_inputs, program.respond(AmplifierOffset(), single), pdk=_PDK
                ).responses
                self.assertEqual(found, alone)
        self.assertEqual(
            _request_of(kept[1].planned.simulations[0]),
            _undriven(parts.vsource(2.0)),
        )

    def test_an_analysis_is_made_of_plain_values(self) -> None:
        """An analysis is made again of its fields, each a plain value read
        once: a float subclass whose value changes as it is read gives the
        value that it gave first, in the deck and in the session alike, and
        a numpy scalar its value; an array, or a subclass of str, is
        refused."""
        # Build the expected `compile_pb2.Simulation` protos directly as
        # literals rather than through `simulation_proto`, so a serializer
        # regression cannot move both expected and actual together.
        expected_ac_plan = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    ac=compile_pb2.Ac(
                        start=Quantity(value=1.0, unit="Hz"),
                        stop=Quantity(value=1e3, unit="Hz"),
                        points_per_decade=1,
                    )
                )
            ]
        )
        # As the type's plan's call, `plan`, which the planned simulation
        # names as its invocation.
        plain = _compile_plan_proto(_testbench(), expected_ac_plan, "plan")
        for analysis in (
            Ac(_Changing(1.0), 1e3, 1),
            # As a type that computes with numpy gives them.
            Ac(
                cast(float, np.float64(1.0)),
                cast(float, np.float64(1e3)),
                cast(int, np.int64(1)),
            ),
        ):
            with self.subTest(analysis=type(analysis.start_hz).__name__):
                plan = Simulation((analysis,))
                raw = _answer(
                    _Gives(AmplifierOffsetResult(), plan),
                    _request(_offset()),
                )
                self.assertEqual(list(raw.planned.plans), [expected_ac_plan])
                compiled = compile_responses(
                    protocol_pb2.CompileInputs(
                        fixtures={"divider": fixture_proto(_testbench())},
                        calls=[
                            protocol_pb2.CompileCall(
                                id=raw.id,
                                fixture="divider",
                                condition=condition_proto(_condition()),
                            )
                        ],
                    ),
                    protocol_pb2.Responses(responses=[raw]),
                    pdk=_PDK,
                )
                (found,) = compiled.responses[0].planned.simulations
                self.assertEqual(found, plain)
        ac_bench = _testbench(parts.vsource(1.0, ac=1.0))
        expected_noise_plan = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    noise=compile_pb2.Noise(
                        output="out",
                        source="VIN",
                        start=Quantity(value=1.0, unit="Hz"),
                        stop=Quantity(value=1e3, unit="Hz"),
                        points_per_decade=1,
                    )
                )
            ]
        )
        plain_noise = _compile_plan_proto(ac_bench, expected_noise_plan, "plan")
        _Changing.reads = 0
        changing_noise = Noise("out", "VIN", _Changing(1.0), 1e3, 1)
        self.assertEqual(_Changing.reads, 1)
        for analysis in (
            changing_noise,
            Noise(
                "out",
                "VIN",
                cast(float, np.float64(1.0)),
                cast(float, np.float64(1e3)),
                cast(int, np.int64(1)),
            ),
        ):
            with self.subTest(noise=type(analysis.start_hz).__name__):
                plan = Simulation((analysis,))
                raw = _answer(
                    _Gives(AmplifierOffsetResult(), plan),
                    _request(_offset()),
                    bench=ac_bench,
                )
                self.assertEqual(list(raw.planned.plans), [expected_noise_plan])
                compiled = compile_responses(
                    protocol_pb2.CompileInputs(
                        fixtures={"divider": fixture_proto(ac_bench)},
                        calls=[
                            protocol_pb2.CompileCall(
                                id=raw.id,
                                fixture="divider",
                                condition=condition_proto(_condition()),
                            )
                        ],
                    ),
                    protocol_pb2.Responses(responses=[raw]),
                    pdk=_PDK,
                )
                (found,) = compiled.responses[0].planned.simulations
                self.assertEqual(found, plain_noise)
        self.assertEqual(_Changing.reads, 1)
        for analysis, words in (
            (
                Ac(cast(float, np.array([1.0])), 1e3, 1),
                "an AC analysis's start is a ndarray, not a number",
            ),
            (Ac(1.0, 1e3, cast(int, True)), "points a decade is a bool, not an"),
            (
                Tran(1e-9, 1e-6, method=cast(Any, _Text("gear"))),
                "a transient's method is a _Text, not a str",
            ),
            (
                Noise(_Text("out"), "VIN", 1.0, 1e3, 1),
                "a noise analysis's output is a _Text, not a str",
            ),
            (
                Noise("out", _Text("VIN"), 1.0, 1e3, 1),
                "a noise analysis's source is a _Text, not a str",
            ),
        ):
            with self.subTest(words=words):
                plan = Simulation((analysis,))
                error = _error(
                    _answer(_Gives(AmplifierOffsetResult(), plan), _request(_offset()))
                )
                self.assertIn(words, error)

    def test_an_analysis_is_one_of_the_frameworks(self) -> None:
        """An analysis of another class is refused: one whose command calls
        back into the type, giving another text each time, a subclass of
        the API's, or another class of the name `Op`, as ledare/sim's own
        was."""
        for analysis, words in (
            (_Shifty(), "an analysis of _Shifty planned"),
            (_OwnOp(), "an analysis of _OwnOp planned"),
            (_OwnNoise("out", "VIN", 1.0, 1e3), "an analysis of _OwnNoise planned"),
            (_Named(), "an analysis of Op planned"),
        ):
            with self.subTest(words=words):
                plan = Simulation((cast(Any, analysis),))
                error = _error(
                    _answer(_Gives(AmplifierOffsetResult(), plan), _request(_offset()))
                )
                self.assertIn(
                    words + ", where the API's Op, Dc, Ac, Tran or Noise is",
                    error,
                )

    def test_a_drive_names_an_independent_source_once(self) -> None:
        for drives, words in (
            ((drive("R1", 1.0),), "the fixture's R1, a ideal_resistor, which is no"),
            ((drive("VX", 1.0),), "drives VX, which the fixture lacks"),
            ((drive("VIN", 1.0), drive("VIN", 2.0)), "drives VIN twice"),
        ):
            with self.subTest(words=words):
                plan = Simulation((Op(),), drives=drives)
                error = _error(
                    _answer(
                        _Gives(AmplifierOffsetResult(), plan),
                        _request(_offset()),
                        compile_plans=True,
                    )
                )
                self.assertIn(words, error)


class _Copies(_Gives):
    """A type that changes the copy of VIN's value that its fixture gives it,
    and drives VIN at 0.5 V."""

    def __init__(self) -> None:
        super().__init__(AmplifierOffsetResult())

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Simulation | tuple[Simulation, ...] | Step:
        fixture.source(Source(name="VIN")).value.dc = 9.0
        return Simulation((Op(),), drives=(drive("VIN", 0.5),))


class _Changes(_Gives):
    """A type that mutates its own fixture view's internal table."""

    def __init__(self) -> None:
        super().__init__(AmplifierOffsetResult())

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Simulation | tuple[Simulation, ...] | Step:
        fixture._sources.clear()
        return Simulation((Op(),))


class _Keeps(_Gives):
    """A type that keeps its first plan's view and list of analyses, and
    in each later plan changes them and its own view, after its first plan
    returned."""

    def __init__(self) -> None:
        super().__init__(AmplifierOffsetResult())
        self.kept: tuple[Fixture, list[Analysis]] | None = None

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> Simulation | tuple[Simulation, ...] | Step:
        if self.kept is None:
            analyses: list[Analysis] = [Op()]
            self.kept = (fixture, analyses)
            # A list that it keeps, as a type might pass one.
            return Simulation(cast(tuple[Analysis, ...], analyses))
        view, analyses = self.kept
        if view._sources:
            view.source(Source(name="VIN")).value.dc = 9.0
            view._sources.clear()
        analyses[0] = Ac(1.0, 1e3, 1)
        fixture.source(Source(name="VIN")).value.dc = 7.0
        fixture._sources.clear()
        return Simulation((Op(),))


class _Changing(float):
    """A float whose value, as `float` reads it, is its own first and 9
    after."""

    reads = 0

    def __float__(self) -> float:
        type(self).reads += 1
        return float.__float__(self) if type(self).reads == 1 else 9.0


class _Text(str):
    """A subclass of str."""


class _Shifty:
    """An analysis whose command gives another text each time that it is
    called, as a callback into a type could."""

    plot_prefix = "operating point"

    def __init__(self) -> None:
        self.calls = 0

    def command(self) -> str:
        self.calls += 1
        return "option reltol=1e-6\nop" if self.calls == 1 else "op\nalter vin dc = 9"


class _OwnOp(Op):
    """A subclass of the framework's operating point."""


class _Named:
    """An operating point of a class of its own, of the name `Op`, as the
    simulator's own was."""

    plot_prefix = "operating point"

    def command(self) -> str:
        return "option reltol=1e-6\nop"


_Named.__name__ = _Named.__qualname__ = "Op"


class _OwnNoise(Noise):
    """A subclass of the framework's noise analysis."""


class ShowTest(unittest.TestCase):
    _RESULT = AmplifierOffsetResult(offset=Quantity(value=1e-3, unit="V"))

    def test_a_show_is_its_types_figure(self) -> None:
        shown = _offset_figure()
        response = _answer(
            _Shows(self._RESULT, shown),
            _request(_offset(), "show", result=pack(self._RESULT)),
        )
        self.assertEqual(response.WhichOneof("outcome"), "figure")
        self.assertEqual(response.figure, shown)

    def test_a_show_is_refused_with_why(self) -> None:
        request = _request(_offset(), "show", result=pack(self._RESULT))
        for measurement_type, words in (
            (_Gives(self._RESULT), "shows no figure"),
            (_Shows(self._RESULT, Quantity()), "showed a Quantity, not a Figure"),
            (_Shows(self._RESULT, _offset_figure("nothing")), "names 'nothing'"),
            (_Shows(self._RESULT, _offset_figure(unit="Hz")), "on an axis in Hz"),
        ):
            with self.subTest(words=words):
                self.assertIn(words, _error(_answer(measurement_type, request)))
        unset = AmplifierOffsetResult()
        self.assertIn(
            "leaves unset",
            _error(
                _answer(
                    _Shows(unset, _offset_figure()),
                    _request(_offset(), "show", result=pack(unset)),
                )
            ),
        )

    def test_only_a_type_that_shows_says_so(self) -> None:
        self.assertFalse(program.describe(AmplifierOffset()).shows)
        self.assertTrue(program.describe(_Shows(self._RESULT, _offset_figure())).shows)

    def test_a_show_refuses_a_result_in_another_unit_before_calling_show(self) -> None:
        called = False

        class _RefusingShow(_Shows):
            def show(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
                result: AmplifierOffsetResult,
            ) -> object:
                nonlocal called
                called = True
                return super().show(parameters, fixture, results, result)

        bad_unit = AmplifierOffsetResult(offset=Quantity(value=1.0, unit="mV"))
        error = _error(
            _answer(
                _RefusingShow(self._RESULT, _offset_figure()),
                _request(_offset(), "show", result=pack(bad_unit)),
            )
        )
        self.assertFalse(called)
        self.assertIn(
            'offset is in "mV", where its field states "V": return it in "V", '
            'or state [(ledare.dimension) = "mV"] on the field',
            error,
        )


class DescriptionTest(unittest.TestCase):
    def test_a_types_description(self) -> None:
        found = program.describe(AmplifierOffset())
        self.assertEqual(found.type, "AmplifierOffset")
        self.assertEqual(
            found.parameters, "ledare.measurements.AmplifierOffsetParameters"
        )
        self.assertEqual(found.result, "ledare.measurements.AmplifierOffsetResult")
        self.assertFalse(found.search)
        self.assertEqual(found.max_stages, 1)
        self.assertEqual(
            [(r.field, r.type, r.repeated) for r in found.roles],
            [("inp", "ledare.Net", False), ("held", "ledare.Net", False)],
        )
        names = [file.name for file in found.files.file]
        self.assertEqual(
            names[-1], "ledare/spec/measurements/library/amplifier_offset.proto"
        )
        for imported in (
            "google/protobuf/descriptor.proto",
            "ledare/quantity/quantity.proto",
            "ledare/spec/measurements/roles.proto",
        ):
            self.assertLess(names.index(imported), len(names) - 1)
        self.assertEqual(len(names), len(set(names)))

    def test_a_searchs_description(self) -> None:
        found = program.describe(_Search(max_stages=4))
        self.assertTrue(found.search)
        self.assertEqual(found.max_stages, 4)
        with self.assertRaisesRegex(ProtocolError, "max_stages is 0, not a positive"):
            program.describe(_Search(max_stages=0))

    def test_the_built_description_is_the_programs(self) -> None:
        built = found_program(
            own_path(
                "ledare/spec/measurements/library/amplifier_offset_description.binpb"
            )
        )
        self.assertEqual(
            description_pb2.Description.FromString(built.read_bytes()),
            program.describe(AmplifierOffset()),
        )
        with tempfile.TemporaryDirectory() as temporary:
            written = Path(temporary, "description.binpb")
            program.serve(OperatingPoint(), [f"--describe={written}"])
            found = description_pb2.Description.FromString(written.read_bytes())
        self.assertEqual(
            [(r.field, r.type, r.repeated) for r in found.roles],
            [
                ("voltages", "ledare.Net", True),
                ("currents", "ledare.Source", True),
                ("probes", "ledare.Probe", True),
            ],
        )


class ServeTest(unittest.TestCase):
    def test_the_responses_are_the_requests_in_their_order(self) -> None:
        fixture = fixture_proto(_testbench())
        requests = protocol_pb2.Requests(
            views={"divider": fixture_view(fixture, _PDK)},
            requests=[
                _request(_offset()),
                _request(_offset(held="nowhere")),
                _request(_offset(inp="out", held="inp")),
            ],
        )
        for index, request in enumerate(requests.requests):
            request.id = str(index)
        compile_inputs = protocol_pb2.CompileInputs(
            fixtures={"divider": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture=request.fixture,
                    condition=condition_proto(_condition()),
                )
                for request in requests.requests
            ],
        )
        with tempfile.TemporaryDirectory() as temporary:
            given, taken = Path(temporary, "in.binpb"), Path(temporary, "out.binpb")
            given.write_bytes(requests.SerializeToString())
            program.serve(
                AmplifierOffset(), [f"--requests={given}", f"--responses={taken}"]
            )
            in_process = protocol_pb2.Responses.FromString(taken.read_bytes())
        found = run(
            found_program(
                own_path("ledare/spec/measurements/library/amplifier_offset_program")
            ),
            requests,
        )
        self.assertEqual(found, in_process)
        self.assertEqual([r.id for r in found.responses], ["0", "1", "2"])
        self.assertEqual(
            [r.WhichOneof("outcome") for r in found.responses],
            ["planned", "error", "planned"],
        )
        self.assertEqual(
            found.responses[0].planned.plans,
            found.responses[2].planned.plans,
        )
        self.assertEqual(len(found.responses[0].planned.simulations), 0)
        compiled = compile_responses(compile_inputs, found, pdk=_PDK)
        self.assertEqual(
            _request_of(compiled.responses[0].planned.simulations[0]),
            _request_of(compiled.responses[2].planned.simulations[0]),
        )


if __name__ == "__main__":
    unittest.main()
