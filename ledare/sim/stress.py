# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's estimate of each MOSFET finger's stress from the length of its
diffusion, for a PDK whose models leave it out: BSIM4's stress form, with
another PDK's coefficients, as a shift of the finger's threshold and a
factor of its mobility, which Ledare's copy of the PDK's models writes into
the subcircuits that wrap its MOSFET models
(ledare/toolbox/ngspice/models/stress_models.py), scaled by an instance
parameter, `PARAMETER`, which the netlister writes on each extracted finger
(ledare/toolbox/ngspice/compile/stress.rs).

An extracted netlist gives each finger its SA and SB, how far its active
area runs from its gate's edge on each side (ledare/layout/extraction.py),
which BSIM4 reads where a PDK's cards have the stress (`KU0`, `KVTH0`). Of a
finger of width W and length L, with OD = 1/(SA + L/2) + 1/(SB + L/2) and
OD_ref its value at the reference, SA = SB = SAREF (b4v5temp.c):

    Vth0 += KVTH0 / (1 + WKVTH0 / W) * (OD - OD_ref)
    u0 *= (1 + rho) / (1 + rho_ref),  rho = KU0 / (1 + WKU0 / W) * OD

BSIM4 adds the first to a PMOS card's Vth0, which is negative, so that it
lowers a PMOS finger's |Vth| as it raises an NMOS finger's; ngspice adds an
instance's `delvto` to the card's Vth0 alike, of either polarity, and
multiplies its mobility by its `mulu0` (third_party/ngspice/README.md, "Patches"),
so the subcircuit adds the first to the `delvto` and multiplies the second
into the `mulu0` that it gives its model, and its charges and noise follow
from the device so moved. The estimate leaves out the saturation velocity's
own factor (`KVSAT`) (see docs/proposals/done/diffusion_stress.md).
"""

from __future__ import annotations

import math
from collections.abc import Collection
from dataclasses import dataclass

from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2

# The instance parameter of each MOSFET subcircuit of Ledare's copy of a PDK's
# models that the estimate is written into: the scale of its coefficients, which
# the netlister writes on each extracted finger from the block's choice, 1 the
# estimate's own, 0 a decline's, or the block's own scale, and refuses an
# extracted finger without (ledare/toolbox/ngspice/compile/stress.rs); the
# deck compiler refuses it, and every name that begins with it, on a module's
# card (ledare/circuit/magic_netlist.rs's `NETLISTER`). Its default, 0, serves a schematic's
# instances alone, whose sa and sb are 0, where the shift is none at any scale.
PARAMETER = "ledare_stress"
# The subcircuit's parameters that `lines` assigns, which its model's
# `delvto` adds and its `mulu0` multiplies: the rise of a card's Vth0, in
# volts, and the factor of the mobility.
THRESHOLD = f"{PARAMETER}_dvth0"
MOBILITY = f"{PARAMETER}_mulu0"


@dataclass(frozen=True)
class Coefficients:
    """BSIM4's stress coefficients of one class and polarity, and the
    reference diffusion length against which they shift a finger."""

    # KVTH0, in V m, and KU0, in m.
    kvth0: float
    ku0: float
    # WKVTH0 and WKU0, in m, with WLODVTH and WLODKU0 1 and WLOD 0.
    wkvth0: float
    wku0: float
    # SAREF = SBREF, in m.
    reference: float


def shift(
    coefficients: Coefficients,
    w: float,
    l: float,
    sa: float,
    sb: float,
    scale: float = 1.0,
) -> tuple[float, float]:
    """The rise of the Vth0 of a finger `w` wide and `l` long whose active
    area runs `sa` and `sb` from its gate's edge, all in metres, in volts,
    which raises an NMOS finger's |Vth| and lowers a PMOS finger's, and the
    factor of its mobility, with the coefficients times `scale`."""
    c = coefficients
    od = 1 / (sa + l / 2) + 1 / (sb + l / 2)
    reference = 2 / (c.reference + l / 2)
    vth = scale * c.kvth0 / (1 + c.wkvth0 / w) * (od - reference)
    ku0 = scale * c.ku0 / (1 + c.wku0 / w)
    return vth, (1 + ku0 * od) / (1 + ku0 * reference)


def lines(coefficients: Coefficients, length_unit_m: float) -> list[str]:
    """`shift` as the .param lines of a subcircuit whose parameters `w`,
    `l`, `sa`, `sb` and `nf` are a finger's, in the netlists' unit of
    length, `length_unit_m` metres, and `PARAMETER` the scale: `THRESHOLD`,
    the rise of a card's Vth0, and `MOBILITY`, the mobility's factor; 0 and
    1 where `sa` or `sb` isn't above 0 or `nf` isn't 1, as BSIM4 takes the
    stress. Their other parameters' names begin with `PARAMETER` too."""
    c, unit = coefficients, length_unit_m
    on, od = f"{PARAMETER}_on", f"{PARAMETER}_od"
    reference, ku0 = f"{PARAMETER}_odref", f"{PARAMETER}_ku0"
    return [
        f".param {on}='((sa>0)&&(sb>0)&&(nf==1))?{PARAMETER}:0'",
        f".param {od}='1/(sa+l/2)+1/(sb+l/2)'",
        f".param {reference}='2/({_written(c.reference / unit)}+l/2)'",
        f".param {THRESHOLD}='{on}*{_written(c.kvth0 / unit)}"
        f"/(1+{_written(c.wkvth0 / unit)}/w)*({od}-{reference})'",
        f".param {ku0}='{on}*{_written(c.ku0 / unit)}/(1+{_written(c.wku0 / unit)}/w)'",
        f".param {MOBILITY}='(1+{ku0}*{od})/(1+{ku0}*{reference})'",
    ]


def fingers(module: circuit_pb2.Module, cells: Collection[str]) -> int:
    """How many fingers of `module`, an extracted module of cards
    (circuit.proto's `Cards`), an estimate of `cells` shifts, or would,
    where a block declines it: each X card of one of `cells` whose SA and
    SB are above 0, as BSIM4 takes the stress of a card of one finger,
    which an extraction's are. Raises ValueError for a device of one of
    `cells` without its lengths."""
    found = 0
    for card in module.cards.cards:
        if (
            card.WhichOneof("element") != "device"
            or card.name[:1] != "X"
            or card.device.cell not in cells
        ):
            continue
        params = {
            parameter.name: parameter.value for parameter in card.device.parameters
        }
        try:
            sa, sb = (cards_lib.number(params[k]) for k in ("sa", "sb"))
        except KeyError as missing:
            raise ValueError(f"{module.name}: {card.name} has no {missing}") from None
        if sa > 0 and sb > 0:
            found += 1
    return found


def _written(value: float) -> str:
    """A number as SPICE text, which round-trips exactly, in parentheses,
    so that a negative one takes its sign in any expression."""
    if not math.isfinite(value):
        raise ValueError(f"not a finite number: {value}")
    return f"({float(value)!r})"
