# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end test of symbol-only rendering for `.schi.star` blocks and variants."""

from __future__ import annotations

import argparse
import pathlib
import sys
import unittest

from python.runfiles import runfiles

_SCRIPTED_FILES: list[str] = []
_SCRIPTED_LONG_FILES: list[str] = []


def _rlocate(rf: runfiles._Runfiles, path: str) -> pathlib.Path:
    resolved = rf.Rlocation(path)
    assert resolved is not None, f"missing runfile: {path}"
    return pathlib.Path(resolved)


class ScriptRenderTest(unittest.TestCase):
    def test_script_block_and_variant_render_symbol_only(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        png_magic = b"\x89PNG\r\n\x1a\n"
        for stem, paths in (
            ("scripted_sky130A", _SCRIPTED_FILES),
            ("scripted_long_sky130A", _SCRIPTED_LONG_FILES),
        ):
            with self.subTest(stem=stem):
                rendered = sorted(_rlocate(rf, p) for p in paths)
                self.assertEqual(
                    [f"{stem}_symbol.png", f"{stem}_symbol.svg"],
                    [p.name for p in rendered],
                )
                png_path, svg_path = rendered
                png_bytes = png_path.read_bytes()
                self.assertTrue(png_bytes.startswith(png_magic))
                self.assertGreater(len(png_bytes), 500)
                svg_text = svg_path.read_text(encoding="utf-8")
                self.assertIn("<svg", svg_text)
                self.assertIn(">scripted<", svg_text)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--scripted-render-files", nargs="+", required=True)
    parser.add_argument("--scripted-long-render-files", nargs="+", required=True)
    known, rest = parser.parse_known_args()
    _SCRIPTED_FILES.extend(known.scripted_render_files)
    _SCRIPTED_LONG_FILES.extend(known.scripted_long_render_files)
    unittest.main(argv=[sys.argv[0], *rest])
