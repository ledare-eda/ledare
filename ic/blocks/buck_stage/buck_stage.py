"""Schematic generator for a buck converter's power stage: the high-side
and low-side switches that drive its switch node, lx, into its inductor."""

from __future__ import annotations

from ic.blocks.buck_stage.buck_stage_pb2 import BuckStageParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import AgingCritical, ForwardBiased
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import ground, inp, out, schematic, supply

# In each dead time, both switches off, the inductor's current goes on
# flowing out of lx, which it pulls below vss until MN's body diode, its
# drain's junction with the substrate, carries it: designed in, as every
# buck's stage commutates so (README.md, "Forward bias"). lx never rises
# above vdd while the inductor's current flows out of it, as it does at
# the use's load current, so MP's drain is stated nothing.
_FORWARD_BIASED = ForwardBiased(
    "MN",
    "d",
    "lx falls below vss in each dead time, as the inductor's current "
    "commutates through MN's body diode",
)

# MN, at its class's least length on both PDKs, conducts the load's
# current in its linear region, and its drop is a limit of the spec: "The
# drops are from pin to pin, at most 2 % of the supply each" (README.md,
# "Spec"), so its use needs its linear-region drive current to stay as it
# is over its life, as GF180MCU's 14.1.4.1 b describes. MP is longer than
# the least on both, which the hot carrier check doesn't hold.
_AGING_CRITICAL = AgingCritical("MN")


@schematic(
    parameters=BuckStageParameters,
    ports=[inp("pg"), inp("ng"), out("lx"), supply("vdd"), ground("vss")],
    intents=[_FORWARD_BIASED, _AGING_CRITICAL],
    drawing="""
               [vdd]
                |
                s
     [pg]-----gMPb---[vdd]
                d
                *----[lx]
                d
     [ng]-----gMNb---[vss]
                s
                |
               [vss]
""",
)
def buck_stage(p: BuckStageParameters, pdk: Pdk) -> dict[str, Part]:
    # The gates are the controller's, which drives them apart, with a dead
    # time between one's turning off and the other's turning on.
    core = pdk.device_class("core")
    return {
        "MP": core.pmos_of(p.high_side),
        "MN": core.nmos_of(p.low_side),
    }
