# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the check of what ngspice simulated of Ledare's estimate of each
finger's stress, the runner's crate's (ledare/spec/runner/readback.rs),
through preparation.py's `checked`, as the sessions simulated in process
call it, on instances as ngspice had them: records that a listing of every
BSIM4 instance read from ngspice's state, in the probes of the merge request
that added the check (a patched `show`, of the buck stage's extracted
transient, of the Miller OTA's first Monte Carlo sample and its circuit with
every dealt value negated, and of decks that simulate a finger otherwise
than its netlist states), with gf180mcuD's estimate's coefficients, written
as `show` lists them (`_written`). Beside its tests' assertions, each case's
whole result, or its error's words, is held to what the Python check that
the crate replaced, ledare/sim/readback.py's `checked`, gave of the same
outputs before it went (`_RECORDED`). A value that no listing gives, a NaN,
is the crate's own tests' (readback_tests.rs)."""

from __future__ import annotations

import dataclasses
import itertools
import math
import unittest
from collections.abc import Mapping, Sequence

from ledare.pdk import stress_estimates
from ledare.pdk import testing as pdk_testing
from ledare.sim import readback, stress
from ledare.spec import preparation


@dataclasses.dataclass(frozen=True)
class _I:
    """A BSIM4 instance as ngspice has it: its flattened name, as
    "m.xdut.x0.m0", ngspice's device, as "BSIM4v5", its model, as
    "nfet_03v3.9", and its parameters, in metres, volts and fingers."""

    name: str
    device: str
    model: str
    w: float
    l: float  # noqa: E741 - BSIM4's name of the instance's length.
    sa: float
    sb: float
    nf: float
    delvto: float
    mulu0: float


# Of a deck at scale 1: fingers of the buck stage's nfet_03v3 and pfet_03v3,
# bins 8, in its extracted transient.
_BUCK = [
    _I(
        "m.xdut.x255.m0",
        "BSIM4v5",
        "nfet_03v3.8",
        4e-06,
        2.8e-07,
        3.534e-05,
        2.654e-05,
        1.0,
        -0.03157102395814494,
        1.100706593261383,
    ),
    _I(
        "m.xdut.x254.m0",
        "BSIM4v5",
        "nfet_03v3.8",
        4e-06,
        2.8e-07,
        1.774e-05,
        4.414e-05,
        1.0,
        -0.03145112965182468,
        1.1003241493103422,
    ),
    _I(
        "m.xdut.x221.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        1.7599999999999999e-06,
        7.31e-05,
        1.0,
        -0.090241486616425,
        0.8932529681438948,
    ),
    _I(
        "m.xdut.x161.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        3.3999999999999996e-06,
        7.146e-05,
        1.0,
        -0.09788306255281973,
        0.884213716016097,
    ),
    _I(
        "m.xdut.x75.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        5.4239999999999996e-05,
        2.062e-05,
        1.0,
        -0.1051312670356597,
        0.8756397846255599,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "pfet_03v3.8",
        4.9999999999999996e-06,
        3.0000000000000004e-07,
        1.734e-05,
        5.752e-05,
        1.0,
        -0.1048787130517295,
        0.8759385317891851,
    ),
]
# Of the Miller OTA's first Monte Carlo sample, and of its circuit with every
# dealt value negated: four of its fingers.
_MILLER_OWN = [
    _I(
        "m.xdut.x97.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        1.158e-05,
        3.98e-06,
        1.0,
        -0.01396306722688838,
        1.0513377271457172,
    ),
    _I(
        "m.xdut.x82.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        9.4e-07,
        1.4619999999999999e-05,
        1.0,
        -0.01275939059627003,
        1.0391607545952921,
    ),
    _I(
        "m.xdut.x61.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08661518163288953,
        0.893473216666918,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08343243710933416,
        0.8955069846474628,
    ),
]
_MILLER_NEGATED = [
    _I(
        "m.xdut.x97.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        1.158e-05,
        3.98e-06,
        1.0,
        -0.02004132430004788,
        1.05302757319534,
    ),
    _I(
        "m.xdut.x82.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4e-06,
        1e-06,
        9.4e-07,
        1.4619999999999999e-05,
        1.0,
        -0.01275939059627003,
        1.0391607545952921,
    ),
    _I(
        "m.xdut.x61.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08629420494545907,
        0.8978516253828243,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        7.5799999999999994e-06,
        1.2679999999999999e-05,
        1.0,
        -0.08947694946901442,
        0.8958178574022796,
    ),
]
# Of hand-written decks of three fingers, nfet_03v3, pfet_03v3 and nfet_06v0
# at scale 1: as their netlist states them; with GF's unmodified models;
# with one finger's instance without the scale, and another at 0.5; with an
# M device of the model beside them, which bypasses the subcircuit; with a
# command comment of a model file that alters a finger's delvto; and as a
# `.title *ng_script` line made the deck a script, which sourced the circuit
# at scale 0.
_BASELINE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_UNMODIFIED_MODELS = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.0,
        1.0,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.0,
        1.0,
    ),
]
_INSTANCE_WITHOUT_THE_SCALE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_WRONG_SCALE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.002450060546067779,
        1.011460696779389,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_DIRECT_M_DEVICE = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.m9",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.216e-05,
        1.0,
        0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.018635401198551532,
        1.0579297627554511,
    ),
]
_COMMAND_COMMENT_ALTER = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.004900121092135557,
        1.023698389950602,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        -0.07949882950156442,
        0.9040570837050388,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        0.0,
        1.0579297627554511,
    ),
]
_TITLE_SCRIPT_IN_THE_DECK = [
    _I(
        "m.xdut.x2.m0",
        "BSIM4v5",
        "nfet_06v0.1",
        4e-06,
        7.000000000000001e-07,
        1.0999999999999998e-06,
        3.2999999999999997e-06,
        1.0,
        -0.0,
        1.0,
    ),
    _I(
        "m.xdut.x1.m0",
        "BSIM4v5",
        "pfet_03v3.9",
        8e-06,
        5e-07,
        2.48e-06,
        1.778e-05,
        1.0,
        0.0,
        1.0,
    ),
    _I(
        "m.xdut.x0.m0",
        "BSIM4v5",
        "nfet_03v3.9",
        4.9999999999999996e-06,
        5e-07,
        9.4e-07,
        1.2159999999999999e-05,
        1.0,
        -0.0,
        1.0,
    ),
]


# What `show m` wrote, after `set show_exact`, of decks of the review of the
# merge request that added the check, at scale 1 but where it says: of the
# same three fingers, of which a command comment's `alter` of the first
# deck set x0's mulu0 to 1e308, which no finger's estimate is near;
_HUGE_MOBILITY = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.x0.m0\n"
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n"
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05  1.2159999999999999e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto -0.0049001210921355573 -0.079498829501564422 -0.018635401198551532\n"
    "      mulu0     1.023698389950602   0.90405708370503879                1e+308\n"
    "\n"
)
# of the second, whose x2, an nfet_06v0 of SA 0.5 um and SB 2.5 um, has the
# reference's OD for all its other SA and SB, so that ngspice shifts it by
# none, and Python's shift at scale 1 is 2.2e-18 V, of the rounding;
_REFERENCE_OD = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.x0.m0\n"
    "      model nfet_06v0.0 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  9.9999999999999995e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  4.9999999999999998e-07              2.48e-06               9.4e-07\n"
    "         sb  2.4999999999999998e-06  1.7779999999999999e-05  1.2159999999999999e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto                     0 -0.079498829501564422 -0.018635401198551532\n"
    "      mulu0                     1   0.90405708370503879    1.0579297627554511\n"
    "\n"
)
# and of the first's three fingers at scale 0.3333333333333333, which its
# netlist wrote in full.
_A_THIRD = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.x0.m0\n"
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n"
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05  1.2159999999999999e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto -0.0016333736973785191 -0.026499609833854812 -0.0062118003995171771\n"
    "      mulu0    1.0075578649031651   0.96543143976730239     1.018275460869279\n"
    "\n"
)

# x0 of `_HUGE_MOBILITY`, as `show` listed it, whose mulu0 is 1e308.
_HUGE_X0 = _I(
    "m.xdut.x0.m0",
    "BSIM4v5",
    "nfet_03v3.9",
    4.9999999999999996e-06,
    4.9999999999999998e-07,
    9.4e-07,
    1.2159999999999999e-05,
    1.0,
    -0.018635401198551532,
    1e308,
)
# x2 of `_REFERENCE_OD`, as `show` listed it, of the reference's OD.
_REFERENCE_X2 = _I(
    "m.xdut.x2.m0",
    "BSIM4v5",
    "nfet_06v0.0",
    3.9999999999999998e-06,
    9.9999999999999995e-07,
    4.9999999999999998e-07,
    2.4999999999999998e-06,
    1.0,
    0.0,
    1.0,
)

# What `show m : w l sa sb nf delvto mulu0` wrote after `set show_exact` of
# the deck with an M device beside the three fingers: two blocks.
_SHOWN = (
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x2.m0 m.xdut.x1.m0 m.xdut.m9\n"
    "      model nfet_06v0.1 pfet_03v3.9 nfet_03v3.9\n"
    "          w  3.9999999999999998e-06  7.9999999999999996e-06  4.9999999999999996e-06\n"
    "          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07\n"
    "         sa  1.0999999999999998e-06              2.48e-06               9.4e-07\n"
    "         sb  3.2999999999999997e-06  1.7779999999999999e-05             1.216e-05\n"
    "         nf                     1                     1                     1\n"
    "     delvto -0.0049001210921355573 -0.079498829501564422                     0\n"
    "      mulu0     1.023698389950602   0.90405708370503879                     1\n"
    "\n"
    " BSIM4v5: Berkeley Short Channel IGFET Model-4\n"
    "     device m.xdut.x0.m0\n"
    "      model nfet_03v3.9\n"
    "          w  4.9999999999999996e-06\n"
    "          l  4.9999999999999998e-07\n"
    "         sa               9.4e-07\n"
    "         sb  1.2159999999999999e-05\n"
    "         nf                     1\n"
    "     delvto -0.018635401198551532\n"
    "      mulu0    1.0579297627554511\n"
    "\n"
)
_LINES = _SHOWN.split("\n")
# `_SHOWN` with a line that the check doesn't read, by what was done to it.
_REFUSED = {
    "a line before": "No matching instances or models\n" + _SHOWN,
    "a row left out": "\n".join(_LINES[:4] + _LINES[5:]),
    "rows in another order": "\n".join(
        _LINES[:3] + [_LINES[4], _LINES[3]] + _LINES[5:]
    ),
    "a value short": _SHOWN.replace("   0.90405708370503879", ""),
    "no number": _SHOWN.replace("-0.079498829501564422", "?????????"),
    "not a finite number": _SHOWN.replace("1.0579297627554511", "nan"),
    "no end of a block": _SHOWN.rstrip("\n") + "\n",
    "a row of another name": _SHOWN.replace(
        "      model nfet_03v3.9\n", "     models nfet_03v3.9\n"
    ),
}

# The parameters that `show m : w l sa sb nf delvto mulu0` lists, in its
# order, after each instance's name and model.
_PARAMETERS = ("w", "l", "sa", "sb", "nf", "delvto", "mulu0")


def _number(value: float) -> str:
    """`value` as `show` lists it after `set show_exact`: digits that read
    back as the same double, repr's, and an infinity as a number beyond a
    double's range, which reads as one, as no listing writes "inf"."""
    if math.isnan(value):
        raise ValueError("no listing gives a NaN, which the crate's tests hold")
    if math.isinf(value):
        return "1e+400" if value > 0 else "-1e+400"
    return repr(value)


def _written(instances: Sequence[_I]) -> bytes:
    """`instances` as `show m : w l sa sb nf delvto mulu0`, after `set
    show_exact`, lists them: a block of each run of instances of one device,
    its header, a row of their names, one of their models and one of each
    parameter, and an empty line."""
    text = ""
    for device, run in itertools.groupby(instances, key=lambda i: i.device):
        block = list(run)
        rows = [
            ("device", [i.name for i in block]),
            ("model", [i.model for i in block]),
            *((p, [_number(getattr(i, p)) for i in block]) for p in _PARAMETERS),
        ]
        text += f" {device}: Berkeley Short Channel IGFET Model-4\n"
        text += "".join(f"{name:>11}  {'  '.join(values)}\n" for name, values in rows)
        text += "\n"
    return text.encode()


@dataclasses.dataclass(frozen=True)
class _Case:
    """A session's result, its outputs by their names, and how a session
    simulated in process holds it: by the source that wrote it, of its
    seeds, with or without its sample's circuit with every dealt value
    negated, at its netlist's scales, and where given, to its netlist's
    counts."""

    outputs: Mapping[str, bytes]
    seeds: Sequence[int] = (1,)
    negated: bool = False
    scales: Sequence[float] = (1.0,)
    read_back: str = "show"
    mosfets: int | None = None
    fingers: int | None = None


def _of(
    own: Sequence[_I],
    scale: float | None = 1.0,
    negated: Sequence[_I] | None = None,
    *,
    mosfets: int | None = None,
    fingers: int | None = None,
) -> _Case:
    """Seed 1's read-back of `own`, and with `negated`, of its circuit with
    every dealt value negated, at `scale`, or none."""
    outputs = {"stress_1.show": _written(own)}
    if negated is not None:
        outputs["stress_1n.show"] = _written(negated)
    return _Case(
        outputs,
        negated=negated is not None,
        scales=() if scale is None else (scale,),
        mosfets=mosfets,
        fingers=fingers,
    )


def _cases() -> dict[str, _Case]:
    """Every case, by its name, of the tests below."""
    finger = _BUCK[0]
    # A finger whose diffusion runs SAREF on both sides.
    level = dataclasses.replace(finger, sa=4.4e-07, sb=4.4e-07, delvto=1e-19, mulu0=1.0)
    plain = dataclasses.replace(_BASELINE[1], sa=0.0, sb=0.0, delvto=0.0, mulu0=1.0)
    dropped = dataclasses.replace(_BASELINE[2], sa=0.0, delvto=0.0, mulu0=1.0)
    lost = [_BASELINE[0], _BASELINE[1], dropped]
    moved = [dataclasses.replace(_MILLER_NEGATED[0], sa=1e-06), *_MILLER_NEGATED[1:]]
    huge = _HUGE_MOBILITY.encode()
    third = {"stress_1.show": _A_THIRD.encode()}
    cases = {
        "the buck stage": _of(_BUCK),
        "the baseline": _of(_BASELINE),
        "the buck stage at scale 0.5": _of(_BUCK, 0.5),
        "a sample": _of(_MILLER_OWN, negated=_MILLER_NEGATED),
        "a sample alone": _of(_MILLER_OWN),
        "a sample without its negated read-back": _Case(
            {"stress_1.show": _written(_MILLER_OWN)}, negated=True
        ),
        "a sample negated of other instances": _of(
            _MILLER_OWN, negated=_MILLER_NEGATED[1:]
        ),
        "a sample negated of another sa": _of(_MILLER_OWN, negated=moved),
        "GF's unmodified models": _of(_UNMODIFIED_MODELS),
        "an instance without the scale": _of(_INSTANCE_WITHOUT_THE_SCALE),
        "a wrong scale": _of(_WRONG_SCALE),
        "an M device of the model": _of(_DIRECT_M_DEVICE),
        "a command comment's alter": _of(_COMMAND_COMMENT_ALTER),
        "a script that sourced the circuit at scale 0": _of(_TITLE_SCRIPT_IN_THE_DECK),
        "a BSIM3 instance": _of([dataclasses.replace(_BASELINE[0], device="BSIM3")]),
        "another model": _of([dataclasses.replace(_BASELINE[0], model="nfet_05v0.2")]),
        "a schematic's instance": _of([plain], None),
        "a schematic's instance shifted": _of(
            [dataclasses.replace(plain, delvto=1e-9)], None
        ),
        "a schematic's instance of two fingers": _of(
            [dataclasses.replace(plain, nf=2.0, sa=1e-6, sb=1e-6)], None
        ),
        "a finger without a scale": _of([_BASELINE[1]], None),
        "several scales": _Case(
            {"stress_1.show": _written(_BASELINE)}, scales=(1.0, 0.5, 1.0)
        ),
        "the reference's distance": _of([level]),
        "the reference's distance shifted": _of(
            [dataclasses.replace(level, delvto=1e-14)]
        ),
        "a huge mobility": _Case({"stress_1.show": huge}),
        "a huge mobility sampled": _Case(
            {"stress_1.show": huge, "stress_1n.show": huge}, negated=True
        ),
        "the reference's OD": _Case({"stress_1.show": _REFERENCE_OD.encode()}),
        "the reference's OD's x2": _of([_REFERENCE_X2]),
        "the reference's OD's x2 at scale 0.5": _of([_REFERENCE_X2], 0.5),
        "a third": _Case(third, scales=(0.3333333333333333,)),
        "a third at scale 1": _Case(third),
        "another source": _Case(
            {"stress_1.show": _written(_MILLER_OWN)}, read_back="other"
        ),
        "no read-back": _Case({}),
        "the baseline counted": _of(_BASELINE, mosfets=3, fingers=3),
        "a lost finger": _of(lost),
        "a lost finger counted": _of(lost, mosfets=3, fingers=3),
        "the baseline counted otherwise": _of(_BASELINE, mosfets=4, fingers=3),
        "two blocks": _Case({"stress_0.show": _SHOWN.encode()}, seeds=(0,)),
        "nothing listed": _Case({"stress_0.show": b""}, seeds=(0,)),
        "two blocks sampled": _Case(
            {"stress_3.show": _SHOWN.encode(), "stress_3n.show": _SHOWN.encode()},
            seeds=(3,),
            negated=True,
        ),
    }
    for relative in (1e-15, 2e-15, 1e-12):
        off = dataclasses.replace(finger, delvto=finger.delvto * (1 + relative))
        cases[f"a delvto off by {relative:g}"] = _of([off])
    for value in (math.inf, -math.inf):
        for field in ("delvto", "mulu0", "sa"):
            bad = dataclasses.replace(_HUGE_X0, **{field: value})
            cases[f"{field} {value!r}"] = _of([bad])
            cases[f"{field} {value!r} negated"] = _of([_HUGE_X0], negated=[bad])
    for name, text in _REFUSED.items():
        cases[name] = _Case({"stress_0.show": text.encode()}, seeds=(0,))
    return cases


def _cells() -> dict[str, stress.Coefficients]:
    pdk = pdk_testing.load("gf180mcuD")
    return {
        cell: c
        for cell, (_, c) in stress_estimates.cells(
            pdk, {part.name: part.stress for part in stress_estimates.load(pdk)}
        ).items()
    }


_CELLS = _cells()
_CASES = _cases()

# What ledare/sim/readback.py's `checked` gave of each case, before it went,
# as main 95a3a85d6 has it: its whole result, or its error's words, which
# the crate's are held to exactly, as the crate ports its words and its
# arithmetic operation for operation; and the words of its `raise_problems`
# of "a sample alone", which raise_problems is held to.
_RECORDED: dict[str, preparation.Checked | str] = {
    "the buck stage": preparation.Checked(
        instances=6, fingers=6, scales=frozenset({1.0}), problems=()
    ),
    "the baseline": preparation.Checked(
        instances=3, fingers=3, scales=frozenset({1.0}), problems=()
    ),
    "the buck stage at scale 0.5": preparation.Checked(
        instances=6,
        fingers=6,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: m.xdut.x255.m0 (nfet_03v3.8): delvto -0.03157102395814494, where the estimate at scale 0.5 gives -0.015785511979072468",
            "seed 1: m.xdut.x255.m0 (nfet_03v3.8): mulu0 1.100706593261383, where the estimate at scale 0.5 gives 1.0478948174100249",
            "seed 1: m.xdut.x254.m0 (nfet_03v3.8): delvto -0.03145112965182468, where the estimate at scale 0.5 gives -0.01572556482591234",
            "seed 1: m.xdut.x254.m0 (nfet_03v3.8): mulu0 1.1003241493103422, where the estimate at scale 0.5 gives 1.0477129317696567",
            "seed 1: m.xdut.x221.m0 (pfet_03v3.8): delvto -0.090241486616425, where the estimate at scale 0.5 gives -0.045120743308212495",
            "seed 1: m.xdut.x221.m0 (pfet_03v3.8): mulu0 0.8932529681438948, where the estimate at scale 0.5 gives 0.9430120247540207",
            "seed 1: m.xdut.x161.m0 (pfet_03v3.8): delvto -0.09788306255281973, where the estimate at scale 0.5 gives -0.04894153127640986",
            "seed 1: m.xdut.x161.m0 (pfet_03v3.8): mulu0 0.884213716016097, where the estimate at scale 0.5 gives 0.9381863292049818",
            "seed 1: m.xdut.x75.m0 (pfet_03v3.8): delvto -0.1051312670356597, where the estimate at scale 0.5 gives -0.05256563351782987",
            "seed 1: m.xdut.x75.m0 (pfet_03v3.8): mulu0 0.8756397846255599, where the estimate at scale 0.5 gives 0.9336090498057449",
            "seed 1: m.xdut.x0.m0 (pfet_03v3.8): delvto -0.1048787130517295, where the estimate at scale 0.5 gives -0.052439356525864775",
            "seed 1: m.xdut.x0.m0 (pfet_03v3.8): mulu0 0.8759385317891851, where the estimate at scale 0.5 gives 0.9337685389800052",
        ),
    ),
    "a sample": preparation.Checked(
        instances=4, fingers=4, scales=frozenset({1.0}), problems=()
    ),
    "a sample alone": preparation.Checked(
        instances=4,
        fingers=4,
        scales=frozenset({0.821250820843, 0.965042312165, 1.0, 1.00185632888}),
        problems=(
            "seed 1: m.xdut.x97.m0 (nfet_03v3.9): delvto -0.01396306722688838, where the estimate at scale 1 gives -0.01700219576346813",
            "seed 1: m.xdut.x97.m0 (nfet_03v3.9): mulu0 1.0513377271457172, where the estimate at scale 1 gives 1.0521826501705283",
            "seed 1: m.xdut.x61.m0 (pfet_03v3.9): delvto -0.08661518163288953, where the estimate at scale 1 gives -0.0864546932891743",
            "seed 1: m.xdut.x61.m0 (pfet_03v3.9): mulu0 0.893473216666918, where the estimate at scale 1 gives 0.8956624210248711",
            "seed 1: m.xdut.x0.m0 (pfet_03v3.9): delvto -0.08343243710933416, where the estimate at scale 1 gives -0.0864546932891743",
            "seed 1: m.xdut.x0.m0 (pfet_03v3.9): mulu0 0.8955069846474628, where the estimate at scale 1 gives 0.8956624210248711",
        ),
    ),
    "a sample without its negated read-back": "the result has no stress_1n.show",
    "a sample negated of other instances": preparation.Checked(
        instances=0,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: its circuit with the dealt values negated has other instances",
        ),
    ),
    "a sample negated of another sa": preparation.Checked(
        instances=4,
        fingers=4,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: m.xdut.x97.m0 (nfet_03v3.9): sa 1.158e-05, and 1e-06 with the dealt values negated",
        ),
    ),
    "GF's unmodified models": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({0.0}),
        problems=(
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): delvto -0.0, where the estimate at scale 1 gives -0.004900121092135557",
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): mulu0 1.0, where the estimate at scale 1 gives 1.0236983899506018",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): delvto -0.0, where the estimate at scale 1 gives -0.07949882950156442",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 0.9040570837050388",
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto -0.0, where the estimate at scale 1 gives -0.018635401198551532",
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 1.0579297627554511",
        ),
    ),
    "an instance without the scale": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({0.0, 1.0}),
        problems=(
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): delvto 0.0, where the estimate at scale 1 gives -0.07949882950156442",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 0.9040570837050388",
        ),
    ),
    "a wrong scale": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({0.5, 1.0}),
        problems=(
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): delvto -0.002450060546067779, where the estimate at scale 1 gives -0.004900121092135557",
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): mulu0 1.011460696779389, where the estimate at scale 1 gives 1.0236983899506018",
        ),
    ),
    "an M device of the model": preparation.Checked(
        instances=4,
        fingers=4,
        scales=frozenset({0.0, 1.0}),
        problems=(
            "seed 1: m.xdut.m9 (nfet_03v3.9): delvto 0.0, where the estimate at scale 1 gives -0.018635401198551532",
            "seed 1: m.xdut.m9 (nfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 1.0579297627554511",
        ),
    ),
    "a command comment's alter": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({0.0, 1.0}),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto 0.0, where the estimate at scale 1 gives -0.018635401198551532",
        ),
    ),
    "a script that sourced the circuit at scale 0": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({0.0}),
        problems=(
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): delvto -0.0, where the estimate at scale 1 gives -0.004900121092135557",
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): mulu0 1.0, where the estimate at scale 1 gives 1.0236983899506018",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): delvto 0.0, where the estimate at scale 1 gives -0.07949882950156442",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 0.9040570837050388",
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto -0.0, where the estimate at scale 1 gives -0.018635401198551532",
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 1.0579297627554511",
        ),
    ),
    "a BSIM3 instance": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1) is a BSIM3 instance, not BSIM4's",
        ),
    ),
    "another model": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x2.m0 (nfet_05v0.2): its model is no MOSFET class's cell's",
        ),
    ),
    "a schematic's instance": preparation.Checked(
        instances=1, fingers=0, scales=frozenset(), problems=()
    ),
    "a schematic's instance shifted": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): delvto 1e-09, where the estimate where it takes none gives 0.0",
        ),
    ),
    "a schematic's instance of two fingers": preparation.Checked(
        instances=1, fingers=0, scales=frozenset(), problems=()
    ),
    "a finger without a scale": preparation.Checked(
        instances=1,
        fingers=1,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9) has sa and sb, but its session's netlist carries no scale of the estimate",
        ),
    ),
    "several scales": preparation.Checked(
        instances=0,
        fingers=0,
        scales=frozenset(),
        problems=(
            "its netlist carries the estimate's scales 0.5 and 1, which the read-back can't tell apart: one a session",
        ),
    ),
    "the reference's distance": preparation.Checked(
        instances=1, fingers=1, scales=frozenset(), problems=()
    ),
    "the reference's distance shifted": preparation.Checked(
        instances=1,
        fingers=1,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x255.m0 (nfet_03v3.8): delvto 1e-14, where the estimate at scale 1 gives 0.0",
        ),
    ),
    "a huge mobility": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1e+308, which holds no finite comparison with the estimate at scale 1, 1.0579297627554511",
        ),
    ),
    "a huge mobility sampled": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1e+308 and 1e+308 with the dealt values negated, which holds no finite comparison with the estimate at scale 1, 1.0579297627554511",
        ),
    ),
    "the reference's OD": preparation.Checked(
        instances=3, fingers=3, scales=frozenset({1.0}), problems=()
    ),
    "the reference's OD's x2": preparation.Checked(
        instances=1, fingers=1, scales=frozenset(), problems=()
    ),
    "the reference's OD's x2 at scale 0.5": preparation.Checked(
        instances=1, fingers=1, scales=frozenset(), problems=()
    ),
    "a third": preparation.Checked(
        instances=3, fingers=3, scales=frozenset({0.3333333333333333}), problems=()
    ),
    "a third at scale 1": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({0.333333333333}),
        problems=(
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): delvto -0.0016333736973785191, where the estimate at scale 1 gives -0.004900121092135557",
            "seed 1: m.xdut.x2.m0 (nfet_06v0.1): mulu0 1.0075578649031651, where the estimate at scale 1 gives 1.0236983899506018",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): delvto -0.026499609833854812, where the estimate at scale 1 gives -0.07949882950156442",
            "seed 1: m.xdut.x1.m0 (pfet_03v3.9): mulu0 0.9654314397673024, where the estimate at scale 1 gives 0.9040570837050388",
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto -0.006211800399517177, where the estimate at scale 1 gives -0.018635401198551532",
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1.018275460869279, where the estimate at scale 1 gives 1.0579297627554511",
        ),
    ),
    "another source": "the session was read back by 'other', which isn't this run's source of ngspice's instances ('show')",
    "no read-back": "the result has no stress_1.show",
    "the baseline counted": preparation.Checked(
        instances=3, fingers=3, scales=frozenset({1.0}), problems=()
    ),
    "a lost finger": preparation.Checked(
        instances=3, fingers=2, scales=frozenset({1.0}), problems=()
    ),
    "a lost finger counted": preparation.Checked(
        instances=3,
        fingers=2,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: the stress applies to 2 of ngspice's instances, by their sa, sb and nf, where the netlist writes 3 such fingers",
        ),
    ),
    "the baseline counted otherwise": preparation.Checked(
        instances=3,
        fingers=3,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: ngspice built 3 BSIM4 instances, where the netlist writes 4 MOSFETs",
        ),
    ),
    "two blocks": preparation.Checked(
        instances=4,
        fingers=4,
        scales=frozenset({0.0, 1.0}),
        problems=(
            "seed 0: m.xdut.m9 (nfet_03v3.9): delvto 0.0, where the estimate at scale 1 gives -0.018635401198551532",
            "seed 0: m.xdut.m9 (nfet_03v3.9): mulu0 1.0, where the estimate at scale 1 gives 1.0579297627554511",
        ),
    ),
    "nothing listed": preparation.Checked(
        instances=0, fingers=0, scales=frozenset(), problems=()
    ),
    "two blocks sampled": preparation.Checked(
        instances=4,
        fingers=4,
        scales=frozenset({0.0, 1.0}),
        problems=(
            "seed 3: m.xdut.m9 (nfet_03v3.9): delvto 0.0 and 0.0 with the dealt values negated, where the estimate at scale 1 gives -0.018635401198551532",
            "seed 3: m.xdut.m9 (nfet_03v3.9): mulu0 1.0 and 1.0 with the dealt values negated, where the estimate at scale 1 gives 1.0579297627554511",
        ),
    ),
    "a delvto off by 1e-15": preparation.Checked(
        instances=1, fingers=1, scales=frozenset({1.0}), problems=()
    ),
    "a delvto off by 2e-15": preparation.Checked(
        instances=1, fingers=1, scales=frozenset({1.0}), problems=()
    ),
    "a delvto off by 1e-12": preparation.Checked(
        instances=1,
        fingers=1,
        scales=frozenset({1.0}),
        problems=(
            "seed 1: m.xdut.x255.m0 (nfet_03v3.8): delvto -0.031571023958176514, where the estimate at scale 1 gives -0.031571023958144935",
        ),
    ),
    "delvto inf": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=("seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto inf, not finite",),
    ),
    "delvto inf negated": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto inf with the dealt values negated, not finite",
        ),
    ),
    "mulu0 inf": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=("seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 inf, not finite",),
    ),
    "mulu0 inf negated": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 inf with the dealt values negated, not finite",
        ),
    ),
    "sa inf": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=("seed 1: m.xdut.x0.m0 (nfet_03v3.9): sa inf, not finite",),
    ),
    "sa inf negated": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): sa inf with the dealt values negated, not finite",
        ),
    ),
    "delvto -inf": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=("seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto -inf, not finite",),
    ),
    "delvto -inf negated": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): delvto -inf with the dealt values negated, not finite",
        ),
    ),
    "mulu0 -inf": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=("seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 -inf, not finite",),
    ),
    "mulu0 -inf negated": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 -inf with the dealt values negated, not finite",
        ),
    ),
    "sa -inf": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=("seed 1: m.xdut.x0.m0 (nfet_03v3.9): sa -inf, not finite",),
    ),
    "sa -inf negated": preparation.Checked(
        instances=1,
        fingers=0,
        scales=frozenset(),
        problems=(
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): sa -inf with the dealt values negated, not finite",
        ),
    ),
    "a line before": "stress_0.show: line 1: not a block's header: 'No matching instances or models'",
    "a row left out": "stress_0.show: line 5: not the block's row of l: '         sa  1.0999999999999998e-06              2.48e-06               9.4e-07'",
    "rows in another order": "stress_0.show: line 4: not the block's row of w: '          l  7.0000000000000007e-07  4.9999999999999998e-07  4.9999999999999998e-07'",
    "a value short": "stress_0.show: line 10: not a value of each of the block's instances: '      mulu0     1.023698389950602                     1'",
    "no number": "stress_0.show: line 9: '?????????' is no number: '     delvto -0.0049001210921355573 ?????????                     0'",
    "not a finite number": "stress_0.show: line 21: 'nan' is no number: '      mulu0    nan'",
    "no end of a block": "stress_0.show: line 22: not the empty line that ends a block: its end",
    "a row of another name": "stress_0.show: line 14: not the block's row of model: '     models nfet_03v3.9'",
}
_RAISED = "session 1: ngspice didn't simulate Ledare's estimate of each finger's stress as its netlist states it: seed 1: m.xdut.x97.m0 (nfet_03v3.9): delvto -0.01396306722688838, where the estimate at scale 1 gives -0.01700219576346813 (and 5 more)"


def _held(case: _Case) -> preparation.Checked:
    return preparation.checked(
        case.outputs,
        case.read_back,
        case.seeds,
        case.negated,
        case.scales,
        _CELLS,
        mosfets=case.mosfets,
        fingers=case.fingers,
    )


def _check(
    own: Sequence[_I],
    scale: float | None = 1.0,
    negated: Sequence[_I] | None = None,
) -> preparation.Checked:
    return _held(_of(own, scale, negated))


class RecordedTest(unittest.TestCase):
    def test_every_case_gives_what_readback_py_gave(self) -> None:
        """Each case's whole result, or its error's words, as readback.py's
        `checked` gave them of the same outputs before it went."""
        self.assertEqual(set(_CASES), set(_RECORDED))
        for name, case in _CASES.items():
            with self.subTest(case=name):
                recorded = _RECORDED[name]
                if isinstance(recorded, str):
                    with self.assertRaises(readback.ReadbackError) as raised:
                        _held(case)
                    self.assertEqual(str(raised.exception), recorded)
                else:
                    self.assertEqual(_held(case), recorded)


class CheckTest(unittest.TestCase):
    def test_fingers_as_their_netlist_states_them_pass(self) -> None:
        for name, records in (("buck stage", _BUCK), ("baseline", _BASELINE)):
            with self.subTest(case=name):
                found = _check(records)
                self.assertEqual(found.problems, ())
                self.assertEqual(
                    (found.instances, found.fingers), (len(records), len(records))
                )
                self.assertEqual(found.scales, frozenset({1.0}))

    def test_another_scale_fails_every_finger_and_shows_ngspices(self) -> None:
        found = _check(_BUCK, 0.5)
        self.assertEqual(len(found.problems), 2 * len(_BUCK))
        self.assertIn(
            "seed 1: m.xdut.x255.m0 (nfet_03v3.8): delvto -0.03157102395814494, "
            "where the estimate at scale 0.5 gives -0.015785511979072468",
            found.problems,
        )
        self.assertEqual(found.scales, frozenset({1.0}))

    def test_a_sample_is_the_mean_of_its_circuit_and_the_negated_one(self) -> None:
        found = _check(_MILLER_OWN, negated=_MILLER_NEGATED)
        self.assertEqual(found.problems, ())
        self.assertEqual((found.instances, found.fingers), (4, 4))
        self.assertEqual(found.scales, frozenset({1.0}))
        # Alone, a sample's delvto and mulu0 hold its mismatch too, but a
        # dummy's, which no dealt value moves (of x82, its circuit's and the
        # negated one's are the same).
        self.assertEqual(_MILLER_OWN[1], _MILLER_NEGATED[1])
        self.assertEqual(len(_check(_MILLER_OWN).problems), 6)
        # Without its negated read-back, it fails (a read-back of none of a
        # sample's tags, the crate's tests).
        with self.assertRaisesRegex(
            readback.ReadbackError, "^the result has no stress_1n.show$"
        ):
            _held(_CASES["a sample without its negated read-back"])
        # And where the negated circuit's instances or geometry differ.
        self.assertEqual(
            _check(_MILLER_OWN, negated=_MILLER_NEGATED[1:]).problems,
            ("seed 1: its circuit with the dealt values negated has other instances",),
        )
        moved = [
            dataclasses.replace(_MILLER_NEGATED[0], sa=1e-06),
            *_MILLER_NEGATED[1:],
        ]
        self.assertIn(
            "seed 1: m.xdut.x97.m0 (nfet_03v3.9): sa 1.158e-05, and 1e-06 with the "
            "dealt values negated",
            _check(_MILLER_OWN, negated=moved).problems,
        )

    def test_a_deck_that_simulates_a_finger_otherwise_fails(self) -> None:
        for name, records, failing in (
            ("GF's unmodified models", _UNMODIFIED_MODELS, 6),
            ("an instance without the scale", _INSTANCE_WITHOUT_THE_SCALE, 2),
            ("a wrong scale", _WRONG_SCALE, 2),
            ("an M device of the model", _DIRECT_M_DEVICE, 2),
            ("a command comment's alter", _COMMAND_COMMENT_ALTER, 1),
            (
                "a script that sourced the circuit at scale 0",
                _TITLE_SCRIPT_IN_THE_DECK,
                6,
            ),
        ):
            with self.subTest(case=name):
                self.assertEqual(len(_check(records).problems), failing)
        self.assertEqual(_check(_WRONG_SCALE).scales, frozenset({0.5, 1.0}))
        self.assertIn(
            "seed 1: m.xdut.m9 (nfet_03v3.9): delvto 0.0, where the estimate at "
            "scale 1 gives -0.018635401198551532",
            _check(_DIRECT_M_DEVICE).problems,
        )

    def test_only_bsim4_instances_of_a_class_cells_model(self) -> None:
        bsim3 = dataclasses.replace(_BASELINE[0], device="BSIM3")
        other = dataclasses.replace(_BASELINE[0], model="nfet_05v0.2")
        self.assertEqual(
            _check([bsim3]).problems,
            ("seed 1: m.xdut.x2.m0 (nfet_06v0.1) is a BSIM3 instance, not BSIM4's",),
        )
        self.assertEqual(
            _check([other]).problems,
            (
                "seed 1: m.xdut.x2.m0 (nfet_05v0.2): its model is no MOSFET class's cell's",
            ),
        )

    def test_a_schematics_instances_take_no_stress(self) -> None:
        """Of a session whose netlist carries no scale, an instance without
        sa and sb takes none, (0, 1); one with them is refused."""
        plain = dataclasses.replace(_BASELINE[1], sa=0.0, sb=0.0, delvto=0.0, mulu0=1.0)
        found = _check([plain], None)
        self.assertEqual(
            (found.problems, found.fingers, found.scales), ((), 0, frozenset())
        )
        self.assertEqual(
            len(_check([dataclasses.replace(plain, delvto=1e-9)], None).problems), 1
        )
        self.assertEqual(
            len(
                _check(
                    [dataclasses.replace(plain, nf=2.0, sa=1e-6, sb=1e-6)], None
                ).problems
            ),
            0,
        )
        self.assertEqual(
            _check([_BASELINE[1]], None).problems,
            (
                "seed 1: m.xdut.x1.m0 (pfet_03v3.9) has sa and sb, but its "
                "session's netlist carries no scale of the estimate",
            ),
        )

    def test_a_session_of_several_scales_is_refused(self) -> None:
        found = _held(_CASES["several scales"])
        self.assertEqual(
            found.problems,
            (
                "its netlist carries the estimate's scales 0.5 and 1, which the "
                "read-back can't tell apart: one a session",
            ),
        )

    def test_values_are_held_to_their_terms_rounding(self) -> None:
        (finger,) = _BUCK[:1]
        for relative, passes in ((1e-15, True), (2e-15, True), (1e-12, False)):
            with self.subTest(relative=relative):
                moved = dataclasses.replace(
                    finger, delvto=finger.delvto * (1 + relative)
                )
                self.assertEqual(_check([moved]).problems == (), passes)
        # A finger whose diffusion runs SAREF on both sides shifts by none, by
        # cancellation: held to its terms' rounding, not to its own 0.
        reference = 4.4e-07
        level = dataclasses.replace(
            finger, sa=reference, sb=reference, delvto=1e-19, mulu0=1.0
        )
        self.assertEqual(_check([level]).problems, ())
        self.assertEqual(
            len(_check([dataclasses.replace(level, delvto=1e-14)]).problems), 1
        )

    def test_a_value_beyond_any_finite_comparison_fails(self) -> None:
        """A mulu0 of 1e308, in both of a sample's read-backs or in one,
        overflows their mean and the bound's size, and inf > inf would pass
        it: a comparison that isn't finite fails, and so does a value that
        isn't."""
        problem = (
            "seed 1: m.xdut.x0.m0 (nfet_03v3.9): mulu0 1e+308, which holds no "
            "finite comparison with the estimate at scale 1, 1.0579297627554511"
        )
        self.assertEqual(_held(_CASES["a huge mobility"]).problems, (problem,))
        sampled = _held(_CASES["a huge mobility sampled"]).problems
        self.assertEqual(len(sampled), 1)
        self.assertIn(
            "mulu0 1e+308 and 1e+308 with the dealt values negated", sampled[0]
        )
        for value in (math.inf, -math.inf):
            with self.subTest(value=value):
                for field in ("delvto", "mulu0", "sa"):
                    bad = dataclasses.replace(_HUGE_X0, **{field: value})
                    self.assertEqual(
                        _check([bad]).problems,
                        (
                            f"seed 1: m.xdut.x0.m0 (nfet_03v3.9): {field} {value!r}, "
                            "not finite",
                        ),
                    )
                    self.assertEqual(
                        _check([_HUGE_X0], negated=[bad]).problems,
                        (
                            f"seed 1: m.xdut.x0.m0 (nfet_03v3.9): {field} {value!r} "
                            "with the dealt values negated, not finite",
                        ),
                    )

    def test_a_finger_of_the_references_od_shows_no_scale(self) -> None:
        """A finger whose shift at scale 1 is within the comparison's bound
        of 0, of SA and SB at the reference's distance or of other SA and SB
        whose OD is the reference's, passes, and shows no scale, as every
        scale gives its delvto; the others show theirs."""
        found = _held(_CASES["the reference's OD"])
        self.assertEqual(found.problems, ())
        self.assertEqual((found.instances, found.fingers), (3, 3))
        self.assertEqual(found.scales, frozenset({1.0}))
        x2 = _REFERENCE_X2
        unit, _ = stress.shift(_CELLS["nfet_06v0"], x2.w, x2.l, x2.sa, x2.sb)
        self.assertLess(abs(unit), 1e-17)
        self.assertEqual(_check([x2]).scales, frozenset())
        self.assertEqual(_check([x2], 0.5).scales, frozenset())

    def test_the_scale_is_shown_in_full(self) -> None:
        """The scale that the fingers' delvto shows is the session's, as it
        is, where each one's is the estimate's at it, not to 12 digits,
        which a choice of 1/3 isn't."""
        found = _held(_CASES["a third"])
        self.assertEqual(found.problems, ())
        self.assertEqual(found.scales, frozenset({0.3333333333333333}))
        # Held to the session's scale 1, it fails, and shows its ratio.
        other = _held(_CASES["a third at scale 1"])
        self.assertEqual(len(other.problems), 6)
        self.assertEqual(other.scales, frozenset({0.333333333333}))


def _waveforms() -> dict[str, bytes]:
    return {"1_0.raw": b"", "1n_0.raw": b"", "2_0.raw": b"", "m0_3_1.raw": b""}


class ReadingTest(unittest.TestCase):
    def test_a_results_seeds(self) -> None:
        self.assertEqual(preparation.seeds(_waveforms()), [1, 2])
        self.assertEqual(preparation.seeds([]), [])

    def test_a_session_is_read_by_the_source_that_wrote_it(self) -> None:
        with self.assertRaisesRegex(
            readback.ReadbackError,
            "read back by 'other', .* source of ngspice's instances \\('show'\\)",
        ):
            _held(_CASES["another source"])
        with self.assertRaisesRegex(
            readback.ReadbackError, "^the result has no stress_1.show$"
        ):
            _held(_CASES["no read-back"])
        failing = _held(_CASES["a sample alone"])
        with self.assertRaises(readback.ReadbackError) as raised:
            preparation.raise_problems(failing, "session 1")
        self.assertRegex(
            str(raised.exception),
            r"^session 1: ngspice didn't simulate .* seed 1: m.xdut.x97.m0 "
            r"\(nfet_03v3.9\): delvto .* \(and 5 more\)$",
        )
        self.assertEqual(str(raised.exception), _RAISED)
        preparation.raise_problems(preparation.Checked(instances=4), "session 1")

    def test_the_counts_hold_that_every_finger_reached_ngspice(self) -> None:
        """ngspice's count of BSIM4 instances, and of those that the stress
        applies to by their sa, sb and nf as ngspice has them, must be the
        netlist's: a finger whose sa didn't reach ngspice takes no stress
        there, which its own record passes, but the count fails it."""
        self.assertEqual(_held(_CASES["the baseline counted"]).problems, ())
        self.assertEqual(_held(_CASES["a lost finger"]).problems, ())
        self.assertEqual(
            _held(_CASES["a lost finger counted"]).problems,
            (
                "seed 1: the stress applies to 2 of ngspice's instances, by their "
                "sa, sb and nf, where the netlist writes 3 such fingers",
            ),
        )
        self.assertEqual(
            _held(_CASES["the baseline counted otherwise"]).problems,
            (
                "seed 1: ngspice built 3 BSIM4 instances, where the netlist writes "
                "4 MOSFETs",
            ),
        )


class ShownTest(unittest.TestCase):
    def test_every_instance_that_show_lists_is_read(self) -> None:
        """Of both blocks, every instance, the M device's among them, which
        bypasses the subcircuit and takes no stress; of a sample's tag too;
        and nothing, where `show` listed nothing."""
        found = _held(_CASES["two blocks"])
        self.assertEqual((found.instances, found.fingers), (4, 4))
        self.assertEqual(
            found.problems,
            (
                "seed 0: m.xdut.m9 (nfet_03v3.9): delvto 0.0, where the estimate "
                "at scale 1 gives -0.018635401198551532",
                "seed 0: m.xdut.m9 (nfet_03v3.9): mulu0 1.0, where the estimate "
                "at scale 1 gives 1.0579297627554511",
            ),
        )
        sampled = _held(_CASES["two blocks sampled"])
        self.assertEqual((sampled.instances, sampled.fingers), (4, 4))
        self.assertEqual(
            [p[: p.index(", where")] for p in sampled.problems],
            [
                "seed 3: m.xdut.m9 (nfet_03v3.9): delvto 0.0 and 0.0 with the dealt "
                "values negated",
                "seed 3: m.xdut.m9 (nfet_03v3.9): mulu0 1.0 and 1.0 with the dealt "
                "values negated",
            ],
        )
        self.assertEqual(_held(_CASES["nothing listed"]), preparation.Checked())

    def test_any_line_that_it_doesnt_read_is_refused(self) -> None:
        for name, error in (
            ("a line before", "line 1: not a block's header"),
            ("a row left out", "line 5: not the block's row of l"),
            ("rows in another order", "line 4: not the block's row of w"),
            ("a value short", "line 10: not a value of each of the block's instances"),
            ("no number", "line 9: '\\?\\?\\?\\?\\?\\?\\?\\?\\?' is no number"),
            ("not a finite number", "line 21: 'nan' is no number"),
            (
                "no end of a block",
                "line 22: not the empty line that ends a block: its end",
            ),
            ("a row of another name", "line 14: not the block's row of model"),
        ):
            with self.subTest(case=name):
                with self.assertRaisesRegex(
                    readback.ReadbackError, f"^stress_0.show: {error}"
                ):
                    _held(_CASES[name])


# `_SHOWN` with its second block's nf in Arabic-Indic digits, "١.٠".
_OTHER_DIGITS = _SHOWN.replace(
    "         nf                     1\n", "         nf  ١.٠\n"
)


class LimitsTest(unittest.TestCase):
    """A session's limits, where they differ from what the Python check that
    the crate replaced did, as main 95a3a85d6 has it, only where no session
    reaches them (`preparation.checked`): each held whole, with what the
    Python did instead."""

    def test_a_finger_of_no_width_takes_no_shift(self) -> None:
        """Its delvto 0 and mulu0 1 pass, as the crate's division by its
        width gives an infinite ratio, as the pools have always taken it;
        the Python raised a ZeroDivisionError."""
        zero = dataclasses.replace(_BASELINE[0], w=0.0, delvto=0.0, mulu0=1.0)
        self.assertEqual(
            _check([zero]),
            preparation.Checked(
                instances=1, fingers=1, scales=frozenset(), problems=()
            ),
        )

    def test_numbers_of_other_digits_are_refused(self) -> None:
        """The Python read the Arabic-Indic 1.0 as Python's `float` does, and
        held the listing as it held `_SHOWN`."""
        self.assertEqual(_OTHER_DIGITS.count("١.٠"), 1)
        with self.assertRaises(readback.ReadbackError) as raised:
            _held(_Case({"stress_0.show": _OTHER_DIGITS.encode()}, seeds=(0,)))
        self.assertEqual(
            str(raised.exception),
            "stress_0.show: line 19: '١.٠' is no number: '         nf  ١.٠'",
        )

    def test_a_listing_that_isnt_utf8_is_refused(self) -> None:
        """The Python raised a UnicodeDecodeError."""
        with self.assertRaises(readback.ReadbackError) as raised:
            _held(_Case({"stress_1.show": b"\xff\n"}))
        self.assertEqual(
            str(raised.exception),
            "stress_1.show isn't UTF-8: invalid utf-8 sequence of 1 bytes from index 0",
        )

    def test_seeds_and_counts_are_a_sessions_uint32(self) -> None:
        """A name of a seed beyond uint32 names none, as the pools take it,
        where the Python gave 4294967296; and a negative count or seed, or
        one beyond uint32, raises an OverflowError, where the Python named
        the count in a problem and found no read-back of the seed."""
        self.assertEqual(
            preparation.seeds(["4294967296_0.raw", "1_0.raw", "4294967295_0.raw"]),
            [1, 4294967295],
        )
        baseline = _CASES["the baseline"]
        for case in (
            dataclasses.replace(baseline, mosfets=-1),
            dataclasses.replace(baseline, fingers=2**32),
            dataclasses.replace(baseline, seeds=(-1,)),
            dataclasses.replace(baseline, seeds=(2**32,)),
        ):
            with self.subTest(case=case):
                with self.assertRaises(OverflowError):
                    _held(case)


if __name__ == "__main__":
    unittest.main()
