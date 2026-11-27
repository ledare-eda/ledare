"""draw_compare.py's stand-in for the lowering's program, which draw_test
gives the drawing program in place of the lowering's own, so that each solve
that the Python ran is replayed: it takes the program's own command line
alone, as the lowering's program does."""

from __future__ import annotations

import errno
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout.draw import draw_compare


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


if __name__ == "__main__":
    unittest.main()
