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

from ledare.circuit import extraction_pb2
from ledare.layout import physical_interface_pb2
from ledare.layout.model import _physical_interface


def _read_rlocation(env_var: str) -> bytes:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(os.environ[env_var])
    assert path is not None, env_var
    return Path(path).read_bytes()


def _region_contains_point(
    region: physical_interface_pb2.CanonicalRegion, x: int, y: int
) -> bool:
    for slab in region.slabs:
        if slab.x0 <= x <= slab.x1:
            for yiv in slab.y_intervals:
                if yiv.y0 <= y <= yiv.y1:
                    return True
    return False


def _region_bounds(
    region: physical_interface_pb2.CanonicalRegion,
) -> tuple[int, int, int, int]:
    xs = [x for slab in region.slabs for x in (slab.x0, slab.x1)]
    ys = [
        y for slab in region.slabs for yiv in slab.y_intervals for y in (yiv.y0, yiv.y1)
    ]
    return (min(xs), min(ys), max(xs), max(ys))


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
        self.assertEqual(list(pin0.pin_shape_ordinals), [0])
        self.assertEqual(list(pin1.pin_shape_ordinals), [1])
        self.assertEqual(len(pin0.representative_points), 1)
        self.assertEqual(len(pin1.representative_points), 1)
        self.assertNotEqual(
            (pin0.representative_points[0].x_nm, pin0.representative_points[0].y_nm),
            (pin1.representative_points[0].x_nm, pin1.representative_points[0].y_nm),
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
        self.assertFalse(db.flattened_subcells)

        # `drawn_nested_kw` has checked interface declarations, verifying the
        # full draw -> merge-bindings -> emit -> validate pipeline end to end.
        iface = physical_interface_pb2.PhysicalInterface.FromString(
            _read_rlocation("NESTED_KW_INTERFACE")
        )
        identity = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
            _read_rlocation("NESTED_KW_IDENTITY")
        )
        self.assertEqual(
            sorted(p.name for p in iface.ports),
            ["inn", "inp", "outn", "outp", "vss"],
        )
        self.assertEqual(identity.pdk, "gf180mcuD")
        self.assertTrue(identity.interface_digest)

        # Verify every expanded subcell level `draw` command line (level 1
        # `outer`, level 2 `pair(side=left)`) and the top block `draw` line
        # never take `--subcell-bindings` / `--callee-bindings` or read any
        # subcell `*_bindings` directory.
        found = runfiles.Create()
        assert found is not None
        manifest_path = found.Rlocation(os.environ["NESTED_KW_DRAWING_LINES"])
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
            ["block", "level_1/outer", "level_2/pair(side=left)"],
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

    def test_l_shaped_forwarded_site_preserves_exact_region_and_interior_point(
        self,
    ) -> None:
        db_bytes = _read_rlocation("FORWARDED_L_BINDINGS")
        cells_bytes = _read_rlocation("FORWARDED_L_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        iface = physical_interface_pb2.PhysicalInterface.FromString(
            _read_rlocation("FORWARDED_L_INTERFACE")
        )
        vss_port = next(p for p in iface.ports if p.name == "vss")
        self.assertEqual(len(vss_port.sites), 1)
        self.assertEqual(len(vss_port.sites[0].region.slabs), 2)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        vss_fwds = [fc for fc in db.forwarded_copies if fc.parent_port == "vss"]
        self.assertEqual(len(vss_fwds), 2)
        for fc in vss_fwds:
            self.assertEqual(fc.instance, "X1")
            self.assertEqual(fc.child_port, "vss")
            bx0, by0, bx1, by1 = _region_bounds(fc.region)
            self.assertEqual(
                (fc.rect.x0, fc.rect.y0, fc.rect.x1, fc.rect.y1),
                (bx0, by0, bx1, by1),
            )

        vss_backings = [sb for sb in db.site_backings if sb.port == "vss"]
        self.assertEqual(len(vss_backings), 1)
        for sb in vss_backings:
            self.assertEqual(sb.layer, "m3")
            self.assertEqual(len(sb.region.slabs), 2)
            self.assertGreaterEqual(len(sb.representative_points), 1)
            for pt in sb.representative_points:
                self.assertTrue(
                    _region_contains_point(sb.region, pt.x_nm, pt.y_nm),
                    f"representative point {(pt.x_nm, pt.y_nm)} outside L-shaped region {sb.region}",
                )
            bx0, by0, bx1, by1 = _region_bounds(sb.region)
            notch_x = bx0 + (bx1 - bx0) // 2
            notch_y = by0 + (by1 - by0) // 2
            self.assertFalse(
                _region_contains_point(sb.region, notch_x, notch_y),
                "expected bounding-box midpoint to lie in empty L-shape notch",
            )
            for pt in sb.representative_points:
                self.assertNotEqual((pt.x_nm, pt.y_nm), (notch_x, notch_y))

        # Mutating a representative point into the empty notch of the L-shaped
        # backing must be rejected by `validate_drawing_bindings`.
        bad = physical_interface_pb2.DrawingBindings()
        bad.CopyFrom(db)
        target_sb = next(sb for sb in bad.site_backings if sb.port == "vss")
        bx0, by0, bx1, by1 = _region_bounds(target_sb.region)
        target_sb.representative_points[0].x_nm = bx0 + (bx1 - bx0) // 2
        target_sb.representative_points[0].y_nm = by0 + (by1 - by0) // 2
        with self.assertRaisesRegex(ValueError, "outside site backing region"):
            _physical_interface.validate_drawing_bindings(
                bad.SerializeToString(), cells_bytes
            )

    def test_private_subcell_preserves_named_forwarded_sites_and_regions(
        self,
    ) -> None:
        db_bytes = _read_rlocation("PAIRED_WRAPPED_BINDINGS")
        cells_bytes = _read_rlocation("PAIRED_WRAPPED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        self.assertFalse(db.flattened_subcells)

        vss_backings = [sb for sb in db.site_backings if sb.port == "vss"]
        self.assertEqual(
            [sb.site_key for sb in vss_backings],
            ["x1_north", "x1_south", "x2_north", "x2_south"],
        )
        by_key = {sb.site_key: sb for sb in vss_backings}
        for key, sb in by_key.items():
            self.assertEqual(sb.layer, "m3")
            self.assertEqual(len(sb.region.slabs), 1)
            bx0, by0, bx1, by1 = _region_bounds(sb.region)
            expected_height = 1645 if key.endswith("_north") else 960
            self.assertEqual(by1 - by0, expected_height)
            self.assertEqual(bx1 - bx0, 280)
            self.assertEqual(len(sb.representative_points), 1)
            pt = sb.representative_points[0]
            self.assertEqual(pt.layer, "m3")
            self.assertTrue(_region_contains_point(sb.region, pt.x_nm, pt.y_nm))

        # Verify mirrored pairs have distinct transformed coordinates.
        self.assertNotEqual(
            by_key["x1_north"].representative_points[0].x_nm,
            by_key["x2_north"].representative_points[0].x_nm,
        )
        self.assertEqual(
            by_key["x1_north"].representative_points[0].y_nm,
            by_key["x2_north"].representative_points[0].y_nm,
        )
        self.assertEqual(
            by_key["x1_south"].representative_points[0].y_nm,
            by_key["x2_south"].representative_points[0].y_nm,
        )
        # Flattening the private subcell must preserve the direct schematic
        # child origins `(X1|X2, vss, north|south)` on `forwarded_copies`.
        vss_fwds = sorted(
            (fc.instance, fc.child_port, fc.child_site_key)
            for fc in db.forwarded_copies
            if fc.parent_port == "vss"
        )
        self.assertEqual(
            vss_fwds,
            [
                ("X1", "vss", "north"),
                ("X1", "vss", "south"),
                ("X2", "vss", "north"),
                ("X2", "vss", "south"),
            ],
        )

    def test_authored_pin_1_site_key_never_collides_with_unnamed_pin(self) -> None:
        db_bytes = _read_rlocation("STACKED_PIN1_BINDINGS")
        cells_bytes = _read_rlocation("STACKED_PIN1_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        q_backings = [sb for sb in db.site_backings if sb.port == "q"]
        self.assertEqual(len(q_backings), 2)
        by_key = {sb.site_key: sb for sb in q_backings}
        self.assertIn("pin_1", by_key)
        self.assertEqual(list(by_key["pin_1"].pin_indices), [4])
        self.assertEqual(list(by_key["pin_1"].pin_shape_ordinals), [0])

        other_keys = [k for k in by_key if k != "pin_1"]
        self.assertEqual(len(other_keys), 1)
        other = by_key[other_keys[0]]
        self.assertEqual(list(other.pin_indices), [5])
        self.assertEqual(list(other.pin_shape_ordinals), [1])
        self.assertTrue(
            set(by_key["pin_1"].shape_indices).isdisjoint(set(other.shape_indices))
        )
        self.assertEqual(len(by_key["pin_1"].representative_points), 1)
        self.assertEqual(len(other.representative_points), 1)
        self.assertNotEqual(
            (
                by_key["pin_1"].representative_points[0].x_nm,
                by_key["pin_1"].representative_points[0].y_nm,
            ),
            (
                other.representative_points[0].x_nm,
                other.representative_points[0].y_nm,
            ),
        )

    def test_turned_subcell_preserves_transformed_representative_point_parity(
        self,
    ) -> None:
        db_bytes = _read_rlocation("TURNED_BINDINGS")
        cells_bytes = _read_rlocation("TURNED_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        outn_backings = [sb for sb in db.site_backings if sb.port == "outn"]
        self.assertEqual(len(outn_backings), 1)
        self.assertEqual(outn_backings[0].site_key, "")
        self.assertEqual(list(outn_backings[0].pin_shape_ordinals), [0])
        self.assertEqual(len(outn_backings[0].representative_points), 1)
        pt = outn_backings[0].representative_points[0]
        # Under 180-degree rotation + (0, 3645) translation on the odd-height
        # `outn` pin, transforming child-local (-2400, 587) gives (2400, 3058)
        # rather than the recomputed parent midpoint (2400, 3057).
        self.assertEqual(pt.layer, "m3")
        self.assertEqual((pt.x_nm, pt.y_nm), (2400, 3058))

    def test_sky130_native_stacked_via_pads_share_cut_identities(self) -> None:
        db_bytes = _read_rlocation("DRAWN_SKY130_BINDINGS")
        cells_bytes = _read_rlocation("DRAWN_SKY130_CELLS")
        _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

        db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
        cuts_by_via: dict[str, set[str]] = {}
        for lo in db.layer_ownership:
            if lo.is_via_cut:
                cuts_by_via.setdefault(lo.via_name, set()).add(lo.layer)

        # Every via pad (including Sky130 native `li` pads bridging `contact`
        # and `mcon`) must share its `via_name` with its cuts.
        native_pads = [
            lo
            for lo in db.layer_ownership
            if lo.is_via_pad and lo.via_name.startswith("native:")
        ]
        self.assertTrue(native_pads)
        for pad in native_pads:
            self.assertIn(pad.via_name, cuts_by_via)

        # On `outn`, the stacked `li` pad shares its exact stack-specific
        # `via_name` with both its `contact` and `mcon` cuts, and distinct
        # native stacks on `pair` have distinct `via_name`s.
        outn_li_pads = [
            lo for lo in native_pads if lo.net == "outn" and lo.layer == "li"
        ]
        self.assertTrue(outn_li_pads)
        for pad in outn_li_pads:
            self.assertEqual(cuts_by_via[pad.via_name], {"contact", "mcon"})
        pair_stack_names = {
            lo.via_name for lo in native_pads if lo.via_name.startswith("native:pair:")
        }
        self.assertGreaterEqual(len(pair_stack_names), 2)

    def test_checked_leaves_bind_authored_l_and_named_sites_to_backings(
        self,
    ) -> None:
        # Checked L-shaped leaf binds exact 2-slab L region and interior point
        # (never the bounding-box midpoint (4055, 1842) in the empty notch).
        l_db_bytes = _read_rlocation("CHECKED_L_BINDINGS")
        l_cells_bytes = _read_rlocation("CHECKED_L_CELLS")
        _physical_interface.validate_drawing_bindings(l_db_bytes, l_cells_bytes)

        l_db = physical_interface_pb2.DrawingBindings.FromString(l_db_bytes)
        l_vss = [sb for sb in l_db.site_backings if sb.port == "vss"]
        self.assertEqual(len(l_vss), 1)
        self.assertEqual(l_vss[0].site_key, "")
        self.assertEqual(l_vss[0].layer, "m3")
        self.assertEqual(len(l_vss[0].region.slabs), 2)
        self.assertEqual(list(l_vss[0].pin_shape_ordinals), [0])
        self.assertEqual(len(l_vss[0].representative_points), 1)
        l_pt = l_vss[0].representative_points[0]
        self.assertNotEqual((l_pt.x_nm, l_pt.y_nm), (4055, 1842))
        self.assertTrue(_region_contains_point(l_vss[0].region, l_pt.x_nm, l_pt.y_nm))

        # Checked two-site leaf binds distinct `north` and `south` SiteBackings
        # with exact regions and geometric interior representative points.
        two_db_bytes = _read_rlocation("CHECKED_TWO_SITE_BINDINGS")
        two_cells_bytes = _read_rlocation("CHECKED_TWO_SITE_CELLS")
        _physical_interface.validate_drawing_bindings(two_db_bytes, two_cells_bytes)

        two_db = physical_interface_pb2.DrawingBindings.FromString(two_db_bytes)
        two_vss = [sb for sb in two_db.site_backings if sb.port == "vss"]
        self.assertEqual([sb.site_key for sb in two_vss], ["north", "south"])
        by_key = {sb.site_key: sb for sb in two_vss}
        for key, sb in by_key.items():
            self.assertEqual(sb.layer, "m3")
            self.assertEqual(list(sb.pin_indices), [4])
            self.assertEqual(list(sb.pin_shape_ordinals), [0])
            self.assertEqual(len(sb.representative_points), 1)
            pt = sb.representative_points[0]
            self.assertNotEqual((pt.x_nm, pt.y_nm), (4055, 1842))
            self.assertTrue(_region_contains_point(sb.region, pt.x_nm, pt.y_nm))
            bx0, by0, bx1, by1 = _region_bounds(sb.region)
            expected_y = (2000, 3645) if key == "north" else (40, 1000)
            self.assertEqual((by0, by1), expected_y)
            self.assertEqual((bx0, bx1), (3915, 4195))

    def test_site_backing_pin_shape_ordinals_join_actual_extraction_points(
        self,
    ) -> None:
        # `forwarded_l_child` places `checked_drawn_l` as `X1` and copies its
        # L-shaped `vss` site without routing to it. `pin_shape_ordinals` on
        # `checked_drawn_l`'s `SiteBacking` joins directly to `X1.vss`'s
        # `Extraction.Pin.points[*].shape` without introducing an extraction
        # dependency into drawing or misrepresenting geometric representatives
        # as electrical extraction points.
        forwarded_l_ext = extraction_pb2.Extraction.FromString(
            _read_rlocation("FORWARDED_L_EXTRACTION")
        )
        x1_vss = next(
            p for p in forwarded_l_ext.pins if p.instance == "X1" and p.pin == "vss"
        )
        self.assertTrue(x1_vss.points)

        l_db = physical_interface_pb2.DrawingBindings.FromString(
            _read_rlocation("CHECKED_L_BINDINGS")
        )
        l_vss_sb = next(sb for sb in l_db.site_backings if sb.port == "vss")
        self.assertEqual(list(l_vss_sb.pin_shape_ordinals), [0])
        # Actual Magic extraction points on X1.vss join via `pin_shape_ordinals`.
        matched_ext_pts = [
            pt for pt in x1_vss.points if pt.shape in set(l_vss_sb.pin_shape_ordinals)
        ]
        self.assertEqual(len(matched_ext_pts), len(x1_vss.points))
        for ext_pt in matched_ext_pts:
            self.assertTrue(ext_pt.nodes)
        # Geometric `SitePoint` carries no fabricated electrical weight field.
        self.assertFalse(hasattr(l_vss_sb.representative_points[0], "weight"))

    def test_g13_widening_strips_preserve_originating_forwarded_conductor(
        self,
    ) -> None:
        # In `paired` (and flattened through private subcell `inner` in
        # `paired_wrapped`), G13 widening strips on forwarded `X1.vss` and
        # `X2.vss` copies must preserve distinct originating `shape_index`,
        # `contribution_id`, and `owner_id` rather than collapsing under a
        # generic `"relaxed_line_width"` owner.
        for (
            label,
            bindings_env,
            cells_env,
            expected_suffixes,
            expected_copy_count,
        ) in [
            ("paired", "PAIRED_BINDINGS", "PAIRED_CELLS", {"X1.vss", "X2.vss"}, 2),
            (
                "paired_wrapped",
                "PAIRED_WRAPPED_BINDINGS",
                "PAIRED_WRAPPED_CELLS",
                {"X1.vss", "X2.vss"},
                4,
            ),
        ]:
            db_bytes = _read_rlocation(bindings_env)
            cells_bytes = _read_rlocation(cells_env)
            _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

            db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
            contrib_by_id = {c.contribution_id: c for c in db.run_contributions}
            fwd_vss_contribs = {
                c.shape_index: c
                for c in db.run_contributions
                if c.net == "vss"
                and c.kind == physical_interface_pb2.CONTRIBUTION_FORWARDED_COPY
                and any(c.run_id.endswith(sfx) for sfx in expected_suffixes)
            }
            self.assertGreaterEqual(
                len(fwd_vss_contribs),
                2,
                f"{label}: expected forwarded X1.vss and X2.vss copies",
            )

            vss_widening = [
                fp
                for fp in db.finishing_provenance
                if fp.net == "vss" and fp.reason == "relaxed_line_width"
            ]
            self.assertTrue(
                vss_widening, f"{label}: expected G13 widening strips on vss"
            )
            seen_fwd_origin_shapes: set[int] = set()
            seen_fwd_origin_cids: set[str] = set()
            seen_fwd_owners: set[str] = set()
            rc_by_shape = {c.shape_index: c for c in db.run_contributions}
            lo_by_shape = {o.shape_index: o for o in db.layer_ownership}
            for fp in vss_widening:
                self.assertTrue(
                    fp.HasField("origin_shape_index"),
                    f"{label}: widening strip {fp.shape_index} missing origin_shape_index",
                )
                self.assertTrue(fp.origin_contribution_id)
                self.assertIn(fp.origin_contribution_id, contrib_by_id)
                orig_contrib = contrib_by_id[fp.origin_contribution_id]
                self.assertEqual(orig_contrib.shape_index, fp.origin_shape_index)
                self.assertNotEqual(fp.owner_id, "relaxed_line_width")
                expected_owner = (
                    orig_contrib.run_id or lo_by_shape[fp.origin_shape_index].owner_id
                )
                self.assertEqual(fp.owner_id, expected_owner)
                self.assertEqual(rc_by_shape[fp.shape_index].run_id, fp.owner_id)
                self.assertEqual(lo_by_shape[fp.shape_index].owner_id, fp.owner_id)
                if fp.origin_shape_index in fwd_vss_contribs:
                    seen_fwd_origin_shapes.add(fp.origin_shape_index)
                    seen_fwd_origin_cids.add(fp.origin_contribution_id)
                    seen_fwd_owners.add(fp.owner_id)
            self.assertEqual(
                len(seen_fwd_origin_shapes),
                expected_copy_count,
                f"{label}: widening strips must reference every distinct forwarded vss copy",
            )
            self.assertEqual(len(seen_fwd_origin_cids), expected_copy_count)
            self.assertEqual(len(seen_fwd_owners), 2)
            self.assertEqual(
                {o.rsplit("/", 1)[-1] for o in seen_fwd_owners},
                expected_suffixes,
            )

    def test_multi_segment_runs_preserve_ordered_segment_handles_through_flattening(
        self,
    ) -> None:
        for label, bindings_env, cells_env, prefix in [
            ("paired", "PAIRED_BINDINGS", "PAIRED_CELLS", ""),
            (
                "paired_wrapped",
                "PAIRED_WRAPPED_BINDINGS",
                "PAIRED_WRAPPED_CELLS",
                "inner/",
            ),
        ]:
            db_bytes = _read_rlocation(bindings_env)
            cells_bytes = _read_rlocation(cells_env)
            _physical_interface.validate_drawing_bindings(db_bytes, cells_bytes)

            db = physical_interface_pb2.DrawingBindings.FromString(db_bytes)
            by_run = {
                c.run_id: list(c.segment_handles)
                for c in db.run_contributions
                if c.kind == physical_interface_pb2.CONTRIBUTION_WIRE
                and c.segment_handles
            }
            for net in ("in", "out"):
                run_id = f"{prefix}{net}_link0"
                self.assertIn(
                    run_id,
                    by_run,
                    f"{label}: missing multi-segment run {run_id!r}",
                )
                self.assertEqual(
                    by_run[run_id],
                    [
                        f"{prefix}{net}_link0",
                        f"{prefix}{net}_across",
                        f"{prefix}{net}_side.{net}_link0",
                    ],
                    f"{label}: run {run_id!r} must preserve ordered contributing segments",
                )
            self.assertEqual(
                by_run[f"{prefix}vss_across"],
                [f"{prefix}vss_across"],
            )


if __name__ == "__main__":
    unittest.main()
