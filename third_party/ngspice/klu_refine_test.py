# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for klu_refine.patch (v3, DC-only KLU refinement).

Verifies exact double-double LU matrix accumulation for handled linear
conductance elements, branch-wise double-double residual evaluation,
KLU-preconditioned restarted GMRES with strict residual-improvement acceptance,
singular-factorization stock retry, and the opt-in nonlinear KCL/KVL
convergence guard (`klu_refine_kcl=off|on`) under `.options klu`:

1. Linear floating chains (`1 mOhm` to `100 Ohm` and five `1 mOhm` wires in
   series, exact answer `3.3 V`): `apply` recovers `3.3 V` to `1e-10 V` with
   zero stderr output by default; `off` matches the default and emits no
   diagnostics; `klu_refine_debug` emits one per-`NIiter` summary line.
2. Floating resistor meshes (`10x10` at `1 mOhm`, `30x30` at `10 mOhm` and
   `1 Ohm`, exact corner voltage `2.64 V`): `apply` recovers `2.64 V` to
   `1e-10 V`.
3. Review counterexamples and linear conductance coverage:
   - `cancel.cir`: cancelling `±1 nOhm` resistors on a `1 V` rail (`-1 nA`).
   - `order-active.cir`: netlist-order-invariant `2^-30 Ohm` + `-2^30 S` VCCS.
   - `switch.cir` and `csw.cir`: closed positive-resistance `SW` and `CSW`
     linking weakly held nodes (exact `1.0 V`; no spurious singularity).
   - `switchdiode.cir`: closed `SW` + reverse-biased diode (exact `-1.0 V`,
     matching stock `off` without erasing diode `gmin` in `A_dev`).
   - `newwrong.cir`, `wrong-answer.cir`, `newsingular.cir`: active VCCS +
     resistor cancellation cases (exact `1.0 V`).
   - `overflow.cir`: closed `SW` at `1e306 V` (finite exact `1e306 V` under
     both `klu_refine_kcl=off` and `klu_refine_kcl=on`, zero overflow).
4. Stock retry on exact-zero LU cancellation:
   - `retry.cir` (linear) and `nl_retry.cir` (with nonlinear diode evolving
     `CKTstate0`): exact double-double sum is `0` while stock sequential
     rounding retains `-2^-53`; `apply` rolls back state, retries on stock
     (including KLU's 1x1 zero-pivot `klu_refactor` path), reports
     `retries > 0`, and matches `off`.
5. Reachable PDK device-internal ohmic deferrals with zero external wire
   resistors:
   - `dioload.c` (`dio` `rs=1m` symmetric reverse-biased pair: exact `1.65 V`).
   - `b4v6ld.c` (`bsim4v6` `gdpr`/`gspr` two off PMOS: matches stock
     forced-source reference where `off` aborts).
   - `b4v5ld.c` (`bsim4v5` `rbodyMod=1` floating bulk: matches stock
     forced-source reference where `off` aborts).
6. Independent two-PMOS grid (`nrd in {0, 0.2}`, 5 wires `1 mOhm..1 kOhm`):
   verifies `off` aborts on 12 of 14 cases while `apply` solves all 14 to the
   stock forced-source bisection reference.
7. DC-only isolation: `tran` refines only `tranop`, `tran ... uic` emits zero
   debug lines and matches `off` verbatim, and `ac` small-signal loads are
   untouched.
8. Nonlinear KCL/KVL guard (`klu_refine_kcl=off|on`):
   - `diode.cir`: default `klu_refine_kcl=off` matches `off` identically;
     `klu_refine_kcl=on` tightens KCL with `kcl_rejects > 0`.
   - `rail.cir`: `klu_refine_kcl=on` passes with `kcl_rejects == 0` and exact
     `-50 pA`.
   - Hermetic BSIM4v5 non-root trap at `reltol=1e-3`: `klu_refine_kcl=on`
     rejects the `+31.1 V` non-root state and converges to `0 V`.
   - `nonfinite_kcl.cir`: cancelling `±1e10 S` VCCSs at `1e306 V` overflow the
     KCL residual; `klu_refine_kcl=on` increments `kcl_nonfinite > 0` and falls
     back to stock `NIconvTest` instead of rejecting.
9. `dc` sweep, `.nodeset`, `.ic`, `rshunt`, `gshunt`, `VCCS`, inductor,
   runtime toggling & re-source state isolation, unknown-mode rejection for
   both `klu_refine` and `klu_refine_kcl`, and SPARSE pass-through.

No test depends on PDK files, so results hold across platforms.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

_KV_RE = re.compile(r"([a-zA-Z0-9_]+)=([^\s]+)")
_ABORT_RE = re.compile(r"simulation\(s\)\s+aborted", re.IGNORECASE)


def _run_ngspice(
    deck: str, extra_files: dict[str, str] | None = None
) -> tuple[subprocess.CompletedProcess[str], dict[str, str]]:
    files = runfiles.Create()
    assert files is not None
    ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert ngspice is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        (directory / "deck.cir").write_text(deck)
        if extra_files:
            for name, content in extra_files.items():
                (directory / name).write_text(content)
        ran = subprocess.run(
            [ngspice, "-b", "deck.cir"],
            cwd=directory,
            env={
                **files.EnvVars(),
                "HOME": str(directory),
                "PATH": "/usr/bin:/bin",
            },
            capture_output=True,
            text=True,
            check=False,
        )
        outputs = {
            path.name: path.read_text()
            for path in directory.iterdir()
            if path.suffix == ".txt"
        }
    return ran, outputs


def _printed_values(text: str) -> dict[str, float]:
    return {
        name: float(value)
        for name, value in re.findall(r"^(\S+) = (\S+)$", text, re.MULTILINE)
    }


def _parse_klu_refine_lines(stderr: str) -> list[dict[str, str]]:
    records: list[dict[str, str]] = []
    for line in stderr.splitlines():
        stripped = line.strip()
        if not stripped.startswith("klu_refine:"):
            continue
        body = stripped[len("klu_refine:") :].strip()
        records.append({k: v for k, v in _KV_RE.findall(body)})
    return records


def _chain_deck(
    wire_r: float, segments: int, mode: str | None, debug: bool = False
) -> str:
    opt = ".options klu"
    if mode is not None:
        opt += f" klu_refine={mode}"
    if debug:
        opt += " klu_refine_debug"
    lines = [
        f"* linear floating chain R={wire_r} segs={segments}",
        opt,
        "V1 src 0 3.3",
        "Rbias src n0 500G",
    ]
    for idx in range(segments):
        lines.append(f"Rw{idx} n{idx} n{idx + 1} {wire_r}")
    nodes = " ".join(f"v(n{i})" for i in range(segments + 1))
    lines.extend(
        [
            ".control",
            "set numdgt=15",
            "option reltol=1e-6",
            "op",
            f"print {nodes} > ./out.txt",
            ".endc",
            ".end",
            "",
        ]
    )
    return "\n".join(lines)


def _mesh_deck(side: int, wire_r: float, mode: str | None) -> str:
    opt = f".options klu klu_refine={mode}" if mode is not None else ".options klu"
    lines = [
        f"* {side}x{side} floating resistor mesh R={wire_r}",
        opt,
        "V1 src 0 3.3",
        "Rhi src m_0_0 1T",
        f"Rlo m_{side - 1}_{side - 1} 0 4T",
    ]
    idx = 0
    for r in range(side):
        for c in range(side):
            if c + 1 < side:
                lines.append(f"Rh{idx} m_{r}_{c} m_{r}_{c + 1} {wire_r}")
                idx += 1
            if r + 1 < side:
                lines.append(f"Rv{idx} m_{r}_{c} m_{r + 1}_{c} {wire_r}")
                idx += 1
    mid = side // 2
    lines.extend(
        [
            ".control",
            "set numdgt=15",
            "option reltol=1e-6",
            "op",
            f"print v(m_0_0) v(m_{mid}_{mid}) v(m_{side - 1}_{side - 1}) > ./out.txt",
            ".endc",
            ".end",
            "",
        ]
    )
    return "\n".join(lines)


def _bisect_zero(
    probe_fn: Callable[[float], float],
    lo: float,
    hi: float,
    steps: int = 44,
) -> float:
    f_lo = probe_fn(lo)
    f_hi = probe_fn(hi)
    if f_lo * f_hi >= 0.0:
        raise AssertionError(f"Root not bracketed on [{lo}, {hi}]: {f_lo}, {f_hi}")
    for _ in range(steps):
        mid = 0.5 * (lo + hi)
        f_mid = probe_fn(mid)
        if f_mid == 0.0:
            return mid
        if (f_lo > 0.0 and f_mid > 0.0) or (f_lo < 0.0 and f_mid < 0.0):
            lo, f_lo = mid, f_mid
        else:
            hi, f_hi = mid, f_mid
    return 0.5 * (lo + hi)


class KluRefineTest(unittest.TestCase):
    def test_linear_chains_apply_quiet_debug_and_off(self) -> None:
        cases: list[tuple[float, int]] = [
            (1e-3, 1),
            (1e-3, 5),
            (1e-2, 1),
            (1e-1, 1),
            (1.0, 1),
            (16.0, 1),
            (100.0, 1),
        ]
        exact = 3.3
        for wire_r, segs in cases:
            with self.subTest(wire_r=wire_r, segments=segs):
                ran_def, out_def = _run_ngspice(_chain_deck(wire_r, segs, None))
                ran_off, out_off = _run_ngspice(_chain_deck(wire_r, segs, "off"))
                ran_app, out_app = _run_ngspice(_chain_deck(wire_r, segs, "apply"))
                ran_dbg, out_dbg = _run_ngspice(
                    _chain_deck(wire_r, segs, "apply", debug=True)
                )

                for label, ran in (
                    ("default", ran_def),
                    ("off", ran_off),
                    ("apply", ran_app),
                    ("debug", ran_dbg),
                ):
                    self.assertEqual(
                        ran.returncode, 0, f"{label}: {ran.stdout}\n{ran.stderr}"
                    )

                self.assertEqual(out_def["out.txt"], out_off["out.txt"])
                self.assertEqual(ran_def.stderr.strip(), "")
                self.assertEqual(ran_off.stderr.strip(), "")

                self.assertEqual(ran_app.stderr.strip(), "")
                self.assertEqual(out_app["out.txt"], out_dbg["out.txt"])
                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)

                dbg_recs = _parse_klu_refine_lines(ran_dbg.stderr)
                self.assertEqual(len(dbg_recs), 1, ran_dbg.stderr)
                self.assertEqual(dbg_recs[0]["mode"], "op")
                self.assertEqual(dbg_recs[0]["status"], "ok")
                self.assertEqual(int(dbg_recs[0]["err"]), 0)
                self.assertEqual(int(dbg_recs[0]["retries"]), 0)
                self.assertEqual(int(dbg_recs[0]["kcl_nonfinite"]), 0)
                self.assertEqual(int(dbg_recs[0]["eval_fail"]), 0)

    def test_floating_meshes_apply(self) -> None:
        exact = 2.64
        for side, wire_r in ((10, 1e-3), (30, 1e-2), (30, 1.0)):
            with self.subTest(side=side, wire_r=wire_r):
                ran_app, out_app = _run_ngspice(_mesh_deck(side, wire_r, "apply"))
                self.assertEqual(
                    ran_app.returncode, 0, f"{ran_app.stdout}\n{ran_app.stderr}"
                )
                self.assertEqual(ran_app.stderr.strip(), "")
                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)

    def test_review_counterexamples_exact_accumulation_and_switches(self) -> None:
        # 1. cancel.cir: cancelling +-1 nOhm branches across 1 V rail -> -1 nA.
        cancel_deck = """* Driven rail with cancelling resistors (cancel.cir)
.options klu klu_refine=apply gminsteps=0 srcsteps=0
V1 n 0 1
Rs n 0 1g
Rp n 0 1n
Rm n 0 -1n
.control
set numdgt=16
op
print v(n) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_c, out_c = _run_ngspice(cancel_deck)
        self.assertEqual(ran_c.returncode, 0, ran_c.stdout + ran_c.stderr)
        self.assertEqual(ran_c.stderr.strip(), "")
        vals_c = _printed_values(out_c["out.txt"])
        self.assertAlmostEqual(vals_c["v(n)"], 1.0, delta=1e-14)
        self.assertAlmostEqual(vals_c["i(v1)"], -1e-9, delta=1e-18)

        # 2. order-active.cir: exact 2^-30 Ohm + -2^30 S VCCS in both orders.
        for label, order in (
            (
                "Rs_first",
                "Rs n 0 5592405.333333333333333\nRp n 0 9.31322574615478515625e-10",
            ),
            (
                "Rp_first",
                "Rp n 0 9.31322574615478515625e-10\nRs n 0 5592405.333333333333333",
            ),
        ):
            with self.subTest(case="order", order=label):
                order_deck = f"""* Order-sensitive VCCS with two resistors ({label})
.options klu klu_refine=apply gminsteps=0 srcsteps=0
I1 0 n 1.78813934326171875e-7
{order}
G1 n 0 n 0 -1073741824
.control
set numdgt=16
op
print v(n) > ./out.txt
quit
.endc
.end
"""
                ran_o, out_o = _run_ngspice(order_deck)
                self.assertEqual(ran_o.returncode, 0, ran_o.stdout + ran_o.stderr)
                self.assertEqual(ran_o.stderr.strip(), "")
                self.assertAlmostEqual(
                    _printed_values(out_o["out.txt"])["v(n)"], 1.0, delta=1e-12
                )

        # 3. switch.cir: closed SW + two 2^43 Ohm hold resistors -> exact 1.0 V.
        for label, stepping in (
            ("direct_only", "gminsteps=0 srcsteps=0"),
            ("default", ""),
        ):
            with self.subTest(case="switch", stepping=label):
                switch_deck = f"""* Passive switch and two parallel hold resistors (switch.cir)
Vctrl c 0 1
S1 n m c 0 swmod ON
.model swmod sw (ron=0.0009765625 roff=1e12 vt=0.5)
R1 n 0 8796093022208
R2 n 0 8796093022208
I1 0 n 2.2737367544323206e-13
.options klu klu_refine=apply klu_refine_debug {stepping}
.control
set numdgt=16
op
print v(n) v(m) > ./out.txt
quit
.endc
.end
"""
                ran_sw, out_sw = _run_ngspice(switch_deck)
                self.assertEqual(ran_sw.returncode, 0, ran_sw.stdout + ran_sw.stderr)
                vals_sw = _printed_values(out_sw["out.txt"])
                self.assertAlmostEqual(vals_sw["v(n)"], 1.0, delta=1e-12)
                self.assertAlmostEqual(vals_sw["v(m)"], 1.0, delta=1e-12)
                recs = _parse_klu_refine_lines(ran_sw.stderr)
                self.assertEqual(len(recs), 1, ran_sw.stderr)
                self.assertEqual(int(recs[0]["retries"]), 0)

        # 4. csw.cir: closed CSW + two 2^43 Ohm hold resistors -> exact 1.0 V.
        csw_deck = """* Current-controlled switch with two parallel hold resistors
Vctrl c 0 1
Rctrl c 0 1
W1 n m Vctrl cswmod ON
.model cswmod csw (ron=0.0009765625 roff=1e12 it=-0.5)
R1 n 0 8796093022208
R2 n 0 8796093022208
I1 0 n 2.2737367544323206e-13
.options klu klu_refine=apply gminsteps=0 srcsteps=0
.control
set numdgt=16
op
print v(n) v(m) > ./out.txt
quit
.endc
.end
"""
        ran_csw, out_csw = _run_ngspice(csw_deck)
        self.assertEqual(ran_csw.returncode, 0, ran_csw.stdout + ran_csw.stderr)
        vals_csw = _printed_values(out_csw["out.txt"])
        self.assertAlmostEqual(vals_csw["v(n)"], 1.0, delta=1e-12)
        self.assertAlmostEqual(vals_csw["v(m)"], 1.0, delta=1e-12)

        # 5. switchdiode.cir: closed SW + reverse-biased diode -> exact -1.0 V.
        switchdiode_deck = """* Passive switch and diode leakage (switchdiode.cir)
Vctl c 0 1
S1 n m c 0 swmod ON
.model swmod sw(ron=0.0009765625 roff=1e12 vt=0.5)
D1 n 0 dmod
.model dmod d(is=1e-30)
R1 n 0 2706490160679.3848
I1 n 0 4.5474735088646412e-13
.options klu klu_refine=apply gmin=8.526512829121202e-14 gminsteps=0 srcsteps=0
.control
set numdgt=16
op
print v(n) v(m) > ./out.txt
quit
.endc
.end
"""
        ran_sd, out_sd = _run_ngspice(switchdiode_deck)
        self.assertEqual(ran_sd.returncode, 0, ran_sd.stdout + ran_sd.stderr)
        self.assertEqual(ran_sd.stderr.strip(), "")
        vals_sd = _printed_values(out_sd["out.txt"])
        self.assertAlmostEqual(vals_sd["v(n)"], -1.0, delta=1e-12)
        self.assertAlmostEqual(vals_sd["v(m)"], -1.0, delta=1e-12)

        # 6. newwrong.cir, wrong-answer.cir, newsingular.cir -> exact 1.0 V.
        vccs_cases = {
            "newwrong": (
                "I1 0 n 1e-8\n"
                "Rpos n 0 9.31322574615478515625e-10\n"
                "Ghold n 0 n 0 1e-8\n"
                "Gcancel n 0 n 0 -1073741824\n"
            ),
            "wrong_answer": (
                "I1 0 n 1.5e-7\n"
                "Rpos n 0 9.31322574615478515625e-10\n"
                "Ghold n 0 n 0 1.5e-7\n"
                "Gcancel n 0 n 0 -1073741824\n"
            ),
            "newsingular": (
                "I1 0 n 1e-8\n"
                "Rpos n 0 9.31322574615478515625e-10\n"
                "Gcancel n 0 n 0 -1073741824\n"
                "Ghold n 0 n 0 1e-8\n"
            ),
        }
        for name, body in vccs_cases.items():
            with self.subTest(case=name):
                deck = f"""* {name}
.options klu klu_refine=apply gminsteps=0 srcsteps=0
{body}
.control
set numdgt=16
op
print v(n) > ./out.txt
quit
.endc
.end
"""
                ran_v, out_v = _run_ngspice(deck)
                self.assertEqual(ran_v.returncode, 0, ran_v.stdout + ran_v.stderr)
                self.assertEqual(ran_v.stderr.strip(), "")
                self.assertAlmostEqual(
                    _printed_values(out_v["out.txt"])["v(n)"], 1.0, delta=1e-12
                )

        # 7. overflow.cir: closed SW at 1e306 V passes under kcl=off and kcl=on.
        for kcl in ("off", "on"):
            with self.subTest(case="overflow", kcl=kcl):
                ov_deck = f"""* Equal voltages at 1e306 V across closed switch (overflow.cir)
Vctl c 0 1
S1 n m c 0 swmod ON
.model swmod sw(ron=0.0009765625 roff=1e12 vt=0.5)
R1 n 0 1
I1 0 n 1e306
.options klu klu_refine=apply klu_refine_kcl={kcl} klu_refine_debug gminsteps=0 srcsteps=0
.control
set numdgt=16
op
print v(n) v(m) > ./out.txt
quit
.endc
.end
"""
                ran_ov, out_ov = _run_ngspice(ov_deck)
                self.assertEqual(ran_ov.returncode, 0, ran_ov.stdout + ran_ov.stderr)
                vals_ov = _printed_values(out_ov["out.txt"])
                self.assertAlmostEqual(vals_ov["v(n)"] / 1e306, 1.0, delta=1e-12)
                self.assertAlmostEqual(vals_ov["v(m)"] / 1e306, 1.0, delta=1e-12)
                recs_ov = _parse_klu_refine_lines(ran_ov.stderr)
                self.assertEqual(len(recs_ov), 1, ran_ov.stderr)
                self.assertEqual(int(recs_ov[0]["kcl_rejects"]), 0)
                self.assertEqual(int(recs_ov[0]["kcl_nonfinite"]), 0)

    def test_stock_retry_on_exact_zero_pivot(self) -> None:
        # Exact sum 1 + 2^-53 - 1 - 2^-53 = 0 cancels in double-double while
        # stock rounds (1 + 2^-53) -> 1 leaving -2^-53. Apply rolls back and
        # retries each iteration on stock (covering both SMPreorder E_SINGULAR
        # and KLU_refactor's silent 1x1 zero-pivot Inf path) and matches off.
        retry_tmpl = """* Exact zero-pivot cancellation triggering stock retry
.options klu {opt}
I1 0 a 1e-15
R1 a 0 1
R2 a 0 9007199254740992
G1 a 0 a 0 -1
G2 a 0 a 0 -1.1102230246251565404236316680908203125e-16
{extra}
.control
set numdgt=16
op
print {nodes} > ./out.txt
quit
.endc
.end
"""
        for label, extra, nodes in (
            ("linear", "", "v(a)"),
            (
                "nonlinear_diode",
                "V1 b 0 1\nR3 b c 1k\nD1 c 0 dmod\n.model dmod d(is=1e-14 rs=10)",
                "v(a) v(c)",
            ),
        ):
            with self.subTest(case=label):
                ran_off, out_off = _run_ngspice(
                    retry_tmpl.format(opt="klu_refine=off", extra=extra, nodes=nodes)
                )
                ran_app, out_app = _run_ngspice(
                    retry_tmpl.format(
                        opt="klu_refine=apply klu_refine_debug",
                        extra=extra,
                        nodes=nodes,
                    )
                )
                self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
                self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
                self.assertEqual(out_off["out.txt"], out_app["out.txt"])
                recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(recs), 1, ran_app.stderr)
                self.assertEqual(recs[0]["status"], "ok")
                self.assertEqual(int(recs[0]["retries"]), int(recs[0]["iters"]))
                self.assertGreaterEqual(int(recs[0]["retries"]), 3)

    def test_device_internal_ohmic_branches_without_wire_resistors(self) -> None:
        # 1. dio/dioload.c gspr: two identical reverse-biased diodes (rs=1m),
        #    zero external wire resistors -> analytic midpoint is 1.65 V.
        dio_tmpl = """* Pure diode series resistance test (zero external wires)
.options klu {opt}
Vdd vdd 0 3.3
Dtop mid vdd dmod
Dbot 0 mid dmod
.model dmod d(level=3 is=1e-18 rs=1m)
.control
set numdgt=16
option reltol=1e-6
op
print v(mid) > ./out.txt
quit
.endc
.end
"""
        ran_d_off, out_d_off = _run_ngspice(dio_tmpl.format(opt="klu_refine=off"))
        ran_d_app, out_d_app = _run_ngspice(dio_tmpl.format(opt="klu_refine=apply"))
        self.assertEqual(ran_d_off.returncode, 0, ran_d_off.stderr)
        self.assertEqual(ran_d_app.returncode, 0, ran_d_app.stderr)
        self.assertEqual(ran_d_app.stderr.strip(), "")
        self.assertGreater(
            abs(_printed_values(out_d_off["out.txt"])["v(mid)"] - 1.65), 1e-4
        )
        self.assertAlmostEqual(
            _printed_values(out_d_app["out.txt"])["v(mid)"], 1.65, delta=1e-10
        )

        # 2. bsim4v6/b4v6ld.c gdpr/gspr: two off series BSIM4v6 PMOS (rsh=0.01,
        #    nrd=nrs=0.2), zero external wire resistors.
        b4v6_model = (
            ".model pmod pmos level=54 version=4.6 "
            "vth0=-0.7 rsh=0.01 rdsmod=0 toxm=7e-9 toxe=7e-9"
        )

        def b4v6_probe(v_mid: float) -> float:
            deck = f"""* stock forced-source reference for BSIM4v6
.options klu klu_refine=off
Vdd vdd 0 3.3
Vprobe mid 0 {v_mid:.15g}
Mtop mid vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
Mbot 0 vdd mid vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
{b4v6_model}
.control
set numdgt=16
option reltol=1e-9 vntol=1e-12 abstol=1e-15
op
print i(vprobe) > ./out.txt
quit
.endc
.end
"""
            ran, out = _run_ngspice(deck)
            self.assertEqual(ran.returncode, 0, ran.stderr)
            return _printed_values(out["out.txt"])["i(vprobe)"]

        v_ref_46 = _bisect_zero(b4v6_probe, 0.0, 3.3)
        b4v6_tmpl = f"""* Pure BSIM4v6 gdpr/gspr test (zero external wires)
.options klu {{opt}}
Vdd vdd 0 3.3
Mtop mid vdd vdd vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0.2 nrs=0.2
Mbot 0 vdd mid vdd pmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0.2 nrs=0.2
{b4v6_model}
.control
set numdgt=16
option reltol=1e-6
op
print v(mid) > ./out.txt
quit
.endc
.end
"""
        ran_46_off, _ = _run_ngspice(b4v6_tmpl.format(opt="klu_refine=off"))
        self.assertTrue(
            _ABORT_RE.search(ran_46_off.stdout + ran_46_off.stderr),
            "Expected BSIM4v6 plain KLU to abort",
        )
        ran_46_app, out_46_app = _run_ngspice(b4v6_tmpl.format(opt="klu_refine=apply"))
        self.assertEqual(ran_46_app.returncode, 0, ran_46_app.stderr)
        self.assertEqual(ran_46_app.stderr.strip(), "")
        self.assertAlmostEqual(
            _printed_values(out_46_app["out.txt"])["v(mid)"], v_ref_46, delta=1e-6
        )

        # 3. bsim4v5/b4v5ld.c rbodyMod=1: floating bulk with 1 mOhm body
        #    resistors, zero external wire resistors.
        b4v5_body_model = (
            ".model nmod nmos level=54 version=4.5 vth0=0.5 "
            "rdsmod=0 rgatemod=0 rbodymod=1 rbpb=1m rbpd=1m rbps=1m rbdb=1m rbsb=1m "
            "toxm=4e-9 toxe=4e-9"
        )

        def body_probe(v_b: float) -> float:
            deck = f"""* stock forced-source reference for BSIM4v5 rbodyMod=1
.options klu klu_refine=off
Vdd vdd 0 1.8
Vsub src 0 -0.2
Rbias src b0 500G
Vprobe b0 0 {v_b:.15g}
M1 vdd 0 0 b0 nmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
.model nmod nmos level=54 version=4.5 vth0=0.5 rdsmod=0 rgatemod=0 rbodymod=0 toxm=4e-9 toxe=4e-9
.control
set numdgt=16
option reltol=1e-9 vntol=1e-12 abstol=1e-15
op
print i(vprobe) > ./out.txt
quit
.endc
.end
"""
            ran, out = _run_ngspice(deck)
            self.assertEqual(ran.returncode, 0, ran.stderr)
            return _printed_values(out["out.txt"])["i(vprobe)"]

        v_ref_body = _bisect_zero(body_probe, -0.2, 1.0)
        body_tmpl = f"""* Pure BSIM4v5 rbodyMod=1 test
.options klu {{opt}}
Vdd vdd 0 1.8
Vsub src 0 -0.2
Rbias src b0 500G
M1 vdd 0 0 b0 nmod w=4u l=0.5u ad=2p pd=6u as=2p ps=6u nrd=0 nrs=0
{b4v5_body_model}
.control
set numdgt=16
option reltol=1e-6
op
print v(b0) > ./out.txt
quit
.endc
.end
"""
        ran_b_off, _ = _run_ngspice(body_tmpl.format(opt="klu_refine=off"))
        self.assertTrue(
            _ABORT_RE.search(ran_b_off.stdout + ran_b_off.stderr),
            "Expected BSIM4v5 rbodyMod=1 plain KLU to abort",
        )
        ran_b_app, out_b_app = _run_ngspice(body_tmpl.format(opt="klu_refine=apply"))
        self.assertEqual(ran_b_app.returncode, 0, ran_b_app.stderr)
        self.assertEqual(ran_b_app.stderr.strip(), "")
        self.assertAlmostEqual(
            _printed_values(out_b_app["out.txt"])["v(b0)"], v_ref_body, delta=1e-5
        )

    def test_two_off_pmos_against_independent_forced_source_reference(self) -> None:
        model_card = (
            ".model pmod pmos level=54 version=4.5 "
            "vth0=-0.7 rsh=7 rdsmod=0 toxm=7e-9 toxe=7e-9"
        )

        def forced_current(v_mid: float) -> float:
            deck = f"""* independent forced-source probe on stock path
.options klu klu_refine=off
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
            ran, out = _run_ngspice(deck)
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            return _printed_values(out["out.txt"])["i(vprobe)"]

        v_ref = _bisect_zero(forced_current, 0.0, 3.3, steps=42)

        off_aborts = 0
        for nrd in (0.0, 0.2):
            for wire_r in (1e-3, 1e-2, 1e-1, 1.0, 16.0, 100.0, 1e3):
                with self.subTest(nrd=nrd, wire_r=wire_r):
                    deck_tmpl = f"""* two off PMOS floating net nrd={nrd} R={wire_r}
.options klu klu_refine={{mode}}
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
                    ran_off, _ = _run_ngspice(deck_tmpl.format(mode="off"))
                    if _ABORT_RE.search(ran_off.stdout + ran_off.stderr):
                        off_aborts += 1

                    ran, out = _run_ngspice(deck_tmpl.format(mode="apply"))
                    self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                    self.assertEqual(ran.stderr.strip(), "")
                    vals = _printed_values(out["out.txt"])
                    self.assertAlmostEqual(vals["v(n0)"], v_ref, delta=1e-6)
                    self.assertAlmostEqual(vals["v(n5)"], v_ref, delta=1e-6)
        self.assertEqual(off_aborts, 12)

    def test_dc_only_isolation_tran_uic_and_ac(self) -> None:
        deck = """* DC-only isolation check: op, ac, tran uic, tran
.options klu klu_refine=apply klu_refine_debug
V1 src 0 dc 3.3 ac 1 pulse(3.3 0 2n 0.5n 0.5n 2n 10n)
Rbias src n0 500G
Rw n0 n1 1m
C1 n1 0 1p
.control
set numdgt=15
option reltol=1e-6
op
ac dec 4 1k 100k
tran 0.2n 6n uic
tran 0.2n 6n
let npts = length(time)
print v(n1)[0] npts > ./tran.txt
quit
.endc
.end
"""
        ran, out = _run_ngspice(deck)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        vals = _printed_values(out["tran.txt"])
        self.assertAlmostEqual(vals["v(n1)[0]"], 3.3, delta=1e-10)
        self.assertGreater(vals["npts"], 25.0)

        recs = _parse_klu_refine_lines(ran.stderr)
        modes = [r["mode"] for r in recs]
        self.assertEqual(modes, ["op", "op", "tranop"], ran.stderr)
        for rec in recs:
            self.assertEqual(rec["status"], "ok")
            self.assertEqual(int(rec["solves"]), int(rec["iters"]))
            self.assertLess(int(rec["solves"]), 10)

        uic_tmpl = """* uic tran parity check
.options klu klu_refine={mode}
V1 src 0 dc 3.3 pulse(3.3 0 1n 0.5n 0.5n 2n 10n)
R1 src n0 1k
Rw n0 n1 1m
C1 n1 0 1p
.ic v(n1)=1.5
.control
set numdgt=16
tran 0.5n 4n uic
print v(n1)[0] v(n1)[5] v(n1)[10] > ./uic_tran.txt
quit
.endc
.end
"""
        ran_u_off, out_u_off = _run_ngspice(uic_tmpl.format(mode="off"))
        ran_u_app, out_u_app = _run_ngspice(
            uic_tmpl.format(mode="apply klu_refine_debug")
        )
        self.assertEqual(ran_u_off.returncode, 0, ran_u_off.stderr)
        self.assertEqual(ran_u_app.returncode, 0, ran_u_app.stderr)
        self.assertEqual(ran_u_app.stderr.strip(), "")
        self.assertEqual(out_u_off["uic_tran.txt"], out_u_app["uic_tran.txt"])

    def test_kcl_guard_gating_diode_rail_trap_and_nonfinite_fallback(self) -> None:
        # 1. diode.cir: default klu_refine_kcl=off matches stock off verbatim;
        #    klu_refine_kcl=on tightens KCL with kcl_rejects > 0.
        diode_tmpl = """* Forward-biased diode without ohmic terminal terms (diode.cir)
I1 0 n 1m
D1 n 0 dmod
.model dmod D(is=1e-14)
.options klu {opt} gminsteps=0 srcsteps=0
.control
set numdgt=17
op
print v(n) > ./out.txt
quit
.endc
.end
"""
        ran_doff, out_doff = _run_ngspice(diode_tmpl.format(opt="klu_refine=off"))
        ran_dkoff, out_dkoff = _run_ngspice(
            diode_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        ran_dkon, out_dkon = _run_ngspice(
            diode_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug")
        )
        self.assertEqual(ran_doff.returncode, 0, ran_doff.stderr)
        self.assertEqual(ran_dkoff.returncode, 0, ran_dkoff.stderr)
        self.assertEqual(ran_dkon.returncode, 0, ran_dkon.stderr)
        self.assertEqual(out_doff["out.txt"], out_dkoff["out.txt"])
        recs_koff = _parse_klu_refine_lines(ran_dkoff.stderr)
        recs_kon = _parse_klu_refine_lines(ran_dkon.stderr)
        self.assertEqual(int(recs_koff[0]["kcl_rejects"]), 0)
        self.assertGreater(int(recs_kon[0]["kcl_rejects"]), 0)
        self.assertNotEqual(out_doff["out.txt"], out_dkon["out.txt"])

        # 2. rail.cir: passes under klu_refine_kcl=on with 0 KCL rejections.
        rail_deck = """* Driven low-resistance rail (rail.cir)
.options klu klu_refine=apply klu_refine_kcl=on klu_refine_debug
V1 a 0 1
Rw a b 1u
Iload b 0 50p
.control
set numdgt=16
option reltol=1e-6
op
print v(a) v(b) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_r, out_r = _run_ngspice(rail_deck)
        self.assertEqual(ran_r.returncode, 0, ran_r.stdout + ran_r.stderr)
        vals_r = _printed_values(out_r["out.txt"])
        self.assertAlmostEqual(vals_r["v(a)"], 1.0, delta=1e-14)
        self.assertAlmostEqual(vals_r["i(v1)"], -50e-12, delta=1e-18)
        recs_r = _parse_klu_refine_lines(ran_r.stderr)
        self.assertEqual(len(recs_r), 1, ran_r.stderr)
        self.assertEqual(int(recs_r[0]["kcl_rejects"]), 0)

        # 3. Hermetic BSIM4v5 non-root trap at reltol=1e-3: klu_refine_kcl=on
        #    rejects the >20 V non-root state and converges to 0 V.
        trap_tmpl = """* Self-contained BSIM4v5 non-root convergence trap
.options klu {opt} reltol=1e-3
M1 n 0 0 0 nmod w=1.2u l=0.28u ad=0.312p pd=1.72u as=0.528p ps=3.28u nrd=0 nrs=0
.model nmod nmos level=54 version=4.5 vth0=0.6 k1=0.5 k2=-0.05 diomod=2 xjbvd=1e-4 bvd=30 jsd=1e-4
.nodeset v(n)=32.0
.control
set numdgt=16
op
print v(n) > ./out.txt
quit
.endc
.end
"""
        ran_off, out_off = _run_ngspice(trap_tmpl.format(opt="klu_refine=off"))
        ran_kon, out_kon = _run_ngspice(
            trap_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on klu_refine_debug")
        )
        self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
        self.assertEqual(ran_kon.returncode, 0, ran_kon.stdout + ran_kon.stderr)
        v_off = _printed_values(out_off["out.txt"])["v(n)"]
        v_kon = _printed_values(out_kon["out.txt"])["v(n)"]
        self.assertGreater(v_off, 20.0, f"Expected stock trap >20 V, got {v_off}")
        self.assertAlmostEqual(v_kon, 0.0, delta=1e-6)
        recs_t = _parse_klu_refine_lines(ran_kon.stderr)
        self.assertGreater(sum(int(r["kcl_rejects"]) for r in recs_t), 0)

        # 4. nonfinite_kcl.cir: cancelling +-1e10 S VCCSs at 1e306 V overflow
        #    the KCL residual; klu_refine_kcl=on falls back to stock NIconvTest.
        nonfinite_deck = """* Non-finite KCL residual fallback check
.options klu klu_refine=apply klu_refine_kcl=on klu_refine_debug
V1 a 0 1e306
R1 a 0 1e306
G1 a 0 a 0 1e10
G2 a 0 a 0 -1e10
.control
set numdgt=16
op
print v(a) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_nf, out_nf = _run_ngspice(nonfinite_deck)
        self.assertEqual(ran_nf.returncode, 0, ran_nf.stdout + ran_nf.stderr)
        vals_nf = _printed_values(out_nf["out.txt"])
        self.assertAlmostEqual(vals_nf["v(a)"] / 1e306, 1.0, delta=1e-12)
        self.assertAlmostEqual(vals_nf["i(v1)"], -1.0, delta=1e-12)
        recs_nf = _parse_klu_refine_lines(ran_nf.stderr)
        self.assertEqual(len(recs_nf), 1, ran_nf.stderr)
        self.assertEqual(int(recs_nf[0]["kcl_rejects"]), 0)
        self.assertGreater(int(recs_nf[0]["kcl_nonfinite"]), 0)
        self.assertGreater(int(recs_nf[0]["eval_fail"]), 0)

    def test_dc_sweep_nodeset_ic_rshunt_gshunt_inductor_and_vccs(self) -> None:
        # 1. DC sweep emits one per-NIiter line per point under debug.
        dc_deck = """* dc sweep with klu_refine=apply
.options klu klu_refine=apply klu_refine_debug
V1 src 0 0
Rbias src n0 500G
Rw n0 n1 1m
.control
set numdgt=15
option reltol=1e-6
dc V1 1 3 1
print v(n1)[0] v(n1)[1] v(n1)[2] > ./dc.txt
quit
.endc
.end
"""
        ran_dc, out_dc = _run_ngspice(dc_deck)
        self.assertEqual(ran_dc.returncode, 0, ran_dc.stdout + ran_dc.stderr)
        dc_vals = _printed_values(out_dc["dc.txt"])
        self.assertAlmostEqual(dc_vals["v(n1)[0]"], 1.0, delta=1e-10)
        self.assertAlmostEqual(dc_vals["v(n1)[1]"], 2.0, delta=1e-10)
        self.assertAlmostEqual(dc_vals["v(n1)[2]"], 3.0, delta=1e-10)
        dc_recs = _parse_klu_refine_lines(ran_dc.stderr)
        self.assertEqual(len(dc_recs), 3, ran_dc.stderr)
        self.assertTrue(all(r["mode"] == "dc" and r["status"] == "ok" for r in dc_recs))

        # 2. .nodeset, rshunt, and VCCS (G)
        special_deck = """* nodeset, rshunt, and VCCS with klu_refine=apply
.options klu klu_refine=apply
V1 src 0 3.3
Rbias src b 500G
Rw b c 1m
G1 c 0 c 0 1e-12
.nodeset v(c)=1.0
.control
set numdgt=15
option reltol=1e-6
op
print v(b) v(c) > ./vccs.txt
option rshunt=1e12
op
print v(b) v(c) > ./rshunt.txt
quit
.endc
.end
"""
        ran_sp, out_sp = _run_ngspice(special_deck)
        self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
        self.assertEqual(ran_sp.stderr.strip(), "")
        vccs_vals = _printed_values(out_sp["vccs.txt"])
        self.assertAlmostEqual(vccs_vals["v(b)"], 2.2, delta=1e-10)
        self.assertAlmostEqual(vccs_vals["v(c)"], 2.2, delta=1e-10)
        rsh_vals = _printed_values(out_sp["rshunt.txt"])
        self.assertAlmostEqual(rsh_vals["v(b)"], 1.32, delta=1e-10)
        self.assertAlmostEqual(rsh_vals["v(c)"], 1.32, delta=1e-10)

        # 3. .ic with and without uic
        ic_deck = """* .ic with and without uic
.options klu klu_refine=apply klu_refine_debug
R1 n 0 1k
C1 n 0 1n
.ic v(n)=0.4
.control
set numdgt=15
tran 1n 2n
print v(n)[0] > ./ic.txt
tran 1n 2n uic
print v(n)[0] > ./uic.txt
quit
.endc
.end
"""
        ran_ic, out_ic = _run_ngspice(ic_deck)
        self.assertEqual(ran_ic.returncode, 0, ran_ic.stdout + ran_ic.stderr)
        self.assertAlmostEqual(
            _printed_values(out_ic["ic.txt"])["v(n)[0]"], 0.4, delta=1e-6
        )
        self.assertAlmostEqual(
            _printed_values(out_ic["uic.txt"])["v(n)[0]"], 0.4, delta=1e-5
        )
        ic_recs = _parse_klu_refine_lines(ran_ic.stderr)
        self.assertEqual([r["mode"] for r in ic_recs], ["tranop"])

        # 4. gshunt + inductor parity with stock off
        gsh_tmpl = """* gshunt parity
.options klu noopiter gshunt=0.01 {opt}
V1 a 0 1
R1 a n 1000
R2 n 0 1000
.control
set numdgt=16
op
print v(n) i(v1) > ./out.txt
quit
.endc
.end
"""
        ran_goff, out_goff = _run_ngspice(gsh_tmpl.format(opt="klu_refine=off"))
        ran_gapp, out_gapp = _run_ngspice(
            gsh_tmpl.format(opt="klu_refine=apply klu_refine_kcl=on")
        )
        self.assertEqual(ran_goff.returncode, 0, ran_goff.stderr)
        self.assertEqual(ran_gapp.returncode, 0, ran_gapp.stderr)
        self.assertEqual(out_goff["out.txt"], out_gapp["out.txt"])

        ind_deck = """* inductor branch equation under apply + kcl=on
.options klu klu_refine=apply klu_refine_kcl=on gminsteps=0 srcsteps=0
V1 a 0 1
L1 a b 2u
R1 b 0 1000
.control
set numdgt=16
op
print v(b) i(v1) i(l1) > ./out.txt
quit
.endc
.end
"""
        ran_ind, out_ind = _run_ngspice(ind_deck)
        self.assertEqual(ran_ind.returncode, 0, ran_ind.stderr)
        self.assertEqual(ran_ind.stderr.strip(), "")
        vals_ind = _printed_values(out_ind["out.txt"])
        self.assertAlmostEqual(vals_ind["v(b)"], 1.0, delta=1e-12)
        self.assertAlmostEqual(vals_ind["i(v1)"], -1e-3, delta=1e-15)
        self.assertAlmostEqual(vals_ind["i(l1)"], 1e-3, delta=1e-15)

    def test_runtime_toggling_state_isolation_unknown_modes_and_sparse(self) -> None:
        second_cir = """* Second circuit with different row types
.options klu
V2 s 0 2
L1 s out 1u
R1 out 0 1k
.end
"""
        toggle_deck = """* runtime option toggling, reset, re-source, and unknown values
.options klu
V1 src 0 3.3
Rbias src n0 500G
Rw n0 n1 1m
.control
set numdgt=15
option reltol=1e-6
option klu_refine=apply
op
print v(n1) > ./on.txt
option klu_refine=off
op
print v(n1) > ./off.txt
option klu_refine=apply
reset
option klu_refine=apply
op
print v(n1) > ./after_reset.txt
source second.cir
op
print v(out) i(v2) > ./second_off.txt
option klu_refine=apply klu_refine_kcl=on
op
print v(out) i(v2) > ./second_on.txt
option klu_refine=measure
option klu_refine=measure_solve
option klu_refine=on
option klu_refine=bogus
option klu_refine_kcl=apply
option klu_refine_kcl=yes
option klu_refine_kcl=bogus
quit
.endc
.end
"""
        ran, out = _run_ngspice(toggle_deck, extra_files={"second.cir": second_cir})
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertAlmostEqual(
            _printed_values(out["on.txt"])["v(n1)"], 3.3, delta=1e-10
        )
        self.assertAlmostEqual(
            _printed_values(out["after_reset.txt"])["v(n1)"], 3.3, delta=1e-10
        )
        self.assertEqual(out["second_off.txt"], out["second_on.txt"])
        self.assertAlmostEqual(
            _printed_values(out["second_on.txt"])["v(out)"], 2.0, delta=1e-12
        )
        self.assertEqual(_parse_klu_refine_lines(ran.stderr), [])
        for bad in ("measure", "measure_solve", "on", "bogus"):
            self.assertIn(f"unknown klu_refine mode '{bad}'", ran.stderr)
        for bad_kcl in ("apply", "yes", "bogus"):
            self.assertIn(f"unknown klu_refine_kcl mode '{bad_kcl}'", ran.stderr)

        sparse_deck = """* sparse passthrough
.options klu_refine=apply klu_refine_kcl=on klu_refine_debug
V1 src 0 3.3
R1 src out 1k
R2 out 0 1k
.control
set numdgt=15
op
print v(out) > ./out.txt
quit
.endc
.end
"""
        ran_s, out_s = _run_ngspice(sparse_deck)
        self.assertEqual(ran_s.returncode, 0, ran_s.stdout + ran_s.stderr)
        self.assertAlmostEqual(
            _printed_values(out_s["out.txt"])["v(out)"], 1.65, delta=1e-10
        )
        self.assertEqual(ran_s.stderr.strip(), "")


if __name__ == "__main__":
    unittest.main()
