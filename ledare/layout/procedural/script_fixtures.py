# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The blocks of the tests that draw a procedural layout in a test's
process, script_test's and draw/'s drawers_test's, which copy no block: a
transistor below the tap of its source and body at parameters that state
single cuts or their pins' places, two mirrored rows' facing gate straps,
a diode-connected transistor on a net that no port takes beside one that
none of its terminals shares (`internal_gate`),
two transistors, each its own gate's and drain's (`two_gates`),
two frames side by side, and a block that places the transistor's block,
each typed by layout_test.proto's messages but the last."""

from __future__ import annotations

from ledare.layout.layout_test_pb2 import Pinned, Stated
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script

BLOCK = "//ledare/layout/procedural:transistor"

# Where the parameters state the drain's pin, along the top edge: over the
# drain's contact, from which its column rises straight.
PIN_NM = 400


def _transistor(pdk: Pdk, ports_decl: str) -> str:
    """The transistor, its source and body on s."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([{ports_decl}])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {2 * least}, l = {least})
    """


@schematic_script(parameters=Stated)
def stated(p: Stated, pdk: Pdk) -> str:
    """The transistor, at parameters that may state single cuts."""
    return _transistor(pdk, 'inout("d"), inp("g"), ground("s")')


@schematic_script(parameters=Pinned)
def pinned(p: Pinned, pdk: Pdk) -> str:
    """The transistor, at parameters that may state its pins' places."""
    return _transistor(
        pdk, 'inout("d", edge = "top"), inp("g", edge = "bottom"), ground("s")'
    )


facing = schematic_script(
    "facing",
    """
    ports([inp("bias"), ground("vss")])
    for name, source in (
        ("MA", "up_s"),
        ("MB", "up_s"),
        ("MC", "low_s"),
        ("MD", "low_s"),
    ):
        nmos(name, "core", d = no_connect(), g = "bias", s = source, b = "vss", w = 2000, l = 500, fingers = 2)
    intents([symmetric("MA", "MB"), symmetric("MC", "MD")])
    """,
    parameters=Stated,
    module=__name__,
)


two_gates = schematic_script(
    "two_gates",
    """
    ports([out("d1"), out("d2"), inp("g1"), inp("g2"), ground("s")])
    nmos("M1", "core", d = "d1", g = "g1", s = "s", b = "s", w = 1000, l = 500)
    nmos("M2", "core", d = "d2", g = "g2", s = "s", b = "s", w = 1000, l = 500)
    """,
    parameters=Stated,
    module=__name__,
)


internal_gate = schematic_script(
    "internal_gate",
    """
    ports([out("y"), inp("g"), ground("vss")])
    nmos("MA", "core", d = "k", g = "k", s = "vss", b = "vss", w = 1000, l = 500)
    nmos("MB", "core", d = "y", g = "g", s = "vss", b = "vss", w = 1000, l = 500)
    """,
    parameters=Stated,
    module=__name__,
)


@schematic_script(parameters=Stated)
def framed(p: Stated, pdk: Pdk) -> str:
    """An NMOS and a PMOS, each gate a port of its own and its drain and
    source left open, of fingers whose pads of one contact, which nothing
    takes, the rows draw at their least area."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([ground("vss"), inout("vdd"), inp("n_g"), inp("p_g")])
    nmos("M1", "core", d = no_connect(), g = "n_g", s = no_connect(), b = "vss", w = {2 * least}, l = {least})
    pmos("M2", "core", d = no_connect(), g = "p_g", s = no_connect(), b = "vdd", w = {2 * least}, l = {least})
    """


placing = schematic_script(
    "placing",
    """
    ports([inout("d"), inp("g"), ground("s")])
    instance("X1", child("stated"), d = "d", g = "g", s = "s")
    """,
    children={"stated": lambda _p, pdk: stated(Stated(), pdk)},
    module=__name__,
)


def _narrowest(pdk: Pdk) -> int:
    """The core NMOS's narrowest finger that holds a contact on `pdk`'s
    rules, as stick/cases/untaken.py's cases draw: the contact and the
    diffusion's enclosure of it at both ends, or the device's least finger
    width where that is wider."""
    tech = Tech(pdk)
    contactable = (
        tech.cut("contact").size_nm + 2 * tech.enclosure("diff", "contact").ends
    )
    least = pdk.device_class("core").descriptor.nmos.min_finger_width_nm
    return max(tech.snap_up(contactable), least)


@schematic_script(parameters=Stated)
def untaken(p: Stated, pdk: Pdk) -> str:
    """M1 from d to s and M2 from its open drain to d, of the narrowest
    fingers that hold a contact, d internal, whose contacts nothing takes
    (drawing/untaken.stk.star)."""
    least = pdk.device_class("core").min_length_nm
    width = _narrowest(pdk)
    return f"""
    ports([inp("g"), ground("s")])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {width}, l = {least})
    nmos("M2", "core", d = no_connect(), g = "g", s = "d", b = "s", w = {width}, l = {least})
    """


@schematic_script(parameters=Stated)
def untaken_beside(p: Stated, pdk: Pdk) -> str:
    """`untaken`, 1 um wide, and MP and MQ, PMOS of vdd with open drains,
    which a test's script draws each in a frame of its own inside a ring of
    vdd and an outer ring of a net that the schematic hasn't, which the rows
    refuse (drawers_test.py)."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("g"), ground("s"), inout("vdd")])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = 1000, l = {least})
    nmos("M2", "core", d = no_connect(), g = "g", s = "d", b = "s", w = 1000, l = {least})
    pmos("MP", "core", d = no_connect(), g = "vdd", s = "vdd", b = "vdd", w = 1000, l = {least})
    pmos("MQ", "core", d = no_connect(), g = "vdd", s = "vdd", b = "vdd", w = 1000, l = {least})
    """


@schematic_script(parameters=Stated)
def ringed(p: Stated, pdk: Pdk) -> str:
    """MP, a PMOS from vdd to d, gated by g, of the narrowest fingers that
    hold a contact, which drawing/ringed.stk.star draws in a ring of vdd,
    its bulk, and an outer ring of the substrate's taps on s, a ground port
    that no device has, which the outer ring ties the substrate to."""
    least = pdk.device_class("core").min_length_nm
    width = _narrowest(pdk)
    return f"""
    ports([inout("d"), inp("g"), inout("vdd"), ground("s", no_connect = True)])
    pmos("MP", "core", d = "d", g = "g", s = "vdd", b = "vdd", w = {width}, l = {least})
    """


@schematic_script(parameters=Stated)
def exported(p: Stated, pdk: Pdk) -> str:
    """The transistor of the narrowest fingers that hold a contact, its
    drain a port that the layout exports at the contact alone
    (drawing/exported.stk.star)."""
    least = pdk.device_class("core").min_length_nm
    width = _narrowest(pdk)
    return f"""
    ports([inout("d"), inp("g"), ground("s")])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {width}, l = {least})
    """


@schematic_script(parameters=Stated)
def cut_untaken(p: Stated, pdk: Pdk) -> str:
    """M1 from s to d, gated by g, and M2 from s to e, gated by h, of the narrowest
    fingers that hold a contact, which drawing/cut_untaken.stk.star,
    cut_landed.stk.star and cut_exported_m1.stk.star cut into a subcell whose
    d and e cross its cut."""
    least = pdk.device_class("core").min_length_nm
    width = _narrowest(pdk)
    return f"""
    ports([inout("d"), inout("e"), inp("g"), inp("h"), ground("s")])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {width}, l = {least})
    nmos("M2", "core", d = "e", g = "h", s = "s", b = "s", w = {width}, l = {least})
    """


@schematic_script(parameters=Stated)
def cut_shared(p: Stated, pdk: Pdk) -> str:
    """`cut_untaken` with M2's drain on d too, two regions of d across the
    break (drawing/cut_shared.stk.star and cut_shared_m1.stk.star)."""
    least = pdk.device_class("core").min_length_nm
    width = _narrowest(pdk)
    return f"""
    ports([inout("d"), inp("g"), inp("h"), ground("s")])
    nmos("M1", "core", d = "d", g = "g", s = "s", b = "s", w = {width}, l = {least})
    nmos("M2", "core", d = "d", g = "h", s = "s", b = "s", w = {width}, l = {least})
    """
