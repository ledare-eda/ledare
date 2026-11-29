# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The files that a block's and a variant's targets write for programs
outside Python, as their actions wrote them: each one's parameters on a
process in binary (`name_<pdk>_parameters_binary`), which decode to the
message of its built textproto; and its circuit from its schematic alone
(`name_<pdk>_schematic_circuit`), which is the variant's own, and is the
circuit that its layout's action writes, for a block with a layout, and
built without one for a variant of a block that has none, or for a block
of no device."""

from __future__ import annotations

import unittest
from pathlib import Path
from types import ModuleType

from ledare.circuit import circuit_pb2
from ledare.tests.variant_test import (
    required_high_parameters,
    sized_long_parameters,
    sized_parameters,
    sized_pb2,
)

_PACKAGE = Path("ledare/tests/variant_test")

# Each target's parameters library, by its name.
_TARGETS: dict[str, ModuleType] = {
    "sized": sized_parameters,
    "sized_long": sized_long_parameters,
    "required_high": required_high_parameters,
}


def _built(name: str, suffix: str) -> bytes:
    return (_PACKAGE / f"{name}_gf180mcuD_{suffix}").read_bytes()


def _circuit(name: str) -> circuit_pb2.Package:
    return circuit_pb2.Package.FromString(_built(name, "schematic_circuit.binpb"))


class BinaryParametersTest(unittest.TestCase):
    def test_the_textprotos_message(self) -> None:
        for name, library in _TARGETS.items():
            with self.subTest(target=name):
                text = library.parameters("gf180mcuD")
                decoded = type(text).FromString(_built(name, "parameters.binpb"))
                self.assertEqual(text, decoded)
                self.assertEqual(
                    text.SerializeToString(deterministic=True),
                    _built(name, "parameters.binpb"),
                )

    def test_requirements_and_raw_file_binaries(self) -> None:
        for name, library in _TARGETS.items():
            with self.subTest(target=name):
                req = library.requirements("gf180mcuD")
                decoded_req = type(req).FromString(_built(name, "requirements.binpb"))
                self.assertEqual(req, decoded_req)
                self.assertEqual(
                    req.SerializeToString(deterministic=True),
                    _built(name, "requirements.binpb"),
                )

        # Raw input `.txtpb` files on a base block compile cleanly to `.binpb`.
        sized_raw_p = sized_pb2.SizedParameters()
        sized_raw_p.ParseFromString(_built("sized", "parameters_file.binpb"))
        self.assertEqual(sized_raw_p, sized_parameters.parameters("gf180mcuD"))
        sized_raw_r = sized_pb2.SizedRequirements()
        sized_raw_r.ParseFromString(_built("sized", "requirements_file.binpb"))
        self.assertEqual(sized_raw_r, sized_parameters.requirements("gf180mcuD"))


class SchematicCircuitTest(unittest.TestCase):
    def test_the_layouts_circuit(self) -> None:
        for name in ("sized", "sized_long"):
            with self.subTest(target=name):
                self.assertEqual(
                    _built(name, "circuit.binpb"),
                    _built(name, "schematic_circuit.binpb"),
                )

    def test_the_variants_own(self) -> None:
        """The variant's circuit is at its own parameters, its length
        1 um, not its block's."""
        lengths = {}
        for name in ("sized", "sized_long"):
            (module,) = _circuit(name).modules
            (device,) = module.netlist.devices
            lengths[name] = device.mosfet.length_nm
        self.assertEqual({"sized": 500, "sized_long": 1000}, lengths)

    def test_a_variant_of_a_block_without_a_layout(self) -> None:
        circuit = _circuit("required_high")
        self.assertTrue(circuit.top.startswith("required"), circuit.top)

    def test_a_block_of_no_device(self) -> None:
        """unlaid's, whose spec holds the current into its input alone: its
        own module, the top, of its two ports and no device."""
        circuit = _circuit("unlaid")
        (module,) = circuit.modules
        self.assertEqual(circuit.top, module.name)
        self.assertTrue(module.name.startswith("unlaid"), module.name)
        self.assertEqual(["a", "y"], [port.name for port in module.ports])
        self.assertEqual([], list(module.netlist.devices))
        self.assertEqual([], list(module.netlist.instances))


if __name__ == "__main__":
    unittest.main()
