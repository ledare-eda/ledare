"""Schematic generator for a folded-cascode OTA.

A PMOS input pair M1/M2 with a PMOS tail M0 folds into the NMOS current
sinks M3/M4 at f1 and f2; NMOS cascodes M5/M6 carry the rest of the sinks'
current up to a PMOS wide-swing cascode current mirror (cascodes M7/M8 over
the mirror M9/M10), whose diode side is x, the gate of M9 and M10, so that
the output is single-ended. `out` rises when `inp` rises above `inn`. The
input pair's bulk is its source, `tail`, so its well is on a net of its own.

The bias voltages come from the current fed into `ibias`, through the NMOS
diode MB1, whose gate is the sinks': MB2 mirrors it into the PMOS diode MB3
(`bp`, the tail's gate), MB4 mirrors that into the NMOS cascodes' bias, and
MB6 mirrors MB1 into the PMOS cascodes' bias. Each cascode bias is a diode
at the cascodes' current density (MB5, `bnc`; MB7, `bpc`) over a transistor
with its gate on the same net (MB8, MB9), which works in its linear region
and sets how far the sinks' drains (or the mirror's) are from their supply:
as it scales with the diode's overdrive, it follows the sinks' saturation
voltage over corners and temperatures better than a single diode would.

The mirror's diode is on one side, so the circuit isn't symmetric, but the
input pair, the sinks, the cascodes and the mirror are mirrored pairs, which
the layout mirrors: `inp` and `inn`, `f1` and `f2`, and `p1` and `p2` are
each other's mirror images, and the tail, the bias nets and the supplies
their own; `x` and `out` have none, as the mirror's gates map `x` to itself
and its drains to `out`.
"""

from __future__ import annotations

from ic.blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.pdk.pdk import DeviceClass, Pdk
from ic.ledare.schematic.intents import (
    Mirrored,
    ParasiticSymmetry,
    minimal_match,
    moderate_match,
    precise_match,
)
from ic.ledare.schematic.parts import Mosfet, Part
from ic.ledare.schematic.schematic import bias, ground, inp, out, schematic, supply


def _copies(core: DeviceClass, size: MosfetSize, ratio: int, pmos: bool) -> Mosfet:
    """`ratio` copies of a transistor of `size`, its fingers alike."""
    make = core.pmos if pmos else core.nmos
    return make(
        w=size.w, l=size.l, fingers=size.fingers, multiplier=size.multiplier * ratio
    )


@schematic(
    parameters=FoldedCascodeParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        out("out"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing="""
                            [vdd]
                              |
                              s
                   [bp]----gM0b----[vdd]
                              d
                              |
                *----------[tail]----------*
                |                          |
                s                          s
     [inp]----gM1b---[tail]      [tail]---bM2g----[inn]
                d                          d
                |                          |
              [f1]                       [f2]


              [vdd]                      [vdd]
                |                          |
                s                          s
       [x]----gM9b---[vdd]       [vdd]---bM10g----[x]
                d                          d
                |                          |
              [p1]                       [p2]
                |                          |
                s                          s
     [bpc]----gM7b---[vdd]       [vdd]---bM8g----[bpc]
                d                          d
                |                          |
                *-----[x]          [out]---*
                |                          |
                d                          d
     [bnc]----gM5b---[vss]       [vss]---bM6g----[bnc]
                s                          s
                |                          |
              [f1]                       [f2]
                |                          |
                d                          d
   [ibias]----gM3b---[vss]       [vss]---bM4g----[ibias]
                s                          s
                |                          |
              [vss]                      [vss]


              [vdd]                      [vdd]                    [vdd]
                |                          |                        |
                s                          s                        s
      [bp]----gMB3b---[vdd]     [bp]----gMB4b---[vdd]    [bpc]----gMB9b---[vdd]
                d                          d                        d
                |                          |                        |
              [bp]                       [bnc]                    [pb]
                |                          |                        |
                d                          d                        s
   [ibias]----gMB2b---[vss]    [bnc]----gMB5b---[vss]    [bpc]----gMB7b---[vdd]
                s                          s                        d
                |                          |                        |
              [vss]                      [nb]                     [bpc]
                                           |                        |
                                           d                        d
             [ibias]           [bnc]----gMB8b---[vss]  [ibias]----gMB6b---[vss]
                |                          s                        s
                d                          |                        |
   [ibias]----gMB1b---[vss]              [vss]                    [vss]
                s
                |
              [vss]
""",
    # The input pair, the sinks and the mirror precise, as the offset is
    # theirs; the mirrors that set the sinks' current against the tail's
    # moderate: the sinks with their diode, and the tail's, which copies
    # the diode's current (MB2) into its own (MB3); the cascodes and their
    # bias mirrors minimal, as their mismatch hardly counts (see README.md,
    # "Matching").
    intents=[
        Mirrored(("M1", "M2")),
        Mirrored(("M3", "M4")),
        Mirrored(("M5", "M6")),
        Mirrored(("M7", "M8")),
        Mirrored(("M9", "M10")),
        ParasiticSymmetry(),
        *precise_match(("M1", "M2")),
        *precise_match(("M3", "M4")),
        *precise_match(("M9", "M10")),
        *moderate_match(("MB1", "M3", "M4")),
        *moderate_match(("MB1", "MB2")),
        *moderate_match(("MB3", "M0")),
        *minimal_match(("M5", "M6")),
        *minimal_match(("M7", "M8")),
        *minimal_match(("MB1", "MB6")),
        *minimal_match(("MB3", "MB4")),
    ],
)
def folded_cascode(p: FoldedCascodeParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    sink = _copies(core, p.n_bias, p.sink_ratio, pmos=False)
    return {
        "M0": _copies(core, p.p_bias, p.tail_ratio, pmos=True),
        "M1": core.pmos_of(p.input),
        "M2": core.pmos_of(p.input),
        "M3": sink,
        "M4": sink,
        "M5": core.nmos_of(p.n_cascode),
        "M6": core.nmos_of(p.n_cascode),
        "M7": core.pmos_of(p.p_cascode),
        "M8": core.pmos_of(p.p_cascode),
        "M9": core.pmos_of(p.load),
        "M10": core.pmos_of(p.load),
        "MB1": core.nmos_of(p.n_bias),
        "MB2": core.nmos_of(p.n_bias),
        "MB3": core.pmos_of(p.p_bias),
        "MB4": core.pmos_of(p.p_bias),
        "MB5": core.nmos_of(p.n_cascode_bias),
        "MB6": core.nmos_of(p.n_bias),
        "MB7": core.pmos_of(p.p_cascode_bias),
        "MB8": core.nmos_of(p.n_cascode_shift),
        "MB9": core.pmos_of(p.p_cascode_shift),
    }
