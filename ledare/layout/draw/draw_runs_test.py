# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""draw_runs.py's stand-in for the lowering's program, which draw_test gives
the drawing program in place of the lowering's own: it takes the program's
own command line alone, as the lowering's program does, replays a run that
it is given by its request's bytes, a case's change of what that program
returned, and hands any other request to the lowering's program, its run
passed on and kept beside the request (`runs`)."""

from __future__ import annotations

import errno
import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout.draw import draw_runs
from ledare.layout.routing.lowering import lower_stand_in

# A lowering's program of the test's: its request and its flags written
# back, of status 7 where the request asks it.
_LOWER = """#!/bin/sh
request=$(cat)
echo "lowered $request with $*"
echo "said of $request" >&2
case "$request" in *failing*) exit 7 ;; esac
"""


class StandInTest(unittest.TestCase):
    def test_the_stand_in_takes_the_programs_own_command_line(self) -> None:
        # `lower - -` alone, its request from stdin and its result to stdout:
        # a run that it is given replayed, and any other command line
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
        lower = draw_runs.stand_in(
            files, {request: (0, b"its result", b"")}, lower=self.lower()
        )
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

    def lower(self) -> Path:
        """The test's lowering's program (`_LOWER`), in a directory of its
        own."""
        lower = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR"))) / "lower"
        lower.write_text(_LOWER)
        lower.chmod(0o755)
        return lower

    def test_any_other_request_is_the_lowering_programs_own(self) -> None:
        # A request that it isn't given handed to the lowering's program with
        # the flags of its limits, its status, stdout and stderr passed on,
        # one that fails among them; each request kept in its order, with its
        # flags and the run that it gave, a given one's too, which `runs`
        # reads by its request's bytes.
        work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        given = (3, b"a given result", b"a given word")
        launcher = draw_runs.stand_in(
            work / "runfiles", {b"given": given}, lower=self.lower()
        )
        ran = {}
        for request in (b"first", b"given", b"failing"):
            ran[request] = subprocess.run(
                [launcher, "--work-limit=2.0", "-", "-"],
                input=request,
                capture_output=True,
                check=False,
            )
        expected = {
            b"first": (
                0,
                b"lowered first with --work-limit=2.0 - -\n",
                b"said of first\n",
            ),
            b"given": given,
            b"failing": (
                7,
                b"lowered failing with --work-limit=2.0 - -\n",
                b"said of failing\n",
            ),
        }
        self.assertEqual(
            {r: (p.returncode, p.stdout, p.stderr) for r, p in ran.items()}, expected
        )
        self.assertEqual(draw_runs.runs(work), expected)
        self.assertEqual(
            [
                (work / "runfiles" / "flags" / str(n)).read_text()
                for n in range(len(expected))
            ],
            ["--work-limit=2.0\n"] * 3,
        )

    def test_a_given_run_of_no_request_made_is_refused(self) -> None:
        # A run given of a request that the program never makes, as a case's
        # change keyed by bytes that the program doesn't send, refused,
        # naming its request's sha256, where the request that the program
        # makes runs live (Sol's review of !1647, where it passed unseen); a
        # given run that it replays, none.
        work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        program = work / "program"
        program.write_text(
            "#!/bin/sh\n"
            'printf first | "$RUNFILES_DIR/'
            + lower_stand_in.LOWER_RLOCATION
            + '" - - > /dev/null\n'
        )
        program.chmod(0o755)
        lower = self.lower()
        never = b"never"
        with self.assertRaisesRegex(AssertionError, hashlib.sha256(never).hexdigest()):
            draw_runs.lowered(
                str(program), [], work, {never: (0, b"", b"")}, lower=lower
            )
        ran = draw_runs.lowered(
            str(program), [], work, {b"first": (0, b"", b"")}, lower=lower
        )
        self.assertEqual((ran.status, ran.requests), (0, (b"first",)), ran)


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
