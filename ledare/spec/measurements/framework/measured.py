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
the library's types on its fixtures).

And a test's own simulations of a testbench, without a type: compiled by
the deck compiler at a condition (`compiled`), simulated by the solver
(`simulated`), and of one simulation, its analyses read as a type reads
them (`analysed`), as the PDKs' conformance tests and Ledare's tests of
what ngspice makes of a deck simulate theirs.

What it reads in this process names its plots and reads their vectors of
memory, held of the sessions' files before they were removed
(`sessions.simulated`); what a type's program reads names its plots among
directories that the framework keeps for as long as the process lives
(`decode.Kept`, `sessions.kept`), which each call gives the program."""

from __future__ import annotations

import functools
from collections.abc import Sequence

from google.protobuf.message import Message

from ledare import runfiles as ledare_runfiles
from ledare import units
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inp
from ledare.sim import kernel
from ledare.sim.compile import compile_pb2
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure
from ledare.spec.measurements.framework import sessions
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import Kept, bound_probes, fixture_view
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto
from ledare.spec.measurements.framework.sessions import Execute
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.measurement_type import Analysis, Result, Simulation
from ledare.spec.measurements.protocol import (
    ProtocolError,
    pack,
    simulation_proto,
)
from ledare.spec.preparation_pb2 import WorkflowState

_FIXTURE = "fixture"


@functools.cache
def _kept() -> Kept:
    """The directories that this process's programs read the results of its
    instances' sessions of, which it keeps until it exits (`Kept`)."""
    return Kept(prefix="ledare-measured-")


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
    compiler; its results, which name their plots among this process's kept
    directories (`_kept`), read of them."""
    path = kind if "/" in kind else library_program(kind)
    fixture = fixture_proto(testbench)
    view = fixture_view(fixture, pdk, probes)
    requests = protocol_pb2.Requests(
        views={_FIXTURE: view},
        requests=[request],
    )
    kept = _kept()
    responses = run(
        program(path),
        requests,
        results=[kept.results],
        mismatch_results=[kept.mismatch],
    )
    if request.WhichOneof("call") in ("plan", "advance"):
        assert condition is not None
        responses = compile_responses(
            _compile_inputs(fixture, pdk, request.id, condition),
            responses,
            pdk=pdk,
        )
    (response,) = responses.responses
    return response


def _compile_inputs(
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk,
    call: str,
    condition: Condition,
    session_seeds: Sequence[int] = (),
) -> protocol_pb2.CompileInputs:
    """What the deck compiler compiles the call `call`'s plans with: `pdk`'s
    descriptor, `fixture`, and `condition`, of a Monte Carlo sample in the
    session of `session_seeds` where they are given, and otherwise in the
    session of the PDK's size that holds it."""
    message = condition_proto(condition)
    message.session_seeds.extend(session_seeds)
    return protocol_pb2.CompileInputs(
        pdk=pdk.descriptor,
        fixtures={_FIXTURE: fixture},
        calls=[protocol_pb2.CompileCall(id=call, fixture=_FIXTURE, condition=message)],
    )


def compiled(
    fixture: compile_pb2.Fixture,
    simulations: Sequence[compile_pb2.Simulation],
    condition: Condition,
    *,
    session_seeds: Sequence[int] = (),
) -> list[protocol_pb2.PlannedSimulation]:
    """`simulations` of `fixture` at `condition`, on its PDK, compiled by
    the deck compiler as a type's plan is: each one's request, and what its
    session's plan records of it, in their order; of a Monte Carlo sample,
    in the session of `session_seeds` where they are given, as the symmetry
    calibration's planner gives its samples'. Raises ProtocolError with the
    deck compiler's words where it refuses them, as a noise analysis of a
    resistor whose models don't give its thermal noise."""
    call = "compiled"
    plans = protocol_pb2.Responses(
        responses=[
            protocol_pb2.Response(
                id=call, planned=protocol_pb2.Planned(plans=simulations)
            )
        ]
    )
    (response,) = compile_responses(
        _compile_inputs(fixture, condition.pdk, call, condition, session_seeds),
        plans,
        pdk=condition.pdk,
    ).responses
    if response.WhichOneof("outcome") == "error":
        raise ProtocolError(response.error)
    return list(response.planned.simulations)


def simulated(
    planned: Sequence[protocol_pb2.PlannedSimulation],
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk,
    *,
    execute: Execute = kernel.execute,
    timeout: int = 60,
) -> sessions.Simulated:
    """The decoded results of `planned`'s simulations, of `fixture` on
    `pdk`, the solver's, in their order, and the vectors that they name, as
    a script's call's are (`sessions.simulated`), each within `timeout`
    seconds, which `Simulated.read` reads as a type reads them."""
    return sessions.simulated(
        planned,
        fixture,
        pdk,
        fixture.testbench.top,
        execute=execute,
        timeout=timeout,
    )


def analysed(
    testbench: Block,
    analyses: Sequence[Analysis],
    condition: Condition,
    *,
    probes: Sequence[str] = (),
    execute: Execute = kernel.execute,
    timeout: int = 60,
) -> tuple[Result, ...]:
    """Each of `analyses`, the API's, of `testbench` at `condition`, in one
    simulation that saves `probes`: compiled (`compiled`), simulated
    (`simulated`), and read as a type reads its results."""
    fixture = fixture_proto(testbench)
    planned = compiled(
        fixture,
        [simulation_proto(Simulation(analyses=tuple(analyses), probes=tuple(probes)))],
        condition,
    )
    found = simulated(planned, fixture, condition.pdk, execute=execute, timeout=timeout)
    (session,) = found.read().sessions
    return session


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

    def stage_results(
        planned: Sequence[protocol_pb2.PlannedSimulation],
    ) -> list[protocol_pb2.SimulationResult]:
        """The decoded results of a stage's `planned` simulations, naming
        their plots among the directories that its program reads."""
        return sessions.kept(
            planned,
            fixture,
            pdk,
            fixture.testbench.top,
            execute=kernel.execute,
            timeout=60,
            into=_kept(),
        )

    plan = planned(kind, parameters, testbench, pdk, condition)
    assert plan.WhichOneof("outcome") == "planned", plan
    stage = plan.planned
    results = stage_results(stage.simulations)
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
        results = stage_results(stage.simulations)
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
