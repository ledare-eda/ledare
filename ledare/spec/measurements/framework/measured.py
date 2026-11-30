# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type's instance measured (and shown) by its program on a fixture of a
test's own: planned, simulated by the solver with a PDK's models, of a
search advanced stage by stage, extracted, and optionally shown, each call
given the PDK's descriptor, as the runner gives it, at the nominal
condition or one that the test gives; and a block under test of a PDK's
devices whose middle no port reaches, which a probe reads (the library's
tests: library_test.py, logic_transfer_test.py, swept_offset_test.py,
input_recovery_test.py, comparator_cycles_test.py; and a block's tests of
the library's types on its fixtures)."""

from __future__ import annotations

from collections.abc import Sequence

from google.protobuf.message import Message

from ledare import runfiles as ledare_runfiles
from ledare import units
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inp
from ledare.sim import kernel
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import (
    bound_probes,
    fixture_view,
    simulation_result,
)
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.protocol import pack
from ledare.spec.preparation_pb2 import WorkflowState

_FIXTURE = "fixture"


def library_program(kind: str) -> str:
    """The runfiles path of the library type `kind`'s program."""
    return ledare_runfiles.own_path(f"ledare/spec/measurements/library/{kind}_program")


def _call(
    kind: str,
    testbench: Block,
    pdk: pdk_lib.Pdk,
    request: protocol_pb2.Request,
    *,
    probes: Sequence[str] = (),
    condition: Condition | None = None,
) -> protocol_pb2.Response:
    """The response of the program `kind`, a library type's name or a
    program's runfiles path, to `request`, of `testbench` as the
    fixture, with `plan` and `advance` responses compiled through the deck
    compiler."""
    path = kind if "/" in kind else library_program(kind)
    fixture = fixture_proto(testbench)
    view = fixture_view(fixture, pdk.descriptor, probes)
    requests = protocol_pb2.Requests(
        views={_FIXTURE: view},
        requests=[request],
    )
    responses = run(program(path), requests)
    if request.WhichOneof("call") in ("plan", "advance"):
        assert condition is not None
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=pdk.descriptor,
            fixtures={_FIXTURE: fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture=_FIXTURE,
                    condition=condition_proto(condition),
                )
            ],
        )
        responses = compile_responses(compile_inputs, responses)
    (response,) = responses.responses
    return response


def planned(
    kind: str,
    parameters: Message,
    testbench: Block,
    pdk: pdk_lib.Pdk,
    condition: Condition | None = None,
) -> protocol_pb2.Response:
    """The response of type `kind`'s program to a plan of an instance of
    `parameters` on `testbench`, at `condition`, the nominal one where it
    is None."""
    if condition is None:
        (condition,) = nominal.resolve(pdk)
    return _call(
        kind,
        testbench,
        pdk,
        protocol_pb2.Request(
            id="plan",
            parameters=pack(parameters),
            fixture=_FIXTURE,
            plan=protocol_pb2.Plan(),
        ),
        probes=bound_probes(parameters),
        condition=condition,
    )


def _simulated(
    planned: protocol_pb2.Planned,
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk,
) -> list[protocol_pb2.SimulationResult]:
    """The decoded results of `planned`'s simulations, the solver's, in their
    order."""
    ngspice, environment = _ngspice()
    return [
        simulation_result(
            simulation.session,
            kernel.execute(
                simulation.request,
                pdk_lib.models_root(pdk),
                ngspice,
                environment,
                timeout=60,
            ),
            fixture,
            pdk.descriptor,
            simulation.probes,
        )
        for simulation in planned.simulations
    ]


def _executed(
    kind: str,
    parameters: Message,
    testbench: Block,
    pdk: pdk_lib.Pdk,
    condition: Condition | None = None,
) -> tuple[WorkflowState, list[protocol_pb2.SimulationResult], protocol_pb2.Packed]:
    """Plans, simulates, advances and extracts an instance of type `kind`,
    returning the final state, simulation results and packed result."""
    if condition is None:
        (condition,) = nominal.resolve(pdk)
    probes = bound_probes(parameters)
    fixture = fixture_proto(testbench)
    plan = planned(kind, parameters, testbench, pdk, condition)
    assert plan.WhichOneof("outcome") == "planned", plan
    stage = plan.planned
    results = _simulated(stage, fixture, pdk)
    state = stage.state
    number = 1
    while stage.HasField("state"):
        advanced = _call(
            kind,
            testbench,
            pdk,
            protocol_pb2.Request(
                id=f"advance {number}",
                parameters=pack(parameters),
                fixture=_FIXTURE,
                advance=protocol_pb2.Advance(
                    state=stage.state,
                    results=results,
                    stage=number,
                ),
            ),
            probes=probes,
            condition=condition,
        )
        outcome = advanced.WhichOneof("outcome")
        assert outcome in ("planned", "done"), advanced
        if outcome == "done":
            state = advanced.done
            break
        stage = advanced.planned
        results = _simulated(stage, fixture, pdk)
        state = stage.state
        number += 1
    extracted = _call(
        kind,
        testbench,
        pdk,
        protocol_pb2.Request(
            id="extract",
            parameters=pack(parameters),
            fixture=_FIXTURE,
            extract=protocol_pb2.Extract(
                state=state if state.type_name else None, results=results
            ),
        ),
        probes=probes,
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    return state, results, extracted.result


def measured(
    kind: str,
    parameters: Message,
    testbench: Block,
    pdk: pdk_lib.Pdk,
    condition: Condition | None = None,
) -> protocol_pb2.Packed:
    """The result of an instance of type `kind`, a library type's name or a
    program's runfiles path, at `condition`, the nominal one where it is
    None: its program planning its simulations, the solver simulating them,
    of a search its program advancing from each stage's results until it
    ends, and its program extracting the result from the last stage's."""
    _, _, extracted = _executed(kind, parameters, testbench, pdk, condition)
    return extracted


def shown(
    kind: str,
    parameters: Message,
    testbench: Block,
    pdk: pdk_lib.Pdk,
    condition: Condition | None = None,
) -> tuple[protocol_pb2.Packed, Figure]:
    """An instance's extracted result and the figure that its type's program
    shows of it, as a spec view's actions call it."""
    state, results, extracted = _executed(kind, parameters, testbench, pdk, condition)
    response = _call(
        kind,
        testbench,
        pdk,
        protocol_pb2.Request(
            id="show",
            parameters=pack(parameters),
            fixture=_FIXTURE,
            show=protocol_pb2.Show(
                state=state if state.type_name else None,
                results=results,
                result=extracted,
            ),
        ),
        probes=bound_probes(parameters),
    )
    assert response.WhichOneof("outcome") == "figure", response
    return extracted, response.figure


def divider(pdk: pdk_lib.Pdk) -> Block:
    """Two equal resistors of `pdk`'s from `top` to `bottom`, `mid` between
    them: a block under test whose middle no port reaches, at half the
    top's voltage within a percent, as its resistors' bodies stand
    otherwise."""
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist = Netlist()
    netlist.add("R1", resistor, a="top", b="mid", body="bottom")
    netlist.add("R2", resistor, a="mid", b="bottom", body="bottom")
    return netlist.build("divider", [inp("top"), ground("bottom")])
