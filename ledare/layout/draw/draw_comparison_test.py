"""draw_comparison.py's reading of an execution log: the `draw` steps of its
spawns, read a part at a time, each spawn whole however the parts cut it."""

from __future__ import annotations

import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from typing import cast

from ledare.layout.draw import draw_comparison

# A subcell's drawing, as a level's action runs it, its words after the
# program's.
_DRAWN = ["--part=p.binpb", "--placed=s.binpb"]


def _spawn(arguments: list[str], inputs: int) -> dict[str, object]:
    """A spawn of `arguments`, its inputs listed as the log lists them."""
    return {
        "commandArgs": arguments,
        "inputs": [
            {"path": f"in/{n}", "digest": {"hash": "0" * 64}} for n in range(inputs)
        ],
    }


class _Counted:
    """A log of `text`, which counts what its reader has read."""

    def __init__(self, text: str) -> None:
        self.text = text
        self.read_so_far = 0

    def open(self, encoding: str) -> io.StringIO:
        counted = self

        class Reader(io.StringIO):
            def read(self, size: int | None = -1) -> str:
                found = super().read(size)
                counted.read_so_far += len(found)
                return found

        return Reader(self.text)


class FromLogTest(unittest.TestCase):
    def log(self, text: str) -> Path:
        path = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR"))) / "log.json"
        path.write_text(text, encoding="utf-8")
        return path

    def test_the_draw_steps_are_read_however_the_parts_cut_the_spawns(self) -> None:
        spawns = [
            _spawn(["rustc", "--edition=2024"], 12),
            _spawn(["python3", "ledare/layout/stick/stick_layout", "draw", *_DRAWN], 3),
            _spawn(["python3", "other", "draw"], 0),
            _spawn(
                ["sh", "-c", "é", "ledare/layout/stick/stick_layout", "draw", "--x"], 20
            ),
        ]
        # Each spawn as Bazel writes it, an object of lines, and as one line.
        for indent in (2, None):
            text = "\n".join(json.dumps(s, indent=indent) for s in spawns) + "\n"
            path = self.log(text)
            for part in (1, 7, 100, len(text), 1 << 24):
                with self.subTest(indent=indent, part=part):
                    self.assertEqual(
                        draw_comparison.from_log(path, part),
                        [["draw", *_DRAWN], ["draw", "--x"]],
                    )

    def test_a_log_of_nothing_holds_no_steps(self) -> None:
        self.assertEqual(draw_comparison.from_log(self.log(""), 4), [])
        self.assertEqual(draw_comparison.from_log(self.log(" \n\n"), 1), [])

    def test_a_malformed_spawn_is_refused_before_the_parts_after_it(self) -> None:
        # A record of no JSON, then thousands that are: refused where the
        # decoder meets it, having read a part or two, not the whole log.
        record = (
            json.dumps(_spawn(["python3", "stick_layout", "draw", "--a"], 0)) + "\n"
        )
        for broken in ("{!", '{"commandArgs": ['):
            with self.subTest(broken=broken):
                text = record + broken + record * 10000
                log = _Counted(text)
                with self.assertRaises(json.JSONDecodeError):
                    draw_comparison.from_log(cast(Path, log), 1024)
                self.assertLessEqual(log.read_so_far, 3 * 1024)

    def test_a_string_never_closed_is_refused_past_the_longest_record(self) -> None:
        # A string that isn't closed reads as JSON to the log's end, its
        # rest the string's words: refused once the record held passes the
        # longest, having read that and a part more, not the whole log.
        text = '{"commandArgs": ["' + "{} " * 10000
        log = _Counted(text)
        with self.assertRaisesRegex(ValueError, "unended past 4096 characters"):
            draw_comparison.from_log(cast(Path, log), 1024, 4096)
        self.assertLessEqual(log.read_so_far, 4096 + 1024)

    def test_a_record_as_long_as_the_longest_is_read(self) -> None:
        record = json.dumps(_spawn(["python3", "stick_layout", "draw", "--a"], 40))
        path = self.log(record + "\n" + record + "\n")
        self.assertEqual(
            draw_comparison.from_log(path, 64, len(record)),
            [["draw", "--a"], ["draw", "--a"]],
        )

    def test_a_log_that_ends_within_a_spawn_is_refused(self) -> None:
        text = json.dumps(_spawn(["a"], 1)) + "\n" + '{"commandArgs": ["draw"'
        with self.assertRaises(json.JSONDecodeError):
            draw_comparison.from_log(self.log(text), 8)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
