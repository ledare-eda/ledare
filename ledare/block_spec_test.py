# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests block_spec.py and importing.py: a block's spec built from the
references and the files that a check's action names, of a block of this
test's own, and what it refuses, each reference that names no attribute
and each wrong pair in the order of checks that its caller had."""

from __future__ import annotations

import argparse
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import block_spec, child, importing, units
from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.requirements_test_pb2 import Use
from ledare.schematic.schematic import Block, Generator, Netlist, inout
from ledare.spec.spec import Spec
from ledare.units_pb2 import Length

_PDK = pdk_testing.load("sky130A")


def _stage(p: Length, pdk: Pdk) -> Block:
    core = pdk.device_class("core")
    netlist = Netlist()
    nmos = core.nmos(w=core.min_width_nm, l=units.length_nm(p))
    netlist.add("M1", nmos, d="a", g="a", s="b", b="b")
    return netlist.build("stage", [inout("a"), inout("b")])


# The block's generator and its spec's class, as its target names them.
_GENERATOR = Generator("stage", Length, _stage, __name__)
_STAGE = f"{__name__}:_GENERATOR"
_SPEC = f"{__name__}:_StageSpec"


class _StageSpec(
    Spec[Length, Use],
    no_operating_point="a fixture of block_spec_test, which builds it alone",
    no_activity="a fixture of block_spec_test, which builds it alone",
):
    pass


class _Files:
    """The block's parameters and requirements, written where a target's
    arguments would name them."""

    def __init__(self) -> None:
        directory = Path(tempfile.mkdtemp())
        self.parameters = directory / "parameters.txtpb"
        self.parameters.write_text(text_format.MessageToString(units.nm(150)))
        self.requirements = directory / "requirements.txtpb"
        self.requirements.write_text(text_format.MessageToString(Use(load=2.5)))

    def built(
        self,
        package: circuit_pb2.Package,
        generator: str = _STAGE,
        spec: str = _SPEC,
        requirements: bool = True,
        spec_first: bool = False,
    ) -> Spec:
        return block_spec.built(
            _PDK,
            package,
            generator=generator,
            spec=spec,
            parameters_file=str(self.parameters),
            requirements_file=str(self.requirements) if requirements else None,
            spec_first=spec_first,
        )


def _package(length_nm: int) -> circuit_pb2.Package:
    """The circuit that the block's layout action draws at `length_nm`."""
    return _GENERATOR(units.nm(length_nm), _PDK).package


class ImportedTest(unittest.TestCase):
    def test_what_a_reference_names(self) -> None:
        self.assertIs(importing.imported(_STAGE), _GENERATOR)

    def test_a_reference_without_its_attribute(self) -> None:
        """Refused, saying what it should name, where the caller says that;
        else its module imported and the empty attribute looked up, as the
        checks' programs and the sweep did."""
        with self.assertRaisesRegex(
            ValueError, f"expected module:function, got '{__name__}'"
        ):
            importing.imported(__name__, "function")
        with self.assertRaises(AttributeError):
            importing.imported(__name__)


class BuiltTest(unittest.TestCase):
    def setUp(self) -> None:
        self.files = _Files()

    def test_the_blocks_spec_from_its_files(self) -> None:
        package = _package(150)
        spec = self.files.built(package)
        self.assertIsInstance(spec, _StageSpec)
        self.assertEqual(spec.dut.package, package)
        self.assertEqual(spec.parameters, units.nm(150))
        self.assertEqual(spec.requirements, Use(load=2.5))

    def test_without_requirements(self) -> None:
        """A block without a requirements file has them as `Spec` has them
        when given none."""
        spec = self.files.built(_package(150), requirements=False)
        self.assertEqual(spec.requirements, Use())

    def test_what_it_refuses(self) -> None:
        """A generator that doesn't build the circuit that was laid out, a
        generator that isn't one, and a spec that isn't one."""
        with self.assertRaisesRegex(
            ValueError,
            f"{_STAGE} doesn't build the circuit that was laid out, .+, "
            f"from {self.files.parameters}",
        ):
            self.files.built(_package(300))
        with self.assertRaisesRegex(TypeError, f"{_SPEC} is not a schematic generator"):
            self.files.built(_package(150), generator=_SPEC)
        with self.assertRaisesRegex(TypeError, f"{_STAGE} is not a Spec"):
            self.files.built(_package(150), spec=_STAGE)
        with self.assertRaisesRegex(TypeError, f"{_STAGE} is not a Spec"):
            block_spec.spec_class(_STAGE)

    def test_references_without_their_attribute(self) -> None:
        """The checks' programs and the sweep look the empty attribute up,
        AttributeError; the children test refuses a spec's reference, and a
        parent's merger a generator's, ValueError, as they did."""
        with self.assertRaises(AttributeError):
            self.files.built(_package(150), generator=__name__)
        with self.assertRaises(AttributeError):
            self.files.built(_package(150), spec=__name__)
        with self.assertRaises(AttributeError):
            block_spec.spec_class(__name__)
        with self.assertRaisesRegex(ValueError, "expected module:Class"):
            block_spec.spec_class(__name__, "Class")
        with self.assertRaisesRegex(ValueError, "expected module:function"):
            child.generator(__name__)
        with self.assertRaises(AttributeError):
            child.generator(__name__, None)

    def test_the_order_of_its_checks(self) -> None:
        """Of a generator's reference to no generator and a spec's to
        nothing: the electromigration, hot carrier and pool checks' programs
        check the generator's type first, the symmetry check's finds the
        spec's class first (`spec_first`)."""
        missing = f"{__name__}:_Missing"
        with self.assertRaisesRegex(TypeError, "is not a schematic generator"):
            self.files.built(_package(150), generator=_SPEC, spec=missing)
        with self.assertRaisesRegex(AttributeError, "_Missing"):
            self.files.built(
                _package(150), generator=_SPEC, spec=missing, spec_first=True
            )

    def test_from_arguments(self) -> None:
        """As a check's action names them; nothing for a block without a
        spec."""
        args = argparse.Namespace(
            generator=_STAGE,
            spec=_SPEC,
            parameters_file=str(self.files.parameters),
            requirements_file=str(self.files.requirements),
        )
        spec = block_spec.from_arguments(args, _PDK, _package(150))
        assert spec is not None
        self.assertEqual(spec.requirements, Use(load=2.5))
        args.spec = None
        self.assertIsNone(block_spec.from_arguments(args, _PDK, _package(150)))


if __name__ == "__main__":
    unittest.main()
