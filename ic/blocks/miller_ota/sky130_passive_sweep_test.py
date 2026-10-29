"""Passive characterization keeps its model provenance and distinct runs."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from ic.blocks.miller_ota import sky130_passive_sweep as tool
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2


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
            saved = text_format.Parse(
                (output / "pdk.textproto").read_text(), pdk_pb2.Pdk()
            )
            self.assertEqual(saved, pdk_lib.load("sky130A").descriptor)
            self.assertIn("study.textproto", arguments)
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
                                "study.textproto",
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
                    (destination / "pdk.textproto").read_text(), pdk_pb2.Pdk()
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
            patch.object(tool.sweep, "main", return_value=0),
        ):
            args = ["study.textproto", f"--out={directory}"]
            tool.main(["--passives=ll", *args])
            with self.assertRaisesRegex(ValueError, "another PDK"):
                tool.main(["--passives=lh", *args])

    def test_failed_sweep_restores_the_loader(self) -> None:
        with (
            tempfile.TemporaryDirectory() as directory,
            patch.object(pdk_lib, "load", return_value=_pdk()) as loader,
            patch.object(tool.sweep, "main", side_effect=RuntimeError("failed sweep")),
        ):
            with self.assertRaisesRegex(RuntimeError, "failed sweep"):
                tool.main(["--passives=hl", "study.textproto", f"--out={directory}"])
            self.assertIs(pdk_lib.load, loader)


if __name__ == "__main__":
    unittest.main()
