"""The edit command line, on a block's source in a file of its own."""

import contextlib
import io
import tempfile
import textwrap
import unittest
from pathlib import Path

from ic.ledare.layout.routing.pictures import edit
from ic.ledare.layout.routing.pictures.editing import (
    insert_columns,
    move_column,
    swap_columns,
)
from ic.ledare.layout.routing.pictures.picture import overlay, parse, stack
from ic.ledare.layout.routing.pictures.sources import pictures

ROUTING = """
                  A
top  [  x.sd↑ ━━━━•      ]  # a row
                  ║
       y.sd↓ ━━━━━║━━━•
                  ║   ║
                  ╚═══╝
bot  [ ───── vss ─────── ]
"""

# Two output columns, each with its feed and a port beside it.
OUTPUTS = """
            C  D
c   @c ━━━━━•  ║
            ║  ║
d   @d ━━━━━║━━•
            ║  ║
            ║@ ║@
"""

SOURCE = f'''"""A block's picture."""

from ic.ledare.layout.routing.pictures import Picture, parse

ROUTING = """{ROUTING}"""


def routing() -> Picture:
    return parse(ROUTING)
'''

LOWER = """
                  A
low  [  z.sd↑ ━━━━•      ]
"""

LIFT = """
top   *┅┅┅•
"""

# A second overlay, drawn over ROUTING and LIFT: an m5 run between two vias
# right of the row's via, over its blank cells.
LIFT2 = """
top                   *┄┄*
"""

LAYERED = f'''"""A block's pictures: two stacked, and an overlay."""

from ic.ledare.layout.routing.pictures import Picture, overlay, parse, stack

ROUTING = """{ROUTING}"""

LOWER = """{LOWER}"""

LIFT = """{LIFT}"""


def routing() -> Picture:
    return overlay(parse(stack(ROUTING, LOWER)), parse(LIFT, horizontal="m4"))
'''

TWO_OVERLAYS = f'''"""A block's picture with two overlays, one over the other."""

from ic.ledare.layout.routing.pictures import Picture, overlay, parse

ROUTING = """{ROUTING}"""

LIFT = """{LIFT}"""

LIFT2 = """{LIFT2}"""


def routing() -> Picture:
    return overlay(
        overlay(parse(ROUTING), parse(LIFT, horizontal="m4")),
        parse(LIFT2, horizontal="m5"),
    )
'''


class EditTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.file = Path(directory.name) / "block_picture.py"
        self.file.write_text(SOURCE)

    def run_edit(self, *argv: str) -> tuple[int, str, str]:
        """The exit status, and what it printed and printed as errors."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            status = edit.main(list(argv))
        return status, out.getvalue(), err.getvalue()

    def test_check_reports_each_picture(self) -> None:
        status, out, _ = self.run_edit("check", str(self.file))
        self.assertEqual((status, out), (0, f"{self.file}: ROUTING: reads, kept\n"))
        self.file.write_text(SOURCE.replace("━━━━•", "----*"))
        status, out, _ = self.run_edit("check", str(self.file))
        self.assertEqual(status, 0)
        self.assertIn("ROUTING: reads, not kept; run bazel run //:format", out)
        # A run that ends at nothing.
        self.file.write_text(SOURCE.replace("━━━━•", "━━━━ "))
        status, out, _ = self.run_edit("check", str(self.file))
        self.assertEqual(status, 1)
        self.assertIn(f"{self.file}: ROUTING: line 1, column 18:", out)

    def test_check_reports_a_header_over_an_empty_column(self) -> None:
        self.file.write_text(SOURCE.replace("                  A", "A".rjust(40)))
        status, out, _ = self.run_edit("check", str(self.file))
        self.assertEqual(status, 1)
        self.assertIn(
            f"{self.file}: ROUTING: header column A, column 40: no line draws "
            "in this column; move the header letter over its drawing, or remove it",
            out,
        )

    def test_ruler_prints_the_picture_with_its_positions(self) -> None:
        status, out, _ = self.run_edit("ruler", str(self.file))
        self.assertEqual((status, out), (0, parse(ROUTING).ruled()))
        status, out, _ = self.run_edit("ruler", str(self.file), "ROUTING", "15-22")
        self.assertEqual((status, out), (0, parse(ROUTING).ruled((15, 22))))

    def test_ruler_draws_an_overlay_over_its_base(self) -> None:
        # Each constant with its own layer defaults; the overlay's line under
        # top's, then where it covers x.sd↑.
        self.file.write_text(LAYERED)
        status, out, err = self.run_edit(
            "ruler", str(self.file), "ROUTING", "--over", "LIFT"
        )
        picture = overlay(parse(ROUTING), parse(LIFT, horizontal="m4"))
        self.assertEqual(
            (status, out, err),
            (
                0,
                picture.ruled()
                + "Where an overlay covers the picture below:\n"
                + "  L1C9–11  an m4 run and a via pass over x.sd↑, without connecting\n",
                "",
            ),
        )
        self.assertIn("\nm4  top   •┅┅┅•\n", out)
        status, out, _ = self.run_edit(
            "ruler", str(self.file), "ROUTING", "--over", "LIFT", "15-22"
        )
        self.assertEqual(status, 0)
        self.assertTrue(out.startswith(picture.ruled((15, 22))), out)
        # Several names are stacked, as stack() does, under the overlay.
        status, out, _ = self.run_edit("ruler", str(self.file), "ROUTING", "LOWER")
        self.assertEqual((status, out), (0, parse(stack(ROUTING, LOWER)).ruled()))
        # Constants parsed with other layer defaults aren't stacked.
        status, _, err = self.run_edit("ruler", str(self.file), "ROUTING", "LIFT")
        self.assertEqual(status, 1)
        self.assertIn("different layer defaults", err)
        # --over without a picture, or with a flag for one, prints the usage.
        for over in (
            ("--over",),
            ("--over", "--over", "LIFT"),
        ):
            with self.subTest(over=over):
                status, out, err = self.run_edit(
                    "ruler", str(self.file), "ROUTING", *over
                )
                self.assertEqual((status, out), (2, ""))
                self.assertIn("ruler FILE [NAME...] [--over TOP]...", err)

    def test_ruler_draws_overlays_over_each_other_in_order(self) -> None:
        # Each --over over those before it, as the block composes them, each
        # with its own layer defaults.
        self.file.write_text(TWO_OVERLAYS)
        status, out, err = self.run_edit(
            "ruler", str(self.file), "ROUTING", "--over", "LIFT", "--over", "LIFT2"
        )
        picture = overlay(
            overlay(parse(ROUTING), parse(LIFT, horizontal="m4")),
            parse(LIFT2, horizontal="m5"),
        )
        self.assertEqual((status, err), (0, ""))
        self.assertTrue(out.startswith(picture.ruled()), out)
        self.assertIn("\nm4  top   •┅┅┅•\n", out)
        self.assertIn("\nm5  top                   •┄┄•\n", out)

    def test_an_edit_writes_the_picture_back(self) -> None:
        status, out, _ = self.run_edit(
            "insert-columns", str(self.file), "ROUTING", "A", "2"
        )
        self.assertEqual(status, 0, out)
        self.assertEqual(out, f"{self.file}: ROUTING: insert-columns at A, 2\n")
        edited = insert_columns(ROUTING, "A", 2)
        self.assertEqual(self.file.read_text(), SOURCE.replace(ROUTING, "\n" + edited))
        (picture,) = pictures(self.file.read_text())
        self.assertTrue(picture.kept)

    def test_a_refused_edit_leaves_the_file(self) -> None:
        # Line 3 holds y.sd's label, which can't be deleted.
        status, _, err = self.run_edit("delete-lines", str(self.file), "ROUTING", "3")
        self.assertEqual(status, 1)
        self.assertTrue(err.startswith(f"{self.file}: "), err)
        self.assertEqual(self.file.read_text(), SOURCE)
        for argv in (
            ("insert-lines", "ROUTING", "A"),
            ("insert-columns", "PICTURE", "A"),
        ):
            with self.subTest(argv=argv):
                status, _, _ = self.run_edit(argv[0], str(self.file), *argv[1:])
                self.assertEqual(status, 1)
                self.assertEqual(self.file.read_text(), SOURCE)

    def test_too_few_arguments_print_the_usage(self) -> None:
        status, _, err = self.run_edit("insert-columns", str(self.file))
        self.assertEqual(status, 2)
        self.assertIn(textwrap.dedent(edit.__doc__ or "").strip()[:40], err)
        status, _, err = self.run_edit("swap-columns", str(self.file), "ROUTING", "A")
        self.assertEqual(status, 2)
        self.assertIn("move-column FILE NAME COLUMN BEFORE", err)

    def test_columns_are_moved_and_swapped(self) -> None:
        source = SOURCE.replace(ROUTING, OUTPUTS)
        self.file.write_text(source)
        status, out, _ = self.run_edit(
            "swap-columns", str(self.file), "ROUTING", "C", "D"
        )
        self.assertEqual(status, 0, out)
        self.assertEqual(out, f"{self.file}: ROUTING: swap-columns C and D\n")
        swapped = swap_columns(OUTPUTS, "C", "D")
        self.assertEqual(self.file.read_text(), source.replace(OUTPUTS, "\n" + swapped))
        self.file.write_text(source)
        status, out, _ = self.run_edit(
            "move-column", str(self.file), "ROUTING", "13", "10"
        )
        self.assertEqual(out, f"{self.file}: ROUTING: move-column 13 before 10\n")
        moved = move_column(OUTPUTS, "C", 10)
        self.assertEqual(self.file.read_text(), source.replace(OUTPUTS, "\n" + moved))
        # Past D's via, C would no longer cross D's feed: refused, and the
        # file is left as it was.
        status, _, err = self.run_edit(
            "move-column", str(self.file), "ROUTING", "C", "18"
        )
        self.assertEqual(status, 1)
        self.assertIn("would pass the via at column 16", err)
        self.assertEqual(self.file.read_text(), source.replace(OUTPUTS, "\n" + moved))


if __name__ == "__main__":
    unittest.main()
