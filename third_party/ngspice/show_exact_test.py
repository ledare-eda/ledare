# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A regression test of show_exact.patch: with `set show_exact`, `show`
prints each name whole and each value in 17 significant digits, which are
the doubles that `print` gives; without it, `show` prints what ngspice 47
printed before the patch, to the byte (`_DEFAULT`, which the unpatched
build printed for this deck). Without the patch, the first fails: the
names are cut to 21 characters and the values to 6 digits."""

from __future__ import annotations

import re
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

_NGSPICE = "_main/third_party/ngspice/ngspice"

# A finger in a subcircuit whose flattened name is longer than 21
# characters, with values of more than 6 digits, and one at the top.
_DECK = """* show_exact
.model nch nmos level=54 version=4.5
.subckt a_subcircuit_of_a_long_name d g s b
m0 d g s b nch w=1.1e-06 l=3.3e-07 sa=1.2345678901234e-06 sb=2e-06 delvto=0.0123456789012345 mulu0=1.0987654321098765
.ends a_subcircuit_of_a_long_name
Xan_instance_of_a_long_name d g 0 0 a_subcircuit_of_a_long_name
M1 d g 0 0 nch w=2e-06 l=5e-07
Vd d 0 1
Vg g 0 0.8
.control
op
show m : w l sa delvto mulu0 > ./default.txt
set show_exact
show m : w l sa delvto mulu0 > ./exact.txt
set numdgt=17
print @m.xan_instance_of_a_long_name.m0[sa] @m.xan_instance_of_a_long_name.m0[delvto] @m.xan_instance_of_a_long_name.m0[mulu0] @m1[w] > ./printed.txt
.endc
.end
"""

# What the unpatched ngspice 47 printed of `_DECK`'s first `show`.
_DEFAULT = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device                    m1 m.xan_instance_of_a_l\n"
    "      model                   nch                   nch\n"
    "          w                 2e-06               1.1e-06\n"
    "          l                 5e-07               3.3e-07\n"
    "         sa                     0           1.23457e-06\n"
    "     delvto                     0             0.0123457\n"
    "      mulu0                     1               1.09877\n"
    "\n"
)


class ShowExactTest(unittest.TestCase):
    def test_show_prints_whole_names_and_exact_values_only_when_asked(self) -> None:
        files = runfiles.Create()
        assert files is not None
        ngspice = files.Rlocation(_NGSPICE)
        assert ngspice is not None
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            (directory / "deck.cir").write_text(_DECK)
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
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            default = (directory / "default.txt").read_text()
            exact = (directory / "exact.txt").read_text()
            printed = (directory / "printed.txt").read_text()
        self.assertEqual(default, _DEFAULT)
        rows = {
            line.split()[0]: line.split()[1:]
            for line in exact.splitlines()[1:]
            if line.strip()
        }
        self.assertEqual(rows["device"], ["m1", "m.xan_instance_of_a_long_name.m0"])
        self.assertEqual(rows["model"], ["nch", "nch"])
        values = {
            name: float(value)
            for name, value in re.findall(r"^(@\S+) = (\S+)$", printed, re.MULTILINE)
        }
        long = "@m.xan_instance_of_a_long_name.m0"
        for parameter in ("sa", "delvto", "mulu0"):
            self.assertEqual(float(rows[parameter][1]), values[f"{long}[{parameter}]"])
        self.assertEqual(float(rows["w"][0]), values["@m1[w]"])
        self.assertEqual(rows["delvto"][1], "0.012345678901234499")


if __name__ == "__main__":
    unittest.main()
