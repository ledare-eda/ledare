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
   it as converged, and the direct-solve node table stars the non-finite node.
6. Transient operating-point fallback (`OPtran`) is disabled completely in this
   build: no `optran` command gives stock stepping defaults (direct solve on,
   gmin stepping = 1, source stepping = 1) with no startup noise; any non-zero
   step size produces a clear `Error:` without running `OPtran` or mutating
   stepping settings; `optran 1 1 1 0 0 0` stays valid; `.control` stepping
   settings do not leak into unrelated circuits or reloads; and `.spiceinit`
   stepping settings (step size 0) still apply on load and reload.
7. `Direct Solve Node Voltages` is printed only when the first direct `NIiter`
   reaches its iteration limit (`E_ITERLIM`), starring `direct_bad` separately
   from `Last Node Voltages` (`src_bad`); it is omitted under `noopiter`, on
   clean stepping recovery, and when direct `NIiter` fails on load or
   factorisation (e.g. a healthy 1 mA / 1 kOhm leg beside a singular capacitor
   leg under KLU, so the stamped right-hand side is never shown as a voltage).
8. `.options gshunt=0.001` keeps stock first-direct-solve behavior (a 1 mA
   source into 1 kOhm reads 1 V on the first direct `op`).
9. Every non-ground circuit equation (voltage or current, netlist-named or
   device-internal, regardless of `#` or `#branch` in its name) with no matrix
   entry in its row or in its column fails under both SPARSE and KLU in either
   card order, naming the node; every no-DC circuit in the parity battery fails
   under both solvers; re-setup after `altermod`, `mc_source`, and sourcing a
   second circuit enforces the check cleanly; and healthy circuits with
   device-internal nodes and pure-digital XSPICE circuits still simulate.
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

_EXPLICIT_NONZERO_OPTRAN_NODC_DECK = """* one capacitor-only node with non-zero optran step size
I1 0 n 1m
C1 n 0 1u
.control
optran 1 1 1 100n 10u 0
op
echo status=$sim_status > ./status.txt
.endc
.end
"""

_EXPLICIT_NONZERO_OPTRAN_HEALTHY_DECK = """* non-zero optran step size on a healthy deck still reports an Error
V1 ok 0 1
R1 ok 0 1k
.control
optran 0 0 0 100n 10u 0
op
print v(ok) > ./out.txt
.endc
.end
"""

_TWO_CIRCUITS_DECK = """* optran 0 0 0 0 0 0 in deck 1 must not leak into unrelated sourced deck 2
V1 a 0 1
R1 a 0 1k
.control
optran 0 0 0 0 0 0
op
echo first=$sim_status > ./first.txt
source second.cir
op
echo second=$sim_status > ./second.txt
print v(ok) > ./ok.txt
.endc
.end
"""

_SECOND_CIRCUIT = """* unrelated healthy circuit
V1 ok 0 1
R1 ok 0 1k
.end
"""

_RELOAD_NONDEFAULT_CONTROL_DECK = """* non-default .control optran does not persist across mc_source reload
.param rval=1k
V1 ok 0 1
R1 ok 0 {rval}
.control
optran 0 0 0 0 0 0
op
echo before=$sim_status > ./before.txt
mc_source
op
echo after=$sim_status > ./after.txt
print v(ok) > ./ok.txt
.endc
.end
"""

_RELOAD_DEFAULT_GMIN_DECK = """* mc_source with no optran keeps stock gmin stepping enabled
.param p=1
B1 s 0 I = v(s) * v(s) - {p}
.control
set numdgt=12
mc_source
op
echo status=$sim_status > ./status.txt
print v(s) > ./out.txt
.endc
.end
"""

_RELOAD_SPICEINIT_NONDEFAULT_DECK = """* .spiceinit optran (step size 0) persists across initial load and mc_source
.param rval=1k
V1 ok 0 1
R1 ok 0 {rval}
.control
op
echo first=$sim_status > ./first.txt
mc_source
op
echo second=$sim_status > ./second.txt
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

_SINGULAR_BESIDE_HEALTHY_I_LEG_DECK = """* factorisation failure must not dump stamped RHS as Direct Solve Node Voltages
{solver}
I1 0 ok 1m
R1 ok 0 1k
I2 0 n 1m
C1 n 0 1u
.control
optran 1 1 1 0 0 0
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

_HEALTHY_LEG = "V1 ok 0 1\nR1 ok 0 1k\n"

# Circuits with no DC solution (the 10 battery circuits plus controlled-source,
# behavioural-source and floating-element variations). Each must fail under both
# SPARSE and KLU.
_NO_DC_BATTERY: dict[str, tuple[str, str | None]] = {
    "dangling_isrc_last": (_HEALTHY_LEG + "I1 0 n 1m\n", "n"),
    "dangling_isrc_first": ("I1 0 n 1m\n" + _HEALTHY_LEG, "n"),
    "isrc_series": (_HEALTHY_LEG + "I1 0 a 1m\nI2 a 0 1m\n", "a"),
    "cap_only_one": (_HEALTHY_LEG + "I1 0 n 1m\nC1 n 0 1u\n", None),
    "cap_only_two": (_HEALTHY_LEG + "I1 0 n 1m\nR2 n m 1\nC1 m 0 1u\n", None),
    "vsrc_loop": (_HEALTHY_LEG + "V2 a 0 1\nV3 a 0 2\n", None),
    "sensed_only": (_HEALTHY_LEG + "E1 out 0 ctrl 0 1\nR3 out 0 1k\n", "ctrl"),
    "inductor_loop": (_HEALTHY_LEG + "L1 a 0 1m\nL2 a 0 1m\nI1 0 a 1m\n", None),
    "floating_res_pair": (_HEALTHY_LEG + "R4 a b 1k\n", None),
    "cap_series_mid": (
        _HEALTHY_LEG + "V4 top 0 1\nC2 top mid 1p\nC3 mid 0 1p\n",
        None,
    ),
    "vccs_dangling": (_HEALTHY_LEG + "G1 f 0 ok 0 1\n", "f"),
    "vccs_sensed_only": (_HEALTHY_LEG + "G1 out 0 ctrl 0 1\nR3 out 0 1k\n", "ctrl"),
    "cccs_dangling": (_HEALTHY_LEG + "F1 f 0 V1 1\n", "f"),
    "asrc_const_isrc": (_HEALTHY_LEG + "B1 f 0 I=1m\n", "f"),
    "asrc_sensed_only": (_HEALTHY_LEG + "B1 out 0 V=v(ctrl)\nR3 out 0 1k\n", "ctrl"),
    "floating_vsrc": (_HEALTHY_LEG + "V2 a b 1\n", None),
    "floating_inductor": (_HEALTHY_LEG + "L1 a b 1m\n", None),
    "floating_cap": (_HEALTHY_LEG + "C1 a b 1p\n", None),
    "vsrc_isrc_loop": (_HEALTHY_LEG + "V2 a b 1\nI1 b a 1m\n", None),
    "inductor_vsrc_short": (_HEALTHY_LEG + "V2 a 0 1\nL1 a 0 1m\n", None),
    "dangling_isrc_only": ("I1 0 n 1m\n", "n"),
    "dangling_hash_name": (_HEALTHY_LEG + "I1 0 bad#foo 1m\n", "bad#foo"),
    "dangling_branch_name": (_HEALTHY_LEG + "I1 0 x#branch 1m\n", "x#branch"),
    "b3soifd_entryless_body": (
        "Vd d 0 1\nVg g 0 1\nM1 d g 0 0 0 nmod w=1u l=0.18u\n"
        ".model nmod nmos level=55 rbody=1\n",
        "m1#Body",
    ),
}

_VBIC_ALTERMOD_RESETUP_DECK = """* entry-less node check across altermod re-setup (fail -> pass -> fail)
{solver}
Vc c 0 1
Vb b 0 0.7
Q1 c b 0 0 dt qmod
.model qmod npn level=4 rth=0 rc=10 rb=10 re=1
.control
set numdgt=12
optran 1 1 1 0 0 0
op
echo op1=$sim_status > ./op1.txt
altermod @qmod[rth]=100
op
echo op2=$sim_status > ./op2.txt
print v(dt) i(vc) > ./op2_vals.txt
altermod @qmod[rth]=0
op
echo op3=$sim_status > ./op3.txt
.endc
.end
"""

_HASH_NAME_RESETUP_DECK = """* entry-less user `#` node stays rejected after alter & mc_source; second circuit passes
{solver}
.param ival=1m
V1 ok 0 1
R1 ok 0 1k
I1 0 bad#foo {{ival}}
.control
optran 1 1 1 0 0 0
op
echo first=$sim_status > ./first.txt
alter @i1[dc]=2m
op
echo altered=$sim_status > ./altered.txt
mc_source
op
echo reload=$sim_status > ./reload.txt
source second.cir
op
echo second=$sim_status > ./second.txt
print v(ok) > ./ok.txt
.endc
.end
"""

_INTERNAL_NODES_HEALTHY_DECK = """* healthy circuits with device-internal voltage and current nodes
{solver}
Vd d 0 1
Vg g 0 1
M1 d g 0 0 nmod w=1u l=0.18u rgateMod=3 rbodyMod=1 trnqsMod=1
.model nmod nmos level=54 version=4.8.2 rsh=10 rshg=10 rbpb=50 rbpd=50 rbps=50 rbdb=50 rbsb=50
Vdv dm 0 2
Vgv gm 0 5
M2 dm gm 0 tj tc irf thermal
Rthk tc 0 0.05
.model irf vdmos nchan vto=4 kp=5.9 rd=61m rs=18m rg=3 rthjc=0.02 cthj=1m rthca=1000
V1 uin 0 1
U1 uin 0 uout umod l=10u n=3
R1 uout 0 1k
.model umod urc k=1.5 fmax=1g rperl=1k cperl=1p
.control
set numdgt=12
optran 1 1 1 0 0 0
op
echo status=$sim_status > ./status.txt
print i(vd) v(tj) v(tc) v(uout) > ./vals.txt
.endc
.end
"""

_PURE_DIGITAL_XSPICE_DECK = """* pure-digital XSPICE circuit has no non-ground analog equations
{solver}
a1 d_in d_out inv1
.model inv1 d_inverter
a2 [d_in] src1
.model src1 d_source(input_file="/dev/null")
.control
optran 1 1 1 0 0 0
op
echo status=$sim_status > ./status.txt
.endc
.end
"""


def _run_ngspice(
    deck: str,
    *,
    spiceinit: str = "",
    extra_files: dict[str, str] | None = None,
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

    def test_optran_disabled_and_storage_semantics(self) -> None:
        # With no optran command, the one-node capacitor circuit fails with no
        # fallback and no startup optran note.
        ran_default, out_default = _run_ngspice(_DEFAULT_NO_OPTRAN_DECK)
        self.assertEqual(out_default["status.txt"].strip(), "status=1")
        self.assertIn(
            "Error: The operating point could not be simulated successfully.",
            ran_default.stderr,
        )
        self.assertNotIn("Note: Transient op started", ran_default.stderr)
        self.assertNotIn("Note: Optran is deselected.", ran_default.stdout)

        # An explicit enabling optran command is an Error and never runs OPtran.
        ran_explicit, out_explicit = _run_ngspice(_EXPLICIT_NONZERO_OPTRAN_NODC_DECK)
        self.assertEqual(out_explicit["status.txt"].strip(), "status=1")
        self.assertIn(
            "Error: Transient operating point (optran with non-zero step size) is disabled in this build.",
            ran_explicit.stderr,
        )
        self.assertNotIn("Note: Transient op started", ran_explicit.stderr)

        # Non-zero step size also prints an Error on a healthy deck and does not
        # mutate stepping settings (0 0 0 in the rejected command is ignored).
        ran_healthy, out_healthy = _run_ngspice(_EXPLICIT_NONZERO_OPTRAN_HEALTHY_DECK)
        self.assertIn(
            "Error: Transient operating point (optran with non-zero step size) is disabled in this build.",
            ran_healthy.stderr,
        )
        self.assertAlmostEqual(
            _printed_values(out_healthy["out.txt"])["v(ok)"], 1.0, places=10
        )

        # Non-zero step size in .spiceinit also prints an Error and never runs OPtran.
        ran_init, out_init = _run_ngspice(
            _DEFAULT_NO_OPTRAN_DECK, spiceinit="optran 1 1 1 100n 10u 0\n"
        )
        self.assertEqual(out_init["status.txt"].strip(), "status=1")
        self.assertIn(
            "Error: Transient operating point (optran with non-zero step size) is disabled in this build.",
            ran_init.stderr,
        )
        self.assertNotIn("Note: Transient op started", ran_init.stderr)

        # Two-circuit isolation: `optran 0 0 0 0 0 0` in deck 1 must not leak
        # into an unrelated sourced 1 V resistor circuit.
        ran_two, out_two = _run_ngspice(
            _TWO_CIRCUITS_DECK, extra_files={"second.cir": _SECOND_CIRCUIT}
        )
        self.assertEqual(out_two["first.txt"].strip(), "first=1", ran_two.stderr)
        self.assertEqual(out_two["second.txt"].strip(), "second=0", ran_two.stderr)
        self.assertAlmostEqual(
            _printed_values(out_two["ok.txt"])["v(ok)"], 1.0, places=10
        )

        # Reload after non-default `.control` stepping (`optran 0 0 0 0 0 0`)
        # restores stock defaults (direct solve on, no gmin stepping needed).
        ran_reload, out_reload = _run_ngspice(_RELOAD_NONDEFAULT_CONTROL_DECK)
        self.assertEqual(out_reload["before.txt"].strip(), "before=1")
        self.assertEqual(out_reload["after.txt"].strip(), "after=0")
        self.assertNotIn("Starting dynamic gmin stepping", ran_reload.stderr)
        self.assertAlmostEqual(
            _printed_values(out_reload["ok.txt"])["v(ok)"], 1.0, places=10
        )

        # Reload with no optran command preserves stock gmin stepping (= 1).
        ran_gmin, out_gmin = _run_ngspice(_RELOAD_DEFAULT_GMIN_DECK)
        self.assertEqual(out_gmin["status.txt"].strip(), "status=0", ran_gmin.stderr)
        self.assertIn("Starting dynamic gmin stepping", ran_gmin.stderr)
        self.assertAlmostEqual(
            _printed_values(out_gmin["out.txt"])["v(s)"], 1.0, places=6
        )

        # Stock `.spiceinit` semantics: non-default stepping with step size 0 in
        # `.spiceinit` applies to initial load and persists across `mc_source`.
        ran_si, out_si = _run_ngspice(
            _RELOAD_SPICEINIT_NONDEFAULT_DECK, spiceinit="optran 0 0 0 0 0 0\n"
        )
        self.assertEqual(out_si["first.txt"].strip(), "first=1", ran_si.stderr)
        self.assertEqual(out_si["second.txt"].strip(), "second=1", ran_si.stderr)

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
            with self.subTest(solver=solver_name, mode="singular_no_direct_table"):
                # Factorisation failure before SMPsolve must not snapshot a
                # stamped RHS (0.001 A on healthy node `ok`) as a node voltage.
                ran, outputs = _run_ngspice(
                    _SINGULAR_BESIDE_HEALTHY_I_LEG_DECK.format(solver=solver_line)
                )
                self.assertEqual(outputs["status.txt"].strip(), "status=1")
                self.assertNotIn("Direct Solve Node Voltages", ran.stdout)
                self.assertNotIn(
                    "ok",
                    _starred_in_table(ran.stdout, "Last Node Voltages"),
                    ran.stdout,
                )
                self.assertIn("Warning: singular matrix:  check node n", ran.stderr)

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

    def test_no_dc_battery_parity_across_sparse_and_klu(self) -> None:
        for name, (body, entryless_node) in _NO_DC_BATTERY.items():
            for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
                with self.subTest(circuit=name, solver=solver_name):
                    deck = (
                        f"* {name}\n"
                        f"{body}"
                        f"{solver_line}\n"
                        ".control\n"
                        "set numdgt=6\n"
                        "optran 1 1 1 0 0 0\n"
                        "op\n"
                        "echo status=$sim_status > ./status.txt\n"
                        ".endc\n"
                        ".end\n"
                    )
                    ran, outputs = _run_ngspice(deck)
                    self.assertEqual(
                        outputs["status.txt"].strip(),
                        "status=1",
                        f"{name} [{solver_name}]: stdout={ran.stdout}\nstderr={ran.stderr}",
                    )
                    if entryless_node is not None:
                        self.assertIn(
                            f"Error: circuit node {entryless_node} has no matrix entry",
                            ran.stderr,
                        )

    def test_entryless_node_check_across_resetup_and_internal_nodes(self) -> None:
        vbic_results: dict[str, dict[str, float]] = {}
        internal_results: dict[str, dict[str, float]] = {}
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(case="vbic_altermod_resetup", solver=solver_name):
                ran, outputs = _run_ngspice(
                    _VBIC_ALTERMOD_RESETUP_DECK.format(solver=solver_line)
                )
                self.assertEqual(outputs["op1.txt"].strip(), "op1=1", ran.stderr)
                self.assertEqual(outputs["op2.txt"].strip(), "op2=0", ran.stderr)
                self.assertEqual(outputs["op3.txt"].strip(), "op3=1", ran.stderr)
                self.assertEqual(
                    ran.stderr.count(
                        "Error: circuit node dt has no matrix entry in its row or column."
                    ),
                    2,
                    ran.stderr,
                )
                vbic_results[solver_name] = _printed_values(outputs["op2_vals.txt"])

            with self.subTest(
                case="alter_mc_source_and_second_circuit", solver=solver_name
            ):
                second_circuit = f"* unrelated healthy circuit\n{solver_line}\nV1 ok 0 1\nR1 ok 0 1k\n.end\n"
                ran, outputs = _run_ngspice(
                    _HASH_NAME_RESETUP_DECK.format(solver=solver_line),
                    extra_files={"second.cir": second_circuit},
                )
                self.assertEqual(outputs["first.txt"].strip(), "first=1", ran.stderr)
                self.assertEqual(
                    outputs["altered.txt"].strip(), "altered=1", ran.stderr
                )
                self.assertEqual(outputs["reload.txt"].strip(), "reload=1", ran.stderr)
                self.assertEqual(outputs["second.txt"].strip(), "second=0", ran.stderr)
                self.assertEqual(
                    ran.stderr.count(
                        "Error: circuit node bad#foo has no matrix entry in its row or column."
                    ),
                    3,
                    ran.stderr,
                )
                self.assertAlmostEqual(
                    _printed_values(outputs["ok.txt"])["v(ok)"], 1.0, places=10
                )

            with self.subTest(case="healthy_internal_nodes", solver=solver_name):
                ran, outputs = _run_ngspice(
                    _INTERNAL_NODES_HEALTHY_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertEqual(outputs["status.txt"].strip(), "status=0", ran.stderr)
                internal_results[solver_name] = _printed_values(outputs["vals.txt"])

            with self.subTest(case="pure_digital_xspice", solver=solver_name):
                ran, outputs = _run_ngspice(
                    _PURE_DIGITAL_XSPICE_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertEqual(outputs["status.txt"].strip(), "status=0", ran.stderr)

        for key in ("v(dt)", "i(vc)"):
            self.assertAlmostEqual(
                vbic_results["sparse"][key], vbic_results["klu"][key], places=10
            )
        for key in ("i(vd)", "v(tj)", "v(tc)", "v(uout)"):
            self.assertAlmostEqual(
                internal_results["sparse"][key], internal_results["klu"][key], places=10
            )


if __name__ == "__main__":
    unittest.main()
