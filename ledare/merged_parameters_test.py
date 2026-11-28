"""A block's parameters on a process, as its targets use them: its
parameter file with ledare_block's `parameters` merged over it, as BUILD
passes them, `json.encode` of a dict, and a parent's children's filled in
from their built parameters."""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from typing import Any

from google.protobuf import (
    descriptor_pb2,
    descriptor_pool,
    message_factory,
    text_format,
)
from google.protobuf.message import Message

from ledare import merged_parameters, parameters, parameters_test_pb2, units
from ledare.parameters_test_pb2 import (
    ExposedOneof,
    MixedOneof,
    Parameters,
    Pin,
    Size,
    UnexposedOneof,
)
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block, Generator


def _unbuilt(_parameters: Message, _pdk: Pdk) -> Block:
    raise AssertionError("the tool doesn't build the schematic")


# The generator that the tool takes the parameters message from.
_GENERATOR = Generator("test", Parameters, _unbuilt)

# A child's generator, whose parameters a field of the parent's are, and
# one of another type.
_SIZE = Generator("size", Size, _unbuilt)
_PIN = Generator("pin", Pin, _unbuilt)

# A block whose parameters are an area, a quantity, or a width.
_AREA = Generator("area", ExposedOneof, _unbuilt)

_FILE = "input { w { um: 2 } fingers: 2 }  # the input pair\n"


class _ToolTest(unittest.TestCase):
    """Runs the tool on a parameter file in a directory of its own."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.file = self.directory / "sky130A.txtpb"
        self.file.write_text(_FILE)
        self.out = self.directory / "out.txtpb"

    def run_main(
        self, values: object, file: bool = True, children: tuple[str, ...] = ()
    ) -> tuple[int, str]:
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = merged_parameters.main(
                [
                    f"--generator={__name__}:_GENERATOR",
                    f"--values={json.dumps(values)}",
                    "--source=//a:b on sky130A",
                    f"--out={self.out}",
                ]
                + ([f"--file={self.file}"] if file else [])
                + [f"--child={child}" for child in children]
            )
        return code, stderr.getvalue()

    def child(self, field: str, text: str, generator: str = "_SIZE") -> str:
        """A `--child` argument: `field`, filled in from a child whose
        parameter file has `text`."""
        path = self.directory / f"{field}.txtpb"
        path.write_text(text)
        return f"{field}|//c:{field}|{__name__}:{generator}|{path}"


class MainTest(_ToolTest):
    def test_the_values_merge_over_the_file(self) -> None:
        values = {"input": {"w": {"um": 3.6}}, "input_pair": "QUAD"}
        self.assertEqual(self.run_main(values), (0, ""))
        text = self.out.read_text()
        # Where it came from.
        self.assertTrue(
            text.startswith(
                "# proto-file: ledare/parameters_test.proto\n"
                "# proto-message: ledare.parameters_test.Parameters\n"
                "#\n"
                f"# The parameters of //a:b on sky130A: {self.file},\n"
                "# with these values merged over it:\n"
                '#   {"input": {"w": {"um": 3.6}}, "input_pair": "QUAD"}\n\n'
            )
        )
        merged = parameters.parse(text, Parameters)
        self.assertEqual(units.length_nm(merged.input.w), 3600)
        self.assertEqual(merged.input.fingers, 2)
        self.assertEqual(merged.input_pair, Parameters.QUAD)
        # The message's text is the one that the values give.
        expected = parameters.parse(_FILE, Parameters, "f", values)
        self.assertTrue(text.endswith("\n\n" + str(expected)))

    def test_without_values_the_file_is_written_again(self) -> None:
        """A block that states no values on the process: its file alone,
        whose edit that changes no value, as a comment's, writes the same
        text, so that it reruns nothing that reads it."""
        self.assertEqual(self.run_main({}), (0, ""))
        text = self.out.read_text()
        self.assertEqual(
            text,
            "# proto-file: ledare/parameters_test.proto\n"
            "# proto-message: ledare.parameters_test.Parameters\n"
            "#\n"
            f"# The parameters of //a:b on sky130A: {self.file}\n\n"
            + text_format.MessageToString(parameters.parse(_FILE, Parameters)),
        )
        self.file.write_text("# A comment.\n" + _FILE)
        self.assertEqual(self.run_main({}), (0, ""))
        self.assertEqual(self.out.read_text(), text)

    def test_without_a_file_the_values_are_the_parameters(self) -> None:
        self.assertEqual(
            self.run_main({"input": {"w": {"um": 1}}}, file=False), (0, "")
        )
        text = self.out.read_text()
        self.assertIn(
            "# The parameters of //a:b on sky130A, which has no parameter file:\n"
            "# these values:\n",
            text,
        )
        self.assertEqual(
            units.length_nm(parameters.parse(text, Parameters).input.w), 1000
        )

    def test_a_misspelled_field_fails_naming_the_target_the_process_and_the_path(
        self,
    ) -> None:
        code, error = self.run_main({"input": {"w": {"umm": 3.6}}})
        self.assertEqual(code, 1)
        self.assertTrue(
            error.startswith(
                "//a:b on sky130A, parameters: input.w.umm: ledare.Length has no field"
            ),
            error,
        )
        self.assertFalse(self.out.exists())

    def test_an_ill_typed_value_fails(self) -> None:
        code, error = self.run_main({"input": {"fingers": "2"}})
        self.assertEqual(code, 1)
        self.assertIn("//a:b on sky130A, parameters: input.fingers: an integer", error)
        self.assertFalse(self.out.exists())

    def test_the_result_must_have_its_required_fields(self) -> None:
        code, error = self.run_main({"tail": {"fingers": 2}}, file=False)
        self.assertEqual(code, 1)
        self.assertIn("//a:b on sky130A: required fields are not set: input", error)

    def test_a_value_outside_its_range_fails(self) -> None:
        code, error = self.run_main({"weights": [2, -1]})
        self.assertEqual(code, 1)
        self.assertIn("weights[1] is -1, but must be at least 0", error)
        self.assertFalse(self.out.exists())


class ChildrenTest(_ToolTest):
    def test_the_children_fill_in_their_fields(self) -> None:
        self.file.write_text("input_pair: QUAD\n")
        children = (
            self.child("input", "w { um: 3 } fingers: 4"),
            self.child("tail", "w { um: 1 }"),
        )
        self.assertEqual(self.run_main({"ratio": 2}, children=children), (0, ""))
        text = self.out.read_text()
        self.assertIn(
            f"# The parameters of //a:b on sky130A: {self.file},\n"
            "# with these values merged over it:\n"
            '#   {"ratio": 2}\n'
            "# and its children's filled in from their targets:\n"
            "#   input: //c:input\n"
            "#   tail: //c:tail\n\n",
            text,
        )
        merged = parameters.parse(text, Parameters)
        self.assertEqual(units.length_nm(merged.input.w), 3000)
        self.assertEqual(merged.input.fingers, 4)
        self.assertEqual(units.length_nm(merged.tail.w), 1000)
        self.assertEqual(merged.input_pair, Parameters.QUAD)
        self.assertEqual(merged.ratio, 2)

    def test_a_parent_whose_children_are_all_its_parameters(self) -> None:
        # The required input is the child's, and checked once it is in.
        children = (self.child("input", "w { um: 3 }"),)
        self.assertEqual(self.run_main({}, file=False, children=children), (0, ""))
        text = self.out.read_text()
        self.assertIn(
            "# The parameters of //a:b on sky130A, which has no parameter file,\n"
            "# with its children's filled in from their targets:\n"
            "#   input: //c:input\n\n",
            text,
        )
        self.assertTrue(text.endswith("\n\ninput {\n  w {\n    um: 3.0\n  }\n}\n"))

    def test_a_parent_that_sets_a_childs_field_fails(self) -> None:
        # In its file, and in its values.
        for values, field in (({}, "input"), ({"tail": {"fingers": 2}}, "tail")):
            with self.subTest(field=field):
                code, error = self.run_main(
                    values, children=(self.child(field, "w { um: 3 }"),)
                )
                self.assertEqual(code, 1)
                self.assertEqual(
                    error,
                    f"//a:b on sky130A, children: {field}: the field is //c:{field}'s "
                    "parameters, which the build fills in from its target, so the "
                    "parent's parameter file and `parameters` can't set it\n",
                )
                self.assertFalse(self.out.exists())

    def test_a_child_fills_in_one_message(self) -> None:
        for field, why in (
            ("pins", "not a repeated field or a map"),
            ("gains", "not a repeated field or a map"),
            ("ratio", "not a scalar"),
            ("tails", "ledare.parameters_test.Parameters has no field 'tails'"),
        ):
            with self.subTest(field=field):
                code, error = self.run_main(
                    {}, children=(self.child(field, "w { um: 3 }"),)
                )
                self.assertEqual(code, 1)
                self.assertTrue(
                    error.startswith(f"//a:b on sky130A, children: {field}: "), error
                )
                self.assertIn(why, error)

    def test_a_child_of_another_type_fails(self) -> None:
        code, error = self.run_main(
            {}, file=False, children=(self.child("input", 'port: "a"', "_PIN"),)
        )
        self.assertEqual(code, 1)
        self.assertEqual(
            error,
            "//a:b on sky130A, children: input: a ledare.parameters_test.Size, but "
            f"//c:input's generator, {__name__}:_PIN, takes "
            "ledare.parameters_test.Pin\n",
        )

    def test_a_childs_parameters_must_be_complete(self) -> None:
        code, error = self.run_main(
            {}, file=False, children=(self.child("input", "fingers: 2"),)
        )
        self.assertEqual(code, 1)
        self.assertIn("input.txtpb: required fields are not set: w", error)

    def test_conflicting_descriptors_across_pools_raise_parameter_error(self) -> None:
        # Two pools defining the same proto filename differently must both be
        # passed to Rust rather than deduplicated by filename string.
        file_cls: Any = message_factory.GetMessageClass(
            descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorProto"]
        )
        field_cls: Any = message_factory.GetMessageClass(
            descriptor_pb2.DESCRIPTOR.message_types_by_name["FieldDescriptorProto"]
        )

        def build_pool(field_type: int) -> type[Message]:
            pool: Any = getattr(descriptor_pool, "DescriptorPool")()
            fp: Any = file_cls()
            fp.name = "shared_conflict.proto"
            fp.package = "conflict.test"
            fp.syntax = "proto3"
            msg = fp.message_type.add()
            msg.name = "Box"
            fld = msg.field.add()
            fld.name, fld.number = "value", 1
            fld.label = field_cls.LABEL_OPTIONAL
            fld.type = field_type
            fd = pool.Add(fp)
            return message_factory.GetMessageClass(fd.message_types_by_name["Box"])

        box_int = build_pool(field_cls.TYPE_INT32)
        box_str = build_pool(field_cls.TYPE_STRING)
        child = merged_parameters.Child(
            field="value",
            target="//c:child",
            reference="m:c",
            generator=Generator("child", box_str, _unbuilt),
            path="child.txtpb",
            parameters=box_str(),
        )
        with self.assertRaisesRegex(
            parameters.ParameterError, "shared_conflict.proto.*differently"
        ):
            merged_parameters.merged(
                box_int, "", None, {}, "//p:parent", children=(child,)
            )


# The block's built parameters on the process, which a variant's merge
# over.
_BASE = (
    "input { w { um: 2 } fingers: 2 }\n"
    "tail { w { um: 1 } }\n"
    'pins { port: "a" } pins { port: "b" }\n'
)


class VariantTest(_ToolTest):
    """A variant's parameters: its block's, then its file, then its
    values, setting only what it may."""

    def setUp(self) -> None:
        super().setUp()
        self.base = self.directory / "base.txtpb"
        self.base.write_text(_BASE)

    def run_variant(
        self,
        values: object,
        text: str | None = None,
        exposed_only: bool = False,
        children: tuple[str, ...] = (),
    ) -> tuple[int, str]:
        """Runs the tool for a variant of //a:block, with a file of `text`
        if it isn't None, and the block's `children`, `--child`
        arguments; `exposed_only` outside the package of //a:owner, the
        block whose parameters message it is, of which //a:block is a
        variant too."""
        if text is not None:
            self.file.write_text(text)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = merged_parameters.main(
                [
                    f"--generator={__name__}:_GENERATOR",
                    f"--values={json.dumps(values)}",
                    "--source=//b:v on sky130A",
                    f"--out={self.out}",
                    "--variant-of=//a:block",
                    f"--base={self.base}",
                ]
                + ([f"--file={self.file}"] if text is not None else [])
                + (["--exposed-by=//a:owner"] if exposed_only else [])
                + [f"--child={child}" for child in children]
            )
        return code, stderr.getvalue()

    def test_the_blocks_then_the_file_then_the_values(self) -> None:
        code = self.run_variant(
            {"tail": {"w": {"um": 3}}},
            'tail { w { um: 2 } fingers: 4 } pins { port: "c" }',
        )
        self.assertEqual(code, (0, ""))
        merged = parameters.parse(self.out.read_text(), Parameters)
        # The values' width over the file's, the file's fingers over the
        # block's one, the file's pins in place of the block's, as a
        # sweep's variant replaces them, and the block's input.
        self.assertEqual(units.length_nm(merged.tail.w), 3000)
        self.assertEqual(merged.tail.fingers, 4)
        self.assertEqual([pin.port for pin in merged.pins], ["c"])
        self.assertEqual(units.length_nm(merged.input.w), 2000)
        self.assertEqual(merged.input.fingers, 2)

    def test_the_values_alone_and_their_lists(self) -> None:
        # A dict's `[]` empties a repeated field, as over a block's file.
        self.assertEqual(self.run_variant({"pins": [], "ratio": 2}), (0, ""))
        merged = parameters.parse(self.out.read_text(), Parameters)
        self.assertEqual(list(merged.pins), [])
        self.assertEqual(merged.ratio, 2)
        self.assertEqual(units.length_nm(merged.tail.w), 1000)

    def test_where_it_came_from(self) -> None:
        for values, text, origin in (
            (
                {"ratio": 2},
                None,
                ", a variant of //a:block:\n"
                "# its block's parameters there, with these values merged over "
                'them:\n#   {"ratio": 2}\n',
            ),
            (
                {},
                "ratio: 2",
                ", a variant of //a:block:\n"
                f"# its block's parameters there, with {self.file} merged over "
                "them\n",
            ),
            (
                {"ratio": 3},
                "ratio: 2",
                ", a variant of //a:block:\n"
                f"# its block's parameters there, with {self.file} merged over "
                'them,\n# and these values over that:\n#   {"ratio": 3}\n',
            ),
            ({}, None, ", a variant of //a:block:\n# its block's parameters there\n"),
        ):
            with self.subTest(values=values, text=text):
                self.assertEqual(self.run_variant(values, text), (0, ""))
                self.assertIn(
                    f"#\n# The parameters of //b:v on sky130A{origin}\n",
                    self.out.read_text(),
                )

    def test_outside_its_blocks_package_it_sets_only_what_the_block_exposes(
        self,
    ) -> None:
        # The fields with (ledare.variant), whole.
        self.assertEqual(merged_parameters.exposed(Parameters), ["tail", "input_pair"])
        code = self.run_variant(
            {"input_pair": "QUAD"}, "tail { w { um: 2 } fingers: 4 }", True
        )
        self.assertEqual(code, (0, ""))
        merged = parameters.parse(self.out.read_text(), Parameters)
        self.assertEqual(merged.input_pair, Parameters.QUAD)
        self.assertEqual(merged.tail.fingers, 4)

    def test_outside_its_blocks_package_another_field_fails(self) -> None:
        # In its values, and in its file, which names its path.
        for values, text, where in (
            ({"input": {"fingers": 3}}, None, "//b:v on sky130A, parameters"),
            ({}, "input { fingers: 3 }", f"//b:v on sky130A ({self.file})"),
        ):
            with self.subTest(where=where):
                code, error = self.run_variant(values, text, exposed_only=True)
                self.assertEqual(code, 1)
                self.assertEqual(
                    error,
                    # The block whose message it is, which the variant's
                    # block is a variant of too.
                    f"{where}: input: //a:owner doesn't expose it to variants in "
                    "other packages, which may set only the fields of "
                    "ledare.parameters_test.Parameters with "
                    "[(ledare.variant) = true] (tail, input_pair); a variant in "
                    "its package may set any\n",
                )
                self.assertFalse(self.out.exists())

    def test_a_oneofs_members_are_exposed_alike(self) -> None:
        # Else setting the exposed member would clear the other.
        self.assertEqual(merged_parameters.exposed(ExposedOneof), ["w", "area"])
        self.assertEqual(merged_parameters.exposed(UnexposedOneof), [])
        with self.assertRaisesRegex(
            parameters.ParameterError,
            r"^ledare\.parameters_test\.MixedOneof: the members of its oneof size "
            r"are exposed unalike \(w, not area\)",
        ):
            merged_parameters.exposed(MixedOneof)

    def test_an_extension_is_exposed_by_its_own_option(self) -> None:
        # `widened`, exposed, may be set; `tail`, unexposed, may not, though
        # it shares its short name with the field `tail`, which is exposed.
        self.assertEqual(
            self.run_variant({}, "[ledare.parameters_test.widened]: 3", True),
            (0, ""),
        )
        merged = parameters.parse(self.out.read_text(), Parameters)
        self.assertEqual(merged.Extensions[parameters_test_pb2.widened], 3)
        self.out.unlink()
        code, error = self.run_variant({}, "[ledare.parameters_test.tail]: 3", True)
        self.assertEqual(code, 1)
        self.assertTrue(
            error.startswith(
                f"//b:v on sky130A ({self.file}): [ledare.parameters_test.tail]: "
                "//a:owner doesn't expose it"
            ),
            error,
        )
        self.assertFalse(self.out.exists())
        # In the block's package, a variant sets either.
        self.assertEqual(
            self.run_variant({}, "[ledare.parameters_test.tail]: 3"), (0, "")
        )

    def test_in_its_blocks_package_it_sets_any_field(self) -> None:
        self.assertEqual(self.run_variant({"input": {"fingers": 3}}), (0, ""))
        merged = parameters.parse(self.out.read_text(), Parameters)
        self.assertEqual(merged.input.fingers, 3)

    def test_no_variant_sets_a_field_of_its_blocks_children(self) -> None:
        for exposed_only in (False, True):
            with self.subTest(exposed_only=exposed_only):
                code, error = self.run_variant(
                    {"tail": {"fingers": 2}},
                    exposed_only=exposed_only,
                    children=(self.child("tail", "w { um: 1 }"),),
                )
                self.assertEqual(code, 1)
                self.assertEqual(
                    error,
                    "//b:v on sky130A, parameters: tail: the field is //c:tail's "
                    "parameters, which the build fills in from //a:block's "
                    "children, so a variant can't set it\n",
                )

    def test_a_misspelled_field_fails_naming_its_path(self) -> None:
        code, error = self.run_variant({"tail": {"ww": {"um": 3}}}, exposed_only=True)
        self.assertEqual(code, 1)
        self.assertIn("//b:v on sky130A, parameters: tail.ww: ", error)

    def test_its_blocks_children_are_filled_in_again(self) -> None:
        # The block's parameters have the child's, as its build filled them
        # in, and the variant's have them anew, after its values.
        code = self.run_variant(
            {"ratio": 2}, children=(self.child("tail", "w { um: 1 } fingers: 3"),)
        )
        self.assertEqual(code, (0, ""))
        text = self.out.read_text()
        self.assertIn(
            "# its block's parameters there, with these values merged over them:\n"
            '#   {"ratio": 2}\n'
            "# and its block's children's filled in from their targets:\n"
            "#   tail: //c:tail\n\n",
            text,
        )
        merged = parameters.parse(text, Parameters)
        self.assertEqual(merged.tail.fingers, 3)
        self.assertEqual(merged.ratio, 2)
        self.assertEqual(merged.input.fingers, 2)


class QuantityTest(unittest.TestCase):
    """A quantity in a block's parameters, held whole and to its field's
    dimension in its file, in its dict and in a variant's."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.file = self.directory / "sky130A.txtpb"
        self.out = self.directory / "out.txtpb"

    def run_main(self, text: str, values: object, *variant: str) -> tuple[int, str]:
        self.file.write_text(text)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            code = merged_parameters.main(
                [
                    f"--generator={__name__}:_AREA",
                    f"--file={self.file}",
                    f"--values={json.dumps(values)}",
                    "--source=//a:b on sky130A",
                    f"--out={self.out}",
                    *variant,
                ]
            )
        return code, stderr.getvalue()

    def test_a_dict_sets_it_whole(self) -> None:
        code = self.run_main(
            'area { value: 2 unit: "m^2" }', {"area": {"value": 3, "unit": "um^2"}}
        )
        self.assertEqual(code, (0, ""))
        merged = parameters.parse(self.out.read_text(), ExposedOneof)
        self.assertEqual(merged.area, Quantity(value=3, unit="um^2"))

    def test_the_build_refuses_one_half_set_or_of_another_dimension(self) -> None:
        for text, values, error in (
            (
                'area { value: 2 unit: "m^2" }',
                {"area": {"value": 3}},
                "//a:b on sky130A, parameters: area is overridden without its unit",
            ),
            (
                "area { value: 2 }",
                {},
                "//a:b on sky130A ({file}): area is a quantity without its unit",
            ),
            (
                'area { value: 2 unit: "m" }',
                {},
                "//a:b on sky130A ({file}): area: ",
            ),
            (
                "",
                {"area": {"value": 3, "unit": "A"}},
                "//a:b on sky130A, parameters: area: ",
            ),
        ):
            with self.subTest(text=text, values=values):
                code, stderr = self.run_main(text, values)
                self.assertEqual(code, 1)
                self.assertTrue(stderr.startswith(error.format(file=self.file)), stderr)
                self.assertFalse(self.out.exists())

    def test_a_variants_file_and_dict_set_it_whole(self) -> None:
        base = self.directory / "base.txtpb"
        base.write_text('area { value: 2 unit: "m^2" }')
        variant = ("--variant-of=//a:block", f"--base={base}", "--exposed-by=//a:o")
        self.assertEqual(
            self.run_main('area { value: 3 unit: "um^2" }', {}, *variant), (0, "")
        )
        merged = parameters.parse(self.out.read_text(), ExposedOneof)
        self.assertEqual(merged.area, Quantity(value=3, unit="um^2"))
        self.out.unlink()
        for text, values, error in (
            (
                "area { value: 3 }",
                {},
                "//a:b on sky130A ({file}): area is overridden without its unit",
            ),
            (
                "",
                {"area": {"unit": "um^2"}},
                "//a:b on sky130A, parameters: area is overridden without its value",
            ),
        ):
            with self.subTest(text=text, values=values):
                code, stderr = self.run_main(text, values, *variant)
                self.assertEqual(code, 1)
                self.assertTrue(stderr.startswith(error.format(file=self.file)), stderr)
                self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
