# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests `ledare/layout/routing/lowering/lower_stand_in.py`: byte-safe launcher
creation, `RUNFILES_DIR` env helpers, `wrap_draw` isolation, and `proxy`
recording and filtering."""

from __future__ import annotations

import errno
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2


class StandInHelpersTest(unittest.TestCase):
    def test_write_launcher_handles_ascii_and_non_utf8_paths(self) -> None:
        base = os.fsencode(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        for name in (b"runfiles", b"runfiles-\xff"):
            with self.subTest(name=name):
                if b"\xff" in name and not _takes_undecodable_names(base):
                    self.skipTest("filesystem rejects non-UTF-8 paths")
                root = Path(os.fsdecode(base + b"/" + name))
                script = root / "echo_args.py"
                root.mkdir(parents=True, exist_ok=True)
                script.write_text("import sys; print(' '.join(sys.argv[1:]))\n")
                launcher = lower_stand_in.write_launcher(
                    root, [sys.executable, script, "fixed"]
                )
                self.assertEqual(launcher, root / lower_stand_in.LOWER_RLOCATION)
                ran = subprocess.run(
                    [launcher, "-", "-"], capture_output=True, text=True, check=True
                )
                self.assertEqual(ran.stdout.strip(), "fixed - -")

    def test_env_for_and_installed_restore_on_exit_and_error(self) -> None:
        files = Path("/tmp/fake-runfiles")
        base_env = {
            "KEEP": "1",
            "RUNFILES_DIR": "/old/dir",
            "RUNFILES_MANIFEST_FILE": "/old/manifest",
            "RUNFILES_MANIFEST_ONLY": "1",
            "TEST_SRCDIR": "/old/srcdir",
        }
        updated = lower_stand_in.env_for(files, base_env)
        self.assertEqual(updated, {"KEEP": "1", "RUNFILES_DIR": str(files)})

        before = {k: os.environ.get(k) for k in lower_stand_in._ENV_VARS}  # noqa: SLF001
        with lower_stand_in.installed(files):
            self.assertEqual(os.environ.get("RUNFILES_DIR"), str(files))
            for cleared in (
                "RUNFILES_MANIFEST_FILE",
                "RUNFILES_MANIFEST_ONLY",
                "TEST_SRCDIR",
            ):
                self.assertNotIn(cleared, os.environ)
        after = {k: os.environ.get(k) for k in lower_stand_in._ENV_VARS}  # noqa: SLF001
        self.assertEqual(after, before)

        with self.assertRaisesRegex(RuntimeError, "^boom$"):
            with lower_stand_in.installed(files):
                self.assertEqual(os.environ.get("RUNFILES_DIR"), str(files))
                raise RuntimeError("boom")
        after_err = {k: os.environ.get(k) for k in lower_stand_in._ENV_VARS}  # noqa: SLF001
        self.assertEqual(after_err, before)

    def test_wrap_draw_isolates_child_env_from_parent(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            files = work / "stand_in_runfiles"
            files.mkdir()
            fake_draw = work / "fake_draw.sh"
            fake_draw.write_text(
                "#!/bin/sh\n"
                'printf "DIR=%s|MANIFEST=%s|ONLY=%s|SRC=%s|ARGS=%s\\n" '
                '"${RUNFILES_DIR:-}" "${RUNFILES_MANIFEST_FILE:-}" '
                '"${RUNFILES_MANIFEST_ONLY:-}" "${TEST_SRCDIR:-}" "$*"\n'
            )
            fake_draw.chmod(0o755)
            wrapper = lower_stand_in.wrap_draw(
                work / "draw_wrapped", draw_bin=fake_draw, files=files
            )
            parent_before = {
                k: os.environ.get(k)
                for k in lower_stand_in._ENV_VARS  # noqa: SLF001
            }
            ran = subprocess.run(
                [wrapper, "draw", "--pdk=gf180mcuD"],
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertEqual(
                ran.stdout.strip(),
                f"DIR={files}|MANIFEST=|ONLY=|SRC=|ARGS=draw --pdk=gf180mcuD",
            )
            parent_after = {
                k: os.environ.get(k)
                for k in lower_stand_in._ENV_VARS  # noqa: SLF001
            }
            self.assertEqual(parent_after, parent_before)

    def test_proxy_records_requests_flags_and_filters_drawn_results(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            files = work / "runfiles"
            record_dir = work / "recorded"
            decision_out = work / "decision.binpb"
            drawn_out = work / "drawn.binpb"
            decision_out.write_bytes(
                lowering_pb2.Result(
                    decision=lowering_pb2.Decision()
                ).SerializeToString()
            )
            drawn_out.write_bytes(
                lowering_pb2.Result(
                    drawn=lowering_pb2.Drawn(constraints=7)
                ).SerializeToString()
            )
            count_file = work / "count"
            fake_lower = work / "fake_lower.sh"
            fake_lower.write_text(
                "#!/bin/sh\n"
                "set -eu\n"
                "cat >/dev/null\n"
                f'if [ ! -f "{count_file}" ]; then\n'
                f'  echo 1 > "{count_file}"\n'
                f'  cat "{decision_out}"\n'
                "else\n"
                f'  cat "{drawn_out}"\n'
                "fi\n"
            )
            fake_lower.chmod(0o755)

            launcher = lower_stand_in.proxy(
                files, record_dir, completion="reversed", real_lower=fake_lower
            )
            first_req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(completion=lowering_pb2.Request.RULE)
            )
            drawing_req = lowering_pb2.LoweringRequest(
                drawing=lowering_pb2.Drawing(
                    first=lowering_pb2.Request(completion=lowering_pb2.Request.RULE)
                )
            )
            ran0 = subprocess.run(
                [launcher, "--work-limit=5", "-", "-"],
                input=first_req.SerializeToString(),
                capture_output=True,
                check=True,
            )
            self.assertEqual(
                lowering_pb2.Result.FromString(ran0.stdout).WhichOneof("result"),
                "decision",
            )
            ran1 = subprocess.run(
                [launcher, "-", "-"],
                input=drawing_req.SerializeToString(),
                capture_output=True,
                check=True,
            )
            self.assertEqual(
                lowering_pb2.Result.FromString(ran1.stdout).drawn.constraints, 7
            )

            reqs = lower_stand_in.recorded_requests(record_dir)
            self.assertEqual(len(reqs), 2)
            self.assertEqual(reqs[0].first.completion, lowering_pb2.Request.REVERSED)
            self.assertEqual(
                reqs[1].drawing.first.completion, lowering_pb2.Request.REVERSED
            )
            self.assertEqual(
                lower_stand_in.recorded_flags(record_dir), [["--work-limit=5"], []]
            )
            drawn_pairs = lower_stand_in.recorded_drawn(record_dir)
            self.assertEqual(len(drawn_pairs), 1)
            self.assertEqual(drawn_pairs[0][0].WhichOneof("request"), "drawing")
            self.assertEqual(drawn_pairs[0][1].drawn.constraints, 7)

    def test_proxy_rename_reversed_records_renamed_and_unmaps_stdout(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            files = work / "runfiles"
            record_dir = work / "recorded"
            # Fake lower returns a Drawn carrying the reversed token names
            # (`alpha` -> `n000002`, `zeta` -> `n000001`).
            drawn_out = work / "drawn_renamed.binpb"
            drawn_out.write_bytes(
                lowering_pb2.Result(
                    drawn=lowering_pb2.Drawn(
                        points=[
                            lowering_pb2.DrawnPoint(name="n000001", x=400, y=500),
                            lowering_pb2.DrawnPoint(name="n000002", x=100, y=200),
                        ],
                        vias_found=["n000001", "n000002"],
                    )
                ).SerializeToString()
            )
            fake_lower = work / "fake_lower.sh"
            fake_lower.write_text(
                f'#!/bin/sh\nset -eu\ncat >/dev/null\ncat "{drawn_out}"\n'
            )
            fake_lower.chmod(0o755)

            launcher = lower_stand_in.proxy(
                files,
                record_dir,
                completion="reversed",
                rename="reversed",
                real_lower=fake_lower,
            )
            req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(
                    completion=lowering_pb2.Request.RULE,
                    graph=graph_pb2.Graph(
                        nodes=[
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="alpha", bottom="m1", top="m2")
                            ),
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="zeta", bottom="m1", top="m2")
                            ),
                        ]
                    ),
                )
            )
            ran = subprocess.run(
                [launcher, "-", "-"],
                input=req.SerializeToString(),
                capture_output=True,
                check=True,
            )

            # Stdout carries unmapped draw-consumed fields (including `points`
            # consumed by authored physical interface assembly) and clears the
            # diagnostic trace (`decided_points`).
            out = lowering_pb2.Result.FromString(ran.stdout)
            self.assertEqual([p.name for p in out.drawn.points], ["alpha", "zeta"])
            self.assertEqual(list(out.drawn.decided_points), [])
            self.assertEqual(list(out.drawn.vias_found), ["alpha", "zeta"])

            # Recording holds the forwarded renamed request and raw renamed result.
            reqs = lower_stand_in.recorded_requests(record_dir)
            self.assertEqual(len(reqs), 1)
            self.assertEqual(reqs[0].first.completion, lowering_pb2.Request.REVERSED)
            self.assertEqual(
                [n.via.name for n in reqs[0].first.graph.nodes],
                ["n000002", "n000001"],
            )
            drawn_pairs = lower_stand_in.recorded_drawn(record_dir)
            self.assertEqual(len(drawn_pairs), 1)
            self.assertEqual(
                [p.name for p in drawn_pairs[0][1].drawn.points],
                ["n000001", "n000002"],
            )


def _takes_undecodable_names(directory: bytes) -> bool:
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
