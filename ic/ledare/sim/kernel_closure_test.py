"""What every solver action's key holds of the kernel: its files and its
runfiles', as an action runs it (`tool_files`). Every solver action runs the
kernel alone (ic/ledare/spec/simulation.bzl), so a file or repository that
enters them reruns every simulation of every block, and so does an upgrade
of Python or of the protobuf wheel, whose repositories' names change with
it."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

# The kernel's files in this repository: its program and Python's launch of
# it, the protocol that it reads and writes (session.proto's generated code),
# and ngspice's launcher and its init file.
_OWN = {
    "ic/ledare/sim/_kernel.venv/lib/python3.12/site-packages/_bazel_site_init.py",
    "ic/ledare/sim/_kernel.venv/lib/python3.12/site-packages/bazel.pth",
    "ic/ledare/sim/_kernel_stage2_bootstrap.py",
    "ic/ledare/sim/kernel",
    "ic/ledare/sim/kernel.py",
    "ic/ledare/sim/session_pb2.py",
    "tools/ngspice/ngspice",
    "tools/ngspice/scripts/spinit",
}

# The external repositories of its files, by their canonical names: ngspice
# and its code models, rules_python's runfiles library, the protobuf runtime
# that session_pb2.py imports, and Python.
_EXTERNAL = {
    "+http_archive+ngspice",
    "rules_python+",
    "rules_python++pip+pypi_312_protobuf_cp39_abi3_manylinux_2_17_x86_64_3df850c2",
    "rules_python++python+python_3_12_x86_64-unknown-linux-gnu",
}


def _files() -> list[str]:
    files = runfiles.Create()
    path = files.Rlocation("_main/ic/ledare/sim/kernel_closure.txt") if files else None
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
