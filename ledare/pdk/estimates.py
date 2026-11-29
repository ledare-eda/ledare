# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's estimates of what a PDK doesn't publish (estimates.proto), apart
from the PDK's descriptor and sign-off file, which hold the PDK's answers
alone (docs/decisions/pdks_and_tools.md, "Estimates").

Each PDK's are in `ledare/pdk/<pdk>_estimates.txtpb`, each compiled to a
binary of its own, `<pdk>_<name>.binpb`, of which a build step extracts
the part that programs read, `<pdk>_<name>_read.binpb`, its figure and the
words that results quote, in a library of its own,
`//ledare/pdk:<pdk>_<name>`, on which only the programs that read it
depend, so that an edit of one reruns its readers alone, and an edit of
what they don't read, as its citations, none of them. A program loads
those that it reads by their names (`load`): each that `ESTIMATES` in
ledare/listing.bzl gives the PDK must be in its runfiles, and one that
it doesn't give the PDK loads nothing, so that a program's estimates
never depend on what its dependencies happen to carry. This module knows
of no estimate: a program reads `ESTIMATES` through a listing of the kind
that it reads, generated (estimates.bzl), as mismatch_estimates.py does
of a mismatch, so that an estimate of another kind reruns none of it.

Every result that rests on an estimate names it, how far to trust it and
what it rests on, in the words of `FIRMNESS`, `ESTIMATED` and `BASIS`:
"Ledare's estimated resistor mismatch (another PDK's figure: SKY130's
res_high_po and res_xhigh_po)".
"""

from __future__ import annotations

import functools
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path
from typing import NamedTuple, TypeVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.pdk import estimate_part_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.sim import mismatch

_Estimate = TypeVar("_Estimate", bound=Message)

# How far to trust an estimate, in the words that the results quote: of the
# estimate, and before its phrase.
FIRMNESS = {
    estimate_part_pb2.MEASURED: "Ledare's estimate",
    estimate_part_pb2.ROUGH: "Ledare's rough estimate",
}
ESTIMATED = {
    estimate_part_pb2.MEASURED: "Ledare's estimated",
    estimate_part_pb2.ROUGH: "Ledare's roughly estimated",
}

# What an estimate rests on, in the words that the results quote.
BASIS = {
    estimate_part_pb2.SAME_PDK_FIGURE: "the same PDK's figure",
    estimate_part_pb2.OTHER_PDK_FIGURE: "another PDK's figure",
    estimate_part_pb2.OTHER_PDK_RULE: "another PDK's rule",
    estimate_part_pb2.OTHER_PDK_MODEL_RANGE: "another PDK's model range",
    estimate_part_pb2.OTHER_PDK_FORMULA: "another PDK's formula",
    estimate_part_pb2.MEASUREMENT: "a published measurement",
    estimate_part_pb2.RULE_OF_THUMB: "a rule of thumb",
}

# The bases of which an estimate may be "Ledare's estimate", a measured
# figure of a like device; of any other, it is "Ledare's rough estimate".
MEASURED_BASES = (
    estimate_part_pb2.SAME_PDK_FIGURE,
    estimate_part_pb2.OTHER_PDK_FIGURE,
    estimate_part_pb2.MEASUREMENT,
)


class Listed(NamedTuple):
    """An estimate as `ESTIMATES` gives it: the PDKs that have it, what it
    fills (`PdkEstimate.fills`), the field of the catalogue (`Signoff`) whose
    answer it fills, of a check's figures, the names of its figures, where
    it has several, and their unit, "" for a rule's."""

    pdks: tuple[str, ...]
    fills: str
    answers: str
    figures: tuple[str, ...]
    unit: str


def listed(
    listing: Mapping[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]],
) -> dict[str, Listed]:
    """A generated listing's `ESTIMATES` (estimates.bzl), by each
    estimate's name."""
    return {name: Listed(*entry) for name, entry in listing.items()}


def library(pdk: str, name: str, whole: bool = False) -> str:
    """The library that carries `pdk`'s estimate `name`: the part that a
    program reads, or the whole."""
    return f"//ledare/pdk:{pdk}_{name}" + ("_whole" if whole else "")


@functools.cache
def _file(pdk: str, name: str, whole: bool) -> bytes:
    path = f"_main/ledare/pdk/{pdk}_{name}{'' if whole else '_read'}.binpb"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{path}, compiled from ledare/pdk/{pdk}_estimates.txtpb, is not "
            f"in the runfiles; {pdk}'s estimate {name} is "
            f"{library(pdk, name, whole)}'s"
        )
    return Path(located).read_bytes()


def load(
    pdk: pdk_lib.Pdk,
    names: Sequence[str],
    listing: Mapping[str, Listed],
    message: type[_Estimate],
    whole: bool = False,
) -> list[_Estimate]:
    """`pdk`'s estimates of `names`, in their order, as `listing` gives
    them, each a `message`: each that it gives the PDK, from its library,
    which must be in the runfiles; one that it doesn't give the PDK loads
    nothing. A name that `listing` doesn't have is an error. Each is the
    part that a program reads, its figure and the words that results
    quote, which a build step extracts (`estimate_part`), or with `whole`,
    for the estimates' test, the whole, with its citations, its derivation,
    its spread and its pins. A program that loads no sign-off file reads it
    as an `EstimatePart` (estimate_part.proto), one that does as a
    `PdkEstimate` (estimates.proto), whose `signoff` is the catalogue's; an
    estimate with a field that `message` doesn't carry, which it would drop,
    is an error."""
    unknown = [name for name in names if name not in listing]
    if unknown:
        raise ValueError(
            f"no estimate is named {', '.join(unknown)} here: ESTIMATES in "
            "ledare/listing.bzl names each, with what it fills"
        )
    return [
        parsed(pdk.name, name, _file(pdk.name, name, whole), message)
        for name in names
        if pdk.name in listing[name].pdks
    ]


def parsed(pdk: str, name: str, data: bytes, message: type[_Estimate]) -> _Estimate:
    """`pdk`'s estimate `name`, `data` read as a `message`, as `load` reads
    it, and the answers action reads each that it names by its path
    (answers.py). Raises ValueError for an estimate with a field that
    `message` doesn't carry, as a hazard of the sign-off file's in an
    `EstimatePart`, which would be dropped without a word."""
    estimate = message()
    estimate.ParseFromString(data)
    known = message()
    known.CopyFrom(estimate)
    known.DiscardUnknownFields()
    if known.ByteSize() != estimate.ByteSize():
        raise ValueError(
            f"{pdk}'s estimate {name} has fields that a "
            f"{type(estimate).__name__} doesn't carry: read it as a "
            "PdkEstimate, in a program that loads the sign-off file"
        )
    return estimate


def taken(
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> None:
    """Raises ValueError unless what a block takes of `estimated`, the
    estimates that a program loaded, is of them: each of `declined`, the
    estimates that it declines, and of `overrides`, its own figures in
    place of others', in each one's unit, one of them, none both, and each
    figure above 0, as the BUILD file holds them (ledare/listing.bzl,
    `estimate_problems`)."""
    names = {estimate.name for estimate in estimated}
    unknown = sorted((set(declined) | set(overrides)) - names)
    if unknown:
        raise ValueError(
            f"{', '.join(unknown)} is no estimate that the run loaded; it loaded "
            f"{', '.join(sorted(names)) or 'none'}"
        )
    both = sorted(set(declined) & set(overrides))
    if both:
        raise ValueError(f"{', '.join(both)} is both declined and overridden")
    for name, value in sorted(overrides.items()):
        if not value > 0:
            raise ValueError(f"{name}'s own figure is {value}, not above 0")


def own_figure(estimate: estimate_part_pb2.EstimatePart) -> float:
    """The figure of `estimate` in the unit in which a block or a sweep
    gives its own in its place: a mismatch's coefficient, in % um, and a
    finger's stress's scale of its coefficients, 1. An own figure equal to
    it would change nothing. Raises ValueError for an estimate of neither."""
    kind = estimate.WhichOneof("fills")
    if kind == "mismatch":
        return quantity.value_in(estimate.mismatch.coefficient, "%*um")
    if kind == "stress":
        return 1.0
    raise ValueError(f"{estimate.name} is no mismatch or stress that a run deals")


def dealt(
    pdk: pdk_lib.Pdk,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> tuple[mismatch.Estimated, ...]:
    """`estimated`, estimates of a mismatch, as a Monte Carlo sample's
    netlist deals them: each one's coefficient in the netlists' unit of
    length (`Simulation.length_unit_m`), or, where the block gives its own
    in its place (`overrides`, in % um), the block's; or none of those that
    it declines (`declined`), whose units the netlist leaves at their
    nominal values."""
    taken(estimated, declined, overrides)
    unit = pdk.descriptor.simulation.length_unit_m
    found = []
    for estimate in estimated:
        form = estimate.mismatch
        if estimate.WhichOneof("fills") != "mismatch" or unit <= 0:
            raise ValueError(f"{estimate.name} is no mismatch that a netlist deals")
        scale = None
        if estimate.name not in declined:
            coefficient = (
                overrides[estimate.name]
                if estimate.name in overrides
                else quantity.value_in(form.coefficient, "%*um")
            )
            scale = coefficient / 100 * 1e-6 / unit
        found.append(
            mismatch.Estimated(
                estimate.name, form.cell, form.parameter, form.parallel, scale
            )
        )
    return tuple(found)
