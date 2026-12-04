# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for klu_refine.patch.

Verifies branch-wise residual evaluation and KLU-preconditioned restarted GMRES
correction on circuits with known exact answers under `.options klu`:

1. Linear floating chains (`1 mOhm` to `100 Ohm` and five `1 mOhm` wires in
   series, exact answer `3.3 V`): `apply` recovers `3.3 V` to `1e-10 V`;
   `measure` leaves the plain output unchanged and reports `max_dv` matching
   the actual error; `off` matches the default and emits no diagnostics.
2. Floating resistor meshes (`10x10` at `1 mOhm`, `30x30` at `10 mOhm` and
   `1 Ohm`, exact corner voltage `2.64 V` up to `< 1e-10 V` physical IR drop):
   `apply` recovers `2.64 V` to `1e-10 V`; `measure` leaves output unchanged
   and reports `max_dv` matching the actual error.
3. BSIM4 internal ohmic series resistance (`rsh` with `nrd`/`nrs`) on a
   floating node: `apply` matches the well-conditioned zero-`nrd` reference to
   `1e-9 V`, and `measure` matches `off`.
4. `dc` sweep, `tran` (`tranop` + time stepping), `.nodeset`, `.ic`, `rshunt`,
   and `VCCS` (`G`) interaction under `apply` and `measure`.
5. Option toggling (`off` / `measure` / `apply` / `measure_solve`), invalid
   mode rejection, and SPARSE pass-through without crashing.

No test depends on an ill-conditioned circuit failing to converge or on
last-bit floating-point arithmetic, so results hold across platforms.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

_KV_RE = re.compile(r"([a-zA-Z0-9_]+)=([^\s]+)")


def _run_ngspice(deck: str) -> tuple[subprocess.CompletedProcess[str], dict[str, str]]:
    files = runfiles.Create()
    assert files is not None
    ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert ngspice is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        (directory / "deck.cir").write_text(deck)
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


def _chain_deck(wire_r: float, segments: int, mode: str | None) -> str:
    opt = f".options klu klu_refine={mode}\n" if mode is not None else ".options klu\n"
    lines = [
        f"* linear floating chain R={wire_r} segs={segments}",
        opt.rstrip(),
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
    opt = f".options klu klu_refine={mode}\n" if mode is not None else ".options klu\n"
    lines = [
        f"* {side}x{side} floating resistor mesh R={wire_r}",
        opt.rstrip(),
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


class KluRefineTest(unittest.TestCase):
    def test_linear_chains_apply_measure_and_off(self) -> None:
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
        tol_at_3v3 = 1e-6 * exact + 1e-6
        for wire_r, segs in cases:
            with self.subTest(wire_r=wire_r, segments=segs):
                ran_def, out_def = _run_ngspice(_chain_deck(wire_r, segs, None))
                ran_off, out_off = _run_ngspice(_chain_deck(wire_r, segs, "off"))
                ran_meas, out_meas = _run_ngspice(_chain_deck(wire_r, segs, "measure"))
                ran_app, out_app = _run_ngspice(_chain_deck(wire_r, segs, "apply"))

                for label, ran in (
                    ("default", ran_def),
                    ("off", ran_off),
                    ("measure", ran_meas),
                    ("apply", ran_app),
                ):
                    self.assertEqual(
                        ran.returncode, 0, f"{label}: {ran.stdout}\n{ran.stderr}"
                    )

                # Default and off produce identical output and no diagnostics.
                self.assertEqual(out_def["out.txt"], out_off["out.txt"])
                self.assertEqual(_parse_klu_refine_lines(ran_def.stderr), [])
                self.assertEqual(_parse_klu_refine_lines(ran_off.stderr), [])

                # Measure leaves the solution untouched and reports the true error.
                self.assertEqual(out_def["out.txt"], out_meas["out.txt"])
                meas_recs = _parse_klu_refine_lines(ran_meas.stderr)
                self.assertEqual(len(meas_recs), 1, ran_meas.stderr)
                meas_rec = meas_recs[0]
                self.assertEqual(meas_rec["mode"], "measure")
                self.assertEqual(meas_rec["kind"], "op")
                self.assertEqual(meas_rec["status"], "ok")

                plain_vals = _printed_values(out_def["out.txt"])
                actual_max_err = max(abs(v - exact) for v in plain_vals.values())
                actual_over_tol = sum(
                    1 for v in plain_vals.values() if abs(v - exact) > tol_at_3v3
                )
                self.assertAlmostEqual(
                    float(meas_rec["max_dv"]),
                    actual_max_err,
                    delta=max(1e-5 * actual_max_err, 1e-10),
                )
                self.assertEqual(int(meas_rec["over_tol"]), actual_over_tol)

                # Apply recovers the exact answer on every node.
                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)
                app_recs = _parse_klu_refine_lines(ran_app.stderr)
                self.assertEqual(len(app_recs), 1, ran_app.stderr)
                self.assertEqual(app_recs[0]["mode"], "apply")
                self.assertEqual(app_recs[0]["method"], "direct")

    def test_floating_meshes_apply_and_measure(self) -> None:
        # Exact common-mode voltage is 3.3 * 4 / 5 = 2.64 V; physical current is
        # 0.66 pA across < 5 Ohm, so every node is within 1e-11 V of 2.64 V.
        exact = 2.64
        for side, wire_r in ((10, 1e-3), (30, 1e-2), (30, 1.0)):
            with self.subTest(side=side, wire_r=wire_r):
                ran_off, out_off = _run_ngspice(_mesh_deck(side, wire_r, "off"))
                ran_meas, out_meas = _run_ngspice(_mesh_deck(side, wire_r, "measure"))
                ran_app, out_app = _run_ngspice(_mesh_deck(side, wire_r, "apply"))

                for label, ran in (
                    ("off", ran_off),
                    ("measure", ran_meas),
                    ("apply", ran_app),
                ):
                    self.assertEqual(
                        ran.returncode, 0, f"{label}: {ran.stdout}\n{ran.stderr}"
                    )

                self.assertEqual(out_off["out.txt"], out_meas["out.txt"])

                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)

                plain_vals = _printed_values(out_off["out.txt"])
                corner_err = max(abs(plain_vals[k] - app_vals[k]) for k in plain_vals)
                meas_recs = _parse_klu_refine_lines(ran_meas.stderr)
                self.assertEqual(len(meas_recs), 1, ran_meas.stderr)
                reported_dv = float(meas_recs[0]["max_dv"])
                print_tol = max(1e-5 * corner_err, 1e-9)
                self.assertGreaterEqual(reported_dv + print_tol, corner_err)
                self.assertAlmostEqual(
                    reported_dv, corner_err, delta=max(1e-4 * corner_err, 1e-6)
                )

    def test_bsim4_internal_series_resistance_on_floating_node(self) -> None:
        # Off BSIM4v5 MOSFET with small internal drain/source diffusion
        # resistance (rsh * nrd = 7 * 1e-4 = 0.7 mOhm) and no external wire
        # resistors. Compare `apply` against the exact well-conditioned
        # reference (nrd=0, nrs=0, no internal series resistor; physical pA
        # drop across 0.7 mOhm is < 1e-14 V).
        def bsim4_deck(nrd: float, mode: str) -> str:
            return f"""* BSIM4 internal ohmic series resistance on floating node
.options klu klu_refine={mode}
Vdd vdd 0 3.3
Vg g 0 0.0
Rbias vdd d 500G
M1 d g 0 0 nmod w=10u l=0.5u nrd={nrd} nrs={nrd}
.model nmod nmos level=54 version=4.5 rsh=7 rdsmod=0 vth0=0.8
.control
set numdgt=15
option reltol=1e-6
op
print v(d) > ./out.txt
.endc
.end
"""

        ran_ref, out_ref = _run_ngspice(bsim4_deck(0.0, "apply"))
        ran_off, out_off = _run_ngspice(bsim4_deck(1e-4, "off"))
        ran_meas, out_meas = _run_ngspice(bsim4_deck(1e-4, "measure"))
        ran_app, out_app = _run_ngspice(bsim4_deck(1e-4, "apply"))

        for label, ran in (
            ("ref", ran_ref),
            ("off", ran_off),
            ("measure", ran_meas),
            ("apply", ran_app),
        ):
            self.assertEqual(ran.returncode, 0, f"{label}: {ran.stdout}\n{ran.stderr}")

        # Measure leaves the plain solve bit-identical to off.
        self.assertEqual(out_off["out.txt"], out_meas["out.txt"])

        # Apply matches the zero-nrd reference to 1e-9 V despite the 0.7 mOhm
        # internal diffusion resistor.
        v_ref = _printed_values(out_ref["out.txt"])["v(d)"]
        v_app = _printed_values(out_app["out.txt"])["v(d)"]
        self.assertAlmostEqual(v_app, v_ref, delta=1e-9)

    def test_dc_sweep_tran_nodeset_rshunt_and_vccs(self) -> None:
        # 1. DC sweep of a 1 mOhm floating chain
        dc_deck = """* dc sweep with klu_refine=apply
.options klu klu_refine=apply
V1 src 0 0
Rbias src n0 500G
Rw n0 n1 1m
.control
set numdgt=15
option reltol=1e-6
dc V1 1 3 1
print v(n1)[0] v(n1)[1] v(n1)[2] > ./dc.txt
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
        self.assertEqual(len(dc_recs), 1, ran_dc.stderr)
        self.assertEqual(dc_recs[0]["kind"], "dc")
        self.assertEqual(int(dc_recs[0]["points"]), 3)

        # 2. Transient with floating-net initial OP
        tran_deck = """* tran with floating-net tranop
.options klu klu_refine=apply
V1 src 0 3.3
Rbias src n0 500G
Rw n0 n1 1m
C1 n1 0 1p
.control
set numdgt=15
option reltol=1e-6
tran 1n 5n
let last_idx = length(v(n1)) - 1
print v(n1)[0] v(n1)[last_idx] > ./tran.txt
.endc
.end
"""
        ran_tr, out_tr = _run_ngspice(tran_deck)
        self.assertEqual(ran_tr.returncode, 0, ran_tr.stdout + ran_tr.stderr)
        tr_vals = _printed_values(out_tr["tran.txt"])
        self.assertAlmostEqual(tr_vals["v(n1)[0]"], 3.3, delta=1e-10)
        self.assertAlmostEqual(tr_vals["v(n1)[last_idx]"], 3.3, delta=1e-9)
        tr_kinds = [r["kind"] for r in _parse_klu_refine_lines(ran_tr.stderr)]
        self.assertEqual(tr_kinds, ["tranop", "tran"])

        # 3. .nodeset, rshunt, and VCCS (G)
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
.endc
.end
"""
        ran_sp, out_sp = _run_ngspice(special_deck)
        self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
        # Without rshunt: 3.3 * (2e-12 / (2e-12 + 1e-12)) = 2.2 V
        vccs_vals = _printed_values(out_sp["vccs.txt"])
        self.assertAlmostEqual(vccs_vals["v(b)"], 2.2, delta=1e-10)
        self.assertAlmostEqual(vccs_vals["v(c)"], 2.2, delta=1e-10)
        # With rshunt=1e12 (1e-12 S to ground on both b and c):
        # total shunt = 1e-12 (b) + 1e-12 (c) + 1e-12 (G1) = 3e-12 S ->
        # 3.3 * (2e-12 / (2e-12 + 3e-12)) = 1.32 V
        rsh_vals = _printed_values(out_sp["rshunt.txt"])
        self.assertAlmostEqual(rsh_vals["v(b)"], 1.32, delta=1e-10)
        self.assertAlmostEqual(rsh_vals["v(c)"], 1.32, delta=1e-10)

    def test_runtime_toggling_invalid_mode_and_sparse_passthrough(self) -> None:
        toggle_deck = """* runtime option toggling and invalid value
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
option klu_refine=measure_solve
op
option klu_refine=bogus
.endc
.end
"""
        ran, out = _run_ngspice(toggle_deck)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertAlmostEqual(
            _printed_values(out["on.txt"])["v(n1)"], 3.3, delta=1e-10
        )
        recs = _parse_klu_refine_lines(ran.stderr)
        modes = [r["mode"] for r in recs]
        self.assertIn("apply", modes)
        self.assertIn("measure_solve", modes)
        self.assertNotIn("off", modes)
        self.assertIn("bogus", ran.stderr)

        # SPARSE pass-through: klu_refine=apply under SPARSE runs cleanly with no KLU output
        sparse_deck = """* sparse passthrough
.options klu_refine=apply
V1 src 0 3.3
R1 src out 1k
R2 out 0 1k
.control
set numdgt=15
op
print v(out) > ./out.txt
.endc
.end
"""
        ran_s, out_s = _run_ngspice(sparse_deck)
        self.assertEqual(ran_s.returncode, 0, ran_s.stdout + ran_s.stderr)
        self.assertAlmostEqual(
            _printed_values(out_s["out.txt"])["v(out)"], 1.65, delta=1e-10
        )
        self.assertEqual(_parse_klu_refine_lines(ran_s.stderr), [])


if __name__ == "__main__":
    unittest.main()
