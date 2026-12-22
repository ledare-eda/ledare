# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematics of the regions drawn without a contact (steps 2 and 4 of
proposals/done/uncontacted_stacks.md; fixture_goldens.py's `UNCONTACTED`): NMOS
in series whose shared regions the rows' rule draws without a contact, as
nothing but their two transistors joins each node, each of the narrowest
fingers that hold a contact on its PDK (untaken.py's `tuned`) and of its
class's least length or `p.length`:

- `series`: MNA from vss to x, gated by a, and MNB from x to y, gated by b
  (uncontacted_series.stk, and uncontacted_cut.stk, the pair in a subcell);
- `matched`: the same pair in a matched group, which the rows keep
  contacted, as x would leave its members contacted unalike (rule 8);
- `series` again, inside a guard ring of vss and an outer ring of x, whose
  tap row keeps x contacted (uncontacted_ring.stk); and `ring_beside`, the
  pair beside MNC in a frame of its own, whose outer ring of x keeps x
  contacted from there (uncontacted_ring_beside.stk), and `pmos_ring_beside`,
  the same of PMOS (uncontacted_ring_beside_pmos.stk);
- `chain`: MNA, MNB and MNC in series through x and z, on three gate nets
  (uncontacted_chain.stk);
- `mirrored`: two stacks mirrored about a shared tail, each a switch from
  the tail to its inner node, gated by inp or inn, and a cascode on casc
  from it to its output (uncontacted_mirrored.stk);
- `stacks`: two of `series` side by side, of the same outer nets and gates,
  through xa and xb, whose names after extraction step 3's test holds
  (uncontacted_stacks.stk, fixture_goldens.py's `UNCONTACTED_STACKS`), and
  `stacks_matched`, MNA0 and MNA1 matched, and MNB0 and MNB1;
- `pmos_series`: `series` of PMOS in an n-well, from vdd, whose diffusion
  Magic reads by rules of its own (uncontacted_pmos.stk, fixture_goldens.py's
  `UNCONTACTED_PMOS`);
- `nand`: a two-input NAND, two PMOS in parallel over the series pair, as a
  downstream logic library's (uncontacted_nand.stk)."""

from __future__ import annotations

from ledare.layout.stick.cases import untaken
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script


def length(p: CaseParameters, pdk: Pdk) -> int:
    """The case's gate length: `p.length`, or its class's least."""
    return p.length or pdk.device_class("core").min_length_nm


def longer(p: CaseParameters, tech: Tech) -> CaseParameters:
    """`p` with the narrowest width that holds a contact (untaken.py's
    `tuned`) and twice its class's least length, where it states none."""
    found = untaken.tuned(p, tech)
    if not found.length:
        core = tech.pdk.device_class("core").descriptor
        found.length = 2 * max(core.nmos.min_length_nm, core.pmos.min_length_nm)
    return found


def pmos_tuned(p: CaseParameters, tech: Tech) -> CaseParameters:
    """`p` with the narrowest PMOS finger that holds a contact, a contact
    and the diffusion's enclosure of it at both ends, or the core PMOS's
    least finger width where that is wider, where it states none, as
    untaken.py's `tuned` gives the NMOS's."""
    found = CaseParameters()
    found.CopyFrom(p)
    if not found.width:
        contactable = (
            tech.cut("contact").size_nm + 2 * tech.enclosure("diff", "contact").ends
        )
        least = tech.pdk.device_class("core").descriptor.pmos.min_finger_width_nm
        found.width = max(tech.snap_up(contactable), least)
    return found


@schematic_script(parameters=CaseParameters)
def series(p: CaseParameters, pdk: Pdk) -> str:
    """MNA and MNB in series through x, of one finger `p.width` nm wide."""
    return f"""
    ports([inout("y"), inout("a"), inout("b"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    nmos("MNB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    """


@schematic_script(parameters=CaseParameters)
def matched(p: CaseParameters, pdk: Pdk) -> str:
    """`series`, its two transistors a matched group, whose cuts the rows
    enclose as a matched device's, and which they keep contacted alike,
    x with its contact (rule 8)."""
    return f"""
    ports([inout("y"), inout("a"), inout("b"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    nmos("MNB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    intents([minimal_match([part("MNA"), part("MNB")])])
    """


@schematic_script(parameters=CaseParameters)
def chain(p: CaseParameters, pdk: Pdk) -> str:
    """MNA, MNB and MNC in series through x and z, gated by a, b and c."""
    return f"""
    ports([inout("y"), inout("a"), inout("b"), inout("c"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    nmos("MNB", "core", d = net("z"), g = net("b"), s = net("x"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    nmos("MNC", "core", d = net("y"), g = net("c"), s = net("z"), b = net("vss"), w = {p.width}, l = {length(p, pdk)})
    """


@schematic_script(parameters=CaseParameters)
def stacks(p: CaseParameters, pdk: Pdk) -> str:
    """Two of `series` side by side, of the same outer nets and gates: MNA0
    and MNB0 through xa, MNA1 and MNB1 through xb, so that only where each
    inner node is tells them apart (step 3 of
    proposals/done/uncontacted_stacks.md, uncontacted_stacks.stk)."""
    w, l = p.width, length(p, pdk)
    return f"""
    ports([inout("y"), inout("a"), inout("b"), ground("vss")])
    nmos("MNA0", "core", d = net("xa"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
    nmos("MNB0", "core", d = net("y"), g = net("b"), s = net("xa"), b = net("vss"), w = {w}, l = {l})
    nmos("MNA1", "core", d = net("xb"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
    nmos("MNB1", "core", d = net("y"), g = net("b"), s = net("xb"), b = net("vss"), w = {w}, l = {l})
    """


@schematic_script(parameters=CaseParameters)
def pmos_series(p: CaseParameters, pdk: Pdk) -> str:
    """`series` of PMOS in an n-well: MPA from vdd to x, gated by a, and
    MPB from x to y, gated by b, of one finger `p.width` nm wide."""
    return f"""
    ports([inout("y"), inout("a"), inout("b"), inout("vdd")])
    pmos("MPA", "core", d = net("x"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {p.width}, l = {length(p, pdk)})
    pmos("MPB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vdd"), w = {p.width}, l = {length(p, pdk)})
    """


@schematic_script(parameters=CaseParameters)
def ring_beside(p: CaseParameters, pdk: Pdk) -> str:
    """`series`, and MNC from vss to d, gated by g, which the frame beside
    the pair's draws inside a ring of vss and an outer ring of x."""
    w, l = p.width, length(p, pdk)
    return f"""
    ports([inout("y"), inout("a"), inout("b"), inout("g"), inout("d"), ground("vss")])
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
    nmos("MNB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vss"), w = {w}, l = {l})
    nmos("MNC", "core", d = net("d"), g = net("g"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
    """


@schematic_script(parameters=CaseParameters)
def pmos_ring_beside(p: CaseParameters, pdk: Pdk) -> str:
    """`pmos_series`, and MPC from vdd to d, gated by g, which the frame
    beside the pair's draws inside a ring of vdd and an outer ring of x."""
    w, l = p.width, length(p, pdk)
    return f"""
    ports([inout("y"), inout("a"), inout("b"), inout("g"), inout("d"), inout("vdd")])
    pmos("MPA", "core", d = net("x"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {w}, l = {l})
    pmos("MPB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vdd"), w = {w}, l = {l})
    pmos("MPC", "core", d = net("d"), g = net("g"), s = net("vdd"), b = net("vdd"), w = {w}, l = {l})
    """


@schematic_script(parameters=CaseParameters)
def stacks_matched(p: CaseParameters, pdk: Pdk) -> str:
    """`stacks`, its inner nodes xa and xb, MNA0 and MNA1 a matched group,
    and MNB0 and MNB1: each group's members contacted alike, each drain or
    each source without a contact, the other side with one (the proposal's
    "Matched devices and mirrored rows")."""
    w, l = p.width, length(p, pdk)
    return f"""
    ports([inout("y"), inout("a"), inout("b"), ground("vss")])
    nmos("MNA0", "core", d = net("xa"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
    nmos("MNB0", "core", d = net("y"), g = net("b"), s = net("xa"), b = net("vss"), w = {w}, l = {l})
    nmos("MNA1", "core", d = net("xb"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
    nmos("MNB1", "core", d = net("y"), g = net("b"), s = net("xb"), b = net("vss"), w = {w}, l = {l})
    intents([minimal_match([part("MNA0"), part("MNA1")]), minimal_match([part("MNB0"), part("MNB1")])])
    """


@schematic_script(parameters=CaseParameters)
def nand(p: CaseParameters, pdk: Pdk) -> str:
    """A two-input NAND (uncontacted_nand.stk), as a downstream logic
    library draws one: MPA and MPB in parallel from vdd to y, 1.2 um wide,
    over MNB from y to x and MNA from x to vss, 0.6 um wide, all of the
    least length; x, of the two NMOS alone, drawn without a contact."""
    l = length(p, pdk)
    return f"""
    ports([inp("a"), inp("b"), out("y"), supply("vdd"), ground("vss")])
    pmos("MPA", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = 1200, l = {l})
    pmos("MPB", "core", d = net("y"), g = net("b"), s = net("vdd"), b = net("vdd"), w = 1200, l = {l})
    nmos("MNB", "core", d = net("y"), g = net("b"), s = net("x"), b = net("vss"), w = 600, l = {l})
    nmos("MNA", "core", d = net("x"), g = net("a"), s = net("vss"), b = net("vss"), w = 600, l = {l})
    """


@schematic_script(parameters=CaseParameters)
def mirrored(p: CaseParameters, pdk: Pdk) -> str:
    """Two stacks mirrored about their shared tail: MIL from tail to xl,
    gated by inp, and MCL from xl to outl, gated by casc; MIR and MCR their
    images, through xr to outr, MIR gated by inn."""
    w, l = p.width, length(p, pdk)
    return f"""
    ports([inout("outl"), inout("outr"), inout("inp"), inout("inn"), inout("casc"), inout("tail"), ground("vss")])
    nmos("MIL", "core", d = net("xl"), g = net("inp"), s = net("tail"), b = net("vss"), w = {w}, l = {l})
    nmos("MCL", "core", d = net("outl"), g = net("casc"), s = net("xl"), b = net("vss"), w = {w}, l = {l})
    nmos("MIR", "core", d = net("xr"), g = net("inn"), s = net("tail"), b = net("vss"), w = {w}, l = {l})
    nmos("MCR", "core", d = net("outr"), g = net("casc"), s = net("xr"), b = net("vss"), w = {w}, l = {l})
    intents([symmetric(part("MIL"), part("MIR")), symmetric(part("MCL"), part("MCR"))])
    """
