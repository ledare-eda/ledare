# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Reproducible measurement harness for klu_refine.patch on this repository.

Subcommands:
  m1  Linear floating chains and resistor meshes against known exact answers.
  m3  Measure-mode scan across built `bazel-bin/blocks/.../*.binpb` post-layout
      and sign-off simulation requests (nominal or `--mismatch`), with optional
      `--compare-apply` representative output comparison.
  m6  Wall-time and Newton/GMRES iteration comparison (`off` vs `measure` vs
      `apply`) on specified built `.binpb` session requests.

Run via `bazel run //third_party/ngspice:klu_refine_study -- <subcommand> ...`
from the repository root after building the desired block simulation targets
and PDK model targets (`//pdks/gf180mcuD:gf180mcuD_models`,
`//pdks/sky130A:sky130A_models`, and `*_mismatch_models` for `--mismatch`).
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


def _workspace_root() -> Path:
    env_root = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    return Path(env_root) if env_root else Path.cwd()


def _resolve_ngspice(override: str | None) -> tuple[str, dict[str, str]]:
    if override:
        return os.path.abspath(override), {}
    rf = runfiles.Create()
    assert rf is not None
    loc = rf.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert loc is not None
    return loc, rf.EnvVars()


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
    files_a = {p.name for p in dir_a.iterdir() if p.suffix in (".raw", ".show")}
    files_b = {p.name for p in dir_b.iterdir() if p.suffix in (".raw", ".show")}
    common = sorted(files_a & files_b)
    summary: dict[str, Any] = {
        "common_raws": 0,
        "bit_same_raws": 0,
        "over_tol_raws": 0,
        "common_shows": 0,
        "exact_shows": 0,
        "max_v_info": None,
        "max_i_info": None,
        "max_cap_v_info": None,
        "max_tran_v_info": None,
        "max_tran_i_info": None,
    }
    max_v_ratio = 0.0
    max_i_ratio = 0.0
    max_cap_ratio = 0.0
    max_tv_ratio = 0.0
    max_ti_ratio = 0.0

    for fname in common:
        pa, pb = dir_a / fname, dir_b / fname
        if fname.endswith(".show"):
            summary["common_shows"] += 1
            if pa.read_bytes() == pb.read_bytes():
                summary["exact_shows"] += 1
            continue
        summary["common_raws"] += 1
        if pa.read_bytes() == pb.read_bytes():
            summary["bit_same_raws"] += 1
            continue
        ra, rb = _parse_raw(pa), _parse_raw(pb)
        if ra is None or rb is None or ra["complex"] or rb["complex"]:
            continue
        is_cap = fname.endswith("_op.raw")
        is_tran = "time" in ra["data"] and ra["npts"] > 1
        rtol = 1e-3 if is_tran else reltol_op
        file_over = False
        if is_tran:
            ta: list[float] = ra["data"]["time"]
            tb: list[float] = rb["data"]["time"]
            for nm in ra["names"]:
                if nm == "time" or nm not in rb["data"]:
                    continue
                ya: list[float] = ra["data"][nm]
                yb = _interp(tb, rb["data"][nm], ta)
                is_curr = nm.startswith("i(") or "#branch" in nm
                atol = 1e-12 if is_curr else 1e-6
                worst_d = 0.0
                worst_r = 0.0
                for va, vb in zip(ya, yb):
                    d = abs(va - vb)
                    tol = rtol * max(abs(va), abs(vb)) + atol
                    ratio = d / tol
                    if ratio > worst_r:
                        worst_r = ratio
                        worst_d = d
                if worst_r > 1.0:
                    file_over = True
                if is_curr and worst_r > max_ti_ratio:
                    max_ti_ratio = worst_r
                    summary["max_tran_i_info"] = [fname, nm, worst_d, worst_r]
                elif not is_curr and worst_r > max_tv_ratio:
                    max_tv_ratio = worst_r
                    summary["max_tran_v_info"] = [fname, nm, worst_d, worst_r]
        else:
            npts = min(ra["npts"], rb["npts"])
            for nm in ra["names"]:
                if nm not in rb["data"]:
                    continue
                is_curr = nm.startswith("i(") or "#branch" in nm
                atol = 1e-12 if is_curr else (1e-12 if reltol_op <= 1e-9 else 1e-6)
                for p in range(npts):
                    va = float(ra["data"][nm][p])
                    vb = float(rb["data"][nm][p])
                    d = abs(va - vb)
                    tol = rtol * max(abs(va), abs(vb)) + atol
                    ratio = d / tol
                    if ratio > 1.0:
                        file_over = True
                    if is_curr:
                        if ratio > max_i_ratio:
                            max_i_ratio = ratio
                            summary["max_i_info"] = [fname, nm, d, ratio]
                    elif is_cap:
                        if ratio > max_cap_ratio:
                            max_cap_ratio = ratio
                            summary["max_cap_v_info"] = [fname, nm, d, ratio]
                    else:
                        if ratio > max_v_ratio:
                            max_v_ratio = ratio
                            summary["max_v_info"] = [fname, nm, d, ratio]
        if file_over:
            summary["over_tol_raws"] += 1
    return summary


def _run_m1(ngspice: str, base_env: dict[str, str], out_path: Path | None) -> None:
    def run_text(deck: str) -> tuple[dict[str, float], list[dict[str, str]]]:
        with tempfile.TemporaryDirectory() as td:
            dpath = Path(td) / "deck.cir"
            dpath.write_text(deck)
            env = {**base_env, "HOME": td, "PATH": "/usr/bin:/bin"}
            proc = subprocess.run(
                [ngspice, "-b", "deck.cir"],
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
            return vals, _parse_klu_refine(proc.stderr)

    def chain_deck(wire_r: float, segs: int, solver: str, mode: str | None) -> str:
        opt = f".options {solver}" + (f" klu_refine={mode}" if mode else "")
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
            ".endc",
            ".end",
        ]
        return "\n".join([f"* chain R={wire_r} segs={segs}", *lines, ""])

    def mesh_deck(side: int, wire_r: float, spread: float, mode: str | None) -> str:
        opt = ".options klu" + (f" klu_refine={mode}" if mode else "")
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
            ".endc",
            ".end",
        ]
        return "\n".join([*lines, ""])

    chains: list[dict[str, Any]] = []
    for wire_r, segs in [
        (1e-3, 1),
        (1e-3, 5),
        (1e-2, 1),
        (1e-1, 1),
        (1.0, 1),
        (16.0, 1),
        (100.0, 1),
    ]:
        far = f"v(n{segs})"
        v_sp, _ = run_text(chain_deck(wire_r, segs, "sparse", None))
        v_off, _ = run_text(chain_deck(wire_r, segs, "klu", "off"))
        v_meas, kr_m = run_text(chain_deck(wire_r, segs, "klu", "measure"))
        v_app, kr_a = run_text(chain_deck(wire_r, segs, "klu", "apply"))
        chains.append(
            {
                "wire_r": wire_r,
                "segs": segs,
                "sparse_err": v_sp[far] - 3.3,
                "klu_off_err": v_off[far] - 3.3,
                "meas_eq_off": v_meas == v_off,
                "meas_max_dv": float(kr_m[0]["max_dv"]),
                "meas_over_tol": int(kr_m[0]["over_tol"]),
                "apply_err": v_app[far] - 3.3,
                "apply_gmres_steps": int(kr_a[0]["gmres_steps"]),
            }
        )

    meshes: list[dict[str, Any]] = []
    for side, wire_r, spread in [
        (10, 1e-3, 1.0),
        (30, 1e-3, 1.0),
        (30, 1e-2, 1.0),
        (30, 1.0, 1.0),
        (30, 1e-3, 100.0),
    ]:
        far = f"v(m_{side - 1}_{side - 1})"
        v_off, _ = run_text(mesh_deck(side, wire_r, spread, "off"))
        v_meas, kr_m = run_text(mesh_deck(side, wire_r, spread, "measure"))
        v_app, kr_a = run_text(mesh_deck(side, wire_r, spread, "apply"))
        meshes.append(
            {
                "side": side,
                "wire_r": wire_r,
                "spread": spread,
                "klu_off_err_far": v_off[far] - 2.64,
                "meas_eq_off": v_meas == v_off,
                "meas_max_dv": float(kr_m[0]["max_dv"]),
                "meas_over_tol": int(kr_m[0]["over_tol"]),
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
    ws: Path, mismatch_only: bool, include_mismatch: bool, compare_per_group: int
) -> tuple[list[tuple[str, str, str, str, bool, bool]], dict[str, int]]:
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

    counts: dict[tuple[str, str, str], int] = {}
    work: list[tuple[int, tuple[str, str, str, str, bool, bool]]] = []
    for block, pdk, suite, path, is_mm, sz in first_entry.values():
        bk = (block, pdk, suite)
        c = counts.get(bk, 0)
        always_cmp = (not is_mm) and (c < compare_per_group)
        counts[bk] = c + 1
        work.append((sz, (block, pdk, suite, path, is_mm, always_cmp)))
    work.sort(key=lambda x: x[0], reverse=True)
    return [w[1] for w in work], {
        "raw_requests_matched": raw_count,
        "unique_requests": len(work),
    }


def _m3_worker(args: tuple[Any, ...]) -> dict[str, Any]:
    (
        block,
        pdk,
        suite,
        path_str,
        is_mm,
        always_cmp,
        ngspice,
        base_env,
        model_root,
    ) = args
    deck, spiceinit = _decode_session_request(Path(path_str))
    has_klu = ".options klu" in deck
    reltol_match = re.search(r"option\s+reltol=([0-9eE.+-]+)", deck)
    reltol_op = float(reltol_match.group(1)) if reltol_match else 1e-6

    with tempfile.TemporaryDirectory() as td:
        td_path = Path(td)
        if spiceinit:
            (td_path / ".spiceinit").write_text("\n".join(spiceinit) + "\n")
        d_meas = deck.replace("@LEDARE_MODELS@", model_root).replace(
            "@LEDARE_OUTPUT@", "."
        )
        if has_klu:
            d_meas = d_meas.replace(
                ".options klu", ".options klu klu_refine=measure", 1
            )
        (td_path / "deck.sp").write_text(d_meas)
        env = {**base_env, "HOME": td, "PATH": "/usr/bin:/bin"}
        t0 = time.monotonic()
        try:
            proc = subprocess.run(
                [ngspice, "-b", "deck.sp"],
                cwd=td,
                env=env,
                capture_output=True,
                text=True,
                timeout=1200,
                check=False,
            )
            dt_m = time.monotonic() - t0
            timed_out = False
            krs = _parse_klu_refine(proc.stderr)
            aborts = sum(
                1
                for ln in proc.stderr.splitlines()
                if "run simulation(s) aborted" in ln
            )
        except subprocess.TimeoutExpired:
            dt_m = time.monotonic() - t0
            timed_out = True
            krs = []
            aborts = 1

    any_over = any(
        int(k.get("over_tol", 0)) > 0
        or int(k.get("over_points", 0)) > 0
        or int(k.get("steps_over_tol", 0)) > 0
        for k in krs
    )
    cmp_res: dict[str, Any] | None = None
    if has_klu and not timed_out and (always_cmp or any_over):
        with (
            tempfile.TemporaryDirectory() as td_off,
            tempfile.TemporaryDirectory() as td_app,
        ):
            for td_cur, mode in ((td_off, "off"), (td_app, "apply")):
                if spiceinit:
                    (Path(td_cur) / ".spiceinit").write_text(
                        "\n".join(spiceinit) + "\n"
                    )
                d_cur = deck.replace("@LEDARE_MODELS@", model_root).replace(
                    "@LEDARE_OUTPUT@", "."
                )
                if mode != "off":
                    d_cur = d_cur.replace(
                        ".options klu", f".options klu klu_refine={mode}", 1
                    )
                (Path(td_cur) / "deck.sp").write_text(d_cur)
                env = {**base_env, "HOME": td_cur, "PATH": "/usr/bin:/bin"}
                subprocess.run(
                    [ngspice, "-b", "deck.sp"],
                    cwd=td_cur,
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=1200,
                    check=False,
                )
            cmp_res = _compare_dirs(Path(td_off), Path(td_app), reltol_op)

    return {
        "block": block,
        "pdk": pdk,
        "suite": suite,
        "file": os.path.basename(path_str),
        "has_klu": has_klu,
        "timeout": timed_out,
        "aborts": aborts,
        "time_meas": dt_m,
        "krs": krs,
        "cmp": cmp_res,
    }


def _run_m3(
    ws: Path,
    ngspice: str,
    base_env: dict[str, str],
    workers: int,
    mismatch_only: bool,
    include_mismatch: bool,
    compare_per_group: int,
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
    items, meta = _discover_repo_requests(
        ws, mismatch_only, include_mismatch, compare_per_group
    )
    tasks = [
        (b, pdk, s, path, is_mm, cmp_flag, ngspice, base_env, models[(pdk, is_mm)])
        for b, pdk, s, path, is_mm, cmp_flag in items
    ]
    t0 = time.monotonic()
    results: list[dict[str, Any]] = []
    with cf.ProcessPoolExecutor(max_workers=workers) as ex:
        for res in ex.map(_m3_worker, tasks):
            results.append(res)

    op_dvs: list[float] = []
    op_over = 0
    dc_pts = 0
    dc_over = 0
    dc_max_dv = 0.0
    tran_steps = 0
    tran_over = 0
    tran_max_dv = 0.0
    over_cases: list[dict[str, Any]] = []
    m7_raws = m7_bit = m7_over = 0
    for r in results:
        for k in r["krs"]:
            kind = k.get("kind", "")
            dv = float(k.get("max_dv", 0.0))
            if kind in ("op", "tranop"):
                op_dvs.append(dv)
                if int(k.get("over_tol", 0)) > 0:
                    op_over += 1
                    over_cases.append(
                        {
                            "block": r["block"],
                            "pdk": r["pdk"],
                            "suite": r["suite"],
                            "kind": kind,
                            "max_dv": dv,
                            "max_ratio": float(k.get("max_ratio", 0.0)),
                            "node": k.get("node"),
                            "reltol": k.get("reltol"),
                            "file": r["file"],
                        }
                    )
            elif kind == "dc":
                dc_pts += int(k.get("points", 0))
                dc_over += int(k.get("over_points", 0))
                dc_max_dv = max(dc_max_dv, dv)
            elif kind == "tran":
                tran_steps += int(k.get("accepted", 0))
                tran_over += int(k.get("steps_over_tol", 0))
                tran_max_dv = max(tran_max_dv, dv)
        if r["cmp"] is not None:
            m7_raws += r["cmp"]["common_raws"]
            m7_bit += r["cmp"]["bit_same_raws"]
            m7_over += r["cmp"]["over_tol_raws"]

    op_dvs.sort()

    def pct(arr: list[float], p: float) -> float:
        return arr[min(len(arr) - 1, int(len(arr) * p))] if arr else 0.0

    summary = {
        "meta": meta,
        "wall_s": time.monotonic() - t0,
        "timeouts": sum(1 for r in results if r["timeout"]),
        "aborts": sum(r["aborts"] for r in results),
        "op_count": len(op_dvs),
        "op_over_tol": op_over,
        "op_dv_quantiles": {
            "p50": pct(op_dvs, 0.5),
            "p90": pct(op_dvs, 0.9),
            "p95": pct(op_dvs, 0.95),
            "p99": pct(op_dvs, 0.99),
            "p999": pct(op_dvs, 0.999),
            "max": op_dvs[-1] if op_dvs else 0.0,
        },
        "dc_pts": dc_pts,
        "dc_over": dc_over,
        "dc_max_dv": dc_max_dv,
        "tran_steps": tran_steps,
        "tran_over_steps": tran_over,
        "tran_max_dv": tran_max_dv,
        "over_cases": over_cases,
        "m7_raws": m7_raws,
        "m7_bit_same": m7_bit,
        "m7_over_tol": m7_over,
    }
    text = json.dumps(summary, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def _run_m6(
    ws: Path,
    ngspice: str,
    base_env: dict[str, str],
    requests: list[str],
    trials: int,
    out_path: Path | None,
) -> None:
    rows: list[dict[str, Any]] = []
    for req_str in requests:
        req = Path(req_str)
        if not req.is_absolute():
            req = ws / req
        pdk = "sky130A" if "_sky130A_" in str(req) else "gf180mcuD"
        is_mm = "mismatch_requests_" in str(req)
        model_root = str(
            ws
            / "bazel-bin"
            / "pdks"
            / pdk
            / f"{pdk}_{'mismatch_' if is_mm else ''}models"
        )
        deck, spiceinit = _decode_session_request(req)
        entry: dict[str, Any] = {"request": str(req), "modes": {}}
        for mode in ("off", "measure", "apply"):
            walls: list[float] = []
            krs: list[dict[str, str]] = []
            for _ in range(trials):
                with tempfile.TemporaryDirectory() as td:
                    if spiceinit:
                        (Path(td) / ".spiceinit").write_text(
                            "\n".join(spiceinit) + "\n"
                        )
                    d = deck.replace("@LEDARE_MODELS@", model_root).replace(
                        "@LEDARE_OUTPUT@", "."
                    )
                    if mode != "off":
                        d = d.replace(
                            ".options klu", f".options klu klu_refine={mode}", 1
                        )
                    (Path(td) / "deck.sp").write_text(d)
                    env = {**base_env, "HOME": td, "PATH": "/usr/bin:/bin"}
                    t0 = time.monotonic()
                    proc = subprocess.run(
                        [ngspice, "-b", "deck.sp"],
                        cwd=td,
                        env=env,
                        capture_output=True,
                        text=True,
                        timeout=600,
                        check=False,
                    )
                    walls.append(time.monotonic() - t0)
                    krs = _parse_klu_refine(proc.stderr)
            entry["modes"][mode] = {
                "wall_median": statistics.median(walls),
                "iters": sum(int(k.get("iters", 0)) for k in krs),
                "solves": sum(int(k.get("solves", 0)) for k in krs),
                "gmres_steps": sum(int(k.get("gmres_steps", 0)) for k in krs),
            }
        rows.append(entry)
    text = json.dumps(rows, indent=2)
    if out_path:
        out_path.write_text(text)
    print(text)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ngspice", default=None, help="Optional ngspice binary path.")
    parser.add_argument("--out", default=None, help="Optional JSON output file path.")
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("m1", help="Run M1 linear chains and floating resistor meshes.")

    p_m3 = sub.add_parser("m3", help="Run M3 measure-mode scan over repo requests.")
    p_m3.add_argument("--workers", type=int, default=8)
    p_m3.add_argument("--mismatch-only", action="store_true")
    p_m3.add_argument("--include-mismatch", action="store_true")
    p_m3.add_argument("--compare-per-group", type=int, default=2)

    p_m6 = sub.add_parser("m6", help="Run M6 timing benchmark on repo requests.")
    p_m6.add_argument("--trials", type=int, default=3)
    p_m6.add_argument("requests", nargs="+")

    args = parser.parse_args()
    ws = _workspace_root()
    ngspice, base_env = _resolve_ngspice(args.ngspice)
    out_path = Path(args.out) if args.out else None

    if args.cmd == "m1":
        _run_m1(ngspice, base_env, out_path)
    elif args.cmd == "m3":
        _run_m3(
            ws,
            ngspice,
            base_env,
            args.workers,
            args.mismatch_only,
            args.include_mismatch,
            args.compare_per_group,
            out_path,
        )
    elif args.cmd == "m6":
        _run_m6(ws, ngspice, base_env, args.requests, args.trials, out_path)


if __name__ == "__main__":
    main()
