# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The low-offset OTA's quads against a plain pair in the same places,
under gradients across the die: the regression of finding 10 in README.md,
whose spec, Monte Carlo samples and symmetry test passed the plain pair as
well as the quads.

The spec's gradient test (ota_low_offset.spec) measures both before layout,
on the schematic written a finger at a time at its fingers' places in the
low-offset cell, which its layout action drew from its stick diagram
(ota_low_offset.stk), each in a check of the gradient test alone: the quads
in `:ota_low_offset_<pdk>_quads_report`, whose block under test is the
block's own, and the plain pair in `:ota_low_offset_<pdk>_plain_pair_report`,
whose
block under test is the block's with each of the pair's and the load's
fingers given to the member on its side of the axis (plain_pair_dut.py): M1
and M3 left, M2 and M4 right, as `M1 | M2` under `M3 | M4` draws them. The
figures depend only on where each member's fingers are. The quads'
members' centroids are at one place, the pair's and the load's alike, so
what is left of their figures is small, which the operating points under a
gradient converge far below (ledare/sim/tolerances.py): it is held under an
absolute ceiling, a tenth of what the plain pair gives at least. Until they
converged so, the quads' figures were the solver's error, which moved with
any change of the fingers' places and differed between machines, and took
sky130A's current factor over the ceiling on macOS alone
(decisions/netlists_and_simulation.md). The plain pair's pair's and load's
centroids are ten micrometres apart or more, so its figures are at least
those of centroids that far apart. Whether the plain pair also fails the
spec's limits depends on the gradient that the spec assumes; the test
checks what README.md says of them, at the gradients that the spec assumes
now.

    ota_gradient_test [--cells <pdk> <rlocation>]... [--quads <pdk> <rlocation>...]...
        [--plain <pdk> <rlocation>...]...
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.ota.ota_pb2 import OtaParameters
from ledare import block as block_lib
from ledare.parameters_pb2 import NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.spec import spec_report_pb2
from ledare.spec.dut import program

OTA_LOW_OFFSET = block_lib.load("//blocks/ota:ota_low_offset")
ota = block_lib.load("//blocks/ota:ota").generator

# The least that the plain pair's figures are, by label: 5 um (uV of
# offset per mV/mm) and 5 uV per %/mm, under half of what it gives on
# either PDK (11.8 and 69.6 um, 14.3 and 41.3 uV per %/mm), with its
# pair's centroids 10.1 and 42.2 um apart.
_PLAIN_AT_LEAST = {
    "offset_per_threshold_gradient": 5e-6,
    "offset_per_current_factor_gradient": 5e-6,
}
# The most that the quads' figures are, by label, with their centroids at
# one place: a tenth of the plain pair's least, nearly four times the most
# that either PDK gives (0.027 um and 0.128 uV per %/mm on gf180mcuD, 0.053
# um and 0.037 uV per %/mm on sky130A, before layout).
_QUADS_AT_MOST = {
    "offset_per_threshold_gradient": 0.5e-6,
    "offset_per_current_factor_gradient": 0.5e-6,
}
# The limit that the plain pair fails, as README.md says ("Gradients"):
# the threshold's on sky130A, 69.6 against 17.6 um. It passes the others,
# on gf180mcuD 11.7 against 32.2 um.
_PLAIN_FAILS = {("sky130A", "offset_per_threshold_gradient")}

# The pair's and the load's members.
_MEMBERS = ("M1", "M2", "M3", "M4")

# The test's arguments: each process's cells, and its reports of the quads
# and of the plain pair, by their paths in the runfiles.
_ARGS = argparse.Namespace()


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


def _by_pdk(given: list[list[str]]) -> dict[str, list[Path]]:
    """`given`, each a process and the files of it by their paths in the
    runfiles, by process."""
    return {pdk: [_located(path) for path in paths] for pdk, *paths in given}


def _cells_path(pdk_name: str) -> Path:
    """The path to the cells that the block's layout action drew on `pdk_name`."""
    (path,) = _by_pdk(_ARGS.cells)[pdk_name]
    return path


def _drawn(pdk: pdk_lib.Pdk) -> list[tuple[str, float, float]]:
    """The places of the fingers of the low-offset cell that the layout
    action drew on `pdk`, of the schematic's devices, as `(device, x_nm, y_nm)`."""
    params = OTA_LOW_OFFSET.parameters(pdk.name, OtaParameters)
    package = ota(params, pdk).package
    built = program.block_under_test(
        label="//blocks/ota:ota_low_offset",
        parameters=params,
        requirements=NoRequirements(),
        pdk=pdk,
        schematic=package,
        cells=_cells_path(pdk.name),
        area=False,
        coupling=False,
        cases=False,
    )
    return [
        (place.device, value_in(place.x, "nm"), value_in(place.y, "nm"))
        for place in built.dut.annotated[0].places.places
    ]


def _figures(
    given: list[list[str]], pdk_name: str
) -> dict[str, spec_report_pb2.ExpectationSummary]:
    """The gradient test's expectations, by label, of a spec check's
    reports on `pdk_name`, every shard's: each one's worst offset per unit
    of gradient, and whether it passed. Raises where the test has an
    error."""
    found: dict[str, spec_report_pb2.ExpectationSummary] = {}
    for path in _by_pdk(given)[pdk_name]:
        if path.suffix != ".txtpb":
            continue
        report = text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())
        for error in report.errors:
            if error.test == "test_gradient":
                raise AssertionError(error.message)
        found.update(
            (e.label, e) for e in report.expectations if e.test == "test_gradient"
        )
    return found


def _centroids(pdk_name: str) -> dict[str, tuple[float, float]]:
    """The centroids of the low-offset cell's pair's and load's members, M1
    to M4, by name, from the cell's centre, in nm."""
    found: dict[str, list[tuple[float, float]]] = {name: [] for name in _MEMBERS}
    for device, x_nm, y_nm in _drawn(pdk_testing.load(pdk_name)):
        if device in found:
            found[device].append((x_nm, y_nm))
    return {
        name: (
            sum(x for x, _ in these) / len(these),
            sum(y for _, y in these) / len(these),
        )
        for name, these in found.items()
    }


class GradientTest(unittest.TestCase):
    def test_the_quads_cancel_what_the_plain_pair_takes(self) -> None:
        self.assertEqual(sorted(_by_pdk(_ARGS.plain)), sorted(OTA_LOW_OFFSET.processes))
        for pdk in OTA_LOW_OFFSET.processes:
            centroids = _centroids(pdk)
            for a, b in (("M1", "M2"), ("M3", "M4")):
                with self.subTest(pdk=pdk, members=(a, b)):
                    (ax, ay), (bx, by) = centroids[a], centroids[b]
                    self.assertLessEqual(abs(ax - bx) + abs(ay - by), 1)
            plain = _figures(_ARGS.plain, pdk)
            quads = _figures(_ARGS.quads, pdk)
            for label, least in _PLAIN_AT_LEAST.items():
                with self.subTest(pdk=pdk, figure=label):
                    figure = plain[label].worst.value
                    cancelled = quads[label].worst.value
                    self.assertGreaterEqual(figure, least, f"plain {figure:.4g}")
                    self.assertLessEqual(
                        cancelled, _QUADS_AT_MOST[label], f"quads {cancelled:.4g}"
                    )
                    self.assertEqual(
                        plain[label].passed,
                        (pdk, label) not in _PLAIN_FAILS,
                        f"the plain pair's {figure:.4g} against the spec's limit",
                    )


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--cells", "--quads", "--plain"):
        parser.add_argument(flag, nargs="+", action="append", required=True)
    parser.parse_args(sys.argv[1:], namespace=_ARGS)
    unittest.main(argv=sys.argv[:1])


if __name__ == "__main__":
    main()
