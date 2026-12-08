# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A regression test of numparse_int_range.patch: a real written as a whole
number outside int's range stays a real, so that `set` keeps it and a real
option, `rshunt`, takes it, whether written in the netlist's `.options` or in
`option` in `.control`.

Without the patch on arm64, where the conversion saturates, 1e12, 1T and 2^31
read as 2147483647 and -2^31 - 1 as -2147483648, and `rshunt=1e12` shunts
every node by 2147483647 ohms. On x86-64 the unpatched build gave the patched
results already."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles


def _run(deck: str) -> str:
    files = runfiles.Create()
    assert files is not None
    ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
    assert ngspice is not None
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        (directory / "deck.cir").write_text(deck)
        ran = subprocess.run(
            [ngspice, "-b", "deck.cir"],
            cwd=directory,
            env={**files.EnvVars(), "HOME": str(directory), "PATH": "/usr/bin:/bin"},
            capture_output=True,
            text=True,
            check=False,
        )
        assert ran.returncode == 0, ran.stdout + ran.stderr
        return ran.stdout


# Each value as `set` reads it, echoed with `csnumprec=17` so that a real
# prints in 17 significant digits and an int in full.
_SET = {
    "e12": ("1e12", "1000000000000"),
    "tera": ("1T", "1000000000000"),
    "int_max": ("2147483647", "2147483647"),
    "int_max_plus_one": ("2147483648", "2147483648"),
    "int_min": ("-2147483648", "-2147483648"),
    "int_min_minus_one": ("-2147483649", "-2147483649"),
    "half_past_int_max": ("2147483647.5", "2147483647.5"),
}


class NumparseIntRangeTest(unittest.TestCase):
    def test_set_keeps_whole_numbers_outside_int_range(self) -> None:
        sets = "".join(f"set {name}={text}\n" for name, (text, _) in _SET.items())
        echoes = "".join(f"echo {name}=${name}\n" for name in _SET)
        stdout = _run(
            "* set\nV1 a 0 1\nR1 a 0 1\n.control\nset csnumprec=17\n"
            f"{sets}{echoes}quit\n.endc\n.end\n"
        )
        echoed = dict(line.split("=", 1) for line in stdout.splitlines() if "=" in line)
        for name, (text, expected) in _SET.items():
            with self.subTest(value=text):
                self.assertEqual(echoed.get(name), expected, stdout)

    def test_rshunt_takes_reals_outside_int_range(self) -> None:
        # 1 V across 1e12 ohms into a node held only by rshunt: v(b) is
        # R / (1e12 + R). 2147483647 is an int, the others reals.
        for text, resistance in (
            ("1e12", 1e12),
            ("1T", 1e12),
            ("2147483648", 2147483648.0),
            ("2147483647", 2147483647.0),
            ("1000000000000.5", 1000000000000.5),
        ):
            for where in ("netlist", "control"):
                with self.subTest(rshunt=text, where=where):
                    options = f".options rshunt={text}\n" if where == "netlist" else ""
                    option = f"option rshunt={text}\n" if where == "control" else ""
                    stdout = _run(
                        f"* rshunt\n{options}V1 a 0 1\nR1 a b 1e12\n.control\n"
                        f"{option}set numdgt=17\nop\nprint v(b)\nquit\n.endc\n.end\n"
                    )
                    printed = [
                        line for line in stdout.splitlines() if line.startswith("v(b)")
                    ]
                    self.assertEqual(len(printed), 1, stdout)
                    expected = resistance / (1e12 + resistance)
                    self.assertAlmostEqual(
                        float(printed[0].split("=")[1]),
                        expected,
                        delta=1e-12 * expected,
                    )


if __name__ == "__main__":
    unittest.main()
