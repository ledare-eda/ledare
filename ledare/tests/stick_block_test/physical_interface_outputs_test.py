# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end verification of Bazel-built PhysicalInterface,
ExpectedInterfaceIdentity, InterfaceReport, and SchematicBindings outputs
across:
- checked hierarchy (`checked_parent` -> `checked_leaf`) publishing validated
  interfaces and producer expectations through `LedarePhysicalInterfaceValidate`,
- failing checked layout (`checked_failing`) writing inspectable candidate and
  report outputs while publication is refused, and
- multi-level hierarchy (`grandparent_drawn`) publishing validated interfaces
  with repeated placements of `parent_drawn`."""

from __future__ import annotations

import dataclasses
import hashlib
import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import block_golden, child_cells, physical_interface_pb2, references
from ledare.layout.model import _physical_interface
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural import declarations_pb2


def _rlocation_path(rloc: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(rloc)
    assert path is not None, rloc
    return Path(path)


def _read_rlocation(env_var: str) -> bytes:
    return _rlocation_path(os.environ[env_var]).read_bytes()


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
        self.assertEqual(leaf_iface.identity.bindings_digest, leaf_rep.bindings_digest)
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
        self.assertEqual(
            parent_iface.identity.bindings_digest,
            parent_rep.bindings_digest,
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

    def test_grandparent_drawn_publishes_checked_interface_with_repeated_child_placements(
        self,
    ) -> None:
        gp_cand_bytes = _read_rlocation("GP_CANDIDATE")
        gp_rep_bytes = _read_rlocation("GP_REPORT")
        gp_bind_bytes = _read_rlocation("GP_BINDINGS")
        gp_iface_bytes = _read_rlocation("GP_INTERFACE")
        gp_ident_bytes = _read_rlocation("GP_IDENTITY")

        gp_cand = physical_interface_pb2.PhysicalInterface.FromString(gp_cand_bytes)
        gp_rep = physical_interface_pb2.InterfaceReport.FromString(gp_rep_bytes)
        gp_bind = declarations_pb2.SchematicBindings.FromString(gp_bind_bytes)
        gp_iface = physical_interface_pb2.PhysicalInterface.FromString(gp_iface_bytes)
        gp_ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            gp_ident_bytes
        )

        self.assertFalse(gp_cand.identity.unchecked)
        self.assertFalse(gp_iface.identity.unchecked)
        self.assertTrue(gp_rep.checked)
        self.assertTrue(gp_rep.passed)
        self.assertEqual(gp_rep.identity, gp_cand.identity)
        gp_digest = _physical_interface.interface_digest(gp_iface_bytes)
        self.assertEqual(
            gp_rep.candidate_digest,
            _physical_interface.interface_digest(gp_cand_bytes),
        )
        self.assertEqual(gp_ident.interface_digest, gp_digest)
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

    def test_checked_variant_inherits_declarations_and_publishes_for_parent_variant(
        self,
    ) -> None:
        leaf_var_iface_bytes = _read_rlocation("LEAF_VARIANT_INTERFACE")
        leaf_var_ident_bytes = _read_rlocation("LEAF_VARIANT_IDENTITY")
        parent_var_iface_bytes = _read_rlocation("PARENT_VARIANT_INTERFACE")
        parent_var_ident_bytes = _read_rlocation("PARENT_VARIANT_IDENTITY")

        leaf_var_iface = physical_interface_pb2.PhysicalInterface.FromString(
            leaf_var_iface_bytes
        )
        leaf_var_ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            leaf_var_ident_bytes
        )
        parent_var_iface = physical_interface_pb2.PhysicalInterface.FromString(
            parent_var_iface_bytes
        )
        parent_var_ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            parent_var_ident_bytes
        )

        self.assertFalse(leaf_var_iface.identity.unchecked)
        self.assertEqual(
            leaf_var_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf_variant",
        )
        leaf_var_digest = _physical_interface.interface_digest(leaf_var_iface_bytes)
        self.assertEqual(leaf_var_ident.interface_digest, leaf_var_digest)

        self.assertFalse(parent_var_iface.identity.unchecked)
        self.assertEqual(
            parent_var_iface.identity.target_label,
            "@@//ledare/tests/stick_block_test:checked_parent_variant_child",
        )
        self.assertEqual(
            parent_var_ident.interface_digest,
            _physical_interface.interface_digest(parent_var_iface_bytes),
        )
        self.assertEqual(len(parent_var_iface.identity.child_interfaces), 1)
        child_ref = parent_var_iface.identity.child_interfaces[0]
        self.assertEqual(child_ref.field, "drawn")
        self.assertEqual(
            child_ref.target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf_variant",
        )
        self.assertEqual(child_ref.interface_digest, leaf_var_digest)

    def test_standalone_golden_arguments_carry_and_validate_checked_child_contracts(
        self,
    ) -> None:
        args_lines = (
            _rlocation_path(os.environ["PARENT_STANDALONE_GOLDEN_ARGS"])
            .read_text()
            .splitlines()
        )
        (layout_ref,) = [
            line.removeprefix("--layout=")
            for line in args_lines
            if line.startswith("--layout=")
        ]
        (params_rloc,) = [
            line.removeprefix("--parameters-file=gf180mcuD=")
            for line in args_lines
            if line.startswith("--parameters-file=gf180mcuD=")
        ]
        (manifest_rloc,) = [
            line.removeprefix("--pdk-manifest=gf180mcuD=")
            for line in args_lines
            if line.startswith("--pdk-manifest=gf180mcuD=")
        ]
        child_layout_args = [
            line.removeprefix("--child-layout=")
            for line in args_lines
            if line.startswith("--child-layout=")
        ]
        child_target_args = [
            line.removeprefix("--child-target=")
            for line in args_lines
            if line.startswith("--child-target=")
        ]
        child_contract_args = [
            line.removeprefix("--child-contract=")
            for line in args_lines
            if line.startswith("--child-contract=")
        ]
        self.assertEqual(
            child_target_args,
            ["drawn|@@//ledare/tests/stick_block_test:checked_leaf"],
        )
        self.assertEqual(len(child_contract_args), 1)
        self.assertTrue(child_contract_args[0].startswith("drawn|gf180mcuD|"))

        resolve = references.resolver(_rlocation_path)
        generator = references.resolve(layout_ref, _rlocation_path)
        params = parameters.read_file(
            _rlocation_path(params_rloc),
            generator.schematic.parameters_type,
            params_rloc,
        )
        pdk = pdk_lib.from_manifest(_rlocation_path(manifest_rloc))
        loaded_children = child_cells.child_layouts(
            child_layout_args,
            resolve,
            targets=child_target_args,
            contracts=child_contract_args,
            pdk="gf180mcuD",
            locate=_rlocation_path,
        )
        self.assertEqual(len(loaded_children), 1)
        self.assertEqual(
            loaded_children[0].target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf",
        )
        self.assertIsNotNone(loaded_children[0].physical_interface)
        self.assertIsNotNone(loaded_children[0].expected_identity)

        # Standalone Python drawing succeeds with the published checked child contract.
        (entry,) = list(
            block_golden.entries(
                generator,
                {"gf180mcuD": params},
                pdks={"gf180mcuD": pdk},
                children={"gf180mcuD": loaded_children},
            )
        )
        self.assertIsNotNone(entry.drawing, entry.error)

        # Tampering with the child contract fails standalone Python drawing.
        assert loaded_children[0].physical_interface is not None
        tampered = physical_interface_pb2.PhysicalInterface()
        tampered.CopyFrom(loaded_children[0].physical_interface)
        tampered.ports[0].can_leave_open = not tampered.ports[0].can_leave_open
        bad_children = (
            dataclasses.replace(loaded_children[0], physical_interface=tampered),
        )
        (bad_entry,) = list(
            block_golden.entries(
                generator,
                {"gf180mcuD": params},
                pdks={"gf180mcuD": pdk},
                children={"gf180mcuD": bad_children},
            )
        )
        self.assertIsNone(bad_entry.drawing)
        self.assertIn("digest", bad_entry.error or "")

    def test_emitted_drawing_bindings_across_leaf_parent_variants_and_grandparent(
        self,
    ) -> None:
        # 1. Stick leaf (`drawn`) and checked leaf (`checked_leaf`): validate index,
        # geometry, scope, terminal pieces, via cut/pad separation, finishing
        # provenance, and site backings against the actual drawn cells.
        for label, db_env, cells_env in (
            ("drawn", "DRAWN_DRAWING_BINDINGS", "DRAWN_CELLS"),
            ("checked_leaf", "LEAF_DRAWING_BINDINGS", "LEAF_CELLS"),
        ):
            with self.subTest(label):
                db_bytes = _read_rlocation(db_env)
                cells_bytes = _read_rlocation(cells_env)
                _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)
                db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
                self.assertEqual(db.format_version, 1)
                self.assertEqual(db.identity.pdk, "gf180mcuD")
                self.assertTrue(db.source_handles, label)
                self.assertTrue(db.run_contributions, label)
                self.assertTrue(db.terminal_pieces, label)
                self.assertTrue(db.layer_ownership, label)
                self.assertTrue(db.site_backings, label)
                # Via cuts and via pads are strictly separated.
                self.assertTrue(
                    any(o.is_via_cut for o in db.layer_ownership),
                    f"{label}: expected via cuts in layer_ownership",
                )
                self.assertTrue(
                    any(o.is_via_pad for o in db.layer_ownership),
                    f"{label}: expected via pads in layer_ownership",
                )
                self.assertTrue(
                    all(not (o.is_via_cut and o.is_via_pad) for o in db.layer_ownership)
                )
                # GF180MCU finishing produces post-lowering finishing provenance.
                self.assertTrue(db.finishing_provenance, label)
                # Every site backing carries geometric representative points,
                # per-port pin-shape ordinals, and contributions.
                for sb in db.site_backings:
                    self.assertTrue(sb.pin_indices, sb)
                    self.assertEqual(
                        len(sb.pin_shape_ordinals), len(sb.pin_indices), sb
                    )
                    self.assertTrue(sb.shape_indices, sb)
                    self.assertTrue(sb.contribution_ids, sb)
                    self.assertTrue(sb.representative_points, sb)

        # 2. Checked parent and checked parent variant: verify distinct child target
        # labels and child interface digests on PlacedInstanceBinding, and verify
        # zero leakage of source handles or local paths into PhysicalInterface.
        parent_db_bytes = _read_rlocation("PARENT_DRAWING_BINDINGS")
        parent_cells_bytes = _read_rlocation("PARENT_CELLS")
        _physical_interface.validate_drawing_bindings(
            parent_db_bytes, parent_cells_bytes
        )
        parent_db = physical_interface_pb2.DrawingBindings.FromString(parent_db_bytes)
        leaf_digest = _physical_interface.interface_digest(
            _read_rlocation("LEAF_INTERFACE")
        )
        self.assertEqual(len(parent_db.instances), 1)
        self.assertEqual(parent_db.instances[0].child_field, "drawn")
        self.assertEqual(
            parent_db.instances[0].child_target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf",
        )
        self.assertEqual(parent_db.instances[0].child_interface_digest, leaf_digest)
        # `parent_drawn.stk` exports its own m4 tracks in `interface(exports = [...])`
        # rather than forwarding child pins, so all exported ports come from site backings.
        self.assertFalse(parent_db.forwarded_copies)
        self.assertEqual({sb.port for sb in parent_db.site_backings}, {"d", "g", "s"})

        var_db_bytes = _read_rlocation("PARENT_VARIANT_DRAWING_BINDINGS")
        var_cells_bytes = _read_rlocation("PARENT_VARIANT_CELLS")
        _physical_interface.validate_drawing_bindings(var_db_bytes, var_cells_bytes)
        var_db = physical_interface_pb2.DrawingBindings.FromString(var_db_bytes)
        leaf_var_digest = _physical_interface.interface_digest(
            _read_rlocation("LEAF_VARIANT_INTERFACE")
        )
        self.assertEqual(len(var_db.instances), 1)
        self.assertEqual(
            var_db.instances[0].child_target_label,
            "@@//ledare/tests/stick_block_test:checked_leaf_variant",
        )
        self.assertEqual(var_db.instances[0].child_interface_digest, leaf_var_digest)
        self.assertNotEqual(leaf_digest, leaf_var_digest)

        # None of the private source handles from DrawingBindings leak into PhysicalInterface.
        parent_canon = _physical_interface.canonical_public_bytes(
            _read_rlocation("PARENT_INTERFACE")
        )
        for handle in parent_db.source_handles:
            if handle.location.file:
                self.assertNotIn(handle.location.file.encode("utf-8"), parent_canon)

        # 3. Grandparent (`grandparent_drawn`): repeated placements of `parent_drawn`
        # are recorded as distinct PlacedInstanceBinding entries with distinct positions.
        gp_db_bytes = _read_rlocation("GP_DRAWING_BINDINGS")
        gp_cells_bytes = _read_rlocation("GP_CELLS")
        _physical_interface.validate_drawing_bindings(gp_db_bytes, gp_cells_bytes)
        gp_db = physical_interface_pb2.DrawingBindings.FromString(gp_db_bytes)
        self.assertEqual(len(gp_db.instances), 2)
        self.assertEqual(
            [inst.child_field for inst in gp_db.instances], ["parent", "parent"]
        )
        self.assertEqual(
            len(
                {
                    (inst.x, inst.y, inst.rotation, inst.mirror)
                    for inst in gp_db.instances
                }
            ),
            2,
        )

    def test_drawn_column_source_handles_report_exact_declaration_spans(self) -> None:
        drawn_db = physical_interface_pb2.DrawingBindings.FromString(
            _read_rlocation("DRAWN_DRAWING_BINDINGS")
        )
        col_locs = {
            h.handle: (
                h.location.line,
                h.location.column,
                h.location.end_line,
                h.location.end_column,
            )
            for h in drawn_db.source_handles
            if h.kind == "column"
        }
        self.assertEqual(
            col_locs,
            {
                "d_col": (32, 17, 42, 18),
                "g_col": (43, 17, 43, 80),
                "s_col": (45, 17, 45, 89),
            },
        )

    def test_mim_native_via_pads_and_cuts_are_classified_distinctly_from_wires(
        self,
    ) -> None:
        mim_db_bytes = _read_rlocation("MIM_DRAWING_BINDINGS")
        mim_cells_bytes = _read_rlocation("MIM_CELLS")
        _physical_interface.validate_drawing_bindings(mim_db_bytes, mim_cells_bytes)

        mim_db = physical_interface_pb2.DrawingBindings.FromString(mim_db_bytes)
        contrib_by_idx = {c.shape_index: c for c in mim_db.run_contributions}
        owner_by_idx = {o.shape_index: o for o in mim_db.layer_ownership}

        # Shapes 82-97 are the native `via4` cuts connecting the MIM bottom plate
        # (`m4`) up to `m5`, and shape 98 is their mandatory `m5` enclosure pad.
        for idx in range(82, 98):
            self.assertEqual(
                contrib_by_idx[idx].kind,
                physical_interface_pb2.CONTRIBUTION_VIA_CUT,
                f"shape {idx}",
            )
            self.assertEqual(contrib_by_idx[idx].layer, "via4")
            self.assertTrue(owner_by_idx[idx].is_via_cut)
            self.assertFalse(owner_by_idx[idx].is_via_pad)
            self.assertTrue(owner_by_idx[idx].via_name)

        self.assertEqual(
            contrib_by_idx[98].kind,
            physical_interface_pb2.CONTRIBUTION_VIA_PAD,
        )
        self.assertEqual(contrib_by_idx[98].layer, "m5")
        self.assertTrue(owner_by_idx[98].is_via_pad)
        self.assertFalse(owner_by_idx[98].is_via_cut)
        self.assertTrue(owner_by_idx[98].via_name)
        self.assertEqual(owner_by_idx[98].via_name, owner_by_idx[82].via_name)

        # The MIM top-plate `m5` contact pad (shape 80) is also a native via pad,
        # whereas the substrate tap `m1` rail (shape 16) and lowered routing
        # columns/straps (shapes 101-104) remain wires.
        self.assertEqual(
            contrib_by_idx[80].kind,
            physical_interface_pb2.CONTRIBUTION_VIA_PAD,
        )
        self.assertTrue(owner_by_idx[80].is_via_pad)
        self.assertTrue(owner_by_idx[80].via_name)

        self.assertEqual(
            contrib_by_idx[16].kind,
            physical_interface_pb2.CONTRIBUTION_WIRE,
        )
        self.assertFalse(owner_by_idx[16].is_via_pad)
        for idx in (101, 102, 103, 104):
            self.assertEqual(
                contrib_by_idx[idx].kind,
                physical_interface_pb2.CONTRIBUTION_WIRE,
                f"shape {idx}",
            )
            self.assertFalse(owner_by_idx[idx].is_via_pad)


if __name__ == "__main__":
    unittest.main()
