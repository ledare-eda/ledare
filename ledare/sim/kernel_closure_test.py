# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What every solver action's key holds of the kernel: its files and its
runfiles', as an action runs it (`tool_files`). Every solver action runs the
kernel alone (ledare/spec/simulation.bzl), so a file or repository that
enters them reruns every simulation of every block. The kernel is a Rust
binary, which holds what it links (prost, sha2, rules_rust's runfiles
library, the code generated from session.proto and Rust's standard
library) in its bytes, not its runfiles: an upgrade of one of them, or of
rustc, changes the binary and reruns every simulation too, which no list
here can show."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

# The kernel's files in this repository: its binary, and ngspice's launcher
# and its init file. No Python: an upgrade of Python, rules_python or the
# protobuf wheel reruns no simulation.
_OWN = {
    "ledare/sim/solver/kernel",
    "third_party/ngspice/ngspice",
    "third_party/ngspice/scripts/spinit",
}

# The external repositories of its files, by their canonical names: ngspice
# and its code models.
_EXTERNAL = {
    "+http_archive+ngspice",
}


def _files() -> list[str]:
    files = runfiles.Create()
    path = files.Rlocation("_main/ledare/sim/kernel_closure.txt") if files else None
    if path is None:
        raise FileNotFoundError("the kernel's files are not in the runfiles")
    return Path(path).read_text().split()


class KernelClosureTest(unittest.TestCase):
    def test_the_kernel_holds_what_it_simulates_with_alone(self) -> None:
        files = _files()
        own = {path for path in files if not path.startswith("../")}
        external = {
            path.removeprefix("../").partition("/")[0]
            for path in files
            if path.startswith("../")
        }
        message = (
            "the kernel's files changed, which reruns every simulation of every "
            "block: list a file or repository that the kernel needs, or an "
            "upgrade's new name, here; pass what the solver doesn't need in the "
            "session's plan instead (see session.proto)"
        )
        self.assertEqual(own, _OWN, message)
        self.assertEqual(external, _EXTERNAL, message)


if __name__ == "__main__":
    unittest.main()
