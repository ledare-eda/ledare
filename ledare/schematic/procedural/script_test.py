# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the generator of a script: the host's errors and the finish's
as a ScriptError at their places, the children built at their fields, and
the cache. The scripts are written here, on the parameters that the host's
fixtures read (fixtures/parameters.txtpb)."""

from __future__ import annotations

import unittest
from pathlib import Path
from typing import Any, cast

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural import procedural_test_pb2
from ledare.schematic.procedural.script import ScriptError, ScriptGenerator
from ledare.schematic.procedural.testing import schematic_script

_HOST = own_path("ledare/schematic/procedural/script_declarations")
_FINISH = own_path("ledare/schematic/procedural/script_circuit")
_PARAMETERS = own_path("ledare/schematic/procedural/fixtures/parameters.txtpb")

# `bits` capacitors from `a` to `b`, and a resistor from `a` to `vss`.
bank = schematic_script(
    "bank",
    """
    ports([inout("a"), inout("b"), ground("vss")])
    for k in range(p().bits):
        capacitor("C%d" % k, "mim", a = net("a"), b = net("b"), w = 5000, l = 5000)
    resistor("R1", "poly_high", a = net("a"), b = net("vss"), body = net("vss"), l = 2000)
    """,
    parameters=procedural_test_pb2.Child,
    module=__name__,
)


_PLACING = '''\
"""Places both children."""
ports([inout("a"), inout("b"), ground("vss")])
instance("XL", child("left"), a = net("a"), b = net("b"), vss = net("vss"))
instance("XR", child("right"), a = net("a"), b = net("b"), vss = net("vss"))
'''

_MISTYPED = '''\
"""A mistyped net."""
ports([inout("a"), inout("b"), ground("vss")])
instance("XL", child("left"), a = net("a"), b = net("bb"), vss = net("vss"))
instance("XR", child("right"), a = net("a"), b = net("b"), vss = net("vss"))
'''

_NO_CLASS = '''\
"""A class that the PDK lacks."""
ports([inout("a"), inout("b")])
capacitor("C1", "mimm", a = net("a"), b = net("b"), w = 5000, l = 5000)
'''


def _parameters() -> procedural_test_pb2.ProceduralTestParameters:
    files = runfiles.Create()
    path = files.Rlocation(_PARAMETERS) if files is not None else None
    assert path is not None, _PARAMETERS
    return text_format.Parse(
        Path(path).read_text(encoding="utf-8"),
        procedural_test_pb2.ProceduralTestParameters(),
    )


def _script(
    name: str, text: str
) -> ScriptGenerator[procedural_test_pb2.ProceduralTestParameters]:
    return ScriptGenerator(
        name,
        procedural_test_pb2.ProceduralTestParameters,
        module=f"ledare.schematic.procedural.{name}",
        script=f"x/{name}.schi.star",
        text=text,
        children={"left": bank, "right": bank},
        host=_HOST,
        finish=_FINISH,
    )


class ScriptGeneratorTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.parameters = _parameters()

    def test_the_children_are_built_at_their_fields(self) -> None:
        script = _script("placing", _PLACING)
        block = script(self.parameters, self.pdk)
        self.assertTrue(block.name.startswith("placing_"), block.name)
        self.assertEqual(script.module, "ledare.schematic.procedural.placing")
        left = block.instance("XL")
        right = block.instance("XR")
        self.assertIs(left, bank(self.parameters.left, self.pdk))
        self.assertIs(right, bank(self.parameters.right, self.pdk))
        self.assertEqual(len(left.module.netlist.devices), 3)
        self.assertEqual(len(right.module.netlist.devices), 4)
        assert left.origin is not None
        self.assertIs(left.origin.generator, bank)
        assert block.origin is not None
        self.assertIs(block.origin.generator, script)
        self.assertEqual(block.origin.parameters, self.parameters)

    def test_the_cache(self) -> None:
        script = _script("placing", _PLACING)
        block = script(self.parameters, self.pdk)
        self.assertIs(script(self.parameters, self.pdk), block)
        again = script.build_uncached(self.parameters, self.pdk)
        self.assertIsNot(again, block)
        self.assertEqual(again, block)
        other = procedural_test_pb2.ProceduralTestParameters()
        other.CopyFrom(self.parameters)
        other.right.bits = 1
        self.assertNotEqual(script(other, self.pdk).name, block.name)

    def test_the_hosts_errors_at_their_places(self) -> None:
        with self.assertRaises(ScriptError) as raised:
            _script("mistyped", _MISTYPED)(self.parameters, self.pdk)
        line = 'instance("XL", child("left"), a = net("a"), b = net("bb"), vss = net("vss"))'
        self.assertEqual(
            str(raised.exception),
            "x/mistyped.schi.star:3:1: the net `bb` joins one connection, `b` of `XL`, and a "
            "net that is no port joins two connections at least; the nearest of the "
            "module's nets is `b`. A connection left open is `no_connect()`.\n"
            f"{line}\n{'^' * len(line)}",
        )

    def test_the_finishs_errors_at_their_places(self) -> None:
        with self.assertRaises(ScriptError) as raised:
            _script("no_class", _NO_CLASS)(self.parameters, self.pdk)
        line = 'capacitor("C1", "mimm", a = net("a"), b = net("b"), w = 5000, l = 5000)'
        self.assertEqual(
            str(raised.exception),
            "x/no_class.schi.star:3:1: gf180mcuD has no capacitor class 'mimm' (mim)\n"
            f"{line}\n{'^' * len(line)}",
        )

    def test_parameters_of_another_type(self) -> None:
        with self.assertRaises(TypeError):
            _script("placing", _PLACING)(
                cast(Any, procedural_test_pb2.Child(bits=1)), self.pdk
            )


if __name__ == "__main__":
    unittest.main()
