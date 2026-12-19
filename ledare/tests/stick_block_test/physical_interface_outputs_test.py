# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end verification of Bazel-built PhysicalInterface,
ExpectedInterfaceIdentity, InterfaceReport, and SchematicBindings outputs
across:
- checked hierarchy (`checked_parent` -> `checked_leaf`) publishing validated
  interfaces and producer expectations through `LedarePhysicalInterfaceValidate`,
- failing checked layout (`checked_failing`) writing inspectable candidate and
  report outputs while publication is refused, and
- legacy geometry-only hierarchy (`grandparent_drawn`) emitting inspection
  outputs (`checked = False, passed = False, unchecked = True`) without
  publishing an unchecked `PhysicalInterface`."""

from __future__ import annotations

import hashlib
import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import physical_interface_pb2
from ledare.layout.model import _physical_interface
from ledare.schematic.procedural import declarations_pb2


def _read_rlocation(env_var: str) -> bytes:
    found = runfiles.Create()
    assert found is not None
    rloc = os.environ[env_var]
    path = found.Rlocation(rloc)
    assert path is not None, rloc
    return Path(path).read_bytes()


class PhysicalInterfaceOutputsTest(unittest.TestCase):
    def test_checked_leaf_and_parent_publish_validated_interfaces_and_expectations(
        self,
    ) -> None:
        leaf_iface_bytes = _read_rlocation("LEAF_INTERFACE")
        leaf_ident_bytes = _read_rlocation("LEAF_IDENTITY")
        leaf_rep_bytes = _read_rlocation("LEAF_REPORT")
        parent_iface_bytes = _read_rlocation("PARENT_INTERFACE")
        parent_ident_bytes = _read_rlocation("PARENT_IDENTITY")
        parent_rep_bytes = _read_rlocation("PARENT_REPORT")
        parent_bind_bytes = _read_rlocation("PARENT_BINDINGS")

        leaf_iface = physical_interface_pb2.PhysicalInterface.FromString(
            leaf_iface_bytes
        )
        leaf_ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            leaf_ident_bytes
        )
        leaf_rep = physical_interface_pb2.InterfaceReport.FromString(leaf_rep_bytes)
        parent_iface = physical_interface_pb2.PhysicalInterface.FromString(
            parent_iface_bytes
        )
        parent_ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            parent_ident_bytes
        )
        parent_rep = physical_interface_pb2.InterfaceReport.FromString(parent_rep_bytes)
        parent_bind = declarations_pb2.SchematicBindings.FromString(parent_bind_bytes)

        # Leaf checked interface and producer expectation.
        self.assertEqual(leaf_iface.format_version, 1)
        self.assertEqual(leaf_iface.semantics_version, 1)
        self.assertFalse(leaf_iface.identity.unchecked)
        self.assertEqual(
            leaf_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf",
        )
        self.assertEqual(leaf_iface.identity.pdk, "gf180mcuD")
        self.assertTrue(leaf_rep.checked)
        self.assertTrue(leaf_rep.passed)
        leaf_digest = _physical_interface.interface_digest(leaf_iface_bytes)
        self.assertEqual(leaf_rep.candidate_digest, leaf_digest)
        self.assertEqual(len(leaf_rep.bindings_digest), 64)
        self.assertEqual(leaf_ident.target_label, leaf_iface.identity.target_label)
        self.assertEqual(leaf_ident.pdk, "gf180mcuD")
        self.assertEqual(leaf_ident.interface_digest, leaf_digest)
        self.assertEqual(leaf_ident.top_cell, leaf_iface.identity.top_cell)
        self.assertEqual(
            leaf_ident.cell_fingerprint, leaf_iface.identity.cell_fingerprint
        )

        # Parent checked interface consumes child's checked interface + producer expectation.
        self.assertFalse(parent_iface.identity.unchecked)
        self.assertEqual(
            parent_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:checked_parent",
        )
        self.assertEqual(parent_iface.identity.pdk, "gf180mcuD")
        self.assertEqual(len(parent_iface.identity.pdk_rules_digest), 64)
        self.assertEqual(len(parent_iface.identity.circuit_digest), 64)
        self.assertEqual(len(parent_iface.identity.declarations_digest), 64)
        self.assertTrue(parent_iface.identity.cell_fingerprint)
        self.assertTrue(parent_rep.checked)
        self.assertTrue(parent_rep.passed)
        parent_digest = _physical_interface.interface_digest(parent_iface_bytes)
        self.assertEqual(parent_rep.candidate_digest, parent_digest)
        self.assertEqual(
            parent_rep.bindings_digest,
            hashlib.sha256(parent_bind_bytes).hexdigest(),
        )
        self.assertEqual(parent_ident.interface_digest, parent_digest)
        self.assertEqual(parent_ident.target_label, parent_iface.identity.target_label)
        self.assertEqual([i.child_field for i in parent_bind.instances], ["drawn"])

        # Direct child interface digest on parent matches leaf's published digest.
        self.assertEqual(len(parent_iface.identity.child_interfaces), 1)
        p_child = parent_iface.identity.child_interfaces[0]
        self.assertEqual(p_child.field, "drawn")
        self.assertEqual(
            p_child.target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf",
        )
        self.assertEqual(p_child.interface_digest, leaf_digest)

        # Canonical public bytes are deterministic and contain no local paths.
        canon = _physical_interface.canonical_public_bytes(parent_iface_bytes)
        self.assertNotIn(b"bazel-out", canon)
        self.assertNotIn(b"/Users/", canon)
        self.assertEqual(
            canon,
            _physical_interface.canonical_public_bytes(parent_iface_bytes),
        )

    def test_failing_checked_block_writes_inspection_candidate_and_report(self) -> None:
        fail_cand_bytes = _read_rlocation("FAIL_CANDIDATE")
        fail_rep_bytes = _read_rlocation("FAIL_REPORT")
        self.assertTrue(fail_cand_bytes)
        self.assertTrue(fail_rep_bytes)

        fail_cand = physical_interface_pb2.PhysicalInterface.FromString(fail_cand_bytes)
        fail_rep = physical_interface_pb2.InterfaceReport.FromString(fail_rep_bytes)
        self.assertTrue(fail_rep.checked)
        self.assertFalse(fail_rep.passed)
        self.assertEqual(
            fail_rep.candidate_digest,
            _physical_interface.interface_digest(fail_cand_bytes),
        )
        self.assertFalse(fail_cand.identity.unchecked)
        violated = [
            e
            for e in fail_rep.entries
            if e.status == physical_interface_pb2.INTERFACE_CHECK_STATUS_VIOLATED
        ]
        self.assertTrue(violated, fail_rep.entries)
        messages = [d.message for e in violated for d in e.diagnostics]
        self.assertTrue(
            any("slab" in m or "x0" in m for m in messages),
            messages,
        )

    def test_legacy_block_writes_unchecked_inspection_outputs_without_publication(
        self,
    ) -> None:
        gp_cand_bytes = _read_rlocation("GP_CANDIDATE")
        gp_rep_bytes = _read_rlocation("GP_REPORT")
        gp_bind_bytes = _read_rlocation("GP_BINDINGS")

        gp_cand = physical_interface_pb2.PhysicalInterface.FromString(gp_cand_bytes)
        gp_rep = physical_interface_pb2.InterfaceReport.FromString(gp_rep_bytes)
        gp_bind = declarations_pb2.SchematicBindings.FromString(gp_bind_bytes)

        self.assertTrue(gp_cand.identity.unchecked)
        self.assertFalse(gp_rep.checked)
        self.assertFalse(gp_rep.passed)
        self.assertEqual(gp_rep.identity, gp_cand.identity)
        self.assertEqual(
            gp_rep.candidate_digest,
            _physical_interface.interface_digest(gp_cand_bytes),
        )
        # Repeated placements of `parent_drawn` map both schematic instances
        # to the direct child field `parent` without source spans or labels.
        self.assertEqual(len(gp_bind.instances), 2)
        self.assertEqual(
            [i.child_field for i in gp_bind.instances], ["parent", "parent"]
        )

    def test_checked_parent_with_valid_unused_checked_child_records_only_consumed_child(
        self,
    ) -> None:
        leaf_iface_bytes = _read_rlocation("LEAF_INTERFACE")
        unused_leaf_iface_bytes = _read_rlocation("UNUSED_LEAF_INTERFACE")
        parent_iface_bytes = _read_rlocation("UNUSED_PARENT_INTERFACE")
        parent_ident_bytes = _read_rlocation("UNUSED_PARENT_IDENTITY")
        parent_rep_bytes = _read_rlocation("UNUSED_PARENT_REPORT")
        parent_bind_bytes = _read_rlocation("UNUSED_PARENT_BINDINGS")

        leaf_digest = _physical_interface.interface_digest(leaf_iface_bytes)
        unused_leaf_digest = _physical_interface.interface_digest(
            unused_leaf_iface_bytes
        )
        self.assertNotEqual(leaf_digest, unused_leaf_digest)

        parent_iface = physical_interface_pb2.PhysicalInterface.FromString(
            parent_iface_bytes
        )
        parent_ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            parent_ident_bytes
        )
        parent_rep = physical_interface_pb2.InterfaceReport.FromString(parent_rep_bytes)
        parent_bind = declarations_pb2.SchematicBindings.FromString(parent_bind_bytes)

        self.assertFalse(parent_iface.identity.unchecked)
        self.assertEqual(
            parent_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:checked_unused_parent",
        )
        self.assertTrue(parent_rep.checked)
        self.assertTrue(parent_rep.passed)
        parent_digest = _physical_interface.interface_digest(parent_iface_bytes)
        self.assertEqual(parent_rep.candidate_digest, parent_digest)
        self.assertEqual(parent_ident.interface_digest, parent_digest)
        self.assertEqual([i.child_field for i in parent_bind.instances], ["drawn"])

        # Only the consumed child (`drawn`) appears in `identity.child_interfaces`;
        # the valid declared unused child (`unused`) is excluded.
        self.assertEqual(len(parent_iface.identity.child_interfaces), 1)
        consumed = parent_iface.identity.child_interfaces[0]
        self.assertEqual(consumed.field, "drawn")
        self.assertEqual(
            consumed.target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf",
        )
        self.assertEqual(consumed.interface_digest, leaf_digest)


if __name__ == "__main__":
    unittest.main()
