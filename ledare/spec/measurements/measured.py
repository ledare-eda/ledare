"""A library type's instance measured by its program on a fixture of a
test's own: planned, simulated by the solver with a PDK's models, and
extracted, each call given the PDK's descriptor, as the runner gives it;
and a block under test of a PDK's devices whose middle no port reaches,
which a probe reads (the library's tests: library_test.py,
swept_offset_test.py, input_recovery_test.py)."""

from __future__ import annotations

from collections.abc import Sequence

from google.protobuf.message import Message

from ledare import units
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inp
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.protocol import (
    condition_proto,
    fixture_proto,
    pack,
    simulation_result,
)

_FIXTURE = "fixture"


def _call(
    kind: str, testbench: Block, pdk: pdk_lib.Pdk, request: protocol_pb2.Request
) -> protocol_pb2.Response:
    """The response of type `kind`'s program to `request`, of `testbench`
    as the fixture."""
    (response,) = run(
        program(f"_main/ledare/spec/measurements/{kind}_program"),
        protocol_pb2.Requests(
            pdk=pdk.descriptor,
            fixtures={_FIXTURE: fixture_proto(testbench)},
            requests=[request],
        ),
    ).responses
    return response


def planned(
    kind: str, parameters: Message, testbench: Block, pdk: pdk_lib.Pdk
) -> protocol_pb2.Response:
    """The response of type `kind`'s program to a plan of an instance of
    `parameters` on `testbench`, at the nominal condition."""
    (condition,) = nominal.resolve(pdk)
    return _call(
        kind,
        testbench,
        pdk,
        protocol_pb2.Request(
            id="plan",
            parameters=pack(parameters),
            fixture=_FIXTURE,
            plan=protocol_pb2.Plan(condition=condition_proto(condition)),
        ),
    )


def measured(
    kind: str, parameters: Message, testbench: Block, pdk: pdk_lib.Pdk
) -> protocol_pb2.Packed:
    """The result of an instance of type `kind`, its program planning its
    simulations, the solver simulating them and its program extracting
    the result from theirs."""
    plan = planned(kind, parameters, testbench, pdk)
    assert plan.WhichOneof("outcome") == "planned", plan
    ngspice, environment = _ngspice()
    results: Sequence[protocol_pb2.SimulationResult] = [
        simulation_result(
            simulation.session,
            kernel.execute(
                simulation.request,
                pdk_lib.models_root(pdk),
                ngspice,
                environment,
                timeout=60,
            ),
        )
        for simulation in plan.planned.simulations
    ]
    extracted = _call(
        kind,
        testbench,
        pdk,
        protocol_pb2.Request(
            id="extract",
            parameters=pack(parameters),
            fixture=_FIXTURE,
            extract=protocol_pb2.Extract(results=results),
        ),
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    return extracted.result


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
