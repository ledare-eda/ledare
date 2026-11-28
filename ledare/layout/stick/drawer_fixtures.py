"""The blocks of the tests that draw a stick diagram in a test's process,
diagram_test's and draw/'s drawers_test's, which copy no block: the stick
block test's transistor at parameters that state single cuts or their
pins' places, in one field or two, two of them in parallel or in a chain,
and a block that places the stick block test's `drawn`, each but the last
typed by layout_test.proto's messages, as the fixtures' diagrams read
them."""

from __future__ import annotations

from ledare.layout.layout_test_pb2 import Pinned, Stated, TwicePinned
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.stick_block_test.drawn import drawn
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters
from ledare.units import nm

BLOCK = "//ledare/tests/stick_block_test:drawn"

# The block's parameters on gf180mcuD.
DRAWN = DrawnParameters(w=nm(560), l=nm(280))

# Where the parameters state the drain's pin, along the top edge.
PIN_NM = 560


def _transistor(pdk: Pdk, netlist: Netlist) -> None:
    """The block's transistor, its source and body on s."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@generator(parameters=Stated, ports=[inout("d"), inp("g"), ground("s")])
def stated(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """The block's transistor, at parameters that may state single cuts."""
    _transistor(pdk, netlist)


@generator(parameters=Stated, ports=[inout("d"), inp("g"), ground("s")])
def mirrored(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """Two of the block's transistors in parallel, M1 and M2, which a
    diagram draws as each other's images top to bottom."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    for name in ("M1", "M2"):
        netlist.add(name, nmos, d="d", g="g", s="s", b="s")


# The block's ports, its drain's and gate's pins at the edges that the
# diagram takes them to, whose places along them parameters may state.
EDGE_PORTS = [inout("d", edge="top"), inp("g", edge="bottom"), ground("s")]


@generator(parameters=Pinned, ports=EDGE_PORTS)
def pinned(p: Pinned, pdk: Pdk, netlist: Netlist) -> None:
    """The block's transistor, at parameters that may state its pins'
    places."""
    _transistor(pdk, netlist)


@generator(parameters=TwicePinned, ports=EDGE_PORTS)
def twice_pinned(p: TwicePinned, pdk: Pdk, netlist: Netlist) -> None:
    """The block's transistor, at parameters that state its pins' places in
    two fields."""
    _transistor(pdk, netlist)


@generator(parameters=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def placing(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A block that places the block drawn from its diagram."""
    netlist.add("X1", drawn(DRAWN, pdk), d="d", g="g", s="s")


@generator(parameters=Stated, ports=[inout("d"), inp("g"), ground("s")])
def cut(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """Two of the block's transistors in a chain, M1's drain on mid, a net
    inside the block, M2's gate: a subcell that draws M1 alone pins mid,
    which crosses its cut."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="mid", g="g", s="s", b="s")
    netlist.add("M2", nmos, d="d", g="mid", s="s", b="s")
