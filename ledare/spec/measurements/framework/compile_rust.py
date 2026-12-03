# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-process Python interface to the Rust deck compiler (`_compile`,
`compile_extension.rs`, built on `//ledare/sim/compile`), used by `data_run.py`,
`measured.py`, and tests (proposals/done/measurement_api.md Step 4i).

When `cell_devices` is omitted (`None`), this wrapper checks
`_compile.needs_cell_devices(plans)` first and only resolves
`ledare/pdk/<pdk>_cell_devices.binpb` from Ledare's Bazel runfiles when a planned
simulation actually contains a `Noise` analysis, a lazy `cell_devices`
lookup, so non-Noise callers never require
`//ledare/pdk:cell_devices` in their runfiles.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import cell_devices_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import _compile
from ledare.spec.measurements.protocol import ProtocolError

_DEFAULT_READ_BACK = "show"

CellDevicesInput = (
    Mapping[str, Sequence[str]] | cell_devices_pb2.CellDevices | Path | bytes | None
)


def _cell_devices_bytes_from_runfiles(pdk_name: str) -> bytes:
    """Loads `ledare/pdk/<pdk_name>_cell_devices.binpb` from Ledare's Bazel
    runfiles; raises `FileNotFoundError` if absent."""
    files = runfiles.Create()
    found = (
        files.Rlocation(
            ledare_runfiles.own_path(f"ledare/pdk/{pdk_name}_cell_devices.binpb")
        )
        if files is not None
        else None
    )
    if found is None or not Path(found).exists():
        raise FileNotFoundError(
            f"{pdk_name} has no file of the devices of its subcircuit cells in the "
            "runfiles; depend on //ledare/pdk:cell_devices"
        )
    return Path(found).read_bytes()


def _serialize_cell_devices(
    cell_devices: CellDevicesInput,
    compile_inputs: bytes,
    plans: bytes,
    pdk: pdk_lib.Pdk | None = None,
) -> bytes | None:
    """Converts an explicit `cell_devices` argument to serialized
    `ledare.CellDevices` bytes, or lazily loads the PDK's runfile when
    `cell_devices` is `None` and `plans` contains a `Noise` analysis."""
    if cell_devices is None:
        if not _compile.needs_cell_devices(plans):
            return None
        if pdk is not None and pdk._manifest is not None:
            return pdk_lib.cell_devices_path(pdk).read_bytes()
        name = _compile.pdk_name(compile_inputs)
        if name is None:
            return None
        return _cell_devices_bytes_from_runfiles(name)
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
    subset: bool = False,
) -> bytes:
    """Byte-in, byte-out Rust deck compilation for in-process runners.

    Resolves `<pdk>_cell_devices.binpb` from Bazel runfiles (or `pdk`'s
    manifest when provided) only when `cell_devices` is `None` and `plans`
    contains a `Noise` analysis. Raises `ProtocolError` on invalid
    `read_back`, undecodable protobufs, or call-id pairing failures, and
    `FileNotFoundError` if a required `cell_devices` file is missing.
    """
    try:
        cell_devices_bytes = _serialize_cell_devices(
            cell_devices, compile_inputs, plans, pdk=pdk
        )
        return _compile.compile_bytes(
            compile_inputs,
            plans,
            read_back=read_back,
            cell_devices=cell_devices_bytes,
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
        subset=subset,
    )
    return protocol_pb2.Responses.FromString(compiled)
