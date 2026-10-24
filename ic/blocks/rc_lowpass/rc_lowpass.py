"""Schematic generator for a first-order RC low-pass filter."""

from __future__ import annotations

from ic.blocks.rc_lowpass.rc_lowpass_pb2 import RcLowpassParameters
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import ground, inp, out, schematic


@schematic(
    parameters=RcLowpassParameters,
    ports=[inp("in"), out("out"), ground("vss")],
    drawing="""
         [vss]
          |
          body
  [in]---aRb----*----[out]
                |
                a
                C
                b
                |
               [vss]
""",
)
def rc_lowpass(p: RcLowpassParameters, pdk: Pdk) -> dict[str, Part]:
    return {
        "R": pdk.resistor_class("poly_high").resistor(l=p.r_length),
        "C": pdk.capacitor_class("mim").capacitor(w=p.c_width, l=p.c_length),
    }
