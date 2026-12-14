# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Regression test for huge_val.patch.

Verifies on every platform (fails without the patch on macOS, where `<math.h>`
defines `HUGE` as `MAXFLOAT` = `3.4028234663852886e+38` instead of `HUGE_VAL`):

1. B-source parse-tree overflows in `<math.h>` functions (`pow`, `^`, `sinh`)
   return `HUGE_VAL` (`+inf`) and are caught by `PTeval` as `E_PARMVAL`
   (`Error: ... out of range for ...`).
2. A finite B-source subexpression evaluating to exact `MAXFLOAT`
   (`340282346638528859811704183484516925440.0`) is NOT falsely rejected by
   `PTeval` as out of range.
"""

from __future__ import annotations

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import Runfiles


def _run_ngspice(deck: str) -> subprocess.CompletedProcess[str]:
    files = Runfiles.Create()
    assert files is not None
    ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert ngspice is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        (directory / "deck.cir").write_text(deck)
        return subprocess.run(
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


def _printed_values(text: str) -> dict[str, float]:
    return {
        name: float(value)
        for name, value in re.findall(r"^(\S+)\s*=\s*(\S+)$", text, re.MULTILINE)
    }


class HugeValTest(unittest.TestCase):
    def test_pow_caret_and_sinh_overflow_report_parmval(self) -> None:
        cases = [
            ("pow", "pow(v(in), 3)", "1e110", r"Error: \S+, 3 out of range for pow"),
            ("caret", "abs(v(in))^2", "1e180", r"Error: \S+, 2 out of range for \^"),
            ("sinh", "sinh(v(in))", "1000", r"Error: \S+ out of range for sinh"),
        ]
        for label, expr, vin, pattern in cases:
            with self.subTest(op=label):
                deck = f"""\
* B-source {label} overflow must report out of range
.options klu
Vin in 0 DC {vin}
B1 out 0 V={expr}
R1 out 0 1k
.control
optran 1 0 0 0 0 0
op
echo sim_status=$sim_status
.endc
.end
"""
                ran = _run_ngspice(deck)
                self.assertIn("sim_status=1", ran.stdout, ran.stdout + ran.stderr)
                self.assertRegex(ran.stderr, pattern)
                self.assertIn("in line b1", ran.stderr)

    def test_maxfloat_intermediate_value_is_not_rejected(self) -> None:
        # Construct exact IEEE-754 `MAXFLOAT` = `(2^24 - 1) * 2^104`
        # (`0x1.fffffep+127`) using 8-digit integer factors so ngspice's
        # `%18.10e` B-source literal reformatting (`inpcom.c`) cannot round the
        # literal away and the tree cannot constant-fold away `v(in)`. Without
        # huge_val.patch on macOS, the final `* 67108864` in `PT_TIMES` hits
        # `*res == HUGE` (`MAXFLOAT`) and falsely reports `out of range for *`.
        deck = """\
* Exact MAXFLOAT intermediate in B-source must succeed cleanly
.options klu
Vin in 0 DC 1
B1 out 0 V=(((((v(in) * 16777215) * 67108864) * 67108864) * 67108864) * 67108864) / 67108864 / 67108864 / 67108864 / 67108864 / 16777215
R1 out 0 1k
.control
set numdgt=15
op
echo sim_status=$sim_status
print v(out)
.endc
.end
"""
        ran = _run_ngspice(deck)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        self.assertIn("sim_status=0", ran.stdout, ran.stdout + ran.stderr)
        self.assertNotIn("Error:", ran.stderr)
        self.assertNotIn("out of range", ran.stderr)
        vals = _printed_values(ran.stdout)
        self.assertAlmostEqual(vals["v(out)"], 1.0, places=12)


if __name__ == "__main__":
    unittest.main()
