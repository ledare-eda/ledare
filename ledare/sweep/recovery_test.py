# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A dead worker breaks the pool before the parent finishes submitting."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from collections.abc import Callable
from concurrent.futures import Future, ProcessPoolExecutor
from concurrent.futures.process import BrokenProcessPool
from pathlib import Path
from typing import cast
from unittest.mock import patch

from google.protobuf import text_format

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.sweep import sweep, sweep_pb2


def _check_or_die(
    block: sweep.Block, plan: bytes, variant: bytes, directory: Path, sharing: object
) -> bytes:
    name = sweep_pb2.Variant.FromString(variant).name
    if name == "dies":
        os._exit(1)
    return sweep_pb2.VariantReport(name=name).SerializeToString()


class RecoveryTest(unittest.TestCase):
    def test_worker_dies_during_submission(self) -> None:
        attempts: dict[ProcessPoolExecutor, list[str]] = {}

        class WaitBeforeNextSubmit(ProcessPoolExecutor):
            def submit[**P, T](
                self, fn: Callable[P, T], /, *args: P.args, **kwargs: P.kwargs
            ) -> Future[T]:
                name = sweep_pb2.Variant.FromString(cast(bytes, args[2])).name
                attempts.setdefault(self, []).append(name)
                future = super().submit(fn, *args, **kwargs)
                # Collect one success, then observe the worker's death before
                # submitting again. No sleeps or scheduler timing decide whether
                # the next submit raises BrokenProcessPool.
                try:
                    future.result(timeout=30)
                except BrokenProcessPool:
                    pass
                return future

        block = sweep.Block(
            label="//test:stub",
            generator="unused",
            spec="unused",
            layout=None,
            parameters_files={},
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
        )
        names = ["done", "dies", "later", "last"]
        plan = sweep_pb2.Sweep(variants=[{"name": name} for name in names])
        progress = io.StringIO()
        with (
            tempfile.TemporaryDirectory() as directory,
            patch.object(sweep, "ProcessPoolExecutor", WaitBeforeNextSubmit),
            patch.object(sweep, "_check_serialized", _check_or_die),
            contextlib.redirect_stdout(progress),
        ):
            output = Path(directory)
            report = sweep._run(
                block,
                plan,
                plan.variants,
                output,
                4,
                1,
                output,
                pdk_lib.Pdk(pdk_pb2.Pdk(name="stub")),
            )
            saved = text_format.Parse(
                (output / "report.txtpb").read_text(), sweep_pb2.SweepReport()
            )
        self.assertEqual(report, saved)
        self.assertEqual([variant.name for variant in report.variants], names)
        self.assertEqual(
            [variant.error for variant in report.variants],
            [
                "",
                "its worker process died, probably for lack of memory, even "
                "checked alone; simulate fewer conditions at once (--workers)",
                "",
                "",
            ],
        )
        self.assertEqual(
            list(attempts.values()),
            [
                ["done", "dies", "later"],
                ["dies", "later"],
                ["dies"],
                ["later"],
                ["last"],
            ],
        )
        retries = [
            line
            for line in progress.getvalue().splitlines()
            if line.startswith("A worker")
        ]
        self.assertEqual(
            retries,
            [
                "A worker process died, probably for lack of memory; checking "
                f"the 3 unfinished variant(s) again, {jobs} at once"
                for jobs in (2, 1)
            ],
        )


if __name__ == "__main__":
    unittest.main()
