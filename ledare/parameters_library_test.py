# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for what a parameters library runs. The modules that ledare.bzl
writes for real blocks and variants are tested in ledare/tests/variant_test
(parameters_library_test)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare import parameters, parameters_library, units
from ledare.parameters_pb2 import MosfetSize, NoRequirements
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator
from ledare.spec.spec import Spec
from ledare.units_pb2 import Length


def _build(p: MosfetSize, pdk: Pdk) -> Block:
    raise AssertionError("not built")


_GENERATOR = Generator("sized", MosfetSize, _build)


class _Spec(
    Spec[MosfetSize, NoRequirements],
    no_operating_point="a fixture of the parameters library, which simulates nothing",
    no_activity="a fixture of the parameters library, which simulates nothing",
):
    pass


class LibraryTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        for process, um in (("gf180mcuD", 3), ("sky130A", 2)):
            msg = MosfetSize(w=Length(um=um), l=Length(um=0.5))
            (self.directory / f"{process}.binpb").write_bytes(
                msg.SerializeToString(deterministic=True)
            )
        (self.directory / "requirements.binpb").write_bytes(
            NoRequirements().SerializeToString(deterministic=True)
        )
        # Absolute paths, which the runfiles give as they are.
        self.parameters = {
            process: str(self.directory / f"{process}.binpb")
            for process in ("gf180mcuD", "sky130A")
        }
        self.requirements = {
            process: str(self.directory / "requirements.binpb")
            for process in ("gf180mcuD", "sky130A")
        }

    def test_the_messages_of_the_generator_and_the_spec(self) -> None:
        library = parameters_library.Library(
            _GENERATOR, _Spec, "//a:b", self.parameters, self.requirements
        )
        self.assertEqual(library.processes, ("gf180mcuD", "sky130A"))
        p = library.parameters("gf180mcuD")
        self.assertIs(type(p), MosfetSize)
        self.assertEqual(units.length_nm(p.w), 3000)
        self.assertEqual(units.length_nm(library.parameters("sky130A").w), 2000)
        self.assertIs(type(library.requirements("sky130A")), NoRequirements)
        self.assertEqual(
            library.parameters_file("sky130A"), self.directory / "sky130A.binpb"
        )
        self.assertEqual(
            library.requirements_file("sky130A"),
            self.directory / "requirements.binpb",
        )

    def test_a_message_of_its_own_each_call(self) -> None:
        library = parameters_library.Parameters(_GENERATOR, "//a:b", self.parameters)
        first = library.parameters("gf180mcuD")
        first.w.um = 9
        again = library.parameters("gf180mcuD")
        self.assertIsNot(again, first)
        self.assertEqual(units.length_nm(again.w), 3000)

    def test_parameters_without_requirements(self) -> None:
        # A block without a spec, or parameters that aren't a block's own.
        library = parameters_library.Parameters(_GENERATOR, "//a:b", self.parameters)
        self.assertFalse(hasattr(library, "requirements"))

    def test_requirements_on_other_processes(self) -> None:
        with self.assertRaisesRegex(
            ValueError,
            "^//a:b has parameters on gf180mcuD, sky130A, but requirements on sky130A$",
        ):
            parameters_library.Library(
                _GENERATOR,
                _Spec,
                "//a:b",
                self.parameters,
                {"sky130A": self.requirements["sky130A"]},
            )


class FilesTest(unittest.TestCase):
    def test_required_fields_are_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "sky130A.binpb"
            path.write_bytes(MosfetSize(w=Length(um=2)).SerializePartialToString())
            files = parameters_library.Files(
                "//a:b", "parameters", {"sky130A": str(path)}
            )
            with self.assertRaisesRegex(
                parameters.ParameterError, "//a:b's parameters on sky130A"
            ):
                files.read("sky130A", MosfetSize)

    def test_another_process(self) -> None:
        files = parameters_library.Files(
            "//a:b",
            "requirements",
            {"gf180mcuD": "_main/a/g.binpb", "sky130A": "_main/a/s.binpb"},
        )
        with self.assertRaises(parameters_library.ProcessError) as raised:
            files.path("sky130B")
        self.assertEqual(
            str(raised.exception),
            "//a:b has no requirements on sky130B, only on gf180mcuD, sky130A",
        )

    def test_a_file_not_in_the_runfiles(self) -> None:
        files = parameters_library.Files(
            "//a:b", "parameters", {"sky130A": "_main/no/such.binpb"}
        )
        with self.assertRaisesRegex(FileNotFoundError, "_main/no/such.binpb"):
            files.path("sky130A")


if __name__ == "__main__":
    unittest.main()
