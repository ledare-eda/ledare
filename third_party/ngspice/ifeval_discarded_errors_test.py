# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression tests for ifeval_discarded_errors.patch.

Verifies that B-source parse-tree arithmetic range errors (`E_PARMVAL` in
`PTeval` / `ASRCload`):

1. Are deferred and discarded when a retryable Newton solve recovers and
   converges cleanly:
   - Standalone reproducer (`ifeval_discarded_errors_repro.cir`) under both
     KLU and SPARSE 1.3 (plain-Newton `pow` overflow recovered by dynamic gmin
     stepping), matching `noopiter` gmin-only reference.
   - `^` (`PT_POWER`) and unary `log` (`PT_FUNCTION`) overflows on discarded
     operating-point iterates recovered by dynamic gmin stepping.
   - Transient (`DCtran`) rejected-timepoint overflow recovered by `CKTdelta`
     cutback.
   - Transient (`DCtran`) recovered overflow followed by an unrelated `CKTtrunc`
     LTE `Timestep too small` failure inside the same timepoint retry scope:
     the recovered attempt's `Error:` line is discarded when attempt 2's
     `NIiter` converges, so only `Timestep too small` is printed.
   - DC sweep (`DCtrCurv`) continuation-iterate overflow recovered by `CKTop`
     fallback.
   - Redirected capture `op >& cap.log`: neither process `stderr` nor `cap.log`
     receives a deferred `Error:` line on recovery.
   - `set strict_errorhandling` (`ft_stricterror`): recoverable discarded
     iterate does not prematurely abort before dynamic gmin stepping succeeds.

2. Are still reported on `stderr` (with `    in line <name>` when coming from
   `ASRCload`, and honoring `ft_stricterror`) whenever the solve fails without
   recovering or runs outside a retryable Newton loop:
   - Unrecoverable OP overflow (`Vin = 1e110`, `pow(v(in), 3)`).
   - Reproducer with gmin/source stepping disabled (`optran 1 0 0 0 0 0`):
     flushes `Error: 1e+107, 3 out of range for pow` + `in line brpoly` before
     `Error: The operating point could not be simulated successfully.`.
   - Unrecoverable transient overflow at `t > 0`: flushes `Error:` + `in line`
     before `Timestep too small`.
   - Unrecoverable DC sweep overflow (continuation + fallback `CKTop` both
     fail): flushes `Error:` + `in line` once (no double-print) before
     `Error: The operating point could not be simulated successfully.`.
   - Non-iterative `tran ... uic` overflow at explicit `.ic`: never deferred,
     prints `Error:` + `in line` immediately.
   - Non-deferred `inp_evaluate_temper` model expression in `CKTdoJob`: clean
     at default `27 °C` (no source-time diagnostic), then `option temp=100`
     before `op` triggers the job-time overflow and prints `Error:` while
     `op` still yields `sim_status=0`.
   - Long instance-name truncation (2,200-character B-source name): unrecoverable
     overflow visibly marks truncation with `... [truncated]\n` at the 2048-byte
     buffer bound, while recoverable overflow emits nothing.
   - `set strict_errorhandling` on an unrecoverable OP overflow: prints
     `Error:` + `in line` and exits non-zero.
   - Multi-analysis deferral balance in one session: alternating failing and
     recovering analyses, and recovering OP followed by `tran ... uic`
     overflow, leave no stale deferral depth or buffered message.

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


def _run_ngspice(
    deck: str,
    *,
    extra_files: tuple[str, ...] = (),
) -> tuple[subprocess.CompletedProcess[str], dict[str, str]]:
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
        captured: dict[str, str] = {}
        for name in extra_files:
            path = directory / name
            if path.exists():
                captured[name] = path.read_text()
    return ran, captured


def _error_lines(ran: subprocess.CompletedProcess[str]) -> list[str]:
    combined = f"{ran.stdout}\n{ran.stderr}"
    return [
        line for line in combined.splitlines() if line.lstrip().startswith("Error:")
    ]


def _printed_values(text: str) -> dict[str, float]:
    return {
        name: float(value)
        for name, value in re.findall(r"^(\S+)\s*=\s*(\S+)$", text, re.MULTILINE)
    }


def _repro_deck() -> str:
    files = Runfiles.Create()
    assert files is not None
    repro = files.Rlocation(os.environ["REPRO_RLOCATION"])
    assert repro is not None
    return Path(repro).read_text()


class IfevalDiscardedErrorsTest(unittest.TestCase):
    def test_repro_deck_klu_and_sparse_suppress_discarded_error(self) -> None:
        repro = _repro_deck()
        sparse_repro = (
            "\n".join(
                line for line in repro.splitlines() if line.strip() != ".options klu"
            )
            + "\n"
        )
        # Reference solve skipping plain Newton via noopiter (never overflows).
        noopiter_ref = repro.replace(".options klu", ".options klu noopiter")

        ref_ran, _ = _run_ngspice(noopiter_ref)
        self.assertEqual(ref_ran.returncode, 0, ref_ran.stderr)
        self.assertEqual(_error_lines(ref_ran), [])
        ref_vals = _printed_values(ref_ran.stdout)
        self.assertIn("v(x)", ref_vals)

        for label, deck in [("klu", repro), ("sparse", sparse_repro)]:
            with self.subTest(solver=label):
                ran, _ = _run_ngspice(deck)
                self.assertEqual(ran.returncode, 0, ran.stderr)
                self.assertIn("sim_status=0", ran.stdout)
                self.assertIn("Starting dynamic gmin stepping", ran.stderr)
                self.assertEqual(_error_lines(ran), [], ran.stderr)
                self.assertNotIn("in line brpoly", ran.stderr)
                vals = _printed_values(ran.stdout)
                self.assertAlmostEqual(vals["v(x)"], ref_vals["v(x)"], places=12)
                self.assertAlmostEqual(vals["v(y)"], ref_vals["v(y)"], places=12)
                self.assertAlmostEqual(vals["i(ebuf)"], ref_vals["i(ebuf)"], places=12)

    def test_caret_power_and_unary_log_discarded_iterates_suppressed(self) -> None:
        # Both `^` (PT_POWER) via denom^2 / v^2 overflow and unary `log` on a
        # negative runaway iterate must be suppressed when gmin stepping recovers.
        caret_deck = """\
* PT_POWER (^) overflow on discarded iterate
.options klu
Iin 0 x DC 1m
Rleak x 0 1e180
Bclamp x 0 I=1m*(v(x)-tanh(v(x)))
Ebuf y 0 x 0 1
Bsq y 0 I=v(y)/(1e3*(1 + 1e-3*(abs(v(y))^2)))
.control
set numdgt=15
op
echo sim_status=$sim_status
print v(x)
.endc
.end
"""
        unary_deck = """\
* Unary log() out-of-range on negative discarded iterate
.options klu
Iin x 0 DC 1m
Rleak x 0 1e110
Bclamp x 0 I=1m*(v(x)-tanh(v(x)))
Ebuf y 0 x 0 1
Blog y 0 I=1e-3*log(v(y) + 10)
.control
set numdgt=15
op
echo sim_status=$sim_status
print v(x)
.endc
.end
"""
        for label, deck, expected_vx in [
            ("caret", caret_deck, 1.961179751371539),
            ("unary_log", unary_deck, -1.961179751371539),
        ]:
            with self.subTest(case=label):
                ran, _ = _run_ngspice(deck)
                self.assertEqual(ran.returncode, 0, ran.stderr)
                self.assertIn("sim_status=0", ran.stdout)
                self.assertIn("Starting dynamic gmin stepping", ran.stderr)
                self.assertEqual(_error_lines(ran), [], ran.stderr)
                vals = _printed_values(ran.stdout)
                self.assertAlmostEqual(vals["v(x)"], expected_vx, places=10)

    def test_transient_rejected_timepoint_overflow_suppressed_on_recovery(self) -> None:
        deck = """\
* Transient rejected-timepoint overflow recovered by CKTdelta cutback
.options klu
Bsrc in 0 V=10*0.5*(1 + tanh((time - 20n)/1n))
R1 in x 100
C1 x 0 1p
Bmon y 0 V=1e-3*pow(abs(10*0.5*(1 + tanh((time - 20n)/1n)) - v(x)), 500)
R2 y 0 1k
.control
set numdgt=15
tran 5n 50n 0 5n
echo sim_status=$sim_status
if $sim_status = 0
  let vx_end = v(x)[length(time)-1]
  print vx_end
end
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("sim_status=0", ran.stdout)
        self.assertEqual(_error_lines(ran), [], ran.stderr)
        self.assertNotIn("in line bmon", ran.stderr)
        vals = _printed_values(ran.stdout)
        self.assertAlmostEqual(vals["vx_end"], 10.0, delta=0.05)

    def test_transient_recovered_overflow_discarded_before_unrelated_lte_failure(
        self,
    ) -> None:
        # At t = 15.12 ns (row 13), DCtran proposes dt = 5 ns -> t = 20.12 ns.
        # Bstep is nonzero only for t in (15.12 ns, 19 ns): without Bmon
        # overflowing at 20.12 ns, DCtran jumps straight over (15.12 ns, 19 ns)
        # and finishes cleanly (sim_status=0). With Bmon present:
        #   1. Attempt 1 (20.12 ns) overflows Bmon (`pow(10, 500)`), cutting
        #      dt /= 8 to t = 15.745 ns.
        #   2. Attempt 2 (15.745 ns) has Bmon = 0 so NIiter converges cleanly
        #      and IFeval_defer_end(0) discards Bmon's error at depth > 0.
        #   3. Inside the same DCtran retry loop, CKTtrunc rejects Cz across
        #      Bstep's 1e6 V step (trtol=1e-12) down to E_TIMESTEP.
        # Only `Timestep too small` must be printed; Bmon's recovered error must
        # not leak out.
        template = """\
* DCtran: attempt 1 overflows Bmon, attempt 2 NIiter converges, CKTtrunc hits E_TIMESTEP
{options}
{bmon}
R2 y 0 1k
Bstep z 0 V=1e6*u(time - 15.12n)*u(19n - time)
Cz z 0 1n
.control
tran 5n 50n 0 5n
echo sim_status=$sim_status
quit
.endc
.end
"""
        bmon_overflow = "Bmon y 0 V=1e-3*pow(10*u(time - 19n), 500)"

        # Control: without Bmon's attempt-1 overflow, DCtran steps directly from
        # 15.12 ns to 20.12 ns and never enters the (15.12 ns, 19 ns) LTE trap.
        ctrl_ran, _ = _run_ngspice(
            template.format(options=".options klu trtol=1e-12", bmon="Bmon y 0 V=0")
        )
        self.assertEqual(ctrl_ran.returncode, 0, ctrl_ran.stderr)
        self.assertIn("sim_status=0", ctrl_ran.stdout)
        self.assertEqual(_error_lines(ctrl_ran), [], ctrl_ran.stderr)

        for label, opts in [
            ("klu", ".options klu trtol=1e-12"),
            ("sparse", ".options trtol=1e-12"),
        ]:
            with self.subTest(solver=label):
                ran, _ = _run_ngspice(template.format(options=opts, bmon=bmon_overflow))
                self.assertIn("sim_status=1", ran.stdout)
                self.assertIn("Timestep too small", ran.stderr)
                self.assertIn("time = 1.512e-08", ran.stderr)
                self.assertEqual(_error_lines(ran), [], ran.stderr)
                self.assertNotIn("out of range for pow", ran.stderr)
                self.assertNotIn("in line bmon", ran.stderr)

    def test_dc_sweep_continuation_overflow_suppressed_on_cktop_recovery(self) -> None:
        deck = """\
* DC sweep continuation-iterate overflow recovered by CKTop fallback
.options klu
Iin 0 x DC 0
Rleak x 0 1e110
Bclamp x 0 I=1m*(v(x)-tanh(v(x)))
Ebuf y 0 x 0 1
Brpoly y 0 I=v(y)/(1e3*(1 + 1e-2*abs(v(y)) + 1e-3*(abs(v(y))^2) + 1e-4*pow(abs(v(y)), 3)))
.control
set numdgt=15
dc Iin 0 1m 1m
echo sim_status=$sim_status
if $sim_status = 0
  let vx_end = v(x)[length(v(x))-1]
  print vx_end
end
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("sim_status=0", ran.stdout)
        self.assertEqual(_error_lines(ran), [], ran.stderr)
        self.assertNotIn("in line brpoly", ran.stderr)
        vals = _printed_values(ran.stdout)
        self.assertAlmostEqual(vals["vx_end"], 1.961179751371539, places=10)

    def test_xspice_evtop_continuation_overflow_suppressed(self) -> None:
        # Hybrid digital/analog loop: pass 1 settles at dout_a = 3.3 V -> v(x) = 0,
        # then event alternation flips dout_a = 0 V, so pass 2 runs EVTop's
        # continuemode NIiter (overflowing Brpoly) and recovers via CKTop.
        deck = """\
* XSPICE EVTop pass-2 continuation NIiter -> CKTop fallback
.options klu
V1 a 0 DC 2.5
abridge_in [a] [din_d] adc_m
.model adc_m adc_bridge(in_low=0.5 in_high=2.0)
ainv din_d dout_d inv_m
.model inv_m d_inverter(rise_delay=1n fall_delay=1n)
abridge_out [dout_d] [dout_a] dac_m
.model dac_m dac_bridge(out_low=0.0 out_high=3.3)
Rdig dout_a 0 1k
Gdrive 0 x dout_a 0 -3.030303e-4
Ibias 0 x DC 1m
Rleak x 0 1e110
Bclamp x 0 I=1m*(v(x)-tanh(v(x)))
Ebuf y 0 x 0 1
Brpoly y 0 I=v(y)/(1e3*(1 + 1e-2*abs(v(y)) + 1e-3*(abs(v(y))^2) + 1e-4*pow(abs(v(y)), 3)))
.control
set numdgt=15
op
echo sim_status=$sim_status
print v(x) v(dout_a)
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("sim_status=0", ran.stdout)
        self.assertIn("Starting dynamic gmin stepping", ran.stderr)
        self.assertEqual(_error_lines(ran), [], ran.stderr)
        self.assertNotIn("in line brpoly", ran.stderr)
        vals = _printed_values(ran.stdout)
        self.assertAlmostEqual(vals["v(x)"], 1.961292890889504, places=9)
        self.assertAlmostEqual(vals["v(dout_a)"], 0.0, places=9)

    def test_redirected_op_capture_does_not_leak_discarded_error(self) -> None:
        repro = _repro_deck()
        deck = repro.replace("\nop\n", "\nop >& cap.log\n")
        ran, captured = _run_ngspice(deck, extra_files=("cap.log",))
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("sim_status=0", ran.stdout)
        self.assertEqual(_error_lines(ran), [], ran.stderr)
        self.assertIn("cap.log", captured)
        self.assertNotIn("Error:", captured["cap.log"])
        self.assertNotIn("in line brpoly", ran.stderr)
        self.assertNotIn("in line brpoly", captured["cap.log"])

    def test_strict_errorhandling_allows_recovery_and_fails_unrecoverable(self) -> None:
        repro = _repro_deck()
        strict_recover = repro.replace(
            "set numdgt=15\n", "set numdgt=15\nset strict_errorhandling\n"
        )
        ran_ok, _ = _run_ngspice(strict_recover)
        self.assertEqual(ran_ok.returncode, 0, ran_ok.stderr)
        self.assertIn("sim_status=0", ran_ok.stdout)
        self.assertEqual(_error_lines(ran_ok), [], ran_ok.stderr)

        strict_fail = """\
* Unrecoverable OP overflow under strict_errorhandling
.options klu
Vin in 0 DC 1e110
B1 out 0 V=pow(v(in), 3)
R1 out 0 1k
.control
set strict_errorhandling
op
.endc
.end
"""
        ran_fail, _ = _run_ngspice(strict_fail)
        self.assertNotEqual(ran_fail.returncode, 0)
        # gillespie_src scales Vin before exhausting stepping, so the flushed
        # final error carries the last failing scaled voltage (~3.375e+103).
        self.assertRegex(ran_fail.stderr, r"Error: \S+, 3 out of range for pow")
        self.assertIn("in line b1", ran_fail.stderr)

    def test_unrecoverable_op_flushes_error_before_op_failed(self) -> None:
        deck = """\
* Unrecoverable OP overflow must flush Error: and in line
.options klu
Vin in 0 DC 1e110
B1 out 0 V=pow(v(in), 3)
R1 out 0 1k
.control
op
echo sim_status=$sim_status
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertIn("sim_status=1", ran.stdout)
        self.assertRegex(ran.stderr, r"Error: \S+, 3 out of range for pow")
        self.assertIn("in line b1", ran.stderr)
        self.assertIn(
            "Error: The operating point could not be simulated successfully.",
            ran.stderr,
        )
        self.assertLess(
            ran.stderr.index("out of range for pow"),
            ran.stderr.index(
                "The operating point could not be simulated successfully."
            ),
        )

    def test_repro_without_stepping_flushes_error(self) -> None:
        repro = _repro_deck()
        no_stepping = repro.replace("\nop\n", "\noptran 1 0 0 0 0 0\nop\n")
        ran, _ = _run_ngspice(no_stepping)
        self.assertIn("sim_status=1", ran.stdout)
        self.assertIn("Error: 1e+107, 3 out of range for pow", ran.stderr)
        self.assertIn("in line brpoly", ran.stderr)
        self.assertIn(
            "Error: The operating point could not be simulated successfully.",
            ran.stderr,
        )

    def test_unrecoverable_transient_flushes_error_before_timestep_too_small(
        self,
    ) -> None:
        deck = """\
* Unrecoverable transient overflow at t > 0 must flush Error:
.options klu
Vin in 0 PWL(0 1 5n 1 6n 1e110 20n 1e110)
B1 out 0 V=pow(v(in), 3)
R1 out 0 1k
.control
tran 1n 20n
echo sim_status=$sim_status
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertIn("sim_status=1", ran.stdout)
        self.assertIn("out of range for pow", ran.stderr)
        self.assertIn("in line b1", ran.stderr)
        self.assertIn("Timestep too small", ran.stderr)
        self.assertLess(
            ran.stderr.index("out of range for pow"),
            ran.stderr.index("Timestep too small"),
        )

    def test_unrecoverable_dc_sweep_flushes_once_before_op_failed(self) -> None:
        deck = """\
* Unrecoverable DC sweep point flushes Error: once (no double print)
.options klu
Vin in 0 DC 1
B1 out 0 V=pow(v(in), 3)
R1 out 0 1k
.control
dc Vin 1 1e110 1e110
echo sim_status=$sim_status
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertIn("sim_status=1", ran.stdout)
        self.assertEqual(ran.stderr.count("out of range for pow"), 1, ran.stderr)
        self.assertEqual(ran.stderr.count("in line b1"), 1, ran.stderr)
        self.assertLess(
            ran.stderr.index("out of range for pow"),
            ran.stderr.index(
                "The operating point could not be simulated successfully."
            ),
        )

    def test_tran_uic_explicit_ic_overflow_is_never_deferred(self) -> None:
        deck = """\
* Non-iterative MODETRANOP|MODEUIC overflow at explicit .ic is never deferred
.options klu
C1 in 0 1n
R1 in 0 1k
B1 out 0 V=pow(v(in), 3)
R2 out 0 1k
.ic v(in)=1e110
.control
tran 1n 10n uic
echo sim_status=$sim_status
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertIn("Error: 1e+110, 3 out of range for pow", ran.stderr)
        self.assertIn("in line b1", ran.stderr)

    def test_temper_model_eval_outside_niiter_is_never_deferred(self) -> None:
        # At default 27 C, max(0, temper-50) == 0 so pow(10, 3) == 1000 and
        # sourcing the deck emits no diagnostic.
        clean_deck = """\
* Clean at default 27 C (proves no source-time Error:)
.model rmod r rsh={pow(1e110*max(0,temper-50)+10,3)}
V1 in 0 DC 1
R1 in 0 rmod l=1u w=1u
.control
op
echo sim_status=$sim_status
.endc
.end
"""
        ran_clean, _ = _run_ngspice(clean_deck)
        self.assertEqual(ran_clean.returncode, 0, ran_clean.stderr)
        self.assertIn("sim_status=0", ran_clean.stdout)
        self.assertEqual(_error_lines(ran_clean), [], ran_clean.stderr)

        # Raising temperature to 100 C via `option temp=100` triggers the
        # overflow inside CKTdoJob's `inp_evaluate_temper` call (never deferred)
        # while the operating point still completes with sim_status=0.
        job_time_deck = """\
* Job-time inp_evaluate_temper overflow in CKTdoJob (never deferred)
.model rmod r rsh={pow(1e110*max(0,temper-50)+10,3)}
V1 in 0 DC 1
R1 in 0 rmod l=1u w=1u
.control
option temp=100
op
echo sim_status=$sim_status
.endc
.end
"""
        ran_job, _ = _run_ngspice(job_time_deck)
        self.assertEqual(ran_job.returncode, 0, ran_job.stderr)
        self.assertIn("sim_status=0", ran_job.stdout)
        self.assertRegex(ran_job.stderr, r"Error: \S+, 3 out of range for pow")

    def test_long_instance_name_truncation_is_marked(self) -> None:
        long_name = "b" + "a" * 2200
        # Unrecoverable overflow: flushed diagnostic must visibly mark
        # truncation at the 2048-byte buffer bound rather than cutting silently.
        fail_deck = f"""\
* Long B-source name exceeding 2048-byte deferred buffer
.options klu
Vin in 0 DC 1e110
{long_name} out 0 V=pow(v(in), 3)
R1 out 0 1k
.control
op
echo sim_status=$sim_status
.endc
.end
"""
        ran_fail, _ = _run_ngspice(fail_deck)
        self.assertIn("sim_status=1", ran_fail.stdout)
        self.assertRegex(ran_fail.stderr, r"Error: \S+, 3 out of range for pow")
        self.assertIn("    in line baaaaaaaaa", ran_fail.stderr)
        self.assertIn("... [truncated]\n", ran_fail.stderr)

        # Recoverable overflow with the same long name still emits nothing.
        recover_deck = f"""\
* Long B-source name on a discarded iterate that recovers via dynamic gmin
.options klu
Iin 0 x DC 1m
Rleak x 0 1e110
Bclamp x 0 I=1m*(v(x)-tanh(v(x)))
Ebuf y 0 x 0 1
{long_name} y 0 I=v(y)/(1e3*(1 + 1e-2*abs(v(y)) + 1e-3*(abs(v(y))^2) + 1e-4*pow(abs(v(y)), 3)))
.control
set numdgt=15
op
echo sim_status=$sim_status
print v(x)
.endc
.end
"""
        ran_ok, _ = _run_ngspice(recover_deck)
        self.assertEqual(ran_ok.returncode, 0, ran_ok.stderr)
        self.assertIn("sim_status=0", ran_ok.stdout)
        self.assertEqual(_error_lines(ran_ok), [], ran_ok.stderr)
        self.assertNotIn("[truncated]", ran_ok.stderr)
        vals = _printed_values(ran_ok.stdout)
        self.assertAlmostEqual(vals["v(x)"], 1.961179751371539, places=10)

    def test_multi_analysis_deferral_state_stays_balanced(self) -> None:
        deck = """\
* Failing analysis -> recovering analysis -> failing analysis in one session
.options klu
Iin 0 x DC 1m
Rleak x 0 1e110
Bclamp x 0 I=1m*(v(x)-tanh(v(x)))
Ebuf y 0 x 0 1
Brpoly y 0 I=v(y)/(1e3*(1 + 1e-2*abs(v(y)) + 1e-3*(abs(v(y))^2) + 1e-4*pow(abs(v(y)), 3)))
Vin in 0 DC 1e110
Bbad bad 0 V=pow(v(in), 3)
Rbad bad 0 1k
.control
set numdgt=15
* 1. Unrecoverable overflow on Bbad
op
echo first_status=$sim_status
* 2. Fix Vin so only Brpoly overflows on plain Newton and recovers via gmin
alter Vin dc = 1
op
echo second_status=$sim_status
print v(x)
* 3. Break Vin again to verify deferral depth stayed balanced
alter Vin dc = 1e110
op
echo third_status=$sim_status
.endc
.end
"""
        ran, _ = _run_ngspice(deck)
        self.assertIn("first_status=1", ran.stdout)
        self.assertIn("second_status=0", ran.stdout)
        self.assertIn("third_status=1", ran.stdout)
        # Exactly two Bbad errors (analyses 1 and 3), zero Brpoly errors (analysis 2).
        self.assertEqual(ran.stderr.count("in line bbad"), 2, ran.stderr)
        self.assertNotIn("in line brpoly", ran.stderr)
        vals = _printed_values(ran.stdout)
        self.assertAlmostEqual(vals["v(x)"], 1.961179751371539, places=10)


if __name__ == "__main__":
    unittest.main()
