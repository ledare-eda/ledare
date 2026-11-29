# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The program of a block's symmetry readings action,
`:<block>_<pdk>_symmetry_readings` (ledare/ledare.bzl), which writes what
the symmetry check's report reads (symmetry_readings.proto's
`SymmetryReadings`; symmetry_readings.py) in place of the block's spec, its extracted netlist
and its pool (proposals/layout_in_rust.md, step 16c):

    read --extracted=<path> --circuit=<path> --pdk=gf180mcuD
         [--generator=module:function --spec=module:Class
         --parameters-file=<path> [--requirements-file=<path>]]
         [--declined-estimate=<estimate> ...]
         [--estimate-override=<estimate>|<value> ...]
         --simulation-manifest=<path> [--simulation-results=<path> ...]
         --readings=<path>

It refuses an extracted netlist that doesn't name its nets as the
schematic does, which has no mirror images to find, as the pool's planning
does (plan.py); parses it with the PDK's vocabulary (`external_spice.parse`);
records what the spec says of its typical DC state; and, where the pool's
calibration measured a bench, reduces its result as the report compares
the groups with it (calibration.py's `reduce`). The action names its files
by their paths, as Bazel's actions do."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments, block_spec
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import extracted_marks
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import calibration, mirror, taken
from ledare.signoff.symmetry.symmetry_readings import (
    calibration_part,
    declared_part,
    netlist_part,
)
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings
from ledare.spec import preparation, preparation_pb2


def naming_problem(spice: str) -> str | None:
    """Why `spice`, an extracted netlist, has no mirror images to find, as
    it doesn't name its nets as the schematic does
    (`extracted_marks.naming_error`); None where it does."""
    problem = extracted_marks.naming_error(spice)
    if problem is None:
        return None
    return (
        f"The extracted netlist doesn't name its nets as the schematic does: {problem}"
    )


def written(args: argparse.Namespace) -> SymmetryReadings:
    """The symmetry check's readings that the action writes, in the order
    that the report's program read and refused them: the extracted
    netlist's naming, the circuit, the spec, the pool and the calibration's
    reduction, then the spec's class, the symmetry intents and the
    netlist's cards. Raises
    ValueError for an extracted netlist that doesn't name its nets as the
    schematic does (`naming_problem`), and for a pool that isn't the
    calibration's plan or lacks its results."""
    pdk = pdk_lib.load(args.pdk)
    spice = Path(args.extracted).read_text()
    problem = naming_problem(spice)
    if problem is not None:
        raise ValueError(problem)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    instance = (
        block_spec.from_arguments(args, pdk, package, spec_first=True)
        if mirror.needs_operating_point(package)
        else None
    )
    estimated, declined, overrides = taken.estimates(args, pdk, package)
    catalog = calibration.catalog(
        pdk,
        package,
        spice,
        instance,
        estimated=estimated,
        declined=declined,
        overrides=overrides,
    )
    planned = preparation_pb2.Preparation.FromString(
        Path(args.simulation_manifest).read_bytes()
    )
    results = preparation.Results(
        [Path(path) for path in args.simulation_results],
        [Path(path) for path in args.simulation_mismatch_results],
        planned.combined,
    )
    catalog.validate(planned, complete=True)
    bound = catalog.bind(("bench", 0), planned, results)
    found = SymmetryReadings()
    # The calibration reduced, and so refused where it can't be, before the
    # spec's class is loaded and the netlist parsed, as the report's program
    # reduced it before it measured the netlist.
    if bound:
        assert isinstance(bound[0], calibration._CalibrationBench)
        calibration_part(
            calibration.reduced(bound[0].calibrated(), pdk, package, spice), found
        )
    spec_class = block_spec.spec_class(args.spec) if args.spec else None
    # The symmetry intents refused before the netlist is parsed, as the
    # report's program refused them (`mirror.symmetric`, which the report
    # reads again).
    mirror.symmetric(package)
    declared_part(spec_class, found)
    found.netlist.CopyFrom(
        netlist_part(
            external_spice.parse(
                package.top, spice, external_spice.vocabulary(pdk.descriptor)
            )
        )
    )
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Writes what the symmetry check reads of a block's pool."
    )
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--extracted", required=True)
    parser.add_argument("--circuit", required=True)
    # The block's generator, spec, parameters and requirements, for the
    # typical DC state that its spec declares.
    parser.add_argument("--generator")
    parser.add_argument("--spec")
    parser.add_argument("--parameters-file")
    parser.add_argument("--requirements-file")
    # What the block takes of Ledare's estimates of a mismatch, which the
    # units of its groups of resistors and capacitors deal.
    parser.add_argument("--declined-estimate", action="append", default=[])
    parser.add_argument("--estimate-override", action="append", default=[])
    parser.add_argument("--simulation-manifest", required=True)
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    parser.add_argument("--readings", required=True)
    args = arguments.parse(parser, argv)
    found = written(args)
    Path(args.readings).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
