# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""drawer_lines.py's reading of the children's cells that a build's line
gives (`children_given`), as stick_layout.py's `children_of` read them and
the drawing program reads them (draw_inputs.rs, `children_of`): a valid
child's cells, of the module that its Library's top names, from its
target's layout; a target that holds a bar cut at the last; and an
argument of no target or no path, and cells that hold a subcell's cell,
refused in its words (commit 6597fdc5c)."""

from __future__ import annotations

import re
import tempfile
import unittest
from pathlib import Path

from ledare.layout import cell_pb2
from ledare.layout.drawer_lines import children_given, normal


class ChildrenGivenTest(unittest.TestCase):
    def setUp(self) -> None:
        self.work = Path(tempfile.mkdtemp())

    def library(self, top: str, subcell: bool = False) -> Path:
        """A child's cells, a Library of one cell, `top`, flagged as a
        subcell's where `subcell` is, written to a file of its own."""
        library = cell_pb2.Library(top=top, pdk="gf180mcuD")
        cell = library.cells.add(name=top)
        if subcell:
            cell.geometry.subcell = True
        path = self.work / f"{top}.binpb"
        path.write_bytes(library.SerializeToString())
        return path

    def test_a_valid_childs_cells_are_given_from_its_targets_layout(self) -> None:
        path = self.library("child")
        (given,) = children_given(["--rows=r", f"--child-cells=//a:child|{path}"])
        self.assertEqual(given.source, "//a:child's layout")
        self.assertEqual(given.library.top, "child")

    def test_a_target_that_holds_a_bar_is_cut_at_the_last(self) -> None:
        path = self.library("child")
        (given,) = children_given([f"--child-cells=//a:b|c|{path}"])
        self.assertEqual(given.source, "//a:b|c's layout")

    def test_an_argument_of_no_target_or_no_path_is_refused(self) -> None:
        for argument in ("cells.binpb", "|cells.binpb", "//a:child|"):
            with (
                self.subTest(argument),
                self.assertRaisesRegex(
                    ValueError,
                    re.escape(
                        f"--child-cells={argument}: give a child's target and its "
                        "cells, <target>|<path>"
                    ),
                ),
            ):
                children_given([f"--child-cells={argument}"])

    def test_cells_that_hold_a_subcells_cell_are_refused(self) -> None:
        path = self.library("held", subcell=True)
        with self.assertRaisesRegex(
            ValueError,
            re.escape(
                f"--child-cells=//a:child|{path}: its cells hold a subcell's cell, "
                "held, which a child's own layout flattens: give the cells that the "
                "child's layout drew"
            ),
        ):
            children_given([f"--child-cells=//a:child|{path}"])

    def test_child_binding_legacy_attaches_field_and_target_including_pipes(
        self,
    ) -> None:
        path = self.library("child")
        (given,) = children_given(
            [
                f"--child-cells=//a:b|c|{path}",
                "--child-binding=legacy|drawn|//a:b|c",
            ]
        )
        self.assertEqual(given.field, "drawn")
        self.assertEqual(given.target_label, "//a:b|c")
        self.assertIsNone(given.physical_interface)
        self.assertIsNone(given.expected_identity)
        with self.assertRaisesRegex(ValueError, "--child-binding"):
            children_given(
                [
                    f"--child-cells=//a:child|{path}",
                    "--child-binding=drawn|//a:child",
                ]
            )
        with self.assertRaisesRegex(ValueError, "--child-binding"):
            children_given(
                [
                    f"--child-cells=//a:child|{path}",
                    "--child-binding=checked||iface.binpb|expected.binpb|",
                ]
            )

    def test_normal_normalizes_checked_child_binding_paths(self) -> None:
        built = [
            "draw",
            "--child-cells=@@//pkg:child|bazel-out/bin/pkg/child_cells.binpb",
            "--child-binding=checked|drawn|runfiles/pkg/iface.binpb|runfiles/pkg/id.binpb|@@//pkg:child|extra",
            "--child-binding=legacy|aux|//a:b|c",
        ]
        in_process = [
            "draw",
            "--child-cells=@@//pkg:child|/tmp/work/child_0.binpb",
            "--child-binding=checked|drawn|/tmp/work/child_0_interface.binpb|/tmp/work/child_0_expected_identity.binpb|@@//pkg:child|extra",
            "--child-binding=legacy|aux|//a:b|c",
        ]
        self.assertEqual(normal(built), normal(in_process))
        self.assertEqual(
            normal(built),
            [
                "draw",
                "--child-cells=@@//pkg:child",
                "--child-binding=checked|drawn|<interface>|<identity>|@@//pkg:child|extra",
                "--child-binding=legacy|aux|//a:b|c",
            ],
        )

    def test_normal_normalizes_drawing_and_subcell_bindings_flags(self) -> None:
        built = [
            "draw",
            "--subcell-bindings=bazel-out/bin/pkg/level_1_bindings",
            "--drawing-bindings=bazel-out/bin/pkg/block_drawing_bindings.binpb",
            "--callee-bindings=inner|bazel-out/bin/pkg/level_2_bindings/inner/drawing_bindings.binpb",
            "--callee-bindings=pair(side=left)|bazel-out/bin/pkg/level_2_bindings/pair(side=left)/drawing_bindings.binpb",
        ]
        in_process = [
            "draw",
            "--subcell-bindings=/tmp/work/level_1_bindings",
            "--drawing-bindings=/tmp/work/drawn/drawing_bindings.binpb",
            "--callee-bindings=inner|/tmp/work/level_2_bindings/inner/drawing_bindings.binpb",
            "--callee-bindings=pair(side=left)|/tmp/work/level_2_bindings/pair(side=left)/drawing_bindings.binpb",
        ]
        self.assertEqual(normal(built), normal(in_process))
        self.assertEqual(
            normal(built),
            [
                "draw",
                "--subcell-bindings",
                "--drawing-bindings",
                "--callee-bindings=inner",
                "--callee-bindings=pair(side=left)",
            ],
        )


if __name__ == "__main__":
    unittest.main()
