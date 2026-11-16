"""Tests the lowering's curated corpus (corpus/*.binpb, lowering_corpus.proto,
written by //ic/framework_tests:lowering_requests_record's `--curated`),
whole (`:corpus_whole`, its requests' descriptors filled in from the tree's,
corpus.py): each request of each entry, in its order, gives the same result
through the program, `lower`, run on the request's bytes, as through the
library in this process (`lower.lowered`), failures included, and of the
kinds that its case is there for (corpus.py's `CURATED`, `outcome`). The
program is given its request, in a thread, before the library lowers, so
that the two lower at once. Each entry is a test of its own. And the
checked-in corpus is as the recorder keeps it: an entry for each case,
named as its file, each request's rules the descriptor's name alone, and
within its most in all; and that guard refuses rules that hold a field that
the descriptor's message doesn't know."""

from __future__ import annotations

import os
import subprocess
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout.routing.lowering import (
    corpus,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
)
from ic.ledare.pdk import pdk_pb2

HERE = Path(__file__).parent
CORPUS = HERE / "corpus"
WHOLE = HERE / "corpus_whole"

# The most that the checked-in corpus may hold, as the recorder caps it:
# what it holds, 392 KB, and some room.
MOST = 512 << 10


def _entries() -> list[Path]:
    return sorted(CORPUS.glob("*.binpb"))


def _program() -> tuple[str, dict[str, str]]:
    """The program, through the test's runfiles, and its environment."""
    files = runfiles.Create()
    assert files is not None
    program = files.Rlocation("_main/ic/ledare/layout/routing/lowering/lower_python")
    assert program is not None
    return program, {**os.environ, **files.EnvVars()}


class CorpusTest(unittest.TestCase):
    def test_the_corpus_is_as_the_recorder_keeps_it(self) -> None:
        paths = _entries()
        self.assertGreater(len(paths), 0)
        self.assertLessEqual(sum(p.stat().st_size for p in paths), MOST)
        self.assertEqual(
            sorted(p.name for p in WHOLE.glob("*.binpb")), [p.name for p in paths]
        )
        self.assertEqual(
            [p.stem for p in paths], sorted(c.name for c in corpus.CURATED)
        )
        for path in paths:
            with self.subTest(entry=path.stem):
                entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
                self.assertEqual(entry.name, path.stem)
                self.assertTrue(entry.requests)
                for i, request in enumerate(entry.requests):
                    for first in corpus.requests_of(request):
                        # The descriptor's name alone: one re-recorded
                        # without stripping it fails.
                        corpus.named(first.rules, f"request {i}")

    def test_rules_with_a_field_that_the_message_doesnt_know_are_refused(
        self,
    ) -> None:
        # A name, and field 100, which pdk.proto doesn't have, as
        # ListFields leaves it out: no name alone.
        known = pdk_pb2.Pdk(name="gf180mcuD").SerializeToString()
        rules = pdk_pb2.Pdk.FromString(known + b"\xa2\x06\x01\x00")
        self.assertEqual([f.name for f, _ in rules.ListFields()], ["name"])
        with self.assertRaisesRegex(ValueError, "fields that the descriptor's"):
            corpus.named(rules, "request 0")
        entry = lowering_corpus_pb2.CorpusEntry(name="e")
        entry.requests.add().first.rules.CopyFrom(rules)
        with self.assertRaisesRegex(ValueError, "^e: request 0: its rules hold"):
            corpus.whole(entry, {"gf180mcuD": pdk_pb2.Pdk(name="gf180mcuD")})

    def assert_lowers_alike(self, name: str) -> None:
        """Each request of the entry ``name``, whole, through the program
        and through the library, to the same result, of the kind that its
        case is there for."""
        program, environment = _program()
        (case,) = (c for c in corpus.CURATED if c.name == name)
        path = WHOLE / f"{name}.binpb"
        entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
        found: list[str] = []
        with ThreadPoolExecutor(1) as feeding:
            for i, request in enumerate(entry.requests):
                with self.subTest(request=i, kind=request.WhichOneof("request")):
                    ran = subprocess.Popen(
                        [program, "-", "-"],
                        stdin=subprocess.PIPE,
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                        env=environment,
                    )
                    fed = feeding.submit(ran.communicate, request.SerializeToString())
                    expected = lower.lowered(request)
                    out, said = fed.result()
                    found.append(corpus.outcome(expected))
                    self.assertEqual(ran.returncode, 0, said.decode())
                    self.assertEqual(lowering_pb2.Result.FromString(out), expected)
        self.assertEqual(tuple(found), case.results)


def _test(name: str) -> object:
    def test(self: CorpusTest) -> None:
        self.assert_lowers_alike(name)

    test.__doc__ = f"The entry {name}'s requests, alike through both."
    return test


for _path in _entries():
    setattr(CorpusTest, f"test_{_path.stem.replace('-', '_')}", _test(_path.stem))


if __name__ == "__main__":
    unittest.main()
