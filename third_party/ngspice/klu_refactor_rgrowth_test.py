# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for klu_refactor_rgrowth.patch.

Verifies that ngspice's KLU interface (`src/maths/KLU/klusmp.c`,
`src/maths/ni/niiter.c`, `src/include/ngspice/klu.h`) checks reciprocal pivot
growth (`klu_rgrowth`) after `klu_refactor` and `SMPreorder`, factors anew with
`klu_factor` while keeping the previous `Numeric` object alive until a
replacement succeeds, escalates `Common->tol` through `{0.1, 0.5, 1.0}` when
growth persists, restores `Common->tol` on every return path, keeps diagnostic
failures distinct from measured growth, and verifies the linear residual if
severe growth remains after exhausting the ladder:

1. Direct SMP/KLU unit tests (`@ngspice//:klu_refactor_rgrowth_unit_test`):
   - `Common->tol` restored immediately after `SMPluFac` and `SMPreorder` return
     (before any later `SMPreorder` reloads `pivrel`), on both success and
     error paths and with explicit non-default `pivrel`.
   - `KLU_OUT_OF_MEMORY` fault injection inside replacement `klu_factor` (on
     rung 0 and on escalated rung `tol = 0.5`): `KLUmatrixNumeric` stays
     non-NULL, `E_NOMEM` and `Common->status == KLU_OUT_OF_MEMORY` are
     preserved, `Common->tol` is restored, and a retry recovers cleanly.
   - Replacement-factorization singularity: 3x3 matrix passing `klu_refactor`
     with severe growth (`rgrowth < 1e-4`), entering
     `klu_refactor_check_rgrowth`, and failing with `KLU_SINGULAR` (`E_SINGULAR`)
     inside replacement `klu_factor` while preserving `KLUmatrixNumeric` and
     restoring `Common->tol`.
   - Exhausted ladder (`N = 56, eps = 1.0` vs `N = 26, eps = 1.0`): corrupted
     solves fail `SMPsolve`'s residual check (`E_BADMATRIX`) including on
     repeated `SMPluFac` calls where `rg >= KLUrgrowthFloor`, while accurate
     solves with small `rgrowth` pass.
   - Diagnostic failure (non-finite `rgrowth`) and overflowed `U`
     (`rgrowth == 0.0`): kept distinct from positive measured growth and never
     lower `KLUrgrowthFloor` to `0.0`.
2. Decaying-diagonal 2x2 transient (stock `pivrel` recovery).
3. Structurally dense Wilkinson transients ramping from healthy `eps = 2.0` at
   `t = 0` (`SMPreorder` sees `rgrowth = 1.0`) down to `eps` mid-transient so
   `SMPluFac` climbs every rung of `{0.1, 0.5, 1.0}` (`2e-3`, `0.15`, `0.55`,
   plus explicit `pivrel=0.5` escalating to `1.0`) and matches SPARSE.
4. Equal-pivot exhausted-ladder OP regression: `N = 56, eps = 1.0` fails cleanly
   (`status=1`) instead of silently returning `status=0` with `v(n55) = 0 V`,
   while `N = 26, eps = 1.0` (small `rgrowth` but exact residual) succeeds and
   matches SPARSE.
5. Unrefined DC protection (`N = 26, eps = 0.15` OP) and `klu_refine=apply` DC
   isolation (zero stderr output without debug; exact solution on floating-chain
   DC).
6. Singular-matrix handling (including a 3x3 transient whose stale-pivot
   `klu_refactor` succeeds with severe growth and whose replacement `klu_factor`
   hits `KLU_SINGULAR`) and healthy RC transient parity with SPARSE.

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


def _wilkinson_ramped_body(n: int, eps: float) -> list[str]:
    """Return a time-varying Wilkinson network ramping diagonal from 100 to eps.

    At `t = 0` (`v(s) = 0`), every diagonal entry is `100.0`, so `SMPreorder`
    chooses diagonal pivots with healthy `rgrowth > 0.5` and does not escalate.
    By `t = 2 ns` (`v(s) = 1`), the diagonal drops to `eps`, driving
    `SMPluFac -> klu_refactor` into `klu_refactor_check_rgrowth` mid-transient.
    """
    lines = [
        "Vstep s 0 PWL(0 0 1n 0 2n 1 5n 1)",
        *(
            f"Bdiag{i} n{i} 0 I=({eps} + ({100.0 - eps})*(1 - v(s)))*v(n{i})"
            for i in range(1, n + 1)
        ),
    ]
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


def _wilkinson_ramped_transient_deck(
    n: int,
    eps: float,
    *,
    solver_options: str,
) -> str:
    """Build a time-varying N-node Wilkinson transient exercising SMPluFac."""
    lines = [
        f"* Ramped Wilkinson transient N={n} eps={eps}",
        solver_options,
        *_wilkinson_ramped_body(n, eps),
        "I1 n1 0 -2",
        f"In n{n} 0 -1",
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

# Starts diagonally dominant [[10, 1, 1], [1, 10, 1], [1, 1, 10]] at t = 0 so
# SMPreorder picks diagonal pivots, then jumps to the rank-2 matrix
# [[3e-17, 1, 1], [1, 0, 1], [1, 1, 2]] where stale-pivot klu_refactor passes
# with severe pivot growth, enters klu_refactor_check_rgrowth, and hits
# KLU_SINGULAR in replacement klu_factor.
_SINGULAR_REPLACEMENT_TRAN_DECK = """* Matrix jumps directly to replacement-singular state mid-transient
.options klu gmin=0
Vstep s 0 PWL(0 0 0.5n 0 0.501n 1 3n 1)
B1 a 0 I=(v(s) > 0.5 ? 3e-17 : 10)*v(a) + v(b) + v(c)
B2 b 0 I=v(a) + (v(s) > 0.5 ? 0 : 10)*v(b) + v(c)
B3 c 0 I=v(a) + v(b) + (v(s) > 0.5 ? 2 : 10)*v(c)
I1 a 0 -1
I2 b 0 -2
I3 c 0 -4
Rdum s d 1k
Cdum d 0 0.1p
.control
optran 1 1 1 0 0 0
tran 0.1n 3n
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
    def test_direct_smp_klu_invariants(self) -> None:
        files = Runfiles.Create()
        assert files is not None
        unit_test = files.Rlocation(os.environ["UNIT_TEST_RLOCATION"])
        assert unit_test is not None
        ran = subprocess.run(
            [unit_test],
            capture_output=True,
            text=True,
            check=False,
            timeout=60,
        )
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertIn("ALL_KLU_RGROWTH_UNIT_TESTS_PASSED", ran.stdout)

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

        # Mid-transient diagonal ramp from healthy 100.0 down to eps forces
        # SMPluFac (not SMPreorder) to climb the ladder; compare end state
        # against the static SPARSE OP solution at the final eps.
        for name, n, eps in (
            ("ramped_esc_0.1", 10, 2e-3),
            ("ramped_esc_0.5", 26, 0.15),
        ):
            with self.subTest(case=name, n=n, eps=eps):
                ran_op, out_op = _run_ngspice(
                    _wilkinson_op_deck(n, eps, solver_options="* sparse")
                )
                self.assertEqual(ran_op.returncode, 0, ran_op.stdout + ran_op.stderr)
                vals_op = _printed_values(out_op["out.txt"])

                ran_klu, out_klu = _run_ngspice(
                    _wilkinson_ramped_transient_deck(
                        n, eps, solver_options=".options klu"
                    )
                )
                self.assertEqual(ran_klu.returncode, 0, ran_klu.stdout + ran_klu.stderr)
                self.assertEqual(
                    out_klu["status.txt"].strip(), "status=0", ran_klu.stderr
                )
                vals_klu = _printed_values(out_klu["out.txt"])
                for k_tr, k_op in (
                    ("v1", "v(n1)"),
                    ("vm", f"v(n{n - 1})"),
                    ("vn", f"v(n{n})"),
                ):
                    self.assertAlmostEqual(
                        vals_klu[k_tr],
                        vals_op[k_op],
                        delta=1e-10,
                        msg=f"{name} {k_tr}: klu={vals_klu[k_tr]} op={vals_op[k_op]}",
                    )

    def test_equal_pivot_exhausted_ladder_rejects_corrupted_op_and_accepts_accurate_op(
        self,
    ) -> None:
        # At N = 56, eps = 1.0, diagonal and subdiagonal pivots tie at 1.0, so
        # KLU keeps the diagonal even at tol = 1.0 (rgrowth = 2.78e-17) and
        # computes v(n55) = 0 V instead of SPARSE's -0.5 V. The residual check
        # must reject the corrupted solve rather than accepting status=0.
        ran_bad, out_bad = _run_ngspice(
            _wilkinson_op_deck(56, 1.0, solver_options=".options klu")
        )
        self.assertEqual(
            out_bad["status.txt"].strip(), "status=1", ran_bad.stdout + ran_bad.stderr
        )

        # At N = 26, eps = 1.0, the ladder is also exhausted with small rgrowth
        # (2.98e-8 < 1e-4), but double precision retains full accuracy
        # (residual == 0.0), so the solve succeeds and matches SPARSE.
        ran_sp, out_sp = _run_ngspice(
            _wilkinson_op_deck(26, 1.0, solver_options="* sparse")
        )
        self.assertEqual(ran_sp.returncode, 0, ran_sp.stdout + ran_sp.stderr)
        vals_sp = _printed_values(out_sp["out.txt"])

        ran_ok, out_ok = _run_ngspice(
            _wilkinson_op_deck(26, 1.0, solver_options=".options klu")
        )
        self.assertEqual(ran_ok.returncode, 0, ran_ok.stdout + ran_ok.stderr)
        self.assertEqual(out_ok["status.txt"].strip(), "status=0", ran_ok.stderr)
        vals_ok = _printed_values(out_ok["out.txt"])
        for key in ("v(n1)", "v(n25)", "v(n26)"):
            self.assertAlmostEqual(vals_ok[key], vals_sp[key], delta=1e-10)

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

    def test_singular_replacement_transient_fails_cleanly(self) -> None:
        ran, out = _run_ngspice(_SINGULAR_REPLACEMENT_TRAN_DECK)
        self.assertEqual(out["status.txt"].strip(), "status=1", ran.stdout + ran.stderr)
        self.assertIn("singular matrix", ran.stderr)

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
