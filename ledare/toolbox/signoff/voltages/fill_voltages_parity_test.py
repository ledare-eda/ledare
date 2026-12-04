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


def _make_estimate(
    name: str, voltages: pdk_pb2.Voltages
) -> estimate_part_pb2.EstimatePart:
    return estimate_part_pb2.EstimatePart(
        name=name,
        phrase="test phrase",
        missing="missing from manual",
        basis=estimate_part_pb2.OTHER_PDK_RULE,
        firmness=estimate_part_pb2.ROUGH,
        source="other PDK",
        signoff=pdk_pb2.DescriptorSignoff(voltages=voltages),
    )


def _run_python(
    own: pdk_pb2.Voltages,
    estimates: Sequence[estimate_part_pb2.EstimatePart],
) -> tuple[pdk_pb2.Voltages, list[estimated_figure_pb2.EstimatedFigure]] | str:
    descriptor_signoff = pdk_pb2.DescriptorSignoff(voltages=own)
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
) -> voltages_config_pb2.VoltagesConfig | str:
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
        return voltages_config_pb2.VoltagesConfig.FromString(out_path.read_bytes())


class FillVoltagesParityTest(unittest.TestCase):
    def _assert_same_success(
        self,
        own: pdk_pb2.Voltages,
        estimates: Sequence[estimate_part_pb2.EstimatePart],
        *,
        pdk: str = "synthetic",
    ) -> voltages_config_pb2.VoltagesConfig:
        py_result = _run_python(own, estimates)
        rs_result = _run_rust(own, estimates, pdk=pdk)
        self.assertNotIsInstance(py_result, str, f"Python failed: {py_result}")
        self.assertNotIsInstance(rs_result, str, f"Rust failed: {rs_result}")
        assert isinstance(py_result, tuple)
        assert isinstance(rs_result, voltages_config_pb2.VoltagesConfig)
        py_answers, py_fills = py_result
        self.assertEqual(
            rs_result.own.SerializeToString(deterministic=True),
            own.SerializeToString(deterministic=True),
        )
        self.assertEqual(
            rs_result.answers.SerializeToString(deterministic=True),
            py_answers.SerializeToString(deterministic=True),
            f"answers mismatch:\nRust:\n{rs_result.answers}\nPython:\n{py_answers}",
        )
        self.assertEqual(list(rs_result.fills), py_fills)
        return rs_result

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
                self._assert_same_success(desc.signoff.voltages, parts, pdk=pdk)


if __name__ == "__main__":
    unittest.main()
