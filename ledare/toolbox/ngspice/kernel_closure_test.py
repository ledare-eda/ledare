# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What every solver action's key holds of the kernel: its files and its
runfiles', as an action runs it (`tool_files`). Every solver action runs the
kernel alone (ledare/spec/simulation.bzl), so a file or repository that
enters them reruns every simulation of every block. The kernel is a Rust
binary, which holds what it links (buffa, sha2, rules_rust's runfiles
library, the code generated from the ngspice simulator's request.proto and
from Ledare's session.proto and result.proto, the conversion of its plots,
listings and read-backs, `ngspice_convert`, with Ledare's labels, the writer
of plots' Arrow files, `waveforms_write`, with the 25 crates of
`@arrow_crates` that it links, and Rust's standard library) in its bytes,
not its runfiles: an upgrade of one of them, or of rustc, changes the binary
and reruns every simulation too, which no list of files can show. What it
must not link is the reader's: `waveforms_read`, the map (`memmap2`) and the
decoder, so that an edit of the reader reruns no simulation; nor the deck
compiler or the circuit's schema, which the compile program holds
(proposals/done/pdk_packages.md, "The simulator"); the kernel's dependencies
(`kernel_deps`, a query of the build's graph) are held to that."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

# The kernel's files in this repository: its binary, the ngspice simulator's
# solve program, and ngspice's launcher and its init file. No Python: an
# upgrade of Python, rules_python or the protobuf wheel reruns no simulation.
_OWN = {
    "ledare/toolbox/ngspice/solver/kernel",
    "third_party/ngspice/ngspice",
    "third_party/ngspice/scripts/spinit",
}

# Its files of external repositories, by their paths under the repositories'
# canonical names: ngspice's binary and its code models, each by its name, so
# that another file of their repository, such as the card reader
# (`@ngspice//:cards`), fails the test where it enters the kernel's runfiles.
_EXTERNAL = {
    "+http_archive+ngspice/ngspice",
    "+http_archive+ngspice/codemodels/analog.so",
    "+http_archive+ngspice/codemodels/digital.so",
    "+http_archive+ngspice/codemodels/spice2poly.so",
    "+http_archive+ngspice/codemodels/table.so",
    "+http_archive+ngspice/codemodels/tlines.so",
    "+http_archive+ngspice/codemodels/xtradev.so",
    "+http_archive+ngspice/codemodels/xtraevt.so",
}


# What the kernel never links, by a part of a label: the reader of plots'
# Arrow files and its map, whose edit would rerun every simulation
# (decisions/netlists_and_simulation.md, "ngspice's raw plots are read by the
# solver's kernel, ..."); and the deck compiler, the compile program's.
_UNLINKED = (
    "//ledare/sim/waveforms:reader",
    "memmap2",
    "//ledare/toolbox/ngspice/compile",
)

# And by its whole label: the circuit's schema, its code generated in either
# language, and the crate that reads a circuit, the compile program's. Not
# the rest of the package: the kernel writes Ledare's names of a circuit's
# parts by the names crate (`//ledare/circuit:names_rust`, through
# `deck_words`), which links none of the schema.
_UNLINKED_TARGETS = (
    "//ledare/circuit:circuit.proto",
    "//ledare/circuit:circuit_proto",
    "//ledare/circuit:circuit_py_pb2",
    "//ledare/circuit:circuit_rust_proto",
    "//ledare/circuit:circuit_rust",
)


def _runfile(path: str) -> str:
    files = runfiles.Create()
    found = files.Rlocation(path) if files else None
    if found is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found).read_text()


def _files() -> list[str]:
    return _runfile("_main/ledare/toolbox/ngspice/kernel_closure.txt").split()


class KernelClosureTest(unittest.TestCase):
    def test_the_kernel_holds_what_it_simulates_with_alone(self) -> None:
        files = _files()
        own = {path for path in files if not path.startswith("../")}
        external = {
            path.removeprefix("../") for path in files if path.startswith("../")
        }
        message = (
            "the kernel's files changed, which reruns every simulation of every "
            "block: list a file that the kernel needs, or an upgrade's new "
            "name, here; keep what the solve program doesn't need in the "
            "compile program instead (see the ngspice simulator's request.proto)"
        )
        self.assertEqual(own, _OWN, message)
        self.assertEqual(external, _EXTERNAL, message)

    def test_the_kernel_links_the_writer_and_no_reader(self) -> None:
        """The kernel's dependencies hold the writer of plots' Arrow files
        and none of the reader's: neither the reader nor its map."""
        deps = _runfile("_main/ledare/toolbox/ngspice/kernel_deps").split()
        self.assertIn("//ledare/sim/waveforms:writer", deps)
        for unlinked in _UNLINKED:
            self.assertEqual([d for d in deps if unlinked in d], [], unlinked)
        self.assertEqual([d for d in deps if d in _UNLINKED_TARGETS], [])


if __name__ == "__main__":
    unittest.main()
