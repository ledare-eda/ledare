# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The extraction's program in Rust (toolbox/extraction/extract_main.rs) run
as a process, by Magic, on a layout of two wires, with its PDK's extraction
tool's configuration: of a working directory given relative to where it
runs, which Magic, run in it, reads its paths from; and the extraction's
message written beside its text."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import cell_pb2
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path

_PDK = "gf180mcuD"


def _runfile(path: str) -> str:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return found


def _variables() -> dict[str, str]:
    """The runfiles' variables, which the program and Magic's wrapper read."""
    files = runfiles.Create()
    if files is None:
        raise FileNotFoundError("the test has no runfiles")
    return dict(files.EnvVars())


def _wire(gds: Path) -> None:
    """Two metal 1 wires, each with a pin, the top cell `wire`."""
    m1 = next(
        l for l in pdk_testing.load(_PDK).descriptor.layout.layers if l.name == "m1"
    )
    library = gdstk.Library("wire", unit=1e-6, precision=1e-9)
    cell = library.new_cell("wire")
    for name, y in (("a", 0), ("b", 5)):
        cell.add(
            gdstk.rectangle(
                (0, y), (10, y + 1), layer=m1.gds.layer, datatype=m1.gds.datatype
            )
        )
        cell.add(
            gdstk.rectangle(
                (0.3, y + 0.3),
                (0.7, y + 0.7),
                layer=m1.pin.layer,
                datatype=m1.pin.datatype,
            )
        )
        cell.add(
            gdstk.Label(
                name, (0.5, y + 0.5), layer=m1.label.layer, texttype=m1.label.datatype
            )
        )
    library.write_gds(str(gds))


class RelativeWorkdirTest(unittest.TestCase):
    def test_a_relative_workdir_is_where_magic_reads_its_files(self) -> None:
        magic = Path(_runfile(sys.argv[1])).absolute()
        manifest = Path(_runfile(sys.argv[2])).absolute()
        config = Path(_runfile(sys.argv[3])).absolute()
        with tempfile.TemporaryDirectory() as root:
            here = Path(root)
            _wire(here / "wire.gds")
            package = circuit_pb2.Package(top="wire")
            module = package.modules.add(name="wire")
            module.ports.add(name="a")
            module.ports.add(name="b")
            module.netlist.SetInParent()
            (here / "circuit.binpb").write_bytes(package.SerializeToString())
            (here / "cells.binpb").write_bytes(cell_pb2.Library().SerializeToString())
            result = subprocess.run(
                [
                    _runfile(own_path("ledare/toolbox/extraction/extract_program")),
                    "--gds=wire.gds",
                    "--cells=cells.binpb",
                    "--circuit=circuit.binpb",
                    f"--pdk-manifest={manifest}",
                    f"--config={config}",
                    f"--magic={magic}",
                    "--out=out.spice",
                    "--extraction=out.binpb",
                    "--workdir=relative",
                ],
                cwd=here,
                env={**os.environ, **_variables()},
                capture_output=True,
                text=True,
                check=False,
            )
            # Extracted, by Magic in the working directory, as the netlist
            # says, of the wires' two pins.
            self.assertEqual(result.returncode, 0, result.stderr)
            netlist = (here / "out.spice").read_text()
            self.assertTrue(netlist.startswith("* ledare: extracted from the GDS"))
            self.assertIn(".subckt wire", netlist)
            self.assertEqual(
                (here / "relative" / "extracted.spice").read_text(), netlist
            )
            # The message of which the text is written: the subcircuit and
            # its ports, in the schematic's order, and the GDS's hash that
            # the text's first line gives.
            message = extraction_pb2.Extraction.FromString(
                (here / "out.binpb").read_bytes()
            )
            self.assertEqual(message.subcircuit, "wire")
            self.assertEqual(list(message.ports), ["a", "b"])
            self.assertEqual(
                netlist.splitlines()[0],
                f"* ledare: extracted from the GDS with sha256 {message.gds_sha256}",
            )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
