"""The OTA's layout, drawn from its stick diagram (ota.stk), on both PDKs,
of the block and of `ota_fast`: the cells that its layout actions drew
hold every finger of the schematic's MOSFETs and a pin of each of its
ports, on the layers that a parent joins.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the OTA's diagram are in framework_tests.

    ota_layout_test --cells=<variant>:<pdk>=<rlocation>
        --circuit=<variant>:<pdk>=<rlocation> ...
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.fingers import fingers


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each variant's cells and
    circuit on each PDK as its layout action wrote them, by
    `(variant, pdk)`."""

    cells: dict[tuple[str, str], Path] = {}
    circuits: dict[tuple[str, str], Path] = {}


def _drawn(key: tuple[str, str]) -> tuple[Cell, circuit_pb2.Package]:
    """The cell that the layout action drew of `key`'s variant on its
    PDK, and the circuit that it drew it of."""
    library = cell_pb2.Library.FromString(_Files.cells[key].read_bytes())
    package = circuit_pb2.Package.FromString(_Files.circuits[key].read_bytes())
    return from_library(library), package


class OtaLayoutTest(unittest.TestCase):
    def test_draws_every_finger_and_a_pin_of_each_port(self) -> None:
        # Every finger of the schematic's MOSFETs, and no dummy; and a pin
        # of each port on the layer that the diagram exports it on: the
        # inputs' free-ended wires and ibias's stub over the bias row's
        # gate strap on m2, out's column on m3, the supplies' rails on m1.
        self.assertEqual(
            set(_Files.cells),
            {
                (variant, pdk)
                for variant in ("ota", "ota_fast")
                for pdk in ("gf180mcuD", "sky130A")
            },
        )
        for key in sorted(_Files.cells):
            with self.subTest(variant=key[0], pdk=key[1]):
                cell, package = _drawn(key)
                found = fingers(cell, package)
                (module,) = (m for m in package.modules if m.name == cell.name)
                self.assertEqual(
                    Counter(f.device for f in found if not f.dummy),
                    Counter(
                        {
                            device.name: device.mosfet.fingers
                            * device.mosfet.multiplier
                            for device in module.netlist.devices
                        }
                    ),
                )
                self.assertFalse(any(f.dummy for f in found))
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in cell.pins},
                    {
                        ("inp", "m2"),
                        ("inn", "m2"),
                        ("out", "m3"),
                        ("ibias", "m2"),
                        ("vdd", "m1"),
                        ("vss", "m1"),
                    },
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="variant:pdk=rlocation")
    p.add_argument(
        "--circuit", action="append", default=[], help="variant:pdk=rlocation"
    )
    args, rest = p.parse_known_args(argv[1:])
    for given, into in ((args.cells, _Files.cells), (args.circuit, _Files.circuits)):
        for item in given:
            key, _, rlocation = item.partition("=")
            variant, _, pdk = key.partition(":")
            into[(variant, pdk)] = _runfile(rlocation)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
