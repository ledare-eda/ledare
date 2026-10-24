"""The source array measured from its drawn channels, on both PDKs."""

from __future__ import annotations

import unittest
from collections import Counter
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.current_dac.current_dac import SOURCES, current_dac
from ic.blocks.current_dac.current_dac_layout import current_dac_layout
from ic.blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ic.ledare import parameters
from ic.ledare.layout.fingers import Finger, fingers
from ic.ledare.pdk import pdk as pdk_lib

_PDKS = ("gf180mcuD", "sky130A")


def _params(name: str) -> CurrentDacParameters:
    path = f"_main/ic/blocks/current_dac/parameters/{name}.textproto"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return parameters.parse(Path(located).read_text(), CurrentDacParameters, path)


def _centroid(found: list[Finger]) -> tuple[float, float]:
    """Channel-area weighted centre in nm, independently of the row plan."""
    area = sum(f.channel.area for f in found)
    return (
        sum(f.channel.area * (f.channel.x0 + f.channel.x1) / 2 for f in found) / area,
        sum(f.channel.area * (f.channel.y0 + f.channel.y1) / 2 for f in found) / area,
    )


class SourceArrayTest(unittest.TestCase):
    def test_source_centroids_fingers_and_end_dummies(self) -> None:
        """A centroid is a property of the shapes, not just the name grid.

        The grouped control deliberately separates first moments along y.
        Both pictures retain the circuit's finger counts and have exactly
        the requested dummy at both ends of every source row.
        """
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            for placement in (
                CurrentDacParameters.COMMON_CENTROID,
                CurrentDacParameters.GROUPED,
            ):
                for dummies in (0, 1):
                    with self.subTest(name=name, placement=placement, dummies=dummies):
                        params = _params(name)
                        params.placement = placement
                        params.dummies = dummies
                        block = current_dac(params, pdk)
                        drawn = current_dac_layout.draw(params, pdk)
                        found = fingers(drawn.cell, block.package)
                        devices = {
                            device.name: device.mosfet
                            for device in block.module.netlist.devices
                        }
                        self.assertEqual(
                            Counter(f.device for f in found if not f.dummy),
                            Counter(
                                {
                                    device: mos.fingers * mos.multiplier
                                    for device, mos in devices.items()
                                }
                            ),
                        )
                        unit = params.unit.fingers * params.unit.multiplier
                        reference = unit * params.reference_units
                        self.assertEqual(
                            {
                                source: sum(f.device == source for f in found)
                                for source in SOURCES
                            },
                            dict(
                                zip(
                                    SOURCES,
                                    (
                                        reference,
                                        reference,
                                        2 * reference,
                                        4 * reference,
                                        reference,
                                    ),
                                    strict=True,
                                )
                            ),
                        )
                        sources = [f for f in found if f.device in SOURCES]
                        centres = {
                            source: _centroid(
                                [f for f in sources if f.device == source]
                            )
                            for source in SOURCES
                        }
                        xs, ys = zip(*centres.values(), strict=True)
                        self.assertLessEqual(max(xs) - min(xs), 1)
                        if placement == CurrentDacParameters.COMMON_CENTROID:
                            # Precise matching's 0.014 um centroid bound.
                            self.assertLessEqual(max(ys) - min(ys), 14)
                        else:
                            self.assertGreater(max(ys) - min(ys), 1000)

                        dummy_fingers = [f for f in found if f.dummy]
                        self.assertEqual(len(dummy_fingers), 12 * dummies)
                        self.assertEqual(
                            sum(
                                d.mosfet.fingers * d.mosfet.multiplier
                                for d in drawn.cell.dummies
                            ),
                            12 * dummies,
                        )
                        for dummy in drawn.cell.dummies:
                            mos = dummy.mosfet
                            self.assertEqual((mos.d, mos.g, mos.s, mos.b), ("vss",) * 4)
                            self.assertEqual(
                                (mos.finger_width_nm, mos.length_nm),
                                (
                                    devices["M0"].finger_width_nm,
                                    devices["M0"].length_nm,
                                ),
                            )
                        rows = {f.channel.cy for f in sources}
                        self.assertEqual(len(rows), 6)
                        for y in rows:
                            active = [
                                f.channel.cx for f in sources if f.channel.cy == y
                            ]
                            ends = sorted(
                                f.channel.cx for f in dummy_fingers if f.channel.cy == y
                            )
                            self.assertEqual(len(ends), 2 * dummies)
                            if dummies:
                                self.assertLess(ends[0], min(active))
                                self.assertGreater(ends[1], max(active))


if __name__ == "__main__":
    unittest.main()
