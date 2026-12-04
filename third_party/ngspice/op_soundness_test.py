# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression and stock-compatibility tests for op_soundness.patch.

Each regression test fails without its fix. The explicit-`gshunt` tests of item
3 are compatibility tests: they pass on stock ngspice 47 by design, and fail for
the other forms that `gillespie_src`'s exit line has had.


1. A 1e11 ohm divider reads 0.5 V in a plain `op` after a source-stepped `op`
   (without the patch, the leaked 1e-12 S diagonal shunt pulls it to 0.47619 V).
2. The same divider reads 0.5 V throughout a `tran` whose own initial operating
   point ran source stepping (the within-job case).
3. With explicit `.options gshunt=0.001`, `gillespie_src` executes stock's exit
   statement (`ckt->CKTdiagGmin = ckt->CKTgmin = gminstart`) unchanged, so all
   four explicit-`gshunt` paths match stock ngspice 47 under both SPARSE and KLU:
   - Direct zero-source solve (`1 V / 1 kOhm / 1 kOhm` divider): `v(m)[0]` is
     0.5 V, and `v(m)[1]`, `v(m)[last]` and a later `op` after `option gshunt=0`
     match stock's `0.49999999975 V` (carrying stock's `1e-12` S).
   - Zero-source gmin ladder (`B1 m 0 I=(v(a)>0.5 ? 0.002*v(m)-0.001*v(a) : 0)`):
     first `op` matches stock's shunted value (`0.333000333... V` SPARSE,
     `0.333333333... V` KLU) and second `op` after `option gshunt=0` matches
     stock's `0.49999999975 V`.
   - Failed dynamic + true gmin stepping before source stepping (`new_gmin` sets
     `gminstart = CKTgshunt = 0.001`): second `op` matches stock's shunted value
     (`0.333000333... V` SPARSE, `0.333333333... V` KLU).
   - Later direct solve depending on stock's `1e-12` S diagonal shunt: second
     `op` matches stock (`v(m) = 0.49999999975 V`, `v(n) = 1.0 V`).
4. A one-node capacitor-only circuit under `.options klu` fails instead of
   returning `sim_status = 0` and `v(n) = inf` (KLU's unpatched `KLU_refactor`
   accepts the 1x1 zero pivot, and `NIconvTest` rejects the resulting
   non-finite solution entry).
5. `NIconvTest` rejects a non-finite (`inf`) solution entry instead of accepting
   it as converged.
6. Transient operating-point fallback (`OPtran`) is disabled completely in this
   build: no `optran` command gives stock stepping defaults (direct solve on,
   gmin stepping = 1, source stepping = 1) with no startup noise; any non-zero
   step size produces a clear `Error:` without running `OPtran` or mutating
   stepping settings; `optran 1 1 1 0 0 0` stays valid; `.control` stepping
   settings do not leak into unrelated circuits or reloads; and `.spiceinit`
   stepping settings (step size 0) still apply on load and reload.
7. `.options gshunt=0.001` keeps stock first-direct-solve behavior (a 1 mA
   source into 1 kOhm reads 1 V on the first direct `op`).
8. Every non-ground circuit equation (voltage or current, netlist-named or
   device-internal, regardless of `#` or `#branch` in its name) with no matrix
   entry in its row or in its column fails under both SPARSE and KLU in either
   card order, naming the first ten missing nodes and counting any remaining
   ones; every no-DC circuit in the parity battery fails under both solvers;
   re-setup after `altermod`, `alter`, `mc_source`, and sourcing a second
   circuit enforces the check cleanly; and healthy circuits with device-internal
   nodes and pure-digital XSPICE circuits still simulate.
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

_GSHUNT_SOURCE_STEPPING_DECK = """* explicit .options gshunt must not be turned on by gillespie_src exit
{solver}
.options gshunt=0.001
V1 a 0 1
R1 a m 1k
R2 m 0 1k
.control
set numdgt=12
optran 0 0 1 0 0 0
tran 1n 5n
let last_idx = length(v(m)) - 1
print v(m)[0] v(m)[1] v(m)[last_idx] > ./tran.txt
option gshunt=0
optran 1 1 1 0 0 0
op
print v(m) > ./after.txt
.endc
.end
"""

_GSHUNT_LADDER_CLEAR_DECK = """* after a zero-source gmin ladder, explicit gshunt matches stock
{solver}
.options gshunt=0.001
V1 a 0 1
B1 m 0 I=(v(a)>0.5 ? 0.002*v(m)-0.001*v(a) : 0)
.control
set numdgt=12
optran 0 0 1 0 0 0
op
print v(m) > ./first.txt
option gshunt=0
optran 1 1 1 0 0 0
op
echo status=$sim_status > ./status.txt
print v(m) > ./second.txt
.endc
.end
"""

_GSHUNT_TRUE_GMIN_DECK = """* failed true gmin stepping sets gminstart to gshunt (matches stock)
{solver}
.options gshunt=0.001
V1 a 0 1
V2 supply 0 1
R1 supply m 1k
R2 m 0 1k
B1 q 0 V=(v(a)<0.05 ? 0 : (v(a)<0.5 ? 2 : (v(q)>1.5 ? 2 : (v(q)>-0.5 ? -1 : 0))))
.control
set numdgt=12
optran 1 1 1 0 0 0
op
echo first=$sim_status > ./first_status.txt
print v(m) v(q) > ./first.txt
alter V1 dc=0.25
optran 1 0 0 0 0 0
op
echo second=$sim_status > ./second_status.txt
print v(m) v(q) > ./second.txt
.endc
.end
"""

_GSHUNT_LATER_DIRECT_DECK = """* later direct solve depends on stock's small diagonal shunt (matches stock)
{solver}
.options gshunt=0.001
V1 a 0 0
V2 supply 0 1
R1 supply m 1k
R2 m 0 1k
I1 0 n 1p
B1 n 0 I=(v(a)>0.5 ? 0 : 0.001*v(n))
.control
set numdgt=12
optran 0 0 1 0 0 0
op
echo first=$sim_status > ./first_status.txt
print v(m) v(n) > ./first.txt
alter V1 dc=1
optran 1 1 1 0 0 0
op
echo second=$sim_status > ./second_status.txt
print v(m) v(n) > ./second.txt
.endc
.end
"""

# Analytic stock ngspice 47 voltages for the 1 V / 1 kOhm / 1 kOhm divider and
# equivalent 2 mS / 1 mA behavioural node when CKTdiagGmin is 1e-3 S (shunted)
# or 1e-12 S (stock's gminstart). Under SPARSE, LoadGmin adds CKTdiagGmin to
# internal pivoted diagonals (including V1's branch row, scaling V1 by
# 1 / (1 + CKTdiagGmin)); under KLU, LoadGmin_CSC adds it only to pre-existing
# matrix diagonals.
_STOCK_SHUNTED_DIVIDER = {
    "sparse": (1.0 / 3.0) / 1.001,
    "klu": 1.0 / 3.0,
}
_STOCK_GMIN_DIVIDER = {
    "sparse": (1e-3 / (2e-3 + 1e-12)) / (1.0 + 1e-12),
    "klu": 1e-3 / (2e-3 + 1e-12),
}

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


class OpSoundnessTest(unittest.TestCase):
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

    # The six source-stepping exit tests (the two default-gshunt 1e11 ohm tests
    # above plus the four explicit-gshunt tests below) distinguish every form of
    # `gillespie_src`'s exit assignment to `CKTdiagGmin`. The `places=10` checks
    # against `_STOCK_GMIN_DIVIDER` (0.49999999975 V, carrying stock's 1e-12 S
    # rather than 0.5 V) pin that this build equals stock when `gshunt > 0`
    # (not that stock's 1e-12 S is desirable):
    # - stock (`= gminstart` unconditionally): fails the default-gshunt 1e11 ohm
    #   tests (0.47619 V instead of 0.5 V); it passes the four explicit-gshunt
    #   tests below (and note that stock would fail the explicit-gshunt divider
    #   and ladder tests if asserted against 0.5 V at `places=10`).
    # - `= CKTgshunt` unconditionally: fails the explicit-gshunt divider test
    #   (turns the 1 mS shunt on after the unshunted `tran` OP -> 0.333 V), the
    #   ladder test (second `op` stays 0.333 V after `option gshunt=0`), and the
    #   later-direct-solve test (second `op` reads v(m) = 0.333 V, v(n) = 1e-9 V).
    # - untouched (no assignment): fails the ladder test (second `op` keeps the
    #   inner ladder's 1 mS shunt -> 0.333 V), the later-direct-solve test
    #   (second `op` reads v(m) = 0.333 V, v(n) = 1e-9 V), and the divider test
    #   at `places=10` (0.5 V instead of stock's 0.49999999975 V).
    # - `= 0` unconditionally: fails the true-gmin-then-source-stepping test
    #   (second `op` reads 0.5 V instead of stock's 0.333 V), the
    #   later-direct-solve test (second `op` reads v(m) = 0.333 V, v(n) = 1e-9 V
    #   instead of stock's 0.49999999975 V, 1.0 V), and the divider and ladder
    #   tests at `places=10` (0.5 V instead of stock's 0.49999999975 V).
    # - `CKTgshunt > 0 ? stock : 0` (the patch): passes all six tests under both
    #   SPARSE and KLU.

    def test_source_stepping_with_explicit_gshunt_matches_stock_in_tran_and_later_op(
        self,
    ) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(
                    _GSHUNT_SOURCE_STEPPING_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("Starting source stepping", ran.stderr)
                expected_after = _STOCK_GMIN_DIVIDER[solver_name]
                tran_values = _printed_values(outputs["tran.txt"])
                self.assertAlmostEqual(tran_values["v(m)[0]"], 0.5, places=10)
                self.assertAlmostEqual(
                    tran_values["v(m)[1]"], expected_after, places=10
                )
                self.assertAlmostEqual(
                    tran_values["v(m)[last_idx]"], expected_after, places=10
                )
                after_values = _printed_values(outputs["after.txt"])
                self.assertAlmostEqual(after_values["v(m)"], expected_after, places=10)

    def test_source_stepping_after_gmin_ladder_matches_stock(self) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(
                    _GSHUNT_LADDER_CLEAR_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("Starting source stepping", ran.stderr)
                self.assertEqual(outputs["status.txt"].strip(), "status=0", ran.stderr)
                first_v = _printed_values(outputs["first.txt"])["v(m)"]
                second_v = _printed_values(outputs["second.txt"])["v(m)"]
                self.assertAlmostEqual(
                    first_v, _STOCK_SHUNTED_DIVIDER[solver_name], places=10
                )
                self.assertAlmostEqual(
                    second_v, _STOCK_GMIN_DIVIDER[solver_name], places=10
                )

    def test_source_stepping_with_explicit_gshunt_after_true_gmin_matches_stock(
        self,
    ) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(
                    _GSHUNT_TRUE_GMIN_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("Starting true gmin stepping", ran.stderr)
                self.assertIn("Starting source stepping", ran.stderr)
                self.assertEqual(
                    outputs["first_status.txt"].strip(), "first=0", ran.stderr
                )
                self.assertEqual(
                    outputs["second_status.txt"].strip(), "second=0", ran.stderr
                )
                expected_v = _STOCK_SHUNTED_DIVIDER[solver_name]
                first_v = _printed_values(outputs["first.txt"])["v(m)"]
                second_v = _printed_values(outputs["second.txt"])["v(m)"]
                self.assertAlmostEqual(first_v, expected_v, places=10)
                self.assertAlmostEqual(second_v, expected_v, places=10)

    def test_source_stepping_with_explicit_gshunt_later_direct_solve_matches_stock(
        self,
    ) -> None:
        for solver_name, solver_line in (("sparse", ""), ("klu", ".options klu")):
            with self.subTest(solver=solver_name):
                ran, outputs = _run_ngspice(
                    _GSHUNT_LATER_DIRECT_DECK.format(solver=solver_line)
                )
                self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
                self.assertIn("Starting source stepping", ran.stderr)
                self.assertEqual(
                    outputs["first_status.txt"].strip(), "first=0", ran.stderr
                )
                self.assertEqual(
                    outputs["second_status.txt"].strip(), "second=0", ran.stderr
                )
                first_vals = _printed_values(outputs["first.txt"])
                second_vals = _printed_values(outputs["second.txt"])
                self.assertAlmostEqual(first_vals["v(m)"], 0.5, places=10)
                self.assertAlmostEqual(first_vals["v(n)"], 1e-9, places=12)
                self.assertAlmostEqual(
                    second_vals["v(m)"], _STOCK_GMIN_DIVIDER[solver_name], places=10
                )
                self.assertAlmostEqual(second_vals["v(n)"], 1.0, places=9)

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
                self.assertIn("bad_inf", ran.stdout)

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
