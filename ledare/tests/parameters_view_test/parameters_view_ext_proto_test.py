# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Integration test verifying `_parameters_view` builds and preserves `.proto`
docstrings when a block's schema imports unprefixed and `strip_import_prefix`
generated `.proto` files from an external Bazel repository."""

from __future__ import annotations

import json
import os
import unittest
from pathlib import Path

from python.runfiles import Runfiles

from ledare import parameters_pb2
from ledare.tests.parameters_view_test import aliased_hierarchy_pb2
from ledare.view.parameters import parameters_view_pb2 as pv_pb2


def _rlocation(env_var: str) -> Path:
    rf = Runfiles.Create()
    assert rf is not None
    loc = rf.Rlocation(os.environ[env_var])
    assert loc is not None, f"missing runfile for {env_var}"
    return Path(loc)


class ParametersViewExtProtoTest(unittest.TestCase):
    def test_generated_external_protos_build_with_docstrings(self) -> None:
        data_bytes = _rlocation("EXT_VIEW_DATA").read_bytes()
        data = pv_pb2.ParametersViewData()
        data.ParseFromString(data_bytes)

        self.assertEqual(data.name, "ext_block")
        self.assertIn(
            "importing generated external protos",
            data.parameters.doc,
        )

        by_name = {f.name: f for f in data.parameters.fields}
        self.assertIn("Pull-down transistor width", by_name["wn"].doc)

        # A value of a dict that the BUILD file states, which reaches the
        # block as the file that `ledare_values` wrote of it, is the BUILD
        # file's, as the view tells it from a file's.
        self.assertEqual(by_name["wn"].origin.kind, pv_pb2.ORIGIN_BUILD)
        self.assertEqual(by_name["wn"].origin.badge, "BUILD")
        self.assertEqual(by_name["wn"].origin.location, "BUILD.bazel")

        ext_field = by_name["ext"]
        self.assertIn("Unprefixed generated external config", ext_field.doc)
        ext_sub = ext_field.nested_message.message
        self.assertIn("Generated external configuration message", ext_sub.doc)
        self.assertEqual(ext_sub.fields[0].name, "gain")
        self.assertEqual(ext_sub.fields[0].scalar.display, "4")
        self.assertIn("Generated external multiplier field", ext_sub.fields[0].doc)

        stripped_field = by_name["stripped"]
        self.assertIn("Stripped-prefix generated external config", stripped_field.doc)
        stripped_sub = stripped_field.nested_message.message
        self.assertIn("Stripped-prefix external message", stripped_sub.doc)
        self.assertEqual(stripped_sub.fields[0].name, "enabled")
        self.assertEqual(stripped_sub.fields[0].scalar.display, "true")
        self.assertIn("Stripped-prefix external enable bit", stripped_sub.fields[0].doc)

        html = _rlocation("EXT_VIEW_HTML").read_text(encoding="utf-8")
        self.assertIn("ext.gain", html)
        self.assertIn("stripped.enabled", html)

    def test_aliased_child_without_schematic_views_builds_and_enriches(self) -> None:
        circuit_bytes = _rlocation("ALIASED_PARENT_CIRCUIT").read_bytes()
        self.assertGreater(len(circuit_bytes), 0)

        html = _rlocation("ALIASED_PARENT_HTML").read_text(encoding="utf-8")
        marker = '<script type="application/json">'
        start = html.index(marker) + len(marker)
        end = html.index("</script>", start)
        model = json.loads(html[start:end])

        children = model["parameters"]["children"]
        self.assertEqual(len(children), 1)
        leaf = children[0]
        self.assertEqual(leaf["field_name"], "leaf")
        mosfets = leaf["body"]["mosfets"]
        self.assertEqual(len(mosfets), 1)
        self.assertEqual(mosfets[0]["pol_letter"], "N")
        self.assertEqual(mosfets[0]["parts_text"], "M1")
        edge_pins = leaf["body"]["edge_pins"]
        self.assertEqual(len(edge_pins), 1)
        self.assertEqual(edge_pins[0]["edge_label"], "bottom edge")

    def test_automatic_block_and_variant_binpb_targets_and_partial_overlay(
        self,
    ) -> None:
        # Automatic merged requirements `.binpb` on both block and variant.
        leaf_req = parameters_pb2.NoRequirements.FromString(
            _rlocation("ALIASED_LEAF_REQ_BIN").read_bytes()
        )
        wide_req = parameters_pb2.NoRequirements.FromString(
            _rlocation("ALIASED_WIDE_REQ_BIN").read_bytes()
        )
        self.assertEqual(leaf_req, parameters_pb2.NoRequirements())
        self.assertEqual(wide_req, parameters_pb2.NoRequirements())

        # Partial raw variant overlay `.binpb` compiled via
        # `binary_proto --allow_partial --allow_extensions` omits
        # `LEGACY_REQUIRED` `input` while keeping `pins` and the extension.
        raw_overlay = aliased_hierarchy_pb2.AliasedLeafParameters()
        raw_overlay.ParseFromString(
            _rlocation("ALIASED_WIDE_PARAM_FILE_BIN").read_bytes()
        )
        self.assertFalse(raw_overlay.HasField("input"))
        self.assertEqual(len(raw_overlay.pins), 1)
        self.assertEqual(raw_overlay.pins[0].port, "vin")
        self.assertEqual(raw_overlay.pins[0].at.nm, -400)
        self.assertEqual(
            raw_overlay.Extensions[aliased_hierarchy_pb2.layout_variant_tag], 7
        )

        # Merged variant `.binpb` has inherited `input`, overridden `pins`, and extension.
        merged = aliased_hierarchy_pb2.AliasedLeafParameters.FromString(
            _rlocation("ALIASED_WIDE_PARAM_BIN").read_bytes()
        )
        self.assertEqual(merged.input.w.um, 2.0)
        self.assertEqual(merged.pins[0].at.nm, -400)
        self.assertEqual(merged.Extensions[aliased_hierarchy_pb2.layout_variant_tag], 7)

        # `collect_data` preserves file provenance and diffs purely from `.binpb`.
        view_data = pv_pb2.ParametersViewData()
        view_data.ParseFromString(_rlocation("ALIASED_WIDE_DATA").read_bytes())
        by_name = {f.name: f for f in view_data.parameters.fields}
        pins = by_name["pins"]
        self.assertEqual(pins.origin.kind, pv_pb2.ORIGIN_VARIANT_FILE)
        self.assertIn("aliased_leaf_wide.txtpb", pins.origin.location)
        self.assertTrue(pins.HasField("diff"))
        self.assertEqual(pins.edge_pins.pins[0].at_nm, -400)

        # The block's own values, a dict that `ledare_values` wrote, are its
        # BUILD file's, by way of the block.
        block_input = by_name["input"]
        self.assertEqual(block_input.origin.kind, pv_pb2.ORIGIN_BUILD)
        self.assertEqual(
            block_input.origin.location,
            "BUILD.bazel (via //ledare/tests/parameters_view_test:aliased_leaf)",
        )

        ext = by_name["[ledare.tests.parameters_view_test.layout_variant_tag]"]
        self.assertEqual(ext.origin.kind, pv_pb2.ORIGIN_VARIANT_FILE)
        self.assertIn("aliased_leaf_wide.txtpb", ext.origin.location)
        self.assertTrue(ext.HasField("diff"))
        self.assertEqual(ext.scalar.display, "7")
        self.assertIn("Extension tag verified", ext.doc)


if __name__ == "__main__":
    unittest.main()
