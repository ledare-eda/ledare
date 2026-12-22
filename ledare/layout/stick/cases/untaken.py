# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The untaken contacts' schematic and width (untaken_*.stk): two NMOS in
series, MNA from vss to x, gated by a, and MNB from x to y, gated by b,
which share x as one region of diffusion, whose contact no wire, rail or
strap of the diagram takes, as a NAND's inner node needs none; their
fingers of the narrowest width that holds a contact on the case's PDK, or
the device's least where that is wider (`tuned`), so that x's pad holds one
contact, the least metal that a row draws over one."""

from __future__ import annotations

from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script


@schematic_script(parameters=CaseParameters)
def untaken_series(p: CaseParameters, pdk: Pdk) -> str:
    """MNA and MNB in series through x, of one finger `p.width` nm wide,
    of the least length."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("y"), inout("a"), inout("b"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {p.width}, l = {least})
    nmos("MNB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vss"), w = {p.width}, l = {least})
    """


def narrowest(tech: Tech) -> int:
    """The narrowest finger that holds a contact on `tech`'s PDK, a
    contact and the diffusion's enclosure of it at both ends, or the core
    NMOS's least finger width where that is wider."""
    contactable = (
        tech.cut("contact").size_nm + 2 * tech.enclosure("diff", "contact").ends
    )
    least = tech.pdk.device_class("core").descriptor.nmos.min_finger_width_nm
    return max(tech.snap_up(contactable), least)


def tuned(p: CaseParameters, tech: Tech) -> CaseParameters:
    """`p` with the narrowest contactable width (`narrowest`), where it
    states none."""
    found = CaseParameters()
    found.CopyFrom(p)
    if not found.width:
        found.width = narrowest(tech)
    return found


@schematic_script(parameters=CaseParameters)
def untaken_pair(p: CaseParameters, pdk: Pdk) -> str:
    """A symmetric pair of NMOS, MNA and MNB, from vss, gated by g, each
    drain left open, of one finger `p.width` nm wide: a mirrored row whose
    both drains nothing takes (untaken_mirrored.stk)."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("g"), ground("vss")])
    nmos("MNA", "core", s = net("vss"), d = no_connect(), g = net("g"), b = net("vss"), w = {p.width}, l = {least})
    nmos("MNB", "core", s = net("vss"), d = no_connect(), g = net("g"), b = net("vss"), w = {p.width}, l = {least})
    intents([symmetric(part("MNA"), part("MNB"))])
    """


@schematic_script(parameters=CaseParameters)
def untaken_one_side(p: CaseParameters, pdk: Pdk) -> str:
    """The pair of `untaken_pair`, whose diagram takes MNA's open drain by a
    wire to a free end and leaves MNB's, which nothing takes
    (untaken_one_side.stk)."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inp("g"), ground("vss")])
    nmos("MNA", "core", s = net("vss"), d = no_connect(), g = net("g"), b = net("vss"), w = {p.width}, l = {least})
    nmos("MNB", "core", s = net("vss"), d = no_connect(), g = net("g"), b = net("vss"), w = {p.width}, l = {least})
    intents([symmetric(part("MNA"), part("MNB"))])
    """


@schematic_script(parameters=CaseParameters)
def untaken_step(p: CaseParameters, pdk: Pdk) -> str:
    """`untaken_series`, MNB's fingers a grid step short of twice as wide
    as MNA's, the two sharing x across a step (`~`, untaken_step.stk)."""
    least = pdk.device_class("core").min_length_nm
    wide = 2 * p.width - pdk.descriptor.grid_nm
    return f"""
    ports([inout("y"), inout("a"), inout("b"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {p.width}, l = {least})
    nmos("MNB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vss"), w = {wide}, l = {least})
    """


@schematic_script(parameters=CaseParameters)
def untaken_break(p: CaseParameters, pdk: Pdk) -> str:
    """`untaken_series`, its y an open drain, and MNC beside it across a
    break (`/`), from vss, its drain open too: two untaken pads face each
    other across the break (untaken_break.stk)."""
    least = pdk.device_class("core").min_length_nm
    return f"""
    ports([inout("a"), inout("b"), inout("c"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {p.width}, l = {least})
    nmos("MNB", "core", d = no_connect(), g = net("b"), s = net("x"), b = net("vss"), w = {p.width}, l = {least})
    nmos("MNC", "core", d = no_connect(), g = net("c"), s = net("vss"), b = net("vss"), w = {p.width}, l = {least})
    """


def tuned_butted(p: CaseParameters, tech: Tech) -> CaseParameters:
    """`p` with the narrowest width of a butted run that holds a contact,
    each within it by the PDK's figure for a butted tap's contacts, or
    `narrowest`'s where that is wider, where it states none."""
    found = CaseParameters()
    found.CopyFrom(p)
    if not found.width:
        butted = tech.pdk.descriptor.layout.mos.butted.contact_space_nm
        held = tech.cut("contact").size_nm + 2 * max(
            butted, tech.enclosure("diff", "contact").ends
        )
        found.width = max(tech.snap_up(held), narrowest(tech))
    return found
