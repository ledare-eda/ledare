# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Repo-only measurement harness for the v2 klu_refine study.

Reproduces the repository-contained measurements without touching any private
downstream decks:
  - known: linear floating chains, floating resistor meshes, cancelling-branch
    and load-order checks, and driven-rail KCL (`off` vs `apply`).
  - repo:  all built post-layout and sign-off (`electromigration`,
    `hot_carriers`, `symmetry`) SessionRequest `.binpb` files under
    `bazel-bin/blocks/` comparing `--baseline` (or `off`) against quiet `apply`,
    reporting failures, rawfile parity (including complex AC, missing, and
    unreadable files), over-tolerance differences (keeping `max_abs` and
    `max_ratio` separate), and wall-time ratios.
  - cost:  single-threaded quiet wall-time medians (`baseline`, `off`, `apply`)
    plus `klu_refine_debug` solve/skip/GMRES/KCL-reject statistics.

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


def _decode_session_request(path: Path) -> tuple[str, list[str]]:
    data = path.read_bytes()
    i = 0
    n = len(data)
    deck = ""
    spiceinit: list[str] = []

    def varint(pos: int) -> tuple[int, int]:
        val = 0
        shift = 0
        while True:
            b = data[pos]
            pos += 1
            val |= (b & 0x7F) << shift
            shift += 7
            if not (b & 0x80):
                return val, pos

    while i < n:
        key, i = varint(i)
        field_num = key >> 3
        wire = key & 7
        if wire == 2:
            length, i = varint(i)
            chunk = data[i : i + length]
            i += length
            if field_num == 1:
                deck = chunk.decode("utf-8")
            elif field_num == 2:
                spiceinit.append(chunk.decode("utf-8"))
        elif wire == 0:
            _, i = varint(i)
        elif wire == 1:
            i += 8
        elif wire == 5:
            i += 4
        else:
            raise ValueError(f"Unsupported protobuf wire type {wire} in {path}")
    return deck, spiceinit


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
    for line in hdr.split("Variables:\n", 1)[1].splitlines():
        parts = line.strip().split()
        if len(parts) >= 2 and parts[0].isdigit():
            names.append(parts[1])
    if len(names) != nvars:
        return None
    stride = 16 if is_complex else 8
    raw = data[idx + 8 : idx + 8 + stride * nvars * npts]
    if len(raw) < stride * nvars * npts:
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
    return {"names": names, "npts": npts, "complex": is_complex, "data": cols}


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


def _compare_dirs(dir_a: Path, dir_b: Path, reltol_op: float) -> dict[str, Any]:
    files_a = {p.name: p for p in dir_a.glob("*.raw")}
    files_b = {p.name: p for p in dir_b.glob("*.raw")}
    only_a = sorted(set(files_a) - set(files_b))
    only_b = sorted(set(files_b) - set(files_a))
    common = sorted(set(files_a) & set(files_b))

    summary: dict[str, Any] = {
        "common_raws": 0,
        "only_baseline_raws": len(only_a),
        "only_apply_raws": len(only_b),
        "unreadable_raws": 0,
        "complex_raws": 0,
        "bit_same_raws": 0,
        "over_tol_raws": 0,
        "over_tol_samples": [],
    }
    for fname in common:
        ra = _parse_raw(files_a[fname])
        rb = _parse_raw(files_b[fname])
        if ra is None or rb is None:
            summary["unreadable_raws"] += 1
            continue
        if "no_operating_point" in ra["data"] or "no_operating_point" in rb["data"]:
            continue
        summary["common_raws"] += 1
        if ra["complex"] or rb["complex"]:
            summary["complex_raws"] += 1
            if (
                ra["names"] == rb["names"]
                and ra["npts"] == rb["npts"]
                and ra["data"] == rb["data"]
            ):
                summary["bit_same_raws"] += 1
                continue
            file_over = False
            if ra["npts"] != rb["npts"]:
                file_over = True
                summary["over_tol_samples"].append(
                    [
                        fname,
                        "<npts_mismatch>",
                        "ac",
                        abs(ra["npts"] - rb["npts"]),
                        999.0,
                    ]
                )
            else:
                for nm in ra["names"]:
                    if nm == "frequency" or nm not in rb["data"]:
                        continue
                    is_curr = nm.startswith("i(") or nm.endswith("#branch")
                    atol = 1e-12 if is_curr else 1e-6
                    max_r = 0.0
                    best_r: list[Any] | None = None
                    for a, b in zip(ra["data"][nm], rb["data"][nm]):
                        d = abs(a - b)
                        tol = 1e-3 * max(abs(a), abs(b)) + atol
                        ratio = d / tol
                        if ratio > max_r:
                            max_r = ratio
                            best_r = [fname, nm, "ac", d, ratio, abs(a), abs(b)]
                    if max_r > 1.0 and best_r is not None:
                        file_over = True
                        summary["over_tol_samples"].append(best_r)
            if file_over:
                summary["over_tol_raws"] += 1
            continue

        if (
            ra["names"] == rb["names"]
            and ra["npts"] == rb["npts"]
            and ra["data"] == rb["data"]
        ):
            summary["bit_same_raws"] += 1
            continue

        is_tran = "time" in ra["data"] and "time" in rb["data"]
        is_cap = fname.endswith("_op.raw")
        kind = "tran" if is_tran else ("op_cap" if is_cap else "dc_or_op")
        rtol = 1e-3 if is_tran else reltol_op
        file_over = False

        if is_tran and ra["npts"] > 1 and rb["npts"] > 1:
            ta, tb = ra["data"]["time"], rb["data"]["time"]
            same_grid = ta == tb
            for nm in ra["names"]:
                if nm == "time" or nm not in rb["data"]:
                    continue
                ya = ra["data"][nm]
                yb = rb["data"][nm] if same_grid else _interp(tb, rb["data"][nm], ta)
                is_curr = nm.startswith("i(") or nm.endswith("#branch")
                atol = 1e-12 if is_curr else 1e-6
                max_r = 0.0
                best_r = None
                max_d = 0.0
                best_d: list[Any] | None = None
                for a, b in zip(ya, yb):
                    d = abs(a - b)
                    tol = rtol * max(abs(a), abs(b)) + atol
                    ratio = d / tol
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
                for nm in ra["names"]:
                    if (
                        nm in ("frequency", "v-sweep", "i-sweep", "temp-sweep")
                        or nm not in rb["data"]
                    ):
                        continue
                    is_curr = nm.startswith("i(") or nm.endswith("#branch")
                    atol = 1e-12 if is_curr else 1e-6
                    max_r = 0.0
                    best_r = None
                    for a, b in zip(ra["data"][nm], rb["data"][nm]):
                        d = abs(a - b)
                        tol = rtol * max(abs(a), abs(b)) + atol
                        ratio = d / tol
                        if ratio > max_r:
                            max_r = ratio
                            best_r = [fname, nm, kind, d, ratio, a, b]
                    if max_r > 1.0 and best_r is not None:
                        file_over = True
                        summary["over_tol_samples"].append(best_r)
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
    out_path: Path | None,
) -> None:
    def run_text(
        binary: str, deck: str
    ) -> tuple[int, dict[str, float], list[dict[str, str]], str]:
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
            return proc.returncode, vals, _parse_klu_refine(proc.stderr), proc.stderr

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
            ngspice,
            chain_deck(wire_r, segs, "klu", "klu_refine=apply klu_refine_debug"),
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
            ngspice,
            mesh_deck(side, wire_r, spread, "klu_refine=apply klu_refine_debug"),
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

    payload = {"chains": chains, "meshes": meshes}
    text = json.dumps(payload, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def _discover_repo_requests(
    ws: Path, mismatch_only: bool, include_mismatch: bool
) -> tuple[list[tuple[str, str, str, str, bool]], dict[str, int]]:
    base = ws / "bazel-bin" / "blocks"
    first_entry: dict[tuple[str, bool, str], tuple[str, str, str, str, bool, int]] = {}
    raw_count = 0
    for p in sorted(base.rglob("*.binpb")):
        parent = p.parent.name
        is_mm = parent.startswith("mismatch_requests_")
        if mismatch_only and not is_mm:
            continue
        if not mismatch_only and not (
            parent.startswith("requests_") or (include_mismatch and is_mm)
        ):
            continue
        parts = p.relative_to(base).parts
        if len(parts) < 4:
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
        raw_count += 1
        key = (pdk, is_mm, p.name)
        if key not in first_entry:
            first_entry[key] = (block, pdk, suite, str(p), is_mm, p.stat().st_size)

    work = sorted(first_entry.values(), key=lambda x: x[5], reverse=True)
    return [(b, pdk, s, path, mm) for b, pdk, s, path, mm, _ in work], {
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
    ) = args
    deck, spiceinit = _decode_session_request(Path(path_str))
    m_rts = [float(x) for x in re.findall(r"reltol=([0-9eE.+-]+)", deck)]
    reltol_op = min(m_rts) if m_rts else 1e-6

    with (
        tempfile.TemporaryDirectory() as td_base,
        tempfile.TemporaryDirectory() as td_app,
    ):
        pa, pb = Path(td_base), Path(td_app)
        runs: dict[str, dict[str, Any]] = {}
        for tag, binary, td_p, inject in (
            ("baseline", baseline, pa, None),
            ("apply", ngspice, pb, "klu_refine=apply"),
        ):
            if spiceinit:
                (td_p / ".spiceinit").write_text("\n".join(spiceinit) + "\n")
            d_cur = deck.replace("@LEDARE_MODELS@", model_root).replace(
                "@LEDARE_OUTPUT@", "."
            )
            if inject and ".options klu" in d_cur:
                d_cur = d_cur.replace(".options klu", f".options klu {inject}", 1)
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
            except subprocess.TimeoutExpired:
                timed_out = True
                rc = -9
                out_all = ""
                klu_stderr = False
            dt = time.monotonic() - t0
            runs[tag] = {
                "rc": rc,
                "timeout": timed_out,
                "time": dt,
                "aborts": len(_ABORT_RE.findall(out_all)),
                "klu_stderr": klu_stderr,
            }
        cmp_res = _compare_dirs(pa, pb, reltol_op)

    return {
        "block": block,
        "pdk": pdk,
        "suite": suite,
        "is_mm": is_mm,
        "file": os.path.basename(path_str),
        "reltol_op": reltol_op,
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
    items, meta = _discover_repo_requests(ws, mismatch_only, include_mismatch)
    tasks = [
        (b, pdk, s, path, is_mm, baseline, ngspice, base_env, models[(pdk, is_mm)])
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

    summary = {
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
        "common_raws": sum(r["cmp"]["common_raws"] for r in results),
        "bit_same_raws": sum(r["cmp"]["bit_same_raws"] for r in results),
        "over_tol_raws": sum(r["cmp"]["over_tol_raws"] for r in results),
        "complex_raws": sum(r["cmp"]["complex_raws"] for r in results),
        "only_baseline_raws": sum(r["cmp"]["only_baseline_raws"] for r in results),
        "only_apply_raws": sum(r["cmp"]["only_apply_raws"] for r in results),
        "unreadable_raws": sum(r["cmp"]["unreadable_raws"] for r in results),
        "baseline_cpu_s": sum(r["baseline"]["time"] for r in results),
        "apply_cpu_s": sum(r["apply"]["time"] for r in results),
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
        pdk = "sky130A" if "sky130A" in str(p) else "gf180mcuD"
        is_mm = "mismatch_requests_" in str(p)
        model_root = models[(pdk, is_mm)]

        times: dict[str, list[float]] = {"baseline": [], "off": [], "apply": []}
        debug_lines: list[dict[str, str]] = []
        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            if spiceinit:
                (td_p / ".spiceinit").write_text("\n".join(spiceinit) + "\n")
            d_plain = deck.replace("@LEDARE_MODELS@", model_root).replace(
                "@LEDARE_OUTPUT@", "."
            )
            d_app = d_plain.replace(".options klu", ".options klu klu_refine=apply", 1)
            d_dbg = d_plain.replace(
                ".options klu",
                ".options klu klu_refine=apply klu_refine_debug",
                1,
            )
            (td_p / "plain.sp").write_text(d_plain)
            (td_p / "apply.sp").write_text(d_app)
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
            debug_lines = _parse_klu_refine(p_dbg.stderr)

            for _ in range(reps):
                for tag, binary, fname in (
                    ("baseline", baseline, "plain.sp"),
                    ("off", ngspice, "plain.sp"),
                    ("apply", ngspice, "apply.sp"),
                ):
                    t0 = time.monotonic()
                    subprocess.run(
                        [binary, "-b", fname],
                        cwd=td,
                        env=env,
                        capture_output=True,
                        text=True,
                        timeout=600,
                        check=False,
                    )
                    times[tag].append(time.monotonic() - t0)

        med = {k: statistics.median(v) for k, v in times.items()}
        rows.append(
            {
                "request": str(p),
                "median_s": med,
                "ratio_off_vs_baseline": (
                    med["off"] / med["baseline"] if med["baseline"] > 0 else 0.0
                ),
                "ratio_apply_vs_baseline": (
                    med["apply"] / med["baseline"] if med["baseline"] > 0 else 0.0
                ),
                "debug": debug_lines,
            }
        )
    text = json.dumps(rows, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ngspice", default=None, help="Override v2 ngspice binary")
    parser.add_argument(
        "--baseline",
        default=None,
        help="Optional baseline ngspice binary (defaults to --ngspice with klu_refine=off)",
    )
    parser.add_argument("--out", default=None, help="Optional JSON output path")
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("known", help="Known-answer linear chains and resistor meshes")

    p_repo = sub.add_parser("repo", help="Repo post-layout & sign-off comparison")
    p_repo.add_argument(
        "--workers",
        type=int,
        default=1,
        help="Worker processes (default 1 per single-CPU budget)",
    )
    p_repo.add_argument("--mismatch-only", action="store_true")
    p_repo.add_argument("--include-mismatch", action="store_true")

    p_cost = sub.add_parser("cost", help="Single-threaded quiet cost benchmark")
    p_cost.add_argument("--reps", type=int, default=5)
    p_cost.add_argument("requests", nargs="+")

    args = parser.parse_args()
    ws = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", os.getcwd()))
    ngspice, base_env = _resolve_ngspice(args.ngspice)
    baseline = os.path.abspath(args.baseline) if args.baseline else ngspice
    out_path = Path(args.out) if args.out else None

    if args.cmd == "known":
        _run_known(ngspice, baseline, base_env, out_path)
    elif args.cmd == "repo":
        _run_repo(
            ws,
            baseline,
            ngspice,
            base_env,
            args.workers,
            args.mismatch_only,
            args.include_mismatch,
            out_path,
        )
    elif args.cmd == "cost":
        _run_cost(ws, baseline, ngspice, base_env, args.requests, args.reps, out_path)


if __name__ == "__main__":
    main()
