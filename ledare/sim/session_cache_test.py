# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep's shared sessions (session_cache.py): none unless shared; while
shared, a request simulated once with each models, by whichever asks
first, its session's files copied into each asker's directory, a failure of
ngspice's kept but not a timeout nor the kernel's own I/O failure, the least
recently used evicted beyond the bound, and nothing that the disk refuses
failing a simulation; none shared by a context alone; and each process's
order of requests its own."""

from __future__ import annotations

import os
import shutil
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

from ledare.parallel import map_conditions
from ledare.sim import kernel, session_cache, session_pb2


def _request(deck: str) -> session_pb2.SessionRequest:
    return session_pb2.SessionRequest(
        deck=deck, outputs=[session_pb2.Output(name="0_0.raw", plot_prefix="op")]
    )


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

        def execute(
            request: session_pb2.SessionRequest,
            model_root: Path,
            ngspice: str,
            environment: object,
            *,
            timeout: int | None,
            directory: Path,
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
            # The session's files, as the kernel writes them: its plot's,
            # which names its call, and its protobuf.
            (directory / "0_0.arrow").write_bytes(b"%d" % count)
            result = session_pb2.SessionResult(request_digest=kernel.digest(request))
            (directory / kernel.SESSION).write_bytes(
                result.SerializeToString(deterministic=True)
            )
            return result

        patcher = patch.object(kernel, "execute", side_effect=execute)
        patcher.start()
        self.addCleanup(patcher.stop)

    def simulate(
        self, request: session_pb2.SessionRequest, root: str = "/models"
    ) -> dict[str, bytes]:
        """The session's files that the asker is given, in a directory of
        its own, by their names."""
        given = Path(tempfile.mkdtemp(dir=self.asked))
        result = session_cache.execute(
            request, Path(root), "ngspice", {}, timeout=1, directory=given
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

    def test_alone_a_context_shares_nothing(self) -> None:
        session_cache.share(self.directory)
        first = _request("* a\n")
        with session_cache.alone(), patch.dict(os.environ, {"LEDARE_WORKERS": "2"}):
            # Nor the threads that map_conditions starts in it.
            map_conditions(lambda _: self.simulate(first), [0, 1])
        self.assertEqual(len(self.calls), 2)
        self.assertEqual(self.kept(), [])
        self.simulate(first)
        self.simulate(first)
        self.assertEqual(len(self.calls), 3)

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

    def test_each_process_takes_the_requests_from_its_rank(self) -> None:
        items = list(range(9))
        self.assertEqual(session_cache.spread(items), items)
        for rank, start in ((0, 0), (1, 3), (2, 6), (4, 3)):
            session_cache.share(self.directory, rank, 3)
            self.assertEqual(session_cache.spread(items), items[start:] + items[:start])
        session_cache.share(None, 1, 3)
        self.assertEqual(session_cache.spread(items), items)


if __name__ == "__main__":
    unittest.main()
