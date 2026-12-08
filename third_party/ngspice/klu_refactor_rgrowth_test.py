# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for klu_refactor_rgrowth.patch.

Verifies that ngspice's KLU interface (`src/maths/KLU/klusmp.c`,
`src/maths/ni/niiter.c`, `src/include/ngspice/klu.h`) checks reciprocal pivot
growth (`klu_rgrowth`) after `klu_refactor` and factors anew with `klu_factor`
when pivots grow beyond the per-matrix floor, escalating `Common->tol` through
`{0.1, 0.5, 1.0}` if the fresh factorization still shows pivot growth (`rgrowth
< 1e-2`), and always restoring `Common->tol`:

1. Decaying-diagonal 2x2 transient: at `t = 0` (`MODEINITTRAN`), the diagonal
   entry is `20` and KLU chooses diagonal pivots; by `t = 2 ns`, the diagonal
   decays to `1e-17` while off-diagonals stay `10`. Without the patch,
   `klu_refactor` keeps the stale pivot (`rgrowth = 1e-18`) and loses all
   precision (`v(a) = 0.0 V` instead of `1.0 V`). With the patch, fresh
   `klu_factor` at stock `pivrel = 1e-3` re-pivots cleanly and recovers `1.0 V`.
2. Structurally dense Wilkinson-like transients exercising every rung of the
   `Common->tol` escalation ladder (`0.1`, `0.5`, `1.0`):
   - `N = 10, eps = 2e-3` (`> 1e-3`, `< 0.1`): stock KLU aborts with
     `Timestep too small`; patched KLU escalates to `tol = 0.1` and matches
     SPARSE to `< 1e-10 V`.
   - `N = 26, eps = 0.15` (`> 0.1`, `< 0.5`): stock KLU gives `v(n25) = 0.0 V`
     instead of `-2.155 V`; patched KLU escalates to `tol = 0.5` and matches
     SPARSE.
   - `N = 56, eps = 0.55` (`> 0.5`, `< 1.0`): stock KLU corrupts `v(n55)` to
     `-3.75e8 V` instead of `-1.020 V`; patched KLU escalates to `tol = 1.0`
     and matches SPARSE.
   - Explicit `.options klu pivrel=0.5` on `N = 56, eps = 0.55` skips lower
     rungs and still escalates to `1.0`.
3. `Common->tol` restoration across repeated analyses in one session.
4. Unrefined DC protection (plain `op` without `klu_refine` on the `N = 26`
   Wilkinson circuit fails on stock KLU with `v(n25) = 0.0 V` and recovers
   `-2.155 V` with the patch) and `klu_refine=apply` DC isolation (zero stderr
   output without debug; exact solution on floating-chain DC).
5. Singular-matrix handling (`E_SINGULAR` during transient fails cleanly) and
   healthy RC transient parity with SPARSE.

No test depends on PDK files.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import Runfiles


def _run_ngspice(deck: str) -> tuple[subprocess.CompletedProcess[str], dict[str, str]]:
    files = Runfiles.Create()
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
            timeout=60,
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
        for name, value in re.findall(r"^(\S+)\s*=\s*(\S+)$", text, re.MULTILINE)
    }


def _wilkinson_body(n: int, eps: float) -> list[str]:
    """Return element lines for an N-node structurally dense Wilkinson network."""
    lines = [f"Rd{i} n{i} 0 {1.0 / eps}" for i in range(1, n + 1)]
    for i in range(1, n + 1):
        for j in range(1, n + 1):
            if i == j:
                continue
            if j == n:
                g = 1.0
            elif i > j:
                g = -1.0
            else:
                g = 1e-25
            lines.append(f"G_{i}_{j} n{i} 0 n{j} 0 {g}")
    lines.append("Bnl n1 0 I=1e-6*v(n1)*v(n1)")
    return lines


def _wilkinson_transient_deck(
    n: int,
    eps: float,
    *,
    solver_options: str,
    extra_control: str = "",
) -> str:
    """Build an N-node structurally dense Wilkinson-like transient.

    The Jacobian has diagonal `eps`, strict lower triangle `-1`, last column
    `+1`, and tiny `1e-25` upper-triangular entries so the sparsity pattern is
    dense and AMD preserves the natural ordering. A `klu_factor` whose
    `Common->tol < eps` accepts the diagonal pivots and suffers
    `O((1 + 1/eps)^N)` pivot growth (`rgrowth -> 0`), whereas escalating
    `Common->tol > eps` pivots off-diagonal and eliminates growth.
    """
    lines = [
        f"* Wilkinson transient N={n} eps={eps}",
        solver_options,
        *_wilkinson_body(n, eps),
        "I1 n1 0 PWL(0 -1 1n -2 5n -2)",
        f"In n{n} 0 -1",
        "Vdum s 0 PWL(0 0 5n 1)",
        "Rdum s d 1k",
        "Cdum d 0 0.1p",
        ".control",
        "set numdgt=15",
        "optran 1 1 1 0 0 0",
        "tran 0.5n 5n",
        "echo status=$sim_status > ./status.txt",
        "let last_idx = length(time) - 1",
        "let v1 = v(n1)[last_idx]",
        f"let vm = v(n{n - 1})[last_idx]",
        f"let vn = v(n{n})[last_idx]",
        "print v1 vm vn > ./out.txt",
        extra_control,
        ".endc",
        ".end",
    ]
    return "\n".join(lines) + "\n"


def _wilkinson_op_deck(n: int, eps: float, *, solver_options: str) -> str:
    """Build an N-node structurally dense Wilkinson operating-point deck."""
    lines = [
        f"* Wilkinson OP N={n} eps={eps}",
        solver_options,
        *_wilkinson_body(n, eps),
        "I1 n1 0 -2",
        f"In n{n} 0 -1",
        ".control",
        "set numdgt=15",
        "optran 1 1 1 0 0 0",
        "op",
        "echo status=$sim_status > ./status.txt",
        f"print v(n1) v(n{n - 1}) v(n{n}) > ./out.txt",
        ".endc",
        ".end",
    ]
    return "\n".join(lines) + "\n"


_DECAYING_DIAGONAL_DECK = """* Decaying-diagonal 2x2 transient (stock-tol fresh klu_factor recovery)
{solver_options}
Vstep s 0 PWL(0 0 1n 0 2n 1 5n 1)
Bga a 0 I=(1e-17 + 20*(1 - v(s)))*v(a)
Bgb b 0 I=(10 + 1e-15*v(s))*v(b)
G12 a 0 b 0 10
G21 b 0 a 0 10
I1 a 0 -10
I2 b 0 -20
Rdum s d 1k
Cdum d 0 0.1p
.control
set numdgt=15
optran 1 1 1 0 0 0
tran 0.2n 5n
echo status=$sim_status > ./status.txt
let last_idx = length(time) - 1
let va = v(a)[last_idx]
let vb = v(b)[last_idx]
print va vb > ./out.txt
.endc
.end
"""

_KLU_REFINE_ISOLATION_DECK = """* klu_refine=apply DC solve skips rgrowth check and produces zero stderr
.options klu klu_refine=apply klu_refine_kcl=on
V1 n0 0 3.3
R0 n0 n1 1m
R1 n1 n2 1m
R2 n2 n3 1m
R3 n3 n4 1m
R4 n4 n5 1m
Rleak n5 0 1e12
.control
set numdgt=15
optran 1 1 1 0 0 0
op
echo status=$sim_status > ./status.txt
print v(n5) > ./out.txt
.endc
.end
"""

_SINGULAR_TRAN_DECK = """* Matrix becomes singular mid-transient
.options klu
Vs s 0 PWL(0 0 1n 1 2n 1)
Rs s 0 1k
B1 a 0 I = (1 - v(s))*v(a) + (1 - v(s))*v(b) - 1
B2 b 0 I = (1 - v(s))*v(a) + (1 - v(s))*v(b) - 2
.control
optran 1 1 1 0 0 0
tran 0.1n 2n
echo status=$sim_status > ./status.txt
.endc
.end
"""

_HEALTHY_RC_DECK = """* Healthy RC transient (must match SPARSE with zero stderr)
{solver_options}
Vin in 0 PULSE(0 1.8 0.5n 0.1n 0.1n 2n 5n)
R1 in n1 1k
C1 n1 0 0.5p
R2 n1 out 2k
C2 out 0 0.25p
.control
set numdgt=15
optran 1 1 1 0 0 0
tran 0.05n 4n
echo status=$sim_status > ./status.txt
let last_idx = length(time) - 1
let vout = v(out)[last_idx]
let vmid = v(n1)[last_idx]
print vmid vout > ./out.txt
.endc
.end
"""


class KluRefactorRgrowthTest(unittest.TestCase):
    def test_decaying_diagonal_recovers_at_stock_tol(self) -> None:
        ran_klu, out_klu = _run_ngspice(
            _DECAYING_DIAGONAL_DECK.format(solver_options=".options klu")
        )
        self.assertEqual(ran_klu.returncode, 0, ran_klu.stdout + ran_klu.stderr)
        self.assertEqual(out_klu["status.txt"].strip(), "status=0", ran_klu.stderr)
        vals_klu = _printed_values(out_klu["out.txt"])
        # Analytic solution at v(s) = 1: 1e-17*v(a) + 10*v(b) = 10 and
        # 10*v(a) + (10 + 1e-15)*v(b) = 20 => v(a) = 1.0, v(b) = 1.0.
        self.assertAlmostEqual(vals_klu["va"], 1.0, delta=1e-12)
        self.assertAlmostEqual(vals_klu["vb"], 1.0, delta=1e-12)

    def test_wilkinson_escalation_ladder_matches_sparse(self) -> None:
        cases = [
            # (name, N, eps, klu_options)
            ("esc_0.1", 10, 2e-3, ".options klu"),
            ("esc_0.5", 26, 0.15, ".options klu"),
            ("esc_1.0", 56, 0.55, ".options klu"),
            # Explicit pivrel=0.5 skips the 0.1 and 0.5 ladder rungs and still
            # escalates to 1.0 when eps=0.55.
            ("explicit_pivrel_0.5_esc_1.0", 56, 0.55, ".options klu pivrel=0.5"),
        ]
        for name, n, eps, klu_opts in cases:
            with self.subTest(case=name, n=n, eps=eps):
                ran_sp, out_sp = _run_ngspice(
                    _wilkinson_transient_deck(n, eps, solver_options="* sparse")
                )
                self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
                self.assertEqual(out_sp["status.txt"].strip(), "status=0")
                vals_sp = _printed_values(out_sp["out.txt"])

                ran_klu, out_klu = _run_ngspice(
                    _wilkinson_transient_deck(n, eps, solver_options=klu_opts)
                )
                self.assertEqual(ran_klu.returncode, 0, ran_klu.stdout + ran_klu.stderr)
                self.assertEqual(
                    out_klu["status.txt"].strip(), "status=0", ran_klu.stderr
                )
                vals_klu = _printed_values(out_klu["out.txt"])
                for key in ("v1", "vm", "vn"):
                    self.assertAlmostEqual(
                        vals_klu[key],
                        vals_sp[key],
                        delta=1e-10,
                        msg=f"{name} {key}: klu={vals_klu[key]} sparse={vals_sp[key]}",
                    )

    def test_common_tol_restored_across_repeated_analyses(self) -> None:
        # First transient escalates Common->tol to 0.1; a second transient in
        # the same session must still succeed and match the first run.
        extra = "\n".join(
            [
                "tran 0.5n 5n",
                "echo status2=$sim_status > ./status2.txt",
                "let last2 = length(time) - 1",
                "let v1_2 = v(n1)[last2]",
                "let vm_2 = v(n9)[last2]",
                "let vn_2 = v(n10)[last2]",
                "print v1_2 vm_2 vn_2 > ./out2.txt",
            ]
        )
        ran_klu, out_klu = _run_ngspice(
            _wilkinson_transient_deck(
                10, 2e-3, solver_options=".options klu", extra_control=extra
            )
        )
        self.assertEqual(ran_klu.returncode, 0, ran_klu.stdout + ran_klu.stderr)
        self.assertEqual(out_klu["status.txt"].strip(), "status=0", ran_klu.stderr)
        self.assertEqual(out_klu["status2.txt"].strip(), "status2=0", ran_klu.stderr)
        vals1 = _printed_values(out_klu["out.txt"])
        vals2 = _printed_values(out_klu["out2.txt"])
        for k1, k2 in (("v1", "v1_2"), ("vm", "vm_2"), ("vn", "vn_2")):
            self.assertAlmostEqual(vals1[k1], vals2[k2], delta=1e-12)

    def test_unrefined_dc_protected_and_klu_refine_dc_isolated(self) -> None:
        ran_sp, out_sp = _run_ngspice(
            _wilkinson_op_deck(26, 0.15, solver_options="* sparse")
        )
        self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
        vals_sp = _printed_values(out_sp["out.txt"])

        ran_dc, out_dc = _run_ngspice(
            _wilkinson_op_deck(26, 0.15, solver_options=".options klu")
        )
        self.assertEqual(ran_dc.returncode, 0, ran_dc.stdout + ran_dc.stderr)
        self.assertEqual(out_dc["status.txt"].strip(), "status=0", ran_dc.stderr)
        vals_dc = _printed_values(out_dc["out.txt"])
        for key in ("v(n1)", "v(n25)", "v(n26)"):
            self.assertAlmostEqual(vals_dc[key], vals_sp[key], delta=1e-10)

        ran_ref, out_ref = _run_ngspice(_KLU_REFINE_ISOLATION_DECK)
        self.assertEqual(ran_ref.returncode, 0, ran_ref.stdout + ran_ref.stderr)
        self.assertEqual(out_ref["status.txt"].strip(), "status=0", ran_ref.stderr)
        self.assertEqual(ran_ref.stderr.strip(), "")
        vals_ref = _printed_values(out_ref["out.txt"])
        self.assertAlmostEqual(vals_ref["v(n5)"], 3.3, delta=1e-10)

    def test_singular_transient_fails_cleanly(self) -> None:
        ran, out = _run_ngspice(_SINGULAR_TRAN_DECK)
        self.assertEqual(out["status.txt"].strip(), "status=1", ran.stderr)

    def test_healthy_rc_transient_matches_sparse(self) -> None:
        ran_sp, out_sp = _run_ngspice(
            _HEALTHY_RC_DECK.format(solver_options="* sparse")
        )
        ran_klu, out_klu = _run_ngspice(
            _HEALTHY_RC_DECK.format(
                solver_options=".options klu klu_refine=apply klu_refine_kcl=on"
            )
        )
        self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
        self.assertEqual(ran_klu.returncode, 0, ran_klu.stdout + ran_klu.stderr)
        self.assertEqual(out_klu["status.txt"].strip(), "status=0", ran_klu.stderr)
        vals_sp = _printed_values(out_sp["out.txt"])
        vals_klu = _printed_values(out_klu["out.txt"])
        for key in ("vmid", "vout"):
            self.assertAlmostEqual(vals_klu[key], vals_sp[key], delta=1e-12)


if __name__ == "__main__":
    unittest.main()
