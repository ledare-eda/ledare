"""Tests the Miller OTA's input pair and mirror drawn as its parameters
choose: each row in a group whose columns are clear, or as the rows
without a group, as README.md's "Keeping columns off the pair and the
mirror" compares them, with the second stage in rows of its own and at
the rows' ends. Each draws and finishes, which checks from the drawn cell
that no other net's column crosses a clear group's span, its rows and
their diffusion's extent."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.miller_ota.miller_ota_layout import miller_ota_layout
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Beside, Stack, Transistors, grouped
from ic.ledare.pdk import pdk as pdk_lib

PDKS = ("gf180mcuD", "sky130A")


def _params(pdk: str, extra: str = "") -> MillerOtaParameters:
    path = f"_main/ic/blocks/miller_ota/parameters/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    params = parameters.parse(Path(located).read_text(), MillerOtaParameters, path)
    # Over the file's, as a sweep's variant is.
    text_format.Merge(extra, params)
    return params


def _plan(pdk: str, extra: str) -> Stack:
    """The plan that the layout drew, with `extra` parameters."""
    layout = miller_ota_layout.draw(_params(pdk, extra), pdk_lib.load(pdk))
    (plan,) = layout.plans
    return plan.placement


class ClearTest(unittest.TestCase):
    maxDiff = None

    def test_the_pair_and_the_mirror_are_kept_clear_where_the_parameters_say(
        self,
    ) -> None:
        """Each in a group of its row whose columns are clear, the rows those
        of the plan without them, in either place of the second stage, M6
        in the mirror's row at the rows' ends (on gf180mcuD: on sky130A the
        compensation, at the block's sizes, is taller than those rows); ANY
        draws as unset does."""
        for pdk in PDKS:
            stages = [("OWN_ROWS", {"M3", "M4"})]
            if pdk == "gf180mcuD":
                stages.append(("ROW_ENDS", {"M3", "M4", "M6"}))
            for stage, mirror in stages:
                base = f"second_stage: {stage}"
                plain = _plan(pdk, f"{base} pair_columns: ANY load_columns: ANY")
                self.assertEqual(grouped(plain.rows), ())
                for extra, groups in (
                    ("pair_columns: CLEAR load_columns: ANY", {"pair": {"M1", "M2"}}),
                    ("pair_columns: ANY load_columns: CLEAR", {"mirror": mirror}),
                    (
                        "pair_columns: CLEAR load_columns: CLEAR",
                        {"pair": {"M1", "M2"}, "mirror": mirror},
                    ),
                ):
                    with self.subTest(pdk, stage=stage, params=extra):
                        plan = _plan(pdk, f"{base} {extra}")
                        self.assertEqual(plan.cell_rows(), plain.rows)
                        found = {g.group.name: g for g in grouped(plan.rows)}
                        self.assertEqual(set(found), set(groups))
                        rows = plan.cell_rows()
                        for name, devices in groups.items():
                            g = found[name]
                            self.assertEqual(g.group.columns, "clear")
                            self.assertEqual(
                                {
                                    device
                                    for row in rows[g.first : g.last + 1]
                                    if isinstance(row, Transistors)
                                    for device in row.left + (row.right or ())
                                },
                                devices,
                            )


class ComposedTest(unittest.TestCase):
    def test_separate_frames_keep_fixed_sizes_and_all_compensation_connections(
        self,
    ) -> None:
        for pdk, driver_rows in (("sky130A", 2), ("gf180mcuD", 1)):
            with self.subTest(pdk=pdk):
                foundry = pdk_lib.load(pdk)
                baseline = miller_ota_layout.draw(
                    _params(pdk, "second_stage: OWN_ROWS"), foundry
                )
                candidate = miller_ota_layout.draw(
                    _params(
                        pdk,
                        f"second_stage: BESIDE_CORE source_rows: 2 driver_rows: {driver_rows} frame_alignment: TOP"
                        + (
                            " source_bottom_tap: true stage_gap { um: 5 }"
                            if pdk == "gf180mcuD"
                            else ""
                        ),
                    ),
                    foundry,
                )
                self.assertEqual(candidate.schematic.module, baseline.schematic.module)
                (plan,) = candidate.plans
                self.assertIsInstance(plan.placement, Beside)
                assert isinstance(plan.placement, Beside)
                self.assertEqual(
                    len(plan.placement.children), 2 if pdk == "gf180mcuD" else 3
                )
                bank = plan.placement.passives("compensation")
                self.assertEqual({d.name for d in bank.devices}, {"RZ", "CC"})
                self.assertEqual(len(bank.joins), 1)
                self.assertEqual(len(plan.routes), 7)
                stages = (
                    plan.placement.children[0] if pdk == "gf180mcuD" else plan.placement
                )
                assert isinstance(stages, Beside)
                if pdk == "gf180mcuD":
                    self.assertEqual(stages.min_gap, 5000)
                for name in ("pair", "mirror"):
                    self.assertEqual(stages.stack("core").group(name).columns, "clear")


if __name__ == "__main__":
    unittest.main()
