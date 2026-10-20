"""Numerical refinement of selected verified StrongARM RC networks.

These cases cover the worst GF180 threshold, its cancellation example, and
SKY130's widest brackets. Native output samples are checked as well as the
threshold endpoints; the ordinary bench default remains trapezoidal.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.strongarm import characterize_pb2
from ic.blocks.strongarm.characterize import characterize
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_layout import strongarm_layout
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParams
from ic.ledare import parameters
from ic.ledare.layout import check, dummies, gds
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.sweep import sweep_pb2
from tools.python import sharded_unittest

MAGIC = ""
NETGEN = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _check(
    test: unittest.TestCase,
    pdk_name: str,
    variant: str,
    corner: str,
    temperature: float,
    common: float,
    center: float,
) -> None:
    pdk = pdk_lib.load(pdk_name)
    source = _runfile(f"_main/ic/blocks/strongarm/params/{pdk_name}.textproto")
    params = parameters.parse(source.read_text(), StrongArmParams)
    # Pin both cases independently of the PDK's adopted crossing style.
    text_format.Merge(f"outputs_crossing: {variant.upper()}_TRACKS", params)
    schematic = strongarm(params, pdk)
    cell = strongarm_layout.draw(params, pdk).cell
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        folder = directory / variant
        folder.mkdir()
        drawing = folder / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        post = check.extract_verified(
            _runfile(MAGIC),
            _runfile(NETGEN),
            pdk,
            drawing,
            schematic,
            folder / "verified",
            dummies.by_module(cell),
        )
        (folder / "extracted.spice").write_text(post.netlist.read_text())
        sweep = sweep_pb2.SweepReport(
            pdk=pdk_name,
            variants=[
                sweep_pb2.VariantReport(
                    name=variant,
                    params=text_format.MessageToString(params),
                    lvs=post.lvs,
                )
            ],
        )
        measured: list[characterize_pb2.CharacterizationResult] = []
        for steps, method in (
            (400, "TRAPEZOIDAL"),
            (800, "TRAPEZOIDAL"),
            (1600, "TRAPEZOIDAL"),
            (1600, "GEAR"),
        ):
            case = characterize_pb2.CharacterizationCase(
                variant=variant,
                corner=corner,
                temperature_c=temperature,
                common_mode_fraction=common,
                steps_per_period=steps,
                integration=method,
                trace_inputs_v=[center - 200e-6, center + 200e-6],
            )
            result = characterize(sweep, directory, case)
            test.assertFalse(result.error, result.error)
            test.assertTrue(result.verified_layout)
            measured.append(result)
        # Input scans have 25 uV steps; allow one bin of endpoint movement.
        # This is a regression criterion for these cases, not a universal
        # SPICE accuracy guarantee or an application offset allocation.
        reference = measured[2]
        for result in measured:
            test.assertLessEqual(abs(result.lower_v - reference.lower_v), 25e-6 + 1e-12)
            test.assertLessEqual(abs(result.upper_v - reference.upper_v), 25e-6 + 1e-12)
            test.assertLessEqual((result.upper_v - result.lower_v) / 2, 125e-6)
            for sign, trace, refined in zip(
                (-1, 1), result.traces, reference.traces, strict=True
            ):
                differential = np.array(trace.outp_v) - np.array(trace.outn_v)
                vdd = Condition(pdk).vdd
                test.assertIn(trace.decision, (0, sign))
                if result.case.steps_per_period >= 800:
                    test.assertEqual(trace.decision, refined.decision)
                # Short near-threshold histories can remain undecided even
                # outside the ramp bracket (SKY130 two-track case). Check
                # numerical agreement, rather than claiming history independence.
                test.assertGreater(sign * differential[-1], vdd / 4)
                separated = np.flatnonzero(sign * differential >= vdd / 4)
                test.assertTrue(len(separated))
                test.assertTrue(np.all(sign * differential[separated[0] :] > 0))
                if result.case.steps_per_period >= 800:
                    # Compare both native sample grids, without discarding
                    # excursions between a coarse set of observation times.
                    grid = np.unique(np.r_[trace.time_s, refined.time_s])
                    lower = max(trace.time_s[0], refined.time_s[0])
                    upper = min(trace.time_s[-1], refined.time_s[-1])
                    grid = grid[(grid >= lower) & (grid <= upper)]
                    for name in ("outp_v", "outn_v"):
                        difference = np.interp(
                            grid, trace.time_s, getattr(trace, name)
                        ) - np.interp(grid, refined.time_s, getattr(refined, name))
                        test.assertLessEqual(
                            float(np.max(np.abs(difference))), 0.02 * vdd
                        )


class GfFourTest(unittest.TestCase):
    def test_worst_offset(self) -> None:
        _check(self, "gf180mcuD", "four", "fs", 125, 0.8, 1e-3)


class GfTwoTest(unittest.TestCase):
    def test_cancellation(self) -> None:
        _check(self, "gf180mcuD", "two", "tt", 27, 0.8, 0.25e-3)


class SkyFourTest(unittest.TestCase):
    def test_wide_bracket(self) -> None:
        _check(self, "sky130A", "four", "ss", -40, 0.5, 0.0)


class SkyTwoTest(unittest.TestCase):
    def test_widest_bracket(self) -> None:
        _check(self, "sky130A", "two", "ss", -40, 0.8, -0.75e-3)


if __name__ == "__main__":
    MAGIC, NETGEN = sys.argv[1:3]
    del sys.argv[1:3]
    sharded_unittest.main()
