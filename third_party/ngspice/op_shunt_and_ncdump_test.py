# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for op_shunt_and_ncdump.patch and
klu_refactor_singleton.patch, each failing without its fix:

1. A 1e11 ohm divider reads 0.5 V in a plain `op` after a source-stepped `op`
   (without the patch, the leaked 1e-12 S diagonal shunt pulls it to 0.47619 V).
2. The same divider reads 0.5 V throughout a `tran` whose own initial operating
   point ran source stepping (the within-job case).
3. A `dc` sweep with a non-converging point prints the `Last Node Voltages`
   table with the offending node marked `*`, both under `ngbehavior=hsa` and
   default compatibility.
4. A one-node capacitor-only circuit under `.options klu` fails with a singular
   matrix instead of returning `sim_status = 0` and `v(n) = inf`.
5. `NIconvTest` rejects a non-finite (`inf`) solution entry instead of accepting
   it as converged, and both node tables star the non-finite node.
6. With no `optran` command anywhere, the SPARSE one-node circuit fails rather
   than falling back to `OPtran` (with no startup optran note printed), while an
   explicit `optran 1 1 1 100n 10u 0` still returns 0.01 V, and `mc_source`
   after `optran 1 1 1 0 0 0` keeps direct Newton enabled.
7. When direct Newton fails and stepping also fails, `CKTop` prints
   `Direct Solve Node Voltages` starring the direct-solve non-converged node
   (`direct_bad`) separately from `Last Node Voltages` starring the
   source-stepping node (`src_bad`), omits `Direct Solve Node Voltages` under
   `noopiter`, and prints neither table when stepping succeeds.
8. `.options gshunt=0.001` keeps stock first-direct-solve behavior (a 1 mA
   source into 1 kOhm reads 1 V on the first direct `op`).
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

_ACROSS_JOBS_DECK = """* diagonal shunt leak across jobs
{solver}
V1 a 0 1
R1 a m 1e11
R2 m 0 1e11
.control
set numdgt=12
op
print v(m) > ./before.txt
optran 0 0 1 0 0 0
op
print v(m) > ./stepped.txt
optran 1 1 1 0 0 0
op
print v(m) > ./after.txt
.endc
.end
"""

_WITHIN_JOB_TRAN_DECK = """* diagonal shunt leak within one tran job
{solver}
V1 a 0 1
R1 a m 1e11
R2 m 0 1e11
.control
set numdgt=12
optran 0 0 1 0 0 0
tran 1n 5n
let last_idx = length(v(m)) - 1
print v(m)[0] v(m)[last_idx] > ./tran.txt
.endc
.end
"""

_FAILING_DC_DECK = """* failing dc sweep point prints Last Node Voltages
.options klu
V1 a 0 1
R1 a 0 1k
B1 bad_node 0 V = (v(a) > 0.4) ? ((v(bad_node) > 0) ? -1 : 1) : 0
R2 bad_node 0 1k
.control
optran 1 1 1 0 0 0
dc V1 0 1 0.5
.endc
.end
"""

_KLU_SINGLETON_DECK = """* one capacitor-only node under KLU
I1 0 n 1m
C1 n 0 1u
.options klu
.control
optran 1 1 1 0 0 0
op
echo status=$sim_status > ./status.txt
.endc
.end
"""

_NONFINITE_DECK = """* non-finite solution entry rejected by NIconvTest
{solver}
I1 0 bad_inf 1e300
R1 bad_inf 0 1e20
.control
op
echo status=$sim_status > ./status.txt
.endc
.end
"""

_DEFAULT_NO_OPTRAN_DECK = """* one capacitor-only node with no optran command
I1 0 n 1m
C1 n 0 1u
.control
op
echo status=$sim_status > ./status.txt
.endc
.end
"""

_EXPLICIT_OPTRAN_DECK = """* one capacitor-only node with explicit optran command
I1 0 n 1m
C1 n 0 1u
.control
set numdgt=12
optran 1 1 1 100n 10u 0
op
print v(n) > ./out.txt
echo status=$sim_status > ./status.txt
.endc
.end
"""

_MC_SOURCE_DIRECT_OP_DECK = """* optran 1 1 1 0 0 0 then mc_source keeps direct Newton enabled
.param rval=1k
V1 a 0 1
R1 a m {rval}
R2 m 0 1k
.control
optran 1 1 1 0 0 0
mc_source
op
print v(m) > ./out.txt
.endc
.end
"""

_DIRECT_VS_LAST_DECK = """* direct solve stars direct_bad, source stepping stars src_bad
{solver}
V1 sup 0 1
R1 sup 0 1k
B1 direct_bad 0 V = (v(sup) > 0.5) ? ((v(direct_bad) > 0) ? -1 : 1) : 0
R2 direct_bad 0 1k
B2 src_bad 0 V = (v(sup) > 0.0005 && v(sup) < 0.5) ? ((v(src_bad) > 0) ? -1 : 1) : 0
R3 src_bad 0 1k
.control
{optran_line}
op
echo status=$sim_status > ./status.txt
.endc
.end
"""

_GMIN_RECOVERY_DECK = """* direct solve hits singular matrix, gmin stepping recovers to 1 V
B1 s 0 I = v(s) * v(s) - 1
.control
set numdgt=12
op
print v(s) > ./out.txt
.endc
.end
"""

_GSHUNT_OPTION_DECK = """* .options gshunt does not alter the first direct solve
.options gshunt=0.001
I1 0 a 1m
R1 a 0 1k
.control
set numdgt=12
op
print v(a) > ./out.txt
.endc
.end
"""


def _run_ngspice(
    deck: str, *, spiceinit: str = ""
) -> tuple[subprocess.CompletedProcess[str], dict[str, str]]:
    files = runfiles.Create()
    assert files is not None
    ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert ngspice is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        (directory / "deck.cir").write_text(deck)
        if spiceinit:
            (directory / ".spiceinit").write_text(spiceinit)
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


def _starred_in_table(stdout: str, heading: str) -> list[str]:
    lines = stdout.splitlines()
    found: list[str] = []
    i = 0
    while i < len(lines):
        if lines[i].strip() == heading:
            i += 1
            while i < len(lines) and lines[i].split() != [
                "----",
                "------------",
                "-------------",
            ]:
                i += 1
            i += 1
            while i < len(lines) and lines[i].strip():
                if lines[i].endswith(" *"):
                    found.append(lines[i].split()[0])
                i += 1
        else:
            i += 1
    return found


class OpShuntAndNcdumpTest(unittest.TestCase):
    def test_source_stepping_does_not_leak_shunt_to_later_op(self) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(
                    _ACROSS_JOBS_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("Starting source stepping", ran.stderr)
                for stage in ("before.txt", "stepped.txt", "after.txt"):
                    value = _printed_values(outputs[stage])["v(m)"]
                    self.assertAlmostEqual(value, 0.5, places=10, msg=stage)

    def test_source_stepping_does_not_leak_shunt_within_tran_job(self) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(
                    _WITHIN_JOB_TRAN_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("Starting source stepping", ran.stderr)
                values = _printed_values(outputs["tran.txt"])
                self.assertAlmostEqual(values["v(m)[0]"], 0.5, places=10)
                self.assertAlmostEqual(values["v(m)[last_idx]"], 0.5, places=10)

    def test_failing_dc_sweep_prints_non_converged_node_table(self) -> None:
        for mode, spiceinit in (("hsa", "set ngbehavior=hsa\n"), ("default", "")):
            with self.subTest(ngbehavior=mode):
                ran, _ = _run_ngspice(_FAILING_DC_DECK, spiceinit=spiceinit)
                self.assertNotEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("DC solution failed -", ran.stdout)
                self.assertIn(
                    "bad_node",
                    _starred_in_table(ran.stdout, "Direct Solve Node Voltages"),
                    ran.stdout,
                )
                self.assertIn(
                    "bad_node",
                    _starred_in_table(ran.stdout, "Last Node Voltages"),
                    ran.stdout,
                )

    def test_klu_singleton_capacitor_node_fails(self) -> None:
        ran, outputs = _run_ngspice(_KLU_SINGLETON_DECK)
        self.assertEqual(outputs["status.txt"].strip(), "status=1", ran.stderr)
        self.assertIn("Warning: singular matrix:  check node n", ran.stderr)
        self.assertIn(
            "Error: The operating point could not be simulated successfully.",
            ran.stderr,
        )

    def test_nonfinite_solution_rejected_by_niconvtest(self) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(_NONFINITE_DECK.format(solver=solver_line))
                self.assertEqual(outputs["status.txt"].strip(), "status=1", ran.stderr)
                self.assertIn(
                    "Error: The operating point could not be simulated successfully.",
                    ran.stderr,
                )
                self.assertIn(
                    "bad_inf",
                    _starred_in_table(ran.stdout, "Direct Solve Node Voltages"),
                    ran.stdout,
                )

    def test_optran_fallback_disabled_by_default_and_explicit_command_works(
        self,
    ) -> None:
        ran_default, out_default = _run_ngspice(_DEFAULT_NO_OPTRAN_DECK)
        self.assertEqual(out_default["status.txt"].strip(), "status=1")
        self.assertIn(
            "Error: The operating point could not be simulated successfully.",
            ran_default.stderr,
        )
        self.assertNotIn("Note: Transient op started", ran_default.stderr)
        self.assertNotIn("Note: Optran is deselected.", ran_default.stdout)

        ran_explicit, out_explicit = _run_ngspice(_EXPLICIT_OPTRAN_DECK)
        self.assertEqual(
            ran_explicit.returncode, 0, ran_explicit.stdout + ran_explicit.stderr
        )
        self.assertEqual(out_explicit["status.txt"].strip(), "status=0")
        self.assertIn("Note: Transient op started", ran_explicit.stderr)
        self.assertAlmostEqual(
            _printed_values(out_explicit["out.txt"])["v(n)"], 0.01, places=6
        )

        # `optran 1 1 1 0 0 0` followed by `mc_source` keeps direct Newton on
        # (no gmin stepping needed for a plain resistive divider).
        ran_mc, out_mc = _run_ngspice(_MC_SOURCE_DIRECT_OP_DECK)
        self.assertEqual(ran_mc.returncode, 0, ran_mc.stdout + ran_mc.stderr)
        self.assertNotIn("Starting dynamic gmin stepping", ran_mc.stderr)
        self.assertAlmostEqual(
            _printed_values(out_mc["out.txt"])["v(m)"], 0.5, places=10
        )

    def test_direct_solve_table_distinguished_from_last_attempt(self) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name, mode="direct"):
                ran, outputs = _run_ngspice(
                    _DIRECT_VS_LAST_DECK.format(
                        solver=solver_line, optran_line="optran 1 1 1 0 0 0"
                    )
                )
                self.assertEqual(outputs["status.txt"].strip(), "status=1")
                self.assertEqual(
                    _starred_in_table(ran.stdout, "Direct Solve Node Voltages"),
                    ["direct_bad", "b1#branch"],
                    ran.stdout,
                )
                self.assertEqual(
                    _starred_in_table(ran.stdout, "Last Node Voltages"),
                    ["src_bad", "b2#branch"],
                    ran.stdout,
                )
            with self.subTest(solver=solver_name, mode="noopiter"):
                ran, outputs = _run_ngspice(
                    _DIRECT_VS_LAST_DECK.format(
                        solver=solver_line, optran_line="optran 0 1 1 0 0 0"
                    )
                )
                self.assertEqual(outputs["status.txt"].strip(), "status=1")
                self.assertNotIn("Direct Solve Node Voltages", ran.stdout)
                self.assertEqual(
                    _starred_in_table(ran.stdout, "Last Node Voltages"),
                    ["src_bad", "b2#branch"],
                    ran.stdout,
                )

        # No table printed when gmin stepping recovers after a failed direct solve.
        ran_ok, out_ok = _run_ngspice(_GMIN_RECOVERY_DECK)
        self.assertEqual(ran_ok.returncode, 0, ran_ok.stdout + ran_ok.stderr)
        self.assertIn("Warning: singular matrix:  check node s", ran_ok.stderr)
        self.assertNotIn("Direct Solve Node Voltages", ran_ok.stdout)
        self.assertNotIn("Last Node Voltages", ran_ok.stdout)
        self.assertAlmostEqual(
            _printed_values(out_ok["out.txt"])["v(s)"], 1.0, places=6
        )

    def test_gshunt_option_keeps_first_direct_solve_behavior(self) -> None:
        ran, outputs = _run_ngspice(_GSHUNT_OPTION_DECK)
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertAlmostEqual(
            _printed_values(outputs["out.txt"])["v(a)"], 1.0, places=10
        )


if __name__ == "__main__":
    unittest.main()
