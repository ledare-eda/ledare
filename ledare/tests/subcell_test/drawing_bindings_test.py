# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end verification of `DrawingBindings` provenance emitted for stick
subcell layouts across single-level subcell with placed child (`cut`),
multi-level nested subcells (`cut_nested`), and quarter-turned subcells
(`cut_turned`)."""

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


class SubcellDrawingBindingsTest(unittest.TestCase):
    def test_single_level_subcell_flattens_child_placement_and_provenance(self) -> None:
        db_bytes = _read_rlocation("CUT_BINDINGS")
        cells_bytes = _read_rlocation("CUT_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertEqual(db.format_version, 1)
        self.assertEqual(db.identity.pdk, "gf180mcuD")
        self.assertTrue(db.instances, "expected flattened child placement in cut")
        self.assertTrue(
            any(i.scope for i in db.instances),
            f"expected subcell scope on flattened child instance: {db.instances}",
        )
        self.assertTrue(
            any(c.scope for c in db.run_contributions),
            "expected subcell-scoped run contributions",
        )
        self.assertTrue(
            any(t.scope for t in db.terminal_pieces),
            "expected subcell-scoped terminal pieces",
        )
        self.assertTrue(db.finishing_provenance)
        self.assertTrue(db.site_backings)

    def test_nested_stick_subcells_flatten_multi_level_scopes_and_ids(self) -> None:
        db_bytes = _read_rlocation("CUT_NESTED_BINDINGS")
        cells_bytes = _read_rlocation("CUT_NESTED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertTrue(db.instances)
        self.assertTrue(
            any("/" in i.scope for i in db.instances),
            f"expected nested subcell scope on flattened child instance: {db.instances}",
        )
        self.assertTrue(
            any(
                "/" in c.scope and "/" in c.contribution_id
                for c in db.run_contributions
            ),
            "expected multi-level subcell scopes and namespaced contribution_ids",
        )
        self.assertTrue(
            any("/" in t.scope and "/" in t.piece_id for t in db.terminal_pieces),
            "expected multi-level subcell scopes and namespaced terminal piece_ids",
        )
        self.assertTrue(
            any("/" in h.scope for h in db.source_handles),
            "expected multi-level subcell source handles",
        )

    def test_turned_stick_subcells_transform_rects_and_preserve_integrity(self) -> None:
        db_bytes = _read_rlocation("CUT_TURNED_BINDINGS")
        cells_bytes = _read_rlocation("CUT_TURNED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        scopes = {c.scope for c in db.run_contributions if c.scope}
        self.assertTrue(
            {"ringed", "first", "second"}.issubset(scopes),
            f"expected turned subcell scopes ringed/first/second, got {sorted(scopes)}",
        )
        self.assertTrue(db.terminal_pieces)
        self.assertTrue(db.site_backings)


if __name__ == "__main__":
    unittest.main()
