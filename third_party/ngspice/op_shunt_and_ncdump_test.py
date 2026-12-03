# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for op_shunt_and_ncdump.patch, all of which fail without
the patch:

1. A 1e11 ohm divider reads 0.5 V in a plain `op` after a source-stepped `op`
   (without the patch, the leaked 1e-12 S diagonal shunt pulls it to 0.47619 V).
2. The same divider reads 0.5 V throughout a `tran` whose own initial operating
   point ran source stepping (the within-job case, which fails without the
   cktop.c fix even if CKTdoJob resets CKTdiagGmin).
3. A `dc` sweep with a non-converging point prints the `Last Node Voltages`
   table with the offending node marked `*`, both under `ngbehavior=hsa` and
   default compatibility (without the patch, DCtrCurv returns without calling
   CKTncDump).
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
                self.assertIn("Last Node Voltages", ran.stdout)
                flagged = [
                    line.split()[0]
                    for line in ran.stdout.splitlines()
                    if line.endswith(" *")
                ]
                self.assertIn("bad_node", flagged, ran.stdout)


if __name__ == "__main__":
    unittest.main()
