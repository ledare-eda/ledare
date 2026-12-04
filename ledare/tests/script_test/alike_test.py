# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit of alike.schi.star, built through its `ScriptGenerator`, is the
one that alike.py's Python `Netlist` builds, byte for byte, at two sizes on
both PDKs (proposals/done/procedural_schematics.md, "The fixture")."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters_pb2, units
from ledare.pdk import testing as pdk_testing
from ledare.quantity import quantity_pb2
from ledare.runfiles import own_path
from ledare.schematic.procedural.script import ScriptGenerator
from ledare.tests.script_test import alike
from ledare.tests.script_test.alike_pb2 import AlikeParameters, ChildParameters

_SCRIPT = "ledare/tests/script_test/alike.schi.star"
_HOST = own_path("ledare/schematic/procedural/script_declarations")
_FINISH = own_path("ledare/schematic/procedural/script_circuit")

# The width of the chain's resistors, which differs between the PDKs, as
# each PDK has its own parameters: gf180mcuD's poly_high is 1 µm wide at
# least, and sky130A's is 0.35 µm wide alone.
_RESISTOR_WIDTH_NM = {"gf180mcuD": 1000, "sky130A": 350}


def _text() -> str:
    files = runfiles.Create()
    path = files.Rlocation(own_path(f"{_SCRIPT}")) if files is not None else None
    assert path is not None, _SCRIPT
    return Path(path).read_text(encoding="utf-8")


def _small(pdk: str) -> AlikeParameters:
    return AlikeParameters(
        input_width=units.nm(2000),
        input_length=units.nm(500),
        input_fingers=2,
        input_multiplier=1,
        load_size=parameters_pb2.MosfetSize(w=units.nm(1000), l=units.nm(500)),
        tail_current=quantity_pb2.Quantity(value=25, unit="uA"),
        units=2,
        resistor_width=units.nm(_RESISTOR_WIDTH_NM[pdk]),
        resistor_length=units.nm(2000),
        bits=2,
        capacitor_side=units.nm(5000),
        diode_side=units.nm(500),
        leg=ChildParameters(length=units.nm(2000)),
    )


def _large(pdk: str) -> AlikeParameters:
    """More units than the small size's, so that the loops take other
    turns, and other sizes."""
    return AlikeParameters(
        input_width=units.nm(6000),
        input_length=units.nm(1000),
        input_fingers=3,
        input_multiplier=2,
        load_size=parameters_pb2.MosfetSize(
            w=units.nm(2000), l=units.nm(500), fingers=2, multiplier=2
        ),
        tail_current=quantity_pb2.Quantity(value=45, unit="uA"),
        units=5,
        resistor_width=units.nm(_RESISTOR_WIDTH_NM[pdk]),
        resistor_length=units.nm(3000),
        bits=4,
        capacitor_side=units.nm(6000),
        diode_side=units.nm(1000),
        leg=ChildParameters(length=units.nm(4000)),
    )


class AlikeTest(unittest.TestCase):
    def test_the_script_builds_the_generators_package(self) -> None:
        script = ScriptGenerator(
            "alike",
            AlikeParameters,
            module="ledare.tests.script_test.alike",
            script=_SCRIPT,
            text=_text(),
            children={"leg": alike.leg},
            host=_HOST,
            finish=_FINISH,
        )
        names: set[str] = set()
        for pdk_name in sorted(_RESISTOR_WIDTH_NM):
            pdk = pdk_testing.load(pdk_name)
            for size in (_small, _large):
                with self.subTest(pdk=pdk_name, size=size.__name__):
                    parameters = size(pdk_name)
                    built = script(parameters, pdk)
                    expected = alike.alike(parameters, pdk)
                    self.assertEqual(
                        built.package.SerializeToString(deterministic=True),
                        expected.package.SerializeToString(deterministic=True),
                    )
                    self.assertEqual(
                        built.describe_intents(), expected.describe_intents()
                    )
                    self.assertTrue(built.name.startswith("alike_"), built.name)
                    names.add(built.name)
        # Each size on each PDK is a circuit of its own.
        self.assertEqual(len(names), 4)


if __name__ == "__main__":
    unittest.main()
