# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for canonical form, hashing and validation of circuits, and for
the circuit's intents (intents.py)."""

from __future__ import annotations

import typing
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import canonical, circuit_pb2, devices, port_groups, validate
from ledare.circuit import intents as circuit_intents
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.runfiles import own_path


def _load(name: str) -> circuit_pb2.Package:
    """The golden testdata/`name`.txtpb."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(own_path(f"ledare/circuit/testdata/{name}.txtpb"))
    assert path is not None
    return text_format.Parse(Path(path).read_text(), circuit_pb2.Package())


def _load_inverter() -> circuit_pb2.Package:
    return _load("inverter")


def _load_switch() -> circuit_pb2.Package:
    """A clocked switch M1 and its dummy switch MD1, of module "switch"."""
    return _load("dummy_switch")


def _module(package: circuit_pb2.Package, name: str) -> circuit_pb2.Module:
    return next(module for module in package.modules if module.name == name)


def _device(module: circuit_pb2.Module, name: str) -> circuit_pb2.Device:
    return next(device for device in module.netlist.devices if device.name == name)


def _mosfet(module: circuit_pb2.Module, name: str) -> circuit_pb2.Mosfet:
    return _device(module, name).mosfet


def _port(module: circuit_pb2.Module, name: str) -> circuit_pb2.Port:
    return next(port for port in module.ports if port.name == name)


class CanonicalTest(unittest.TestCase):
    def test_golden_files_are_canonical(self) -> None:
        for package in (_load_inverter(), _load_switch()):
            with self.subTest(package.top):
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

    def test_module_hash_depends_on_a_ports_complement(self) -> None:
        package = _load_switch()
        unstated = circuit_pb2.Package()
        unstated.CopyFrom(package)
        _port(_module(unstated, "switch"), "clkb").ClearField("complement")
        self.assertNotEqual(
            canonical.module_hash(unstated, "switch"),
            canonical.module_hash(package, "switch"),
        )

    def test_a_dummy_switch_comes_through_unchanged(self) -> None:
        """Canonical form keeps a dummy switch as stated, MD1 the dummy of
        M1, though it sorts a pair's two names, and keeps one of two
        statements that are the same."""
        twice = _load_switch()
        intents = _module(twice, "switch").netlist.intents
        intents.add().CopyFrom(intents[0])
        module = _module(canonical.canonicalize(twice), "switch")
        (intent,) = module.netlist.intents
        self.assertEqual(
            intent.dummy_switch,
            circuit_pb2.DummySwitch(
                dummy="MD1", switch="M1", node="y", numerator=1, denominator=2
            ),
        )

    def test_closure_contains_only_reachable_modules(self) -> None:
        package = _load_inverter()
        closure = canonical.closure(package, "inverter")
        self.assertEqual([module.name for module in closure.modules], ["inverter"])
        self.assertEqual(closure.top, "inverter")


class DevicesTest(unittest.TestCase):
    def test_kinds_are_the_oneofs_fields(self) -> None:
        """`Kind` names each field of `Device`'s oneof, in its order, so that
        a new kind of the proto reaches every site that matches on it."""
        descriptor = circuit_pb2.Device.DESCRIPTOR
        assert descriptor is not None
        oneof = descriptor.oneofs_by_name["kind"]
        self.assertEqual(
            typing.get_args(devices.Kind), tuple(f.name for f in oneof.fields)
        )

    def test_the_table_has_every_kind(self) -> None:
        """`KINDS` says what each kind is, in `Kind`'s order."""
        self.assertEqual(tuple(devices.KINDS), typing.get_args(devices.Kind))

    def test_the_tables_fields_name_the_descriptors(self) -> None:
        """A kind's classes, their sizes' limits and their voltage figures
        are fields of the PDK's descriptor, of the device sizes' answer and
        of the voltages' figures, and its terminals and ends are fields of
        its message."""
        pdk = pdk_pb2.Pdk.DESCRIPTOR
        limits = signoff_pb2.DeviceSizeLimits.DESCRIPTOR
        voltages = pdk_pb2.VoltageFigures.DESCRIPTOR
        device = circuit_pb2.Device.DESCRIPTOR
        assert pdk is not None and limits is not None and device is not None
        assert voltages is not None
        for kind, facts in devices.KINDS.items():
            message = device.fields_by_name[kind].message_type
            for terminal in (*facts.terminals, *(facts.ends or ())):
                self.assertIn(terminal, message.fields_by_name, kind)
            for field, of in (
                (facts.classes, pdk),
                (facts.limits, limits),
                (facts.voltage_figures, voltages),
            ):
                if field is not None:
                    self.assertIn(field, of.fields_by_name, kind)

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


class IntentsTest(unittest.TestCase):
    def test_complements_as_their_ports_state_them(self) -> None:
        """Each clock port that states its complement, with it: clk's is
        clkb and clkb's clk, as both ports state, each naming the other."""
        self.assertEqual(
            circuit_intents.complements(_module(_load_switch(), "switch")),
            {"clk": "clkb", "clkb": "clk"},
        )
        inverter = _module(_load_inverter(), "inverter")
        self.assertEqual(circuit_intents.complements(inverter), {})

    def test_a_dummy_switchs_ratio_as_text(self) -> None:
        for numerator, denominator, text in ((1, 2, "1/2"), (2, 1, "2")):
            value = circuit_pb2.DummySwitch(
                numerator=numerator, denominator=denominator
            )
            self.assertEqual(circuit_intents.ratio(value), text)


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

    def test_golden_files_are_valid(self) -> None:
        for package in (_load_inverter(), _load_switch()):
            with self.subTest(package.top):
                self.assertEqual(validate.problems(package), [])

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

    def test_intent_member_must_exist(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").netlist.intents.add(
                match=circuit_pb2.MatchGroup(
                    members=["MN", "MX"], geometry=[circuit_pb2.MatchGroup.UNIT_DEVICES]
                )
            )

        self.assert_problem(mutate, "intent refers to unknown 'MX'")

    def _group(
        self,
        package: circuit_pb2.Package,
        module: str,
        *members: str,
        level: circuit_pb2.MatchGroup.Level = circuit_pb2.MatchGroup.MODERATE,
    ) -> None:
        _module(package, module).netlist.intents.add(
            match=circuit_pb2.MatchGroup(
                members=members,
                geometry=[] if level == 0 else [circuit_pb2.MatchGroup.UNIT_DEVICES],
            )
        )

    def _wider(self, package: circuit_pb2.Package) -> None:
        """Adds MW, an NMOS like MN with fingers twice as wide."""
        netlist = _module(package, "inverter").netlist
        wide = netlist.devices.add()
        wide.CopyFrom(_device(_module(package, "inverter"), "MN"))
        wide.name = "MW"
        wide.mosfet.finger_width_nm *= 2

    def test_match_group_has_a_level(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            self._group(
                package,
                "inverter",
                "MN",
                "MP",
                level=circuit_pb2.MatchGroup.LEVEL_UNSPECIFIED,
            )

        self.assert_problem(
            mutate,
            "inverter: matched group MN+MP has no intents",
        )

    def test_match_group_rejects_unknown_level_values(self) -> None:
        for value in (-1, 0, 99):
            with self.subTest(value=value):

                def mutate(package: circuit_pb2.Package) -> None:
                    module = _module(package, "inverter")
                    module.netlist.devices.add(
                        name="MN2", mosfet=_device(module, "MN").mosfet
                    )
                    # Proto3 preserves numeric enum values it doesn't know.
                    text_format.Parse(
                        f'members: "MN" members: "MN2" geometry: {value}',
                        module.netlist.intents.add().match,
                    )

                self.assert_problem(
                    mutate,
                    f"inverter: matched group MN+MN2 has unknown geometric intent {value}",
                )

    def test_match_group_of_one_kind(self) -> None:
        def resistor(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").netlist.devices.add(
                name="R1",
                pdk_resistor=circuit_pb2.PdkResistor(
                    a="a",
                    b="y",
                    body="vss",
                    cell="sky130_fd_pr__res_high_po_0p35",
                    device_class="poly_high",
                    width_nm=350,
                    length_nm=5000,
                    multiplier=1,
                ),
            )
            self._group(package, "inverter", "MN", "R1")

        self.assert_problem(
            resistor,
            "inverter: matched group MN+R1 has members of 2 kinds: MN a MOSFET, R1 a "
            "PDK resistor; a group's members are of one kind, or instances of one "
            "module",
        )

        def sources(package: circuit_pb2.Package) -> None:
            self._group(package, "inverter_tb", "VDD", "VIN")

        self.assert_problem(
            sources,
            "inverter_tb: matched group VDD+VIN: VDD is a voltage source; a group's "
            "members are MOSFETs, PDK resistors, PDK capacitors or instances",
        )

    def test_match_group_of_one_unit(self) -> None:
        def widths(package: circuit_pb2.Package) -> None:
            self._wider(package)
            self._group(package, "inverter", "MN", "MW")

        self.assert_problem(
            widths,
            "inverter: matched group MN+MW isn't made of one unit: finger width "
            "420 nm (MN) and 840 nm (MW)",
        )

        def polarities(package: circuit_pb2.Package) -> None:
            self._group(package, "inverter", "MN", "MP")

        self.assert_problem(
            polarities,
            "inverter: matched group MN+MP isn't made of one unit: polarity NMOS (MN) "
            "and PMOS (MP); cell sky130_fd_pr__nfet_01v8 (MN) and "
            "sky130_fd_pr__pfet_01v8 (MP); finger width 420 nm (MN) and 1260 nm (MP)",
        )

    def test_match_group_of_ratioed_members(self) -> None:
        """A member is a whole number of units: a group needn't be of one
        size."""
        package = _load_inverter()
        mn = _device(_module(package, "inverter"), "MN")
        self._wider(package)
        mw = _device(_module(package, "inverter"), "MW")
        mw.mosfet.finger_width_nm = mn.mosfet.finger_width_nm
        mw.mosfet.fingers = 2
        mw.mosfet.multiplier = 3
        self._group(package, "inverter", "MN", "MW")
        self.assertEqual(validate.problems(package), [])

    def _resistor(
        self,
        package: circuit_pb2.Package,
        module: str,
        name: str,
        width: int = 350,
        multiplier: int = 1,
    ) -> None:
        """Adds `name` to `module`: a SKY130 high-resistance poly resistor
        `width` nm wide (of the cell for that width) and 5 um long, from a
        net of `module` to another."""
        nets = _module(package, module).netlist.nets
        _module(package, module).netlist.devices.add(
            name=name,
            pdk_resistor=circuit_pb2.PdkResistor(
                a=nets[0],
                b=nets[1],
                body=nets[0],
                cell=f"sky130_fd_pr__res_high_po_0p{width // 10}",
                device_class="poly_high",
                width_nm=width,
                length_nm=5000,
                multiplier=multiplier,
            ),
        )

    def _capacitor(self, package: circuit_pb2.Package, name: str, length: int) -> None:
        """Adds `name` to `inverter`: a SKY130 MIM capacitor 10 um wide and
        `length` nm long, from y to vss."""
        _module(package, "inverter").netlist.devices.add(
            name=name,
            pdk_capacitor=circuit_pb2.PdkCapacitor(
                a="y",
                b="vss",
                cell="sky130_fd_pr__cap_mim_m3_1",
                device_class="mim",
                width_nm=10000,
                length_nm=length,
                multiplier=1,
            ),
        )

    def test_match_group_of_passives(self) -> None:
        """Resistors or capacitors of one cell, width and length are one
        unit, so a group of them states a ratio by their multipliers; of
        another cell, width or length they aren't."""
        package = _load_inverter()
        self._resistor(package, "inverter", "R1")
        self._resistor(package, "inverter", "R2", multiplier=3)
        self._group(package, "inverter", "R1", "R2")
        self.assertEqual(validate.problems(package), [])

        def resistors(package: circuit_pb2.Package) -> None:
            self._resistor(package, "inverter", "R1")
            self._resistor(package, "inverter", "R2", width=690)
            self._group(package, "inverter", "R1", "R2")

        self.assert_problem(
            resistors,
            "inverter: matched group R1+R2 isn't made of one unit: cell "
            "sky130_fd_pr__res_high_po_0p35 (R1) and sky130_fd_pr__res_high_po_0p69 "
            "(R2); width 350 nm (R1) and 690 nm (R2)",
        )

        def capacitors(package: circuit_pb2.Package) -> None:
            self._capacitor(package, "C1", 10000)
            self._capacitor(package, "C2", 20000)
            self._group(package, "inverter", "C1", "C2")

        self.assert_problem(
            capacitors,
            "inverter: matched group C1+C2 isn't made of one unit: length "
            "10000 nm (C1) and 20000 nm (C2)",
        )

    def _instance(
        self, package: circuit_pb2.Package, name: str, module: str = "inverter"
    ) -> None:
        """Adds `name` to the testbench: an instance of `module`, connected
        as its `dut` is."""
        netlist = _module(package, "inverter_tb").netlist
        dut = next(i for i in netlist.instances if i.name == "dut")
        added = netlist.instances.add()
        added.CopyFrom(dut)
        added.name = name
        added.module = module

    def test_match_group_of_instances(self) -> None:
        """Instances of one module are of one kind; of two modules, or
        beside a device, they aren't."""
        package = _load_inverter()
        self._instance(package, "dut2")
        self._group(package, "inverter_tb", "dut", "dut2")
        self.assertEqual(validate.problems(package), [])

        def modules(package: circuit_pb2.Package) -> None:
            other = package.modules.add()
            other.CopyFrom(_module(package, "inverter"))
            other.name = "buffer"
            self._instance(package, "dut2", module="buffer")
            self._group(package, "inverter_tb", "dut", "dut2")

        self.assert_problem(
            modules,
            "inverter_tb: matched group dut+dut2 has members of 2 kinds: dut an "
            "instance of inverter, dut2 an instance of buffer; a group's members "
            "are of one kind, or instances of one module",
        )

        def device(package: circuit_pb2.Package) -> None:
            self._resistor(package, "inverter_tb", "R1")
            self._group(package, "inverter_tb", "dut", "R1")

        self.assert_problem(
            device,
            "inverter_tb: matched group dut+R1 has members of 2 kinds: dut an "
            "instance of inverter, R1 a PDK resistor",
        )

    def test_match_groups_with_the_same_members(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            self._wider(package)
            mw = _device(_module(package, "inverter"), "MW")
            mw.mosfet.finger_width_nm //= 2
            self._group(package, "inverter", "MN", "MW")
            self._group(
                package, "inverter", "MW", "MN", level=circuit_pb2.MatchGroup.PRECISE
            )

        self.assert_problem(
            mutate,
            "inverter: two matched groups have the members MW+MN; normalize their intents first",
        )

    def test_match_group_names_its_members_once(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            self._group(package, "inverter", "MN", "MN")

        self.assert_problem(
            mutate, "inverter: matched group MN+MN names MN more than once"
        )
        self.assert_problem(
            mutate, "inverter: a matched group needs at least two members"
        )

    def test_mirrored_pair_member_must_exist(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            _module(package, "inverter").netlist.intents.add(
                mirrored=circuit_pb2.MirroredPair(a="MN", b="MX")
            )

        self.assert_problem(mutate, "intent refers to unknown 'MX'")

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


def _nmos(name: str, d: str, g: str, s: str, b: str = "vss") -> circuit_pb2.Device:
    """A least NMOS on sky130A."""
    return circuit_pb2.Device(
        name=name,
        mosfet=circuit_pb2.Mosfet(
            d=d,
            g=g,
            s=s,
            b=b,
            cell="sky130_fd_pr__nfet_01v8",
            device_class="core",
            polarity=circuit_pb2.NMOS,
            finger_width_nm=420,
            length_nm=150,
            fingers=1,
            multiplier=1,
        ),
    )


def _capacitor(name: str, a: str, b: str) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name=name,
        pdk_capacitor=circuit_pb2.PdkCapacitor(
            a=a,
            b=b,
            cell="sky130_fd_pr__cap_mim_m3_1",
            width_nm=2000,
            length_nm=2000,
            multiplier=1,
        ),
    )


def _resistor(name: str, a: str, b: str) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name=name,
        pdk_resistor=circuit_pb2.PdkResistor(
            a=a,
            b=b,
            body="vss",
            cell="sky130_fd_pr__res_high_po_0p35",
            width_nm=350,
            length_nm=2000,
            multiplier=1,
        ),
    )


def _instance(name: str, module: str, **nets: str) -> circuit_pb2.Instance:
    """Instance `name` of `module`, each port on the net that `nets` gives."""
    return circuit_pb2.Instance(
        name=name,
        module=module,
        connections=[
            circuit_pb2.Connection(port=port, net=net)
            for port, net in sorted(nets.items())
        ],
    )


class FloatingGatesTest(unittest.TestCase):
    """A gate floats where no port reaches its net through MOSFET channels
    and resistors (decisions/schematics.md, "A gate needs a path to a port
    through channels and resistors")."""

    def _problems(
        self,
        devices: list[circuit_pb2.Device],
        nets: list[str],
        instances: Sequence[circuit_pb2.Instance] = (),
        modules: Sequence[circuit_pb2.Module] = (),
    ) -> list[str]:
        """The problems of the inverter's package, with `modules`, and with
        a manufacturable module "block" of `devices` and `instances` on
        `nets`, its ports a, y and vss."""
        package = _load_inverter()
        package.modules.extend(modules)
        package.modules.add(
            name="block",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[
                circuit_pb2.Port(name=net, role=circuit_pb2.Port.SIGNAL)
                for net in ("a", "y", "vss")
            ],
            netlist=circuit_pb2.Netlist(
                nets=sorted({"a", "y", "vss", *nets}),
                devices=devices,
                instances=instances,
            ),
        )
        return validate.problems(package)

    def test_a_gate_that_only_a_capacitor_feeds_floats(self) -> None:
        self.assertEqual(
            self._problems(
                [_capacitor("C1", "a", "n"), _nmos("M1", "y", "n", "vss")], ["n"]
            ),
            [
                "block: no port reaches net n through MOSFET channels or "
                "resistors, so the gate of M1 on it floats"
            ],
        )

    def test_a_drain_on_the_net_reaches_no_port_by_itself(self) -> None:
        # M2's drain is on n, but its source only on m, which nothing else
        # reaches: n and m float together, with the gates on them.
        self.assertEqual(
            self._problems(
                [
                    _nmos("M1", "y", "n", "vss"),
                    _nmos("M2", "n", "a", "m"),
                    _nmos("M3", "y", "m", "vss"),
                    _nmos("M4", "y", "n", "vss"),
                ],
                ["m", "n"],
            ),
            [
                "block: no port reaches nets m and n through MOSFET channels or "
                "resistors, so the gates of M1, M3 and M4 on them float"
            ],
        )

    def test_a_channel_or_a_resistor_drives_a_gate(self) -> None:
        # A switch drives the node that it samples, as it does while it
        # conducts; a resistor drives its ends.
        self.assertEqual(
            self._problems(
                [
                    _nmos("S1", "a", "y", "n"),
                    _capacitor("C1", "n", "vss"),
                    _nmos("M1", "y", "n", "vss"),
                    _resistor("R1", "a", "m"),
                    _nmos("M2", "y", "m", "vss"),
                ],
                ["m", "n"],
            ),
            [],
        )

    def test_a_parent_finds_its_childs_floating_input(self) -> None:
        # The inverter drives its input from its port a, which the parent
        # feeds only through a capacitor.
        inverter = circuit_pb2.Instance(
            name="X1",
            module="inverter",
            connections=[
                circuit_pb2.Connection(port=port, net=net)
                for port, net in (("a", "n"), ("vdd", "a"), ("vss", "vss"), ("y", "y"))
            ],
        )
        self.assertEqual(
            self._problems([_capacitor("C1", "a", "n")], ["n"], [inverter]),
            [
                "block: no port reaches net n through MOSFET channels or "
                "resistors, so the gates of X1/MN and X1/MP on it float"
            ],
        )

    def test_a_childs_channels_join_its_ports(self) -> None:
        # The inverter's MP joins its vdd to y, where the parent's port is,
        # so the parent's gate on vdd's net has a path.
        inverter = circuit_pb2.Instance(
            name="X1",
            module="inverter",
            connections=[
                circuit_pb2.Connection(port=port, net=net)
                for port, net in (("a", "a"), ("vdd", "n"), ("vss", "vss"), ("y", "y"))
            ],
        )
        self.assertEqual(
            self._problems([_nmos("M1", "y", "n", "vss")], ["n"], [inverter]), []
        )

    def test_the_check_cant_see_through_spice_text(self) -> None:
        """A module of cards joins all of its ports: M1's gate, which
        only X1's p reaches, passes where X1's q reaches a port, though
        what X1 holds may join p to nothing; with p alone, it floats."""

        def problems(ports: list[str]) -> list[str]:
            package = _load_inverter()
            package.modules.add(
                name="extracted",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[circuit_pb2.Port(name=port) for port in ports],
                cards=circuit_pb2.Cards(),
            )
            package.modules.add(
                name="block",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[circuit_pb2.Port(name=net) for net in ("y", "vss")],
                netlist=circuit_pb2.Netlist(
                    nets=["n", "vss", "y"],
                    devices=[_nmos("M1", "y", "n", "vss")],
                    instances=[
                        circuit_pb2.Instance(
                            name="X1",
                            module="extracted",
                            connections=[
                                circuit_pb2.Connection(port=port, net=net)
                                for port, net in zip(ports, ("n", "y"))
                            ],
                        )
                    ],
                ),
            )
            return validate.problems(package)

        self.assertEqual(problems(["p", "q"]), [])
        self.assertEqual(
            problems(["p"]),
            [
                "block: no port reaches net n through MOSFET channels or "
                "resistors, so the gate of M1 on it floats"
            ],
        )

    def test_a_grandchilds_gates_are_named_by_their_path(self) -> None:
        # "pair" places the inverter as G1, its input on its port i, which
        # the block feeds only through a capacitor.
        package = _load_inverter()
        package.modules.add(
            name="pair",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=net) for net in ("i", "o", "vdd", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["i", "o", "vdd", "vss"],
                instances=[
                    _instance("G1", "inverter", a="i", y="o", vdd="vdd", vss="vss")
                ],
            ),
        )
        package.modules.add(
            name="block",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=net) for net in ("a", "y", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "n", "vss", "y"],
                devices=[_capacitor("C1", "a", "n")],
                instances=[_instance("X1", "pair", i="n", o="y", vdd="a", vss="vss")],
            ),
        )
        self.assertEqual(
            validate.problems(package),
            [
                "block: no port reaches net n through MOSFET channels or "
                "resistors, so the gates of X1/G1/MN and X1/G1/MP on it float"
            ],
        )

    def test_a_childs_floating_gate_is_the_childs(self) -> None:
        """A child's gate that only its own capacitor feeds is reported in
        the child alone, not again in each parent that places it."""
        leaky = circuit_pb2.Module(
            name="leaky",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=net) for net in ("a", "y", "vss")],
            netlist=circuit_pb2.Netlist(
                nets=["a", "m", "vss", "y"],
                devices=[_capacitor("C1", "a", "m"), _nmos("M1", "y", "m", "vss")],
            ),
        )
        problems = self._problems(
            [],
            ["y1", "y2"],
            [_instance(f"X{k}", "leaky", a="a", y=f"y{k}", vss="vss") for k in (1, 2)],
            [leaky],
        )
        self.assertEqual(
            problems,
            [
                "leaky: no port reaches net m through MOSFET channels or "
                "resistors, so the gate of M1 on it floats"
            ],
        )

    def test_a_module_without_ports_says_so(self) -> None:
        package = _load_inverter()
        package.modules.add(
            name="portless",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(
                nets=["a", "vss", "y"], devices=[_nmos("M1", "y", "a", "vss")]
            ),
        )
        self.assertEqual(
            validate.problems(package),
            [
                "portless: the module has no ports, so no port reaches net a "
                "through MOSFET channels or resistors, and the gate of M1 on it "
                "floats"
            ],
        )

    def test_a_testbench_isnt_checked(self) -> None:
        package = _load_inverter()
        bench = _module(package, "inverter_tb")
        bench.netlist.nets.append("n")
        bench.netlist.devices.append(_nmos("M1", "out", "n", "gnd", b="gnd"))
        self.assertEqual(validate.problems(package), [])


# Where validation names the golden's dummy switch.
_MD1 = "switch: dummy switch MD1 of M1 on y"


def _dummy_switch(module: circuit_pb2.Module) -> circuit_pb2.DummySwitch:
    """The first dummy switch of `module`: in the golden, MD1's."""
    return module.netlist.intents[0].dummy_switch


def _copy(module: circuit_pb2.Module, device: str, name: str) -> circuit_pb2.Mosfet:
    """Adds `name` to `module`, a copy of its MOSFET `device`, and returns
    the copy's MOSFET."""
    added = module.netlist.devices.add()
    added.CopyFrom(_device(module, device))
    added.name = name
    return added.mosfet


def _state(module: circuit_pb2.Module, **fields: str) -> None:
    """Adds a dummy switch to `module`, MD1's with `fields`."""
    added = module.netlist.intents.add().dummy_switch
    added.CopyFrom(_dummy_switch(module))
    for field, value in fields.items():
        setattr(added, field, value)


def _clock(module: circuit_pb2.Module, name: str) -> None:
    """Adds to `module` a clock port `name`, with its net."""
    module.ports.add(
        name=name, direction=circuit_pb2.Port.INPUT, role=circuit_pb2.Port.CLOCK
    )
    module.netlist.nets.append(name)


class DummySwitchTest(unittest.TestCase):
    """Validation of a dummy switch (`DummySwitch` in circuit.proto) and of
    the clocks' complements that it reads (`Port.complement`), on the
    golden testdata/dummy_switch.txtpb: M1, an NMOS switch of two fingers
    1 um wide from y to a, clocked by clk; and MD1, its dummy switch on y,
    half as wide, one finger 1 um wide, its gate on clkb, clk's complement,
    which both ports state, each naming the other. The golden is valid;
    each case edits it and expects its problems, and no others."""

    def problems(self, edit: Callable[[circuit_pb2.Module], None]) -> list[str]:
        """The problems of the golden, its module edited by `edit`."""
        package = _load_switch()
        edit(_module(package, "switch"))
        return validate.problems(package)

    def test_a_ratio_is_a_positive_fraction_in_lowest_terms(self) -> None:
        # A circuit that no statement made, as one read from a file may be.
        for numerator, denominator, problem in (
            (0, 1, "its ratio, 0, isn't positive"),
            (-1, 2, "its ratio, -1/2, isn't positive"),
            (1, 0, "its ratio, 1/0, isn't positive"),
            (2, 4, "its ratio, 2/4, isn't in lowest terms"),
        ):

            def edit(module: circuit_pb2.Module) -> None:
                stated = _dummy_switch(module)
                stated.numerator, stated.denominator = numerator, denominator

            with self.subTest(problem):
                self.assertEqual(self.problems(edit), [f"{_MD1}: {problem}"])

    def test_a_device_isnt_its_own_dummy_switch(self) -> None:
        def edit(module: circuit_pb2.Module) -> None:
            _dummy_switch(module).dummy = "M1"

        self.assertEqual(
            self.problems(edit),
            [
                "switch: dummy switch M1 of M1 on y: a device can't be its own "
                "dummy switch"
            ],
        )

    def test_the_dummy_and_its_switch_are_mosfets_of_the_module(self) -> None:
        for field in ("dummy", "switch"):

            def unknown(module: circuit_pb2.Module) -> None:
                setattr(_dummy_switch(module), field, "MX")

            with self.subTest(f"an unknown {field}"):
                self.assertEqual(
                    self.problems(unknown), ["switch: intent refers to unknown 'MX'"]
                )

        def capacitor(module: circuit_pb2.Module) -> None:
            module.netlist.devices.append(_capacitor("C1", "y", "a"))
            _dummy_switch(module).switch = "C1"

        self.assertEqual(
            self.problems(capacitor),
            [
                "switch: dummy switch MD1 of C1 on y: the switch C1 is "
                "pdk_capacitor, not a MOSFET"
            ],
        )
        # An instance is no MOSFET, whatever its module holds.
        package = _load_switch()
        package.modules.add(
            name="dummy",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            ports=[circuit_pb2.Port(name=net) for net in ("y", "clkb", "vss")],
            cards=circuit_pb2.Cards(),
        )
        module = _module(package, "switch")
        module.netlist.instances.append(
            _instance("X1", "dummy", y="y", clkb="clkb", vss="vss")
        )
        _dummy_switch(module).dummy = "X1"
        self.assertEqual(
            validate.problems(package),
            [
                "switch: dummy switch X1 of M1 on y: the dummy X1 is an instance, "
                "not a MOSFET"
            ],
        )

    def test_the_dummy_is_of_its_switchs_polarity_cell_length_and_bulk(
        self,
    ) -> None:
        thick = "sky130_fd_pr__nfet_g5v0d10v5"
        for fields, differences in (
            ({"polarity": circuit_pb2.PMOS}, "polarity PMOS (MD1) and NMOS (M1)"),
            # A thick-oxide dummy beside a core switch.
            (
                {"cell": thick},
                f"cell {thick} (MD1) and sky130_fd_pr__nfet_01v8 (M1)",
            ),
            ({"length_nm": 500}, "length 500 nm (MD1) and 150 nm (M1)"),
            ({"b": "a"}, "bulk a (MD1) and vss (M1)"),
            (
                {"length_nm": 500, "b": "a"},
                "length 500 nm (MD1) and 150 nm (M1); bulk a (MD1) and vss (M1)",
            ),
        ):

            def edit(module: circuit_pb2.Module) -> None:
                for field, value in fields.items():
                    setattr(_mosfet(module, "MD1"), field, value)

            with self.subTest(differences):
                self.assertEqual(
                    self.problems(edit),
                    [f"{_MD1}: the dummy and its switch differ in {differences}"],
                )

    def test_the_node_is_the_switchs_drain_or_source(self) -> None:
        def elsewhere(module: circuit_pb2.Module) -> None:
            module.netlist.nets.append("n")
            dummy = _mosfet(module, "MD1")
            dummy.d = dummy.s = "n"
            _dummy_switch(module).node = "n"

        self.assertEqual(
            self.problems(elsewhere),
            [
                "switch: dummy switch MD1 of M1 on n: n is neither the switch's "
                "drain, y, nor its source, a"
            ],
        )

        def source(module: circuit_pb2.Module) -> None:
            dummy = _mosfet(module, "MD1")
            dummy.d = dummy.s = "a"
            _dummy_switch(module).node = "a"

        self.assertEqual(self.problems(source), [])

    def test_the_dummys_drain_and_source_are_on_the_node(self) -> None:
        for terminal, nets in (("d", "a and y"), ("s", "y and a")):

            def edit(module: circuit_pb2.Module) -> None:
                setattr(_mosfet(module, "MD1"), terminal, "a")

            with self.subTest(terminal):
                self.assertEqual(
                    self.problems(edit),
                    [
                        f"{_MD1}: the dummy's drain and source are on {nets}, not "
                        "both on y"
                    ],
                )

    def test_the_node_is_no_supply_or_ground(self) -> None:
        def ground(module: circuit_pb2.Module) -> None:
            _mosfet(module, "M1").s = "vss"
            dummy = _mosfet(module, "MD1")
            dummy.d = dummy.s = "vss"
            _dummy_switch(module).node = "vss"

        def supply(module: circuit_pb2.Module) -> None:
            _port(module, "a").role = circuit_pb2.Port.SUPPLY
            dummy = _mosfet(module, "MD1")
            dummy.d = dummy.s = "a"
            _dummy_switch(module).node = "a"

        for net, edit in (("vss", ground), ("a", supply)):
            with self.subTest(net):
                self.assertEqual(
                    self.problems(edit),
                    [
                        f"switch: dummy switch MD1 of M1 on {net}: {net} is a "
                        "supply or ground, which a switch injects no charge into"
                    ],
                )

    def test_the_switch_is_clocked_by_a_port_that_states_a_complement(
        self,
    ) -> None:
        def signal(module: circuit_pb2.Module) -> None:
            _mosfet(module, "M1").g = "a"

        def internal(module: circuit_pb2.Module) -> None:
            # A buffered clock, as a net of the module's own.
            module.netlist.nets.append("clk_buf")
            _mosfet(module, "M1").g = "clk_buf"

        def unstated(module: circuit_pb2.Module) -> None:
            for port in ("clk", "clkb"):
                _port(module, port).ClearField("complement")

        for edit, problem in (
            (signal, "the switch's gate is on a, which is no clock port"),
            (internal, "the switch's gate is on clk_buf, which is no clock port"),
            (
                unstated,
                "the switch's clock, clk, states no complement: state it on "
                'both ports, each naming the other (clock("clk", '
                "complement=...))",
            ),
        ):
            with self.subTest(problem):
                self.assertEqual(self.problems(edit), [f"{_MD1}: {problem}"])

    def test_the_dummys_gate_is_on_the_complement_of_the_switchs_clock(
        self,
    ) -> None:
        def edit(module: circuit_pb2.Module) -> None:
            _mosfet(module, "MD1").g = "clk"

        self.assertEqual(
            self.problems(edit),
            [
                f"{_MD1}: the dummy's gate is on clk, not on clkb, the complement "
                "of the switch's clock, clk"
            ],
        )

    def test_the_dummy_is_its_ratio_of_the_switchs_width(self) -> None:
        def quarter(module: circuit_pb2.Module) -> None:
            _dummy_switch(module).denominator = 4

        self.assertEqual(
            self.problems(quarter),
            [f"{_MD1}: the dummy is 1000 nm wide, not 1/4 of the switch's 2000 nm"],
        )

        def multiplied(module: circuit_pb2.Module) -> None:
            # Half of M1's 2 um is one finger 500 nm wide, twice over.
            dummy = _mosfet(module, "MD1")
            dummy.finger_width_nm, dummy.multiplier = 500, 2

        def wider(module: circuit_pb2.Module) -> None:
            # Twice as wide, as a dummy that takes other devices' charge
            # too.
            _mosfet(module, "MD1").fingers = 4
            stated = _dummy_switch(module)
            stated.numerator, stated.denominator = 2, 1

        for edit in (multiplied, wider):
            with self.subTest(edit.__name__):
                self.assertEqual(self.problems(edit), [])

    def test_a_device_is_the_dummy_switch_of_one_switch_on_one_node(self) -> None:
        def two_switches(module: circuit_pb2.Module) -> None:
            _copy(module, "M1", "M2")
            _state(module, switch="M2")

        self.assertEqual(
            self.problems(two_switches),
            [
                "switch: MD1 is stated a dummy switch 2 times (of M1 on y, 1/2 as "
                "wide; of M2 on y, 1/2 as wide); a device is the dummy switch of "
                "one switch on one node"
            ],
        )

        def two_dummies(module: circuit_pb2.Module) -> None:
            _copy(module, "MD1", "MD2")
            _state(module, dummy="MD2")

        self.assertEqual(
            self.problems(two_dummies),
            [
                "switch: M1 has 2 dummy switches on y (MD1, MD2); a switch has "
                "one on each of its nodes"
            ],
        )

        def both_nodes(module: circuit_pb2.Module) -> None:
            dummy = _copy(module, "MD1", "MD2")
            dummy.d = dummy.s = "a"
            _state(module, dummy="MD2", node="a")

        self.assertEqual(self.problems(both_nodes), [])

    def test_a_complement_is_another_clock_port(self) -> None:
        # Each case adds a third clock port, clkc, and most state its
        # complement on it, so that clk's stays clkb, as MD1's gate needs.
        for port, complement, problem in (
            ("a", "y", "port a states y as its complement, but is no clock port"),
            (
                "clkc",
                "clkc",
                "port clkc states clkc as its complement: a clock can't be its "
                "own complement",
            ),
            (
                "clkc",
                "nope",
                "port clkc states nope as its complement, which is no port of "
                "the module",
            ),
            (
                "clkc",
                "a",
                "port clkc states a as its complement, which is no clock port",
            ),
        ):

            def edit(module: circuit_pb2.Module) -> None:
                _clock(module, "clkc")
                _port(module, port).complement = complement

            with self.subTest(problem):
                self.assertEqual(self.problems(edit), [f"switch: {problem}"])

    def test_a_complement_stated_on_one_port_is_refused(self) -> None:
        def clk_alone(module: circuit_pb2.Module) -> None:
            _port(module, "clkb").ClearField("complement")

        self.assertEqual(
            self.problems(clk_alone),
            [
                "switch: port clk states clkb as its complement, but clkb states "
                'none: state it on both ports, each naming the other (clock("clkb", '
                'complement="clk"))'
            ],
        )

        # clkb's alone, as `clock("clk"), clock("clkb", complement="clk")`
        # states it; then M1's clock, clk, states none either.
        def clkb_alone(module: circuit_pb2.Module) -> None:
            _port(module, "clk").ClearField("complement")

        self.assertEqual(
            self.problems(clkb_alone),
            [
                "switch: port clkb states clk as its complement, but clk states "
                'none: state it on both ports, each naming the other (clock("clk", '
                'complement="clkb"))',
                f"{_MD1}: the switch's clock, clk, states no complement: state it "
                'on both ports, each naming the other (clock("clk", '
                "complement=...))",
            ],
        )

    def test_a_complement_that_names_another_port_is_refused(self) -> None:
        # A third clock port, clkc, names clk or clkb, each of which names
        # the other.
        for complement in ("clk", "clkb"):
            other = "clkb" if complement == "clk" else "clk"

            def edit(module: circuit_pb2.Module) -> None:
                _clock(module, "clkc")
                _port(module, "clkc").complement = complement

            with self.subTest(complement):
                self.assertEqual(
                    self.problems(edit),
                    [
                        f"switch: port clkc states {complement} as its complement, "
                        f"but {complement} states {other} as its own; a clock has "
                        "one complement, stated on both ports, each naming the other"
                    ],
                )

    def test_a_refused_complement_has_no_follow_on_message(self) -> None:
        # clkb names no port, itself or no clock port: clk, which names
        # clkb, isn't told that clkb names another.
        for complement, problem in (
            ("nope", "nope as its complement, which is no port of the module"),
            ("clkb", "clkb as its complement: a clock can't be its own complement"),
            ("a", "a as its complement, which is no clock port"),
        ):

            def edit(module: circuit_pb2.Module) -> None:
                _port(module, "clkb").complement = complement

            with self.subTest(complement):
                self.assertEqual(
                    self.problems(edit), [f"switch: port clkb states {problem}"]
                )

    def test_a_clock_that_several_name_and_that_names_none(self) -> None:
        # clkb and clkc both name clk, which names neither: one message,
        # naming both, as clk can name one of them back at most.
        def edit(module: circuit_pb2.Module) -> None:
            _clock(module, "clkc")
            _port(module, "clkc").complement = "clk"
            _port(module, "clk").ClearField("complement")

        self.assertEqual(
            self.problems(edit),
            [
                "switch: ports clkb and clkc state clk as their complement, but "
                "clk states none; a clock has one complement, stated on both "
                "ports, each naming the other",
                f"{_MD1}: the switch's clock, clk, states no complement: state it "
                'on both ports, each naming the other (clock("clk", '
                "complement=...))",
            ],
        )

    def test_a_complement_stated_on_both_ports_passes(self) -> None:
        # The golden states clk's and clkb's, each naming the other; and a
        # second pair, clkc's and clkd's, stated alike.
        def golden(module: circuit_pb2.Module) -> None:
            pass

        def second_pair(module: circuit_pb2.Module) -> None:
            for port, complement in (("clkc", "clkd"), ("clkd", "clkc")):
                _clock(module, port)
                _port(module, port).complement = complement

        for edit in (golden, second_pair):
            with self.subTest(edit.__name__):
                self.assertEqual(self.problems(edit), [])


class PortGroupsTest(unittest.TestCase):
    def test_valid_groups_lookup_and_hash_sensitivity(self) -> None:
        base = _load_inverter()
        base_bytes = canonical.canonicalize(base).SerializeToString(deterministic=True)
        base_hash = canonical.module_hash(base, "inverter")

        # Ungrouped circuit stays byte- and hash-identical.
        self.assertEqual(port_groups.groups(_module(base, "inverter")), ())
        self.assertEqual(
            canonical.canonicalize(base).SerializeToString(deterministic=True),
            base_bytes,
        )
        self.assertEqual(canonical.module_hash(base, "inverter"), base_hash)

        # Adding a port group keeps validation happy, enables ordered lookup,
        # and changes canonical bytes and module hash.
        grouped = _load_inverter()
        inv = _module(grouped, "inverter")
        inv.ports[0].group = "io"
        inv.ports[1].group = "io"
        self.assertEqual(validate.problems(grouped), [])
        self.assertEqual(port_groups.names(inv.ports), ("io",))
        self.assertEqual(
            tuple(p.name for p in port_groups.lookup(inv.ports, "io")),
            (inv.ports[0].name, inv.ports[1].name),
        )
        self.assertNotEqual(
            canonical.canonicalize(grouped).SerializeToString(deterministic=True),
            base_bytes,
        )
        self.assertNotEqual(canonical.module_hash(grouped, "inverter"), base_hash)

        with self.assertRaisesRegex(
            KeyError, r"no port group 'missing' \(available port groups: 'io'\)"
        ):
            port_groups.lookup(inv.ports, "missing")

    def test_split_runs_and_invalid_names_are_refused(self) -> None:
        package = circuit_pb2.Package(
            top="bad",
            modules=[
                circuit_pb2.Module(
                    name="bad",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    ports=[
                        circuit_pb2.Port(name="a", group="g1"),
                        circuit_pb2.Port(name="b"),
                        circuit_pb2.Port(name="c", group="g1"),
                        circuit_pb2.Port(name="d", group="1bad"),
                    ],
                    cards=circuit_pb2.Cards(),
                )
            ],
        )
        self.assertEqual(
            validate.problems(package),
            [
                "bad: port group 'g1' is not contiguous",
                "bad: invalid port group name '1bad'",
            ],
        )


class DifferentialPairTest(unittest.TestCase):
    def _pair_package(
        self,
        *extra_devices: circuit_pb2.Device,
        intents_list: list[circuit_pb2.Intent],
        extra_nets: tuple[str, ...] = (),
    ) -> circuit_pb2.Package:
        m1 = _nmos("M1", "outn", "inp", "t", "vss")
        m1.mosfet.finger_width_nm = 500
        m2 = _nmos("M2", "outp", "inn", "t", "vss")
        return circuit_pb2.Package(
            top="pair",
            modules=[
                circuit_pb2.Module(
                    name="pair",
                    kind=circuit_pb2.Module.MANUFACTURABLE,
                    ports=[
                        circuit_pb2.Port(
                            name="inp",
                            direction=circuit_pb2.Port.INPUT,
                            role=circuit_pb2.Port.SIGNAL,
                        ),
                        circuit_pb2.Port(
                            name="inn",
                            direction=circuit_pb2.Port.INPUT,
                            role=circuit_pb2.Port.SIGNAL,
                        ),
                        circuit_pb2.Port(
                            name="outp",
                            direction=circuit_pb2.Port.OUTPUT,
                            role=circuit_pb2.Port.SIGNAL,
                        ),
                        circuit_pb2.Port(
                            name="outn",
                            direction=circuit_pb2.Port.OUTPUT,
                            role=circuit_pb2.Port.SIGNAL,
                        ),
                        circuit_pb2.Port(
                            name="vss",
                            direction=circuit_pb2.Port.INOUT,
                            role=circuit_pb2.Port.GROUND,
                        ),
                    ],
                    netlist=circuit_pb2.Netlist(
                        nets=["inp", "inn", "outp", "outn", "t", "vss", *extra_nets],
                        devices=[m1, m2, *extra_devices],
                        intents=intents_list,
                    ),
                )
            ],
        )

    def test_canonicalizes_and_validates_mismatched_pair(self) -> None:
        base = self._pair_package(intents_list=[])
        forward = self._pair_package(
            intents_list=[
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="M1", b="M2")
                )
            ]
        )
        reversed_dup = self._pair_package(
            intents_list=[
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="M2", b="M1")
                ),
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="M1", b="M2")
                ),
            ]
        )
        self.assertEqual(validate.problems(forward), [])
        canon = canonical.canonicalize(reversed_dup)
        self.assertEqual(validate.problems(canon), [])
        self.assertEqual(
            canon.SerializeToString(deterministic=True),
            canonical.canonicalize(forward).SerializeToString(deterministic=True),
        )
        self.assertEqual(
            circuit_intents.differential_pairs(_module(canon, "pair")),
            frozenset({("M1", "M2")}),
        )
        self.assertNotEqual(
            canonical.module_hash(forward, "pair"),
            canonical.module_hash(base, "pair"),
        )

    def test_refuses_invalid_topology_and_kindless_device(self) -> None:
        m3 = _nmos("M3", "outp", "inp", "t", "vss")
        m_rail_1 = _nmos("MR1", "outn", "inp", "vss", "vss")
        m_rail_2 = _nmos("MR2", "outp", "inn", "vss", "vss")
        package = self._pair_package(
            m3,
            m_rail_1,
            m_rail_2,
            intents_list=[
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="M1", b="M1")
                ),
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="M1", b="M3")
                ),
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="MR1", b="MR2")
                ),
            ],
        )
        found = validate.problems(package)
        self.assertIn(
            "pair: differential pair M1 and M1: a device can't be paired with itself",
            found,
        )
        self.assertIn(
            "pair: differential pair M1 and M3: both gates are on 'inp', not distinct nets",
            found,
        )
        self.assertIn(
            "pair: differential pair MR1 and MR2: their shared source, 'vss', is a supply or ground",
            found,
        )

        kindless = self._pair_package(
            circuit_pb2.Device(name="Q1"),
            intents_list=[
                circuit_pb2.Intent(
                    differential_pair=circuit_pb2.DifferentialPair(a="M1", b="Q1")
                )
            ],
        )
        with self.assertRaises(ValueError):
            validate.problems(kindless)


if __name__ == "__main__":
    unittest.main()
