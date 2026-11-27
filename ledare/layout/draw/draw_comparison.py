"""The drawing program (`draw`) against stick_layout.py's `draw` step on a
layout's own drawing steps (proposals/layout_in_rust.md, step 7): the
main of each layout's `<name>_<pdk>_draw_comparison` (ledare.bzl,
`_layout_targets`), a test tagged manual and `draw_comparison`, which
`bazel test` of the targets that the tag finds runs:

    bazel test $(bazel query 'attr(tags, draw_comparison, //blocks/...)')

Its argument is the layout's manifest, which the layout rule writes
(ledare/layout/layout.bzl, `_compared`), an entry a line: the file of the
block's own drawing's command line, a word a line, as the action ran it
(`line`); each word of it that names a file that the action declares
(`output`); the subcells' plan, the front end's or the host's directory of
them by level (`plan`); and each level's `lines`, in which its action wrote
each subcell's drawing's line and the words of it that name its outputs
(`level`, `<def>/draw_line.txt`, `<def>/draw_outputs.txt`). A record that
the build's actions don't hold, a line that lacks an output of its
action's, or a level without a subcell's line that its plan holds, is
refused before anything runs (`lines_of`). Each word that names a file of
the action's inputs is read where the test's runfiles hold it, a path of
the execution root mapped to its place there; the outputs, which no test
holds, are written into the run's own directories
(`draw_compare.written_into`).

Each line is run by both, in turn: what each reads (`--read`); the
drawing's state once each has placed the rows (`--placed`), field by
field; where they placed alike, each request that each hands the
lowering's program, byte for byte, the program's lowering's program a
stand-in that replays the Python's runs, so that each solve runs once
(`draw_compare.rust_lowered`); the state once `finish` ran (`--checked`);
and the run whole, every file that each writes, byte for byte, its exit
status and its failure's words. A line refused alike at a step ends
there, and fails the test: a layout whose comparison builds is one whose
drawing the build draws, so that a refusal is a record that its action
doesn't hold. It prints each line that the two read, place, lower, check
or write apart, with their counts, keeping the requests of a lowering apart in a directory of the
test's undeclared outputs, and fails where any is."""

from __future__ import annotations

import os
import shutil
import sys
import tempfile
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.draw import draw_compare
from ledare.layout.routing.lowering import lowering_pb2

# The drawing program, in the comparison's runfiles.
_PROGRAM = "_main/ledare/layout/draw/draw"

# The flags whose values hold two words, `<a>|<b>`, each of which may be a
# file: a callee's part and its cells, and a child's target and its cells.
_BARRED = ("--callee", "--child-cells")


def located(word: str, found: runfiles.Runfiles) -> str:
    """`word`, a file of the execution root that the runfiles hold, as
    the runfiles hold it: a generated file's at its path under `bin`, a
    source's at its own, of the main repository's or of the external one
    that it names; else `word` itself, as no other word is a file, an
    empty one among them, which would name the runfiles' own root."""
    if not word:
        return word
    if word.startswith("bazel-out/"):
        within = word.split("/", 3)[3] if word.count("/") >= 3 else word
    else:
        within = word
    if within.startswith("external/"):
        place = within.removeprefix("external/")
    else:
        place = "_main/" + within
    # A word that no runfile's place could be, as a target's label is or
    # an absolute path, is no file of the runfiles'.
    if word.startswith("/") or os.path.normpath(place) != place:
        return word
    path = found.Rlocation(place)
    return path if path is not None and os.path.exists(path) else word


def mapped(line: list[str], found: runfiles.Runfiles) -> list[str]:
    """`line`, a drawing step's command line as its action ran it, its
    words that are files where the runfiles hold them (`located`): a
    flag's value, or each of a barred value's two."""
    words = []
    for word in line:
        flag, equals, value = word.partition("=")
        if not equals:
            words.append(located(word, found))
        elif flag in _BARRED and "|" in value:
            # A child's at its last `|`, as the programs split it, its target
            # a label that may hold one; a callee's at its first, its two
            # paths.
            if flag == "--child-cells":
                first, _, second = value.rpartition("|")
            else:
                first, _, second = value.partition("|")
            words.append(f"{flag}={located(first, found)}|{located(second, found)}")
        else:
            words.append(f"{flag}={located(value, found)}")
    return words


class Stale(ValueError):
    """A manifest's record that the build's actions don't hold."""


def _place(entry: str, found: runfiles.Runfiles) -> Path:
    """The runfile at the path `entry`, which must be there."""
    path = found.Rlocation("_main/" + entry)
    if path is None or not os.path.exists(path):
        raise Stale(f"{entry}: the runfiles don't hold it")
    return Path(path)


def _held(line: list[str], outputs: list[str], what: str) -> None:
    """A stale record where `line` lacks a word of `outputs`, the words
    that name its action's outputs."""
    missing = [word for word in outputs if word not in line]
    if missing:
        raise Stale(
            f"{what}: its recorded line lacks {', '.join(missing)}, which its "
            "action writes: the record isn't the action's"
        )


def lines_of(manifest: Path, found: runfiles.Runfiles) -> list[list[str]]:
    """The command lines that a layout's manifest names: the block's own
    drawing's, then each level's subcells', each by its def's name, each
    as `mapped` maps it. A stale record is refused (`Stale`): a line that
    lacks a word that names an output of its action's, the block's or a
    subcell's, or a subcell of the plan's whose level has no line of it,
    or no level at all."""
    line: Path | None = None
    outputs: list[str] = []
    plan: Path | None = None
    # Each level's lines, None where the runfiles hold no directory of them,
    # as of a level that draws no subcell, whose tree is empty.
    levels: dict[int, Path | None] = {}
    for entry in manifest.read_text().splitlines():
        kind, _, rest = entry.partition(" ")
        if kind == "line":
            line = _place(rest, found)
        elif kind == "output":
            outputs.append(rest)
        elif kind == "plan":
            plan = _place(rest, found)
        elif kind == "level":
            number, _, place = rest.partition(" ")
            path = found.Rlocation("_main/" + place)
            levels[int(number)] = Path(path) if path and os.path.isdir(path) else None
        else:
            raise Stale(f"{manifest}: an entry of no kind: {entry!r}")
    if line is None or plan is None:
        raise Stale(f"{manifest}: names no drawing's line or no plan of its subcells")
    block = line.read_text().splitlines()
    _held(block, outputs, "the block's drawing")
    lines = [block]
    for level in sorted(
        plan.glob("level_*"), key=lambda p: int(p.name[len("level_") :])
    ):
        number = int(level.name.removeprefix("level_"))
        defs = sorted(d.name for d in level.iterdir() if d.is_dir())
        if defs and number not in levels:
            raise Stale(
                f"level {number}: its plan holds {', '.join(defs)}, but the manifest "
                "names no lines of the level"
            )
        written = levels.get(number)
        for name in defs:
            if written is None:
                raise Stale(
                    f"level {number}: its plan holds {name}, but the level wrote no line "
                    "of its drawing"
                )
            drawn = written / name
            for file, what in (
                ("draw_line.txt", "line"),
                ("draw_outputs.txt", "words of its outputs"),
            ):
                if not (drawn / file).is_file():
                    raise Stale(
                        f"level {number}: its plan holds {name}, but the level wrote no "
                        f"{what} of its drawing"
                    )
            words = (drawn / "draw_line.txt").read_text().splitlines()
            wrote = (drawn / "draw_outputs.txt").read_text().splitlines()
            _held(words, wrote, f"the subcell {name}'s drawing")
            lines.append(words)
    return [mapped(words, found) for words in lines]


def main(argv: list[str]) -> int:
    found = runfiles.Create()
    assert found is not None
    program = os.environ.get("DRAW") or found.Rlocation(_PROGRAM)
    assert program is not None
    manifest = found.Rlocation(argv[0]) or argv[0]
    lines = lines_of(Path(manifest), found)
    counts = {
        "read alike": 0,
        "read apart": 0,
        "placed alike": 0,
        "refused alike": 0,
        "placed apart": 0,
        "lowered alike": 0,
        "lowered apart": 0,
        "lowering refused alike": 0,
        "checked alike": 0,
        "checked apart": 0,
        "written alike": 0,
        "written apart": 0,
        "checks refused alike": 0,
        # The requests that the lowerings alike made, and those of them
        # that drew on rows placed again at a first request's decision.
        "requests": 0,
        "drawing requests": 0,
    }
    # Where the requests of a command line lowered apart are kept, each
    # line's in a directory of its own, for reading.
    kept = Path(
        os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        or tempfile.mkdtemp(prefix="draw_comparison_requests_")
    )
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as work:
        for line in lines:
            compared(program, line, Path(work), kept, counts)
    print(counts)
    return 1 if failed(counts) else 0


def failed(counts: dict[str, int]) -> bool:
    """Whether `counts` hold a line drawn apart, or one refused alike,
    which the build's own drawing, which draws the layout, doesn't refuse:
    a stale record."""
    return any(
        counts[k]
        for k in (
            "read apart",
            "placed apart",
            "refused alike",
            "lowered apart",
            "lowering refused alike",
            "checked apart",
            "checks refused alike",
            "written apart",
        )
    )


def compared(
    program: str, line: list[str], work: Path, kept: Path, counts: dict[str, int]
) -> None:
    """`line` run by both, step by step, until a step refuses it alike or
    the two part, each step counted in `counts`."""
    words = [os.fsencode(word) for word in line]
    expected = draw_compare.python(words)
    outcome = draw_compare.rust(program, words, work)
    _count(counts, "read", line, draw_compare.differences(expected, outcome))
    outcome = draw_compare.rust_placed(program, words, work)
    expected = draw_compare.python_placed(words)
    apart = draw_compare.differences(expected, outcome)
    if not apart and expected.placed is None:
        counts["refused alike"] += 1
        return
    _count(counts, "placed", line, apart)
    if apart:
        return
    # The lowering, each request the Python's, the program's lowering's
    # program a stand-in that replays the Python's runs.
    runs: dict[bytes, draw_compare.Ran] = {}
    expected = draw_compare.python_lowered(words, runs)
    outcome = draw_compare.rust_lowered(program, words, work, runs)
    apart = draw_compare.differences(expected, outcome)
    # A failure before `finish` that both agree on, the state that a failed
    # `apply` left among it, ends the line here (Sol's review of !1310).
    if not apart and (expected.placed is None or expected.status != 0):
        counts["lowering refused alike"] += 1
        return
    if apart:
        at = kept / f"lowered_apart_{counts['lowered apart']}"
        shutil.copytree(work / "runfiles" / "requests", at / "program")
        (at / "python").mkdir()
        for n, request in enumerate(expected.requests):
            (at / "python" / str(n)).write_bytes(request)
        apart.append(f"requests kept in {at}")
    _count(counts, "lowered", line, apart)
    if apart:
        return
    counts["requests"] += len(expected.requests)
    counts["drawing requests"] += sum(
        lowering_pb2.LoweringRequest.FromString(r).WhichOneof("request") == "drawing"
        for r in expected.requests
    )
    # `finish`, its checks and, where they pass, its records, on the same
    # runs of the lowering.
    outcome = draw_compare.rust_checked(program, words, work, runs)
    expected = draw_compare.python_checked(words, runs)
    apart = draw_compare.differences(expected, outcome)
    if not apart and (expected.placed is None or expected.status != 0):
        counts["checks refused alike"] += 1
        return
    _count(counts, "checked", line, apart)
    if apart:
        return
    # The files that it writes, each byte for byte, the run whole, on the
    # same runs of the lowering, each into a directory of its own.
    into = work / "written"
    shutil.rmtree(into, ignore_errors=True)
    expected, python = draw_compare.python_written(words, runs, into / "python")
    outcome, rust = draw_compare.rust_written(
        program, words, work, runs, into / "program"
    )
    apart = draw_compare.written_differences(expected, outcome, python, rust, words)
    _count(counts, "written", line, apart)


def _count(
    counts: dict[str, int], what: str, line: list[str], apart: list[str]
) -> None:
    """`line`'s comparison of `what`, alike or `apart`, counted, and printed
    where apart."""
    if apart:
        counts[f"{what} apart"] += 1
        print("APART", what, " ".join(line), *apart, sep="\n  ", flush=True)
    else:
        counts[f"{what} alike"] += 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
