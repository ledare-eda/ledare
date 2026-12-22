# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The OTAs' layouts, on both PDKs: the OTA's and `ota_fast`'s, drawn from
its stick diagram (ota.stk), and the low-offset OTA's, drawn from its own
(ota_low_offset.stk). The cells that their layout actions drew hold every
finger of the schematic's MOSFETs and a pin of each of its ports, on the
layers that a parent joins.

What the layouts draw is pinned by the blocks' layout goldens. The tests of
Ledare that use the diagrams are in framework_tests.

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
from ledare.pdk import testing as pdk_testing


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


# The layer of each port's pin, by variant, as its diagram exports it:
# in ota.stk the inputs' free-ended wires on m2, ibias's diode strap on m1,
# out's column on m3 and the supplies' rails on m1;
# in ota_low_offset.stk the inputs' and out's columns on m3, ibias's diode
# strap on m1 and the supplies' rails on m1.
_OTA_PINS = {
    ("inp", "m2"),
    ("inn", "m2"),
    ("out", "m3"),
    ("ibias", "m1"),
    ("vdd", "m1"),
    ("vss", "m1"),
}
_PINS = {
    "ota": _OTA_PINS,
    "ota_fast": _OTA_PINS,
    "ota_low_offset": {
        ("inp", "m3"),
        ("inn", "m3"),
        ("out", "m3"),
        ("ibias", "m1"),
        ("vdd", "m1"),
        ("vss", "m1"),
    },
}


class OtaLayoutTest(unittest.TestCase):
    def test_draws_every_finger_and_a_pin_of_each_port(self) -> None:
        # Every finger of the schematic's MOSFETs, and no dummy; and a pin
        # of each port on the layer that its diagram exports it on (_PINS).
        self.assertEqual(
            set(_Files.cells),
            {(variant, pdk) for variant in _PINS for pdk in ("gf180mcuD", "sky130A")},
        )
        for key in sorted(_Files.cells):
            with self.subTest(variant=key[0], pdk=key[1]):
                cell, package = _drawn(key)
                rules = pdk_testing.load(key[1]).descriptor.layout
                found = fingers(cell, package, rules)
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
                    {(pin.net, pin.layer) for pin in cell.pins}, _PINS[key[0]]
                )

    def test_the_low_offset_inputs_pins_are_either_side_of_the_axis(
        self,
    ) -> None:
        # The low-offset OTA's inputs' pins on their columns beside the
        # pair's upper row, inp's left of the axis and inn's right of it,
        # as in the base OTA.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                cell, _ = _drawn(("ota_low_offset", pdk))
                (inp,) = (p for p in cell.pins if p.net == "inp")
                (inn,) = (p for p in cell.pins if p.net == "inn")
                self.assertLess(inp.rect.x1, 0)
                self.assertGreater(inn.rect.x0, 0)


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
