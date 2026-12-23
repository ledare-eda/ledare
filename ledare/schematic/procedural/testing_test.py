# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the in-process `.schi.star` testing helper (`testing.py`):
byte-for-byte parity with `ScriptGenerator`, static and template decorator
forms, `build_script`, children, intent sources, caching, and exact error
diagnostics."""

from __future__ import annotations

import unittest
from pathlib import Path
from typing import Any, cast

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.descriptor_set import descriptor_set
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.procedural import _script_testing, procedural_test_pb2
from ledare.schematic.procedural.script import ScriptError, ScriptGenerator
from ledare.schematic.procedural.testing import build_script, schematic_script
from ledare.schematic.schematic import Block, SchematicError

_HOST = own_path("ledare/schematic/procedural/script_declarations")
_FINISH = own_path("ledare/schematic/procedural/script_circuit")
_PARAMETERS = own_path("ledare/schematic/procedural/fixtures/parameters.txtpb")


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

_WITH_INTENTS = """
ports([inp("inp"), out("out"), ground("vss")])
nmos("M1", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = 500)
nmos("M2", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = 500)
intents([
    precise_match([part("M1"), part("M2")]),
    sensitive(net("inp")),
])
"""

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


class TestingHelperTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.parameters = _parameters()

    def test_parity_with_script_generator(self) -> None:
        subprocess_gen = ScriptGenerator(
            "placing",
            procedural_test_pb2.ProceduralTestParameters,
            module=__name__,
            script="x/placing.schi.star",
            text=_PLACING,
            children={"left": bank, "right": bank},
            host=_HOST,
            finish=_FINISH,
        )
        in_process_gen = schematic_script(
            "placing",
            _PLACING,
            parameters=procedural_test_pb2.ProceduralTestParameters,
            children={"left": bank, "right": bank},
            module=__name__,
            script="x/placing.schi.star",
        )
        expected = subprocess_gen(self.parameters, self.pdk)
        actual = in_process_gen(self.parameters, self.pdk)
        self.assertEqual(
            actual.package.SerializeToString(deterministic=True),
            expected.package.SerializeToString(deterministic=True),
        )
        self.assertEqual(actual.intents, expected.intents)
        self.assertIs(actual.instance("XL"), bank(self.parameters.left, self.pdk))
        self.assertIs(actual.instance("XR"), bank(self.parameters.right, self.pdk))
        assert actual.origin is not None
        self.assertIs(actual.origin.generator, in_process_gen)
        self.assertEqual(actual.origin.parameters, self.parameters)

    def test_intent_sources_parity(self) -> None:
        subprocess_gen = ScriptGenerator(
            "pair",
            NoParameters,
            module=__name__,
            script="pair.schi.star",
            text=_WITH_INTENTS.lstrip("\n"),
            children={},
            host=_HOST,
            finish=_FINISH,
        )
        in_process_gen = schematic_script("pair", _WITH_INTENTS)
        expected = subprocess_gen(NoParameters(), self.pdk)
        actual = in_process_gen(NoParameters(), self.pdk)
        self.assertEqual(
            actual.package.SerializeToString(deterministic=True),
            expected.package.SerializeToString(deterministic=True),
        )
        self.assertEqual(actual.intents, expected.intents)
        self.assertEqual(actual.describe_intents(), expected.describe_intents())

    def test_template_decorator_and_bare_decorator(self) -> None:
        @schematic_script(parameters=procedural_test_pb2.Child)
        def dynamic_stage(p: procedural_test_pb2.Child, pdk: Pdk) -> str:
            l = pdk.device_class("core").min_length_nm
            return f"""
            ports([inp("inp"), out("out"), ground("vss")])
            nmos("M1", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = {l}, fingers = {p.bits})
            """

        @schematic_script
        def bare_cap(_p: NoParameters, pdk: Pdk) -> str:
            return """
            ports([inout("a"), inout("b")])
            capacitor("C1", "mim", a = net("a"), b = net("b"), w = 5000, l = 5000)
            """

        stage_block = dynamic_stage(procedural_test_pb2.Child(bits=2), self.pdk)
        self.assertTrue(stage_block.name.startswith("dynamic_stage_"), stage_block.name)
        self.assertEqual(dynamic_stage.module, __name__)
        (device,) = stage_block.module.netlist.devices
        self.assertEqual(
            device.mosfet.length_nm, self.pdk.device_class("core").min_length_nm
        )
        self.assertEqual(device.mosfet.fingers, 2)

        cap_block = bare_cap(NoParameters(), self.pdk)
        self.assertTrue(cap_block.name.startswith("bare_cap_"), cap_block.name)
        self.assertEqual(bare_cap.module, __name__)
        self.assertIs(bare_cap(NoParameters(), self.pdk), cap_block)

    def test_no_parameters_child_without_proto_field(self) -> None:
        leaf = schematic_script(
            "leaf",
            """
            ports([inout("a"), inout("b")])
            capacitor("C1", "mim", a = net("a"), b = net("b"), w = 5000, l = 5000)
            """,
        )
        parent = schematic_script(
            "parent",
            """
            ports([inout("a"), inout("b")])
            instance("X1", child("leaf"), a = net("a"), b = net("b"))
            """,
            children={"leaf": leaf},
        )
        block = parent(NoParameters(), self.pdk)
        self.assertIs(block.instance("X1"), leaf(NoParameters(), self.pdk))

    def test_build_script_with_pre_built_child(self) -> None:
        child_block: Block = build_script(
            "sub",
            """
            ports([inout("a"), inout("b")])
            capacitor("C1", "mim", a = net("a"), b = net("b"), w = 5000, l = 5000)
            """,
            self.pdk,
        )
        top_block = build_script(
            "top",
            """
            ports([inout("a"), inout("b")])
            instance("X1", child("sub"), a = net("a"), b = net("b"))
            """,
            self.pdk,
            children={"sub": child_block},
        )
        self.assertTrue(top_block.name.startswith("top_"), top_block.name)
        self.assertIs(top_block.instance("X1"), child_block)
        self.assertIsNone(top_block.origin)

    def test_host_and_finish_errors_match_script_generator(self) -> None:
        mistyped = schematic_script(
            "mistyped",
            _MISTYPED,
            parameters=procedural_test_pb2.ProceduralTestParameters,
            children={"left": bank, "right": bank},
            script="x/mistyped.schi.star",
        )
        with self.assertRaises(ScriptError) as raised:
            mistyped(self.parameters, self.pdk)
        line = 'instance("XL", child("left"), a = net("a"), b = net("bb"), vss = net("vss"))'
        self.assertEqual(
            str(raised.exception),
            "x/mistyped.schi.star:3:1: the net `bb` joins one connection, `b` of `XL`, and a "
            "net that is no port joins two connections at least; the nearest of the "
            "module's nets is `b`. A connection left open is `no_connect()`.\n"
            f"{line}\n{'^' * len(line)}",
        )

        no_class = schematic_script(
            "no_class",
            _NO_CLASS,
            parameters=procedural_test_pb2.ProceduralTestParameters,
            script="x/no_class.schi.star",
        )
        with self.assertRaises(ScriptError) as raised_finish:
            no_class(self.parameters, self.pdk)
        finish_line = (
            'capacitor("C1", "mimm", a = net("a"), b = net("b"), w = 5000, l = 5000)'
        )
        self.assertEqual(
            str(raised_finish.exception),
            "x/no_class.schi.star:3:1: gf180mcuD has no capacitor class 'mimm' (mim)\n"
            f"{finish_line}\n{'^' * len(finish_line)}",
        )

    def test_validation_errors(self) -> None:
        with self.assertRaises(ValueError):
            schematic_script("foo", "ports([])", script="x/bar.schi.star")
        with self.assertRaises(ValueError):
            schematic_script("foo", "ports([])", script="fixtures/foo.schi.star/")
        with self.assertRaises(ValueError):
            schematic_script("prefix/foo", "ports([])")
        with self.assertRaises(ValueError):
            schematic_script("pair\n", "ports([])")
        with self.assertRaises(TypeError):
            bank(cast(Any, NoParameters()), self.pdk)
        bad_child = schematic_script(
            "bad_child",
            """
            ports([inout("a"), inout("b")])
            instance("X1", child("missing"), a = net("a"), b = net("b"))
            """,
            children={"missing": bank},
        )
        with self.assertRaises(SchematicError):
            bad_child(NoParameters(), self.pdk)

    def test_static_dedent_preserves_extra_leading_newline(self) -> None:
        source = (
            '\n\nports([inout("a"), inout("b")])\n'
            'capacitor("C1", "mimm", a = net("a"), b = net("b"), w = 5000, l = 5000)\n'
        )
        gen = schematic_script("dup", source)
        with self.assertRaises(ScriptError) as gen_err:
            gen(NoParameters(), self.pdk)
        with self.assertRaises(ScriptError) as one_shot_err:
            build_script("dup", source, self.pdk)
        self.assertEqual(str(gen_err.exception), str(one_shot_err.exception))
        self.assertIn("dup.schi.star:3:1:", str(gen_err.exception))

    def test_wrapper_and_callable_children(self) -> None:
        wrapper = schematic_script(
            "wrapper",
            """
            ports([inout("a"), inout("b"), ground("vss")])
            instance("X1", child("sub"), a = net("a"), b = net("b"), vss = net("vss"))
            """,
            parameters=procedural_test_pb2.Child,
            children={"sub": bank},
        )
        child_params = procedural_test_pb2.Child(bits=2)
        wrapped = wrapper(child_params, self.pdk)
        self.assertIs(wrapped.instance("X1"), bank(child_params, self.pdk))

        fixed = schematic_script(
            "fixed",
            """
            ports([inout("a"), inout("b"), ground("vss")])
            instance("X1", child("sub"), a = net("a"), b = net("b"), vss = net("vss"))
            """,
            children={"sub": lambda _p, pdk: bank(child_params, pdk)},
        )
        fixed_block = fixed(NoParameters(), self.pdk)
        self.assertIs(fixed_block.instance("X1"), bank(child_params, self.pdk))

    def test_extension_caller_errors(self) -> None:
        with self.assertRaisesRegex(RuntimeError, "descriptors"):
            _script_testing.build(
                "bad.schi.star",
                "ports([])",
                b"\xff",
                "ledare.NoParameters",
                b"",
                b"",
                [],
            )
        descriptor = NoParameters.DESCRIPTOR
        assert descriptor is not None
        no_params_desc = descriptor_set(descriptor)
        with self.assertRaisesRegex(RuntimeError, r"\.schi\.star"):
            _script_testing.build(
                "not_a_script",
                "ports([])",
                no_params_desc,
                "ledare.NoParameters",
                b"",
                b"",
                [],
            )


if __name__ == "__main__":
    unittest.main()
