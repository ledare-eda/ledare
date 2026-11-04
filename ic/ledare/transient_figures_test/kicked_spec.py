"""Specification of the transient figures' tests' transistor: its ports,
and an activity whose bench drives its gate `KICK_V` past the supply for
`KICKED` of each period, so that the voltage check finds its gate's
quantities past their figures at the use's highest supply for that time,
and nowhere else."""

from __future__ import annotations

from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Netlist, ground
from ic.ledare.sim.simulator import Tran
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Activity, Spec, activity, expect_true, spec
from ic.ledare.transient_figures_test.kicked_pb2 import (
    KickedParameters,
    KickedRequirements,
)

# The activity's period, how far past the supply its gate is driven, and
# for how much of each period, its edges each a hundredth of it.
PERIOD_S = 2e-9
KICK_V = 0.1
KICKED = 0.2
EDGE_S = 0.01 * PERIOD_S


class KickedSpec(
    Spec[KickedParameters, KickedRequirements],
    no_operating_point="a test block, whose gate only its activity drives",
):
    @activity
    def kicked(self, condition: Condition) -> Activity:
        """The gate driven from 0 to `KICK_V` past the condition's supply
        for `KICKED` of each period: two periods, the second measured."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, b=GROUND, g="g")
        netlist.add(
            "VG",
            parts.vsource(
                0,
                transient=parts.pulse(
                    0,
                    condition.vdd + KICK_V,
                    delay_s=PERIOD_S / 4,
                    rise_s=EDGE_S,
                    fall_s=EDGE_S,
                    width_s=KICKED * PERIOD_S - EDGE_S,
                    period_s=PERIOD_S,
                ),
            ),
            p="g",
            n=GROUND,
        )
        return Activity(
            netlist.build("testbench", [ground(GROUND)]),
            Tran(1e-12, 2 * PERIOD_S, max_step_s=5e-12),
            PERIOD_S,
        )

    @spec()
    def test_ports(self, condition: Condition) -> None:
        expect_true(self.dut.pins == ("b", "g"), "ports")
