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

from ledare.layout import cell_pb2, physical_interface_pb2
from ledare.layout.model import _physical_interface


def _read_rlocation(env_var: str) -> bytes:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(os.environ[env_var])
    assert path is not None, env_var
    return Path(path).read_bytes()


def _assert_finishing_origins_resolved(
    test: unittest.TestCase,
    db: physical_interface_pb2.DrawingBindings,
    cells_bytes: bytes,
) -> None:
    lib = cell_pb2.Library.FromString(cells_bytes)
    top = next(c for c in lib.cells if c.name == lib.top)
    shapes = top.geometry.shapes
    contrib_by_id = {c.contribution_id: c for c in db.run_contributions}
    contrib_by_shape = {c.shape_index: c for c in db.run_contributions}
    for fp in db.finishing_provenance:
        test.assertTrue(
            fp.HasField("origin_shape_index"),
            f"finishing shape {fp.shape_index} ({fp.reason}) missing origin_shape_index",
        )
        test.assertNotEqual(
            fp.owner_id,
            fp.reason,
            f"finishing shape {fp.shape_index} retained generic owner {fp.owner_id!r}",
        )
        test.assertFalse(
            fp.owner_id.endswith(f"/{fp.reason}"),
            f"finishing shape {fp.shape_index} retained namespaced generic owner {fp.owner_id!r}",
        )
        if fp.origin_shape_index in contrib_by_shape:
            test.assertTrue(
                fp.origin_contribution_id,
                f"finishing shape {fp.shape_index} missing origin_contribution_id for origin shape {fp.origin_shape_index}",
            )
            test.assertEqual(
                contrib_by_id[fp.origin_contribution_id].shape_index,
                fp.origin_shape_index,
            )
        fin_r = shapes[fp.shape_index].rect
        orig_r = shapes[fp.origin_shape_index].rect
        dx = max(0, fin_r.x0 - orig_r.x1, orig_r.x0 - fin_r.x1)
        dy = max(0, fin_r.y0 - orig_r.y1, orig_r.y0 - fin_r.y1)
        test.assertLessEqual(
            dx + dy,
            200,
            f"finishing shape {fp.shape_index} too far ({dx + dy} nm) from origin shape {fp.origin_shape_index}",
        )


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
        _assert_finishing_origins_resolved(self, db, cells_bytes)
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
        self.assertFalse(db.flattened_subcells)

        # Verify every expanded subcell level `draw` command line (level 1
        # `both`, level 2 `held` and `ringed`) and the top block `draw` line
        # never take `--subcell-bindings` / `--callee-bindings` or read any
        # subcell `*_bindings` directory.
        found = runfiles.Create()
        assert found is not None
        manifest_path = found.Rlocation(os.environ["CUT_NESTED_DRAWING_LINES"])
        assert manifest_path is not None
        recorded: dict[str, list[str]] = {}
        for entry in Path(manifest_path).read_text().splitlines():
            kind, _, rest = entry.partition(" ")
            if kind == "line":
                p = found.Rlocation(rest)
                assert p is not None
                recorded["block"] = Path(p).read_text().splitlines()
            elif kind == "level":
                level_num, _, place = rest.partition(" ")
                p = found.Rlocation(place)
                assert p is not None
                for draw_line in sorted(Path(p).glob("*/draw_line.txt")):
                    recorded[f"level_{level_num}/{draw_line.parent.name}"] = (
                        draw_line.read_text().splitlines()
                    )
        self.assertEqual(
            sorted(recorded.keys()),
            ["block", "level_1/both", "level_2/held", "level_2/ringed"],
        )
        for label, argv in recorded.items():
            for word in argv:
                self.assertFalse(
                    word.startswith("--subcell-bindings=")
                    or word.startswith("--callee-bindings="),
                    f"{label} draw line must not take {word}",
                )
                if not word.startswith("--drawing-bindings="):
                    self.assertNotIn(
                        "_bindings/",
                        word,
                        f"{label} draw line must not read subcell bindings: {word}",
                    )
                    self.assertFalse(
                        word.endswith("_bindings"),
                        f"{label} draw line must not read subcell bindings dir: {word}",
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
        _assert_finishing_origins_resolved(self, db, cells_bytes)
        # Every terminal piece carries non-empty sorted logical endpoints:
        # all 4 touching guard-ring tap bars inside `ringed` share ONE logical
        # tap endpoint while `first` and `second` keep distinct tap endpoints.
        ringed_taps = [
            tp
            for tp in db.terminal_pieces
            if tp.scope == "ringed" and tp.terminal == "tap"
        ]
        self.assertEqual(len(ringed_taps), 4)
        self.assertEqual(
            len({tuple(tp.endpoints) for tp in ringed_taps}),
            1,
            f"subdivided guard-ring tap bars must share one logical endpoint: {ringed_taps}",
        )
        first_taps = {
            tuple(tp.endpoints)
            for tp in db.terminal_pieces
            if tp.scope == "first" and tp.terminal == "tap"
        }
        second_taps = {
            tuple(tp.endpoints)
            for tp in db.terminal_pieces
            if tp.scope == "second" and tp.terminal == "tap"
        }
        self.assertEqual(len(first_taps), 1)
        self.assertEqual(len(second_taps), 1)
        self.assertNotEqual(first_taps, second_taps)
        self.assertTrue(
            any(
                not ep.startswith(("tap:", "dummy:"))
                for tp in db.terminal_pieces
                for ep in tp.endpoints
            ),
            "expected schematic device logical endpoints on MOSFET terminal pieces",
        )
        self.assertTrue(db.site_backings)


if __name__ == "__main__":
    unittest.main()
