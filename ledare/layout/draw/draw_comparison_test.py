"""draw_comparison.py's reading of a layout's manifest: each command line
that it names, the block's own and each subcell's, its words that name the
action's input files where the test's runfiles hold them, a stale record
refused; its failing on a refusal alike; and draw_compare.py's stand-in
for the lowering's program, which takes the program's own command line."""

from __future__ import annotations

import errno
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.draw import draw_compare, draw_comparison


class ManifestTest(unittest.TestCase):
    def setUp(self) -> None:
        # A runfiles tree of its own: the main repository's files and an
        # external one's.
        self.root = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        for path in (
            "_main/ledare/x/rows.binpb",
            "_main/ledare/x/block_draw_line.txt",
            "_main/ledare/x/level_1_work/held/draw_line.txt",
            "_main/ledare/x/level_1_work/held/rows.binpb",
            "_main/ledare/x/level_1_work/alpha/draw_line.txt",
            "_main/ledare/pdk/sky130A.binpb",
            "ext+/data/cells.binpb",
        ):
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text("")
        found = runfiles.CreateDirectoryBased(str(self.root))
        assert found is not None
        self.found = found

    def at(self, place: str) -> str:
        return str(self.root / place)

    def test_a_generated_file_and_a_source_are_read_where_the_runfiles_hold_them(
        self,
    ) -> None:
        located = lambda word: draw_comparison.located(word, self.found)  # noqa: E731
        self.assertEqual(
            located("bazel-out/k8-fastbuild/bin/ledare/x/rows.binpb"),
            self.at("_main/ledare/x/rows.binpb"),
        )
        self.assertEqual(
            located("ledare/pdk/sky130A.binpb"),
            self.at("_main/ledare/pdk/sky130A.binpb"),
        )
        self.assertEqual(
            located("bazel-out/k8-opt/bin/external/ext+/data/cells.binpb"),
            self.at("ext+/data/cells.binpb"),
        )
        self.assertEqual(
            located("external/ext+/data/cells.binpb"), self.at("ext+/data/cells.binpb")
        )
        # An output, which no runfiles hold, and words that are no file,
        # the empty one among them, which would name the runfiles' root.
        for word in (
            "bazel-out/k8-fastbuild/bin/ledare/x/out.gds",
            "sky130A",
            "draw",
            "",
        ):
            self.assertEqual(located(word), word)

    def test_a_flags_value_and_each_of_a_barred_values_two_are_mapped(self) -> None:
        line = [
            "draw",
            "--block=//ledare/x:x",
            "--rows=bazel-out/k8-fastbuild/bin/ledare/x/rows.binpb",
            "--child-cells=//ledare/c:c|external/ext+/data/cells.binpb",
            "--callee=ledare/pdk/sky130A.binpb|bazel-out/k8-fastbuild/bin/ledare/x/rows.binpb",
            "--gds=bazel-out/k8-fastbuild/bin/ledare/x/x.gds",
        ]
        self.assertEqual(
            draw_comparison.mapped(line, self.found),
            [
                "draw",
                "--block=//ledare/x:x",
                "--rows=" + self.at("_main/ledare/x/rows.binpb"),
                "--child-cells=//ledare/c:c|" + self.at("ext+/data/cells.binpb"),
                "--callee="
                + self.at("_main/ledare/pdk/sky130A.binpb")
                + "|"
                + self.at("_main/ledare/x/rows.binpb"),
                "--gds=bazel-out/k8-fastbuild/bin/ledare/x/x.gds",
            ],
        )
        # A child's label that holds a `|`, as a child drawn in a tool's
        # process is named, split at its last, as the programs split it
        # (Sol's re-check of !1379).
        self.assertEqual(
            draw_comparison.mapped(
                ["--child-cells=//ledare/c:c|two|external/ext+/data/cells.binpb"],
                self.found,
            ),
            ["--child-cells=//ledare/c:c|two|" + self.at("ext+/data/cells.binpb")],
        )

    def layout(self) -> Path:
        """A layout's records as the rule writes them: the block's line, with
        its outputs; its plan, of two subcells at level 1; and the level's
        lines, each subcell's with its outputs. Its manifest."""
        x = self.root / "_main/ledare/x"
        (x / "block_draw_line.txt").write_text(
            "draw\n--rows=ledare/x/rows.binpb\n--gds=bazel-out/k8-fastbuild/bin/ledare/x/x.gds\n"
        )
        for name in ("alpha", "held"):
            (x / "plan/level_1" / name).mkdir(parents=True)
            drawn = x / "level_1_lines" / name
            drawn.mkdir(parents=True)
            cells = f"--cells=bazel-out/k8-fastbuild/bin/ledare/x/level_1_cells/{name}/cells.binpb"
            (drawn / "draw_line.txt").write_text(f"draw\n--part=nowhere\n{cells}\n")
            (drawn / "draw_outputs.txt").write_text(f"{cells}\n")
        manifest = self.root / "manifest.txt"
        manifest.write_text(
            "line ledare/x/block_draw_line.txt\n"
            "output --gds=bazel-out/k8-fastbuild/bin/ledare/x/x.gds\n"
            "plan ledare/x/plan\n"
            "level 1 ledare/x/level_1_lines\n"
        )
        return manifest

    def test_a_manifest_names_the_blocks_line_then_each_levels_subcells(self) -> None:
        manifest = self.layout()
        cells = (
            "--cells=bazel-out/k8-fastbuild/bin/ledare/x/level_1_cells/{}/cells.binpb"
        )
        self.assertEqual(
            draw_comparison.lines_of(manifest, self.found),
            [
                [
                    "draw",
                    "--rows=" + self.at("_main/ledare/x/rows.binpb"),
                    "--gds=bazel-out/k8-fastbuild/bin/ledare/x/x.gds",
                ],
                ["draw", "--part=nowhere", cells.format("alpha")],
                ["draw", "--part=nowhere", cells.format("held")],
            ],
        )
        manifest.write_text("")
        with self.assertRaisesRegex(draw_comparison.Stale, "names no drawing's line"):
            draw_comparison.lines_of(manifest, self.found)

    def test_a_line_that_lacks_an_output_of_its_actions_is_stale(self) -> None:
        # The block's line without the `--gds` that its action writes, and a
        # subcell's without its `--cells`, each refused before anything runs
        # (Sol's review of !1361, where the comparison passed on a refusal
        # alike, with no file compared).
        for what, broken in (
            ("block_draw_line.txt", "the block's drawing"),
            ("level_1_lines/held/draw_line.txt", "the subcell held's drawing"),
        ):
            with self.subTest(what):
                self.setUp()
                manifest = self.layout()
                line = self.root / "_main/ledare/x" / what
                kept = [
                    w
                    for w in line.read_text().splitlines()
                    if not w.startswith(("--gds", "--cells"))
                ]
                line.write_text("".join(w + "\n" for w in kept))
                with self.assertRaisesRegex(
                    draw_comparison.Stale, f"{broken}: its recorded line lacks"
                ):
                    draw_comparison.lines_of(manifest, self.found)

    def test_a_plans_subcell_without_its_line_is_stale(self) -> None:
        # The manifest without the level whose lines the plan's subcells
        # need, and the level without one subcell's line: each refused, as
        # the comparison would draw one of three (Sol's review of !1361).
        manifest = self.layout()
        manifest.write_text(
            "".join(
                entry + "\n"
                for entry in manifest.read_text().splitlines()
                if not entry.startswith("level ")
            )
        )
        with self.assertRaisesRegex(
            draw_comparison.Stale, "names no lines of the level"
        ):
            draw_comparison.lines_of(manifest, self.found)
        # The level without one subcell's line, or without the words of its
        # outputs beside it (the re-check of !1361, where a FileNotFoundError
        # named neither).
        for file, words in (
            ("draw_line.txt", "line"),
            ("draw_outputs.txt", "words of its outputs"),
        ):
            with self.subTest(file):
                self.setUp()
                manifest = self.layout()
                (self.root / "_main/ledare/x/level_1_lines/held" / file).unlink()
                with self.assertRaisesRegex(
                    draw_comparison.Stale,
                    f"its plan holds held, but the level wrote no {words} of its drawing",
                ):
                    draw_comparison.lines_of(manifest, self.found)

    def test_a_refusal_alike_fails_the_comparison(self) -> None:
        # A layout whose comparison builds is one that the build draws, so
        # that a refusal alike is a record that its action doesn't hold.
        for refused in (
            "refused alike",
            "lowering refused alike",
            "checks refused alike",
        ):
            with self.subTest(refused):
                counts = dict.fromkeys(_COUNTED, 0)
                self.assertFalse(draw_comparison.failed(counts))
                counts[refused] = 1
                self.assertTrue(draw_comparison.failed(counts))


class StandInTest(unittest.TestCase):
    def test_the_stand_in_takes_the_programs_own_command_line(self) -> None:
        # `lower - -` alone, its request from stdin and its result to stdout:
        # a run that the Python made replayed, and any other command line
        # refused, status 2, as `lower` refuses it (Sol's review of !1361,
        # where the stand-in took any); under a directory of a plain name,
        # and of one that holds a byte of no UTF-8 (where its launcher
        # couldn't be written), where the file system takes such a name.
        base = os.fsencode(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        for name in (b"runfiles", b"runfiles-\xff"):
            with self.subTest(name=name):
                if b"\xff" in name and not _takes_undecodable_names(base):
                    self.skipTest(_REFUSED)
                self._stand_in_under(Path(os.fsdecode(base + b"/" + name)))

    def _stand_in_under(self, files: Path) -> None:
        request = b"a request"
        lower = draw_compare.stand_in(files, {request: (0, b"its result", b"")})
        ran = subprocess.run(
            [lower, "-", "-"], input=request, capture_output=True, check=False
        )
        self.assertEqual((ran.returncode, ran.stdout), (0, b"its result"), ran)
        self.assertEqual((files / "requests" / "0").read_bytes(), request)
        for argv in ([], ["-"], ["-", "-", "-"], ["request", "result"]):
            with self.subTest(argv=argv):
                ran = subprocess.run(
                    [lower, *argv], input=request, capture_output=True, check=False
                )
                self.assertEqual(ran.returncode, 2, ran)


# Why a case of a name that isn't UTF-8 is skipped where it is.
_REFUSED = (
    "the file system refuses a name that isn't UTF-8, as APFS does, "
    "where Linux's take any bytes, and takes an ASCII one"
)


def _takes_undecodable_names(directory: bytes) -> bool:
    """Whether the file system takes, in `directory`, a name that holds a
    byte of no UTF-8, found by making one. Linux's file systems take any
    bytes, so there a refusal fails the test rather than skipping its case,
    which a skip's pass would hide. Elsewhere a refusal is the name's
    encoding only where an ASCII name in the same place is made and the
    other is refused with EPERM, as APFS refuses it, or EILSEQ, as a file
    system that holds names to UTF-8 does; any other error is raised."""
    plain = directory + b"/probe-ascii"
    os.mkdir(plain)
    os.rmdir(plain)
    undecodable = directory + b"/probe-\xff"
    try:
        os.mkdir(undecodable)
    except OSError as refused:
        if sys.platform.startswith("linux"):
            raise
        if refused.errno in (errno.EPERM, errno.EILSEQ):
            return False
        raise
    os.rmdir(undecodable)
    return True


# Every count that `draw_comparison.main` keeps.
_COUNTED = (
    "read alike",
    "read apart",
    "placed alike",
    "refused alike",
    "placed apart",
    "lowered alike",
    "lowered apart",
    "lowering refused alike",
    "checked alike",
    "checked apart",
    "written alike",
    "written apart",
    "checks refused alike",
    "requests",
    "drawing requests",
)


if __name__ == "__main__":
    unittest.main()
