# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that `validate_pdk_name` and `exceptions_extract` refuse mismatches."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import exceptions_pb2


def _rlocate(rf: runfiles._Runfiles, env_var: str) -> Path:
    rloc = os.environ[env_var]
    resolved = rf.Rlocation(rloc)
    if resolved is None:
        raise AssertionError(f"could not locate {rloc} from {env_var}")
    return Path(resolved)


class RefusedValidationsTest(unittest.TestCase):
    def setUp(self) -> None:
        rf = runfiles.Create()
        if rf is None:
            raise AssertionError("runfiles unavailable")
        self.rf = rf
        self.validate_bin = _rlocate(rf, "VALIDATE_PDK_NAME")
        self.extract_bin = _rlocate(rf, "EXCEPTIONS_EXTRACT")
        self.descriptor = _rlocate(rf, "GF180_DESCRIPTOR")
        self.bad_guideline = _rlocate(rf, "BAD_GUIDELINE_FILE")
        self.bad_estimate = _rlocate(rf, "BAD_ESTIMATE_FILE")
        self.pdk_a_list = _rlocate(rf, "PDK_A_LIST")
        self.pdk_b_list = _rlocate(rf, "PDK_B_LIST")
        self.voltages_only_list = _rlocate(rf, "VOLTAGES_ONLY_LIST")
        self.voltages_opt_out_file = _rlocate(rf, "VOLTAGES_OPT_OUT_FILE")

    def test_validate_pdk_name_refuses_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "out.validated"
            proc = subprocess.run(
                [
                    str(self.validate_bin),
                    f"--descriptor={self.descriptor}",
                    "--pdk-name=wrong_name",
                    "--target=//ledare/tests/pdk_packages_test:mismatched_name_pdk",
                    f"--out={out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn('pdk_name is "wrong_name"', proc.stderr)
            self.assertIn('names "gf180mcuD"', proc.stderr)
            self.assertFalse(out.exists())

    def test_shared_exceptions_refuses_other_readers_guideline(self) -> None:
        proc = subprocess.run(
            [
                str(self.extract_bin),
                f"--file={self.bad_guideline}",
                "--target=bad_guide_a",
                "--reader=bad_guide_a|gf180mcuD|1|1",
                "--reader=bad_guide_b|gf180mcuD|1|1",
                "--known-pdk=gf180mcuD",
                f"--list=bad_guide_a|gf180mcuD|{self.pdk_a_list}",
                f"--list=bad_guide_b|gf180mcuD|{self.pdk_b_list}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("lists rule tap_contacts", proc.stderr)
        self.assertIn("use known_violation", proc.stderr)

    def test_shared_exceptions_refuses_other_readers_estimate(self) -> None:
        proc = subprocess.run(
            [
                str(self.extract_bin),
                f"--file={self.bad_estimate}",
                "--target=bad_est_a",
                "--reader=bad_est_a|gf180mcuD|1|1",
                "--reader=bad_est_b|gf180mcuD|1|1",
                "--known-pdk=gf180mcuD",
                f"--list=bad_est_a|gf180mcuD|{self.pdk_a_list}",
                f"--list=bad_est_b|gf180mcuD|{self.pdk_b_list}",
                "--estimate-spec=estimated_resistor_mismatch|mismatch||% um|0",
                "--estimate-spec=estimated_hot_carriers|signoff|vds|V|0",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("estimated_hot_carriers is no estimate of gf180mcuD", proc.stderr)

    def test_shared_exceptions_names_offending_reader_when_untargeted(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exc = Path(tmp) / "untargeted.txtpb"
            exc.write_text(
                'target: "bad_guide_a"\n'
                'target: "bad_guide_b"\n'
                "guideline_decline {\n"
                '  check: "tap_contacts"\n'
                '  pdk: "gf180mcuD"\n'
                '  why: "untargeted decline"\n'
                '  item { name: "substrate" at_most: 1.5 }\n'
                "}\n",
                encoding="utf-8",
            )
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={exc}",
                    "--target=bad_guide_a",
                    "--reader=bad_guide_a|gf180mcuD|1|1",
                    "--reader=bad_guide_b|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    f"--list=bad_guide_a|gf180mcuD|{self.pdk_a_list}",
                    f"--list=bad_guide_b|gf180mcuD|{self.pdk_b_list}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("bad_guide_a", proc.stderr)
            self.assertIn("tap_contacts", proc.stderr)

    def test_refuses_shortfall_of_unimplemented_entry(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exc = Path(tmp) / "unimpl.txtpb"
            exc.write_text(
                'target: "blk"\n'
                "known_violation {\n"
                '  check: "high_voltage_wells"\n'
                '  pdk: "gf180mcuD"\n'
                '  why: "listed shortfall on unimplemented check"\n'
                '  item { name: "vdd" }\n'
                "}\n",
                encoding="utf-8",
            )
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={exc}",
                    "--target=blk",
                    "--reader=blk|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    f"--list=blk|gf180mcuD|{self.voltages_only_list}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("unimplemented", proc.stderr)
            self.assertIn("high_voltage_wells", proc.stderr)

    def test_pool_opt_out_without_electromigration_check_accepted(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            voltages_out = Path(tmp) / "voltages.binpb"
            opt_out = Path(tmp) / "electromigration_opt_out.binpb"
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={self.voltages_opt_out_file}",
                    "--target=voltages_pool_opt_out_target",
                    "--reader=voltages_pool_opt_out_target|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    f"--list=voltages_pool_opt_out_target|gf180mcuD|{self.voltages_only_list}",
                    f"--out-check=gf180mcuD|voltages|{voltages_out}",
                    f"--out-opt-out=electromigration|{opt_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            voltages_msg = exceptions_pb2.CheckExceptions()
            voltages_msg.ParseFromString(voltages_out.read_bytes())
            self.assertEqual(voltages_msg.check, "voltages")
            self.assertEqual(
                voltages_msg.unchecked_why,
                "no DC states or activities on this fixture block",
            )
            opt_msg = exceptions_pb2.CheckExceptions()
            opt_msg.ParseFromString(opt_out.read_bytes())
            self.assertEqual(opt_msg.check, "electromigration")
            self.assertEqual(opt_msg.unchecked_why, "unchecked")

    def test_pool_opt_out_only_key_refuses_known_violation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exc = Path(tmp) / "em_shortfall.txtpb"
            exc.write_text(
                'target: "blk"\n'
                "known_violation {\n"
                '  check: "electromigration"\n'
                '  pdk: "gf180mcuD"\n'
                '  why: "shortfall on unlisted electromigration check"\n'
                '  item { name: "vdd: m1" at_most: 1.5 }\n'
                "}\n",
                encoding="utf-8",
            )
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={exc}",
                    "--target=blk",
                    "--reader=blk|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    f"--list=blk|gf180mcuD|{self.voltages_only_list}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("electromigration", proc.stderr)


if __name__ == "__main__":
    unittest.main()
