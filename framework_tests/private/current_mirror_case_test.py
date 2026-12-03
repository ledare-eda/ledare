# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Integration of a stick diagram's routing with native placement and
Layout.finish, on the current mirror and its m3 variant
(current_mirror_case.py): the native rows draw none of the routing, and the
m3 variant moves only the output's collector.

    current_mirror_case_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import unittest

from framework_tests.private import current_mirror_case
from framework_tests.private.current_mirror_case import Files
from ledare.pdk import testing as pdk_testing

PDKS = current_mirror_case.PROCESSES

_FILES: list[Files] = []


def build(pdk: str, layer: str) -> current_mirror_case.Case:
    assert layer in current_mirror_case.LAYERS
    return current_mirror_case.build(
        _FILES[0],
        pdk_testing.load(pdk),
        current_mirror_case.params(pdk),
        layer="m2" if layer == "m2" else "m3",
    )


class CurrentMirrorCaseTest(unittest.TestCase):
    def test_native_rows_draw_none_of_the_routing(self) -> None:
        for pdk in PDKS:
            for layer in current_mirror_case.LAYERS:
                with self.subTest(pdk=pdk, layer=layer):
                    case = build(pdk, layer)
                    self.assertEqual(case.fingers, {"M1": 2, "M2": 4})
                    self.assertEqual(
                        {p.net for p in case.cell.pins}, {"iin", "iout", "vss"}
                    )
                    self.assertFalse(case.cell.dummies)
                    self.assertFalse(
                        any(
                            s.layer in ("m2", "m3", "via1", "via2")
                            for s in case.native.shapes
                        )
                    )

    def test_the_m3_variant_moves_only_the_output_collector(self) -> None:
        # The variant is the block's diagram with its output's wire on m3:
        # if the diagram stopped drawing the collector with it, or drew
        # another net's wire with it, the variant would draw something else
        # than it says. iin's column is on m3 in both.
        files = _FILES[0]
        m2_text = current_mirror_case.text(files, "m2")
        m3_text = current_mirror_case.text(files, "m3")
        self.assertNotEqual(m3_text, m2_text)
        self.assertEqual(
            m3_text.replace(
                current_mirror_case.COLLECTOR_M3, current_mirror_case.COLLECTOR
            ),
            m2_text,
        )
        for pdk in PDKS:
            with self.subTest(pdk=pdk):
                m2 = build(pdk, "m2").cell
                m3 = build(pdk, "m3").cell
                self.assertIn(("iout", "m2"), {(s.net, s.layer) for s in m2.shapes})
                self.assertEqual({s.net for s in m2.shapes if s.layer == "m3"}, {"iin"})
                self.assertEqual(
                    {s.net for s in m3.shapes if s.layer == "m3"}, {"iin", "iout"}
                )


if __name__ == "__main__":
    files, rest = Files.parse(sys.argv[1:])
    _FILES.append(files)
    unittest.main(argv=[sys.argv[0], *rest])
