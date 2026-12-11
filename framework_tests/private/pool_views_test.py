# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The views of real blocks' pools and the runner's probe walk
(`decode.probed`) on their fixtures and on a real extraction, held to what
ledare/sim/simulator.py's walk answered on main (`716cb8b5c`), recorded
there before step 8 of proposals/done/measurement_api.md deleted it:

- each fixture's `FixtureView` in the first round's `Requests.views` of nine
  real pools, schematic and post-layout, on sky130A and gf180mcuD, whole,
  against one built here of the fixture's testbench: its top module's nets,
  its ground port, its voltage sources in their order with their
  `SourceValue`s (pulsed clocks, piecewise-linear inputs and AC stimuli
  among them), and the probes that the pool's calls bind on it, found here
  in the calls' parameters, each where the Python walk found it;
- the walk inside each fixture's instances, and inside dac_comparator's
  generated extraction on both PDKs, placed directly (`DUT`) and below a
  schematic wrapper (`XWRAP/DUT`): each net inside, by its schematic's
  names, at each level, where the Python walk found it and by ngspice's
  name of it; and the refusals of a top net, an instance, a port, a missing
  net and a missing nested instance, in the Python walk's words, of paths
  that a slash joins since proposals/done/looks.md, step 1."""

from __future__ import annotations

import os
import unittest
from collections.abc import Iterator
from pathlib import Path

from google.protobuf import symbol_database
from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.strongarm.measurements import decision_threshold_pb2
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import extracted
from ledare.sim.compile import compile_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.decode import Probed, probed
from ledare.spec.measurements.library import (
    comparator_cycles_pb2,
    comparator_offset_pb2,
    differential_low_pass_response_pb2,
    energy_per_cycle_pb2,
    input_recovery_pb2,
    logic_transfer_pb2,
    operating_point_pb2,
    propagation_delay_pb2,
    regeneration_offset_pb2,
    swept_offset_pb2,
)
from ledare.spec.measurements.protocol import ProtocolError

# Every parameters message of the pools' calls, registered so that
# `symbol_database.Default()` unpacks each call: an unregistered one fails
# the test rather than hiding the probes that it binds.
_PARAMETER_MESSAGES = (
    decision_threshold_pb2.DecisionThresholdParameters,
    comparator_cycles_pb2.ComparatorCyclesParameters,
    comparator_offset_pb2.ComparatorOffsetParameters,
    differential_low_pass_response_pb2.DifferentialLowPassResponseParameters,
    energy_per_cycle_pb2.EnergyPerCycleParameters,
    input_recovery_pb2.InputRecoveryParameters,
    logic_transfer_pb2.LogicTransferParameters,
    operating_point_pb2.OperatingPointParameters,
    propagation_delay_pb2.PropagationDelayParameters,
    regeneration_offset_pb2.RegenerationOffsetParameters,
    swept_offset_pb2.SweptOffsetParameters,
)

# The probes that each block's pools bind, and where the Python walk found
# each: the instances that hold it, and its net there.
_BOUND: dict[str, dict[str, tuple[tuple[str, ...], str]]] = {
    "buffer": {},
    "double_tail": {"DUT/fn": (("DUT",), "fn"), "DUT/fp": (("DUT",), "fp")},
    "resistor_preamp": {
        "DUT/ref": (("DUT",), "ref"),
        "DUT/tail": (("DUT",), "tail"),
    },
    "strongarm": {},
}

# The Python walk's words of each refusal.
_OUTSIDE = (
    "probe '{path}' is not inside an instance; the testbench's own nets are "
    "always saved"
)
_INSTANCE = "probe '{path}' is an instance, not a net"
_PORT = (
    "probe '{path}': '{name}' is a port of {module}; probe the net that it is "
    "connected to"
)
# Of a module of cards, such as an extraction.
_NO_NET = "probe '{path}': {module} has no net '{name}'"
# Of a schematic's module, of a path's last part, and of an instance before
# it.
_NO_INSTANCE_OR_NET = (
    "probe '{path}': {module} has no instance '{name}' or net '{name}'"
)
_NO_INSTANCE = "probe '{path}': {module} has no instance '{first}'"

# Each net inside dac_comparator's extraction that its schematic names, as
# the Python walk answered of it, placed directly and below a wrapper.
_DAC_COMPARATOR_NETS = {
    "DUT": {
        "DUT/XC/M1.d": Probed(("DUT", "XC"), "M1.d", "v(xDUT.XXC.M1.d)"),
        "DUT/XC/M10.d": Probed(("DUT", "XC"), "M10.d", "v(xDUT.XXC.M10.d)"),
        "DUT/XC/tail": Probed(("DUT", "XC"), "tail", "v(xDUT.XXC.tail)"),
    },
    "XWRAP/DUT": {
        "XWRAP/DUT/XC/M1.d": Probed(
            ("XWRAP", "DUT", "XC"), "M1.d", "v(xXWRAP.xDUT.XXC.M1.d)"
        ),
        "XWRAP/DUT/XC/M10.d": Probed(
            ("XWRAP", "DUT", "XC"), "M10.d", "v(xXWRAP.xDUT.XXC.M10.d)"
        ),
        "XWRAP/DUT/XC/tail": Probed(
            ("XWRAP", "DUT", "XC"), "tail", "v(xXWRAP.xDUT.XXC.tail)"
        ),
    },
}

# What else the Python walk refused inside dac_comparator's extraction, all
# with `_NO_NET`'s words: an instance of its schematic, a net of a placed
# block's by its schematic's name without ngspice's, a port of one, a
# device, a net below a net, and a name in another case.
_DAC_COMPARATOR_NO_NET = (
    "XC",
    "XP",
    "XC/no_such_net",
    "XC/X99/no_such_net",
    "XC/inp",
    "XC/M1",
    "XC/tail/no_such_net",
    "xc/tail",
)


def _located(path: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    located = found.Rlocation(path)
    assert located is not None, path
    return Path(located)


def _bound_probes(message: Message) -> list[str]:
    """Every `ledare.Probe`'s name bound anywhere in `message`."""
    found: list[str] = []
    for field, value in message.ListFields():
        if field.type != FieldDescriptor.TYPE_MESSAGE:
            continue
        if field.message_type.full_name == "ledare.Probe":
            items = value if field.is_repeated else [value]
            found.extend(item.name for item in items if item.name)
        elif field.message_type.GetOptions().map_entry:
            for entry in value.values():
                if isinstance(entry, Message):
                    found.extend(_bound_probes(entry))
        elif field.is_repeated:
            for item in value:
                found.extend(_bound_probes(item))
        else:
            found.extend(_bound_probes(value))
    return found


def _bound_by_fixture(
    requests: protocol_pb2.Requests, seen: set[str]
) -> dict[str, list[str]]:
    """The probes that `requests`' calls bind, by fixture, adding each
    call's parameters message's name to `seen`."""
    database = symbol_database.Default()
    found: dict[str, list[str]] = {}
    for request in requests.requests:
        try:
            parameters = database.GetSymbol(request.parameters.type_name)()
        except KeyError as error:
            raise AssertionError(
                f"unregistered parameters {request.parameters.type_name!r}: "
                "add it to _PARAMETER_MESSAGES"
            ) from error
        seen.add(request.parameters.type_name)
        parameters.ParseFromString(request.parameters.payload)
        found.setdefault(request.fixture, []).extend(_bound_probes(parameters))
    return found


def _expected_view(
    fixture: compile_pb2.Fixture,
    bound: list[str],
    where: dict[str, tuple[tuple[str, ...], str]],
) -> protocol_pb2.FixtureView:
    """The view of `fixture` with the probes `bound`, built of its
    testbench, each probe where `where` says."""
    package = fixture.testbench
    (top,) = [m for m in package.modules if m.name == package.top]
    (ground,) = [p.name for p in top.ports if p.role == circuit_pb2.Port.GROUND]
    return protocol_pb2.FixtureView(
        nets=list(top.netlist.nets),
        ground=ground,
        sources=[
            protocol_pb2.Source(
                name=device.name,
                p=device.voltage_source.p,
                n=device.voltage_source.n,
                value=device.voltage_source.value,
            )
            for device in top.netlist.devices
            if device.WhichOneof("kind") == "voltage_source"
        ],
        probes=[
            protocol_pb2.Probe(path=path, inside=where[path][0], net=where[path][1])
            for path in sorted(set(bound))
        ],
    )


def _nets_inside(
    modules: dict[str, circuit_pb2.Module],
    schematics: dict[str, circuit_pb2.Package],
    module: circuit_pb2.Module,
    inside: list[str],
    names: list[str],
    in_spice: bool = False,
) -> Iterator[tuple[str, Probed]]:
    """Each net inside `module`, an instance at `inside` that ngspice names
    `names`, by its schematic's names, and the walk's answer of it: through
    a module of cards, by the schematic that annotates it, inside which
    ngspice names an instance `X<name>`, not `x<name>`."""
    if module.WhichOneof("body") == "cards":
        schematic = schematics[module.name]
        own = {m.name: m for m in schematic.modules}
        yield from _nets_inside(
            own, schematics, own[schematic.top], inside, names, in_spice=True
        )
        return
    ports = {port.name for port in module.ports}
    for net in module.netlist.nets:
        if net not in ports:
            vector = f"v({'.'.join([*names, net])})"
            yield "/".join([*inside, net]), Probed(tuple(inside), net, vector)
    for instance in module.netlist.instances:
        yield from _nets_inside(
            modules,
            schematics,
            modules[instance.module],
            [*inside, instance.name],
            [*names, ("X" if in_spice else "x") + instance.name],
            in_spice,
        )


def _walks(fixture: compile_pb2.Fixture) -> dict[str, Probed | str]:
    """What the walk answers inside `fixture`'s instances, as the Python walk
    did: each net inside and where it is; and, in its words, refusals of a
    top net, of each instance, of a placed module's ports, and of a missing
    net and a missing nested instance in it."""
    package = fixture.testbench
    modules = {m.name: m for m in package.modules}
    schematics = {a.module: a.schematic for a in fixture.annotated}
    top = modules[package.top]
    walks: dict[str, Probed | str] = {}
    for net in top.netlist.nets[:3]:
        walks[net] = _OUTSIDE.format(path=net)
    for instance in top.netlist.instances:
        child = modules[instance.module]
        walks.update(
            _nets_inside(
                modules, schematics, child, [instance.name], [f"x{instance.name}"]
            )
        )
        walks[instance.name] = _INSTANCE.format(path=instance.name)
        for port in child.ports[:3]:
            path = f"{instance.name}/{port.name}"
            walks[path] = _PORT.format(path=path, name=port.name, module=child.name)
        in_spice = child.WhichOneof("body") == "cards"
        if not in_spice:
            for nested in child.netlist.instances:
                path = f"{instance.name}/{nested.name}"
                walks[path] = _INSTANCE.format(path=path)
        for name in ("no_such_net", "X99/no_such_net"):
            path = f"{instance.name}/{name}"
            first, *rest = name.split("/")
            walks[path] = (
                _NO_NET.format(path=path, module=child.name, name=name)
                if in_spice
                else (_NO_INSTANCE if rest else _NO_INSTANCE_OR_NET).format(
                    path=path, module=child.name, first=first, name=name
                )
            )
    return walks


def _dac_comparator(
    extraction: extraction_pb2.Extraction,
    schematic: circuit_pb2.Package,
    *,
    wrapped: bool,
) -> compile_pb2.Fixture:
    """A testbench of dac_comparator's extraction's typed result
    `extraction`, a module of its cards named as its subcircuit, annotated
    by its `schematic`: placed as `DUT`, or as `DUT` inside a schematic
    `XWRAP`."""
    (top,) = [m for m in schematic.modules if m.name == schematic.top]
    dut = circuit_pb2.Module(
        name=extraction.subcircuit,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=list(top.ports),
        cards=extracted.cards_of(extraction),
    )
    nets = [port.name for port in top.ports]
    connections = [circuit_pb2.Connection(port=net, net=net) for net in nets]

    def holding(
        name: str, ports: list[circuit_pb2.Port], instance: str, of: str
    ) -> circuit_pb2.Module:
        return circuit_pb2.Module(
            name=name,
            kind=circuit_pb2.Module.TESTBENCH,
            ports=ports,
            netlist=circuit_pb2.Netlist(
                nets=nets,
                instances=[
                    circuit_pb2.Instance(
                        name=instance, module=of, connections=connections
                    )
                ],
            ),
        )

    grounds = [port for port in top.ports if port.role == circuit_pb2.Port.GROUND]
    if wrapped:
        modules = [
            dut,
            holding("wrapper", list(top.ports), "DUT", dut.name),
            holding("tb_wrapped", grounds, "XWRAP", "wrapper"),
        ]
    else:
        modules = [dut, holding("tb_direct", grounds, "DUT", dut.name)]
    return compile_pb2.Fixture(
        testbench=circuit_pb2.Package(top=modules[-1].name, modules=modules),
        annotated=[compile_pb2.Annotated(module=dut.name, schematic=schematic)],
    )


class PoolViewsTest(unittest.TestCase):
    def _assert_walks(
        self,
        package: circuit_pb2.Package,
        walks: dict[str, Probed | str],
        label: str,
    ) -> None:
        for path, want in walks.items():
            with self.subTest(label=label, path=path):
                if isinstance(want, Probed):
                    self.assertEqual(probed(package, path), want)
                    continue
                with self.assertRaises(ProtocolError) as raised:
                    probed(package, path)
                self.assertEqual(str(raised.exception), want)

    def test_views_and_walks_of_real_pools(self) -> None:
        files = os.environ["POOL_FIRST_FILES"].split()
        requests_files = sorted(f for f in files if f.endswith("_requests.binpb"))
        self.assertEqual(len(requests_files), 31)
        seen: set[str] = set()
        bound_by_block: dict[str, set[str]] = {block: set() for block in _BOUND}
        pdks: set[str] = set()
        values: set[str] = set()
        dotted: set[bool] = set()
        for name in requests_files:
            requests = protocol_pb2.Requests.FromString(_located(name).read_bytes())
            inputs = protocol_pb2.CompileInputs.FromString(
                _located(
                    name.removesuffix("_requests.binpb") + "_compile_inputs.binpb"
                ).read_bytes()
            )
            block = name.split("/blocks/")[1].split("/")[0]
            # The process, of the pool's path, as the compile inputs hold no
            # PDK since step 6 (`CompileInputs.pdk`, reserved).
            pdks.update(pdk for pdk in ("gf180mcuD", "sky130A") if f"_{pdk}_" in name)
            bound = _bound_by_fixture(requests, seen)
            self.assertEqual(set(requests.views), set(inputs.fixtures), name)
            for fixture_name, fixture in sorted(inputs.fixtures.items()):
                label = f"{name} {fixture_name}"
                paths = bound.get(fixture_name, [])
                bound_by_block[block].update(paths)
                self.assertEqual(
                    requests.views[fixture_name].SerializeToString(deterministic=True),
                    _expected_view(fixture, paths, _BOUND[block]).SerializeToString(
                        deterministic=True
                    ),
                    label,
                )
                for source in requests.views[fixture_name].sources:
                    values.add(source.value.WhichOneof("transient") or "")
                    if source.value.ac_magnitude:
                        values.add("ac")
                walks = _walks(fixture)
                in_spice = any(m.HasField("cards") for m in fixture.testbench.modules)
                dotted.update(
                    in_spice
                    for want in walks.values()
                    if isinstance(want, Probed) and "." in want.net
                )
                for path in paths:
                    self.assertEqual(
                        walks[path],
                        Probed(*_BOUND[block][path], f"v(x{path.replace('/', '.')})"),
                    )
                self._assert_walks(fixture.testbench, walks, label)
        registered: set[str] = set()
        for message in _PARAMETER_MESSAGES:
            assert message.DESCRIPTOR is not None
            registered.add(message.DESCRIPTOR.full_name)
        self.assertEqual(seen, registered)
        self.assertEqual(
            bound_by_block, {block: set(where) for block, where in _BOUND.items()}
        )
        self.assertEqual(pdks, {"gf180mcuD", "sky130A"})
        self.assertTrue({"pulse", "pwl", "ac"} <= values, values)
        # A dotted net, `M1.d`, inside a schematic and inside an extraction.
        self.assertEqual(dotted, {False, True})

    def test_walks_inside_dac_comparators_extractions(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            prefix = f"DAC_COMPARATOR_{pdk_name.upper()}"
            extraction = extraction_pb2.Extraction.FromString(
                _located(os.environ[f"{prefix}_EXTRACTION"]).read_bytes()
            )
            schematic = circuit_pb2.Package.FromString(
                _located(os.environ[f"{prefix}_SCHEMATIC"]).read_bytes()
            )
            for wrapped in (False, True):
                fixture = _dac_comparator(extraction, schematic, wrapped=wrapped)
                at = "XWRAP/DUT" if wrapped else "DUT"
                module = fixture.testbench.modules[0].name
                walks = _walks(fixture)
                # Its schematic names three nets inside: `walks` holds them
                # where its schematic says, as the Python walk answered.
                self.assertEqual(
                    {
                        path: want
                        for path, want in walks.items()
                        if isinstance(want, Probed)
                    },
                    _DAC_COMPARATOR_NETS[at],
                )
                walks.update(
                    {
                        f"{at}/{name}": _NO_NET.format(
                            path=f"{at}/{name}", module=module, name=name
                        )
                        for name in (
                            "no_such_net",
                            "X99/no_such_net",
                            *_DAC_COMPARATOR_NO_NET,
                        )
                    }
                )
                walks[f"{at}/topp"] = _PORT.format(
                    path=f"{at}/topp", name="topp", module=module
                )
                self._assert_walks(
                    fixture.testbench, walks, f"dac_comparator {pdk_name} {at}"
                )


if __name__ == "__main__":
    unittest.main()
