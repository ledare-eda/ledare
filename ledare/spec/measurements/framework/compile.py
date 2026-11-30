# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The framework's deck compiler: compiles measurement types' plans into solver
requests (`PlannedSimulation`).

Called as a program by a spec pool's `LedareMeasurementCompile` action
(ledare/spec/simulation.bzl):

    compile --requests=<path> --plans=<path> --responses=<path> \
            --read-back=show --cell-devices=<path>

and in process (`compile_responses` / `compile_bytes`) by sweeps and standalone
callers (`ledare/spec/data_run.py`, `ledare/spec/measurements/framework/measured.py` and
tests).

For each response in `--plans`, in order:
- `planned`: joins the response to its request in `--requests` by id, compiles
  each plan in `Planned.plans` with `fixture_of`, `condition_of`,
  `simulation_of` and `planned`, and writes `Planned.simulations` (with
  `Planned.plans` unset and `Planned.state` preserved).
- `done` and `error`: passed through unchanged.

An error while compiling one call is recorded on that call's response alone,
deterministically (`portable_error`), leaving other calls unaffected; an
`OSError` or `MemoryError` fails the program so Bazel caches no response of it.
Invalid CLI inputs (such as an unknown `--read-back` source or an unreadable
`--cell-devices` file) also fail the program upfront.
"""

from __future__ import annotations

import argparse
import sys
import traceback
from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.sim import readback, simulator
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.protocol import (
    BuiltFixture,
    condition_of,
    fixture_of,
    planned,
    simulation_of,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    is_transient,
    portable_error,
)


class _CompileInputs:
    """The PDK and fixtures of a `Requests` file, decoded once per fixture name
    for the deck compiler."""

    def __init__(self, requests: protocol_pb2.Requests) -> None:
        self._fixtures = requests.fixtures
        self._descriptor: pdk_pb2.Pdk | None = (
            requests.pdk if requests.HasField("pdk") else None
        )
        self._pdk: Pdk | None = (
            Pdk(self._descriptor) if self._descriptor is not None else None
        )
        self._built: dict[str, BuiltFixture] = {}

    def fixture(self, name: str) -> BuiltFixture:
        if name not in self._built:
            if name not in self._fixtures:
                raise ProtocolError(f"the requests have no fixture {name!r}")
            self._built[name] = fixture_of(self._fixtures[name], self._descriptor)
        return self._built[name]

    def condition(self, message: protocol_pb2.Condition, call: str) -> Condition:
        if self._pdk is None:
            raise ProtocolError(f"{call} requests name no PDK")
        return condition_of(message, self._pdk)


def _paired(
    requests: protocol_pb2.Requests, plans: protocol_pb2.Responses
) -> list[tuple[protocol_pb2.Response, protocol_pb2.Request | None]]:
    """Pairs each response in `plans` with its matching request in `requests`,
    in `plans`'s order. Joins by unique request id; where a test sends repeated
    ids aligned 1:1 with `plans`, pairs positionally."""
    by_id: dict[str, protocol_pb2.Request] = {}
    duplicate: str | None = None
    for request in requests.requests:
        if request.id in by_id and duplicate is None:
            duplicate = request.id
        by_id[request.id] = request
    if duplicate is None:
        return [(response, by_id.get(response.id)) for response in plans.responses]
    if len(plans.responses) == len(requests.requests) and all(
        response.id == request.id
        for response, request in zip(plans.responses, requests.requests, strict=True)
    ):
        return list(zip(plans.responses, requests.requests, strict=True))
    raise ProtocolError(f"duplicate request id {duplicate!r}")


def _compile_response(
    response: protocol_pb2.Response,
    request: protocol_pb2.Request | None,
    inputs: _CompileInputs,
    source: readback.Source,
    cell_devices: Mapping[str, tuple[str, ...]] | None,
) -> protocol_pb2.Response:
    """Compiles a single response, passing `done` and `error` through unchanged
    and recording per-call compilation errors on the response."""
    outcome = response.WhichOneof("outcome")
    if outcome in ("error", "done"):
        copied = protocol_pb2.Response()
        copied.CopyFrom(response)
        return copied

    compiled = protocol_pb2.Response(id=response.id)
    try:
        if outcome != "planned":
            raise ProtocolError(
                f"response {response.id!r} has outcome {outcome or 'none'!r}, "
                "expected planned, done or error"
            )
        if request is None:
            raise ProtocolError(f"no request with id {response.id!r}")
        call = request.WhichOneof("call")
        match call:
            case "plan":
                condition_message = request.plan.condition
                call_label = "a plan's"
            case "advance":
                condition_message = request.advance.condition
                call_label = "an advance's"
            case _:
                raise ProtocolError(
                    f"request {request.id!r} is a {call or 'call of no kind'}, "
                    "not a plan or advance"
                )
        stage = response.planned
        if stage.simulations:
            raise ProtocolError("planned response already holds compiled simulations")
        if not stage.plans:
            raise ProtocolError("a stage must plan simulations")
        condition = inputs.condition(condition_message, call_label)
        fixture = inputs.fixture(request.fixture)
        compiled.planned.simulations.extend(
            planned(
                fixture,
                condition,
                simulation_of(plan),
                read_back=source,
                cell_devices=cell_devices,
            )
            for plan in stage.plans
        )
        if stage.HasField("state"):
            compiled.planned.state.CopyFrom(stage.state)
    except Exception as error:
        if is_transient(error):
            raise
        compiled.error = portable_error(traceback.format_exc())
    return compiled


def compile_responses(
    requests: protocol_pb2.Requests,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = readback.Shown.name,
    cell_devices: Mapping[str, tuple[str, ...]] | Path | None = None,
) -> protocol_pb2.Responses:
    """Compiles every planned response in `plans` against `requests` into
    `PlannedSimulation`s, using the explicitly named `read_back` source and
    optional `cell_devices` map or `.binpb` path."""
    source = readback.named(read_back)
    loaded_cell_devices = (
        simulator.load_cell_devices(cell_devices)
        if isinstance(cell_devices, Path)
        else cell_devices
    )
    inputs = _CompileInputs(requests)
    return protocol_pb2.Responses(
        responses=[
            _compile_response(response, request, inputs, source, loaded_cell_devices)
            for response, request in _paired(requests, plans)
        ]
    )


def compile_bytes(
    requests: bytes,
    plans: bytes,
    *,
    read_back: str = readback.Shown.name,
    cell_devices: Mapping[str, tuple[str, ...]] | Path | None = None,
) -> bytes:
    """Byte-in, byte-out deck compilation for CLI and in-process runners."""
    compiled = compile_responses(
        protocol_pb2.Requests.FromString(requests),
        protocol_pb2.Responses.FromString(plans),
        read_back=read_back,
        cell_devices=cell_devices,
    )
    return compiled.SerializeToString(deterministic=True)


def main(argv: Sequence[str] | None = None) -> None:
    """Compiles the plans in `--plans` using `--requests`, `--read-back` and
    `--cell-devices`, writing the compiled responses to `--responses`."""
    parser = argparse.ArgumentParser(
        description="Compile measurement type plans into solver requests."
    )
    parser.add_argument("--requests", type=Path, required=True)
    parser.add_argument("--plans", type=Path, required=True)
    parser.add_argument("--responses", type=Path, required=True)
    parser.add_argument("--read-back", dest="read_back", required=True)
    parser.add_argument("--cell-devices", dest="cell_devices", type=Path, required=True)
    arguments = parser.parse_args(sys.argv[1:] if argv is None else argv)
    compiled = compile_bytes(
        arguments.requests.read_bytes(),
        arguments.plans.read_bytes(),
        read_back=arguments.read_back,
        cell_devices=arguments.cell_devices,
    )
    arguments.responses.write_bytes(compiled)


if __name__ == "__main__":
    main()
