"""The low-offset OTA's quads against the base OTA's plain pair at the same
sizes, under gradients across the die: the regression of finding 10 in
README.md, whose spec, Monte Carlo samples and symmetry test passed the
plain pair as well as the quads.

Both pictures are drawn in process, at the low-offset parameters, and the
spec's gradient test measures each before layout, on the schematic written
a finger at a time at the drawn places. Whatever gradient the spec assumes,
the plain pair's figures are at least a hundred times the quads': its
pair's and load's centroids are tens of micrometres apart, the quads' at
the same place. So that the ratio can't pass with nothing shifted (0 is a
hundred times 0), the plain pair's figures must also be at least those of
centroids that far apart. Whether the plain pair also fails the spec's
limits depends on the gradient that the spec assumes; the test checks
what README.md says of them, at the gradients that the spec assumes now.
"""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_layout import automatic_ota_layout
from ic.blocks.ota.ota_low_offset_layout import ota_low_offset_layout
from ic.blocks.ota.ota_low_offset_spec import OtaLowOffsetSpec
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare import parameters
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.spec import runner, spec_report_pb2

_PARAMS = "_main/ic/blocks/ota/params/ota_low_offset/{}.textproto"

# The least that the plain pair's figures are, by label: 10 um (uV of
# offset per mV/mm) and 10 uV per %/mm, under half of what it gives on
# either PDK (23.4 and 139 um, 27.6 and 82.5 uV per %/mm), with its
# pair's centroids 20.2 and 84.5 um apart.
_PLAIN_AT_LEAST = {
    "offset_per_threshold_gradient": 10e-6,
    "offset_per_current_factor_gradient": 10e-6,
}
# The limit that the plain pair fails, as README.md says ("Gradients"):
# the threshold's on sky130A, 139 against 17.6 um. It passes the others,
# on gf180mcuD 23.4 against 32.2 um.
_PLAIN_FAILS = {("sky130A", "offset_per_threshold_gradient")}


def _params(pdk: str, plain: bool) -> OtaParams:
    """The low-offset OTA's parameters; for the `plain` pair, without the
    quads' columns, which the base layout, in no group, refuses kept
    clear."""
    path = _PARAMS.format(pdk)
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    params = parameters.parse(Path(located).read_text(), OtaParams, path)
    if plain:
        params.ClearField("pair_columns")
        params.ClearField("load_columns")
    return params


def _figures(
    pdk_name: str, layout: LayoutGenerator[OtaParams], plain: bool
) -> dict[str, spec_report_pb2.ExpectationSummary]:
    """The low-offset spec's gradient test's expectations, by label, with
    the fingers where `layout` draws them, the base OTA's plain pair if
    `plain`: each one's worst offset per unit of gradient, and whether it
    passed."""
    pdk = pdk_lib.load(pdk_name)
    params = _params(pdk_name, plain)
    report = runner.run_spec(
        OtaLowOffsetSpec,
        ota(params, pdk),
        pdk,
        params,
        spec_report_pb2.SpecReport(),
        tests=["test_gradient"],
        layout=layout,
    )
    if report.errors:
        raise AssertionError(report.errors[0].message)
    return {e.label: e for e in report.expectations}


class GradientTest(unittest.TestCase):
    def test_the_quads_cancel_what_the_plain_pair_takes(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            plain = _figures(pdk, automatic_ota_layout, plain=True)
            quads = _figures(pdk, ota_low_offset_layout, plain=False)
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
