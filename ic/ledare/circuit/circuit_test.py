"""Tests for canonical form, hashing and validation of circuits."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Sequence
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
            "inverter: matched group MN/MP has no intents",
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
                    f"inverter: matched group MN/MN2 has unknown geometric intent {value}",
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
            "inverter: matched group MN/R1 has members of 2 kinds: MN a MOSFET, R1 a "
            "PDK resistor; a group's members are of one kind, or instances of one "
            "module",
        )

        def sources(package: circuit_pb2.Package) -> None:
            self._group(package, "inverter_tb", "VDD", "VIN")

        self.assert_problem(
            sources,
            "inverter_tb: matched group VDD/VIN: VDD is a voltage source; a group's "
            "members are MOSFETs, PDK resistors, PDK capacitors or instances",
        )

    def test_match_group_of_one_unit(self) -> None:
        def widths(package: circuit_pb2.Package) -> None:
            self._wider(package)
            self._group(package, "inverter", "MN", "MW")

        self.assert_problem(
            widths,
            "inverter: matched group MN/MW isn't made of one unit: finger width "
            "420 nm (MN) and 840 nm (MW)",
        )

        def polarities(package: circuit_pb2.Package) -> None:
            self._group(package, "inverter", "MN", "MP")

        self.assert_problem(
            polarities,
            "inverter: matched group MN/MP isn't made of one unit: polarity NMOS (MN) "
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
            "inverter: matched group R1/R2 isn't made of one unit: cell "
            "sky130_fd_pr__res_high_po_0p35 (R1) and sky130_fd_pr__res_high_po_0p69 "
            "(R2); width 350 nm (R1) and 690 nm (R2)",
        )

        def capacitors(package: circuit_pb2.Package) -> None:
            self._capacitor(package, "C1", 10000)
            self._capacitor(package, "C2", 20000)
            self._group(package, "inverter", "C1", "C2")

        self.assert_problem(
            capacitors,
            "inverter: matched group C1/C2 isn't made of one unit: length "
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
            "inverter_tb: matched group dut/dut2 has members of 2 kinds: dut an "
            "instance of inverter, dut2 an instance of buffer; a group's members "
            "are of one kind, or instances of one module",
        )

        def device(package: circuit_pb2.Package) -> None:
            self._resistor(package, "inverter_tb", "R1")
            self._group(package, "inverter_tb", "dut", "R1")

        self.assert_problem(
            device,
            "inverter_tb: matched group dut/R1 has members of 2 kinds: dut an "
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
            "inverter: two matched groups have the members MW/MN; normalize their intents first",
        )

    def test_match_group_names_its_members_once(self) -> None:
        def mutate(package: circuit_pb2.Package) -> None:
            self._group(package, "inverter", "MN", "MN")

        self.assert_problem(
            mutate, "inverter: matched group MN/MN names MN more than once"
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
        """A module of SPICE text joins all of its ports: M1's gate, which
        only X1's p reaches, passes where X1's q reaches a port, though
        what X1 holds may join p to nothing; with p alone, it floats."""

        def problems(ports: list[str]) -> list[str]:
            package = _load_inverter()
            package.modules.add(
                name="extracted",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=[circuit_pb2.Port(name=port) for port in ports],
                external_spice=circuit_pb2.ExternalSpice(subckt="extracted"),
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


if __name__ == "__main__":
    unittest.main()
