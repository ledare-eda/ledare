# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end verification of `DrawingBindings` provenance emitted for
procedural `.stk.star` layouts across a leaf block (`drawn`), a parent block
with repeated child placements (`paired`), and a multi-level nested subcell
layout (`drawn_nested`)."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import physical_interface_pb2
from ledare.layout.model import _physical_interface


def _read_rlocation(env_var: str) -> bytes:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(os.environ[env_var])
    assert path is not None, env_var
    return Path(path).read_bytes()


class ScriptLayoutDrawingBindingsTest(unittest.TestCase):
    def test_procedural_leaf_emits_valid_drawing_bindings(self) -> None:
        db_bytes = _read_rlocation("DRAWN_BINDINGS")
        cells_bytes = _read_rlocation("DRAWN_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertEqual(db.format_version, 1)
        self.assertEqual(db.identity.pdk, "gf180mcuD")
        self.assertTrue(db.source_handles)
        self.assertTrue(db.run_contributions)
        self.assertTrue(db.terminal_pieces)
        self.assertTrue(db.layer_ownership)
        self.assertTrue(db.finishing_provenance)
        self.assertTrue(db.site_backings)
        self.assertTrue(any(o.is_via_cut for o in db.layer_ownership))
        self.assertTrue(any(o.is_via_pad for o in db.layer_ownership))
        self.assertTrue(
            all(not (o.is_via_cut and o.is_via_pad) for o in db.layer_ownership)
        )

    def test_procedural_parent_records_repeated_placements_and_forwarded_copies(
        self,
    ) -> None:
        db_bytes = _read_rlocation("PAIRED_BINDINGS")
        cells_bytes = _read_rlocation("PAIRED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertEqual(db.format_version, 1)
        self.assertEqual(len(db.instances), 2)
        self.assertEqual(
            len({(i.x, i.y, i.rotation, i.mirror) for i in db.instances}),
            2,
        )
        self.assertTrue(db.site_backings)
        # `paired.stk.star` forwards each child's ground pin via `export("vss", pin)`.
        self.assertTrue(db.forwarded_copies)
        self.assertEqual({fc.instance for fc in db.forwarded_copies}, {"X1", "X2"})
        self.assertEqual({fc.parent_port for fc in db.forwarded_copies}, {"vss"})
        self.assertEqual({fc.child_port for fc in db.forwarded_copies}, {"vss"})
        self.assertTrue(
            any(
                c.kind == physical_interface_pb2.CONTRIBUTION_FORWARDED_COPY
                for c in db.run_contributions
            ),
            "expected CONTRIBUTION_FORWARDED_COPY entries for forwarded vss pins",
        )
        # Multi-pin `vss` preserves distinct per-pin `SiteBacking` entries
        # (`pin_0`, `pin_1`) while single-pin `in`/`out` keep `site_key=""`.
        backings_by_key = {(sb.port, sb.site_key): sb for sb in db.site_backings}
        self.assertEqual(
            [(sb.port, sb.site_key) for sb in db.site_backings],
            [("in", ""), ("out", ""), ("vss", "pin_0"), ("vss", "pin_1")],
        )
        pin0 = backings_by_key[("vss", "pin_0")]
        pin1 = backings_by_key[("vss", "pin_1")]
        self.assertEqual(len(pin0.pin_indices), 1)
        self.assertEqual(len(pin1.pin_indices), 1)
        self.assertNotEqual(list(pin0.pin_indices), list(pin1.pin_indices))
        self.assertTrue(set(pin0.shape_indices).isdisjoint(set(pin1.shape_indices)))
        self.assertTrue(
            set(pin0.contribution_ids).isdisjoint(set(pin1.contribution_ids))
        )
        self.assertEqual(len(pin0.extraction_points), 1)
        self.assertEqual(len(pin1.extraction_points), 1)
        self.assertNotEqual(
            (pin0.extraction_points[0].x_nm, pin0.extraction_points[0].y_nm),
            (pin1.extraction_points[0].x_nm, pin1.extraction_points[0].y_nm),
        )

    def test_procedural_nested_subcells_flatten_scopes_ids_and_indices(self) -> None:
        db_bytes = _read_rlocation("NESTED_BINDINGS")
        cells_bytes = _read_rlocation("NESTED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertEqual(db.format_version, 1)
        self.assertTrue(db.terminal_pieces)
        # Nested subcell flattening produces slash-separated multi-level scopes
        # and namespaced IDs on both contributions and terminal pieces.
        nested_scopes = {c.scope for c in db.run_contributions if "/" in c.scope}
        self.assertTrue(
            nested_scopes,
            f"expected multi-level subcell scopes, got: {sorted({c.scope for c in db.run_contributions})}",
        )
        self.assertTrue(
            any("/" in t.scope and "/" in t.piece_id for t in db.terminal_pieces),
            f"expected nested terminal pieces, got: {[(t.scope, t.piece_id) for t in db.terminal_pieces]}",
        )
        self.assertTrue(
            any("/" in h.scope for h in db.source_handles),
            "expected nested source handles after subcell flattening",
        )

    def test_procedural_nested_keyword_arg_subcells_emit_valid_drawing_bindings(
        self,
    ) -> None:
        db_bytes = _read_rlocation("NESTED_KW_BINDINGS")
        cells_bytes = _read_rlocation("NESTED_KW_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertEqual(db.format_version, 1)
        expected_scope = "outer/pair(side=left)"
        self.assertTrue(
            any(c.scope == expected_scope for c in db.run_contributions),
            f"expected scope {expected_scope!r} in run_contributions, got: "
            f"{sorted({c.scope for c in db.run_contributions})}",
        )
        self.assertTrue(
            any(
                t.scope == expected_scope
                and t.piece_id.startswith(f"{expected_scope}/")
                for t in db.terminal_pieces
            ),
            f"expected terminal pieces in {expected_scope!r}",
        )
        self.assertTrue(
            any(h.scope == expected_scope for h in db.source_handles),
            f"expected source handles in {expected_scope!r}",
        )

    def test_turned_subcell_preserves_transformed_extraction_point_parity(self) -> None:
        db_bytes = _read_rlocation("TURNED_BINDINGS")
        cells_bytes = _read_rlocation("TURNED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        outn_backings = [sb for sb in db.site_backings if sb.port == "outn"]
        self.assertEqual(len(outn_backings), 1)
        self.assertEqual(outn_backings[0].site_key, "")
        self.assertEqual(len(outn_backings[0].extraction_points), 1)
        ep = outn_backings[0].extraction_points[0]
        # Under 180-degree rotation + (0, 3645) translation on the odd-height
        # `outn` pin, transforming child-local (-2400, 587) gives (2400, 3058)
        # rather than the recomputed parent midpoint (2400, 3057).
        self.assertEqual(ep.layer, "m3")
        self.assertEqual((ep.x_nm, ep.y_nm), (2400, 3058))
        self.assertEqual(ep.weight, 1.0)


if __name__ == "__main__":
    unittest.main()
