"""A block of Ledare's own for the tests of the checks that read the
electromigration check's pool beside the voltage check: an inverter with a
poly resistor for its load (`loaded`), and its spec, which declares one DC
state, its input at half the supply, so that its load carries current
(`LoadedSpec`), at a use's lifetime (`loaded_spec`)."""

from __future__ import annotations

from ic.ledare import units, units_pb2
from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ic.ledare.signoff.electromigration.testing import lifetime
from ic.ledare.signoff.electromigration.testing_pb2 import Use
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec

# The load's length, so that on each PDK it carries a fraction of its
# figure: 0.3 mA in gf180mcuD's 1 um, 0.08 mA in sky130A's 0.35 um, at the
# supply.
LOAD_LENGTH_UM = 10


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def loaded(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An NMOS `p` wide, of the least length, its drain on y, which R1, a
    poly resistor of the least width, `LOAD_LENGTH_UM` long, pulls to
    vdd."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.length_nm(p), l=core.min_length_nm)
    netlist.add("MN", nmos, d="y", g="a", s="vss", b="vss")
    load = pdk.resistor_class("poly_high").resistor(l=units.um(LOAD_LENGTH_UM))
    netlist.add("R1", load, a="vdd", b="y", body="vss")


def _midway(dut: Block, condition: Condition) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("VA", parts.vsource(condition.vdd / 2), p="a", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class LoadedSpec(
    Spec[units_pb2.Length, Use],
    no_activity="the inverter held midway, biased at DC",
):
    """The loaded inverter's spec, which declares one DC state, `midway`,
    its input at half the supply."""

    @spec_lib.operating_point(typical=True)
    def midway(self, condition: Condition) -> Block:
        return _midway(self.dut, condition)


def loaded_spec(
    pdk: pdk_lib.Pdk, scales: tuple[float, ...] = (0.9, 1.0, 1.1)
) -> LoadedSpec:
    """The loaded inverter's spec, 2 um wide, at its use's lifetime at
    90 C, which both PDKs' electromigration limits cover."""
    p = units.um(2)
    return LoadedSpec(
        loaded(p, pdk), pdk, p, requirements=Use(lifetime=lifetime(90, scales))
    )
