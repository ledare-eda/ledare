# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the runner's Rust probe walk (`decode.probed`) to Python's
`ledare.sim.simulator.probed` on real blocks' fixtures (both schematic and
post-layout extracted, on both sky130A and gf180mcuD):

- every `ledare.Probe` role bound by every call in `requests.requests` (with
  every parameter message type used by the pools registered, failing on any
  unknown type);
- every internal net at every level of hierarchy, recursing through schematic
  children into any `external_spice` modules below them, including successful
  dotted internal nets (`M1.d`, `M10.d`);
- multi-level extracted SPICE hierarchy on real extracted `dac_comparator`
  (both directly as `DUT.XC.<net>` and below a schematic wrapper
  `XWRAP.DUT.XC.<net>`, including dotted internal nets like `DUT.XC.M1.d`),
  with separate non-zero coverage assertions for each category;
- named negative cases (`top_net`, `instance`, `port`, `missing_net`,
  `missing_nested`), each asserted refused by both readers on both schematic
  and extracted fixtures."""

from __future__ import annotations

import os
import re
import unittest
from pathlib import Path

from google.protobuf import symbol_database
from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.strongarm.measurements import decision_threshold_pb2
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Block
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import Probed, SimulationError
from ledare.sim.simulator import probed as py_probed
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.decode import (
    fixture_view as rust_fixture_view,
)
from ledare.spec.measurements.framework.decode import probed as rust_probed
from ledare.spec.measurements.framework.protocol import fixture_of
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

# Register every measurement parameters message used by the pools so
# `symbol_database.Default()` unpacks every call in `requests.requests`;
# an unregistered parameter type fails the test rather than being skipped.
_POOL_PARAMETER_MESSAGES = (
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

_NEGATIVE_CATEGORIES = (
    "top_net",
    "instance",
    "port",
    "missing_net",
    "missing_nested",
)


def _bound_probes(message: Message) -> list[str]:
    """Every `ledare.Probe.name` bound anywhere inside `message`."""
    found: list[str] = []
    for field, value in message.ListFields():
        if field.type != FieldDescriptor.TYPE_MESSAGE:
            continue
        if field.message_type.full_name == "ledare.Probe":
            if field.is_repeated:
                found.extend(item.name for item in value if item.name)
            elif value.name:
                found.append(value.name)
        elif field.is_repeated:
            if (
                field.message_type.has_options
                and field.message_type.GetOptions().map_entry
            ):
                for entry in value.values():
                    if isinstance(entry, Message):
                        found.extend(_bound_probes(entry))
            else:
                for item in value:
                    found.extend(_bound_probes(item))
        else:
            found.extend(_bound_probes(value))
    return found


def _call_probes_by_fixture(
    requests: protocol_pb2.Requests,
) -> tuple[dict[str, list[str]], set[str]]:
    """Every `ledare.Probe` bound by `requests.requests`, grouped by fixture,
    plus every parameter message full name unpacked. Fails on any parameter
    type missing from `symbol_database.Default()` so no bound role can be
    silently skipped."""
    db = symbol_database.Default()
    by_fixture: dict[str, list[str]] = {}
    seen_types: set[str] = set()
    for request in requests.requests:
        packed = request.parameters
        try:
            cls = db.GetSymbol(packed.type_name)
        except KeyError as error:
            raise AssertionError(
                f"unregistered parameter message {packed.type_name!r} in pool "
                "requests; import its *_py_pb2 module so no bound ledare.Probe "
                "role is skipped"
            ) from error
        seen_types.add(packed.type_name)
        params = cls()
        params.ParseFromString(packed.payload)
        probes = _bound_probes(params)
        if probes:
            by_fixture.setdefault(request.fixture, []).extend(probes)
    return (
        {fixture: list(dict.fromkeys(paths)) for fixture, paths in by_fixture.items()},
        seen_types,
    )


def _internal_paths(
    modules: dict[str, circuit_pb2.Module],
    schematics: dict[str, circuit_pb2.Package],
    module: circuit_pb2.Module,
    prefix: str,
) -> list[str]:
    """Every internal (non-port) net path inside `module` and its nested
    instances, recursing through schematic children into any `external_spice`
    module via its annotated schematic."""
    body = module.WhichOneof("body")
    if body == "external_spice":
        sch = schematics.get(module.name)
        if sch is None:
            return []
        sch_modules = {m.name: m for m in sch.modules}
        return _internal_paths(sch_modules, schematics, sch_modules[sch.top], prefix)
    if body != "netlist":
        return []
    ports = {p.name for p in module.ports}
    paths = [f"{prefix}.{net}" for net in module.netlist.nets if net not in ports]
    for inst in module.netlist.instances:
        paths.extend(
            _internal_paths(
                modules, schematics, modules[inst.module], f"{prefix}.{inst.name}"
            )
        )
    return paths


def _candidate_paths(
    fixture_msg: compile_pb2.Fixture,
) -> tuple[list[str], list[tuple[str, str]]]:
    """Probe paths to test on `fixture_msg`:
    - `internal`: every internal net of every instance (including
      `external_spice` modules reached either directly or through schematic
      children);
    - `negatives`: `(category, path)` pairs covering every named refusal
      category (`top_net`, `instance`, `port`, `missing_net`,
      `missing_nested`)."""
    package = fixture_msg.testbench
    modules = {m.name: m for m in package.modules}
    schematics = {
        a.module: a.schematic for a in fixture_msg.annotated if a.HasField("schematic")
    }
    top = modules[package.top]
    internal: list[str] = []
    negatives: list[tuple[str, str]] = []
    # Top-level nets (must be refused: not inside an instance).
    for net in top.netlist.nets[:3]:
        negatives.append(("top_net", net))
    for inst in top.netlist.instances:
        negatives.append(("instance", inst.name))
        child = modules[inst.module]
        for port in child.ports[:3]:
            negatives.append(("port", f"{inst.name}.{port.name}"))
        if child.WhichOneof("body") == "netlist":
            for nested in child.netlist.instances:
                negatives.append(("instance", f"{inst.name}.{nested.name}"))
        internal.extend(_internal_paths(modules, schematics, child, inst.name))
        negatives.append(("missing_net", f"{inst.name}.no_such_net"))
        negatives.append(("missing_nested", f"{inst.name}.X99.no_such_net"))
    return (
        list(dict.fromkeys(internal)),
        list(dict.fromkeys(negatives)),
    )


def _wrapped_extracted_fixture(
    extracted_spice: str,
    schematic_pkg: circuit_pb2.Package,
    *,
    via_schematic_wrapper: bool,
) -> compile_pb2.Fixture:
    """Wraps a real extracted block's SPICE subcircuit and schematic in a
    testbench `Fixture`, either directly (`DUT`) or below a schematic child
    (`XWRAP.DUT`)."""
    sch_top = next(m for m in schematic_pkg.modules if m.name == schematic_pkg.top)
    dut_ports = list(sch_top.ports)
    subckt_match = re.search(r"(?im)^\.subckt\s+(\S+)", extracted_spice)
    assert subckt_match is not None, "extracted SPICE missing .subckt header"
    subckt_name = subckt_match.group(1)
    dut_module = circuit_pb2.Module(
        name=subckt_name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=dut_ports,
        external_spice=circuit_pb2.ExternalSpice(
            subckt=subckt_name, spice=extracted_spice
        ),
    )
    connections = [circuit_pb2.Connection(port=p.name, net=p.name) for p in dut_ports]
    if via_schematic_wrapper:
        wrapper = circuit_pb2.Module(
            name="wrapper",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=dut_ports,
            netlist=circuit_pb2.Netlist(
                nets=[p.name for p in dut_ports],
                instances=[
                    circuit_pb2.Instance(
                        name="DUT",
                        module=dut_module.name,
                        connections=connections,
                    )
                ],
            ),
        )
        top = circuit_pb2.Module(
            name="tb_wrapped",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[p for p in dut_ports if p.role == circuit_pb2.Port.GROUND],
            netlist=circuit_pb2.Netlist(
                nets=[p.name for p in dut_ports],
                instances=[
                    circuit_pb2.Instance(
                        name="XWRAP",
                        module=wrapper.name,
                        connections=connections,
                    )
                ],
            ),
        )
        modules = [dut_module, wrapper, top]
    else:
        top = circuit_pb2.Module(
            name="tb_direct",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[p for p in dut_ports if p.role == circuit_pb2.Port.GROUND],
            netlist=circuit_pb2.Netlist(
                nets=[p.name for p in dut_ports],
                instances=[
                    circuit_pb2.Instance(
                        name="DUT",
                        module=dut_module.name,
                        connections=connections,
                    )
                ],
            ),
        )
        modules = [dut_module, top]
    return compile_pb2.Fixture(
        testbench=circuit_pb2.Package(top=top.name, modules=modules),
        annotated=[
            compile_pb2.Annotated(
                module=dut_module.name,
                schematic=schematic_pkg,
            )
        ],
    )


class ProbedParityTest(unittest.TestCase):
    def _assert_same_probe(
        self,
        label: str,
        bench: Block,
        package: circuit_pb2.Package,
        path: str,
        pdk: pdk_pb2.Pdk | None,
    ) -> Probed | None:
        py_err: Exception | None = None
        try:
            py_res = py_probed(bench, path, pdk)
        except SimulationError as error:
            py_err = error
            py_res = None

        rust_err: Exception | None = None
        try:
            rust_res = rust_probed(package, path, pdk)
        except ProtocolError as error:
            rust_err = error
            rust_res = None

        self.assertEqual(
            py_err is None,
            rust_err is None,
            f"{label} {path!r}: py={py_err!r} rust={rust_err!r}",
        )
        if py_res is not None:
            self.assertEqual(rust_res, py_res, f"{label} {path!r}")
        return py_res

    def test_rust_probed_matches_python_on_real_blocks_fixtures(self) -> None:
        located = runfiles.Create()
        assert located is not None
        raw_paths = os.environ["POOL_FIRST_FILES"].split()
        self.assertGreater(len(raw_paths), 0)

        checked_fixtures = 0
        checked_extracted_fixtures = 0
        seen_parameter_types: set[str] = set()
        matched_bound_schematic: set[str] = set()
        matched_bound_extracted: set[str] = set()
        matched_pool_schematic = 0
        matched_pool_extracted = 0
        matched_pool_dotted_schematic = 0
        matched_pool_dotted_extracted = 0
        refused_pool_schematic = {cat: 0 for cat in _NEGATIVE_CATEGORIES}
        refused_pool_extracted = {cat: 0 for cat in _NEGATIVE_CATEGORIES}
        refused_direct_extracted = {cat: 0 for cat in _NEGATIVE_CATEGORIES}
        refused_wrapped_extracted = {cat: 0 for cat in _NEGATIVE_CATEGORIES}
        pdks_by_name: dict[str, pdk_pb2.Pdk] = {}

        request_paths = [p for p in raw_paths if p.endswith("_requests.binpb")]
        inputs_by_prefix = {
            p.removesuffix("_compile_inputs.binpb"): p
            for p in raw_paths
            if p.endswith("_compile_inputs.binpb")
        }
        self.assertGreater(len(request_paths), 0)

        for rpath in request_paths:
            resolved_path = located.Rlocation(rpath)
            assert resolved_path is not None, rpath
            prefix = rpath.removesuffix("_requests.binpb")
            inputs_rpath = inputs_by_prefix[prefix]
            resolved_inputs = located.Rlocation(inputs_rpath)
            assert resolved_inputs is not None, inputs_rpath
            data = Path(resolved_path).read_bytes()
            if not data:
                continue
            requests = protocol_pb2.Requests.FromString(data)
            compile_inputs = protocol_pb2.CompileInputs.FromString(
                Path(resolved_inputs).read_bytes()
            )
            pdk = compile_inputs.pdk if compile_inputs.HasField("pdk") else None
            if pdk is not None:
                pdks_by_name[pdk.name] = pdk
            bound_by_fixture, call_types = _call_probes_by_fixture(requests)
            seen_parameter_types.update(call_types)

            for fixture_name, fixture_msg in sorted(compile_inputs.fixtures.items()):
                checked_fixtures += 1
                is_extracted = any(
                    m.WhichOneof("body") == "external_spice"
                    for m in fixture_msg.testbench.modules
                )
                if is_extracted:
                    checked_extracted_fixtures += 1
                fixture = fixture_of(fixture_msg, pdk)

                # Verify the runner's `FixtureView` on `requests.views` matches
                # both `decode.fixture_view` and the Python `Block`-backed
                # `Fixture` (nets, ground, voltage sources and bound probes).
                self.assertIn(fixture_name, requests.views, (rpath, fixture_name))
                view = requests.views[fixture_name]
                bound_probes = bound_by_fixture.get(fixture_name, [])
                self.assertEqual(
                    view.SerializeToString(deterministic=True),
                    rust_fixture_view(fixture_msg, pdk, bound_probes).SerializeToString(
                        deterministic=True
                    ),
                    (rpath, fixture_name),
                )
                top_module = fixture.testbench.module
                self.assertEqual(list(view.nets), list(top_module.netlist.nets))
                (ground_port,) = [
                    port.name
                    for port in top_module.ports
                    if port.role == circuit_pb2.Port.GROUND
                ]
                self.assertEqual(view.ground, ground_port)
                expected_sources = [
                    (
                        d.name,
                        d.voltage_source.p,
                        d.voltage_source.n,
                        d.voltage_source.value.SerializeToString(deterministic=True),
                    )
                    for d in top_module.netlist.devices
                    if d.WhichOneof("kind") == "voltage_source"
                ]
                actual_sources = [
                    (
                        s.name,
                        s.p,
                        s.n,
                        s.value.SerializeToString(deterministic=True),
                    )
                    for s in view.sources
                ]
                self.assertEqual(
                    actual_sources, expected_sources, (rpath, fixture_name)
                )
                expected_probes = sorted(
                    (
                        path,
                        list(py_probed(fixture.testbench, path, pdk).inside),
                        py_probed(fixture.testbench, path, pdk).net,
                    )
                    for path in bound_probes
                )
                self.assertEqual(
                    [(p.path, list(p.inside), p.net) for p in view.probes],
                    expected_probes,
                    (rpath, fixture_name),
                )

                # First walk every `ledare.Probe` role actually bound by calls.
                for path in bound_probes:
                    py_res = self._assert_same_probe(
                        f"{rpath} {fixture_name} [bound]",
                        fixture.testbench,
                        fixture_msg.testbench,
                        path,
                        pdk,
                    )
                    self.assertIsNotNone(
                        py_res, f"bound probe failed: {rpath} {fixture_name} {path!r}"
                    )
                    if is_extracted:
                        matched_bound_extracted.add(path)
                    else:
                        matched_bound_schematic.add(path)

                internal_paths, negative_paths = _candidate_paths(fixture_msg)
                self.assertGreater(len(internal_paths), 0, (rpath, fixture_name))
                self.assertGreater(len(negative_paths), 0, (rpath, fixture_name))
                for path in internal_paths:
                    py_res = self._assert_same_probe(
                        f"{rpath} {fixture_name}",
                        fixture.testbench,
                        fixture_msg.testbench,
                        path,
                        pdk,
                    )
                    if py_res is not None:
                        if is_extracted:
                            matched_pool_extracted += 1
                            if "." in py_res.net:
                                matched_pool_dotted_extracted += 1
                        else:
                            matched_pool_schematic += 1
                            if "." in py_res.net:
                                matched_pool_dotted_schematic += 1
                for category, path in negative_paths:
                    py_res = self._assert_same_probe(
                        f"{rpath} {fixture_name} [{category}]",
                        fixture.testbench,
                        fixture_msg.testbench,
                        path,
                        pdk,
                    )
                    self.assertIsNone(
                        py_res,
                        f"{rpath} {fixture_name}: negative {category} {path!r} "
                        f"unexpectedly succeeded: {py_res!r}",
                    )
                    if is_extracted:
                        refused_pool_extracted[category] += 1
                    else:
                        refused_pool_schematic[category] += 1

        # Real multi-level extracted block (`dac_comparator`, which places
        # StrongARM `XC` and CDACs `XP`/`XN`) on both PDKs, placed both
        # directly as `DUT` (`DUT.XC.<net>`) and below a schematic child
        # (`XWRAP.DUT.XC.<net>`). Direct and wrapped categories keep disjoint
        # counters per PDK so neither can mask the other.
        direct_multilevel_extracted = {"sky130A": 0, "gf180mcuD": 0}
        direct_dotted_extracted = {"sky130A": 0, "gf180mcuD": 0}
        wrapped_multilevel_extracted = {"sky130A": 0, "gf180mcuD": 0}
        wrapped_dotted_extracted = {"sky130A": 0, "gf180mcuD": 0}

        for pdk_name in ("sky130A", "gf180mcuD"):
            spice_rpath = os.environ[f"DAC_COMPARATOR_{pdk_name.upper()}_SPICE"]
            sch_rpath = os.environ[f"DAC_COMPARATOR_{pdk_name.upper()}_SCHEMATIC"]
            spice_path = located.Rlocation(spice_rpath)
            sch_path = located.Rlocation(sch_rpath)
            assert spice_path is not None and sch_path is not None
            spice_text = Path(spice_path).read_text(encoding="utf-8")
            schematic_pkg = circuit_pb2.Package.FromString(Path(sch_path).read_bytes())
            pdk = pdks_by_name[pdk_name]

            for via_wrapper in (False, True):
                fixture_msg = _wrapped_extracted_fixture(
                    spice_text, schematic_pkg, via_schematic_wrapper=via_wrapper
                )
                fixture = fixture_of(fixture_msg, pdk)
                internal_paths, negative_paths = _candidate_paths(fixture_msg)
                self.assertGreater(len(internal_paths), 0, (pdk_name, via_wrapper))
                self.assertGreater(len(negative_paths), 0, (pdk_name, via_wrapper))
                for path in internal_paths:
                    py_res = self._assert_same_probe(
                        f"dac_comparator:{pdk_name}:wrapper={via_wrapper}",
                        fixture.testbench,
                        fixture_msg.testbench,
                        path,
                        pdk,
                    )
                    if py_res is None:
                        continue
                    if via_wrapper:
                        if len(py_res.inside) >= 3:
                            wrapped_multilevel_extracted[pdk_name] += 1
                            if "." in py_res.net:
                                wrapped_dotted_extracted[pdk_name] += 1
                    elif len(py_res.inside) >= 2:
                        direct_multilevel_extracted[pdk_name] += 1
                        if "." in py_res.net:
                            direct_dotted_extracted[pdk_name] += 1
                for category, path in negative_paths:
                    py_res = self._assert_same_probe(
                        f"dac_comparator:{pdk_name}:wrapper={via_wrapper} [{category}]",
                        fixture.testbench,
                        fixture_msg.testbench,
                        path,
                        pdk,
                    )
                    self.assertIsNone(
                        py_res,
                        f"dac_comparator:{pdk_name}:wrapper={via_wrapper}: "
                        f"negative {category} {path!r} unexpectedly succeeded: "
                        f"{py_res!r}",
                    )
                    if via_wrapper:
                        refused_wrapped_extracted[category] += 1
                    else:
                        refused_direct_extracted[category] += 1

        self.assertGreater(checked_fixtures, 0)
        self.assertGreater(checked_extracted_fixtures, 0)
        expected_parameter_types = {
            msg.DESCRIPTOR.full_name
            for msg in _POOL_PARAMETER_MESSAGES
            if msg.DESCRIPTOR is not None
        }
        self.assertEqual(len(expected_parameter_types), len(_POOL_PARAMETER_MESSAGES))
        self.assertEqual(seen_parameter_types, expected_parameter_types)
        self.assertTrue(
            {"DUT.tail", "DUT.ref", "DUT.fn", "DUT.fp"}.issubset(
                matched_bound_schematic
            ),
            matched_bound_schematic,
        )
        self.assertTrue(
            {"DUT.tail", "DUT.ref", "DUT.fn", "DUT.fp"}.issubset(
                matched_bound_extracted
            ),
            matched_bound_extracted,
        )
        self.assertGreater(matched_pool_schematic, 0)
        self.assertGreater(matched_pool_extracted, 0)
        self.assertGreater(matched_pool_dotted_schematic, 0)
        self.assertGreater(matched_pool_dotted_extracted, 0)
        for pdk_name in ("sky130A", "gf180mcuD"):
            self.assertGreater(direct_multilevel_extracted[pdk_name], 0, pdk_name)
            self.assertGreater(direct_dotted_extracted[pdk_name], 0, pdk_name)
            self.assertGreater(wrapped_multilevel_extracted[pdk_name], 0, pdk_name)
            self.assertGreater(wrapped_dotted_extracted[pdk_name], 0, pdk_name)
        for category in _NEGATIVE_CATEGORIES:
            self.assertGreater(
                refused_pool_schematic[category], 0, f"pool schematic {category}"
            )
            self.assertGreater(
                refused_pool_extracted[category], 0, f"pool extracted {category}"
            )
            self.assertGreater(
                refused_direct_extracted[category], 0, f"direct extracted {category}"
            )
            self.assertGreater(
                refused_wrapped_extracted[category], 0, f"wrapped extracted {category}"
            )


if __name__ == "__main__":
    unittest.main()
