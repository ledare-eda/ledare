"""Schematic generator for the binary-weighted capacitor array of a SAR
ADC's charge-redistribution DAC.

Bit k is a MIM capacitor of 2^k unit capacitors (one device of multiplier
2^k), and a dummy LSB of one unit terminates the array, so that the
capacitance is 2^bits units and bit k's weight is 2^k / 2^bits. The top
plates (terminal a) are all on `top`, the comparator's side; the bottom
plates are the ports b0, b1, ... and bd, which a SAR's switches drive.
`vss` is the substrate under the array, which the plates' and wires'
parasitic capacitance is to. The number of bits sets the ports, so this
generator is code.
"""

from __future__ import annotations

from blocks.cdac.cdac_pb2 import CdacParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import precise_match
from ledare.schematic.schematic import (
    Netlist,
    PortSpec,
    generator,
    ground,
    inp,
    out,
)


def bottom_plates(bits: int) -> list[str]:
    """The bottom plates' nets, LSB first, then the dummy's."""
    return [f"b{k}" for k in range(bits)] + ["bd"]


def devices(bits: int) -> list[str]:
    """The capacitors, in the order of `bottom_plates`."""
    return [f"C{k}" for k in range(bits)] + ["CD"]


def _ports(p: CdacParameters) -> list[PortSpec]:
    # No pin is on vss: MIM capacitors have no substrate terminal, and the
    # layout ties the substrate to vss with a tap.
    return [
        out("top"),
        *(inp(net) for net in bottom_plates(p.bits)),
        ground("vss", no_connect=True),
    ]


@generator(parameters=CdacParameters, ports=_ports)
def cdac(p: CdacParameters, pdk: Pdk, netlist: Netlist) -> None:
    mim = pdk.capacitor_class("mim")
    counts = [2**k for k in range(p.bits)] + [1]
    for name, net, count in zip(devices(p.bits), bottom_plates(p.bits), counts):
        part = mim.capacitor(w=p.unit_width, l=p.unit_length, multiplier=count)
        netlist.add(name, part, a="top", b=net)
    # Precise: the units' ratios set the DAC's linearity, and the layout
    # places them as a common centroid.
    netlist.add_intents(*precise_match(devices(p.bits)))
