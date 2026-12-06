# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A test's shared sessions (session_cache.py): none unless shared; while
shared, a request simulated once with each models, by whichever asks
first, its session's files copied into each asker's directory, a hit that
lacks a plot simulated again, a failure of ngspice's kept but not a timeout
nor the kernel's own I/O failure, the least recently used evicted beyond
the bound, an evicted result gone from its key before it is removed, and
nothing that the disk refuses failing a simulation."""

from __future__ import annotations

import os
import shutil
import tempfile
import threading
import unittest
from collections.abc import Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

from ledare.sim import kernel, session_cache, session_pb2
from ledare.toolbox.ngspice import request_pb2

_PLOTS = ["0_0.arrow"]


def _request(deck: str) -> bytes:
    """A session's request in the simulator's format, of one plot."""
    return request_pb2.SessionRequest(
        deck=deck,
        outputs=[
            request_pb2.Output(
                name="0_0.raw",
                kind=request_pb2.Output.PLOT,
                plot_prefix="op",
                role="op",
                result="0_0.arrow",
            )
        ],
    ).SerializeToString(deterministic=True)


class SessionCacheTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.directory)
        self.asked = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.asked)
        self.addCleanup(session_cache.share, None)
        self.calls: list[tuple[str, str]] = []
        self.lock = threading.Lock()
        self.failing = ""

        def solve(
            request: bytes,
            plots: Sequence[str],
            model_root: Path,
            ngspice: str,
            environment: object,
            *,
            timeout: int | None,
            directory: Path,
            program: str | None = None,
        ) -> session_pb2.SessionResult:
            with self.lock:
                self.calls.append((kernel.digest(request), str(model_root)))
                count = len(self.calls)
            if self.failing == "ngspice":
                raise kernel.SimulationError("ngspice failed")
            if self.failing == "timeout":
                raise kernel.SimulationTimeout("ngspice exceeded its 1 s")
            if self.failing == "io":
                raise OSError("can't create a directory: No space left on device")
            # The session's files, as the solve program writes them: its
            # plot's, which names its call, and its protobuf.
            directory.mkdir(exist_ok=True)
            (directory / "0_0.arrow").write_bytes(b"%d" % count)
            result = session_pb2.SessionResult(request_digest=kernel.digest(request))
            (directory / kernel.SESSION).write_bytes(
                result.SerializeToString(deterministic=True)
            )
            return result

        patcher = patch.object(kernel, "solve", side_effect=solve)
        patcher.start()
        self.addCleanup(patcher.stop)

    def simulate(self, request: bytes, root: str = "/models") -> dict[str, bytes]:
        """The session's files that the asker is given, in a directory of
        its own, by their names."""
        given = Path(tempfile.mkdtemp(dir=self.asked))
        result = session_cache.solve(
            request, _PLOTS, Path(root), "ngspice", {}, timeout=1, directory=given
        )
        found = {path.name: path.read_bytes() for path in given.iterdir()}
        self.assertEqual(
            found[kernel.SESSION], result.SerializeToString(deterministic=True)
        )
        return found

    def kept(self) -> list[Path]:
        """The sessions' directories that the shared directory keeps."""
        return [path for path in self.directory.iterdir() if path.is_dir()]

    def test_unshared_every_session_simulates(self) -> None:
        first = _request("* a\n")
        self.simulate(first)
        self.simulate(first)
        self.assertEqual(len(self.calls), 2)

    def test_shared_a_request_simulates_once_with_each_models(self) -> None:
        session_cache.share(self.directory)
        first, second = _request("* a\n"), _request("* b\n")
        once = self.simulate(first)
        self.assertEqual(self.simulate(first), once)
        self.assertEqual(len(self.calls), 1)
        # The copy of the models that deals mismatch is other models.
        self.assertNotEqual(self.simulate(first, "/mismatch_models"), once)
        self.simulate(second)
        self.assertEqual(len(self.calls), 3)
        session_cache.share(None)
        self.simulate(first)
        self.assertEqual(len(self.calls), 4)

    def test_who_asks_while_it_simulates_waits_for_it(self) -> None:
        session_cache.share(self.directory)
        first = _request("* a\n")
        with ThreadPoolExecutor(4) as pool:
            results = list(pool.map(lambda _: self.simulate(first), range(8)))
        self.assertEqual(len(self.calls), 1)
        self.assertEqual(len({tuple(sorted(result.items())) for result in results}), 1)

    def test_a_failure_of_ngspices_is_kept_but_not_a_timeout(self) -> None:
        session_cache.share(self.directory)
        first, second = _request("* a\n"), _request("* b\n")
        self.failing = "ngspice"
        for _ in range(2):
            with self.assertRaisesRegex(kernel.SimulationError, "ngspice failed"):
                self.simulate(first)
        self.assertEqual(len(self.calls), 1)
        self.failing = "timeout"
        for _ in range(2):
            with self.assertRaisesRegex(kernel.SimulationError, "exceeded"):
                self.simulate(second)
        self.assertEqual(len(self.calls), 3)
        self.failing = ""
        self.simulate(second)
        self.simulate(second)
        self.assertEqual(len(self.calls), 4)

    def test_the_kernels_own_io_failure_is_not_kept(self) -> None:
        session_cache.share(self.directory)
        first = _request("* a\n")
        self.failing = "io"
        for _ in range(2):
            with self.assertRaisesRegex(OSError, "No space left"):
                self.simulate(first)
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(list(self.directory.glob("*.failed")), [])
        self.failing = ""
        self.simulate(first)
        self.simulate(first)
        self.assertEqual(len(self.calls), 3)

    def test_the_least_recently_used_go_beyond_the_bound(self) -> None:
        session_cache.share(self.directory)
        first, second, third = (_request(f"* {name}\n") for name in "abc")
        size = sum(len(data) for data in self.simulate(first).values())
        with patch.object(session_cache, "LIMIT_BYTES", 2 * size):
            self.simulate(second)
            self.simulate(first)
            self.simulate(third)
            self.assertEqual(len(self.kept()), 2)
            self.simulate(first)
            self.simulate(third)
            self.assertEqual(len(self.calls), 3)
            self.simulate(second)
            self.assertEqual(len(self.calls), 4)

    def test_a_kept_result_that_lacks_a_plot_is_simulated_again(self) -> None:
        # A hit whose copy lacks one of the request's plots is no hit: the
        # asker's directory is left empty, and the session simulated.
        session_cache.share(self.directory)
        first = _request("* a\n")
        once = self.simulate(first)
        (path,) = self.kept()
        (path / "0_0.arrow").unlink()
        again = self.simulate(first)
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(sorted(again), sorted(once))
        self.assertNotEqual(again["0_0.arrow"], once["0_0.arrow"])

    def test_an_evicted_result_leaves_its_key_whole_before_it_is_removed(
        self,
    ) -> None:
        # Where eviction removes a result's files, none of them is under its
        # key: a reader lists all of a session's files there or none.
        session_cache.share(self.directory)
        first, second = _request("* a\n"), _request("* b\n")
        size = sum(len(data) for data in self.simulate(first).values())
        (path,) = self.kept()
        # The least recently used, whatever the clock's grain.
        os.utime(path, (0, 0))
        removed: list[tuple[bool, list[str]]] = []
        remove = shutil.rmtree

        def rmtree(gone: Path, ignore_errors: bool = False) -> None:
            removed.append(
                (
                    path.exists(),
                    sorted(
                        str(found.relative_to(gone)) for found in Path(gone).rglob("*")
                    ),
                )
            )
            remove(gone, ignore_errors=ignore_errors)

        with (
            patch.object(session_cache, "LIMIT_BYTES", size),
            patch.object(session_cache.shutil, "rmtree", side_effect=rmtree),
        ):
            self.simulate(second)
        files = [path.name, f"{path.name}/0_0.arrow", f"{path.name}/session.binpb"]
        self.assertEqual(removed, [(False, files)])
        self.assertEqual(len(self.kept()), 1)
        self.assertEqual(list(self.directory.glob("*.evicted")), [])

    def test_who_loses_a_race_to_evict_a_result_leaves_nothing_of_its_own(
        self,
    ) -> None:
        # Two evictions that pick one result: the one whose rename finds it
        # gone, as another took it first, removes the directory that it made
        # to take it into.
        session_cache.share(self.directory)
        first, second = _request("* a\n"), _request("* b\n")
        size = sum(len(data) for data in self.simulate(first).values())
        (path,) = self.kept()
        os.utime(path, (0, 0))
        taken = self.asked / "taken"
        replace = os.replace

        def lose(source: Path, destination: Path) -> None:
            if Path(destination).parent.suffix == ".evicted":
                # The other eviction's rename, first; then this one's.
                replace(source, taken)
                raise FileNotFoundError(source)
            replace(source, destination)

        with (
            patch.object(session_cache, "LIMIT_BYTES", size),
            patch.object(session_cache.os, "replace", side_effect=lose),
        ):
            self.simulate(second)
        self.assertTrue(taken.is_dir())
        self.assertEqual(list(self.directory.glob("*.evicted")), [])
        self.assertEqual(len(self.kept()), 1)

    def test_what_the_disk_refuses_fails_nothing(self) -> None:
        first = _request("* a\n")
        session_cache.share(self.directory / "gone")
        self.simulate(first)
        self.directory.chmod(0o500)
        self.addCleanup(self.directory.chmod, 0o700)
        session_cache.share(self.directory)
        self.simulate(first)
        self.simulate(first)
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(list(self.directory.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
