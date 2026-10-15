"""Tests for canonical form, hashing and validation of circuits."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.circuit import canonical, circuit_pb2, devices, validate


def _load_inverter() -> circuit_pb2.Package:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation("_main/ic/ledare/circuit/testdata/inverter.textproto")
    assert path is not None
    return text_format.Parse(Path(path).read_text(), circuit_pb2.Package())


def _module(package: circuit_pb2.Package, name: str) -> circuit_pb2.Module:
    return next(module for module in package.modules if module.name == name)


def _device(module: circuit_pb2.Module, name: str) -> circuit_pb2.Device:
    return next(device for device in module.netlist.devices if device.name == name)


class CanonicalTest(unittest.TestCase):
    def test_golden_file_is_canonical(self) -> None:
        package = _load_inverter()
        self.assertEqual(canonical.canonicalize(package), package)

    def test_hash_ignores_order(self) -> None:
        package = _load_inverter()
        shuffled = circuit_pb2.Package()
        shuffled.CopyFrom(package)
        shuffled.modules.reverse()
        for module in shuffled.modules:
            module.netlist.nets.reverse()
            module.netlist.devices.reverse()
            for instance in module.netlist.instances:
                instance.connections.reverse()
        self.assertNotEqual(shuffled, package)
        self.assertEqual(
            canonical.content_hash(shuffled), canonical.content_hash(package)
        )

    def test_hash_depends_on_port_order(self) -> None:
        package = _load_inverter()
        reordered = circuit_pb2.Package()
        reordered.CopyFrom(package)
        _module(reordered, "inverter").ports.reverse()
        self.assertNotEqual(
            canonical.content_hash(reordered), canonical.content_hash(package)
        )

    def test_hash_depends_on_geometry(self) -> None:
        package = _load_inverter()
        wider = circuit_pb2.Package()
        wider.CopyFrom(package)
        _device(_module(wider, "inverter"), "MN").mosfet.finger_width_nm = 840
        self.assertNotEqual(
            canonical.content_hash(wider), canonical.content_hash(package)
        )

    def test_module_hash_ignores_own_name(self) -> None:
        package = _load_inverter()
        renamed = circuit_pb2.Package()
        renamed.CopyFrom(package)
        _module(renamed, "inverter_tb").name = "other_tb"
        self.assertEqual(
            canonical.module_hash(renamed, "other_tb"),
            canonical.module_hash(package, "inverter_tb"),
        )

    def test_module_hash_depends_on_instantiated_modules(self) -> None:
        package = _load_inverter()
        wider = circuit_pb2.Package()
        wider.CopyFrom(package)
        _device(_module(wider, "inverter"), "MP").mosfet.fingers = 2
        self.assertNotEqual(
            canonical.module_hash(wider, "inverter_tb"),
            canonical.module_hash(package, "inverter_tb"),
        )

    def test_closure_contains_only_reachable_modules(self) -> None:
        package = _load_inverter()
        closure = canonical.closure(package, "inverter")
        self.assertEqual([module.name for module in closure.modules], ["inverter"])
        self.assertEqual(closure.top, "inverter")


class DevicesTest(unittest.TestCase):
    def test_terminals_in_spice_order(self) -> None:
        mn = _device(_module(_load_inverter(), "inverter"), "MN")
        self.assertEqual(
            devices.terminals(mn), [("d", "y"), ("g", "a"), ("s", "vss"), ("b", "vss")]
        )

    def test_ideal(self) -> None:
        package = _load_inverter()
        self.assertFalse(devices.is_ideal(_device(_module(package, "inverter"), "MN")))
        self.assertTrue(
            devices.is_ideal(_device(_module(package, "inverter_tb"), "VDD"))
        )


class ValidateTest(unittest.TestCase):
    def assert_problem(
        self, mutate: Callable[[circuit_pb2.Package], None], expected: str
    ) -> None:
        package = _load_inverter()
        mutate(package)
        found = validate.problems(package)
        self.assertTrue(
            any(expected in problem for problem in found),
            f"expected a problem containing {expected!r}, got {found}",
        )

    def test_golden_file_is_valid(self) -> None:
        validate.validate(_load_inverter())

    def test_validate_raises(self) -> None:
        package = _load_inverter()
        package.top = "missing"
        with self.assertRaises(validate.CircuitError):
            validate.validate(package)

    def test_undeclared_net(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _device(_module(package, "inverter"), "MN").mosfet.g = "nowhere"

        self.assert_problem(mutate, "terminal g on undeclared net 'nowhere'")

    def test_ideal_device_in_manufacturable_module(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            netlist = _module(package, "inverter").netlist
            netlist.devices.add(
                name="R1",
                ideal_resistor=circuit_pb2.IdealResistor(a="a", b="y", ohms=1),
            )

        self.assert_problem(mutate, "ideal ideal_resistor in a manufacturable module")

    def test_manufacturable_instantiates_testbench(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter_tb").kind = circuit_pb2.Module.MANUFACTURABLE

        self.assert_problem(mutate, "ideal voltage_source in a manufacturable module")

    def test_unconnected_port(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            instance = _module(package, "inverter_tb").netlist.instances[0]
            del instance.connections[0]

        self.assert_problem(mutate, "port 'a' is not connected")

    def test_unknown_port(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            instance = _module(package, "inverter_tb").netlist.instances[0]
            instance.connections.add(port="q", net="out")

        self.assert_problem(mutate, "has no port 'q'")

    def test_unknown_module(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter_tb").netlist.instances[0].module = "nand"

        self.assert_problem(mutate, "no module named 'nand'")

    def test_nonpositive_geometry(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _device(_module(package, "inverter"), "MP").mosfet.fingers = 0

        self.assert_problem(mutate, "fingers must be positive")

    def test_unspecified_polarity(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            mosfet = _device(_module(package, "inverter"), "MP").mosfet
            mosfet.polarity = circuit_pb2.POLARITY_UNSPECIFIED

        self.assert_problem(mutate, "polarity is unspecified")

    def test_duplicate_element_name(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _device(_module(package, "inverter"), "MP").name = "MN"

        self.assert_problem(mutate, "'MN' is defined more than once")

    def test_port_without_net(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").ports.add(name="enable")

        self.assert_problem(mutate, "port 'enable' has no net")

    def test_instantiation_cycle(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            inverter = _module(package, "inverter")
            inverter.kind = circuit_pb2.Module.TESTBENCH
            inverter.netlist.instances.add(
                name="loop",
                module="inverter_tb",
                connections=[circuit_pb2.Connection(port="gnd", net="vss")],
            )

        self.assert_problem(mutate, "instantiation cycle")

    def test_constraint_member_must_exist(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").netlist.constraints.add(
                match=circuit_pb2.MatchGroup(members=["MN", "MX"])
            )

        self.assert_problem(mutate, "constraint refers to unknown 'MX'")

    def test_matched_pair_member_must_exist(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").netlist.constraints.add(
                matched=circuit_pb2.MatchedPair(a="MN", b="MX")
            )

        self.assert_problem(mutate, "constraint refers to unknown 'MX'")

    def test_module_name_starts_with_a_letter(self) -> None:
        # As a generator named "_chain" would make; Magic renames such cells.
        def mutate(package: circuit_pb2.Package) -> None:
            for module in package.modules:
                if module.name == "inverter":
                    module.name = "_inverter"
                for instance in module.netlist.instances:
                    if instance.module == "inverter":
                        instance.module = "_inverter"

        self.assert_problem(mutate, "invalid module name '_inverter'")

    def test_invalid_net_name(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").netlist.nets.append("has space")

        self.assert_problem(mutate, "invalid net name 'has space'")

    def test_unsorted_pwl(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            source = _device(_module(package, "inverter_tb"), "VIN").voltage_source
            source.value.pwl.points.add(time_s=1, value=0)
            source.value.pwl.points.add(time_s=0, value=1)

        self.assert_problem(mutate, "PWL times must be non-empty and sorted")


if __name__ == "__main__":
    unittest.main()
