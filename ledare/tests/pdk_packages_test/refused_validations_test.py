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
        with tempfile.TemporaryDirectory() as tmp:
            opt_out = Path(tmp) / "opt.binpb"
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={self.bad_guideline}",
                    "--target=bad_guide_a",
                    "--reader=bad_guide_a|gf180mcuD|1|1",
                    "--reader=bad_guide_b|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    "--check=tap_contacts|1|1|0|0|0|",
                    "--check=well_bias|0|1|0|0|0|",
                    "--guideline-check=bad_guide_a|gf180mcuD|well_bias",
                    "--guideline-check=bad_guide_b|gf180mcuD|tap_contacts",
                    f"--out-opt-out=electromigration|{opt_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("lists rule tap_contacts", proc.stderr)
            self.assertIn("use known_violation", proc.stderr)

    def test_shared_exceptions_refuses_other_readers_estimate(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            opt_out = Path(tmp) / "opt.binpb"
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={self.bad_estimate}",
                    "--target=bad_est_a",
                    "--reader=bad_est_a|gf180mcuD|1|1",
                    "--reader=bad_est_b|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    "--estimate-spec=estimated_resistor_mismatch|mismatch||% um|0",
                    "--estimate-spec=estimated_hot_carriers|signoff|vds|V|0",
                    "--reader-pdk-estimates=bad_est_a|gf180mcuD|estimated_resistor_mismatch",
                    "--reader-pdk-estimates=bad_est_b|gf180mcuD|estimated_hot_carriers",
                    f"--out-opt-out=electromigration|{opt_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn(
                "estimated_hot_carriers is no estimate of gf180mcuD", proc.stderr
            )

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
            opt_out = Path(tmp) / "opt.binpb"
            proc = subprocess.run(
                [
                    str(self.extract_bin),
                    f"--file={exc}",
                    "--target=bad_guide_a",
                    "--reader=bad_guide_a|gf180mcuD|1|1",
                    "--reader=bad_guide_b|gf180mcuD|1|1",
                    "--known-pdk=gf180mcuD",
                    "--check=tap_contacts|1|1|0|0|0|",
                    "--check=well_bias|0|1|0|0|0|",
                    "--guideline-check=bad_guide_a|gf180mcuD|well_bias",
                    "--guideline-check=bad_guide_b|gf180mcuD|tap_contacts",
                    f"--out-opt-out=electromigration|{opt_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("bad_guide_a", proc.stderr)
            self.assertIn("tap_contacts", proc.stderr)


if __name__ == "__main__":
    unittest.main()
