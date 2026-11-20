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

from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural import procedural_test_pb2
from ledare.schematic.procedural.script import ScriptError, ScriptGenerator
from ledare.schematic.schematic import Netlist, generator, ground, inout

_HOST = "_main/ledare/schematic/procedural/script_declarations"
_FINISH = "_main/ledare/schematic/procedural/script_circuit"
_PARAMETERS = "_main/ledare/schematic/procedural/fixtures/parameters.txtpb"


@generator(
    parameters=procedural_test_pb2.Child,
    ports=[inout("a"), inout("b"), ground("vss")],
)
def bank(p: procedural_test_pb2.Child, pdk: Pdk, netlist: Netlist) -> None:
    """`bits` capacitors from `a` to `b`, and a resistor from `a` to `vss`."""
    mim = pdk.capacitor_class("mim")
    for k in range(p.bits):
        netlist.add(f"C{k}", mim.capacitor(w=5000, l=5000), a="a", b="b")
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=2000),
        a="a",
        b="vss",
        body="vss",
    )


_PLACING = '''\
"""Places both children."""
ports([inout("a"), inout("b"), ground("vss")])
instance("XL", child("left"), a = "a", b = "b", vss = "vss")
instance("XR", child("right"), a = "a", b = "b", vss = "vss")
'''

_MISTYPED = '''\
"""A mistyped net."""
ports([inout("a"), inout("b"), ground("vss")])
instance("XL", child("left"), a = "a", b = "bb", vss = "vss")
instance("XR", child("right"), a = "a", b = "b", vss = "vss")
'''

_NO_CLASS = '''\
"""A class that the PDK lacks."""
ports([inout("a"), inout("b")])
capacitor("C1", "mimm", a = "a", b = "b", w = 5000, l = 5000)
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
        self.pdk = pdk_lib.load("gf180mcuD")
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
        line = 'instance("XL", child("left"), a = "a", b = "bb", vss = "vss")'
        self.assertEqual(
            str(raised.exception),
            "x/mistyped.schi.star:3:1: the net `bb` is on one pin, `b` of `XL`, and a "
            "net that is no port is on two pins at least; the nearest of the "
            "module's nets is `b`. A pin left open is `no_connect()`.\n"
            f"{line}\n{'^' * len(line)}",
        )

    def test_the_finishs_errors_at_their_places(self) -> None:
        with self.assertRaises(ScriptError) as raised:
            _script("no_class", _NO_CLASS)(self.parameters, self.pdk)
        line = 'capacitor("C1", "mimm", a = "a", b = "b", w = 5000, l = 5000)'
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
