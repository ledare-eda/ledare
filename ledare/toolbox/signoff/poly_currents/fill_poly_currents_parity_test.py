# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the Rust `fill_poly_currents` binary and `poly_currents_config` rule
to exact raw-byte merge and refusal parity with Python `check_estimates.filled`,
including sky130A's two-stage `narrow_poly` fill, and verifies that both report
programs measure against filled estimates rather than returning
`unanswered: true`."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.devices import passives
from ledare.layout.tech import Tech
from ledare.pdk import (
    answers_files,
    check_estimates,
    estimate_part_pb2,
    estimates_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity import quantity_pb2
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.signoff import pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.poly_currents import (
    poly_currents_config_pb2,
    poly_currents_report_pb2,
)
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.signoff.poly_currents import (
    narrow_poly_program,
    poly_currents_program,
)

_RUNFILES = runfiles.Create()
GF180 = pdk_testing.load("gf180mcuD")


def _rlocation(env_var: str) -> Path:
    assert _RUNFILES is not None
    raw = os.environ[env_var]
    located = _RUNFILES.Rlocation(raw)
    assert located is not None, f"missing runfile for {env_var}={raw!r}"
    return Path(located)


def _sample_resistance() -> pdk_pb2.LayerResistance:
    return pdk_pb2.LayerResistance(
        layer="poly",
        typical=quantity_pb2.Quantity(value=7.3, unit="ohm"),
        high=quantity_pb2.Quantity(value=15.0, unit="ohm"),
        low=quantity_pb2.Quantity(value=1.0, unit="ohm"),
    )


def _unchecked_own(reason: str = "not published") -> signoff_pb2.PolyCurrents:
    return signoff_pb2.PolyCurrents(unchecked=pdk_pb2.Unchecked(reason=reason))


def _unchecked_figure(reason: str = "no figure") -> signoff_pb2.PolyFigure:
    return signoff_pb2.PolyFigure(unchecked=pdk_pb2.Unchecked(reason=reason))


def _poly_currents_limits(
    *, ma_per_um: float = 0.5, source: str = "estimated source"
) -> signoff_pb2.PolyCurrents:
    return signoff_pb2.PolyCurrents(
        source=source,
        limits=signoff_pb2.PolyFigures(
            figure=signoff_pb2.PolyFigure(
                at_most=quantity_pb2.Quantity(value=ma_per_um, unit="mA/um")
            )
        ),
    )


def _narrow_poly_whole(
    *, multiple: float = 2.0, source: str = "estimated narrow"
) -> signoff_pb2.PolyCurrents:
    return signoff_pb2.PolyCurrents(
        source=source,
        guideline=True,
        limits=signoff_pb2.PolyFigures(
            figure=signoff_pb2.PolyFigure(least_width_multiple=multiple),
            drop=_unchecked_figure("no drop"),
        ),
    )


def _narrow_poly_drop(*, mv: float = 1.0) -> signoff_pb2.PolyCurrents:
    return signoff_pb2.PolyCurrents(
        limits=signoff_pb2.PolyFigures(
            drop=signoff_pb2.PolyFigure(drop=quantity_pb2.Quantity(value=mv, unit="mV"))
        )
    )


def _make_estimate(
    name: str,
    signoff: signoff_pb2.Signoff | None = None,
    *,
    firmness: estimate_part_pb2.Firmness = estimate_part_pb2.ROUGH,
    basis: estimate_part_pb2.Basis = estimate_part_pb2.OTHER_PDK_RULE,
) -> estimates_pb2.PdkEstimate:
    est = estimates_pb2.PdkEstimate(
        name=name,
        phrase="poly figure",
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
    own: signoff_pb2.PolyCurrents,
    poly_resistance: pdk_pb2.LayerResistance,
    estimates: Sequence[estimates_pb2.PdkEstimate],
) -> bytes | str:
    catalogue = signoff_pb2.Signoff()
    getattr(catalogue, hazard).CopyFrom(own)
    try:
        filled = check_estimates.filled(catalogue, estimates)
        records = [fill.record for fill in filled.fills]
    except (check_estimates.FillError, KeyError) as err:
        return str(err)
    config = poly_currents_config_pb2.PolyCurrentsConfig(
        own=own,
        answers=getattr(filled.answers, hazard),
        poly_resistance=poly_resistance,
        fills=records,
    )
    return config.SerializeToString(deterministic=True)


def _run_rust(
    hazard: str,
    own: signoff_pb2.PolyCurrents,
    poly_resistance: pdk_pb2.LayerResistance,
    estimates: Sequence[estimates_pb2.PdkEstimate],
) -> bytes | str:
    filler = _rlocation("FILL_POLY_CURRENTS")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        own_path = root / "own.binpb"
        res_path = root / "poly_resistance.binpb"
        out_path = root / "out.binpb"
        own_path.write_bytes(own.SerializeToString(deterministic=True))
        res_path.write_bytes(poly_resistance.SerializeToString(deterministic=True))
        args = [
            str(filler),
            f"--hazard={hazard}",
            f"--poly-currents={own_path}",
            f"--poly-resistance={res_path}",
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


@schematic_script(parameters=units_pb2.Length)
def load_block(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    del pdk
    return f"""
        ports([supply("vdd"), ground("vss")])
        resistor("R1", "poly_high", a = "vdd", b = "vss", body = "vss", l = {units.length_nm(p)})
    """


class _LoadSpec(
    Spec[units_pb2.Length, Use], no_activity="a resistor held across its supply"
):
    @spec_lib.operating_point(typical=True)
    def biased(self, condition: Condition) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, vdd="vdd", vss=GROUND)
        netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])


def _resistor_cell(block: Block) -> Cell:
    (device,) = block.module.netlist.devices
    drawing = passives.resistors(Tech(GF180), [("R1", device.pdk_resistor)], ())
    cell = Cell(block.name)
    for shape in drawing.shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    for terminal in drawing.terminals:
        if terminal.name in ("a", "b"):
            cell.pin(terminal.shape.net, "m1", terminal.shape.rect)
    cell.freeze()
    return cell


def _made_up_currents(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    del spec
    return {
        At("biased", condition.describe()): {"R1": {"a": 3e-4, "b": -3e-4, "body": 0.0}}
        for condition in conditions
    }


def _run_report(
    program: str, config_path: Path
) -> poly_currents_report_pb2.PolyCurrentsReport:
    p = units.um(10)
    spec = _LoadSpec(
        load_block(p, GF180), GF180, p, requirements=Use(lifetime=lifetime(90))
    )
    cell = _resistor_cell(spec.dut)
    # The readings of the check of the program's hazard, of its kind, as the
    # readings action writes each check's file.
    hazard = (
        "narrow_poly" if program == narrow_poly_program.PROGRAM else "poly_currents"
    )
    readings = pool_readings.of_spec(
        spec, "//t", "gf180mcuD", hazard, currents=_made_up_currents
    ).complete()
    found = programs.run(
        program,
        [
            "report",
            "--cells={cells}",
            "--circuit={circuit}",
            "--pdk=gf180mcuD",
            "--descriptor={descriptor}",
            "--config={config}",
            "--block=//t",
            "--readings={readings}",
            "--pool-answers={pool_answers}",
            "--report={report}",
        ],
        {
            "cells": cell.library("gf180mcuD").SerializeToString(),
            "circuit": spec.dut.package.SerializeToString(),
            "descriptor": GF180.descriptor.SerializeToString(),
            "config": config_path,
            "readings": readings.SerializeToString(deterministic=True),
            "pool_answers": Path(answers_files.path("gf180mcuD", "pool")),
        },
        ["report"],
    )
    return poly_currents_report_pb2.PolyCurrentsReport.FromString(found["report"])


class FillPolyCurrentsParityTest(unittest.TestCase):
    def _assert_same_success(
        self,
        hazard: str,
        own: signoff_pb2.PolyCurrents,
        poly_resistance: pdk_pb2.LayerResistance,
        estimates: Sequence[estimates_pb2.PdkEstimate],
    ) -> bytes:
        py_result = _run_python(hazard, own, poly_resistance, estimates)
        rs_result = _run_rust(hazard, own, poly_resistance, estimates)
        self.assertNotIsInstance(py_result, str, f"Python failed: {py_result}")
        self.assertNotIsInstance(rs_result, str, f"Rust failed: {rs_result}")
        assert isinstance(py_result, bytes)
        assert isinstance(rs_result, bytes)
        self.assertEqual(
            rs_result,
            py_result,
            f"raw PolyCurrentsConfig bytes mismatch for {hazard}:\n"
            f"Rust ({len(rs_result)} B): {rs_result!r}\n"
            f"Python ({len(py_result)} B): {py_result!r}",
        )
        return rs_result

    def _assert_same_refusal(
        self,
        hazard: str,
        own: signoff_pb2.PolyCurrents,
        estimates: Sequence[estimates_pb2.PdkEstimate],
        expected_substring: str,
    ) -> None:
        res = _sample_resistance()
        py_result = _run_python(hazard, own, res, estimates)
        rs_result = _run_rust(hazard, own, res, estimates)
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

    def test_bundled_pdks_configs_match_python_raw_bytes(self) -> None:
        """Both PDKs' built `poly_currents` and `narrow_poly` configs match
        Python `check_estimates.filled` byte for byte, including gf180mcuD's
        two-field fill and sky130A's two-stage `narrow_poly` fill."""
        cases = (
            ("poly_currents", "GF180MCUD_SIGNOFF", "GF180MCUD_PC_CONFIG", ()),
            (
                "narrow_poly",
                "GF180MCUD_SIGNOFF",
                "GF180MCUD_NP_CONFIG",
                ("GF180MCUD_EST_NP", "GF180MCUD_EST_NP_DROP"),
            ),
            (
                "poly_currents",
                "SKY130A_SIGNOFF",
                "SKY130A_PC_CONFIG",
                ("SKY130A_EST_PC",),
            ),
            (
                "narrow_poly",
                "SKY130A_SIGNOFF",
                "SKY130A_NP_CONFIG",
                ("SKY130A_EST_NP", "SKY130A_EST_NP_DROP"),
            ),
        )
        for hazard, signoff_var, config_var, est_vars in cases:
            with self.subTest(config=config_var):
                signoff = signoff_pb2.Signoff.FromString(
                    _rlocation(signoff_var).read_bytes()
                )
                estimates = [
                    estimates_pb2.PdkEstimate.FromString(_rlocation(var).read_bytes())
                    for var in est_vars
                ]
                expected = self._assert_same_success(
                    hazard,
                    getattr(signoff, hazard),
                    signoff.poly_resistance,
                    estimates,
                )
                self.assertEqual(_rlocation(config_var).read_bytes(), expected)

    def test_synthetic_estimates_fill_both_hazards_and_reports_measure(self) -> None:
        """A downstream PDK estimating `poly_currents` at 0.5 mA/um and
        `narrow_poly` in two stages: raw config bytes match Python
        `check_estimates.filled`, and both report programs measure against the
        filled figures instead of returning `unanswered: true`."""
        own = _unchecked_own("No poly current limit published")
        res = _sample_resistance()

        est_pc = estimates_pb2.PdkEstimate.FromString(
            _rlocation("EST_PC_READ").read_bytes()
        )
        expected_pc = self._assert_same_success("poly_currents", own, res, [est_pc])
        built_pc = _rlocation("EST_PC_CONFIG")
        self.assertEqual(built_pc.read_bytes(), expected_pc)

        report_pc = _run_report(poly_currents_program.PROGRAM, built_pc)
        self.assertFalse(report_pc.unanswered)
        self.assertEqual(report_pc.unchecked, "")
        self.assertEqual(report_pc.error, "")
        self.assertFalse(report_pc.guideline)
        self.assertEqual([n.item for n in report_pc.nets], ["vdd", "vss"])
        self.assertAlmostEqual(report_pc.nets[0].limit, 0.5)
        self.assertAlmostEqual(report_pc.nets[0].ratio, 0.6)
        self.assertFalse(report_pc.nets[0].over)
        self.assertEqual(
            [(e.estimate, e.held) for e in report_pc.estimated],
            [("estimated_poly_currents", 2)],
        )

        est_np = estimates_pb2.PdkEstimate.FromString(
            _rlocation("EST_NP_READ").read_bytes()
        )
        est_np_drop = estimates_pb2.PdkEstimate.FromString(
            _rlocation("EST_NP_DROP_READ").read_bytes()
        )
        expected_np = self._assert_same_success(
            "narrow_poly", own, res, [est_np, est_np_drop]
        )
        built_np = _rlocation("EST_NP_CONFIG")
        self.assertEqual(built_np.read_bytes(), expected_np)

        report_np = _run_report(narrow_poly_program.PROGRAM, built_np)
        self.assertFalse(report_np.unanswered)
        self.assertEqual(report_np.unchecked, "")
        self.assertEqual(report_np.error, "")
        self.assertTrue(report_np.guideline)
        self.assertAlmostEqual(report_np.drop_limit_mv, 1.0)
        self.assertEqual(
            [(e.estimate, e.held) for e in report_np.estimated],
            [("estimated_narrow_poly", 2), ("estimated_narrow_poly_drop", 2)],
        )

    def test_unfilled_unchecked_config_reports_unanswered(self) -> None:
        own = _unchecked_own("No poly current limit published")
        cfg_proto = poly_currents_config_pb2.PolyCurrentsConfig(
            own=own,
            answers=own,
            poly_resistance=_sample_resistance(),
        )
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "unchecked.binpb"
            cfg.write_bytes(cfg_proto.SerializeToString(deterministic=True))
            for program in (
                poly_currents_program.PROGRAM,
                narrow_poly_program.PROGRAM,
            ):
                report = _run_report(program, cfg)
                self.assertTrue(report.unanswered)
                self.assertEqual(
                    report.unchecked,
                    "gf180mcuD answers it unchecked: No poly current limit published",
                )

    def test_refusal_cases_match_python(self) -> None:
        own_limits = _poly_currents_limits(ma_per_um=1.0)
        own_unchecked = _unchecked_own()

        # Two-stage narrow_poly fill followed by duplicate drop or figure fills.
        whole_np = _make_estimate(
            "estimated_a", signoff_pb2.Signoff(narrow_poly=_narrow_poly_whole())
        )
        drop_np = _make_estimate(
            "estimated_b", signoff_pb2.Signoff(narrow_poly=_narrow_poly_drop(mv=1.0))
        )
        dup_drop = _make_estimate(
            "estimated_c", signoff_pb2.Signoff(narrow_poly=_narrow_poly_drop(mv=2.0))
        )
        self._assert_same_refusal(
            "narrow_poly",
            own_unchecked,
            [whole_np, drop_np, dup_drop],
            "estimated_c gives narrow_poly: drop, which estimated_b fills already",
        )

        dup_figure = _make_estimate(
            "estimated_d",
            signoff_pb2.Signoff(
                narrow_poly=signoff_pb2.PolyCurrents(
                    limits=signoff_pb2.PolyFigures(
                        figure=signoff_pb2.PolyFigure(least_width_multiple=3.0)
                    )
                )
            ),
        )
        self._assert_same_refusal(
            "narrow_poly",
            own_unchecked,
            [whole_np, drop_np, dup_figure],
            "estimated_d gives narrow_poly: figure, which estimated_a fills already",
        )

        # Duplicate whole-hazard fill via second whole-hazard estimate (stray source).
        second_whole = _make_estimate(
            "estimated_e", signoff_pb2.Signoff(narrow_poly=_narrow_poly_whole())
        )
        self._assert_same_refusal(
            "narrow_poly",
            own_unchecked,
            [whole_np, second_whole],
            "which estimated_a fills already: two estimates fill one figure",
        )

        # Overwriting PDK's own at_most figure.
        overwrite_fig = _make_estimate(
            "estimated_overwrite",
            signoff_pb2.Signoff(
                poly_currents=signoff_pb2.PolyCurrents(
                    limits=signoff_pb2.PolyFigures(
                        figure=signoff_pb2.PolyFigure(
                            at_most=quantity_pb2.Quantity(value=0.5, unit="mA/um")
                        )
                    )
                )
            ),
        )
        self._assert_same_refusal(
            "poly_currents",
            own_limits,
            [overwrite_fig],
            "answers by at_most",
        )

        # Stray source on limits-answered PDK.
        stray_source = _make_estimate(
            "estimated_stray",
            signoff_pb2.Signoff(
                poly_currents=signoff_pb2.PolyCurrents(
                    source="override", limits=signoff_pb2.PolyFigures()
                )
            ),
        )
        self._assert_same_refusal(
            "poly_currents",
            own_limits,
            [stray_source],
            "poly_currents's source",
        )

        # Deck-answered PDK.
        deck_own = signoff_pb2.PolyCurrents(
            deck=pdk_pb2.DeckRules(deck=pdk_pb2.DeckRules.KLAYOUT_DRC, rules=["PL.10"])
        )
        whole_pc = _make_estimate(
            "estimated_pc", signoff_pb2.Signoff(poly_currents=_poly_currents_limits())
        )
        self._assert_same_refusal(
            "poly_currents", deck_own, [whole_pc], "answers by deck"
        )

        # Unset PDK answer.
        self._assert_same_refusal(
            "poly_currents",
            signoff_pb2.PolyCurrents(),
            [whole_pc],
            "which the PDK doesn't answer",
        )

        # Estimate giving unchecked at hazard level and at figure level.
        unchecked_est = _make_estimate(
            "estimated_unchecked",
            signoff_pb2.Signoff(poly_currents=_unchecked_own()),
        )
        self._assert_same_refusal(
            "poly_currents",
            own_unchecked,
            [unchecked_est],
            "an estimate gives a figure or a rule",
        )
        own_partial = signoff_pb2.PolyCurrents(
            source="5.3 item 4",
            guideline=True,
            limits=signoff_pb2.PolyFigures(
                figure=_unchecked_figure("no width"),
                drop=_unchecked_figure("no drop"),
            ),
        )
        unchecked_drop_est = _make_estimate(
            "estimated_unchecked_drop",
            signoff_pb2.Signoff(
                narrow_poly=signoff_pb2.PolyCurrents(
                    limits=signoff_pb2.PolyFigures(drop=_unchecked_figure("still none"))
                )
            ),
        )
        self._assert_same_refusal(
            "narrow_poly",
            own_partial,
            [unchecked_drop_est],
            "an estimate gives a figure or a rule",
        )

        # Non-signoff estimate.
        non_signoff = _make_estimate("estimated_none")
        self._assert_same_refusal(
            "poly_currents",
            own_unchecked,
            [non_signoff],
            "is no estimate of a check's figures",
        )

        # Empty signoff.
        empty_signoff = _make_estimate("estimated_empty_signoff", signoff_pb2.Signoff())
        self._assert_same_refusal(
            "poly_currents", own_unchecked, [empty_signoff], "fills nothing"
        )

        # Drawn hazard (`tap_distance`).
        drawn_est = _make_estimate(
            "estimated_tap",
            signoff_pb2.Signoff(
                tap_distance=pdk_pb2.TapDistance(
                    unchecked=pdk_pb2.Unchecked(reason="r")
                )
            ),
        )
        self._assert_same_refusal(
            "poly_currents",
            own_unchecked,
            [drawn_est],
            "by whose figures the rows draw",
        )

        # Foreign hazard (`narrow_poly` in a `poly_currents` fill).
        self._assert_same_refusal(
            "poly_currents",
            own_unchecked,
            [whole_np],
            "which the PDK doesn't answer",
        )

        # Missing firmness or basis: Python raises KeyError(0) in `Fill.record`,
        # Rust reports the missing enum directly.
        no_firmness = _make_estimate(
            "estimated_no_firmness",
            signoff_pb2.Signoff(poly_currents=_poly_currents_limits()),
            firmness=estimate_part_pb2.FIRMNESS_UNSPECIFIED,
        )
        py_firm = _run_python(
            "poly_currents", own_unchecked, _sample_resistance(), [no_firmness]
        )
        rs_firm = _run_rust(
            "poly_currents", own_unchecked, _sample_resistance(), [no_firmness]
        )
        self.assertIsInstance(py_firm, str)
        self.assertIsInstance(rs_firm, str)
        assert isinstance(rs_firm, str)
        self.assertIn("states no firmness", rs_firm)

        no_basis = _make_estimate(
            "estimated_no_basis",
            signoff_pb2.Signoff(poly_currents=_poly_currents_limits()),
            basis=estimate_part_pb2.BASIS_UNSPECIFIED,
        )
        py_basis = _run_python(
            "poly_currents", own_unchecked, _sample_resistance(), [no_basis]
        )
        rs_basis = _run_rust(
            "poly_currents", own_unchecked, _sample_resistance(), [no_basis]
        )
        self.assertIsInstance(py_basis, str)
        self.assertIsInstance(rs_basis, str)
        assert isinstance(rs_basis, str)
        self.assertIn("states no basis", rs_basis)


if __name__ == "__main__":
    unittest.main()
