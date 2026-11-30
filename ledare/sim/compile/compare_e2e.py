# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Thin runfiles launcher for `<name>_compile_comparison` targets
(proposals/measurement_api.md Step 4f-2).

Reads `@<argsfile>` via `ledare.arguments`, resolves every runfile path to a
real filesystem path, and replaces this process (`os.execv`) with the Rust
`//ledare/sim/compile:compare_responses` binary in `pool` mode so Python
retains zero RSS while `:compile`, `:compile_rust`, and `compare_responses` run
sequentially.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence

from python.runfiles import runfiles

from ledare import arguments


def _resolve(rloc: str) -> str:
    rf = runfiles.Create()
    if rf is None:
        raise RuntimeError(f"Bazel runfiles unavailable while resolving {rloc!r}")
    found = rf.Rlocation(rloc)
    if not found:
        raise FileNotFoundError(f"runfile not found: {rloc!r}")
    return found


def _resolve_kv(spec: str, flag: str) -> str:
    key, sep, value = spec.partition("=")
    if not sep or not key or not value:
        raise ValueError(f"{flag}: expected <type>=<rlocationpath>, got {spec!r}")
    return f"{key}={_resolve(value)}"


def _resolve_stage_kv(spec: str) -> str:
    stage, sep1, rest = spec.partition("=")
    type_name, sep2, value = rest.partition("=")
    if not sep1 or not sep2 or not stage or not type_name or not value:
        raise ValueError(
            f"--plans: expected <stage>=<type>=<rlocationpath>, got {spec!r}"
        )
    return f"{stage}={type_name}={_resolve(value)}"


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="End-to-end sequential :compile vs :compile_rust pool comparison."
    )
    parser.add_argument("--compare-responses", required=True)
    parser.add_argument("--compile-python", required=True)
    parser.add_argument("--compile-rust", required=True)
    parser.add_argument("--cell-devices", required=True)
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--stages", type=int, required=True)
    parser.add_argument("--empty-pool", action="store_true", default=False)
    parser.add_argument("--expected-type", action="append", default=[])
    parser.add_argument("--inputs", action="append", default=[])
    parser.add_argument("--plans", action="append", default=[])
    parser.add_argument("--final-plans", action="append", default=[])
    return parser


def main(argv: Sequence[str] | None = None) -> None:
    parsed = arguments.parse(_build_parser(), sys.argv[1:] if argv is None else argv)
    binary = _resolve(parsed.compare_responses)
    cmd = [
        binary,
        "pool",
        f"--compile-python={_resolve(parsed.compile_python)}",
        f"--compile-rust={_resolve(parsed.compile_rust)}",
        f"--cell-devices={_resolve(parsed.cell_devices)}",
        f"--manifest={_resolve(parsed.manifest)}",
        f"--stages={parsed.stages}",
    ]
    if parsed.empty_pool:
        cmd.append("--empty-pool")
    for t in parsed.expected_type:
        cmd.append(f"--expected-type={t}")
    for spec in parsed.inputs:
        cmd.append(f"--inputs={_resolve_kv(spec, '--inputs')}")
    for spec in parsed.plans:
        cmd.append(f"--plans={_resolve_stage_kv(spec)}")
    for spec in parsed.final_plans:
        cmd.append(f"--final-plans={_resolve_kv(spec, '--final-plans')}")
    os.execv(binary, cmd)


if __name__ == "__main__":
    main()
