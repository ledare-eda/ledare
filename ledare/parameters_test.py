# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for reading parameter files, and for merging over them the values
that BUILD states inline or that a sweep's variant sets."""

from __future__ import annotations

import re
import unittest
from collections.abc import Mapping
from typing import Any

from google.protobuf import descriptor_pb2, descriptor_pool, message_factory, type_pb2
from google.protobuf.message import Message

from ledare import parameters, parameters_test_pb2, units
from ledare.parameters_pb2 import MosfetSize
from ledare.parameters_test_pb2 import (
    Either,
    ExposedOneof,
    Floating,
    Parameters,
    Quantities,
    Ranged,
    Unbounded,
    Unset,
)
from ledare.quantity import quantity, quantity_test_pb2
from ledare.quantity.quantity import Quantity
from ledare.sweep.sweep_pb2 import SweepReport


class ParseTest(unittest.TestCase):
    def test_defaults(self) -> None:
        size = parameters.parse("w { um: 2 } l { um: 0.15 }", MosfetSize)
        self.assertEqual(units.length_nm(size.w), 2000)
        self.assertEqual((size.fingers, size.multiplier), (1, 1))
        self.assertFalse(size.HasField("fingers"))

    def test_explicit_zero_is_kept(self) -> None:
        size = parameters.parse("w { um: 2 } l { um: 0.15 } fingers: 0", MosfetSize)
        self.assertEqual(size.fingers, 0)

    def test_missing_required_field(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "x.txtpb: .* l$"):
            parameters.parse("w { um: 2 }", MosfetSize, "x.txtpb")

    def test_unknown_field(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "width"):
            parameters.parse("width { um: 2 }", MosfetSize)


# A file's values, which the tests merge dicts over.
_FILE = """
input { w { um: 2 } fingers: 2 }
tail { w { um: 1 } }
input_pair: PLAIN
pins { port: "a" } pins { port: "b" }
weights: 1 weights: 2
gains { key: "a" value: 1 } gains { key: "b" value: 2 }
"""

_BASE = parameters.parse(_FILE, Parameters)


class WithValuesTest(unittest.TestCase):
    """The dicts of ledare_block's `parameters` and `requirements`."""

    def merged(self, values: Mapping[str, object]) -> Parameters:
        return parameters.with_values(_BASE, values, "//a:b on sky130A, parameters")

    def test_nested_dicts_set_messages(self) -> None:
        merged = self.merged({"tail": {"w": {"um": 6}, "fingers": 4}})
        # {"um": 6} is a Length.
        self.assertEqual(units.length_nm(merged.tail.w), 6000)
        self.assertEqual(merged.tail.fingers, 4)

    def test_a_dict_merges_over_the_files_values_field_by_field(self) -> None:
        merged = self.merged({"input": {"w": {"nm": 300}}})
        # Within w, nm replaces um, as they are a oneof.
        self.assertEqual(units.length_nm(merged.input.w), 300)
        self.assertFalse(merged.input.w.HasField("um"))
        # What the dict leaves alone is the file's.
        self.assertEqual(merged.input.fingers, 2)
        self.assertEqual(merged.tail, _BASE.tail)
        self.assertEqual(merged.input_pair, Parameters.PLAIN)
        self.assertEqual([pin.port for pin in merged.pins], ["a", "b"])

    def test_scalars_replace_the_files(self) -> None:
        merged = self.merged({"ratio": 2, "dummies": True, "name": "x"})
        # An integer is a number for a double.
        self.assertEqual(merged.ratio, 2.0)
        self.assertTrue(merged.dummies)
        self.assertEqual(merged.name, "x")
        # A value of 0 is set, not left to the default.
        zero = self.merged({"tail": {"fingers": 0}})
        self.assertTrue(zero.tail.HasField("fingers"))
        self.assertEqual(zero.tail.fingers, 0)

    def test_enum_names_resolve(self) -> None:
        self.assertEqual(
            self.merged({"input_pair": "QUAD"}).input_pair, Parameters.QUAD
        )

    def test_lists_replace_repeated_fields(self) -> None:
        merged = self.merged(
            {"pins": [{"port": "c", "at": {"nm": -560}}], "weights": [3]}
        )
        self.assertEqual([pin.port for pin in merged.pins], ["c"])
        self.assertEqual(units.length_nm(merged.pins[0].at), -560)
        self.assertEqual(list(merged.weights), [3])
        # [] empties one.
        self.assertEqual(list(self.merged({"pins": []}).pins), [])

    def test_a_dict_replaces_a_map(self) -> None:
        self.assertEqual(dict(self.merged({"gains": {"c": 3}}).gains), {"c": 3.0})
        # A map's {} empties it, where a message's merges nothing.
        self.assertEqual(dict(self.merged({"gains": {}}).gains), {})
        self.assertEqual(self.merged({"tail": {}}).tail, _BASE.tail)

    def test_merges_as_a_snippet_does(self) -> None:
        # So a variant that `overrides` stated has the same parameters.
        for values, snippet in (
            ({"input": {"w": {"um": 0.9}}}, "input { w { um: 0.9 } }"),
            ({"input": {"w": {"nm": 300}}}, "input { w { nm: 300 } }"),
            ({"tail": {"fingers": 1}}, "tail { fingers: 1 }"),
            ({"input_pair": "QUAD", "ratio": 1}, "input_pair: QUAD ratio: 1"),
            ({"pins": [{"port": "c"}]}, 'pins { port: "c" }'),
            ({"weights": [3, 4]}, "weights: [3, 4]"),
            ({"gains": {"c": 3}}, 'gains { key: "c" value: 3 }'),
        ):
            with self.subTest(snippet):
                self.assertEqual(
                    self.merged(values), parameters.overridden(_BASE, snippet)
                )

    def test_the_files_values_are_left_alone(self) -> None:
        self.merged({"input": {"fingers": 4}})
        self.assertEqual(_BASE.input.fingers, 2)

    def test_a_misspelled_field_names_the_source_and_its_path(self) -> None:
        for values, path, message in (
            ({"inptu": {}}, "inptu", "ledare.parameters_test.Parameters"),
            ({"input": {"w": {"umm": 6}}}, "input.w.umm", "ledare.Length"),
            (
                {"pins": [{"port": "c"}, {"prt": "d"}]},
                "pins[1].prt",
                "ledare.parameters_test.Pin",
            ),
            # The field's JSON name, which json_format would take.
            ({"inputPair": "QUAD"}, "inputPair", "ledare.parameters_test.Parameters"),
        ):
            with self.subTest(path):
                with self.assertRaisesRegex(
                    parameters.ParameterError,
                    f"^//a:b on sky130A, parameters: {re.escape(path)}: "
                    f"{re.escape(message)} has no field ",
                ):
                    self.merged(values)

    def test_an_ill_typed_value_names_the_source_and_its_path(self) -> None:
        for values, path, expected in (
            ({"input": {"fingers": 2.5}}, "input.fingers", "an integer, not 2.5"),
            # json_format would take these four.
            ({"input": {"fingers": "2"}}, "input.fingers", "an integer, not '2'"),
            ({"input": {"w": {"um": "0.9"}}}, "input.w.um", "a number, not '0.9'"),
            ({"ratio": True}, "ratio", "a number, not True"),
            (
                {"input_pair": 2},
                "input_pair",
                "one of INPUT_PAIR_UNSPECIFIED, PLAIN, QUAD, not 2",
            ),
            ({"input_pair": "QUADS"}, "input_pair", "one of .*, not 'QUADS'"),
            ({"dummies": 1}, "dummies", "True or False, not 1"),
            ({"name": 3}, "name", "a string, not 3"),
            (
                {"input": {"w": 3.6}},
                "input.w",
                "a dict of ledare.Length's fields, not 3.6",
            ),
            ({"pins": {"port": "c"}}, "pins", "a list, not "),
            ({"weights": [1, "2"]}, "weights[1]", "an integer, not '2'"),
            ({"gains": [1]}, "gains", r"a dict, not \[1\]"),
            ({"gains": {"a": "x"}}, "gains['a']", "a number, not 'x'"),
            # None doesn't unset a field.
            ({"tail": None}, "tail", "a dict of .*, not None"),
            ({"ratio": None}, "ratio", "a number, not None"),
        ):
            with self.subTest(path=path, values=values):
                with self.assertRaisesRegex(
                    parameters.ParameterError,
                    f"^//a:b on sky130A, parameters: {re.escape(path)}: {expected}",
                ):
                    self.merged(values)

    def test_two_members_of_a_oneof_name_the_source(self) -> None:
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^//a:b on sky130A, parameters: .*oneof.*input.w",
        ):
            self.merged({"input": {"w": {"um": 1, "nm": 300}}})

    def test_bytes_and_well_known_types_are_left_to_the_file(self) -> None:
        # json_format reads them from strings in forms of their own.
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^//a:b on sky130A, parameters: blob: bytes, which a dict doesn't set",
        ):
            self.merged({"blob": "eA=="})
        # An Option's value is a google.protobuf.Any. (The module has no
        # stubs, so the class comes from its descriptor.)
        option = message_factory.GetMessageClass(
            type_pb2.DESCRIPTOR.message_types_by_name["Option"]
        )
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^s: value: a google.protobuf.Any, which a dict doesn't set",
        ):
            parameters.with_values(option(), {"value": {}}, "s")

    def test_a_number_out_of_its_fields_range_names_the_source(self) -> None:
        with self.assertRaisesRegex(
            parameters.ParameterError, "^//a:b on sky130A, parameters: .*fingers"
        ):
            self.merged({"input": {"fingers": 2**40}})

    def test_parse_checks_required_fields_after_merging(self) -> None:
        # The values can complete a file, and the result is what is checked.
        merged = parameters.parse(
            "tail { w { um: 1 } }", Parameters, "f", {"input": {"w": {"um": 2}}}
        )
        self.assertEqual(units.length_nm(merged.input.w), 2000)
        with self.assertRaisesRegex(
            parameters.ParameterError, "^f: required fields are not set: input$"
        ):
            parameters.parse("", Parameters, "f", {"tail": {"w": {"um": 1}}})
        with self.assertRaisesRegex(
            parameters.ParameterError, "^f: required fields are not set: input.w$"
        ):
            parameters.parse("", Parameters, "f", {"input": {"fingers": 2}})
        with self.assertRaisesRegex(parameters.ParameterError, "^v: inptu: "):
            parameters.parse(_FILE, Parameters, "f", {"inptu": {}}, "v")

    def test_cyclic_and_deeply_nested_values_raise_parameter_error(self) -> None:
        cyclic_dict: dict[str, object] = {}
        cyclic_dict["ratio"] = cyclic_dict
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^//a:b on sky130A, parameters: .*circular",
        ):
            self.merged(cyclic_dict)

        cyclic_list: list[object] = []
        cyclic_list.append(cyclic_list)
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^//a:b on sky130A, parameters: .*circular",
        ):
            self.merged({"weights": cyclic_list})

        # Non-cyclic shared dicts (DAG) must still succeed.
        shared = {"um": 3}
        merged = self.merged({"input": {"w": shared}, "tail": {"w": shared}})
        self.assertEqual(units.length_nm(merged.input.w), 3000)
        self.assertEqual(units.length_nm(merged.tail.w), 3000)

        # Excessive nesting raises ParameterError cleanly rather than crashing.
        deep: dict[str, object] = {}
        cur = deep
        for _ in range(140):
            nxt: dict[str, object] = {}
            cur["a"] = nxt
            cur = nxt
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^//a:b on sky130A, parameters: .*nested deeper",
        ):
            self.merged(deep)

    def test_float32_bounds_checked_before_narrowing(self) -> None:
        # 3.402823466385289e38 exceeds f32::MAX (3.4028234663852886e38) even
        # though rounding to f32 would produce finite f32::MAX.
        for bad in (3.402823466385289e38, -3.402823466385289e38):
            with self.subTest(bad=bad):
                with self.assertRaisesRegex(
                    parameters.ParameterError, "^s: f: Float value too "
                ):
                    parameters.with_values(Floating(), {"f": bad}, "s")
        ok = parameters.with_values(Floating(), {"f": 3.4028234663852886e38}, "s")
        self.assertGreater(ok.f, 0)

    def test_map_key_rules_and_find_initialization_errors_parity(self) -> None:
        pool: Any = getattr(descriptor_pool, "DescriptorPool")()
        file_cls: Any = message_factory.GetMessageClass(
            descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorProto"]
        )
        field_cls: Any = message_factory.GetMessageClass(
            descriptor_pb2.DESCRIPTOR.message_types_by_name["FieldDescriptorProto"]
        )
        file_proto: Any = file_cls()
        file_proto.name = "dynamic_map_and_req.proto"
        file_proto.package = "dyn.test"
        file_proto.syntax = "proto2"

        pair = file_proto.message_type.add()
        pair.name = "Pair"
        f_a = pair.field.add()
        f_a.name, f_a.number = "a", 1
        f_a.label = field_cls.LABEL_OPTIONAL
        f_a.type = field_cls.TYPE_INT32
        f_b = pair.field.add()
        f_b.name, f_b.number = "b", 2
        f_b.label = field_cls.LABEL_OPTIONAL
        f_b.type = field_cls.TYPE_INT32

        req_sub = file_proto.message_type.add()
        req_sub.name = "ReqSub"
        f_y = req_sub.field.add()
        f_y.name, f_y.number = "y", 1
        f_y.label = field_cls.LABEL_REQUIRED
        f_y.type = field_cls.TYPE_INT32

        holder = file_proto.message_type.add()
        holder.name = "Holder"
        ext_range = holder.extension_range.add()
        ext_range.start, ext_range.end = 100, 200

        def add_map(
            field_name: str,
            number: int,
            entry_name: str,
            key_type: int,
            val_type: int,
            val_type_name: str | None = None,
        ) -> None:
            entry = holder.nested_type.add()
            entry.name = entry_name
            entry.options.map_entry = True
            k = entry.field.add()
            k.name, k.number = "key", 1
            k.label = field_cls.LABEL_OPTIONAL
            k.type = key_type
            v = entry.field.add()
            v.name, v.number = "value", 2
            v.label = field_cls.LABEL_OPTIONAL
            v.type = val_type
            if val_type_name is not None:
                v.type_name = val_type_name
            fld = holder.field.add()
            fld.name, fld.number = field_name, number
            fld.label = field_cls.LABEL_REPEATED
            fld.type = field_cls.TYPE_MESSAGE
            fld.type_name = f".dyn.test.Holder.{entry_name}"

        add_map(
            "by_int",
            1,
            "ByIntEntry",
            field_cls.TYPE_INT32,
            field_cls.TYPE_MESSAGE,
            ".dyn.test.Pair",
        )
        add_map(
            "by_bool",
            2,
            "ByBoolEntry",
            field_cls.TYPE_BOOL,
            field_cls.TYPE_INT32,
        )
        add_map(
            "by_str_req",
            3,
            "ByStrReqEntry",
            field_cls.TYPE_STRING,
            field_cls.TYPE_MESSAGE,
            ".dyn.test.ReqSub",
        )
        add_map(
            "by_int_req",
            4,
            "ByIntReqEntry",
            field_cls.TYPE_INT32,
            field_cls.TYPE_MESSAGE,
            ".dyn.test.ReqSub",
        )
        add_map(
            "by_bool_req",
            5,
            "ByBoolReqEntry",
            field_cls.TYPE_BOOL,
            field_cls.TYPE_MESSAGE,
            ".dyn.test.ReqSub",
        )
        late = holder.field.add()
        late.name, late.number = "late", 200
        late.label = field_cls.LABEL_OPTIONAL
        late.type = field_cls.TYPE_MESSAGE
        late.type_name = ".dyn.test.ReqSub"

        ext = file_proto.extension.add()
        ext.name, ext.number = "ext_req", 100
        ext.extendee = ".dyn.test.Holder"
        ext.label = field_cls.LABEL_OPTIONAL
        ext.type = field_cls.TYPE_MESSAGE
        ext.type_name = ".dyn.test.ReqSub"

        file_desc = pool.Add(file_proto)
        holder_cls = message_factory.GetMessageClass(
            file_desc.message_types_by_name["Holder"]
        )
        ext_desc = file_desc.extensions_by_name["ext_req"]

        # Map key `"1e1"` -> 10, and aliased `"1"` + `"01"` merge into one entry.
        merged = parameters.with_values(
            holder_cls(),
            {
                "by_int": {"1e1": {"a": 7}, "1": {"a": 1}, "01": {"b": 2}},
                "by_bool": {"true": 10, "false": 20},
            },
            "s",
        )
        self.assertEqual(getattr(merged, "by_int")[10].a, 7)
        self.assertEqual(getattr(merged, "by_int")[1].a, 1)
        self.assertEqual(getattr(merged, "by_int")[1].b, 2)
        self.assertEqual(dict(getattr(merged, "by_bool")), {True: 10, False: 20})

        # Python bool key `True` is rejected on bool maps (requires "true"/"false").
        with self.assertRaises(parameters.ParameterError):
            parameters.with_values(holder_cls(), {"by_bool": {True: 1}}, "s")

        # Required-field diagnostics match native Python FindInitializationErrors()
        # on string/int/bool maps, declared fields, and extensions.
        bad = holder_cls()
        getattr(bad, "by_str_req")["a"].SetInParent()
        getattr(bad, "by_str_req")['q"uote'].SetInParent()
        getattr(bad, "by_int_req")[1].SetInParent()
        getattr(bad, "by_bool_req")[True].SetInParent()
        getattr(bad, "late").SetInParent()
        getattr(bad, "Extensions")[ext_desc].SetInParent()
        expected_errors = getattr(bad, "FindInitializationErrors")()
        with self.assertRaises(parameters.ParameterError) as ctx:
            parameters.check_fields(bad, "s")
        # Compare exact path formatting (sorting map entries since upb maps are
        # hash-ordered while Rust emits deterministic sorted map key order).
        prefix = "s: required fields are not set: "
        self.assertTrue(str(ctx.exception).startswith(prefix), str(ctx.exception))
        actual_errors = str(ctx.exception)[len(prefix) :].split(", ")
        self.assertEqual(sorted(actual_errors), sorted(expected_errors))
        self.assertEqual(
            actual_errors,
            [
                'by_str_req["a"].y',
                'by_str_req["q\\"uote"].y',
                "by_int_req[1].y",
                "by_bool_req[true].y",
                "late.y",
                "ext_req.y",
            ],
        )


_SIZE = parameters.parse("w { um: 2 } l { um: 0.15 } fingers: 2", MosfetSize)


class OverriddenTest(unittest.TestCase):
    """A sweep's variants, textproto snippets."""

    def test_a_set_field_replaces_the_bases(self) -> None:
        size = parameters.overridden(_SIZE, "fingers: 4")
        self.assertEqual(size.fingers, 4)
        self.assertEqual(units.length_nm(size.w), 2000)

    def test_a_message_is_merged_field_by_field(self) -> None:
        # Within l, nm replaces um, as they are a oneof.
        size = parameters.overridden(_SIZE, "l { nm: 300 }")
        self.assertEqual(units.length_nm(size.l), 300)
        self.assertEqual(size.fingers, 2)

    def test_a_repeated_field_that_it_sets_replaces_the_bases(self) -> None:
        # A message with repeated fields: a sweep's record's variants and the
        # estimates that it declines.
        base = parameters.parse(
            'variants { name: "a" } variants { name: "b" } declined_estimates: "t"',
            SweepReport,
        )
        changed = parameters.overridden(base, 'variants { name: "c" }')
        self.assertEqual([v.name for v in changed.variants], ["c"])
        # One that it doesn't set keeps the base's values.
        self.assertEqual(list(changed.declined_estimates), ["t"])
        self.assertEqual(parameters.overridden(base, "").variants, base.variants)
        # Within the snippet, values accumulate.
        both = parameters.overridden(
            base, 'variants { name: "c" } variants { name: "d" }'
        )
        self.assertEqual([v.name for v in both.variants], ["c", "d"])

    def test_a_field_set_twice_is_refused(self) -> None:
        # A snippet sets each field once, as a file does.
        with self.assertRaisesRegex(
            parameters.ParameterError,
            '^variant: .*should not have multiple "fingers" fields',
        ):
            parameters.overridden(_SIZE, "fingers: 4 fingers: 6", "variant")

    def test_the_base_is_left_alone(self) -> None:
        parameters.overridden(_SIZE, "fingers: 4")
        self.assertEqual(_SIZE.fingers, 2)

    def test_an_unknown_field_names_the_source(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "^variant: .*width"):
            parameters.overridden(_SIZE, "width { um: 2 }", "variant")

    def test_a_snippet_can_set_a_required_field_the_base_lacks(self) -> None:
        # Unchecked base: the result is what is checked.
        base = MosfetSize()
        base.w.um = 1
        size = parameters.overridden(base, "l { um: 0.5 }")
        self.assertEqual(units.length_nm(size.l), 500)
        with self.assertRaisesRegex(parameters.ParameterError, "not set: l"):
            parameters.overridden(base, "fingers: 2")


class RangeTest(unittest.TestCase):
    """Numbers that their fields' options bound, checked wherever the
    parameters are built."""

    def test_within_and_at_the_bounds(self) -> None:
        for fraction in (0, 0.5, 1):
            ranged = parameters.parse(
                f"units: 1 fraction: {fraction} weights: 0 count {{ n: 8 }}", Ranged
            )
            self.assertEqual(ranged.fraction, fraction)

    def test_outside_names_the_field_and_its_bound(self) -> None:
        with self.assertRaisesRegex(
            parameters.ParameterError,
            re.escape("x.txtpb: units is 0, but must be at least 1"),
        ):
            parameters.parse("units: 0", Ranged, "x.txtpb")
        with self.assertRaisesRegex(
            parameters.ParameterError,
            re.escape("fraction is 1.5, but must be at most 1"),
        ):
            parameters.parse("fraction: 1.5", Ranged)

    def test_nested_and_repeated_values_are_each_checked(self) -> None:
        with self.assertRaisesRegex(
            parameters.ParameterError,
            re.escape(
                "weights[1] is -1, but must be at least 0; count.n is 9, but must "
                "be at most 8; counts[1].n is 0, but must be at least 1"
            ),
        ):
            parameters.parse(
                "weights: [0, -1] count { n: 9 } counts { n: 2 } counts { n: 0 }",
                Ranged,
            )

    def test_an_unset_field_is_checked_at_its_default(self) -> None:
        self.assertEqual(parameters.parse("", Ranged).units, 2)
        with self.assertRaisesRegex(
            parameters.ParameterError,
            re.escape("legs is 0 (not set), but must be at least 1"),
        ):
            parameters.parse("", Unset)

    def test_a_oneofs_member_is_checked_only_where_it_is_set(self) -> None:
        self.assertEqual(parameters.parse("w { um: 2 }", Either).fingers, 0)
        with self.assertRaisesRegex(
            parameters.ParameterError, re.escape("fingers is 0, but must be at least 1")
        ):
            parameters.parse("fingers: 0", Either)

    def test_numbers_are_written_as_a_file_states_them(self) -> None:
        for text, said in (
            ("units: -1234567", "units is -1234567,"),
            ("fraction: 1.0000001", "fraction is 1.0000001,"),
            ("fraction: nan", "fraction is nan,"),
        ):
            with self.subTest(text=text):
                with self.assertRaisesRegex(parameters.ParameterError, re.escape(said)):
                    parameters.parse(text, Ranged)

    def test_only_integer_and_double_fields_take_a_range(self) -> None:
        for message, text in ((Unbounded, "w { um: 1 }"), (Floating, "f: 0.1")):
            with self.subTest(message=message.__name__):
                with self.assertRaisesRegex(
                    parameters.ParameterError, "bound integer and double fields only"
                ):
                    parameters.parse(text, message)

    def test_merged_values_and_a_sweeps_snippet_are_checked(self) -> None:
        with self.assertRaisesRegex(
            parameters.ParameterError, re.escape("units is 0, but must be at least 1")
        ):
            parameters.parse("units: 3", Ranged, values={"units": 0})
        base = parameters.parse("units: 3", Ranged)
        with self.assertRaisesRegex(
            parameters.ParameterError,
            re.escape("variant: units is 0, but must be at least 1"),
        ):
            parameters.overridden(base, "units: 0", "variant")
        # As a parent's children are filled in, before the result is checked.
        unchecked = parameters.parse("units: 0", Ranged, checked=False)
        self.assertEqual(unchecked.units, 0)


# A file's area, in m^2.
_AREA = 'area { value: 2e-12 unit: "m^2" }'


class QuantityTest(unittest.TestCase):
    """A quantity, held whole and to its field's dimension wherever
    parameters are read: a file, a dict over it, a snippet, a clear."""

    def test_a_file_in_any_unit_of_its_dimension(self) -> None:
        read = parameters.parse('area { value: 2 unit: "um^2" }', ExposedOneof)
        self.assertEqual(read.area, Quantity(value=2, unit="um^2"))
        self.assertEqual(quantity.value_in(read.area, "m^2"), 2e-12)

    def test_a_file_refused_names_it_and_the_field(self) -> None:
        for text, error in (
            ("area { value: 2 }", "x.txtpb: area is a quantity without its unit"),
            ('area { unit: "m^2" }', "x.txtpb: area is a quantity without its value"),
            ("area {}", "x.txtpb: area is a quantity without its value and its unit"),
            ('area { value: 2 unit: "um" }', "x.txtpb: area: "),
            ('area { value: 2 unit: "furlong" }', "x.txtpb: area: "),
        ):
            with self.subTest(text):
                with self.assertRaisesRegex(
                    parameters.ParameterError, f"^{re.escape(error)}"
                ):
                    parameters.parse(text, ExposedOneof, "x.txtpb")

    def test_a_files_error_is_refused_before_values_merge(self) -> None:
        # The dict's whole quantity would hide the file's half one, and
        # the file is checked so also where its result is checked later.
        for checked in (True, False):
            with self.subTest(checked=checked):
                with self.assertRaisesRegex(
                    parameters.ParameterError, "^x.txtpb: area is a quantity without"
                ):
                    parameters.parse(
                        "area { value: 2 }",
                        ExposedOneof,
                        "x.txtpb",
                        {"area": {"value": 3, "unit": "m^2"}},
                        checked=checked,
                    )

    def test_a_dict_sets_a_quantity_whole(self) -> None:
        base = parameters.parse(_AREA, ExposedOneof)
        merged = parameters.with_values(
            base, {"area": {"value": 3, "unit": "um^2"}}, "v"
        )
        # Its unit with its value, not 3 m^2.
        self.assertEqual(merged.area, Quantity(value=3, unit="um^2"))
        for values, error in (
            ({"area": {"value": 3}}, "v: area is overridden without its unit"),
            ({"area": {"unit": "m^2"}}, "v: area is overridden without its value"),
            ({"area": {}}, "v: area is overridden without its value and its unit"),
            ({"area": {"value": 3, "unit": "V"}}, "v: area: "),
            ({"area": {"value": True, "unit": "m^2"}}, "v: area.value: a number"),
            ({"area": {"value": 3, "unit": "m^2", "x": 1}}, "v: area.x: "),
        ):
            with self.subTest(values=values):
                with self.assertRaisesRegex(
                    parameters.ParameterError, f"^{re.escape(error)}"
                ):
                    parameters.with_values(base, values, "v")

    def test_a_snippet_sets_a_quantity_whole(self) -> None:
        base = parameters.parse(_AREA, ExposedOneof)
        changed = parameters.overridden(base, 'area { value: 3 unit: "um^2" }', "s")
        self.assertEqual(changed.area, Quantity(value=3, unit="um^2"))
        for snippet, error in (
            ("area { value: 3 }", "s: area is overridden without its unit"),
            ('area { unit: "m^2" }', "s: area is overridden without its value"),
            ("area {}", "s: area is overridden without its value and its unit"),
            ('area { value: 3 unit: "s" }', "s: area: "),
        ):
            with self.subTest(snippet):
                # As a sweep's axes combine their snippets too.
                for merge in (parameters.overridden, parameters.replaced):
                    with self.assertRaisesRegex(
                        parameters.ParameterError, f"^{re.escape(error)}"
                    ):
                        merge(base, snippet, "s")

    def test_a_quantity_is_cleared_whole(self) -> None:
        base = parameters.parse(_AREA, ExposedOneof)
        self.assertFalse(parameters.cleared(base, ["area"]).HasField("area"))
        with self.assertRaisesRegex(
            parameters.ParameterError,
            re.escape(
                "s: clear 'area.unit': area is a quantity, which is cleared whole"
            ),
        ):
            parameters.cleared(base, ["area.unit"], "s")

    def test_a_result_is_checked(self) -> None:
        # What no read set, as a message built in code: the required
        # fields' check holds its quantities too.
        with self.assertRaisesRegex(
            parameters.ParameterError, "^r: area is a quantity without its unit"
        ):
            parameters.check_fields(ExposedOneof(area=Quantity(value=1)), "r")

    def test_a_quantity_of_another_kind_is_refused_where_it_is_read(self) -> None:
        # A field's dimension states its kind, and within it a file chooses
        # its unit: a field of dB takes dB alone, though V/V converts.
        kinds = quantity_test_pb2.Kinds
        base = parameters.parse(
            'loss { value: 3 unit: "dB" } power { value: -30 unit: "dBW" }', kinds
        )
        self.assertEqual(base.loss, Quantity(value=3, unit="dB"))
        error = (
            'loss: "V/V" is no unit of dimension "dB": a field of "dB" takes dB '
            'alone, and "V/V" is a linear unit'
        )
        snippet = 'loss { value: 2 unit: "V/V" }'
        with self.assertRaisesRegex(
            parameters.ParameterError, f"^x.txtpb: {re.escape(error)}$"
        ):
            parameters.parse(snippet, kinds, "x.txtpb")
        with self.assertRaisesRegex(
            parameters.ParameterError, f"^v: {re.escape(error)}$"
        ):
            parameters.with_values(base, {"loss": {"value": 2, "unit": "V/V"}}, "v")
        # A variant's file, and a sweep's snippet and its axes.
        for merge in (parameters.overridden, parameters.replaced):
            with self.assertRaisesRegex(
                parameters.ParameterError, f"^s: {re.escape(error)}$"
            ):
                merge(base, snippet, "s")

    def test_a_field_that_states_no_dimension_is_refused(self) -> None:
        # Its message's error, whatever the file states.
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "ledare.quantity_test.Undeclared.load: a Quantity field states its "
            "dimension",
        ):
            parameters.parse("", quantity_test_pb2.Undeclared)


class OnceTest(unittest.TestCase):
    """A file or a snippet sets each field once, parsed on its own as
    text_format.Parse reads it, so that two halves of a quantity never
    combine, nor a later oneof member erases a quantity, before the loader's
    checks read them."""

    def refused(
        self, text: str, error: str, message: type[Message] = Quantities
    ) -> None:
        """That a file of `text` and a snippet of it are refused with
        `error`."""
        for read in (parameters.parse, parameters.replaced):
            with (
                self.subTest(read=read.__name__, text=text),
                self.assertRaisesRegex(
                    parameters.ParameterError, f"^s: .*{re.escape(error)}"
                ),
            ):
                if read is parameters.parse:
                    parameters.parse(text, message, "s")
                else:
                    parameters.replaced(message(), text, "s")

    def test_halves_of_a_quantity_dont_combine(self) -> None:
        # Merge would make one whole 90 degC of the two, and take the later
        # unit.
        self.refused(
            'lifetime { temperature { value: 90 } temperature { unit: "degC" } }',
            'should not have multiple "temperature" fields',
        )
        self.refused(
            'area { value: 1 unit: "V" unit: "m^2" }',
            'should not have multiple "unit" fields',
        )
        self.refused(
            "[ledare.parameters_test.capacitance] { value: 2 } "
            '[ledare.parameters_test.capacitance] { unit: "pF" }',
            'should not have multiple "ledare.parameters_test.capacitance" extensions',
        )

    def test_a_message_set_twice_is_refused_though_whole(self) -> None:
        # The rule is the field's, not the quantity's: this sets lifetime
        # twice, which Merge would have merged.
        self.refused(
            "lifetime { supply_scales: 1 } "
            'lifetime { temperature { value: 85 unit: "degC" } }',
            'should not have multiple "lifetime" fields',
        )
        self.refused("count: 1 count: 2", 'should not have multiple "count" fields')

    def test_a_later_oneof_member_doesnt_erase_a_quantity(self) -> None:
        # Merge would clear the area in volts for the width, unread.
        self.refused(
            'area { value: 1 unit: "V" } w { um: 1 }',
            'Field "w" is specified along with field "area"',
            ExposedOneof,
        )

    def test_a_maps_key_written_twice_keeps_its_last_entry(self) -> None:
        # As protobuf's text format keeps it, an omitted key being "": the
        # last entry is what is checked whole.
        read = parameters.parse(
            'areas { value { value: 1 } } areas { key: "" value { value: 1 unit: "m^2" } }',
            Quantities,
        )
        self.assertEqual(dict(read.areas), {"": Quantity(value=1, unit="m^2")})
        self.refused(
            'areas { key: "a" value { value: 1 unit: "m^2" } } '
            'areas { key: "a" value { value: 1 } }',
            "areas['a'] is ",
        )

    def test_an_expanded_any(self) -> None:
        # As protobuf reads it, a duplicate inside it refused too.
        option = message_factory.GetMessageClass(
            type_pb2.DESCRIPTOR.message_types_by_name["Option"]
        )
        text = 'value { [type.googleapis.com/ledare.Quantity] { value: 1 unit: "V" } }'
        for read in (
            parameters.parse(text, option),
            parameters.replaced(option(), text),
        ):
            unpacked = Quantity()
            self.assertTrue(getattr(read, "value").Unpack(unpacked))
            self.assertEqual(unpacked, Quantity(value=1, unit="V"))
        self.refused(
            text.replace('unit: "V"', 'unit: "V" unit: "A"'), "multiple", option
        )

    def test_ordinary_fields_merge_over_the_base(self) -> None:
        base = parameters.parse(
            'count: 1 area { value: 1 unit: "m^2" } '
            'areas { key: "a" value { value: 1 unit: "m^2" } }',
            Quantities,
        )
        merged = parameters.replaced(
            base, 'count: 2 areas { key: "b" value { value: 2 unit: "um^2" } }', "s"
        )
        self.assertEqual(merged.count, 2)
        # The base's area, which the snippet leaves alone, and its map
        # replaced, as a repeated field is.
        self.assertEqual(merged.area, Quantity(value=1, unit="m^2"))
        self.assertEqual(sorted(merged.areas), ["b"])


class ExtensionTest(unittest.TestCase):
    """A quantity in an extension, which the message's descriptor doesn't
    list."""

    _NAME = "[ledare.parameters_test.capacitance]"

    def test_held_whole_and_to_its_dimension(self) -> None:
        read = parameters.parse(f'{self._NAME} {{ value: 1 unit: "pF" }}', Quantities)
        self.assertEqual(
            quantity.value_in(read.Extensions[parameters_test_pb2.capacitance], "F"),
            1e-12,
        )
        for text, error in (
            (f"{self._NAME} {{}}", f"{self._NAME} is a quantity without its value"),
            (f'{self._NAME} {{ value: 1 unit: "V" }}', f"{self._NAME}: "),
        ):
            with (
                self.subTest(text),
                self.assertRaisesRegex(
                    parameters.ParameterError, f"^s: {re.escape(error)}"
                ),
            ):
                parameters.parse(text, Quantities, "s")

    def test_a_snippet_replaces_it_whole(self) -> None:
        base = parameters.parse(f'{self._NAME} {{ value: 1 unit: "pF" }}', Quantities)
        changed = parameters.replaced(
            base, f'{self._NAME} {{ value: 2 unit: "fF" }}', "s"
        )
        self.assertEqual(
            changed.Extensions[parameters_test_pb2.capacitance],
            Quantity(value=2, unit="fF"),
        )
        with self.assertRaisesRegex(
            parameters.ParameterError,
            f"^s: {re.escape(self._NAME)} is overridden without its unit",
        ):
            parameters.replaced(base, f"{self._NAME} {{ value: 2 }}", "s")


class ReadBinaryTest(unittest.TestCase):
    def test_read_binary_and_read_file(self) -> None:
        import tempfile
        from pathlib import Path

        expected = parameters.parse(
            'input { w { um: 2 } fingers: 3 } name: "ok"', Parameters
        )
        with tempfile.TemporaryDirectory() as tmp:
            binpb = Path(tmp) / "params.binpb"
            txtpb = Path(tmp) / "params.txtpb"
            binpb.write_bytes(expected.SerializeToString(deterministic=True))
            txtpb.write_text('input { w { um: 2 } fingers: 3 } name: "ok"\n')
            self.assertEqual(parameters.read_binary(binpb, Parameters, "b"), expected)
            self.assertEqual(parameters.read_file(binpb, Parameters, "b"), expected)
            self.assertEqual(parameters.read_file(txtpb, Parameters, "t"), expected)

            # Truncated/invalid wire bytes raise ParameterError naming source.
            corrupt = Path(tmp) / "corrupt.binpb"
            corrupt.write_bytes(b"\x0a\xff\xff")
            with self.assertRaisesRegex(parameters.ParameterError, "^bad: "):
                parameters.read_binary(corrupt, Parameters, "bad")

            # Partial binary missing required field raises ParameterError.
            partial = Path(tmp) / "partial.binpb"
            partial.write_bytes(
                Parameters(name="incomplete").SerializePartialToString()
            )
            with self.assertRaisesRegex(
                parameters.ParameterError, "missing: required fields are not set: input"
            ):
                parameters.read_binary(partial, Parameters, "missing")


if __name__ == "__main__":
    unittest.main()
