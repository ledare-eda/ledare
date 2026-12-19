# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end verification of Bazel-built PhysicalInterface,
InterfaceReport, and SchematicBindings outputs across a 3-level hierarchy
(`grandparent_drawn` -> repeated `parent_drawn` -> `drawn_opened`)."""

from __future__ import annotations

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
    def test_three_level_hierarchy_and_repeated_placements(self) -> None:
        gp_iface_bytes = _read_rlocation("GP_INTERFACE")
        gp_rep_bytes = _read_rlocation("GP_REPORT")
        gp_bind_bytes = _read_rlocation("GP_BINDINGS")
        p_iface_bytes = _read_rlocation("P_INTERFACE")
        c_iface_bytes = _read_rlocation("C_INTERFACE")

        gp_iface = physical_interface_pb2.PhysicalInterface.FromString(gp_iface_bytes)
        gp_rep = physical_interface_pb2.InterfaceReport.FromString(gp_rep_bytes)
        gp_bind = declarations_pb2.SchematicBindings.FromString(gp_bind_bytes)
        p_iface = physical_interface_pb2.PhysicalInterface.FromString(p_iface_bytes)
        c_iface = physical_interface_pb2.PhysicalInterface.FromString(c_iface_bytes)

        self.assertEqual(gp_iface.format_version, 1)
        self.assertEqual(gp_iface.semantics_version, 1)
        self.assertEqual(
            gp_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:grandparent_drawn",
        )
        self.assertEqual(gp_iface.identity.pdk, "gf180mcuD")
        self.assertEqual(len(gp_iface.identity.pdk_rules_digest), 64)
        self.assertEqual(len(gp_iface.identity.circuit_digest), 64)
        self.assertEqual(len(gp_iface.identity.declarations_digest), 64)
        self.assertTrue(gp_iface.identity.cell_fingerprint)
        self.assertEqual(gp_rep.identity, gp_iface.identity)

        # Repeated placements of `parent_drawn` map both schematic instances
        # to the direct child field `parent` without source spans or labels.
        self.assertEqual(len(gp_bind.instances), 2)
        self.assertEqual(
            [i.child_field for i in gp_bind.instances], ["parent", "parent"]
        )

        # Direct child interface digest on grandparent equals Rust digest of parent.
        self.assertEqual(len(gp_iface.identity.child_interfaces), 1)
        gp_child = gp_iface.identity.child_interfaces[0]
        self.assertEqual(gp_child.field, "parent")
        self.assertEqual(
            gp_child.target_label,
            "@@//ledare/tests/stick_block_test:parent_drawn",
        )
        self.assertEqual(
            gp_child.interface_digest,
            _physical_interface.interface_digest(p_iface_bytes),
        )

        # Direct child interface digest on parent equals Rust digest of leaf child.
        self.assertEqual(len(p_iface.identity.child_interfaces), 1)
        p_child = p_iface.identity.child_interfaces[0]
        self.assertEqual(p_child.field, "drawn")
        self.assertEqual(
            p_child.target_label,
            "@@//ledare/tests/stick_block_test:drawn_opened",
        )
        self.assertEqual(
            c_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:drawn_opened",
        )
        self.assertEqual(
            p_child.interface_digest,
            _physical_interface.interface_digest(c_iface_bytes),
        )

        # Canonical public bytes are deterministic and contain no local paths.
        canon = _physical_interface.canonical_public_bytes(gp_iface_bytes)
        self.assertNotIn(b"bazel-out", canon)
        self.assertNotIn(b"/Users/", canon)
        self.assertEqual(
            canon,
            _physical_interface.canonical_public_bytes(gp_iface_bytes),
        )


if __name__ == "__main__":
    unittest.main()
