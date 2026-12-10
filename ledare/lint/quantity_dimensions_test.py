# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The check of the Quantity fields' dimensions that the
`quantity_dimensions` aspect runs on every proto: on quantity_test.proto's
descriptor set, as its proto_library writes it, whose two fields without a
dimension, or with one that the registry doesn't read, the aspect exempts,
and on a file of Quantity fields of every kind that the test makes, none
with a dimension but one, so that those two stay the repository's only
exempt fields."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory
from python.runfiles import runfiles

from ledare.lint import quantity_dimensions
from ledare.quantity import quantity_pb2

# quantity_test.proto's fields that the aspect exempts
# (quantity_dimensions.bzl).
_EXEMPT = (
    "ledare.quantity_test.Undeclared.load",
    "ledare.quantity_test.UnreadDimension.power",
)


def _path() -> Path:
    """quantity_test.proto's descriptor set, the test's argument."""
    files = runfiles.Create()
    assert files is not None
    located = files.Rlocation(sys.argv[1])
    assert located is not None
    return Path(located)


def _files() -> list[Any]:
    return quantity_dimensions.read(_path().read_bytes())


def _class(name: str) -> Any:
    """descriptor.proto's message `name`. (descriptor_pb2 has no stubs, so
    the class comes from its descriptor, and what it makes is Any.)"""
    return message_factory.GetMessageClass(
        descriptor_pb2.DESCRIPTOR.message_types_by_name[name]
    )


_FIELD = _class("FieldDescriptorProto")
_MESSAGE = _class("DescriptorProto")


def _quantity(name: str, number: int, repeated: bool = False) -> Any:
    """A Quantity field `name`, without a dimension."""
    return _FIELD(
        name=name,
        number=number,
        label=_FIELD.LABEL_REPEATED if repeated else _FIELD.LABEL_OPTIONAL,
        type=_FIELD.TYPE_MESSAGE,
        type_name=".ledare.Quantity",
    )


def _every_kind() -> Any:
    """A file of Quantity fields of every kind, none with a dimension but
    `stated`, a map's: in a message, repeated, in a map, in a nested
    message, and extensions in a message and in the file; and a number."""

    def entry(name: str) -> Any:
        found = _MESSAGE(
            name=name,
            field=[
                _FIELD(name="key", number=1, type=_FIELD.TYPE_STRING),
                _quantity("value", 2),
            ],
        )
        found.options.map_entry = True
        return found

    def map_field(name: str, number: int, entry: str) -> Any:
        return _FIELD(
            name=name,
            number=number,
            label=_FIELD.LABEL_REPEATED,
            type=_FIELD.TYPE_MESSAGE,
            type_name=f".fixture.Outer.{entry}",
        )

    stated = map_field("stated", 4, "StatedEntry")
    stated.options.Extensions[quantity_pb2.dimension] = "any"
    outer = _MESSAGE(
        name="Outer",
        field=[
            _quantity("load", 1),
            _quantity("levels", 2, repeated=True),
            map_field("loads", 3, "LoadsEntry"),
            stated,
            _FIELD(name="count", number=5, type=_FIELD.TYPE_INT32),
        ],
        nested_type=[
            entry("LoadsEntry"),
            entry("StatedEntry"),
            _MESSAGE(name="Inner", field=[_quantity("delay", 1)]),
        ],
        extension=[_quantity("nested_extension", 100)],
    )
    return _class("FileDescriptorProto")(
        name="fixture.proto",
        package="fixture",
        message_type=[outer],
        extension=[_quantity("file_extension", 101)],
    )


class ProblemsTest(unittest.TestCase):
    def test_quantity_tests_fields_are_found_and_exempt(self) -> None:
        found = quantity_dimensions.problems(_files(), ())
        self.assertEqual(len(found), 2, found)
        self.assertEqual(
            found[0], "ledare.quantity_test.Undeclared.load: states no dimension"
        )
        self.assertTrue(
            found[1].startswith(
                'ledare.quantity_test.UnreadDimension.power: unit "milliwatt": '
            ),
            found[1],
        )
        # Its other fields, of stated dimensions and of "any", in maps and
        # in nested messages, pass, of every kind: dB, a level and a
        # density too, as a field states its kind (LevelResult's too, which
        # only a measurement type's result refuses).
        self.assertEqual(quantity_dimensions.problems(_files(), _EXEMPT), [])

    def test_every_kind_of_field_is_found(self) -> None:
        # A map's dimension is its field's, as `stated` gives it.
        found = quantity_dimensions.problems([_every_kind()], ())
        self.assertEqual(
            sorted(problem.partition(":")[0] for problem in found),
            [
                "fixture.Outer.Inner.delay",
                "fixture.Outer.levels",
                "fixture.Outer.load",
                "fixture.Outer.loads",
                "fixture.Outer.nested_extension",
                "fixture.file_extension",
            ],
        )

    def test_an_exemption_of_a_field_that_needs_none_fails(self) -> None:
        for exempt in (
            "ledare.quantity_test.Requirements.load",
            "ledare.quantity_test.Missing.load",
        ):
            with self.subTest(exempt):
                self.assertEqual(
                    quantity_dimensions.problems(_files(), (*_EXEMPT, exempt)),
                    [
                        f"{exempt} is exempt, but is no Quantity field of these "
                        "files that states no dimension, or one that quantity.py "
                        "refuses: remove its exemption"
                    ],
                )


class MainTest(unittest.TestCase):
    def test_writes_its_output_or_fails(self) -> None:
        out = Path(tempfile.mkdtemp(), "checked")
        arguments = [f"--descriptor-set={_path()}", f"--out={out}"]
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            self.assertEqual(quantity_dimensions.main(arguments), 1)
        self.assertFalse(out.exists())
        self.assertIn("Undeclared.load: states no dimension", stderr.getvalue())
        exempt = [f"--exempt={name}" for name in _EXEMPT]
        self.assertEqual(quantity_dimensions.main([*arguments, *exempt]), 0)
        self.assertTrue(out.exists())


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
