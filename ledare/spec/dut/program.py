# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Subprocess interface to `//ledare/spec/dut:block_under_test` from runfiles.

Python callers outside the ordinary spec checks (custom `dut_module` checks,
benches' `bench_calls.py` scripts, and tests) write their inputs to files and
invoke the shared Rust binary `//ledare/spec/dut:block_under_test` as a
subprocess from runfiles, matching how `ScriptGenerator` runs the schematic
programs (docs/proposals/done/block_under_test_in_rust.md, decision 5).
"""

from __future__ import annotations

import functools
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.descriptor_set import descriptor_set
from ledare.layout import cell_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec.dut import dut_pb2

_BINARY = own_path("ledare/spec/dut/block_under_test")


@functools.cache
def _binary_and_env() -> tuple[str, dict[str, str]]:
    """The path to `block_under_test` in the runfiles and the runfiles
    environment variables to pass to it."""
    files = runfiles.Create()
    located = files.Rlocation(_BINARY) if files is not None else None
    if located is None or not Path(located).exists():
        raise RuntimeError(
            f"cannot find {_BINARY} in the runfiles; depend on //ledare/spec/dut:program"
        )
    env_vars = files.EnvVars() if files is not None else {}
    return located, dict(env_vars)


def run(argv: Sequence[str]) -> int:
    """Runs `//ledare/spec/dut:block_under_test` on `argv`, forwarding its
    stderr on failure and returning its exit status."""
    binary, rf_env = _binary_and_env()
    completed = subprocess.run(
        [binary, *argv],
        capture_output=True,
        check=False,
        env={**os.environ, **rf_env},
    )
    if completed.stderr:
        sys.stderr.write(completed.stderr.decode("utf-8", errors="replace"))
    if completed.stdout:
        sys.stdout.write(completed.stdout.decode("utf-8", errors="replace"))
    return completed.returncode


def block_under_test(
    *,
    label: str,
    parameters: Message,
    requirements: Message,
    pdk: pdk_lib.Pdk,
    schematic: circuit_pb2.Package | Block,
    dut: circuit_pb2.Package | Block | None = None,
    lvs: lvs_report_pb2.LvsReport | None = None,
    extraction: extraction_pb2.Extraction | None = None,
    cells: Path | cell_pb2.Library | None = None,
    area: bool = True,
    coupling: bool = False,
    cases: bool = False,
    mismatch_estimates: Sequence[str] = (),
    stress_estimates: Sequence[str] = (),
    taken_estimates: Sequence[Path] = (),
    stress_scale: float | None = None,
    process_data: Path | None = None,
) -> dut_pb2.BlockUnderTest:
    """Builds `dut_pb2.BlockUnderTest` by writing inputs to a temporary
    directory and running `//ledare/spec/dut:block_under_test`.

    When `dut` is a `Block` with `dut.stress_scale` set and neither
    `stress_scale` nor `stress_estimates` is supplied, its recorded stress
    scale is passed via `--stress-scale`."""
    if extraction is not None and dut is not None:
        raise ValueError("pass at most one of `extraction` and `dut`")
    if (extraction is None) != (lvs is None):
        raise ValueError("`extraction` and `lvs` go together")
    schematic_pkg = schematic.package if isinstance(schematic, Block) else schematic
    dut_pkg: circuit_pb2.Package | None = None
    attach_schematic = False
    if dut is not None:
        if isinstance(dut, Block):
            dut_pkg = dut.package
            attach_schematic = dut.schematic is not None
            if (
                stress_scale is None
                and not stress_estimates
                and dut.stress_scale is not None
            ):
                stress_scale = dut.stress_scale
        else:
            dut_pkg = dut

    params_desc = parameters.DESCRIPTOR
    reqs_desc = requirements.DESCRIPTOR
    assert params_desc is not None and reqs_desc is not None

    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        manifest_path = directory / "pdk_manifest.binpb"
        manifest_path.write_bytes(
            pdk_lib.manifest_of(pdk).SerializeToString(deterministic=True)
        )
        circuit_path = directory / "circuit.binpb"
        circuit_path.write_bytes(schematic_pkg.SerializeToString(deterministic=True))
        params_path = directory / "parameters.binpb"
        params_path.write_bytes(parameters.SerializeToString(deterministic=True))
        reqs_path = directory / "requirements.binpb"
        reqs_path.write_bytes(requirements.SerializeToString(deterministic=True))
        descriptors_path = directory / "descriptors.binpb"
        descriptors_path.write_bytes(descriptor_set(params_desc, reqs_desc))
        out_path = directory / "block_under_test.binpb"

        argv: list[str] = [
            f"--circuit={circuit_path}",
            f"--pdk-manifest={manifest_path}",
            f"--block={label}",
            f"--parameters-file={params_path}",
            f"--parameters-type={params_desc.full_name}",
            f"--requirements-file={reqs_path}",
            f"--requirements-type={reqs_desc.full_name}",
            f"--descriptors={descriptors_path}",
            f"--out={out_path}",
        ]
        for name in sorted(mismatch_estimates):
            argv.append(f"--mismatch-estimate={name}")
        for name in sorted(stress_estimates):
            argv.append(f"--stress-estimate={name}")
        for path in taken_estimates:
            argv.append(f"--taken-estimates={path}")

        if extraction is not None:
            ext_path = directory / "extraction.binpb"
            ext_path.write_bytes(extraction.SerializeToString(deterministic=True))
            argv.append(f"--extraction={ext_path}")
        elif dut_pkg is not None and (
            dut_pkg != schematic_pkg or stress_scale is not None or attach_schematic
        ):
            dut_path = directory / "dut_circuit.binpb"
            dut_path.write_bytes(dut_pkg.SerializeToString(deterministic=True))
            argv.append(f"--dut-circuit={dut_path}")
            if attach_schematic:
                argv.append("--attach-schematic")

        if lvs is not None:
            lvs_path = directory / "lvs.binpb"
            lvs_path.write_bytes(lvs.SerializeToString(deterministic=True))
            argv.append(f"--lvs={lvs_path}")

        if stress_scale is not None:
            argv.append(f"--stress-scale={stress_scale!r}")

        if isinstance(cells, Path):
            argv.append(f"--cells={cells}")
        elif cells is not None:
            cells_path = directory / "cells.binpb"
            cells_path.write_bytes(cells.SerializeToString(deterministic=True))
            argv.append(f"--cells={cells_path}")

        if process_data is not None:
            argv.append(f"--process-data={process_data}")

        if not cases:
            argv.append("--no-cases")
        if not coupling:
            argv.append("--no-coupling")
        if not area:
            argv.append("--no-area")

        binary, rf_env = _binary_and_env()
        completed = subprocess.run(
            [binary, *argv],
            capture_output=True,
            check=False,
            env={**os.environ, **rf_env},
        )
        if completed.returncode != 0:
            detail = completed.stderr.decode("utf-8", errors="replace").strip()
            raise RuntimeError(
                detail or f"block_under_test failed ({completed.returncode})"
            )
        return dut_pb2.BlockUnderTest.FromString(out_path.read_bytes())
