# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Repo-only measurement harness for the v6 klu_refine study.

Reproduces the repository-contained measurements without touching any private
downstream decks:
  - known: linear floating chains, floating resistor meshes, and the 14-point
    two-PMOS grid against an independent stock forced-source bisection
    reference.
  - repo:  all post-layout and sign-off (`electromigration`, `hot_carriers`,
    `symmetry`) SessionRequest `.binpb` files named by built merged
    `stage_<n>.binpb` plans under `bazel-bin/blocks/` (including mismatch by
    default; fails if discovery is empty), comparing `--baseline` (or `off`)
    against quiet `apply` (with `--kcl=off|on`). Reports failures, missing
    expected outputs, `no_operating_point` plots, true raw-byte parity,
    missing/extra vectors, sweep-axis differences, non-finite values,
    per-analysis-tolerance differences, native OP convergence-method counts,
    and summed per-process elapsed wall time.
  - cost:  single-threaded quiet elapsed wall-time medians (`baseline`, `off`,
    `apply_kcl_off`, `apply_kcl_on`), running each contender in its own
    temporary directory and validating exit status, zero aborts, and complete
    output sets on every repetition, plus a separate debug pass for solver
    counters (including `scope_off`).

Run via:
  bazel run //third_party/ngspice:klu_refine_study -- known
  bazel run //third_party/ngspice:klu_refine_study -- repo --workers 1
  bazel run //third_party/ngspice:klu_refine_study -- cost <req.binpb> ...

Defaults to `--workers 1` to respect the single-CPU budget unless overridden.
"""

from __future__ import annotations

import argparse
import concurrent.futures as cf
import json
import math
import os
import re
import statistics
import struct
import subprocess
import tempfile
import time
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

_KV_RE = re.compile(r"([a-zA-Z0-9_]+)=([^\s]+)")
_ABORT_RE = re.compile(r"simulation\(s\)\s+aborted", re.IGNORECASE)
_KLU_OPTIONS_RE = re.compile(r"^\.options klu\b[^\n]*$", re.MULTILINE)
_REFINE_TOKEN_RE = re.compile(r"\s+klu_refine\w*(?:=\S+)?")


def _with_refine_options(deck: str, settings: str) -> str:
    """Return `deck` with the refinement settings of its `.options klu` line replaced.

    A deck compiled since the correction was adopted already says
    `klu_refine=apply klu_refine_kcl=on`, and ngspice keeps an option's first
    assignment, so a setting that is only added beside it does not take
    effect: every variant states its own settings and no others. Empty
    `settings` leaves `.options klu` alone, as for a simulator without the
    patch.
    """

    def _replace(m: re.Match[str]) -> str:
        return f"{_REFINE_TOKEN_RE.sub('', m.group(0)).rstrip()} {settings}".rstrip()

    out, count = _KLU_OPTIONS_RE.subn(_replace, deck, count=1)
    if count != 1:
        raise SystemExit("Error: deck has no `.options klu` line to set klu_refine on")
    return out


_WRITE_RAW_RE = re.compile(r"^\s*write\s+(\S+\.raw)\b", re.IGNORECASE)
_OPT_PARAM_RE = re.compile(
    r"\b(reltol|vntol|abstol)\s*=\s*([0-9eE.+\-]+)", re.IGNORECASE
)
_STAGE_FILE_RE = re.compile(r"^stage_(\d+)\.binpb$")
_SWEEP_AXES: frozenset[str] = frozenset(
    {"frequency", "v-sweep", "i-sweep", "temp-sweep"}
)


def _resolve_ngspice(override: str | None) -> tuple[str, dict[str, str]]:
    rf = runfiles.Create()
    assert rf is not None
    env = rf.EnvVars()
    if override:
        return os.path.abspath(override), env
    loc = rf.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert loc is not None
    return loc, env


def _parse_klu_refine(stderr: str) -> list[dict[str, str]]:
    out: list[dict[str, str]] = []
    for line in stderr.splitlines():
        s = line.strip()
        if s.startswith("klu_refine:"):
            out.append(dict(_KV_RE.findall(s[len("klu_refine:") :].strip())))
    return out


def _parse_native_op_methods(stderr: str) -> list[str]:
    """Extract chronological non-direct OP outcomes from native ngspice stderr."""
    methods: list[str] = []
    for line in stderr.splitlines():
        s = line.strip()
        if "Dynamic gmin stepping completed" in s:
            methods.append("dyngmin")
        elif "True gmin stepping completed" in s:
            methods.append("truegmin")
        elif "spice3 gmin stepping completed" in s:
            methods.append("spice3gmin")
        elif "Source stepping completed" in s:
            methods.append("srcstep")
        elif "The operating point could not be simulated successfully" in s:
            methods.append("failed")
    return methods


def _read_varint(data: bytes, pos: int) -> tuple[int, int]:
    val = 0
    shift = 0
    while True:
        b = data[pos]
        pos += 1
        val |= (b & 0x7F) << shift
        shift += 7
        if not (b & 0x80):
            return val, pos


def _decode_session_request(path: Path) -> tuple[str, list[str]]:
    data = path.read_bytes()
    i = 0
    n = len(data)
    deck = ""
    spiceinit: list[str] = []
    while i < n:
        key, i = _read_varint(data, i)
        field_num = key >> 3
        wire = key & 7
        if wire == 2:
            length, i = _read_varint(data, i)
            chunk = data[i : i + length]
            i += length
            if field_num == 1:
                deck = chunk.decode("utf-8")
            elif field_num == 2:
                spiceinit.append(chunk.decode("utf-8"))
        elif wire == 0:
            _, i = _read_varint(data, i)
        elif wire == 1:
            i += 8
        elif wire == 5:
            i += 4
        else:
            raise ValueError(f"Unsupported protobuf wire type {wire} in {path}")
    return deck, spiceinit


def _decode_combined_session(data: bytes) -> tuple[str, list[str], bool]:
    i = 0
    n = len(data)
    digest = ""
    members: list[str] = []
    is_mm = False
    while i < n:
        key, i = _read_varint(data, i)
        field_num = key >> 3
        wire = key & 7
        if wire == 2:
            length, i = _read_varint(data, i)
            chunk = data[i : i + length]
            i += length
            if field_num == 1:
                digest = chunk.decode("utf-8")
            elif field_num == 2:
                members.append(chunk.decode("utf-8"))
        elif wire == 0:
            v, i = _read_varint(data, i)
            if field_num == 3:
                is_mm = v != 0
        elif wire == 1:
            i += 8
        elif wire == 5:
            i += 4
        else:
            raise ValueError(f"Unsupported wire type {wire} in CombinedSession")
    return digest, members, is_mm


def _decode_preparation(
    path: Path,
) -> tuple[set[str], set[str], list[tuple[str, list[str], bool]]]:
    data = path.read_bytes()
    i = 0
    n = len(data)
    seen_normal: set[str] = set()
    seen_mm: set[str] = set()
    combined: list[tuple[str, list[str], bool]] = []
    while i < n:
        key, i = _read_varint(data, i)
        field_num = key >> 3
        wire = key & 7
        if wire == 2:
            length, i = _read_varint(data, i)
            chunk = data[i : i + length]
            i += length
            if field_num == 3:
                seen_normal.add(chunk.decode("utf-8"))
            elif field_num == 4:
                seen_mm.add(chunk.decode("utf-8"))
            elif field_num == 5:
                combined.append(_decode_combined_session(chunk))
        elif wire == 0:
            _, i = _read_varint(data, i)
        elif wire == 1:
            i += 8
        elif wire == 5:
            i += 4
        else:
            raise ValueError(f"Unsupported wire type {wire} in {path}")
    return seen_normal, seen_mm, combined


def _stage_request_names(
    prev: tuple[set[str], set[str], list[tuple[str, list[str], bool]]] | None,
    curr: tuple[set[str], set[str], list[tuple[str, list[str], bool]]],
) -> tuple[list[str], list[str]]:
    """Mirror `ledare/spec/gate/lib.rs::stage_request_names`."""
    prev_n, prev_m, prev_c = prev if prev is not None else (set(), set(), [])
    curr_n, curr_m, curr_c = curr
    fresh_n = curr_n - prev_n
    fresh_m = curr_m - prev_m
    new_combined = curr_c[len(prev_c) :]

    cov_n: set[str] = set()
    cov_m: set[str] = set()
    out_n: set[str] = set()
    out_m: set[str] = set()
    for digest, members, is_mm in new_combined:
        if is_mm:
            cov_m.update(members)
            out_m.add(f"{digest}.binpb")
        else:
            cov_n.update(members)
            out_n.add(f"{digest}.binpb")

    for d in fresh_n:
        if d not in cov_n:
            out_n.add(f"{d}.binpb")
    for d in fresh_m:
        if d not in cov_m:
            out_m.add(f"{d}.binpb")
    return sorted(out_n), sorted(out_m)


def _extract_expected_raws_and_tols(
    deck: str,
) -> tuple[set[str], dict[str, tuple[float, float, float]]]:
    """Parse expected `.raw` filenames and active (reltol, vntol, abstol) per write."""
    reltol = 1e-3
    vntol = 1e-6
    abstol = 1e-12

    # First pass: top-level `.options` outside `.control`
    in_ctrl = False
    for raw_line in deck.splitlines():
        s = raw_line.strip()
        low = s.lower()
        if low.startswith(".control"):
            in_ctrl = True
            continue
        if low.startswith(".endc"):
            in_ctrl = False
            continue
        if not in_ctrl and low.startswith(".opt"):
            for k, v in _OPT_PARAM_RE.findall(s):
                kl = k.lower()
                fv = float(v)
                if kl == "reltol":
                    reltol = fv
                elif kl == "vntol":
                    vntol = fv
                elif kl == "abstol":
                    abstol = fv

    expected: set[str] = set()
    tols_by_raw: dict[str, tuple[float, float, float]] = {}
    cur_rel, cur_vn, cur_ab = reltol, vntol, abstol
    in_ctrl = False
    for raw_line in deck.splitlines():
        s = raw_line.strip()
        low = s.lower()
        if low.startswith(".control"):
            in_ctrl = True
            continue
        if low.startswith(".endc"):
            in_ctrl = False
            continue
        if not in_ctrl:
            continue
        if low.startswith("option "):
            for k, v in _OPT_PARAM_RE.findall(s):
                kl = k.lower()
                fv = float(v)
                if kl == "reltol":
                    cur_rel = fv
                elif kl == "vntol":
                    cur_vn = fv
                elif kl == "abstol":
                    cur_ab = fv
        m_w = _WRITE_RAW_RE.match(s)
        if m_w:
            raw_token = m_w.group(1).strip("'\"")
            fname = os.path.basename(raw_token.replace("@LEDARE_OUTPUT@", "."))
            expected.add(fname)
            tols_by_raw[fname] = (cur_rel, cur_vn, cur_ab)
    return expected, tols_by_raw


def _parse_raw(path: Path) -> dict[str, Any] | None:
    data = path.read_bytes()
    idx = data.find(b"Binary:\n")
    if idx < 0:
        return None
    hdr = data[:idx].decode("ascii", errors="replace")
    m_v = re.search(r"No\. Variables:\s*(\d+)", hdr)
    m_p = re.search(r"No\. Points:\s*(\d+)", hdr)
    if not m_v or not m_p:
        return None
    nvars, npts = int(m_v.group(1)), int(m_p.group(1))
    if nvars <= 0 or npts <= 0:
        return None
    is_complex = "Flags: complex" in hdr
    names: list[str] = []
    if "Variables:\n" not in hdr:
        return None
    for line in hdr.split("Variables:\n", 1)[1].splitlines():
        parts = line.strip().split()
        if len(parts) >= 2 and parts[0].isdigit():
            names.append(parts[1])
    if len(names) != nvars:
        return None
    stride = 16 if is_complex else 8
    byte_len = stride * nvars * npts
    raw = data[idx + 8 : idx + 8 + byte_len]
    if len(raw) < byte_len:
        return None
    if is_complex:
        vals = struct.unpack(f"<{2 * nvars * npts}d", raw)
        cols: dict[str, list[Any]] = {
            nm: [
                complex(vals[2 * (p * nvars + c)], vals[2 * (p * nvars + c) + 1])
                for p in range(npts)
            ]
            for c, nm in enumerate(names)
        }
    else:
        vals = struct.unpack(f"<{nvars * npts}d", raw)
        cols = {
            nm: [vals[p * nvars + c] for p in range(npts)] for c, nm in enumerate(names)
        }
    return {
        "names": names,
        "npts": npts,
        "complex": is_complex,
        "raw_bytes": raw,
        "data": cols,
    }


def _interp(t_src: list[float], y_src: list[float], t_dst: list[float]) -> list[float]:
    res: list[float] = []
    j = 0
    ns = len(t_src)
    for td in t_dst:
        while j + 1 < ns and t_src[j + 1] < td:
            j += 1
        if j + 1 < ns and t_src[j + 1] > t_src[j]:
            a = max(0.0, min(1.0, (td - t_src[j]) / (t_src[j + 1] - t_src[j])))
            res.append(y_src[j] + a * (y_src[j + 1] - y_src[j]))
        else:
            res.append(y_src[j])
    return res


def _is_finite_scalar(val: Any) -> bool:
    if isinstance(val, complex):
        return math.isfinite(val.real) and math.isfinite(val.imag)
    return math.isfinite(float(val))


def _compare_dirs(
    dir_a: Path,
    dir_b: Path,
    expected_raws: set[str],
    tols_by_raw: dict[str, tuple[float, float, float]],
) -> dict[str, Any]:
    files_a = {p.name: p for p in dir_a.glob("*.raw")}
    files_b = {p.name: p for p in dir_b.glob("*.raw")}
    only_a = sorted(set(files_a) - set(files_b))
    only_b = sorted(set(files_b) - set(files_a))
    missing_exp_a = sorted(expected_raws - set(files_a))
    missing_exp_b = sorted(expected_raws - set(files_b))
    common = sorted(set(files_a) & set(files_b))

    summary: dict[str, Any] = {
        "expected_raws": len(expected_raws),
        "missing_expected_baseline": len(missing_exp_a),
        "missing_expected_apply": len(missing_exp_b),
        "common_raws": 0,
        "only_baseline_raws": len(only_a),
        "only_apply_raws": len(only_b),
        "unreadable_raws": 0,
        "no_op_baseline": 0,
        "no_op_apply": 0,
        "no_op_mismatch": 0,
        "complex_raws": 0,
        "bit_same_raws": 0,
        "structural_diff_raws": 0,
        "nonfinite_raws": 0,
        "over_tol_raws": 0,
        "over_tol_samples": [],
    }
    for fname in common:
        ra = _parse_raw(files_a[fname])
        rb = _parse_raw(files_b[fname])
        if ra is None or rb is None:
            summary["unreadable_raws"] += 1
            continue

        noop_a = "no_operating_point" in ra["data"]
        noop_b = "no_operating_point" in rb["data"]
        if noop_a:
            summary["no_op_baseline"] += 1
        if noop_b:
            summary["no_op_apply"] += 1
        if noop_a != noop_b:
            summary["no_op_mismatch"] += 1
            summary["structural_diff_raws"] += 1
            summary["over_tol_raws"] += 1
            summary["over_tol_samples"].append(
                [fname, "<no_operating_point_mismatch>", "op", 1.0, 999.0]
            )
            continue
        if noop_a and noop_b:
            continue

        summary["common_raws"] += 1
        if ra["complex"] or rb["complex"]:
            summary["complex_raws"] += 1

        # Strict raw-byte parity: names, complex flag, point count, exact IEEE bytes.
        if (
            ra["names"] == rb["names"]
            and ra["complex"] == rb["complex"]
            and ra["npts"] == rb["npts"]
            and ra["raw_bytes"] == rb["raw_bytes"]
        ):
            summary["bit_same_raws"] += 1
            continue

        rtol_f, vntol_f, abstol_f = tols_by_raw.get(fname, (1e-3, 1e-6, 1e-12))
        file_over = False
        file_struct = False
        file_nonfin = False

        if ra["complex"] != rb["complex"]:
            file_over = True
            file_struct = True
            summary["over_tol_samples"].append(
                [fname, "<complex_flag_mismatch>", "struct", 1.0, 999.0]
            )

        names_a = set(ra["names"])
        names_b = set(rb["names"])
        if names_a != names_b:
            file_over = True
            file_struct = True
            missing_v = sorted(names_a - names_b)
            extra_v = sorted(names_b - names_a)
            summary["over_tol_samples"].append(
                [
                    fname,
                    f"<vector_set_mismatch:-{len(missing_v)}/+{len(extra_v)}>",
                    "struct",
                    float(len(missing_v) + len(extra_v)),
                    999.0,
                ]
            )

        is_tran = "time" in ra["data"] and "time" in rb["data"]
        is_cap = fname.endswith("_op.raw")
        kind = (
            "ac"
            if (ra["complex"] or rb["complex"])
            else ("tran" if is_tran else ("op_cap" if is_cap else "dc_or_op"))
        )

        common_names = [nm for nm in ra["names"] if nm in rb["data"]]

        if (
            is_tran
            and not (ra["complex"] or rb["complex"])
            and ra["npts"] > 1
            and rb["npts"] > 1
        ):
            ta, tb = ra["data"]["time"], rb["data"]["time"]
            if not (
                all(math.isfinite(x) for x in ta) and all(math.isfinite(x) for x in tb)
            ):
                file_over = True
                file_nonfin = True
                summary["over_tol_samples"].append(
                    [fname, "time", "tran", float("inf"), 999.0]
                )
            else:
                same_grid = ta == tb
                for nm in common_names:
                    if nm == "time":
                        continue
                    ya = ra["data"][nm]
                    yb_raw = rb["data"][nm]
                    if not (
                        all(math.isfinite(x) for x in ya)
                        and all(math.isfinite(x) for x in yb_raw)
                    ):
                        file_over = True
                        file_nonfin = True
                        summary["over_tol_samples"].append(
                            [fname, nm, kind, float("inf"), 999.0]
                        )
                        continue
                    yb = yb_raw if same_grid else _interp(tb, yb_raw, ta)
                    is_curr = nm.startswith("i(") or nm.endswith("#branch")
                    atol = abstol_f if is_curr else vntol_f
                    max_r = 0.0
                    best_r: list[Any] | None = None
                    max_d = 0.0
                    best_d: list[Any] | None = None
                    for a, b in zip(ya, yb):
                        d = abs(a - b)
                        tol = rtol_f * max(abs(a), abs(b)) + atol
                        ratio = d / tol if tol > 0 else float("inf")
                        if ratio > max_r:
                            max_r = ratio
                            best_r = [fname, nm, kind, d, ratio, a, b]
                        if d > max_d:
                            max_d = d
                            best_d = [fname, nm, kind, d, ratio, a, b]
                    if max_r > 1.0 and best_r is not None:
                        file_over = True
                        summary["over_tol_samples"].append(best_r)
                        if (
                            best_d is not None
                            and float(best_d[3]) > float(best_r[3]) * 1.05
                            and float(best_d[4]) > 1.0
                        ):
                            summary["over_tol_samples"].append(best_d)
        else:
            if ra["npts"] != rb["npts"]:
                file_over = True
                file_struct = True
                summary["over_tol_samples"].append(
                    [
                        fname,
                        "<npts_mismatch>",
                        kind,
                        abs(ra["npts"] - rb["npts"]),
                        999.0,
                    ]
                )
            else:
                for nm in common_names:
                    va = ra["data"][nm]
                    vb = rb["data"][nm]
                    if not (
                        all(_is_finite_scalar(x) for x in va)
                        and all(_is_finite_scalar(x) for x in vb)
                    ):
                        file_over = True
                        file_nonfin = True
                        summary["over_tol_samples"].append(
                            [fname, nm, kind, float("inf"), 999.0]
                        )
                        continue
                    is_axis = nm in _SWEEP_AXES
                    is_curr = nm.startswith("i(") or nm.endswith("#branch")
                    atol = 1e-12 if is_axis else (abstol_f if is_curr else vntol_f)
                    rtol_vec = 1e-12 if is_axis else rtol_f
                    max_r = 0.0
                    best_r = None
                    for a, b in zip(va, vb):
                        d = abs(a - b)
                        tol = rtol_vec * max(abs(a), abs(b)) + atol
                        ratio = d / tol if tol > 0 else float("inf")
                        if ratio > max_r:
                            max_r = ratio
                            best_r = [
                                fname,
                                nm,
                                "axis" if is_axis else kind,
                                d,
                                ratio,
                                abs(a) if isinstance(a, complex) else a,
                                abs(b) if isinstance(b, complex) else b,
                            ]
                    if max_r > 1.0 and best_r is not None:
                        file_over = True
                        summary["over_tol_samples"].append(best_r)

        if file_struct:
            summary["structural_diff_raws"] += 1
        if file_nonfin:
            summary["nonfinite_raws"] += 1
        if file_over:
            summary["over_tol_raws"] += 1

    if len(summary["over_tol_samples"]) > 20:
        summary["over_tol_samples"].sort(key=lambda x: x[4], reverse=True)
        summary["over_tol_samples"] = summary["over_tol_samples"][:20]
    return summary


def _run_known(
    ngspice: str,
    baseline: str,
    base_env: dict[str, str],
    kcl: str,
    out_path: Path | None,
) -> None:
    def run_text(
        binary: str, deck: str
    ) -> tuple[int, dict[str, float], list[dict[str, str]], bool]:
        with tempfile.TemporaryDirectory() as td:
            dpath = Path(td) / "deck.cir"
            dpath.write_text(deck)
            env = {**base_env, "HOME": td, "PATH": "/usr/bin:/bin"}
            proc = subprocess.run(
                [binary, "-b", "deck.cir"],
                cwd=td,
                env=env,
                capture_output=True,
                text=True,
                timeout=60,
                check=False,
            )
            vals: dict[str, float] = {}
            outp = Path(td) / "out.txt"
            if outp.exists():
                for k, v in re.findall(r"^(\S+) = (\S+)$", outp.read_text(), re.M):
                    vals[k] = float(v)
            aborted = bool(_ABORT_RE.search(proc.stdout + "\n" + proc.stderr))
            return proc.returncode, vals, _parse_klu_refine(proc.stderr), aborted

    def chain_deck(wire_r: float, segs: int, solver: str, opt_extra: str) -> str:
        opt = f".options {solver}" + (f" {opt_extra}" if opt_extra else "")
        lines = [opt, "V1 src 0 3.3", "Rbias src n0 500G"]
        for idx in range(segs):
            lines.append(f"Rw{idx} n{idx} n{idx + 1} {wire_r}")
        nodes = " ".join(f"v(n{i})" for i in range(segs + 1))
        lines += [
            ".control",
            "set numdgt=15",
            "option reltol=1e-6",
            "op",
            f"print {nodes} > ./out.txt",
            "quit",
            ".endc",
            ".end",
        ]
        return "\n".join([f"* chain R={wire_r} segs={segs}", *lines, ""])

    def mesh_deck(side: int, wire_r: float, spread: float, opt_extra: str) -> str:
        opt = ".options klu" + (f" {opt_extra}" if opt_extra else "")
        lines = [
            f"* mesh {side}x{side} R={wire_r} spread={spread}",
            opt,
            "V1 src 0 3.3",
            "Rhi src m_0_0 1T",
            f"Rlo m_{side - 1}_{side - 1} 0 4T",
        ]
        idx = 0
        for r in range(side):
            for c in range(side):
                if c + 1 < side:
                    val = wire_r * (spread if (r + c) % 2 else 1.0)
                    lines.append(f"Rh{idx} m_{r}_{c} m_{r}_{c + 1} {val}")
                    idx += 1
                if r + 1 < side:
                    val = wire_r * (spread if (r + c + 1) % 2 else 1.0)
                    lines.append(f"Rv{idx} m_{r}_{c} m_{r + 1}_{c} {val}")
                    idx += 1
        mid = side // 2
        lines += [
            ".control",
            "set numdgt=15",
            "option reltol=1e-6",
            "op",
            f"print v(m_0_0) v(m_{mid}_{mid}) v(m_{side - 1}_{side - 1}) > ./out.txt",
            "quit",
            ".endc",
            ".end",
        ]
        return "\n".join([*lines, ""])

    apply_opt = f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"

    chains: list[dict[str, Any]] = []
    for wire_r, segs in (
        (1e-3, 1),
        (1e-3, 5),
        (1e-2, 1),
        (1e-1, 1),
        (1.0, 1),
        (16.0, 1),
        (100.0, 1),
    ):
        _, v_sp, _, _ = run_text(baseline, chain_deck(wire_r, segs, "sparse", ""))
        _, v_off, _, _ = run_text(baseline, chain_deck(wire_r, segs, "klu", ""))
        _, v_app, kr_a, _ = run_text(
            ngspice, chain_deck(wire_r, segs, "klu", apply_opt)
        )
        chains.append(
            {
                "wire_r": wire_r,
                "segs": segs,
                "sparse_err": max((v - 3.3 for v in v_sp.values()), key=abs),
                "klu_off_err": max((v - 3.3 for v in v_off.values()), key=abs),
                "apply_err": max((v - 3.3 for v in v_app.values()), key=abs),
                "apply_gmres_steps": int(kr_a[0]["gmres_steps"]),
                "apply_skipped": int(kr_a[0]["skipped"]),
            }
        )

    meshes: list[dict[str, Any]] = []
    for side, wire_r, spread in (
        (10, 1e-3, 1.0),
        (30, 1e-3, 1.0),
        (30, 1e-2, 1.0),
        (30, 1.0, 1.0),
        (30, 1e-3, 100.0),
    ):
        _, v_off, _, _ = run_text(baseline, mesh_deck(side, wire_r, spread, ""))
        _, v_app, kr_a, _ = run_text(
            ngspice, mesh_deck(side, wire_r, spread, apply_opt)
        )
        far = f"v(m_{side - 1}_{side - 1})"
        meshes.append(
            {
                "side": side,
                "wire_r": wire_r,
                "spread": spread,
                "klu_off_err_far": v_off[far] - 2.64,
                "apply_err_far": v_app[far] - 2.64,
                "apply_gmres_steps": int(kr_a[0]["gmres_steps"]),
            }
        )

    # 14-point two-PMOS grid against independent forced-source bisection reference.
    model_card = (
        ".model pmod pmos level=54 version=4.5 "
        "vth0=-0.7 rsh=7 rdsmod=0 toxm=7e-9 toxe=7e-9"
    )

    def probe_pmos(v_mid: float) -> float:
        d = f"""* forced source probe
.options klu
Vdd vdd 0 3.3
Vprobe mid 0 {v_mid:.15g}
Mtop mid vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
Mbot 0 vdd mid vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
{model_card}
.control
set numdgt=16
option reltol=1e-9 vntol=1e-12 abstol=1e-15
op
print i(vprobe) > ./out.txt
quit
.endc
.end
"""
        _, vals, _, _ = run_text(baseline, d)
        return vals["i(vprobe)"]

    lo, hi = 0.0, 3.3
    i_lo = probe_pmos(lo)
    for _ in range(44):
        mid = 0.5 * (lo + hi)
        i_mid = probe_pmos(mid)
        if (i_lo > 0.0 and i_mid > 0.0) or (i_lo < 0.0 and i_mid < 0.0):
            lo, i_lo = mid, i_mid
        else:
            hi = mid
    v_ref_pmos = 0.5 * (lo + hi)

    pmos_grid: list[dict[str, Any]] = []
    for nrd in (0.0, 0.2):
        for wire_r in (1e-3, 1e-2, 1e-1, 1.0, 16.0, 100.0, 1e3):
            tmpl = f"""* two off PMOS nrd={nrd} R={wire_r}
.options klu {{extra}}
Vdd vdd 0 3.3
Mtop n0 vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd={nrd} nrs={nrd}
Rw0 n0 n1 {wire_r}
Rw1 n1 n2 {wire_r}
Rw2 n2 n3 {wire_r}
Rw3 n3 n4 {wire_r}
Rw4 n4 n5 {wire_r}
Mbot 0 vdd n5 vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd={nrd} nrs={nrd}
{model_card}
.control
set numdgt=16
option reltol=1e-6
op
print v(n0) v(n5) > ./out.txt
quit
.endc
.end
"""
            _, v_off, _, ab_off = run_text(baseline, tmpl.format(extra=""))
            _, v_app, kr_a, ab_app = run_text(ngspice, tmpl.format(extra=apply_opt))
            pmos_grid.append(
                {
                    "nrd": nrd,
                    "wire_r": wire_r,
                    "baseline_aborted": ab_off,
                    "baseline_err_max": (
                        None
                        if ab_off or not v_off
                        else max(abs(v - v_ref_pmos) for v in v_off.values())
                    ),
                    "apply_aborted": ab_app,
                    "apply_err_max": (
                        None
                        if ab_app or not v_app
                        else max(abs(v - v_ref_pmos) for v in v_app.values())
                    ),
                    "apply_gmres_steps": sum(int(r["gmres_steps"]) for r in kr_a),
                }
            )

    payload = {
        "kcl": kcl,
        "chains": chains,
        "meshes": meshes,
        "pmos_ref_v": v_ref_pmos,
        "pmos_baseline_aborts": sum(1 for r in pmos_grid if r["baseline_aborted"]),
        "pmos_apply_aborts": sum(1 for r in pmos_grid if r["apply_aborted"]),
        "pmos_apply_max_err_v": max(
            r["apply_err_max"] for r in pmos_grid if r["apply_err_max"] is not None
        ),
        "pmos_grid": pmos_grid,
    }
    text = json.dumps(payload, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def _discover_repo_requests(
    ws: Path, mismatch_only: bool, include_mismatch: bool
) -> tuple[list[tuple[str, str, str, str, bool]], dict[str, int]]:
    """Discover post-layout and sign-off requests named by merged stage_<n>.binpb plans."""
    base = ws / "bazel-bin" / "blocks"
    if not base.is_dir():
        raise SystemExit(
            f"Error: {base} does not exist. Build block simulation targets first."
        )

    pool_dirs: dict[Path, list[tuple[int, Path]]] = {}
    for stage_path in sorted(base.rglob("stage_*.binpb")):
        m = _STAGE_FILE_RE.match(stage_path.name)
        if m is None:
            continue
        pool_dirs.setdefault(stage_path.parent, []).append(
            (int(m.group(1)), stage_path)
        )

    first_entry: dict[tuple[str, bool, str], tuple[str, str, str, str, bool, int]] = {}
    raw_count = 0
    pools_matched = 0
    missing_named = 0

    for pool_dir, stages in sorted(pool_dirs.items()):
        parts = pool_dir.relative_to(base).parts
        if len(parts) < 2:
            continue
        sim_dir = parts[1]
        if not sim_dir.endswith("_simulations"):
            continue
        if "_gf180mcuD_" in sim_dir:
            pdk = "gf180mcuD"
            block, rest = sim_dir.split("_gf180mcuD_", 1)
        elif "_sky130A_" in sim_dir:
            pdk = "sky130A"
            block, rest = sim_dir.split("_sky130A_", 1)
        else:
            continue
        suite = (
            "schematic"
            if rest == "simulations"
            else rest[: -len("_simulations")].rstrip("_")
        )
        if suite == "schematic":
            continue
        pools_matched += 1

        stages.sort(key=lambda x: x[0])
        prev_plan: (
            tuple[set[str], set[str], list[tuple[str, list[str], bool]]] | None
        ) = None
        for stage_num, stage_path in stages:
            curr_plan = _decode_preparation(stage_path)
            norm_files, mm_files = _stage_request_names(prev_plan, curr_plan)
            prev_plan = curr_plan

            req_groups: list[tuple[bool, Path, list[str]]] = []
            if not mismatch_only:
                req_groups.append(
                    (False, pool_dir / f"requests_{stage_num}", norm_files)
                )
            if mismatch_only or include_mismatch:
                req_groups.append(
                    (True, pool_dir / f"mismatch_requests_{stage_num}", mm_files)
                )

            for is_mm, req_dir, fnames in req_groups:
                for fname in fnames:
                    req_path = req_dir / fname
                    if not req_path.is_file():
                        missing_named += 1
                        continue
                    raw_count += 1
                    key = (pdk, is_mm, fname)
                    if key not in first_entry:
                        first_entry[key] = (
                            block,
                            pdk,
                            suite,
                            str(req_path),
                            is_mm,
                            req_path.stat().st_size,
                        )

    if missing_named > 0:
        raise SystemExit(
            f"Error: {missing_named} request file(s) named by merged stage plans are "
            "missing on disk (build with downloaded request outputs)."
        )
    if not first_entry:
        raise SystemExit(
            f"Error: discovered 0 post-layout/sign-off requests under {base} "
            f"(pools_matched={pools_matched}). Build block simulation pools first."
        )

    work = sorted(first_entry.values(), key=lambda x: x[5], reverse=True)
    return [(b, pdk, s, path, mm) for b, pdk, s, path, mm, _ in work], {
        "pools_matched": pools_matched,
        "raw_requests_matched": raw_count,
        "unique_requests": len(work),
    }


def _repo_worker(args: tuple[Any, ...]) -> dict[str, Any]:
    (
        block,
        pdk,
        suite,
        path_str,
        is_mm,
        baseline,
        ngspice,
        base_env,
        model_root,
        kcl,
    ) = args
    deck, spiceinit = _decode_session_request(Path(path_str))
    expected_raws, tols_by_raw = _extract_expected_raws_and_tols(deck)
    inject_apply = f"klu_refine=apply klu_refine_kcl={kcl}"

    with (
        tempfile.TemporaryDirectory() as td_base,
        tempfile.TemporaryDirectory() as td_app,
    ):
        pa, pb = Path(td_base), Path(td_app)
        runs: dict[str, dict[str, Any]] = {}
        for tag, binary, td_p, inject in (
            ("baseline", baseline, pa, ""),
            ("apply", ngspice, pb, inject_apply),
        ):
            if spiceinit:
                (td_p / ".spiceinit").write_text("\n".join(spiceinit) + "\n")
            d_cur = deck.replace("@LEDARE_MODELS@", model_root).replace(
                "@LEDARE_OUTPUT@", "."
            )
            d_cur = _with_refine_options(d_cur, inject)
            (td_p / "deck.sp").write_text(d_cur)
            env = {**base_env, "HOME": str(td_p), "PATH": "/usr/bin:/bin"}
            t0 = time.monotonic()
            timed_out = False
            try:
                proc = subprocess.run(
                    [binary, "-b", "deck.sp"],
                    cwd=str(td_p),
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=360,
                    check=False,
                )
                rc = proc.returncode
                out_all = proc.stdout + "\n" + proc.stderr
                klu_stderr = "klu_refine:" in proc.stderr
                op_methods = _parse_native_op_methods(proc.stderr)
            except subprocess.TimeoutExpired:
                timed_out = True
                rc = -9
                out_all = ""
                klu_stderr = False
                op_methods = []
            dt = time.monotonic() - t0
            runs[tag] = {
                "rc": rc,
                "timeout": timed_out,
                "elapsed_s": dt,
                "aborts": len(_ABORT_RE.findall(out_all)),
                "klu_stderr": klu_stderr,
                "op_methods": op_methods,
            }
        cmp_res = _compare_dirs(pa, pb, expected_raws, tols_by_raw)

    return {
        "block": block,
        "pdk": pdk,
        "suite": suite,
        "is_mm": is_mm,
        "file": os.path.basename(path_str),
        "path": path_str,
        "baseline": runs["baseline"],
        "apply": runs["apply"],
        "cmp": cmp_res,
    }


def _run_repo(
    ws: Path,
    baseline: str,
    ngspice: str,
    base_env: dict[str, str],
    workers: int,
    mismatch_only: bool,
    include_mismatch: bool,
    kcl: str,
    out_path: Path | None,
    rows_path: Path | None,
) -> None:
    models = {
        ("gf180mcuD", False): str(ws / "bazel-bin/pdks/gf180mcuD/gf180mcuD_models"),
        ("gf180mcuD", True): str(
            ws / "bazel-bin/pdks/gf180mcuD/gf180mcuD_mismatch_models"
        ),
        ("sky130A", False): str(ws / "bazel-bin/pdks/sky130A/sky130A_models"),
        ("sky130A", True): str(ws / "bazel-bin/pdks/sky130A/sky130A_mismatch_models"),
    }
    items, meta = _discover_repo_requests(ws, mismatch_only, include_mismatch)
    for _, pdk, _, _, is_mm in items:
        mroot = Path(models[(pdk, is_mm)])
        if not mroot.is_dir():
            raise SystemExit(f"Error: model directory {mroot} missing; build it first.")

    tasks = [
        (b, pdk, s, path, is_mm, baseline, ngspice, base_env, models[(pdk, is_mm)], kcl)
        for b, pdk, s, path, is_mm in items
    ]
    t0 = time.monotonic()
    results: list[dict[str, Any]] = []
    if workers <= 1:
        for task in tasks:
            results.append(_repo_worker(task))
    else:
        with cf.ProcessPoolExecutor(max_workers=workers) as ex:
            for res in ex.map(_repo_worker, tasks):
                results.append(res)

    if rows_path:
        rows_path.write_text(json.dumps(results, indent=2))

    method_counts_base: dict[str, int] = {}
    method_counts_app: dict[str, int] = {}
    method_diff_reqs = 0
    for r in results:
        mb = r["baseline"]["op_methods"]
        ma = r["apply"]["op_methods"]
        if mb != ma:
            method_diff_reqs += 1
        for m in mb:
            method_counts_base[m] = method_counts_base.get(m, 0) + 1
        for m in ma:
            method_counts_app[m] = method_counts_app.get(m, 0) + 1

    summary = {
        "kcl": kcl,
        "meta": meta,
        "wall_s": time.monotonic() - t0,
        "baseline_failures": sum(
            1
            for r in results
            if r["baseline"]["rc"] != 0
            or r["baseline"]["timeout"]
            or r["baseline"]["aborts"] > 0
        ),
        "apply_failures": sum(
            1
            for r in results
            if r["apply"]["rc"] != 0
            or r["apply"]["timeout"]
            or r["apply"]["aborts"] > 0
        ),
        "quiet_violations": sum(1 for r in results if r["apply"]["klu_stderr"]),
        "expected_raws": sum(r["cmp"]["expected_raws"] for r in results),
        "missing_expected_baseline": sum(
            r["cmp"]["missing_expected_baseline"] for r in results
        ),
        "missing_expected_apply": sum(
            r["cmp"]["missing_expected_apply"] for r in results
        ),
        "common_raws": sum(r["cmp"]["common_raws"] for r in results),
        "bit_same_raws": sum(r["cmp"]["bit_same_raws"] for r in results),
        "over_tol_raws": sum(r["cmp"]["over_tol_raws"] for r in results),
        "structural_diff_raws": sum(r["cmp"]["structural_diff_raws"] for r in results),
        "nonfinite_raws": sum(r["cmp"]["nonfinite_raws"] for r in results),
        "complex_raws": sum(r["cmp"]["complex_raws"] for r in results),
        "only_baseline_raws": sum(r["cmp"]["only_baseline_raws"] for r in results),
        "only_apply_raws": sum(r["cmp"]["only_apply_raws"] for r in results),
        "unreadable_raws": sum(r["cmp"]["unreadable_raws"] for r in results),
        "no_op_baseline": sum(r["cmp"]["no_op_baseline"] for r in results),
        "no_op_apply": sum(r["cmp"]["no_op_apply"] for r in results),
        "no_op_mismatch": sum(r["cmp"]["no_op_mismatch"] for r in results),
        "non_direct_op_methods_baseline": method_counts_base,
        "non_direct_op_methods_apply": method_counts_app,
        "non_direct_op_method_diff_requests": method_diff_reqs,
        "baseline_elapsed_sum_s": sum(r["baseline"]["elapsed_s"] for r in results),
        "apply_elapsed_sum_s": sum(r["apply"]["elapsed_s"] for r in results),
    }
    text = json.dumps(summary, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def _run_cost(
    ws: Path,
    baseline: str,
    ngspice: str,
    base_env: dict[str, str],
    requests: list[str],
    reps: int,
    out_path: Path | None,
) -> None:
    models = {
        ("gf180mcuD", False): str(ws / "bazel-bin/pdks/gf180mcuD/gf180mcuD_models"),
        ("gf180mcuD", True): str(
            ws / "bazel-bin/pdks/gf180mcuD/gf180mcuD_mismatch_models"
        ),
        ("sky130A", False): str(ws / "bazel-bin/pdks/sky130A/sky130A_models"),
        ("sky130A", True): str(ws / "bazel-bin/pdks/sky130A/sky130A_mismatch_models"),
    }
    rows: list[dict[str, Any]] = []
    for req_str in requests:
        p = Path(req_str)
        if not p.is_absolute():
            p = ws / p
        deck, spiceinit = _decode_session_request(p)
        expected_raws, _ = _extract_expected_raws_and_tols(deck)
        pdk = "sky130A" if "sky130A" in str(p) else "gf180mcuD"
        is_mm = "mismatch_requests_" in str(p)
        model_root = models[(pdk, is_mm)]

        d_plain = deck.replace("@LEDARE_MODELS@", model_root).replace(
            "@LEDARE_OUTPUT@", "."
        )
        variants: list[tuple[str, str, str]] = [
            ("baseline", baseline, _with_refine_options(d_plain, "")),
            (
                "off",
                ngspice,
                _with_refine_options(d_plain, "klu_refine=off klu_refine_kcl=off"),
            ),
            (
                "apply_kcl_off",
                ngspice,
                _with_refine_options(d_plain, "klu_refine=apply klu_refine_kcl=off"),
            ),
            (
                "apply_kcl_on",
                ngspice,
                _with_refine_options(d_plain, "klu_refine=apply klu_refine_kcl=on"),
            ),
        ]

        times: dict[str, list[float]] = {tag: [] for tag, _, _ in variants}
        out_sets: dict[str, list[str]] = {}

        for rep in range(reps):
            for tag, binary, deck_text in variants:
                with tempfile.TemporaryDirectory() as td:
                    td_p = Path(td)
                    if spiceinit:
                        (td_p / ".spiceinit").write_text("\n".join(spiceinit) + "\n")
                    (td_p / "deck.sp").write_text(deck_text)
                    env = {**base_env, "HOME": td, "PATH": "/usr/bin:/bin"}
                    t0 = time.monotonic()
                    proc = subprocess.run(
                        [binary, "-b", "deck.sp"],
                        cwd=td,
                        env=env,
                        capture_output=True,
                        text=True,
                        timeout=600,
                        check=False,
                    )
                    dt = time.monotonic() - t0
                    aborts = len(_ABORT_RE.findall(proc.stdout + "\n" + proc.stderr))
                    if proc.returncode != 0 or aborts > 0:
                        raise SystemExit(
                            f"Error: cost run failed on {p} [{tag} rep={rep}] "
                            f"rc={proc.returncode} aborts={aborts}\n{proc.stderr[:400]}"
                        )
                    if "klu_refine:" in proc.stderr:
                        raise SystemExit(
                            f"Error: quiet cost run emitted klu_refine stderr on {p} [{tag}]"
                        )
                    produced = sorted(f.name for f in td_p.glob("*.raw"))
                    missing = sorted(expected_raws - set(produced))
                    if missing:
                        raise SystemExit(
                            f"Error: cost run missing expected outputs {missing} on {p} [{tag}]"
                        )
                    if tag in out_sets and out_sets[tag] != produced:
                        raise SystemExit(
                            f"Error: cost run output set changed across reps on {p} [{tag}]"
                        )
                    out_sets[tag] = produced
                    times[tag].append(dt)

        # Separate debug passes (outside timing) for solver counters.
        debug_summary: dict[str, dict[str, int]] = {}
        for kcl in ("off", "on"):
            d_dbg = _with_refine_options(
                d_plain, f"klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug"
            )
            with tempfile.TemporaryDirectory() as td:
                td_p = Path(td)
                if spiceinit:
                    (td_p / ".spiceinit").write_text("\n".join(spiceinit) + "\n")
                (td_p / "dbg.sp").write_text(d_dbg)
                env = {**base_env, "HOME": td, "PATH": "/usr/bin:/bin"}
                p_dbg = subprocess.run(
                    [ngspice, "-b", "dbg.sp"],
                    cwd=td,
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=600,
                    check=False,
                )
                recs = _parse_klu_refine(p_dbg.stderr)
                wrong = [r for r in recs if r.get("kcl", kcl) != kcl]
                if wrong:
                    raise SystemExit(
                        f"Error: debug run asked for klu_refine_kcl={kcl} on {p} "
                        f"but ngspice reports kcl={wrong[0].get('kcl')}"
                    )
                debug_summary[f"kcl_{kcl}"] = {
                    "scope_off": sum(1 for r in recs if r.get("scope") == "off"),
                    "niiter_calls": sum(1 for r in recs if r.get("scope") != "off"),
                    "iters": sum(int(r.get("iters", "0")) for r in recs),
                    "solves": sum(int(r.get("solves", "0")) for r in recs),
                    "skipped": sum(int(r.get("skipped", "0")) for r in recs),
                    "gmres_steps": sum(int(r.get("gmres_steps", "0")) for r in recs),
                    "fb_sing": sum(int(r.get("fb_sing", "0")) for r in recs),
                    "fb_nonfin": sum(int(r.get("fb_nonfin", "0")) for r in recs),
                    "kcl_rejects": sum(int(r.get("kcl_rejects", "0")) for r in recs),
                    "kcl_nonfinite": sum(
                        int(r.get("kcl_nonfinite", "0")) for r in recs
                    ),
                    "eval_fail": sum(int(r.get("eval_fail", "0")) for r in recs),
                }

        med = {k: statistics.median(v) for k, v in times.items()}
        rows.append(
            {
                "request": str(p),
                "reps": reps,
                "raw_outputs": len(out_sets["baseline"]),
                "median_elapsed_s": med,
                "ratio_off_vs_baseline": (
                    med["off"] / med["baseline"] if med["baseline"] > 0 else 0.0
                ),
                "ratio_kcl_off_vs_baseline": (
                    med["apply_kcl_off"] / med["baseline"]
                    if med["baseline"] > 0
                    else 0.0
                ),
                "ratio_kcl_on_vs_baseline": (
                    med["apply_kcl_on"] / med["baseline"]
                    if med["baseline"] > 0
                    else 0.0
                ),
                "debug_totals": debug_summary,
            }
        )
    text = json.dumps(rows, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ngspice", default=None, help="Override v5 ngspice binary")
    parser.add_argument(
        "--baseline",
        default=None,
        help="Optional baseline ngspice binary (defaults to --ngspice with klu_refine=off)",
    )
    parser.add_argument("--out", default=None, help="Optional JSON output path")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_known = sub.add_parser(
        "known", help="Known-answer linear chains, meshes, and 14-point two-PMOS grid"
    )
    p_known.add_argument("--kcl", choices=("off", "on"), default="off")

    p_repo = sub.add_parser("repo", help="Repo post-layout & sign-off comparison")
    p_repo.add_argument(
        "--workers",
        type=int,
        default=1,
        help="Worker processes (default 1 per single-CPU budget)",
    )
    p_repo.add_argument("--mismatch-only", action="store_true")
    p_repo.add_argument(
        "--no-mismatch",
        action="store_true",
        help="Exclude mismatch requests (included by default)",
    )
    p_repo.add_argument("--kcl", choices=("off", "on"), default="off")
    p_repo.add_argument(
        "--save-rows",
        default=None,
        help="Optional JSON path to save per-request comparison rows",
    )

    p_cost = sub.add_parser("cost", help="Single-threaded quiet elapsed cost benchmark")
    p_cost.add_argument("--reps", type=int, default=5)
    p_cost.add_argument("requests", nargs="+")

    args = parser.parse_args()
    ws = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", os.getcwd()))
    ngspice, base_env = _resolve_ngspice(args.ngspice)
    baseline = os.path.abspath(args.baseline) if args.baseline else ngspice
    out_path = Path(args.out) if args.out else None

    if args.cmd == "known":
        _run_known(ngspice, baseline, base_env, args.kcl, out_path)
    elif args.cmd == "repo":
        rows_path = Path(args.save_rows) if args.save_rows else None
        _run_repo(
            ws,
            baseline,
            ngspice,
            base_env,
            args.workers,
            args.mismatch_only,
            not args.no_mismatch,
            args.kcl,
            out_path,
            rows_path,
        )
    elif args.cmd == "cost":
        _run_cost(ws, baseline, ngspice, base_env, args.requests, args.reps, out_path)


if __name__ == "__main__":
    main()
