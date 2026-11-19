"""Tests of a spec of data as a spec's class (data_spec.py), on the signoff
tests' loaded inverter (ledare/signoff/testing.py) and its bench and spec
as data (ledare/tests/data_spec_test): its hooks declared as a Python
spec's, typical and steered; each DC state's testbench the one that a
Python spec's method draws, around the instance's own block under test, of
the bench's and the spec's formulas at its condition;
an activity's period, its testbench and its times; and what it refuses."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.signoff import testing
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.sim.simulator import Tran
from ledare.spec import data_spec, preparation
from ledare.spec.conditions import Condition, nominal
from ledare.spec.data_spec import MODULE, Files, spec_class
from ledare.spec.measurements.protocol import fixture_proto
from ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
    parameters_type,
    requirements_type,
    typical_state,
)
from ledare.units_pb2 import Length


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(f"_main/{path}") if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _files(spec: Path | None = None, bench: Path | None = None) -> Files:
    fixture = "ledare/tests/data_spec_test"
    return Files(
        bench=bench or _runfile(f"{fixture}/loaded.bench"),
        spec=spec or _runfile(f"{fixture}/loaded.spec"),
        descriptors=_runfile(f"{fixture}/loaded_descriptors.binpb"),
        types={
            "operating_point": _runfile(
                "ledare/spec/measurements/operating_point_description.binpb"
            )
        },
        parameters_type="ledare.Length",
        requirements_type="ledare.electromigration.testing.Use",
    )


def _held(dut: Block, condition: Condition, level: float) -> Block:
    """The inverter held with its input at `level`, as `_midway` holds it at
    half the supply."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(level), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _spec(pdk: pdk_lib.Pdk, files: Files | None = None) -> Spec[Any, Any]:
    """The loaded inverter's spec of data, 2 um wide, at its use's
    lifetime, as `testing.loaded_spec`'s."""
    p = units.um(2)
    made = spec_class(files or _files())
    return made(
        testing.loaded(p, pdk), pdk, p, requirements=Use(lifetime=lifetime(90, (1.0,)))
    )


class DataSpecTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.condition = next(iter(nominal.resolve(self.pdk)))

    def test_its_class_declares_the_spec_s_hooks_and_messages(self) -> None:
        made = spec_class(_files())
        self.assertEqual((made.__module__, made.__qualname__), (MODULE, "loaded"))
        self.assertEqual(
            [(s.name, s.typical, s.steered) for s in dc_states(made)],
            [("high", False, "a"), ("midway", True, None)],
        )
        state = typical_state(made)
        self.assertIsNotNone(state)
        assert state is not None
        self.assertEqual(state.name, "midway")
        self.assertEqual(
            [(a.name, a.steered) for a in activities(made)], [("rising", ("a",))]
        )
        self.assertEqual(
            (
                no_operating_point_reason(made),
                no_activity_reason(made),
                no_steering_reason(made),
            ),
            (None, None, None),
        )
        self.assertIs(parameters_type(made), Length)
        self.assertIs(requirements_type(made), Use)

    def test_a_state_is_the_testbench_that_python_draws_around_its_own_block(
        self,
    ) -> None:
        spec = _spec(self.pdk)
        states = {state.name: state for state in dc_states(type(spec))}
        midway = states["midway"].testbench(spec, self.condition)
        python = testing._midway(spec.dut, self.condition)
        self.assertEqual(midway.package, python.package)
        self.assertEqual(fixture_proto(midway), fixture_proto(python))
        self.assertTrue(midway.blocks)
        for placed in midway.blocks.values():
            self.assertIs(placed, spec.dut)
        high = states["high"].testbench(spec, self.condition)
        level = self.condition.vdd * 0.75
        self.assertEqual(high.package, _held(spec.dut, self.condition, level).package)
        # At another condition, its supply's: each formula that a state's
        # testbench reads, the bench's half supply and the spec's steered
        # level, at the condition that the check asks for.
        hot = Condition(self.pdk, temperature_c=125.0, supply_scale=1.1)
        self.assertEqual(
            states["midway"].testbench(spec, hot).package,
            testing._midway(spec.dut, hot).package,
        )
        self.assertEqual(
            states["high"].testbench(spec, hot).package,
            _held(spec.dut, hot, hot.vdd * 0.75).package,
        )

    def test_an_activity_is_its_testbench_and_its_times(self) -> None:
        spec = _spec(self.pdk)
        (rising,) = activities(type(spec))
        period = rising.activity(spec, self.condition)
        self.assertEqual(
            period.testbench.package,
            _held(spec.dut, self.condition, self.condition.vdd).package,
        )

        def seconds(value: float, unit: str) -> float:
            return value_in(Quantity(value=value, unit=unit), "s")

        self.assertEqual(
            period.transient, Tran(step_s=seconds(10, "ps"), stop_s=seconds(20, "ns"))
        )
        self.assertEqual(period.period_s, seconds(10, "ns"))
        self.assertEqual(period.start_s, seconds(20, "ns") - seconds(10, "ns"))

    def test_a_plan_s_identity_names_its_class(self) -> None:
        # As a Python spec's names its class, so that a plan of the spec of
        # data's belongs to it.
        spec = _spec(self.pdk)
        found = preparation._configuration(spec)
        assert isinstance(found, tuple)
        self.assertEqual(found[:3], ("spec", MODULE, "loaded"))

    def test_a_reference_names_its_file_as_a_program_imports_a_class(self) -> None:
        files = _files()
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "loaded.binpb"
            self.assertEqual(
                data_spec.main(
                    [
                        f"--bench={files.bench}",
                        f"--spec={files.spec}",
                        f"--descriptors={files.descriptors}",
                        *(
                            f"--type={name}={path}"
                            for name, path in files.types.items()
                        ),
                        f"--parameters-type={files.parameters_type}",
                        f"--requirements-type={files.requirements_type}",
                        f"--out={out}",
                    ]
                ),
                0,
            )
            self.assertEqual(
                out.read_bytes(),
                data_spec.bundled(files).SerializeToString(deterministic=True),
            )
            # As `importlib` and `getattr` import a Python spec's class by
            # `module:Class`, once a process.
            referenced = getattr(data_spec, str(out))
            self.assertIs(getattr(data_spec, str(out)), referenced)
            self.assertEqual(
                [state.name for state in dc_states(referenced)], ["high", "midway"]
            )
        # A Python spec's class name, which names no file.
        with self.assertRaises(AttributeError):
            getattr(data_spec, "PowerSwitchSpec")

    def test_what_doesn_t_read_or_check_is_refused_with_its_place(self) -> None:
        bench = _runfile("ledare/tests/data_spec_test/loaded.bench").read_text()
        spec = _runfile("ledare/tests/data_spec_test/loaded.spec").read_text()
        with tempfile.TemporaryDirectory() as directory:
            unread = Path(directory) / "unread.spec"
            unread.write_text(spec.replace("dc_states = {", "dc_states = [", 1))
            with self.assertRaisesRegex(ValueError, r"unread\.spec:\d+:\d+: "):
                spec_class(_files(spec=unread))
            # A state and an activity of one name, which one class can't
            # declare apart, as the checker refuses them.
            shared = Path(directory) / "shared.spec"
            shared.write_text(
                spec.replace('"rising": activity(', '"high": activity(', 1)
            )
            with self.assertRaisesRegex(
                ValueError,
                r"^.*shared\.spec: high is a DC state and an activity: name them apart$",
            ):
                spec_class(_files(spec=shared))
            unchecked = Path(directory) / "unchecked.bench"
            unchecked.write_text(
                bench.replace('"VA": vsource(level)', '"VA": vsource(depth)', 1)
            )
            made = _spec(self.pdk, _files(bench=unchecked))
            states = {state.name: state for state in dc_states(type(made))}
            with self.assertRaisesRegex(
                ValueError, r"unchecked\.bench:\d+:\d+: .*depth"
            ):
                states["high"].testbench(made, self.condition)


if __name__ == "__main__":
    unittest.main()
