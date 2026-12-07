# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_matching` binary to check_estimates.py's `filled`,
which filled each PDK's `matching` answers set (answers.py) before 2.18 of
proposals/done/pdk_packages.md: of each PDK's own matching figures and its
estimates of `matching`, the filled figures, poly's resistance beside them
and each fill's record byte for byte, as the PDK's built configuration holds
them too; and of made-up estimates, the same fills and the same refusals in
the same words."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    estimates_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.signoff.matching import matching_config_pb2

_RUNFILES = runfiles.Create()


def _rlocation(variable: str) -> Path:
    assert _RUNFILES is not None
    located = _RUNFILES.Rlocation(os.environ[variable])
    assert located is not None, f"{variable} is not in the runfiles"
    return Path(located)


def _python(
    own: signoff_pb2.MatchingFigures,
    resistance: pdk_pb2.LayerResistance | None,
    estimated: Sequence[estimates_pb2.PdkEstimate],
) -> bytes | str:
    """The configuration as check_estimates.py fills `own`, the matching
    answers set's part of the catalogue, or its refusal's words."""
    try:
        found = check_estimates.filled(
            signoff_pb2.HazardAnswers(matching=own), estimated
        )
        records = [fill.record for fill in found.fills]
    except ValueError as error:
        return str(error)
    config = matching_config_pb2.MatchingConfig(
        matching=found.answers.matching, fills=records
    )
    if resistance is not None:
        config.poly_resistance.CopyFrom(resistance)
    return config.SerializeToString(deterministic=True)


def _rust(
    own: Path, resistance: Path | None, estimated: Sequence[Path], out: Path
) -> bytes | str:
    """The configuration as `fill_matching` writes it, or its refusal's
    words."""
    ran = subprocess.run(
        [
            str(_rlocation("FILL_MATCHING")),
            f"--figures={own}",
            *([f"--poly-resistance={resistance}"] if resistance else []),
            *(f"--estimate={path}" for path in estimated),
            f"--out={out}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if ran.returncode != 0:
        return ran.stderr.strip().removeprefix("fill_matching: ")
    found = matching_config_pb2.MatchingConfig.FromString(out.read_bytes())
    return found.SerializeToString(deterministic=True)


def _estimate(name: str, sizes: signoff_pb2.MatchedSizes) -> estimates_pb2.PdkEstimate:
    """A made-up estimate of the non-minimum size."""
    return estimates_pb2.PdkEstimate(
        name=name,
        phrase="matched-pair size",
        missing="the PDK publishes none",
        basis=estimate_part_pb2.OTHER_PDK_RULE,
        firmness=estimate_part_pb2.ROUGH,
        source="GF180MCU's MP.9",
        signoff=signoff_pb2.HazardAnswers(
            matching=signoff_pb2.MatchingFigures(sizes=sizes)
        ),
    )


class ParityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))

    def _written(self, name: str, message: Message) -> Path:
        path = self.directory / name
        path.write_bytes(message.SerializeToString())
        return path

    def test_each_pdks_configuration(self) -> None:
        """Each PDK's own figures filled from its estimates of `matching`,
        sky130A's non-minimum size from GF180MCU's MP.9 and gf180mcuD's from
        none, alike, and as the PDK's built configuration holds them."""
        for pdk, estimate_names in (
            ("gf180mcuD", ()),
            ("sky130A", ("SKY130A_ESTIMATED_MATCHED_SIZES",)),
        ):
            with self.subTest(pdk=pdk):
                prefix = pdk.upper()
                own_path = _rlocation(f"{prefix}_FIGURES")
                estimate_paths = [_rlocation(name) for name in estimate_names]
                own = signoff_pb2.MatchingFigures.FromString(own_path.read_bytes())
                built = matching_config_pb2.MatchingConfig.FromString(
                    _rlocation(f"{prefix}_CONFIG").read_bytes()
                )
                # Poly's resistance, which the fill passes on as it is: the
                # built configuration's, as a file of its own.
                resistance = built.poly_resistance
                resistance_path = self._written(f"{pdk}_poly.binpb", resistance)
                estimated = [
                    estimates_pb2.PdkEstimate.FromString(path.read_bytes())
                    for path in estimate_paths
                ]
                python = _python(own, resistance, estimated)
                assert isinstance(python, bytes), python
                rust = _rust(
                    own_path,
                    resistance_path,
                    estimate_paths,
                    self.directory / f"{pdk}.binpb",
                )
                self.assertEqual(rust, python)
                self.assertEqual(built.SerializeToString(deterministic=True), python)
                self.assertEqual(bool(built.fills), bool(estimated))

    def test_made_up_estimates_alike(self) -> None:
        """An estimate fills an unchecked size whole, with its record; and
        the PDK's own size, two estimates of one figure and an estimate that
        gives the size unchecked are refused in the same words. (One of
        another hazard the configuration, which holds `matching` alone,
        refuses as no field of its: fill_matching.rs's own tests.)"""
        unchecked = signoff_pb2.MatchedSizes(
            unchecked=pdk_pb2.Unchecked(reason="none published")
        )
        given = signoff_pb2.MatchedSizes(
            least_multiple=2, source="GF180MCU design manual", guideline=True
        )
        cases = {
            "an unchecked size filled": (
                unchecked,
                [_estimate("estimated_matched_sizes", given)],
            ),
            "the PDK's own size": (
                given,
                [_estimate("estimated_matched_sizes", given)],
            ),
            "two estimates of one figure": (
                unchecked,
                [
                    _estimate("estimated_a", given),
                    _estimate("estimated_b", given),
                ],
            ),
            "an unchecked estimate": (
                unchecked,
                [_estimate("estimated_matched_sizes", unchecked)],
            ),
        }
        for case, (sizes, estimated) in cases.items():
            with self.subTest(case=case):
                own = signoff_pb2.MatchingFigures(sizes=sizes)
                own_path = self._written("own.binpb", own)
                paths = [
                    self._written(f"estimate_{at}.binpb", estimate)
                    for at, estimate in enumerate(estimated)
                ]
                python = _python(own, None, estimated)
                rust = _rust(own_path, None, paths, self.directory / "out.binpb")
                self.assertEqual(rust, python)
        filled = _python(
            signoff_pb2.MatchingFigures(sizes=unchecked),
            None,
            cases["an unchecked size filled"][1],
        )
        assert isinstance(filled, bytes), filled
        config = matching_config_pb2.MatchingConfig.FromString(filled)
        self.assertEqual(config.matching.sizes.least_multiple, 2)
        self.assertEqual(
            [(f.hazard, f.field, f.estimate) for f in config.fills],
            [("matching", "sizes", "estimated_matched_sizes")],
        )


if __name__ == "__main__":
    unittest.main()
