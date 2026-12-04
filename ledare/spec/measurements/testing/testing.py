# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal test-only helpers for unit-testing custom measurement types.

Provides ideal synthetic testbench construction (`Block`, `Netlist`, `ground`,
`parts`), fixture views (`fixture`, `fixture_view`), compiled program calls
(`call`, `planned`), ngspice simulation (`simulate`, `simulate_plans`), and
end-to-end execution (`Executed`, `executed`, `measured`, `shown`) without
exposing Ledare's internal simulator, PDK, or deck-compiler packages directly.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from google.protobuf.message import Message

from ledare.pdk import pdk as _pdk_lib
from ledare.pdk import testing as _pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel as _kernel
from ledare.spec.conditions import nominal as _nominal
from ledare.spec.measurements import protocol_pb2 as _protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure as _Figure
from ledare.spec.measurements.framework.compile_rust import (
    compile_responses as _compile_responses,
)
from ledare.spec.measurements.framework.decode import (
    _owned,
)
from ledare.spec.measurements.framework.decode import (
    bound_probes as _bound_probes,
)
from ledare.spec.measurements.framework.decode import (
    fixture_view as _decode_fixture_view,
)
from ledare.spec.measurements.framework.decode import (
    simulation_result as _simulation_result,
)
from ledare.spec.measurements.framework.protocol import (
    condition_proto as _condition_proto,
)
from ledare.spec.measurements.framework.protocol import (
    fixture_proto as _fixture_proto,
)
from ledare.spec.measurements.harness import (
    program as _program,
)
from ledare.spec.measurements.harness import (
    run as _run,
)
from ledare.spec.measurements.measurement_type import (
    Fixture as _Fixture,
)
from ledare.spec.measurements.measurement_type import (
    Simulation as _Simulation,
)
from ledare.spec.measurements.protocol import (
    pack as _pack,
)
from ledare.spec.measurements.protocol import (
    simulation_proto as _simulation_proto,
)

__all__ = [
    "Block",
    "Executed",
    "Netlist",
    "call",
    "executed",
    "fixture",
    "fixture_view",
    "ground",
    "measured",
    "parts",
    "planned",
    "shown",
    "simulate",
    "simulate_plans",
]

_DEFAULT_PDK = "gf180mcuD"
_FIXTURE_NAME = "fixture"


@dataclass(frozen=True)
class Executed:
    """Result of executing a measurement program end-to-end on a testbench."""

    result: _protocol_pb2.Packed
    simulations: tuple[_protocol_pb2.SimulationResult, ...]
    figure: _Figure | None = None


def fixture_view(
    testbench: Block,
    *,
    pdk: str | None = None,
    probes: Sequence[str] = (),
) -> _protocol_pb2.FixtureView:
    """The `FixtureView` proto for `testbench`."""
    descriptor = _pdk_testing.load(pdk).descriptor if pdk is not None else None
    return _decode_fixture_view(_fixture_proto(testbench), descriptor, probes)


def fixture(
    testbench: Block,
    *,
    pdk: str | None = None,
    probes: Sequence[str] = (),
) -> _Fixture:
    """The measurement API `Fixture` wrapper for `testbench`."""
    return _Fixture(fixture_view(testbench, pdk=pdk, probes=probes))


def call(
    program_path: str,
    testbench: Block,
    request: _protocol_pb2.Request,
    *,
    pdk: str = _DEFAULT_PDK,
    probes: Sequence[str] = (),
) -> _protocol_pb2.Response:
    """Runs `program_path` on `request` against `testbench`, compiling `plan`
    and `advance` responses through Ledare's deck compiler at the PDK's
    nominal condition.

    If `request.fixture` is empty, a copy with `fixture = "fixture"` is sent.
    """
    loaded = _pdk_testing.load(pdk)
    proto = _fixture_proto(testbench)
    name = request.fixture or _FIXTURE_NAME
    sent = request
    if not request.fixture:
        sent = _protocol_pb2.Request()
        sent.CopyFrom(request)
        sent.fixture = name
    requests = _protocol_pb2.Requests(
        views={name: _decode_fixture_view(proto, loaded.descriptor, probes)},
        requests=[sent],
    )
    responses = _run(_program(program_path), requests)
    if sent.WhichOneof("call") in ("plan", "advance"):
        (condition,) = _nominal.resolve(loaded)
        compile_inputs = _protocol_pb2.CompileInputs(
            pdk=loaded.descriptor,
            fixtures={name: proto},
            calls=[
                _protocol_pb2.CompileCall(
                    id=sent.id,
                    fixture=name,
                    condition=_condition_proto(condition),
                )
            ],
        )
        responses = _compile_responses(compile_inputs, responses, pdk=loaded)
    (response,) = responses.responses
    return response


def simulate(
    simulations: Sequence[_protocol_pb2.PlannedSimulation],
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> list[_protocol_pb2.SimulationResult]:
    """Simulates `simulations` on `testbench` with ngspice and decodes each
    into a `SimulationResult`, each session's files in a directory of its
    own, removed once they are decoded."""
    loaded = _pdk_testing.load(pdk)
    ngspice, environment = _kernel.ngspice()
    proto = _fixture_proto(testbench)
    models = _pdk_lib.models_root(loaded)
    found = []
    for simulation in simulations:
        # A directory of the framework's own, which nothing but the kernel
        # writes, and which stays as it is until its session is decoded.
        with _owned() as directory:
            _kernel.execute(
                simulation.request,
                models,
                ngspice,
                environment,
                timeout=timeout,
                directory=directory.path,
            )
            found.append(
                _simulation_result(
                    simulation.session,
                    directory,
                    proto,
                    loaded.descriptor,
                    simulation.probes,
                )
            )
    return found


def simulate_plans(
    plans: Sequence[_Simulation],
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> list[_protocol_pb2.SimulationResult]:
    """Compiles and simulates raw measurement `Simulation` plans on
    `testbench` at the PDK's nominal condition."""
    loaded = _pdk_testing.load(pdk)
    proto = _fixture_proto(testbench)
    (condition,) = _nominal.resolve(loaded)
    (compiled_resp,) = _compile_responses(
        _protocol_pb2.CompileInputs(
            pdk=loaded.descriptor,
            fixtures={_FIXTURE_NAME: proto},
            calls=[
                _protocol_pb2.CompileCall(
                    id="plan",
                    fixture=_FIXTURE_NAME,
                    condition=_condition_proto(condition),
                )
            ],
        ),
        _protocol_pb2.Responses(
            responses=[
                _protocol_pb2.Response(
                    id="plan",
                    planned=_protocol_pb2.Planned(
                        plans=[_simulation_proto(plan) for plan in plans]
                    ),
                )
            ]
        ),
        pdk=loaded,
    ).responses
    assert compiled_resp.WhichOneof("outcome") == "planned", compiled_resp
    return simulate(
        compiled_resp.planned.simulations, testbench, pdk=pdk, timeout=timeout
    )


def planned(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
) -> _protocol_pb2.Response:
    """Runs and compiles `plan` for `parameters` on `testbench`."""
    return call(
        program_path,
        testbench,
        _protocol_pb2.Request(
            id="plan",
            parameters=_pack(parameters),
            fixture=_FIXTURE_NAME,
            plan=_protocol_pb2.Plan(),
        ),
        pdk=pdk,
        probes=_bound_probes(parameters),
    )


def executed(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    show: bool = False,
    timeout: int = 60,
) -> Executed:
    """Runs `plan`, `simulate`, any `advance` stages, `extract`, and optionally
    `show` for `parameters` on `testbench`."""
    probes = _bound_probes(parameters)
    plan_resp = planned(program_path, parameters, testbench, pdk=pdk)
    assert plan_resp.WhichOneof("outcome") == "planned", plan_resp
    stage = plan_resp.planned
    results = simulate(stage.simulations, testbench, pdk=pdk, timeout=timeout)
    state = stage.state
    stage_number = 1
    while stage.HasField("state"):
        adv_resp = call(
            program_path,
            testbench,
            _protocol_pb2.Request(
                id=f"advance {stage_number}",
                parameters=_pack(parameters),
                fixture=_FIXTURE_NAME,
                advance=_protocol_pb2.Advance(
                    state=stage.state,
                    results=results,
                    stage=stage_number,
                ),
            ),
            pdk=pdk,
            probes=probes,
        )
        outcome = adv_resp.WhichOneof("outcome")
        assert outcome in ("planned", "done"), adv_resp
        if outcome == "done":
            state = adv_resp.done
            break
        stage = adv_resp.planned
        results = simulate(stage.simulations, testbench, pdk=pdk, timeout=timeout)
        state = stage.state
        stage_number += 1

    ext_resp = call(
        program_path,
        testbench,
        _protocol_pb2.Request(
            id="extract",
            parameters=_pack(parameters),
            fixture=_FIXTURE_NAME,
            extract=_protocol_pb2.Extract(
                state=state if state.type_name else None,
                results=results,
            ),
        ),
        pdk=pdk,
        probes=probes,
    )
    assert ext_resp.WhichOneof("outcome") == "result", ext_resp

    figure: _Figure | None = None
    if show:
        show_resp = call(
            program_path,
            testbench,
            _protocol_pb2.Request(
                id="show",
                parameters=_pack(parameters),
                fixture=_FIXTURE_NAME,
                show=_protocol_pb2.Show(
                    state=state if state.type_name else None,
                    results=results,
                    result=ext_resp.result,
                ),
            ),
            pdk=pdk,
            probes=probes,
        )
        assert show_resp.WhichOneof("outcome") == "figure", show_resp
        figure = show_resp.figure

    return Executed(
        result=ext_resp.result,
        simulations=tuple(results),
        figure=figure,
    )


def measured(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> _protocol_pb2.Packed:
    """Runs a measurement program end-to-end and returns its packed result."""
    return executed(
        program_path, parameters, testbench, pdk=pdk, show=False, timeout=timeout
    ).result


def shown(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> tuple[_protocol_pb2.Packed, _Figure]:
    """Runs a measurement program end-to-end and returns `(result, figure)`."""
    ran = executed(
        program_path, parameters, testbench, pdk=pdk, show=True, timeout=timeout
    )
    assert ran.figure is not None
    return ran.result, ran.figure
