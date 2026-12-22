# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block of Ledare's own for the tests of the checks that read the
electromigration check's pool beside the voltage check: an inverter with a
poly resistor for its load (`loaded`), and its spec, of data, which
declares one DC state, its input at half the supply, so that its load
carries current (`LoadedSpec`), at a use's lifetime (`loaded_spec`), and
that state's testbench as Python draws it (`_midway`), which the spec of
data's is held to (ledare/spec/data_spec_test.py). It holds no test's
verdict, as the electromigration check's testing.py does, so that a
fixtures' generator, an action's program, may build it
(signoff/resistor_currents/resistor_currents_fixtures.py)."""

from __future__ import annotations

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import Lifetime
from ledare.pdk import pdk as pdk_lib
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_specs import fixture_specs
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

# The load's length, so that on each PDK it carries a fraction of its
# figure: 0.3 mA in gf180mcuD's 1 um, 0.08 mA in sky130A's 0.35 um, at the
# supply.
LOAD_LENGTH_UM = 10


@schematic_script(parameters=units_pb2.Length)
def loaded(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An NMOS `p` wide, of the least length, its drain on y, which R1, a
    poly resistor of the least width, `LOAD_LENGTH_UM` long, pulls to
    vdd."""
    width = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {width}, l = {length})
        resistor("R1", "poly_high", a = net("vdd"), b = net("y"), body = net("vss"), l = {LOAD_LENGTH_UM * 1000})
    """


def _midway(dut: Block, condition: Condition) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(condition.vdd / 2), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


# The loaded inverter's spec, of data (ledare/signoff/fixture_specs), which
# declares one DC state, `midway`, its input at half the supply, as
# `_midway` holds it: the inverter's own (inverter_biased.spec), which
# states the same of any block of its ports.
LoadedSpec = fixture_specs.spec_class("inverter_biased")


def loaded_spec(
    pdk: pdk_lib.Pdk, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> Spec[units_pb2.Length, Use]:
    """The loaded inverter's spec, 2 um wide, at its use's lifetime at
    90 C, which both PDKs' electromigration limits cover, and its supplies
    at `scales` of nominal, as the electromigration check's testing.py's
    `lifetime` states one."""
    p = units.um(2)
    lifetime = Lifetime(supply_scales=scales)
    lifetime.temperature.value = 90
    lifetime.temperature.unit = "degC"
    return LoadedSpec(loaded(p, pdk), pdk, p, requirements=Use(lifetime=lifetime))
