# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-process Python interface to the Rust deck compiler, the ngspice
simulator's (`_compile`, `compile_extension.rs`, in
`//ledare/toolbox/ngspice/compile`), used by `data_run.py`, `measured.py`, and
tests (proposals/done/measurement_api.md Step 4i).

When `cell_devices` is omitted (`None`), this wrapper checks
`_compile.needs_cell_devices(plans)` first and only resolves `cell_devices`
from `pdk`'s manifest when a planned simulation actually contains a `Noise`
analysis, so non-Noise callers never require `cell_devices` in their runfiles.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare.pdk import cell_devices_pb2, simulation_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulation as simulation_lib
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.protocol import ProtocolError
from ledare.toolbox.ngspice.compile import _compile

_DEFAULT_READ_BACK = "show"

CellDevicesInput = (
    Mapping[str, Sequence[str]] | cell_devices_pb2.CellDevices | Path | bytes | None
)


def _serialize_cell_devices(
    cell_devices: CellDevicesInput,
    compile_inputs: bytes,
    plans: bytes,
    pdk: pdk_lib.Pdk | None = None,
) -> bytes | None:
    """Converts an explicit `cell_devices` argument to serialized
    `ledare.CellDevices` bytes, or lazily loads `pdk`'s `cell_devices` from
    its manifest when `cell_devices` is `None` and `plans` contains a `Noise`
    analysis."""
    if cell_devices is None:
        if not _compile.needs_cell_devices(plans):
            return None
        if pdk is not None:
            return pdk_lib.cell_devices_path(pdk).read_bytes()
        name = _compile.pdk_name(compile_inputs)
        if name is None:
            return None
        raise FileNotFoundError(
            f"{name} has no cell_devices given; pass cell_devices or pdk loaded from a manifest"
        )
    if isinstance(cell_devices, bytes):
        return cell_devices
    if isinstance(cell_devices, Path):
        return cell_devices.read_bytes()
    if isinstance(cell_devices, cell_devices_pb2.CellDevices):
        return cell_devices.SerializeToString(deterministic=True)
    message = cell_devices_pb2.CellDevices(
        cells=[
            cell_devices_pb2.SubcircuitDevices(cell=cell, devices=list(devices))
            for cell, devices in sorted(cell_devices.items())
        ]
    )
    return message.SerializeToString(deterministic=True)


def compile_bytes(
    compile_inputs: bytes,
    plans: bytes,
    *,
    read_back: str = _DEFAULT_READ_BACK,
    cell_devices: CellDevicesInput = None,
    pdk: pdk_lib.Pdk | None = None,
    simulation: simulation_pb2.Simulation | None = None,
    subset: bool = False,
) -> bytes:
    """Byte-in, byte-out Rust deck compilation for in-process runners.

    Resolves `<pdk>_cell_devices.binpb` from Bazel runfiles (or `pdk`'s
    manifest when provided) only when `cell_devices` is `None` and `plans`
    contains a `Noise` analysis. Compiles on `simulation`, the PDK's
    simulator's configuration, else `pdk`'s (`simulation.simulation_of`), which
    the compiler takes beside the compile inputs' descriptor. Raises
    `ProtocolError` on invalid `read_back`, undecodable protobufs, call-id
    pairing failures, or compile inputs that name a PDK without a
    configuration, and `FileNotFoundError` if a required `cell_devices`
    file is missing.
    """
    if simulation is None and pdk is not None:
        simulation = simulation_lib.simulation_of(pdk)
    try:
        cell_devices_bytes = _serialize_cell_devices(
            cell_devices, compile_inputs, plans, pdk=pdk
        )
        return _compile.compile_bytes(
            compile_inputs,
            plans,
            read_back=read_back,
            cell_devices=cell_devices_bytes,
            simulation=(
                simulation.SerializeToString(deterministic=True)
                if simulation is not None
                else None
            ),
            subset=subset,
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None


def compile_responses(
    compile_inputs: protocol_pb2.CompileInputs,
    plans: protocol_pb2.Responses,
    *,
    read_back: str = _DEFAULT_READ_BACK,
    cell_devices: CellDevicesInput = None,
    pdk: pdk_lib.Pdk | None = None,
    simulation: simulation_pb2.Simulation | None = None,
    subset: bool = False,
) -> protocol_pb2.Responses:
    """Compiles every planned response in `plans` against `compile_inputs` into
    `PlannedSimulation`s through the Rust `_compile` extension."""
    compiled = compile_bytes(
        compile_inputs.SerializeToString(deterministic=True),
        plans.SerializeToString(deterministic=True),
        read_back=read_back,
        cell_devices=cell_devices,
        pdk=pdk,
        simulation=simulation,
        subset=subset,
    )
    return protocol_pb2.Responses.FromString(compiled)
