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


if __name__ == "__main__":
    unittest.main()
