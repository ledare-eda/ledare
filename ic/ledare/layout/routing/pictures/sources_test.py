"""Finding the pictures in a block's source, and keeping them formatted."""

import tempfile
import unittest
from pathlib import Path

from ic.ledare.layout.routing.pictures import PictureError
from ic.ledare.layout.routing.pictures.formatting import format_files
from ic.ledare.layout.routing.pictures.sources import pictures, rewritten

SOURCE = '''"""A block's pictures."""

from ic.ledare.layout.routing.pictures import parse, stack

TOP = """
x [ a.sd ^ --*  ]
"""

BOTTOM = """
y [ b.sd v --*  ]
"""

OVER = """
x  *-*
"""

OTHER = """
x [ c.sd ^ --*  ]
"""

NOT_A_PICTURE = "a string"


def draw(other: bool) -> None:
    parse(stack(TOP, BOTTOM))
    over = OVER if not other else OTHER
    parse(over, horizontal="m4", vertical="m3")
'''


class PicturesTest(unittest.TestCase):
    def test_constants_parsed_directly_through_stack_or_a_local_name(self) -> None:
        found = {p.name: (p.horizontal, p.vertical) for p in pictures(SOURCE)}
        self.assertEqual(
            found,
            {
                "TOP": ("m2", "m3"),
                "BOTTOM": ("m2", "m3"),
                "OVER": ("m4", "m3"),
                "OTHER": ("m4", "m3"),
            },
        )

    def test_one_picture_has_one_set_of_layer_defaults(self) -> None:
        source = SOURCE + "\n\ndef again() -> None:\n    parse(TOP, horizontal='m4')\n"
        with self.assertRaisesRegex(PictureError, "TOP is parsed with two"):
            pictures(source)

    def test_a_picture_is_rewritten_in_place(self) -> None:
        source = rewritten(SOURCE, {"BOTTOM": "y [  b.sd↓ ━━•  ]\n"})
        self.assertIn('BOTTOM = """\ny [  b.sd↓ ━━•  ]\n"""\n', source)
        self.assertEqual(source.replace(" b.sd↓ ━━•", "b.sd v --*"), SOURCE)


class SourcesTest(unittest.TestCase):
    def test_a_picture_followed_on_its_line_is_rewritten_in_place(self) -> None:
        # ast counts columns in bytes, and the picture's glyphs are several.
        source = 'TOP = """\nx [ a.sd↑ --*  ]"""; AFTER = 1\n'
        self.assertEqual(
            rewritten(source, {"TOP": "x [ a.sd↑ ━━•  ]\n"}),
            'TOP = """\nx [ a.sd↑ ━━•  ]\n"""; AFTER = 1\n',
        )

    def test_layer_defaults_that_arent_literals_are_refused(self) -> None:
        for call in ("parse(TOP, horizontal=UPPER)", "parse(TOP, **LAYERS)"):
            with (
                self.subTest(call),
                self.assertRaisesRegex(PictureError, "layer defaults"),
            ):
                pictures(f'TOP = """\nx  *-*\n"""\n{call}\n')

    def test_annotated_constants_and_text_keywords_are_found(self) -> None:
        found = pictures('TOP: str = """\nx  *-*\n"""\nparse(text=TOP)\n')
        self.assertEqual([p.name for p in found], ["TOP"])
        self.assertFalse(pictures('TOP = """\nx  *-*\n"""\nparameters.parse(TOP)\n'))


class FormatFilesTest(unittest.TestCase):
    def test_a_file_that_doesnt_parse_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "broken_picture.py"
            path.write_text("TOP = (\n")
            reports: list[str] = []
            self.assertEqual(
                format_files([str(path)], check=True, report=reports.append), 1
            )
            self.assertEqual(len(reports), 1)

    def test_check_reports_and_fix_rewrites(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "block_picture.py"
            path.write_text(SOURCE)
            reports: list[str] = []
            self.assertEqual(
                format_files([str(path)], check=True, report=reports.append), 1
            )
            self.assertEqual(len(reports), 4)
            self.assertEqual(format_files([str(path)], check=False), 0)
            self.assertEqual(format_files([str(path)], check=True), 0)
            self.assertIn("x [  a.sd↑ ━━•  ]", path.read_text())
            self.assertIn("x  •┅•", path.read_text())


if __name__ == "__main__":
    unittest.main()
