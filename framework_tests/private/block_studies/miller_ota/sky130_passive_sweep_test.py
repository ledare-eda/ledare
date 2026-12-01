# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Passive characterization keeps its model provenance and distinct runs."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from framework_tests.private.block_studies.miller_ota import (
    sky130_passive_sweep as tool,
)
from ledare import threads
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2

# The tool run through its binary's main module, which `threads_main`
# writes, as `bazel run` runs it, asked only for its usage: what its
# environment holds of the threads' caps as it exits, and whether it
# imported numpy, which the sweep does.
_PROBE = """\
import atexit, json, os, runpy, sys
from ledare import threads
atexit.register(lambda: print(json.dumps({
    "caps": {name: os.environ.get(name) for name in threads.CAPS},
    "numpy": "numpy" in sys.modules,
})))
sys.argv = ["sky130_passive_sweep_run.py", "--help"]
runpy.run_module("framework_tests.private.block_studies.miller_ota.sky130_passive_sweep_run", run_name="__main__")
"""


def _pdk() -> pdk_lib.Pdk:
    descriptor = pdk_pb2.Pdk(name="sky130A")
    # The mixed corners deliberately have names unlike their model sections.
    for name, section in (("tt", "tt"), ("fs", "sf"), ("sf", "fs")):
        corner = descriptor.simulation.corners.add(name=name)
        for passives in ("hh", "hl", "lh", "ll", "tt"):
            corner.passive_corners.add(name=passives).libs.add(
                file="sky130.lib.spice",
                section=(
                    section
                    if passives == "tt"
                    else passives
                    if section == "tt"
                    else f"{section}_{passives}"
                ),
            )
    return pdk_lib.Pdk(descriptor)


class PassiveSweepTest(unittest.TestCase):
    def test_runs_keep_separate_results_and_exact_model_selection(self) -> None:
        pdk = _pdk()
        original = pdk.descriptor.SerializeToString()
        destinations: list[Path] = []

        def run(arguments: list[str]) -> int:
            output = Path(
                next(
                    a.removeprefix("--out=")
                    for a in arguments
                    if a.startswith("--out=")
                )
            )
            destinations.append(output)
            saved = text_format.Parse((output / "pdk.txtpb").read_text(), pdk_pb2.Pdk())
            self.assertEqual(saved, pdk_lib.load("sky130A").descriptor)
            self.assertIn("study.txtpb", arguments)
            self.assertIn("--jobs=2", arguments)
            self.assertIn("--workers=3", arguments)
            return 0

        with tempfile.TemporaryDirectory() as directory:
            with (
                patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": directory}),
                patch.object(pdk_lib, "load", return_value=pdk) as loader,
                patch.object(tool.sweep, "main", side_effect=run),
            ):
                for corner in ("ll", "lh"):
                    self.assertEqual(
                        tool.main(
                            [
                                "--passives",
                                corner,
                                "study.txtpb",
                                "--jobs",
                                "2",
                                "--workers",
                                "3",
                            ]
                        ),
                        0,
                    )
                    self.assertIs(pdk_lib.load, loader)
            self.assertNotEqual(destinations[0], destinations[1])
            for destination, suffix in zip(destinations, ("ll", "lh"), strict=True):
                saved = text_format.Parse(
                    (destination / "pdk.txtpb").read_text(), pdk_pb2.Pdk()
                )
                sections = {
                    c.name: next(
                        p.libs[0].section for p in c.passive_corners if p.name == "tt"
                    )
                    for c in saved.simulation.corners
                }
                self.assertEqual(
                    sections, {"tt": suffix, "fs": f"sf_{suffix}", "sf": f"fs_{suffix}"}
                )
        self.assertEqual(pdk.descriptor.SerializeToString(), original)

    def test_explicit_output_cannot_mix_model_selections(self) -> None:
        with (
            tempfile.TemporaryDirectory() as directory,
            patch.object(pdk_lib, "load", return_value=_pdk()),
            patch.object(tool.sweep, "main", return_value=0) as main,
        ):
            args = ["study.txtpb", f"--out={directory}"]
            tool.main(["--passives=ll", *args])
            # Without --workers, the sweep's own default.
            (forwarded,), _ = main.call_args
            self.assertFalse(any(a.startswith("--workers") for a in forwarded))
            with self.assertRaisesRegex(ValueError, "another PDK"):
                tool.main(["--passives=lh", *args])

    def test_failed_sweep_restores_the_loader(self) -> None:
        with (
            tempfile.TemporaryDirectory() as directory,
            patch.object(pdk_lib, "load", return_value=_pdk()) as loader,
            patch.object(tool.sweep, "main", side_effect=RuntimeError("failed sweep")),
        ):
            with self.assertRaisesRegex(RuntimeError, "failed sweep"):
                tool.main(["--passives=hl", "study.txtpb", f"--out={directory}"])
            self.assertIs(pdk_lib.load, loader)

    def test_its_binary_holds_the_threads_to_one(self) -> None:
        """Its binary's main module sets the caps before the tool imports
        the sweep and numpy (threads.run refuses otherwise), so that the
        variants' worker processes, which inherit them, each start one
        thread for BLAS and OpenMP, in an environment that, as `bazel
        run`'s, doesn't hold them."""
        env = {k: v for k, v in os.environ.items() if k not in threads.CAPS}
        env["PYTHONPATH"] = os.pathsep.join(sys.path)
        done = subprocess.run(
            [sys.executable, "-c", _PROBE],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("--passives", done.stdout)
        printed = json.loads(done.stdout.splitlines()[-1])
        self.assertEqual(printed["caps"], {name: "1" for name in threads.CAPS})
        self.assertTrue(printed["numpy"])


if __name__ == "__main__":
    unittest.main()
