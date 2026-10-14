from __future__ import annotations

import struct
import tempfile
import unittest
from pathlib import Path

import gdstk

from ic.ledare.layout import render

_PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def _png_size(path: Path) -> tuple[int, int]:
    data = path.read_bytes()
    if not data.startswith(_PNG_SIGNATURE):
        raise AssertionError(f"{path} is not a PNG")
    # The IHDR chunk comes first: length, type, then width and height.
    width, height = struct.unpack(">II", data[16:24])
    return width, height


class RenderTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.dir = Path(directory.name)
        # A 4 x 2 um metal 1 rectangle (SKY130's 68/20) in "top", and a
        # 1 x 1 um one in "other".
        library = gdstk.Library(unit=1e-6, precision=1e-9)
        top = library.new_cell("top")
        top.add(gdstk.rectangle((0, 0), (4, 2), layer=68, datatype=20))
        other = library.new_cell("other")
        other.add(gdstk.rectangle((0, 0), (1, 1), layer=68, datatype=20))
        self.gds = self.dir / "layout.gds"
        library.write_gds(self.gds)

    def _render(self, *args: str) -> Path:
        out = self.dir / "images" / "layout.png"
        argv = [f"--gds={self.gds}", "--pdk=sky130A", f"--out={out}", *args]
        self.assertEqual(render.main(argv), 0)
        return out

    def test_image_has_the_layout_s_aspect_ratio(self) -> None:
        self.assertEqual(
            _png_size(self._render("--size=400", "--cell=top")), (400, 200)
        )

    def test_window_is_shown_exactly(self) -> None:
        out = self._render("--size=300", "--cell=top", "--window=0,0,1,3")
        self.assertEqual(_png_size(out), (100, 300))

    def test_cell(self) -> None:
        self.assertEqual(_png_size(self._render("--size=50", "--cell=other")), (50, 50))

    def test_missing_cell(self) -> None:
        with self.assertRaisesRegex(ValueError, "no cell 'missing'.*other, top"):
            self._render("--cell=missing")

    def test_several_top_cells(self) -> None:
        with self.assertRaisesRegex(ValueError, r"2 top cells \(other, top\)"):
            self._render()

    def test_bad_size(self) -> None:
        with self.assertRaises(SystemExit):
            self._render("--cell=top", "--size=0")


if __name__ == "__main__":
    unittest.main()
