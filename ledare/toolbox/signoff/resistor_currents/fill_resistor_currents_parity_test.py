# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_resistor_currents` binary and `resistor_currents_config`
rule to exact raw-byte merge and refusal parity with Python
`check_estimates.filled`, and verifies that both report programs measure against
filled 0.5 mA/um estimates rather than returning `unanswered: true`."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare.pdk import (
    answers_files,
    check_estimates,
    estimate_part_pb2,
    estimates_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.pdk import testing as pdk_testing
from ledare.quantity import quantity_pb2
from ledare.signoff import pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.flat_devices import flat_devices
from ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ledare.signoff.testing import loaded_spec
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff.resistor_currents import (
    preferred_resistor_currents_program,
    resistor_currents_program,
)

_RUNFILES = runfiles.Create()
GF180 = pdk_testing.load("gf180mcuD")


def _rlocation(env_var: str) -> Path:
    assert _RUNFILES is not None
    raw = os.environ[env_var]
    located = _RUNFILES.Rlocation(raw)
    assert located is not None, f"missing runfile for {env_var}={raw!r}"
    return Path(located)


def _unchecked_own(reason: str = "not published") -> signoff_pb2.ResistorCurrents:
    return signoff_pb2.ResistorCurrents(unchecked=pdk_pb2.Unchecked(reason=reason))


def _limits(
    *,
    ma_per_um: float = 0.5,
    guideline: bool = False,
    source: str = "estimated source",
    device_class: str = "poly_high",
) -> signoff_pb2.ResistorCurrents:
    kind = (
        pdk_pb2.VoltageFigures.PREFERRED_USE
        if guideline
        else pdk_pb2.VoltageFigures.RELIABILITY
    )
    return signoff_pb2.ResistorCurrents(
        source=source,
        guideline=guideline,
        limits=signoff_pb2.ResistorCurrentFigures(
            kind=kind,
            resistors=[
                signoff_pb2.ResistorCurrentFigure(
                    device_class=device_class,
                    at_most=quantity_pb2.Quantity(value=ma_per_um, unit="mA/um"),
                )
            ],
        ),
    )


def _make_estimate(
    name: str,
    signoff: signoff_pb2.HazardAnswers | None = None,
    *,
    firmness: estimate_part_pb2.Firmness = estimate_part_pb2.ROUGH,
    basis: estimate_part_pb2.Basis = estimate_part_pb2.OTHER_PDK_FIGURE,
) -> estimates_pb2.PdkEstimate:
    est = estimates_pb2.PdkEstimate(
        name=name,
        phrase="resistor current density",
        missing="missing from manual",
        basis=basis,
        firmness=firmness,
        source="other PDK",
    )
    if signoff is not None:
        est.signoff.CopyFrom(signoff)
    return est


def _run_python(
    hazard: str,
    own: signoff_pb2.ResistorCurrents,
    estimates: Sequence[estimates_pb2.PdkEstimate],
) -> bytes | str:
    catalogue = signoff_pb2.HazardAnswers()
    getattr(catalogue, hazard).CopyFrom(own)
    try:
        filled = check_estimates.filled(catalogue, estimates)
        for fill in filled.fills:
            _ = fill.record
    except (check_estimates.FillError, KeyError) as err:
        return str(err)
    return getattr(filled.answers, hazard).SerializeToString(deterministic=True)


def _run_rust(
    hazard: str,
    own: signoff_pb2.ResistorCurrents,
    estimates: Sequence[estimates_pb2.PdkEstimate],
) -> bytes | str:
    filler = _rlocation("FILL_RESISTOR_CURRENTS")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        own_path = root / "own.binpb"
        out_path = root / "out.binpb"
        own_path.write_bytes(own.SerializeToString(deterministic=True))
        args = [
            str(filler),
            f"--hazard={hazard}",
            f"--resistor-currents={own_path}",
            f"--out={out_path}",
        ]
        for index, part in enumerate(estimates):
            part_path = root / f"est_{index}.binpb"
            part_path.write_bytes(part.SerializeToString(deterministic=True))
            args.append(f"--estimate={part_path}")
        proc = subprocess.run(args, capture_output=True, text=True, check=False)
        if proc.returncode != 0:
            return proc.stderr.strip()
        return out_path.read_bytes()


def _made_up_currents(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    resistors = [
        flat
        for flat, _, device in flat_devices(spec.dut)
        if device.WhichOneof("kind") == "pdk_resistor"
    ]
    return {
        At("midway", condition.describe()): {
            flat: {"a": 3e-4, "b": -2e-4, "body": -1e-4} for flat in resistors
        }
        for condition in conditions
    }


def _run_report(
    program: str, config_path: Path
) -> resistor_currents_report_pb2.ResistorCurrentsReport:
    spec = loaded_spec(GF180)
    # The readings of the check of the program's hazard, of its kind, as the
    # readings action writes each check's file.
    hazard = (
        preferred_resistor_currents_program.HAZARD
        if program == preferred_resistor_currents_program.PROGRAM
        else resistor_currents_program.HAZARD
    )
    readings = pool_readings.of_spec(
        spec, "//t", "gf180mcuD", hazard, currents=_made_up_currents
    ).complete()
    found = programs.run(
        program,
        [
            "report",
            "--circuit={circuit}",
            "--pdk=gf180mcuD",
            "--descriptor={descriptor}",
            f"--config={config_path}",
            "--block=//t",
            "--readings={readings}",
            f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
            "--report={report}",
        ],
        {
            "circuit": spec.dut.package.SerializeToString(),
            "descriptor": GF180.descriptor.SerializeToString(),
            "readings": readings.SerializeToString(deterministic=True),
        },
        ["report"],
    )
    return resistor_currents_report_pb2.ResistorCurrentsReport.FromString(
        found["report"]
    )


class FillResistorCurrentsParityTest(unittest.TestCase):
    def _assert_same_success(
        self,
        hazard: str,
        own: signoff_pb2.ResistorCurrents,
        estimates: Sequence[estimates_pb2.PdkEstimate],
    ) -> bytes:
        py_result = _run_python(hazard, own, estimates)
        rs_result = _run_rust(hazard, own, estimates)
        self.assertNotIsInstance(py_result, str, f"Python failed: {py_result}")
        self.assertNotIsInstance(rs_result, str, f"Rust failed: {rs_result}")
        assert isinstance(py_result, bytes)
        assert isinstance(rs_result, bytes)
        self.assertEqual(
            rs_result,
            py_result,
            f"raw ResistorCurrents bytes mismatch for {hazard}:\n"
            f"Rust ({len(rs_result)} B): {rs_result!r}\n"
            f"Python ({len(py_result)} B): {py_result!r}",
        )
        return rs_result

    def _assert_same_refusal(
        self,
        hazard: str,
        own: signoff_pb2.ResistorCurrents,
        estimates: Sequence[estimates_pb2.PdkEstimate],
        expected_substring: str,
    ) -> None:
        py_result = _run_python(hazard, own, estimates)
        rs_result = _run_rust(hazard, own, estimates)
        self.assertIsInstance(
            py_result, str, f"Python unexpectedly succeeded: {py_result!r}"
        )
        self.assertIsInstance(
            rs_result, str, f"Rust unexpectedly succeeded: {rs_result!r}"
        )
        assert isinstance(py_result, str)
        assert isinstance(rs_result, str)
        self.assertIn(expected_substring, py_result)
        self.assertIn(expected_substring, rs_result)

    def test_reviewer_case_estimates_fill_both_hazards_and_reports_measure(
        self,
    ) -> None:
        """A downstream PDK estimating 0.5 mA/um for both `resistor_currents`
        and `preferred_resistor_currents`: raw config bytes match Python
        `check_estimates.filled`, and both report programs measure against
        0.5 mA/um instead of returning `unanswered: true`."""
        own = _unchecked_own("No resistor current density published")
        for hazard, env_read, env_built, program, guideline in (
            (
                "resistor_currents",
                "EST_RC_READ",
                "EST_RC_CONFIG",
                resistor_currents_program.PROGRAM,
                False,
            ),
            (
                "preferred_resistor_currents",
                "EST_PRC_READ",
                "EST_PRC_CONFIG",
                preferred_resistor_currents_program.PROGRAM,
                True,
            ),
        ):
            with self.subTest(hazard=hazard):
                est = estimates_pb2.PdkEstimate.FromString(
                    _rlocation(env_read).read_bytes()
                )
                expected_bytes = self._assert_same_success(hazard, own, [est])
                built_path = _rlocation(env_built)
                self.assertEqual(built_path.read_bytes(), expected_bytes)

                report = _run_report(program, built_path)
                self.assertFalse(report.unanswered)
                self.assertEqual(report.unchecked, "")
                self.assertEqual(report.error, "")
                self.assertEqual(report.guideline, guideline)
                self.assertEqual([r.item for r in report.resistors], ["R1"])
                self.assertAlmostEqual(report.resistors[0].limit_ma_per_um, 0.5)
                self.assertAlmostEqual(report.resistors[0].ratio, 0.6)
                self.assertFalse(report.resistors[0].over)

    def test_unfilled_unchecked_config_reports_unanswered(self) -> None:
        own = _unchecked_own("No resistor current density published")
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "unchecked.binpb"
            cfg.write_bytes(own.SerializeToString(deterministic=True))
            for program in (
                resistor_currents_program.PROGRAM,
                preferred_resistor_currents_program.PROGRAM,
            ):
                report = _run_report(program, cfg)
                self.assertTrue(report.unanswered)
                self.assertEqual(
                    report.unchecked,
                    "gf180mcuD answers it unchecked: No resistor current density published",
                )

    def test_unestimated_cases_match_python_raw_bytes(self) -> None:
        self._assert_same_success("resistor_currents", _unchecked_own(), [])
        self._assert_same_success("preferred_resistor_currents", _unchecked_own(), [])
        self._assert_same_success("resistor_currents", _limits(ma_per_um=1.0), [])
        self._assert_same_success(
            "preferred_resistor_currents", _limits(ma_per_um=0.1, guideline=True), []
        )

    def test_bundled_pdks_unestimated_configs_match_python_and_their_own(self) -> None:
        for hazard, own_var, config_var in (
            ("resistor_currents", "GF180MCUD_RC_OWN", "GF180MCUD_RC_CONFIG"),
            ("resistor_currents", "SKY130A_RC_OWN", "SKY130A_RC_CONFIG"),
            (
                "preferred_resistor_currents",
                "SKY130A_PRC_OWN",
                "SKY130A_PRC_CONFIG",
            ),
        ):
            with self.subTest(config=config_var):
                own = signoff_pb2.ResistorCurrents.FromString(
                    _rlocation(own_var).read_bytes()
                )
                expected = self._assert_same_success(hazard, own, [])
                self.assertEqual(_rlocation(config_var).read_bytes(), expected)

    def test_whole_hazard_fill_with_empty_limits_followup_succeeds(self) -> None:
        own = _unchecked_own()
        whole = _make_estimate(
            "estimated_whole",
            signoff_pb2.HazardAnswers(resistor_currents=_limits(ma_per_um=0.5)),
        )
        empty = _make_estimate(
            "estimated_empty",
            signoff_pb2.HazardAnswers(
                resistor_currents=signoff_pb2.ResistorCurrents(
                    limits=signoff_pb2.ResistorCurrentFigures()
                )
            ),
        )
        self._assert_same_success("resistor_currents", own, [whole, empty])

    def test_refusal_cases_match_python(self) -> None:
        own_limits = _limits(ma_per_um=1.0)
        own_unchecked = _unchecked_own()

        # Duplicate whole-hazard fill via inner resistor entry after whole fill.
        whole = _make_estimate(
            "estimated_first",
            signoff_pb2.HazardAnswers(resistor_currents=_limits(ma_per_um=0.5)),
        )
        inner = _make_estimate(
            "estimated_second",
            signoff_pb2.HazardAnswers(
                resistor_currents=signoff_pb2.ResistorCurrents(
                    limits=signoff_pb2.ResistorCurrentFigures(
                        resistors=[
                            signoff_pb2.ResistorCurrentFigure(
                                device_class="poly_high",
                                at_most=quantity_pb2.Quantity(value=0.3, unit="mA/um"),
                            )
                        ]
                    )
                )
            ),
        )
        self._assert_same_refusal(
            "resistor_currents",
            own_unchecked,
            [whole, inner],
            "which estimated_first fills already: two estimates fill one figure",
        )

        # Duplicate whole-hazard fill via second whole-hazard estimate (stray source).
        second_whole = _make_estimate(
            "estimated_second",
            signoff_pb2.HazardAnswers(resistor_currents=_limits(ma_per_um=0.3)),
        )
        self._assert_same_refusal(
            "resistor_currents",
            own_unchecked,
            [whole, second_whole],
            "which estimated_first fills already: two estimates fill one figure",
        )

        # Overwriting PDK's own limits with an inner resistor figure.
        self._assert_same_refusal(
            "resistor_currents",
            own_limits,
            [inner],
            "its own figure always wins",
        )

        # Stray source on limits-answered PDK.
        stray_source = _make_estimate(
            "estimated_stray",
            signoff_pb2.HazardAnswers(
                resistor_currents=signoff_pb2.ResistorCurrents(
                    source="override", limits=signoff_pb2.ResistorCurrentFigures()
                )
            ),
        )
        self._assert_same_refusal(
            "resistor_currents",
            own_limits,
            [stray_source],
            "resistor_currents's source",
        )

        # Kind set on ResistorCurrentFigures.
        with_kind = _make_estimate(
            "estimated_kind",
            signoff_pb2.HazardAnswers(
                resistor_currents=signoff_pb2.ResistorCurrents(
                    limits=signoff_pb2.ResistorCurrentFigures(
                        kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY
                    )
                )
            ),
        )
        self._assert_same_refusal(
            "resistor_currents", own_limits, [with_kind], "resistor_currents: kind"
        )

        # Unknown resistor device class.
        unknown_class = _make_estimate(
            "estimated_unknown",
            signoff_pb2.HazardAnswers(
                resistor_currents=signoff_pb2.ResistorCurrents(
                    limits=signoff_pb2.ResistorCurrentFigures(
                        resistors=[
                            signoff_pb2.ResistorCurrentFigure(
                                device_class="missing_class",
                                at_most=quantity_pb2.Quantity(value=0.5, unit="mA/um"),
                            )
                        ]
                    )
                )
            ),
        )
        self._assert_same_refusal(
            "resistor_currents", own_limits, [unknown_class], "which the PDK doesn't"
        )

        # Deck-answered PDK.
        deck_own = signoff_pb2.ResistorCurrents(
            deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["R.1"])
        )
        self._assert_same_refusal(
            "resistor_currents", deck_own, [whole], "answers by deck"
        )

        # Unset PDK answer.
        self._assert_same_refusal(
            "resistor_currents",
            signoff_pb2.ResistorCurrents(),
            [whole],
            "which the PDK doesn't answer",
        )

        # Estimate giving unchecked.
        unchecked_est = _make_estimate(
            "estimated_unchecked",
            signoff_pb2.HazardAnswers(resistor_currents=_unchecked_own()),
        )
        self._assert_same_refusal(
            "resistor_currents",
            own_unchecked,
            [unchecked_est],
            "an estimate gives a figure or a rule",
        )

        # Non-signoff estimate.
        non_signoff = _make_estimate("estimated_none")
        self._assert_same_refusal(
            "resistor_currents",
            own_unchecked,
            [non_signoff],
            "is no estimate of a check's figures",
        )

        # Empty signoff.
        empty_signoff = _make_estimate(
            "estimated_empty_signoff", signoff_pb2.HazardAnswers()
        )
        self._assert_same_refusal(
            "resistor_currents", own_unchecked, [empty_signoff], "fills nothing"
        )

        # Drawn hazard (`tap_distance`).
        drawn_est = _make_estimate(
            "estimated_tap",
            signoff_pb2.HazardAnswers(
                tap_distance=pdk_pb2.TapDistance(
                    unchecked=pdk_pb2.Unchecked(reason="r")
                )
            ),
        )
        self._assert_same_refusal(
            "resistor_currents",
            own_unchecked,
            [drawn_est],
            "by whose figures the rows draw",
        )

        # Foreign hazard (`preferred_resistor_currents` in a `resistor_currents` fill).
        foreign_est = _make_estimate(
            "estimated_foreign",
            signoff_pb2.HazardAnswers(
                preferred_resistor_currents=_limits(ma_per_um=0.5, guideline=True)
            ),
        )
        self._assert_same_refusal(
            "resistor_currents",
            own_unchecked,
            [foreign_est],
            "which the PDK doesn't answer",
        )


if __name__ == "__main__":
    unittest.main()
