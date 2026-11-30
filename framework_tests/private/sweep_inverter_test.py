# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sweeps the inverter on GF180MCU, through layout and post-layout simulation.

Usage: sweep_inverter_test.py <magic rlocation> <netgen rlocation>
       <klayout strmrun rlocation> --parameters-file=gf180mcuD=<rlocation>
       --requirements-file=gf180mcuD=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.inverter import inverter_parameters
from blocks.inverter.inverter_pb2 import InverterParameters
from ledare.layout import references
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.spec import spec_report_pb2
from ledare.sweep import sweep, sweep_pb2

MAGIC = ""
NETGEN = ""
KLAYOUT = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _check_or_die(
    block: sweep.Block, plan: bytes, variant: bytes, _: Path, __: object
) -> bytes:
    """Stands in for checking a variant: the worker process dies checking
    variant "dies", as if killed for lack of memory."""
    name = sweep_pb2.Variant.FromString(variant).name
    if name == "dies":
        os._exit(1)
    return sweep_pb2.VariantReport(name=name).SerializeToString()


def _loose_requirements() -> Path:
    """The inverter's requirements on gf180mcuD, as a requirements file
    that the sweep reads, with a far looser limit on its layout's area than
    the inverter's own, 1000 um^2, so that what this test checks is the
    sweep, which must give the layout generator the variant's parameters to
    measure the area, rather than the inverter's limit."""
    requirements = inverter_parameters.requirements("gf180mcuD")
    requirements.max_area.CopyFrom(Quantity(value=1e-9, unit="m^2"))
    path = Path(tempfile.mkdtemp()) / "requirements.txtpb"
    path.write_text(text_format.MessageToString(requirements))
    return path


def _arguments(flag: str) -> list[str]:
    """The values of `flag` in the file of arguments that the inverter's
    sweep target writes, as ledare.bzl gives them to it."""
    arguments = _runfile(own_path("blocks/inverter/inverter_sweep_arguments.args"))
    return [
        line.removeprefix(flag + "=")
        for line in arguments.read_text().splitlines()
        if line.startswith(flag + "=")
    ]


def _spec() -> str:
    """The inverter's spec of data, `ledare.spec.data_spec:<file>`, in the
    sweep's arguments (`--spec`)."""
    (spec,) = _arguments("--spec")
    return spec


def _pool_checks() -> tuple[sweep.PoolCheck, ...]:
    """The checks that read the electromigration check's pool beside it, in
    the sweep's arguments (`--pool-check`)."""
    return tuple(sweep.PoolCheck.parse(line) for line in _arguments("--pool-check"))


def _layout() -> str:
    """The inverter's layout, a reference to its stick diagram's files in the
    runfiles, as its sweep's arguments give it (`--layout`)."""
    (reference,) = _arguments("--layout")
    return reference


def _area(variant: sweep_pb2.VariantReport) -> float:
    """The area of the cell that the inverter's stick diagram draws from the
    variant's parameters, in square meters."""
    params = text_format.Parse(variant.parameters, InverterParameters())
    layout = references.resolve(_layout(), _runfile)
    box = layout.draw(params, pdk_lib.load("gf180mcuD")).cell.bbox
    return box.width * box.height * 1e-18


class SweepInverterTest(unittest.TestCase):
    def test_sweep(self) -> None:
        block = sweep.Block(
            label="//blocks/inverter:inverter",
            generator="blocks.inverter.inverter:inverter",
            spec=_spec(),
            layout=_layout(),
            parameters_files={
                "gf180mcuD": inverter_parameters.parameters_file("gf180mcuD")
            },
            requirements_files={"gf180mcuD": _loose_requirements()},
            magic=_runfile(MAGIC),
            netgen=_runfile(NETGEN),
            klayout=_runfile(KLAYOUT),
            pool_checks=_pool_checks(),
        )
        # Among them these four; a check that joins `_POOL_CHECKS` joins
        # them.
        self.assertLessEqual(
            {
                "high_voltage_wells",
                "preferred_resistor_currents",
                "resistor_currents",
                "voltages",
            },
            {check.check for check in block.pool_checks},
        )
        plan = text_format.Parse(
            """
            pdk: "gf180mcuD"
            tests: "test_delay"
            tests: "test_area"
            variants { name: "wide" parameters: "wn { um: 2 }" }
            variants { name: "bad" parameters: "wn { um: 0.001 }" }
            """,
            sweep_pb2.Sweep(),
        )
        output = Path(tempfile.mkdtemp())
        report = sweep.run(block, plan, output, jobs=2, workers=1)

        wide, bad = report.variants
        self.assertEqual((wide.name, wide.error), ("wide", ""))
        self.assertIn("wn {\n  um: 2", wide.parameters)
        self.assertEqual(wide.drc.violations, 0)
        # The inverter's layout is measured for matching, but has no groups.
        self.assertEqual(
            (wide.matching.pdk, list(wide.matching.groups)), ("gf180mcuD", [])
        )
        # The sign-off checks of its cell and circuit, and those that read
        # the electromigration check's pool beside it, from the simulations
        # that the variant's electromigration check ran; the high-voltage
        # wells unchecked, as GF180MCU marks them by their devices, and the
        # current that a PDK prefers in a resistor, as it states none. The
        # matched cuts are checked, though the inverter has no matched
        # device.
        self.assertEqual(list(wide.signoff.errors), [])
        self.assertIn("tap_distance", wide.signoff.checked)
        self.assertIn("well_bias", wide.signoff.checked)
        self.assertIn("matched_cuts", wide.signoff.checked)
        self.assertEqual(wide.voltages.error, "")
        self.assertEqual(list(wide.voltages.activities), ["cycling"])
        self.assertEqual(wide.voltages.conditions, wide.electromigration.conditions)
        self.assertEqual(wide.resistor_currents.error, "")
        self.assertIn(
            "gf180mcuD answers it unchecked", wide.high_voltage_wells.unchecked
        )
        self.assertIn(
            "gf180mcuD answers it unchecked",
            wide.preferred_resistor_currents.unchecked,
        )
        self.assertTrue(wide.lvs.netlists_match and wide.lvs.properties_match)
        self.assertEqual(wide.extracted.netlist, spec_report_pb2.SpecReport.EXTRACTED)
        self.assertEqual(wide.extracted.lvs, wide.lvs)
        # Only the named tests ran, before and after layout.
        for spec_report in (wide.schematic, wide.extracted):
            self.assertEqual(
                [(e.test, e.label) for e in spec_report.expectations],
                [
                    ("test_area", "area"),
                    ("test_delay", "delay"),
                    ("test_delay", "energy"),
                    ("test_delay", "energy_budget"),
                ],
            )
            # The area's limit is this test's requirements', the wide
            # inverter is faster than the delay's limit asks, and every
            # inverter takes at least its load's C V^2, the energy's floor.
            # The energy's budget is the inverter's own, which this test's
            # requirements leave as it is:
            # whether the variant meets it is the inverter's matter, not the
            # sweep's, so the test checks only how wiring changes it.
            for summary in spec_report.expectations[:3]:
                self.assertTrue(summary.passed, summary.label)
            # The variant changes the parameters only: its delay's limit is
            # the inverter's requirement on gf180mcuD.
            self.assertEqual(
                spec_report.expectations[1].worst.limit.at_most,
                value_in(inverter_parameters.requirements("gf180mcuD").max_delay, "s"),
            )
        (schematic_area, schematic_delay, _, schematic_energy) = (
            wide.schematic.expectations
        )
        (extracted_area, extracted_delay, _, extracted_energy) = (
            wide.extracted.expectations
        )
        # Wiring makes the extracted inverter slower, and adds capacitance
        # that the supply charges every cycle.
        self.assertGreater(extracted_delay.worst.value, schematic_delay.worst.value)
        self.assertGreater(extracted_energy.worst.value, schematic_energy.worst.value)
        # Both measured the cell that the sweep laid out.
        self.assertEqual(extracted_area.worst.value, schematic_area.worst.value)
        self.assertAlmostEqual(
            schematic_area.worst.value / (wide.width_um * wide.height_um * 1e-12), 1
        )
        for name in (
            "parameters.txtpb",
            "layout.gds",
            "extracted.spice",
            "log.txt",
        ):
            self.assertTrue((output / "wide" / name).exists(), name)
        # A variant that can't be built is reported, not raised.
        self.assertIn("Error", bad.error)
        self.assertIn("bad", sweep.table(report, block.pool_checks, {}))

    def test_schematic_only_measures_the_layout(self) -> None:
        block = sweep.Block(
            label="//blocks/inverter:inverter",
            generator="blocks.inverter.inverter:inverter",
            spec=_spec(),
            layout=_layout(),
            parameters_files={
                "gf180mcuD": inverter_parameters.parameters_file("gf180mcuD")
            },
            requirements_files={"gf180mcuD": _loose_requirements()},
            magic=None,
            netgen=None,
            klayout=None,
        )
        plan = sweep_pb2.Sweep(
            pdk="gf180mcuD", tests=["test_area"], schematic_only=True
        )
        variant = sweep.check_variant(
            block,
            plan,
            sweep_pb2.Variant(name="wide", parameters="wn { um: 2 }"),
            Path(tempfile.mkdtemp()),
        )
        self.assertEqual(variant.error, "")
        (area,) = variant.schematic.expectations
        self.assertEqual(
            (area.label, area.worst.unit, area.passed), ("area", "m^2", True)
        )
        self.assertAlmostEqual(area.worst.value / _area(variant), 1)
        # Without the GDS, DRC, LVS and the post-layout spec tests.
        self.assertFalse(variant.HasField("drc"))
        self.assertFalse(variant.HasField("extracted"))

    def test_dead_workers_are_retried_then_reported(self) -> None:
        block = sweep.Block(
            label="//blocks/inverter:inverter",
            generator="blocks.inverter.inverter:inverter",
            spec=_spec(),
            layout=None,
            parameters_files={
                "gf180mcuD": inverter_parameters.parameters_file("gf180mcuD")
            },
            requirements_files={
                "gf180mcuD": inverter_parameters.requirements_file("gf180mcuD")
            },
            magic=None,
            netgen=None,
            klayout=None,
        )
        # One at a time, the variants after the dying one must not be blamed.
        for names, jobs in ((("a", "dies", "b", "c"), 2), (("dies", "a", "b"), 1)):
            plan = sweep_pb2.Sweep(
                pdk="gf180mcuD", variants=[{"name": name} for name in names]
            )
            with mock.patch.object(sweep, "_check_serialized", _check_or_die):
                report = sweep.run(
                    block, plan, Path(tempfile.mkdtemp()), jobs=jobs, workers=1
                )
            errors = {variant.name: variant.error for variant in report.variants}
            self.assertEqual([v.name for v in report.variants], list(names))
            self.assertEqual({errors[n] for n in names if n != "dies"}, {""})
            self.assertIn("even checked alone", errors["dies"])

    def test_unknown_tests_are_errors(self) -> None:
        block = sweep.Block(
            label="//blocks/inverter:inverter",
            generator="blocks.inverter.inverter:inverter",
            spec=_spec(),
            layout=None,
            parameters_files={
                "gf180mcuD": inverter_parameters.parameters_file("gf180mcuD")
            },
            requirements_files={
                "gf180mcuD": inverter_parameters.requirements_file("gf180mcuD")
            },
            magic=None,
            netgen=None,
            klayout=None,
        )
        plan = sweep_pb2.Sweep(
            pdk="gf180mcuD", tests=["test_nothing"], variants=[{"name": "a"}]
        )
        with self.assertRaisesRegex(sweep.SweepError, "no test test_nothing"):
            sweep.run(block, plan, Path(tempfile.mkdtemp()), jobs=1, workers=1)


if __name__ == "__main__":
    MAGIC, NETGEN, KLAYOUT = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
