# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `answers_tool` binary to Python's `check_estimates.filled`,
`planned_estimates.take`, `descriptor_answers.record`, `taken_estimates.read`,
and `estimates.parsed`: raw output bytes for both PDKs' pool answers (defaults,
empty taken-estimates, decline, overrides) and sign-off tool configurations
(with and without estimates), `-0.0` float presence, filename-derived estimate
names on unknown-field refusals, refusal wording parity, and strict refusal of
unknown fields on all protobuf inputs."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import taken_estimates
from ledare.pdk import (
    check_estimates,
    descriptor_answers,
    estimate_part_pb2,
    estimates,
    estimates_pb2,
    pdk_pb2,
    planned_estimates,
    signoff_pb2,
    signoff_tool_pb2,
)

_RUNFILES = runfiles.Create()
_COLUMN = "estimated_electromigration_at_125c"
_UNKNOWN_FIELD_100 = b"\xa0\x06\x81\x00"


def _rlocation(variable: str) -> Path:
    assert _RUNFILES is not None
    located = _RUNFILES.Rlocation(os.environ[variable])
    assert located is not None, f"{variable} is not in the runfiles"
    return Path(located)


def _rlocation_list(variable: str) -> list[Path]:
    assert _RUNFILES is not None
    raw = os.environ[variable].strip()
    if not raw:
        return []
    paths: list[Path] = []
    for key in raw.split():
        located = _RUNFILES.Rlocation(key)
        assert located is not None, f"{key} (from {variable}) is not in the runfiles"
        paths.append(Path(located))
    return paths


def _taken(
    root: Path,
    declined: Sequence[str],
    overrides: Mapping[str, float],
    *,
    write_empty: bool = False,
) -> Path | None:
    if not declined and not overrides and not write_empty:
        return None
    path = root / "taken.binpb"
    path.write_bytes(taken_estimates.message(declined, overrides).SerializeToString())
    return path


def _parts(pdk: str, paths: Sequence[Path]) -> list[estimate_part_pb2.EstimatePart]:
    return [
        estimates.parsed(
            pdk,
            path.name.removeprefix(f"{pdk}_").removesuffix("_read.binpb"),
            path.read_bytes(),
            estimate_part_pb2.EstimatePart,
        )
        for path in paths
    ]


def _pdk_estimates(pdk: str, paths: Sequence[Path]) -> list[estimates_pb2.PdkEstimate]:
    return [
        estimates.parsed(
            pdk,
            path.name.removeprefix(f"{pdk}_").removesuffix("_read.binpb"),
            path.read_bytes(),
            estimates_pb2.PdkEstimate,
        )
        for path in paths
    ]


def _python_pool(
    descriptor: Path,
    planned: Sequence[Path],
    checked: Sequence[Path],
    taken: Path | None,
) -> bytes | str:
    try:
        pdk = pdk_pb2.Pdk.FromString(descriptor.read_bytes())
        declined, overrides = taken_estimates.read([taken] if taken else [])
        found = descriptor_answers.record(
            planned_estimates.take(
                pdk,
                _parts(pdk.name, planned),
                _parts(pdk.name, checked),
                declined,
                overrides,
            )
        )
    except ValueError as error:
        return str(error)
    return found.SerializeToString(deterministic=True)


def _python_signoff_tool(
    descriptor: Path,
    signoff_tool: Path,
    estimated: Sequence[Path],
) -> bytes | str:
    try:
        pdk = pdk_pb2.Pdk.FromString(descriptor.read_bytes())
        config = signoff_tool_pb2.SignoffToolConfig.FromString(
            signoff_tool.read_bytes()
        )
        if config.fills:
            raise ValueError(
                "the sign-off tool's configuration holds fills of its own: "
                "its `fills` are the estimates' records, which only the fill writes"
            )
        filled = check_estimates.filled(
            config,
            _pdk_estimates(pdk.name, estimated),
        )
        out = signoff_tool_pb2.SignoffToolConfig()
        out.CopyFrom(filled.answers)
        out.fills.extend(fill.record for fill in filled.fills)
    except ValueError as error:
        return str(error)
    return out.SerializeToString(deterministic=True)


def _rust(
    descriptor: Path,
    out: Path,
    *,
    signoff_tool: Path | None = None,
    planned: Sequence[Path] = (),
    estimates_paths: Sequence[Path] = (),
    taken: Path | None = None,
) -> bytes | str:
    argv = [
        str(_rlocation("ANSWERS_TOOL")),
        f"--descriptor={descriptor}",
        *([f"--signoff-tool={signoff_tool}"] if signoff_tool else []),
        *(f"--planned={path}" for path in planned),
        *(f"--estimate={path}" for path in estimates_paths),
        *([f"--taken-estimates={taken}"] if taken else []),
        f"--out={out}",
    ]
    ran = subprocess.run(argv, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        return ran.stderr.strip().removeprefix("answers: ")
    return out.read_bytes()


def _signoff_estimate(
    name: str, hazard: signoff_pb2.HazardAnswers
) -> estimates_pb2.PdkEstimate:
    return estimates_pb2.PdkEstimate(
        name=name,
        phrase="a phrase",
        missing="what is missing",
        basis=estimate_part_pb2.RULE_OF_THUMB,
        firmness=estimate_part_pb2.ROUGH,
        source="a source",
        signoff=hazard,
    )


class AnswersParityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))

    def test_pool_answers_raw_bytes_match_python(self) -> None:
        for pdk in ("GF180MCUD", "SKY130A"):
            descriptor = _rlocation(f"{pdk}_DESCRIPTOR")
            planned = _rlocation_list(f"{pdk}_PLANNED")
            with self.subTest(pdk=pdk, case="default"):
                rust = _rust(
                    descriptor, self.root / f"{pdk}_def.binpb", planned=planned
                )
                python = _python_pool(descriptor, planned, [], None)
                assert isinstance(python, bytes), python
                self.assertEqual(rust, python)
            with self.subTest(pdk=pdk, case="empty_taken"):
                empty_taken = _taken(self.root, (), {}, write_empty=True)
                rust = _rust(
                    descriptor,
                    self.root / f"{pdk}_empty_taken.binpb",
                    planned=planned,
                    taken=empty_taken,
                )
                python = _python_pool(descriptor, planned, [], empty_taken)
                assert isinstance(python, bytes), python
                self.assertEqual(rust, python)

        sky_desc = _rlocation("SKY130A_DESCRIPTOR")
        sky_planned = _rlocation_list("SKY130A_PLANNED")
        cases: list[tuple[str, Sequence[str], Mapping[str, float]]] = [
            ("declined", (_COLUMN,), {}),
            ("override_0_25", (), {_COLUMN: 0.25}),
            ("override_0_5", (), {_COLUMN: 0.5}),
        ]
        for label, declined, overrides in cases:
            with self.subTest(case=label):
                taken = _taken(self.root, declined, overrides)
                rust = _rust(
                    sky_desc,
                    self.root / f"sky_{label}.binpb",
                    planned=sky_planned,
                    taken=taken,
                )
                python = _python_pool(sky_desc, sky_planned, [], taken)
                assert isinstance(python, bytes), python
                self.assertEqual(rust, python)

    def test_signoff_tool_raw_bytes_match_python(self) -> None:
        for pdk in ("GF180MCUD", "SKY130A"):
            descriptor = _rlocation(f"{pdk}_DESCRIPTOR")
            own = _rlocation(f"{pdk}_SIGNOFF_TOOL_OWN")
            est_paths = _rlocation_list(f"{pdk}_SIGNOFF_ESTIMATES")
            with self.subTest(pdk=pdk, case="with_estimates"):
                rust = _rust(
                    descriptor,
                    self.root / f"{pdk}_signoff.binpb",
                    signoff_tool=own,
                    estimates_paths=est_paths,
                )
                python = _python_signoff_tool(descriptor, own, est_paths)
                assert isinstance(python, bytes), python
                self.assertEqual(rust, python)
            with self.subTest(pdk=pdk, case="no_estimates"):
                rust = _rust(
                    descriptor,
                    self.root / f"{pdk}_signoff_empty.binpb",
                    signoff_tool=own,
                )
                python = _python_signoff_tool(descriptor, own, [])
                assert isinstance(python, bytes), python
                self.assertEqual(rust, python)

    def test_negative_zero_double_presence_matches_python(self) -> None:
        desc_path = self.root / "pdk.binpb"
        desc_path.write_bytes(pdk_pb2.Pdk(name="p").SerializeToString())

        # PDK answers `limits`, estimate gives `-0.0` -> both refuse with `-0.0`.
        tap_own = self.root / "tap_own.binpb"
        tap_own.write_bytes(
            signoff_tool_pb2.SignoffToolConfig(
                tap_contacts=signoff_pb2.TapContacts(
                    limits=signoff_pb2.TapContactArea(at_least_fraction=0.1)
                )
            ).SerializeToString()
        )
        tap_est_neg0 = self.root / "p_estimated_tap_neg0_read.binpb"
        tap_est_neg0.write_bytes(
            _signoff_estimate(
                "estimated_tap_neg0",
                signoff_pb2.HazardAnswers(
                    tap_contacts=signoff_pb2.TapContacts(
                        limits=signoff_pb2.TapContactArea(at_least_fraction=-0.0)
                    )
                ),
            ).SerializeToString()
        )
        rust = _rust(
            desc_path,
            self.root / "out_tap_refuse.binpb",
            signoff_tool=tap_own,
            estimates_paths=[tap_est_neg0],
        )
        python = _python_signoff_tool(desc_path, tap_own, [tap_est_neg0])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)
        assert isinstance(rust, str)
        self.assertIn("-0.0", rust)

        # PDK answers `unchecked`, estimate gives `-0.0` -> raw bytes match.
        tap_own_unchecked = self.root / "tap_own_unchecked.binpb"
        tap_own_unchecked.write_bytes(
            signoff_tool_pb2.SignoffToolConfig(
                tap_contacts=signoff_pb2.TapContacts(
                    unchecked=pdk_pb2.Unchecked(reason="left out")
                )
            ).SerializeToString()
        )
        rust = _rust(
            desc_path,
            self.root / "out_tap_neg0.binpb",
            signoff_tool=tap_own_unchecked,
            estimates_paths=[tap_est_neg0],
        )
        python = _python_signoff_tool(desc_path, tap_own_unchecked, [tap_est_neg0])
        assert isinstance(python, bytes), python
        self.assertEqual(rust, python)

        # ConductorSquares.at_most_squares = -0.0 when PDK answers `limits` -> refused.
        cov_own = self.root / "cov_own.binpb"
        cov_own.write_bytes(
            signoff_tool_pb2.SignoffToolConfig(
                contact_coverage=signoff_pb2.ContactCoverage(
                    limits=signoff_pb2.ContactCoverageRules(
                        conductors=[
                            signoff_pb2.ConductorSquares(
                                layer="poly", at_most_squares=1.0
                            )
                        ]
                    )
                )
            ).SerializeToString()
        )
        cov_est_neg0 = self.root / "p_estimated_cov_neg0_read.binpb"
        cov_est_neg0.write_bytes(
            _signoff_estimate(
                "estimated_cov_neg0",
                signoff_pb2.HazardAnswers(
                    contact_coverage=signoff_pb2.ContactCoverage(
                        limits=signoff_pb2.ContactCoverageRules(
                            conductors=[
                                signoff_pb2.ConductorSquares(
                                    layer="poly", at_most_squares=-0.0
                                )
                            ]
                        )
                    )
                ),
            ).SerializeToString()
        )
        rust = _rust(
            desc_path,
            self.root / "out_cov_refuse.binpb",
            signoff_tool=cov_own,
            estimates_paths=[cov_est_neg0],
        )
        python = _python_signoff_tool(desc_path, cov_own, [cov_est_neg0])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)
        assert isinstance(rust, str)
        self.assertIn("-0.0", rust)

        # PDK answers `unchecked`, estimate gives `-0.0` -> raw bytes match.
        cov_own_unchecked = self.root / "cov_own_unchecked.binpb"
        cov_own_unchecked.write_bytes(
            signoff_tool_pb2.SignoffToolConfig(
                contact_coverage=signoff_pb2.ContactCoverage(
                    unchecked=pdk_pb2.Unchecked(reason="left out")
                )
            ).SerializeToString()
        )
        rust = _rust(
            desc_path,
            self.root / "out_cov_neg0.binpb",
            signoff_tool=cov_own_unchecked,
            estimates_paths=[cov_est_neg0],
        )
        python = _python_signoff_tool(desc_path, cov_own_unchecked, [cov_est_neg0])
        assert isinstance(python, bytes), python
        self.assertEqual(rust, python)

    def test_refusals_and_filename_derived_names_match_python(self) -> None:
        sky_desc = _rlocation("SKY130A_DESCRIPTOR")
        sky_own = _rlocation("SKY130A_SIGNOFF_TOOL_OWN")
        sky_planned = _rlocation_list("SKY130A_PLANNED")

        # Unknown field on EstimatePart with filename != embedded name.
        part_path = self.root / "sky130A_from_part_filename_read.binpb"
        part_path.write_bytes(
            estimate_part_pb2.EstimatePart(name="embedded_part").SerializeToString()
            + _UNKNOWN_FIELD_100
        )
        rust = _rust(
            sky_desc,
            self.root / "out_part_unk.binpb",
            estimates_paths=[part_path],
        )
        python = _python_pool(sky_desc, [], [part_path], None)
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)
        assert isinstance(rust, str)
        self.assertIn("from_part_filename", rust)

        # Unknown field on PdkEstimate with filename != embedded name.
        pdk_est_path = self.root / "sky130A_from_est_filename_read.binpb"
        pdk_est_path.write_bytes(
            estimates_pb2.PdkEstimate(name="embedded_est").SerializeToString()
            + _UNKNOWN_FIELD_100
        )
        rust = _rust(
            sky_desc,
            self.root / "out_est_unk.binpb",
            signoff_tool=sky_own,
            estimates_paths=[pdk_est_path],
        )
        python = _python_signoff_tool(sky_desc, sky_own, [pdk_est_path])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)
        assert isinstance(rust, str)
        self.assertIn("from_est_filename", rust)

        # Drawn hazard in EstimatePart.
        drawn_part = self.root / "sky130A_estimated_tap_read.binpb"
        drawn_part.write_bytes(
            estimate_part_pb2.EstimatePart(
                name="estimated_tap",
                phrase="p",
                missing="m",
                basis=estimate_part_pb2.RULE_OF_THUMB,
                firmness=estimate_part_pb2.ROUGH,
                source="s",
                signoff=pdk_pb2.DescriptorSignoff(
                    tap_distance=pdk_pb2.TapDistance(
                        unchecked=pdk_pb2.Unchecked(reason="w")
                    )
                ),
            ).SerializeToString()
        )
        rust = _rust(
            sky_desc,
            self.root / "out_drawn_part.binpb",
            estimates_paths=[drawn_part],
        )
        python = _python_pool(sky_desc, [], [drawn_part], None)
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)

        # Stranger declined estimate in --taken-estimates.
        stranger_taken = _taken(self.root, ("estimated_stranger",), {})
        rust = _rust(
            sky_desc,
            self.root / "out_stranger.binpb",
            planned=sky_planned,
            taken=stranger_taken,
        )
        python = _python_pool(sky_desc, sky_planned, [], stranger_taken)
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)

        # SignoffToolConfig with fills already present.
        with_fills = self.root / "with_fills.binpb"
        cfg = signoff_tool_pb2.SignoffToolConfig.FromString(sky_own.read_bytes())
        cfg.fills.add(hazard="well_bias", estimate="estimated_well_bias")
        with_fills.write_bytes(cfg.SerializeToString())
        rust = _rust(
            sky_desc,
            self.root / "out_fills.binpb",
            signoff_tool=with_fills,
        )
        python = _python_signoff_tool(sky_desc, with_fills, [])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)

        # Mixing --signoff-tool with --planned or --taken-estimates.
        err = _rust(
            sky_desc,
            self.root / "out_mix_planned.binpb",
            signoff_tool=sky_own,
            planned=sky_planned,
        )
        self.assertEqual(
            err,
            "the sign-off tool's configuration is filled from the estimates of its own "
            "hazards alone: --planned and --taken-estimates are the pools' answers'",
        )
        empty_taken = _taken(self.root, (), {}, write_empty=True)
        err = _rust(
            sky_desc,
            self.root / "out_mix_taken.binpb",
            signoff_tool=sky_own,
            taken=empty_taken,
        )
        self.assertEqual(
            err,
            "the sign-off tool's configuration is filled from the estimates of its own "
            "hazards alone: --planned and --taken-estimates are the pools' answers'",
        )

        # Drawn hazard and absent hazard in SignoffToolConfig mode.
        drawn_est = self.root / "sky130A_estimated_drawn_read.binpb"
        drawn_est.write_bytes(
            _signoff_estimate(
                "estimated_drawn",
                signoff_pb2.HazardAnswers(
                    tap_distance=pdk_pb2.TapDistance(
                        unchecked=pdk_pb2.Unchecked(reason="w")
                    )
                ),
            ).SerializeToString()
        )
        rust = _rust(
            sky_desc,
            self.root / "out_drawn_est.binpb",
            signoff_tool=sky_own,
            estimates_paths=[drawn_est],
        )
        python = _python_signoff_tool(sky_desc, sky_own, [drawn_est])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)

        absent_est = self.root / "sky130A_estimated_absent_read.binpb"
        absent_est.write_bytes(
            _signoff_estimate(
                "estimated_absent",
                signoff_pb2.HazardAnswers(
                    voltages=pdk_pb2.Voltages(unchecked=pdk_pb2.Unchecked(reason="w"))
                ),
            ).SerializeToString()
        )
        rust = _rust(
            sky_desc,
            self.root / "out_absent_est.binpb",
            signoff_tool=sky_own,
            estimates_paths=[absent_est],
        )
        python = _python_signoff_tool(sky_desc, sky_own, [absent_est])
        self.assertIsInstance(python, str)
        self.assertEqual(rust, python)

    def test_refuses_unknown_fields_on_descriptor_signoff_tool_and_taken(self) -> None:
        sky_desc = _rlocation("SKY130A_DESCRIPTOR")
        sky_own = _rlocation("SKY130A_SIGNOFF_TOOL_OWN")

        bad_desc = self.root / "bad_desc.binpb"
        bad_desc.write_bytes(sky_desc.read_bytes() + _UNKNOWN_FIELD_100)
        err = _rust(bad_desc, self.root / "out_bad_desc.binpb")
        self.assertIsInstance(err, str)
        assert isinstance(err, str)
        self.assertIn("failed to decode ledare.Pdk", err)

        bad_own = self.root / "bad_own.binpb"
        bad_own.write_bytes(sky_own.read_bytes() + _UNKNOWN_FIELD_100)
        err = _rust(
            sky_desc,
            self.root / "out_bad_own.binpb",
            signoff_tool=bad_own,
        )
        self.assertIsInstance(err, str)
        assert isinstance(err, str)
        self.assertIn("failed to decode ledare.SignoffToolConfig", err)

        bad_taken = self.root / "bad_taken.binpb"
        bad_taken.write_bytes(_UNKNOWN_FIELD_100)
        err = _rust(
            sky_desc,
            self.root / "out_bad_taken.binpb",
            taken=bad_taken,
        )
        self.assertIsInstance(err, str)
        assert isinstance(err, str)
        self.assertIn("failed to decode ledare.TakenEstimates", err)


if __name__ == "__main__":
    unittest.main()
