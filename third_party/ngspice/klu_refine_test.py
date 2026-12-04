# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for klu_refine.patch (v2, DC-only KLU refinement).

Verifies branch-wise double-double residual evaluation, KLU-preconditioned
restarted GMRES correction with strict residual-improvement acceptance, and the
nonlinear KCL/KVL convergence check under `.options klu`:

1. Linear floating chains (`1 mOhm` to `100 Ohm` and five `1 mOhm` wires in
   series, exact answer `3.3 V`): `apply` recovers `3.3 V` to `1e-10 V` with
   zero stderr output by default; `off` matches the default and emits no
   diagnostics; `klu_refine_debug` emits the expected summary line.
2. Floating resistor meshes (`10x10` at `1 mOhm`, `30x30` at `10 mOhm` and
   `1 Ohm`, exact corner voltage `2.64 V` up to `< 1e-10 V` physical IR drop):
   `apply` recovers `2.64 V` to `1e-10 V`.
3. Review defect regressions:
   - `cancel.cir`: `1 V` source across `1 GOhm`, `1 nOhm`, and `-1 nOhm` in
     parallel returns exact `-1 nA` under `apply` (compensated summation +
     acceptance guard never accepts a worse residual).
   - `order-active.cir`: current source, `Rs`, `Rp = 2^-30 Ohm`, and
     `G = -2^30 S` on one node returns `1 V` under `apply` in both netlist
     orders.
4. Independent transistor reference check: two off series BSIM4v5 PMOS with a
   floating intermediate net split by five wire resistors (`1 mOhm` to `1 kOhm`)
   and `nrd` in `{0, 0.2}`. The equilibrium is located independently on the
   stock `klu_refine=off` path by forcing the net with a voltage source (no
   wires, `nrd=nrs=0`) and bisecting the source current to zero; `apply` on the
   floating circuit matches that reference across all 14 combinations.
5. DC-only isolation: `tran` refines only `tranop` (no transient time step is
   refined), `tran ... uic` emits zero debug lines, and `ac` small-signal loads
   are untouched.
6. False-convergence guard:
   - `rail.cir` (`1 V`, `1 uOhm` wire, `50 pA` load) passes with zero KCL
     rejections and exact `-50 pA` supply current.
   - A self-contained BSIM4v5 non-root convergence trap at `reltol=1e-3` that
     converges falsely at `+31.1 V` under `off` is rejected by the KCL guard
     under `apply` and converges to the true `0 V` equilibrium.
7. `dc` sweep, `.nodeset`, `.ic`, `rshunt`, `VCCS`, runtime toggling, unknown
   mode errors (`measure`, `measure_solve`, `on`, `bogus`), and SPARSE
   pass-through.

No test depends on last-bit floating-point arithmetic or PDK files, so results
hold across platforms.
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

                # Default and off produce identical output and zero diagnostics.
                self.assertEqual(out_def["out.txt"], out_off["out.txt"])
                self.assertEqual(ran_def.stderr.strip(), "")
                self.assertEqual(ran_off.stderr.strip(), "")

                # Apply is quiet by default and recovers 3.3 V on every node.
                self.assertEqual(ran_app.stderr.strip(), "")
                self.assertEqual(out_app["out.txt"], out_dbg["out.txt"])
                app_vals = _printed_values(out_app["out.txt"])
                for node, val in app_vals.items():
                    self.assertAlmostEqual(val, exact, delta=1e-10, msg=node)

                dbg_recs = _parse_klu_refine_lines(ran_dbg.stderr)
                self.assertEqual(len(dbg_recs), 1, ran_dbg.stderr)
                self.assertEqual(dbg_recs[0]["kind"], "op")
                self.assertEqual(dbg_recs[0]["status"], "ok")
                self.assertEqual(dbg_recs[0]["method"], "direct")

    def test_floating_meshes_apply(self) -> None:
        # Exact common-mode voltage is 3.3 * 4 / 5 = 2.64 V; physical current is
        # 0.66 pA across < 5 Ohm, so every node is within 1e-11 V of 2.64 V.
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

    def test_cancelling_branches_and_load_order_decks(self) -> None:
        # Review defect #1 (cancel.cir): two cancelling 1 nOhm branches plus
        # 1 GOhm across a 1 V source must give exact -1 nA under apply.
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

        # Review defect #2 (order-active.cir): exact 2^-30 Ohm resistor and
        # -2^30 S VCCS cancelling on one node with a small parallel resistor
        # must give 1.0 V under apply regardless of resistor netlist order.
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
            with self.subTest(order=label):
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
                vals_o = _printed_values(out_o["out.txt"])
                self.assertAlmostEqual(vals_o["v(n)"], 1.0, delta=1e-12)

    def test_two_off_pmos_against_independent_forced_source_reference(self) -> None:
        # Two off series BSIM4v5 PMOS (vdd -> mid -> gnd, gates tied to vdd)
        # with rsh=7. Find the true equilibrium independently on stock
        # klu_refine=off by forcing `mid` with a voltage source (no wire
        # resistors, nrd=nrs=0) and locating the zero of the source current via
        # bisection. Then verify `apply` on the floating circuit with 5 wire
        # resistors (1 mOhm..1 kOhm) and nrd in {0, 0.2} matches it closely.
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

        # Locate zero of i(vprobe) on [0.0, 3.3] by bisection (stock path only).
        lo, hi = 0.0, 3.3
        i_lo = forced_current(lo)
        i_hi = forced_current(hi)
        self.assertLess(i_lo * i_hi, 0.0, f"Root not bracketed: {i_lo}, {i_hi}")
        for _ in range(42):
            mid = 0.5 * (lo + hi)
            i_mid = forced_current(mid)
            if i_mid == 0.0:
                lo = hi = mid
                break
            if (i_lo > 0.0 and i_mid > 0.0) or (i_lo < 0.0 and i_mid < 0.0):
                lo, i_lo = mid, i_mid
            else:
                hi, i_hi = mid, i_mid
        v_ref = 0.5 * (lo + hi)

        # Now test floating intermediate net with 5 wire resistors in series
        # across 1 mOhm..1 kOhm and nrd in {0.0, 0.2}.
        for nrd in (0.0, 0.2):
            for wire_r in (1e-3, 1e-2, 1e-1, 1.0, 16.0, 100.0, 1e3):
                with self.subTest(nrd=nrd, wire_r=wire_r):
                    deck = f"""* two off PMOS floating net nrd={nrd} R={wire_r}
.options klu klu_refine=apply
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
                    ran, out = _run_ngspice(deck)
                    self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                    self.assertEqual(ran.stderr.strip(), "")
                    vals = _printed_values(out["out.txt"])
                    # Physical drop across 5 * 1 kOhm at pA leakage is < 10 nV.
                    self.assertAlmostEqual(vals["v(n0)"], v_ref, delta=1e-6)
                    self.assertAlmostEqual(vals["v(n5)"], v_ref, delta=1e-6)

    def test_dc_only_isolation_tran_uic_and_ac(self) -> None:
        # Verify that no transient time step is refined (only tranop), tran uic
        # emits no bogus debug line, and AC runs only its initial DC OP (leaving
        # MODEINITSMSIG and complex frequency solves untouched).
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
        # Ensure the transient actually stepped many time points after t=0.
        self.assertGreater(vals["npts"], 25.0)

        recs = _parse_klu_refine_lines(ran.stderr)
        kinds = [r["kind"] for r in recs]
        # op, ac's initial DC OP, and non-uic tranop; zero uic, zero tran steps.
        self.assertEqual(kinds, ["op", "op", "tranop"], ran.stderr)
        for rec in recs:
            self.assertEqual(rec["status"], "ok")
            self.assertEqual(int(rec["solves"]), int(rec["iters"]))
            self.assertLess(int(rec["solves"]), 10)

        # Also verify that `tran ... uic` under `apply` matches `off` identically
        # across transient steps (confirming transient time steps take the stock
        # load/solve path).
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

    def test_false_convergence_guard_and_rail_pass(self) -> None:
        # 1. rail.cir (1 V, 1 uOhm wire, 50 pA load): binary64 representation
        # roundoff bound lets the valid solution pass with 0 KCL rejections and
        # recovers exact -50 pA supply current.
        rail_deck = """* Driven low-resistance rail (rail.cir)
.options klu klu_refine=apply klu_refine_debug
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

        # 2. Hermetic BSIM4v5 non-root convergence trap at reltol=1e-3:
        # Stock `off` falsely converges near +31.1 V with a non-zero junction
        # current; `apply` rejects the non-root state via the KCL guard and
        # reaches the true 0 V equilibrium.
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
        ran_app, out_app = _run_ngspice(
            trap_tmpl.format(opt="klu_refine=apply klu_refine_debug")
        )
        self.assertEqual(ran_off.returncode, 0, ran_off.stdout + ran_off.stderr)
        self.assertEqual(ran_app.returncode, 0, ran_app.stdout + ran_app.stderr)
        v_off = _printed_values(out_off["out.txt"])["v(n)"]
        v_app = _printed_values(out_app["out.txt"])["v(n)"]
        self.assertGreater(v_off, 20.0, f"Expected stock trap >20 V, got {v_off}")
        self.assertAlmostEqual(v_app, 0.0, delta=1e-6)
        recs_t = _parse_klu_refine_lines(ran_app.stderr)
        self.assertEqual(len(recs_t), 1, ran_app.stderr)
        self.assertEqual(recs_t[0]["status"], "ok")
        self.assertGreater(int(recs_t[0]["kcl_rejects"]), 0)

    def test_dc_sweep_nodeset_ic_rshunt_and_vccs(self) -> None:
        # 1. DC sweep of a 1 mOhm floating chain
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
        self.assertEqual(len(dc_recs), 1, ran_dc.stderr)
        self.assertEqual(dc_recs[0]["kind"], "dc")
        self.assertEqual(int(dc_recs[0]["points"]), 3)

        # 2. .nodeset, .ic, rshunt, and VCCS (G)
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
        # Only the non-uic tran emits a debug line.
        ic_recs = _parse_klu_refine_lines(ran_ic.stderr)
        self.assertEqual([r["kind"] for r in ic_recs], ["tranop"])

    def test_runtime_toggling_unknown_modes_and_sparse_passthrough(self) -> None:
        toggle_deck = """* runtime option toggling and unknown values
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
option klu_refine=measure
option klu_refine=measure_solve
option klu_refine=on
option klu_refine=bogus
quit
.endc
.end
"""
        ran, out = _run_ngspice(toggle_deck)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertAlmostEqual(
            _printed_values(out["on.txt"])["v(n1)"], 3.3, delta=1e-10
        )
        self.assertEqual(_parse_klu_refine_lines(ran.stderr), [])
        for bad in ("measure", "measure_solve", "on", "bogus"):
            self.assertIn(f"unknown klu_refine mode '{bad}'", ran.stderr)

        # SPARSE pass-through: klu_refine=apply under SPARSE runs cleanly.
        sparse_deck = """* sparse passthrough
.options klu_refine=apply klu_refine_debug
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
