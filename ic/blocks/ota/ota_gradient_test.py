"""The low-offset OTA's quads against a plain pair in the same places,
under gradients across the die: the regression of finding 10 in README.md,
whose spec, Monte Carlo samples and symmetry test passed the plain pair as
well as the quads.

The spec's gradient test measures both before layout, on the schematic
written a finger at a time at its fingers' places in the low-offset
cell. The figures depend only on where each member's fingers are, so the
plain pair is that cell's fingers with each of the pair's and the load's
given to the member on its side of the axis (`_plain`): M1 and M3 left,
M2 and M4 right, as `M1 | M2` under `M3 | M4` draws them. Whatever
gradient the spec assumes, the plain pair's figures are at least a
hundred times the quads': its pair's and load's centroids are ten
micrometres apart or more, the quads' at the same place. So that the
ratio can't pass with nothing shifted (0 is a hundred times 0), the
plain pair's figures must also be at least those of centroids that far
apart. Whether the plain pair also fails the spec's limits depends on
the gradient that the spec assumes; the test checks what README.md says
of them, at the gradients that the spec assumes now.
"""

from __future__ import annotations

import dataclasses
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_low_offset_layout import ota_low_offset_layout
from ic.blocks.ota.ota_low_offset_spec import OtaLowOffsetSpec
from ic.blocks.ota.ota_pb2 import OtaParameters
from ic.ledare import parameters
from ic.ledare.layout import places
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim.gradient import Place, Places
from ic.ledare.spec import runner, spec_report_pb2

_PARAMS = "_main/ic/blocks/ota/parameters/ota_low_offset/{}.textproto"

# The least that the plain pair's figures are, by label: 5 um (uV of
# offset per mV/mm) and 5 uV per %/mm, under half of what it gives on
# either PDK (11.8 and 69.6 um, 14.2 and 41.3 uV per %/mm), with its
# pair's centroids 10.1 and 42.2 um apart.
_PLAIN_AT_LEAST = {
    "offset_per_threshold_gradient": 5e-6,
    "offset_per_current_factor_gradient": 5e-6,
}
# The limit that the plain pair fails, as README.md says ("Gradients"):
# the threshold's on sky130A, 69.6 against 17.6 um. It passes the others,
# on gf180mcuD 11.8 against 32.2 um.
_PLAIN_FAILS = {("sky130A", "offset_per_threshold_gradient")}

# Each member's side of the axis: the pair's and the load's fingers left of
# it go to the first, those right of it to the second.
_SIDES = {
    "M1": ("M1", "M2"),
    "M2": ("M1", "M2"),
    "M3": ("M3", "M4"),
    "M4": ("M3", "M4"),
}


def _params(pdk: str) -> OtaParameters:
    """The low-offset OTA's parameters."""
    path = _PARAMS.format(pdk)
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return parameters.parse(Path(located).read_text(), OtaParameters, path)


def _plain(dut: Block, params: OtaParameters, pdk: pdk_lib.Pdk) -> Block:
    """`dut` with the low-offset cell's fingers, each of the pair's and the
    load's given to the member on its side of the axis."""

    def find() -> list[Place]:
        cell = ota_low_offset_layout(params, pdk)
        package = ota_low_offset_layout.schematic(params, pdk).package
        return [
            dataclasses.replace(place, device=_SIDES[place.device][place.x > 0])
            if place.device in _SIDES
            else place
            for place in places.drawn(cell, package)
        ]

    return dataclasses.replace(dut, places=Places(find))


def _figures(
    pdk_name: str, plain: bool
) -> dict[str, spec_report_pb2.ExpectationSummary]:
    """The low-offset spec's gradient test's expectations, by label, with
    the fingers where the low-offset layout draws them, given to the
    members by side if `plain`: each one's worst offset per unit of
    gradient, and whether it passed."""
    pdk = pdk_lib.load(pdk_name)
    params = _params(pdk_name)
    dut = ota(params, pdk)
    report = runner.run_spec(
        OtaLowOffsetSpec,
        _plain(dut, params, pdk) if plain else dut,
        pdk,
        params,
        spec_report_pb2.SpecReport(),
        tests=["test_gradient"],
        layout=None if plain else ota_low_offset_layout,
    )
    if report.errors:
        raise AssertionError(report.errors[0].message)
    return {e.label: e for e in report.expectations}


class GradientTest(unittest.TestCase):
    def test_the_quads_cancel_what_the_plain_pair_takes(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            plain = _figures(pdk, plain=True)
            quads = _figures(pdk, plain=False)
            for label, least in _PLAIN_AT_LEAST.items():
                with self.subTest(pdk=pdk, figure=label):
                    figure = plain[label].worst.value
                    cancelled = quads[label].worst.value
                    self.assertGreaterEqual(figure, least, f"plain {figure:.4g}")
                    self.assertGreaterEqual(
                        figure,
                        100 * cancelled,
                        f"plain {figure:.4g}, quads {cancelled:.4g}",
                    )
                    self.assertEqual(
                        plain[label].passed,
                        (pdk, label) not in _PLAIN_FAILS,
                        f"the plain pair's {figure:.4g} against the spec's limit",
                    )


if __name__ == "__main__":
    unittest.main()
