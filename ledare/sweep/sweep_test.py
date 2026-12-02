# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for sweeps: variants, merging parameters, the cells that no
target declares, a variant's layout held to the electromigration limits,
and the table."""

from __future__ import annotations

import contextlib
import dataclasses
import fcntl
import functools
import importlib
import multiprocessing
import os
import signal
import subprocess
import tempfile
import time
import unittest
from collections.abc import Iterator, Mapping, Sequence
from pathlib import Path
from types import SimpleNamespace
from typing import Any, NoReturn, cast
from unittest.mock import Mock, patch

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import exceptions_pb2, parameters, parameters_pb2, units
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import MosfetSize
from ledare.parameters_test_pb2 import ExposedOneof
from ledare.pdk import answers_files, estimate_part_pb2, estimated_figure_pb2, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Generator, Netlist, inout
from ledare.signoff import (
    hazard_fixtures,
    local_pool,
    placed_rows,
    programs,
    report_pb2,
    reports_pb2,
)
from ledare.signoff.electromigration.limits import limits_of
from ledare.signoff.electromigration.testing import (
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    inverter_layout,
    lifetime,
    without_pins,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ledare.signoff.pool import Given
from ledare.signoff.reading_tests import arguments as listing_arguments
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ledare.signoff.voltages import voltages_report_pb2
from ledare.sim import kernel, session_cache, session_pb2
from ledare.spec import data_spec, measurement_pb2, spec_report_pb2
from ledare.spec.spec import Spec
from ledare.sweep import pool_checks_listing, sweep, sweep_pb2
from ledare.units_pb2 import Length


def _limit(
    tech: Tech, layer: str, celsius: float, figure: str = "unidirectional"
) -> float:
    """`layer`'s `figure` of a current limit at `celsius`, in mA per um of a
    wire's width or per cut: of its one entry, on no conductor below, in
    the column that covers `celsius` (`Tech.limit_column`), as the crate
    `tech` reads it (ledare/layout/model/tech_tests.rs); none of a layer
    that the limits mark unlimited, which the crate refuses."""
    assert layer not in tech.unlimited, f"{layer} is unlimited"
    (limit,) = [
        found
        for found in tech.limit_column(celsius).limits
        if found.layer == layer and not found.below
    ]
    return value_in(getattr(limit, figure), "mA" if tech.is_cut(layer) else "mA/um")


def _sweep(text: str) -> sweep_pb2.Sweep:
    return text_format.Parse(text, sweep_pb2.Sweep())


@contextlib.contextmanager
def _machine(cpus: int, available_gb: float) -> Iterator[None]:
    """A process that may run on `cpus` CPUs, by its affinity, with
    `available_gb` of memory available. Total memory is deliberately ample
    even when available memory isn't."""
    with (
        patch.object(
            sweep.os, "sched_getaffinity", return_value=set(range(cpus)), create=True
        ),
        patch.object(
            sweep.psutil,
            "virtual_memory",
            return_value=SimpleNamespace(
                total=128 * 2**30, available=available_gb * 2**30
            ),
        ),
    ):
        yield


class AvailableCpusTest(unittest.TestCase):
    def test_the_cpus_are_the_processs_affinity(self) -> None:
        # Of a machine of 32, the 6 that taskset or a container leaves it.
        with (
            patch.object(
                sweep.os,
                "sched_getaffinity",
                return_value={0, 1, 2, 3, 4, 5},
                create=True,
            ),
            patch.object(sweep.os, "cpu_count", return_value=32),
        ):
            self.assertEqual(sweep.available_cpus(), 6)

    def test_without_an_affinity_the_cpus_are_the_machines(self) -> None:
        # As on macOS, whose os has no sched_getaffinity.
        for cpus, expected in ((8, 8), (None, 1)):
            without = SimpleNamespace(cpu_count=lambda cpus=cpus: cpus)
            with self.subTest(cpus=cpus), patch.object(sweep, "os", without):
                self.assertEqual(sweep.available_cpus(), expected)


class DefaultJobsTest(unittest.TestCase):
    def test_jobs_fit_variants_cpus_and_three_quarters_of_available_memory(
        self,
    ) -> None:
        # GiB: a variant needs 0.5 for itself plus 0.5 per simulation.
        for cpus, variants, workers, available, expected in [
            (32, 20, 1, 4, 3),
            (32, 20, 3, 8, 3),
            (8, 20, 2, 64, 4),
            (32, 2, 1, 64, 2),
            (1, 20, 1, 64, 1),
            (2, 20, 4, 64, 1),
            (32, 20, 1, 0, 1),
            (32, 20, 1, 1, 1),
            (32, 0, 1, 64, 1),
        ]:
            with (
                self.subTest(
                    cpus=cpus, variants=variants, workers=workers, available=available
                ),
                _machine(cpus, available),
            ):
                self.assertEqual(sweep.default_jobs(variants, workers), expected)

    def test_memory_can_have_either_platforms_fields(self) -> None:
        # psutil supplies available on both OSes. Neither Linux's cached nor
        # Darwin's wired is the portable budget, nor is free alone.
        for fields in ({"cached": 60 * 2**30}, {"wired": 60 * 2**30}):
            with (
                self.subTest(fields=fields),
                patch.object(
                    sweep.os,
                    "sched_getaffinity",
                    return_value=set(range(32)),
                    create=True,
                ),
                patch.object(
                    sweep.psutil,
                    "virtual_memory",
                    return_value=SimpleNamespace(available=4 * 2**30, free=0, **fields),
                ),
            ):
                self.assertEqual(sweep.default_jobs(20, 1), 3)

    def test_unavailable_memory_serializes_the_sweep(self) -> None:
        for error in (
            OSError("no statistics"),
            sweep.psutil.AccessDenied(),
            NotImplementedError(),
        ):
            with (
                self.subTest(error=error),
                patch.object(
                    sweep.os,
                    "sched_getaffinity",
                    return_value=set(range(32)),
                    create=True,
                ),
                patch.object(sweep.psutil, "virtual_memory", side_effect=error),
            ):
                self.assertEqual(sweep.default_jobs(20, 1), 1)
                self.assertEqual(sweep.default_workers(1), 1)


class DefaultWorkersTest(unittest.TestCase):
    def test_the_workers_are_the_cpus_that_the_jobs_leave(self) -> None:
        # GiB, as for the jobs: each job's share of three quarters of the
        # available memory holds 0.5 for the variant and 0.5 a simulation.
        for cpus, jobs, available, expected in [
            # One variant, as commit 37b5193d0's two sweeps: every CPU, not 4.
            (32, 1, 61, 32),
            # The CPUs that taskset leaves the sweep, not the machine's.
            (6, 1, 61, 6),
            # Nine at once on 32: 3 each, 27 in all, never past 32.
            (32, 9, 61, 3),
            # As many variants as CPUs: one each.
            (32, 32, 61, 1),
            # More jobs than CPUs, as --jobs may ask: still one.
            (4, 8, 61, 1),
            # Memory: 0.75 * 8 = 6 GiB, less 0.5 for the variant, holds 11.
            (32, 1, 8, 11),
            # Two jobs share it: 3 GiB each, less 0.5, holds 5.
            (32, 2, 8, 5),
            # Too little for even one: still one.
            (32, 4, 1, 1),
        ]:
            with (
                self.subTest(cpus=cpus, jobs=jobs, available=available),
                _machine(cpus, available),
            ):
                found = sweep.default_workers(jobs)
                self.assertEqual(found, expected)
                if available == 61:
                    self.assertLessEqual(jobs * found, max(cpus, jobs))

    def test_the_jobs_come_first_then_the_workers(self) -> None:
        """Without either flag, the variants at once as if each had one
        worker, then the workers that they leave; a flag given is kept, and
        the other fits it."""
        for jobs, workers, expected in [
            (None, None, (9, 3)),
            (None, 4, (8, 4)),
            (2, None, (2, 16)),
            (2, 1, (2, 1)),
        ]:
            with self.subTest(jobs=jobs, workers=workers), _machine(32, 61):
                self.assertEqual(sweep.jobs_and_workers(9, jobs, workers), expected)


class VariantsTest(unittest.TestCase):
    def test_without_axes_the_variants_are_the_sweep(self) -> None:
        variants = sweep.variants(
            _sweep(
                'variants { name: "a" parameters: "fingers: 2" } variants { name: "b" }'
            ),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual(
            [(v.name, v.parameters) for v in variants], [("a", "fingers: 2"), ("b", "")]
        )

    def test_axes_combine_with_each_variant(self) -> None:
        variants = sweep.variants(
            _sweep(
                """
                variants { name: "base" }
                variants { name: "big" parameters: "w { um: 8 }" }
                axes {
                  values { name: "t1" parameters: "fingers: 1" }
                  values { name: "t2" parameters: "fingers: 2" }
                }
                axes { values { name: "r1" parameters: "multiplier: 3" } }
                """
            ),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual(
            [(v.name, " ".join(v.parameters.split())) for v in variants],
            [
                ("base_t1_r1", "fingers: 1 multiplier: 3"),
                ("base_t2_r1", "fingers: 2 multiplier: 3"),
                ("big_t1_r1", "w { um: 8.0 } fingers: 1 multiplier: 3"),
                ("big_t2_r1", "w { um: 8.0 } fingers: 2 multiplier: 3"),
            ],
        )

    def test_a_later_axis_replaces_a_repeated_field(self) -> None:
        # As a variant's parameters replace the base's, each axis's replace
        # the ones before it: a repeated field takes the last axis's values
        # rather than accumulating.
        (variant,) = sweep.variants(
            _sweep(
                """
                axes { values { name: "a" parameters: 'tests: "x" tests: "y"' } }
                axes { values { name: "b" parameters: 'tests: "z"' } }
                """
            ),
            sweep_pb2.Sweep,
        )
        params = text_format.Parse(variant.parameters, sweep_pb2.Sweep())
        self.assertEqual(list(params.tests), ["z"])

    def test_an_axis_clears_what_the_parts_before_it_set(self) -> None:
        # Each part clears, then sets, after the parts before it: a variant
        # that sets the multiplier and an axis that clears it leave it
        # cleared, also in the base, and an axis that clears the width and
        # a later one that sets it leave the later's.
        variants = sweep.variants(
            _sweep(
                """
                variants { name: "m" parameters: "multiplier: 6" }
                axes { values { name: "x" clear: "multiplier" clear: "w" } }
                axes { values { name: "y" parameters: "w { nm: 300 }" } }
                """
            ),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual(
            [(v.name, " ".join(v.parameters.split()), list(v.clear)) for v in variants],
            [("m_x_y", "w { nm: 300 }", ["multiplier", "w"])],
        )
        base = parameters.parse(
            "w { um: 2 } l { um: 0.5 } multiplier: 4", parameters_pb2.MosfetSize
        )
        (variant,) = variants
        params = sweep.merged(base, variant.parameters, "variant m_x_y", variant.clear)
        assert isinstance(params, parameters_pb2.MosfetSize)
        self.assertEqual(text_format.MessageToString(params.w), "nm: 300\n")
        self.assertFalse(params.HasField("multiplier"))

    def test_axes_alone_vary_the_block_parameters(self) -> None:
        variants = sweep.variants(
            _sweep('axes { values { name: "a" } values { name: "b" } }'),
            parameters_pb2.MosfetSize,
        )
        self.assertEqual([v.name for v in variants], ["a", "b"])

    def test_names_are_unique_directory_names(self) -> None:
        for text, message in (
            ('variants { name: "a" } variants { name: "a" }', "not unique: a"),
            ('variants { name: "a/b" }', "can't name a directory"),
            ("variants { }", "can't name a directory"),
            ("", "no variants"),
        ):
            with (
                self.subTest(text=text),
                self.assertRaisesRegex(sweep.SweepError, message),
            ):
                sweep.variants(_sweep(text), parameters_pb2.MosfetSize)


class MergedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.base = parameters.parse(
            "w { um: 2 } l { um: 0.5 } multiplier: 4", parameters_pb2.MosfetSize
        )

    def test_replaces_only_the_fields_it_sets(self) -> None:
        params = sweep.merged(self.base, "w { um: 4 }", "test")
        assert isinstance(params, parameters_pb2.MosfetSize)
        self.assertEqual(params.w.um, 4)
        self.assertEqual(params.l.um, 0.5)
        self.assertEqual(params.multiplier, 4)
        # The base is unchanged.
        assert isinstance(self.base, parameters_pb2.MosfetSize)
        self.assertEqual(self.base.w.um, 2)

    def test_a_field_set_twice_is_refused(self) -> None:
        # A variant's snippet sets each field once.
        with self.assertRaisesRegex(
            parameters.ParameterError,
            '^test: .*should not have multiple "multiplier" fields',
        ):
            sweep.merged(self.base, "multiplier: 6\nmultiplier: 8", "test")

    def test_a_repeated_field_is_replaced(self) -> None:
        base = parameters.parse('tests: "a" tests: "b"', sweep_pb2.Sweep)
        params = sweep.merged(base, 'tests: "c"', "test")
        assert isinstance(params, sweep_pb2.Sweep)
        self.assertEqual(list(params.tests), ["c"])

    def test_errors_name_the_variant(self) -> None:
        with self.assertRaisesRegex(parameters.ParameterError, "variant x"):
            sweep.merged(self.base, "width: 3", "variant x")

    def test_a_variant_clears_fields_before_its_changes(self) -> None:
        # What a snippet can't say: the multiplier unset, back to its
        # default.
        params = sweep.merged(self.base, "", "test", ["multiplier"])
        assert isinstance(params, parameters_pb2.MosfetSize)
        self.assertFalse(params.HasField("multiplier"))
        self.assertEqual(params.multiplier, 1)
        self.assertEqual(params.w.um, 2)
        # A message cleared and set again keeps none of the base's fields,
        # where merged alone it would; a field in a message, a repeated
        # field.
        base = text_format.Parse(
            'condition { corner: "tt" sample: 3 swept { name: "x" } }',
            measurement_pb2.Measurement(),
        )
        cases = (
            (["condition"], 'condition { corner: "ss" }', 'condition { corner: "ss" }'),
            (
                [],
                'condition { corner: "ss" }',
                'condition { corner: "ss" sample: 3 swept { name: "x" } }',
            ),
            (
                ["condition.sample"],
                "",
                'condition { corner: "tt" swept { name: "x" } }',
            ),
            (["condition.swept"], "", 'condition { corner: "tt" sample: 3 }'),
        )
        for clear, changes, expected in cases:
            with self.subTest(clear=clear, changes=changes):
                measured = sweep.merged(base, changes, "test", clear)
                self.assertEqual(
                    measured,
                    text_format.Parse(expected, measurement_pb2.Measurement()),
                )
        # A path through a message that the base doesn't set clears nothing.
        unset = parameters.cleared(parameters_pb2.MosfetSize(), ["l.um"], "test")
        self.assertFalse(unset.HasField("l"))

    def test_clearing_names_its_field(self) -> None:
        for paths, message in (
            (["width"], "variant x: clear 'width': ledare.MosfetSize has no field"),
            (["w.mm"], "clear 'w.mm': ledare.Length has no field mm"),
            (["fingers.n"], "clear 'fingers.n': fingers is no field of"),
            # Cleared and not set again, a required field is missing.
            (["w"], "variant x: required fields are not set: w"),
        ):
            with (
                self.subTest(paths=paths),
                self.assertRaisesRegex(parameters.ParameterError, message),
            ):
                sweep.merged(self.base, "", "variant x", paths)


class QuantityTest(unittest.TestCase):
    """A quantity that a sweep's variant sets, whole and of its field's
    dimension, in a variant and in an axis, whose error is the sweep's
    before any variant runs."""

    def setUp(self) -> None:
        self.base = parameters.parse(
            'area { value: 2 unit: "um^2" }', ExposedOneof, "base"
        )

    def test_a_variant_sets_it_whole(self) -> None:
        params = sweep.merged(self.base, 'area { value: 3 unit: "m^2" }', "variant a")
        assert isinstance(params, ExposedOneof)
        self.assertEqual((params.area.value, params.area.unit), (3, "m^2"))
        for snippet, error in (
            ("area { value: 3 }", "variant a: area is overridden without its unit"),
            ('area { value: 3 unit: "V" }', "variant a: area: "),
        ):
            with (
                self.subTest(snippet),
                self.assertRaisesRegex(parameters.ParameterError, f"^{error}"),
            ):
                sweep.merged(self.base, snippet, "variant a")
        with self.assertRaisesRegex(
            parameters.ParameterError, "^variant a: clear 'area.unit': "
        ):
            sweep.merged(self.base, "", "variant a", ["area.unit"])

    def test_an_axis_sets_it_whole(self) -> None:
        with self.assertRaisesRegex(
            parameters.ParameterError,
            "^variant a_b: area is overridden without its value",
        ):
            sweep.variants(
                _sweep(
                    """
                    variants { name: "a" }
                    axes { values { name: "b" parameters: 'area { unit: "m^2" }' } }
                    """
                ),
                ExposedOneof,
            )


class WithTestsTest(unittest.TestCase):
    def test_the_flag_replaces_the_files_tests(self) -> None:
        file = _sweep('pdk: "sky130A" tests: "test_a" tests: "test_b"')
        self.assertIs(sweep.with_tests(file, []), file)
        narrowed = sweep.with_tests(file, ["test_c,test_d", "test_e"])
        self.assertEqual(list(narrowed.tests), ["test_c", "test_d", "test_e"])
        self.assertEqual(narrowed.pdk, "sky130A")
        self.assertEqual(list(file.tests), ["test_a", "test_b"])


# The module of another block, whose declared generator makes a stage of a
# length.
_STAGES = "blocks.stage.stage"


def _stage(p: Length, pdk: Pdk) -> Block:
    core = pdk.device_class("core")
    netlist = Netlist()
    nmos = core.nmos(w=core.min_width_nm, l=units.length_nm(p))
    netlist.add("M1", nmos, d="a", g="a", s="b", b="b")
    return netlist.build("stage", [inout("a"), inout("b")])


_STAGE = Generator("stage", Length, _stage, _STAGES)


def _placing(p: MosfetSize, pdk: Pdk) -> Block:
    """A parent of a stage, whose child fills in `l`, the stage's length;
    `w` is the parent's own."""
    netlist = Netlist()
    netlist.add("X1", _STAGE(p.l, pdk), a="a", b="b")
    return netlist.build("parent", [inout("a"), inout("b")])


_PARENT = Generator("parent", MosfetSize, _placing, "blocks.parent.parent")


# The specs of data of the sweeps' fixtures, in ledare/sweep/testdata: the
# parent's, which holds its own width and measures nothing, and the stage's,
# whose operating point reads its diode's gate at a bias.
_TESTDATA = "ledare/sweep/testdata"


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(own_path(f"{path}")) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


@functools.cache
def _spec_of_data(name: str, parameters_type: str) -> str:
    """The reference of the spec of data `name` of testdata, bundled in a
    file of its own, as a block's sweep names its spec,
    `ledare.spec.data_spec:<its file>`, with the module of its type, which
    the sweep answers its calls through."""
    found = data_spec.bundled(
        data_spec.Files(
            bench=_runfile(f"{_TESTDATA}/{name}.bench"),
            spec=_runfile(f"{_TESTDATA}/{name}.spec"),
            descriptors=_runfile("ledare/sweep/testdata_descriptors.binpb"),
            types={
                "operating_point": _runfile(
                    "ledare/spec/measurements/library/operating_point_description.binpb"
                )
            },
            parameters_type=parameters_type,
            requirements_type="ledare.NoRequirements",
            modules={
                "operating_point": "ledare.spec.measurements.library.operating_point"
            },
        )
    )
    path = Path(tempfile.mkdtemp()) / f"{name}_data_spec.binpb"
    path.write_bytes(found.SerializeToString(deterministic=True))
    return f"{data_spec.MODULE}:{path}"


def _parent_spec() -> str:
    return _spec_of_data("parent", "ledare.MosfetSize")


def _stage_spec() -> str:
    return _spec_of_data("stage", "ledare.Length")


class ElectromigrationTest(unittest.TestCase):
    """A variant's layout held to the PDK's electromigration limits, as the
    block's test holds it, at every DC state at every condition, but
    without its target's list and opt-out, which a sweep doesn't read."""

    def test_a_variants_wires_and_cuts(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        p = units.um(2)
        drawn = inverter_layout.draw(p, pdk)

        def measured(
            cls: type[Spec[Length, Use]],
            requirements: Use,
            without: str = "",
        ) -> reports_pb2.ElectromigrationReport:
            instance = cls(drawn.schematic, pdk, p, requirements=requirements)
            pooled = sweep.Pool(
                Path(tempfile.mkdtemp()),
                local_pool.Block.of(instance, "//t:inverter"),
                local_pool.pool_answers(pdk),
                [sweep.ELECTROMIGRATION],
            )
            return sweep.electromigration_report(
                without_pins(drawn.cell, without) if without else drawn.cell,
                drawn.schematic.package,
                limits_of(pdk, ()),
                lambda: pooled.read(sweep.ELECTROMIGRATION),
                "//t:inverter",
            )

        report = measured(BiasedSpec, Use(lifetime=lifetime()))
        self.assertEqual(report.error, "")
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, "
            "vdd 2.97, 3.3 and 3.63 V",
        )
        self.assertEqual({net.net for net in report.nets}, {"vdd", "vss", "y"})
        vdd = next(net for net in report.nets if net.net == "vdd")
        self.assertEqual(vdd.layers[0].worst.condition, "ff, 125 °C, vdd 3.63 V")
        # Its least-width wires and single cuts fall short on 8 of its nets'
        # layers, which the column counts, not their wires and cuts over the
        # limit, which are more.
        self.assertEqual(sweep._electromigration(report), "8")
        over = [
            wire for net in report.nets for layer in net.layers for wire in layer.over
        ]
        self.assertGreater(len(over), 8)
        # A spec that declares no DC state and no activity has nothing to
        # measure, whatever its target says; a use that states no lifetime,
        # and current with no way out, are the check's error, not the
        # variant's.
        idle = measured(IdleSpec, Use())
        self.assertEqual(
            idle.unchecked,
            "its spec declares no DC state and no activity: CMOS logic: no "
            "current at rest but leakage; a fixture whose input nothing drives",
        )
        self.assertEqual(sweep._electromigration(idle), "-")
        bare = measured(BiasedSpec, Use())
        self.assertIn("//t:inverter on gf180mcuD: its requirements don't", bare.error)
        self.assertEqual(sweep._electromigration(bare), "error")
        pinless = measured(BiasedSpec, Use(lifetime=lifetime()), without="vdd")
        self.assertIn(
            "enters a piece of vdd's metal that no pin leads out of", pinless.error
        )
        # A line at each MOSFET corner with each passive corner and supply.
        self.assertEqual(len(pinless.error.splitlines()), 75)
        self.assertEqual(sweep._electromigration(pinless), "error")

    def test_a_count_that_fails_is_a_sweep_error(self) -> None:
        """A report whose shortfalls the tests' program can't count, of a
        check that it doesn't know, is a SweepError of its error."""
        with self.assertRaisesRegex(
            sweep.SweepError,
            "the shortfalls of lvs's report couldn't be counted: ValueError: "
            "--check=lvs: not one of",
        ):
            sweep.shortfalls("lvs", reports_pb2.ElectromigrationReport(), {})

    def test_a_count_stopped_by_a_signal_names_it(self) -> None:
        """A count whose program a signal stopped, or that exited saying
        nothing, is a SweepError that names the signal or the status."""
        report = resistor_currents_report_pb2.ResistorCurrentsReport()
        for ended, said in [
            (-signal.SIGKILL, "the tests' program was stopped by SIGKILL"),
            (3, "the tests' program exited with 3"),
        ]:
            done = subprocess.CompletedProcess([], ended, b"", b"")
            with patch.object(sweep.subprocess, "run", return_value=done):
                with self.assertRaisesRegex(
                    sweep.SweepError, f"couldn't be counted: {said}$"
                ):
                    sweep.shortfalls("resistor_currents", report, {})

    def test_a_count_in_a_directory_of_any_name(self) -> None:
        """A count whose temporary directory's name isn't UTF-8, as the
        system's may be, counts as any other, as the sweep's Python counted
        it in process."""
        report = reports_pb2.MatchingReport(cell="pair")
        group = report.groups.add(name="M1/M2")
        group.rules.add(rule="dummies", passed=False)
        root = os.fsencode(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))
        if not _takes_undecodable_names(root):
            self.skipTest(
                "the file system refuses a name that isn't UTF-8, as APFS does, "
                "where Linux's take any bytes, and takes an ASCII one"
            )
        undecodable = root + b"/counts-\xff"
        os.makedirs(undecodable, exist_ok=True)
        with patch.object(tempfile, "tempdir", os.fsdecode(undecodable)):
            self.assertEqual(
                list(sweep.counted(sweep.READING, "matching", report).keys),
                ["M1/M2: dummies"],
            )
            self.assertEqual(
                sweep.shortfalls(
                    "resistor_currents",
                    resistor_currents_report_pb2.ResistorCurrentsReport(),
                    {},
                ),
                [],
            )

    def test_a_count_that_crashed_or_wrote_nothing_is_a_sweep_error(self) -> None:
        """A count's program that wrote bytes of no UTF-8 before a signal
        stopped it, that isn't there, or that exited 0 and wrote no counts,
        is a SweepError that says so, its words as UTF-8 can show them."""
        report = reports_pb2.MatchingReport(cell="pair")
        directory = Path(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))
        crashed = directory / "crashed.sh"
        crashed.write_text("#!/bin/sh\nprintf 'a\\377b' >&2\nkill -TERM $$\n")
        crashed.chmod(0o755)
        silent = directory / "silent.sh"
        silent.write_text("#!/bin/sh\nexit 0\n")
        silent.chmod(0o755)
        for program, said in [
            (crashed, "the tests' program was stopped by SIGTERM: a\ufffdb"),
            (directory / "no_such_program", "the tests' program couldn't run: "),
            (silent, "the tests' program exited with 0 and wrote no counts"),
        ]:
            with patch.object(sweep, "_runfile", return_value=program):
                with self.assertRaises(sweep.SweepError) as raised:
                    sweep.counted(sweep.READING, "matching", report)
            self.assertIn(
                f"the shortfalls of matching's report couldn't be counted: {said}",
                str(raised.exception),
            )

    def test_a_figure_holds_whatever_its_reason(self) -> None:
        """The block's own figures reach the voltages' count whatever their
        reasons, one too long for a command line and one of a NUL among
        them, and no other check's count reads them, as the sweep's Python
        counted each check's apart."""
        report = voltages_report_pb2.VoltagesReport(
            cell="b", pdk="sky130A", supply_v=1.9494
        )
        finding = report.transients.add(
            item="M1: V_GS",
            device="M1",
            kind="nmos",
            quantity="V_GS",
            volts=2.1,
            limit_v=1.95,
            ratio=2.1 / 1.95,
            over=True,
            state="cycling",
            time_s=0.25e-9,
            device_class="core",
            beyond_v=2.1 - 0.004,
        )
        finding.past.fraction, finding.past.seconds = 0.03, 6e-11
        finding.causes.add(node="y", beyond_v=0.15, volts=2.099)
        resistors = resistor_currents_report_pb2.ResistorCurrentsReport()
        resistors.resistors.add(item="R1", over=True)
        self.assertEqual(sweep.shortfalls("voltages", report, {}), ["y: overshoot"])
        for why in ("x" * 131072, "a\0b"):
            figures = {"core": listing_arguments.TransientFigure(1.1, 0.05, why)}
            self.assertEqual(sweep.shortfalls("voltages", report, figures), [])
            self.assertEqual(
                sweep.shortfalls("resistor_currents", resistors, figures), ["R1"]
            )


def _takes_undecodable_names(directory: bytes) -> bool:
    """Whether the file system takes, in `directory`, a name that holds a
    byte of no UTF-8, found by making one (signoff/program/program_test.py's
    probe). Linux's file systems take any bytes, so there a refusal fails
    the test rather than skipping its case; elsewhere a refusal is the
    name's encoding only where an ASCII name in the same place is made and
    the other is refused with EPERM or EILSEQ; any other error is raised."""
    import errno
    import sys

    plain = directory + b"/probe-ascii"
    os.makedirs(plain, exist_ok=True)
    os.rmdir(plain)
    undecodable = directory + b"/probe-\xff"
    try:
        os.makedirs(undecodable, exist_ok=True)
    except OSError as refused:
        if sys.platform.startswith("linux"):
            raise
        if refused.errno in (errno.EPERM, errno.EILSEQ):
            return False
        raise
    os.rmdir(undecodable)
    return True


class LimitsTest(unittest.TestCase):
    """sky130A's limits as a sweep takes them for a block's variants, as
    the block's pool's actions take them: Ledare's column at 125 °C, the
    block's own derating in its place, or none, where its exceptions file
    declines it."""

    def block(
        self,
        declined: Sequence[str] = (),
        overrides: Mapping[str, float] | None = None,
    ) -> sweep.Block:
        return sweep.Block(
            label="//t:inverter",
            generator=f"{__name__}:_PARENT",
            spec=_parent_spec(),
            layout=None,
            parameters_files={},
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
            declined_estimates={"sky130A": declined},
            estimate_overrides={"sky130A": overrides or {}},
        )

    def test_the_column_as_the_block_takes_it(self) -> None:
        pdk = pdk_lib.load("sky130A")
        column = "estimated_electromigration_at_125c"
        for overrides, share in (({}, 0.374), ({column: 0.5}, 0.5)):
            with self.subTest(overrides=overrides):
                tech = Tech(sweep.limits(self.block(overrides=overrides), pdk).pdk)
                self.assertAlmostEqual(_limit(tech, "m1", 125), share * 2.8)
        declined = sweep.limits(self.block(declined=[column]), pdk)
        self.assertEqual(declined.declined, {column: (125.0,)})


class UndeclaredTest(unittest.TestCase):
    """A variant that changes a child's field places a cell that no target
    declares, which its report names, as the children test does; its
    checks run all the same."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())

    def check(
        self, block: sweep.Block, changes: str, tests: Sequence[str] = ("test_width",)
    ) -> sweep_pb2.VariantReport:
        """The variant's report, its checks the spec's `tests`, by default
        the parent's, which build no bench."""
        report = sweep.check_variant(
            block,
            sweep_pb2.Sweep(pdk="sky130A", tests=tests),
            sweep_pb2.Variant(name="v", parameters=changes),
            self.directory / "v",
        )
        self.assertEqual(report.error, "")
        return report

    def assert_none(self, report: sweep_pb2.VariantReport) -> None:
        """That the variant places no cell that no target declares, and
        that its cells could be found."""
        self.assertEqual(list(report.undeclared), [])
        self.assertEqual(report.undeclared_error, "")

    def file(self, name: str, text: str) -> Path:
        path = self.directory / name
        path.write_text(text)
        return path

    def parent(self, width: str = "um: 2") -> sweep.Block:
        """The parent, with its child at 150 nm, as its sweep's arguments
        give it, the stage's file at an absolute path, and `width` its
        own."""
        stage = self.file("stage.txtpb", "nm: 150")
        return sweep.Block(
            label="//blocks/parent",
            generator=f"{__name__}:_PARENT",
            spec=_parent_spec(),
            layout=None,
            parameters_files={
                "sky130A": self.file("parent.txtpb", f"w {{ {width} }} l {{ nm: 150 }}")
            },
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
            children={"sky130A": (f"l|//blocks/stage|{__name__}:_STAGE|{stage}",)},
            others=(f"//blocks/stage|{__name__}:_STAGE|{_STAGES}",),
        )

    def test_a_variant_that_changes_a_childs_field_reports_the_instance(
        self,
    ) -> None:
        report = self.check(self.parent(), "l { nm: 200 }")
        self.assertEqual(
            list(report.undeclared),
            [
                sweep_pb2.UndeclaredInstance(
                    instance="X1",
                    generator=f"{__name__}:_STAGE",
                    child="l",
                    target="//blocks/stage",
                    differences=["nm: 200, not 150"],
                )
            ],
        )
        self.assertEqual(report.undeclared_error, "")
        # The spec ran on the variant.
        self.assertEqual(
            [e.label for e in report.schematic.expectations if e.passed], ["width"]
        )

    def test_a_variant_that_keeps_its_childrens_fields_reports_none(self) -> None:
        report = self.check(self.parent(), "w { um: 4 }")
        self.assert_none(report)
        self.assertEqual(len(report.schematic.expectations), 1)

    def test_a_childs_missing_file_is_the_variants_error(self) -> None:
        # The build's, unlike a bench that raises: the variant isn't checked.
        block = self.parent()
        (self.directory / "stage.txtpb").unlink()
        report = sweep.check_variant(
            block,
            sweep_pb2.Sweep(pdk="sky130A", tests=["test_width"]),
            sweep_pb2.Variant(name="v"),
            self.directory / "v",
        )
        self.assertIn("stage.txtpb", report.error)
        self.assertEqual(report.undeclared_error, "")
        self.assertFalse(report.HasField("schematic"))

    def test_a_variant_of_a_block_without_children_reports_none(self) -> None:
        stage = sweep.Block(
            label="//blocks/stage",
            generator=f"{__name__}:_STAGE",
            spec=_stage_spec(),
            layout=None,
            parameters_files={"sky130A": self.file("stage.txtpb", "nm: 150")},
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
        )
        report = self.check(stage, "nm: 300", tests=())
        self.assert_none(report)
        self.assertEqual(len(report.schematic.expectations), 1)
        # Nor does its report have the field, as before.
        self.assertNotIn("undeclared", text_format.MessageToString(report))


# The simulations of a variant's checks, in the test's process or a
# sweep's worker, one line each, of its request's digest and its key in a
# sweep's shared sessions, which the test reads. The test counts them by
# patching kernel.execute where they run (`_counted`): in a worker, which
# is spawned and so inherits no patch of the test's process, by checking
# its variants with `_counting_check`.
_SIMULATED = Path(tempfile.mkdtemp()) / "simulated.txt"
_EXECUTE = kernel.execute
_CHECK = sweep._check_serialized


def _counted_into(
    log: Path,
    request: session_pb2.SessionRequest,
    model_root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    *,
    timeout: int | None,
) -> session_pb2.SessionResult:
    with log.open("a") as lines:
        lines.write(
            f"{kernel.digest(request)} {session_cache.key(request, model_root)}\n"
        )
    return _EXECUTE(request, model_root, ngspice, environment, timeout=timeout)


_counted = functools.partial(_counted_into, _SIMULATED)


def _counting_check(
    log: Path,
    block: sweep.Block,
    plan: bytes,
    variant: bytes,
    directory: Path,
    task: sweep._Task,
) -> bytes:
    """The sweep's check of a variant in a worker process, which counts its
    simulations into `log`, a file of the test's process, which the worker
    is given with each variant in place of `sweep._check_serialized`."""
    with patch.object(
        kernel, "execute", side_effect=functools.partial(_counted_into, log)
    ):
        return _CHECK(block, plan, variant, directory, task)


def _worker_state(
    block: sweep.Block, plan: bytes, variant: bytes, directory: Path, task: sweep._Task
) -> bytes:
    """What a worker process has as it checks a variant, in place of
    checking it, in the report's `parameters`: LEDARE_WORKERS, the PDK that
    its task gives it, whether the kernel is the test's patch, the thread
    caps of its environment, and whether it holds the run's lock of
    workers."""
    locked = False
    with (directory.parent / sweep._WORKERS_LOCK).open("w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            locked = True
    state = [
        f"workers={os.environ.get('LEDARE_WORKERS')}",
        f"pdk={pdk_pb2.Pdk.FromString(task.pdk).name}",
        f"patched={isinstance(kernel.execute, Mock)}",
        f"threads={os.environ.get('OMP_NUM_THREADS')}",
        f"locked={locked and len(sweep._held) == 1}",
    ]
    return sweep_pb2.VariantReport(
        name=sweep_pb2.Variant.FromString(variant).name, parameters=" ".join(state)
    ).SerializeToString()


def _gated_start(gate: Path, lock: sweep._PassedFile, workers: int) -> None:
    """A worker's start that waits until the test creates `gate`, and only
    then runs the sweep's own (`_start_worker`), which, before its pool's
    process locked the file of workers, took the lock itself."""
    deadline = time.monotonic() + 120
    while not gate.exists():
        if time.monotonic() > deadline:
            raise TimeoutError(f"{gate} wasn't created")
        time.sleep(0.01)
    _START_WORKER(lock, workers)


_START_WORKER = sweep._start_worker


def _doomed_run(output: Path, pids: Path, gate: Path) -> None:
    """A run's process, spawned by the test, that queues a variant for a
    worker of its pool and, as soon as the pool has started the worker,
    writes the pool's processes' pids into `pids` and dies, while the
    worker waits, before its own start, until the test creates `gate`."""

    def die(futures: object) -> NoReturn:
        pids.write_text(" ".join(str(p.pid) for p in multiprocessing.active_children()))
        os._exit(0)

    with (
        patch.object(sweep, "as_completed", die),
        patch.object(sweep, "_start_worker", functools.partial(_gated_start, gate)),
    ):
        sweep._check_in_pool(
            sweep.Block(
                label="//test:stub",
                generator="unused",
                spec="unused",
                layout=None,
                parameters_files={},
                requirements_files={},
                magic=None,
                netgen=None,
                klayout=None,
            ),
            sweep_pb2.Sweep(pdk="stub"),
            [sweep_pb2.Variant(name="v")],
            output,
            1,
            1,
            lambda _, __: None,
            output,
            pdk_lib.Pdk(pdk_pb2.Pdk(name="stub")),
        )


class SharedSessionsTest(unittest.TestCase):
    """A sweep's variants share their sessions' results through a directory
    of its output of the run's own, which no other run's are."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        stage = self.directory / "stage.txtpb"
        stage.write_text("nm: 500")
        self.block = sweep.Block(
            label="//blocks/stage",
            generator=f"{__name__}:_STAGE",
            spec=_stage_spec(),
            layout=None,
            parameters_files={"gf180mcuD": stage},
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
        )
        self.output = self.directory / "out"
        self.output.mkdir()
        _SIMULATED.unlink(missing_ok=True)

    def run_alike(self, jobs: int) -> sweep_pb2.SweepReport:
        counting = functools.partial(_counting_check, _SIMULATED)
        with patch.object(sweep, "_check_serialized", counting):
            return sweep.run(
                self.block,
                _sweep(
                    'pdk: "gf180mcuD" variants { name: "a" } variants { name: "b" }'
                ),
                self.output,
                jobs=jobs,
                workers=1,
            )

    def test_variants_alike_simulate_once(self) -> None:
        """One at a time, then two at once, each waiting for the other, the
        variants simulate their one session once; the second run with what
        a stopped run left under the key of the variants' request, which no
        other run reads, and which it removes."""
        sessions = []
        for jobs in (1, 2):
            with self.subTest(jobs=jobs):
                _SIMULATED.unlink(missing_ok=True)
                first, second = self.run_alike(jobs).variants
                self.assertEqual((first.error, second.error), ("", ""))
                self.assertEqual(first.schematic, second.schematic)
                self.assertTrue(all(e.passed for e in first.schematic.expectations))
                # One session: the other variant read its result.
                (session,) = _SIMULATED.read_text().splitlines()
                sessions.append(session)
                self.assertEqual(list(self.output.glob(".ledare_sessions-*")), [])
                _, key = session.split()
                stale = self.output / ".ledare_sessions-stopped"
                stale.mkdir()
                (stale / f"{key}.binpb").write_bytes(b"from a stopped sweep")
        self.assertEqual(sessions[0], sessions[1])

    def test_a_second_run_into_an_output_is_refused(self) -> None:
        with (self.output / ".ledare_sweep.lock").open("w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            with self.assertRaisesRegex(sweep.SweepError, "another sweep is running"):
                self.run_alike(1)

    def test_a_run_is_refused_while_a_stopped_runs_workers_live(self) -> None:
        """A worker of a run whose process was killed holds the file of
        workers shared, as `_start_worker` keeps it, which refuses a run as
        the run's own lock does."""
        with (self.output / ".ledare_sweep_workers.lock").open("w") as lock:
            fcntl.flock(lock, fcntl.LOCK_SH)
            with self.assertRaisesRegex(sweep.SweepError, "its worker processes"):
                self.run_alike(1)
        self.assertEqual(list(self.output.glob(".ledare_sessions-*")), [])

    def test_a_worker_whose_run_died_before_it_started_refuses_a_run(
        self,
    ) -> None:
        """A run's process that queues a variant and dies at once, before
        its spawned worker has started, which waits before its start until
        a run's admission has been tried, leaves the worker holding the file
        of workers locked, as the pool's process locked it before the
        worker started and passed it the open file: a run into the output
        is refused until the worker ends, rather than started while the
        worker may still write into it."""
        pids = self.directory / "pids.txt"
        gate = self.directory / "gate"
        doomed = multiprocessing.get_context("spawn").Process(
            target=_doomed_run, args=(self.output, pids, gate)
        )
        doomed.start()

        def release() -> None:
            # Whatever fails first, no process of this test outlives it: the
            # gate opens and the orphaned workers are killed.
            gate.touch()
            if pids.exists():
                for pid in (int(pid) for pid in pids.read_text().split()):
                    with contextlib.suppress(ProcessLookupError):
                        os.kill(pid, signal.SIGKILL)

        self.addCleanup(release)
        doomed.join(timeout=120)
        if doomed.is_alive():
            doomed.kill()
            doomed.join()
        self.assertEqual(doomed.exitcode, 0)
        orphans = [int(pid) for pid in pids.read_text().split()]
        self.assertTrue(orphans)
        try:
            with (
                self.assertRaisesRegex(sweep.SweepError, "its worker processes"),
                sweep._shared_sessions(self.output),
            ):
                pass
        finally:
            gate.touch()
            for pid in orphans:
                with contextlib.suppress(ProcessLookupError):
                    os.kill(pid, signal.SIGKILL)
        # As the worker ends, its lock goes with it.
        deadline = time.monotonic() + 60
        while True:
            try:
                with sweep._shared_sessions(self.output):
                    break
            except sweep.SweepError:
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.05)

    def test_a_worker_checks_its_variant_on_its_runs_pdk(self) -> None:
        """The variant's own check, in a spawned worker, builds its circuit
        on the PDK that the run gave it, not on the one that `pdk_lib.load`
        gives the worker: here one whose core MOSFETs are at least 100 um
        long, which the stage's 500 nm falls short of."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_lib.load("gf180mcuD").descriptor)
        for device_class in descriptor.device_classes:
            if device_class.name == "core":
                device_class.nmos.min_length_nm = 100_000
        reports: list[sweep_pb2.VariantReport] = []
        done = sweep._check_in_pool(
            self.block,
            _sweep('pdk: "gf180mcuD"'),
            [sweep_pb2.Variant(name="a")],
            self.output,
            1,
            1,
            lambda _, report: reports.append(report),
            Path(tempfile.mkdtemp()),
            pdk_lib.Pdk(descriptor),
        )
        self.assertTrue(done)
        (report,) = reports
        self.assertIn("500 nm is below the minimum 100000 nm", report.error)

    def test_a_worker_is_spawned_and_given_its_state(self) -> None:
        """A worker inherits nothing of the run's process but its
        environment: not the test's patch of the kernel, nor the run's
        LEDARE_WORKERS, which it is given as it starts, as it is the lock of
        workers, which it holds, nor the PDK, which it is given with each
        variant, as the run loaded it, here one of the test's own."""
        own = pdk_lib.Pdk(pdk_pb2.Pdk(name="own"))
        with (
            patch.object(kernel, "execute", side_effect=_counted),
            patch.object(sweep, "_check_serialized", _worker_state),
            patch.dict(os.environ, {"LEDARE_WORKERS": "7"}),
        ):
            reports: list[sweep_pb2.VariantReport] = []
            done = sweep._check_in_pool(
                self.block,
                _sweep('pdk: "gf180mcuD"'),
                [sweep_pb2.Variant(name="a"), sweep_pb2.Variant(name="b")],
                self.output,
                2,
                3,
                lambda _, report: reports.append(report),
                self.output,
                own,
            )
        self.assertTrue(done)
        self.assertEqual(
            {report.parameters for report in reports},
            {"workers=3 pdk=own patched=False threads=1 locked=True"},
        )
        # The workers have ended, and with them their lock.
        with (self.output / ".ledare_sweep_workers.lock").open("w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)


# The checks that read the electromigration check's pool beside it and
# that a sweep runs but those that the tests here leave out by name, as
# ledare.bzl gives them to a block's sweep (`--pool-check`), from the
# listing that it writes of them (`pool_checks_listing`), so that a check
# that the build gives a sweep is one that these tests run: the hot carrier
# check simulates a pool of its own, its channels, which the variant's pool
# doesn't hold, where these tests hold that nothing simulates again.

# The checks whose Rust programs read the PDK's sign-off file, which their
# actions give them (`signoff` of ledare.bzl's _POOL_CHECKS).
_READS_SIGNOFF = (
    "diode_bias",
    "high_voltage_wells",
    "preferred_resistor_currents",
    "resistor_currents",
)

_POOL_CHECKS = tuple(
    sweep.PoolCheck.parse(argument) for argument in pool_checks_listing.POOL_CHECKS
)


def _overstressed(report: sweep_pb2.VariantReport) -> list[str]:
    """The drains that the variant's hot carrier check finds over the
    V_DS that stresses them, by their items."""
    return [
        device.drain.item for device in report.hot_carriers.devices if device.drain.over
    ]


def measure(given: Given) -> Message:
    """A check's function that fails, for the sweep to report."""
    raise ValueError(f"a broken check, given {given.target}")


class PoolChecksTest(unittest.TestCase):
    """The checks that read the electromigration check's pool beside it,
    each run as its action runs it, by the function that its program's
    command line calls, given the variant's readings of its pool, which the
    Rust programs that a block's actions run make in process, once for
    every check (`sweep.Pool`, ledare/signoff/local_pool.py); those that
    read the cells only with a layout; their reports in the variant's
    record, by their keys, those that the command lines write of the same
    pool; and how many shortfalls they find, as the target's
    known_violations keys them."""

    def setUp(self) -> None:
        self.on("gf180mcuD", Use(lifetime=lifetime()))
        _SIMULATED.unlink(missing_ok=True)

    def on(self, pdk: str, use: Use) -> None:
        """The inverter, 2 um wide, on `pdk`, as a block whose use is `use`,
        and a variant's pool for it, not yet made."""
        self.pdk = pdk_lib.load(pdk)
        self.p = units.um(2)
        self.drawn = inverter_layout.draw(self.p, self.pdk)
        self.directory = Path(tempfile.mkdtemp())
        (self.directory / "parameters.txtpb").write_text(
            text_format.MessageToString(self.p)
        )
        requirements = self.directory / "requirements.txtpb"
        self.use = use
        requirements.write_text(text_format.MessageToString(self.use))
        testing = "ledare.signoff.electromigration.testing"
        self.block = sweep.Block(
            label="//t:inverter",
            generator=f"{testing}:inverter",
            spec=f"{testing}:BiasedSpec",
            layout=placed_rows.reference(f"{testing}:inverter", "inverter.stk"),
            parameters_files={pdk: self.directory / "parameters.txtpb"},
            requirements_files={pdk: requirements},
            magic=None,
            netgen=None,
            klayout=None,
            pool_checks=_POOL_CHECKS,
        )
        self.instance = BiasedSpec(
            self.drawn.schematic, self.pdk, self.p, requirements=self.use
        )
        self.pool = self.pool_of(self.instance)

    def pool_of(self, instance: Spec[Any, Any]) -> sweep.Pool:
        """The variant's pool of `instance`, read by the electromigration
        check and every check here, as the sweep's variant's is."""
        return sweep.Pool(
            Path(tempfile.mkdtemp()),
            local_pool.Block.of(instance, self.block.label),
            local_pool.pool_answers(self.pdk),
            [sweep.ELECTROMIGRATION, *(found.check for found in _POOL_CHECKS)],
        )

    def checked(self, cell: bool) -> sweep_pb2.VariantReport:
        """The variant's report of the checks, given its pool, which none of
        them may simulate again, with its cell or, as a schematic_only
        sweep, without."""
        report = sweep_pb2.VariantReport(name="v")
        with patch.object(kernel, "execute", side_effect=_counted):
            sweep.pool_reports(
                self.block,
                self.pdk,
                self.drawn.schematic.package,
                self.drawn.cell if cell else None,
                self.pool,
                report,
            )
        return report

    def written(self) -> sweep_pb2.VariantReport:
        """The reports that the checks' programs write, as their actions
        do, simulating nothing: each given the variant's cells and circuit,
        the readings of the variant's pool in a file, as the pool's readings
        action writes them (local_pool.py), and the PDK's answers of the
        pool's programs and of its own."""
        assert self.pool.found is not None
        pdk = self.pdk.name
        files = Path(tempfile.mkdtemp())
        cells = files / "cells.binpb"
        cells.write_bytes(self.drawn.cell.library(pdk).SerializeToString())
        circuit = files / "circuit.binpb"
        circuit.write_bytes(self.drawn.schematic.package.SerializeToString())
        report = sweep_pb2.VariantReport(name="v")
        with patch.object(kernel, "execute", side_effect=_counted):
            for found_check in _POOL_CHECKS:
                readings = files / f"{found_check.check}_readings.binpb"
                readings.write_bytes(self.pool.found[found_check.check])
                out = files / f"{found_check.check}.binpb"
                own = pool_checks_listing.ANSWERS[found_check.check]
                given = [
                    "report",
                    *([f"--cells={cells}"] if found_check.cells else []),
                    f"--circuit={circuit}",
                    f"--pdk={pdk}",
                    f"--block={self.block.label}",
                    f"--readings={readings}",
                    f"--pool-answers={answers_files.path(pdk, 'pool')}",
                    *([f"--answers={answers_files.path(pdk, own)}"] if own else []),
                ]
                module = importlib.import_module(found_check.program)
                found = getattr(report, found_check.check)
                if hasattr(module, "PROGRAM"):
                    # A Rust program, as its action runs it, given the
                    # PDK's files (programs.py).
                    found.ParseFromString(
                        self.run_program(module.PROGRAM, found_check.check, pdk, given)
                    )
                    continue
                code = module.main([*given, f"--report={out}"])
                self.assertEqual(code, 0)
                found.ParseFromString(out.read_bytes())
        return report

    def run_program(
        self, path: str, check: str, pdk: str, given: Sequence[str]
    ) -> bytes:
        """The report of the Rust program at `path`, of `check`, run on
        `given`, its action's arguments, with `pdk`'s descriptor and, of a
        check that reads it, its sign-off file."""
        found = pdk_lib.load(pdk)
        files = {"descriptor": found.descriptor.SerializeToString()}
        extra = ["--descriptor={descriptor}"]
        if check in _READS_SIGNOFF:
            files["signoff"] = signoff_lib.file_of(found).SerializeToString()
            extra.append("--signoff={signoff}")
        written = programs.run(
            path, [*given, *extra, "--report={report}"], files, ["report"]
        )
        return written["report"]

    def test_they_are_the_listings_every_one(self) -> None:
        """Each check that the build gives a sweep runs here, the hot
        carrier check, of its own pool of channels, among them."""
        listed = [a.split("|")[0] for a in pool_checks_listing.POOL_CHECKS]
        self.assertEqual([pooled.check for pooled in _POOL_CHECKS], listed)
        self.assertEqual(set(pool_checks_listing.ANSWERS), set(listed))
        self.assertIn("diode_bias", listed)
        self.assertIn(sweep.HOT_CARRIERS, listed)

    def test_they_read_what_the_electromigration_check_simulated(self) -> None:
        with patch.object(kernel, "execute", side_effect=_counted):
            electromigration = sweep.electromigration_report(
                self.drawn.cell,
                self.drawn.schematic.package,
                limits_of(self.pdk, ()),
                lambda: self.pool.read(sweep.ELECTROMIGRATION),
                self.block.label,
            )
        self.assertEqual(electromigration.error, "")
        simulated = _SIMULATED.read_text().split()
        self.assertTrue(simulated)
        _SIMULATED.unlink()
        report = self.checked(cell=True)
        # As the actions' programs write them, of the same pool in files.
        self.assertEqual(report, self.written())
        # Nothing simulated again.
        self.assertFalse(_SIMULATED.exists())
        self.assertEqual(report.voltages.error, "")
        self.assertEqual(list(report.voltages.states), ["midway"])
        self.assertEqual(report.voltages.conditions, electromigration.conditions)
        self.assertEqual(
            (report.resistor_currents.error, len(report.resistor_currents.resistors)),
            ("", 0),
        )
        # GF180MCU marks its high-voltage wells by their devices, and states
        # no current that it prefers in a resistor.
        self.assertIn(
            "gf180mcuD answers it unchecked", report.high_voltage_wells.unchecked
        )
        self.assertIn(
            "gf180mcuD answers it unchecked",
            report.preferred_resistor_currents.unchecked,
        )
        # The inverter's gates draw nothing at its DC state.
        for poly in (report.poly_currents, report.narrow_poly):
            self.assertEqual((poly.error, len(poly.nets)), ("", 0))
        # Its hot carrier check reads its DC state, as its spec declares no
        # activity, of which its pool of channels has none: each MOSFET,
        # conducting at half the supply, over the estimate of a V_DS that
        # stresses it, the two shortfalls that the `volts` column counts.
        self.assertEqual(report.hot_carriers.error, "")
        self.assertEqual(_overstressed(report), ["MN: V_DS", "MP: V_DS"])
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "2")

    def test_the_cells_reach_a_check_as_its_action_reads_them(self) -> None:
        """On sky130A, which marks its high-voltage wells, the drawn cell
        that the sweep gives the high-voltage wells' check measures as the
        cells in its action's file do: vdd's well at 1.8 V, at the use's
        nominal supply alone, as high_voltage_wells_test's MainTest."""
        self.on("sky130A", Use(lifetime=lifetime(celsius=90, scales=(1.0,))))
        with patch.object(kernel, "execute", side_effect=_counted):
            self.pool.make()
        _SIMULATED.unlink()
        report = self.checked(cell=True)
        self.assertEqual(report, self.written())
        self.assertFalse(_SIMULATED.exists())
        self.assertEqual(report.high_voltage_wells.error, "")
        (vdd,) = report.high_voltage_wells.wells
        self.assertEqual((vdd.item, vdd.falls_short), ("vdd", False))
        self.assertAlmostEqual(vdd.volts, 1.8, places=4)

    def test_a_schematic_only_sweep_simulates_the_pool_for_them(self) -> None:
        """Without a layout, the checks but those that read the cells, from
        the pool that the sweep makes for them."""
        with patch.object(kernel, "execute", side_effect=_counted):
            self.pool.make()
        self.assertTrue(_SIMULATED.read_text().split())
        _SIMULATED.unlink()
        report = self.checked(cell=False)
        self.assertFalse(_SIMULATED.exists())
        self.assertEqual(report.voltages.error, "")
        self.assertEqual(list(report.voltages.states), ["midway"])
        self.assertTrue(report.HasField("resistor_currents"))
        self.assertTrue(report.HasField("preferred_resistor_currents"))
        self.assertEqual(_overstressed(report), ["MN: V_DS", "MP: V_DS"])
        self.assertFalse(report.HasField("high_voltage_wells"))
        self.assertFalse(report.HasField("poly_currents"))
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "2")

    def test_what_keeps_the_pool_from_simulating_is_each_checks_error(self) -> None:
        """A use that states no lifetime: the pool plans and simulates
        nothing, and each check, whose readings say so, says why it can't
        measure."""
        instance = BiasedSpec(
            self.drawn.schematic, self.pdk, self.p, requirements=Use()
        )
        self.pool = self.pool_of(instance)
        with patch.object(kernel, "execute", side_effect=_counted):
            self.pool.make()
        self.assertFalse(_SIMULATED.exists())
        assert self.pool.found is not None
        self.assertEqual(self.pool.failure, "")
        self.assertFalse(PoolReadings.FromString(self.pool.found["voltages"]).read)
        report = sweep_pb2.VariantReport(name="v")
        sweep.pool_reports(
            self.block, self.pdk, self.drawn.schematic.package, None, self.pool, report
        )
        self.assertIn("its requirements don't", report.voltages.error)
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "error")

    def test_a_pool_that_fails_is_each_checks_error(self) -> None:
        """A simulation of the pool that fails, kept, which each check
        reports as its error rather than simulate it again: whether the
        electromigration check made it, whose own error it is too, or a
        schematic_only sweep did, for them."""

        def failing(*args: object, **kwargs: object) -> NoReturn:
            raise kernel.SimulationError("ngspice gave up")

        made = Mock(wraps=local_pool.written)
        with (
            patch.object(kernel, "execute", side_effect=failing),
            patch.object(sweep.local_pool, "written", made),
        ):
            electromigration = sweep.electromigration_report(
                self.drawn.cell,
                self.drawn.schematic.package,
                limits_of(self.pdk, ()),
                lambda: self.pool.read(sweep.ELECTROMIGRATION),
                self.block.label,
            )
            report = sweep_pb2.VariantReport(name="v")
            sweep.pool_reports(
                self.block,
                self.pdk,
                self.drawn.schematic.package,
                self.drawn.cell,
                self.pool,
                report,
            )
            planned = self.pool_of(self.instance)
            with contextlib.suppress(kernel.SimulationError):
                planned.make()
        self.assertIn("SimulationError: ngspice gave up", electromigration.error)
        self.assertIn("SimulationError: ngspice gave up", planned.failure)
        # Once each, by the electromigration check and by the plan: no check
        # made it again.
        self.assertEqual(made.call_count, 2)
        for check in _POOL_CHECKS:
            found = getattr(report, check.check)
            self.assertIn("couldn't be simulated", found.error)
            self.assertIn("ngspice gave up", found.error)
            self.assertEqual(found.pdk, "gf180mcuD")
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "error")

    def test_a_failure_of_the_channels_alone_is_the_hot_carrier_checks(
        self,
    ) -> None:
        """Every session of the hot carrier check's own pool of channels
        failing, its channels' deck's (`savecurrents_bsim4`), and nothing
        else: that check reports it as its error, and the electromigration
        check and every other check that reads the pool measure as they do
        without it, as a sweep simulated the channels for that check
        alone."""
        instance = LogicSpec(
            self.drawn.schematic, self.pdk, self.p, requirements=self.use
        )
        self.pool = self.pool_of(instance)

        def failing(
            request: session_pb2.SessionRequest, *args: Any, **kwargs: Any
        ) -> session_pb2.SessionResult:
            if "savecurrents_bsim4" in request.deck:
                raise kernel.SimulationError("ngspice gave up on the channels")
            return _EXECUTE(request, *args, **kwargs)

        report = sweep_pb2.VariantReport(name="v")
        with patch.object(kernel, "execute", side_effect=failing):
            electromigration = sweep.electromigration_report(
                self.drawn.cell,
                self.drawn.schematic.package,
                limits_of(self.pdk, ()),
                lambda: self.pool.read(sweep.ELECTROMIGRATION),
                self.block.label,
            )
            sweep.pool_reports(
                self.block,
                self.pdk,
                self.drawn.schematic.package,
                self.drawn.cell,
                self.pool,
                report,
            )
        self.assertEqual((electromigration.error, self.pool.failure), ("", ""))
        self.assertTrue(electromigration.nets)
        self.assertTrue(
            report.hot_carriers.error.endswith(
                "ledare.sim.kernel.SimulationError: ngspice gave up on the channels\n"
            ),
            report.hot_carriers.error,
        )
        for check in _POOL_CHECKS:
            if check.check != sweep.HOT_CARRIERS:
                self.assertEqual(getattr(report, check.check).error, "", check.check)
        self.assertEqual(
            (list(report.voltages.states), list(report.voltages.activities)),
            ([], ["cycling"]),
        )
        self.assertTrue(report.voltages.transients)

    def test_a_pool_that_failed_is_read_as_its_failure_again(self) -> None:
        """What failed to make the pool, kept, which a check that reads it
        again is given without its programs run again, its words the
        failure's."""
        with patch.object(
            sweep.local_pool, "written", side_effect=ValueError("a slip")
        ) as made:
            with self.assertRaisesRegex(ValueError, "^a slip$"):
                self.pool.make()
            with self.assertRaises(sweep.PoolError) as again:
                self.pool.read("voltages")
        self.assertEqual(made.call_count, 1)
        self.assertIn("ValueError: a slip", self.pool.failure)
        self.assertEqual(str(again.exception), self.pool.failure)

    def test_a_variants_matching_reads_its_own_pdk(self) -> None:
        """The variant's matching program is given the descriptor of the
        PDK that the variant is checked on, as the check's action gives it,
        not the one that it would load by the PDK's name: here a copy of
        gf180mcuD's with a resistor's layout of a cell that only it has."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        own_resistor = descriptor.layout.resistors.add()
        own_resistor.CopyFrom(descriptor.layout.resistors[0])
        own_resistor.cell = "only_the_variants"
        own = pdk_lib.Pdk(descriptor)
        received: list[object] = []

        class Seen(Exception):
            pass

        def report(*args: object, **kwargs: object) -> NoReturn:
            received.extend(args)
            raise Seen

        # With tools named, which nothing before the matching runs, as its
        # fill and spec tests don't.
        block = dataclasses.replace(
            self.block, magic=Path("magic"), netgen=Path("netgen"), klayout=Path("k")
        )
        with (
            patch.object(sweep, "spec_report"),
            patch.object(sweep, "_fill"),
            patch.object(sweep.matching_program, "report", side_effect=report),
        ):
            variant = sweep.check_variant(
                block,
                _sweep('pdk: "gf180mcuD"'),
                sweep_pb2.Variant(name="v"),
                Path(tempfile.mkdtemp()),
                own,
            )
        self.assertIn("Seen", variant.error)
        self.assertIs(received[2], own)

    def test_a_check_that_fails_is_its_reports_error(self) -> None:
        broken = sweep.PoolCheck.parse(f"voltages|{__name__}|")
        block = dataclasses.replace(self.block, pool_checks=(broken,))
        report = sweep_pb2.VariantReport(name="v")
        sweep.pool_reports(
            block, self.pdk, self.drawn.schematic.package, None, self.pool, report
        )
        self.assertIn("ValueError: a broken check", report.voltages.error)
        self.assertEqual(
            (report.voltages.cell, report.voltages.pdk),
            (self.drawn.schematic.package.top, "gf180mcuD"),
        )
        self.assertEqual(sweep._volts(report, (broken,), {}), "error")

    def data(self) -> sweep.Block:
        """The block with a spec of data, the stage's, of the inverter's
        parameters, a length, which `sweep.run` reads the tests of before it
        checks the pool's checks: a block's spec is data, where the checks
        here read BiasedSpec's hooks directly."""
        return dataclasses.replace(self.block, spec=_stage_spec())

    def test_a_check_needs_a_function_of_its_program(self) -> None:
        """A check whose program has no `measure`, the function of what it
        measures from that the sweep calls, is refused before any variant
        runs."""
        without = sweep.PoolCheck.parse("voltages|ledare.parameters|")
        with self.assertRaisesRegex(sweep.SweepError, "has no function `measure`"):
            sweep.run(
                dataclasses.replace(self.data(), pool_checks=(without,)),
                _sweep('pdk: "gf180mcuD" variants { name: "v" }'),
                Path(tempfile.mkdtemp()),
                jobs=1,
                workers=1,
            )

    def test_a_check_needs_a_field_of_the_record(self) -> None:
        """A check that ledare.bzl gives the sweep, whose report its record
        has no field for, is refused before any variant runs."""
        missing = sweep.PoolCheck.parse(
            "preferred|ledare.signoff.voltages.voltages_program|"
        )
        block = dataclasses.replace(self.data(), pool_checks=(missing,))
        with self.assertRaisesRegex(sweep.SweepError, "no field of that name"):
            sweep.run(
                block,
                _sweep('pdk: "gf180mcuD" variants { name: "v" }'),
                Path(tempfile.mkdtemp()),
                jobs=1,
                workers=1,
            )
        with self.assertRaisesRegex(sweep.SweepError, r"<check>\|<program>\|\[cells\]"):
            sweep.PoolCheck.parse("voltages|ledare.signoff.voltages.voltages_program||")
        # A field of a report that lacks what the sweep reads of every
        # check's: LVS's has no `error` and no `unchecked`.
        lvs = sweep.PoolCheck.parse("lvs|ledare.signoff.voltages.voltages_program|")
        with self.assertRaisesRegex(
            sweep.SweepError, "ledare.LvsReport, which has no error, unchecked"
        ):
            sweep.run(
                dataclasses.replace(self.data(), pool_checks=(lvs,)),
                _sweep('pdk: "gf180mcuD" variants { name: "v" }'),
                Path(tempfile.mkdtemp()),
                jobs=1,
                workers=1,
            )


class FillTest(unittest.TestCase):
    """The fill's program as a sweep runs it (`_fill`), not a stand-in: of
    the descriptor that the sweep holds, not the stock one of its name, and
    its generators' logs kept in the variant's directory, which a failure
    names."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        # KLayout and Magic that refuse to run, each saying so.
        self.tools = SimpleNamespace()
        for tool in ("klayout", "magic"):
            stub = self.directory / tool
            stub.write_text(f"#!/bin/sh\necho 'the {tool} stub refuses' >&2\nexit 1\n")
            stub.chmod(0o755)
            setattr(self.tools, tool, stub)

    def _fill(self, pdk: Pdk) -> Path:
        """A block of one rectangle, drawn, filled on `pdk` by the sweep's
        `_fill` in the variant's directory: its working directory."""
        import gdstk

        from ledare.layout import cell_pb2
        from ledare.layout import gds as gds_lib

        top = gdstk.Cell("blk")
        top.add(gdstk.rectangle((-5, -5), (5, 5), layer=34, datatype=0))
        library = gdstk.Library(unit=gds_lib.UNIT, precision=gds_lib.PRECISION)
        library.add(top)
        drawn = self.directory / "drawn.gds"
        library.write_gds(str(drawn), timestamp=gds_lib.TIMESTAMP)
        cells = self.directory / "cells.binpb"
        cells.write_bytes(
            cell_pb2.Library(
                top="blk", pdk=pdk.name, cells=[cell_pb2.Cell(name="blk")]
            ).SerializeToString()
        )
        circuit = self.directory / "circuit.binpb"
        package = circuit_pb2.Package(top="blk")
        package.modules.add(name="blk").netlist.SetInParent()
        circuit.write_bytes(package.SerializeToString())
        workdir = self.directory / "fill"
        # The block's tools alone, which is all that `_fill` reads of it.
        sweep._fill(
            cast(Any, self.tools),
            pdk,
            drawn,
            cells,
            circuit,
            self.directory / "layout.gds",
            workdir,
        )
        return workdir

    def test_the_sweeps_descriptor_is_the_fills(self) -> None:
        # A descriptor that names no fill generator, as the sweep holds it:
        # refused, where the stock one's KLayout would run.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_lib.load("gf180mcuD").descriptor)
        descriptor.verification.ClearField("fill")
        with self.assertRaisesRegex(
            sweep.SweepError, "gf180mcuD's descriptor names no fill generator"
        ):
            self._fill(Pdk(descriptor))

    def test_a_failed_fill_names_its_generators_log_kept(self) -> None:
        with self.assertRaises(sweep.SweepError) as raised:
            self._fill(pdk_lib.load("gf180mcuD"))
        words = str(raised.exception)
        log = self.directory / "fill" / "0" / "klayout.log"
        self.assertIn(f"KLayout failed; see {log}", words)
        self.assertIn("the klayout stub refuses", log.read_text())


class SignoffTest(unittest.TestCase):
    """The sign-off checks of a variant's cell and circuit, as the block's
    sign-off checks' action measures them, or, in a schematic_only sweep,
    those of the circuit alone, the well bias, the device sizes, the MOS
    capacitors' and the speed-critical fanout."""

    def test_a_schematic_only_sweep_checks_the_well_bias(self) -> None:
        drawn = inverter_layout.draw(units.um(2), pdk_lib.load("gf180mcuD"))
        package = drawn.schematic.package
        found = sweep.circuit_signoff(package, pdk_lib.load("gf180mcuD"))
        self.assertEqual(
            list(found.checked),
            [
                "well_bias",
                "device_sizes",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ],
        )
        self.assertEqual(sweep._signoff(found), "ok")
        # SKY130's latch-up rules are under NDA: checked against Ledare's
        # estimate, GF180MCU's LU.9 and LU.10, which the report names, with
        # the bodies that it held; the inverter's MOS capacitors, of which it
        # has none, against Ledare's estimate of their gate area; and its
        # speed-critical nets, of which it states none, against Ledare's
        # estimate of their fanout.
        drawn = inverter_layout.draw(units.um(2), pdk_lib.load("sky130A"))
        package = drawn.schematic.package
        sky130 = sweep.circuit_signoff(package, pdk_lib.load("sky130A"))
        self.assertEqual(
            list(sky130.checked),
            [
                "well_bias",
                "device_sizes",
                "mos_capacitor_area",
                "speed_critical_fanout",
            ],
        )
        self.assertNotIn("well_bias", [u.hazard for u in sky130.unchecked])
        self.assertEqual(
            [(e.estimate, e.held) for e in sky130.estimated],
            [
                ("estimated_well_bias", 2),
                ("estimated_mos_capacitor_area", 0),
                ("estimated_speed_critical_fanout", 0),
            ],
        )
        self.assertEqual(sweep._signoff(sky130), "ok")

    def test_a_schematic_only_sweep_checks_the_device_sizes(self) -> None:
        """A transistor longer than its models' bins hold falls short in
        the circuit alone, which the sweep's column counts."""
        gf180 = pdk_lib.load("gf180mcuD")
        package = circuit_pb2.Package()
        package.CopyFrom(inverter_layout.draw(units.um(2), gf180).schematic.package)
        for module in package.modules:
            for device in module.netlist.devices:
                if device.WhichOneof("kind") == "mosfet":
                    device.mosfet.length_nm = 60_000
        found = sweep.circuit_signoff(package, gf180)
        self.assertEqual(
            sorted(f.item for f in found.findings if f.hazard == "device_sizes"),
            ["MN", "MP"],
        )
        self.assertNotEqual(sweep._signoff(found), "ok")

    def test_the_matched_cuts_are_counted_by_device_and_cut_layer(self) -> None:
        """The matched cuts, which the sign-off checks' code holds, counted
        as known_violations keys them, `M1: contact`, by the PDK's figures,
        gf180mcuD's CO.6iii and sky130A's TCONOVLP: the conformance
        fixture's matched pair, drawn with the least metal over its cuts,
        is two of them, its contacts on gf180mcuD and its mcons on sky130A,
        beside what else it falls short of."""

        def count(report: report_pb2.SignoffReport) -> int:
            column = sweep._signoff(report)
            return 0 if column == "ok" else int(column)

        for name, cut in (("gf180mcuD", "contact"), ("sky130A", "mcon")):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                fixture = hazard_fixtures.matched_cuts(pdk)
                found = sweep.signoff(fixture.cell, fixture.circuit, pdk)
                self.assertEqual(list(found.errors), [])
                matched = sorted(
                    f.item for f in found.findings if f.hazard == "matched_cuts"
                )
                self.assertIn("matched_cuts", found.checked)
                self.assertEqual(matched, [f"M1: {cut}", f"M2: {cut}"])
                others = report_pb2.SignoffReport()
                others.CopyFrom(found)
                del others.findings[:]
                others.findings.extend(
                    f for f in found.findings if f.hazard != "matched_cuts"
                )
                self.assertEqual(count(found), count(others) + 2)

    def test_what_keeps_the_checks_from_measuring_is_their_error(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        drawn = inverter_layout.draw(units.um(2), pdk)
        other = inverter_layout.draw(units.um(3), pdk)
        found = sweep.signoff(other.cell, drawn.schematic.package, pdk)
        self.assertIn("the cells are of", found.errors[0].reason)
        self.assertEqual(sweep._signoff(found), "error")
        # The circuit's alone, as a schematic_only sweep runs it, of a top
        # that names no module, which the checks' program refuses.
        package = circuit_pb2.Package()
        package.CopyFrom(drawn.schematic.package)
        package.top = "no_such_module"
        alone = sweep.circuit_signoff(package, pdk)
        self.assertIn("KeyError: 'no_such_module'", alone.errors[0].reason)
        self.assertEqual(sweep._signoff(alone), "error")


class TableTest(unittest.TestCase):
    def test_quantity(self) -> None:
        # A functional check's number, of no unit, as recorded.
        for value, text in ((1.0, "1"), (0.0, "0")):
            self.assertEqual(sweep.quantity(value, ""), text)
        # A quantity's figure takes the library's prefix, or none.
        for value, unit, text in (
            (1.34e-9, "s", "1.34ns"),
            (3.3, "V", "3.3V"),
            (0.5, "mV", "500uV"),
            (2.5, "um^2", "2.5um^2"),
            (4.3015e-10, "m^2", "430um^2"),
            (3.5362e-9, "m^2", "3536um^2"),
            (2.76e-5, "V/(%/mm)", "27.6uV/(%/mm)"),
            (0.5, "dBm", "0.5dBm"),
            (0.5, "V/V", "0.5V/V"),
            (40.0, "dB", "40dB"),
            (0.3, "LSB", "0.3LSB"),
            (0.002, "m^(1/2)", "0.002m^(1/2)"),
            (1e-15, "V*qm^13", "1e-15V*qm^13"),
            (1e-310, "m^34", "1e-310m^34"),
            (1e308, "km", "1e+308km"),
            (float("nan"), "V", "nanV"),
            # A number's unit, 1, is left out, and one that starts with a
            # digit is set apart from the value.
            (0.025, "1", "0.025"),
            (0.5, "1/K", "0.5 1/K"),
        ):
            with self.subTest(unit=unit):
                self.assertEqual(sweep.quantity(value, unit, of_quantity=True), text)

    def test_table_shows_worst_values_and_failures(self) -> None:
        def spec(value: float, passed: bool) -> spec_report_pb2.SpecReport:
            worst = measurement_pb2.Measurement(
                test="test_speed", label="delay", value=value, unit="s", quantity=True
            )
            return spec_report_pb2.SpecReport(
                expectations=[
                    spec_report_pb2.ExpectationSummary(
                        test="test_speed",
                        label="delay",
                        passed=passed,
                        failures=0 if passed else 3,
                        worst=worst,
                    )
                ]
            )

        report = sweep_pb2.SweepReport(
            variants=[
                sweep_pb2.VariantReport(
                    name="fast",
                    schematic=spec(1e-9, True),
                    width_um=4,
                    height_um=15,
                    drc=sweep_pb2.VariantReport().drc,
                    lvs={"netlists_match": True, "properties_match": True},
                    extracted=spec(2e-9, False),
                    symmetry={
                        "symmetric": True,
                        "compared": 10,
                        "mismatches": [{"quantity": "capacitance between a and b"}],
                    },
                    # Two rules that the groups fall short of: one of the
                    # cell's own groups, and one of a placed block's group
                    # that its own cell meets. One that the block's own cell
                    # falls short of too is the block's, not the variant's.
                    matching={
                        "groups": [
                            {
                                "name": "M1/M2",
                                "rules": [
                                    {"rule": "distance", "passed": True},
                                    {"rule": "dummies", "passed": False},
                                ],
                            },
                            {
                                "name": "X1:M1/M2",
                                "rules": [
                                    {"rule": "dummies", "inner": True},
                                    {"rule": "same metal", "passed": False},
                                ],
                            },
                            {"name": "R1/R2", "unchecked": "resistors"},
                        ]
                    },
                ),
                # A block without pairs, whose matched group falls short of
                # a rule.
                sweep_pb2.VariantReport(
                    name="grouped",
                    schematic=spec(1e-9, True),
                    width_um=4,
                    height_um=15,
                    drc=sweep_pb2.VariantReport().drc,
                    lvs={"netlists_match": True, "properties_match": True},
                    extracted=spec(1e-9, True),
                    symmetry={
                        "groups": [
                            {
                                "group": "M1/M2",
                                "level": "moderate",
                                "rules": [
                                    {
                                        "rule": "same drops",
                                        "compared": 2,
                                        "shortfalls": [{"net": "vss"}],
                                    }
                                ],
                            }
                        ]
                    },
                ),
                sweep_pb2.VariantReport(
                    name="broken", error="Traceback\nValueError: no"
                ),
            ]
        )
        report.variants[0].drc.violations = 2
        # Two nets' layers over their limits, one of them by two wires.
        report.variants[0].electromigration.CopyFrom(
            reports_pb2.ElectromigrationReport(
                nets=[
                    {
                        "net": "vdd",
                        "layers": [
                            {"layer": "m1", "over": [{"ratio": 1.2}, {"ratio": 1.1}]},
                            {"layer": "via1"},
                        ],
                    },
                    {"net": "vss", "layers": [{"layer": "m2", "over": [{"ratio": 2}]}]},
                ]
            )
        )
        report.variants[1].electromigration.CopyFrom(
            reports_pb2.ElectromigrationReport(
                nets=[{"net": "vdd", "layers": [{"layer": "m1"}]}]
            )
        )
        lines = sweep.table(report, (), {}).splitlines()
        self.assertEqual(
            lines[0].split(),
            [
                "variant",
                "size",
                "µm",
                "DRC",
                "LVS",
                "sym",
                "match",
                "em",
                "signoff",
                "volts",
                "delay",
            ],
        )
        self.assertEqual(
            lines[1].split(),
            [
                "fast",
                "4.0x15.0",
                "2",
                "ok",
                "1",
                "off",
                "2",
                "2",
                "-",
                "-",
                "1ns",
                "/",
                "2ns!3",
            ],
        )
        self.assertEqual(
            lines[2].split(),
            [
                "grouped",
                "4.0x15.0",
                "0",
                "ok",
                "1",
                "short",
                "-",
                "ok",
                "-",
                "-",
                "1ns",
                "/",
                "1ns",
            ],
        )
        self.assertEqual(lines[3].split()[:2], ["broken", "error:"])
        self.assertIn("ValueError: no", lines[3])

    def test_spec_errors_are_listed_below_the_table(self) -> None:
        """A label that every variant records in two units has no summary,
        so no column; its error is listed below the table, once by variant,
        stage and test."""
        problem = (
            "test_offset/offset is recorded in mV and in V: a label's "
            "measurements are in one unit at every condition, its limit's"
        )
        errored = spec_report_pb2.SpecReport(
            errors=[spec_report_pb2.TestError(test="test_offset", message=problem)] * 2
        )
        report = sweep_pb2.SweepReport(
            variants=[
                sweep_pb2.VariantReport(name="base", schematic=errored),
                sweep_pb2.VariantReport(name="wide", schematic=errored),
            ]
        )
        text = sweep.table(report, (), {})
        self.assertNotIn("offset", text.splitlines()[0])
        self.assertIn(
            f"Spec errors:\n  base, schematic: test_offset: {problem}\n"
            f"  wide, schematic: test_offset: {problem}",
            text,
        )

    def test_undeclared_instances(self) -> None:
        """A column of how many cells that no target declares each variant
        places, if any does, and their instances below the table, as the
        children test names them."""
        report = sweep_pb2.SweepReport(
            variants=[
                sweep_pb2.VariantReport(name="base"),
                sweep_pb2.VariantReport(
                    name="wide",
                    undeclared=[
                        {
                            "instance": "X2",
                            "more_instances": 1,
                            "generator": "blocks.inverter.inverter:inverter",
                            "child": "second",
                            "target": "//blocks/buffer:inverter_x3",
                            "differences": [
                                "wn.um: 3.0, not 2.52",
                                "l.um: 0.3, not 0.15",
                            ],
                        },
                        {
                            "instance": "bench test_delay/0/delays/0/0: XL",
                            "generator": "blocks.load.load:load",
                            "target": "//blocks/load",
                        },
                    ],
                ),
            ]
        )
        lines = sweep.table(report, (), {}).splitlines()
        self.assertEqual(
            lines[0].split(),
            [
                "variant",
                "size",
                "µm",
                "DRC",
                "LVS",
                "sym",
                "match",
                "em",
                "signoff",
                "volts",
                "undeclared",
            ],
        )
        self.assertEqual(lines[1].split(), ["base", *["-"] * 9])
        self.assertEqual(lines[2].split(), ["wide", *["-"] * 8, "2"])
        self.assertIn("Undeclared: cells that no target declares", lines[6])
        self.assertEqual(
            lines[7:],
            [
                "  wide: X2: made by blocks.inverter.inverter:inverter at "
                "parameters that are no child's: they differ from second "
                "(//blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; "
                "l.um: 0.3, not 0.15 (and 1 more instance)",
                "  wide: bench test_delay/0/delays/0/0: XL: made by "
                "blocks.load.load:load, the code of //blocks/load, which is "
                "no child: name its target in children",
            ],
        )
        # Cells that couldn't be found.
        report.variants[0].undeclared_error = "Traceback\nValueError: no load"
        lines = sweep.table(report, (), {}).splitlines()
        self.assertEqual(lines[1].split(), ["base", *["-"] * 8, "error"])
        self.assertEqual(lines[-1], "  base: couldn't be found: ValueError: no load")
        # Without any, neither the column nor the list.
        report.variants[0].undeclared_error = ""
        del report.variants[1].undeclared[:]
        self.assertNotIn("ndeclared", sweep.table(report, (), {}))

    def test_matching_column(self) -> None:
        """`ok` if the groups fall short of no rule; `-` if no group's rules
        are measured."""

        def column(matching: reports_pb2.MatchingReport) -> str:
            variant = sweep_pb2.VariantReport(name="v", matching=matching)
            variant.drc.violations = 0
            report = sweep_pb2.SweepReport(variants=[variant])
            return sweep.table(report, (), {}).splitlines()[1].split()[5]

        ok = {"name": "M1/M2", "rules": [{"rule": "distance", "passed": True}]}
        unchecked = {"name": "C1/C2", "unchecked": "capacitors"}
        self.assertEqual(column(reports_pb2.MatchingReport(groups=[ok])), "ok")
        self.assertEqual(column(reports_pb2.MatchingReport(groups=[unchecked])), "-")
        self.assertEqual(column(reports_pb2.MatchingReport()), "-")
        self.assertEqual(column(reports_pb2.MatchingReport(error="fingers")), "error")

    def test_electromigration_column(self) -> None:
        """`em` counts the nets' layers with a wire or a cut over its limit,
        as known_violations would list them, not the wires; `ok` if none;
        `-` if nothing was measured; `error` if the check couldn't
        measure."""

        def column(report: reports_pb2.ElectromigrationReport) -> str:
            variant = sweep_pb2.VariantReport(name="v", electromigration=report)
            variant.drc.violations = 0
            return (
                sweep.table(sweep_pb2.SweepReport(variants=[variant]), (), {})
                .splitlines()[1]
                .split()[6]
            )

        over = {"ratio": 1.5}
        short = reports_pb2.ElectromigrationReport(
            nets=[
                {"net": "vdd", "layers": [{"layer": "m1", "over": [over, over]}]},
                {
                    "net": "vss",
                    "layers": [
                        {"layer": "m1", "over": [over]},
                        {"layer": "via1", "over": [over]},
                        {"layer": "m2"},
                    ],
                },
            ]
        )
        self.assertEqual(column(short), "3")
        self.assertEqual(
            column(reports_pb2.ElectromigrationReport(nets=[{"net": "vdd"}])),
            "ok",
        )
        self.assertEqual(
            column(reports_pb2.ElectromigrationReport(unchecked="no DC state")),
            "-",
        )
        self.assertEqual(
            column(reports_pb2.ElectromigrationReport(error="no lifetime")),
            "error",
        )
        # Without a layout, nothing.
        variant = sweep_pb2.VariantReport(name="v")
        table = sweep.table(sweep_pb2.SweepReport(variants=[variant]), (), {})
        self.assertEqual(table.splitlines()[1].split()[6], "-")

    def test_the_legend_names_the_estimates_that_the_columns_count(
        self,
    ) -> None:
        """Each of Ledare's estimates of a check's figure that a variant's
        check held an item to, once, with the columns that count against
        it; none that held nothing."""
        firmness, basis = "Ledare's rough estimate", "another PDK's rule"
        well_bias = estimated_figure_pb2.EstimatedFigure(
            estimate="estimated_well_bias",
            phrase="well bias",
            source="GF180MCU's LU.9 and LU.10",
            missing="SkyWater's latch-up rules are under NDA",
            held=4,
            firmness=firmness,
            basis=basis,
        )
        gate_body = estimated_figure_pb2.EstimatedFigure(
            estimate="estimated_gate_body_voltage",
            phrase="gate-to-body voltage",
            source="GF180MCU's gate maximum to any node",
            missing="SkyWater's ranges give none",
            held=2,
            firmness=firmness,
            basis=basis,
        )
        # The hot carrier check's, which `volts` counts too.
        high_v_ds = estimated_figure_pb2.EstimatedFigure(
            estimate="estimated_hot_carriers",
            phrase="hot carriers' high V_DS",
            source="half of the class's most |V_DS|",
            missing="GF180MCU's 14.1.4.1 a gives no V_DS",
            held=3,
            firmness=firmness,
            basis="a rule of thumb",
        )
        idle = estimated_figure_pb2.EstimatedFigure(
            estimate="estimated_matched_sizes",
            phrase="matched sizes",
            firmness=firmness,
            basis=basis,
        )
        variants = [
            sweep_pb2.VariantReport(
                name=name,
                signoff=report_pb2.SignoffReport(estimated=[well_bias]),
                voltages=voltages_report_pb2.VoltagesReport(
                    estimated=[gate_body, gate_body]
                ),
                matching=reports_pb2.MatchingReport(estimated=[idle]),
                hot_carriers=hot_carriers_report_pb2.HotCarriersReport(
                    estimated=[high_v_ds]
                ),
            )
            for name in ("a", "b")
        ]
        table = sweep.table(sweep_pb2.SweepReport(variants=variants), (), {})
        self.assertIn(
            "The `signoff` column counts shortfalls against Ledare's rough "
            "estimate of the well bias (another PDK's rule: GF180MCU's LU.9 and "
            "LU.10), as SkyWater's latch-up rules are under NDA.",
            table,
        )
        self.assertEqual(table.count("The `volts` column counts"), 2)
        self.assertEqual(
            table.count(
                "The `volts` column counts shortfalls against Ledare's rough "
                "estimate of the hot carriers' high V_DS (a rule of thumb: half "
                "of the class's most |V_DS|), as GF180MCU's 14.1.4.1 a gives no "
                "V_DS."
            ),
            1,
        )
        self.assertNotIn("matched sizes", table)

    def test_signoff_column(self) -> None:
        """`signoff` counts the items that fall short, by hazard and item,
        as known_violations keys them, not the places where each does; `ok`
        if none; `-` if no check ran; `error` if one couldn't measure."""

        def column(report: report_pb2.SignoffReport) -> str:
            variant = sweep_pb2.VariantReport(name="v", signoff=report)
            return (
                sweep.table(sweep_pb2.SweepReport(variants=[variant]), (), {})
                .splitlines()[1]
                .split()[7]
            )

        def finding(hazard: str, item: str, ratio: float) -> dict[str, object]:
            return {"hazard": hazard, "item": item, "limit": 6, "ratio": ratio}

        short = report_pb2.SignoffReport(
            findings=[
                finding("tap_distance", "M1", 1.3),
                finding("tap_distance", "M1", 1.1),
                finding("tap_distance", "M2", 0.5),
                # A rule that states no figure: any finding falls short.
                {"hazard": "well_bias", "item": "M3"},
            ],
            checked=["tap_distance", "well_bias"],
        )
        self.assertEqual(column(short), "2")
        within = report_pb2.SignoffReport(
            findings=[finding("tap_distance", "M2", 0.5)], checked=["tap_distance"]
        )
        self.assertEqual(column(within), "ok")
        self.assertEqual(
            column(report_pb2.SignoffReport(unchecked=[{"hazard": "well_bias"}])),
            "-",
        )
        self.assertEqual(
            column(report_pb2.SignoffReport(errors=[{"hazard": "tap_distance"}])),
            "error",
        )

    def test_volts_column(self) -> None:
        """`volts` counts the shortfalls of every check that reads the
        electromigration check's pool beside it that ran, each as
        known_violations keys them: the voltages by the node and the cause
        that put items over their figures, and an item that no node puts
        there; `ok` if none; `-` if none measured anything; `error` if one
        couldn't measure."""

        def column(variant: sweep_pb2.VariantReport) -> str:
            table = sweep.table(
                sweep_pb2.SweepReport(variants=[variant]), _POOL_CHECKS, {}
            )
            return table.splitlines()[1].split()[8]

        def over(item: str, *nodes: str) -> voltages_report_pb2.VoltageFinding:
            return voltages_report_pb2.VoltageFinding(
                item=item,
                quantity=item.partition(": ")[2],
                volts=2.0,
                limit_v=1.95,
                ratio=2.0 / 1.95,
                over=True,
                state="cycling",
                condition="ss",
                time_s=1e-9,
                causes=[
                    {"node": node, "beyond_v": 0.2, "volts": 2.0} for node in nodes
                ],
            )

        # Three items over their figures, two of them from one node: two
        # entries; a resistor over its figure, and two over the current that
        # the PDK prefers, that one among them; the wells unchecked.
        variant = sweep_pb2.VariantReport(
            name="v",
            voltages=voltages_report_pb2.VoltagesReport(
                supply_v=1.9,
                transients=[
                    over("M1: V_GS", "y"),
                    over("M1: V_GD", "y"),
                    over("M2: V_DS"),
                ],
            ),
            resistor_currents=resistor_currents_report_pb2.ResistorCurrentsReport(
                resistors=[{"item": "R1", "over": True}, {"item": "R2"}]
            ),
            preferred_resistor_currents=resistor_currents_report_pb2.ResistorCurrentsReport(
                resistors=[{"item": "R1", "over": True}, {"item": "R2", "over": True}],
                guideline=True,
            ),
            high_voltage_wells=high_voltage_wells_report_pb2.HighVoltageWellsReport(
                unchecked="the PDK answers it unchecked"
            ),
        )
        self.assertEqual(column(variant), "5")
        variant.voltages.Clear()
        variant.voltages.cell = "c"
        variant.resistor_currents.Clear()
        variant.resistor_currents.cell = "c"
        self.assertEqual(column(variant), "2")
        variant.preferred_resistor_currents.Clear()
        variant.preferred_resistor_currents.cell = "c"
        self.assertEqual(column(variant), "ok")
        variant.voltages.unchecked = "its spec declares no DC state and no activity"
        variant.resistor_currents.unchecked = variant.voltages.unchecked
        variant.preferred_resistor_currents.unchecked = variant.voltages.unchecked
        self.assertEqual(column(variant), "-")
        variant.resistor_currents.error = "a use without a lifetime"
        self.assertEqual(column(variant), "error")
        # Without a layout, nothing.
        self.assertEqual(column(sweep_pb2.VariantReport(name="v")), "-")

    def test_volts_holds_the_blocks_own_figure_for_its_transients(self) -> None:
        """`volts` holds the voltages as the block's voltage test holds them,
        each item of a class that the block's own figure for its transients
        holds within it needing no entry (decided by the user on commit ca077a802), as
        ledare.bzl gives the block's figures to its sweep
        (`--transient-figures`), by process: one past it still counts."""

        def column(variant: sweep_pb2.VariantReport, figures: sweep.Figures) -> str:
            table = sweep.table(
                sweep_pb2.SweepReport(variants=[variant]), _POOL_CHECKS, figures
            )
            return table.splitlines()[1].split()[8]

        def kicked(
            item: str, node: str, fraction: float
        ) -> voltages_report_pb2.VoltageFinding:
            return voltages_report_pb2.VoltageFinding(
                item=item,
                device_class="core",
                quantity=item.partition(": ")[2],
                volts=2.0,
                beyond_v=1.996,
                limit_v=1.95,
                ratio=2.0 / 1.95,
                over=True,
                state="cycling",
                condition="ss",
                time_s=1e-9,
                causes=[{"node": node, "beyond_v": 0.2, "volts": 2.0}],
                past={"fraction": fraction, "seconds": fraction * 2e-9},
            )

        variant = sweep_pb2.VariantReport(
            name="v",
            voltages=voltages_report_pb2.VoltagesReport(
                supply_v=1.9,
                transients=[
                    kicked("M1: V_GS", "x", 0.02),
                    kicked("M2: V_DS", "y", 0.2),
                ],
            ),
        )
        self.assertEqual(column(variant, {}), "2")
        with tempfile.TemporaryDirectory() as directory:
            tf = Path(directory) / "transient_figures.binpb"
            tf.write_bytes(
                exceptions_pb2.TransientFigures(
                    figures=[
                        exceptions_pb2.ExtractedTransientFigure(
                            device_class="core",
                            peak=1.1,
                            duty=0.05,
                            why="a test's",
                        )
                    ]
                ).SerializeToString()
            )
            (figures,) = listing_arguments.transient_figures([f"sky130A|{tf}"]).values()
        self.assertEqual(column(variant, figures), "1")
        self.assertEqual(
            column(
                variant,
                {"core": listing_arguments.TransientFigure(1.1, 0.3, "a test's")},
            ),
            "ok",
        )

    def test_table_states_the_cap_on_the_supplies_once(self) -> None:
        """Where the cap lowers a test's supplies, the table says so after its
        legend, as the qualification table does, once for the variants'
        reports before and after layout; nothing where it lowers none."""
        capped = text_format.Parse(
            """
            pdk: "sky130A"
            supply_cap {
              device_class: "core" nominal: 1.8 highest: 1.95
              scale: 1.0833333333333333 kind: MODEL_VALIDITY source: "the models"
              capped { test: "test_speed" stated: 1.1 }
            }
            """,
            spec_report_pb2.SpecReport(),
        )
        variants = [
            sweep_pb2.VariantReport(name="a", schematic=capped, extracted=capped),
            sweep_pb2.VariantReport(name="b", schematic=capped),
        ]
        table = sweep.table(sweep_pb2.SweepReport(variants=variants), (), {})
        stated = (
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' "
            "nominal 1.8 V, is capped there, the highest that sky130A's voltage "
            "figures allow them, where its models of them are valid (the "
            "models): speed states 1.1 of nominal."
        )
        self.assertEqual(table.count(stated), 1)
        self.assertTrue(table.endswith("\n\n" + stated))
        del capped.supply_cap.capped[:]
        uncapped = sweep_pb2.VariantReport(name="a", schematic=capped)
        self.assertNotIn(
            "capped", sweep.table(sweep_pb2.SweepReport(variants=[uncapped]), (), {})
        )

    def test_table_names_the_chosen_mismatches_once(self) -> None:
        """The mismatches of Ledare's choosing that the variants' Monte
        Carlo tests rest on, as their reports name them, a sentence each
        after the legend, once for every variant's reports before and after
        layout."""
        chosen = text_format.Parse(
            """
            pdk: "gf180mcuD"
            chosen {
              estimate: "estimated_resistor_mismatch"
              phrase: "resistor mismatch"
              estimated: "Ledare's estimated"
              basis: "another PDK's figure"
              source: "SKY130's res_high_po"
              missing: "GF publishes none"
              device_class: "poly_high"
              coefficient_percent_um: 3.47
              tests: "test_offset"
            }
            """,
            spec_report_pb2.SpecReport(),
        )
        variants = [
            sweep_pb2.VariantReport(name="a", schematic=chosen, extracted=chosen),
            sweep_pb2.VariantReport(name="b", schematic=chosen),
        ]
        table = sweep.table(sweep_pb2.SweepReport(variants=variants), (), {})
        stated = (
            "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by "
            "Ledare's estimated resistor mismatch, 3.47 % µm (another PDK's "
            "figure: SKY130's res_high_po), as GF publishes none: offset."
        )
        self.assertEqual(table.count(stated), 1)
        self.assertTrue(table.endswith("\n\n" + stated))

    def test_a_sweep_file_declines_or_overrides_in_the_blocks_place(
        self,
    ) -> None:
        """What the variants take of Ledare's estimates: the block's
        exceptions file's declines and its own figures on the sweep's PDK, but
        where the sweep's file declines or overrides the same estimate, the
        sweep's, without a reason; an estimate that the run doesn't deal,
        one both declined and overridden, and a figure that is the
        estimate's own, or not above 0, are the sweep's errors. The legend
        says whose each is."""
        estimate = text_format.Parse(
            """
            name: "estimated_resistor_mismatch"
            mismatch {
              cell: "ppolyf_u_1k"
              coefficient { value: 3.47 unit: "%*um" }
            }
            """,
            estimate_part_pb2.EstimatePart(),
        )
        other = estimate_part_pb2.EstimatePart()
        other.CopyFrom(estimate)
        other.name = "estimated_other"
        block = sweep.Block(
            label="//t:resistor",
            generator="",
            spec="",
            layout=None,
            parameters_files={},
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
            declined_estimates={
                "gf180mcuD": ["estimated_resistor_mismatch"],
                "sky130A": ["estimated_other"],
            },
            estimate_overrides={
                "gf180mcuD": {"estimated_other": 2.0},
                "sky130A": {"estimated_resistor_mismatch": 9.0},
            },
        )
        estimated = [estimate, other]
        run = sweep_pb2.Sweep(pdk="gf180mcuD")
        self.assertEqual(
            sweep.taken(block, run, estimated),
            (frozenset({"estimated_resistor_mismatch"}), {"estimated_other": 2.0}),
        )
        run.estimate_overrides["estimated_resistor_mismatch"] = 2.5
        run.declined_estimates.append("estimated_other")
        self.assertEqual(
            sweep.taken(block, run, estimated),
            (frozenset({"estimated_other"}), {"estimated_resistor_mismatch": 2.5}),
        )
        for broken, message in [
            ('declined_estimates: "estimated_none"', "estimated_none, which is no"),
            (
                'declined_estimates: "estimated_other" '
                'estimate_overrides { key: "estimated_other" value: 1 }',
                "both declines and overrides estimated_other",
            ),
            (
                'estimate_overrides { key: "estimated_other" value: 3.47 }',
                "is the estimate's own figure",
            ),
            (
                'estimate_overrides { key: "estimated_other" value: 0 }',
                "not above 0",
            ),
        ]:
            with self.assertRaisesRegex(sweep.SweepError, message):
                sweep.taken(
                    block,
                    text_format.Parse(f'pdk: "gf180mcuD" {broken}', sweep_pb2.Sweep()),
                    estimated,
                )
        # An estimate of a finger's stress, whose own figure is a scale of
        # its coefficients, 1: the sweep's file declines or scales it as a
        # mismatch, and a scale of 1 is the estimate's own.
        stressed = estimate_part_pb2.EstimatePart(
            name="estimated_diffusion_stress",
            stress=estimate_part_pb2.DiffusionStress(),
        )
        for given, expected in [
            (
                'declined_estimates: "estimated_diffusion_stress"',
                (
                    frozenset(
                        {"estimated_resistor_mismatch", "estimated_diffusion_stress"}
                    ),
                    {"estimated_other": 2.0},
                ),
            ),
            (
                'estimate_overrides { key: "estimated_diffusion_stress" value: 0.5 }',
                (
                    frozenset({"estimated_resistor_mismatch"}),
                    {"estimated_other": 2.0, "estimated_diffusion_stress": 0.5},
                ),
            ),
        ]:
            with self.subTest(given=given):
                self.assertEqual(
                    sweep.taken(
                        block,
                        text_format.Parse(
                            f'pdk: "gf180mcuD" {given}', sweep_pb2.Sweep()
                        ),
                        [*estimated, stressed],
                    ),
                    expected,
                )
        with self.assertRaisesRegex(sweep.SweepError, "is the estimate's own figure"):
            sweep.taken(
                block,
                text_format.Parse(
                    'pdk: "gf180mcuD" estimate_overrides '
                    '{ key: "estimated_diffusion_stress" value: 1 }',
                    sweep_pb2.Sweep(),
                ),
                [*estimated, stressed],
            )

        chosen = text_format.Parse(
            """
            pdk: "gf180mcuD"
            chosen {
              estimate: "estimated_resistor_mismatch"
              phrase: "resistor mismatch"
              estimated: "Ledare's estimated"
              basis: "another PDK's figure"
              source: "SKY130's res_high_po"
              device_class: "poly_high"
              coefficient_percent_um: 3.47
              tests: "test_offset"
              declined: true
            }
            """,
            spec_report_pb2.SpecReport(),
        )
        variants = [sweep_pb2.VariantReport(name="a", schematic=chosen)]
        swept = sweep_pb2.SweepReport(
            variants=variants, declined_estimates=["estimated_resistor_mismatch"]
        )
        self.assertTrue(
            sweep.table(swept, (), {}).endswith(
                ": offset. The sweep's file declines it."
            )
        )
        self.assertTrue(
            sweep.table(sweep_pb2.SweepReport(variants=variants), (), {}).endswith(
                ": offset. Its exceptions file declines it."
            )
        )

    def test_symmetry_counts_rules_compared(self) -> None:
        """`sym` counts the rules that the groups fall short of, not their
        comparisons or the groups, and those left unchecked; it says `-`
        if nothing was compared, as for a group of capacitors."""

        def symmetry(
            groups: Sequence[Mapping[str, object]],
            symmetric: bool = False,
            mismatches: int = 0,
        ) -> str:
            report = reports_pb2.SymmetryReport(
                symmetric=symmetric,
                mismatches=[{"quantity": "q"}] * mismatches,
                groups=groups,
            )
            return sweep._symmetry(report)

        drops_short = {
            "rule": "same drops",
            "compared": 4,
            "shortfalls": [{"net": "vss"}, {"net": "ibias"}],
        }
        coupling_short = {
            "rule": "same coupling",
            "compared": 2,
            "shortfalls": [{"net": "ibias"}],
        }
        met = {"rule": "same drops", "compared": 2}
        unchecked = {"rule": "same drops", "not_checked": "no operating point"}
        nothing = {"rule": "same coupling", "compared": 0}
        capacitors = {"group": "C1/C2", "not_checked": "not compared yet"}
        self.assertEqual(symmetry([capacitors]), "-")
        self.assertEqual(symmetry([{"group": "M1/M2", "rules": [nothing]}]), "-")
        self.assertEqual(symmetry([capacitors], symmetric=True), "ok")
        self.assertEqual(symmetry([{"group": "M1/M2", "rules": [met]}]), "ok")
        self.assertEqual(
            symmetry(
                [
                    {"group": "M0/M1/M2", "rules": [drops_short, coupling_short]},
                    {"group": "M1/M2", "rules": [met, nothing]},
                ]
            ),
            "2 short",
        )
        self.assertEqual(
            symmetry([{"group": "M1/M2", "rules": [unchecked]}]), "1 unchecked"
        )
        self.assertEqual(
            symmetry(
                [{"group": "M1/M2", "rules": [unchecked, coupling_short]}],
                symmetric=True,
                mismatches=3,
            ),
            "3 off, 1 short, 1 unchecked",
        )


if __name__ == "__main__":
    unittest.main()
