"""Tests for sweeps: variants, merging parameters, the cells that no
target declares, a variant's layout held to the electromigration limits,
and the table."""

from __future__ import annotations

import contextlib
import dataclasses
import fcntl
import importlib
import tempfile
import unittest
from collections.abc import Iterator, Mapping, Sequence
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from google.protobuf import text_format
from google.protobuf.message import Message

from ic.ledare import listing, parameters, parameters_pb2, units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.parameters_pb2 import MosfetSize, NoRequirements
from ic.ledare.parameters_test_pb2 import ExposedOneof
from ic.ledare.pdk import estimate_part_pb2, estimated_figure_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Generator,
    Netlist,
    ground,
    inout,
)
from ic.ledare.signoff import fixtures, report_pb2, verification_pb2
from ic.ledare.signoff.electromigration.simulation import limits_of
from ic.ledare.signoff.electromigration.testing import (
    BiasedSpec,
    IdleSpec,
    inverter_layout,
    lifetime,
    without_pins,
)
from ic.ledare.signoff.electromigration.testing_pb2 import Use
from ic.ledare.signoff.high_voltage_wells import (
    high_voltage_wells_main,
    high_voltage_wells_report_pb2,
)
from ic.ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ic.ledare.signoff.poly_currents import poly_currents_main
from ic.ledare.signoff.pool import Given
from ic.ledare.signoff.resistor_currents import (
    resistor_currents_main,
    resistor_currents_report_pb2,
)
from ic.ledare.signoff.voltages import voltages_main, voltages_report_pb2
from ic.ledare.signoff.well_bias import well_bias
from ic.ledare.sim import kernel, session_cache, session_pb2
from ic.ledare.sim.simulator import Op
from ic.ledare.spec import measurement_pb2, preparation, spec_report_pb2
from ic.ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
from ic.ledare.spec.conditions import Condition, nominal
from ic.ledare.spec.spec import Spec, expect, spec
from ic.ledare.sweep import sweep, sweep_pb2
from ic.ledare.units_pb2 import Length


def _sweep(text: str) -> sweep_pb2.Sweep:
    return text_format.Parse(text, sweep_pb2.Sweep())


class DefaultJobsTest(unittest.TestCase):
    def test_jobs_fit_variants_cpus_and_three_quarters_of_available_memory(
        self,
    ) -> None:
        # GiB: a variant needs 0.5 for itself plus 0.5 per simulation.
        # Total memory is deliberately ample even when available memory isn't.
        for cpus, variants, workers, available, expected in [
            (32, 20, 1, 4, 3),
            (32, 20, 3, 8, 3),
            (8, 20, 2, 64, 4),
            (32, 2, 1, 64, 2),
            (None, 20, 1, 64, 1),
            (2, 20, 4, 64, 1),
            (32, 20, 1, 0, 1),
            (32, 20, 1, 1, 1),
            (32, 0, 1, 64, 1),
        ]:
            with (
                self.subTest(
                    cpus=cpus, variants=variants, workers=workers, available=available
                ),
                patch.object(sweep.os, "cpu_count", return_value=cpus),
                patch.object(
                    sweep.psutil,
                    "virtual_memory",
                    return_value=SimpleNamespace(
                        total=128 * 2**30, available=available * 2**30
                    ),
                ),
            ):
                self.assertEqual(sweep.default_jobs(variants, workers), expected)

    def test_memory_can_have_either_platforms_fields(self) -> None:
        # psutil supplies available on both OSes. Neither Linux's cached nor
        # Darwin's wired is the portable budget, nor is free alone.
        for fields in ({"cached": 60 * 2**30}, {"wired": 60 * 2**30}):
            with (
                self.subTest(fields=fields),
                patch.object(sweep.os, "cpu_count", return_value=32),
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
                patch.object(sweep.os, "cpu_count", return_value=32),
                patch.object(sweep.psutil, "virtual_memory", side_effect=error),
            ):
                self.assertEqual(sweep.default_jobs(20, 1), 1)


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
            'condition { corner: "tt" supply: 1.8 values { name: "x" } }',
            measurement_pb2.Measurement(),
        )
        cases = (
            (["condition"], 'condition { corner: "ss" }', 'condition { corner: "ss" }'),
            (
                [],
                'condition { corner: "ss" }',
                'condition { corner: "ss" supply: 1.8 values { name: "x" } }',
            ),
            (
                ["condition.supply"],
                "",
                'condition { corner: "tt" values { name: "x" } }',
            ),
            (["condition.values"], "", 'condition { corner: "tt" supply: 1.8 }'),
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
_STAGES = "ic.blocks.stage.stage"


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


_PARENT = Generator("parent", MosfetSize, _placing, "ic.blocks.parent.parent")


class _ParentSpec(
    Spec[MosfetSize, NoRequirements],
    no_operating_point="a fixture of sweeps, which simulates nothing",
    no_activity="a fixture of sweeps, which simulates nothing",
):
    @spec()
    def test_width(self, condition: Condition) -> None:
        expect(units.length_m(self.parameters.w), "width", "m").at_most(1e-5)


class _LoadBench(Bench):
    """A bench of the parent that loads it with a stage as long as the
    parent's own width, as a bench places a block: so a field of the
    parent's own sizes another block's module. It has no load longer than
    3 um, and raises preparing one."""

    def __init__(
        self, dut: Block, pdk: Pdk, length: Length, condition: Condition
    ) -> None:
        self.dut = dut
        self.pdk = pdk
        self.length = length
        self.condition = condition

    def _prepare(self) -> Simulation:
        if units.length_m(self.length) > 3e-6:
            raise ValueError("no load that long")
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", b=GROUND)
        netlist.add("XL", _STAGE(self.length, self.pdk), a="a", b=GROUND)
        return Simulation(
            bench=netlist.build("testbench", [ground(GROUND)]),
            condition=self.condition,
            analyses=(),
        )

    @measurement(prepare=_prepare)
    def value(self, data: MeasurementData) -> float:
        raise AssertionError("the sweep doesn't run test_loaded")


class _LoadedSpec(
    Spec[MosfetSize, NoRequirements],
    no_operating_point="a fixture of sweeps, which simulates nothing",
    no_activity="a fixture of sweeps, which simulates nothing",
):
    """`_ParentSpec`'s test, and a test whose bench places a load as long as
    the parent's width, which the sweep doesn't run."""

    def _bench(self, condition: Condition) -> _LoadBench:
        return _LoadBench(self.dut, self.pdk, self.parameters.w, condition)

    @spec()
    def test_width(self, condition: Condition) -> None:
        expect(units.length_m(self.parameters.w), "width", "m").at_most(1e-5)

    @spec(value=(_bench, _LoadBench.value.call()))
    def test_loaded(self, condition: Condition, value: float) -> None:
        raise AssertionError("the sweep doesn't run test_loaded")


class _StageSpec(
    Spec[Length, NoRequirements],
    no_operating_point="a fixture of sweeps, which simulates nothing",
    no_activity="a fixture of sweeps, which simulates nothing",
):
    @spec()
    def test_length(self, condition: Condition) -> None:
        expect(units.length_m(self.parameters), "length", "m").at_most(1e-6)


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
        ) -> verification_pb2.ElectromigrationReport:
            instance = cls(drawn.schematic, pdk, p, requirements=requirements)
            return sweep.electromigration_report(
                without_pins(drawn.cell, without) if without else drawn.cell,
                drawn.schematic.package,
                limits_of(pdk, ()),
                instance,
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


class LimitsTest(unittest.TestCase):
    """sky130A's limits as a sweep takes them for a block's variants, as
    the block's pool's actions take them: Ledare's column at 125 °C, the
    block's own derating in its place, or none, where its BUILD.bazel
    declines it."""

    def block(
        self,
        declined: Sequence[str] = (),
        overrides: Mapping[str, float] | None = None,
    ) -> sweep.Block:
        return sweep.Block(
            label="//t:inverter",
            generator=f"{__name__}:_PARENT",
            spec=f"{__name__}:_ParentSpec",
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
                self.assertAlmostEqual(tech.current_limit("m1", 125), share * 2.8)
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

    def parent(self, spec: str = "_ParentSpec", width: str = "um: 2") -> sweep.Block:
        """The parent, with its child at 150 nm, as its sweep's arguments
        give it, the stage's file at an absolute path, and `spec` and
        `width` its own."""
        stage = self.file("stage.txtpb", "nm: 150")
        return sweep.Block(
            label="//ic/blocks/parent",
            generator=f"{__name__}:_PARENT",
            spec=f"{__name__}:{spec}",
            layout=None,
            parameters_files={
                "sky130A": self.file("parent.txtpb", f"w {{ {width} }} l {{ nm: 150 }}")
            },
            requirements_files={},
            magic=None,
            netgen=None,
            klayout=None,
            children={"sky130A": (f"l|//ic/blocks/stage|{__name__}:_STAGE|{stage}",)},
            others=(f"//ic/blocks/stage|{__name__}:_STAGE|{_STAGES}",),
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
                    target="//ic/blocks/stage",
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

    def test_a_module_that_a_bench_places_is_reported(self) -> None:
        # In the bench of a test that the sweep doesn't run: its load is as
        # long as the parent's own width, which the variant changes, as no
        # child's length is.
        report = self.check(self.parent("_LoadedSpec", "nm: 150"), "w { nm: 200 }")
        self.assertEqual(
            list(report.undeclared),
            [
                sweep_pb2.UndeclaredInstance(
                    instance="bench test_loaded/0/value/0/0: XL",
                    generator=f"{__name__}:_STAGE",
                    child="l",
                    target="//ic/blocks/stage",
                    differences=["nm: 200, not 150"],
                )
            ],
        )
        self.assertEqual(report.undeclared_error, "")
        # At the child's length, the load is the child's cell.
        report = self.check(self.parent("_LoadedSpec", "nm: 150"), "")
        self.assert_none(report)

    def test_a_bench_that_raises_is_no_error_of_the_variant(self) -> None:
        # The bench of a test that the sweep doesn't run raises at the
        # variant's parameters: the cells can't be found, which the report
        # says, but the variant's checks run.
        report = self.check(self.parent("_LoadedSpec"), "w { um: 4 }")
        self.assertEqual(list(report.undeclared), [])
        self.assertIn("ValueError: no load that long", report.undeclared_error)
        self.assertEqual(
            [e.label for e in report.schematic.expectations if e.passed], ["width"]
        )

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
            label="//ic/blocks/stage",
            generator=f"{__name__}:_STAGE",
            spec=f"{__name__}:_StageSpec",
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


class _BiasBench(Bench):
    """The stage biased by a current into its diode, at a condition."""

    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def _prepare(self) -> Simulation:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", b=GROUND)
        netlist.add("IBIAS", parts.isource(1e-6), p=GROUND, n="a")
        return Simulation(
            bench=netlist.build("testbench", [ground(GROUND)]),
            condition=self.condition,
            analyses=(Op(),),
        )

    @measurement(prepare=_prepare)
    def gate(self, data: MeasurementData) -> float:
        return data.sessions[0][0].scalar_v("a")


class _BiasedStageSpec(
    Spec[Length, NoRequirements],
    no_operating_point="a fixture of sweeps, which a test simulates",
    no_activity="a fixture of sweeps, which a test simulates",
):
    def _bench(self, condition: Condition) -> _BiasBench:
        return _BiasBench(self.dut, condition)

    @spec(gate=(_bench, _BiasBench.gate.call()))
    def test_gate(self, condition: Condition, gate: float) -> None:
        expect(gate, "gate", "V").within(0.1, 3.0)


# A forked worker's simulations, one line each, which the test reads. The
# test counts them by patching kernel.execute in its own process, which the
# sweep's workers inherit as they fork.
_SIMULATED = Path(tempfile.mkdtemp()) / "simulated.txt"
_EXECUTE = kernel.execute


def _counted(
    request: session_pb2.SessionRequest,
    model_root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    *,
    timeout: int | None,
) -> session_pb2.SessionResult:
    with _SIMULATED.open("a") as log:
        log.write(kernel.digest(request) + "\n")
    return _EXECUTE(request, model_root, ngspice, environment, timeout=timeout)


class SharedSessionsTest(unittest.TestCase):
    """A sweep's variants share their sessions' results through a directory
    of its output of the run's own, which no other run's are."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        stage = self.directory / "stage.txtpb"
        stage.write_text("nm: 500")
        self.block = sweep.Block(
            label="//ic/blocks/stage",
            generator=f"{__name__}:_STAGE",
            spec=f"{__name__}:_BiasedStageSpec",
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
        with patch.object(kernel, "execute", side_effect=_counted):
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
        # What a stopped run left, under the key of the variants' request,
        # which no other run reads.
        pdk = pdk_lib.load("gf180mcuD")
        condition = next(iter(nominal.resolve(pdk)))
        bench = _BiasBench(_STAGE(Length(nm=500), pdk), condition)
        request, _ = bench._prepare().shared_request()
        stale = self.output / ".ledare_sessions-stopped"
        stale.mkdir()
        name = session_cache.key(request, pdk_lib.models_root(pdk))
        (stale / f"{name}.binpb").write_bytes(b"from a stopped sweep")
        # One at a time, and two at once, each waiting for the other.
        for jobs in (1, 2):
            with self.subTest(jobs=jobs):
                _SIMULATED.unlink(missing_ok=True)
                first, second = self.run_alike(jobs).variants
                self.assertEqual((first.error, second.error), ("", ""))
                self.assertEqual(first.schematic, second.schematic)
                self.assertTrue(all(e.passed for e in first.schematic.expectations))
                # One session: the other variant read its result.
                self.assertEqual(
                    _SIMULATED.read_text().split(), [kernel.digest(request)]
                )
                self.assertEqual(list(self.output.glob(".ledare_sessions-*")), [])

    def test_a_second_run_into_an_output_is_refused(self) -> None:
        with (self.output / ".ledare_sweep.lock").open("w") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            with self.assertRaisesRegex(sweep.SweepError, "another sweep is running"):
                self.run_alike(1)


# The checks that read the electromigration check's pool beside it, as
# ledare.bzl gives them to a block's sweep (`--pool-check`).
_POOL_CHECKS = tuple(
    sweep.PoolCheck.parse(argument)
    for argument in (
        "high_voltage_wells|ic.ledare.signoff.high_voltage_wells.high_voltage_wells_main|"
        "ic.ledare.signoff.shortfalls:high_voltage_wells|cells",
        "narrow_poly|ic.ledare.signoff.narrow_poly_main|"
        "ic.ledare.signoff.shortfalls:poly_currents|cells",
        "poly_currents|ic.ledare.signoff.poly_currents.poly_currents_main|"
        "ic.ledare.signoff.shortfalls:poly_currents|cells",
        "preferred_resistor_currents|"
        "ic.ledare.signoff.resistor_currents.preferred_resistor_currents_main|"
        "ic.ledare.signoff.shortfalls:resistor_currents|",
        "resistor_currents|ic.ledare.signoff.resistor_currents.resistor_currents_main|"
        "ic.ledare.signoff.shortfalls:resistor_currents|",
        "voltages|ic.ledare.signoff.voltages.voltages_main|"
        "ic.ledare.signoff.shortfalls:voltages|",
    )
)


def measure(given: Given) -> Message:
    """A check's function that fails, for the sweep to report."""
    raise ValueError(f"a broken check, given {given.target}")


def _not_again(spec: object, conditions: object) -> object:
    raise AssertionError("a check simulated what the variant's pool holds")


class PoolChecksTest(unittest.TestCase):
    """The checks that read the electromigration check's pool beside it,
    each run as its action runs it, by the function that its program's
    command line calls, given the variant's pool, which the
    electromigration check simulated, or, in a schematic_only sweep, which
    runs none, the sweep simulated for them; those that read the cells
    only with a layout; their reports in the variant's record, by their
    keys, those that the command lines write of the same pool; and how many
    shortfalls they find, as the target's known_violations keys them."""

    def setUp(self) -> None:
        self.on("gf180mcuD", Use(lifetime=lifetime()))
        _SIMULATED.unlink(missing_ok=True)

    def on(self, pdk: str, use: Use) -> None:
        """The inverter, 2 um wide, on `pdk`, as a block whose use is `use`,
        and a variant's pool for it, not yet simulated."""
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
        testing = "ic.ledare.signoff.electromigration.testing"
        self.block = sweep.Block(
            label="//t:inverter",
            generator=f"{testing}:inverter",
            spec=f"{testing}:BiasedSpec",
            layout=f"{testing}:inverter_layout",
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
        self.pool = sweep.Pool(Path(tempfile.mkdtemp()))

    @contextlib.contextmanager
    def not_simulating(self) -> Iterator[None]:
        """Where a check that simulates what the variant's pool holds fails,
        and the kernel counts what anything else simulates."""
        with (
            patch.object(kernel, "execute", side_effect=_counted),
            patch.object(voltages_main, "simulated_voltages", side_effect=_not_again),
            patch.object(resistor_currents_main, "simulated", side_effect=_not_again),
            patch.object(poly_currents_main, "simulated", side_effect=_not_again),
            patch.object(
                high_voltage_wells_main, "simulated_voltages", side_effect=_not_again
            ),
        ):
            yield

    def checked(self, cell: bool) -> sweep_pb2.VariantReport:
        """The variant's report of the checks, given its pool, which none of
        them may simulate again, with its cell or, as a schematic_only
        sweep, without."""
        report = sweep_pb2.VariantReport(name="v")
        with self.not_simulating():
            sweep.pool_reports(
                self.block,
                self.pdk,
                self.drawn.schematic.package,
                self.drawn.cell if cell else None,
                self.instance,
                self.pool,
                report,
            )
        return report

    def written(self) -> sweep_pb2.VariantReport:
        """The reports that the checks' programs write, each given on its
        command line the variant's cells, circuit, parameters, requirements
        and pool, in files, as its action is, simulating nothing."""
        assert self.pool.simulations is not None
        pdk = self.pdk.name
        files = Path(tempfile.mkdtemp())
        cells = files / "cells.binpb"
        cells.write_bytes(self.drawn.cell.library(pdk).SerializeToString())
        circuit = files / "circuit.binpb"
        circuit.write_bytes(self.drawn.schematic.package.SerializeToString())
        manifest = files / "manifest.binpb"
        manifest.write_bytes(self.pool.simulations.planned.SerializeToString())
        results = self.pool.simulations.results
        report = sweep_pb2.VariantReport(name="v")
        with self.not_simulating():
            for pooled in _POOL_CHECKS:
                out = files / f"{pooled.check}.binpb"
                code = importlib.import_module(pooled.program).main(
                    [
                        "report",
                        *([f"--cells={cells}"] if pooled.cells else []),
                        f"--circuit={circuit}",
                        f"--pdk={pdk}",
                        f"--block={self.block.label}",
                        f"--generator={self.block.generator}",
                        f"--spec={self.block.spec}",
                        f"--parameters-file={self.block.parameters_files[pdk]}",
                        f"--requirements-file={self.block.requirements_files[pdk]}",
                        f"--simulation-manifest={manifest}",
                        *(
                            f"--simulation-results={found}"
                            for found in results.directories
                        ),
                        *(
                            f"--simulation-mismatch-results={found}"
                            for found in results.mismatch_directories
                        ),
                        f"--report={out}",
                    ]
                )
                self.assertEqual(code, 0)
                found = getattr(report, pooled.check)
                found.ParseFromString(out.read_bytes())
        return report

    def test_they_read_what_the_electromigration_check_simulated(self) -> None:
        with patch.object(kernel, "execute", side_effect=_counted):
            electromigration = sweep.electromigration_report(
                self.drawn.cell,
                self.drawn.schematic.package,
                limits_of(self.pdk, ()),
                self.instance,
                self.block.label,
                self.pool.simulate,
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
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "ok")

    def test_the_cells_reach_a_check_as_its_action_reads_them(self) -> None:
        """On sky130A, which marks its high-voltage wells, the drawn cell
        that the sweep gives the high-voltage wells' check measures as the
        cells in its action's file do: vdd's well at 1.8 V, at the use's
        nominal supply alone, as high_voltage_wells_test's MainTest."""
        self.on("sky130A", Use(lifetime=lifetime(celsius=90, scales=(1.0,))))
        with patch.object(kernel, "execute", side_effect=_counted):
            self.pool.plan(self.instance, Tech(self.pdk), self.block.label)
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
        the pool that the sweep simulates for them."""
        with patch.object(kernel, "execute", side_effect=_counted):
            self.pool.plan(self.instance, Tech(self.pdk), self.block.label)
        self.assertTrue(_SIMULATED.read_text().split())
        _SIMULATED.unlink()
        report = self.checked(cell=False)
        self.assertFalse(_SIMULATED.exists())
        self.assertEqual(report.voltages.error, "")
        self.assertEqual(list(report.voltages.states), ["midway"])
        self.assertTrue(report.HasField("resistor_currents"))
        self.assertTrue(report.HasField("preferred_resistor_currents"))
        self.assertFalse(report.HasField("high_voltage_wells"))
        self.assertFalse(report.HasField("poly_currents"))
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "ok")

    def test_what_keeps_the_pool_from_simulating_is_each_checks_error(self) -> None:
        """A use that states no lifetime: the pool simulates nothing, and
        each check, given none, says why it can't measure."""
        instance = BiasedSpec(
            self.drawn.schematic, self.pdk, self.p, requirements=Use()
        )
        self.pool.plan(instance, Tech(self.pdk), self.block.label)
        self.assertIsNone(self.pool.simulations)
        report = sweep_pb2.VariantReport(name="v")
        sweep.pool_reports(
            self.block,
            self.pdk,
            self.drawn.schematic.package,
            None,
            instance,
            self.pool,
            report,
        )
        self.assertIn("its requirements don't", report.voltages.error)
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "error")

    def test_a_pool_that_fails_is_each_checks_error(self) -> None:
        """A simulation of the pool that fails, kept, which each check
        reports as its error rather than simulate it again: whether the
        electromigration check simulated it, whose own error it is too, or a
        schematic_only sweep did, for them."""
        tried: list[object] = []

        def failing(*args: object, **kwargs: object) -> object:
            tried.append(args)
            raise kernel.SimulationError("ngspice gave up")

        with patch.object(preparation, "local", side_effect=failing):
            electromigration = sweep.electromigration_report(
                self.drawn.cell,
                self.drawn.schematic.package,
                limits_of(self.pdk, ()),
                self.instance,
                self.block.label,
                self.pool.simulate,
            )
            report = sweep_pb2.VariantReport(name="v")
            sweep.pool_reports(
                self.block,
                self.pdk,
                self.drawn.schematic.package,
                self.drawn.cell,
                self.instance,
                self.pool,
                report,
            )
            planned = sweep.Pool(Path(tempfile.mkdtemp()))
            planned.plan(self.instance, Tech(self.pdk), self.block.label)
        self.assertIn("ngspice gave up", electromigration.error)
        self.assertIn("ngspice gave up", planned.failure)
        # Once each, by the electromigration check and by the plan: no check
        # simulated it again.
        self.assertEqual(len(tried), 2)
        for check in _POOL_CHECKS:
            found = getattr(report, check.check)
            self.assertIn("couldn't be simulated", found.error)
            self.assertIn("ngspice gave up", found.error)
            self.assertEqual(found.pdk, "gf180mcuD")
        self.assertEqual(sweep._volts(report, _POOL_CHECKS, {}), "error")

    def test_what_else_keeps_the_pool_from_simulating_is_the_variants(self) -> None:
        """Not a failure of the simulation, which the plan keeps, but of
        the sweep's own code, the variant's error."""
        with (
            patch.object(sweep, "catalog", side_effect=ValueError("a slip")),
            self.assertRaisesRegex(ValueError, "a slip"),
        ):
            self.pool.plan(self.instance, Tech(self.pdk), self.block.label)
        self.assertEqual(self.pool.failure, "")

    def test_a_check_that_fails_is_its_reports_error(self) -> None:
        broken = sweep.PoolCheck.parse(
            f"voltages|{__name__}|ic.ledare.signoff.shortfalls:voltages|"
        )
        block = dataclasses.replace(self.block, pool_checks=(broken,))
        report = sweep_pb2.VariantReport(name="v")
        sweep.pool_reports(
            block,
            self.pdk,
            self.drawn.schematic.package,
            None,
            self.instance,
            self.pool,
            report,
        )
        self.assertIn("ValueError: a broken check", report.voltages.error)
        self.assertEqual(
            (report.voltages.cell, report.voltages.pdk),
            (self.drawn.schematic.package.top, "gf180mcuD"),
        )
        self.assertEqual(sweep._volts(report, (broken,), {}), "error")

    def test_a_check_needs_a_function_of_its_program(self) -> None:
        """A check whose program has no `measure`, the function of what it
        measures from that the sweep calls, is refused before any variant
        runs."""
        without = sweep.PoolCheck.parse(
            "voltages|ic.ledare.signoff.shortfalls|"
            "ic.ledare.signoff.shortfalls:voltages|"
        )
        with self.assertRaisesRegex(sweep.SweepError, "has no function `measure`"):
            sweep.run(
                dataclasses.replace(self.block, pool_checks=(without,)),
                _sweep('pdk: "gf180mcuD" variants { name: "v" }'),
                Path(tempfile.mkdtemp()),
                jobs=1,
            )

    def test_a_check_needs_a_field_of_the_record(self) -> None:
        """A check that ledare.bzl gives the sweep, whose report its record
        has no field for, is refused before any variant runs."""
        missing = sweep.PoolCheck.parse(
            "preferred|ic.ledare.signoff.voltages.voltages_main|"
            "ic.ledare.signoff.shortfalls:voltages|"
        )
        block = dataclasses.replace(self.block, pool_checks=(missing,))
        with self.assertRaisesRegex(sweep.SweepError, "no field of that name"):
            sweep.run(
                block,
                _sweep('pdk: "gf180mcuD" variants { name: "v" }'),
                Path(tempfile.mkdtemp()),
                jobs=1,
            )
        with self.assertRaisesRegex(sweep.SweepError, "<module>:<function>"):
            sweep.PoolCheck.parse("voltages|ic.ledare.signoff.voltages.voltages_main||")
        # A field of a report that lacks what the sweep reads of every
        # check's: LVS's has no `error` and no `unchecked`.
        lvs = sweep.PoolCheck.parse(
            "lvs|ic.ledare.signoff.voltages.voltages_main|"
            "ic.ledare.signoff.shortfalls:voltages|"
        )
        with self.assertRaisesRegex(
            sweep.SweepError, "ledare.LvsReport, which has no error, unchecked"
        ):
            sweep.run(
                dataclasses.replace(self.block, pool_checks=(lvs,)),
                _sweep('pdk: "gf180mcuD" variants { name: "v" }'),
                Path(tempfile.mkdtemp()),
                jobs=1,
            )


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
                fixture = fixtures.matched_cuts(pdk)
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
        # The well bias's alone, as a schematic_only sweep runs it.
        with patch.object(well_bias, "findings", side_effect=KeyError("no such port")):
            alone = sweep.circuit_signoff(drawn.schematic.package, pdk)
        self.assertIn("no such port", alone.errors[0].reason)
        self.assertEqual(sweep._signoff(alone), "error")


class TableTest(unittest.TestCase):
    def test_quantity(self) -> None:
        for value, unit, text in (
            (1.34e-9, "s", "1.34ns"),
            (0.0236, "V", "23.6mV"),
            (3.3, "V", "3.3V"),
            (0.0, "V", "0V"),
            (1.0, "", "1"),
            (float("inf"), "s", "inf"),
            # A prefix of a unit with a power is raised to it.
            (4.3015e-10, "m^2", "430µm^2"),
            (3.5362e-9, "m^2", "3536µm^2"),
            (1.2e-6, "m^2", "1.2mm^2"),
            # The power is the first symbol's, which the prefix belongs to.
            (1e-4, "A/V^2", "100µA/V^2"),
            (1e-16, "V^2/Hz", "100nV^2/Hz"),
            # A unit that takes no prefix as recorded, a legacy "0.3 LSB" too.
            (40.0, "dB", "40dB"),
            (0.3, "LSB", "0.3LSB"),
            (0.025, "1", "0.025"),
            (0.5, "1/K", "0.5 1/K"),
        ):
            self.assertEqual(sweep.quantity(value, unit), text)
        # A quantity's figure takes the library's prefix, or none.
        for value, unit, text in (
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
                test="test_speed", label="delay", value=value, unit="s"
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
            verification_pb2.ElectromigrationReport(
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
            verification_pb2.ElectromigrationReport(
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
                            "generator": "ic.blocks.inverter.inverter:inverter",
                            "child": "second",
                            "target": "//ic/blocks/buffer:inverter_x3",
                            "differences": [
                                "wn.um: 3.0, not 2.52",
                                "l.um: 0.3, not 0.15",
                            ],
                        },
                        {
                            "instance": "bench test_delay/0/delays/0/0: XL",
                            "generator": "ic.blocks.load.load:load",
                            "target": "//ic/blocks/load",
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
                "  wide: X2: made by ic.blocks.inverter.inverter:inverter at "
                "parameters that are no child's: they differ from second "
                "(//ic/blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; "
                "l.um: 0.3, not 0.15 (and 1 more instance)",
                "  wide: bench test_delay/0/delays/0/0: XL: made by "
                "ic.blocks.load.load:load, the code of //ic/blocks/load, which is "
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

        def column(matching: verification_pb2.MatchingReport) -> str:
            variant = sweep_pb2.VariantReport(name="v", matching=matching)
            variant.drc.violations = 0
            report = sweep_pb2.SweepReport(variants=[variant])
            return sweep.table(report, (), {}).splitlines()[1].split()[5]

        ok = {"name": "M1/M2", "rules": [{"rule": "distance", "passed": True}]}
        unchecked = {"name": "C1/C2", "unchecked": "capacitors"}
        self.assertEqual(column(verification_pb2.MatchingReport(groups=[ok])), "ok")
        self.assertEqual(
            column(verification_pb2.MatchingReport(groups=[unchecked])), "-"
        )
        self.assertEqual(column(verification_pb2.MatchingReport()), "-")
        self.assertEqual(
            column(verification_pb2.MatchingReport(error="fingers")), "error"
        )

    def test_electromigration_column(self) -> None:
        """`em` counts the nets' layers with a wire or a cut over its limit,
        as known_violations would list them, not the wires; `ok` if none;
        `-` if nothing was measured; `error` if the check couldn't
        measure."""

        def column(report: verification_pb2.ElectromigrationReport) -> str:
            variant = sweep_pb2.VariantReport(name="v", electromigration=report)
            variant.drc.violations = 0
            return (
                sweep.table(sweep_pb2.SweepReport(variants=[variant]), (), {})
                .splitlines()[1]
                .split()[6]
            )

        over = {"ratio": 1.5}
        short = verification_pb2.ElectromigrationReport(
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
            column(verification_pb2.ElectromigrationReport(nets=[{"net": "vdd"}])),
            "ok",
        )
        self.assertEqual(
            column(verification_pb2.ElectromigrationReport(unchecked="no DC state")),
            "-",
        )
        self.assertEqual(
            column(verification_pb2.ElectromigrationReport(error="no lifetime")),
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
                matching=verification_pb2.MatchingReport(estimated=[idle]),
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
        holds within it needing no entry (decided by the user on !380), as
        ledare.bzl gives the block's figures to its sweep
        (`--transient-figure`), by process: one past it still counts."""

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
        (figures,) = listing.transient_figures(
            ["sky130A|core|1.1|0.05|a test's"]
        ).values()
        self.assertEqual(column(variant, figures), "1")
        self.assertEqual(
            column(variant, {"core": listing.TransientFigure(1.1, 0.3, "a test's")}),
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
        BUILD.bazel's declines and its own figures on the sweep's PDK, but
        where the sweep's file declines or overrides the same estimate, the
        sweep's, without a reason; an estimate that the run doesn't deal,
        one both declined and overridden, and a figure that is the
        estimate's own, or not above 0, are the sweep's errors. The legend
        says whose each is."""
        estimate = text_format.Parse(
            """
            name: "estimated_resistor_mismatch"
            mismatch { cell: "ppolyf_u_1k" coefficient_percent_um: 3.47 }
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
                ": offset. Its BUILD.bazel declines it."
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
            report = verification_pb2.SymmetryReport(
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
