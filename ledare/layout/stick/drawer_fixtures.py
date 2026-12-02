# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The blocks of the tests that draw a stick diagram in a test's process,
diagram_test's and draw/'s drawers_test's, which copy no block: the stick
block test's transistor at parameters that state single cuts or their
pins' places, in one field or two, two of them in parallel or in a chain,
and a block that places the stick block test's `drawn`, each but the last
typed by layout_test.proto's messages, as the fixtures' diagrams read
them."""

from __future__ import annotations

from ledare import block as block_lib
from ledare.layout.layout_test_pb2 import Pinned, Stated, TwicePinned
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import ground, inout, inp
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters
from ledare.units import nm

drawn = block_lib.load("//ledare/tests/stick_block_test:drawn").generator

BLOCK = "//ledare/tests/stick_block_test:drawn"

# The block's parameters on gf180mcuD.
DRAWN = DrawnParameters(w=nm(560), l=nm(280))

# Where the parameters state the drain's pin, along the top edge.
PIN_NM = 560


def _transistor(pdk: Pdk, ports_decl: str) -> str:
    """The block's transistor, its source and body on s."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([{ports_decl}])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {2 * least}, l = {least})
    """


@schematic_script(parameters=Stated)
def stated(p: Stated, pdk: Pdk) -> str:
    """The block's transistor, at parameters that may state single cuts."""
    return _transistor(pdk, 'inout("d"), inp("g"), ground("s")')


@schematic_script(parameters=Stated)
def mirrored(p: Stated, pdk: Pdk) -> str:
    """Two of the block's transistors in parallel, M1 and M2, which a
    diagram draws as each other's images top to bottom."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("d"), inp("g"), ground("s")])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {2 * least}, l = {least})
    nmos("M2", "core", d = "d", g = "g", s = "s", b = "s", w = {2 * least}, l = {least})
    """


# The block's ports, its drain's and gate's pins at the edges that the
# diagram takes them to, whose places along them parameters may state.
EDGE_PORTS = [inout("d", edge="top"), inp("g", edge="bottom"), ground("s")]
_EDGE_PORTS_STAR = 'inout("d", edge = "top"), inp("g", edge = "bottom"), ground("s")'


@schematic_script(parameters=Pinned)
def pinned(p: Pinned, pdk: Pdk) -> str:
    """The block's transistor, at parameters that may state its pins'
    places."""
    return _transistor(pdk, _EDGE_PORTS_STAR)


@schematic_script(parameters=TwicePinned)
def twice_pinned(p: TwicePinned, pdk: Pdk) -> str:
    """The block's transistor, at parameters that state its pins' places in
    two fields."""
    return _transistor(pdk, _EDGE_PORTS_STAR)


placing = schematic_script(
    "placing",
    """
    ports([inout("d"), inp("g"), ground("s")])
    instance("X1", child("drawn"), d = "d", g = "g", s = "s")
    """,
    children={"drawn": lambda _p, pdk: drawn(DRAWN, pdk)},
    module=__name__,
)


@schematic_script(parameters=Stated)
def cut(p: Stated, pdk: Pdk) -> str:
    """Two of the block's transistors in a chain, M1's drain on mid, a net
    inside the block, M2's gate: a subcell that draws M1 alone pins mid,
    which crosses its cut."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("d"), inp("g"), ground("s")])
    nmos("M1", "core", d = "mid", g = "g", s = "s", b = "s", w = {2 * least}, l = {least})
    nmos("M2", "core", d = "d", g = "mid", s = "s", b = "s", w = {2 * least}, l = {least})
    """
