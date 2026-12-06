# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes what a sign-off check's test fixture's pools are planned of, as a
build's action (fixture_pools.bzl's `_signoff_fixture`): of the case
`--case` of the module `--module`'s `POOLS`, on the PDK `--pdk`, its block
under test's circuit, its parameters and its use's requirements, each
message's bytes as a block's actions are given them, and, of a symmetry
check's fixture, its extraction's typed result and what it takes of Ledare's
estimates of a mismatch, which is none declined or overridden. Its spec of
data's hooks are a build's target, `--spec-file`, which it holds the case's
spec's class to, so that the BUILD file and the module name one spec.

A fixture's pools are then planned, simulated and read by the pool rules
that a block's are (fixture_pools.bzl; proposals/done/bazel_sweeps.md, the
lead's decision 10). Its program is an action's, so it holds no test's
judging code (`no_judging_test` of each package's generator)."""

from __future__ import annotations

import argparse
import importlib
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from ledare import taken_estimates
from ledare.circuit import extraction_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.spec import data_spec, data_spec_pb2
from ledare.spec.spec import Spec


@dataclass(frozen=True)
class Pool:
    """A fixture's pools' case: its block's spec on a PDK, an instance of a
    spec of data's class, and, of a symmetry check's fixture, its
    extraction's typed result on a PDK, given Magic's path where the BUILD
    file gives it Magic (`magic` of `signoff_fixture_symmetry`)."""

    spec: Callable[[pdk_lib.Pdk], Spec[Any, Any]]
    extraction: (
        Callable[[pdk_lib.Pdk, Path | None], extraction_pb2.Extraction] | None
    ) = None


def written(
    pool: Pool,
    pdk: pdk_lib.Pdk,
    spec_file: Path,
    outputs: dict[str, Path],
    magic: Path | None = None,
) -> None:
    """Writes `pool`'s files on `pdk` into `outputs`, by their names:
    `circuit`, `parameters` and `requirements`, and, of a symmetry check's
    fixture, `extraction` and `taken_estimates`. Raises ValueError where its
    spec's class isn't the spec of data in `spec_file`, or of a spec of
    another PDK, or where it is asked for an extraction that it hasn't, or
    not asked for one that it has."""
    spec = pool.spec(pdk)
    if spec.pdk.name != pdk.name:
        raise ValueError(f"the case's spec is on {spec.pdk.name}, not on {pdk.name}")
    found = data_spec.data_of(type(spec))
    given = data_spec_pb2.DataSpec.FromString(spec_file.read_bytes())
    if found != given:
        raise ValueError(
            f"the case's spec is {type(spec).__name__}, not the spec of data "
            f"in {spec_file}"
        )
    symmetric = "extraction" in outputs
    if symmetric != (pool.extraction is not None):
        raise ValueError(
            "the case has an extraction, which the BUILD file doesn't ask for"
            if pool.extraction is not None
            else "the BUILD file asks for an extraction, which the case hasn't"
        )
    outputs["circuit"].write_bytes(spec.dut.package.SerializeToString())
    outputs["parameters"].write_bytes(
        spec.parameters.SerializeToString(deterministic=True)
    )
    outputs["requirements"].write_bytes(
        spec.requirements.SerializeToString(deterministic=True)
    )
    if pool.extraction is not None:
        outputs["extraction"].write_bytes(
            pool.extraction(pdk, magic).SerializeToString(deterministic=True)
        )
        outputs["taken_estimates"].write_bytes(
            taken_estimates.message([], {}).SerializeToString(deterministic=True)
        )


def main(argv: Sequence[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--module", required=True, help="the module of `POOLS`")
    parser.add_argument("--case", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--spec-file", required=True, type=Path)
    parser.add_argument("--magic", type=Path)
    for name in ("circuit", "parameters", "requirements"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    for name in ("extraction", "taken-estimates"):
        parser.add_argument(f"--{name}", type=Path)
    known = parser.parse_args(argv)
    pools = importlib.import_module(known.module).POOLS
    if known.case not in pools:
        parser.error(f"{known.module} has no case {known.case}: {', '.join(pools)}")
    outputs = {
        name: getattr(known, name)
        for name in (
            "circuit",
            "parameters",
            "requirements",
            "extraction",
            "taken_estimates",
        )
        if getattr(known, name) is not None
    }
    if ("extraction" in outputs) != ("taken_estimates" in outputs):
        parser.error("--extraction and --taken-estimates go together")
    written(
        pools[known.case],
        pdk_testing.load(known.pdk),
        known.spec_file,
        outputs,
        known.magic,
    )


if __name__ == "__main__":
    main()
