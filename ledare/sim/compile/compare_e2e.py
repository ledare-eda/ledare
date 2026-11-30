# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end pool comparison driver for `<name>_compile_comparison` targets
(proposals/measurement_api.md Steps 4f-2 and 4i).

Runs in two sequential phases so Python retains minimal RSS while `:compile`
runs on >1 GiB post-layout pools:

1. Spawns `//ledare/sim/compile:compare_responses pool --print-rust-digests`
   to compare `:compile` (Python) against `:compile_rust` (Rust CLI) across all
   rounds `0..=stages` and verify pool/manifest coverage, capturing the exact
   `(byte_len, sha256)` of every `:compile_rust` output stream.
2. Imports `ledare.spec.measurements.framework._compile` lazily and asserts
   that `_compile.compile_bytes` matches `:compile_rust` **byte-for-byte**
   (exact length and SHA-256) on every `(stage, type)` round `0..=stages`,
   passing `cell_devices=None` whenever `_compile.needs_cell_devices(plans)` is
   `False` and the PDK's `<pdk>_cell_devices.binpb` bytes when it is `True`.
"""

from __future__ import annotations

import argparse
import hashlib
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import arguments

_RUST_DIGEST_PREFIX = "RUST_DIGEST: "


def _resolve(rloc: str) -> str:
    rf = runfiles.Create()
    if rf is None:
        raise RuntimeError(f"Bazel runfiles unavailable while resolving {rloc!r}")
    found = rf.Rlocation(rloc)
    if not found:
        raise FileNotFoundError(f"runfile not found: {rloc!r}")
    return found


def _parse_kv(spec: str, flag: str) -> tuple[str, str]:
    key, sep, value = spec.partition("=")
    if not sep or not key or not value:
        raise ValueError(f"{flag}: expected <type>=<rlocationpath>, got {spec!r}")
    return key, _resolve(value)


def _parse_stage_kv(spec: str) -> tuple[int, str, str]:
    stage_s, sep1, rest = spec.partition("=")
    type_name, sep2, value = rest.partition("=")
    if not sep1 or not sep2 or not stage_s or not type_name or not value:
        raise ValueError(
            f"--plans: expected <stage>=<type>=<rlocationpath>, got {spec!r}"
        )
    return int(stage_s), type_name, _resolve(value)


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "End-to-end sequential :compile vs :compile_rust vs _compile "
            "extension pool comparison."
        )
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


def _parse_rust_digests(stdout: str) -> dict[tuple[int, str], tuple[int, str]]:
    digests: dict[tuple[int, str], tuple[int, str]] = {}
    for line in stdout.splitlines():
        if line.startswith(_RUST_DIGEST_PREFIX):
            parts = line[len(_RUST_DIGEST_PREFIX) :].split()
            if len(parts) != 4:
                raise RuntimeError(f"malformed RUST_DIGEST line: {line!r}")
            stage_s, type_name, len_s, sha256_hex = parts
            key = (int(stage_s), type_name)
            if key in digests:
                raise RuntimeError(f"duplicate RUST_DIGEST for {key!r}")
            digests[key] = (int(len_s), sha256_hex)
        else:
            print(line)
    return digests


def main(argv: Sequence[str] | None = None) -> None:
    parsed = arguments.parse(_build_parser(), sys.argv[1:] if argv is None else argv)
    binary = _resolve(parsed.compare_responses)
    compile_python = _resolve(parsed.compile_python)
    compile_rust = _resolve(parsed.compile_rust)
    cell_devices_path = _resolve(parsed.cell_devices)
    manifest = _resolve(parsed.manifest)

    inputs_by_type: dict[str, str] = {}
    plans_by_stage: dict[tuple[int, str], str] = {}
    final_plans_by_type: dict[str, str] = {}

    cmd = [
        binary,
        "pool",
        "--print-rust-digests",
        f"--compile-python={compile_python}",
        f"--compile-rust={compile_rust}",
        f"--cell-devices={cell_devices_path}",
        f"--manifest={manifest}",
        f"--stages={parsed.stages}",
    ]
    if parsed.empty_pool:
        cmd.append("--empty-pool")
    for t in parsed.expected_type:
        cmd.append(f"--expected-type={t}")
    for spec in parsed.inputs:
        t, path = _parse_kv(spec, "--inputs")
        inputs_by_type[t] = path
        cmd.append(f"--inputs={t}={path}")
    for spec in parsed.plans:
        stage, t, path = _parse_stage_kv(spec)
        plans_by_stage[(stage, t)] = path
        cmd.append(f"--plans={stage}={t}={path}")
    for spec in parsed.final_plans:
        t, path = _parse_kv(spec, "--final-plans")
        final_plans_by_type[t] = path
        cmd.append(f"--final-plans={t}={path}")

    completed = subprocess.run(cmd, stdout=subprocess.PIPE, text=True, check=False)
    if completed.returncode != 0:
        if completed.stdout:
            sys.stdout.write(completed.stdout)
        sys.exit(completed.returncode)

    rust_digests = _parse_rust_digests(completed.stdout)
    expected_keys = (
        set()
        if parsed.empty_pool
        else {
            (stage, t)
            for t in parsed.expected_type
            for stage in range(parsed.stages + 1)
        }
    )
    if set(rust_digests) != expected_keys:
        raise RuntimeError(
            f"RUST_DIGEST keys mismatch: expected={sorted(expected_keys)}, "
            f"got={sorted(rust_digests)}"
        )

    if parsed.empty_pool:
        print("EXT_SUMMARY: rounds=0 noise_rounds=0 non_noise_rounds=0 ext_bytes=0")
        return

    # Import `_compile` lazily after `compare_responses` (and Python `:compile`)
    # have exited so peak RSS stays bounded on >1 GiB post-layout pools.
    from ledare.spec.measurements.framework import _compile

    cell_devices_bytes = Path(cell_devices_path).read_bytes()
    rounds = 0
    noise_rounds = 0
    non_noise_rounds = 0
    total_ext_bytes = 0

    for type_name in parsed.expected_type:
        inputs_bytes = Path(inputs_by_type[type_name]).read_bytes()
        for stage in range(parsed.stages + 1):
            plans_path = (
                plans_by_stage[(stage, type_name)]
                if stage < parsed.stages
                else final_plans_by_type[type_name]
            )
            plans_bytes = Path(plans_path).read_bytes()
            needs_cd = _compile.needs_cell_devices(plans_bytes)
            ext_bytes = _compile.compile_bytes(
                inputs_bytes,
                plans_bytes,
                read_back="show",
                cell_devices=cell_devices_bytes if needs_cd else None,
                subset=stage > 0,
            )
            got_len = len(ext_bytes)
            got_sha = hashlib.sha256(ext_bytes).hexdigest()
            del ext_bytes
            exp_len, exp_sha = rust_digests[(stage, type_name)]
            if (got_len, got_sha) != (exp_len, exp_sha):
                raise RuntimeError(
                    f"{type_name}/r{stage}: _compile.compile_bytes differs from "
                    f":compile_rust: ext=(len={got_len}, sha256={got_sha}) != "
                    f"cli=(len={exp_len}, sha256={exp_sha})"
                )
            rounds += 1
            total_ext_bytes += got_len
            if needs_cd:
                noise_rounds += 1
            else:
                non_noise_rounds += 1

    print(
        f"EXT_SUMMARY: rounds={rounds} noise_rounds={noise_rounds} "
        f"non_noise_rounds={non_noise_rounds} ext_bytes={total_ext_bytes}"
    )


if __name__ == "__main__":
    main()
