# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a real block's Monte Carlo samples deal the same units before and
after layout (ledare/toolbox/ngspice/compile/mismatch.rs): the identities that
the deck compiler's netlist of the schematic deals, by the devices' paths of
instances, are those that `//ledare/spec/dut:block_under_test` deals from the
block's drawn cell and extracted netlist (`Annotated.units`), by the paths that
the drawn cell names them by, so that a sample before and after layout shares
its values. The buffer places the inverters as blocks, drawn from the
inverter's stick diagram, and the preamplifier draws its devices of several
fingers as quads, from its stick diagram.

    mismatch_units_test
        --block=buffer:<circuit rlocation>:<cells rlocation>:<extraction rlocation>
        --block=preamp:<circuit rlocation>:<cells rlocation>:<extraction rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec.dut import program
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import netlister_testing

_PDK = "gf180mcuD"

# Each block's `(circuit, cells, extraction)` paths from the test's arguments.
_BLOCKS: dict[str, tuple[Path, Path, Path]] = {}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _identities(name: str) -> tuple[set[str], set[str]]:
    """The unit identities that the schematic's netlist deals, and those that
    `block_under_test` deals from the block's drawn cell and extracted
    netlist, of the block under test as DUT."""
    pdk = pdk_testing.load(_PDK)
    circuit_path, cells_path, extraction_path = _BLOCKS[name]
    package = circuit_pb2.Package.FromString(circuit_path.read_bytes())
    schematic = Block(package)
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    grounds = {
        port.name
        for port in schematic.module.ports
        if port.role == circuit_pb2.Port.GROUND
    }
    bench.add(
        "DUT",
        schematic,
        **{
            port.name: "gnd" if port.name in grounds else port.name
            for port in schematic.module.ports
        },
    )
    before = {
        unit
        for draw in netlister_testing.dealt(
            bench.build("units", [ground("gnd")]).package, pdk
        )
        for unit in draw
    }
    extraction = extraction_pb2.Extraction.FromString(extraction_path.read_bytes())
    lvs = lvs_report_pb2.LvsReport(
        cell=extraction.subcircuit,
        netlists_match=True,
        properties_match=True,
        result="Circuits match uniquely.",
        gds_sha256=extraction.gds_sha256,
    )
    built = program.block_under_test(
        label=f"//blocks/{name}:{name}",
        parameters=NoParameters(),
        requirements=NoRequirements(),
        pdk=pdk,
        schematic=package,
        extraction=extraction,
        lvs=lvs,
        cells=cells_path,
        area=False,
        coupling=False,
        cases=False,
    )
    parameters = {
        c.cell: [*c.parameters, *([c.added.parameter] if c.HasField("added") else [])]
        for c in simulation_lib.simulation_of(pdk).mismatch_cells
    }
    after = {
        # A unit's identity, as mismatch.rs's `unit` names it: the device's
        # path of instances, its index and the parameter.
        f"DUT/{u.device}#{u.index}:{parameter}"
        for u in built.dut.annotated[0].units.units
        for parameter in parameters[u.cell]
    }
    return before, after


class MismatchUnitsTest(unittest.TestCase):
    def _check(self, before: set[str], after: set[str]) -> None:
        self.assertGreater(len(before), 0)
        self.assertEqual(before, after)

    def test_the_buffers_inverters(self) -> None:
        self._check(*_identities("buffer"))

    def test_the_preamplifiers_quads(self) -> None:
        self._check(*_identities("preamp"))


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--block",
        action="append",
        required=True,
        help="<block>:<circuit rlocation>:<cells rlocation>:<extraction rlocation>",
    )
    args, rest = parser.parse_known_args(argv[1:])
    for given in args.block:
        name, circuit_loc, cells_loc, extraction_loc = given.split(":")
        _BLOCKS[name] = (
            _runfile(circuit_loc),
            _runfile(cells_loc),
            _runfile(extraction_loc),
        )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
