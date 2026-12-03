# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Real blocks' sign-off pools, each readings file held to what the Python
programs wrote of the same pool, recorded once (python_baselines.txtpb,
`PythonBaselines`), by its SHA-256 and its size, read from its file as it
is hashed, whole where its readings share values, as a pool's group's do
(`_whole`): what a pool is given (`given`, of its `name_<pdk>_pool_inputs`,
ledare.bzl's `_pool_inputs`); every readings file that the Rust programs
that its actions run write of it in process (ledare/signoff/local_pool.py,
`written`), or that its Bazel actions wrote, its readings targets' files
(`of_actions`); and what differs from the recording, each file by what it
is of (`differences`)."""

from __future__ import annotations

import hashlib
from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from framework_tests.private import python_baselines_pb2
from ledare import arguments, taken_estimates
from ledare.circuit import circuit_pb2
from ledare.pdk import descriptor_answers_pb2, mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import local_pool
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec import data_spec_pb2
from ledare.sweep.pool_checks_listing import POOL_CHECKS

# What the symmetry check's readings are of, beside the checks that read the
# electromigration check's pool.
SYMMETRY = local_pool.SYMMETRY

# A readings file, by what it is of, and its path.
Found = tuple[str, Path]


def required() -> list[str]:
    """What every pool's readings are of, by their names, sorted: the
    electromigration check's and each that reads its pool beside it, as the
    build's listing of them gives them (ledare.bzl's `_POOL_CHECKS`), and
    the symmetry check's."""
    checks = [found.split("|")[0] for found in POOL_CHECKS]
    return sorted(["electromigration", *checks, SYMMETRY])


def located(rlocation: str) -> Path:
    """The file at `rlocation` in the runfiles; a FileNotFoundError where
    they don't hold it."""
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None or not Path(found).is_file():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(found)


@dataclass(frozen=True)
class Given:
    """What a pool's actions are given that the programs in process don't
    find themselves: the block, its pool's answers, its extracted netlist,
    and what it declines of the PDK's estimates of a mismatch and its own
    figures in their place, by name."""

    block: local_pool.Block
    answers: descriptor_answers_pb2.DescriptorAnswers
    extracted: str
    declined: Sequence[str] = ()
    overrides: Mapping[str, float] = field(default_factory=dict)


def given(rlocation: str) -> Given:
    """What the arguments file at `rlocation` in the runfiles, a block's
    `name_<pdk>_pool_inputs`, names, its files read from the runfiles: its
    spec the whole spec of data (`DataSpec`), as a sweep gives it to the
    programs."""
    values: dict[str, list[str]] = {}
    for line in arguments.expanded([f"@{rlocation}"]):
        flag, _, value = line.partition("=")
        values.setdefault(flag, []).append(value)

    def read(flag: str) -> bytes:
        (path,) = values[flag]
        try:
            return located(path).read_bytes()
        except FileNotFoundError:
            raise FileNotFoundError(f"{flag}={path} is not in the runfiles") from None

    def one(flag: str) -> str:
        (value,) = values[flag]
        return value

    spec = "--spec-file" in values
    (taken,) = values["--taken-estimates"]
    try:
        declined, overrides = taken_estimates.read([located(taken)])
    except FileNotFoundError:
        raise FileNotFoundError(
            f"--taken-estimates={taken} is not in the runfiles"
        ) from None
    return Given(
        block=local_pool.Block(
            target=one("--block"),
            pdk=pdk_lib.load(one("--pdk")),
            package=circuit_pb2.Package.FromString(read("--circuit")),
            spec=data_spec_pb2.DataSpec.FromString(read("--spec-file"))
            if spec
            else None,
            parameters=read("--parameters-file"),
            requirements=read("--requirements-file") if spec else None,
        ),
        answers=descriptor_answers_pb2.DescriptorAnswers.FromString(
            read("--pool-answers")
        ),
        extracted=read("--extracted").decode(),
        declined=sorted(declined),
        overrides=overrides,
    )


def written(pool: Given, directory: Path) -> list[Found]:
    """Every file that the Rust programs wrote of `pool` in process, in
    `directory`, which exists, each by its name less `.binpb`: the
    readings of its electromigration check's pool and of its hot carrier
    check's of channels, planned, simulated and read, those of each check
    that reads them (`required`) asked, and of its symmetry check's
    calibration, each reader's every file, so that a file beyond those is
    seen."""
    checks = [found for found in required() if found != SYMMETRY]
    (directory / "pool").mkdir()
    made = local_pool.written(
        pool.block, checks, directory / "pool", answers=pool.answers
    )
    if made.channels_failure is not None:
        raise made.channels_failure
    (directory / "calibration").mkdir()
    calibrated = local_pool.symmetry_written(
        pool.block,
        pool.extracted,
        directory / "calibration",
        estimated=mismatch_estimates.load(pool.block.pdk),
        declined=pool.declined,
        overrides=pool.overrides,
    )
    return [*made.paths.items(), *calibrated.items()]


def of_actions(block: str, pdk: str, paths: Sequence[Path]) -> list[Found]:
    """`paths`, every file of `block`'s readings targets on `pdk`, each by
    what it is of, as their actions name them,
    `<block's name>_<pdk>_<of>_readings.binpb`, or by its own name where
    it isn't named so, so that a file beyond them is seen."""
    prefix = f"{block.rpartition(':')[2]}_{pdk}_"
    suffix = "_readings.binpb"
    found: list[Found] = []
    for path in paths:
        name = path.name
        if name.startswith(prefix) and name.endswith(suffix):
            name = name.removeprefix(prefix).removesuffix(suffix)
        found.append((name, path))
    return found


def recorded(rlocation: str) -> python_baselines_pb2.PythonBaselines:
    """The recording at `rlocation` in the runfiles."""
    return text_format.Parse(
        located(rlocation).read_text(), python_baselines_pb2.PythonBaselines()
    )


def pool_of(
    baselines: python_baselines_pb2.PythonBaselines, block: str, pdk: str
) -> python_baselines_pb2.Pool:
    """The recording of `block`'s pools on `pdk`; a LookupError where it has
    none, or more than one."""
    found = [p for p in baselines.pools if (p.block, p.pdk) == (block, pdk)]
    if len(found) != 1:
        raise LookupError(f"{len(found)} recordings of {block} on {pdk}, not one")
    return found[0]


def _hashed(path: Path) -> tuple[str, int]:
    """The SHA-256 of the file at `path` and its size, read in pieces."""
    with path.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256")
    return digest.hexdigest(), path.stat().st_size


def _varint(value: int) -> bytes:
    """`value` as protobuf's wire format writes a varint."""
    found = bytearray()
    while True:
        byte, value = value & 0x7F, value >> 7
        found.append(byte | (0x80 if value else 0))
        if not value:
            return bytes(found)


class _NotAMessage(ValueError):
    """Bytes that aren't a message's in protobuf's wire format."""


def _fields(data: memoryview) -> Iterator[tuple[int, memoryview, memoryview]]:
    """Each top-level field of the message `data`, in its order: its number,
    the field's bytes whole, its tag among them, and its value's, of a
    length-delimited field its contents. Raises `_NotAMessage` where `data`
    isn't a message's."""
    try:
        yield from _unchecked_fields(data)
    except IndexError:
        raise _NotAMessage("the bytes end inside a field") from None


def _unchecked_fields(data: memoryview) -> Iterator[tuple[int, memoryview, memoryview]]:
    """`_fields`, an IndexError where the bytes end inside a field."""
    at = 0
    while at < len(data):
        start = at
        key, shift = 0, 0
        while True:
            byte = data[at]
            at += 1
            key |= (byte & 0x7F) << shift
            shift += 7
            if not byte & 0x80:
                break
        number, kind = key >> 3, key & 7
        value = at
        if kind == 0:
            while data[at] & 0x80:
                at += 1
            at += 1
        elif kind == 1:
            at += 8
        elif kind == 5:
            at += 4
        elif kind == 2:
            length, shift = 0, 0
            while True:
                byte = data[at]
                at += 1
                length |= (byte & 0x7F) << shift
                shift += 7
                if not byte & 0x80:
                    break
            value = at
            at += length
        else:
            raise _NotAMessage(f"wire type {kind} of field {number}")
        if at > len(data) or number == 0:
            raise _NotAMessage(f"field {number} past the bytes' end")
        yield number, data[start:at], data[value:at]


def _delimited(
    number: int, pieces: Sequence[bytes | memoryview]
) -> list[bytes | memoryview]:
    """`pieces`, the contents of the length-delimited field `number`, behind
    its tag and their length."""
    length = sum(len(piece) for piece in pieces)
    return [_varint(number << 3 | 2) + _varint(length), *pieces]


def _readings_pieces(
    data: memoryview, readings: Collection[int], resolved: dict[int, bool]
) -> list[bytes | memoryview]:
    """The message `data`'s bytes, in pieces, each `Reading` of a repeated
    field whose number is among `readings` that shares an earlier one's
    values given them in its place, its own state and condition kept, as
    the decoders give it (shared_readings.py's `holding`), and every other
    field as it is; `resolved` records each field that one resolved."""
    pieces: list[bytes | memoryview] = []
    # Of each field, its readings' contents, as the file holds them, which
    # a later reading's position names.
    held: dict[int, list[memoryview]] = {}
    for number, whole_field, value in _fields(data):
        if number not in readings:
            pieces.append(whole_field)
            continue
        found = held.setdefault(number, [])
        found.append(value)
        # `same_as`, field 5 of a `Reading`, found without decoding the rest.
        if all(inner != 5 for inner, _, _ in _fields(value)):
            pieces.append(whole_field)
            continue
        reading = PoolReadings.Reading.FromString(bytes(value))
        index, position = len(found) - 1, reading.same_as
        holder = (
            PoolReadings.Reading.FromString(bytes(found[position]))
            if position < index
            else None
        )
        if holder is None or holder.WhichOneof("measured") == "same_as":
            raise ValueError(
                f"reading {index} of the readings is the same as reading "
                f"{position}, which isn't an earlier reading of values"
            )
        whole = PoolReadings.Reading()
        whole.CopyFrom(holder)
        whole.state, whole.condition = reading.state, reading.condition
        pieces += _delimited(number, [whole.SerializeToString(deterministic=True)])
        resolved[number] = True
    return pieces


def _whole(of: str, path: Path) -> tuple[str, int]:
    """The SHA-256 and the size of the readings of `of` in the file at `path`,
    whole: where a reading shares an earlier one's values, as the logical
    entries of a pool's group do, of the readings with those values in its
    place (shared_readings.py's `resolved`), as the decoders give them and
    the Python wrote them; else of the file's bytes as they are. Streamed:
    the file's own bytes, of a pool's stored entries, are held, and each
    whole reading in turn, not the whole readings."""
    if of == SYMMETRY:
        return _hashed(path)
    data = memoryview(path.read_bytes())
    try:
        # Bytes of no message, which hold no shared reading, by their bytes.
        for _ in _fields(data):
            pass
    except _NotAMessage:
        return _hashed(path)
    resolved: dict[int, bool] = {}
    if of == "hot_carriers":
        # Its pool's part, field 1, of the pool's currents and voltages; its
        # channels, field 2.
        pieces: list[bytes | memoryview] = []
        for number, whole_field, value in _fields(data):
            if number == 1:
                pieces += _delimited(1, _readings_pieces(value, (6, 7), resolved))
            else:
                pieces.append(whole_field)
        whole = _readings_pieces(memoryview(b"".join(pieces)), (2,), resolved)
    else:
        whole = _readings_pieces(data, (6, 7), resolved)
    if not resolved:
        return _hashed(path)
    digest = hashlib.sha256()
    for piece in whole:
        digest.update(piece)
    return digest.hexdigest(), sum(len(piece) for piece in whole)


def differences(pool: python_baselines_pb2.Pool, found: Sequence[Found]) -> list[str]:
    """What differs between `found`, every readings file that the programs
    wrote, by what it is of, and `pool`'s recording: each that either
    lacks of those that every pool has (`required`), or has beyond them, or
    has twice, and each file whose bytes aren't those recorded, by their
    size and SHA-256. Empty where none does."""
    names = required()
    listed = [readings.of for readings in pool.readings]
    wrote = [name for name, _ in found]
    problems = [
        f"the recording has {name} twice" for name in names if listed.count(name) > 1
    ]
    problems += [f"the recording lacks {name}" for name in names if name not in listed]
    problems += [
        f"the recording has {name}, which no pool reads"
        for name in sorted(set(listed) - set(names))
    ]
    problems += [
        f"the programs wrote {name} twice"
        for name in sorted(set(wrote))
        if wrote.count(name) > 1
    ]
    problems += [f"the programs wrote no {name}" for name in names if name not in wrote]
    problems += [
        f"the programs wrote {name}, which no pool reads"
        for name in sorted(set(wrote) - set(names))
    ]
    paths = {name: path for name, path in found if wrote.count(name) == 1}
    for readings in pool.readings:
        path = paths.get(readings.of)
        if path is None or readings.of not in names:
            continue
        sha256, size = _whole(readings.of, path)
        if (sha256, size) != (readings.sha256, readings.size):
            problems.append(
                f"{readings.of} differs from {readings.target}'s: {size} bytes "
                f"of SHA-256 {sha256}, where the Python wrote {readings.size} of "
                f"{readings.sha256}"
            )
    return problems
