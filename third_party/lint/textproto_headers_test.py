# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The mandatory textproto header and diagnostics for missing metadata."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from third_party.lint import textproto_headers

_HEADER = ["# proto-file: test/example.proto", "# proto-message: test.Example"]


class TextprotoHeadersTest(unittest.TestCase):
    def test_header(self) -> None:
        self.assertEqual(textproto_headers.problems(_HEADER), [])

    def test_spdx_header(self) -> None:
        notice = [
            "# SPDX-FileCopyrightText: Lumiary AB",
            "# SPDX-License-Identifier: GPL-3.0-only",
            "",
        ]
        self.assertEqual(textproto_headers.problems([*notice, *_HEADER]), [])
        self.assertEqual(
            [line for line, _ in textproto_headers.problems([*notice, _HEADER[0]])],
            [5],
        )

    def test_missing_or_misplaced_header(self) -> None:
        for lines in [[], ["value: 1"], ["", *_HEADER], list(reversed(_HEADER))]:
            with self.subTest(lines=lines):
                self.assertEqual(
                    [line for line, _ in textproto_headers.problems(lines)], [1, 2]
                )

    def test_invalid_file(self) -> None:
        for name in [
            "",
            "example",
            "/example.proto",
            "../example.proto",
            "a/../b.proto",
        ]:
            with self.subTest(name=name):
                self.assertEqual(
                    [
                        line
                        for line, _ in textproto_headers.problems(
                            [f"# proto-file: {name}", _HEADER[1]]
                        )
                    ],
                    [1],
                )

    def test_invalid_message(self) -> None:
        for name in [
            "",
            ".test.Example",
            "test.",
            "test..Example",
            "test.1Example",
            "test.Examplé",
        ]:
            with self.subTest(name=name):
                self.assertEqual(
                    [
                        line
                        for line, _ in textproto_headers.problems(
                            [_HEADER[0], f"# proto-message: {name}"]
                        )
                    ],
                    [2],
                )

    def test_reports_every_file_and_line(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            good = root / "good.txtpb"
            good.write_text("\n".join(_HEADER) + "\n")
            bad = root / "bad.txtpb"
            bad.write_text("value: 1\n")
            other = root / "other.txtpb"
            other.write_text(_HEADER[0] + "\n")
            out = root / "report"
            options = ["--out", str(out), "--source-root", str(root)]
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors):
                result = textproto_headers.main(
                    [*options, str(good), str(bad), str(other)]
                )
            self.assertEqual(result, 1)
            self.assertEqual(out.read_text(), errors.getvalue())
            self.assertIn("bad.txtpb:1:", errors.getvalue())
            self.assertIn("bad.txtpb:2:", errors.getvalue())
            self.assertIn("other.txtpb:2:", errors.getvalue())
            self.assertNotIn("good.txtpb", errors.getvalue())
            self.assertEqual(textproto_headers.main([*options, str(good)]), 0)
            self.assertEqual(out.read_text(), "")


if __name__ == "__main__":
    unittest.main()
