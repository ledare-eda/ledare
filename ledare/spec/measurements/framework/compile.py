# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The framework's deck compiler: compiles measurement types' plans into solver
requests (`PlannedSimulation`).

A spec pool's `LedareMeasurementCompile` action (ledare/spec/simulation.bzl)
runs the Rust `:compile_rust` in its place since step 4h of
proposals/measurement_api.md, to the byte; this program, with the same
arguments, remains for the `<name>_compile_comparison` tests that hold the two
equal:

    compile --inputs=<path> --plans=<path> --responses=<path> \
            --read-back=show --cell-devices=<path> [--subset]

and in process (`compile_responses` / `compile_bytes`) for direct unit tests;
sweeps and standalone callers (`ledare/spec/data_run.py` and
`ledare/spec/measurements/framework/measured.py`) use the Rust PyO3 extension
(`compile_rust.py` / `_compile`) since step 4i.

Before compiling, every response in `--plans` (including `done` and `error`
outcomes) is matched to a unique `CompileCall` in `--inputs` by call id, with
no duplicate ids in either file; in round 0 (without `--subset`), the response
ids and input ids must match 1:1, while in later rounds (`--subset`), the
responses may be a subset of round 0's inputs. Then, for each response in
`--plans`, in order:
- `planned`: compiles each plan in `Planned.plans` with `fixture_of`,
  `condition_of`, `simulation_of` and `planned`, and writes
  `Planned.simulations` (with `Planned.plans` unset and `Planned.state`
  preserved).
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
from ledare.sim.compile import compile_pb2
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
    """The PDK and fixtures of a `CompileInputs` file, decoded once per fixture
    name for the deck compiler."""

    def __init__(self, compile_inputs: protocol_pb2.CompileInputs) -> None:
        self._fixtures = compile_inputs.fixtures
        self._descriptor: pdk_pb2.Pdk | None = (
            compile_inputs.pdk if compile_inputs.HasField("pdk") else None
        )
        self._pdk: Pdk | None = (
            Pdk(self._descriptor) if self._descriptor is not None else None
        )
        self._built: dict[str, BuiltFixture] = {}

    def fixture(self, name: str) -> BuiltFixture:
        if name not in self._built:
            if name not in self._fixtures:
                raise ProtocolError(f"the compile inputs have no fixture {name!r}")
            self._built[name] = fixture_of(self._fixtures[name], self._descriptor)
        return self._built[name]

    def condition(self, message: compile_pb2.Condition) -> Condition:
        if self._pdk is None:
            raise ProtocolError("compile inputs name no PDK")
        return condition_of(message, self._pdk)


def _paired(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    subset: bool = False,
) -> list[tuple[protocol_pb2.Response, protocol_pb2.CompileCall]]:
    """Pairs each response in `plans` with its matching `CompileCall` in
    `compile_inputs`, in `plans`'s order. Refuses duplicate call ids in either
    file and any response id (including `done` or `error`) absent from
    `compile_inputs`. When `subset` is False (round 0), also refuses any
    unmatched surplus call in `compile_inputs`."""
    by_id: dict[str, protocol_pb2.CompileCall] = {}
    for call in compile_inputs.calls:
        if call.id in by_id:
            raise ProtocolError(f"duplicate compile input call id {call.id!r}")
        by_id[call.id] = call
    seen_responses: set[str] = set()
    pairs: list[tuple[protocol_pb2.Response, protocol_pb2.CompileCall]] = []
    for response in plans.responses:
        if response.id in seen_responses:
            raise ProtocolError(f"duplicate response id {response.id!r}")
        seen_responses.add(response.id)
        call = by_id.get(response.id)
        if call is None:
            raise ProtocolError(f"no compile input for response id {response.id!r}")
        pairs.append((response, call))
    if not subset:
        unmatched = [
            call.id for call in compile_inputs.calls if call.id not in seen_responses
        ]
        if unmatched:
            listed = ", ".join(repr(call_id) for call_id in unmatched)
            raise ProtocolError(f"compile inputs have unmatched call id(s): {listed}")
    return pairs


def _compile_response(
    response: protocol_pb2.Response,
    call: protocol_pb2.CompileCall,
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
        if not call.HasField("condition"):
            raise ProtocolError(f"call {call.id!r} has no condition")
        stage = response.planned
        if stage.simulations:
            raise ProtocolError("planned response already holds compiled simulations")
        if not stage.plans:
            raise ProtocolError("a stage must plan simulations")
        condition = inputs.condition(call.condition)
        fixture = inputs.fixture(call.fixture)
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
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = readback.Shown.name,
    cell_devices: Mapping[str, tuple[str, ...]] | Path | None = None,
    subset: bool = False,
) -> protocol_pb2.Responses:
    """Compiles every planned response in `plans` against `compile_inputs` into
    `PlannedSimulation`s, using the explicitly named `read_back` source and
    optional `cell_devices` map or `.binpb` path. Set `subset=True` for later
    rounds where `plans` holds a subset of round 0's `compile_inputs`."""
    source = readback.named(read_back)
    loaded_cell_devices = (
        simulator.load_cell_devices(cell_devices)
        if isinstance(cell_devices, Path)
        else cell_devices
    )
    pairs = _paired(compile_inputs, plans, subset=subset)
    inputs = _CompileInputs(compile_inputs)
    return protocol_pb2.Responses(
        responses=[
            _compile_response(response, call, inputs, source, loaded_cell_devices)
            for response, call in pairs
        ]
    )


def compile_bytes(
    compile_inputs: bytes,
    plans: bytes,
    *,
    read_back: str = readback.Shown.name,
    cell_devices: Mapping[str, tuple[str, ...]] | Path | None = None,
    subset: bool = False,
) -> bytes:
    """Byte-in, byte-out deck compilation for CLI and in-process runners."""
    compiled = compile_responses(
        protocol_pb2.CompileInputs.FromString(compile_inputs),
        protocol_pb2.Responses.FromString(plans),
        read_back=read_back,
        cell_devices=cell_devices,
        subset=subset,
    )
    return compiled.SerializeToString(deterministic=True)


def main(argv: Sequence[str] | None = None) -> None:
    """Compiles the plans in `--plans` using `--inputs`, `--read-back` and
    `--cell-devices`, writing the compiled responses to `--responses`."""
    parser = argparse.ArgumentParser(
        description="Compile measurement type plans into solver requests."
    )
    parser.add_argument("--inputs", type=Path, required=True)
    parser.add_argument("--plans", type=Path, required=True)
    parser.add_argument("--responses", type=Path, required=True)
    parser.add_argument("--read-back", dest="read_back", required=True)
    parser.add_argument("--cell-devices", dest="cell_devices", type=Path, required=True)
    parser.add_argument(
        "--subset",
        action="store_true",
        help="Allow --plans to contain a subset of --inputs' calls (rounds after round 0).",
    )
    arguments = parser.parse_args(sys.argv[1:] if argv is None else argv)
    try:
        compiled = compile_bytes(
            arguments.inputs.read_bytes(),
            arguments.plans.read_bytes(),
            read_back=arguments.read_back,
            cell_devices=arguments.cell_devices,
            subset=arguments.subset,
        )
    except ProtocolError as error:
        print(f"compile: {error}", file=sys.stderr)
        raise SystemExit(1) from None
    arguments.responses.write_bytes(compiled)


if __name__ == "__main__":
    main()
