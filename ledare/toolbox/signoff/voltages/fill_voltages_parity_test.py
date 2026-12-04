# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_voltages` binary to exact merge, field-presence, and
refusal parity with Python `check_estimates.filled` on synthetic and real
PDK voltage configurations."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    estimated_figure_pb2,
    pdk_pb2,
)
from ledare.quantity import quantity_pb2
from ledare.signoff.voltages import voltages_config_pb2

_RUNFILES = runfiles.Create()


def _rlocation(env_var: str) -> Path:
    assert _RUNFILES is not None
    raw = os.environ[env_var]
    located = _RUNFILES.Rlocation(raw)
    assert located is not None, f"missing runfile for {env_var}={raw!r}"
    return Path(located)


def _at_most(volts: float) -> pdk_pb2.VoltageFigure:
    return pdk_pb2.VoltageFigure(
        at_most=quantity_pb2.Quantity(value=volts, unit="V"),
    )


def _unchecked(reason: str) -> pdk_pb2.VoltageFigure:
    return pdk_pb2.VoltageFigure(unchecked=pdk_pb2.Unchecked(reason=reason))


def _sample_own(*, include_nmos: bool = True) -> pdk_pb2.Voltages:
    mosfet = pdk_pb2.MosfetVoltages(
        device_class="core",
        pmos=pdk_pb2.TerminalVoltages(
            gate_source=_at_most(3.63),
            gate_drain=_at_most(3.63),
            gate_body=_unchecked("no pmos V_GB"),
            drain_source=_at_most(3.63),
            forward_bias=_unchecked("no pmos bias"),
            reverse_bias=_unchecked("no pmos rev"),
        ),
    )
    if include_nmos:
        mosfet.nmos.CopyFrom(
            pdk_pb2.TerminalVoltages(
                gate_source=_at_most(3.63),
                gate_drain=_at_most(3.63),
                gate_body=_unchecked("no nmos V_GB"),
                drain_source=_at_most(3.63),
                forward_bias=_unchecked("no nmos bias"),
                reverse_bias=_unchecked("no nmos rev"),
            )
        )
    return pdk_pb2.Voltages(
        source="manual",
        limits=pdk_pb2.VoltageFigures(
            kind=pdk_pb2.VoltageFigures.RELIABILITY,
            mosfets=[mosfet],
            resistors=[
                pdk_pb2.PassiveVoltages(
                    device_class="poly_high",
                    across=_unchecked("no resistor voltage"),
                )
            ],
            capacitors=[
                pdk_pb2.PassiveVoltages(
                    device_class="mim",
                    across=_unchecked("no cap voltage"),
                )
            ],
            diodes=[
                pdk_pb2.PassiveVoltages(
                    device_class="ndio",
                    across=_unchecked("no diode voltage"),
                )
            ],
        ),
    )


def _sample_em() -> pdk_pb2.Electromigration:
    return pdk_pb2.Electromigration(
        source="manual",
        limits=pdk_pb2.ElectromigrationRules(
            columns=[
                pdk_pb2.CurrentLimits(
                    temperature=quantity_pb2.Quantity(value=90.0, unit="degC"),
                    limits=[
                        pdk_pb2.CurrentLimit(
                            layer="m1",
                            unidirectional=quantity_pb2.Quantity(
                                value=1.0, unit="mA/um"
                            ),
                        )
                    ],
                )
            ],
        ),
    )


def _make_estimate(
    name: str,
    voltages: pdk_pb2.Voltages | None = None,
    *,
    electromigration: pdk_pb2.Electromigration | None = None,
) -> estimate_part_pb2.EstimatePart:
    signoff = pdk_pb2.DescriptorSignoff()
    if voltages is not None:
        signoff.voltages.CopyFrom(voltages)
    if electromigration is not None:
        signoff.electromigration.CopyFrom(electromigration)
    return estimate_part_pb2.EstimatePart(
        name=name,
        phrase="test phrase",
        missing="missing from manual",
        basis=estimate_part_pb2.OTHER_PDK_RULE,
        firmness=estimate_part_pb2.ROUGH,
        source="other PDK",
        signoff=signoff,
    )


def _run_python(
    own: pdk_pb2.Voltages,
    estimates: Sequence[estimate_part_pb2.EstimatePart],
    *,
    electromigration: pdk_pb2.Electromigration | None = None,
) -> tuple[pdk_pb2.Voltages, list[estimated_figure_pb2.EstimatedFigure]] | str:
    descriptor_signoff = pdk_pb2.DescriptorSignoff(
        voltages=own,
        electromigration=electromigration or _sample_em(),
    )
    try:
        filled = check_estimates.filled(descriptor_signoff, estimates)
    except check_estimates.FillError as err:
        return str(err)
    return filled.answers.voltages, [fill.record for fill in filled.fills]


def _run_rust(
    own: pdk_pb2.Voltages,
    estimates: Sequence[estimate_part_pb2.EstimatePart],
    *,
    pdk: str = "synthetic",
) -> bytes | str:
    filler = _rlocation("FILL_VOLTAGES")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        own_path = root / "own.binpb"
        out_path = root / "out.binpb"
        own_path.write_bytes(own.SerializeToString(deterministic=True))
        args = [
            str(filler),
            f"--pdk={pdk}",
            f"--voltages={own_path}",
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


class FillVoltagesParityTest(unittest.TestCase):
    def _assert_same_success(
        self,
        own: pdk_pb2.Voltages,
        estimates: Sequence[estimate_part_pb2.EstimatePart],
        *,
        pdk: str = "synthetic",
        electromigration: pdk_pb2.Electromigration | None = None,
    ) -> voltages_config_pb2.VoltagesConfig:
        py_result = _run_python(own, estimates, electromigration=electromigration)
        rs_result = _run_rust(own, estimates, pdk=pdk)
        self.assertNotIsInstance(py_result, str, f"Python failed: {py_result}")
        self.assertNotIsInstance(rs_result, str, f"Rust failed: {rs_result}")
        assert isinstance(py_result, tuple)
        assert isinstance(rs_result, bytes)
        py_answers, py_fills = py_result
        expected = voltages_config_pb2.VoltagesConfig(
            own=own,
            answers=py_answers,
            fills=py_fills,
        )
        expected_bytes = expected.SerializeToString(deterministic=True)
        self.assertEqual(
            rs_result,
            expected_bytes,
            f"raw VoltagesConfig bytes mismatch:\n"
            f"Rust ({len(rs_result)} B): {rs_result!r}\n"
            f"Python ({len(expected_bytes)} B): {expected_bytes!r}",
        )
        return voltages_config_pb2.VoltagesConfig.FromString(rs_result)

    def _assert_same_refusal(
        self,
        own: pdk_pb2.Voltages,
        estimates: Sequence[estimate_part_pb2.EstimatePart],
        expected_substring: str,
    ) -> None:
        py_result = _run_python(own, estimates)
        rs_result = _run_rust(own, estimates)
        self.assertIsInstance(
            py_result, str, f"Python unexpectedly succeeded: {py_result}"
        )
        self.assertIsInstance(
            rs_result, str, f"Rust unexpectedly succeeded: {rs_result}"
        )
        assert isinstance(py_result, str)
        assert isinstance(rs_result, str)
        self.assertIn(expected_substring, py_result)
        self.assertIn(expected_substring, rs_result)

    def test_whole_hazard_fill_then_inner_pmos_limit_is_refused(self) -> None:
        own = pdk_pb2.Voltages(unchecked=pdk_pb2.Unchecked(reason="none published"))
        whole = _make_estimate("estimated_whole", _sample_own())
        inner = _make_estimate(
            "estimated_inner",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            pmos=pdk_pb2.TerminalVoltages(gate_body=_at_most(2.0)),
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(
            own,
            [whole, inner],
            "which estimated_whole fills already: two estimates fill one figure",
        )

    def test_whole_hazard_fill_then_resistor_limit_is_refused(self) -> None:
        own = pdk_pb2.Voltages(unchecked=pdk_pb2.Unchecked(reason="none published"))
        whole = _make_estimate("estimated_whole", _sample_own())
        inner = _make_estimate(
            "estimated_res",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    resistors=[
                        pdk_pb2.PassiveVoltages(
                            device_class="poly_high",
                            across=_at_most(5.0),
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(
            own,
            [whole, inner],
            "which estimated_whole fills already: two estimates fill one figure",
        )

    def test_empty_nmos_submessage_leaves_absent_nmos_unset(self) -> None:
        own = _sample_own(include_nmos=False)
        est = _make_estimate(
            "estimated_pmos_only",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(),
                            pmos=pdk_pb2.TerminalVoltages(
                                forward_bias=_at_most(0.1),
                            ),
                        )
                    ]
                )
            ),
        )
        self.assertTrue(est.signoff.voltages.limits.mosfets[0].HasField("nmos"))
        result = self._assert_same_success(own, [est])
        self.assertFalse(result.answers.limits.mosfets[0].HasField("nmos"))
        self.assertTrue(result.answers.limits.mosfets[0].HasField("pmos"))

    def test_filling_figure_inside_absent_nmos_is_refused(self) -> None:
        own = _sample_own(include_nmos=False)
        est = _make_estimate(
            "estimated_nmos_on_pmos_only",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(gate_body=_at_most(2.0)),
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(own, [est], "which the PDK doesn't answer")

    def test_multiple_estimates_fill_distinct_mosfet_and_passive_figures(self) -> None:
        own = _sample_own()
        est1 = _make_estimate(
            "estimated_bias",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.3)),
                            pmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.1)),
                        )
                    ]
                )
            ),
        )
        est2 = _make_estimate(
            "estimated_passives",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    resistors=[
                        pdk_pb2.PassiveVoltages(
                            device_class="poly_high", across=_at_most(5.0)
                        )
                    ],
                    capacitors=[
                        pdk_pb2.PassiveVoltages(
                            device_class="mim", across=_at_most(6.0)
                        )
                    ],
                    diodes=[
                        pdk_pb2.PassiveVoltages(
                            device_class="ndio", across=_at_most(4.0)
                        )
                    ],
                )
            ),
        )
        self._assert_same_success(own, [est1, est2])

    def test_whole_hazard_fill_alone_and_with_empty_limits_followup(self) -> None:
        own = pdk_pb2.Voltages(unchecked=pdk_pb2.Unchecked(reason="none published"))
        whole = _make_estimate("estimated_whole", _sample_own())
        empty_limits = _make_estimate(
            "estimated_empty", pdk_pb2.Voltages(limits=pdk_pb2.VoltageFigures())
        )
        self._assert_same_success(own, [whole])
        self._assert_same_success(own, [whole, empty_limits])

    def test_refusal_cases_match_python(self) -> None:
        own = _sample_own()
        # Overwriting a PDK's own figure.
        overwrite = _make_estimate(
            "estimated_overwrite",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(gate_source=_at_most(1.0)),
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(own, [overwrite], "the PDK's own figure always wins")

        # Duplicate fill on the same inner figure.
        dup = _make_estimate(
            "estimated_first",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.3)),
                        )
                    ]
                )
            ),
        )
        dup2 = _make_estimate(
            "estimated_second",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.2)),
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(
            own,
            [dup, dup2],
            "which estimated_first fills already: two estimates fill one figure",
        )

        # Stray source on limits-answered PDK.
        stray = _make_estimate(
            "estimated_stray",
            pdk_pb2.Voltages(source="override", limits=pdk_pb2.VoltageFigures()),
        )
        self._assert_same_refusal(own, [stray], "voltages's source")

        # Kind set on VoltageFigures.
        with_kind = _make_estimate(
            "estimated_kind",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    kind=pdk_pb2.VoltageFigures.MODEL_VALIDITY
                )
            ),
        )
        self._assert_same_refusal(own, [with_kind], "voltages: kind")

        # Unknown device class.
        unknown_class = _make_estimate(
            "estimated_unknown",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="missing",
                            nmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.3)),
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(own, [unknown_class], "which the PDK doesn't")

        # Deck-answered PDK.
        deck_own = pdk_pb2.Voltages(
            deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["V.1"])
        )
        self._assert_same_refusal(deck_own, [dup], "answers by deck")

    def test_noop_electromigration_part_beside_voltages_and_alone(self) -> None:
        own = _sample_own()
        # Empty `electromigration { limits {} }` beside voltage figures is a
        # no-op in Python against the full descriptor and still writes the
        # voltage fill.
        beside = _make_estimate(
            "estimated_with_empty_em",
            pdk_pb2.Voltages(
                limits=pdk_pb2.VoltageFigures(
                    mosfets=[
                        pdk_pb2.MosfetVoltages(
                            device_class="core",
                            nmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.3)),
                        )
                    ]
                )
            ),
            electromigration=pdk_pb2.Electromigration(
                limits=pdk_pb2.ElectromigrationRules(),
            ),
        )
        self._assert_same_success(own, [beside])

        # Standalone no-op `electromigration { limits {} }` succeeds with no fills.
        alone = _make_estimate(
            "estimated_only_empty_em",
            electromigration=pdk_pb2.Electromigration(
                limits=pdk_pb2.ElectromigrationRules(),
            ),
        )
        self._assert_same_success(own, [alone])

    def test_invalid_electromigration_parts_are_refused_like_python(self) -> None:
        own = _sample_own()
        valid_voltages = pdk_pb2.Voltages(
            limits=pdk_pb2.VoltageFigures(
                mosfets=[
                    pdk_pb2.MosfetVoltages(
                        device_class="core",
                        nmos=pdk_pb2.TerminalVoltages(forward_bias=_at_most(0.3)),
                    )
                ]
            )
        )
        # Empty electromigration (no `limits` oneof set).
        self._assert_same_refusal(
            own,
            [
                _make_estimate(
                    "estimated_em_nothing",
                    valid_voltages,
                    electromigration=pdk_pb2.Electromigration(),
                )
            ],
            "gives the electromigration limits' nothing, which are the PDK's: an estimate gives columns of limits alone",
        )
        # Stray source on electromigration.
        self._assert_same_refusal(
            own,
            [
                _make_estimate(
                    "estimated_em_source",
                    valid_voltages,
                    electromigration=pdk_pb2.Electromigration(
                        source="override",
                        limits=pdk_pb2.ElectromigrationRules(),
                    ),
                )
            ],
            "gives the electromigration limits' source, which are the PDK's: an estimate gives columns of limits alone",
        )
        # Stray guideline on electromigration.
        self._assert_same_refusal(
            own,
            [
                _make_estimate(
                    "estimated_em_guideline",
                    valid_voltages,
                    electromigration=pdk_pb2.Electromigration(
                        guideline=True,
                        limits=pdk_pb2.ElectromigrationRules(),
                    ),
                )
            ],
            "gives the electromigration limits' guideline, which are the PDK's: an estimate gives columns of limits alone",
        )
        # Stray unlimited layer on electromigration.limits.
        self._assert_same_refusal(
            own,
            [
                _make_estimate(
                    "estimated_em_unlimited",
                    valid_voltages,
                    electromigration=pdk_pb2.Electromigration(
                        limits=pdk_pb2.ElectromigrationRules(unlimited=["m1"]),
                    ),
                )
            ],
            "gives the electromigration limits' unlimited, which are the PDK's: an estimate gives columns of limits alone",
        )
        # Unchecked electromigration answer.
        self._assert_same_refusal(
            own,
            [
                _make_estimate(
                    "estimated_em_unchecked",
                    valid_voltages,
                    electromigration=pdk_pb2.Electromigration(
                        unchecked=pdk_pb2.Unchecked(reason="none"),
                    ),
                )
            ],
            "gives the electromigration limits' unchecked, which are the PDK's: an estimate gives columns of limits alone",
        )
        # Electromigration with an invalid column (at or below hottest) fails in both.
        bad_col = _make_estimate(
            "estimated_em_col",
            valid_voltages,
            electromigration=pdk_pb2.Electromigration(
                limits=pdk_pb2.ElectromigrationRules(
                    columns=[
                        pdk_pb2.CurrentLimits(
                            temperature=quantity_pb2.Quantity(value=85.0, unit="degC"),
                            limits=[
                                pdk_pb2.CurrentLimit(
                                    layer="m1",
                                    unidirectional=quantity_pb2.Quantity(
                                        value=1.0, unit="mA/um"
                                    ),
                                )
                            ],
                        )
                    ]
                )
            ),
        )
        self._assert_same_refusal(own, [bad_col], "estimated_em_col gives")

    def test_real_pdks_match_python(self) -> None:
        for pdk, desc_var, est_vars in (
            (
                "sky130A",
                "SKY130A_DESCRIPTOR",
                ("SKY130A_EST_GATE_BODY",),
            ),
            (
                "gf180mcuD",
                "GF180MCUD_DESCRIPTOR",
                ("GF180MCUD_EST_FORWARD_BIAS", "GF180MCUD_EST_POLY_RESISTOR"),
            ),
        ):
            with self.subTest(pdk=pdk):
                desc = pdk_pb2.Pdk.FromString(_rlocation(desc_var).read_bytes())
                parts = [
                    estimate_part_pb2.EstimatePart.FromString(
                        _rlocation(var).read_bytes()
                    )
                    for var in est_vars
                ]
                self._assert_same_success(
                    desc.signoff.voltages,
                    parts,
                    pdk=pdk,
                    electromigration=desc.signoff.electromigration,
                )


if __name__ == "__main__":
    unittest.main()
