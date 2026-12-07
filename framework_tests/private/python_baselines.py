# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Real blocks' sign-off pools, each readings file held to what the Python
programs wrote of the same pool, recorded once (python_baselines.txtpb,
`PythonBaselines`), or, of a file that a change meant to move, to what the
programs then wrote, recorded again (`Readings.rerecorded`), by its SHA-256
and its size, read from its file as it is hashed, whole where its readings
share values, as a pool's group's do (`_whole`): every readings file that
its Bazel actions wrote, its readings targets' files (`of_actions`); and
what differs from the recording, each file by what it is of
(`differences`)."""

from __future__ import annotations

import hashlib
import mmap
from collections.abc import Collection, Iterator, Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from framework_tests.private import python_baselines_pb2
from framework_tests.private.pool_checks_listing import POOL_READINGS

# What the symmetry check's readings are of, beside the checks that read the
# electromigration check's pool.
SYMMETRY = "symmetry"

# A readings file, by what it is of, and its path.
Found = tuple[str, Path]


def required(pdk: str) -> list[str]:
    """What every pool's readings on `pdk` are of, by their names, sorted:
    of each check that reads the electromigration check's pool that the
    PDK's list reads, the electromigration check's among them, as the
    build's listing of them gives them (ledare.bzl's `_listed_readings`),
    and the symmetry check's. A check that the PDK lists unimplemented has
    none (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.13)."""
    return sorted([*POOL_READINGS[pdk], SYMMETRY])


def located(rlocation: str) -> Path:
    """The file at `rlocation` in the runfiles; a FileNotFoundError where
    they don't hold it."""
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None or not Path(found).is_file():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(found)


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


# A piece of a message's bytes: a slice of its file, or a tag and a length.
Piece = bytes | memoryview


def _same_as(reading: memoryview) -> int | None:
    """The position of the reading whose values the `Reading` `reading`
    shares, its field 5 (readings.proto's `same_as`), found without decoding
    the rest; None where it holds its own."""
    for number, _, value in _fields(reading):
        if number == 5:
            position, shift = 0, 0
            for byte in value:
                position |= (byte & 0x7F) << shift
                shift += 7
            return position
    return None


def _pieces(
    data: memoryview, readings: Collection[int], nested: Mapping[int, Collection[int]]
) -> Iterator[Piece]:
    """The message `data`'s bytes, whole, in pieces, as they are produced:
    each `Reading` of a repeated field whose number is among `readings` that
    shares an earlier one's values with its own state and condition, fields
    1 and 2, and that one's values, field 3 or 4, as the decoders give it
    (shared_readings.py's `holding`) and the readings were written before a
    pool's groups shared values; the message of a field whose number
    `nested` names, so, of the repeated fields that it maps it to, behind
    its tag and its length, which a first pass over its pieces counts; and
    every other field as it is. Each piece is a slice of `data` or a tag and
    a length, so that no reading is copied or held beyond the slices of the
    file that its holder's own are."""
    # Of each field of readings, each reading's contents, as `data` holds
    # them, which a later reading's position names.
    held: dict[int, list[memoryview]] = {}
    for number, whole_field, value in _fields(data):
        if number in nested:
            inner = nested[number]
            length = sum(len(piece) for piece in _pieces(value, inner, {}))
            yield _varint(number << 3 | 2) + _varint(length)
            yield from _pieces(value, inner, {})
            continue
        if number not in readings:
            yield whole_field
            continue
        found = held.setdefault(number, [])
        found.append(value)
        position = _same_as(value)
        if position is None:
            yield whole_field
            continue
        index = len(found) - 1
        if position >= index or _same_as(found[position]) is not None:
            raise ValueError(
                f"reading {index} of the readings is the same as reading "
                f"{position}, which isn't an earlier reading of values"
            )
        contents = [part for inner, part, _ in _fields(value) if inner in (1, 2)]
        contents += [
            part for inner, part, _ in _fields(found[position]) if inner in (3, 4)
        ]
        yield _varint(number << 3 | 2) + _varint(sum(len(part) for part in contents))
        yield from contents


def _whole(of: str, path: Path) -> tuple[str, int]:
    """The SHA-256 and the size of the readings of `of` in the file at `path`,
    whole: where a reading shares an earlier one's values, as the logical
    entries of a pool's group do, of the readings with those values in its
    place (shared_readings.py's `resolved`), as the decoders give them and
    the Python wrote them; else of the file's bytes as they are, which the
    same pieces give. Streamed: the file is mapped, not read, and each
    piece hashed as it is produced (`_pieces`), so that what is held is a
    record's slices whatever the readings that share it; of the hot carrier
    check's, its pool's part, field 1, of the pool's currents and voltages,
    and its channels, field 2. Bytes of no message, which hold no shared
    reading, are hashed as they are."""
    if of == SYMMETRY or path.stat().st_size == 0:
        return _hashed(path)
    readings, nested = ((2,), {1: (6, 7)}) if of == "hot_carriers" else ((6, 7), {})
    with (
        path.open("rb") as file,
        mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as mapped,
        memoryview(mapped) as data,
    ):
        found = _hashed_pieces(data, readings, nested)
    return found if found is not None else _hashed(path)


def _hashed_pieces(
    data: memoryview, readings: Collection[int], nested: Mapping[int, Collection[int]]
) -> tuple[str, int] | None:
    """The SHA-256 and the size of the message `data` whole (`_pieces`), each
    piece hashed as it is produced and none kept; None of bytes of no
    message. Every slice of `data` is this call's, released as it returns,
    so that the file's map can close."""
    try:
        for _ in _fields(data):
            pass
    except _NotAMessage:
        return None
    digest, size = hashlib.sha256(), 0
    for piece in _pieces(data, readings, nested):
        digest.update(piece)
        size += len(piece)
    return digest.hexdigest(), size


def differences(pool: python_baselines_pb2.Pool, found: Sequence[Found]) -> list[str]:
    """What differs between `found`, every readings file that the programs
    wrote, by what it is of, and `pool`'s recording: each that either
    lacks of those that every pool on its PDK has (`required`), or has
    beyond them, or has twice, and each file whose bytes aren't those
    recorded, by their size and SHA-256, which the Python wrote, or the
    programs since where the file was recorded again (`Readings.rerecorded`).
    Empty where none does."""
    names = required(pool.pdk)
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
            wrote = (
                "the programs, recorded again, wrote"
                if readings.rerecorded
                else "the Python wrote"
            )
            problems.append(
                f"{readings.of} differs from {readings.target}'s: {size} bytes "
                f"of SHA-256 {sha256}, where {wrote} {readings.size} of "
                f"{readings.sha256}"
            )
    return problems
