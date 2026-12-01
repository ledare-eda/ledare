# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of a spec of data as a spec's class (data_spec.py), on the signoff
tests' loaded inverter (ledare/signoff/testing.py) and its bench and spec
as data (ledare/tests/data_spec_test): its hooks declared as a Python
spec's, typical and steered; each DC state's testbench the one that a
Python spec's method draws, around the instance's own block under test, of
the bench's and the spec's formulas at its condition; an activity's
period, its testbench and its times, its most step too, and of a pulse the
testbench that parts.py's `pulse` draws; of a driver of copies of the
inverter, and of a pair of them whose driver chains its first stage, the
testbench that `Netlist.build` draws; that the file of its hooks alone
makes the same class; and what it refuses."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from typing import Any, cast

from python.runfiles import runfiles

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import testing
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.spec import data_spec, data_spec_pb2, preparation
from ledare.spec.conditions import Condition, nominal
from ledare.spec.data_spec import MODULE, Files, spec_class
from ledare.spec.measurements.framework.protocol import fixture_proto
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
    found = files.Rlocation(own_path(f"{path}")) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _tool(variable: str) -> Path:
    """The program whose path in the runfiles the environment's `variable`
    gives."""
    files = runfiles.Create()
    found = files.Rlocation(os.environ[variable]) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{variable} names no program in the runfiles")
    return Path(found)


def _hooks_of(whole: data_spec_pb2.DataSpec, directory: Path, out: Path) -> str:
    """Runs `hooks_spec` on `whole`, writing `out`; returns what it says on
    stderr, empty where it writes the hooks."""
    data = directory / "data_spec.binpb"
    data.write_bytes(whole.SerializeToString(deterministic=True))
    done = subprocess.run(
        [str(_tool("HOOKS_SPEC")), f"--data={data}", f"--out={out}"],
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode not in (0, 1):
        raise RuntimeError(f"hooks_spec exited {done.returncode}: {done.stderr}")
    return done.stderr


def _files(
    spec: Path | None = None, bench: Path | None = None, *, name: str = "loaded"
) -> Files:
    """The files of the loaded inverter's spec of data, or of `name`'s."""
    fixture = "ledare/tests/data_spec_test"
    return Files(
        bench=bench or _runfile(f"{fixture}/{name}.bench"),
        spec=spec or _runfile(f"{fixture}/{name}.spec"),
        descriptors=_runfile(f"{fixture}/loaded_descriptors.binpb"),
        types={
            "operating_point": _runfile(
                "ledare/spec/measurements/library/operating_point_description.binpb"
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


def _pulsed(dut: Block, condition: Condition) -> Block:
    """The inverter, its input a pulse from ground to the supply every 10
    ns, rising at 2.5 ns, each edge 20 ps, as `pulsed` draws it."""
    edge = 20e-12
    pulse = parts.pulse(
        0,
        condition.vdd,
        delay_s=2.5e-9,
        rise_s=edge,
        fall_s=edge,
        width_s=5e-9 - edge,
        period_s=10e-9,
    )
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(0, transient=pulse), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _stepped(dut: Block, condition: Condition) -> Block:
    """The inverter, its input stepped from ground to the supply at 2.5 ns
    over 20 ps, as `stepped` draws it, parts.py's (time, value) points."""
    edge = 20e-12
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add(
        "VA",
        parts.vsource(
            0,
            transient=[(0.0, 0.0), (2.5e-9, 0.0), (2.5e-9 + edge, condition.vdd)],
        ),
        p="a",
        n=GROUND,
    )
    return netlist.build("testbench", [ground(GROUND)])


def _chain(gate: Block) -> Block:
    """Four copies of `gate`, each one's output the next one's input, a
    module of its own, as `Netlist.build` builds one."""
    chain = Netlist()
    nets = ["a", "n1", "n2", "n3", "y"]
    for k in range(4):
        chain.add(f"X{k + 1}", gate, a=nets[k], y=nets[k + 1], vdd="vdd", vss="vss")
    return chain.build(
        "logic_driver", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )


def _pair(first: Block, second: Block) -> Block:
    """Two gates in a chain, `first` driving `second`, as a buffer is."""
    netlist = Netlist()
    netlist.add("X1", first, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", second, a="mid", y="y", vdd="vdd", vss="vss")
    return netlist.build("pair", [inp("a"), out("y"), supply("vdd"), ground("vss")])


def _driving(dut: Block, gate: Block) -> Block:
    """`dut`, its input driven by `gate`'s chain, without a source: what a
    hook's testbench places."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("XDRIVER", _chain(gate), a="asource", y="a", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(1.8), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(0), p="asource", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _driven(dut: Block, condition: Condition, gate: Block | None = None) -> Block:
    """The inverter, its input driven by four copies of itself in a chain,
    or of `gate`, a child of it, a module of its own, which `_pulsed`'s
    pulse drives, as `driven` draws it, each module as `Netlist.build`
    builds it."""
    driver = _chain(gate or dut)
    edge = 20e-12
    pulse = parts.pulse(
        0,
        condition.vdd,
        delay_s=2.5e-9,
        rise_s=edge,
        fall_s=edge,
        width_s=5e-9 - edge,
        period_s=10e-9,
    )
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("XDRIVER", driver, a="asource", y="a", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(0, transient=pulse), p="asource", n=GROUND)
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
            [(a.name, a.steered) for a in activities(made)],
            [("cycling", ()), ("driven", ()), ("rising", ("a",)), ("stepping", ())],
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

    def test_its_class_gives_the_spec_that_it_is_of(self) -> None:
        """The spec of data that a class was made of, each class its own, as
        given it; none of a class that `made` didn't make."""
        whole = data_spec.bundled(_files())
        other = data_spec.bundled(_files())
        made, again = data_spec.made(whole), data_spec.made(other)
        self.assertIs(data_spec.data_of(made), whole)
        self.assertIs(data_spec.data_of(again), other)

        class Python(Spec[Length, Use], no_operating_point="a", no_activity="b"):
            pass

        self.assertIsNone(data_spec.data_of(Spec))
        self.assertIsNone(data_spec.data_of(Python))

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

    def test_a_state_reads_the_block_s_source_schematic(self) -> None:
        # A hook reads `schematic()` as any expression does: the steered
        # state's level times the inverter's MN's multiplier, 1, of its
        # source schematic, which the hooks are given.
        spec_text = _runfile("ledare/tests/data_spec_test/loaded.spec").read_text()
        level = "steered_level = condition().vdd * 0.75"
        self.assertIn(level, spec_text)
        with tempfile.TemporaryDirectory() as directory:
            read = Path(directory) / "read.spec"
            read.write_text(
                spec_text.replace(
                    level, level + ' * schematic().mosfets["MN"].multiplier', 1
                )
            )
            spec = _spec(self.pdk, _files(spec=read))
            states = {state.name: state for state in dc_states(type(spec))}
            high = states["high"].testbench(spec, self.condition)
            self.assertEqual(
                high.package,
                _held(spec.dut, self.condition, self.condition.vdd * 0.75).package,
            )
            # One that it lacks, refused as the checker refuses it.
            lacking = Path(directory) / "lacking.spec"
            lacking.write_text(
                spec_text.replace(
                    level, level + ' * schematic().mosfets["MX"].multiplier', 1
                )
            )
            with self.assertRaisesRegex(
                ValueError,
                r"the block's schematic has no MOSFET MX: its MOSFETs are MN",
            ):
                made = _spec(self.pdk, _files(spec=lacking))
                lacked = {state.name: state for state in dc_states(type(made))}
                lacked["high"].testbench(made, self.condition)

    def test_an_activity_is_its_testbench_and_its_times(self) -> None:
        spec = _spec(self.pdk)
        cycling, driven, rising, stepping = activities(type(spec))
        period = rising.activity(spec, self.condition)
        self.assertEqual(
            period.testbench.package,
            _held(spec.dut, self.condition, self.condition.vdd).package,
        )

        def seconds(value: float, unit: str) -> float:
            return value_in(Quantity(value=value, unit=unit), "s")

        self.assertEqual(
            (period.step_s, period.stop_s, period.max_step_s),
            (seconds(10, "ps"), seconds(20, "ns"), None),
        )
        self.assertEqual(period.period_s, seconds(10, "ns"))
        self.assertEqual(period.start_s, seconds(20, "ns") - seconds(10, "ns"))
        # Its transient's most step, where it states one.
        cycled = cycling.activity(spec, self.condition)
        self.assertEqual(
            (cycled.step_s, cycled.stop_s, cycled.max_step_s),
            (seconds(10, "ps"), seconds(20, "ns"), seconds(10, "ps")),
        )
        # A source's pulse, its times in s, the testbench to the byte that
        # parts.py's `pulse` makes, at the condition that the check asks for.
        hot = Condition(self.pdk, temperature_c=125.0, supply_scale=1.1)
        for condition in (self.condition, hot):
            cycled = cycling.activity(spec, condition).testbench
            python = _pulsed(spec.dut, condition)
            self.assertEqual(cycled.package, python.package)
            self.assertEqual(fixture_proto(cycled), fixture_proto(python))
        # A source's piecewise linear waveform, its points' times in s, the
        # testbench to the byte that parts.py makes of (time, value) points,
        # at the condition that the check asks for.
        for condition in (self.condition, hot):
            stepped = stepping.activity(spec, condition).testbench
            python = _stepped(spec.dut, condition)
            self.assertEqual(stepped.package, python.package)
            self.assertEqual(fixture_proto(stepped), fixture_proto(python))
        # A driver, its chain of copies of the block the module that
        # `Netlist.build` makes of them, to the byte, each copy the
        # instance's own block, as the block under test is.
        chained = driven.activity(spec, self.condition).testbench
        python = _driven(spec.dut, self.condition)
        self.assertEqual(chained.package, python.package)
        self.assertEqual(fixture_proto(chained), fixture_proto(python))
        self.assertIs(chained.instance("DUT"), spec.dut)
        copies = chained.instance("XDRIVER")
        self.assertEqual(copies.package, python.instance("XDRIVER").package)
        self.assertEqual(sorted(copies.blocks), ["X1", "X2", "X3", "X4"])
        for copy in copies.blocks.values():
            self.assertIs(copy, spec.dut)

    def test_a_child_s_driver_is_the_testbench_that_python_draws(self) -> None:
        # The runner's chain of a child, `driver(dut("X1"))`, of a block of
        # two stages, the testbench that `Netlist.build` draws of the
        # child's chain to the byte, at the condition that the check asks
        # for, each copy the child's own block.
        pair = _pair(
            testing.loaded(units.um(2), self.pdk), testing.loaded(units.um(4), self.pdk)
        )
        made = spec_class(_files(name="pair"))
        spec = made(
            pair, self.pdk, units.um(2), requirements=Use(lifetime=lifetime(90, (1.0,)))
        )
        (driven,) = activities(type(spec))
        hot = Condition(self.pdk, temperature_c=125.0, supply_scale=1.1)
        for condition in (self.condition, hot):
            built = driven.activity(spec, condition).testbench
            python = _driven(pair, condition, pair.instance("X1"))
            self.assertEqual(built.package, python.package)
            self.assertEqual(fixture_proto(built), fixture_proto(python))
            self.assertIs(built.instance("DUT"), pair)
            copies = built.instance("XDRIVER")
            self.assertEqual(copies.package, python.instance("XDRIVER").package)
            for copy in copies.blocks.values():
                self.assertIs(copy, pair.instance("X1"))

    def test_a_driver_s_chain_of_a_child_places_the_child(self) -> None:
        # Of a block of two stages of other modules, the chain of its first,
        # `driver(dut("X1"))`, each copy that stage's own block.
        first = testing.loaded(units.um(2), self.pdk)
        second = testing.loaded(units.um(4), self.pdk)
        pair = _pair(first, second)
        made = cast(Any, SimpleNamespace(dut=pair))
        testbench = _driving(pair, pair.instance("X1"))
        placed = data_spec._placed(
            made, fixture_proto(testbench).SerializeToString(deterministic=True)
        )
        self.assertEqual(placed.package, testbench.package)
        self.assertIs(placed.instance("DUT"), pair)
        copies = placed.instance("XDRIVER")
        self.assertEqual(copies.package, testbench.instance("XDRIVER").package)
        self.assertEqual(sorted(copies.blocks), ["X1", "X2", "X3", "X4"])
        for copy in copies.blocks.values():
            self.assertIs(copy, pair.instance("X1"))
        # Of two stages of one module, one circuit, the first by its name.
        twins = _pair(first, first)
        chain = data_spec._placed(
            cast(Any, SimpleNamespace(dut=twins)),
            fixture_proto(_driving(twins, first)).SerializeToString(),
        ).instance("XDRIVER")
        for copy in chain.blocks.values():
            self.assertIs(copy, twins.instance("X1"))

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
            getattr(data_spec, "InverterSpec")

    def test_its_hooks_file_makes_the_same_class(self) -> None:
        # The file that `hooks_spec` writes of the spec's, which every
        # program that imports the class but the sweep reads: the same
        # class, by the same name, its hooks the same testbenches, of no
        # test, measurement, doc or type.
        whole = data_spec.bundled(_files())
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "loaded_hooks_spec.binpb"
            self.assertEqual(_hooks_of(whole, Path(directory), out), "")
            # By its path in the working directory, as an action has it.
            previous = os.getcwd()
            os.chdir(directory)
            try:
                hooks = data_spec.found_of(out.name)
            finally:
                os.chdir(previous)
        self.assertEqual(
            (hooks.bench_path, hooks.spec_path), (whole.bench_path, whole.spec_path)
        )
        self.assertEqual(hooks.descriptors, whole.descriptors)
        self.assertEqual(list(hooks.types), [])
        self.assertTrue(hooks.hooks)
        self.assertFalse(whole.hooks)
        self.assertNotIn("tests", hooks.spec.replace("tests = {}", ""))
        self.assertNotIn("operating_point", hooks.bench)
        self.assertNotIn("doc =", hooks.bench + hooks.spec)
        made, hooked = data_spec.made(whole), data_spec.made(hooks)
        self.assertEqual(
            (hooked.__module__, hooked.__qualname__),
            (made.__module__, made.__qualname__),
        )
        self.assertEqual(
            [(s.name, s.typical, s.steered) for s in dc_states(hooked)],
            [(s.name, s.typical, s.steered) for s in dc_states(made)],
        )
        self.assertEqual(
            [(a.name, a.steered) for a in activities(hooked)],
            [(a.name, a.steered) for a in activities(made)],
        )
        for reason in (
            no_operating_point_reason,
            no_activity_reason,
            no_steering_reason,
        ):
            self.assertEqual(reason(hooked), reason(made))
        self.assertIs(parameters_type(hooked), parameters_type(made))
        self.assertIs(requirements_type(hooked), requirements_type(made))
        p = units.um(2)
        use = Use(lifetime=lifetime(90, (1.0,)))
        dut = testing.loaded(p, self.pdk)
        spec = made(dut, self.pdk, p, requirements=use)
        other = hooked(dut, self.pdk, p, requirements=use)
        hot = Condition(self.pdk, temperature_c=125.0, supply_scale=1.1)
        for condition in (self.condition, hot):
            for state, same in zip(dc_states(made), dc_states(hooked), strict=True):
                self.assertEqual(
                    fixture_proto(same.testbench(other, condition)),
                    fixture_proto(state.testbench(spec, condition)),
                )
            for done, same in zip(activities(made), activities(hooked), strict=True):
                period = done.activity(spec, condition)
                found = same.activity(other, condition)
                self.assertEqual(
                    fixture_proto(found.testbench), fixture_proto(period.testbench)
                )
                self.assertEqual(
                    (found.step_s, found.stop_s, found.max_step_s, found.period_s),
                    (period.step_s, period.stop_s, period.max_step_s, period.period_s),
                )

    def test_its_hooks_are_written_of_a_spec_that_checks_at_its_places(
        self,
    ) -> None:
        # A DC state's misspelled fixture is refused at its place in the
        # source file, before any hook is written, never in the derived
        # text, whose lines are fewer.
        spec = _runfile("ledare/tests/data_spec_test/loaded.spec").read_text()
        misspelled = spec.replace("bench().midway,", "bench().midwya,", 1)
        line = misspelled.splitlines().index("            bench().midwya,") + 1
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "loaded.spec"
            source.write_text(misspelled)
            out = Path(directory) / "loaded_hooks_spec.binpb"
            error = _hooks_of(
                data_spec.bundled(_files(spec=source)), Path(directory), out
            )
            self.assertFalse(out.exists())
        self.assertIn(f"loaded.spec:{line}:", error)
        self.assertIn("midwya", error)
        self.assertNotIn("derived", error)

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
                bench.replace('"VA": vsource(level', '"VA": vsource(depth', 1)
            )
            made = _spec(self.pdk, _files(bench=unchecked))
            states = {state.name: state for state in dc_states(type(made))}
            with self.assertRaisesRegex(
                ValueError, r"unchecked\.bench:\d+:\d+: .*depth"
            ):
                states["high"].testbench(made, self.condition)
            # Of a spec's hooks, whose places are the derived text's, an
            # error names the derived text and the source file.
            hooked = data_spec.bundled(_files(bench=unchecked))
            hooked.hooks = True
            p = units.um(2)
            labelled = data_spec.made(hooked)(
                testing.loaded(p, self.pdk),
                self.pdk,
                p,
                requirements=Use(lifetime=lifetime(90, (1.0,))),
            )
            states = {state.name: state for state in dc_states(type(labelled))}
            with self.assertRaisesRegex(
                ValueError,
                r"unchecked\.bench \(its hooks' derived text\):\d+:\d+: .*depth",
            ):
                states["high"].testbench(labelled, self.condition)


if __name__ == "__main__":
    unittest.main()
