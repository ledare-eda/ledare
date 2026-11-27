"""The blocks of the tests that draw a procedural layout in a test's
process, script_test's and draw/'s drawers_test's, which copy no block: a
transistor below the tap of its source and body at parameters that state
single cuts or their pins' places, two mirrored rows' facing gate straps,
two frames side by side, and a block that places the transistor's block,
each typed by layout_test.proto's messages but the last."""

from __future__ import annotations

from ledare.layout.layout_test_pb2 import Pinned, Stated
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import (
    Netlist,
    generator,
    ground,
    inout,
    inp,
    no_connect,
)
from ledare.units import nm

BLOCK = "//ledare/layout/procedural:transistor"

# Where the parameters state the drain's pin, along the top edge: over the
# drain's contact, from which its column rises straight.
PIN_NM = 400


def _transistor(pdk: Pdk, netlist: Netlist) -> None:
    """The transistor, its source and body on s."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@generator(parameters=Stated, ports=[inout("d"), inp("g"), ground("s")])
def stated(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """The transistor, at parameters that may state single cuts."""
    _transistor(pdk, netlist)


@generator(
    parameters=Pinned,
    ports=[inout("d", edge="top"), inp("g", edge="bottom"), ground("s")],
)
def pinned(p: Pinned, pdk: Pdk, netlist: Netlist) -> None:
    """The transistor, at parameters that may state its pins' places."""
    _transistor(pdk, netlist)


@generator(parameters=Stated, ports=[inp("bias"), ground("vss")])
def facing(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """Two mirrored pairs of transistors, MA and MB above MC and MD, their
    gates on bias, as Stick's gates_facing_mirrored.stk places them, of two
    fingers each, as the expansion's lowered test sizes them: each pair's
    sources on one net, which their row's own metal joins and whose
    contact at the axis they share, so that the row's gate strap spans it,
    and each drain left open."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=nm(2000), l=nm(500), fingers=2)
    for name, source in (
        ("MA", "up_s"),
        ("MB", "up_s"),
        ("MC", "low_s"),
        ("MD", "low_s"),
    ):
        netlist.add(name, nmos, d=no_connect(), g="bias", s=source, b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), Symmetric(("MC", "MD")))


@generator(
    parameters=Stated,
    ports=[ground("vss"), inout("vdd"), inp("n_g"), inp("p_g")],
)
def framed(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS and a PMOS, each gate a port of its own and its drain and
    source left open."""
    core = pdk.device_class("core")
    w, l = 2 * core.min_length_nm, core.min_length_nm
    for name, device, gate, body in (
        ("M1", core.nmos(w=w, l=l), "n_g", "vss"),
        ("M2", core.pmos(w=w, l=l), "p_g", "vdd"),
    ):
        netlist.add(name, device, d=no_connect(), g=gate, s=no_connect(), b=body)


@generator(parameters=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def placing(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A block that places the transistor's block."""
    netlist.add("X1", stated(Stated(), pdk), d="d", g="g", s="s")
