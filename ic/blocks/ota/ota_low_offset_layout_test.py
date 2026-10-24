"""Tests the low-offset OTA's quads drawn as its parameters choose: each
in a group whose columns are clear, or as the rows without a group, as
README.md's "Keeping columns off the quads" compares them. Each draws and
finishes, which checks from the drawn cell that no other net's column
crosses a clear group's span, its rows and their diffusion's extent."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.ota.ota_low_offset_layout import ota_low_offset_layout
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Stack, Transistors, grouped
from ic.ledare.pdk import pdk as pdk_lib

PDKS = ("gf180mcuD", "sky130A")


def _params(pdk: str, extra: str = "") -> OtaParameters:
    path = f"_main/ic/blocks/ota/parameters/ota_low_offset/{pdk}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    params = parameters.parse(Path(located).read_text(), OtaParameters, path)
    # Over the file's, as a sweep's variant is.
    text_format.Merge(extra, params)
    return params


def _plan(pdk: str, extra: str) -> Stack:
    """The plan that the layout drew, with `extra` parameters."""
    layout = ota_low_offset_layout.draw(_params(pdk, extra), pdk_lib.load(pdk))
    (plan,) = layout.plans
    return plan.placement


def _devices(plan: Stack, name: str) -> set[str]:
    """The devices in group `name`'s rows."""
    rows = plan.cell_rows()
    (found,) = [g for g in grouped(plan.rows) if g.group.name == name]
    return {
        device
        for row in rows[found.first : found.last + 1]
        if isinstance(row, Transistors)
        for device in row.left + (row.right or ())
    }


class ClearTest(unittest.TestCase):
    maxDiff = None

    def test_each_quad_is_kept_clear_where_the_parameters_say(self) -> None:
        """The pair's quad, the load's, or both, each in a group of its two
        rows whose columns are clear, the rows those of the plan without
        them; ANY draws as unset does."""
        for pdk in PDKS:
            plain = _plan(pdk, "pair_columns: ANY load_columns: ANY")
            for extra, groups in (
                ("pair_columns: CLEAR load_columns: ANY", {"pair": {"M1", "M2"}}),
                ("pair_columns: ANY load_columns: CLEAR", {"load": {"M3", "M4"}}),
                (
                    "pair_columns: CLEAR load_columns: CLEAR",
                    {"pair": {"M1", "M2"}, "load": {"M3", "M4"}},
                ),
            ):
                with self.subTest(pdk, params=extra):
                    plan = _plan(pdk, extra)
                    self.assertEqual(plan.cell_rows(), plain.rows)
                    self.assertEqual(
                        {g.group.name for g in grouped(plan.rows)}, set(groups)
                    )
                    for name, devices in groups.items():
                        self.assertEqual(plan.group(name).columns, "clear")
                        self.assertEqual(_devices(plan, name), devices)
            self.assertEqual(grouped(plain.rows), ())


if __name__ == "__main__":
    unittest.main()
